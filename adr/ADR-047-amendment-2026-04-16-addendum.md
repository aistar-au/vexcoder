# ADR-047 Amendment (2026-04-16) Addendum

**Status:** Amended  
**Amends:** ADR-047-amendment-2026-04-16

## Addendum

- Phase A added `frame_id`, `emitted_at`, `source` and the optional `request_id` and `parent_frame_id` to the envelope in `json_handoff.rs`.
- `ToolCallParser` has left `src`. Ingress now recognizes written calls, as the [05-01](ADR-047-amendment-2026-05-01.md) and [12-30](ADR-047-amendment-2026-12-30.md) amendments specify.
- `RuntimeMode` and `FrontendAdapter` are candidates for later simplification. Both remain in `src/runtime/`.
