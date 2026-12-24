# macOS: 16 GB, Local Model, CPU Only

Set up a base M4 Mac mini (16 GB) with a tool-calling mixture-of-experts coder, run it on the CPU, and test `vex` in batch, one-shot and full-screen modes. All blocks are for `zsh`.

**Checked**: the server options exist in the version the package manager installs, and the `vex` commands were run on Linux with a model of the same family. **Not checked**: anything on a Mac. Step 6 is the first measurement.

## What to expect

| Item | Value |
| --- | --- |
| Model | A 25B coder with 3B active parameters per token, pruned from a 30B one, at 3 bits |
| Download | About 11 GB. Estimated from the 30B file at the same format |
| Memory in use at 8,192 tokens | About 11.5 GiB. All 25B parameters stay in memory. Only the work per token is that of a 3B model |
| Left for macOS and everything else | About 4 GiB. Close browsers and other large applications |

The model comes from an individual uploader. Read its page before you download it.

## 1. Name the server

This repository does not print the server's name. Put the package name and the program name here. The pull request that added this page has both.

```bash
export SERVER_PACKAGE="package-name"
export SERVER_BIN="program-name"
export MODEL_REPO="dnaymont15/Qwen3-Coder-REAP-25B-A3B-Q3_K_S-GGUF"
```

## 2. Install

```bash
brew install "$SERVER_PACKAGE" jq
"$SERVER_BIN" --version
```

## 3. Start the server on the CPU

Run this in its own window. The first start downloads the model.

```bash
"$SERVER_BIN" -hf "$MODEL_REPO" --alias local/default --host 127.0.0.1 --port 8080 --device none --no-repack --ctx-size 8192 --parallel 1 --cache-ram 0 --jinja
```

| Option | Reason |
| --- | --- |
| `--device none` | No graphics processor at all. `-ngl 0` alone keeps the layers on the CPU, but the server may still send large prompt batches to the graphics processor |
| `--no-repack` | Prevents a second, rearranged copy of the weights. It has no effect on this 3-bit file. It matters for 4-bit files |
| `--ctx-size 8192` | Fixes the cache size. Without it the server may take all memory except 1 GiB |
| `--parallel 1` | One request at a time |
| `--cache-ram 0` | No copies of old prompts |

## 4. Check the server

```bash
curl -s http://127.0.0.1:8080/props | jq '{n_ctx: .default_generation_settings.n_ctx, slots: .total_slots, tools: .chat_template_caps.supports_tool_calls}'
```

Expect `8192`, `1` and `true`. Then ask for a tool call:

```bash
curl -s http://127.0.0.1:8080/v1/chat/completions -H 'Content-Type: application/json' -d '{"messages":[{"role":"user","content":"Read src/main.rs with the tool."}],"max_tokens":200,"tools":[{"type":"function","function":{"name":"read_file","description":"Read a file","parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}}]}' | jq '.choices[0].finish_reason, .choices[0].message.tool_calls'
```

Expect `"tool_calls"` and one `read_file` call.

## 5. Build and configure `vex`

Skip the first block if you already have a checkout. The second one gets the branch of the pull request, as long as it is not merged.

```bash
git clone https://github.com/aistar-au/vexcoder.git
cd vexcoder
```

```bash
git fetch origin pull/498/head:local-inference
git switch local-inference
```

```bash
cargo build --release
./target/release/vex init
```

This replaces `.vex/config.toml`:

```bash
cat > .vex/config.toml <<'EOF'
model_url = "http://127.0.0.1:8080/v1/chat/completions"
model_name = "local/default"
model_profile = "models/local-balanced.toml"
EOF
./target/release/vex doctor
```

`gh authentication` may fail here. It is needed only for pull requests. `Model endpoint reachable` and `Config load` must pass.

## 6. Measure

`vex` reads the window from the server and needs no setting for it. Start with a small file as below. When the conversation fills the window, `vex` removes the oldest exchanges and keeps your question. If one question alone does not fit, it ends with `context_too_small`.

The `-t` flag allows only tools that read. The first answer can take several minutes, because the CPU must read the whole system prompt.

Batch mode with JSON lines:

```bash
time ./target/release/vex -t -p "Read models/local-balanced.toml and tell me the temperature." -m jsonl exec
```

One-shot, plain text:

```bash
time ./target/release/vex -t -p "Read models/local-balanced.toml and tell me the temperature."
```

Full screen:

```bash
./target/release/vex -t
```

Type the same request. Leave with `/quit`.

Memory and swap while a request runs:

```bash
sysctl vm.swapusage
ps -axo rss,comm | sort -rn | head -5
memory_pressure | tail -1
```

Swap that grows during a request means the model or the window is too large. Close applications or choose a smaller file. A window of 4,096 is too small: the instructions and the tools of `vex` do not fit.

## 7. Larger windows

Restart the server with another size. `vex` uses it from the next start on.

| `--ctx-size` | Cache of this model family |
| ---: | ---: |
| 8,192 | 0.75 GiB |
| 16,384 | 1.5 GiB |
| 32,768 | 3 GiB |

Measured on Linux with the 30B file. On 16 GB keep 8,192 until step 6 shows no swap. With 32 GB or more, start with 32,768.

## 8. The same coding tasks on other hardware

The records in this repository come from Linux without a graphics processor. This step runs the same tasks on your machine. Between two setups only the options of the server differ, so a different result comes from the hardware and not from `vex`.

Stop the server of step 3 first. The script starts its own.

```bash
export SERVER="$(command -v "$SERVER_BIN")"
export MODEL="$HOME/path/to/model.gguf"
LIVE=tests/fixtures/runtime_contract/inference/live
cargo build --release
```

One short task on each setup. The number is how many layers the graphics processor gets:

```bash
$LIVE/hardware.sh ~/vex-runs/cpu cpu "edit chat 1" "edit messages 1"
```

```bash
$LIVE/hardware.sh ~/vex-runs/layers-2 2 "edit chat 1" "edit messages 1"
```

```bash
$LIVE/hardware.sh ~/vex-runs/all all "edit chat 1" "edit messages 1"
```

Then the tasks that show more, with the setup that worked:

```bash
$LIVE/hardware.sh ~/vex-runs/layers-2 2 "broken chat 1" "same chat 1" "fix chat 1" "fix messages 1"
```

Each run ends with one line. `[]` is a passed run, every other entry names a cause. A failed run is a result too. Pack everything for a review:

```bash
tar -czf ~/vex-runs.tgz -C ~ vex-runs
```

`setup.txt` has the commit, the options and the SHA-256 of program, model and server, and `libraries.txt` those of the libraries that the server loaded. The script makes them again at each start and refuses a folder of another setup. The records hold the tasks and the answers of the model, and paths of temporary folders. Keep the same model for all setups. A smaller model may fail tasks that a larger one passes, and that says nothing about the hardware.

**Placement.** The script reads from the log of the server where the model really is, and stops before the task if that is not the setup you asked for. The server's line "offloaded 2/49 layers" is not enough, because it also appears without a graphics processor.

**Memory.** The script shows the memory of the server process, the buffers that the server made on the graphics processor, and the swap before and after. Do not add the first two: on this machine both can count the same pages of the model file. The file `RUN.memory.txt` has the limit and the free memory of the graphics processor, as the server reports them. Swap that grows makes the times useless, not the verdicts.

### The model of the published records

A small model without experts shows that a setup works. Only the model of the records can be compared with them. It is a mixture of experts with 30 billion parameters, made in two steps, and needs 31 GB of free disk. The first file can go afterwards.

```bash
FILE=2841aa314d916434860cfb8990347528dcdfe5c350dbcb9d1461dbee88ff2533
TOKEN=$(curl -sS "https://auth.docker.io/token?service=registry.docker.io&scope=repository:ai/qwen3-coder:pull" | jq -r .token)
curl -L --fail -H "Authorization: Bearer $TOKEN" -o ~/coder30-q4.gguf "https://registry-1.docker.io/v2/ai/qwen3-coder/blobs/sha256:$FILE"
shasum -a 256 ~/coder30-q4.gguf
```

The sum has to be the value of `FILE`. The quantize program comes with the server package. Its name is the first part of the name of the server program, then `-quantize`:

```bash
"${SERVER_BIN%-server}-quantize" --allow-requantize ~/coder30-q4.gguf ~/coder30-q3ks.gguf Q3_K_S 4
shasum -a 256 ~/coder30-q3ks.gguf
```

The records used a file with 13,292,481,120 bytes and the sum `8c3c5cb77c4591dd958a96b7131e49394a4140d5de2177d8ce7395b51ee995b0`. Another sum means another file, and then a difference to the records can come from the model too.

**To get the same file, build the quantize program yourself.** Take the source of the server at commit `b73db588ec6e54fec6a08850c596d951e0731901` and turn off combined multiply-add, which compilers for this processor use by default and which rounds differently:

```bash
cmake -B build-exact -DCMAKE_BUILD_TYPE=Release -DGGML_METAL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_UI=OFF -DCMAKE_C_FLAGS=-ffp-contract=off -DCMAKE_CXX_FLAGS=-ffp-contract=off
cmake --build build-exact -j 8 --target "${SERVER_BIN%-server}-quantize"
```

This was tested with a model of 0.6 billion parameters and an emulated ARM processor on Linux, against the program that made the file of the records. With the option no byte differs, with gcc 13 and with clang 18. Without it 1,015,309 bytes differ with gcc and 297 with clang. On 24 December 2026 the owner of an M4 Mac mini with 16 GB reported that the large file came out with the sum of the records this way, in 93 seconds.

```bash
export MODEL="$HOME/coder30-q3ks.gguf"
$LIVE/hardware.sh ~/vex-runs/moe-cpu cpu "edit chat 1" "edit messages 1"
```

```bash
$LIVE/hardware.sh ~/vex-runs/moe-layers-2 2 "edit chat 1" "edit messages 1"
```

The file is larger than the part of 16 GB that the graphics processor may use, so `all` is not expected to work here. On an M4 with 16 GB six cases passed on the processor alone and with 2 layers, at about 20 tokens read and 7 written each second. The 2 layers brought no clear gain. The records are in `results/88105d6-mac-cpu` and `results/88105d6-mac-metal-2`.

## 9. Stop

Press Control-C in the server's window. The model stays in the download cache.

## Compare with the graphics processor

These are three different setups. Do not mix their numbers.

| Setup | Change to step 3 |
| --- | --- |
| CPU only | As shown |
| Layers on the CPU, large batches may use the graphics processor | Replace `--device none` with `-ngl 0` |
| Graphics processor | Remove `--device none` |

All three use the same 16 GB, because the memory is shared. The graphics processor may use only part of it, about 12 GB on this machine by user reports.
