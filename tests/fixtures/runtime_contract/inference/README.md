# Inference records

[Specification](../../../../TASKS/REF-05-16gb-local-inference.md), sections 3.1 and 8. `requests.py` is a research tool and no part of the program.

```bash
cd tests/fixtures/runtime_contract/inference
python3 requests.py table exec-chat-p00.log exec-chat-p00.json
```

| Record | Program | Route |
| --- | --- | --- |
| `exec-chat-p00.log` | P00, 7e90e02ab3af3d242d9cc39484b76e88329d3c41 | `/v1/chat/completions` |
| `exec-chat-p05a.log` | P00 with a trial version of P05a, before `505f9d6` | `/v1/chat/completions` |
| `exec-messages-p05a.log` | P00 with a trial version of P05a, before `505f9d6` | `/v1/messages` |
| [`matrix.json`](matrix.json) | Fixed history and budget, programs of 765f203. 12 runs, seeds 1 to 3. The specification has their SHA-256 | both |
| [`replays.json`](replays.json) | Seed 3 again with every request recorded: programs of 765f203 with and without P08a, 5aed2b8 and b0afccf. 5 runs. `source` and `program_sha256` name the program | both |
| [`live/`](live/README.md) | 5aed2b817ad3b54b9c7b9b0e9b0a85e145722c71, through the local API | both |

`SHA256SUMS` covers `matrix.json`, `replays.json` and `live/`.

In `matrix.json`, `reread` is the number of prompt tokens processed after the initial request. New text is part of it, so it is more than what was read twice. In `replays.json` it is `read_after_first`, and `requests_sha256` names the full recording, which is not in the repository.

In `matrix.json` a person set `answer_has_name` after reading the answer. `status` and `exit` only say how the pulse ended. The logs of these runs are not in the repository. `log_sha256` names them, and `timing` holds the reduced lines.

`stop_text.py` asks the same model with and without the stop text of defect D3. `stop-text.txt` is its output.

Setup: props server at b73db588ec6e54fec6a08850c596d951e0731901, a 3-bit mixture-of-experts coder with 30B weights (12.4 GiB), window 8,192, one slot, no graphics processor, 4 virtual x86 cores, 16,087 MiB, no swap. One run each, except in `matrix.json`. Question: `Read Cargo.toml and tell me the package name.`

## Changes to the logs

The original logs contain names that the naming check of this repository rejects. They are not in the repository. Their checksums only show that a copy is the same one.

1. The path of the model file became `MODEL_FILE`, and other temporary paths became `PATH`.
2. Rejected names became `NAME`.
3. Lines after the last request of the run were removed. They belong to the next program start.

The tables from the original and from the changed log were compared after steps 1 and 2 and are equal.

| Stage of `exec-chat-p00.log` | Requests | SHA-256 |
| --- | --- | --- |
| Original | 1 to 14 | a5a319aa5ba9a6154da65fa79ffc54241029c5cdc029e9986faecb82c68a7166 |
| After steps 1 and 2 | 1 to 14 | 4d1593d6c1c0aac72ab17324ca99499c33dda38429ea70b5730eade4f92c3e2b |
| After step 3, the file here | 1 to 12 | a8036f36a433e6c46acfa8cc3aaf4e502b8ce8326ff7688f82578394a9f7003a |

Step 3 was not needed for the other two:

| File | SHA-256 |
| --- | --- |
| `exec-chat-p05a.log`, original | 7e17c1de41f87c5026bafd3cb044bc5392152fdc919655e5cee5a51eb489ae41 |
| `exec-chat-p05a.log`, after steps 1 and 2, the file here | c57efaf8dcd71dc4abba922057d6902a78dd63d5504af46cc54ed69ace98a7e2 |
| `exec-messages-p05a.log`, original | e18bad2bbc305207cd775921f377c8855193bd8514a0f5c9a89dd01d70bf03f7 |
| `exec-messages-p05a.log`, after steps 1 and 2, the file here | 0f6a059dd2b6aff940525584e6dd9754c97688e24c9d2a418dadb29a2279fc76 |
