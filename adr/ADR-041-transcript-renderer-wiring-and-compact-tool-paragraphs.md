# ADR-041: Transcript Renderer Wiring and Compact Tool Paragraphs

**Status:** Accepted (2026-04-08 host-scrollback amendment deprecated 2026-04-09)  
**Chain:** ADR-029, ADR-030, ADR-031, ADR-040

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-041-transcript-renderer-wiring-and-compact-tool-paragraphs.md) lists each API with its call site.

## Context

Tool output was rendered inline as raw text, so transcript paragraphs grew without a bound. The renderer had no delta-native path for incremental updates.

## Decision

- `StreamTextNormaliser` closes a stale tool block at the next function-open tag and flushes at a non-text boundary.
- A pending tool paragraph shows its header and Input. A completed one adds Result and at most 3 evidence lines. Further output opens in overlays or pagers.
- Structured tool headers and a textual `progress:{processed}/{total}` suffix replace symbolic shorthand.
- Streaming block buffers apply deltas with bounded suffix deduplication. `ToolCall` deltas drive a live input preview through incremental JSON parsing.
- Prose wraps at the display boundary. Headings, fences and lists keep their markers.
- `render_task_layout` builds `Line<'static>` rows with `Text::from_iter`. `render_messages` is the fallback: it assembles rows with `push_line`, measures them with `height()` and sets a local offset through `Paragraph::scroll`. [The API surface map](../TASKS/PR-400-ratatui-api-surface-map.md) tracks the remaining text-builder gaps.
- D17-D22, the host-scrollback path, remain as deprecated design context.

## References

- [`src/ui/render/mod.rs`](../src/ui/render/mod.rs), [`src/ui/render/transcript.rs`](../src/ui/render/transcript.rs)
- Ratatui 0.30 [`Text`](https://docs.rs/ratatui/0.30.0/ratatui/text/struct.Text.html), [`Line`](https://docs.rs/ratatui/0.30.0/ratatui/text/struct.Line.html), [`Span`](https://docs.rs/ratatui/0.30.0/ratatui/text/struct.Span.html), [`Paragraph`](https://docs.rs/ratatui/0.30.0/ratatui/widgets/struct.Paragraph.html) and [`Style`](https://docs.rs/ratatui/0.30.0/ratatui/style/struct.Style.html)
- [`ansi_to_tui::IntoText`](https://docs.rs/ansi-to-tui) for ANSI conversion and [`serde_json`](https://docs.rs/serde_json) for delta parsing
