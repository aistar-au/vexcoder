# New seeds with the whole model on a graphics card

All eight scenes on both protocols with seeds that no run had before: 101 to 120, fixed in the runner before the first of these runs. **266 of 274 pass.** 25 December 2026, 01:07 to 03:00 UTC. The queue was ended by hand after 17 whole rounds of 16 runs and two more runs, so 46 of the planned 320 runs are missing. No run that was made is left out.

Program, model, server, options, card and runner are those of `ee695a9-l4`, with the same sums: see `setup.txt`, `libraries.txt` and `card.txt`. The program is the one **before** the corrections of 25 December.

| Scene | chat-compat | messages-v1 | Both |
| --- | --- | --- | --- |
| `edit` | 17 of 17 | 17 of 17 | 34 of 34 |
| `broken` | 18 of 18 | 18 of 18 | 36 of 36 |
| `fix` | 15 of 17 | 15 of 17 | 30 of 34 |
| `survey` | 16 of 17 | 16 of 17 | 32 of 34 |
| `cut` | 17 of 17 | 15 of 17 | 32 of 34 |
| `correct` | 17 of 17 | 17 of 17 | 34 of 34 |
| `same` | 17 of 17 | 17 of 17 | 34 of 34 |
| `reread` | 17 of 17 | 17 of 17 | 34 of 34 |

The model read 1,797,597 tokens and wrote 228,729 in 3,511 s.

## The eight that fail

- **`survey` 114, both protocols: the history was cut before the last answer.** Request 24 held every line that the answer needs. The limit of 24 rounds was reached there. Request 25 asks for the final answer, and the cut for it took two exchanges away, one of them with the two default values. The model then made them up: 100 and 10 in place of 12 and 24. This is the open point of REF-05 on the cut before the final answer. The branch that leaves the tool definitions out of that request gives it about 2,500 tokens more room.
- **`fix` 108 and 114, both protocols: the model wrote a file that the task does not need.** It corrected both mistakes, and all tests pass. It also gave the empty `shop/__init__.py` a content. In each of these runs it had read that file before and was told `file has 0 lines, offset 1 is past end`. In `fix` 114 it said next that the file is not there. In all recorded runs of `fix` and `correct`, on every machine, 47 read the empty file and 5 of them wrote it. The other 89 did not read it, and none of them wrote it. So the words of the program have a part in this. They are corrected in the commit after these runs.
- **`cut` 101 and 104, messages-v1: the last answer ended at the limit of 800 tokens**, which this scene sets. The file was right. On chat-compat the same seeds gave a shorter last answer.

The same correction may matter for `correct` 1 on messages-v1 in `ee695a9-l4`, which is one of the five.

## Tool calls

1,920 calls started. None ran twice.

| Calls | What happened |
| --- | --- |
| 1,812 | Completed |
| 34 `write_file`, scene `cut` | Cut by the limit of 800 tokens, as planned. None ran. Each was asked for once more with twice the room, and all 34 then ran whole |
| 36 `edit_file`, scene `broken` | The recorder takes `new_str` out of the first change, as planned. All were refused, sent again whole, and ran |
| 22 `list_directory`, scene `cut` | The folder does not exist yet |
| 14 `run_command` | The whole line as the program name. Refused with the right form in the answer |
| 2 `edit_file`, scene `fix` | The old text was not in the file. Refused |

## Files

`records.tar.xz` has all 274 records as they were made, 271 MB unpacked. `records.sha256` has the sum of each, `verdicts-archive.json` the verdict of each. To judge them again with the recorder's judge:

    mkdir /tmp/seeds && tar -xJf records.tar.xz -C /tmp/seeds && cp verdicts-archive.json /tmp/seeds/verdicts.json
    VEX_LIVE_RESULTS=/tmp/seeds cargo test --test runtime_integration every_record_has_the_verdict

`server-logs.tar.xz` has the log of the model server for each run. The whole pack of the session has the SHA-256 `d855dcf9c846137e42c30e21439f08114ddedf7b67358391e5d743f0ffbda1b9`.
