# ADR-056: Diagnose Failed Edits Before Spending More Compute

**Status:** Active · **Chain:** ADR-023, ADR-039, ADR-049, ADR-052 · [#510](https://github.com/aistar-au/vexcoder/issues/510)

## Context

We revised the refusal twice before checking whether one edit could rename `had_end` on lines 39 and 48 of the pinned test file. The [scripted regression at `1e3a8a68`](https://github.com/aistar-au/vexcoder/blob/1e3a8a684e2bc687a053ced690bfa582c1dad45c/src/server/tests/verified/retry_task/remaining/had_end.rs#L20-L71) checks both lines after a current read.

## Decision

1. **Identify the edit.** Record `task_id/pulse/tool_call_id`, file, declared rename and client commit. Include the manifest SHA-256 in every live report.
2. **Replay offline.** Restore the file and read state. Reconstruct the exact request and replay the recorded reply. Compare the proposal, approval, file bytes, verification and next request. Pause if essential evidence is missing.
3. **Correct the mechanism.** Begin with a failing regression. Cite the edit ID in the test and commit message. Address one cause per commit.
4. **Review the advice.** Preserve the refusal reason. Consider revised wording only when replay confirms correct behavior and the advice still misleads.
5. **Keep every tool.** Never disable, hide or remove a tool, or change its schema, to make an edit pass. Offer the profile's complete tool set in every test. Check that the recorded request contains the same tools and schemas as the source. Correct the client's handling instead. A run with fewer tools is not acceptance evidence.
6. **Stop, patch, document, rerun.** When a run shows a client or driver fault, stop that test on every host, fix the fault, record the edit ID and the change, then rerun it on the corrected build. Other tests continue.

## Pinned test file and client file

The `had_end` probes edit a pinned test copy of `src/tools/operator/patch.rs`. At [`598c993d`](https://github.com/aistar-au/vexcoder/blob/598c993d7ee284a7f7657373e6cd47e6f923f2ff/src/tools/operator/patch.rs#L32-L48) the name is on lines 39 and 48. The client's own file at [`4d71ed72`](https://github.com/aistar-au/vexcoder/blob/4d71ed72ae568ac1e721d9cf868c15f2f276f0ed/src/tools/operator/patch.rs#L24-L34) has it on lines 31 and 34. Record which commit a probe edits and take the line numbers from that file.

## CPU and GPU results

Record the device settings with every live run. A run that places any model layer on a GPU is a GPU run. Report CPU and GPU results separately. A GPU run never counts toward a CPU gate.

## Live test queue

The queue is late when hosts test a build that main or an approved pull request has already replaced, while the newer build has no live result. Three causes were recorded on 2026-12-31. Live tests of a change started after its merge. Several hosts repeated the same test on the same build. Long runs of tests that kept failing took the place of tests for the next merge.

1. **Test the next main.** Merge the approved pull requests into one test branch and record its commit. The results count for main when `src`, `crates`, `models`, `build.rs`, `Cargo.toml` and `Cargo.lock` are identical there.
2. **Keep this order.** Run tests of the next main first, then open acceptance rows, then exploratory tests.
3. **Ask each question once.** Never repeat the same test, API, sampling value, build and settings on a second host, unless the host is the question or the study plans the repeat.
4. **Set aside repeated failures.** When a test fails on two hosts for the same reason, take it off the queue until the client, model or settings change.
5. **Leave no host idle.** Give every host its next two tests in advance. Save a failed run and start the next one.
6. **Merge without waiting.** A merge needs its own test and green checks. It never waits for the queue. A wrong completion stops the merge of the change that caused it.

## Resource limits

The earlier limit counted per failed edit across all hosts and stopped whole queues. #550 removed it. This limit counts per run, so it can't stop a queue.

Limit each live test run to 200,000 tokens. Count the input of every request, cached input included, and all output. At the limit, end the run, save it as failed with `token_limit` and start the next test. The limit never stops the queue. A study that has already started keeps the limits in its plan.

Stop testing a build after three failures with the same cause. Count distinct runs across all hosts. Record the cause and the change needed before that build is tried again. Count infrastructure failures separately. Tests of other builds continue.

Limit the diagnosis of one failed edit to 60 minutes of machine time and 200,000 tokens, unless the maintainer sets another limit. Count offline replays and live runs across all hosts and sessions. Stop when the question is answered or either limit is reached. Test queues continue.

Before an authorized comparison of refusal messages, define success. Vary only the advice in the recorded request. Require new evidence to repeat the comparison and measurable improvement to rerun the full task.

Use one edit ID per diagnosis. Never pool counts across edits. Report completion accuracy separately from repair rate.
