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
  each result. A line of 20,000 letters of two bytes then takes 17 to 20 pages, inside the default
  of 24 rounds. The case with 300 characters takes at least 67 pages. It is only a test of the page
  driver, across pulses, and no live pulse is expected to finish it.
