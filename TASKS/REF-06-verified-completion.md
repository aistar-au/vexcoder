# Verified completion on the lower local profile

**Status:** Proposed for [#511, Require a passing pre-completion verification gate before a task may mark Completed](https://github.com/aistar-au/vexcoder/issues/511) and [#510, Define and benchmark VexCoder's low-resource local-first coding use cases](https://github.com/aistar-au/vexcoder/issues/510)

**Chain:** [ADR-039](../adr/ADR-039-neutral-cli-voice-and-spatial-status-language.md), [ADR-049](../adr/ADR-049-shared-prefix-prompt-caching-and-fork-controls.md), [ADR-052](../adr/ADR-052-canonical-tool-evidence-and-internal-api-conformance.md), [ADR-055](../adr/ADR-055-runtime-result-ownership.md) (proposed)

## Context

A rename can leave valid Rust and the wrong file. The evidence comes from [#503, Clear older reads and replay recorded repairs](https://github.com/aistar-au/vexcoder/pull/503) and [#502, Gate and refine in-place old-read clearing in cut_history](https://github.com/aistar-au/vexcoder/issues/502). In the [recorded rename](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079516305), the edit added `ended` beside `had_end`. The old use remained. Five of six renames matched. [All 1,120 Rust tests passed](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079170423). The [same request 8 proposal](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079298893) occurred on the control.

The [#503 recording index](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8115010805) reports 399 attempts across two revisions and five hosts. The driver recorded 317 failures, 82 ungraded attempts and zero passes. Only 204 attempts belong to `461f4742`. Across its 153 graded L4 rows, 132 of 145 first patch-file edits preceded a prefix change. Check the input and the proposed change before attributing those failures to clearing.

The [#509 audit](https://github.com/aistar-au/vexcoder/blob/7e0cedabe448785689bd0e0fa631cbb8e08115c3/TASKS/REF-05-correctness-audit.md) records a separate result on `0d25d847`. Six repairs left six faulty files unchanged across 190 events, 42 matched call pairs and six pulse ends. A pulse end marks the end of a turn. The task needs evidence of what changed.

## Decision

- The skill declares the recipe and its check kinds. The approved task supplies the files, identifiers and scope.
- The loop verifies the current workspace and decides whether to continue.
- The profile fixes the available tools, permissions and resource limits before the first request.
- The task writer records one verdict. Each surface reports that verdict.
- The benchmark grades the resulting files independently. A correct refusal can still leave an incomplete task.

### Definitions and pass conditions

Each layer answers one question and has its own pass condition. A pass applies to that layer only.

| Layer | Question | Pass condition |
| --- | --- | --- |
| Schema and protocol | Is the call or result valid, and does each adapter preserve its meaning? | Known valid and malformed calls give the expected result on Chat, Messages and v1 output. Duplicate keys and unknown fields are rejected before dispatch. |
| Skill | Which kinds of change and check does this recipe use? | Each declared check kind loads. The approved task supplies its file, identifiers and scope, which resolve to one location. An absent check is recorded as `not declared`. |
| Profile | Which model, tools, permissions and limits apply? | Effective settings match the profile from admission to the end of the pulse. Resource fit is measured on the stated hardware. |
| Tool operation | Did the admitted operation change only the admitted bytes? | Disk bytes match the admitted change. A rejected call leaves every file unchanged. |
| Loop | Does the evidence support completion, another attempt or a stop? | Scripted correct, partial, unchanged, cancelled and exhausted runs give the expected verdict on every surface. |
| Model recovery | Can the model correct a failed result within a fixed budget? | Final bytes match the expected file. Report repair rate, unrequested changes and exhausted turns separately. |

**Example (source record needed).** In one recorded recovery, the declared function spans lines 84-128. The model requested an edit at line 301 of the same file. The call was valid and the tool wrote the requested bytes. The offline scoped check found a changed line outside the function. The schema and tool operation passed. The task result failed.

**Thresholds.** Each threshold belongs to one measurement.

- The completion gate proceeds independently of the repair rate.
- **Source record needed.** The 9/18 rule and its Q2 rename comparison have no linked definition or recording. Set retry policy from an appended live retry with a published manifest.
- The proposed >=218/256 overall and >=12/16 per group-round floor covers verified `-given` first attempts across the 320-cell schedule, with the 64 `let` substitutions reported separately without threshold.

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

**Current state.** On the lock, [SkillsRegistry](../src/skills.rs#L24) serves only `vex skills list` and `vex skills remove`. Task admission does not load it. Connect the registry to admission first. Step 2 in the review order covers this work.

Extend [SkillEntry](../src/skills.rs#L16) with an optional, defaulted list of check kinds. Round-trip legacy registries. Reject malformed or unknown kinds during loading. An earlier binary omits the new field when it saves the registry, so test that downgrade and report the missing checks as `not declared`.

Store the file, identifiers and scope in the approved task. The same skill then serves every rename. Bind the selected version, check kinds and task values together at admission. Require explicit edit or read-only intent from the task policy. Confirm the scope before the first request. A model reply cannot downgrade edit intent.

The skill holds the reusable part.

```toml
[[skills]]
name = "rename"
version = "1"
source = "workspace"
path = ".agents/skills/rename"

[[skills.checks]]
kind = "absent_identifier"

[[skills.checks]]
kind = "rename_only"
```

The approved task holds the values. This proposed shape needs review with the step 2 test.

```toml
[task]
intent = "edit"
skill = "rename"
instruction = "Rename had_end to ended in src/tools/operator/patch.rs."

[[task.bindings]]
file = "src/tools/operator/patch.rs"
identifier = "had_end"
replacement = "ended"
scope = { function = "patched" }
```

Each binding supplies every check kind that the skill declares. A missing value is an admission error. Send `instruction` to the model as the user message and keep the policy table out of the prompt. Require the instruction to name each file, identifier and replacement, so that a later diagnostic adds no new requirement. A client with the gate and a client without it then receive the same text.

Declare both checks for a rename. `absent_identifier` confirms that every old use changed. `rename_only` confirms that every changed line is the requested rename.

For a range, replace the `scope` line with `scope = { first = 31, last = 34, before = "A", after = "B" }`. Replace `A` and `B` with the exact adjacent source lines excluding line endings. Use one-based inclusive lines at admission. Require both anchors to occur once, in order, then scan only the lines between them on each read. For a function, select identifier tokens in the unique syntax node including its declaration. Treat a parse error as unresolved scope. Use a workspace-relative path and exactly one scope, a qualified function or an anchored line range with before and after context. Resolve uniquely at admission and after every change. The [historical function](https://github.com/aistar-au/vexcoder/blob/6414cc1194f31d6464b50bcb67a6ff6a33c1f215/src/tools/operator/patch.rs#L31-L48) uses lines 39 and 48. The [candidate](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/tools/operator/patch.rs#L24-L34) uses 31 and 34. This path is absent on the main lock. Use fixture source for the historical case.

Freeze the model and agent profiles, effective command list, sandbox, tool projection, context, output reserve and turn cap. A skill may select approved validation targets. The profile retains control of permissions and hardware limits. Treat an invalid required configuration as an error. Record the source of inferred commands because [load_or_infer](../src/runtime/validation.rs#L219) can fall back to them.

### B. Verify before closing the pulse

Put one operation on [EditLoop](../src/runtime/edit_loop.rs#L87). Invoke it on a normal model stop, including silence or a completion reply, after outstanding calls settle and before [normalization](../src/runtime/json_handoff.rs#L718) emits an end. Share that operation through [RuntimeContext](../src/runtime/context.rs) with ordinary and headless turns that bypass `EditLoop::run`. Keep local operations such as `/memory clear` outside it. A denied, cancelled, errored or exhausted pulse takes its own stop path first.

| Order | Input and owner | Result |
| --- | --- | --- |
| 1. Mutation and readback | Use `check_workspace_dirty` for baseline context. Join approved dispatch receipts to actual file identity, before digest, intended replacement and resulting digest. Reopen each affected path within the authorized workspace. Compare the final composed spans and unrelated bytes against the admitted changes. | Require a net change from task admission for edit intent. Reject stale, reverted, unexpected or missing writes. Verify creation or deletion against expected presence. Explicit read-only intent skips mutation presence and rejects writes. Silence alone supplies no answer. Require a delivered result before verifying a diagnostic task. |
| 2. Scoped invariant | Resolve each declared scope on current bytes. Use native symbol lookup and bounded literal search with language identifier boundaries. Ignore adjacent functions and larger names. Scan to exhaustion for a zero result. For `rename_only`, compare the current file with its bytes at task admission. Apply the declared replacements for that file together. Require equal line counts, each changed line inside its declared scope and each changed line equal to the admitted line after replacement. Stop after three offending coordinates for a failure. | No subprocess. No declaration records `not declared`. A missing or ambiguous scope, unsupported syntax, incomplete scan or read error cannot establish absence. A surviving token or a changed line beyond the declared rename blocks validation. |
| 3. Project validation | Run the frozen [ValidationSuite](../src/runtime/validation.rs#L95) once under existing command authorization, sandbox, cancellation, timeout and output bounds. Match every required command to one output. Recheck file identity and digests before publishing. | Require at least one command and all required exits zero. Explicit read-only intent or an empty command list records `not run`. Missing outputs, timeout, runner error or changed files cannot pass. Preserve the first diagnostic before tail truncation. |

**Command list and time limits.** Without `.vex/validate.toml`, this repository [infers](../src/runtime/validation.rs#L178) `cargo check`, `cargo test` and `make test`. The runner starts them together with a [60 second limit](../src/runtime/validation.rs#L9) each. For the benchmark, commit an explicit command list to the fixture with one focused test command. Measure a cold and a warm build on the 16 GiB CPU host before the first model request. Set each limit above the slower measurement and record both. Run commands one at a time on this profile so their memory use stays within the recorded budget. Record a timeout as a runner result with its own reason code. Keep it separate from a failed test and send no retry to the model.

Keep `rename_only` separate from the readback in step 1. The readback confirms that an approved change landed. The declared scope confirms that the approved change was the requested one. **Source record needed.** #511 reports the following replay without a script, input digest or commit. Publish those before using the counts as acceptance evidence. In that [offline replay](https://github.com/aistar-au/vexcoder/issues/511), 40 of 138 saved renames were wrong. `absent_identifier` found 23. Both checks together found all 40 and accepted all 98 exact files. The replay covers single renames with a known scope. Measure repair separately.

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
| Missing evidence, policy violation, runner error or validation timeout | `Failed` | 1. Preserve the cause. Never repeat an uncertain effect. |

**Check after each edit.** When the task declares checks, run the readback and the scoped invariant after every recorded write. These checks start no subprocess. If a check still fails, keep the pulse open and let the model continue. An unfinished edit adds nothing to the repeat counter. When every declared check passes for every binding, run the project validation once for that file revision. If it passes, record the verdict and end the pulse before another model request. If it fails, append its notice under the retry rules below. A task without declared checks waits for the normal model stop.

**Ordered verification reads.** A task can set `readback = "between_steps"` to require the model to read the changed lines of each declared binding before editing the next one. Use `readback = "each_step"` to require the final model read too. Both policies follow declaration order. For tasks without this field, the between-step policy applies when the instruction names `read_file` and lists two or more bindings individually in declaration order. Each numbered line must name the file and both identifiers. Other tasks retain their existing checks.

**Read guidance during an edit.** A partial write leaves the current step open. Use the same read requirement for the write decision, the edit result and the loop warning. When a retry needs a fresh page, give the file, offset and limit for the remaining occurrences before suggesting another edit. When the next write is already allowed, do not add a read solely because the step has several sites. After the last change, apply the declared verification policy to the full changed range on the new revision.

Count only post-edit `read_file` results for the current workspace file and revision. The model must answer a request carrying the changed lines. Consecutive or overlapping pages selected with `offset` and `limit` can supply the full range together. A gap, a pre-edit read, a different file or a read requested alongside the next edit cannot satisfy the check. A retained tool result supplies no workspace read.

Keep a partial rename on its current binding. When it is complete, direct the next read to that revision. Refuse edits that skip ahead or combine steps. The last binding under `between_steps` still requires native file readback and validation before success.

**Regression controls.** Return to an earlier file after editing a second file. Without the required post-edit reads, the ordered task must stop before the second write and skip validation. The same edits in an ordinary unordered task must still pass without extra reads. Exercise both protocols, a split page and a missing line. Replay allowances belong only to tests. Keep the production round and retry limits unchanged.

**Failed edit calls.** Return an unmatched `edit_file` text or a missing path to the model as an ordinary tool error. The pulse and task stay open. Existing repeat limits still apply.

**Changes made by approved commands.** Compare the task files before and after each approved command. Record a change under that command's call and invalidate earlier check results, then run the checks again. A change found at any other time remains an external overwrite and fails the readback.

**Served pulses.** Apply the same operation to `/v1/pulses`, which starts its pulse in [local_api.rs](../src/local_api.rs#L264). The live driver uses that route, so a gate limited to batch leaves live results unchecked.

**Refusal path.** On the lock, no code returns [EditLoopOutcome::ApprovalDenied](../src/runtime/edit_loop.rs#L37), and the [interface maps it](../src/app/model_update.rs#L576) to a cancelled pulse. A refused edit that leaves no patch reaches the retry branch. Carry the typed decision out of the edit turn, return `ApprovalDenied` before any retry, and record the task as `Failed` with a denial reason. Keep `Cancelled` for an interrupt.

Keep a task-local counter per signature. Key it by gate, declared target, reason code, command label and exit status where applicable, and the current target digest. For missing mutations use the original scope digest. For a native hit use the declared identifier and function or range anchors. Exclude timestamps, moving line numbers and evidence IDs. Stop on the third occurrence before scheduling another request. A refusal or cancellation takes precedence, then the repeat guard, then the cap. Reuse the existing turn budget across retries.

Within a pulse keep tool rounds open until the decision. On retry, keep `Running` and publish no final end. Allow six attempts by default, including the initial one. Clamp configured limits to 1-12 as in `EditLoop`. Cap the notice at 300 Unicode characters including an ellipsis when shortened. Prefer the first diagnostic in command declaration order, then file order and line number for native matches. Append the notice once as new input under ADR-049. Compare the previous serialized messages byte for byte before any independently recorded #502 cut. Do not resubmit the original instruction with the notice. Use concise status lines.

- `The workspace is unchanged. The task is incomplete.`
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

**Review gate.** Settle this v1 mapping with its readers before steps 5 to 7. A reader that sees only the `failed` end would report an unverified finish as a failure.

For v1, propose a non-recoverable `error` with stable code `verification_not_run` and the shared notice followed by a `failed` pulse end for an unverified finish. Handle the code at the writer before generic error reduction. The transport closes without a retry. The task remains `FinishedUnverified`. Test that a reader preserves the code through the end and distinguishes it from an actual failure. If a supported reader loses the distinction or ends early, block rollout for a reviewed versioned contract. Never invent an enum value, parse prose for state or report an unchecked success. For the cap emit `max_turns_reached` before the failed end. Use `cancelled` for cancellation.

### E. Implement in review order

Follow [REF-02](REF-02-runtime-implementation-checklist.md#required-order) and [REF-03](REF-03-runtime-implementation.md#current-implementation-order). Keep the following test names proposed until each exists. For each change, record one failing Rust anchor on the implementation parent, the minimal correction and the passing run on the resulting commit and tree.

| Step | First test and target | Counterexample and exit |
| --- | --- | --- |
| 1 | `empty_stop_needs_a_verdict` in batch tests, then `src/batch_mode.rs` | Empty model turn and `DONE` with no edit both fail to complete. Local memory clear retains its existing approval and exit behavior. |
| 2 | `skill_check_round_trip` in `src/skills.rs`, then `task_binding_at_admission` in runtime tests | Legacy entry, known and unknown kinds, a save by an earlier binary, missing task value, malformed scope, path escape and attempted profile change. Load the registry through task admission. Bind one skill to two different renames. |
| 3 | `verified_mutation_requires_readback` in edit loop tests | Pre-existing dirt, previous pulse, no-op, external overwrite and reverted change fail. One admitted edit passes. Verify the native check and command counters stay zero on a mismatch. An unmatched `edit_file` followed by an exact edit completes. An approved formatter that changes an edited file refreshes the record and completes. |
| 4 | `scoped_rename_after_line_shift` in edit loop tests | Insert a line above `patched`. Reject the old declaration or use inside it. Allow `had_ending`, comments, strings and an adjacent function with `had_end`. Reject removed or duplicated anchors. Approve the same rename in an adjacent function and require its line as the failure. Accept the exact rename. Count zero spawned processes. Then script an exact edit with further model replies queued. Require completion with zero further requests, in batch and on `/v1/pulses`. |
| 5 | `empty_suite_is_not_run` in validation tests | Exercise both runners in a root without inference. Ask a question in a Cargo root and count zero validation commands. Require exit 3 and zero retries. Test all-zero, mixed exits, missing output, timeout, cancellation and large output with a diagnostic at the start. |
| 6 | `retry_preserves_prefix_and_authority` in runtime tests | Record both serialized APIs. Require a single appended cue, unchanged grants and a fresh model read before another edit. Stop on three equal failures, a varying failure at the cap, refusal and cancellation. A refusal sends zero further model requests. Test a failed hook after a landed edit. |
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

**Why localization ran first.** The [recording index](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8115010805) covers 399 attempts at 8192 context. GPU host L4 ran 360 of them and CPU hosts ran 16. For `461f4742`, both original lines were visible at 21 of 145 first `patch.rs` edits on L4. Of those edits, 132 came before the first prefix change. Some runs saw both lines and still proposed a wrong edit, so grade visibility and the edit separately. Historical rows guide this order. They supply no result for the CPU profile.

**Stage 1 result.** The [final table](https://github.com/aistar-au/vexcoder/issues/510#issuecomment-8168956092) on #510 holds every row and manifest digest. The Messages route at server source `b73db588` drops a top-level sampling value, so the 902 Messages rows repeat 901. This summary counts each host, API and distinct sampling value once.

| Hosts | Prompt | Both lines visible | File exact | Finished properly |
| --- | --- | --- | --- | --- |
| CPU, deciding | Original | 2 of 2 | 2 of 2 | 0 of 2 |
| CPU, deciding | With location | 1 of 2 | 1 of 2 | 0 of 2 |
| GPU, supporting | Original | 3 of 3 | 2 of 3 | 1 of 3 |
| GPU, supporting | With location | 2 of 3 | 0 of 3 | 0 of 3 |

- The location prompt missed the 4 of 4 visibility limit. Stage 1 is closed.
- The location named lines 32 to 133, which hold 4380 bytes. The client keeps [2500 characters](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/state/conversation/history.rs#L14) of a tool result. Both target lines fit in lines 32 to 48, which hold 765 bytes. A narrow range is untested.
- With the original prompt, the deciding CPU files were exact after reply 9 and the model kept working until reply 27 or 29. Every file that became exact stayed exact. Test the finish next. One GPU row left the rename incomplete, so an exact file is not assured either.

**Stage 2 result.** Client `461f4742` ran against the gated client `007e2110` on three cloud CPU hosts. All eight attempts are graded. The [table](https://github.com/aistar-au/vexcoder/issues/510#issuecomment-8171028697) on #510 holds every row.

| Client | File exact | Finished properly | Requests after exact | Wrong completions |
| --- | --- | --- | --- | --- |
| Control | 4 of 4 | 0 of 4 | 24 to 31 | 0 |
| Gated | 2 of 4 | 2 of 4 | 0 | 0 |

- The finish limit passed. Both exact gated files finished with no further model request.
- The accuracy limit missed. It asks for 3 of 4 exact gated files.
- All four gated attempts first proposed lines 39 and 48 as adjacent text, and the client refused that edit. Both 902 attempts recovered. Both 901 attempts repeated it three times and stopped before the gate was reached.
- The two clients differed in more than the gate. The gated edit route adds [676 characters of coding instructions](https://github.com/aistar-au/vexcoder/blob/007e21104635dc42a95ab790478cfd3d04ee74e5/src/runtime/context.rs#L210-L224) to the system prompt. Read this result as prompt and gate combined.

**Stage 2 repeat.** Client `0c3a5335` is `007e2110` with the control's system prompt. On both APIs its complete first request equals the control's, byte for byte. Four gated attempts ran, each on the host of its pair, and are compared with the recorded control attempts. A [second table](https://github.com/aistar-au/vexcoder/issues/510#issuecomment-8171519892) holds the rows.

| Client | File exact | Finished properly | Requests after exact | Wrong completions |
| --- | --- | --- | --- | --- |
| Control, recorded above | 4 of 4 | 0 of 4 | 24 to 31 | 0 |
| Gated `0c3a5335` | 4 of 4 | 4 of 4 | 0 | 0 |

- Both limits passed. Stage 2 is closed.
- Every gated file became exact after reply 10, the same reply as its control. The gated client ended there and the control continued.
- The missed edits did not recur once the added prompt was removed. This is one task on one model, so stage 3 measures a longer one.

**Stage 3 result.** Client `461f4742` ran against the gated client `97b5a023` on the six-rename task, on three cloud CPU hosts and one local CPU host. All eight attempts are graded. The [table](https://github.com/aistar-au/vexcoder/issues/510#issuecomment-8173464762) on #510 holds every row.

| Pair | Control, renames exact | Gated, renames exact | How the gated attempt ended |
| --- | --- | --- | --- |
| Messages 901 | 5 of 6 | 5 of 6 | One repair attempt, then the 64-round limit with the remaining match recorded |
| Messages 902 | 2 of 6 | 2 of 6 | The driver stopped it at the third identical failed edit |
| Chat 901 | 5 of 6 | 5 of 6 | One repair attempt, then the 64-round limit with the remaining match recorded |
| Chat 902 | 2 of 6 | 2 of 6 | Recorded failure after the output limit cut a second edit |

- **The original limit was not met.** It asked the gated client to complete only exact files and to finish more tasks than the control. Neither client finished a task.
- No attempt completed with a wrong file.
- In both 901 pairs the gate named the missed line and started a repair. The history cut had removed the list of six renames by the next request, so the model did not know the change to make.
- The 902 Messages attempt ended through the driver, so it does not show how the client would have stopped.
- No six-rename file became exact, so this stage does not show the immediate finish on exact work. The stage 2 repeat shows it for one rename.

**Changed acceptance rule, 2026-12-29.** The maintainer changed the rule for #513 after seeing the stage 3 result. The original limit compared finished tasks, which depends on the edits that the model proposes. #511 states that the completion gate proceeds independently of the repair rate. The original limit and its result stay above and are not regraded.

| Requirement for #513 | Evidence |
| --- | --- |
| Exact, validated work ends the task at once, with no further model request. | Scripted runs on every surface. Live: the stage 2 repeat, 4 of 4 on `0c3a5335`. |
| Incomplete work gets a bounded repair attempt when the rules in section C allow one. Otherwise the task stops and records the reason. | Scripted runs on every surface. Live: a 5 of 6 result is refused, then repaired or stopped, as in both 901 pairs above. |
| An incorrect completion is never reported. | Zero in every scripted and live run. One occurrence fails #513. |

The live rows had to be repeated on the final #513 candidate, including the recorded value 902, because the results above come from earlier commits. An attempt that the driver stops does not count as evidence for the second requirement.

**Results under the changed rule, 2026-12-29.** The six-rename task ran again on three local CPU hosts, once per row below. Both clients combine the #513 gate with #503 and the repair changes tracked in #510.

| Client | Attempts | Finished with every rename exact | Requests after exact | Incorrect completions |
| --- | --- | --- | --- | --- |
| [`c91067a4`](https://github.com/aistar-au/vexcoder/commit/c91067a4) | 7 | 3 | 0 | 0 |
| [`04180531`](https://github.com/aistar-au/vexcoder/commit/0418053195fbc24d68017c9c57ff5be4225a2b3c), which contains #513 at [`d1c3c51a`](https://github.com/aistar-au/vexcoder/commit/d1c3c51a00edb172fde924d48beef869e463c871) | 7 | 7 | 0 | 0 |

- The [`c91067a4` table](https://github.com/aistar-au/vexcoder/issues/510#issuecomment-8177659866) and the [`04180531` table](https://github.com/aistar-au/vexcoder/issues/510#issuecomment-8179512303) on #510 hold every row and manifest digest.
- The `04180531` rows cover Messages and Chat with 901 and 902. The client ended each task itself after validation passed.
- The seven rows are not seven independent samples. On one host, Messages and Chat made identical calls for each value.
- The driver stopped the four unfinished `c91067a4` attempts at the third identical failed edit, so they are not evidence for the second requirement.
- Every `04180531` attempt finished, so none exercised a repair after a refused completion. The second requirement therefore relies on the scripted runs and the earlier 901 pairs.
- These results describe the combined client. #513 alone does not include the repair changes, so its repair rate can be lower.

Measure the repair rate separately under #510: repaired tasks divided by the attempts that needed a repair, with the model, wording and history rules named. It does not decide #513. It still counts toward the verified first attempts in the release sample.

**Grading.** Record two results for each attempt: whether the file is exact and whether the task finished properly. Three identical failed edits is a model failure and is graded. Only an outside interruption or a setup fault leaves an attempt ungraded. Keep the original manifests and note any regrading beside them.

| Stage | Work | Continue when |
| --- | --- | --- |
| 0. Offline | Verify the fixture digests, driver grading and prompt fit against scripted responses. | Driver and fixture checks pass. No model requests. |
| 1. Localization pilot | Decided above. | Closed. Post the table on #510. |
| 2. Finish comparison | Closed. Both limits passed in the repeat above. Single `had_end` rename, 4096 context and 512 output on 16 GiB CPU hosts. Compare client `461f4742` with the same client plus the gate. Both send the model the same complete first request. Messages and Chat, 901 and 902. Eight attempts in total. Each pair stays on one host and the starting client alternates. | Every attempt with an exact file on the gated client finishes properly, with no model request after the file first became exact. At least 3 of 4 gated files are exact. Stop at the first completion with a wrong file. |
| 3. Six renames | Run the six-rename task once per API and sampling value on both clients. Eight attempts in total, with 64 tool rounds for both clients, the most that the client allows. Validate with one command for the scan, pages and patch tests. | Closed. The original limit was not met: the gated client completes only exact files and finishes more tasks than the control. The changed rule above now decides #513. |
| 4. Release sample | Freeze the manifest and run the matrix below. | Steps 1 to 6 pass on the candidate, the changed rule above holds, the scorecard rejects reused recordings and missing verdicts, and a maintainer approves after reviewing stages 2 and 3 and the repair rate. |

**Hosts for stage 2.** Five CPU hosts can share the work: two local machines and three cloud machines with 4 cores and 16 GiB. Give four hosts one pair each and keep the fifth as a spare. Every host uses the model file with SHA-256 `7add73b0607b498f79157a5f4e4ccddc14ad7afd61d76655e064e1e92476267e`, 11331542176 bytes, and server source `b73db588`. Record server and client digests, processor, memory and swap for each host. Compare results within a pair. Compare times only within a host.

**Sampling value.** On the Messages route, send the value inside `extra_params`. Server source `b73db588` merges that object into the converted request. Before the first attempt, send one short request per value and confirm that the server reports the requested value on both routes.

**Finish on the gated client.** The loop ends the task, so no DONE reply is expected. Count an exact file with a `completed` pulse end as finished properly. Keep DONE as a requirement for the control.

**Fixture for the gated client.** Add the skill registry and an explicit `.vex/validate.toml` with one focused test command. Exclude those two files from the unchanged-files check. Build once before the first attempt and set the time limit above the measured cold build. On one cloud host with the model loaded, `cargo test --locked --lib patch` took 146 seconds cold and 8 seconds warm, so the default 60 second limit fails a cold build. Use 300 seconds.

**Server memory.** Start every host with `--no-repack`. On one 16 GiB cloud host this lowered private server memory from 6994 to 535 MiB, and one short request ran no slower. That leaves room for the validation command.

**Entry to stage 2.** The gate passes the step 3 and 4 tests above, and a test branch combines #503 with #513. On `5395fc10` and `461f4742` that merge conflicts in six Rust files. The driver runs on every host without private paths or addresses.

These limits are proposals for review. If the file is wrong with both lines visible, move to the edit representation arm. If the lines are absent before the first edit, correct retrieval and return to stage 0. Repeat an unchanged configuration only for a planned confirmation.

**Cost.** The release sample needs 160 attempts per arm: 20 per cell, two windows, two cache conditions and two rounds. A baseline and a candidate need 320, including 64 six-rename attempts. Recorded CPU attempts at 8192 took roughly 6 to 34 minutes each, so those 64 alone would take about 6 to 36 hours.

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
| 2. Localization and edits | Compare native symbol location with capped literal search (30-50 hits), then 60-100 whole-line windows. Use native indexing outside the frozen tool list. Pair canonical `edit_file` with a line-anchored arm behind identical read, version, uniqueness and approval checks. | Verify the gate separately with and without the historical fault. Hold the gate fixed for the edit comparison. Reject ambiguous anchors. Grade all six renames, independent readback and focused tests. No whole-file rewrite. |
| 3. Feedback | Compare the same failure with and without the leading diagnostic. Preserve raw evidence and successful exit confirmation. | Check the next serialized turn, repeat counts and exact corrective edits. A visible cue followed by a wrong proposal isolates the remaining model error. |
| 4. Tools | For local windows through 8192 test the compact prompt and frozen targeted projection of [the registry](../src/api/client/tools.rs). Advertise `read_file`, `apply_patch`, `edit_file`, `search_files` and conditional `git_output`. Enforce one mutation at dispatch. | Compare one reader with two under #500 at 4096 first. Verify complete results, stable schema order, current-pulse proof and aggregate retained bytes. A server preference cannot enforce the call bound. |
| 5. Generation | Start from the locked model card. Test removing the bare fence stop in [balanced](../models/local-balanced.toml#L6) and [tagged](../models/local-tagged.toml#L6), then low temperature (0-0.2), disabled repeat penalty (1.0), reasoning and precision separately. | Compare Q4_K_M with Q6_K and Q8_0 for 3-4B. Count truncated JSON, argument failures and decode time. Hold template and output reserve constant. |
| 6. History | Compare no clearing with #502 midpoint clearing, `T = K + floor(max(R - K, 0) / 2)` in tokens. R is the history budget after fixed costs. K protects the question, newest complete exchange and in-flight results. Recount after the removal note. Keep shared instructions and tools fixed. | Compare the [current removal marker](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/state/conversation/old_reads.rs#L10-L38) with typed path and offset stubs separately. Record private cuts, revoked ranges and prefix counters. Check actual prefill and correct paired wall time. Test reuse 256 separately only on pure attention. |

### Scorecard and exit

- **Correctness.** Count one first attempt per manifest cell including bounded internal retries. Require all expected bytes, unchanged adjacent files, ordered model readbacks where required, focused tests, a verified verdict and a complete trace. Divide verified first attempts by scheduled first attempts. Show failures and ungraded cells separately. A rerun never replaces its original, except a qualifying infrastructure abort under ADR-056. Report invalid calls, repeat edits, rereads, refusals, false completions and output truncations per generation.
- **Cost.** Sum input and output tokens across all attempts. Report weighted reuse as `sum(cache_read) / sum(whole_input)` with consistent inclusive counters. Missing or zero denominators are unavailable. Record prefill, first useful result, turns and admission-to-verification wall time including approvals. Show median and p95 on correct matched pairs plus elapsed time for all attempts.
- **Memory.** Place the client, server and descendants including tests in one fresh accounting group. Sample `memory.current` at one-second intervals and boundaries. Record `memory.peak`, swap peak and host available memory separately. Integrate GiB over elapsed hours across all attempts and divide verified completions by total GiB-hours. Cross-check host readings and record model, KV and buffer use. Reject missing coverage, swap growth, peak above 12 GiB, available memory below 4 GiB or retained reads above 64 MiB; allow <=13.5 GiB PSS and >=2.5 GiB available only while validation compiles or links. Binary size cannot establish any of these.
- **Proposed threshold for review.** Freeze before candidate runs. Across 320 cells, require >=218/256 verified `-given` first attempts overall and >=12/16 per group-round, both initially and on the unchanged repeat, with the 64 `let` substitutions reported separately without threshold, no regression against the matched baseline in verified count, zero false completions, zero unauthorized effects, no ungraded cells and all resource limits met. The >=218/256 overall and >=12/16 per group-round floor permits no false success. Publish counts by task and API. Baseline measurements remain open.

Replay the archived failure first. Then repeat the `had_end` rename live with the recorded sampling value `902` on the locked implementation. If five of six land, require a bounded repair or a closed non-success. A clean six-of-six run proves only that run. Retain the injected failure test. Publish the scorecard, manifest digests, limitations and independent readback before widening the profile.

After lower-profile acceptance, verify 16 GiB with 4 GiB VRAM (3-4B, 4-8K), 16 GiB with 8 GiB VRAM (7-8B, 8-16K), 32 GiB with 8 GiB VRAM (7-14B, 8-16K), then unified 16 GiB (4-8B, 8-16K) and 32 GiB (7-14B, 8-32K). Measure offload, KV precision, fallback kernels and headroom independently.

P1 adds timed navigation, restart and continuity under #454, #460 and #507, then scoped contributor, offline infrastructure and zero-egress privacy cases. Require cited locations, offline lint and no credential disclosure respectively. P2 starts with read-only work, then approved disposable worktrees, handover digest and zero duplicate effects. Record interventions and incremental Wh per verified task over 1, 8 and 24 hours.

## References

- [Interface design](https://arxiv.org/abs/2405.15793) and [localization, repair and validation](https://arxiv.org/abs/2407.01489) motivate separate retrieval and correction controls.
- [Observation masking](https://arxiv.org/abs/2508.21433) motivates the no-clearing comparison. Local prefix reuse and latency need direct measurement.
- [Diff representation](https://arxiv.org/abs/2510.12487) compares diff tasks. It does not establish which edit arm wins on a small local model.
- [Control group memory accounting](https://docs.kernel.org/admin-guide/cgroup-v2.html#memory) defines the workload counters. Use equivalent measured coverage on other hosts.
