# Verified completion on the lower local profile

**Status:** Proposed for [#511, Require a passing pre-completion verification gate before a task may mark Completed](https://github.com/aistar-au/vexcoder/issues/511) and [#510, Define and benchmark VexCoder's low-resource local-first coding use cases](https://github.com/aistar-au/vexcoder/issues/510)

**Chain:** [ADR-039](../adr/ADR-039-neutral-cli-voice-and-spatial-status-language.md), [ADR-049](../adr/ADR-049-shared-prefix-prompt-caching-and-fork-controls.md), [ADR-052](../adr/ADR-052-canonical-tool-evidence-and-internal-api-conformance.md), [ADR-055](../adr/ADR-055-runtime-result-ownership.md) (proposed)

## Context

A rename can leave valid Rust and the wrong file. The evidence comes from [#503, Clear older reads and replay recorded repairs](https://github.com/aistar-au/vexcoder/pull/503) and [#502, Gate and refine in-place old-read clearing in cut_history](https://github.com/aistar-au/vexcoder/issues/502). In the [recorded rename](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079516305), the edit added `ended` beside `had_end`. The old use remained. Five of six renames matched. [All 1,120 Rust tests passed](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079170423). The [same request 8 proposal](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079298893) occurred on the control.

The [#503 recording index](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8115010805) reports 399 attempts across two revisions and five hosts. The driver recorded 317 failures, 82 ungraded attempts and zero passes. Only 204 attempts belong to `461f4742`. Across its 153 graded L4 rows, 132 of 145 first patch-file edits preceded a prefix change. Check the input and the proposed change before attributing those failures to clearing.

The [#509 audit](https://github.com/aistar-au/vexcoder/blob/7e0cedabe448785689bd0e0fa631cbb8e08115c3/TASKS/REF-05-correctness-audit.md) records a separate result on `0d25d847`. Six repairs left six faulty files unchanged across 190 events, 42 matched call pairs and six pulse ends. A pulse end marks the end of a turn. The task needs evidence of what changed.

## Decision

- The skill declares the work, its scope and the check.
- The loop verifies the current workspace and decides whether to continue.
- The profile fixes the available tools, permissions and resource limits before the first request.
- The task writer records one verdict. Each surface reports that verdict.
- The benchmark grades the resulting files independently. A correct refusal can still leave an incomplete task.

### Definitions and pass conditions

Each layer answers one question and has its own pass condition. A pass applies to that layer only.

| Layer | Question | Pass condition |
| --- | --- | --- |
| Schema and protocol | Is the call or result valid, and does each adapter preserve its meaning? | Known valid and malformed calls give the expected result on Chat, Messages and v1 output. Duplicate keys and unknown fields are rejected before dispatch. |
| Skill | Which files, identifiers, changes and checks define the task? | Each declared check loads, binds to the approved task and resolves to one scope. An absent check is recorded as `not declared`. |
| Profile | Which model, tools, permissions and limits apply? | Effective settings match the profile from admission to the end of the pulse. Resource fit is measured on the stated hardware. |
| Tool execution | Did the admitted operation change only the admitted bytes? | Disk bytes match the admitted change. A rejected call leaves every file unchanged. |
| Loop | Does the evidence support completion, another attempt or a stop? | Scripted correct, partial, unchanged, cancelled and exhausted runs give the expected verdict on every surface. |
| Model recovery | Can the model correct a failed result within a fixed budget? | Final bytes match the expected file. Report repair rate, new damage and exhausted turns separately. |

**Example.** In one recorded recovery, the declared function spans lines 84-128. The model requested an edit at line 301 of the same file. The call was valid and the tool wrote the requested bytes. The offline scoped check found a changed line outside the function. Schema and tool execution passed. The task result failed.

**Thresholds.** Each threshold belongs to one measurement.

- The completion gate proceeds independently of the repair rate.
- The 9/18 rule guides retry policy for one Q2 rename comparison. That comparison starts fresh turns from saved files. Verify an appended live retry separately.
- The proposed 18/20 floor covers verified first attempts on the 16 GiB CPU profile.

### Source references

Run the checks from the repository root in a full clone containing the two draft branches and the historical objects. Git expands the short references locally. The checksum covers the full commit and tree pairs in order, including the role names. Each row fixes a commit, tree and role. Resolve missing objects from the named reviews before comparing results. Preserve prior grades if a branch advances. Record the new parent, tree and affected paths, then repeat their controls.

```bash
set -euo pipefail
{
while read -r rev tree role; do
    commit=$(git rev-parse --verify "$rev^{commit}")
    root=$(git rev-parse --verify "$tree^{tree}")
    test "$(git rev-parse "$commit^{tree}")" = "$root"
    printf '%s %s %s\n' "$commit" "$root" "$role"
done <<'LOCK'
610c5147 43afc29e 496-merge
30a50e97 1a6a93c7 505-merge
7a32cae7 41dbf1f4 506-main
461f4742 a4317ee6 503-candidate
7e0cedab 09c87b86 509-design
6414cc11 ce05d7ca 902-source
72d14017 b574ac2b archive
0d25d847 19a4d6d2 six-repairs
7477698c 472ecc96 control
LOCK
} | python3 -c 'import hashlib, sys
data = sys.stdin.buffer.read()
if hashlib.sha256(data).hexdigest() != "8c813b95509a8b528c37bbb8f2a0d0e5303249f5dff48524aa69ceaa496a53f2":
    sys.exit("Source reference changed")
print("Source references verified")'
base=$(git rev-parse --verify '7a32cae7^{commit}')
candidate=461f4742
git merge-base --is-ancestor 610c5147 "$base"
test "$(git merge-base "$base" "$candidate")" = "$base"
git diff --exit-code "$base" "$candidate" -- schemas Cargo.toml Cargo.lock
git diff --shortstat "$base" "$candidate"
```

[Main](https://github.com/aistar-au/vexcoder/commit/7a32cae788525a2ab06333c0ff2b8523792e3e42) includes [#496](https://github.com/aistar-au/vexcoder/pull/496), #505 and P03 (#506). [#503](https://github.com/aistar-au/vexcoder/pull/503) adds 16 commits and changes 97 paths at the lock. [#509](https://github.com/aistar-au/vexcoder/pull/509) describes a proposed consumer. Neither draft supplies integrated behavior.

Run the two read-only controls with Python 3.11 or newer, `jsonschema==4.26.0`, `rfc3339-validator==0.1.4` and `six==1.17.0`. Inspect the scripts at the lock first.

```bash
set -eo pipefail
review=7e0cedab
for check in check-edit-fixture check-v1-boundaries; do
    git show "$review:tests/fixtures/stdio_507/$check.py" | python3
done
```

Require both archive digests and the historical mismatch. The expected patch file starts with digest `e0fec644`, the archived file with `dbbab5e9`. The four valid shapes with invalid ownership or ordering still need runtime rejection. A missing archive leaves the row ungraded. Digest drift stops comparison. Neither script runs a live model.

### Locate the first failure

Keep the request, accepted call, decision, counted dispatch, file version, next serialized result and final state together by task, pulse and call ID. Stop dependent work at the first mismatch. Repeat the failing pair after changing only its owner.

| Question | Control and consequence |
| --- | --- |
| Did the request fit? | Compare serialized bytes, tokenizer count, reported input, tool order and finish reason on both APIs. Separate admission refusal and truncated arguments from editor failure. Reject duplicate decoded keys, unknown fields and incomplete calls before approval. |
| Did the model see the target? | Compare the actual delivered ranges with the declaration and use. If either was absent, correct localization. If both were visible, compare the proposal with the unique contiguous span. A noncontiguous proposal cannot justify weakening read proof. |
| Did the approved change land? | Count writes for a no-op, a patch with no changed lines, a denied patch and an admitted exact patch. Require 0, 0, 0 and 1. Compare disk bytes, unaffected paths, index and HEAD. A duplicate entry alone cannot establish a second write. |
| Did the failure reach the next request? | Compare diagnostics at 1200, 600 and 300 characters in Messages and Chat. Locate the first changed prefix block. Repair a lost cue at projection. With the cue intact, grade the next proposal separately. |
| Did a surface claim success? | Replay the same failed check through all views. If the verdict is wrong, fix the loop. If the views disagree, fix the writer or consumer. A prompt change cannot settle either defect. |

### A. Bind the work at admission

Extend [SkillEntry](../src/skills.rs#L16) with an optional, defaulted list of typed checks. Round-trip legacy registries. Reject malformed or unknown declared checks during loading. Bind the selected version and checks to the approved task. Require explicit edit or read-only intent from the task policy. Confirm the scope before the first request. A model reply cannot downgrade edit intent.

```toml
[[skills]]
name = "rename"
version = "1"
source = "workspace"
path = "skills/rename"

[[skills.checks]]
kind = "absent_identifier"
file = "src/tools/operator/patch.rs"
identifier = "had_end"
scope = { function = "patched" }

[[skills.checks]]
kind = "rename_only"
file = "src/tools/operator/patch.rs"
identifier = "had_end"
replacement = "ended"
scope = { function = "patched" }
```

Declare both checks for a rename. `absent_identifier` confirms that every old use changed. `rename_only` confirms that every changed line is the requested rename.

For a range, replace the `scope` line with `scope = { first = 31, last = 34, before = "A", after = "B" }`. Replace `A` and `B` with the exact adjacent source lines excluding line endings. Use one-based inclusive lines at admission. Require both anchors to occur once, in order, then scan only the lines between them on each read. For a function, select identifier tokens in the unique syntax node including its declaration. Treat a parse error as unresolved scope. Use a workspace-relative path and exactly one scope, a qualified function or an anchored line range with before and after context. Resolve uniquely at admission and after every change. The [historical function](https://github.com/aistar-au/vexcoder/blob/6414cc1194f31d6464b50bcb67a6ff6a33c1f215/src/tools/operator/patch.rs#L31-L48) uses lines 39 and 48. The [candidate](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/tools/operator/patch.rs#L24-L34) uses 31 and 34. This path is absent on the main lock. Use fixture source for the historical case.

Freeze the model and agent profiles, effective command list, sandbox, tool projection, context, output reserve and turn cap. A skill may select approved validation targets. The profile retains control of permissions and hardware limits. Treat an invalid required configuration as an error. Record the source of inferred commands because [load_or_infer](../src/runtime/validation.rs#L219) can fall back to them.

### B. Verify before closing the pulse

Put one operation on [EditLoop](../src/runtime/edit_loop.rs#L87). Invoke it on a normal model stop, including silence or a completion reply, after outstanding calls settle and before [normalization](../src/runtime/json_handoff.rs#L718) emits an end. Share that operation through [RuntimeContext](../src/runtime/context.rs) with ordinary and headless turns that bypass `EditLoop::run`. Keep local operations such as `/memory clear` outside it. A denied, cancelled, errored or exhausted pulse takes its own stop path first.

| Order | Input and owner | Result |
| --- | --- | --- |
| 1. Mutation and readback | Use `check_workspace_dirty` for baseline context. Join approved dispatch receipts to actual file identity, before digest, intended replacement and resulting digest. Reopen each affected path within the authorized workspace. Compare the final composed spans and unrelated bytes against the admitted changes. | Require a net change from task admission for edit intent. Reject stale, reverted, unexpected or missing writes. Verify creation or deletion against expected presence. Explicit read-only intent skips mutation presence and rejects writes. Silence alone supplies no answer. Require a delivered result before verifying a diagnostic task. |
| 2. Scoped invariant | Resolve each declared scope on current bytes. Use native symbol lookup and bounded literal search with language identifier boundaries. Ignore adjacent functions and larger names. Scan to exhaustion for a zero result. For `rename_only`, compare the current file with its bytes at task admission. Apply the declared replacements for that file together. Require equal line counts, each changed line inside its declared scope and each changed line equal to the admitted line after replacement. Stop after three offending coordinates for a failure. | No subprocess. No declaration records `not declared`. A missing or ambiguous scope, unsupported syntax, incomplete scan or read error cannot establish absence. A surviving token or a changed line beyond the declared rename blocks validation. |
| 3. Project validation | Run the frozen [ValidationSuite](../src/runtime/validation.rs#L95) once under existing command authorization, sandbox, cancellation, timeout and output bounds. Match every required command to one output. Recheck file identity and digests before publishing. | Require at least one command and all required exits zero. No commands after inference records `not run`. Missing outputs, timeout, runner error or changed files cannot pass. Preserve the first diagnostic before tail truncation. |

Keep `rename_only` separate from the readback in step 1. The readback confirms that an approved change landed. The declared scope confirms that the approved change was the requested one. In the [offline replay recorded in #511](https://github.com/aistar-au/vexcoder/issues/511), 40 of 138 saved renames were wrong. `absent_identifier` found 23. Both checks together found all 40 and accepted all 98 exact files. The replay covers single renames with a known scope. Measure repair separately.

[Current mutation detection](../src/state/conversation/state.rs#L307) reads document entries and can fall back to a previous turn. The [candidate ledger](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/tools/pulse_ledger.rs#L1-L65) records delivered reads. Keep write evidence with the primary tool result under ADR-052. Carry verified task changes across correction rounds and invalidate superseded versions. Never transfer read authority to another pulse. A verifier read, a diagnostic or a cleared range grants no edit rights.

### C. Record one outcome

Use one typed decision containing task, pulse, attempt, checked revision of the files, ordered check states, evidence handles and one bounded notice. Mark later checks skipped on an earlier failure. Check cancellation again before committing. Close pending calls once, persist through the task writer and emit exactly one final envelope per ended pulse, even on early stops.

| Observation | Task state | Headless exit and action |
| --- | --- | --- |
| All applicable checks pass and commands ran | `Completed` | 0. Emit `Validation passed. Exit 0.` |
| No failure and no commands | `FinishedUnverified` (proposed) | 3. Emit `Finished without verification. No validation commands ran.` Include omitted checks. No retry. |
| New or second recoverable failure within budget | `Running` | Append one notice and continue. No final task summary yet. |
| Third identical failure | `Failed` | 1. Preserve workspace and report the repeated check and count. |
| Turn cap | `MaxTurnsReached` | 1. Attach the last failure, including a native failure. |
| Refusal or cancellation | `Failed` or `Cancelled` | 1. Stop immediately. No further writes. |
| Missing evidence, policy violation or runner error | `Failed` | 1. Preserve the cause. Never repeat an uncertain effect. |

Keep a task-local counter per signature. Key it by gate, declared target, reason code, command label and exit status where applicable, and the current target digest. For missing mutations use the original scope digest. For a native hit use the declared identifier and function or range anchors. Exclude timestamps, moving line numbers and evidence IDs. Stop on the third occurrence before scheduling another request. A refusal or cancellation takes precedence, then the repeat guard, then the cap. Reuse the existing turn budget across retries.

Within a pulse keep tool rounds open until the decision. On retry, keep `Running` and publish no final end. Allow six attempts by default, including the initial one. Clamp configured limits to 1-12 as in `EditLoop`. Cap the notice at 300 Unicode characters including an ellipsis when shortened. Prefer the first diagnostic in command declaration order, then file order and line number for native matches. Append the notice once as new input under ADR-049. Compare the previous serialized messages byte for byte before any independently recorded #502 cut. Do not resubmit the original instruction with the notice. Use concise status lines.

- `No workspace changes recorded. Task remains incomplete.`
- `Remaining match at src/tools/operator/patch.rs:39. Read the current function before editing.`
- `Changed line outside the requested function at src/tools/operator/patch.rs:61. Read the current lines before editing.`
- `Exit 1. One check failed. Evidence e17. src/lib.rs:42 missing field.`

Use `ValidationSuite::format_for_retry` for the last case. Verify the three-coordinate limit and the notice cap with an appended live retry before implementation. The recorded comparison used up to eight coordinates. Ten of its 18 specific messages exceed 300 characters and two list more than three lines. Keep raw output including successful logs outside the prompt under [#454](https://github.com/aistar-au/vexcoder/issues/454). Until authorized retention exists, use fixtures for handle tests and leave durable evidence acceptance open. Keep `HookOnFail` notices separate from successful edits.

### D. Remove independent completion decisions

| Locked path | Required change |
| --- | --- |
| [Empty turn](../src/app/pulse.rs#L257) and [edit outcome](../src/app/model_update.rs#L586) | Remove both direct assignments. Apply the verdict once through [the condenser](../src/runtime/task_document/condenser.rs#L400). Preserve `Ready` for an ordinary intermediate turn. |
| [Batch](../src/batch_mode.rs#L329) | Consume the same decision before summary and shutdown. Preserve [local completion](../src/batch_mode.rs#L230) and [candidate cancellation and limit handling](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/batch_mode.rs#L329-L346). |
| [Task status](../src/runtime/task_state/mod.rs#L30), [exec](../src/exec.rs#L78) and [binary](../src/bin/vex.rs#L587) | Persist and restore the distinct finish. Share one exit mapping across both entry points. Test text, JSONL, existing records and resumed summaries. |
| [Local API](../src/runtime/json_handoff.rs#L211) | Preserve the published [v1 enum](../schemas/runtime_envelope_v1.json#L855). A boolean validation result cannot express a skipped suite. Keep the typed verdict in the committed task snapshot. |

For v1, propose a non-recoverable `error` with stable code `verification_not_run` and the shared notice followed by a `failed` pulse end for an unverified finish. Handle the code at the writer before generic error reduction. The transport closes without a retry. The task remains `FinishedUnverified`. Test that a reader preserves the code through the end and distinguishes it from an actual failure. If a supported reader loses the distinction or ends early, block rollout for a reviewed versioned contract. Never invent an enum value, parse prose for state or report an unchecked success. For the cap emit `max_turns_reached` before the failed end. Use `cancelled` for cancellation.

### E. Implement in review order

Follow [REF-02](REF-02-runtime-implementation-checklist.md#required-order) and [REF-03](REF-03-runtime-implementation.md#current-implementation-order). Keep the following test names proposed until each exists. For each change, record one failing Rust anchor on the implementation parent, the minimal correction and the passing run on the resulting commit and tree.

| Step | First test and target | Counterexample and exit |
| --- | --- | --- |
| 1 | `empty_stop_needs_a_verdict` in batch tests, then `src/batch_mode.rs` | Empty model turn and `DONE` with no edit both fail to complete. Local memory clear retains its existing approval and exit behavior. |
| 2 | `skill_check_round_trip` in `src/skills.rs` | Legacy entry, typed entry, malformed scope, path escape and attempted profile change. Preserve only valid declarations. |
| 3 | `verified_mutation_requires_readback` in edit loop tests | Pre-existing dirt, previous pulse, no-op, external overwrite and reverted change fail. One admitted edit passes. Verify the native check and command counters stay zero on a mismatch. |
| 4 | `scoped_rename_after_line_shift` in edit loop tests | Insert a line above `patched`. Reject the old declaration or use inside it. Allow `had_ending`, comments, strings and an adjacent function with `had_end`. Reject removed or duplicated anchors. Approve the same rename in an adjacent function and require its line as the failure. Accept the exact rename. Count zero spawned processes. |
| 5 | `empty_suite_is_not_run` in validation tests | Exercise both runners in a root without inference. Require exit 3 and zero retries. Test all-zero, mixed exits, missing output, timeout, cancellation and large output with a diagnostic at the start. |
| 6 | `retry_preserves_prefix_and_authority` in runtime tests | Record both serialized APIs. Require a single appended cue, unchanged grants and a fresh model read before another edit. Stop on three equal failures, a varying failure at the cap, refusal and cancellation. Test a failed hook after a landed edit. |
| 7 | `one_verdict_across_surfaces` in runtime integration tests | Capture each outcome once. Compare task ID, sequence, body, changed paths, final end, persisted verdict and both process exits. Disconnect and replay. Require zero new requests, writes, commands or approvals. |

Steps 1-6 can use isolated fixtures while #503 remains in review. Group the first failing batch test with its loop change. Do not introduce a temporary batch verifier. Apply the integration checks in order.

1. Recheck `runtime_schema_matches_types`, `served_envelope_matches_serialized_signals`, `plan_03_wire` and `plan_03_call_schemas` once each and run `python3 scripts/check_runtime_envelope.py`. Preserve both v1 schemas, the canonical registry and P03 admission.
2. Keep [#500](https://github.com/aistar-au/vexcoder/issues/500) serialized reads, isolation, cursor and CPU evidence separate from [#502](https://github.com/aistar-au/vexcoder/issues/502) cut, correction and paired results. Retain its control, sampling values 901 and 902, four repairs and both transports. Recheck #503 on its actual merge tree, including uniqueness, explicit replacement and repeat refusal from `59472965` through `461f4742`. Require review, applicable live acceptance, authorized integration and issue-specific readback on main.
3. Only then advance #496 Step 6. Use P05's single sender and parser, P04/P02/P10's task writer, reducer and bounded delivery, then P06/P07's consumers. Run step 7 alongside the 14 captures and 42 projections. Keep #509 optional. Each view consumes the same capture.
4. On the implementation head run `cargo fmt --check`, `cargo nextest run --workspace --locked`, `cargo test --all-targets`, `make gate-fast` and the strict validator. Verify the named anchors actually ran. Record CI and independent review. Preserve all failed attempts. A missing end leaves the attempt ungraded even when file bytes are available.

Run each proposed anchor on its own. Use the exact leaf in the table. The example selects the first one. Require a single matching test, a failure on the parent for the stated reason and a pass after the change. A build error or empty selection leaves the step open.

```bash
set -euo pipefail
leaf=empty_stop_needs_a_verdict
cargo nextest run --locked --workspace --no-tests=fail -E "test(/::${leaf}$/)"
```

### F. Measure one lower profile

Use the canonical `vex` binary and internal repository only. Record the existing main behavior first. Reconfirm the #503 candidate separately. Its targeted profile and [retained-read budget](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/tools/memory.rs#L1-L12) cannot be assumed on main. Record missing capabilities explicitly. For attribution compare the integrated parent with the gate change alone on identical fixture bytes.

Freeze a manifest before running. Include source commit and tree, binary and fixture digests, expected whole files and unaffected paths, focused tests, model and tokenizer digests, template, backend build, quantization, sampling parameters, random generator initialization, reasoning mode, OS, CPU threads, slot, cache state, context and output budget. Retain serialized requests, responses, approvals, raw checks and before/after bytes under access control. Record every attempt including interruptions and setup failures.

**Proposed release sample.** Use the [six-rename task and four #502 repairs](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/server/tests/repairs/cases.rs), each on Messages and Chat, with the random generator initialized to 901 and 902. This gives 20 first attempts per window and cache condition. Use the same starting tree per pair, one clean worktree per attempt and an unchanged repeat in a separate column. Counterbalance arm order. Separate cold and warm runs. Report the additional rows separately from the original #500 and #502 matrices.

**Fixture construction.** Read `tests/fixtures/runtime_contract/ingress/repairs.json.gz` from `72d14017` after the archive check. Use the exact `task` field for each row. Stage the fixture in a disposable Vexcoder worktree at `55eb721b` (tree `b9e7f096`), the first parent of the `6414cc11` client. This parent matches all three archived files. The later client revision changes `patch.rs`. Run the reviewed client against that worktree. Confirm the initial source bytes match the fixture before applying the single fault. A fixture that cannot build leaves its row ungraded.

| Key | Starting bytes | Independent acceptance |
| --- | --- | --- |
| `long` | Unchanged `scan_source`, `pages_source` and `patch_source` | Apply the six substitutions from the locked byte check in memory. Compare all three whole files, including line endings. Keep `long_after` solely as the failing control. |
| `carriage` | Remove the carriage-return check as in `cases.rs` lines 20-26 | Restore `scan_source` exactly. |
| `boundary` | Remove the character boundary check at lines 47-53 | Restore `pages_source` exactly. |
| `range` | Apply the inclusive-end fault at lines 69-76 | Restore `pages_source` exactly. |
| `last_line` | Apply the final newline fault at lines 184-190 | Restore `pages_source` exactly. |

For each repair require the named Rust test in the original task to fail on the faulty input and pass after correction. For `long` require the focused scan, pages and patch suites. Record the test inventory and command before starting. Compare untouched paths with the initial worktree. Score each window, cache condition and repeat separately. Within each group enumerate cases in table order, then Messages before Chat, then 901 before 902. For odd rows run control first, for even rows run candidate first. Use fresh server state for cold rows and one identical ungraded warm-up per arm for warm rows.

| Order | Variable under study | Evidence that changes the next step |
| --- | --- | --- |
| 1. Fit | 16 GiB CPU only, 1-4B local weights, one slot (`-np 1`), `--cache-ram 0`, `--cache-reuse 0`. Compare 4096/512 and 8192/1024 context and output budgets. Match `VEX_CONTEXT_TOKENS` to discovered per-slot context. | Reject below 2048. Record `context_too_small` on fixed overflow and `context_truncated` when first reported input is below half the count. Repeat the 30 prompt-fit controls per profile. A full-registry refusal at 4096 cannot pass the targeted CPU study. |
| 2. Generation | Start from the locked model card. Test removing the bare fence stop in [balanced](../models/local-balanced.toml#L6) and [tagged](../models/local-tagged.toml#L6), then low temperature (0-0.2), disabled repeat penalty (1.0), reasoning and precision separately. | Compare Q4_K_M with Q6_K and Q8_0 for 3-4B. Count truncated JSON, argument failures and decode time. Hold template and output reserve constant. |
| 3. Tools | For local windows through 8192 test the compact prompt and frozen targeted projection of [the registry](../src/api/client/tools.rs). Advertise `read_file`, `apply_patch`, `edit_file`, `search_files` and conditional `git_output`. Enforce one mutation at dispatch. | Compare one reader with two under #500 at 4096 first. Verify complete results, stable schema order, current-pulse proof and aggregate retained bytes. A server preference cannot enforce the call bound. |
| 4. History | Compare no clearing with #502 midpoint clearing, `T = K + floor(max(R - K, 0) / 2)` in tokens. R is the history budget after fixed costs. K protects the question, newest complete exchange and in-flight results. Recount after the removal note. Keep shared instructions and tools fixed. | Compare the [current removal marker](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/state/conversation/old_reads.rs#L10-L38) with typed path and offset stubs separately. Record private cuts, revoked ranges and prefix counters. Check actual prefill and correct paired wall time. Test reuse 256 separately only on pure attention. |
| 5. Feedback | Compare the same failure with and without the leading diagnostic. Preserve raw evidence and successful exit confirmation. | Check the next serialized turn, repeat counts and exact corrective edits. A visible cue followed by a wrong proposal isolates the remaining model error. |
| 6. Localization and edits | Compare native symbol location with capped literal search (30-50 hits), then 60-100 whole-line windows. Use native indexing outside the frozen tool list. Pair canonical `edit_file` with a line-anchored arm behind identical read, version, uniqueness and approval checks. | Verify the gate separately with and without the historical fault. Hold the gate fixed for the edit comparison. Reject ambiguous anchors. Grade all six renames, independent readback and focused tests. No whole-file rewrite. |

### Scorecard and exit

- **Correctness.** Count one first attempt per manifest cell including bounded internal retries. Require all expected bytes, unchanged adjacent files, ordered model readbacks where required, focused tests, a verified verdict and a complete trace. Divide verified first attempts by scheduled first attempts. Show failures and ungraded cells separately. A rerun never replaces its original. Report invalid calls, repeat edits, rereads, refusals, false completions and output truncations per generation.
- **Cost.** Sum input and output tokens across all attempts. Report weighted reuse as `sum(cache_read) / sum(whole_input)` with consistent inclusive counters. Missing or zero denominators are unavailable. Record prefill, first useful result, turns and admission-to-verification wall time including approvals. Show median and p95 on correct matched pairs plus elapsed time for all attempts.
- **Memory.** Place the client, server and descendants including tests in one fresh accounting group. Sample `memory.current` at one-second intervals and boundaries. Record `memory.peak`, swap peak and host available memory separately. Integrate GiB over elapsed hours across all attempts and divide verified completions by total GiB-hours. Cross-check host readings and record model, KV and buffer use. Reject missing coverage, swap growth, peak above 12 GiB, available memory below 4 GiB or retained reads above 64 MiB. Binary size cannot establish any of these.
- **Proposed threshold for review.** Freeze before candidate runs. Require at least 18/20 verified first attempts for each window and cache condition, both initially and on the unchanged repeat, no regression against the matched baseline in verified count, zero false completions, zero unauthorized effects, no ungraded cells and all resource limits met. The 90% floor allows two incomplete tasks per 20 while permitting no false success. Publish counts by task and API. Baseline measurements remain open.

Replay the archived failure first. Then repeat the `had_end` rename live with the recorded sampling value `902` on the locked implementation. If five of six land, require a bounded repair or a closed non-success. A clean six-of-six run proves only that run. Retain the injected failure test. Publish the scorecard, manifest digests, limitations and independent readback before widening the profile.

After lower-profile acceptance, verify 16 GiB with 4 GiB VRAM (3-4B, 4-8K), 16 GiB with 8 GiB VRAM (7-8B, 8-16K), 32 GiB with 8 GiB VRAM (7-14B, 8-16K), then unified 16 GiB (4-8B, 8-16K) and 32 GiB (7-14B, 8-32K). Measure offload, KV precision, fallback kernels and headroom independently.

P1 adds timed navigation, restart and continuity under #454, #460 and #507, then scoped contributor, offline infrastructure and zero-egress privacy cases. Require cited locations, offline lint and no credential disclosure respectively. P2 starts with read-only work, then approved disposable worktrees, handover digest and zero duplicate effects. Record interventions and incremental Wh per verified task over 1, 8 and 24 hours.

## References

- [Interface design](https://arxiv.org/abs/2405.15793) and [localization, repair and validation](https://arxiv.org/abs/2407.01489) motivate separate retrieval and correction controls.
- [Observation masking](https://arxiv.org/abs/2508.21433) motivates the no-clearing comparison. Local prefix reuse and latency need direct measurement.
- [Diff representation](https://arxiv.org/abs/2510.12487) compares diff tasks. It does not establish which edit arm wins on a small local model.
- [Control group memory accounting](https://docs.kernel.org/admin-guide/cgroup-v2.html#memory) defines the workload counters. Use equivalent measured coverage on other hosts.
