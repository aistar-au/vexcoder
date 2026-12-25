# Ingress cases

[Specification](../../../../TASKS/REF-05-16gb-local-inference.md) · Program under test: [P00, 7e90e02ab3af3d242d9cc39484b76e88329d3c41](https://github.com/aistar-au/vexcoder/commit/7e90e02ab3af3d242d9cc39484b76e88329d3c41)

A scripted model server sends fixed streams to the real program. The command of the calls adds one line to a file, so the lines are the executions. No model and no network are needed. New permanent cases are written in Rust, and these move there: [section 6.5](../../../../TASKS/REF-05-16gb-local-inference.md#65-python-regression-cases-that-move-to-rust).

| File | Content |
| --- | --- |
| `cases.py` | 50 cases for both protocols. `cuts` ends a stream at every byte. `long` checks long pulses |
| `fallback.py` | Streams that stop early, and a question that is too long. Prints, does not judge |
| `budget.py` | 34 window cases for both protocols: windows from 4,096 to 131,072, no reported window, refusals, settings, files that are read again. On the chat route it reports the prompt length only when asked, as the props server does |
| `cut_call.py` | 128 cases. 94 for a tool call that the output limit cuts or whose arguments are wrong, without and with a reported prompt length, two of them read the events of the local API. A cut call gets one more request in a pulse. Wrong arguments get one correction, and again after accepted calls. 34 for arguments of 100 to 900 KiB with a missing, true, too low and too high report: both protocols admit and refuse alike |
| `read_parts.py` | 2 cases, one for each protocol. A long file in three parts: the local API and the model get the same range and next offset, and every line |
| `results-p00.txt` | P00. **The failures are the defects of the specification, section 1.1** |
| `results-p05a.txt` | The same runs with P05a. Four cases still fail |
| `results-p05b.txt` | With P05b. All 47 cases pass |
| `results-p08a.txt` | With P08a, all suites. Also `budget.py` with P05b |
| `results-p05c.txt` | With the single tool registry, all suites |
| `results-p05d.txt` | With complete arguments in the task document, all suites |
| `results-d4.txt` | With the second request for a cut call, all suites. `cut_call.py` also with the program before it |
| `results-p08b.txt` | With removed results that can be read again, all suites. `budget.py` also with the program before it |
| `results-p08c.txt` | With the range and the next offset of a part, all suites. `read_parts.py` also with the program before it |
| `results-p08d.txt` | Without the arguments in a failed native result, all suites. Tokens of the request before and after |
| `results-p05e.txt` | With one limit and one parse for the arguments of a call, all suites |
| `results-replay.txt` | Every recorded answer of a real model through the stream parser again, in every way it can arrive. Also with the program before |
| `replay-records.txt` | The 221 records of that run, with their sums |
| `SHA256SUMS` | Checksums |

## Run

```bash
cargo build --bin vex
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/cases.py
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/cases.py long
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/cases.py cuts
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/fallback.py
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/budget.py
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/cut_call.py
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/read_parts.py
```

Needs Python 3.9 or later, Git and `sh`. Exit code 1 means that a case failed. The program runs in temporary folders with approvals switched off, and the only commands are `echo`, `date` and `cat`.

## Rules

- A case that fails stays here. The contract decides what is correct, not the parser.
- `runs 1 of 0` means: ran once, should not run.
- Values between tags have no type, so the tool's schema gives them one. JSON keeps its types, also when the model wrote it as text.

## Window cases

`budget.py` plays a server that counts four characters as one token, so the token numbers are not those of a real model. Each case runs 11 tool calls with long results and then an answer.

- `start unchanged 9 of 11` means: 9 of 11 follow-up requests began with the whole request before them, so a server can reuse its cache.
- Every request must hold the question, no refused request is sent again, and prompt plus answer must fit the window.
- At 4,096, and at about 5,000 without a reported window, the instructions and the tools leave too little room. The pulse must fail with `context_too_small`, exit code 1 and no second try of the same prompt.

## A defect that only these cases found

While P05b was written, one build passed all 939 Rust tests and only 45 of the 47 cases. `tagged text only` failed for both protocols: the runtime gives every call its own identifier, and the mark for "values without a type" was lost there. The Rust test had used a text field, which needs no type. It now covers integer, boolean, string, array and object.

## Two defects in the record of a call

Both came with P05a, whose check for repeated calls reads the task document. All 47 cases and all Rust tests passed with them.

1. The document ignored the arguments that arrive after the start of a call, so it held `{}`. Six different commands without output looked like one command six times, and the pulse failed after four. P00 ran all six. Three cases cover it now, and the results of P05a to P05c were made without them.
2. The document held the arguments as the model wrote them, not as the tool received them: `file_path` for `path`, the text `"1"` for the number `1`. It now takes them after the schema check, so native calls, written JSON and tags give the same record.

The limit for repeated calls did not change.

## Cut calls

The server ends an answer inside a tool call and gives the output limit as the reason.

- The call never starts, so asking again cannot repeat anything. There is one more request for it, with twice the output room where the window has it. A second cut ends the pulse with `incomplete_tool_call`.
- The task document and the local API show the call as `cancelled`, with a line that says at how many tokens it was cut. It has no result, so it is no failed command and no changed file.
- A text answer that is cut, or a lost connection, is not a cut call. There is no second request for it.
- Headless output shows `incomplete_tool_call`, but not a cut call that worked the second time.

## Defects that only the local API cases found

No Rust test started the HTTP listener, and none read all events of one call.

1. The listener ended every connection with a panic.
2. Every change of state was sent as a new started call with a new identifier, and `cancelled` was never sent.
3. Blocks and events of one call had different identifiers.

The API cases need one start and one identifier for each call, from the first block to the result.

## Defects that only the recorded answers found

`tests/ingress_replay.rs` sends the 1,943 answers of the recorded runs through the stream parser again and compares them with a second reader. The parser and the normalizer read all of them right. The steps beside them did not.

1. A step after the normalizer dropped each piece of text that was equal to the start of the answer: `1889` became `889`, and list signs and closing code fences went missing. 2 of 189 runs lost a letter, on both protocols. `append_text_delta` now passes on every piece. The case is in `src/state/conversation/tests/repeated_text.rs`.
2. A frame below 1 MiB was refused with `sse_buffer_overflow` when the same piece from the network held the start of the next frame, because the limit counted both. It now counts one frame.

One difference between the protocols is open. `input` of the token counts holds the cached part on chat-compat, and not on messages-v1. The total is equal.
