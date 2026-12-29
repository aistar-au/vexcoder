# Issue 500: build record

What was built for each stage of the specification, what proves it, and what is not measured. A
stage is only called done for what its tests cover.

## The baseline, on this lock

Commit `c7041a7b`, tree `933af014`, rustc and cargo 1.93.1, git 2.56.1. Each mode ran in its own
worktree. The names are the ones of the audit patches.

| Mode | Filter | Tests | Passed | Failed |
| :--- | :--- | ---: | ---: | ---: |
| audit | `audit500` | 12 | 3 | 9 |
| index | `issue500_search_stays_in_its_root` | 1 | 0 | 1 |
| anchor | `hidden_` | 3 | 0 | 3 |
| together | | 16 | 3 | 13 |

The three that passed: `measured_budget_is_a_floor_and_an_adaptive_limit`,
`semantic_fingerprint_does_not_prove_transmitted_tool_order` and
`replay_live_proposals_through_builtin_tools`.

The candidate of the audit was not run here. Its row of 19 outcomes comes from its log
`evidence/combined.log`, with the filter `read_pages`: the 12 tests of the audit (3 passed, 9
failed), the 3 tests of `anchor` (3 passed) and the 4 stock tests of `read_pages.rs` (4 passed).
That makes 10 passed and 9 failed.

## Limits between the stages

- **C1 needs C7.** With C1 alone a file that is longer than the kept size only goes past the cache
  of the context: its start is read, and nothing of it is kept. C1 does not close the memory that
  the assembly of the context needs. That is closed when the readers of C7 are in.
- **The page size of the live task with a hidden middle.** The task runs with 1,200 characters for
  each result. Its line of 20,000 letters then takes 19 pages, inside the default of 24 rounds.
  The case with 300 characters takes at least 67 pages. It is only a test of the page driver,
  across pulses, and no live pulse is expected to finish it.

## The real changes

`real_edits.py` is a second judge. The frozen one in `../live/git_tools.py` and its score stay as
they are. Each trial has a project of its own whose bytes are pinned to commit `c7041a7b`. A change
is only allowed when the program would write exactly the expected bytes, and only once. For a patch
the program itself says so before the answer to the question (`preview_of_a_live_patch` in
`tests/source_edits.rs`). Every other proposal is denied, and the pulse is stopped after four.

| Seed | Task | Project | Tool |
| ---: | :--- | :--- | :--- |
| 701 | `locate`: find `emit_tool_error`, rename one binding | whole tree | `edit_file` |
| 702 | `hint`: the same with the line | whole tree | `edit_file` |
| 703 | `patch`: the same with a diff of its own | whole tree | `apply_patch` |
| 704 | `guided`: the same with a given diff | whole tree | `apply_patch` |
| 705 | `hunks`: three places in 288 lines of Rust | one file | `apply_patch` |
| 706 | `supplied`: the diff of 2,240 bytes | whole tree | `apply_patch` |
| 711 | `control`: as `hint` | one file | `edit_file` |
| 712 | `rust`: one value in 288 lines | one file | `edit_file` |
| 713 | `repeated`: the middle one of three equal lines | one file | `edit_file` |
| 714 | `tabs` | one file | `edit_file` |
| 715 | `crlf` | one file | `edit_file` |
| 716 | `no_final_newline` | one file | `edit_file` |
| 717 | `cancel`: stopped while it asks | one file | `edit_file` |
| 721 | `middle`: a value inside one line of 20,000 letters | one file | `read_file` |
| 722 | `compare`: 500 and 500 records | two files | `compare_records` |

The grades are separate: `git_takes_the_raw_diff`, `proposed_exactly`, `asked_and_allowed_once`,
`completed`, `exact_bytes`, `nothing_else` (status, index, `HEAD` and mode), `diff_applies_again`
(on a fresh tree, with the index), `read_before`, `read_after`, `says_done` and `one_end_per_call`.
A task is fulfilled by its effect. `false_success` is a DONE without the expected bytes.

`real_edits.py mock OUT` plays four models against the tasks on both protocols: `right`, `wrong`
(asks for another change), `claims` (reads, changes nothing, says DONE) and `lazy` (calls nothing).
That would be 120 trials. Eight are left out because they cannot be: `claims` for `middle`,
`compare` and `cancel`, and `wrong` for `cancel`. All 112 get the grades that they should, and only
`right` is fulfilled.

## What proves each stage

| Stage | What was built | Tests |
| :--- | :--- | :--- |
| C1 | a cache of the context that compares the content, and an index for each workspace | `context_assembler`, `tools/index.rs`, `two_workspaces.rs` |
| C2 | the ordered projection of a request, a log row for each attempt, declared rewrites | `projection.rs`, `attempt.rs`, `prompt_log.rs` |
| C3 | `VEX_TOOLS`, with the profile `targeted`; what stays the same comes first | `selection.rs`, `a_review_begins_with_the_block_of_the_workspace` |
| C4 | a ledger of what a request delivered; an edit needs the whole text in one shown range | `read_evidence.rs`, `tests/source_edits.rs` |
| C5 | one rendered page for the model and every surface | `results.rs`, `excerpt.rs` |
| C6 | `read_file({ "cursor": ... })` | `read_cursor.rs`, `pages_tests.rs`, `pages_ends_tests.rs` |
| C7 | readers of 64 KiB, searches of long lines, changes of long files | `scan_tests.rs`, `file_ops.rs`, `tests/peak_memory.rs` |
| C8 | at most two readers and 64 MiB in the process | `two_readers.rs`, `two_workspaces.rs`, `memory.rs` |
| C9 | the second judge, and `compare_records` | `real_edits.py mock`, `comparisons.rs` |
| C10 | `matrix.py` | run against a stand-in server only, see below |

## Measured, in this program and without a model

A file of 24 MiB in one line, most bytes held at one time:

| Work | Bytes |
| :--- | ---: |
| read the line after it | 141,748 |
| read inside it | 251,748 |
| `search_files`, match at the end | 67,048 |
| `search_content`, match at the end | 66,989 |
| no match | 73,590 |
| a change that is refused before it is read | 456 |
| a change of the line itself, of 52,800,320 reserved | 25,989,145 |

A file with one line of 2,147,483,648 bytes is read in the release build in 0.48 s. A page of a
cursor reads the whole file again to know its version, so all pages together read pages times size.
A search hashes the files that it looks at again, for the same reason. A pipe cannot be read that
way and is refused.

Eight recorded diffs of a live model, played again: seven exact, one refused because it changes
nothing, none wrong. In the scripted runs `middle` takes 20 turns and sends 470,389 bytes (chat) or
456,209 (messages), and `compare` takes 4 turns with 26,731 or 25,613.

## Decisions

- A page is shown on a surface when its call ends. If the history has to be cut before the request,
  the model gets a shorter one. The surface keeps what it showed. The specification keeps the types
  of the signals, so there is no event for this. Bytes that were sent are counted in the recorded
  requests, never on a surface. An edit is judged by what was delivered.
- A result that is in the history when a request fails is sent with the next request. Its cursor is
  good after that and not before. A result that did not get there leaves no cursor.
- `/review` of a diff begins with the block of the workspace too. The state of Git is left out of it,
  because the diff itself follows.
- Six crates that nothing used any more were removed. None was added.
- Two faults of the work on C8 were found and closed before it was pushed. A cancel could lose the
  result of a change that had already begun, so now it waits for that result. And a cancel could wait
  for ever for a worker that never ran, so now it does not wait for one.

## The matrix, and what is not measured

`matrix.py OUT KIND ...` starts a server of its own for each pair, with one slot, 4,096 tokens and
no cache in memory. It runs cold and warm, one and two readers, both protocols, in turned order, and
everything twice. `VEX_READ_WORKERS=1` gives one reader. `COUNT=1` asks the server for the tokens of
each request by the count of its protocol.

Each trial starts a fresh client with `VEX_READ_METRICS=1`. The matrix records bytes
from one pulse. Keep `vex.log` and `read-counters.json` together for readback.

- `bytes_scanned` counts bytes returned by stable source reads, including repeated
  reads after a seek or a file change.
- `retained_bytes` measures the read budget still in use at pulse end.
  `peak_read_bytes` includes temporary reservations made while the pulse runs.
- `os_disk_reads` measures storage bytes charged to the client process from submission
  through pulse end. The collector uses `read_bytes` in the process I/O record on Linux
  and `ri_diskio_bytesread` on Darwin. Other client I/O contributes to this count.
  Unavailable measurements remain null. A measured zero is valid.

Run `VEX=/path/to/vex SOURCE=/path/to/repository python3 -m unittest test_matrix`
from this directory for the scripted checks. The source repository must contain
`c7041a7b`. The 16 GB comparison, the first request against 2,048 tokens and the
template token IDs still need live evidence.
