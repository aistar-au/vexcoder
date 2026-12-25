# 32 runs with the whole model on a graphics card

The eight scenes with the seeds and protocols of the 32 published runs of `99e0caf` and `88105d6`. **31 of 32 pass.** 25 December 2026, 00:52 to 01:06 UTC.

| | |
| --- | --- |
| Program | `ee695a9a127adcf5e477648cba642b60e9599071`, unchanged, release build, SHA-256 `d6138c76508f3c9e80553d2faf9174de1569f660c68f9b254a1a439428a55135`. Its default of 24 rounds |
| Model | 13,292,481,120 bytes, SHA-256 `8c3c5cb77c4591dd958a96b7131e49394a4140d5de2177d8ce7395b51ee995b0`, the file of all published runs. Made again on this machine from the public 4-bit file, and the sum is the same |
| Server | `b73db588ec6e54fec6a08850c596d951e0731901` with its graphics part, SHA-256 `d5b5a980312a66d7e17c9c1ba1c04402cb56b4a2f9f757b16b33b09c6dbda9b9`. Its libraries: `libraries.txt` |
| Options | `-ngl 999 --no-repack --ctx-size 8192 --parallel 1 --cache-ram 0 --jinja -lv 4 --seed SEED`. A new server for each run, one at a time |
| Card | L4, 23,034 MiB, driver 580.82.07. All 49 of 49 layers on it: model 12,543 MiB, context 768 MiB, compute 88 MiB, 13,399 MiB together |
| Machine | A hosted notebook, 12 processors at 2.20 GHz, 52 GB of memory, Linux 6.6.159, no swap |
| Runner | `hardware.sh` of the program's commit and its recorder in Rust, nothing changed |

## Results

This run / the published one. Tokens are of this run: read / written.

| Scene | Seed | Protocol | Here | Published | Requests | Tokens | Seconds |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `edit` | 1 | chat | pass | pass | 4 / 4 | 3,648 / 305 | 5 / 195 |
| `edit` | 1 | messages | pass | pass | 4 / 4 | 3,648 / 305 | 5 / 202 |
| `broken` | 1 | chat | pass | pass | 6 / 6 | 3,769 / 407 | 7 / 244 |
| `broken` | 1 | messages | pass | pass | 6 / 6 | 3,769 / 407 | 7 / 240 |
| `fix` | 1 | chat | pass | pass | 10 / 9 | 7,956 / 1,011 | 17 / 450 |
| `fix` | 1 | messages | pass | pass | 10 / 9 | 7,907 / 979 | 16 / 453 |
| `fix` | 2 | chat | pass | pass | 10 / 9 | 7,919 / 1,000 | 16 / 460 |
| `fix` | 2 | messages | pass | pass | 10 / 9 | 7,944 / 980 | 16 / 477 |
| `fix` | 3 | chat | pass | pass | 13 / 9 | 7,494 / 1,028 | 17 / 554 |
| `fix` | 3 | messages | pass | pass | 12 / 9 | 7,471 / 1,007 | 16 / 681 |
| `survey` | 1 | chat | pass | pass | 8 / 8 | 8,075 / 637 | 12 / 429 |
| `survey` | 1 | messages | pass | pass | 8 / 8 | 8,075 / 637 | 12 / 435 |
| `survey` | 3 | chat | pass | pass | 12 / 13 | 11,525 / 859 | 19 / 916 |
| `survey` | 3 | messages | pass | pass | 12 / 13 | 11,525 / 859 | 18 / 932 |
| `survey` | 5 | chat | pass | pass | 12 / 11 | 11,555 / 839 | 18 / 678 |
| `survey` | 5 | messages | pass | pass | 12 / 11 | 11,555 / 839 | 18 / 717 |
| `cut` | 1 | chat | pass | pass | 6 / 5 | 4,639 / 2,289 | 29 / 697 |
| `cut` | 1 | messages | pass | **fail** | 5 / 6 | 4,597 / 2,273 | 28 / 785 |
| `cut` | 2 | chat | pass | **fail** | 5 / 6 | 4,597 / 2,119 | 27 / 822 |
| `cut` | 2 | messages | pass | pass | 5 / 5 | 4,598 / 2,232 | 28 / 577 |
| `correct` | 1 | chat | pass | pass | 20 / 13 | 13,781 / 1,856 | 31 / 599 |
| `correct` | 1 | messages | **fail** | pass | 12 / 18 | 8,166 / 1,194 | 19 / 809 |
| `correct` | 3 | chat | pass | pass | 10 / 11 | 8,223 / 885 | 15 / 793 |
| `correct` | 3 | messages | pass | pass | 10 / 11 | 8,223 / 888 | 16 / 877 |
| `same` | 1 | chat | pass | pass | 9 / 8 | 3,979 / 473 | 8 / 217 |
| `same` | 1 | messages | pass | pass | 9 / 8 | 3,979 / 473 | 8 / 214 |
| `same` | 3 | chat | pass | pass | 9 / 7 | 3,951 / 544 | 9 / 204 |
| `same` | 3 | messages | pass | pass | 9 / 7 | 3,951 / 544 | 9 / 198 |
| `reread` | 1 | chat | pass | pass | 5 / 5 | 8,636 / 281 | 7 / 427 |
| `reread` | 1 | messages | pass | pass | 5 / 5 | 8,636 / 281 | 7 / 426 |
| `reread` | 3 | chat | pass | pass | 5 / 5 | 8,636 / 295 | 7 / 414 |
| `reread` | 3 | messages | pass | pass | 5 / 5 | 8,636 / 295 | 7 / 387 |

The model read 231,063 tokens and wrote 29,021 in 451 s. All runs took 474 s here and 16,509 s in the published records, on 4 processor cores without a card.

- **`correct` 1 on messages-v1 fails, and the cause is inference.** The model corrected both mistakes and all tests pass. It also wrote a third file, `shop/__init__.py`, that the task does not need, and the scene allows only the two changes. The program ran exactly the calls that the model sent. Later runs showed that the words of the program have a part in it: the model had read that file, which is empty, and was told `file has 0 lines, offset 1 is past end`. See `ee695a9-l4-seeds`.
- `cut` 1 on messages-v1 and `cut` 2 on chat-compat fail in the published runs, because the last answer repeats the file and ends at the limit of 800 tokens. Here the last answers are short, and both pass.
- The same seed gives other words on other hardware. So verdicts can be compared, texts and numbers of requests cannot.
- Each case ran once. 31 of 32 is no rate for other work.

## Tool calls

246 calls started, 230 completed, 12 failed and 4 were cut. No call ran twice, and the model went on after each failure.

| Calls | What happened |
| --- | --- |
| 4 `write_file`, scene `cut` | Cut by the limit of 800 tokens, as planned. None ran. Each was asked for once more with twice the room and then ran |
| 2 `edit_file`, scene `broken` | The recorder takes `new_str` out of the first change, as planned. Refused, then sent again whole |
| 4 `run_command`, `fix` 3 | The whole line as the program name: `ls -la`, `python3 test_shop.py`. Refused with the right form in the answer, then sent in that form |
| 4 `list_directory` of `data`, 2 `read_file` of `marks.txt` | The folder and the file do not exist yet |

| Scene | Runs | Searches | `read_file` | Other calls |
| --- | --- | --- | --- | --- |
| `fix`, `correct` | 10 | **0** | 37 | 70 |
| `survey` | 6 | 30 | 28 | 0 |
| `broken` | 2 | 2 | 4 | 4 |
| `edit`, `cut`, `same`, `reread` | 14 | 0 | 30 | 41 |

**Not shown: that the program finds code well.** In the ten runs that repair code the model listed the folder and read whole files. The folder has three small files, so this works, and no run had to find a place in a large source with a search and change it there.

## Checks after the runs

| Check | Result |
| --- | --- |
| Sums of the records, `records.sha256` | Right |
| Second judge, `scenes.py` through `review.sh` | The same 32 verdicts |
| First judge again on another machine, `every_record_has_the_verdict_that_is_published` | The same 32 verdicts |
| All 278 answers through the stream parser, and a second reader, `tests/ingress_replay.rs` | No difference |
| Text of each answer in the events of the local API | Complete in all 32. The defect that drops repeated text, corrected after `ee695a9`, touched none of them |

## Files

| File | Content |
| --- | --- |
| `*.record.json.gz` | Every request to the model, every answer as it was streamed, every event of the local API, the files before and after |
| `records.sha256` | Sums of the unpacked records |
| `verdicts-compressed.json` | The verdicts. An empty list is a passed run |
| `setup.txt`, `libraries.txt`, `card.txt` | Program, model, server, options, libraries with their sums, card and driver |
| `progress.txt`, `memory.txt` | Output of the runner, and the memory on the card for each run |
| `server-logs.tgz` | The log of the server for each run |

```bash
L=tests/fixtures/runtime_contract/inference/live
$L/review.sh /tmp/review $L/results/ee695a9-l4
VEX_LIVE_RESULTS=/tmp/review/ee695a9-l4/flat cargo test --quiet --test runtime_integration every_record_has
```
