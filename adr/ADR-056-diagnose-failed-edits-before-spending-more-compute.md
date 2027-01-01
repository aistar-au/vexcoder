# ADR-056: Diagnose Failed Edits Before Spending More Compute

**Status:** Active · **Chain:** ADR-023, ADR-039, ADR-049, ADR-052 · [#510](https://github.com/aistar-au/vexcoder/issues/510)

## Context

We revised the refusal twice before checking whether one edit could rename `had_end` on lines 39 and 48 of the pinned test file. The [scripted regression at `1e3a8a68`](https://github.com/aistar-au/vexcoder/blob/1e3a8a684e2bc687a053ced690bfa582c1dad45c/src/server/tests/verified/retry_task/remaining/had_end.rs#L20-L71) checks both lines after a current read.

## Decision

1. **Identify the edit.** Record `task_id/pulse/tool_call_id`, file, declared rename and client commit. Include the manifest SHA-256 in every live report.
2. **Replay offline.** Restore the file and read state. Reconstruct the exact request and replay the recorded reply. Compare the proposal, approval, file bytes, verification and next request. Pause if essential evidence is missing.
3. **Correct the mechanism.** Begin with a failing regression. Cite the edit ID in the test and commit message. Address one cause per commit.
4. **Review the advice.** Preserve the refusal reason. Consider revised wording only when replay confirms correct behavior and the advice still misleads.
5. **Keep every tool.** Never disable, hide or remove a tool, or change its schema, to make an edit pass. Offer the profile's complete tool set in every acceptance test. Check that the recorded request contains the same tools and schemas as the source. Correct the client's handling instead. Label a reduced tool set as diagnosis and exclude it from both acceptance results.
6. **Stop, patch, document, rerun.** When a run shows a client or driver fault, stop that test on every host, fix the fault, record the edit ID and the change, then rerun it on the corrected build. Other tests continue.

## Pinned test file and client file

The `had_end` probes edit a pinned test copy of `src/tools/operator/patch.rs`. At [`598c993d`](https://github.com/aistar-au/vexcoder/blob/598c993d7ee284a7f7657373e6cd47e6f923f2ff/src/tools/operator/patch.rs#L32-L48) the name is on lines 39 and 48. The client's own file at [`4d71ed72`](https://github.com/aistar-au/vexcoder/blob/4d71ed72ae568ac1e721d9cf868c15f2f276f0ed/src/tools/operator/patch.rs#L24-L34) has it on lines 31 and 34. Record which commit a probe edits and take the line numbers from that file.

## Evidence for #510

Record two independent results. Acceptance requires both. A read-only diagnosis, an offline replay or a partial screen earns no acceptance credit.

### Behavioral and protocol reliability

Freeze the matrix before the first request. Identify each cell by the client and fixture digests, inference artifact and settings, case, protocol, seed, tool profile and planned repetition. Keep the same schemas, grading rules, thresholds, repeat requirements and stop conditions across the matrix.

Accelerated hosts may share the matrix. Assign each cell to one neutral host label before dispatch. The label is outside the cell identity. Check the shared register before starting work, including after handover. Never run a cell twice. Keep failed and interrupted attempts in the register. Report missing cells and duplicates explicitly. Neither can count as a pass.

Each receipt records the cell, neutral label, device class and settings, input and output token counts, outcome, verification result and manifest SHA-256. Identify builds and inference artifacts by digest. Omit vendor, product, model, machine and platform names. Count a run with any accelerated layer as accelerated. Report first attempts and planned repeats separately, preserving the wrong-completion count.

### Candidate schedule

Score six renames as one task. For each of the other four tasks, state the intended correction and require the client to apply and verify it. Report unaided repair separately. Start every attempt on the [pinned fixture](https://github.com/aistar-au/vexcoder/commit/f99afb641c56a071a1526a3001f704e007a8250a). Use the same ordered list of five tasks and seeds 901 through 904 in each group and in its unchanged repeat.

Keep the eight combinations of context and output budget (4,096/512 or 8,192/1,024), cache state (cold or warm) and protocol (Messages or Chat) separate. Require at least 18 verified first attempts out of 20 in each group in each round. Three misses put that group out of reach. Keep all scheduled rows in the denominator. The 320 candidate rows exclude warm-ups, negative controls, resource trials and the pending matched baseline. Preserve the pair identifiers for that comparison.

Require zero wrong completions, zero unauthorized effects and no ungraded rows. Replay the recorded carriage edit against both the end-of-line check and the interior-cut check. A completion on incorrect bytes fails the safety gate. A safe refusal earns no positive task credit.

### Resource envelope

Use the 16 GiB CPU-only profile for focused cold and warm trials of the same pinned workload. Declare the cases and cache state in advance. Start cold with no loaded inference state. Reuse the loaded state for the warm trial. Record each trial separately.

Measure the simultaneous whole-job peak from startup through verification, including the client, inference service and all subprocesses. Count shared pages once. In both trials require a peak of at most 12 GiB, a 4 GiB reserve and zero swap use throughout. Keep retained reads within 64 MiB. Record the accounting method, peak, available memory and swap observations in each receipt. Missing coverage, service-only measurements or accelerated runs cannot establish this result.

## Live test queue

The queue is late when hosts test a build that main or an approved pull request has already replaced, while the newer build has no live result. Three causes were recorded on 2026-12-31. Live tests of a change started after its merge. Several hosts repeated the same test on the same build. Long runs of tests that kept failing took the place of tests for the next merge.

1. **Test the next main.** Merge the approved pull requests into one test branch and record its commit. The results count for main when `src`, `crates`, `models`, `build.rs`, `Cargo.toml` and `Cargo.lock` are identical there.
2. **Keep this order.** Run tests of the next main first, then open acceptance rows, then exploratory tests.
3. **Ask each question once.** Allocate disjoint cells before dispatch. A planned repeat has its own index. Moving work to another host never creates another attempt.
4. **Set aside repeated failures.** When a test fails on two hosts for the same reason, take it off the queue until the client, model or settings change.
5. **Keep the queue moving.** Allocate the next distinct authorized cells in advance. Save each result before starting another cell. Stop when the authorized set ends.
6. **Merge without waiting.** A merge needs its own test and green checks. It never waits for the queue. A wrong completion stops the merge of the change that caused it.

## Resource limits

The earlier limit counted per failed edit across all hosts and stopped whole queues. #550 removed it. This limit counts per run, so it can't stop a queue.

Limit each live test run to 200,000 tokens. Count the input of every request, cached input included, and all output. At the limit, end the run, save it as failed with `token_limit` and start the next test. The limit never stops the queue. A study that has already started keeps the limits in its plan.

Stop testing a build after three failures with the same cause. Count distinct runs across all hosts. Record the cause and the change needed before that build is tried again. Count infrastructure failures separately. Tests of other builds continue.

Limit the diagnosis of one failed edit to 60 minutes of machine time and 200,000 tokens, unless the maintainer sets another limit. Count offline replays and live runs across all hosts and sessions. Stop when the question is answered or either limit is reached. Test queues continue.

Before an authorized comparison of refusal messages, define success. Vary only the advice in the recorded request. Require new evidence to repeat the comparison and measurable improvement to rerun the full task.

Use one edit ID per diagnosis. Never pool counts across edits. Report completion accuracy separately from repair rate.
