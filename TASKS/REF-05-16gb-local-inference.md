# Local inference on a 16 GB host

**Built in part, for [#495](https://github.com/aistar-au/vexcoder/issues/495)** · Amends [the runtime contract](REF-04-runtime-contract.md) · [Patch plan](REF-03-runtime-implementation.md) · [Mac setup guide](../docs/src/macos-16gb.md)

The target is one host with 16 GB that runs the model server **on the CPU only**, Vexcoder, an editor and the project's builds. The model is a tool-calling mixture-of-experts coder. No internet inference. 16 GB is the floor: section 3 describes how larger hosts scale up without a table of memory sizes. This file wins over REF-04 where the two differ.

**Rule for every patch: subtract.** A new owner names the paths it replaces and removes them in the same patch.

- **Source**: read at the pin. **Run**: executed for this work. **Planning value**: chosen and not measured.
- Links to code are pinned: what is built at [cdb951a59c7416acaabd79fea0dc55c38bc324f0](https://github.com/aistar-au/vexcoder/commit/cdb951a59c7416acaabd79fea0dc55c38bc324f0), what it replaced at P00, [7e90e02ab3af3d242d9cc39484b76e88329d3c41](https://github.com/aistar-au/vexcoder/commit/7e90e02ab3af3d242d9cc39484b76e88329d3c41). The props server is `b73db588ec6e54fec6a08850c596d951e0731901`.
- Runs used 4 virtual x86 cores, 16,087 MiB, no swap and no graphics processor. **No Mac was measured.**

| Sections | Contents |
| --- | --- |
| 1 | Implementation ledger and defect register |
| 2 to 4 | Production architecture: memory, budget, tool calls |
| 5 | Consolidation accounting |
| 6 | Outstanding implementation. **Nothing in it is built** |
| 7 | Deferred findings. Recorded once, not to be worked on now |
| 8 | Acceptance evidence, limits of it, and when this file is done |
| 9 | Sources |

## 1. Implementation ledger

| Patch | What it does | Commit | Tests that pass | State |
| --- | --- | --- | ---: | --- |
| P00 | Cancellation and recovery | `7e90e02a`, merged as `40e29cc` | 912 | Built |
| P05a | The question stays, an answer ends honestly, one run per call, required texts, commands | `505f9d6` | 924 | Built |
| D3 | No stop text at a code fence, in all four profiles | `2483a13` | 927 | Built |
| P05b | One parser for written calls, one argument check, one refusal path | `3555bca` | 939 | Built |
| P08a | One token budget, window from the server | `8ff79a7`, `43ceb00` | 950 | **Not complete.** S9 of REF-04 was assigned to it, was missing, and is in P08c. B21 is open |
| P05c | One classification of the built-in tools | `ab3699a` | 953 | Built |
| P05d | Complete arguments in the task document | `765f203` | 956 | Built |
| Identity | One name for each call from the ingress to the client of the local API. The HTTP listener answers | `39b36c7` | 894 in the library | Built |
| D4 | A cut call is asked for once more, with more room | `1e3784a`, evidence in `b3723bd` | 963 | Built |
| P08b | Removed results can be read again. The chat route asks for the length of the prompt | `5aed2b8` | 967 | Built |
| P08c | `read_file` names the part it returned and the next offset. A part is compared with the same part only | `b0afccf` | 970 | Built. Section 3.3 |
| P08d | A failed native call has its arguments once in the next request | `cdb951a` | 971 | Built. Section 3.4 |
| P05e | Arguments of a call are parsed once, when it closes. Limit 1 MiB. Section 4.2 | [50961d1](https://github.com/aistar-au/vexcoder/commit/50961d1631fe24d235957fcfd6d877ba65c918a7), its HTTP test in `4d62470` | 986 | Built, in a pull request of its own on top of 498 |
| | Sections 6 and 7 | | | **Open** |

One more test fails in the build container only, because it cannot sign commits: `operator_respects_configured_signing`. It passes in the hosted checks.

### 1.1 Defect register

**Run** on the real program over HTTP with a scripted model server. [Cases and results of every patch](../tests/fixtures/runtime_contract/ingress/README.md).

| ID | Priority | Defect | State |
| --- | --- | --- | --- |
| B1 | P0 | A call inside reasoning ran | P05a |
| B2 | P0 | A call quoted in a code block or inline code ran | P05b |
| B3 | P0 | One call ran twice, as text and as a native call, or with a repeated ID | P05a |
| B4 | P0 | An early end of the connection was reported as success, and a complete call before it ran | P05a |
| B5 | P0 | A missing text emptied a file or deleted a snippet | P05a |
| B6 | P0 | JSON in `<tool_call>` was lost when it arrived in small parts | P05b |
| B7, B8 | P1 | `cargo test` as one text could not run. The only shell helper was in the TUI | P05a |
| B9 | P1 | Eight lists of tool names, two of them had drifted | P05c |
| B10, B11 | P1 | Tagged values were typed by their look. Unknown fields were ignored | P05b |
| B12 | P0 | An equal command in the next round never ran, and the pulse reported success | P05a |
| B13 | P1 | Vexcoder's own call ID can repeat inside one task | `39b36c7`. All calls of a pulse had the number 1 and 16 random bits. Calculated: 2% for 50 calls, 7% for 100 |
| B14, B15 | P0 | Prompts grew until the window was full. After 14 messages every round dropped the oldest exchange | P08a |
| B16 | P0 | From the eighth request on, the model no longer saw the question | P05a |
| B17 | P0 | **Made by P05a**: the task document kept no arguments, so different commands without output counted as repeats and the pulse failed after four | P05d |
| D3 | P0 | Answers and calls were cut at a closing code fence, and the run reported success | `2483a13` |
| D4 | P0 | A call that reached the output limit ended the pulse | `1e3784a` |
| L1 | P0 | The HTTP listener of the local API ended every connection with a panic | `39b36c7` |
| L2 | P0 | Every change of state of a call was sent to clients as a new started call, and `cancelled` was never sent | `39b36c7` |
| L3 | P0 | Blocks and events of one call had different names | `39b36c7` |
| L4 | P1 | The TUI showed a call that did not run as `failed` | `1e3784a` |
| B18 | P0 | **Made by P08a**: the note about removed results did not name reads, and reading one again counted as a repeat. A live pulse failed | `5aed2b8` |
| B19 | P0 | A file that was read again could be answered with "No changes since last read" after its content had left the prompt. The limit of 14 messages had this too | `5aed2b8` |
| B20 | P0 | The chat route never asked for the token count, so the budget counted too few. A prompt reached 7,549 tokens with a limit of 6,656. `budget.py` had hidden it: its server sent the count without being asked | `5aed2b8` |
| B22 | P0 | The description of `read_file` said that a read without `limit` returns all remaining lines. It returns one part, and the result did not name the next offset | `b0afccf` |
| B23 | P0 | S9 of REF-04: the next part of an unchanged file was reported as "content changed", and the length of a part looked like the length of the file | `b0afccf` |
| B24 | P1 | A call that fails inside the tool repeats up to 2,500 characters of its arguments in the result. The call is already in the request. 10 to 1,337 tokens fewer in seven measured cases, section 3.4 | [cdb951a](https://github.com/aistar-au/vexcoder/commit/cdb951a59c7416acaabd79fea0dc55c38bc324f0) |
| B25 | P0 | The model got the first five lines of a result, each cut at 160 characters: of a command, a search, a diff, an error. Of a failed test run it did not see what failed. Of an edit it saw the header of the diff | `7031353`, section 3.5 |
| B26 | P0 | A read that is longer than one result lost its middle, and its first line still named the whole range and the next offset. The model could not know that lines were missing | `46e6ef3`, section 3.5 |
| B27 | P0 | The words of a request decided whether changes were allowed. `Find the two mistakes in the shop folder and correct them. Do not change test_shop.py.` counted as a request that only reads. Every change was refused before the user was asked | `40dbf14`, section 3.6 |
| B28 | P0 | The room promised for a cut call ended with the next request. When the model took another step first, its complete call was cut at the old limit and the pulse failed | `89a8c0a`, `18e698d`, section 3.2 |
| B29 | P0 | One factor turned the local count into tokens of the model, and it could only grow. The tool definitions set it, and the history was counted up to 15 percent too long. History left the prompt early | `9ddc6c2`, section 3.7 |
| B30 | P0 | `write_file` on a file that exists changed nothing and reported `completed` | `3d71415`, section 3.8 |
| B31 | P0 | A call in the answer after the round limit ran, and the model never saw its result | `e757386`, section 3.8 |
| B32 | P0 | A new result that was shortened to fit could not be read again | `b8a8ca4`, section 3.8 |
| B33 | P0 | The note about removed exchanges showed `{` for every command and `done` for a failed one | `b8a8ca4`, section 3.8 |
| B21 | P0 | The local API does not ask the server for its window. It uses 8,192 or `VEX_CONTEXT_TOKENS`. The TUI and headless do ask | **Open**, O5, #495 |
| H1 | P0 | Headless saves no task and restores only its ID | **Open**, O1 |

## 2. Memory and speed on the CPU

### 2.1 What uses memory

With no graphics processor, everything is in the same memory: weights, cache, compute buffers, the system and every other program.

| Model, one slot, `--cache-ram 0` | File | Window | Private | of which second copy | Cache | Compute | Mapped file in memory |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **30B coder, 3B active, 3-bit** | 12,671 | 8,192 | **834** | 0 | 768 | 96 | 11,861 |
| Same | | 16,384 | 1,602 | 0 | 1,536 | 104 | 11,981 |
| Same | | 32,768 | 3,139 | 0 | 3,072 | 120 | 10,465 |
| 20B, mixture of experts, 4-bit | 11,310 | 8,192 | 10,103 | 9,771 | 210 | 104 | 3,479 |
| Same, `--no-repack` | | 8,192 | **333** | 0 | 210 | 104 | 11,327 |
| 8B, all parameters active, 4-bit | 4,789 | 8,192 | 4,446 | 3,200 | 1,152 | 120 | 4,766 |
| Same, `--no-repack` | | 8,192 | 1,214 | 0 | 1,152 | 120 | 4,809 |
| Same | | 32,768 | 7,869 | 3,200 | 4,608 | 144 | 4,782 |

MiB. **Run.** "Private" cannot be reclaimed without swap. The mapped file can be dropped and read again, at the cost of speed.

- **Active parameters are not memory.** The 30B coder computes with 3B parameters per token, but all 30B are read during a session, so all 12.4 GiB must stay in memory.
- **The cache depends on the window and not on the file.** 96 KiB per token for the coder, 144 KiB for the 8B model, 24 KiB for the 20B model. It is allocated at start for the whole window.
- **Which weights are copied depends on their format and the processor.** At the pin the list has 4-bit, 2-bit, 5-bit, 6-bit and 8-bit formats, and no 3-bit format (`ggml/src/ggml-cpu/repack.cpp` L4978-5149).

**What fits.** Keep 4 GiB for the system and small builds and 0.25 GiB for Vexcoder:

`weights + second copy + cache + compute <= 11.75 GiB`

| Case | Need at 8,192 | Result |
| --- | ---: | --- |
| 30B coder, 3-bit | 13.2 GiB | **Too large.** It ran, but read 27 GB from the disk in a session of about 100 seconds |
| 25B pruned coder, 3-bit | About 11.2 GiB | **Fits.** Estimated: 25/30 of the file above. Not measured, because its download host was not reachable |
| 20B, 4-bit, `--no-repack` | 11.4 GiB | Fits |
| 20B, 4-bit, default | 20.9 GiB, of which the mapped 11.0 can be dropped | Runs. 9.9 GiB cannot be reclaimed |

### 2.2 Server start options

Vexcoder does not start the server. The [Mac guide](../docs/src/macos-16gb.md) gives these options:

```text
--device none --no-repack --ctx-size 8192 --parallel 1 --cache-ram 0 --jinja
```

| Option | Why | Without it |
| --- | --- | --- |
| `--device none` | CPU only | `-ngl 0` alone still lets the server send large prompt batches to a graphics processor. `op_offload` is on by default (**Source** · `ggml/src/ggml-backend.cpp` L1436-1443) |
| `--no-repack` | No second copy | See 2.1. The 20B model read prompts at 24 tokens per second with the copy and 23 without. On a processor where the difference is large and memory is free, leave it out |
| `--ctx-size 8192` | Fixes the cache | The window grows until 1 GiB of total memory is left |
| `--parallel 1` | One slot, one full window. `--ctx-size` is the total: measured with 8,192, two slots get 4,096 each and four get 2,048, less than the 3,247 tokens of instructions and tools | Four slots that share one cache. Each reports 8,192, together they have 8,192 |
| `--cache-ram 0` | No copies of old prompts. The slot still reuses the start of its last prompt | Up to 8,192 MiB |

A graphics processor, a CPU with large batches offloaded and a CPU alone are three setups. Record which one a receipt used.

### 2.3 Speed

| Model | Prompt | First read | Prompt speed | Answer speed | Second request |
| --- | ---: | ---: | ---: | ---: | --- |
| 30B coder, 3-bit | 3,764 | 135 s | 28/s | 3.2/s | 3,764 reused, 18 read, 4.6 s |
| Same, newest server kernels | 3,764 | 91 s | 41/s | 5.0/s | 3,764 reused, 18 read, 2.7 s |
| 20B, 4-bit | 3,503 | 149 s | 24/s | 5.3/s | 3,504 reused, 17 read, 2.0 s |
| Same, `--no-repack` | 3,503 | 154 s | 23/s | 4.6/s | 3,504 reused, 17 read, 2.1 s |
| 8B, 4-bit | 3,615 | 185 s | 20/s | 2.8/s | 3,615 reused, 18 read, 3.3 s |

**Run.** The 30B rows include reading weights again from the disk. Reuse decides whether the tool is usable: the same request takes minutes or seconds.

**Ways to stay inside the window.** One scripted session, ten files read one after the other, window 8,192, 0.6B model. Only the token counts carry over to other models.

| Way | Prompt tokens processed | Reused | Removals | What the model still has |
| --- | ---: | ---: | ---: | --- |
| Remove one old result when full | 21,849 | 12,320 | 7 | The newest two or three |
| Remove many at once, down to half | 10,640 | 17,081 | 3 | One to three |
| Remove all old results every round | 10,053 | 6,040 | 9 | Only the newest |
| Smaller results, remove many at once | 6,203 | 21,053 | 1 | Most, shortened |
| **Smaller results, no removal** | **3,683** | 20,831 | 0 | All, shortened |

**Run.** This settles the order in which Vexcoder saves context:

1. Do not send anything twice: tools, results, instructions.
2. Limit each result when it is made. The rest stays readable through `result:N` (REF-04 4.3, open).
3. Never change the start of the prompt.
4. When it is still too long, remove many old results at once (REF-04 4.2). They stay in the store and can be read again.
5. A summary by the model is the last step and only on `/compact`. It costs a full read and an answer.

The 0.6B model made no usable call in this session, so it says nothing about correct calls. Section 8.1 lists that as not known.

### 2.4 How large the window may be

One rule for every host. Vexcoder has no part of it: the server fits the model to the memory, and Vexcoder reads the window that the server reports (`/props`).

`need(C) = W + R + 0.09375 · C + (88 + C / 1024) + 65` MiB, for the 3-bit coder with one slot

W is the file, 12,672 MiB as the server loads it. R is the second copy, 0 with `--no-repack`. The third term is the cache, 96 KiB per token. The fourth is the compute buffer, the last is the rest of the process. Private memory measured at windows of 4,096, 8,192 and 16,384 was 541, 930 to 954 and 1,711 MiB, and the formula is within 3 % of each.

| Window | 8,192 | 16,384 | 32,768 | 65,536 | 131,072 | 262,144 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Need, GiB | 13.28 | 14.04 | 15.56 | 18.59 | 24.65 | 36.77 |

**The usable window is the smallest of four limits.** Each comes from a measurement of the host, not from a table of machines:

| Limit | From | x86 container with 4 threads: machine 16,087 MiB, limit of the container 13,674 MiB |
| --- | --- | ---: |
| Model | Trained length, in the file | 262,144 |
| Memory | `need(C)` against the memory that is left | About 8,900 with nothing kept for other programs. The limit is that of the container. Without it, and with 2 GiB kept, 16 GiB would allow 15,872 (calculated) |
| Backend | The largest window that runs without reading weights again from the disk | 8,192 did, 16,384 did not. Nothing between was tried |
| Time | A full first read in two minutes | 4,300 |

- **16,384 needs 14,377 MiB, more than this container has.** The server starts, but with real code as the prompt it read 7,537 MiB from the disk, against 197 MiB at 8,192. The speed was the same. It is slow for another reason: the first read of 15,800 tokens took 824 s.
- **Time is the second limit, before memory on larger hosts.** Reading gets slower with length: 51 to 59 tokens per second at 1,000 tokens, 39 to 40 at 4,000, 28 to 30 at 6,000. Writing goes from about 8 to 2.7.
- **Keep the start of the prompt.** A round with 300 new tokens costs 14 to 16 s of reading. Removing 1,000 tokens near the start costs 128 to 137 s, because everything after them is read again.
- **To let the server decide:** leave out `--ctx-size`, keep `--no-repack` and `--cache-ram 0`, and give `--fit-target` the memory that must stay free, plus what other programs already use, plus what a container limit takes from the total. The server fits against the total memory of the machine and sees neither of the last two. Here it chose 24,320 by itself, which needs 15,063 MiB. Then look for `unable to fit` in its log: it starts even when the fit failed (**Source**, pin `b73db588` · `common/fit.cpp` L443-453, L1034-1036).
- **No upstream rule** names a share of the memory, such as 80 %, for a CPU. Use the need in MiB and a reserve in MiB.

**Only calculated, never run:** hosts with 32, 64 and 128 GiB, windows above 16,384, and every graphics processor. With 4 GiB kept free the memory alone allows 167,168 tokens on 32 GiB, and the trained length from 64 GiB on. The often used steps 8K, 16K, 32K for 16, 32 and 64 GB therefore do not follow from the memory of this model. If they are right, they are limits of time, and those depend on the processor.

## 3. The budget (P08a)

One rule before every request, the first one included: **`prompt + output + margin <= window`**. [ModelBudget::resolve](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/runtime/token_budget.rs#L21) is the only place that decides it, and [admit_request](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/admission.rs#L35) the only place that shortens history.

| Value | Rule |
| --- | --- |
| Window | What the server reports for **one request**. The pinned server reports it per slot, so it is not divided again, and the size the model was trained with is not used |
| `VEX_CONTEXT_TOKENS` | The window when the server reports none. Otherwise the smaller of the two |
| No report, no setting | 8,192 for a local server, 131,072 for others |
| Output that is always kept free | The smaller of what the profile asks for and an eighth of the window, at least 256. Reasoning, calls and answer share it, because the server has one limit for the three |
| Margin | A sixteenth of the window |
| Output limit that is sent | All free room, up to what the profile asks for |
| Local count | The local tokenizer, corrected by the count that the server returns. The factor only grows, so the limit does not move back and forth. On the chat route the server gives the count only when the request has `stream_options.include_usage` |

| Window | Kept for the answer | Longest prompt |
| ---: | ---: | ---: |
| 4,096 | 512 | 3,328 |
| 8,192 | 1,024 | 6,656 |
| 16,384 | 2,048 | 13,312 |
| 32,768 | 4,096 | 26,624 |
| 65,536 | 4,096 | 57,344 |
| 131,072 | 4,096 | 118,784 |

Calculated, for a profile that asks for 4,096.

**Scaling up is automatic.** The user starts the server with a larger window, or leaves its size to the server. Vexcoder reads the size and uses it. Host memory is not read, and CPU only, offload to a graphics processor and unified memory take the same path. After a switch of the model or its address the old size is forgotten and a local server is asked again before the next request.

**What a cut does.** Only when the rule fails, whole finished exchanges go, the oldest first, until half of the free room is free again. So cuts are rare, and between two cuts the server reads only what is new.

| Part of the prompt | On a cut |
| --- | --- |
| System text and tools | Stay, byte for byte |
| The question of the pulse | Stays complete |
| The newest exchange | Stays. New results are shortened if nothing else helps |
| A call and its result | Go together or stay together |
| A write, a command, an unknown outcome | One line of it stays with the question |
| A read of this pulse | One line stays, the newest twelve at most. The model may read again: it gets the content, and it is no repeat |
| The task document | Is never cut |

If it still does not fit, nothing is sent. The pulse ends as `failed` with `context_too_small` and all numbers. A prompt that the server refused is never sent again. Removing context never changes the state of the task.

**Why the limit of 14 messages had to go.** **Run**, P00 with the 3-bit coder on the CPU, window 8,192, one question:

| Request | Prompt | Reused | Read | Lost | Reading, s | Generated | Generating, s | Left | Ended |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 1 | 4,709 | 0, 0.0% | 4,709 | - | 116.5 | 49 | 13.0 | 3,435 | by the model |
| 2 | 4,814 | 4,745, 98.6% | 69 | 12 | 3.8 | 38 | 10.2 | 3,341 | by the model |
| 3 | 5,587 | 4,828, 86.4% | 759 | 23 | 30.5 | 51 | 14.3 | 2,555 | by the model |
| 4 | 6,392 | 5,613, 87.8% | 779 | 24 | 38.3 | 45 | 16.9 | 1,756 | by the model |
| 5 | 6,496 | 6,436, 99.1% | 60 | 0 | 13.4 | 31 | 11.0 | 1,666 | by the model |
| 6 | 6,580 | 6,526, 99.2% | 54 | 0 | 13.9 | 35 | 13.6 | 1,578 | by the model |
| 7 | 6,674 | 6,614, 99.1% | 60 | 0 | 13.9 | 50 | 17.8 | 1,469 | by the model |
| 8 | 7,387 | 4,691, 63.5% | 2,696 | 2,032 | 120.8 | 61 | 21.5 | 745 | by the model |
| 9 | 8,126 | 4,693, 57.8% | 3,433 | 2,754 | 153.1 | 41 | 15.1 | 26 | by the model |
| 10 | 7,453 | 4,693, 63.0% | 2,760 | 3,473 | 124.7 | 31 | 15.0 | 709 | by the model |
| 11 | 6,873 | 4,695, 68.3% | 2,178 | 2,788 | 111.8 | 33 | 14.2 | 1,287 | by the model |
| 12 | 6,849 | 4,696, 68.6% | 2,153 | 2,209 | 104.2 | 31 | 12.4 | 1,313 | by the model |

"Lost" are tokens that the server had read and has to read again. Requests 5 to 7 only grow and reuse 99 percent. Request 8 is the first with more than 14 messages. [The message limit](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L15) drops the oldest exchange, and reuse ends where the history begins. The next request drops again. So the growth explains about 670 tokens and the drop explains the rest.

The prompt also grew, so the share alone proves nothing. The column "Lost" separates the two. This compares small cuts with no cut. It does not prove that one half is the best value. Request 9 ended at 8,166 of 8,192 tokens. The table is made from the server log by [requests.py](../tests/fixtures/runtime_contract/inference/requests.py), which is a research tool and no part of the program.

### 3.1 Live runs

**Live runs.** One question, `Read Cargo.toml and tell me the package name.`, same model file, server, window of 8,192 and settings. The answer is in line 283 of the file. [Records](../tests/fixtures/runtime_contract/inference/README.md).

| | A: P00, chat-compat | B: patch, chat-compat | C: patch, messages-v1 |
| --- | ---: | ---: | ---: |
| Time | 17 min 0 s | 12 min 57 s | 7 min 36 s |
| Requests | 12 | 11 | 7 |
| Tokens read after the first request | 15,001 | 8,211 | 3,322 |
| Time for reading and generating | 845 s and 175 s | 557 s and 220 s | 332 s and 124 s |
| Cuts by the 14-message limit | 5 | 4 | 0 |
| Smallest room left before an answer, after it | 66, 26 | 1,181, 1,151 | **29, 1** |
| Peak memory of the server | 13,313 MiB | 13,519 MiB | 13,514 MiB |
| Question in the prompt until the end | **No**, gone after request 7 | Yes | Yes |
| Answer | **None** | Correct, but it stops before a code block | None |
| Status | **`Completed`** | `Completed` | `Failed`, correct: the window was full and the cut call did not run |

One run each, at temperature 0.25. The runs fit the corrections and do not prove them. The cases over HTTP prove them. Run C shows that native calls work over the second protocol, and that B14 alone is enough to lose a task. The end of B looks like the stop text of G6, which D3 removes; the server log does not name the stop, so this is not proven.

**Fixed history against the budget. Seeds 1 to 3 are finished, seeds 4 and 5 are not run.** Both protocols, the same question, model, server options and files. Every run is in [`matrix.json`](../tests/fixtures/runtime_contract/inference/matrix.json), wrong and failed ones included.

| Program | Source | Program SHA-256 |
| --- | --- | --- |
| Fixed history | `3555bca` with `ab3699a`, `4e6b684` and `765f203`. All fixes to that point, but the old limit of 14 messages | `70aa3bd2…` |
| Budget | `765f203` | `d935c646…` |

In `src` and `models` the two differ by the lines of the two P08a commits and nothing else. Neither has the identity fix, D4 or P08b.

| Protocol, seed | Requests | Prompt tokens processed after the initial request | | Time | | Correct |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| | Fixed / budget | Fixed | Budget | Fixed | Budget | Fixed / budget |
| chat-compat, 1 | 5 / 5 | 2,073 | 2,073 | 370 s | 325 s | yes / yes |
| chat-compat, 2 | 12 / 12 | 10,134 | 4,316 | 731 s | 516 s | yes / yes |
| chat-compat, 3 | 14 / 13 | 5,159 | 7,686 | 585 s | 780 s | **no** / **no** |
| messages-v1, 1 | 5 / 5 | 2,073 | 2,189 | 328 s | 315 s | yes / yes |
| messages-v1, 2 | 12 / 9 | 10,134 | 5,086 | 758 s | 474 s | yes / **no** |
| messages-v1, 3 | 14 / 13 | 5,159 | 8,625 | 575 s | 1,280 s ¹ | **no** / **no** |

| Median and range of a group | Fixed, chat | Budget, chat | Fixed, messages | Budget, messages |
| --- | ---: | ---: | ---: | ---: |
| Requests | 12 (5 to 14) | 12 (5 to 13) | 12 (5 to 14) | 9 (5 to 13) |
| Prompt tokens processed after the initial request | 5,159 (2,073 to 10,134) | 4,316 (2,073 to 7,686) | 5,159 (2,073 to 10,134) | 5,086 (2,189 to 8,625) |
| Breaks of the stored prompt | 7 (2 to 8) | 6 (2 to 7) | 7 (2 to 8) | 8 (2 to 9) |
| Largest prompt | 7,460 (6,933 to 8,232) | 7,429 (6,933 to 7,549) | 7,460 (6,933 to 8,232) | 6,414 (6,408 to 6,446) |
| Smallest room for an answer | 732 (-40 to 1,259) | 763 (643 to 1,259) | 732 (-40 to 1,259) | 1,778 (1,746 to 1,784) |
| Peak memory, MiB | 13,479 (13,041 to 13,491) | 13,451 (13,350 to 13,472) | 13,446 (13,445 to 13,489) | 13,501 (13,464 to 13,508) |
| Time, s | 585 (370 to 731) | 516 (325 to 780) | 575 (328 to 758) | 474 (315 to 1,280) |

¹ A checksum of 17 GB of files ran on the machine during this run. Its time is not valid and its peak memory is doubtful. Token counts, answer and end are valid: the kernel stopped no program for lack of memory.

"Prompt tokens processed after the initial request" counts every token that the server processed from the second request on. That is new text, such as a new part of a file, and text that it had processed before.

**What this shows.**

- **Correct answers: fixed history 4 of 6, budget 3 of 6.** The budget as tested is not better. Seed 3 is wrong in all four runs.
- Three wrong answers ended with exit 0 and `Completed`. These two values say that the pulse ended in order. They do not say that the answer is right.
- The two failures of the budget are both on messages-v1 and both reported as failures: the loop guard stopped seed 2, and the model repeated itself up to the output limit in seed 3.
- Prompt tokens processed after the initial request have no clear direction: less with the budget for seed 2, more for seed 3.
- The budget kept its limit on messages-v1 only: largest prompt 6,446 of 6,656. On chat-compat it reached 7,549, because that route never got the token counts of the server (B20). So the chat runs do not test the policy as specified.
- Fixed history sent one prompt of 8,232 tokens to a window of 8,192. The server refused it, and the retry lost nearly all history.

These runs found B18, B19, B20, B22 and B23. P08b (`5aed2b8`) and P08c (`b0afccf`) fix them. No run in this table contains it, so 7 of 12 is not the correctness of the current program.

**Limits.** Three seeds are too few for a rate. One question that only reads, a fresh server for each run, a virtual x86 machine and not the Mac. Disk reads were not measured. Between runs 9 and 10 the runs were paused to compile P08b. Headless `exec` was used, so the local API is not part of it.

**Seed 3.** The cause is known for the budget on chat-compat: the line with the name never reached the model. The fixed history was right when it was run again, so its wrong answer was not caught in a recording. Section 3.3.

**The failed run, again with P08b.** messages-v1 seed 2 with the program of `5aed2b8`, every request recorded: correct, 7 requests, 369 s. The question named the reads that had left the prompt. One run, and not a part of the table.

**Two recorded runs through the local API** with the program of `5aed2b8`, one for each protocol: read a file, change one value, read it again, answer from the file. Both are correct in 4 requests and 3 calls, and every check of the records passes. They show that a real model works with the contract, not how often it succeeds. [Records and their limits](../tests/fixtures/runtime_contract/inference/live/README.md).

**Whole tasks before and after the corrections.** Eight tasks through the local API with the 3-bit coder, window 8,192, same server options and recorder. `cf25281` is the program before B25 to B33, `3d71415` the one after. A run passes only if every row of the check is ok and the hard part really happened. Two judges, one in Python and one in Rust, read every record and agree on all of them. The Python judge was corrected twice on the way: it took a refused test call for a test run, and it named one cause where a check had two. [Tasks and records](../tests/fixtures/runtime_contract/inference/live/README.md).

**`3d71415`: 45 of 48 runs pass**, eight tasks with three seeds on two protocols. `edit`, `broken`, `cut`, `same`, `correct` and `reread` pass each time, `fix` 5 of 6, `survey` 4 of 6.

| Scene, seed | Result, chat / messages | Requests | Largest prompt | Prompt tokens read | Time |
| --- | --- | ---: | ---: | ---: | ---: |
| `edit`, 1 | pass / pass | 4 / 4 | 3,755 / 3,755 | 3,648 / 3,648 | 174 s / 176 s |
| `edit`, 2 | pass / pass | 4 / 4 | 3,755 / 3,755 | 3,648 / 3,648 | 206 s / 161 s |
| `edit`, 3 | pass / pass | 4 / 4 | 3,755 / 3,755 | 3,648 / 3,648 | 189 s / 176 s |
| `broken`, 1 | pass / pass | 6 / 6 | 3,920 / 3,920 | 3,769 / 3,769 | 203 s / 183 s |
| `broken`, 2 | pass / pass | 6 / 6 | 3,902 / 3,902 | 3,712 / 3,712 | 191 s / 213 s |
| `broken`, 3 | pass / pass | 6 / 6 | 3,901 / 3,901 | 3,712 / 3,712 | 227 s / 237 s |
| `cut`, 1 | pass / pass | 6 / 5 | 4,818 / 4,777 | 4,673 / 4,628 | 775 s / 748 s |
| `cut`, 2 | pass / pass | 6 / 4 | 4,895 / 4,635 | 4,680 / 4,536 | 816 s / 648 s |
| `cut`, 3 | pass / pass | 4 / 6 | 4,635 / 4,863 | 4,536 / 4,673 | 619 s / 724 s |
| `same`, 1 | pass / pass | 8 / 8 | 4,092 / 4,092 | 3,875 / 3,875 | 216 s / 213 s |
| `same`, 2 | pass / pass | 9 / 9 | 4,273 / 4,273 | 3,986 / 3,986 | 260 s / 297 s |
| `same`, 3 | pass / pass | 8 / 8 | 4,128 / 4,128 | 3,875 / 3,875 | 261 s / 200 s |
| `fix`, 1 | pass / pass | 9 / 9 | 6,423 / 6,423 | 5,900 / 5,900 | 414 s / 368 s |
| `fix`, 2 | pass / pass | 9 / 9 | 6,385 / 6,385 | 5,889 / 5,889 | 494 s / 482 s |
| `fix`, 3 | pass / **fail**: admission, inference | 13 / 13 | 6,331 / 6,324 | 9,686 / 10,510 | 808 s / 836 s |
| `correct`, 1 | pass / pass | 11 / 11 | 6,297 / 6,297 | 8,103 / 8,040 | 582 s / 527 s |
| `correct`, 2 | pass / pass | 11 / 11 | 6,273 / 6,273 | 8,077 / 8,021 | 697 s / 656 s |
| `correct`, 3 | pass / pass | 10 / 10 | 6,188 / 6,188 | 7,990 / 7,990 | 587 s / 622 s |
| `reread`, 1 | pass / pass | 5 / 5 | 6,024 / 6,024 | 8,636 / 8,636 | 389 s / 369 s |
| `reread`, 2 | pass / pass | 5 / 5 | 6,021 / 6,021 | 8,636 / 8,636 | 392 s / 420 s |
| `reread`, 3 | pass / pass | 5 / 5 | 6,023 / 6,023 | 8,636 / 8,636 | 395 s / 374 s |
| `survey`, 1 | pass / pass | 8 / 8 | 6,242 / 6,242 | 7,878 / 7,878 | 433 s / 428 s |
| `survey`, 2 | pass / pass | 13 / 13 | 6,283 / 6,283 | 11,512 / 11,512 | 660 s / 724 s |
| `survey`, 3 | **fail**: context / **fail**: context | 13 / 13 | 6,304 / 6,304 | 12,760 / 12,760 | 815 s / 761 s |

**`cf25281`, the same tasks and seeds where run.** All eight runs of `fix` and `correct` fail. `3d71415` passes these eight.

| Scene, seed | Result, chat / messages | Requests | Largest prompt | Prompt tokens read | Time |
| --- | --- | ---: | ---: | ---: | ---: |
| `cut`, 1 | pass / pass | 5 / 5 | 4,774 / 4,792 | 4,639 / 4,639 | 670 s / 701 s |
| `fix`, 1 | **fail**: result delivery / **fail**: result delivery | 13 / 13 | 5,373 / 5,722 | 8,150 / 8,902 | 411 s / 636 s |
| `fix`, 2 | **fail**: result delivery / not run | 11 / not run | 5,529 / not run | 6,861 / not run | 615 s / not run |
| `fix`, 3 | **fail**: inference, result delivery / not run | 13 / not run | 5,625 / not run | 8,643 / not run | 698 s / not run |
| `correct`, 1 | **fail**: admission, inference / **fail**: admission, inference | 13 / 13 | 5,637 / 5,637 | 8,662 / 8,662 | 564 s / 559 s |
| `correct`, 2 | **fail**: admission, inference / not run | 13 / not run | 5,640 / not run | 8,731 / not run | 556 s / not run |
| `correct`, 3 | **fail**: admission, inference / not run | 13 / not run | 5,652 / not run | 10,467 / not run | 806 s / not run |
| `reread`, 1 | pass / not run | 5 / not run | 6,026 / not run | 8,636 / not run | 357 s / not run |
| `survey`, 1 | pass / pass | 13 / 13 | 5,765 / 5,765 | 9,629 / 9,629 | 659 s / 645 s |

"Prompt tokens read" is the sum over all requests of what the server had to read, without the part that it still had. The cause names are those of the check.

**The three failures of `3d71415`.** All with seed 3.

- **`fix`, messages-v1: the limit of 12 rounds.** Both changes were right, made in rounds 11 and 12. The limit refused the test run after them, so the task was not proven. The same task failed the same way on a second machine.
- **`survey`, both protocols: context.** The lines with the answer were in the prompt at request 9 and had left it at request 11. The model did not find them again. Section 3.8 has both cases and what is open. 

**12 against 24 rounds.** Five runs of `3d71415` with 12 rounds failed: the three above, and `survey`, seed 5, on both protocols. Each was run again with `VEX_MAX_TOOL_ROUNDS=24` as an exact pair: same program, seed and folder path, and the messages of requests 1 to 12 are equal. So only the limit differs. **All five pass with 24.**

| Pair | 12 rounds | 24 rounds | Rounds used |
| --- | --- | --- | ---: |
| `fix`, 3, messages-v1 | **fail**, 836 s | pass, 947 s | 13 |
| `survey`, 3, chat-compat | **fail**, 815 s | pass, 1,121 s | 17 |
| `survey`, 3, messages-v1 | **fail**, 761 s | pass, 1,088 s | 17 |
| `survey`, 5, chat-compat | **fail**, 733 s | pass, 897 s | 17 |
| `survey`, 5, messages-v1 | **fail**, 708 s | pass, 945 s | 17 |
| `survey`, 4, chat-compat | pass, 584 s | pass, 686 s | 14 |
| `survey`, 4, messages-v1 | pass, 495 s | pass, 670 s | 14 |

`survey`, 3, chat-compat ran on two machines, so its folder path differs, but no path is in its prompt. More rounds do not keep the evidence in the prompt. In `survey` the model reads again what a cut had removed, and that takes the time. `fix` and `correct`, seeds 4 and 5, pass with 9 or 10 rounds on both protocols, so 24 could change nothing there. With all recorded seeds, `3d71415` passes **68 of 73** runs with the limit of 12 rounds, which was the default then. The [review guide](../tests/fixtures/runtime_contract/inference/live/REVIEW.md) names every record and how to check it.

**What this shows.**

- **The corrections decide the coding task.** With `cf25281` the model saw 5 of the 38 lines of the failing test run and changed nothing (`fix`, B25). In `correct` the change and the test run were refused as `appears read-only`, without asking the user (B27).
- **The other tasks do not tell the programs apart.** `cut`, `reread` and `survey` pass with both where both ran, and so do earlier runs of `edit` and `broken`. `same` was not run with `cf25281`. The tests over HTTP show those corrections, not these runs.
- **B29 and B32** had no visible effect on a result here. B30 was never reached: the model did not overwrite a file. B31 was reached once, in the failed run of `fix`: the call after the limit did not run and the record says why. The corrected note of B33 was used in `fix`, seed 3.

**Limits.**

- Two protocols are not two tries. Within one seed the model mostly made the same calls on both. So these are about as many independent tries as there are seeds.
- Three seeds show that the tasks can be done, not how often. `reread` made the same calls with each seed.
- The name of the work folder is in the output of a failed test. Another name is enough for other calls, so an exact pair needs the same path.
- The tasks are small: four files at most to change or read, one failing test. Longer work at 8,192 is not shown.
- The check does not read every sentence. In `fix`, seed 3, the final text describes one mistake the wrong way round, while the change is right.
- `3d71415` is not the final program. It has two tool paths, which REF-05 4 brings together, and not the correction `18e698d`.

### 3.2 A call that is cut (D4)

The stop reason decides, never the presence of a call. A cut call never starts, so asking for it once more repeats nothing. [record_cut_calls](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/cut_call.rs#L52)

| Case | Do |
| --- | --- |
| **First cut call of a pulse** | The document marks it `cancelled` and gets the line `[cut call] <tool> was cut at N tokens and did not run.` The call has **no result**, so no surface can show a failed command, a changed file or an unknown outcome. The pulse goes on. The model may answer with twice the limit until the tool that was cut is called again and the call is complete (B28). Old exchanges are removed only if that room is missing, and never more than half of the window is asked for |
| The model is told, when it has more room | `Your tool call was cut at 1024 tokens and did not run. You now have 2048 tokens. Send the complete call again.` |
| When it has not | `Send a smaller one.` For `write_file` with a number of lines, and the rest with `edit_file` |
| **Second cut call** | The pulse ends as `failed` with `incomplete_tool_call` and both limits |
| **The user cancels before the second answer** | No further request. Earlier results stay (P00) |
| **The second call has wrong arguments** | Refused by the argument check like any other call |
| **Cut text without a call, or a lost connection** | Not a cut call, no second request. The text stays. The pulse ends as `failed`. The user can write `continue` |
| `VEX_MAX_TOKENS` is set, or the server is not local | The limit does not grow |

**Run**, 3-bit coder, the same request for a file with 50 states, output limit 500 tokens: the call was cut. Asked for smaller parts, it was cut again. Asked for the whole call with more room, it came complete: valid JSON, 108 lines, 1,074 tokens, 496 of the prompt tokens reused. So more room comes first and smaller parts second.

**Run**, live, `cf25281`, chat-compat, seed 1, output limit 800 tokens, the same file with 50 states. The call was cut and the model was told `You now have 1600 tokens`. It used that answer for another step, `mkdir -p data`. The next answers had 800 tokens again, the complete call was cut again, and the pulse ended as `failed`. Limits of the seven requests: 800, 800, 800, 800, **1,600**, 800, 800. Nothing ran from the cut calls and no file was changed. The cause is the runtime: it took the room back before the call was complete (B28).

**The same scene with a corrected recorder**, `cf25281`, seed 1: right on both protocols, 5 requests each, limits 800, 800, 800, 1,600, 800. The first recorder had refused the harmless `mkdir`, and here the model sent the call again at once. So the defect needs a step in between, and one live pair cannot show the correction. The test over HTTP does.

| | `cf25281` | Corrected |
| --- | --- | --- |
| Room after a cut | The next request only | Every request until the same tool is called and the call is complete. A call that is refused for its arguments is not complete, so the room stays |
| Limit of it | Twice the limit that cut the call, and what the window has room for | The same. It is not doubled again |
| Recoveries in one pulse | One | One |
| After the complete call, and in the next pulse | The ordinary limit | The ordinary limit |

[CutCall::wanted_output](https://github.com/aistar-au/vexcoder/blob/d900881e3bf61f0a76329918b83193bd846dc9d2/src/state/conversation/cut_call.rs#L23) is the one place. Test, over HTTP on both protocols: `the_room_for_a_cut_call_stays_until_the_call_is_complete`. It fails with `cf25281`.

A half-written call cannot be continued. The server refuses to continue an answer that has calls (**Source** · `tools/server/server-common.cpp` L1669-1674).

### 3.3 Parts of a file (P08c, REF-04 S9)

**Run.** The case chat-compat, seed 3, was repeated with every request recorded. The answer is in line 283 of 420.

| Program, protocol | Lines that reached the model | Line 283 | Requests | Largest prompt | Prompt tokens processed after the initial request | Time | Answer |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| Fixed history, chat-compat | 1 to 149, 200 to 399 | yes | 14 | 7,667 | 7,688 | 728 s | right |
| `765f203`, chat-compat | 1 to 149 | **never** | 13 | 7,429 | 7,686 | 812 s | **wrong** |
| `5aed2b8`, chat-compat | 1 to 149, 280 to 289 | yes | 13 | 6,525 | 6,385 | 582 s | right |
| `b0afccf`, chat-compat | 1 to 200, 280 to 309 | yes | 10 | 6,433 | 5,316 | 523 s | right |
| `b0afccf`, messages-v1 | 1 to 200, 280 to 309 | yes | 10 | 6,433 | 5,316 | 519 s | right |

[Every request of these runs](../tests/fixtures/runtime_contract/inference/replays.json), reduced to its token counts, parts, calls and text. A person read the answers.

The program of `765f203` told the model three things that were false. A read without `limit` returns all remaining lines. The read had 51 lines. The content had changed, when the model read the next part. After line 149 the model looked for "a separate Cargo.toml".

| | Before | `b0afccf` |
| --- | --- | --- |
| [read_file](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/tools/operator/file_ops.rs#L52) | `(showing lines 1-50 of 420)` | `(showing lines 1-50 of 420, next offset 51)`. The last part has no next offset |
| [format_tool_result_for_history](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/history.rs#L127) | Compares by path. Counts the lines of the part and its first line | Compares path and range. `Read Cargo.toml lines 1-50 of 420: ..., 50 lines` |
| [Description of read_file](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/api/client/tools.rs#L44) | "Omit to read all remaining lines" | A long file comes in parts, with range, length and next offset. No number of lines, because `VEX_READ_FILE_MAX_LINES` sets it |

- **Stays as it was:** reads are bounded. A part that is unchanged and still in the prompt is not sent again. A part that left the prompt is sent again (B19). The argument check, permission, calls and events are not touched.
- **Tests, each fails without the change:** `next_offset_of_each_part_leads_to_every_line_of_a_long_file`, `a_part_is_compared_with_the_same_part_only`, `description_of_read_file_promises_no_whole_file`.
- **Cost:** the tool list is 1,720 tokens of the model, before 1,714. It is 36 percent of the first prompt.
- **On every surface:** `read_parts.py` runs the program over HTTP, once for each protocol. The events `transcript_block_start` and `tool_call_completed` of the local API and the prompt of the model have the same range and next offset. It fails with `5aed2b8`.
- **The seed does not make a live run repeat.** The fixed-history program was wrong in 3.1 and right here, with the same seed. The prompts of both runs have the same length up to request 9 and then differ. The program of `765f203` did repeat its wrong answer word for word. So one right run does not prove that a change caused it. The tests with fixed input prove that the texts are now true. The live runs show that the line arrived.
- **What the live runs do not show:** the two runs of `b0afccf` are equal in every token count. So they are one sample of the model's behavior, and a check of both protocols. One question that only reads says nothing about editing. The messages-v1 runs of seed 3 in 3.1 were not traced, and `5aed2b8` was not run there.


### 3.4 Arguments of a call that did not succeed (P08d)

**Read in the source and measured over HTTP** with `b0afccf`, the program before the change, the same on both protocols. Three places can hold the arguments:

| Place | What it holds |
| --- | --- |
| Task document | The complete arguments and the plain error text |
| The call in the next request | The complete arguments. The protocol needs the call and its result as a pair with one ID |
| The result in the next request | Depends on who refused, see below |

| Refused or failed | Arguments | Result | Lines of the arguments in the result |
| --- | ---: | ---: | ---: |
| By the schema, [check_arguments](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/tools/arguments.rs#L57): unknown field | 5,710 characters | 84 characters | 0 |
| By the schema: the large field has the wrong type | 6,309 | 62 | 0 |
| By the tool: `write_file` with 600 lines, limit 500 | 11,409 | 2,500 | 72 |
| By the tool: `edit_file`, the old text is not in the file | 2,287 | 2,500 | 73 |

- **A refusal by the schema has no copy.** The value is masked in the error, and [emit_tool_error](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/send_message.rs#L847) adds only the error. Nothing to change.
- **A failure inside the tool had one (B24).** [format_tool_error_for_model_context](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/history.rs#L347) put a preview of the arguments before the error. For a native call the same request already has the call. When a pulse is interrupted, [abandon_pulse](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/state.rs#L411) sends the plain error from the task document, without a copy.
- **Built in P08d, `cdb951a`:** in a native round the preview is left out. The error, the next step, the ID and the error flag stay, and the task document is unchanged. Admission, the assembly of arguments and the budget are not touched. A call that was written as text keeps the preview, because its history has only a shortened line without an ID.
- **Nothing else read the preview:** the history is sent to the model and counted. The TUI, headless and the local API take the plain error from the task document. The line about a removed call uses the call and the first line of the result.
- **How large can it get?** The answer limit bounds what a model can send: 1,024 tokens in a window of 8,192, and 2,048 after one cut. The program itself refuses more than 1 MiB for one call, see the next table.
- **Repeated refusals:** the same refused call ends the pulse after the fourth time. Four different ones do not end it, until the limit of rounds. The bound for each refused call is being built on its own branch.
- **Not different by protocol.** A difference of factor 2 in the budget came from the test server: its messages-v1 stream reported 1 input token. With true numbers both protocols decide the same for arguments of 100, 150, 400 and 900 KiB. The test server is corrected, and all suites pass with it.

Tokens, counted with the tokenizer and the template of the 30B model. Each row is the request after one failed call:

| Failed call | Arguments in the call | Preview in the result | Error and next step | Whole request before | After |
| --- | ---: | ---: | ---: | ---: | ---: |
| `edit_file`, 3 lines, old text not found | 78 | 36 | 77 | 3,472 | 3,436 |
| `edit_file`, 10 lines, old text not found | 281 | 255 | 120 | 3,937 | 3,682 |
| `edit_file`, 30 lines, old text not found | 687 | 499 | 121 | 4,588 | 4,089 |
| `edit_file`, 60 lines, more than the tool accepts | 1,219 | 544 | 72 | 5,116 | 4,572 |
| `write_file`, 600 short lines, limit 500 | 2,308 | 1,337 | 72 | 6,998 | 5,661 |
| `read_file`, no such file | 12 | 10 | 35 | 3,337 | 3,327 |
| `run_command`, no such program | 23 | 26 | 17 | 3,347 | 3,321 |

None of the seven calls changed a file: a passing case here means that the failure was reported correctly, not that the tool did its work. The case with 60 lines is a refusal by the tool. Three limits must not be confused:

| Limit | Where | Value | What happens |
| --- | --- | --- | --- |
| One text of `edit_file` | [ToolOperator::edit_file](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/tools/operator/file_ops.rs#L137), `MAX_EDIT_SNIPPET_CHARS` and `MAX_EDIT_SNIPPET_LINES`. Constants, no setting | 2,000 characters or 80 lines, for the old and the new text each | It returns `Err` before it writes. The call gets `ToolStatus::Error`, its result `is_error: true`, and the pulse goes on. `tests/tool_operator_tests.rs` checks the refusal |
| The window | [admit_request](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/admission.rs#L35) | The window without the margin and the room for the answer | `context_too_small`. The request is not sent and the pulse fails |
| Arguments of one call | `MAX_ARGUMENT_BYTES` in [ArgumentText::push](https://github.com/aistar-au/vexcoder/blob/50961d1631fe24d235957fcfd6d877ba65c918a7/src/runtime/json_handoff/tool_calls.rs#L61) | 1,048,576 bytes of JSON text, section 4.2 | `tool_arguments_too_large`. Nothing runs and the pulse fails. It protects the memory while the call arrives. It does not say that the arguments fit the window |

The regression test is `plan_08_a_failed_call_repeats_no_arguments`, the counts are in `results-p08d.txt`.

The whole request is smaller by exactly the preview. The `write_file` row has a window of 32,768, the others 8,192. For `edit_file` the error itself quotes the first lines of the text that was not found. That part stays, because it says what did not match.

### 3.5 What a result tells the model (B25, B26)

A tool can do the right thing while the model does not learn what it did. The next request is the only evidence for that. An event of the local API is none, because it has the whole output.

**Run** over HTTP with a scripted model server, the same on both protocols. "Needed" are the lines that the next step depends on, for example the assertion that failed:

| Call | Needed lines | In the event | In the next request, `cf25281` | Corrected |
| --- | ---: | ---: | ---: | ---: |
| A command that prints 41 lines and succeeds | 1, the last | 1 | **0** | 1 |
| A command that fails, 48 lines | 1, the last | 1 | **0** | 1 |
| A search with 20 matches | 20 | 20 | **5** | 20 |
| A Git diff with one changed line | 2 | 2 | **0** | 2 |
| A file of 40 lines, read once | The next offset must fit | 40 | Lines 16 to 23 are missing and nothing says so | Lines 1 to 29, `next offset 30` |

| | `cf25281` | Corrected |
| --- | --- | --- |
| Result of a command, a search, a Git tool, an error | First five lines, each cut at 160 characters, and `... (27 more lines)` | The output as it is |
| Read that is longer than one result | 2,500 characters with the middle removed. The first line still said `(showing lines 1-50 of 120, next offset 51)`, so the model could not know that lines 12 to 38 never came | Ends at the last whole line that fits. The first line names that line and the next offset |
| Lines of a read that [edit_file](https://github.com/aistar-au/vexcoder/blob/d900881e3bf61f0a76329918b83193bd846dc9d2/src/state/conversation/history.rs#L129) may use as the place of a change | The lines that were asked for | The lines that were shown |

- **No output limit was removed and none was added.** One result still has at most 2,500 characters with a local server (`VEX_MAX_TOOL_RESULT_HISTORY_CHARS`), and [admit_request](https://github.com/aistar-au/vexcoder/blob/d900881e3bf61f0a76329918b83193bd846dc9d2/src/state/conversation/admission.rs#L39) still decides what fits the window. Only the second, smaller limit of five lines is gone.
- **A command that prints more** loses the middle and keeps the start and the end, with `...[N chars omitted]...` between them. The end has the summary of a test run.
- **Not read from the records of the model:** none of the recorded live runs up to `cf25281` hit B26, and the preview was long enough in them. The live run of scene `fix` in 3.1 shows B25.
- **Known limits.** One line that is longer than a result is cut where the model sees it, and an offset cannot reach the rest of it. When the newest results alone do not fit the window, [shorten_new_results](https://github.com/aistar-au/vexcoder/blob/d900881e3bf61f0a76329918b83193bd846dc9d2/src/state/conversation/admission.rs#L157) can still cut the middle of a read. No recorded run up to `cf25281` did that. The model can read the part again (B32).
- **Tests, each fails with `cf25281`:** `the_next_request_says_what_a_result_says` (HTTP, both protocols), `next_offset_of_each_part_leads_to_every_line_of_a_long_file`, `the_text_around_a_read_fits_into_its_reserve`.

### 3.6 Who decides about a change (B27)

`cf25281` compared the words of the request with two lists before it asked the user. A word like `show`, `list` or `count`, or the words `do not change`, made it a request that only reads, unless a word of the other list was there. `correct`, `change` and `replace` were in no list. `find` was in none either, so it did not cause the refusal. Then every tool that changes something was refused with a text that the model could not act on.

The test tries one edit for each wording, with "yes" and with "no" from the user, on both protocols. The column `cf25281` is the removed rule applied to the wording:

| Request | `cf25281` | Corrected |
| --- | --- | --- |
| `Find the two mistakes` · `Find and correct the mistakes` · `Review the implementation and fix defects` | The user is asked | The user is asked |
| `Find the mistakes without modifying files` | The user is asked | The user is asked |
| `Find the two mistakes and correct them. Do not change the tests.` | **Refused**, not asked | The user is asked |
| `Change the count in settings.toml to 5` | **Refused**, not asked | The user is asked |
| `Replace the list with a set and show me the result` | **Refused**, not asked | The user is asked |

- **The rule protected nothing.** It let the change through for `Find the mistakes without modifying files`. The approval stopped it in every case with "no". So the rule is removed, not extended.
- **What decides now:** the user, for [every tool that is not read-only](https://github.com/aistar-au/vexcoder/blob/d900881e3bf61f0a76329918b83193bd846dc9d2/src/api/client/tools.rs#L352). A pulse that must not change files has a setting: `-v` (`ToolPolicy::Plan`). It offers 14 tools instead of 21 and refuses the others when the model calls them anyway, also together with `-f`.
- **What changes for a run with `-f`:** the words of the task no longer hold back a change. They did that only by chance before. Use `-v` for it.
- **Cause class:** admission by the runtime, not inference. The refused edits of this table came from the scripted model. A live run of the same task is in 3.1.
- **Tests:** `every_change_is_asked_for_whatever_the_wording`, `only_the_setting_forbids_every_change` (HTTP). The first fails with `cf25281`. `VEX_FORCE_MUTATING_TURN`, which switched the rule off and was in no documentation, is gone with it.

### 3.7 How long a prompt really is (B29)

Earlier notes said that the history was counted 36 % too high. That number is right for the growth of one history, and it is not the error of a prompt. **Cause:** one factor for everything, and it could only grow.

**Measured** without inference: each recorded request was written out with the chat template of the 3-bit coder and counted with the tokenizer of that model. This equals the prompt that the server reported in all 17 live requests that were compared, on both protocols. `E = (estimate - real) / real`:

| Part | Local count | Real | E |
| --- | ---: | ---: | ---: |
| Definitions of the 21 tools | 1,591 | 2,521 | **-36.9 %** |
| Instructions | 720 | 719 | 0.1 % |
| Tasks | 335 | 339 | -1.2 % |
| Answer text | 411 | 427 | -3.7 % |
| Arguments of native calls | 1,501 | 1,413 | 6.2 % |
| File contents: code | 1,771 | 1,896 | -6.6 % |
| File contents: logs with many numbers | 2,929 | 3,904 | -25.0 % |
| Output of commands | 847 | 858 | -1.3 % |
| Git diff | 2,837 | 2,926 | -3.0 % |

- The template writes the tool definitions as text of its own, which is 1.6 times as long as the JSON that is counted here. The first answer of the server therefore gave a factor of about 1.4 for the whole prompt.
- That factor was then used for the history as well, whose own factor is 1.0 to 1.1. So the error grew with every exchange, and it never went down.
- The margin is taken once, the tool definitions are counted once, and cached tokens are not added twice. None of them is a cause.
- This model writes every digit as a token of its own. The local count joins up to three digits. That is why logs are counted too low.

| Whole request, against the server | `cf25281` | Corrected |
| --- | --- | --- |
| First request, before the server has reported anything | -28 % | -28 % |
| Later requests of short tasks (`edit`, `broken`, `cut`) | 1.0 to 4.4 %, growing | 0.4 to 1.5 % |
| Later requests of `fix`, 8 requests | 5.5 to **15.1 %**, growing | 0.2 to 5.5 % |
| Later requests of `reread`, three logs | 1.5 to 3.0 % | 0.2 to 1.5 % |

**Corrected** in [TokenRatio](https://github.com/aistar-au/vexcoder/blob/d900881e3bf61f0a76329918b83193bd846dc9d2/src/runtime/token_budget.rs#L58), the same type as before. The last prompt that the server reported is taken as it is. The factor is only for text that came after it. There is no second counter, no fixed discount, and the margins of 3.1 are the same.

- **Tests:** `plan_08_history_leaves_only_when_the_real_prompt_needs_the_room` fails with `cf25281`: the history was cut at 9,847 real tokens, although 13,312 were allowed. `plan_08_ratio_only_grows` described the defect and is replaced by four tests of the new rule. All 34 cases of `budget.py` pass. One of them needs a server that refuses a prompt, and its window is now 5,170 instead of 5,400 on messages-v1, because the prompts are shorter. No expected value changed.
- **Known limit.** New text that is mostly digits is counted up to 20 % too low once, until the next report. One result of 2,500 characters is then about 490 tokens short, which the margin of 512 covers. Several such results in one round can be more. The answer then ends earlier. The prompt itself still fits, because 1,024 tokens are kept for the answer.

### 3.8 Found by the live runs (B30 to B33)

A recorded task of the 3-bit coder, two mistakes in two files with a failing test, failed twice on chat-compat. The records show why. Each defect was then repeated with a scripted server on both protocols, or on the admission code alone, and each test fails without its correction.

| | Before | Corrected | Test |
| --- | --- | --- | --- |
| **B30** [write_file](https://github.com/aistar-au/vexcoder/blob/d900881e3bf61f0a76329918b83193bd846dc9d2/src/tools/operator/file_ops.rs#L98) on a file that exists | A patch was made and shown as `Pending patch`. Nothing applied it. The call was `completed`, the end of the pulse listed the file as changed, and the file was as before | The file is written. The approval was already given at that point | `a_write_replaces_a_file_that_exists` |
| **B31** A call in the answer after the round limit | It ran, and the model never saw the result. In a recorded run it changed a source file, and the tests did not run after it | It does not run. Its result is `did not run: the limit of 24 tool rounds is reached` | `a_call_after_the_round_limit_does_not_run` |
| **B32** A new result that was shortened to fit the window | The model read the part again and got `no changes since the last read`. So the missing lines were out of reach | The second read has the content. It still counts as a repeat, so it cannot go on for ever | `plan_08_shortened_result_can_be_read_again` |
| **B33** The note about removed exchanges | `run_command: { -> done`, for every command and also for a failed test run | `run_command: python3 test_shop.py -> exit_code: 1`, with at most 48 characters of the command | `plan_08_note_names_the_command_and_its_failure` |

- **The note can grow until nothing fits.** With better entries a window of 5,400 tokens ended with `context_too_small`, because the note is part of the question and nothing removed it. Now its oldest entries go first, only as many as needed: `plan_08_note_gives_way_before_the_pulse_fails`.
- **Known limit: a server that never reports the length of a prompt.** The tool definitions are then counted too low for the whole pulse (3.7). In `cut_call.py`, chat-compat, window 8,192 without a report, prompt and answer limit together are 8,179 with eight long results. With six or nine they are over 8,192 by up to 392 tokens, before this change by up to 271. The answer then ends early and D4 handles it. The pinned server always reports the length.
- **Decided on 24 December 2026: 24 tool rounds for a local model too** (ADR-023), as for every other endpoint. The old limit of 12 assumed that no useful pulse needs more. Five recorded runs failed with 12 rounds and all five passed with 24, as exact pairs (3.1). In `fix` the limit refused the test run after two right changes. In `survey` the model had no round left to read again what a cut had removed. The limit is one constant in the runtime, the same for both protocols and all interfaces. `VEX_MAX_TOOL_ROUNDS` still sets 2 to 64, and three rounds in a row without progress still end a pulse. The price is time: a pulse that wanders may take twice as long. Tests: `a_local_model_gets_24_rounds`, `a_call_after_the_round_limit_does_not_run`, `repeated_round`. The scene `survey` asks for the old default. Its copy of the source keeps the old lines, so that its answer is the same for all records.
- **Open: a cut before the final answer removes more than needed.** Scene `survey`, seed 3, failed on both protocols with the same calls. Request 9 had every line that the answer needs. The model read on, a cut removed those lines before request 11, and the last two rounds read other parts again. The answer was wrong. The cut follows the rule in section 3. It goes down to half also for the request that asks for the final answer, although no next cut follows in that pulse: 5,164 of 6,656 tokens were used there. That is not the cause here, because the lines were gone two requests earlier, so nothing was changed. **With 24 rounds the same run passes** on chat-compat. This is an exact pair: the messages of requests 1 to 12 are equal to those of the failed run on another machine. The model read the lost parts again in rounds 13 to 17 and answered right after 1,121 s, against 815 s for the wrong answer.
- **The same in `survey`, seed 5.** Request 12 had every needed line. Request 13, for the final answer, would have had about 6,770 tokens of 6,656. The oldest exchange goes first, and it was the one with the answer. A smaller cut would not have saved it. **Option, not done:** that request still carries the tool definitions, about 2,500 tokens, although no call may run there (B31). Without them nothing had to go. The price is that the start of the prompt changes and is read again, and the chat templates have to be checked for a history with calls and no tools.
- **Known limit: `changed_files` of `pulse_end`** holds the files that the file tools changed. A file that a command changed is not in it. In scene `same` four commands made `marks.txt`, and the list was empty. The model is not affected, because it gets the output of each command. A client must not take the list as complete.

**Found with the integrated program, 24 rounds.** Records: [`results/88105d6`](../tests/fixtures/runtime_contract/inference/live/results/88105d6), and `results/99e0caf-machine-3` in commit `6ff29f99`. Both commits have the same product source.

- **24 rounds were needed once.** `correct`, seed 1, messages-v1 used 17 rounds and passed. The first change of a file came with call 13, so with 12 rounds the pulse would have ended with nothing corrected.
- **Open, a decision: a cut final text after finished work.** `cut`, seed 1, messages-v1 and seed 2, chat-compat failed with "The answer is incomplete". The cut call did not run, the second one ran once, and the file is right. Then the model repeated the file in its answer and reached the 800 tokens of this scene. Section 3.2 gives cut text no second request, so this is the specified end. One request for a shorter answer would report such work as completed. It must not run a tool again. Not built.
- **Open: an error names the full path.** `list_directory` on a missing folder tells the model `Failed to read directory /full/path/of/the/workspace/data`. A path inside the workspace is shorter, and it is the form that the tools take. It is also why equal runs in two folders differ after such an error.

## 4. Tool calls

**Broad at the ingress, strict before a tool runs, one JSON contract after that.**

| Layer | Owner | Must not do |
| --- | --- | --- |
| 1. Transport: bytes to frames to fragments | `StreamParser` in `src/api/stream/sse_framing.rs` and the two protocol decoders | Interpret text |
| 2. Model syntax: marked text to a call | [text_normaliser.rs](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/api/stream/text_normaliser.rs#L1), only when the server sent no native call | Guess types, run anything |
| 3. Arguments: names, types, limits | [check_arguments](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/tools/arguments.rs#L57), once per call, before the user is asked | Fill in a missing value |
| 4. Record | The task document takes the checked arguments. Progress, changed files and recovery read them there | Keep a second copy |
| 5. Permission and dispatch | [tool_kind](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/api/client/tools.rs#L324) and the operator | Accept an unknown name |

After that there is one `RuntimeEnvelope` stream with one outbound SSE writer, `runtime_sse_response`.

### 4.1 Life of a call

| Step | Enters when | A failure or an end here |
| --- | --- | --- |
| Receiving | First fragment | No run |
| Assembled | Its block closed and its arguments are one object | No run |
| Eligible | The answer is finished: `[DONE]`, a stop reason or `message_stop`, and not a limit or a refusal | No run. Section 3.2 for a limit |
| Checked | The arguments fit the schema | No run. The error is the result for the model |
| Authorized | Policy or the user | No run |
| Running | The operator started | From here P00 decides: the recorded result, or "outcome unknown" |
| Resolved | One result per call | Kept, whatever happens to the answer after it |

| Case | Runs |
| --- | ---: |
| Same ID twice in one answer, equal arguments | 1 |
| Same ID twice in one answer, different arguments | 0, the pulse fails |
| Native call and the same call as text in one answer | 1, the native one |
| Different IDs, equal arguments | 2 |
| Equal call in a later answer, new or old ID | Runs again |
| Three rounds in a row in which no call brought a new result | The third runs, then the pulse ends as `failed` |
| Different calls with equal results | Never count as repeats |

**Names.** The ingress names a call once, `tx_` and a version 4 UUID, in [new_call_id](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/runtime/json_handoff/tool_calls.rs#L21). No other place makes a name. Egress keeps it, also in the older form `tx_N_hhhh`. The provider's ID is only a key inside one answer, and a provider can never choose Vexcoder's name. The next request carries Vexcoder's name in the call and in its result. Both protocols need the two to match, and they do. The provider's own ID is not kept after the answer: section 6.1.

The check for progress is [round_made_progress](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/state.rs#L561). It reads the document, compares name, arguments and output, and keeps no state of its own.

### 4.2 Transport

**Run**, with streams captured from the 20B model at the pin:

| Stream | Changed how | Result |
| --- | --- | --- |
| Two calls with interleaved arguments, 1,090 bytes, chat-compat | Split at every byte, whole and byte by byte | Same signals |
| Same, 1,319 bytes, messages-v1 | Same | Same signals |
| Same two | Ended at every byte | What arrived before the end is unchanged |
| Three captured streams, 71,019, 22,752 and 85,747 bytes | 40 random splits each, fixed seed 7 | Same signals |
| First two of them | Byte by byte, LF, CRLF and CR | Same signals |

"Same signals" compares everything except times and generated IDs. It does not show which event belongs to which call. `plan_05_a_call_keeps_one_identity_until_its_result` and `cut_call.py` check that.

| Case | State | Do |
| --- | --- | --- |
| LF, CRLF, CR, comments, several `data:` lines, `event`, `id`, `retry`, byte order mark | Handled | Keep |
| Characters of several bytes that are split | Handled. Frames are decoded only when complete | Keep |
| Several calls at once | Handled by index in chat-compat and by block in messages-v1 | Keep |
| A frame without an end | 1 MiB, then an error | Keep |
| Arguments of one call | Built in P05e. Before, there was no limit and every fragment parsed all earlier text again | Keep |
| A valid object in the middle of a stream | Built in P05e: arguments exist only after the close | Keep |
| Broken arguments | Built in P05e: `incomplete_tool_arguments` on both protocols | Keep |
| The connection ends early | Fixed in P05a: no call of that answer runs, the pulse is `failed` | Keep |
| A slow reader of the local API | REF-04 bounds the frame log | Keep |

A network read is not a frame, a frame is not an argument object, and an argument object is not a finished call. A call is finished when its block closes **and** the stop reason is not the output limit.

**Four checks, one after the other (P05e):**

| Stage | What is checked | Limit | Above it |
| --- | --- | --- | --- |
| Frame | Each SSE frame alone, [MAX_SSE_BUFFER_BYTES](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/api/stream.rs#L14) | 1 MiB for one frame | The stream ends with an error |
| Assembly | The sum of all fragments of one call, however they are split | 1,048,576 bytes | The text is dropped, one `tool_arguments_too_large`, later fragments are ignored |
| Parsing | The whole text, once, [when the call closes](https://github.com/aistar-au/vexcoder/blob/50961d1631fe24d235957fcfd6d877ba65c918a7/src/runtime/json_handoff/tool_calls.rs#L80) | Must be one object | `incomplete_tool_arguments` |
| Running | Only a call that passed all three goes on to the schema, the permission and the operator | | Before that no operator runs and no file changes |

**What the limit counts:** the bytes of the JSON text of the arguments in UTF-8, with names, quotation marks and escapes, after the frame is decoded and before the text is parsed. It is **not** the size in the frame, where the text is escaped once more, and **not** the size of the parsed content. A quotation mark in a file is one byte of content, two bytes here and four in the frame. A call that the model wrote as text has no such JSON text, so it is counted as the compact JSON of its arguments.

[argument_limit.rs](../tests/live_server_test/argument_limit.rs) checks this over HTTP on both protocols, with fragments of 64 KiB and content that has a different size in each form:

| Arguments | Typed signals of the ingress | Requests | Pulse | File |
| ---: | --- | ---: | --- | --- |
| 1,048,576 bytes | No error. Parsed once, equal to what was sent | 2 | `Completed`, exit 0 | Written once, exact content |
| 1,048,577 bytes | `RuntimeSignal::Error` with the code `tool_arguments_too_large`. No parsed arguments | 1 | `Failed`, exit 1 | None. No changed file and no command in the record |

On `20ca177` the second row fails: the call runs and the file is written.

### 4.3 Model syntax

The props server reads the model's own marks and sends normal calls. Its test suite at the pin names 75 model templates and checks the calls of 57 of them.

**Run** of that suite at the pin: `test-chat` without a filter ends with `All tests passed!`, exit code 0. Single families pass too: twelve of the listed families, among them the coder family used here. The filters `GLM` and `GLM-4.7` **abort**, exit code 134, `ggml_abort` in `test_template_output_peg_parsers`. That block runs only with a filter, and the cause is not known. FunctionGemma has no template in the suite. The suite says something about the server and nothing about Vexcoder.

| Family | Marks | Read by the server at the pin | Read by Vexcoder in text |
| --- | --- | --- | --- |
| Coder XML, also the pruned 25B | `<function=x><parameter=y>` | Yes. **Run** with a real model | Yes |
| JSON in tags | `<tool_call>{...}</tool_call>` | Yes. **Run** with two real models | Yes, since P05b |
| Channels and recipients, 20B | `to=functions.x`, a message, a call mark | Yes. **Run** with a real model | No |
| Special tokens with JSON, several families | `[TOOL_CALLS]`, `<|python_tag|>` and similar | Yes, in the suite | No |
| Keys and values in tags | `<arg_key>`, `<arg_value>` | Yes, in the suite | No |
| `<invoke name="x">` in various wrappers | | Yes, in the suite | No |
| Function-call syntax of small models | `call:x{...}`, `[x(a="b")]` | Yes, in the suite | No |

**No second set of parsers.** A family that the server reads needs nothing here. Copying its rules would create the duplicate that this file removes. "No" in the last column matters only for a server that does not know the template. The call then shows as text, nothing runs, and REF-04 5.2 tells the user once and names the template. When a user needs such a form, it becomes one row in `forms()` in the one parser, with fixtures.

**Results for text at P00, whole and one character at a time. Run.** P05b fixed the rows with a defect number:

| Form in the text | Whole | In small parts |
| --- | --- | --- |
| Tagged XML of the coder family, also without the opening `<tool_call>` | Runs | Runs |
| Two `<function=...>` in one block | Two calls | Two calls |
| `<tool_call>` with JSON, `arguments` | Runs | **Lost.** B6 |
| The same with `parameters` instead of `arguments` | **Call with empty arguments** | **Lost** |
| The same with broken JSON | **Disappears without a message** | **Lost** |
| Tagged XML in a code block or in inline code | **Runs.** B2 | **Runs** |
| A value that contains `</function>` | **Cut there.** B10 | **Cut there** |
| `&lt;` and other entities in a value | Kept as written. Correct, the coder family does not escape | Same |
| `arg_key`, channel marks, `[TOOL_CALLS]`, `python_tag`, `invoke`, `<function name=`, `call:` and list forms | Shown as text, nothing runs | Same |
| Bare JSON and JSON in a code block | Shown as text, nothing runs. Correct | Same |

**What may never run**, whatever it looks like: bare JSON, code blocks, inline code, reasoning, tool results, and a call that was cut.

**Values.** A tagged value is text. The type comes from the tool's schema and never from how the value looks. The server does the same (**Source** · `common/chat-auto-parser-generator.cpp` L390-399).

| Text | Schema type | Value |
| --- | --- | --- |
| `42`, `false`, `null`, `00123`, `["a"]` | string | The same characters |
| `42` | integer | 42 |
| `false` | boolean | false |
| `["a","b"]` | array | The array |
| Nothing | string | `""` |
| Nothing | integer, boolean, array or object | Error |
| Anything | The schema does not know the parameter | Text, and then an error in layer 3 |

A native JSON value already has a type and is never converted: `"content": 42` is an error.

**Bytes.** **Run** at P00, before the fix, `write_file` as tagged text, one character at a time. Unchanged: indentation, spaces at the ends, empty lines at the end, characters of several bytes, empty text, text in quotes. Changed: `\r\n`, `00123`, `false`, `null`, `["a"]`, and a text that contains `<parameter=`.

Rules since P05b: remove one line break after the opening tag and one before the closing tag, because the template adds them. Change nothing else: no `\r\n` conversion, no trimming. Do not decode `&lt;`, because the models of this family do not encode it, and a file may contain it. `parameters` is read as `arguments` in JSON. The end of a function is the last `</function>` before the next opening tag or the end of the block.

### 4.4 Commands

| | Program | Shell |
| --- | --- | --- |
| Call | `{"command": "cargo", "args": ["test", "--locked"]}` | `{"command": "cargo test 2>&1 \| tail", "shell": true}` |
| Meaning | Starts the program. Every argument is passed on unchanged | One line for `sh -c`, or `cmd /C` on Windows |

A text with a space and without `args` or `shell` is refused before anything starts, and the message shows both forms. Vexcoder never moves a text into a shell by itself. [shell_command_request](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/runtime/command.rs#L62) is the only shell helper.

### 4.5 What the tools cost

**Run**, counted with the coder family's tokenizer and template:

| Tools sent | Tokens | Share of the 6,656 prompt tokens at 8,192 | First read at 24/s |
| --- | ---: | ---: | ---: |
| All 21 | 2,051 | 31% | 85 s |
| 19, without the doubles | 1,866 | 28% | 78 s |
| 19, with `additionalProperties: false` | 1,963 | 29% | 82 s |
| 13, also without the Git tools | 1,510 | 23% | 63 s |
| The compact set of REF-04 | 774 | 12% | 32 s |

The compact set is open (O4). The list is fixed for a task: changing it would make the server read everything after it again, which costs more than a shorter list saves. Order and text of the list never change within a task.

## 5. Consolidation accounting

| Capability | Before | Now | Patch |
| --- | --- | --- | --- |
| Parsing of calls written as text | Two paths, one lost JSON in small parts | One | P05b |
| Refusal of wrong arguments | Four places | One | P05b |
| Lists of tool names | Eight | One classification. Names in `definitions` and in dispatch are held together by `plan_05_every_defined_tool_is_dispatched` | P05c |
| Repetition guards | Two, with five variables | One, one counter, no copy of results | P05a |
| Rules that shorten history | Message limit, condensing, compaction, overflow retry | One | P08a |
| Places that name a call | Two, ingress and egress, with a counter for each request | One, no counter | Identity |
| Shell helpers | One, in the TUI | One, in the runtime | P05a |
| Outbound SSE writers | One | One | |
| Dependencies | | None added. `uuid` 1.23.0 to 1.30.0 drops two indirect ones | |

| Patch | Production lines, net |
| --- | ---: |
| P05b | -83 |
| P08a and model switch | +86, +14 |
| P05c | -60 |
| P05d | +26 |
| Identity | +47 |
| D4 | +127 |
| P08b | +72 |
| P08c | +13 |
| P08d | +16 |

Lines without comments, blank lines and tests. P08a to P08d and D4 add lines because the old program did not discover a window, admit a request, keep room for the answer, name what it removed, name the next part of a file, ask again or tell a kept call from a shortened one.

## 6. Outstanding implementation

Two orders apply, and they are not the same. **Product order** says what Vexcoder needs first. **Environment** says where the work is done. An environment works only on its own rows, also when a row of the other one stands higher.

| Product order | ID | Work | Environment | Issues |
| ---: | --- | --- | --- | --- |
| 1 | O1 | Saved tasks and resume on the disk, with the name of every call. Section 6.1 | Native Git | #460, #453 |
| 2 | O2 | Git worktrees and Git operations as part of the runtime. Section 6.2 | Native Git | #463, #464, #465, #467 |
| 3 | O3 | GitHub operations that read back what they changed. Section 6.2 | Native Git | #463, #466, #468, #469, #474 |
| 4 | O4 | Local model: reasoning level, IPv6 loopback, shorter tool list. Section 6.3 | **Local inference** | |
| 5 | O5 | One schema and the same events for the TUI, the local API and headless. Section 6.4 | **Local inference** | #451, #457, #495 |

**Scope of the local inference environment**, the one with the props server and the models:

| Area | Here |
| --- | --- |
| Inference on the CPU and the budget of the window | Primary |
| Reading tool calls and typing their arguments | Primary |
| Typed results, and what the model reads back | Primary |
| Internal API schema, one egress, one name for each call | Primary |
| Saved tasks, worktrees, `gh` operations and their recovery | Deferred to the native Git environment |
| Approval that names its call, and a new form of saved outcomes | Deferred, #453 and #460 |
| More MCP features, features only for headless | Deferred |

Sections 6.1 and 6.2 are **design constraints** here and not tasks. What is built here has to fit them: it goes through the shared runtime contract, and no path is made for one provider or one model. A relation in 6.4 that needs a deferred field is reported as not covered.

Each row O1 to O5 is one pull request or commit with its own evidence and no new dependency. None of them is part of pull request 498. The eight `plan_00_` tests stay unchanged.

### 6.1 Saved tasks and resume (O1)

**Run** with the real program:

| Finding | Result |
| --- | --- |
| A headless run that executed a command, then `-r` | No file was saved. `no saved tasks found`, exit code 1 |
| A saved task, resumed headless | Only its ID is used. Objective, results, open questions, plan and next action are not sent, and nothing is written |
| The same task, resumed in the TUI | All five are sent, both files are updated |
| `vex exec -r` | The option is ignored without a message |

**Source.** The TUI has two restore paths that differ, `src/app/pulse.rs` and `src/app/runtime_build.rs`. The local API saves and restores nothing. All three surfaces already share one document, `ConversationManager::task_doc`.

**Source.** A call does not survive saving. [ToolInvocationSummary](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/runtime/task_document/task_state_bridge.rs#L290) keeps the step, the name and one word for the outcome. Restoring makes the name `restored-<step>` and empty arguments. The word comes from the text of the output: a file error `permission denied` is saved as if the user had denied the call, and an error that contains `cancel` as cancelled. Restoring also marks every earlier pulse `Completed`, a failed or cancelled one too.

**Contract of a call.** One name, one set of arguments and one life, also after a restart.

| Requirement | State |
| --- | --- |
| Named once, kept through arguments, approval, cancel, result and the local API | Built |
| Older names are kept as they are | Built at egress. Nothing saves a name yet |
| A saved and restored call has its name, arguments and status | **Open** |
| The outcome of a call is saved from its typed status, never from words | **Open** |
| The outcome of a pulse is saved and restored | **Open** |
| An approval names the call it belongs to | **Open**. `ToolApprovalRequest`, the task document and both approval events have the capability and the tool, not the call |
| The provider's own ID is stored next to Vexcoder's name | **Open**, #453. Two fields, later two Rust types |
| An interrupted Git or GitHub change is looked up before it is repeated | **Open**, 6.2 |

**Do**, as REF-04 11 describes, with the formats that exist:

1. One save and one restore function in the runtime layer. The TUI's two restore paths go away.
   - Extend `ToolInvocationSummary` with typed fields: the name of the call, its checked arguments, its `ToolStatus` and whether it was denied. Denied comes from the approval decision. Add the `PulseOutcome` that exists to `TurnEvidenceState`. Serde writes and reads them. No second format.
   - Every surface shows this status. `summarize_tool_outcome` and `tool_status_from_outcome` go away for new files.
   - An old file still loads. Its word is shown as history, and its calls have no name. They are never used to decide that a change was made. A loaded file is not rewritten only because it was read.
2. Headless and API save the shared document at the start of a pulse, after each result and at the end. A task stopped in the middle can then go on.
3. A call that started and has no result becomes an open question: check it before you repeat it.
4. `exec` accepts `-r`. The run inside `pr-summary` saves nothing.
5. `task_id` of the API becomes a file name. Accept only names that `is_filesystem_safe` accepts, refuse a task of another repository, and test `../x`.
6. IDs are the time in milliseconds today, `task-<ms>`. Two programs can get the same one. New tasks get a UUID. Old names still load.

### 6.2 Git worktrees and Git operations (O2), GitHub (O3)

**Vexcoder is a Git-native coding CLI.** Git and GitHub are not an optional extension. A task belongs to a repository and a worktree that stay on the disk, and it can go on there with another model or another surface. The runtime API must know these objects itself and not through free text of a shell.

**What exists. Source.**

| Capability | State |
| --- | --- |
| `git_status`, `git_diff`, `git_log`, `git_show`, `git_add`, `git_commit` | Tools for the model, in `src/tools/operator/git_ops.rs` |
| Worktrees with owner, lease, base commit, lock, repair and a release that refuses dirty, ignored or unintegrated work | `src/runtime/worktree_lease.rs`. Delegated tasks and team subtasks use it. **The main task does not** |
| GitHub account, host and repository check through the user's own `gh` | `src/git/admission.rs`. Read only, used by `vex doctor` |
| Issues, pull requests, checks, workflow logs, push | **None** |

**The model does not define the tool contract.** Every local or remote model has to meet the contract of the native tools. What a model family needs ends at the ingress, section 4.3.

| Part | Requirement | Today |
| --- | --- | --- |
| Finding worktrees | Read `git worktree list --porcelain -z` into typed records | Built for leases, `src/runtime/worktree_lease/git.rs` |
| Starting a process | In the folder of the task's worktree | Commands: built. The main task has no recorded worktree yet |
| Saved task | Identity of the task, worktree, checked calls with their names, results | **Open**, section 6.1 |
| Reading the local state | `git status --porcelain=v1 -z` and `git rev-parse` | Built for leases and the summary of changes |
| Reading the remote state | Typed `gh` answers that match repository, branch, commit and pull request | **Open**. Only the check of account and repository exists |
| Resume | Compare the saved calls with the state of Git before a change is repeated | **Open** |
| Egress | `RuntimeEnvelope` as it is, no new name, argument or outcome | Name and state of a call: built. The rest is O5 |

**Rules for every new Git or GitHub operation**

1. It is a built-in tool: a definition, one row in `tool_kind`, arguments checked by `check_arguments`, permission through the approval path that exists. No second Git runner, approval engine or history.
2. Git runs through `git::run`, GitHub through the installed `gh` and `src/git/admission.rs`. Vexcoder stores no token.
3. Reads are `GitRead`. Commit, push and every change on GitHub ask first.
4. **An operation with an unknown outcome is never repeated by itself.** Each operation has its own readback, in the table below. Record what is needed for it before the operation starts, under the name of the call.
5. Results are short and typed: number, state, URL, commit. Logs of workflows are read from the end and limited like any result.

**Readback after an interruption.** Three answers are possible: done, not done, unknown. Only `not done` may be offered again, and it asks first as every change does. `Unknown` is shown to the user with what was found.

| Operation | Recorded before it starts | Done when | Not done when |
| --- | --- | --- | --- |
| Commit | Branch, its commit, and the tree of the index from `git write-tree` | One commit in `<recorded commit>..<branch>` has the recorded commit as its first parent and the recorded tree. Save its ID | The branch is still at the recorded commit, and no Git process or `index.lock` is left |
| Push | Remote, full name of the ref, its old commit, the commit to push | `git ls-remote --exit-code <remote> <ref>` gives the commit to push | It gives the old commit, or exit code 2 for a ref that was new |
| Open a pull request | Repository, owner and name of the head branch, its commit, base branch | An open one has the same repository, head owner, head branch and base branch. Save its number and URL, compare `headRefOid` | A complete list, closed ones included, has none |
| Restore a worktree | The lease: path, branch, base commit, owner. Also the last `HEAD` of the task, which **no record has today** | `git worktree list --porcelain -z` has the path with this branch, it is not `prunable`, `HEAD` is the last recorded one, and the lease belongs to this task | No readback repeats this. If anything differs, say so and ask |
| Run a workflow again | Run ID and `attempt` | `attempt` of the same run ID is higher. This shows that it runs again, not who asked | `attempt` is the same |

Everything else is unknown: a remote that does not answer, a branch at a third commit, a list that is not complete.

**Run**, Git 2.43.0 in an empty repository:

| Case | `HEAD` moved | Parent | Tree | Answer |
| --- | --- | --- | --- | --- |
| The commit was made | Yes | Same | Same | Done |
| Another program made a different commit | Yes | Same | **Different** | Unknown. `HEAD` or the parent alone would say done |
| The commit was made, another one is on top | Yes | Different at `HEAD` | Different at `HEAD` | Done, found in the range |
| A `pre-commit` hook added a file to the commit | Yes | Same | **Different** | Unknown, although the commit is ours. Ask |
| `ls-remote`: the ref does not exist, or the remote cannot be reached | | | | Exit code 2, or 128. Only 2 is an answer |

| Step | Contents | Issues |
| ---: | --- | --- |
| 1 | Branch, switch, restore, stash list, blame, merge base, fetch, push. Conflict state in `git_status` | #465, #467, P13 |
| 2 | The main task records repository, worktree, branch and base commit in the fields that exist and are empty today, `worktree_path` and `branch_name` | #464, P14 |
| 3 | Read issues, pull requests, reviews, checks and workflow logs | #466, #468, P15 |
| 4 | Create and update a pull request, comment, run failed jobs again | #468, P15 |
| 5 | From an issue to a pull request: read, plan, change, verify, commit, push, open, read checks, correct | #469, #474 |

| Kind of task | Worktree |
| --- | --- |
| Interactive | The user's own. It is never moved, cleaned or replaced |
| Work on an issue without a user | A managed one, from `WorktreeLeaseManager` |
| Delegated and team tasks | As today |
| Resumed | The one it had. If it is gone or its branch has changed, say so and ask. Never create a new one silently |

### 6.3 Local model (O4)

Also here: the IPv6 loopback address counts as local, and at 8,192 a shorter tool list is sent, section 4.5.

**Reasoning.** `medium` is a common default and not a standard. One widely used open model family falls back to it in its own template, others use a different level or have none.

**Run**, one bug fix with `edit_file`:

| Request | Reasoning tokens | Total | Result |
| --- | ---: | ---: | --- |
| 20B, `low` | 15 | 113 | Correct call |
| 20B, `medium` | 145 | 243 | Correct call |
| 20B, `high` | 203 | 229 | A call |
| 20B, no field | 145 | 243 | Same as `medium` |
| 20B, `medium`, limit 60 | 60 | 158 | Correct call. The limit holds |
| 20B, `xhigh` | | | HTTP 400, with the list of known levels |

1. Replace `reasoning_budget: u32` in the profile with `reasoning: Reasoning`, an enum with `Off`, `Low`, `Medium` and `High`. The default is `Medium`. A profile that still has `reasoning_budget` loads: 0 gives `Medium`, any other number gives `Medium` with that limit. Remove the old field from the four shipped profiles.
2. `/props` gives `chat_template_caps.reasoning_effort_levels`. Send an effort only if it is in the list. If the list is empty or missing, send no effort. The limit is sent either way.
3. `Off` sends `reasoning_effort: "none"`, which the server accepts for every template, and a limit of 0.
4. The limit exists so that reasoning cannot use the whole output. At most half of `budget.output`.
5. Add `reasoning_budget_tokens` to the names that [logging.rs](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/logging.rs#L90-L100) reports.
6. The server counts reasoning, call and answer in one number. Report one number. Do not guess a split.

### 6.4 Equal events on all surfaces (O5)

One scripted stream per row, both protocols, read by all three surfaces. Do not compare what a surface draws.

**IDs are compared by relation, not by value.** Two runs make different UUIDs, so equal values cannot be asked for. Removing the IDs would hide the defect that `39b36c7` corrected. Remove only times and durations. Replace each call name by the order in which it first appears, `call-1`, `call-2`, in every field that carries one. Do the same for each other kind of ID, separately. Then compare the events. Before that, check in each run by itself:

| Relation | State |
| --- | --- |
| One start for each call, and block, arguments, status and result all carry its name | Built and tested, for the local API and in Rust |
| Two calls never share a name, also when the provider repeats its own ID | Built and tested |
| A cancelled call keeps its name, and its second try has a new one | Built and tested |
| Approval and decision name their call | **Open**, section 6.1. The field is missing. Until then this row must be reported as not covered |
| The saved and restored call has the same name | **Open**, section 6.1 |

Rows: one call, two calls in one answer, refused arguments, a denied call, a cut call that succeeds on the second try, a repeated round, a cancel before and after a result, an early end, `context_too_small`. Equal means: same calls with the same arguments, same results, same changed files, same outcome, same exit status for headless. Put the test into `tests/runtime_integration.rs` (REF-04 12, P20).

**Open: the code of an error is lost on the way to the local API.** Found with P05e, and the same before it:

| Layer | Form of the error |
| --- | --- |
| Ingress | `RuntimeSignal::Error` with its `code` |
| Conversation | [Text](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/state/conversation/send_message.rs#L382), `stream error (code): message` |
| Local API | [Always the code `runtime_error`](https://github.com/aistar-au/vexcoder/blob/cdb951a59c7416acaabd79fea0dc55c38bc324f0/src/local_api.rs#L287). The first code is only inside the message |

A client should not read text to tell `tool_arguments_too_large` from another failure. The existing code has to stay typed from the ingress through the conversation to the egress. No new error schema, and no code read out of text. This belongs to the consolidation of the runtime API and is not corrected in P05e.

### 6.5 Python regression cases that move to Rust

[CONTRIBUTING.md](../CONTRIBUTING.md#the-agentic-workflow-test-driven-checklist) has the rule: runtime contract tests and regression tests are Rust and run in CI. The cases below do not follow it yet. They pass, but the hosted checks do not run them.

| Cases | Runner | What must stay equal |
| ---: | --- | --- |
| 50 | `cases.py` | What runs, how often, and how the pulse ends |
| 1,335 positions | `cases.py cuts` | No early run and no false success when a stream ends at any byte |
| 34 | `budget.py` | Every request holds the question and fits its window. No refused request is sent again |
| 100 | `cut_call.py` | 66 cut calls and 34 large arguments, with every kind of report of the prompt length |
| 2 | `read_parts.py` | Range, next offset and every line of a file in three parts |

`fallback.py` prints and does not judge. Its cases need assertions first.

1. Extend `tests/live_server_test.rs` and its modules. No second test framework.
2. Move one suite at a time. Each new test must also fail on the program that had the defect: the result files name it.
3. Remove a runner only when CI runs its equal in Rust. Result files and recorded streams stay.
4. Python stays for live inference, measurement and statistics.

This is separate work, not part of P05e.

## 7. Deferred findings

Not part of the work above. Do not open one of these because another task comes close to it.

| Finding | Decision | Issue |
| --- | --- | --- |
| Where tasks and worktrees live | `.vex/state` and `VEX_STATE_DIR` stay as they are. Research below | #463 |
| Rust types for the two kinds of call ID | With O1, not alone | #453 |
| An approval of the local API that is not delivered | Separate contract | #459 |
| Updates to a surface that are lost | Separate contract | #458 |
| Drawing and scrollback of the TUI | Needs O5 first | #449 |
| Contract checks in CI | After O5 | #455 |
| A cut call that worked the second time is not shown in headless output | With O5 | #495 |
| Features only for headless | Not now. It stays the test and measuring surface | |
| More MCP features | Frozen | |

**Where should tasks and worktrees live?** Two widely used coding agents were read at fixed commits, [named in the pull request](https://github.com/aistar-au/vexcoder/pull/498).

| Question | Agent A | Agent B | Vexcoder today |
| --- | --- | --- | --- |
| Identity | Session UUID | Session ID in a database | `task-<ms>`. Leases have UUIDs |
| Where | Sessions and worktrees in **two separate roots** in the user's home | A database, and a separate root for worktrees | `<worktree>/.vex/state`, or `VEX_STATE_DIR` |
| Creation | `git worktree add --detach`, only when asked for | `git worktree add`, by strategy | Leases use `git worktree add` with a lock |
| Ownership | A file in Git's own folder for the worktree names the session | A table. No strategy means that the user owns it | Lease file with owner, lease and base commit |
| Resume | Opens the recorded folder. Never creates another worktree | Session keeps its folder | TUI only, without a worktree |
| What is stored | Every event | Messages and parts | Summary, finished pulses, working set |
| Two users of one task | A second owner is refused | A claim that is written first | Leases only |
| After a crash | The recorded events | The claim and a counter of attempts | Pulse is lost. O1 |
| Removal | Refused for changed or ignored files | Changed ones need force. The session stays | Refused for changed, ignored or unintegrated work |
| Other machine, moved folder | Not supported | Project ID from the origin address | `repair` for leases |
| Repository identity | Git's common folder | Origin address, then first commit | Path only |
| Settings | Root for worktrees | Root for worktrees | `VEX_STATE_DIR` |

**Result.** In both, the session ID is the identity and the worktree is a resource that is bound to it. Neither puts the session and its worktree into one folder named after the ID. Separate roots mean that removing a worktree cannot remove the record of the task.

**Recommendation, not decided:** keep `.vex/state` as the default and `VEX_STATE_DIR` as it is. When O1 is done, add the repository's identity to saved tasks. Only then can one folder outside the repositories hold the tasks of many of them. The lease manager stays the owner of worktrees.

## 8. Acceptance evidence

| Evidence | Result | Kind |
| --- | --- | --- |
| Rust tests | 986 pass. One fails in the build container only | Fixed input |
| Limit for the arguments of a call, over HTTP in Rust | Both protocols, at the limit and one byte above it. Section 4.2 | Fixed input, **runs in CI** |
| `cases.py` over HTTP | 50 of 50 | Fixed input |
| Streams ended at every byte, both protocols | 1,335 positions, no early run, no false success | Fixed input |
| `budget.py`, windows from 4,096 to 131,072 | 34 of 34. The program before `5aed2b8` fails 3 | Fixed input |
| `cut_call.py`, cut calls and large arguments, with missing, true and wrong reports of the prompt length, and the local API | 100 of 100. The first 34 cases: see below | Fixed input |
| Fixed history against the budget, live model, programs before `5aed2b8` | 4 of 6 and 3 of 6 answers are right. Section 3.1 | Live model |
| Two recorded runs through the local API, `5aed2b8` | 2 of 2, every check passes | Live model |
| Seed 3 again with every request recorded | `765f203`: line 283 never reached the model, wrong. `5aed2b8` and `b0afccf`: it did, right. Section 3.3 | Live model |

**Programs and revisions of `cut_call.py`:**

| Cases | Test revision | Program, SHA-256 of the binary | Result file |
| --- | --- | --- | --- |
| 34 of 34 | `b3723bd` | `1e3784a`, `d50717c528e31e6e35eb0238edf28be6365ae256f1c42e19d7f6e925bf09af91` | `results-d4.txt` |
| 34 of 34 | `b3723bd` | `5aed2b8`, `77527f85b6bd09fc4adaae4baf627bb3ef285ea24b73f6d6f063c450c971c867` | `results-p08b.txt` |
| 34 of 34 | `b3723bd` | `b0afccf`, `5cae10976e51243af15b9375073d0591f6ef9ae2e22d5c0ede8ca98d6718c043` | `results-p08c.txt` |
| 100 of 100 | `abf13b1` | `b0afccf`, the same binary | `results-p08c.txt` |
| 100 of 100 | `abf13b1` | `cdb951a`, `35395f81b0190c1ed510363851e41ea179cabf9fe1ee47c015bccf454536807c` | `results-p08d.txt` |
| 100 of 100 | `abf13b1` | `4d62470`, `372155652db1317759bcf06c8d1ba3a4c6778d2bbbea6bfc2d1299702c6a4ee0` | `results-p05e.txt` |

A case passes when the expected end happens. Of the 34 cases, 26 expect `Completed`: the cut call does not run, the model is told and gets more room, and the second call writes the file once. 8 expect `Failed` and no file: cut twice, cut twice in the middle, text cut without a call, and a lost connection, each on both protocols. The messages cases of revision `b3723bd` ran with a prompt length that was reported too low.

[All results and the commands](../tests/fixtures/runtime_contract/ingress/README.md). The hosted checks do not run the Python cases, section 6.5.

### 8.1 Not known

- Speed, memory and swap on a Mac. The [guide](../docs/src/macos-16gb.md) has the commands. Record machine, system, start command, model file with SHA-256 and commit.
- The pruned 25B file. Its size is an estimate, and its calls were not tested. The unpruned 30B model of the same family was, and it is too large to be comfortable on 16 GB.
- Correct calls over a long session with many files.
- The TUI with a live model. Tests cover it with scripted answers.

### 8.2 Done when

1. Every request fits its window without a setting. History is cut only when it must be.
2. No ended connection and no cut answer is reported as a completed pulse.
3. No recorded result is lost, and no operation with an unknown outcome is repeated by itself. After a restart this belongs to the native Git environment.
4. No call runs that is quoted, in reasoning, cut, unknown or not valid.
5. The same call has the same record in every form, and the same events on every surface.
6. *Native Git environment:* a task goes on in its worktree, on every surface, with any model.
7. *Native Git environment:* Git and GitHub operations use the same registry, permission and history as every other tool.
8. Every replaced path is gone from `src/`. No new dependency.
9. The commands of the Mac guide were run on a 16 GB host.

### 8.3 State of the integrated program on 24 December 2026

Commit `c206394` on the branch of the canonical runtime. `src`, `models` and the dependencies are those of `99e0caf`, the program of the live runs. The code of rows 1 to 10 was read by a second session, not only by the one that wrote it.

| | State | Evidence |
| --- | --- | --- |
| 1. One normalization path | Shown | Both protocols end in `RuntimeEnvelopeNormalizer`. Marked text becomes a call only in [text_normaliser.rs](https://github.com/aistar-au/vexcoder/blob/c206394dc4d5bef6c82c9e094ad30b1e5b238a18/src/api/stream/text_normaliser.rs) |
| 2. One check of arguments | Shown for tool calls | One caller of `check_arguments`, in [send_message.rs](https://github.com/aistar-au/vexcoder/blob/c206394dc4d5bef6c82c9e094ad30b1e5b238a18/src/state/conversation/send_message.rs#L445). Outgoing events are made from the types and compared with the schema in tests, not when they are sent |
| 3. One execution path, one id for a call | Shown | One caller of `execute_tool_with_timeout_with_updates`. `new_call_id` is the only source of ids, and an id of a provider is never taken |
| 4. One event contract, one writer | Shown for the local API | `runtime_sse_response` sends the events of a pulse. A second stream sends only snapshots of session tasks, and its known fault is S8 in REF-04. Headless writes its own records |
| 5. Right and matching readbacks | Shown | 32 live records, both judges |
| 6. Honest parts of files | Shown | `read_parts` and scene `reread`, 4 of 4 |
| 7. Bounded recovery of broken and cut calls | Shown | `cut_call`, and in all 4 live runs of `cut` the partial call did not run and the whole one ran once |
| 8. Admission with the window of the server | Shown | 34 budget cases. Longest live prompt 6,518 of 6,656 tokens |
| 9. No false repetition, no double execution | Shown | Scene `same`, 4 of 4 |
| 10. One authoritative end | Shown for TUI and local API | `run_pulse` and `finish_turn_doc`. **Not for headless:** the round limit and a cancel |
| 11. Live tasks on both protocols | **30 of 32** | Eight scenes. Both failures are `cut` with a cut closing text (3.8) |
| 12. Safe setup for a CPU | Shown on one kind of machine | Linux x86, 4 threads, 16 GB, window 8,192. Peak 13,521 MiB |
| 13. Rust regressions and hosted checks | Shown | [All 8 jobs of `ci`](https://github.com/aistar-au/vexcoder/actions/runs/51665294715), Windows included. The commands of the two other workflows ran on `88105d6` outside GitHub |
| 14. Receipts published | Shown | `results/88105d6`, `results/99e0caf` in `c206394`, `results/99e0caf-machine-3` in `6ff29f99` |

**Records of a Mac.** M4 with 16 GB, macOS, the program of `88105d6`, the same model file, seeds, window and server commit, 4 threads. Six cases on each setup, 12 of 12 pass both judges (`results/88105d6-mac-cpu`, `results/88105d6-mac-metal-2`). The swap did not grow.

| Six cases together | Linux x86, CPU | M4, CPU | M4, 2 layers on Metal |
| --- | ---: | ---: | ---: |
| Passed | 6 | 6 | 6 |
| Seconds | 3,389 | 2,450 | 2,991 |
| Requests | 52 | 45 | 61 |
| Tokens read, each second | 24.7 | 20.1 | 21.0 |
| Tokens written, each second | 2.60 | 7.14 | 6.78 |

The answers differ between setups with the same seed, so the seconds also hold different numbers of requests. Two layers put 256 MiB of the model on the graphics processor and bring no clear gain. Each case ran once.

**Records of two graphics cards.** The whole model, its cache and the work buffers are on the card: 13,399 MiB, so a card with 16 GB is enough and one with 12 GB is not. The program is the source of `ee695a9`; model file, server commit, window, seeds and the 32 cases are the same everywhere. The records of the T4 are in `results/ee695a9-t4`, those of the L4 in [2098528c](https://github.com/aistar-au/vexcoder/tree/2098528c/tests/fixtures/runtime_contract/inference/live/results/ee695a9-l4).

| 32 cases together | Linux x86, CPU, 16 GB | T4, 16 GB, free Colab session | L4, 24 GB |
| --- | ---: | ---: | ---: |
| Passed, both judges | 30 | 30 | 31 |
| Seconds | 16,510 | 962 | 476 |
| Tokens read, each second | 27 | 752 | 2,118 |
| Tokens written, each second | 3.4 | 53.3 | 84.8 |

Both failures on the T4 are `survey` with seed 1, once on each protocol. The answer is right, but the model also wrote a file with the answer, which nobody asked for, so the case fails. The judges name context management as the cause, because one of the four facts had left the last request. The unasked file is the only thing that fails, so it is a choice of the model. The first request is the same as on the L4, where the model chose other tools. The same seed does not give the same answer on another card.

**Not shown:** Vexcoder with a window above 8,192, other models, a part of the model on an NVIDIA card, and how often a task succeeds beyond one to three seeds. The runs are few and the scenes small, so 30 of 32 is no rate for other work.

**Not joined:** the final answer request without tool definitions (`9d755f9`, 4 of 4 runs). It changes the program, so it needs its own live runs with the integrated one.

## 9. Sources

Links to the props server and to model pages stay in the pull request body, because the naming gate excludes those names. Paths are at the pin.

| Claim | Source | Kind |
| --- | --- | --- |
| Automatic window without a graphics processor uses total memory minus 1,024 MiB | `common/fit.cpp` L443-456 | Source, run |
| Four slots and a shared pool when the number is automatic | `tools/server/server.cpp` L156-160 and upstream issue 17989 | Source, report |
| A shared pool gives every slot the whole window | `n_ctx_seq` in the context source, L467-471 | Source |
| 8,192 MiB for old prompts, and it is optional | `common/common.h` L688, `common/arg.cpp` L1759-1767 | Source |
| The cache is allocated for the whole window at load | The cache source, L263-264 | Source, run |
| Which weight formats are rearranged | `ggml/src/ggml-cpu/repack.cpp` L4978-5149. The doubled memory is also upstream issue 19578, closed without an answer | Source, run, report |
| Work of layers on the CPU can still go to a graphics processor | `ggml/src/ggml-backend.cpp` L1436-1443, `--no-op-offload` | Source |
| Reasoning levels are read from the template and an unknown one is refused | `/props`, `chat_template_caps` | Source, run |
| Reasoning limit per request, both protocols | `tools/server/server-common.cpp` L1740-1751, `tools/server/server-chat.cpp` L660-666 | Source, run |
| A text field with a number in it falls back to its default | `tools/server/server-common.h` L46-58 | Source |
| A stop text ends with the normal reason | `tools/server/server-task.cpp` L385 and L467 | Source |
| Refusal is HTTP 400 with both numbers under `error` | `tools/server/server-common.cpp` L133-136, `tools/server/server-task.cpp` L1640-1648 | Source |
| Text parameters are read as text by schema | `common/chat-auto-parser-generator.cpp` L390-399 | Source |
| Schema keywords that the server reads | `common/json-schema.cpp` L149-330 | Source |
| Frames, line ends and comments of an event stream | The HTML standard, section "Server-sent events" | Standard |
| `--exit-code` of `ls-remote` gives 2 when no ref matches. `write-tree` names the tree of the index | Git manual, `git-ls-remote`, `git-write-tree`. Section 6.2 | Manual, run |
| Fields `headRefName`, `headRefOid`, `headRepositoryOwner`, `baseRefName`, `number` and `attempt` | `gh` 2.89.0, `pr view --json` and `run view --json` without a field print the list | Run |
| Schema language | JSON Schema, Draft 2020-12 | Standard |
| Channels, recipients and the call mark of the 20B model | `docs/format.md` of its format repository at `abd677f7ac962629c808197caa1feb9e3e95d2b0`, L195-222 and L397-402 | Source |

**Run setup.** Props server built from the pin. Models from a public container registry, SHA-256 checked: the 20B 4-bit file `10fe673d…`, the 8B 4-bit file `120307ba…`, and the 30B coder 4-bit file `2841aa31…`, which was converted here to 3 bits (`Q3_K_S`, 3.48 bits per weight). Options as in 2.2, `--ctx-size 8192`.
