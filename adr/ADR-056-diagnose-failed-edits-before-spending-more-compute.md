# ADR-056: Diagnose Failed Edits Before Spending More Compute

**Status:** Active · **Chain:** ADR-023, ADR-039, ADR-049, ADR-052 · [#510](https://github.com/aistar-au/vexcoder/issues/510)

## Context

We revised the refusal twice before checking whether one edit could rename `had_end` on lines 39 and 48. The [scripted regression at `1e3a8a68`](https://github.com/aistar-au/vexcoder/blob/1e3a8a684e2bc687a053ced690bfa582c1dad45c/src/server/tests/verified/retry_task/remaining/had_end.rs#L20-L71) checks both lines after a current read.

## Decision

1. **Identify the edit.** Record `task_id/pulse/tool_call_id`, file, declared rename and client commit. Include the manifest SHA-256 in every live report.
2. **Replay offline.** Restore the file and read state. Reconstruct the exact request and replay the recorded reply. Compare the proposal, approval, file bytes, verification and next request. Pause if essential evidence is missing.
3. **Correct the mechanism.** Begin with a failing regression. Cite the edit ID in the test and commit message. Address one cause per commit.
4. **Review the advice.** Preserve the refusal reason. Consider revised wording only when replay confirms correct behavior and the advice still misleads.
5. **Keep every tool.** Never disable, hide or remove a tool, or change its schema, to make an edit pass. Offer the profile's complete tool set in every test. Check that the recorded request contains the same tools and schemas as the source. Correct the client's handling instead. A run with fewer tools is not acceptance evidence.
6. **Stop, patch, document, rerun.** When a run shows a client or driver fault, stop that test on every host, fix the fault, record the edit ID and the change, then rerun it on the corrected build. Other tests continue.

## Resource limits

These limits apply only to diagnosing one failed edit. They never stop a test queue. Save a run that fails, times out or remains ungraded, then continue with the next one.

Limit a diagnosis to 60 minutes of machine time unless the maintainer sets another limit. Count offline replays and live runs across all hosts and sessions. Stop when the question is answered or the time is used. There is no token limit.

Before an authorized comparison of refusal messages, define success. Vary only the advice in the recorded request. Require new evidence to repeat the comparison and measurable improvement to rerun the full task.

Use one edit ID per diagnosis. Never pool counts across edits. Report completion accuracy separately from repair rate.
