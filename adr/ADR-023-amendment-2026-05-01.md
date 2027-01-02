# ADR-023 Amendment (2026-05-01): Repeated Read-Only Signature Detection

**Status:** Amended  
**Amends:** ADR-023  
**PR:** #429 (`work/vexcoder-remove-tagged-xml-fallback`)

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-023-amendment-2026-05-01.md) holds the original code and trace.

## Context

The first guard compared each read-only round with the previous round. A local model with an 8,192-token window read offsets 0, 50 and 100, then returned to offset 0. The counter stayed at zero.

## Decision

- `send_message` records each read-only round in `seen_read_only_signatures`, a `HashSet<Vec<String>>` that lasts for one user request.
- `tool_round_signature` builds an entry from the name and serialized input of every call.
- `HashSet::insert` returns `false` for a recorded signature at any distance and increments `repeated_read_only_rounds`. A new signature or a round with another tool resets the counter. The set keeps its entries.
- At the threshold the runtime sends `repeated_tool_round_instruction` once. The next repeat ends the pulse with the loop-guard message. The threshold is 1 for local endpoints and 2 otherwise. A repeated `read_file` call that names no path ends the pulse directly.
- Mutating rounds keep the comparison with `previous_round_signature`. One repeat ends the pulse.

## Current scope (2027-01-02)

`READONLY_TOOL_NAMES` includes the search tools, so this guard counts them. Sessions with `VEX_TOOLS=targeted` or ordered verification reads count rounds without progress in [`send_message.rs`](../src/state/conversation/send_message.rs) instead. The second sends the reminder and the third fails the pulse.
