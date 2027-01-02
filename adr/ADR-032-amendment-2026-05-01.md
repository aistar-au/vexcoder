# ADR-032 Amendment (2026-05-01): Read-File Continuation Guidance on Empty-Input Tool Calls

**Status:** Amended  
**Amends:** ADR-032  
**PR:** #429 (`work/vexcoder-remove-tagged-xml-fallback`)

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-032-amendment-2026-05-01.md) holds the original code and messages.

## Context

Near the end of an 8,192-token window, a local model sent `read_file` with `input: {}`. The reply asked for a path without naming the file in progress, so the model restarted at offset 0.

## Decision

- `missing_read_only_location_prompt` answers a `read_file` call that has neither a path nor a cursor. It asks for an explicit path.
- Commit 7cd11bd added the most recently read path to that answer, held in `last_read_file_path` and updated after each successful read. PR #435 extended it to `last_read_file_anchor`, a path with an offset.
- The guidance gives the model a path to continue from. The signature guard in [ADR-023 amendment 05-01](ADR-023-amendment-2026-05-01.md) ends the pulse when a recorded signature returns.

## Current source (2027-01-02)

[`routing.rs`](../src/state/conversation/tools/routing.rs) keeps the request for an explicit path and accepts a `cursor` from an earlier page. Neither `last_read_file_path` nor `last_read_file_anchor` is present, so the answer names no recent file. Whether to restore that guidance remains open.
