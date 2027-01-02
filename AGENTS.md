# Agent Guide

Read this file first. It states each repository rule once.
[CONTRIBUTING.md](CONTRIBUTING.md) holds the workflows and commands.
[`.github/instructions/`](.github/instructions/) holds path-specific guidance.

## Session types

Each section applies to every session unless its title names one type.

- **Operator workstation:** load the private skills below, then follow
  `CONTRIBUTING.md`.
- **Repository-hosted background session:** skip the next section and every
  `../vexdraft` reference in this file. Continue with
  [Repository-hosted sessions](#repository-hosted-sessions).

## Operator-workstation bootstrap only

Only operator-workstation sessions bootstrap private skills.

1. Load `../vexdraft/.agents/skills/vex-local-bash/SKILL.md`.
2. Load `../vexdraft/.agents/skills/vex-remote-contract/SKILL.md`.
3. For Rust changes, load `../vexdraft/.agents/skills/vex-rust-arch/SKILL.md`.
4. Read `CONTRIBUTING.md`, especially `Remote Agent Sessions` and the A-H
   post-session workflow.

## Key directories

- `src/`: Rust crate source.
- `src/app/`: command routing, mode state, layout logic.
- `src/ui/render/`: ratatui task-surface renderer, transcript styling, tests.
- `src/runtime/`: orchestration and task-state control.
- `tests/`: integration tests.
- `adr/`: decision records for task-state, UI and workflow contracts.

## Branches and pull requests

- **`main` is read-only for agents.** Never commit, merge or push to it. Work on
  a `work/vexcoder-<slug>` branch in a sandbox worktree. The only permitted
  `main` operation is the sync
  `git fetch origin --prune && git merge --ff-only origin/main`.
- **A merge requires the user's explicit instruction.** By default, present merge
  readiness and the recommended command. When the user instructs you to merge in
  the current conversation, run `gh pr merge --merge --delete-branch` at once.
  That instruction is the confirmation.
- Keep one feature lane in one task, branch and PR. A lane includes
  `src/app/layout.rs`, `src/ui/render/`, `src/app/tests/`,
  `.github/instructions/**`, `CONTRIBUTING.md` and the workflow or docs files of
  the same feature. Split it only across hosted sessions with explicit disjoint
  file ownership and one shared integration branch.
- Reuse or consolidate a related pre-review PR before opening another.
- For remote code, create or reuse the pre-review PR before the first
  code-bearing push. Push after every code-bearing commit or patch set.
- Once remote work begins, treat `origin/<branch>` as authoritative. Continue
  from published commits.
- Write PR bodies in five sections: `Summary`, `Motivation`, `Approach`,
  `Validation` and `Risks`. Every PR needs `Risks`, including cleanup and
  documentation.
- Publish release tags from the operator workstation after the reviewed merge
  commit lands on `main`. Sync `main`, create the annotated `v<version>` tag with
  `git` or `gh`, and push it from that checkout. A tag needs no separate PR.

## Code and dependencies

- Prefer explicit state over stringly typed control flow.
- Reuse existing helpers. Refactor when the task requires it.
- Add or update focused tests when behavior changes.
- Accept new dependencies under the MIT or Apache 2.0 license only.
- Keep direct crate versions in the root `Cargo.toml`
  `[workspace.dependencies]` table. Workspace members use `workspace = true`.
- Maintain dependencies through `make deps-audit`, `make deps-plan` and
  `make deps-upgrade`.

## Before committing

Commit and push after these checks pass:

```bash
cargo fmt --check
cargo nextest run
cargo test --all-targets
bash scripts/check_forbidden_names.sh
```

- Run `make gate-fast` when the branch touches layout, renderers, tests,
  workflows or their documentation.
- Keep `.git/hooks/pre-push` installed. It runs `cargo nextest run` on every push
  from the workstation.
- The `ci` workflow repeats the checks in 8 parallel cached jobs: lint, clippy,
  nextest, doctest and test-all-targets on Ubuntu; clippy with fmt, test and
  package on Windows.

## Public writing

Public writing covers plans, ADRs, documentation, comments, commits, pull
requests and reports. Answer the whole question in logical order with precise
words and correct grammar. Review the text before sharing it.

- Lead with the decision or observed result. Support each claim where it
  appears. Give each paragraph one purpose and connect it to the next.
- State each point once. Remove repeated conclusions, padded introductions and
  unnecessary qualifiers. Use one term for each technical concept. Check grammar,
  spelling, punctuation and the meaning of the whole sentence.
- Follow [ADR-039](adr/ADR-039-neutral-cli-voice-and-spatial-status-language.md).
  Describe what changed, what remains intact and what the reader can do next.
  State failures and uncertainty precisely. Use neutral verbs and name the
  responsible component.
- Describe what the Rust code does: name the type or function, its action and
  its result. Prefer `worker`, `subprocess`, `delegated task`, `calling task` or
  `adjacent` for relationships. Use run, invoke or dispatch for commands, and
  start, stop or wait for processes. Write `selected path` or `destination` for
  the object of an operation, and `let` identifier substitution for a changed
  local name.
- Exclude family metaphors, violent imagery and punitive language, including
  plurals, compounds and verb forms. Replace abstract nouns with precise verbs.
- Preserve exact Rust identifiers, commands and diagnostic quotations when
  technically necessary. Use code formatting for literal syntax. Follow the
  [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/documentation.html)
  for examples, error conditions and links.
- Keep proprietary brand names out of code, comments, commits and PR text.
- For the operator surface, write `CLI`, `CLI app` or `surface`. Use the generic
  host-app noun only inside a crate name, ANSI control, TTY-size API or quoted
  log line.
- Keep `bash scripts/check_forbidden_names.sh` passing for docs, ADRs, plans, PR
  text and notes. The `tone_words` restrictions extend to inflections and
  compounds. Use alternatives such as "stale" or "inactive", and review each
  passage in context after the check passes.

## Implementation specifications

Every implementation plan must cover five points.

1. **Scope.** Link the issue and governing ADR. Identify the baseline, the
   observed behavior and the outcome that would satisfy the requirement.
2. **Research.** Check the relevant implementation, upstream source and primary
   documentation. Cite each material finding beside the decision it informs.
   Distinguish reproducible results from forum reports and proposals.
3. **Revisions.** Show each code revision as a unique short SHA, starting with
   eight characters. Link to the full commit and relevant source lines. Verify
   that the cited code supports the claim. Record the version or date for
   sources without a commit. Recheck affected claims as revisions change.
4. **Implementation.** Order changes by dependency. Name the Rust modules, types
   and functions involved. Explain who owns the state, how errors propagate and
   which invariants the change preserves.
5. **Acceptance.** Name the regression, its inputs, the expected failure on the
   baseline and the observable result after the fix. Record the tested revision,
   commands, results and remaining uncertainties.

## Failed model edits

[ADR-056](adr/ADR-056-diagnose-failed-edits-before-spending-more-compute.md)
governs every refused or failed edit.

- Report `task_id/pulse/tool_call_id`, file, declared substitution and client
  revision. Include the manifest SHA-256 for live attempts.
- Cite the same ID in the failing regression and commit message. Keep one cause
  per commit.
- Replay the recorded exchange offline and correct the mechanism first. Consider
  a wording change only when the refusal reason is accurate and the advice still
  misleads.
- Carry each edit's evidence, counts and remaining diagnosis time and tokens
  across hosts and sessions. Check both before requesting another diagnostic
  reply. Test queues continue regardless.
- Send every tool in the profile with its schema unchanged. Never disable, hide
  or remove a tool to make an edit pass.

## Live test queue

ADR-056 also sets the queue rules and the 200,000-token limit per run. Before a
host starts a test, record the host, build, test, API, sampling value and
question.

1. Check what the other hosts have run and what they are running now.
2. Choose in this order: the next main, open acceptance rows, exploratory tests.
3. Give each host a different test, API or sampling value. Repeat one only when
   the host itself is the question or the study plans the repeat.
4. Test the newest approved build. Use a build that main or an approved pull
   request has replaced only when a comparison needs it.
5. Take a test off the queue when it fails on two hosts for the same reason. Put
   it back when the client, model or settings change.
6. Queue the next two tests for every host. At the token limit, stop the run,
   save it as failed and start the next one.

## Repository-hosted sessions

### Session boundary

- Stay within this repository's tracked instructions and source tree. Never
  bootstrap, clone, sync, fetch, inspect or depend on private skills, adjacent
  repositories or setup-workflow copies of the private skill tree. Never read a
  `SKILL.md` file.
- Follow `.github/instructions/repository.instructions.md` and `CONTRIBUTING.md`.
  When present, the hosted agent instructions file under `.github/` and the
  checked-in agent profiles belong to the same contract.
- Write plans, logs, pull requests, comments and status updates in English.
- Verify and report in text. Never create screenshots, screen captures,
  pseudo-screenshots, parsed cli snapshots, image artifacts, temporary
  visual-surrogate files, or temporary projects that simulate, capture or
  restyle the UI.
- When `rg` is unavailable, use `git grep -n`, `grep -RIn` or direct file reads.

### Launch and follow

- List sessions with `gh agent-task list` when the identifier is unknown.
- After every `gh agent-task create`, identify the new session ID and run
  `gh agent-task view <session-id> --log --follow` at once. The launch is complete
  when the log confirms the session boundary above.
- If the log shows a step outside that boundary or ad hoc tool installation,
  stop the run, correct the prompt or profile, and relaunch.
- Finish following the log and resolve any such step before PR inspection,
  review, promotion or merge work.
- Keep the paragraph-renderer model pinned in the agent profile, and pass no
  model flag at invocation. If the hosting surface ignores the pin, record that.

### Promotion and parallel work

- Promote hosted output onto a `work/vexcoder-<slug>` branch before commit-debug,
  CI watch and PR preparation. Keep `HEAD` equal to `origin/<branch>` after every
  code-bearing fix.
- Before every feature-branch push, fetch `origin` and rebase onto the latest
  `origin/main`.
- Inspect PR state with
  `gh pr view <pr> --json headRefName,commits,statusCheckRollup` and watch checks
  with `gh pr checks <pr> --watch`.
- For parallel work on one lane, use one shared `work/vexcoder-<slug>` integration
  branch and one hosted branch per disjoint write set. Only the integration
  branch merges to `main`.
- Treat a run that opens a non-review branch, or ends with a planning commit and
  no file diff, as planning evidence. Present a change as implemented once its
  code-bearing commits are on a review branch.
- When `main` moves while hosted branches run, let the sessions continue. Refresh
  the integration branch from `origin/main`, cherry-pick completed commits onto
  it, and relaunch only the sessions whose owned files the upstream change
  invalidated.
