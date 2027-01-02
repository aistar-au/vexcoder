# ADR-022 Amendment (2026-03-03)

**Status:** Amended  
**Amends:** ADR-022

## Amendment

- Phase 1 runs one-shot commands with captured output. Interactive PTY support belongs to Phase 3.
- `run_command` schema uses `command` (string) and `args` (array of strings); no shell expansion at the tool boundary.
- `CommandRunner` returns `CommandResult { exit_code, stdout, stderr }` from `src/runtime/command.rs`. The model receives the exit code, stdout and stderr as labeled parts.
