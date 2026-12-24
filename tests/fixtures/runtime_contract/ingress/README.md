# Ingress cases

[Specification](../../../../TASKS/REF-05-16gb-local-inference.md) · Program under test: [P00, 7e90e02ab3af3d242d9cc39484b76e88329d3c41](https://github.com/aistar-au/vexcoder/commit/7e90e02ab3af3d242d9cc39484b76e88329d3c41)

A scripted model server sends fixed streams to the real program. The command of the calls adds one line to a file, so the lines are the executions. No model and no network are needed.

| File | Content |
| --- | --- |
| `cases.py` | 47 cases for both protocols. `cuts` ends a stream at every byte. `long` checks long pulses |
| `fallback.py` | Streams that stop early, and a question that is too long. Prints, does not judge |
| `results-p00.txt` | P00. **The failures are the defects of the specification, section 1.1** |
| `results-p05a.txt` | The same runs with P05a. Four cases still fail and belong to P05b |
| `SHA256SUMS` | Checksums |

## Run

```bash
cargo build --bin vex
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/cases.py
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/cases.py long
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/cases.py cuts
VEX=target/debug/vex python3 tests/fixtures/runtime_contract/ingress/fallback.py
```

Needs Python 3.9 or later, Git and `sh`. Exit code 1 means that a case failed. The program runs in temporary folders with approvals switched off, and the only commands are `echo`, `date` and `cat`.

## Rules

- A case that fails stays here. The contract decides what is correct, not the parser.
- `runs 1 of 0` means: ran once, should not run.
- P05a adds these cases to the merge checks. The four open ones are listed there by name until P05b is in.
