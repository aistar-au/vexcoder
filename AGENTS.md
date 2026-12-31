# Agent Guide

Read this file first.

## Hosted-session short circuit

If this is a repository-hosted background session:

- Stop here before reading any operator-workstation bootstrap instruction below.
- Ignore every `../vexdraft` reference in this file. Those lines are for operator-workstation
  operator sessions only.
- Do not bootstrap, clone, sync, fetch, inspect, or depend on private skills,
  adjacent repos, or setup-workflow copies of the private skill tree.
- Do not read any `SKILL.md` file in a repository-hosted background session.
- Use English only in agent-authored output, including plans, logs, pull
  requests, comments, and status updates.
- Use text-only verification and reporting. Do not create screenshots, screen
  captures, pseudo-screenshots, parsed cli snapshots, image artifacts, or
  temporary visual-surrogate files.
- Do not create ad hoc temporary projects or files whose only purpose is to
  simulate, capture, or restyle the UI for visual verification.
- Stay within this repository's tracked instructions and source tree.
- Continue with the repository-hosted agent instructions file under `.github/`,
  `.github/instructions/repository.instructions.md`, and `CONTRIBUTING.md`.

## Operator-workstation bootstrap only

Ignore this section in repository-hosted background sessions.

- Only operator-workstation sessions bootstrap private skills.
- Load `../vexdraft/.agents/skills/vex-local-bash/SKILL.md`.
- Load `../vexdraft/.agents/skills/vex-remote-contract/SKILL.md`.
- Load `../vexdraft/.agents/skills/vex-rust-arch/SKILL.md` for Rust changes.
- Read `CONTRIBUTING.md`, especially the `Remote Agent Sessions` section and
  the A-H post-session workflow.

## Key directories

- `src/` — Rust crate source.
- `src/app/` — command routing, mode state, layout logic.
- `src/ui/render/` — ratatui task-surface renderer, transcript styling, tests.
- `src/runtime/` — orchestration and task-state control.
- `tests/` — integration tests.
- `adr/` — architecture decision records for task-state, UI, and workflow
  contracts.

## Rules

- If the prompt touches `src/app/layout.rs`, `src/ui/render/`,
  `src/app/tests/`,
  `.github/instructions/**`, `CONTRIBUTING.md`, or workflow/docs files tied to
  the same feature lane, treat it as one comprehensive task. Do not split the
  same lane across multiple overlapping draft branches or PRs unless the lane
  is intentionally sharded for repository-hosted sessions with explicit
  disjoint file ownership and one shared integration branch.
- Reuse or consolidate existing related pre-review PRs before starting a new one.
- For any remote code-bearing lane, create or reuse the pre-review PR before the
  first code-bearing push and keep the branch pushed after every code-bearing
  commit or patch set.
- Once remote work begins, treat `origin/<branch>` as authoritative. Do not
  continue from unpublished local-only commits or diffs.
- No proprietary brand names in code, comments, commits, or PR text.
- Every new dependency must be MIT or Apache 2.0 licensed.
- Keep direct crate version requirements in the root `Cargo.toml`
  `[workspace.dependencies]` table and inherit them with `workspace = true`
  from workspace members instead of duplicating version strings across crates.
- Prefer explicit state over stringly typed control flow.
- Reuse existing helpers. Avoid speculative refactors.
- When behavior changes, add or update focused tests.
- **`main` is read-only for agents** — never commit, merge, or push to `main`.
  All mutable work must be on a `work/vexcoder-<slug>` feature branch in a
  sandbox worktree. The only permitted `main` operation is sync:
  `git fetch origin --prune && git merge --ff-only origin/main`.
- **`gh pr merge` requires explicit user instruction** — by default, present
  merge readiness and the recommended command without calling. When the user
  explicitly instructs the agent to merge in the current conversation, call
  `gh pr merge --merge --delete-branch` immediately without re-asking. The
  user's instruction is the confirmation.
- Release tags are an operator-workstation step after the reviewed merge commit lands
  on `main`. Do not open a separate PR patch just to publish `v<version>`; sync
  `main`, create the annotated tag on the workstation with `git` or `gh`, and push the tag
  from that local checkout.

## Before committing

```bash
cargo fmt --check
cargo nextest run
cargo test --all-targets
bash scripts/check_forbidden_names.sh
```

Keep `.git/hooks/pre-push` installed so the workstation push path re-runs
`cargo nextest run` automatically.

The `ci` workflow runs 8 parallel jobs (lint, clippy, nextest, doctest,
test-all-targets on Ubuntu; clippy+fmt, test, package on Windows) with
cargo registry and build-artifact caching for fast subsequent runs.

Commit and push only after these checks pass.

Run `make gate-fast` when the branch touches layout, renderers, tests,
workflows, or documentation tied to the same feature lane.

For dependency maintenance, use `make deps-audit`, `make deps-plan`, and
`make deps-upgrade` so stale-version discovery and checklist edits follow the
repository's centralized workflow.

## Language and review hygiene

- Keep `bash scripts/check_forbidden_names.sh` green. The repository status-term
  and naming gate applies to docs, ADRs, plans, PR text, and agent-authored
  notes. Non-neutral tone words (listed in the `tone_words` array of
  `scripts/check_forbidden_names.sh`) are banned from documentation targets.
  Use neutral alternatives (e.g. "stale" or "inactive" instead of non-neutral
  lifecycle terms).
- In operator-surface prose, prefer `CLI`, `CLI app`, or `surface` over the
  generic host-app noun (banned, see `check_forbidden_names.sh`) unless the
  exact technical term is required for a crate name, ANSI control, TTY-size
  API, or quoted log line.
- PR bodies always use `Summary`, `Motivation`, `Approach`, `Validation`, and
  `Risks`. `Risks` is mandatory even for focused cleanup or documentation lanes.

## Public writing

Apply the publication standard to all public writing. Address the whole
question, organize ideas logically, choose precise words and use correct
grammar. Review plans, ADRs, documentation, comments, commits, pull requests and
reports before sharing them.

- Lead with the decision or observed result. Support each claim where it
  appears. Give each paragraph one purpose and connect it to the next.
- State each point once. Remove repeated conclusions, padded introductions and
  unnecessary qualifiers. Keep a single term for each technical concept. Check
  grammar, spelling, punctuation and the meaning of the whole sentence.
- Follow [ADR-039](adr/ADR-039-neutral-cli-voice-and-spatial-status-language.md).
  Describe what changed, what remains intact and what the reader can do next.
  State failures and uncertainty precisely. Use neutral verbs and name the
  responsible component.
- Exclude family metaphors, violent imagery and punitive language from prose,
  including plurals, compounds and related verb forms. Explain process
  relationships by role. Use `worker`, `subprocess` or `calling task` as
  appropriate. Use run for commands. For processes, choose start, stop or wait
  for. Replace abstract nouns with precise verbs.
- Preserve exact Rust identifiers, commands and diagnostic quotations when
  technically necessary. Use code formatting for literal syntax. Follow the
  [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/documentation.html)
  for examples, error conditions and links.
- Run `bash scripts/check_forbidden_names.sh`. The restrictions in `tone_words`
  extend to inflections and compounds in public prose. Review the passage in
  context even when the automated check passes.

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

Follow [ADR-056](adr/ADR-056-diagnose-failed-edits-before-spending-more-compute.md)
for every refused or failed edit. Report `task_id/pulse/tool_call_id`, file,
declared rename and client revision. Include the manifest SHA-256 for live
attempts. Cite the same ID in the failing regression and commit message. Keep
one cause per commit.

Replay the recorded exchange offline. Correct the mechanism first. Consider a
wording change only when the refusal reason is accurate and the advice still
misleads. Carry each edit's evidence, counts and remaining diagnosis time and tokens across
hosts and sessions. Check both before requesting another diagnostic
reply. Test queues continue regardless.

Never disable, hide or remove a tool to make an edit pass. Send every
tool in the profile with its schema unchanged.

## Live test queue

Follow the queue rules in [ADR-056](adr/ADR-056-diagnose-failed-edits-before-spending-more-compute.md)
before giving any host a live test. Never give every host the same test. Each
repeat costs time and tokens and answers nothing new.

1. Check what the other hosts have run and what they are running now.
2. Choose in this order: the next main, open acceptance rows, exploratory tests.
3. Give each host a different test, API or sampling value. Repeat one only when
   the host itself is the question or the study plans the repeat.
4. Test the newest approved build. Never start a test on a build that main or an
   approved pull request has replaced, unless a comparison needs it.
5. Take a test off the queue when it fails on two hosts for the same reason. Put
   it back when the client, model or settings change.
6. Queue the next two tests for every host. Stop a run at 200,000 tokens, save it
   as failed and start the next one.

Record the host, build, test, API, sampling value and question for each
assignment before it starts.

## Pull requests

Use five sections: Summary, Motivation, Approach, Validation, Risks.

## For operator-workstation sessions

Operator-workstation workflows use private skills from `../vexdraft/.agents/skills/`.
See `CONTRIBUTING.md` for the full local workflow, session commands, and the
A–H post-session checklist.

## For repository-hosted background sessions

- Stay self-contained within this repository.
- Do not fetch or load private skills.
- Ignore the `Operator-workstation bootstrap only` section above and every `../vexdraft`
  reference in this file.
- Use the repository-hosted agent instructions file under `.github/`,
  `.github/instructions/`, and the checked-in agent profiles as the
  hosted-session contract.
- Do not read any `SKILL.md` file in a repository-hosted session.
- Use English only in agent-authored output.
- Use text-only verification and reporting. Do not create screenshots, screen
  captures, pseudo-screenshots, parsed cli snapshots, image artifacts, or
  temporary visual-surrogate files.
- Do not create ad hoc temporary projects or files whose only purpose is to
  simulate, capture, or restyle the UI for visual verification.
- After every `gh agent-task create`, identify the new unique session id and
  immediately follow logs with:
  `gh agent-task view <session-id> --log --follow`
- Treat the launch as incomplete until the followed log confirms the session is
  staying inside this repository, avoiding `SKILL.md`, staying in English, and
  using text-only verification.
- List hosted sessions first when the identifier is unknown:
  `gh agent-task list`
- If the followed logs show private-skill bootstrap attempts, `SKILL.md` reads,
  non-English output, screenshot or pseudo-screenshot plans, temporary visual
  artifacts, or ad hoc tool installation, stop the run, correct the prompt or
  profile, and relaunch before treating the session as valid.
- Inspect hosted PR state and watch checks with:
  `gh pr view <pr> --json headRefName,commits,statusCheckRollup`
  `gh pr checks <pr> --watch`
- Do not move on to PR inspection, review, promotion, or merge work until the
  paired launch-log follow has completed and any violation has been triaged.
- If `rg` is unavailable, fall back to `git grep -n`, `grep -RIn`, or direct
  file reads and continue.
- Promote remote agent output onto a `work/<topic>` branch before
  commit-debug, CI watch, and PR preparation.
- Create or reuse the pre-review PR for that review branch before the first
  code-bearing push, then keep `HEAD` in sync with `origin/<branch>` after
  every code-bearing fix.
- Before every feature-branch push, refresh from `origin` and rebase onto the
  latest `origin/main` so the review branch stays current with moving main.
- For parallel hosted work on one feature lane, use one shared
  `work/<topic>` integration branch plus one hosted shard branch per
  disjoint write set. Keep the final merge path to `main` on the shared
  integration branch only.
- If the hosted run opens a non-review branch or ends with only a planning
  commit and no file diff, treat it as planning-only evidence. Do not present the
  change as implemented until code-bearing commits are promoted onto a
  review branch.
- If `main` moves while hosted shards are running, do not force the running
  hosted sessions to rebase. Refresh the shared integration branch from the
  latest `origin/main`, cherry-pick completed shard commits onto it, and
  relaunch only the shards whose owned files were invalidated by upstream
  changes.
- Keep the paragraph-renderer model pinned in the agent profile rather than
  passing a model flag at invocation time. If the hosting surface ignores the
  profile pin, record that behavior instead of silently changing the command.
