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

`real_edits.py mock OUT` plays a right, a wrong and a lazy model against every task on both
protocols. All 88 trials get the grades that they should.
