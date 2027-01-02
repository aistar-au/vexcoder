# ADR-032: Prompt Area Interactivity and Context Guard

**Status:** Accepted (bottom-anchored prompt amendment corrected 2026-04-09)  
**Chain:** ADR-031, ADR-015

## Context

The prompt area lacked character-count feedback, file/command pickers, and automatic compaction on context overflow. Item 9 (hybrid retrieval) was transferred to ADR-033.

## Decision

- Character count indicator rendered in prompt status line.
- Focus indicator distinguishes focused input from unfocused scroll.
- `/compact` resets conversation history, preserving the active task.
- Automatic compaction on an HTTP 400 context overflow: retry up to three times with the last 4, 2, then 1 messages.
- `@` file picker and `/` slash picker with arrow-key navigation.
- Context-proportional auto-cap for `read_file`: allocates ~10% of context budget per file.
- Bottom-anchored prompt rendered over the app-owned transcript surface (ADR-031).
- Items 10-14 align prompt/navigation with the owned-transcript review model; no host-scrollback dependency.

## References

- [`Text::default().push_line(...)` + `Paragraph::new(rendered).wrap(Wrap { trim: false })`](https://docs.rs/ratatui/0.30.0/ratatui/text/struct.Text.html): composer text in `render_input_with_actions` (`src/ui/render/mod.rs`)
- [`frame.set_cursor_position((x, y))`](https://docs.rs/ratatui/0.30.0/ratatui/struct.Frame.html#method.set_cursor_position): cursor placement in the same function
- [`frame.render_widget(Clear, area)`](https://docs.rs/ratatui/0.30.0/ratatui/widgets/struct.Clear.html) + [`Block::bordered()`](https://docs.rs/ratatui/0.30.0/ratatui/widgets/struct.Block.html#method.bordered): picker overlay in `render_picker_overlay`
- [`Line::styled(str, style)`](https://docs.rs/ratatui/0.30.0/ratatui/text/struct.Line.html) + `Style::new().add_modifier(Modifier::DIM)`: dimmed composer text
- [`Layout::vertical([...]).areas(area)`](https://docs.rs/ratatui/0.30.0/ratatui/layout/struct.Layout.html#method.areas): split between action row and composer
- [`Paragraph::new(visible_actions).style(Style::new().bg(...)).alignment(Alignment::Left)`](https://docs.rs/ratatui/0.30.0/ratatui/widgets/struct.Paragraph.html): action row above the composer (fork shortcut)
- [RFC 7231 section 6.5.1](https://www.rfc-editor.org/rfc/rfc7231#section-6.5.1): HTTP 400 Bad Request
