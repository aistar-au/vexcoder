# ADR-047 Amendment (2026-05-03): Defer Tool-Call BlockStart to Runtime-ID Boundary

**Status:** Amended
**Amends:** ADR-047, ADR-047-amendment-2026-04-20, ADR-047-amendment-2026-05-01
**PR:** #429 (`work/vexcoder-remove-tagged-xml-fallback`)

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-047-amendment-2026-05-03.md) holds the original code.

## Context

After ingress normalization, each tool call produced two `ConversationStreamUpdate::BlockStart` updates: one with the source ID from ingress, one with the runtime ID from `generate_tool_call_id()`. The TUI matches entries by ID, so it rendered two cards. The source-ID card stayed at `Pending` with the waiting phrase while updates reached the runtime-ID card.

## Decision (commit 1a6b841)

- The `TranscriptBlockStart` arm for `StreamBlock::ToolCall` in `send_message.rs` pushes its block index onto `pending_tool_block_indices`.
- The `ToolCallStarted` arm takes that index and emits the only `BlockStart`. It carries the runtime ID, tool name, parsed arguments and `ToolStatus::Pending`.
- The arm for `StreamBlock::ToolResult` still emits its `BlockStart` immediately.

## Consequences

- The TUI task document holds one `PulseEntry::ToolCall` per call.
- Later status and result updates find that entry by its runtime ID.
- Source IDs stay in the conversation's bookkeeping.

## Current source (2027-01-02)

`send_message.rs` takes the arguments from `ToolCallStarted`. Its `ToolCallArgumentsDelta` arm has no effect, because only a completed, bound call can authorize one. `ToolCallArgumentsUpdated` is absent from `src`.
