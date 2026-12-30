# Vexcoder #507 | Stdio transport, provider state and memory bounds

**Status:** Proposed implementation specification for [#507, Example of a Commit-Locked Implementation Specification: Transport, State Cursor, and Memory Bounds](https://github.com/aistar-au/vexcoder/issues/507)

**Chain:** [ADR-039](../adr/ADR-039-neutral-cli-voice-and-spatial-status-language.md), [ADR-052](../adr/ADR-052-canonical-tool-evidence-and-internal-api-conformance.md), [ADR-055](../adr/ADR-055-runtime-result-ownership.md) (proposed)

[Source lock](#source-lock) | [Delivery order](#delivery-order) | [A. Protocol](#step-a-stdio-protocol) | [A. Runtime](#runtime-integration) | [B. CLI](#step-b-command-and-process-tests) | [C. Cursor](#step-c-keep-response-identity-inbound) | [D. Memory](#step-d-prove-the-memory-ceiling-with-one-and-ten-live-tasks) | [Release size](#release-size-research) | [Review gates](#review-gates)

## Context

The [#507 example](https://github.com/aistar-au/vexcoder/issues/507) predates the merged wire validation. Its proposed channel substitution would leave the UI update queue unbounded, and waiting for a send under the shared mutex could block the decision that releases a waiting tool. Its sample also equates an approval ID with an event ID. That breaks correlation. The design below fixes both problems without changing v1.

Match the [#496 review checklist](https://github.com/aistar-au/vexcoder/pull/496). Separate specification admission, deterministic correctness, model accuracy, performance, evidence completeness and merge authority. A check applies only to its measured tree. Missing or interrupted evidence stays ungraded. Keep failed runs. Never infer approval from a tracker state.

## Decision

Add `vex stdio` as a local, bidirectional JSON-RPC 2.0 profile. Use the four published v1 commands and send the task writer's validated events unchanged. Give the pipe a bounded queue and a single writer. A client must be able to interrupt or answer an approval while the model worker waits. A lost observer must never repeat a tool effect.

**Primary acceptance criterion.** Implement [one shared internal API](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L143-L169). The generation encoder counts the bytes it sends. The shared parser handles both model protocols and their fallbacks. The task writer normalizes and reduces each result before the SSE framer publishes the accepted bytes. Stdio adds framing only. Every result consumer reads accepted frames or their authorized snapshot. The companion [correctness audit](REF-05-correctness-audit.md) maps implementation gaps, edit evidence, alternatives and outstanding work to proof.

**First change.** After design review, add the C0 regression for outbound provider state in a separate test commit. The strict decoder can be tested now in a development checkout. Bind the command to the shared worker after the prerequisites below land. Do not ship a temporary second runtime. Treat the ten-session ceiling and the ARM64 file size as separate measurements.

**Release finding.** The [#508 audit](https://github.com/aistar-au/vexcoder/issues/508) found no standalone suites in the release inputs. The [follow-up review](https://github.com/aistar-au/vexcoder/issues/508#issuecomment-8089193196) found no matching test-helper symbols in the compared artifacts either. First prove what Cargo built and what survived linking. Then test one reduction at a time on the same base commit. Keep all correctness tests in CI.

## Source lock

| Input | Immutable identity and use |
| --- | --- |
| Issue baseline | [30a50e97](https://github.com/aistar-au/vexcoder/commit/30a50e97883a04ad8a6247945bc7326448fee1da), tree `1a6a93c7`, 513 paths. First parent of the implementation reference. |
| Implementation reference `BASE` | [7a32cae7](https://github.com/aistar-au/vexcoder/commit/7a32cae788525a2ab06333c0ff2b8523792e3e42), tree `41dbf1f4`, 537 paths. This is the inspected main tip after [#506](https://github.com/aistar-au/vexcoder/pull/506). Its second parent `cf8df673` has the same tree. All unqualified source references use BASE. |
| Specification precedent | [15fdfd22](https://github.com/aistar-au/vexcoder/commit/15fdfd221390b7850fbebed4330932ca6dce7da3), tree `43afc29e`, merged as [610c5147](https://github.com/aistar-au/vexcoder/commit/610c5147e834a175633df617a9b2cc7cedeea751). Use the later implementation receipts in #496 separately from that source. |
| Pruning evidence only | [#503](https://github.com/aistar-au/vexcoder/pull/503) at [72d14017](https://github.com/aistar-au/vexcoder/commit/72d14017f24ad017678f7adc50ec9a72eca05685), tree `b574ac2b`, eight commits above BASE, 96 paths, +12,276 / -814. The [review update](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102299837) supersedes the seven-commit snapshot in #496 for scope only. Keep the draft separate. |
| Later review evidence | [0d25d847](https://github.com/aistar-au/vexcoder/commit/0d25d8477a26d3c122ae49d529899d9e4f571f42), tree `19a4d6d2`. [Hosted receipt](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102571969) supersedes the preceding draft for review. At that revision the diff covered 96 paths, +12,277 / -814. The last change isolates a receiver test and updates inventory. The production references for the preceding revision still apply. No change to BASE or either v1 schema. |
| Current comparison | [#503, Clear older reads and replay recorded repairs](https://github.com/aistar-au/vexcoder/pull/503) and [#502, Gate and refine in-place old-read clearing in cut_history](https://github.com/aistar-au/vexcoder/issues/502). Compare [461f4742](https://github.com/aistar-au/vexcoder/commit/461f474200b04178b3215fc3b0cfc54a404b6e70), tree `a4317ee6`, with BASE. The 97 changed paths include read authority and repeat-edit handling. Keep the earlier recordings tied to their original source. |
| Completion design | [#512, specify verified task completion and the 16 GiB CPU benchmark (#510, #511)](https://github.com/aistar-au/vexcoder/blob/6dec8c891dfd68f62684dd0da78d82da954fa3c2/TASKS/REF-06-verified-completion.md), revision `6dec8c89`, tree `fec431be`. This proposal defines how the loop grades the task. The adapter carries the result. |
| Issue body fingerprints before adding the guides | SHA-256 over the decoded UTF-8 body including its original whitespace. #507 at 06:25:30Z `a266dbd174ebe03b7357ba787555a6b00b948dcb73be22957d4111297c28c9d6`. #508 at 08:58:49Z `20cd33f949af6f72585d6656154e3ede7404ca0e833e0c87ec4417fe9c2ac2c4`. Comments are separate evidence. |

**Correct the ancestry before coding.** Use the reachable [approval binding change](https://github.com/aistar-au/vexcoder/commit/df20aec8869f4a9b275e2ac953da35f34b0878dd) in [#476](https://github.com/aistar-au/vexcoder/pull/476) for [#459](https://github.com/aistar-au/vexcoder/issues/459). The example's `d6201b8` does not resolve in the main history inspected. Its `ab4e71a` is an [advisory policy change](https://github.com/aistar-au/vexcoder/commit/ab4e71ad3d33badfc2a9ae3fb0dadc90ff82c690). Use [506482b8](https://github.com/aistar-au/vexcoder/commit/506482b86e8b287a34108195e748c5acccfea94f) in [#461](https://github.com/aistar-au/vexcoder/pull/461) for save-before-clear. [77db0d3b](https://github.com/aistar-au/vexcoder/commit/77db0d3b15ee0cb4e34c7ac9b438a5bdda157ee2) and [4caf9491](https://github.com/aistar-au/vexcoder/commit/4caf9491b651f835eda8d40228f8c55ff9e86bd2) cover [#456](https://github.com/aistar-au/vexcoder/issues/456). Verify their behavior against the [P03 delta](https://github.com/aistar-au/vexcoder/compare/30a50e97883a04ad8a6247945bc7326448fee1da...7a32cae788525a2ab06333c0ff2b8523792e3e42).

### Reproduce the source lock

Use a full clone. Fetch the review branches with `git fetch origin refs/pull/503/head:refs/remotes/origin/review-503 refs/pull/512/head:refs/remotes/origin/review-512` if their objects are missing. Git resolves each short name locally. A missing or ambiguous object leaves the comparison open. Preserve the original evidence while obtaining the specified Git objects.

```bash
set -euo pipefail
BASE=$(git rev-parse --verify '7a32cae7^{commit}')
TREE=$(git rev-parse --verify '41dbf1f4^{tree}')
ISSUE_BASE=$(git rev-parse --verify '30a50e97^{commit}')
SPEC=$(git rev-parse --verify '15fdfd22^{commit}')
test "$(git rev-parse "$BASE^{tree}")" = "$TREE"
test "$(git rev-parse "$BASE^1")" = "$ISSUE_BASE"
test "$(git rev-parse "$BASE^2^{tree}")" = "$TREE"
test "$(git rev-parse "$SPEC^{tree}")" = "$(git rev-parse --verify '43afc29e^{tree}')"
PORT=$(git rev-parse --verify '461f4742^{commit}')
test "$(git rev-parse "$PORT^{tree}")" = "$(git rev-parse --verify 'a4317ee6^{tree}')"
test "$(git rev-parse '6dec8c89^{tree}')" = "$(git rev-parse --verify 'fec431be^{tree}')"
test "$(git merge-base "$BASE" "$PORT")" = "$BASE"
test "$(git diff --name-only "$BASE" "$PORT" | wc -l)" -eq 97
git diff --exit-code "$BASE" "$PORT" -- Cargo.toml Cargo.lock schemas/
for rev in "$SPEC" 610c5147 df20aec8 506482b8 77db0d3b 4caf9491; do
  git merge-base --is-ancestor "$rev" "$BASE"
done
python3 - "$BASE" "$ISSUE_BASE" <<'PY'
import hashlib, subprocess, sys
base, parent = sys.argv[1:]
def git(*args):
    return subprocess.check_output(["git", *args])
for rev, n in [(base, 537), (parent, 513)]:
    names = git("ls-tree","-r","--name-only","-z",rev).split(b"\0")[:-1]
    assert len(names) == n
    for p in [b"tests/peak_memory.rs", b"src/state/conversation/old_reads.rs",
              b"src/state/conversation/admission.rs"]:
        assert p not in names
for path, want in {
    "Cargo.toml":"7df060d23ece572fb865792d1bb31c1311a6c5b6730cae7f8f63a14fb2f0e6d2",
    "Cargo.lock":"e9abd9732e77765736e563354932dae1cb6bc6a7c1ee112d21467f9cd1c44652",
    "schemas/runtime_envelope_v1.json":"72c29c2213cace01a4e4d256b68d6ffd1ca40361d48cc659aaa742c8de46deee",
    "schemas/runtime_request_v1.json":"8ecac0b3624d208d73fe6298cf98fe30188cbd4e37417bea21d3fb572777a2b0",
}.items():
    assert hashlib.sha256(git("show",base+":"+path)).hexdigest() == want, path
print("Source lock verified")
PY
```

### Delivery order

The [repository guidance](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/.github/instructions/repository.instructions.md), [Rust conventions](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/.github/instructions/rust.instructions.md), [REF-02](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-02-runtime-implementation-checklist.md#L5-L16), [REF-03](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L9-L29), [REF-04 landing order](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L702-L718) and [proposed ADR-055](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/adr/ADR-055-runtime-result-ownership.md) govern the plan. The RPC method, limits specific to the outer wrapper, timeouts and error numbers below are design choices for admission. They are not existing public APIs.

| Order | Work and owner | Exit condition |
| --- | --- | --- |
| 0 | Documentation on `work/vexcoder-507-spec`. Review this file, the linked audit, the two read-only checks, REF-02 navigation and the regenerated map. | Agree on the profile, controller-loss behavior and gates. No production or Cargo edits. |
| 1 | C0 test now. Develop A0 decoder fixtures independently against BASE. Keep prototype-only code out of the shipping target. | Positive and negative fixtures pass. The public command is still absent. |
| 2 | Start P05 once #503 is integrated and deterministic readback for [#500](https://github.com/aistar-au/vexcoder/issues/500) and [#502](https://github.com/aistar-au/vexcoder/issues/502) passes on main. Follow P05 with identity, P04/P02/P10 and P06/P07 in REF order. The live benchmark, comparison and accuracy work remain open under #500, #502 and #510 respectively. | Single parser, task writer, accepted frames, bounded delivery, one bootstrap and equivalent authorized projections. The reviewed #503 head alone does not meet this gate. |
| 3 | One draft `work/vexcoder-507-stdio` with A and B as sequential commits. Attach A to the accepted stream. Require the shared P11 decision table, P12 cleanup and P09 numbering/recovery before enabling B. Respect intervening scope and storage dependencies in REF-04. | Permit only capabilities already admitted on the integration commit. Protected effects remain unavailable without their independent admission checks. All tests below plus the existing gates pass on the same tree. |
| 4 | D on `work/vexcoder-507-memory` after A and [#454](https://github.com/aistar-au/vexcoder/issues/454), including P08b and restart. | One and ten sessions satisfy both the allocation checks and the absolute peak. |
| Separate | C1 stays closed. #508 measurements may proceed on BASE. Review each proposed release change independently of #503 and #507. | No outbound state, guest runtime, hidden feature change or speculative size credit. |

**When the base commit changes.** BASE fixes the research. Each dependent implementation must fix a new `PARENT` to the actual merged main commit, record its tree and diff it against BASE before editing. Review every changed seam in the table below and repeat the source inventory. Recheck the gates if either ref moves. Do not cherry-pick the historical 184 commits, squash the inherited tree, promote the unpublished experiment or import the prototype patch.

## Approach

| Source finding at BASE | Required change or retained boundary |
| --- | --- |
| [P03 HTTP extractor](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/handlers/request.rs#L5-L32), [strict visitor](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/stream/strict_json.rs#L79-L125), [wire validators](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/wire.rs#L1-L24) | Decode raw bytes before any lossy map. Share the request validator. Preserve HTTP content type, body cap and status behavior. |
| [Shared state and UI callbacks](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/local_api.rs#L24-L88), [publication and completion](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/local_api.rs#L153-L313) | The sink currently erases errors and the mode starts pulse 1. Preserve 64 session updates, 128 peer updates and 128 recent peers. Replace transport ownership with an accepted-frame subscription. |
| [HTTP control and task entry](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/handlers/mod.rs#L317-L527), [facade](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/app/facade.rs#L44-L94), [runtime loop](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/loop.rs#L6-L51) | Registration, decisions and spawn are in HTTP today. P10 must also bound upstream UI delivery. Use the shared runner and its process-local registry, never an internal HTTP round trip or a second model loop. |
| [Normalizer construction](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/json_handoff.rs#L368-L401), [preview and commit](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/json_handoff.rs#L987-L1044) | Plain `new` lacks the publication cursor. Use the live validated path, with accumulator. Freeze the timestamp and all other public fields before final validation and encoding. Retain those bytes across commit and publication. |
| [#503 local API delta](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/local_api.rs#L246-L277) | If integrated, retain its pre-start cancellation token, `PulseCancelled` and `PulseToolPolicy::LocalApi`. Never restore the old boolean or change tool policy to make a test pass. |
| [Sandbox](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/sandbox.rs), [Git admission](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/git/admission.rs), [lease checks](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/git/sandbox.rs), [ADR-054](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/adr/ADR-054-upstream-sandbox-admission-and-execution-boundary.md) | Freeze native containment. No Wasmtime, WASI, additional runtime, MCP server reuse, unsafe block, alternate router or JSON-RPC dependency. Preserve admission, credential and disk policy. |

## Step A. Stdio protocol

### A0. Framing and validation

Adopt the request, response, notification and error shapes in [JSON-RPC 2.0 sections 4 and 5](https://www.jsonrpc.org/specification). This is a restricted single-object stream profile. It does not implement section 6 batching. No handshake, banner, prompts, SSE prefixes, keepalives, content-length headers, client responses, reconnect, compatibility parser or direct tool method.

| Constant | Value | What counts |
| --- | ---: | --- |
| `MAX_STDIO_FRAME_BYTES` | 131072 | Inbound record before LF, including optional CR and all whitespace. Alias `wire::MAX_FRAME_BYTES`. |
| `MAX_ENVELOPE_BYTES` | 131072 | Existing v1 envelope JSON alone. Never shorten accepted JSON to fit the wrapper. |
| `MAX_STDIO_OUTPUT_BYTES` | 131072 + prefix length + 2 | Maximum notification including final brace and LF. Responses must fit the same cap. Compute prefix length from the byte literal below. |
| `STDIO_INGRESS_BUFFER` | 1 | One bounded record waiting for dispatch, plus the current dispatch and the reader's fixed scratch storage. No task per line. |
| `STDIO_EGRESS_BUFFER` | 128 | Shared by replies and events, including the writer's in-flight record. |
| `STDIO_EGRESS_BYTES` | 262144 | Count entire encoded records including LF and in-flight bytes, for one controller. |
| `WRITE_DEADLINE` | 5 seconds | Monotonic elapsed time per record from dequeue through flush. No extension for partial writes. |
| `REMOTE_TTL` | 600 seconds | Shared API approval deadline. Independent of write timeout. No change to interactive screen approvals. |

1. Read fixed 8192-byte chunks. Find LF in slices before copying. Use a reusable bounded record buffer, `checked_add`, and a `discarding` bit. On the first byte over the limit emit one `frame_too_large` fault, clear the record and discard through the next LF. Preserve subsequent bytes from the same read. Never allocate according to a claimed length or use unbounded `lines`, `read_line`, `read_until` or `read_to_end`. A record of exactly 131072 bytes followed by LF is valid for decoding.
2. Strip one trailing CR only after measuring. Require UTF-8. Empty or whitespace-only records, BOM, invalid UTF-8, malformed JSON, trailing values and excessive parser depth produce a parse error. EOF never completes a partial command. Drop pending partial bytes, report one safe `truncated_frame` diagnostic on stderr and apply EOF shutdown. No second error for a record already discarded.
3. Use [`strict_json::parse_bytes`](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/stream/strict_json.rs#L108-L126) with the existing recursion limit. A repeated decoded member anywhere, even `id` and `\u0069d`, is an invalid request with null ID. Classify this strict visitor's data rejection before any attempt to recover an ID. Do not parse into a permissive `Value` first. Never parse provider or tool syntax here.
4. Require an object, `jsonrpc` exactly `"2.0"` and a nonempty string `method`. Only `jsonrpc`, `method`, `id`, `params` are allowed. A valid ID is a nonempty string of at most 128 UTF-8 bytes or a JSON integer token from -9007199254740991 to 9007199254740991 inclusive. Reject null, booleans, arrays, objects, floats and exponential notation. Preserve the decoded ID value and JSON type. A malformed wrapper gets null ID. Treat a valid header with absent ID as a notification. Silently discard it without side effects, including unknown methods and bad params. Clients must use calls for all state changes. An explicit null ID is invalid, distinct from omission.
5. Accept exactly `runtime/request`. Require `params` to be the [v1 request object](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/schemas/runtime_request_v1.json) itself. Extract the schema, empty-task-ID check and conversion from the HTTP extractor into `crate::wire::decode_request(value: Value) -> Result<RuntimeRequest, InvalidRequest>`. Keep the HTTP extraction, media checks, duplicate handling and route restrictions in HTTP. The pipe passes the already strict subtree. No extra payload object, stringified JSON, arrays, aliases, defaults, `repository_scope` or fallback version. Validate before allocating a task, taking a grant or signalling cancellation.
6. For the pipe apply a task label grammar of `^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$` for supplied IDs and use `task-` plus a lowercase hyphenated v4 UUID for generation. Check registry and storage collision before creating a generated ID. Use the shared workspace, task ownership, lock and path validation before opening any state. Reject platform-reserved basenames and ambiguous case aliases at this boundary with -32602. A matching label never grants filesystem or resume authority. Require `request_id` to be 1..128 UTF-8 bytes without control characters. No trimming or case folding. These transport restrictions do not narrow HTTP v1.

### Method and response contract

One controller per process and one active pulse at a time. Allow sequential calls over the same connection. No cross-process grant lookup. Every valid call gets exactly one success or error while output is usable. An acknowledgement confirms admission or decision delivery. Only a validated `pulse_end` conveys the runtime outcome. Clients keep IDs unique while calls are outstanding. IDs are opaque echo values, never lookup keys for task grants. Process repeated outer IDs in receive order without caching results. No implied exactly-once semantics for resubmitted input. Clients must inspect committed state after ambiguous loss.

| `params.type` | Required fields in addition to `type` | Effect and result |
| --- | --- | --- |
| `submit_input` | `request_id`, nonempty `input`. Optional `task_id` may be null. | Start or continue through the API task owner. Missing or null generates an ID. Return `{"ok":true,"task_id":"t"}` with the resolved ID. No separate start or user-turn variant. |
| `interrupt` | `request_id`, `task_id` | Revoke pending grants and signal cancellation before returning `{"ok":true}`. Repetition while cancelling is idempotent. After retirement the task is inactive. |
| `approve_capability` | issued `request_id`, `task_id`, `capability`, `scope` | Exact match on the live binding. Schema accepts `once` or `session`. Current [tool mapping](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/json_handoff/derived.rs#L33-L51) issues `once`. A session upgrade fails. Return `{"ok":true}` only after delivery. |
| `deny_capability` | issued `request_id`, `task_id`, `capability` | Forbid `scope`, including null. Deliver false for the matched request only. Return `{"ok":true}` on delivery. |

Emit the literal keys `jsonrpc`, `id` and exactly one of `result` or `error`. Use `error = {"code":integer,"message":string,"data":{"reason":string}}`. Apply the following precedence from top to bottom after framing. A readable ID is echoed only after wrapper validation. Never echo offending input or internal exceptions.

| Code | Message | Reason and effect |
| ---: | --- | --- |
| -32001 | Frame too large | `frame_too_large`, null ID, resynchronize at LF |
| -32700 | Parse error | `invalid_json`, null ID |
| -32600 | Invalid Request | `duplicate_json_key` or `invalid_request`, null ID, including batches |
| -32601 | Method not found | `method_not_found`, including incoming `runtime/envelope` calls |
| -32602 | Invalid params | `invalid_request` for schema, identifier or variant failure |
| -32002 | Task already active | `task_already_active` for concurrent submit, including a different task on this connection |
| -32003 | Task not found | `task_not_found` for interrupt without its active task |
| -32004 | No pending approval | `no_pending_approval` for wrong task, stale, unknown, expired, interrupted, replayed or mismatched decision. Collapse unknown tasks here on the pipe. HTTP keeps its 404. |
| -32005 | Approval consumer unavailable | `approval_consumer_unavailable` for a dropped matching receiver |
| -32006 | Task unavailable | `task_unavailable` for denied task ownership, busy storage lock, failed recovery or exhausted pulse count. Never silently start over. |
| -32603 | Internal error | `internal_error` for other pre-admission failures. After admission use the shared runtime failure path. Never answer the same ID twice for a single call. |

### Wire examples

Each line below is a complete record. The first two blocks pair a submit with its acknowledgement and first event. The third shows alternative controls. Here `a123` stands for the opaque server-issued ID. For a real decision copy `params.request_id` from the received approval, never the outer RPC ID or `params.frame_id`. The last block shows selected frames from a longer stream. Intervening tool events are omitted for readability.

```jsonl
{"jsonrpc":"2.0","id":1,"method":"runtime/request","params":{"type":"submit_input","request_id":"start-1","task_id":"t","input":"Write ok to out.txt"}}
```

```jsonl
{"jsonrpc":"2.0","id":1,"result":{"ok":true,"task_id":"t"}}
{"jsonrpc":"2.0","method":"runtime/envelope","params":{"version":1,"task_id":"t","pulse":1,"seq":1,"frame_id":"evt:t:1:1","emitted_at":"2026-12-26T12:00:00.000Z","source":"user_request","signal":{"type":"pulse_start","input":"Write ok to out.txt"}}}
```

```jsonl
{"jsonrpc":"2.0","id":"yes","method":"runtime/request","params":{"type":"approve_capability","task_id":"t","request_id":"a123","capability":"write-file","scope":"once"}}
{"jsonrpc":"2.0","id":"no","method":"runtime/request","params":{"type":"deny_capability","task_id":"t","request_id":"a123","capability":"write-file"}}
{"jsonrpc":"2.0","id":4,"method":"runtime/request","params":{"type":"interrupt","task_id":"t","request_id":"stop-1"}}
```

```jsonl
{"jsonrpc":"2.0","method":"runtime/envelope","params":{"version":1,"task_id":"t","pulse":1,"seq":4,"frame_id":"evt:t:1:4","parent_frame_id":"evt:t:1:2","request_id":"a123","emitted_at":"2026-12-26T12:00:00.003Z","source":"runtime","signal":{"type":"approval_request","capability":"write-file","scope":"once","tool_name":"write_file"}}}
{"jsonrpc":"2.0","id":"yes","result":{"ok":true}}
{"jsonrpc":"2.0","id":"no","error":{"code":-32004,"message":"No pending approval","data":{"reason":"no_pending_approval"}}}
```

## Runtime integration

### Shared acceptance gate before A1

1. Start with [the P03 controls](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L71-L95). Reject a duplicate decoded key before building a map. Schema validity cannot prove that links point to earlier frames, a live binding or scope. Test a first sequence of 3, a different task, a frame ID as an approval ID and a `session` answer to a `once` request. Require zero state change from rejected input.
2. Prove exactly one document result for each completed or failed identity before inspecting presentation. The [conversation result arms](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/state/conversation/send_message.rs#L292-L327) and [forwarding helper](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/state/conversation/streaming.rs#L129-L165) can both apply a result. Preserve the model return block. Count dispatch, actual side effects, reducer entries and published frames independently.
3. Validate and stage position, fixed fields, call lifecycle, final serialized size and document change before changing any live object. A rejected candidate consumes no position. After successful commit, deliver one immutable `Arc<AcceptedFrame>` to every subscriber. A subscriber failure leaves the committed result intact. Replay has zero model, approval, file or tool effects.
4. Take the 14 [protocol fixtures](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L281-L300) once each. Check the existing 42 projections. Feed those same 14 captures through the stdio writer and compare every notification payload with the accepted bytes. Repeat on JSON fallback. A second run per view fails the test. Also require a real process test for B.
5. For edit tasks, verify the requested tool, admitted arguments, actual operation, expected bytes, allowed diff, post-edit read when requested and independent validation. Include the [successful but wrong patch](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/server/tests/repairs/cases.rs#L19-L44) as a failing task-grade control. Never infer edit correctness from a valid frame, completed pulse or reader acknowledgement.

### Distinguish delivery from completion

Record the task and pulse IDs, call and grant IDs, dispatch count, resulting file digest, validation record, final sequence, stored task state, pipe exit and headless exit separately. Compare the frames before interpreting the outcome. Strip only the JSON-RPC wrapper or SSE framing. Preserve timestamps, field order and every byte of the accepted payload.

Apply the following cases when the implementation base commit includes [#511, Require a passing pre-completion verification gate before a task may mark Completed](https://github.com/aistar-au/vexcoder/issues/511). Until then retain the existing behavior in B and record the task verdict column as pending. The proposed v1 mapping requires consumer review. Keep that mapping in the shared writer.

| Controlled change from a clean approved write | Shared response | Stored state and headless exit |
| --- | --- | --- |
| Reopen `out.txt` and match exactly `ok`. Run a required successful check. | Passing validation and a single `completed` end | `Completed`, 0 |
| Remove all configured and inferred checks in the fixture | `error` code `verification_not_run`, then `failed` under the proposal. No retry. | `FinishedUnverified`, 3 |
| Leave a scoped reference after a rename | Preserve the first coordinate and request the correction. Count zero validation commands until the invariant holds. | `Running` until repair, guard or cap. No summary while running. |
| Refuse the decision before dispatch | One denial, zero writes, one `failed` end | `Failed`, 1 |
| Interrupt while approval is pending | Revoke the grant. One `cancelled` end. A late reply returns -32004. | `Cancelled`, 1 |
| Exhaust the turn budget | `max_turns_reached` followed by `failed` | `MaxTurnsReached`, 1 |

For every row with healthy output, read through the end event before closing stdin. Require orderly pipe exit 0 even when the task remains unverified or fails. The headless column belongs to the batch projection of the same capture. The stdio client must never launch a second run to obtain it. If a consumer drops the reason or converts the unverified state to success, retain the first differing frame and hold that projection for contract review.

### A1. Ownership and edit list

The following names define the new adapter. `TaskHandle`, `AcceptedFrame`, `offer` and the P11 binding refer to [specified prerequisites](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L438-L479), absent at BASE. Do not add lookalike types when a prerequisite is missing. Adapt the names to its verified public seams in the re-lock receipt.

| Allowed path | Edit |
| --- | --- |
| `src/wire.rs`, `src/server/handlers/request.rs` | Put the shared validated request conversion here. Retain the existing HTTP rejection vocabulary. |
| `src/local_api.rs`, new `src/local_api/control.rs`, `src/server/handlers/mod.rs` | Move transport-neutral registration, interrupt and approval calls out of the HTTP handlers if still local there. Use one `LocalApiState` per service. Map typed `ControlError` at each edge. Keep headers, SSE encoding, HTTP status and routing in the server. Avoid duplicate work if P10/P11 already extracted these functions. |
| New `src/local_api/stdio.rs` | Own the connection, reader/writer handles, cancellation, task registration guard and exit classification. Expose `pub(crate) async fn serve(config: Config) -> anyhow::Result<()>`. |
| New `src/local_api/stdio/codec.rs` | Implement `Framer::push(&mut self, chunk: &[u8]) -> (usize, Option<Record>)`, `finish`, `decode(&[u8]) -> Result<Option<RpcCall>, RpcFault>`, `encode_reply`. A call owns only its bounded ID and typed request. `None` means ignored notification. Return the number of bytes consumed and at most one owned record or framing fault per push. Consume at least one byte for nonempty input. Await bounded ingress admission before processing the remaining slice. Stop on channel closure. |
| New `src/local_api/stdio/output.rs` | Concrete, cloneable `PipeSink` with `offer_event` and `offer_reply`, one FIFO and one output pump. Use `enum Outbound { Reply(Box<[u8]>), Event(Arc<AcceptedFrame>) }` wrapped with the owned permits. No additional runtime serializer. |
| `src/app/facade.rs`, `src/app.rs` | Add `pub async fn run_stdio(config: Config) -> AppResult<()>` delegating to the private service and re-export beside [`run_tui_session`](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/app.rs#L76-L82). Preserve the existing private [library module](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/lib.rs#L16-L23). No new root export. |
| `src/runtime/tokio.rs` | Only re-export the used channel, semaphore or timer items missing from the [runtime imports](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/tokio.rs). Keep dependencies flowing toward runtime. No runtime import of a transport. |
| `src/local_api/stdio/{framing_tests,approval_tests,delivery_tests,eof_tests}.rs` | Register four test modules with `#[cfg(test)]`. Use in-memory sources, controlled writer, fake monotonic clock and counted production dispatch. No test doubles reachable from the CLI. |

**Allowed expansion from #507.** The app re-export, shared validator, control extraction, import seam and process tests are necessary because the referenced facade is private, approval logic lives in HTTP, and binary tests need an integration target. No unrelated edits to schema, tools, Cargo, ADRs, tests or scripts. Update the inventory for every change.

### A2. Dispatch and ordering

1. Build one `LocalApiState` after configuration validation. Feed one bounded command stream to an async supervisor. Select over shutdown, worker completion, reader records, output progress and fatal errors. Spawn the model worker through the shared facade. Never await its entire turn in the input handler. Do not drain provider callbacks or poll a tool from the transport.
2. For submit, validate the task, acquire the active slot and exclusive task guard, complete fallible bootstrap and attach a sink before starting the worker. Keep shutdown selectable while starting. A single pending bootstrap occupies the slot. Keep its handle and cancellation token in the supervisor. Run blocking bootstrap operations off the async worker pool with finite existing resource deadlines. On an early cancel, await cleanup and disallow worker release. Process controls during startup, latch interrupt before acknowledgement and check again before first dispatch. On bootstrap failure release the guard and return one error. On success enqueue the acknowledgement before releasing the worker start barrier. If cancelled before admission, respond `task_unavailable` to the submit and perform no work. On output loss revoke the barrier. Never leave a registration behind. A client sending EOF immediately after submit requests cancellation. It must wait for the end event before closing stdin to obtain the whole result.
3. Use [P09 numbering](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L593-L619). Start a fresh task at pulse 1. For a reused ID verify the checkpoint and increment pulse with checked arithmetic. Each API submit begins with empty model context. Never reinterpret this as interactive resume or copy the last model prompt. Use one task owner, one runtime normalizer and one reducer. Neither the connection nor a transport allocates positions or persists history.
4. For each accepted position offer its immutable JSON in publication order. Prefix literal `{"jsonrpc":"2.0","method":"runtime/envelope","params":`, then the exact accepted JSON bytes without trailing whitespace, then `}` and LF. No extra quotes around params, private annotations or added fields. Keep the [P04 ordering](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L372-L401). First frame is `pulse_start` at seq 1. Require gap-free checked successors, exact `evt:{task_id}:{pulse}:{seq}`, links to earlier frames in the same pulse and one final `pulse_end`. Reject a gap, duplicate or frame after end. Never manufacture missing positions.
5. A request reply may appear between events. For decisions the worker may publish the resolution before the RPC reply. Enqueue interrupt success only after revocation. A reentrant decision on a cancelled generation cannot be accepted. Clients correlate by ID. No arrival-order assumption across those streams. Prevent publication on the connection after its generation retires. Release the active slot only after task completion, pending command cleanup and the owner's checkpoint outcome. Ensure a subsequent submit after the end notification can proceed by waiting for that retirement before dispatching it. Do not drop the process after the first turn.
6. Follow the [lock order](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L473-L475). Clone a handle under the registry lock and drop the guard before await. No task/approval mutex across I/O, capacity waits or joins. When removing a task check the same reservation generation so an old cleanup cannot remove its replacement.

### A3. Fail-closed decisions

The [current request path](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/local_api.rs#L154-L192) generates a UUID and stores the frame ID separately. The [current handler](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/handlers/mod.rs#L393-L462) checks the slot, previews a resolution, removes the match and tests delivery. Keep this correlation. For call-bound requests the request frame points to the tool start and the resolution points to the request frame. An approval never uses an RPC correlation ID as authority. Move authority to the [P11 worker](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L561-L578) when it lands. Do not call `normalize_runtime_request` as a shortcut. It cannot establish grant ownership.

- Open exactly one entry per eligible checked call before offering its request. Bind controller generation, task, pulse, call, exact normalized arguments, capability, scope, policy generation, issued ID, approval frame ID and monotonic expiry. Store only one sender. Reject an ID collision without replacing a live entry. Use the shared worker concurrency limit and a pipe maximum of 128 outstanding decisions, denying before insertion when full. Release the model slot before waiting.
- Match controller and task first. Under the approval lock check liveness, deadline, binding, capability and, for approval, scope. Do not remove a live mismatched entry. Retire an expired entry. Remove one matching slot and synchronously match the single-use send result in the same decision transition. Never leave an await between checking and consuming. Interrupt, revoke and decision compete for the same transition.
- A closed receiver yields `approval_consumer_unavailable`. If the pulse is open, submit exactly one recoverable `error` through the task handle with that code, the issued request ID and a link to the approval frame. After end submit no frame. No approved resolution, replacement grant, retry or dispatch. Preserve [the HTTP 409 regression](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/tests/approval.rs#L103-L131).
- On success only the owner writes `approval_resolved` with the decision and original request ID, parented to the approval request. Then update call status and recheck the exact binding, current policy, lease, program identity, cancellation and revocation at single-use redemption. A successful [oneshot send](https://docs.rs/tokio/1.54.1/tokio/sync/oneshot/struct.Sender.html#method.send) cannot prove consumption or dispatch. Denial or a stale grant runs nothing. A disconnected controlling pipe cannot leave a live grant. No v2 protected operation may be granted over v1.
- Expire at `now >= issued + 600s` even if the timer callback has not run. Fail the pulse with `approval_expired` once and reject late answers. Require P11 to close the [missing-sender success path](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/state/conversation/tools/mod.rs#L52-L78). Use an injectable clock owned by the approval service for tests. No new production feature to enable paused time.

### A4. Bounded egress and real pipes

The [P10 contract](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L538-L559) distinguishes the required worker queue from a subscription. A pipe carries both a subscription and the only controller. Losing that controller denies its grants. A lost HTTP event stream can still have a separate approval route. Keep those policies distinct.

**Required path.** Retain P10 `publish` for lossless internal updates. Reserve an item, then byte permits, before transferring ownership. Drop partial reservations on cancellation. Keep end-of-pulse processing independent of presentation. [Tokio reserve](https://docs.rs/tokio/1.54.1/tokio/sync/mpsc/struct.Sender.html#method.reserve) avoids losing a moved message in a cancelled send. No `blocking_send` on a runtime thread. A bounded output queue alone cannot bound [the current upstream queue](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/context.rs#L10-L39).

**Subscription path.** Use one non-waiting P10 `offer` for events and replies. Put `#![deny(clippy::let_underscore_must_use)]` on the send modules. One short synchronous critical section orders offers and latches closure. The offer path below has no await. The writer runs independently and awaits I/O.

```text
offer(record):
    if detached return Closed
    check the expected event position if this is an event
    compute exact wire length with checked additions
    reserve one outstanding-item permit, then length byte permits
    reserve one bounded mpsc slot
    on any failure release provisional permits, detach once and signal failure
    send record with both owned permits through the reserved slot
    advance last_enqueued only for a successfully admitted event
writer:
    receive one record, record start time and signal progress
    write reply bytes or prefix + validated bytes + closing brace
    write LF and flush
    only after flush advance last_flushed for an event
    release permits and signal completion
```

Use [owned semaphore permits](https://docs.rs/tokio/1.54.1/tokio/sync/struct.Semaphore.html#method.try_acquire_many_owned) with checked conversion to `u32`. The extra item permit keeps a dequeued, blocked frame charged. Count LF once. Queue length alone is insufficient. Retain one shared accepted frame, never a second full JSON string. The cap covers serialized backlog. Track retained object capacity separately in D. No unbounded pending vector, deferred spawn per message, retry queue or duplicate serializer. Signal loss out of band using a cancellation token with a first-failure slot. A failed diagnostic must not re-enter this queue. On `Full`, `Closed`, `TooLarge` or `Missed` detach atomically and admit no further records. Never send a valid-looking suffix after loss.

**OS bridge.** Run reader and writer as independent tasks on a dedicated process-only current-thread Tokio runtime, created on one named OS thread. Connect to the main supervisor only via bounded channels, a progress watch and cancellation tokens. Use `BufReader::with_capacity(8192, tokio::io::stdin())` and a single `tokio::io::stdout()`. Keep the framing buffer outside each select branch. Forward records in order, never wait for model completion on this runtime. Each task selects shutdown against its current read, channel wait or write. Keep a separate stop signal for the writer so clean EOF can drain it. A normal reader completion sends an ordered EOF marker after all complete records. Do not let a closed reader channel overtake that marker. Arm the supervisor's write timer when a record becomes in-flight. Track monotonic record generation and start time in the watch so a coalesced update cannot expire the next record. Never restart a partially completed [write_all](https://docs.rs/tokio/1.54.1/tokio/io/trait.AsyncWriteExt.html#method.write_all). On write timeout abandon that output stream permanently.

[Tokio stdin](https://docs.rs/tokio/1.54.1/tokio/io/fn.stdin.html) can leave a blocking read alive even after task cancellation. Simply aborting its task inside `#[tokio::main]` can hang process exit with stdin still open. At process shutdown cancel and join the two async pumps, then consume only the dedicated I/O runtime with [`shutdown_timeout`](https://docs.rs/tokio/1.54.1/tokio/runtime/struct.Runtime.html#method.shutdown_timeout) using 250 ms and join its owner thread outside the async pool. A pending OS operation may remain until process exit. No task state, lease, credential, worker, registry or storage lock may be owned by that operation. This bridge is single-use, specific to the CLI. Never return to TUI, restart it, or use it for an embedded session. Test the supervisor in process with controlled mock endpoints. If the native blocked-pipe test fails on a supported OS, block release there. A timer alone is not proof of cleanup.

### A5. Shutdown state machine

The supervisor owns `Idle -> Starting -> Running -> Retiring -> Idle` and an irreversible `Closing -> Closed` path from every state. Approval waits are a substate of Running. During shutdown stop accepting commands, close the ingress receiver so blocked senders wake, revoke the controller and all pending senders, signal the active worker as below, observe all join and inner errors, call shared resource shutdown exactly once, remove the matching registration and release owned handles. Do not release an unrelated lease. Follow the [lease release procedure](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/worktree_lease/lifecycle.rs#L44-L68), including dirty or unintegrated worktree refusal. Preserve the task branch and report cleanup failure. Do not force removal.

| Trigger | Required transition | Process outcome |
| --- | --- | --- |
| Normal end | Wait for command sessions, owner finish and checkpoint result. Release the slot. Keep reading. | Remain available, including after a failed model pulse. |
| Interrupt | Atomically revoke decisions and cancel through the current worker token. Preserve settled results. Owner closes outstanding calls and emits one cancelled end. | Keep the pipe open. |
| Clean stdin EOF | Intentional quit. Stop ingress, drop pending decisions, cancel startup or active pulse via the shared token, join the worker and drain queued records while output is healthy. Close all producer clones before waiting for writer EOF. | Exit 0 after orderly cleanup. A partial record is never dispatched. |
| Broken pipe, receiver closed, blocked writer, capacity failure, bad position or stdin I/O fault | Detach and revoke immediately. Stop new work and cancel the controlled stream through the owner. Close the output pump on failure, including if stdin remains open. Preserve settled outcomes and uncertain-effect records. | One diagnostic, exit 1. Never claim a complete delivered pulse from a missing end. |
| Encoder failure before acceptance | Reject before assigning a position. Owner follows `internal_order` and one failed end if still encodable. If failure persists, close once. | Keep a healthy connection for a handled task failure. Exit 1 on connection failure. |
| Bootstrap, join, cleanup or persistence fault | Fail before admission when possible. After admission use owner error handling. For a failed checkpoint retain the outcome and disallow resume. | Process-level faults exit 1. Keep the first fault even if EOF races. |

**Persistence invariant.** EOF initiates cancellation only. The adapter never writes a document, invents an error tool result, saves partial JSON, rewinds a committed end or replaces prior history. Require byte-identical saved state for idle EOF, incomplete input and rejected admission. During an active pulse the legitimate worker may commit one cancellation under [sections 7.5 and 11](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L514-L521). Compare with an explicit-cancel control after normalizing clocks and generated IDs. Preserve the entire committed prefix and exact evidence for effects already performed. This distinguishes the issue's intact-document requirement from suppressing required cancellation bookkeeping. A lost display alone must not change the outcome of a settled task.

**Diagnostics.** Record one bounded structured line per failed subscription with category, version, safe task ID, failing or attempted frame ID when known, last flushed pulse/seq, item and byte high-water marks and dropped counts by kind. No arguments, request body, account, grant, token, provider content or arbitrary error string. Keep first-failure reporting independent of a stalled stdout. Treat zero broadcast subscribers as normal. On lag reload a revisioned rollup under P10. Preserve HTTP reconnect refusal and never rerun a tool for delivery. See [G1-G6](https://github.com/aistar-au/vexcoder/issues/457) and [H1-H5](https://github.com/aistar-au/vexcoder/issues/458).

### A6. Required regressions

Use the exact test leaves below. Record how many times each test ran. Synchronize with barriers, permits and fake clocks. Use wall-clock deadlines only as hang detectors.

| Module and test leaf | Stimulus and oracle |
| --- | --- |
| `framing_tests::stdio_507_frame_boundaries` | Split a small valid request at every byte including inside multibyte UTF-8, escape, CRLF and between two records. Coalesce three lines. Pad with spaces to limit - 1, limit and limit + 1. Stream 8 MiB without LF in chunks followed by LF and a valid line. Expect one overrun, bounded storage and exactly one subsequent admission. |
| `framing_tests::stdio_507_strict_calls` | Cover every error row, missing/null/empty task, ID limits, no-ID notification, duplicate decoded keys at root and nested, invalid version, unknown field, array, invalid UTF-8, null and extra deny scope, protected approval and provider payload. Check exact output and zero registration, cancellation, slot consumption or tool calls for rejected records. |
| `approval_tests::stdio_507_match_once` | Open two slots with equal capability. Reply in reverse order, swap task, use frame ID, alter scope, race two correct answers and replay. Wrong input preserves the rightful slot. One receiver wins once. Verify both boolean decisions and links to earlier frames, exact effect count one or zero. |
| `approval_tests::stdio_507_revoke` | Drop each boolean receiver before reply, cancel before startup and while waiting, revoke between send and redemption, mutate binding, expire at 600 s versus accepted at 599 s. Require zero unauthorized dispatch and no approved frame on failed send. Check open versus ended error behavior. |
| `delivery_tests::stdio_507_bounds` | Hold a dequeued record in a capacity-one writer. Next offer fails once. Separately fill 128 items and attempt item 129. Fill exactly 262144 bytes across legal records, fail one byte over even below 128 items. Repeat with a maximal legal event and wrapper. Verify permit return, high-water marks, one diagnostic and no subsequent frame. |
| `delivery_tests::stdio_507_equivalent_events` | Fan one accepted capture to HTTP and pipe. Strip framing only. Compare params bytes with writer JSON and SSE data. Include all 19 variants, both argument shapes, two pulses, bad timestamp, gap, duplicate, a link to a later frame, overflow, injected encode failure and rejected `history_removed`. No synthetic task frames. |
| `eof_tests::stdio_507_close` | EOF before input, mid-record, before start, awaiting approval, during command, after result and after end. Inject sender closure before and after delta, result, approval, command completion, pulse completion and stream error. Verify shutdown counts, empty registry, no spinner or late effect, expected diagnostics and stored prefix. |
| `eof_tests::stdio_507_writer_loss` | Fail before first byte, after a partial write and during flush. Hold a write indefinitely. Verify zero duplicate prefix or retry, one failure category, cancellation observed and joined worker. Compare closed and connected settled-result documents. |

## Step B. Command and process tests

### CLI edits

1. Add unit variant `Stdio` alongside `Serve` in [`src/bin/vex/cli.rs`](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/bin/vex/cli.rs#L54-L101). Accept `vex stdio` without arguments. Permit the existing global diagnostic flags `-d` and `--telemetry-json` before the subcommand. Reject explicit presentation, print, resume, policy bypass, force, model override, context and output-format flags for this mode with parse status 2 and stderr only. Detect an explicitly supplied `-m text` via Clap `ArgMatches::value_source` before converting matches with `FromArgMatches`. Help and completions run before transport entry. Preserve other subcommands.
2. In [`src/bin/vex.rs`](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/bin/vex.rs#L342-L379) parse with Clap before selecting panic and telemetry hooks. Dispatch the stdio arm after safe observability setup but before print/stdin, applying overrides, resume or TUI paths. Load with `Config::load()?`, call `config.validate()?`, reject an effective force or bypass policy for this mode, then call `vexcoder::app::run_stdio(config).await` exactly once and return the mapped exit code. Keep one exhaustive `Commands::Stdio` arm. Do not apply the default tool policy over a more restrictive loaded configuration. Do not call `read_stdin_if_piped`, initialize a listener, use a password prompt, render console control sequences or probe geometry. No new direct server import.
3. Keep [observability](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/observability.rs#L230-L250) on stderr or its file. [API logging](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/logging.rs#L37-L47) and [startup warnings](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/startup.rs#L8-L26) already avoid stdout. Avoid raw URL warnings for this mode. Use a fixed safe category for setup failures and a stderr-only panic hook without payloads. Ensure output from tools, hooks and MCP processes is captured or isolated. Before opening either log reject nonempty `VEX_INTERNAL_TELEMETRY_PATH` and `VEX_API_LOG_PATH` in this mode with a fixed stderr configuration error. This avoids aliasing a protocol descriptor. When telemetry is requested select its stderr writer explicitly. Leave file selection unchanged elsewhere. Test the override rejection and stderr routing. Limit edits in these three modules to these purity checks. Preserve normal CLI behavior.
4. Extend `src/bin/vex/tests.rs` with `stdio_507_cli` for the flag matrix and unaffected `serve`, `exec`, completions and print handling. Document the complete profile, examples, backpressure, timeouts, exit codes, cancellation and replay limits in [`docs/src/commands.md`](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/docs/src/commands.md). Regenerate the inventory.

### Process fixture and exact verdict

Add `tests/stdio_transport.rs` with test modules `tests/stdio_transport/peer.rs` and `tests/stdio_transport/capture.rs` using explicit `#[path]`. Launch `env!("CARGO_BIN_EXE_vex")` via `Command`, never through a shell. Use a fresh temp workspace, home, config and state per case, a minimal native environment, no inherited secrets, proxies, hooks or external MCP services. Pipe all three handles. Drain stderr independently, retain raw stdout, drive stdin interactively and flush each input. Use a 30 s watchdog per case. On timeout stop the test process and collect its exit status. Close every mock listener.

**Decision matrix.** Run each combination of Messages or Chat, streaming or fallback, and approval or denial in a fresh process. Use the original two-round script below on the transport reference. On a base commit that includes #511, select the following script before starting the mock. For approval use the original paired reply. Before submission create `expected.txt` containing the two bytes `ok` without a newline. Configure the approved `.vex/validate.toml` command with label `compare`, program `git`, arguments `["diff","--no-index","--exit-code","--","expected.txt","out.txt"]` and `timeout_secs = 5`. Use the fixture workspace as the working directory. Confirm the command exits 0 for identical bytes and 1 for a changed byte before the run. A refusal closes the call and ends the pulse immediately, with one logical request. For each logical request count one POST on streaming and a streaming attempt followed by a JSON POST on fallback. Treat any additional POST as a mismatch and save its ordinal. Repeat the approved case in a fresh directory with no validation file or inferred project commands. Require the distinct unverified finish.

**Deterministic model.** Reuse the [loopback exchange pattern](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/tests/schema/plan_03_call_schemas/fixture.rs#L27-L83) through public configuration. Bind `127.0.0.1:0`, set `VEX_WORKDIR` to the fixture, `VEX_MODEL_URL=http://127.0.0.1:<port>/model`, `VEX_MODEL_PROTOCOL=messages-v1` or `chat-compat`, `VEX_MODEL_NAME=small`, `VEX_TOOL_CONFIRM=1` and an empty model token. On the integrated revision set `VEX_TOOLS=full`, `VEX_CONTEXT_TOKENS=8192`, `VEX_MAX_TOKENS=1024` and `VEX_KEYRING_DISABLED=1`. Serve `GET /model/props` under the [configured base path](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/client/mod.rs#L215-L229) with `{"total_slots":1,"default_generation_settings":{"n_ctx":8192}}`. For D change the window to 4096. Report the actual counted whole input in usage and zero cache reuse. The small P03 sample usage values would trip the later truncation check. Serve the corresponding `/model/v1/messages` or `/model/v1/chat/completions` route. If discovery probes by GET, return 200 only on the configured protocol route and 404 on the other. GETs must never consume scripted POSTs. Reject unexpected model requests. Use [the P03 response shapes](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/tests/schema/plan_03_call_schemas.rs#L12-L95) and [write schema](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/client/tools.rs#L65-L75).

- `stdio_507_process_decisions` uses this reference script before the #511 change. First response calls `write_file` with `{"path":"out.txt","content":"ok"}` and ID `call_507`. Emit the matching finish reason. For fallback reply `{}` with JSON media type to each streaming attempt, then provide the non-stream answer. The next logical request must contain exactly one paired result for that call. Answer `finished` without tools. Use the example submit. Before answering verify that no file exists. Echo the live binding. Require one matching resolution, completed or denied tool outcome as applicable, one final frame and file bytes exactly `ok` only when approved. Replay the decision and expect -32004. Assert exactly two logical requests, no repeated effect. Close stdin after the end event and expect exit 0.
- `stdio_507_process_control` sends a second submit while awaiting approval, then interrupt, then a late answer. Require -32002, success, -32004, one cancelled end and no write. Submit the same task again after retirement, verify next pulse and seq 1 with no previous prompt on the wire. Repeat with EOF replacing interrupt and compare recovery to the controlled cancellation. Also close immediately after an invalid final fragment.
- `stdio_507_process_loss` closes the stdout reader with stdin still open before a forced next event. Separately leave the reader open and stopped while streaming enough legal deltas to saturate the pipe. In both cases, require exit 1 before a second input and verify that every process has stopped. Verify cleanup with an independent task reload. Keep a healthy output control with the reader draining every record. For intentional EOF with healthy draining output require exit 0.
- `stdio_507_process_purity` repeats a normal run with telemetry, a deterministic stderr warning and a synthetic secret marker in diagnostic input. Test invalid configuration separately. Require no prompt or secret in diagnostics. Split stdout on raw LF, require final LF for nonempty healthy output, and validate every record with strict duplicate detection. Reject leading banners, BOM, blank lines, ANSI, suffix noise, extra fields, mismatched IDs, unterminated records and mixed result/error. Validate each params subtree with the v1 reader at BASE. Inject one noise byte and require test failure. A deliberately broken OS pipe can end in a partial final record. Never accept that fragment as a successful run.

## Step C. Keep response identity inbound

**Decision at this pin.** Ship no provider cursor, feature switch, extra discovery probe or request field. Keep [F12](https://github.com/aistar-au/vexcoder/issues/456) metadata intact. The [Messages adapter](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/json_handoff/protocol_ingress/messages.rs#L61-L68) takes the message ID and the [Chat adapter](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/json_handoff/protocol_ingress.rs#L234-L253) takes the chunk ID. Even a synthetic [fallback ID](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/stream_ingress/non_stream.rs#L176-L191) can reach this path. None establishes continuation support. Keep task positions, frame IDs, read continuations, approval IDs and provider IDs distinct.

[Discovery](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/client/protocol_discovery.rs#L105-L171) probes only Messages and Chat. Both [the backend enum](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/backend.rs#L17-L21) and [the actual request builder](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/client/mod.rs#L604-L693) have exactly those two arms. The admissible set for `previous_response_id` is empty, including existing remote endpoints. Preserve `StreamChunkMetadata`, the published v1 schemas, shared parser, request budgets, retries and protocol choice. Omit the key entirely, including on JSON fallback. Never send a null placeholder.

### C0. Prove absence on the wire

Run this test-only change independently of enabling C. Use the existing [two-round loopback test](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/tests/schema/plan_03_call_schemas.rs#L98-L165). Its [capture helper](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/tests/schema/plan_03_call_schemas/fixture.rs#L45-L60) currently excludes streaming attempts that trigger fallback.

1. In `src/server/tests/schema/plan_03_call_schemas/fixture.rs`, add `pub attempts: Vec<(bool, bool)>` to `Capture`. Record every POST before the retry filter in a separate local `Arc<Mutex<Vec<_>>>` cloned into the handler. Push `(body["stream"].as_bool().unwrap(), body.get("previous_response_id").is_some())`. Return the drained attempt list alongside the existing requests. Preserve the existing request list and read counters.
2. In `src/server/tests/schema/plan_03_call_schemas.rs`, add a focused `#[tokio::test]` named `issue_507_provider_id_is_inbound_only`. Loop over both protocols and both fallback values. Use `reply(api, fallback, "", Some(ARGS), false)`. Messages already supplies ID `m`. For this test only, insert top-level `"id":"reply","model":"small"` on each Chat JSON object with `choices`, preserving the SSE framing and final `[DONE]`. Pass the resulting string to `capture`. Assert one read, two logical requests and the same paired tool IDs and completed result as the existing native case.
3. Assert the complete ordered attempt list in the test task. SSE expects `[(true,false),(true,false)]`. Local JSON fallback expects `[(true,false),(false,false),(true,false),(false,false)]`. Verify the negative control by changing the recorded second flag to true on one POST in a disposable test run. Require failure and restore the real predicate. Retain the [inbound identity assertions](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/tests/ingress_fidelity.rs#L89-L97) and [choice checks](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/tests/ingress_fidelity.rs#L198-L210). Record four matrix cells and nonzero selected tests.

```sh
cargo test --locked -p vexcoder --lib issue_507_provider_id_is_inbound_only
cargo test --locked -p vexcoder --lib plan_03_call_schemas
cargo test --locked -p vexcoder --test ingress_fidelity
```

### C1. Reopening conditions and required safety tests

[REF-03](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L21-L29) and [REF-04](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L24) exclude Internet inference design and implementation. [Contract D](https://github.com/aistar-au/vexcoder/issues/454) alone cannot open C. Require a new scope decision, a versioned stateful Responses contract and positive remote capability proof, integrated D4/D5 evidence and budget checks, [sidecar recovery](https://github.com/aistar-au/vexcoder/issues/460), and the [single encoder and task writer](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L151-L162). Re-pin the write set at that point. The following are acceptance conditions for that review.

The only eligible state is a private per-conversation `active_provider_cursor: Option<ProviderCursor>` with response ID, endpoint fingerprint and checked turn sequence, bound to the task and exact accepted history revision. Start empty. Keep it out of the shared client, prefix cache, task snapshot, working set, wire schemas and diagnostics. Admit a new ID only on successful completion of the matching in-flight round. Reject stale completions after cancellation, failure, a revision change or a new attempt. Never infer continuity from message count. A cold request must reconstruct the authorized bounded view from local state.

| Mutation and source location | Required test outcome |
| --- | --- |
| [Explicit compact](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/app/commands/session.rs#L296-L329) | Inject sidecar write failure and verify unchanged history and cursor. On success, clear the cursor in the same state transition as clearing and restoring history. |
| [Prune and overflow](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/state/conversation/history.rs#L60-L194), [summary and old results](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/state/conversation/history.rs#L258-L367), future post-tool admission and old reads | Clear for every replacement, truncation, excerpt, evidence substitution or drain, even with unchanged length. Exercise the overflow early return after condensation. Count the next real request with the new tool result and active user submission. |
| [Undo](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/app/commands/session.rs#L331-L381) | The checkpoint restores files. Clear when accepting the checkpoint before the first filesystem effect, including partial restore failure. Disabled or empty undo changes nothing. |
| [New task or fork](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/app/commands/session.rs#L383-L417) | At BASE a fork resets the window. Preserve the original session’s position and leave the new session’s active cursor empty. A future exact-prefix fork may copy a read-only snapshot only after proving identical authorized history. Mutating either branch must never advance the other. |
| [Resume](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/app/pulse.rs#L23-L69) | Clear for every restored session. Initialize only from a verified current record. Missing, stale and corrupt cases retain the canonical document, mark the distinct recovery outcome and never reuse an earlier ID. The current loader alone cannot prove freshness. |
| [Model setter](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/context.rs#L235-L242), [prompt change](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/context.rs#L411-L438), endpoint, credentials, policy or tool set | Invalidate with the successful change before another dispatch. A refused busy switch must preserve the old state. Model selection enters through the session command, outside the display update handler. |

**Race test.** Hold a completion at a barrier, request each reset, release the completion, then capture the next serialized body. No stale ID may be installed or transmitted. The current [deferred clear and restore](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/context.rs#L320-L354) can return before the mutation runs. Require acknowledged writer ordering or a busy rejection before any change. Invalidate and mutate under one short exclusive borrow, with no I/O or await inside it. Verify that a valid unchanged prefix on an explicitly admitted endpoint sends the last accepted ID exactly once with only new input and that an invalidated prefix sends the full bounded projection exactly once. No duplicate tool effect, history, or replay grant is permitted.

## Step D. Prove the memory ceiling with one and ten live tasks

**Hold for A and [#454](https://github.com/aistar-au/vexcoder/issues/454).** Require integrated post-tool admission, old-read clearing, the authorized result store and restart support. The `EvidenceRef` requirement in #507 denotes a retrievable task-owned reference. Follow [REF-04 section 4.5](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L193-L218) for its concrete `ResultRef` and `result:N` design. Never add a parallel public v1 field. Use the [landing order](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L703-L715). A stalled-writer regression belongs in A immediately. A green queue test cannot close D.

### Source reconciliation and files

The three paths below are absent at both the issue baseline and this lock. The [separate candidate](https://github.com/aistar-au/vexcoder/commit/72d14017f24ad017678f7adc50ec9a72eca05685) has [admission](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/admission.rs#L137-L207) and [read clearing](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/old_reads.rs#L10-L69), but lacks the harness. The [historical harness](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/tests/peak_memory.rs#L1-L51) replaces the allocator using unsafe code and measures file operations. Do not port it.

```sh
for rev in 30a50e97 7a32cae7 HEAD
do
  git ls-tree -r --name-only "$rev" -- tests/peak_memory.rs \
    src/state/conversation/admission.rs src/state/conversation/old_reads.rs
done
git ls-files -- tests/peak_memory.rs
```

On the base commit for D, extend the tracked target if present. Otherwise create it. Put the single non-ignored test `one_and_ten` in `tests/peak_memory.rs`, the loopback fixture in `tests/peak_memory/fixture.rs` and OS readings in `tests/peak_memory/resident.rs`. Use `#[path = "peak_memory/fixture.rs"] mod fixture;` and `#[path = "peak_memory/resident.rs"] mod resident;`. Regenerate the map. Keep each file below 300 lines. D changes only tests and the map. Missing production behavior goes to its owning prerequisite with a failing regression.

### Private capacity gate in the prerequisite

Require the [P08 budget tests](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L459-L470) to exercise real owners under `#[cfg(test)]`. An integration test cannot see private buffers. [messages_for_api](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/state/conversation/state.rs#L264-L266) clones them, hiding excess capacity. Keep these checks in the library. No public inspection method, wire field or allocator replacement.

1. In `plan_08_budget`, move a 40-line authorized search result into production evidence preparation before [wire bounding](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/tool_evidence.rs#L114-L146). For the short control allocate a fresh string with 2 MiB capacity and append the small fixture below. Then exercise a distinct 2 MiB body, with 40 numbered physical lines padded to the exact total. Use both shapes for each task. Use the short control for line 39, since large lines split into addressable segments. Exercise RAM eviction with five full 1 MiB retained entries in succession. Verify the oldest unprotected result still resolves from disk.
2. After each admission, cut and pulse close inspect the owning allocations under the task lock. Sum string and byte-buffer capacities once per backing allocation, charging shared slices to their full backing. Include result pages, previews, document output, outstanding deliveries, ledger and auxiliary `known` and `incomplete` state. Never hold this lock across an await. Fail on any retained raw 2 MiB backing, even for an empty string. Replace an oversized owner with a freshly bounded copy, release old references and drop temporary serialization buffers. [String::truncate](https://doc.rust-lang.org/std/string/struct.String.html#method.truncate) preserves capacity.
3. Enforce [the individual limits](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L193-L240). Result text gets 1 MiB each including omission markers, 4 MiB resident per task and 16 MiB per task on disk. The task document gets 8 MiB with 4 KiB per closed output. Read anchors get 64 entries and 1 MiB per pulse, 64 KiB each. Test each boundary and one unit over. Preserve the 64 and 128 [event capacities](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/local_api.rs#L24-L25) and A's byte permits. The [#500](https://github.com/aistar-au/vexcoder/issues/500) two read workers and 64 MiB aggregate retained-read budget apply process-wide. These separate upper bounds do not guarantee an RSS ceiling.

### Integration workload

1. In a fresh process per pair, run the Cartesian product of `N = 1, 10` and Chat / Messages using a current-thread async runtime. Use the [existing loopback pattern](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/tests/live_server_test/argument_limit.rs#L66-L150). Bind only `127.0.0.1:0`, advertise one model slot, use local Plan policy and set `VEX_TOOLS=targeted`, `VEX_CONTEXT_TOKENS=4096`, `VEX_MAX_TOKENS=512`, `VEX_MAX_TOOL_ROUNDS=40`, `VEX_TOOL_CONFIRM=0` only in the measured process. Report usage equal to the locally counted whole prompt. With ratio 1, reserve 256 margin, 3328 prompt and 416 per result per [section 4.1](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L93-L119). No credentials, real model, edits, hooks or external network. Decode each actual POST immediately. Keep only counters, IDs, lengths and hashes. Use a unique task and pulse marker in each short question to select the response script. Send a final text answer after the scripted calls.
2. Use one immutable `Arc<Config>` rooted in a temporary workspace and one pooled HTTP transport per process. Create N distinct task IDs with separate histories, grants, stores and checkpoints through [P06 build_task_context](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L637-L644). Require a constructor-count assertion in P06. [load_cached](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/config/cache.rs#L7-L15) clones Config. [ApiClient::new](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/client/mod.rs#L280-L329) builds a pool, and cloning the entire client shares mutable model and supplementary prompt locks. Share only the [underlying HTTP client](https://docs.rs/reqwest/0.13.2/reqwest/struct.Client.html) within one endpoint and security configuration. Check that each task sees only its own sentinel.
3. Hold all N tasks at a barrier before submission, after each pulse and after the final retrieval. Run three workload pulses per task followed by retrieval and restart probes. Use the continuing conversation surface of the shared task context for the workload. Repeated API submissions would begin with empty model context. Reload the checkpoint into a fresh context for the restart probe. Synchronize outside model permits. In each pulse script eight alternating calls, starting with `search_files`, then `read_file`, for four distinct files under the task's own fixture directory. Use a new file per pair and pulse. For zero-based task t, pulse p and pair k, and one-based line i use ASCII key `t{t}p{p}k{k}`. Write `KEY II DIGEST0DIGEST1\n`, with II padded to two digits. DIGESTb is lowercase SHA-256 of ASCII `KEY:II:b` with decimal b. The complete digest pair on line 39 is the fact. Each contains 40 LF-terminated lines with a common query key unique to the file, two-digit line ordinal and 128 lowercase hex digits from two deterministic SHA-256 digests of task, pulse, pair, line and block index. Set search query to that key, directory to the task directory, `max_results=40` and read with `offset=1,limit=40`. Require the retained search text to have one addressable row per hit. Locate the fact by its retained row number if a real header shifts it, while the header-free library fixture must use row 39. Search yields a numbered result, while file reads keep path and offset. Verify 40 matches, a bounded prefix with explicit omissions and a resolvable number. A file-only fixture misses the result store.
4. Require at least one actual post-tool cut per task. Check consecutive serialized requests by call ID. Preserve the current question, newest complete exchange and call/result pairing. Verify older read bytes left the prompt, cleared ranges lost edit authority, and no dangling reference remains. In the companion library test inspect the private admission receipt for before/after counts and the [cut formula](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L121-L141). Zero cuts fails. On the next pulse issue `read_file` on the first saved search number (`result:1` for a fresh task) with `offset=39, limit=1` for a header-free result or the verified row above. Require the exact fact in the outbound tool reply without another search. Repeat after checkpoint reload. Exercise denial, expiry and failed durable write in the companion library tests. Prohibit destructive compaction on required evidence loss.

### Measurement and verdict

Use `current_exe()` with `--exact one_and_ten --nocapture --test-threads=1` and a mode for each process carried in `Command::env`. The controller runs cases serially and requires a case-matched completion receipt plus a successful exit. Each process runs one case. After 180 seconds, stop the process and collect its status. A missing counter, failed parse, zero tests, skipped fixture or timeout fails the gate.

On Linux, use a small Python 3 launcher embedded in `resident.rs` with `os.posix_spawn` and [os.wait4](https://docs.python.org/3/library/os.html#os.wait4) on the measured process. Convert [ru_maxrss](https://man7.org/linux/man-pages/man2/getrusage.2.html) from KiB to bytes using checked multiplication by 1024. Sample `Rss` in `/proc/self/smaps_rollup` at barriers. On macOS use `/usr/bin/time -l` for the measured process’s maximum resident set size in bytes and `ps -o rss= -p PID` for checkpoints in KiB. On Windows query [PeakWorkingSet64](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.process.peakworkingset64) and WorkingSet64 in bytes for the measured PID via PowerShell at each barrier and again after cleanup. Report that platform's peak through the last query. Keep OS results separate.

Record absolute peak, warm pre-task RSS (runtime, pool and listener ready), RSS with all tasks alive after cuts and after teardown. Report signed deltas from warm and between matched ten- and one-task runs. **Require absolute peak strictly below 104857600 bytes in every case**, including the fixture server and shared overhead. This resolves the issue's delta versus total ambiguity conservatively. Keep deterministic capacity checks separate from OS measurements. Never subtract the warm baseline to pass a failing peak. Validate the comparator with 104857599 passing and 104857600 failing. Record OS, architecture, allocator, profile, binary and fixture digests, tested commit, counts, readback and measurements. Preserve failures. This workload cannot substitute for the [16 GB host study](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L283-L298).

```sh
cargo nextest run --locked --lib -E 'test(plan_08_budget)' --no-tests fail
cargo test --locked --test peak_memory -- --nocapture --test-threads=1
make gate-fast
```

## Release size research

**Issue #508. Release footprint and duplicate dependencies**

**Decision.** Keep #507 dependency-neutral. Require a release-only build receipt and a path-to-behavior inventory for its candidate. No new normal dependency, default feature, test input or second transport framework. Leave profile, dependency and search changes out of both #507 and the #503 port. Run the following size experiments in their own reviews against recorded base commits. They make no change to the order or approval criteria in [REF-03](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L9-L28).

### What the evidence supports

These are published measurements of the bare ARM64 binary. No candidate was built for this document. The [original audit](https://github.com/aistar-au/vexcoder/issues/508), [reduced port](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8088512630) and [later head](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102318293) describe different inputs.

| Revision | File bytes | Code bytes | gzip -6 bytes | File delta vs post-P03 |
| --- | ---: | ---: | ---: | ---: |
| Post-P03 main `7a32cae7` | 42,511,424 | 20,124,692 | 15,682,077 | 0 |
| Rejected experiment, no commit | 43,291,040 | 20,787,288 | 15,992,662 | +779,616 |
| Port `dc30cec1` | 42,866,656 | 20,359,796 | 15,832,708 | +355,232 |
| Port `72d14017` | 42,873,504 | 20,344,724 | 15,852,068 | +362,080 |
| Port `0d25d847` | 42,873,744 | 20,344,724 | Unreported | +362,320 |

The [measurement on 0d25d847](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102488816) kept the same 233 library source paths and code size as its preceding revision. Build paths differ. Its extra 240 file bytes do not establish test inclusion. The last row is 40.89 MiB, up 362,320 bytes (+0.85%) from 40.54 MiB. The rejected experiment was 41.29 MiB (+1.83%). Relative to BASE the last row spans 96 changed paths, 47 of them in the 233 library source paths. Do not substitute the historical 47-path review or the rejected 125-path experiment. For every production path outside that review, record its #500 or #502 requirement and regression before admitting a port. Apply the same discipline to each new #507 path using its own requirement. Report changed paths, total lines, compiler inputs and linked bytes separately. Keep RSS, model grading and merge permission separate.

The [Windows analysis](https://github.com/aistar-au/vexcoder/issues/508#issuecomment-8089058259) reported 38.43 MiB with 23.6 MiB of code under a build with debug information. It found both TLS backends and estimated 201.4 KiB of code in `aws-lc-sys` and 120.4 KiB in `ring`. Symbol estimates include attribution error. Those numbers neither predict savings nor provide an ARM baseline.

### S0. Prove test exclusion before changing code

1. Resolve the [proposal](https://github.com/aistar-au/vexcoder/issues/508#issuecomment-8089174421) against its [review correction](https://github.com/aistar-au/vexcoder/issues/508#issuecomment-8089193196). The blob comparison covered BASE, `1b5df1e1` and `72d14017`. All three have [manifest](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/Cargo.toml#L282-L410) blob `7a790307` and [lock](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/Cargo.lock#L5626-L5732) blob `2fda0832`. Each has 93 direct normal edges at the root and seven development edges. Neither `vt100` nor a search dependency delta exists in this comparison. Keep the active search and worker paths.
2. [Cargo builds integration suites separately](https://github.com/rust-lang/cargo/blob/083ac5135f967fd9dc906ab057a2315861c7a80d/src/doc/src/reference/cargo-targets.md#L88-L128). A normal binary build excludes test harnesses and test-only edges. A normal transitive path can still include the same package. For example, `tower` enters via the HTTP stack. A source scan at BASE found 113 declarations of `tests`, `*_tests` or `test_support` under `src/` after excluding `tests/`, `tests.rs`, `*_tests.rs` and `test_support.rs`, plus one nested in `src/test_support.rs` and one in the API types crate. All had `cfg(test)` or `cfg(all(test, unix))` within the two preceding lines. [Test support](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/lib.rs#L47-L48) and [the mock client](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api.rs#L3-L4) are gated.
3. The review found no standalone suites or fixtures among the ARM library path lists (217 and 233 files) and no `for_tests` or `test_support` matches among 82,713 and 83,460 symbol rows. Preserve `src/prompts/generate_tests_template.txt`, a runtime prompt. Absence of symbols leaves inlining unresolved. [Config::load_for_tests](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/config.rs#L420-L422) is an ungated public function wrapping `src/config/load/mod.rs:41`. [Four integration calls](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/tests/integration_test.rs#L117-L182) require the library's normal API. Keep it. Do not add a feature, self-dependency or API break for an unmeasured gain. New private doubles belong behind `#[cfg(test)]`. Put shared integration helpers under `tests/common/mod.rs` and use the public API.
4. Keep `tempfile` for `src/skills.rs:98` and `src/tools/semantic.rs:207`. Keep `jsonschema` for [wire checks](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/wire.rs#L8-L18), `src/mcp/evidence.rs:16` and `src/state/conversation/tools/arguments.rs:47,125`. Removing them would change production semantics. A clean S0 audit can save zero bytes.

### S1. Preserve TLS capabilities

**Keep the current providers by default.** Run S0 and the matched S3 baseline first. Test ThinLTO independently, then compatible version alignment under S2 if both copies survive linking. A size win is optional. The rest of S1 is a separate research alternative only. Do not apply these feature edits as part of #507 or #503.

The [client provider choice](https://github.com/seanmonstar/reqwest/blob/ad83b63824385a4e5758d263db707549bbe59ba7/src/async_impl/client.rs#L714-L716) can depend on startup order. The current [fallback provider](https://github.com/rustls/rustls/blob/76ecf30768bd596064caa9277664ac7f2682d2a0/rustls/src/crypto/aws_lc_rs/mod.rs#L250-L262) includes `X25519MLKEM768` in its group list. The [alternate list](https://github.com/rustls/rustls/blob/76ecf30768bd596064caa9277664ac7f2682d2a0/rustls/src/crypto/ring/mod.rs#L177-L181) lacks this option. No negotiation has been measured here. Capture offered and negotiated groups in both startup orders. A change in security capabilities requires separate review even when ordinary HTTPS works. Keep the default on any loss of required behavior. Two backends in a symbol analysis do not imply that both process a connection.

[Feature unification](https://github.com/rust-lang/cargo/blob/083ac5135f967fd9dc906ab057a2315861c7a80d/src/doc/src/reference/features.md#L255-L280) means two manifest changes alone leave an enabling edge. The locked [rmcp feature](https://github.com/modelcontextprotocol/rust-sdk/blob/c0bce99bd8ac5b0f2b7cebe5fb35d4b66bde357a/crates/rmcp/Cargo.toml#L150-L179) turns [reqwest/rustls](https://github.com/seanmonstar/reqwest/blob/ad83b63824385a4e5758d263db707549bbe59ba7/Cargo.toml#L39-L46) back on. [tokio-rustls defaults](https://github.com/rustls/tokio-rustls/blob/0c14e1496ef50adade4ac7c7d1f0270dfb3cdda5/Cargo.toml#L19-L28) also select the second provider.

- [ ] In [workspace dependencies](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/Cargo.toml#L45-L80), replace only `reqwest` feature `rustls` with `rustls-no-provider`, replace only `rmcp` feature `reqwest` with `reqwest-tls-no-provider`, and set `tokio-rustls = { version = "0.26", default-features = false, features = ["ring", "logging", "tls12"] }`. Preserve both MCP transports, direct `rustls` features `ring,std`, resolver `https-ring`, HTTP/2, proxy and certificate policy. Run `cargo +1.93.1 metadata --offline --format-version 1` once to refresh the lock with cached packages. Reject unrelated resolution drift. Use `--locked` thereafter.
- [ ] In `src/net/http_client.rs` add `pub fn ensure_tls_provider()` with a process-wide `static INIT: std::sync::Once`. In `call_once`, if `rustls::crypto::CryptoProvider::get_default().is_none()`, call `rustls::crypto::ring::default_provider().install_default()`. Handle both results explicitly. An error means another provider was installed first. Respect that choice in embedded contexts. [Provider API](https://github.com/rustls/rustls/blob/76ecf30768bd596064caa9277664ac7f2682d2a0/rustls/src/crypto/mod.rs#L219-L236). The [client fallback panics](https://github.com/seanmonstar/reqwest/blob/ad83b63824385a4e5758d263db707549bbe59ba7/src/async_impl/client.rs#L2458-L2465) without initialization, even when constructing a client for plain HTTP.
- [ ] Call the initializer in `src/bin/vex.rs` before command dispatch, in `default_client_builder`, before each independent construction in `src/net/proxy.rs:44`, `src/net/dns.rs:23`, `src/doctor.rs:182`, `src/tools/embed.rs:79`, `src/state/conversation/tools/mod.rs:315`, `src/mcp.rs:375`, and in place of the existing ignored installation at [src/server/util.rs:126](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/util.rs#L126-L135). For direct test constructors in `src/api/client/{mod.rs,tests.rs,tests/protocol.rs}`, `src/api/stream_ingress/tests/local_retry.rs` and `tests/live_server_test.rs`, use initialized bare client/builder helpers within the existing test growth limits, preserving all options. Verify with `git grep -nE 'Client::(new|builder)|install_default|from_config' -- src tests`. Do not rely on test ordering.
- [ ] Run fresh-process CLI, library-first, concurrent and preinstalled-provider tests. Prove local HTTPS success with a trusted test certificate, default rejection of an untrusted chain and wrong hostname, server key mismatch rejection, HTTP/1.1 and h2 negotiation, proxy, DNS-over-HTTPS, model streaming and both MCP transports. Reject lost required algorithms, diagnostics or trust behavior. Require `ring` present and both `aws-lc-rs` and `aws-lc-sys` absent from normal trees, release artifacts and maps on both targets. Check the full workspace independently. If a residual edge exists, identify it by inverse feature tree and keep the comparison open. Never force the result by suppressing checks.

### S2. Rank version splits by evidence

Parsing `Cargo.lock` as TOML gave 669 package entries, 592 distinct names and 58 names with multiple versions across all targets and dependency kinds. Reproduce with Python 3.11+.

```python
from collections import Counter
import tomllib
with open("Cargo.lock", "rb") as source:
    packages = tomllib.load(source)["package"]
counts = Counter(p["name"] for p in packages)
print(len(packages), len(counts), sum(n > 1 for n in counts.values()))
```

| Locked split | Upstream callers and decision |
| --- | --- |
| `toml` 0.8.23 / 1.1.2+spec-1.1.0 | Root alone selects 0.8, `human-panic` selects 1.1. First version-alignment comparison if both survive linking. Use [dependency workflow](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/docs/src/dependency-upgrades.md#L20-L44) with `toml@1.1`. Require identical parsing, invalid-input rejection, diagnostics and save/reload for config layers, profiles, agents, skills, custom commands, validation and approval policy. Reject format drift. |
| `base64` 0.22.1 / 0.23.1 | Root and `reqwest` select 0.22, `rmcp` selects 0.23. A root-only bump leaves both. |
| `fancy-regex` 0.11.0 / 0.16.2 / 0.20.2 | `termwiz`, `syntect`, `jsonschema` respectively. Verify per target. A lock entry alone cannot prove inclusion. Preserve matching and validation semantics. |
| `hashbrown` 0.14.5 / 0.15.5 / 0.16.1 / 0.17.2 | Includes `dashmap`, `imara-diff`, `indexmap` and `referencing` respectively. Wait for compatible version ranges in the dependent crates. Apply the same test to the three `rand` families and platform bindings. |

Do not force incompatible ranges or impose a global zero-duplicate gate. [Policy permits parallel versions](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/docs/src/dependency-upgrades.md#L100-L103). Distinguish host tools and target libraries, feature-induced rebuilds and repeated generic instances. For #507, use one concrete codec and one shared writer implementation. Avoid specializing a large async turn for every sink type.

### S3. Reproduce and accept a reduction

On native ARM64 macOS and x64 Windows with MSVC, take matched clean source archives from `git archive <full-sha>` outside all checkouts. Build each at the same absolute path on the same UTC date with a fresh target directory. Save evidence externally before rotating the directory. [build.rs](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/build.rs#L3-L23) must see the same fallback revision marker and date. Pin Rust 1.93.1, SDK, linker, jobs, gzip, environment and Cargo configuration. Cache dependencies with `cargo +1.93.1 fetch --locked` before going offline. Use Bash on macOS or Git Bash in a developer shell on Windows. Set `T` to the native target below.

```bash
set -euo pipefail
case "$T" in
  aarch64-apple-darwin) exe=vex; link=-Wl,-map,vex.map ;;
  x86_64-pc-windows-msvc) exe=vex.exe; link=/MAP:vex.map ;;
  *) exit 2 ;;
esac
export CARGO_TARGET_DIR=target
rustc +1.93.1 -Vv > compiler.txt
cargo +1.93.1 -Vv >> compiler.txt
tree=(cargo +1.93.1 tree --locked --offline -p vexcoder --target "$T")
"${tree[@]}" -e normal,no-proc-macro --prefix none -f '{p} {f}' > normal.txt
"${tree[@]}" -e normal,no-proc-macro -d > duplicates.txt
"${tree[@]}" -e normal,features -i rustls > tls.txt
cargo +1.93.1 tree --locked --offline --workspace --target all > workspace.txt
cargo +1.93.1 rustc --release --locked --offline --target "$T" \
  -p vexcoder --bin vex -j 4 -vv --message-format=json \
  -- -C "link-arg=$link" > artifacts.jsonl 2> build.log
bin="target/$T/release/$exe"
test -s vex.map
"$bin" --help > help.txt
wc -c < "$bin"
gzip -6 -c < "$bin" | wc -c
if [[ "$exe" == vex ]]; then
  shasum -a 256 Cargo.toml Cargo.lock "$bin"
  size -m "$bin" > sections.txt
  nm "$bin" > symbols.txt
else
  sha256sum Cargo.toml Cargo.lock "$bin"
  MSYS2_ARG_CONV_EXCL='*' dumpbin.exe /headers "$bin" > sections.txt
fi
```

- Inspect [compiler artifacts](https://github.com/rust-lang/cargo/blob/083ac5135f967fd9dc906ab057a2315861c7a80d/src/doc/src/reference/external-tools.md#L144-L191). Reject any `profile.test=true`, test, example or bench target. Retain package ID, features, target kind and filenames. Compare `target/$T/release/deps/{vex-*,vexcoder-*,vexcoder_api_types-*}.d` inputs, live map objects and available symbols. Reject linked fixtures, test support or harnesses. Inspect suspicious matches in source. Require an unstripped map even where symbol tables are absent. Check test graphs separately with a different target directory.
- Read Mach-O `__TEXT,__text` or PE `.text` virtual size in bytes. Record PE raw size separately. Compare like targets only. Store both SHA/tree pairs, lock hashes, flags, raw file, code and compressed byte counts, binary hashes, path inventory, failures and smoke results. Keep maps private if they contain local paths. Repeat clean matched builds if variation could explain the delta. Claim a default size win only if both platforms show repeatable smaller raw binaries with unchanged behavior. Report code and gzip regressions separately. A smaller dependency count alone earns no byte credit.
- Run `make deps-deny` before and after, `cargo check --locked --workspace --all-targets`, `cargo test --locked --all-targets`, `cargo nextest run --locked`, all #507 gates and v1 negative tests. Check parity with [packaging](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/scripts/release.sh#L136-L161), which uses a broader build command. Tests stay enabled in CI. No directory-size or build-time measurement substitutes for the actual binary.
- In separate builds, compare [release defaults](https://github.com/rust-lang/cargo/blob/083ac5135f967fd9dc906ab057a2315861c7a80d/src/doc/src/reference/profiles.md#L291-L305) against one environment override per run, `CARGO_PROFILE_RELEASE_LTO=thin` first, then separate `CARGO_PROFILE_RELEASE_OPT_LEVEL=s`, `CARGO_PROFILE_RELEASE_OPT_LEVEL=z`, `CARGO_PROFILE_RELEASE_LTO=fat` or `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` comparisons. Keep panic unwinding, diagnostics, required schemas, tool availability, grammar coverage and token counting. Measure any stripping only after symbol review in a separate packaging experiment. Record build cost and matched runtime regressions. Revert an unsuccessful change as a unit.

### S4. Make the release-input check repeatable

Run this in each S3 build directory after the compiler succeeds. It screens the actual Cargo messages, checks for separate test targets and groups target libraries by package and feature set. It deliberately keeps host tools in a separate report. Use the active linker map to adjudicate each candidate, including compiler-generated specializations.

```python
import collections, json, pathlib, sys
target = sys.argv[1]              # python3 audit.py "$T"
rows = collections.defaultdict(set)
seen_bin = False
for line in pathlib.Path("artifacts.jsonl").read_text().splitlines():
    msg = json.loads(line)
    if msg.get("reason") != "compiler-artifact":
        continue
    t = msg["target"]
    kinds = set(t["kind"])
    if msg["profile"]["test"] or kinds & {"test", "bench", "example"}:
        raise SystemExit(("unexpected release target", msg["package_id"], t["name"]))
    if "bin" in kinds and t["name"] == "vex" and msg.get("executable"):
        seen_bin = True
    if kinds & {"custom-build", "proc-macro"} or not any(
        target in pathlib.Path(f).parts for f in msg["filenames"]
    ):
        print("host", msg["package_id"], sorted(kinds), file=sys.stderr)
        continue
    if kinds & {"lib", "rlib", "dylib", "staticlib", "cdylib"}:
        rows[t["name"]].add((msg["package_id"], tuple(sorted(msg["features"]))))
if not seen_bin or not rows:
    raise SystemExit("missing vex or target libraries")
for name, group in sorted(rows.items()):
    if len(group) > 1:
        print(name, sorted(group))
```

Save that block outside the checkout as `audit.py`. Run `python3 /absolute/path/to/audit.py "$T" > units.txt 2> host.txt`. Use a native Python matching Cargo's path syntax. Never test `target.test` to detect harnesses. It describes test eligibility. Inspect `profile.test`, the artifact kind and the actual compiler invocation. Verify there is no `--test`, explicit `--cfg test` or enabled test-hook feature in a release compiler command. Do not mistake `--check-cfg` declarations for enabled flags. For each suspect package use `cargo tree --locked --offline --target "$T" -p vexcoder -e normal,features -i NAME@VERSION`. Record who enables each feature. A repeated tree line marked `(*)` is a shared subtree.

**Negative controls.** Feed the checker one copied release artifact with `profile.test` set to true, then a separate copy with kind `["test"]`. Require both to fail. Inject a fake second version in the saved artifact log only and require a split to be reported. Restore original receipts for comparison. During review reject an unexplained new normal edge, new duplicate family, fixture or test-only helper in the shipped map. Keep test compilation and release compilation in distinct target directories. Never satisfy the gate by disabling tests, deleting fixtures, changing default tool availability or removing runtime validators.

For the original issue payloads, [download and verify the six artifacts](https://github.com/aistar-au/vexcoder/issues/508#download-and-verify) with the documented CLI before relying on their file-level attribution. The published manifest SHA-256 is `46d82630ab66c5f388918ca8f83f0fa74661d807a837baf538b9cb95f0867f41`. The numeric prefixes matter. The measurements above come from the published receipts. This document does not claim an independent artifact download.

```bash
set -euo pipefail
test ! -e audit-508
gh issue artifact download 508 1 2 3 4 5 6 --repo aistar-au/vexcoder --dir audit-508
cd audit-508
printf '%s  %s\n' 46d82630ab66c5f388918ca8f83f0fa74661d807a837baf538b9cb95f0867f41 6-SHA256SUMS.md | shasum -a 256 -c -
shasum -a 256 -c 6-SHA256SUMS.md
```

## Validation

### Review gates

Apply Phase 0 to the locked control and to each implementation candidate. For the control use `PARENT=30a50e97`. For later checks use the approved base commit. Use an isolated, fully provisioned checkout, Rust 1.93.1 as in [the architecture job](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/.github/workflows/arch-contracts.yml#L34-L59), workspace MSRV 1.91, Nextest, cargo-deny and a Python virtual environment outside the checkout. Record missing tooling as a gap. Never count a skipped check as green. Do not run live inference as part of these deterministic gates.

```bash
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1 VEX_MODEL_TOKEN="" VEX_KEYRING_DISABLED=1
unset UPDATE_RUNTIME_SCHEMA
: "${PARENT:?set the reviewed parent}"
VEX_TEST_MODULE_BASE=$(git rev-parse --verify "$PARENT^{commit}")
export VEX_TEST_MODULE_BASE
cargo fmt --check
make check-arch check-git-drift
python3 scripts/check_test_module_growth.py "$VEX_TEST_MODULE_BASE"
make deps-deny
make check-disk-policy
python3 -m pip install jsonschema==4.26.0 rfc3339-validator==0.1.4 six==1.17.0
python3 scripts/check_runtime_envelope.py
cargo test --locked -p vexcoder --test dependency_direction_tests
cargo test --locked -p vexcoder --lib server::tests::approval
cargo test --locked --all-targets
cargo nextest run --locked --workspace --no-fail-fast
make gate-fast
git diff --exit-code -- Cargo.toml Cargo.lock schemas
```

`make check-arch` includes the routing, forbidden-imports, forbidden-names, module and boundary checks. `check-git-drift` runs the drift script and its tests. See the [Makefile](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/Makefile#L274-L350). For changes to dependencies in the separate size comparisons compare against the explicitly reviewed new lock, run the dependency workflow and retain the full gate. For #507 compare the committed diff against its base commit too.

**Required named tests.** Set `STAGE` to `P03`, `C0`, `A0`, `A`, `B` or `D` in the environment. Run the block from the repository root. P03 checks the baseline. C0 and A0 select independent fixture work. A includes the codec. B includes A. D adds the memory checks to A and can proceed independently of the CLI. Run C0 separately wherever that change is present. Use the same selection checks as [#496](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/tests/fixtures/runtime_spec/verify.py#L118-L139). Run the applicable numbered runtime gates in REF order. Do not mark future cases complete on the strength of a test name.

```python
import json, os, subprocess
names = """runtime_schema_matches_types served_envelope_matches_serialized_signals
plan_03_wire plan_03_call_schemas
stdio_507_frame_boundaries stdio_507_strict_calls stdio_507_match_once
stdio_507_revoke stdio_507_bounds stdio_507_equivalent_events stdio_507_close
stdio_507_writer_loss stdio_507_cli stdio_507_process_decisions
stdio_507_process_control stdio_507_process_loss stdio_507_process_purity""".split()
base, pipe, cli = names[:4], names[4:12], names[12:]
groups = {
    "P03": base,
    "C0": base + ["issue_507_provider_id_is_inbound_only"],
    "A0": base + pipe[:2],
    "A": base + pipe,
    "B": base + pipe + cli,
    "D": base + pipe + ["one_and_ten", "plan_08_budget"],
}
names = groups[os.environ["STAGE"]]
args = ["cargo", "nextest"]
flags = ["--workspace", "--locked"]
suites = json.loads(subprocess.check_output(
    args + ["list", *flags, "--message-format", "json"]))["rust-suites"]
for leaf in names:
    hits = [info for suite in suites.values() for name, info in suite["testcases"].items()
            if name.split("::")[-1] == leaf]
    if (len(hits) != 1 or hits[0]["kind"] != "test" or hits[0]["ignored"]
            or hits[0]["filter-match"]["status"] != "matches"):
        raise SystemExit("missing, duplicated, ignored or filtered " + leaf)
expr = "test(/(^|::)(" + "|".join(names) + ")$/)"
subprocess.run(args + ["run", *flags, "--no-tests", "fail", "--no-fail-fast",
                       "-E", expr], check=True)
```

Require [#455](https://github.com/aistar-au/vexcoder/issues/455) parity across the generated, committed and served schemas. Keep all 19 signals, 20 shape samples, four requests and the ordered two-pulse corpus. Retain the valid-prefix/invalid-frame tests and private cut receipts. Preserve live/recorded separation. Before activation require the shared runtime receipts for `plan_05_single_egress`, `plan_04_replay`, `plan_10_delivery`, `plan_06_bootstrap`, `plan_07_three_views`, `plan_11_approval`, `plan_12_cleanup` and `plan_09_restart` on the accepted base commit or rerun them where changed. Include the integrated pipe capture in P18/P20 when those reviews run.

### Inventory and promotion

Keep every newly written or expanded test module below 300 physical lines. The [growth checker](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/scripts/check_test_module_growth.py#L9-L40) permits 300 and prevents growth above the inherited ceiling. The 299-line test-module limit here follows the stricter issue. Use focused test modules. Do not grow the existing inline local API tests.

Stage the intended path additions, renames and deletions first. Regenerate `TASKS/completed/REPO-RAW-URL-MAP.md` for changed line counts as well as path changes. Preserve existing row order, append additions in Git order, include the map itself and run twice to prove stability. The URL template's `main` is required by [the coverage workflow](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/.github/workflows/doc-ref-check.yml#L69-L128) and is separate from the source lock.

```python
from pathlib import Path
import re, subprocess
path = Path("TASKS/completed/REPO-RAW-URL-MAP.md")
names = subprocess.check_output(["git", "ls-files", "-z"]).decode().split("\0")[:-1]
header = path.read_text().splitlines()
old = [m[1] for line in header if (m := re.match(r"^\| \d+ \| `([^`]+)`", line))]
tracked, previous = set(names), set(old)
names = [n for n in old if n in tracked] + [n for n in names if n not in previous]
assert len(set(names)) == len(names) == len(tracked)
header = header[:next(i for i, s in enumerate(header) if s.startswith("| 1 |"))]
header = [f"- Total tracked files: {len(names)}" if s.startswith("- Total tracked files:")
          else s for s in header]
root = "https://raw.githubusercontent.com/aistar-au/vexcoder/main/"
rows = []
for i, name in enumerate(names, 1):
    n = len(header) + len(names) if name == str(path) else len(Path(name).read_bytes().splitlines())
    rows.append(f"| {i} | `{name}` | {n} | <{root}{name}> |")
path.write_bytes(("\n".join(header + rows) + "\n").encode())
```

Before review set `PARENT` to the approved main revision and `CANDIDATE` to the published review revision. Use a clean checkout. Require all Git objects locally. Re-run on movement. Record the output externally with file-level rationale and a regression name for each changed production path.

```bash
set -euo pipefail
: "${PARENT:?set approved parent}" "${CANDIDATE:?set published head}"
PARENT=$(git rev-parse --verify "$PARENT^{commit}")
CANDIDATE=$(git rev-parse --verify "$CANDIDATE^{commit}")
test "$(git rev-parse HEAD)" = "$CANDIDATE"
test "$(git rev-parse origin/main)" = "$PARENT"
test -z "$(git status --porcelain)"
git merge-base --is-ancestor "$PARENT" "$CANDIDATE"
git show -s --format='%H %T %P' "$PARENT" "$CANDIDATE"
git rev-list --left-right --count "$PARENT...$CANDIDATE"
git diff --check "$PARENT" "$CANDIDATE"
git diff --name-status "$PARENT" "$CANDIDATE"
git diff --numstat "$PARENT" "$CANDIDATE"
git diff --exit-code "$PARENT" "$CANDIDATE" -- Cargo.toml Cargo.lock crates/ schemas/ adr/
preview=$(git merge-tree --write-tree "$PARENT" "$CANDIDATE")
test "$preview" = "$(git rev-parse "$CANDIDATE^{tree}")"
```

**Review receipt.** Use one draft per coherent change with Summary, Motivation, Approach, Validation and Risks. Use short source and merge-preview references in the review. Retain complete identifiers in the evidence manifest. Include the clean diff, path counts by production/tests/fixtures/docs/generated files, schema and lock hashes, exact commands, tool versions, host, test inventory and counts, failures, archives and checksums. Include approved/denied effect counts, exits, high-water marks, peak RSS and release bytes where applicable. Require hosted architecture, map, documentation, build, lint, security, packaging and native platform results on the final head. Verify the actual merged tree before closing any issue. A green size comparison grants no merge permission.

### Evidence from preparing this document

- [x] Verified the issue’s base commit and post-P03 commit/tree, matching P03 head tree, specification tree, ancestry, schema and Cargo hashes, and the independent 96-path candidate diff.
- [x] Ran the source-lock block, architecture checks, Git contract drift and its seven tests, and test growth against the issue’s base commit. Verified 537 map rows, 66 ADR files and the archived runtime checksums. These are baseline observations.
- [x] Checked the example request and event payloads against the locked schemas. They illustrate the proposed format.
- [x] Regenerated the baseline raw URL map byte for byte in memory. Exercised the S4 checker on synthetic valid, duplicate-version, test-target and test-profile controls.
- [ ] Run the new Rust tests, native pipe experiments, memory workload and release builds on their respective candidates. Rust tooling was unavailable in the preparation environment. No new native binary or performance result is asserted here.

## Risks

| Failure | Stop condition and rollback |
| --- | --- |
| Second authority, protocol drift or leaked approval | Block the CLI. Remove B exposure first. Revert the adapter as a unit if the shared control path changes HTTP behavior. Retain the failing fixture. |
| Stuck pipe, process still running, partial persistence or unexplained effect | Stop promotion on the affected platform. Preserve task files and evidence. Recover via the owner and inspect uncertain effects before retrying. Never replay a tool to fill a missing notification. |
| Memory or size regression | Keep the failed measurement and exact base commit. Isolate the allocation or linked input. Revert only the responsible change. Never relax a cap, delete tests, change schema semantics or drop security checks to obtain a pass. |
| Missing prerequisite, new task policy or moving review head | Review drift and re-lock. Keep dependent work gated. Record deterministic, live quality, performance, evidence and reviewer outcomes independently. |
