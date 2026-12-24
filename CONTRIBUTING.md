# Contributing to vexcoder

> **Version:** This workflow applies from `v0.1.0-rc.1` onward.
> **Architecture decisions** are placed in [`adr/`](adr/ADR-README.md).
> The ADRs explain *why* the project is structured this way. Read them before opening a PR.
>
> **Agent bootstrap:** repo-local product guidance stays here, but the active
> local skills are now located in the internal private repo
> `../vexdraft/.agents/skills/`.
> Read [`AGENTS.md`](AGENTS.md) first for the dependency map and required load
> order before using the private skill tree against this repo.

---

## The Agentic Workflow (Test-Driven Checklist)

`vexcoder` uses the **Test-Driven Checklist (TDM)** strategy for all bug fixes, features, and refactors. The full rationale is in [ADR-001](adr/completed/ADR-001-tdm-agentic-checklist-strategy.md). The short version:

1. **Identify task** — Check `adr/` for open architecture decisions.
2. **Anchor test** — Every task has exactly one failing Rust test before work begins. No anchor, no work.
3. **Module isolation** — Work is confined to the `Target File` named in the task checklist (± one helper file).
4. **Verification** — Record successful exit codes for the named anchor test, `cargo nextest run`, and `cargo test --all-targets`, and provide the exact tested revision and CI job results.

Runtime mode additions and naming-policy changes require explicit confirmation before implementation or documentation. See ADR-007.
Primary production work path is runtime-core only: `Runtime<M>::run` → `RuntimeMode::on_user_input` → `RuntimeContext::start_pulse`.
Alternate app-owned work channels are forbidden in production paths.
The archived ADR-009–013 records describe historical TUI rollout decisions. Current inline Ratatui rendering follows [ADR-031](adr/ADR-031-operator-surface-ui-overhaul.md), [ADR-041](adr/ADR-041-transcript-renderer-wiring-and-compact-tool-paragraphs.md) and [ADR-053](adr/ADR-053-ratatui-inline-viewport-and-scrollback-integrity.md). Production acceptance requires the [#449](https://github.com/aistar-au/vexcoder/issues/449) PTY and scrollback tests **after** the internal tool-result contract from [ADR-052](adr/ADR-052-canonical-tool-evidence-and-internal-api-conformance.md) and [#455](https://github.com/aistar-au/vexcoder/issues/455) is verified. The old `--ui` flag and `tests/tui_integration.rs` requirement are not present in the current tree.

The ADR-007 routing checks require successful execution:
`bash scripts/check_no_alternate_routing.sh`
`bash scripts/check_forbidden_imports.sh`
Tests that mutate process environment variables must hold `crate::test_support::ENV_LOCK`; `cargo test --all-targets` must pass without `--test-threads=1`. Keep `.git/hooks/pre-push` installed and wired to `cargo nextest run` for every local push so nextest uses its default cross-platform concurrency. The `ci` workflow runs 8 parallel jobs (lint, clippy, nextest, doctest, test-all-targets on Ubuntu; clippy+fmt, test, package on Windows) with cargo registry and build-artifact caching.

Runtime contract tests and deterministic regression tests must be implemented in Rust and executed by Cargo-based CI. Reuse existing test infrastructure and exercise production types and interfaces.

Python scripts may support inference experiments, benchmarking, evidence collection and statistical analysis. Permanent regression coverage belongs in Rust.

Existing Python regression cases must be migrated with equivalent assertions before their runners are removed. Preserve historical fixtures and evidence. [REF-05, section 6.5](TASKS/REF-05-16gb-local-inference.md#65-python-regression-cases-that-move-to-rust) lists the cases that are not migrated yet.

`make check-test-growth` compares the size of test modules with the branch that the change goes to. `make gate`, `make gate-fast` and the hosted check run the same target. The base is `origin/main`. For a stacked pull request, name its base branch: `make check-test-growth VEX_TEST_MODULE_BASE=origin/<base branch>`. The first line of the output names the commit that was used.

---

## Planning and Audit-Only Requests

Planning-only and audit-only requests are strictly no-touch by default:
no file create, edit, rename, move, or delete is allowed during a planning/audit-only pass.

If the user later asks to implement changes in the same session, switch to edit mode only
after explicit user confirmation.

Use the same explicit-confirmation standard already required for runtime mode additions and
naming-policy changes.

---

## Language and PR Hygiene

Use neutral repository-approved status terms in docs, ADRs, plans, PR text, and
agent-authored notes. Require `bash scripts/check_forbidden_names.sh` to exit successfully and
treat its exact prohibited-term diagnostics as authoritative.

When describing the operator surface in prose, prefer `CLI`, `CLI app`, or
`surface` over the generic host-app noun (banned, see `check_forbidden_names.sh`)
unless the exact technical term is required for a crate name, ANSI control
sequence, TTY-size API, or quoted log output.

Every PR body uses five sections in this order: `Summary`, `Motivation`,
`Approach`, `Validation`, and `Risks`. Do not omit `Risks`, even for docs-only
or small cleanup changes.

## Dependency upgrades

Direct crate version requirements live in the root `Cargo.toml`
`[workspace.dependencies]` table. Workspace members inherit those entries with
`workspace = true` so most dependency upgrades stay confined to one checklist
section plus any version-sensitive seam file.

Rust does not offer a runtime "crate version variable" for these upgrades.
Versions are resolved at compile time, so when a bump needs source edits, use
the root `Cargo.toml` `[workspace.metadata.upgrade-seams]` and
`[workspace.metadata.upgrade-notes]` tables as the reviewed map of which files
should absorb API churn.

Use the repository wrappers instead of ad hoc checklist edits:

```bash
# Install the maintenance tools once.
cargo install cargo-edit --locked --no-default-features --features upgrade
cargo install cargo-outdated --locked
cargo install cargo-deny --locked

# 0. Security and license gate — always run first.
make deps-deny

# 1. Audit stale direct dependencies across the workspace.
make deps-audit

# 2. Preview a checklist change without writing files.
make deps-plan ARGS='-p quick-xml@0.40 -p tree-sitter@0.27'

# 3. Apply the checklist change, refresh Cargo.lock, and run cargo check.
make deps-upgrade ARGS='-p quick-xml@0.40 -p tree-sitter@0.27'

# 4. Re-run the security gate after the upgrade.
make deps-deny
```

`make deps-deny` runs `cargo-deny`: it checks the RustSec advisory database for
known vulnerabilities, verifies all crate licenses against the allow-list in
`deny.toml`, reports wildcard version requirements, and restricts crate sources to
crates.io. Run it before and after every upgrade batch.

Cargo's default semver requirements are the repository default. Prefer entries
such as `"1"` or `"0.39"` over manually constrained upper bounds unless a
documented compatibility reason requires something more focused. `cargo upgrade`
updates `Cargo.toml`; `cargo update` refreshes `Cargo.lock`.

When an upgraded crate needs source changes, keep that wiring localized to the
existing seam files instead of spreading version-specific code through the tree:

- TUI stack (`ratatui`, `crossterm`, `ansi-to-tui`, `ratatui-macros`): `src/ui/tui.rs`, `src/tui_handle.rs`
- Structural indexing (`tree-sitter` and grammar crates): `src/tools/index.rs`
- Markdown rendering (`pulldown-cmark`, `syntect`): `src/ui/render/markdown.rs`
- HTTP and MCP stack (`reqwest`, `rustls`, `rmcp`): `src/api/client/mod.rs`, `src/mcp.rs`, `src/server/`

Full workflow documentation: `docs/src/dependency-upgrades.md`

---

## Task Naming Convention

| Prefix | Type | Example |
| :--- | :--- | :--- |
| `CRIT-XX` | Critical bug | `CRIT-02-serde-fix.md` |
| `FEAT-XX` | Feature | `FEAT-01-streaming-ui.md` |
| `REF-XX` | Refactor | `REF-02-runtime-contract.md` |
| `SEC-XX` | Security | `SEC-01-path-security.md` |
| `CORE-XX` | Core infrastructure | `CORE-01-sse-parser.md` |
| `DOC-XX` | Documentation | `DOC-01-api-docs.md` |

---

## Rust Module File Naming (Rust 2018+)

Use path-based module entry files across `src/`.

| Situation | Required path |
| :--- | :--- |
| Top-level module entry | `src/<module>.rs` |
| Nested module | `src/<module>/<submodule>.rs` |

Do not introduce new `src/*/mod.rs` files for production modules unless an
external tool or macro requires that layout. Test-only module directories such
as `src/app/tests/mod.rs` and `src/state/conversation/tests/mod.rs` are allowed
when they are used only to split oversized test suites.

---

## Runtime-core Status

REF-08 full cutover is complete and merged (2026-02-19).
Accepted work-path and layering rules are now governed by ADR-007 and ADR-008.

---

## Quick Start

```bash
# 1. Install Rust (stable toolchain required)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"

# 1a. Install the pre-push runner used by the local hook
cargo install cargo-nextest --locked

# 2. Verify the environment
cargo nextest run
cargo test --all-targets

# 3. Read the relevant ADR in adr/, identify the anchor test

# 4. Implement, then verify
cargo test test_crit_XX_anchor_name -- --nocapture
cargo nextest run

# 5. Confirm no regressions
cargo nextest run
cargo test --all-targets
bash scripts/check_no_alternate_routing.sh
bash scripts/check_forbidden_imports.sh
bash scripts/check_forbidden_names.sh
```

---

## Release Packaging

Package release changes on a review branch first, verify them on the operator workstation, and open the PR without waiting on a duplicate packaging workflow run.

```bash
git switch -c work/v<current-version>-packaging
make gate
make release TARGET=x86_64-unknown-linux-gnu
git push -u origin work/v<current-version>-packaging
```

On Windows PowerShell 7, use the native packaging script instead of `make release`:

```powershell
git switch -c work/v<current-version>-packaging
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo nextest run
cargo test --all-targets
.\scripts\release.ps1 -Target x86_64-pc-windows-msvc
git push -u origin work/v<current-version>-packaging
```

Windows packaging is currently an unsigned alpha path. Platform trust warnings are expected until code signing lands; evaluate a compatible signing service only when the packaging ADR set explicitly requires it.

The packaging scripts derive the archive tag from `Cargo.toml` and reject mismatched tag inputs. `.github/workflows/release.yml` now runs only for tag pushes and manual trigger so review branches do not duplicate the main PR checks. After the branch gates are green and the workstation packaging smoke checks look correct, open the PR. Publish the prerelease only after the merge commit is on `main`:

```bash
git switch main
git pull --ff-only origin main
git tag -a v<current-version> -m "Release v<current-version>"
git push origin v<current-version>
```

The tag push is an operator-workstation post-merge release step. Do not open a second PR patch
just to publish the matching `v<current-version>` tag.

For semver and short-SHA tags, the pushed tag drives the rest of the release
flow automatically: archive packaging, checksums, signature bundles, the
release entry, and a generated `CHANGELOG-<tag>.md` asset all publish from the
same tag push trigger.

A daily GitHub-hosted schedule (`.github/workflows/nightly.yml`) creates
a short-SHA snapshot tag from the current HEAD of `main` if one does
not already exist. The tag push triggers the release workflow to produce
a nightly pre-release build.
For immediate snapshot releases, the operator can manually create a
short-SHA tag after merge. See `RELEASING.md` for the full tag format
table and manual tagging instructions.

Do not merge packaging work directly from a local debug session; keep the review and merge step explicit.

### Automated version bump

Use the `version-bump` workflow trigger to bump the version from the
browser: Actions > version-bump > Run workflow > enter new version. The
workflow runs `scripts/bump-version.sh`, commits, and opens a PR. See
`RELEASING.md` for the full automated flow.

---

## Remote Agent Sessions

Repository-level background sessions are self-contained. They must not load or
depend on the private `vexdraft` skill tree. Use the checked-in background
session contract under `.github/instructions/` and the repository-hosted agent
instructions file under `.github/`.

- In `AGENTS.md`, hosted sessions must ignore the `Operator-workstation bootstrap only`
  section and every `../vexdraft` reference.
- Hosted sessions must not read any `SKILL.md` file.
- Hosted sessions must use English only in agent-authored output.
- Hosted sessions must use text-only verification and reporting. Do not create
  screenshots, screen captures, pseudo-screenshots, parsed cli snapshots,
  image artifacts, or temporary visual-surrogate files.
- Hosted sessions must not create ad hoc temporary projects or files whose only
  purpose is to simulate, capture, or restyle the UI for visual verification.
- The setup workflow validates the hosted-session contract and must stay
  self-contained. It must not clone `vexdraft`, copy private skills into the
  background-session home directory, or depend on platform secrets just to make
  the agent start.
- Repository-wide background-session guidance is found under
  `.github/instructions/`, the repository-hosted agent instructions file under
  `.github/`, and the custom agent profiles.
- The setup workflow only affects background sessions after it lands on the
  default branch. Manual workflow trigger is still useful for validating the
  hosted-session bootstrap contract on a feature branch before merge.
- The repository-level agent profile follows the branch you target. Use a
  review branch as the `--base` argument when you want the remote session
  to see branch-local agent changes.
- New or renamed custom agent profile files are only selectable through
  `gh agent-task --custom-agent` after they exist on the default branch.
  Branch-local profiles remain useful for repository content and follow-up
  promotion work, but the remote agent catalog itself is resolved from the
  default-branch profile set before the session starts.
- Keep the preferred model pinned inside the agent profile itself rather than
  passing a model option in `gh agent-task create`. If the hosting surface does
  not honor the profile pin, record the observed behavior in the session log
  instead of changing invocation style.
- If `rg` is unavailable in the hosted runner, fall back to `git grep -n`,
  `grep -RIn`, or direct file reads and continue.
- In hosted agent-authored prose, explicitly avoid vendor and proprietary
  assistant names unless a path, URL, command, or quoted log line requires the
  exact string. When possible, rewrite them as `the hosted coding agent`, `the
  profile-pinned model`, `the proprietary reference`, `the automated
  reviewer`, or `the hosted runtime`.
- If a hosted-run validation step fails only because the runner lacks a local
  CLI that the repository does not provision, record the gap as environment
  drift instead of installing ad hoc tooling inside the session.
- For hosted sessions that only touch docs, instructions, agent profiles, or
  workflows, run `cargo fmt --check`, `cargo test --all-targets`, and
  `bash scripts/check_forbidden_names.sh` first. Run `make gate-fast` only if
  the runner image already has the required gate tools.
- For one feature track, keep one authoritative integration branch and one
  final PR to `main`. Parallel hosted shard PRs are allowed only when each
  shard has an explicit disjoint write set and all accepted commits are
  promoted onto the shared integration branch before merge.
- For any remote code-bearing branch, create or reuse the pre-review PR before the
  first code-bearing push. Do not wait for a later merge prompt to open the
  PR.
- After every code-bearing commit or patch set, push immediately, fetch
  `origin`, and verify `HEAD` matches `origin/<branch>`. Do not continue from
  unpublished workstation-only branch state.
- Once the remote branch/PR exists, treat the remote branch head and PR state as
  authoritative for commit-debug, CI watch, PR body updates, review cleanup,
  and merge readiness.
- Every `gh agent-task create` invocation must be followed immediately by an
  explicit log follow with `gh agent-task view <session-id> --log --follow`.
  Treat log tailing and violation triage as part of session start, not as an optional
  post-merge observation step.
- Do not continue to `gh pr view`, `gh pr checks`, promotion, or merge work
  until that paired start-log follow has completed and any contract violation
  has been handled.

Authoritative start suffix for hosted prompts:

- Use English only.
- Do not read any `SKILL.md` file.
- Do not bootstrap, inspect, or depend on private skills or adjacent repos.
- Use text-only verification only.
- Do not create screenshots, screen captures, pseudo-screenshots, parsed
  cli snapshots, image artifacts, or temporary visual-surrogate files.
- Do not create ad hoc temporary projects or files whose only purpose is to
  simulate, capture, or restyle the UI for visual verification.

Available profiles:

- `vexcoder-ui-parity-orchestrator` for prompt interactivity, slash commands,
  `@file` expansion, startup API/model prompting, editor behavior, and final
  integration/conflict cleanup.
- `vexcoder-ui-paragraph-renderer` for the direct ANSI surface controller,
  fullscreen paragraph rendering, star/cosmic accent styling, prompt-dock
  drawing, and transcript regression coverage.
- `vexcoder-transcript-renderer-overhaul` for task-state layout logic,
  fallback-renderer parity, fixed-height prompt geometry, blank-initial
  transcript behavior, and related layout/test contracts.
- `rust-change-auditor` for review, regression diagnosis, and post-merge
  audit of Rust changes across the codebase.

### Parallel UI overhaul pattern

Use this pattern when the UI workstream is broad enough to justify concurrent
repository-hosted sessions.

1. Create and push one shared integration branch from the latest `origin/main`.
2. Launch one hosted shard per disjoint write set from that shared base
   branch.
3. Require every hosted shard to report its base SHA, owned files,
   code-bearing commit SHAs, and changed paths before promotion.
4. Promote accepted shard commits onto the shared integration branch by
   cherry-pick. Open only one final PR from that branch to `main`.
5. If `main` moves during execution, refresh the shared integration branch
   from the latest `origin/main`, cherry-pick finished shard commits onto it,
   and relaunch only the shards whose owned files were invalidated.

Recommended shard ownership for UI-overhaul work:

- `vexcoder-ui-parity-orchestrator`
  `src/app.rs`, `src/app/queries.rs`, `src/app/commands/mod.rs`,
  `src/app/input.rs`, `src/app/inline.rs`, `src/app/model_update.rs`,
  `src/app/pulse.rs`, `src/bin/vex.rs`, `src/ui/editor/mod.rs`, and final
  workflow/doc cleanup only when explicitly assigned.
- `vexcoder-ui-paragraph-renderer`
  `src/ui/render/mod.rs`, `src/ui/render/transcript.rs`,
  `src/ui/render/tests.rs`, and closely related transcript helpers.
- `vexcoder-transcript-renderer-overhaul`
  `src/app/layout.rs`, `src/app/tests/`, `src/ui/render/mod.rs`,
  `src/ui/layout.rs`,
  `tests/layout_underflow_tests.rs`, and related layout/timeline helpers.

Example start sequence:

```bash
git fetch origin --prune
git switch -c work/vexcoder-ui-overhaul origin/main
git push -u origin work/vexcoder-ui-overhaul

gh agent-task create \
  --base work/vexcoder-ui-overhaul \
  --custom-agent vexcoder-ui-parity-orchestrator \
  "Shard: prompt interactivity. Own only src/app.rs, src/app/queries.rs, src/app/commands/mod.rs, src/app/input.rs, src/app/inline.rs, src/app/model_update.rs, src/app/pulse.rs, src/bin/vex.rs, and src/ui/editor/mod.rs. Focus on prompt submission, slash commands, @file expansion, and startup API/model prompting. Do not edit layout or ANSI-surface files. Report base SHA, changed paths, and code-bearing commit SHAs before stopping. Use English only. Do not read any SKILL.md file. Do not bootstrap, inspect, or depend on private skills or adjacent repos. Use text-only verification only. Do not create screenshots, screen captures, pseudo-screenshots, parsed cli snapshots, image artifacts, or temporary visual-surrogate files. Do not create ad hoc temporary projects or files whose only purpose is to simulate, capture, or restyle the UI for visual verification."
gh agent-task view <session-id-from-create-output> --log --follow

gh agent-task create \
  --base work/vexcoder-ui-overhaul \
  --custom-agent vexcoder-ui-paragraph-renderer \
  "Shard: ratatui fullscreen surface. Own only src/ui/render/mod.rs, src/ui/render/transcript.rs, src/ui/render/tests.rs, and transcript-local helpers. Focus on paragraph rendering, star/cosmic accents, prompt-dock drawing, and removal of stray top-surface chrome. Do not edit app layout files. Report base SHA, changed paths, and code-bearing commit SHAs before stopping. Use English only. Do not read any SKILL.md file. Do not bootstrap, inspect, or depend on private skills or adjacent repos. Use text-only verification only. Do not create screenshots, screen captures, pseudo-screenshots, parsed cli snapshots, image artifacts, or temporary visual-surrogate files. Do not create ad hoc temporary projects or files whose only purpose is to simulate, capture, or restyle the UI for visual verification."
gh agent-task view <session-id-from-create-output> --log --follow

gh agent-task create \
  --base work/vexcoder-ui-overhaul \
  --custom-agent vexcoder-transcript-renderer-overhaul \
  "Shard: task-state layout and ratatui renderer. Own only src/app/layout.rs, src/app/tests/, src/ui/render/mod.rs, src/ui/layout.rs, tests/layout_underflow_tests.rs, and directly related helpers. Focus on single-stream transcript layout, fixed 3-line prompt geometry, blank initial transcript behavior, and renderer parity. Do not edit ANSI transcript files. Report base SHA, changed paths, and code-bearing commit SHAs before stopping. Use English only. Do not read any SKILL.md file. Do not bootstrap, inspect, or depend on private skills or adjacent repos. Use text-only verification only. Do not create screenshots, screen captures, pseudo-screenshots, parsed cli snapshots, image artifacts, or temporary visual-surrogate files. Do not create ad hoc temporary projects or files whose only purpose is to simulate, capture, or restyle the UI for visual verification."
gh agent-task view <session-id-from-create-output> --log --follow
```

Start a UI parity session from the GitHub CLI with:

```bash
gh agent-task create \
  --base <review-branch> \
  --custom-agent vexcoder-ui-parity-orchestrator \
  "Investigate prompt interactivity, slash commands, @file expansion, startup API/model prompting, and stale docs. Use English only. Do not read any SKILL.md file. Do not bootstrap, inspect, or depend on private skills or adjacent repos. Use text-only verification only. Do not create screenshots, screen captures, pseudo-screenshots, parsed cli snapshots, image artifacts, or temporary visual-surrogate files. Do not create ad hoc temporary projects or files whose only purpose is to simulate, capture, or restyle the UI for visual verification."
gh agent-task view <session-id-from-create-output> --log --follow
```

Follow an existing session with:

```bash
gh agent-task view <session-id> --log --follow
```

Prefer the unique session id when multiple hosted runs are active. List the
sessions first when the identifier is unknown:

```bash
gh agent-task list
```

Start a paragraph-rendering session with:

```bash
gh agent-task create \
  --base <review-branch> \
  --custom-agent vexcoder-ui-paragraph-renderer \
  "Investigate the ratatui fullscreen surface, paragraph rendering, star/cosmic accent styling, prompt-dock drawing, and stale docs. Use English only. Do not read any SKILL.md file. Do not bootstrap, inspect, or depend on private skills or adjacent repos. Use text-only verification only. Do not create screenshots, screen captures, pseudo-screenshots, parsed cli snapshots, image artifacts, or temporary visual-surrogate files. Do not create ad hoc temporary projects or files whose only purpose is to simulate, capture, or restyle the UI for visual verification."
gh agent-task view <session-id-from-create-output> --log --follow
```

Start a timeline/fallback-renderer session with:

```bash
gh agent-task create \
  --base <review-branch> \
  --custom-agent vexcoder-transcript-renderer-overhaul \
  "Investigate task-state layout logic, ratatui renderer parity, fixed prompt geometry, blank-initial transcript behavior, and stale docs. Use English only. Do not read any SKILL.md file. Do not bootstrap, inspect, or depend on private skills or adjacent repos. Use text-only verification only. Do not create screenshots, screen captures, pseudo-screenshots, parsed cli snapshots, image artifacts, or temporary visual-surrogate files. Do not create ad hoc temporary projects or files whose only purpose is to simulate, capture, or restyle the UI for visual verification."
gh agent-task view <session-id-from-create-output> --log --follow
```

### Post-session workflow (mandatory steps A–H)

After an agent session completes, the operator must follow these steps in
order.

1. **A — Follow and debug logs**: identify each concurrent session by its unique
  session ID immediately after session start and use
   `gh agent-task view <session-id> --log --follow`. If the logs show private
   skill bootstrap attempts, `SKILL.md` reads, non-English output, screenshot
   or pseudo-screenshot plans, temporary visual artifacts, or ad hoc tool
   installation, stop the run, record the violation, correct the prompt or
   profile, and relaunch before promotion.
2. **B — Create review branch**: create a `work/<topic>` branch
   from `origin/main` and cherry-pick the agent's commits.
   Inspect the hosted PR first with
   `gh pr view <pr> --json headRefName,commits,statusCheckRollup`.
   If the hosted PR has only a planning commit or no file diff, treat it as
  planning-only evidence and do not present the change as implemented.
   For parallel shards, cherry-pick them onto one shared integration branch in
   a deterministic order, then resolve cross-shard conflicts there rather than
   reopening multiple competing PRs to `main`.
3. **C — Commit-debug loop**: run `vexdraft/scripts/commit-debug.py`, fix
  findings, push after every code-bearing fix, verify the remote head SHA,
  and re-run until `PASS`.
  Keep `.git/hooks/pre-push` active so each push re-runs `cargo nextest run`
  before the remote review cycle.
  Before each push from the review branch, run `git fetch origin --prune && git rebase origin/main`
  so the branch is rebased onto the latest moving mainline.
4. **D — Hide bot comments**: minimize automated reviewer bot comments via
   GraphQL `minimizeComment` with `OUTDATED` classifier.
5. **E — Sanitize brand names**: scan PR body, commit messages, and comments
   for proprietary brand names before posting.
6. **F — Watch CI**: keep the PR in draft, monitor all checks with
  `gh pr checks --watch`, and fix any failures before merge.
7. **G — Update documentation**: refresh CONTRIBUTING, architecture docs,
   commands docs, and the raw URL map for all changed files.
8. **H — Handle main drift**: if `origin/main` advanced during the hosted
   batch, refresh the shared integration branch from the new main head, repeat
   the cherry-pick sequence there, and relaunch only the shards whose owned
   files were invalidated by upstream changes.

---

## Project Structure

```
~/git-repo/
├── vexcoder/               # This repo — product code and release CI only
│   ├── CONTRIBUTING.md
│   ├── README.md
│   ├── adr/           # Architecture Decision Records
│   ├── src/                # Rust crate source
│   └── tests/              # Integration tests
└── vexdraft/               # Adjacent devops repo — local operator, commit-debug, skills
    └── scripts/
        └── commit-debug.py # Multi-provider pre-push reviewer (called by operator)
```

`vexdraft` must exist at `../vexdraft` relative to this repo for the operator
loop and pre-push review to function. The internal layout is the assumed path contract.

```
vexcoder/ (standalone view)
├── CONTRIBUTING.md                # Workflow guide + source map
├── README.md                      # Runtime and quickstart
├── adr/                      # Architecture Decision Records (open + completed)
├── src/                           # Rust crate source
│   └── bin/vex.rs                 # Binary entrypoint
└── tests/                         # Integration tests
```

---

## Source Paths and Architecture References

The sole tracked-file inventory is [REPO-RAW-URL-MAP.md](TASKS/completed/REPO-RAW-URL-MAP.md). It contains all files from `git ls-files`, their GitHub raw URLs, and line counts. The [documentation workflow](.github/workflows/doc-ref-check.yml) verifies exact path membership, row identifiers and URLs on every push and pull request.

Use these stable entry points for a first inspection: [crate root](src/lib.rs), [binary](src/bin/vex.rs), [runtime](src/runtime.rs), [application facade](src/app.rs), [API](src/api.rs), [conversation state](src/state.rs), [tool routing](src/tools.rs), and [Ratatui entry](src/tui_handle.rs). Consult the canonical file inventory for the current module tree rather than maintaining a second table in this guide.
---

## Reference

- [AGENTS.md](AGENTS.md) — bootstrap dependency map for the private operator skill tree
- [ADR index](adr/ADR-README.md) — architectural decisions and their rationale
