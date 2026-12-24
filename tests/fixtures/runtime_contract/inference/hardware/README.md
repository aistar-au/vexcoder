# Hardware and context records

Measured on 2026-12-24. The tools here are research tools and no part of the program. Vexcoder does not place tensors and does not size the cache: that is the task of the inference server.

## Setup

| Item | Value |
| --- | --- |
| Machine | 4 virtual x86 cores, 2.10 GHz, 16,087 MiB, no swap, no graphics processor. See `machine.txt` |
| Memory limit of the test programs | 13,674 MiB (control group). Smaller than the machine |
| Server | props server at b73db588ec6e54fec6a08850c596d951e0731901, release build, gcc 13.3.0 |
| SHA-256 of the server program | 0ed9d6b8d6ba28cb1629e963b16ecc797b8c3b5407610e5e1e8e160cee4d9981 |
| SHA-256 of its server library | 138948a45dc6eedd095b447ccbd32742d6fbe85d16496dc16ac6bc722ac6fb92 |
| SHA-256 of its CPU library | f5f258622853ac055be4030e77deff547d06d2222bcbd2b8c65ca7ebcefdc680 |
| Model "coder" | 3-bit mixture-of-experts coder with 30B weights, 13,292,481,120 bytes |
| SHA-256 of the model file | 8c3c5cb77c4591dd958a96b7131e49394a4140d5de2177d8ce7395b51ee995b0 |
| Server options | `--device none --no-repack --cache-ram 0 --parallel 1 --jinja`, and `--ctx-size` as named |
| Other models | "dense8b" and "moe20b" only served to check the formula |

## All windows in one table

"Private" is the memory that the system cannot give back: cache, compute buffers and the process. "Resident" also counts the part of the model file that was in memory. The limit was 13,674 MiB for all measured rows, and no program was stopped for lack of memory. Speeds are tokens per second.

| Window | Kind | Private peak, MiB | Resident peak, MiB | Read | Write | Test text |
| ---: | --- | ---: | ---: | ---: | ---: | --- |
| 4,096 | measured, filled | 541 | 13,231 | 43.0 | 4.86 | 3,800 tokens, 88 s |
| 8,192 | measured, filled | 930 | 13,610 | 28.7 | 2.49 | 7,700 tokens, 268 s |
| 12,288 | measured, filled | 1,319 | 13,479 | 23.1 | 2.44 | 12,000 tokens, 520 s |
| 16,384 | measured, filled | 1,708 | 13,609 | 19.2 | 1.41 | 15,800 tokens, 824 s |
| 24,320 | measured, memory only | 2,432 | 13,446 | not measured | not measured | 500 tokens |
| 32,768 | measured, memory only | 3,224 | 13,536 | not measured | not measured | 500 tokens |
| 65,536 | calculated | 6,361 | 19,033 | not measured | not measured | |
| 131,072 | calculated | 12,569 | 25,241 | not measured | not measured | |
| 262,144 | calculated | 24,985 | 37,657 | not measured | not measured | |

- Calculated rows: `calculate.py`, weights and output 12,672 MiB plus private memory. They say what is needed for the whole model to stay in memory.
- **Machines with more memory and machines with a graphics processor: not measured.** The calculated rows are no evidence for their speed.
- The measured rows with 24,320 and 32,768 started although the whole model did not fit: 10,306 MiB of the model file were resident at 32,768, of 12,671. The rest is read from the disk again when it is needed. The first short text at 32,768 was read at 1.1 tokens/s, later ones at 16 to 17. With 32,768 the server warned that it "cannot meet free memory target" and kept the window, because it was named.
- With a filled window the private memory at 24,320 and 32,768 is higher by a small amount: in the filled rows the difference to a text of 500 tokens was 6 to 24 MiB.
- The reading time at 12,288 checks the formula, which was made before from 7,700 and 15,800 tokens: calculated 528 s, measured 520 s.
- Each filled row is one run. Row for row the reading speed falls with the length of the text, so the rows compare filled windows, not equal texts. Equal texts of 7,700 tokens gave 27.2 at 8,192 and 27.6 at 16,384.

Command of each row, with the number of the window: `NAME-server -m MODEL_FILE --device none --no-repack --cache-ram 0 -lv 4 --ctx-size WINDOW --parallel 1 --jinja`, started by `tools/row.py`. Records: `memory-coder.txt` and `server/memory-WINDOW.log`. SHA-256 of the server program: `0ed9d6b8d6ba28cb1629e963b16ecc797b8c3b5407610e5e1e8e160cee4d9981`. SHA-256 of the model: `8c3c5cb77c4591dd958a96b7131e49394a4140d5de2177d8ce7395b51ee995b0`.

## Memory of the coder, measured

`memory-coder.txt`, `server/`. Peak MiB. No program was stopped for lack of memory: the counter of the kernel stayed at 0.

| Window | Private memory | Resident memory | Projection of the server |
| ---: | ---: | ---: | ---: |
| 4,096 | 541 | 13,231 | |
| 8,192 | 930 to 954 | 13,610 | 13,535 |
| 16,384 | 1,708 to 1,711 | 13,609 | 14,311 |

At 16,384 about 700 MiB of the weights are not resident. In the run with 7,700 tokens of source code the server read 7,537 MiB from the disk, against 197 MiB at 8,192. The speed was equal.

## Speed of the coder at 8,192, measured

`rounds-coder.txt`. Two runs each.

| Tokens in the window | Read them, s | Write, tokens/s |
| ---: | ---: | ---: |
| 1,000 | 19.5, 17.0 | 7.65, 8.65 |
| 2,000 | 43.7, 37.8 | 6.70, 6.75 |
| 4,000 | 102.5, 99.8 | 5.16, 3.64 |
| 6,000 | 200.7, 214.5 | 2.76, 2.68 |

300 new tokens at the end of a chat take 14 to 16 s. After 1,000 tokens were removed near the start, 3,600 tokens were read again in 128 to 137 s. At 16,384, 15,800 tokens took 824 s, and the server then wrote 1.4 tokens/s.

## Calculated, not measured

`calculate.py`, `calculated.txt`. Need in MiB = 12,671.57 weights and output + 0.09375 x C cache + 88.02 + C / 1,024 compute + about 65 for the process. The formula agrees with the measured buffers up to 16,384. Everything above that is calculated.

- Largest window on 16 GiB with 2 GiB for other programs: 15,872. On 32 GiB with 4 GiB for others: 167,168.
- Reading a full window from the start takes 1, 2 and 5 minutes at about 2,500, 4,300 and 8,300 tokens on this processor.

So on this machine the reading time sets the practical window, before the memory does.

## Automatic fitting of the server

`fit-coder.txt`, `fit-params-other.txt`, `fit-server-other.txt`.

- Fitting works without a graphics processor, but it uses the total memory of the machine. It does not see a control group limit and does not subtract what other programs use.
- Its own choice for the coder is 24,320. That needs 15,063 MiB, more than the limit of 13,674 MiB here. `--fit-target 2500` gives 8,704.
- An explicit `--ctx-size` was never changed.
- The separate fitting program asks for 228 MiB more than the server, so it chooses smaller windows (21,760 and 6,144).

## Several slots and the options for experts

`memory-slots.txt`, `fit-slots.txt`, five of the logs in `server/`, made by `tools/slots.sh`. Each server answered one prompt of a few tokens, so the private memory is lower than in the table above, where the window was filled. No program was stopped for lack of memory.

| Options | Slots | Window of one slot | Cache, MiB | Private memory, MiB |
| --- | ---: | ---: | ---: | ---: |
| `--ctx-size 8192 --parallel 1` | 1 | 8,192 | 768 | 835 |
| `--ctx-size 8192 --parallel 2`, also with `--no-kv-unified` | 2 | 4,096 | 768 | 835 |
| `--ctx-size 8192 --parallel 4 --no-kv-unified` | 4 | 2,048 | 768 | 836 |
| `--ctx-size 8192`, slots not named | 4 | 8,192, shared by all slots | 768 | 836 |
| `--ctx-size 16384 --parallel 2 --no-kv-unified` | 2 | 8,192 | 1,536 | 1,604 |
| `--ctx-size 8192 --parallel 1 --cpu-moe` | 1 | 8,192 | 768 | 835 |
| `--ctx-size 8192 --parallel 1 --n-cpu-moe 24` | 1 | 8,192 | 768 | 835 |

- `--ctx-size` is the total. With a named number of slots each slot gets its part. The instructions and tools of Vexcoder need 3,247 tokens, so a slot of 2,048 cannot hold them.
- Without `--parallel` the server takes four slots with one shared cache. Every slot reports 8,192, but together they have 8,192.
- `--cpu-moe` and `--n-cpu-moe` changed neither the window nor the memory on this machine: all weights are on the processor already.
- For its own choice of the window the fitting program gave 21,760 with one slot and with `--cpu-moe`, and 21,504 with four.
- `--fit-target 2500 --fit-ctx 8192` ended with an error, because the window that fits is 6,144. `--fit-target 3437 --fit-ctx 2048` ended with an error too.
- Two calls of the fitting program in `fit-slots.txt` have an option that it does not know (`-no-kvu`). They measured nothing.
- Not measured: speed with several requests at the same time.

## Tokens: local count against the model

`tokens.json`, made by `tools/ctxm.py tokens`. The local count is that of `admission.rs` at cf25281 (`o200k_base`). The model count is that of the server.

| Text | Local | Model | Model / local |
| --- | ---: | ---: | ---: |
| Instructions and 21 tools | 2,305 | 3,247 | 1.41 |
| Source code, 16,000 characters | 3,104 | 3,108 | 1.00 |
| Command output, 16,000 characters | 3,867 | 4,140 | 1.07 |
| Prose, 16,000 characters | 3,780 | 4,017 | 1.06 |
| Number table, 16,000 characters | 9,119 | 15,969 | 1.75 |

One factor learned from the first prompt is too high for code and prose and too low for number tables. The model gives every digit its own token, the local count groups up to three. With one token for each digit the four texts are within 2 %.

## Not usable or missing

- The first benchmark overlapped with a search on the disk. It was discarded and repeated.
- `bench-other-1.txt` ends early at a time limit. `bench-other-2.txt` continues without the warm-up.
- The first row at 32,768 with a long text was stopped by request before it had a result. A long text at 24,320 and 32,768 was not measured: by the formula 32,768 tokens take about 48 minutes, and the live runs had priority.
- Nothing was measured on other machines or on machines with a graphics processor.

## Changes to the records

`export.py` copied the records. Paths became `PATH` or `REPO`, model files `MODEL_FILE`, rejected names `NAME`, and the labels of the models became `coder`, `dense8b` and `moe20b`. Spaces at line ends were removed. `ORIGINAL-SHA256SUMS` has the checksums before these changes, `SHA256SUMS` those of the files here. The tools in `tools/` are copies with the same changes: they need their paths set before they run.

## Answers in a window of 8,192, temperature 0, seed 1

`chats-8192.txt`, made by `tools/ctxm.py live`. A chat of file reads, then one question: two numbers from the reads, or one exact change of a file.

| Text | Reads | Prompt tokens | Numbers | Change |
|---|---|---|---|---|
| Source code | 1 | 4,347 | right | right |
| Source code | 3 | 5,959 | right | right |
| Command output | 1 | 4,357 | right | right |
| Command output | 3 | 6,378 | right | searched first |
| Number table | 1 | 6,348 | right | right |
| Prose | 1 | 4,465 | right | right |
| Prose | 3 | 6,553 | right | searched first |

- "Searched first": the model called `search_files` in place of `edit_file`. The chat ended there, so these two rows show neither a right nor a wrong change.
- With one read both questions name the same number. The first version of the tool expected it once and wrote `"ok": false` for source code and command output. The answers name it twice and are right. The rows are kept as they were written.
- One read of the number table does not fit in 4,600 local tokens, so it has one row.

## Answers in a window of 16,384, temperature 0, seed 1

`chats-16384.txt`, made by the same tool with chats that do not fit in a window of 8,192.

| Text | Reads | Prompt tokens | Numbers | Change | Seconds, numbers and change |
|---|---|---|---|---|---|
| Source code | 9 | 11,732 | right | right | 492, 57 |
| Command output | 8 | 11,426 | right | right | 327, 44 |

- One number was in the first read and one in the last. The change was in a read in the middle.
- The first question reads the whole chat: 11,732 tokens in 487 s, 24.1 tokens/s. The second one continues it and reads 38 tokens. For the command output 3,268 tokens were still in the cache.
- Peak: 1,694 MiB private, 13,530 MiB resident, no program stopped for lack of memory.
- Four answers show that this model can use a longer chat here. They are no measure of how often it does. Number tables, prose and deeper chats were not measured. Vexcoder itself did not run with 16,384: the live runs all have a window of 8,192.
