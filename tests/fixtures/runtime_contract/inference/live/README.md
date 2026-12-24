# Two recorded runs through the local API

[Specification](../../../../../TASKS/REF-05-16gb-local-inference.md), section 3.1. These runs check that a real model works with the runtime contract. They say nothing about speed and are not part of the comparison in `../matrix.json`.

| | chat-compat | messages-v1 |
| --- | --- | --- |
| Program | commit `5aed2b8`, SHA-256 `77527f85b6bd09fc4adaae4baf627bb3ef285ea24b73f6d6f063c450c971c867` | the same |
| Task | Read `settings.toml`, change one value, read it again, answer from the file | the same |
| Requests to the model, tool calls | 4, 3 | 4, 3 |
| Checks that fail | 0 | 0 |
| Events of the local API | 333 | 333 |
| Peak memory of the server | 12,920 MiB | 13,409 MiB |

Setup as in [the other records](../README.md): the same model file, server options, window of 8,192 and seed 1. The project was a new Git repository with one file. The approval was given over the API.

| File | Content |
| --- | --- |
| `chat.record.json`, `messages.record.json` | Every request to the model, every answer as it was streamed, every event of the local API, the file before and after |
| `live.py` | `record` makes a record, `mock` does it with a scripted server, `check` reads only the records |
| `check.txt` | Output of `check` |

```bash
cd tests/fixtures/runtime_contract/inference/live
python3 live.py check .
VEX=../../../../../target/debug/vex python3 live.py mock /tmp/trial chat
```

`check` needs the Python package `jsonschema`. It is a research tool and no part of the program.

**What the check compares.** The question and the newest results are in every request. Each call of the server is the same call in the runtime. The arguments fit the schema that was sent. One runtime name goes from the start of a call to its result, the API and the next request. The status is typed, although the file contains the words denied, cancelled and error. The file on disk has the one change. Every event fits `schemas/runtime_envelope_v1.json`. Eight kinds of damage to a copy of each record were tried, and `check` rejected all 16.

**Credentials.** The records hold only the names of the request headers. The runs used no real key.

## Not shown

- One run for each protocol. This is no rate of success.
- No context was removed, because the task is short. Section 3.1 has a run where it was.
- An approval does not name its call, and the name that the provider gave a call is not kept. Both belong to issue 453.
- The local API used the default window of 8,192, which is the window of the server here. It does not ask the server. This is defect B21.
- Both answers say that both values were updated. The model changed one, and the other already had its value. The two numbers are right.
- No denied, cancelled or cut call. The cases in `../../ingress` cover those with a scripted server.
