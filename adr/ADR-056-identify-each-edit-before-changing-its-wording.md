# ADR-056: Identify Each Edit Before Changing Its Wording

**Status:** Active · **Chain:** ADR-023, ADR-039, ADR-049, ADR-052 · [#510](https://github.com/aistar-au/vexcoder/issues/510)

## Context

A refused `had_end` rename led first to two rewrites of the refusal text. In replays, the text alone gave 3 correct edits in 16 replies. Leaving the refused call out of the request and accepting separated lines gave 16 in 16.

## Decision

Work on a failed edit in this order.

1. **Identify it.** Record `task_id/pulse/tool_call_id`, the file, the declared rename and the client commit. Add the manifest SHA-256 for a live attempt.
2. **Replay it.** Send the recorded request unchanged and confirm the failure.
3. **Correct the mechanism.** Check what the client accepts, what the next request contains and what the check compares. Begin with a failing test that names the edit ID.
4. **Adjust the wording last.** Do so only when replays show that the mechanism is correct and the text still misleads. Keep the refusal reason.

Keep edits separate.

- One edit ID per diagnosis, one cause per commit.
- Never combine replies from different edits in one count.
- Report the completion gate and the repair rate separately.

## Consequences

A wording change without an edit ID and replay counts is returned at review. Full live attempts follow the replays.

## References

- [Rules for agents](../AGENTS.md#rules)
- [Edit loop](../src/runtime/edit_loop.rs)
