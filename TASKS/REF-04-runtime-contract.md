# Runtime contract for local inference

[Current implementation order](REF-03-runtime-implementation.md#current-implementation-order) | [Revision ledger](REF-03-upstream.md#revision-ledger) | **Proposed for [#495](https://github.com/aistar-au/vexcoder/issues/495)** · [Patch plan](REF-03-runtime-implementation.md) · [Upstream decisions](REF-03-upstream.md) · [Receipts and prototype](../tests/fixtures/runtime_contract/README.md) · [ADR-055](../adr/ADR-055-runtime-result-ownership.md)

This contract defines runtime behavior. [REF-02](REF-02-runtime-implementation-checklist.md#required-order) defines verification and [REF-03](REF-03-runtime-implementation.md#current-implementation-order) defines implementation boundaries. See [PR #496](https://github.com/aistar-au/vexcoder/pull/496) for the cross-PR checklist.

The main-source baseline is [0b43a89f](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383). Apply the [implementation order](REF-03-runtime-implementation.md#current-implementation-order), [P03 schema invariants](REF-03-runtime-implementation.md#p03-schema-correctness) and [protocol matrix](REF-03-runtime-implementation.md#protocol-conformance-matrix) before the patch details. Use the following evidence labels for the baseline.

- **Measured** means a run recorded in [the receipt bundle](../tests/fixtures/runtime_contract/README.md).
- **Source** means read at the pin and not run.
- **Prototype** means the behavior exists in [prototype.patch](../tests/fixtures/runtime_contract/prototype.patch) and its tests pass.

## 1. Target

Target local inference on hosts with 16 to 32 GB of memory. Budget prompt tokens, file excerpts and process memory. Messages v1 and Chat Completions are the primary model APIs. [P03](REF-03-runtime-implementation.md#p03-tool-call-schemas) also covers tagged JSON, XML-style parameters, functions with JSON bodies and mixed rounds. Runtime v1, MCP and observer protocols have separate wire contracts. Every result passes through the same validated `RuntimeEnvelope` stream before projection. The server table lists supported model APIs per discovery profile.

| Server | Status here | Window comes from | Prompt over the window | Protocols |
| --- | --- | --- | --- | --- |
| **Props server** (`GET /props`) | Built in P08a | `default_generation_settings.n_ctx`, per slot | Refused with `exceed_context_size_error`, `n_prompt_tokens` and `n_ctx` | Both |
| **Running-models server** (`GET /api/ps`) | Designed, build deferred (P21) | `models[].context_length` of the loaded model | Oldest messages removed without an error. System text and the last message stay | Both |
| **mlx-lm** (`GET /health`, `GET /v1/models`) | Designed, build deferred (P21) | Not reported | No check. The cache grows with the prompt | Chat-compat |
| **Loaded-instances server** (`GET /api/v1/models`) | Designed, build deferred (P21) | `loaded_instances[].config.context_length` | Policy of the server. Not verified | Both |

**Internet inference is out of scope, including design and implementation.** Existing remote endpoints retain their current budgets. The shared ingress still filters reasoning, validates tool arguments and parses native and written calls through one parser.

[Section 14](#14-upstream-grounding) records the revisions behind this table. [Section 16](#16-open-issues) maps every open issue to a patch.

## 2. What main does today

| ID | Finding | Evidence | Closed by |
| --- | --- | --- | --- |
| R1 | A cancelled pulse stays open. The next request fails with `begin_turn called while an active pulse is already open` | **Measured** · [start_pulse_with_system_prompt_and_policy](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/context.rs#L62-L167) | P00 |
| R2 | Cancelling while a command awaits approval leaves a call unanswered on the next request | **Measured** · [send_message_with_policy](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L20-L908) | P00 |
| R3 | Ten 400-line reads exceed an 8,192 token window in 5 of 11 requests and a 4,096 token window in 10 of 11 | **Measured** · [prune_message_history_preserving](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L60-L109) | P08a |
| R4 | From the eighth request the history start changes every round, so its cached part is lost. The server processes about 35,000 prompt tokens for that run | **Measured** · same function | P08a |
| R5 | Tool definitions cost 1,555 tokens and the system text 749. Five of the 21 tools repeat another tool | **Measured** · [tool_definitions](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/tools.rs#L29-L281) | P08a |
| R6 | The tool round limit ends as `completed` with no `max_turns_reached` frame | **Measured** · [round limit exit](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L91-L113) | P04 |
| R7 | Provider reasoning is published as answer text by the API and headless output | **Measured** · [reasoning_content handling](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/json_handoff/protocol_ingress.rs#L608-L643) | P05 |
| R8 | One `read_file` call produces three `tool_call_started` frames with three IDs | **Measured** · [StreamBlockStart branch](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/json_handoff.rs#L529-L560) | P04 |
| R9 | Block indexes restart at 0 in every model round and collide with document positions | **Measured** · [upsert_turn_block](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/streaming.rs#L107-L153) | P04 |
| R10 | An unrecognized provider frame gives `pulse_end` failed, more deltas, then `pulse_end` completed | **Measured** · [provider error branch](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L386-L395) | P04 |
| R11 | A second request with the same API task ID repeats `evt:same:1:1` | **Measured** · [on_user_input](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/local_api.rs#L218-L231) always starts pulse 1 | P09 |
| R12 | Headless `response` joins the text of all rounds. The API promotes only the last | **Measured** · [finish_turn](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/batch_mode.rs#L159-L200) | P07 |
| R13 | A file read that was cut from the history can never be read again. The same call gets a loop-guard text. The call with another `limit` gets `No changes since last read of f0.rs (1861 chars, 40 lines).` | **Measured** · [repeat check](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L428-L436) [summarize](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/tool_preview.rs#L43-L73) | P08a |
| R14 | The model gets five lines of at most 160 characters of any longer result. Line 39 of a 40-line search result reached 0 of 9 requests | **Measured** · [format_generic_tool_result_for_model_context](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L652-L669) [preview_tool_output](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L740-L761) | P08a |
| R15 | Calls written as text ([ADR-047 amendment](../adr/ADR-047-amendment-2026-05-01.md)): one streamed in small parts is lost and the run completes. A broken one vanishes and the run completes. One quoted in a code block runs. One followed by a native call in the same answer runs too, so a call sent both ways runs twice | **Measured** · [normalise](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/stream/text_normaliser.rs#L20-L92) | P05 |
| R16 | An MCP tool's error message reaches the model as `Tool outcome ToolError`. An MCP result over 16 KiB reaches it as `[content omitted]` | **Measured** · [bound](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/tool_evidence.rs#L114-L135) [as_result](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/tool_evidence.rs#L148-L154) | P05 |
| R17 | A second parser runs after the ingress. PR #429 removed the one in `send_message.rs`. [forward_conversation_update](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/context.rs#L528-L644) still parses the same answer text on its way to the screen and the API, and [emit_normalised_chunks](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/context.rs#L663-L684) drops every call it finds | **Measured** · created at [start_pulse](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/context.rs#L106-L107) and [drive_edit_turn](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/context.rs#L228-L229) | P05 |
| S1 | Three loop-guard stops are recorded as completed | **Source** · [send_message.rs:440](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L440-L456) [send_message.rs:473](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L473-L491) [send_message.rs:569](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L569-L581) | P04 |
| S2 | The repeated-round nudge stores tool calls and then a user text without answering them | **Source** · [nudge branch](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L543-L552) | P08a |
| S3 | A second request that needs tool evidence always rewrites the history, even when it fits | **Source** · [should_force_local_handoff_compaction](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L251-L256) | P08a |
| S4 | The API never asks the server for its window. Only the TUI and headless runs do | **Source** · [execute_facade_runtime](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/facade.rs#L81-L94) compared with [run_tui_session](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/facade.rs#L96-L112) | P08a |
| S5 | An edit loop cannot cancel a model turn that is running | **Source** · [drive_edit_turn](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/context.rs#L213-L243) takes no token | P06 |
| S6 | A failing post-tool hook replaces a successful tool result | **Source** · [execute_with_evidence](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/tools/mod.rs#L81-L180) | P12 |
| S7 | A cancelled TUI pulse is stored as completed and every restored pulse is completed | **Source** · [commit_completed_turn](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/pulse.rs#L224-L280) [restore_from_snapshot](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/task_document/task_state_bridge.rs#L69-L122) | P04, P09 |
| S8 | A session-task completion update with an equal timestamp is not sent to a watcher | **Source** · [watch_session_task_handler](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/server/handlers/session.rs#L166-L240) | P10 |
| S9 | Reading another part of the same file tells the model that the file changed, because the check compares by path only | **Source** · [summarize](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/tool_preview.rs#L43-L73) | P08a |
| S10 | A failed working-set write is printed to stderr and its result is dropped. `/resume` then loads the older file without saying so | **Source** · [write_working_set_sidecar](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/pulse.rs#L72-L84) [commit_completed_turn](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/pulse.rs#L224-L280) | P09 |

## 3. Choices that change what users see

**Accepted.** The owner accepted all 20 on December 23, 2026. A patch that changes one needs a new decision.

- **Numbers.** C8 (16,384 tokens) is provisional, because no run measured it. C10 (10 minutes) is the owner's decision, not a measurement. Each stays one constant, so it can change alone.
- **Prototype** says what was run. **Yes**: works through the real request path. **Module**: the part exists with unit tests, and the three surfaces do not use it yet. **No**: designed only.
- **Test before merge** runs on the integration head of the patch. It asserts the After column, and the patch does not merge without it. For every row marked Module or No this is the first proof.

| ID | Before | After | Section | Prototype | Test before merge |
| --- | --- | --- | --- | --- | --- |
| C1 | A run that hits its tool round limit reports success | It reports `failed` with `max_turns_reached`. `vex exec` exits nonzero | 7 | Module | `plan_04_replay` |
| C2 | A loop-guard stop reports success | It reports `failed` with code `loop_guard`. The guard message still shows | 7 | No | `plan_04_replay` |
| C3 | Model reasoning appears as thinking text or inside the answer | It appears nowhere. A reply with reasoning only fails with `empty_answer` | 5 | Yes | `plan_05_visibility` |
| C4 | Headless `response` holds the text of every round | It holds the committed response. Earlier text stays in the frames | 5 | Module | `plan_07_three_views` |
| C5 | At or below 8,192 tokens the model gets 21 tools | It gets six. All 21 names still work when called | 4 | Yes | `plan_08_budget` |
| C6 | Tool results in model context are cut in the middle of a line | They end on a whole line and name the next offset | 4 | Yes | `plan_08_budget` |
| C7 | A request that does not fit is sent anyway | Old results are removed first. If the request still does not fit, it fails with `context_too_small` | 4 | Yes | `plan_08_budget` |
| C8 | A window over 16,384 tokens is used in full | 16,384 is the default ceiling. `VEX_CONTEXT_TOKENS` raises or lowers it | 4 | No | `plan_08_budget` |
| C9 | A window under 2,048 tokens is accepted | Startup refuses it and names the server setting | 4 | No | `plan_08_budget` |
| C10 | An API approval waits without limit | It expires after 10 minutes, and the run reports `failed` with `approval_expired`. An approval on the local screen does not expire | 9 | Module | `plan_11_approval` |
| C11 | A slow API reader is buffered without limit | Its stream is closed and the run continues | 8 | Module | `plan_10_delivery` |
| C12 | An API task ID can be reused and starts again at pulse 1 | It continues at the next pulse. Model context still starts empty | 11 | Module | `plan_09_restart` |
| C13 | Unknown request fields are ignored | They are rejected, as the served schema already states | 5 | Yes | `plan_03_wire` |
| C14 | A run stopped by a crash is restored as completed | It is restored as failed, with the effects it had started | 10, 11 | No | `plan_09_restart` |
| C15 | Up to 4,096 tokens of project instructions and 2,048 of notes are always sent | On local servers they share one eighth of the prompt budget, 704 tokens at 8,192. A startup line says what was cut | 4 | No | `plan_08_budget` |
| C16 | A call that a model writes as text runs even when it is quoted in a code block | A quoted call stays text. Any other complete one runs, however the stream splits it, unless the same answer holds a native call | 5 | Yes | `plan_00_one_call_three_consumers` |
| C17 | A broken written call vanishes and the run reports success | The model is told once and may send it again. A second one ends the pulse as `failed` with `tool_call_in_text` | 5 | Yes | `a_broken_call_is_corrected_once_and_then_fails_the_pulse` |
| C18 | The model sees five cut lines of a long result | It sees whole lines up to its budget, and reads the rest with `read_file` and the path `result:7` | 4 | Yes | `plan_08_budget` |
| C19 | The model does not see why an MCP tool failed | It sees the server's message. The public record keeps its present limits | 5 | Yes | `plan_05_evidence` |
| C20 | `/resume` loads any working set it finds | It says whether the working set is current, older, damaged or missing | 11 | No | `plan_09_restart` |

## 4. Context and memory budget (P08a)

### 4.1 Request budget

**Local admission.** Count tokens. Use the reported per-slot window when known. An explicit setting supplies a missing window or caps a reported one. Otherwise use the local fallback below. Apply the provisional C8 ceiling unless explicitly overridden. Keep existing remote endpoint budgets.

```text
W        = min(reported or configured or fallback, configured or 16384)
output   = clamp(min(profile max_tokens, W / 4), 256, ..)
margin   = W / 16
prompt   = W - output - margin          system text + tools + history
result   = clamp(prompt / 8, 256, 2048) one tool result
```

| W | output | margin | prompt | result | Tools and system |
| --- | --- | --- | --- | --- | --- |
| 2,048 (minimum) | 512 | 128 | 1,408 | 256 | 774 |
| 4,096 | 1,024 | 256 | 2,816 | 352 | 774 |
| 8,192 | 2,048 | 512 | 5,632 | 704 | 774 |
| 16,384 (ceiling) | 4,096 | 1,024 | 11,264 | 1,408 | about 2,000 |

The rows use `max_tokens = 4096` from `models/local-balanced.toml`. `VEX_MAX_TOKENS` still lowers `output`.

- **Unknown window.** When a local server supplies no size and there is no explicit setting, budget 4,096 and mark the value assumed. Missing discovery alone cannot trigger refusal. Refuse a known window below 2,048 at startup (C9). If mandatory content cannot fit after pruning and recounting, return `context_too_small` before POST (C7). Keep the deferred P21 profiles separate.
- **Discovery.** Move [populate_local_server_info](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/context.rs#L412-L418) into `build_task_context`, so all three surfaces ask once before the first request. Ask again after `exceed_context_size_error` and when the model name changes. Record the source of the bound. Test unknown, explicitly configured, undersized, corrected and oversized windows separately.
- **Output.** Replace the three-quarter ceiling in [resolve_max_tokens](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L1056-L1077) with `output` for local endpoints. Correct the matching text in `docs/src/configuration.md`.
- **Counting.** Use [token_count](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/token_count.rs#L30-L32) on the serialized message. Store the count beside each message and count a message once. The vocabulary differs from the model's, so keep `ratio: f32` per model, starting at 1.0. After each response set `ratio = clamp(max(ratio, reported / counted), 1.0, 2.0)`. Compare `counted * ratio` with `prompt`. `reported` is the whole prompt: `usage.prompt_tokens` in chat-compat, and `input_tokens + cache_read_input_tokens + cache_creation_input_tokens` in messages-v1, because the props server leaves reused tokens out of `input_tokens`. Send `stream_options.include_usage = true` in [apply_local_chat_compat_stream_flags](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L1276-L1281).
- **Truncation check.** If `reported < counted / 2` on the first response of a pulse, the server removed input. End the pulse with `context_truncated` and name the server's window setting.
- **Overflow answer.** On `exceed_context_size_error` take `n_ctx` and `n_prompt_tokens` from the body, correct `W` and `ratio`, cut once and send once more. A second refusal ends the pulse. This replaces the three-step retry at [create_stream error branch](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L116-L169).

### 4.2 One history, cut rarely

A local server reuses the longest unchanged start of a prompt. Every rewrite near the front makes it process the rest again.

Use the [admission limit](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/src/state/conversation/admission.rs#L43-L91) in counted tokens. Reserve fixed costs once. For a requested extra answer allowance, first try the tighter history budget. Recount before applying the hard limit. A fitting request needs no cut.

```text
R = applicable_counted_limit.saturating_sub(fixed_prompt_tokens)
K = tokens(current question) + tokens(newest assistant exchange through the tail)
T = K + R.saturating_sub(K) / 2
```

Use integer division on unsigned token counts as in [cut_history](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/src/state/conversation/admission.rs#L123-L161). For `R = 101` and `K = 40`, target 70 tokens. If `K > R`, the target is K and the hard budget still applies. Include parallel calls and in-flight results in K. Count no tail twice.

1. Drop earlier pulses oldest first at real question boundaries. A runtime instruction cannot start a retained pulse. Preserve a user quoting one.
2. Keep the current question and newest exchange intact. Remove eligible old read pairs atomically, then clear delivered read results in place where allowed. A cleared result loses edit authority. Repair references to earlier text and preserve the ordered pairs in both serialized protocols.
3. When reclamation is insufficient, retain the complete suffix that fits T. Apply whole-exchange fallback to the already pruned prefix. Never charge a removed read twice or drop an edit that fits. Include the removal note in the recount.
4. Under the hard limit, trim expendable notes and shorten only undelivered new results. Preserve accepted results outside the authorized clearing set. Recount before dispatch and apply C7. Leave explicit summary compaction separate.

Record R, K, T, the before and after counts, actual bytes reclaimed and the first changed position. Check in-place clears separately from deleted exchanges. See [pruning acceptance](REF-03-runtime-implementation.md#old-read-clearing).

**Note and reread behavior.**

- **Prototype note.** The first message starts with a note between `[earlier work in this task, cut to save context]` and `[end of earlier work]`. It lists the last 3 requests (160 characters each), 10 changed files, 5 failed calls and 5 results that can still be read, in at most `prompt / 16` tokens. The next cut replaces it. This replaces [build_heuristic_summary](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L780-L845) for local endpoints.
- **No tool text in the note.** It sits in a user message, and tool output there would gain the user's role. The note names tools, paths and result numbers only.
- **Rereads.** Invalidate only evidence that actually left the prompt. Permit a necessary reread, keep unchanged repetitions bounded and retain the guard across a no-op cut. Include path, offset and limit when comparing reads.

**Rounds written as text. Prototype.** ADR-047 sends the rounds of a model that writes its calls as text back as text. Store them like every other round, as call and result blocks, and keep their call IDs in `written_calls`. `request_messages()` renders them as text when the request is built. The cut, the note and the result numbers then work for both kinds. On main these rounds are stored as text, and seven file reads grow the history to 6,600 tokens in a 4,096 token window. The prototype stays at 1,800.

For local endpoints delete the calls to [prune_message_history_preserving](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L60-L109), [condense_old_tool_results](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L326-L366) and [run_proactive_compaction](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L303-L324). `VEX_MAX_API_MESSAGES` and `VEX_HISTORY_KEEP_TURNS` then apply to non-local endpoints only.

Keep the front of the prompt fixed for the life of a task:

- The system text holds base text, project instructions and notes. Move the per-pulse prompt and the working-set block that [set_runtime_prompt](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/context.rs#L421-L433) adds to the start of the current user message.
- Tools are chosen once per window and always serialize in definition order.
- The nudge branch (S2) first adds one error result for each call, with text `Not run. The same call was already answered.`, and then the nudge.

| Run of ten 400-line reads | Requests over the window | Largest request | Prompt tokens to process |
| --- | --- | --- | --- |
| main, 8,192 | 5 of 11 | 10,100 | 35,000 |
| prototype, 8,192 | 0 of 11 | 7,400 | 14,000 |
| main, 4,096 | 10 of 11 | 10,100 | 35,000 |
| prototype, 4,096 | 0 of 11 | 3,600 | 6,000 |

Requests are counted locally and include the output limit, which is 1,024 in this run. With the shipped profile main asks for 4,096 and goes over sooner. Values are rounded, because call IDs are random.

### 4.3 Tools and system text

**Proposed C5 refinement.** The accepted default in section 3 remains in force. The following selection rules describe the targeted configuration on the #500 branch. Replacing the default requires a separate decision.

Derive one ordered tool registry per request from `ToolSet` and `ToolPolicy`. Count, serialize and dispatch against that exact registry. Apply the same admission policy to configured MCP tools. Reject aliases whose canonical name is absent. The [selection tests at 3ddbe334](https://github.com/aistar-au/vexcoder/blob/3ddbe33423fd601f41d318818776506120316515/src/api/client/selection_tests.rs#L24-L48) require the following defaults for `ToolSet::Targeted` without additions.

| Policy | Advertised names |
| --- | --- |
| `Full` | `read_file`, `apply_patch`, `edit_file`, `search_files` |
| `Plan` | `read_file`, `search_files` |
| `Chat` | None |

Include `git_output` for an admitted paged Git operation. If system text, tools and two results (`2 × result`) exceed the prompt budget, reject startup with per-server counts. A smaller window cannot enable an unavailable tool.

At or below 8,192 use `COMPACT_SYSTEM_PROMPT` from the prototype (183 tokens). Above it, generate the line that starts `Available tools are exactly` in [BASE_SYSTEM_PROMPT](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L251-L276) from the advertised set.

Project instructions may take 4,096 tokens and notes 2,048 today ([default limits](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/config.rs#L437-L438)), more than a small window holds. For local endpoints they share `extra = min(prompt / 8, prompt - tools - base text - 2 × result)`: two thirds for instructions, one third for notes. Cut each at a line end, and show one startup line with the kept and full token counts. An explicit `VEX_MAX_PROJECT_INSTRUCTIONS_TOKENS` or `VEX_MAX_MEMORY_TOKENS` replaces its share and is still subject to the startup check.

### 4.4 File reads and command output

- [read_file_range](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/tools/operator/file_ops.rs#L23-L57) stops loading whole files. Read through a 64 KiB `BufReader`, skip to `offset`, and stop after the last whole line that fits `result` tokens. Count remaining lines without keeping them. For a line that cannot fit in one page, #500 proposes a C6 extension using a verified continuation cursor at a UTF-8 boundary. Require exact reconstruction in the [serialized page tests](REF-03-runtime-implementation.md#targeted-reads-and-memory).
- A partial read starts with `(showing lines 1-62 of 400, next offset 63)`. The model reads that first, and an edit anchor covers only the lines shown.
- An explicit `limit` can lower the count and never raises it above `result`. `VEX_READ_FILE_MAX_LINES` stays an upper bound when it is set. The default of 50 lines that [read_file_max_lines](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/tools/config.rs#L10-L24) derives no longer applies to local endpoints.
- The document keeps at most 16 KiB of a command's output, and [max_command_output_bytes](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/tools/config.rs#L3-L8) stays the cap on what is held while the command runs.
- Local endpoints stop using [truncate_for_history](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L541-L571), which cuts inside a line, and [format_generic_tool_result_for_model_context](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/history.rs#L652-L669), which keeps five lines (R14).

### 4.5 Results stay readable

**Prototype** · `src/state/conversation/results.rs`. `ResultStore` belongs to the conversation of one task. Nothing is run again to show an old result.

| Rule | Decision |
| --- | --- |
| Number | 1, 2, 3 … for the life of the task. The model sees `result:7`. Call ID, byte count and SHA-256 stay out of the prompt and go into the checkpoint |
| Kept text | Every result except a file read. A file read keeps its path and offset, because the file is the full result and may have changed |
| Limits | Retain at most 1 MiB per result, with the first quarter, last three quarters and omission notice inside that limit. Keep 4 MiB per task in memory and 16 MiB per task on disk. Split long lines at UTF-8 boundaries into addressable segments of at most 600 bytes. |
| First view | Everything if it fits in `result`. Otherwise whole lines: listings and searches from the start, all other output one quarter from the start and the rest from the end. Between them `[lines 12-488 of 500 not shown. read_file path "result:7" offset 12 shows them]` |
| Reading | `read_file` with path `result:7`, `offset` and `limit`. The answer starts with `(showing lines 39-39 of 500, next offset 40)`. This needs no new tool and no schema tokens. A real file with that name is `./result:7` |
| After a cut | `[500 lines cut to save context. read_file path "result:7" shows them]`, or for a file `[cut to save context. read_file path "src/a.rs" offset 5 shows it]` |
| Errors | `result_unknown` for absent numbers, `result_expired` for known content no longer retained and `result_not_kept` for file reads. Never redispatch the original tool automatically. |
| Access | The store has no lookup by task, so another task's results cannot be named. The policy check of `read_file` runs first. The text goes to no log, frame or telemetry |
| Restart | P08a is memory only. P08b persists permitted bytes under `<task>.run/evidence/`. RAM eviction can still yield a durable hit. Evict the oldest unprotected results first. If required bytes cannot be preserved, report degraded storage and block destructive compaction. A missing file answers `result_expired`. |

Each part of a result has one owner:

| Form | Owner | Kept until |
| --- | --- | --- |
| Retained text | Task-owned `ResultStore`, on disk from P08b | Until authorized eviction, expiry or task removal |
| Model view | Message history | The next cut |
| Note and one-line replacements | Message history and checkpoint | The next cut |
| Public record | `TaskDocument` | 4 KiB per output after the pulse ends |

P08b adds `results: Vec<ResultRef>` to [StateEnvelope](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/task_state/envelope.rs#L36-L46) with a serde default, skipped when empty. `ResultRef` holds number, call ID, tool, bytes, lines, SHA-256 and whether the text is still kept. V1 has no route that returns the text. Vexcoder does not decide which findings are verified. It keeps the results readable instead.

### 4.6 Memory of the Vexcoder process

| Holder | Today | Limit |
| --- | --- | --- |
| Frame log per task | None | 1,024 frames and 512 KiB |
| One frame | Unbounded | 128 KiB |
| UI queue, and each API stream | Unbounded | 128 items and 256 KiB |
| Partial tool arguments per API task | 256 MiB | 1 MiB. Change `delta_accumulator_eviction_threshold_mib` to 1 |
| Resident result text per task | None | 1 MiB each and 4 MiB together (4.5). The separate #500 worker budget measures aggregate retained read results. |
| Read anchors per pulse | 64 entries | 64 entries and 1 MiB, 64 KiB each |
| File cache, per process | 2 MiB | 2 MiB |
| Undo snapshots per task | Count only | Count and 4 MiB. A file over 1 MiB gets no snapshot and the result says so |
| Task document | Unbounded | 8 MiB. At pulse end cut each stored output to 4 KiB. Over the limit fold the oldest pulses into one notice |
| Captured Git output | 8 MiB | 1 MiB |
| Evidence on disk | None | 1 MiB per result, 16 MiB per task |

Two fixed costs remain, measured in a debug build on x86_64 Linux: about 29 MiB for the token vocabulary and about 10 MiB for the search index of this repository. Build the index once per workspace and process. Today [build_facade_runtime](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/facade.rs#L44-L79) rebuilds it for every API request through [warm_codebase_index_with_config](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/tools/index.rs#L79-L92).

### 4.7 One model, one queue

A local server has few slots, and two tasks that alternate in one slot remove each other's cached prompt. Hold a process-wide `ModelSlots(Semaphore)` with `total_slots` permits, or one when the server does not report them. The worker takes a permit before a request and keeps it through that round's tools. It releases the permit before it waits for an approval and at pulse end. Waiting tasks are served in order.

### 4.8 Settings and documents

| File | Edit |
| --- | --- |
| `src/config.rs`, `src/config/load/` | Add `context_tokens` and `VEX_CONTEXT_TOKENS`: 2,048 or more. The reported window still wins when it is smaller. Change the accumulator default |
| `docs/src/configuration.md` | `VEX_MAX_TOKENS` (three-quarter rule), `VEX_READ_FILE_MAX_LINES` (its table), `VEX_HISTORY_KEEP_TURNS` (non-local only), the instruction and notes limits, the accumulator, and the new setting |
| `src/api/client/mod.rs` | [context_window_tokens](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L434-L439) uses section 4.1 for local discovery. Keep the [candidate fallback](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/src/runtime/token_budget.rs#L1-L37) of 8,192 distinct from the 4,096 specification target and an explicit benchmark setting. |

### 4.9 Test

`plan_08_budget` gains these cases: windows 2,047, 2,048, 4,096, 8,192, 16,384 and 131,072; the ten-file run above; a 300 MiB file read at line 5; a refused prompt with corrected numbers; a reported count under half the local count; a nudge round in which every call has an answer; 4,096 tokens of project instructions at each window; a messages-v1 usage record with reused tokens; line 39 of a 40-line result read back after a cut; the same file read again after a cut; 500 lines read in pages; each of the three result errors; a result over 1 MiB; ten rounds written as text; tool output that contains a user message, which must not reach the note. Two existing tests change. `local_summary.rs` has one test with a 1,024 token window, which becomes 2,048 (C9). `local_endpoint_normalizes_tagged_text_tool_calls` reads the request and not the stored history.

## 5. Model ingress and runtime egress (P03, P05)

### 5.1 The ingress boundary

**Invariant.** Apply [one parser, one egress and one internal API](REF-03-runtime-implementation.md#single-parser-single-egress-single-internal-api). `StreamParser` owns wire framing and discrimination. `StreamTextNormaliser` handles written calls within it. Provider adapters emit typed inputs. Only the task writer assigns canonical positions through `RuntimeEnvelopeNormalizer`, validates and reduces. Reject malformed v1 input without provider fallback. The writer publishes immutable `Arc<AcceptedFrame>` values.

| Direction | Required behavior |
| --- | --- |
| Model response | Decode SSE or JSON once. Validate native and [written calls](REF-03-runtime-implementation.md#p03-tool-call-schemas) in P03. Reject ambiguous data before authorization. |
| Model request | One encoder selects the protocol arm from `ModelProtocol`. Encode native calls and results with their original provider IDs. Preserve written rounds as text under section 4.2. Count and transmit identical bytes. |
| Runtime result | The SSE encoder emits accepted envelope bytes. In-process projections consume those accepted frames or their committed snapshot. Headless JSONL derives pulse and summary records. No consumer examines provider markup or reconstructs a call. |

**Main baseline.** At `0b43a89f` the source test identifies 18 lines in three files.

| File | What it does | Prototype |
| --- | --- | --- |
| `src/runtime/context.rs` | Parses answer text a second time (R17) | Text passes unchanged |
| `src/state/conversation/send_message.rs` | Compares the stop reasons of both protocols and the prefix of call IDs | Asks `RoundFacts` |
| `src/state/conversation/tools/formatting.rs` | Builds call markup that no request uses | Deleted, with the empty `scrub_materialized_tool_markup` in `src/app/model_update.rs` |

**Round metadata.** Derive `RoundFacts` from the typed ingress state. Retain call origin inside the adapter for request serialization. The worker receives completion and recovery decisions. Remove prefix-based classification, including `toolu_tagged_`, and provider stop-reason comparisons outside ingress. Identifiers carry no authority.

**P05 guards.** Register both prototype tests below and `plan_05_single_egress`. Require failure on an injected bypass and success after removal. Run the [P03 call corpus](REF-03-runtime-implementation.md#p03-tool-call-schemas) independently of projection tests.

| Test | What fails it |
| --- | --- |
| `plan_00_no_downstream_parser` in `tests/ingress_boundary_tests.rs` | One of 17 provider words or parser types in any file of `src/` outside the ingress, for example `<tool_call`, `finish_reason`, `toolu_tagged_` or `StreamTextNormaliser`. Tests may hold them. `src/config` may name the protocol, because it is a setting |
| `plan_00_one_call_three_consumers` in `src/server/tests/one_ingress.rs` | Any difference in the 42 cells below. Also any change to call-shaped text in a file or in a quoted answer |

The 42 assertions cover seven forms of `read_file` on two model APIs and three projections. [Protocol conformance](REF-03-runtime-implementation.md#protocol-conformance-matrix) requires additional fixtures for JSON fallback, XML-style calls, runtime SSE and non-model interfaces.

| Form | What the model server sends |
| --- | --- |
| Native | The protocol's own call |
| JSON | `<tool_call>` with `name` and `arguments`, in one delta |
| JSON in parts | The same, split inside both tags |
| Parameters | `<function=read_file>` with `<parameter=path>`, in one delta |
| Parameters in parts | The same, split inside both tags |
| Wrapped | The parameter form inside `<tool_call>` |
| Written and native | The JSON form, then the native call with the same arguments |

- **Control, required for P05.** `run.sh control` plants a second parser in `src/batch_mode.rs` that avoids every word of the first test. The first test passes and the second must fail. A patch that changes either test runs this control again.
- Compare exact envelope identity and order from one capture. Across separate model fixtures compare typed calls, arguments, outcomes, usage and reduced text. Transport chunk counts may differ.

- A new written form needs a parser rule and one row in `forms()`. Nothing after the ingress changes.
- A new entry in the list of allowed files needs an amendment to ADR-047.

**Other ingress rules**

- Chat-compat and messages-v1 streams both become [RuntimeSignal](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/json_handoff.rs#L64-L205) values in [protocol_ingress.rs](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/json_handoff/protocol_ingress.rs#L154-L330). Nothing after the ingress knows which protocol was used. Clients keep `/v1/pulses` and the v1 envelope of ADR-025.
- **Parity.** `plan_04_protocol_parity` covers reasoning, usage, refusal and error handling on both model APIs. Inject a fixed clock and deterministic IDs. Preserve the original capture.

- **Reasoning. Prototype.** Drop it at the ingress: thinking blocks, `delta.thinking`, `reasoning_content` and `reasoning`. The last name is what mlx-lm sends. No visibility type is needed, which replaces the enum in REF-03 P05. Nothing is lost for the next request: the history stores [text and tool calls only](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L515-L541), so main never sends thinking or its signature back.
- **Empty answer. Prototype.** If a round had reasoning, no visible text and no tool call, the ingress emits `error` with code `empty_answer`.
- **Provider errors** end the pulse. The worker ignores the provider's `recoverable` flag and stops reading at the first error.
- **Strict JSON. Prototype.** `src/api/stream/strict_json.rs` rejects a repeated key at any depth. Use it for Vexcoder envelopes, request bodies and tool arguments. Provider transport frames stay lenient. Invalid tool arguments become an error result, and the call does not run.
- `RuntimeRequest` gets serde `deny_unknown_fields`. The served schema already says so, and its bytes do not change.
- **Vexcoder envelopes on input** keep the `invalid_runtime_envelope` error and the usage details that #456 closed. Strict JSON runs before that check and adds only the repeated-key case.

### 5.2 Calls written as text

**P03 requirement.** [The call schema table](REF-03-runtime-implementation.md#p03-tool-call-schemas) governs the supported grammar and negative corpus. Validate model-native calls first, then all written forms in SSE and JSON responses. Keep written syntax inside `StreamTextNormaliser`. Its parent `StreamParser` decides [round precedence](REF-03-runtime-implementation.md#p03-tool-call-schemas) after both native and written input have closed.

| Case | Decision |
| --- | --- |
| Forms | Tagged JSON with `name` and exactly one of `arguments` or `parameters`. XML-style `<function=name>` with unique `<parameter=key>` elements or one JSON object. Allow multiple complete functions in a closed `<tool_call>` wrapper. |
| Streaming | Bound partial syntax and decoded arguments separately. Apply the [P03 byte limits](REF-03-runtime-implementation.md#p03-tool-call-schemas) to compact JSON for written calls. Also hold an ending that may be the start of a tag. The calls found do not depend on where the stream was split |
| Quotation | A call in inline code or in a code block stays text. An answer that only quotes a call ends normally |
| Broken | Truncated tags, duplicate keys, malformed JSON or mixed body forms produce no dispatch. Retain only a safe diagnostic. Never substitute empty arguments. |
| Round without a call | `RoundFacts::broken_call` decides. The first time in a pulse, store the answer, add `That tool call was incomplete or not valid, so it did not run. Send it again.` and ask again. The second time, end with `Failed`, `tool_call_in_text`, and name the server's chat template in the message |
| Native and written calls | Defer written candidates until round closure. Native calls take precedence in either order. Invalid native input blocks execution of the written fallback. Two distinct native IDs retain separate results. |
| Authority | A written call passes the same policy, approval and limits as a native one. Tool output never passes through this parser, so call-shaped text in a file or an MCP result cannot run |
| One place | Only the ingress parses (5.1) |

`docs/src/configuration.md` lists two accepted call shapes. Add the written forms and these rules. P05 and P08a record these rules and the stored form of such rounds (4.2) in one new amendment to ADR-047. One test in `text_normaliser.rs` changes: a function inside `<tool_call>` no longer leaves two empty lines.

### 5.3 Reasoning written as text

Classify reasoning before processing written calls. For templates that can omit the opening tag, hold ambiguous bytes and pending calls privately until classified. Share quotation state with section 5.2. Reject overflow without publishing unclassified bytes. Test split delimiters with a synthetic secret and a call in the private prefix. Require zero disclosed bytes and zero dispatch.

| In the answer text of one round | Decision |
| --- | --- |
| `<think>` as the first text | Hold everything up to `</think>` and drop it with both tags. It counts as reasoning for `empty_answer` |
| `<think>` first and never closed | The round had no answer: `empty_answer` |
| `</think>` without an opening tag, outside a quotation | Discard the prefix and any calls in it. Process only the subsequent visible text. |
| These tags anywhere else, and any other tag | Text |

### 5.4 Tool results for the model and for clients

**Prototype** for the model side. The public `Evidence` record keeps its limits of 16,384 bytes and 64 parts and its omission reasons. The model needs more than that record: the 2025-11-25 MCP specification says clients should give tool execution errors to the model.

| Part of the result | Model | Public record |
| --- | --- | --- |
| Error text of an MCP tool | The server's text, then the rules of 4.5 | Same text within the limit |
| Text or structured data over the limit | In full, then the rules of 4.5 | `omitted`, reason `budget` |
| A string value under a secret name such as `password` or `api_key` | `[not shown]` for that value only | `omitted`, reason `restricted`, as today |
| An unbroken string over 4,096 bytes in structured data, or a `data:` value | `[n bytes not shown]` | `omitted` |
| Image, audio, binary resource | `[content omitted]` | Media type and reason `binary` |
| Citations and provider result ID | Not in the prompt | Kept |
| MCP `_meta` and `result_type`, provider signatures | Not kept. Neither the model nor a client uses them, and `_meta` can hold server internals | Not kept |

`Evidence` gets `full_text: Option<String>`, which serde and the schema skip. `as_result()` returns it and keeps `Outcome` as the root cause of an error. Frames, the document and headless output use `projection()`, so the longer text reaches no client. A test compares the served schema before and after.

`plan_05_evidence` covers the ten cases of #452 B5 with field-level assertions:

| Case | Outcome | Assert |
| --- | --- | --- |
| 1 MCP plain text | `success` | One text part, same text for the model |
| 2 Structured only | `success` | `structured` equal to the input, compact JSON for the model |
| 3 Structured and the same data as text | `success` | One `structured_fallback` part, the data once in the prompt |
| 4 Text resource | `success` | URI without query, MIME type, text |
| 5 Image | `success` | MIME type, reason `binary`, no bytes anywhere |
| 6 `isError: true` | `tool_error` | The server's text for the model, status `error` for clients |
| 7 Timeout, and a closed transport | `timeout`, `transport` | A fixed text, no exception text |
| 8 Web search with citations | `success` | Citations in order, provider ID kept, no local run |
| 9 Tool run by the provider | `success` | Source `server_tool`, zero local runs, one result |
| 10 The same result streamed and not streamed | Same | Equal evidence and equal frames after times are removed |

## 6. Order of events (P04)

**Prototype** · `src/runtime/task_run/order.rs`

| Rule | Decision |
| --- | --- |
| Position | `Position { pulse: u32, seq: u64 }`. `seq` starts at 1 in each pulse and has no gaps. Use `checked_add` before mutation. Reserve space for open call and block closures plus error and end. Leave `u64::MAX` unused |
| Frame ID | `evt:{task}:{pulse}:{seq}`, checked on every accepted frame |
| Parent | Absent, or an earlier frame of the same pulse. Status, arguments and results point to their `tool_call_started` |
| Call ID | `format!("tx_{n}_{:04x}", pulse & 0xffff)`. Allocate `n` once with checked task-wide increment. Restore it from the checkpoint. Test pulses 65,535 and 65,536 and counter exhaustion |
| Blocks | Text only. One index sequence per pulse, from 0. Tool calls and results use `tool_call_*` frames and never a block. Reject index reuse and require one close per start, including on cancellation. Keep the [archived failures](REF-03-upstream.md#replay-corpus-and-block-lifecycle) as controls |
| Committed response | `transcript_block_phase_updated` with phase `final` for text blocks of the last round only. Remove the synthetic index 1,000,000 and padding blocks |
| Provider limits | A provider cannot send an approval, a status, a limit, validation or a pulse end. Those return `OrderError::Reserved` and end the pulse with `provider_protocol` |

A call moves `pending` → `waiting_approval` or `executing` or `cancelled`; `waiting_approval` → `executing` or `cancelled`; `executing` → `cancelled`. A result finishes any open call. Anything after that is `OrderError::Call`.

A wrong or late result never changes the document:

| Result | What happens |
| --- | --- |
| The same result twice, or a second and different result | `OrderError::Call`. The first one stays. One warning in the log with task, call ID and pulse |
| For an unknown call ID, from a provider | The pulse ends with `provider_protocol` |
| For an unknown call ID, from the worker | The pulse ends with `internal_order`. It is a bug, and a test covers it |
| After `pulse_end` | `OrderError::Phase`. One warning. A tool that finishes late is recorded in the journal (section 10) and not in the document |
| Two calls with equal text and different IDs | Two results |

`TaskRun::finish` always writes in this order: complete open blocks, promote the response round, close only unfinished calls using §7.5, write the error or limit frame, write one `pulse_end`. A second `finish` writes nothing, so the first outcome wins.

### 6.1 Frame limits

A frame over 128 KiB is shortened before it gets a position. Input, notices and outputs keep 12 KiB from the start and 4 KiB from the end. Text is split into deltas of 16 KiB at character boundaries. Split valid argument text into ordered v1 deltas bounded by the encoded envelope size. Keep the [assembly limit](REF-03-runtime-implementation.md#p03-tool-call-schemas) independent. A missing or invalid input cannot be replaced by an omission marker and executed. Any other oversized signal is refused and the position does not move. Only the frame is shortened. The model and the tool get their own input.

### 6.2 What each signal does to the document

`TaskDocumentCondenser::apply_frame` replaces direct writes. Time comes from the frame and never from the clock.

| Signal | Sent by | Effect on the document |
| --- | --- | --- |
| `pulse_start` | Owner | Open the pulse, clear `last_error` |
| `transcript_line` | Owner | Add a notice |
| `transcript_block_start`, `_delta`, `_complete` | Provider, translated | Add or extend a text entry. The first delta sets `ttft_ms` |
| `transcript_block_phase_updated` | Owner | Mark the entry committed |
| `tool_call_started` | Provider, translated | Add the call with its arguments |
| `tool_call_arguments_delta` | Provider, translated | Accumulate bounded deltas by call ID. Use checked arguments for execution. Consumers never parse or execute the text |
| `tool_call_status_updated` | Owner | Set the status |
| `tool_call_completed`, `tool_call_failed` | Owner, or provider for its own tools | Finish the call. Store output, evidence and duration once |
| `approval_request`, `approval_resolved` | Owner | Show the request and the decision. Never write `active_grants` |
| `validation_result` | Owner | Store the validation evidence |
| `server_metadata` | Provider | Store progress and timings |
| `usage_updated` | Owner | Replace the pulse usage |
| `error` | Owner | Set `last_error` |
| `max_turns_reached` | Owner | Set the status |
| `pulse_end` | Owner | Move the pulse to history with its outcome |

`server_metadata` and `tool_call_arguments_delta` become visible to API clients. The v1 schema already defines both.

### 6.3 Identity of a row on screen

P07 builds screen rows from the document with this key, and P19 uses it for the scrollback:

```rust
struct RowKey { step: Position, call: Option<String>, revision: u32, row: u32, finalized: bool }
```

`step` is the position of the frame that opened the entry. `call` is the tool call ID. `revision` counts the frames applied to the entry. `row` is the line after wrapping. `finalized` turns true with the entry's complete frame and never turns back. Only committed rows go to the scrollback, once for each `(step, row)`. These are `logical_step_id`, `tool_call_id`, `content_revision`, `visual_row_index` and `finalized` in #453 and #455.

## 7. The pulse worker (P04, P06)

### 7.1 Types

```rust
// src/runtime/task_run.rs, prototype
impl TaskRun {
    fn new(info: TaskInfo) -> Self;
    fn restore(doc: TaskDocument, cursor: Position, next_call: u32) -> Self;
    fn begin(&mut self, input: String) -> Result<Arc<AcceptedFrame>, OrderError>;
    fn ingest(&mut self, round: u32, signal: RuntimeSignal) -> Result<Ingested, OrderError>;
    fn submit(&mut self, signal: RuntimeSignal, request_id: Option<String>)
        -> Result<Arc<AcceptedFrame>, OrderError>;
    fn finish(&mut self, end: End, final_round: u32, usage: Option<TokenUsageEnvelope>)
        -> Result<Vec<Arc<AcceptedFrame>>, OrderError>;
    fn replay(&mut self, frame: &RuntimeEnvelope) -> Result<Applied, OrderError>;
}
enum End { Completed, Failed { code: String, message: String }, Cancelled, LimitReached { max_turns: u32 } }
```

`AcceptedFrame` holds the envelope and its JSON. The writer serializes it once. The API stream uses those bytes. Headless mode derives pulse and summary records from the same accepted frames.

`TaskHandle` (`task_run/handle.rs`, prototype) is what callers hold. It has the same methods as `async fn` and publishes in accepted order. `RuntimeContext` owns one. The conversation manager receives a clone and loses its own document, condenser and `begin_turn_doc` family.

Production additions to the prototype handle:

```rust
fn with_document<R>(&self, read: impl FnOnce(&TaskDocument) -> R) -> R; // no I/O inside
async fn control(&self, update: UiUpdate);                              // same queue, same order
fn edit(&self, edit: DocEdit) -> Result<(), OrderError>;                // refused during a pulse, except Notice and CommandSession
enum DocEdit { Notice, SessionNote, ClearSessionNotes, Grant, Compacted, Instructions, SessionTasks, CommandSession, Status }
```

`DocEdit` lists every direct write the TUI makes to `task_doc` today. `/new`, `/resume` and `/fork` replace the whole handle and are refused while a pulse is open. The TUI reads through `with_document` and keeps no copy.

### 7.2 Locks

Take them in this order and never in reverse: conversation (async, held by the worker for the pulse), publish gate (async), `TaskRun` (std, never across an await). The approval table and `server.tasks` are separate and are never held while taking one of these. Do not hold `server.tasks` across an await on a handle: clone the handle first.

### 7.3 One worker, one end

Split [send_message_with_policy](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L20-L908) into `run_rounds(&mut self, io: &PulseIo, input, policy) -> RoundExit`. It opens and closes nothing. `struct PulseIo { task: TaskHandle, cancel: CancellationToken, budget: ModelBudget }` and `struct RoundExit { end: End, final_round: u32, usage: Option<TokenUsageEnvelope> }`. The worker in `src/runtime/pulse_worker.rs` calls `begin`, `run_rounds`, `finish`, the checkpoint, and then sends `UiUpdate::PulseClosed`.

| Exit in `send_message.rs` | Today | `End` |
| --- | --- | --- |
| [Built-in reply](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L34-L43) | Completed | `Completed`, round 0. The reply is one text block |
| [Round limit](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L91-L113) | Ok | `LimitReached`, after one existing response-only round |
| [Request failed](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L159-L168) | Failed | `Failed`, `provider_request` |
| [Stream failed](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L182-L193) | Failed | `Failed`, `provider_stream` |
| [Provider error signal](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L386-L395) | Reading continues | `Failed` with the provider's code, at once |
| [Incomplete reply with calls](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L407-L416) | Failed | `Failed`, `incomplete_response` |
| Incomplete reply without calls | Completed | `Completed`. `server_metadata` shows the reason |
| [Repeated edits](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L440-L456) | Completed | `Failed`, `loop_guard` |
| [Repeated reads](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L473-L491) | Completed | `Failed`, `loop_guard` |
| [No tool evidence](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L569-L581) | Completed | `Failed`, `loop_guard` |
| [Normal end](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L582-L586) | Completed | `Completed`, last round |
| API approval expired | Waits without limit | `Failed`, `approval_expired` (section 9) |
| Second broken written call | Completed | `Failed`, `tool_call_in_text` (5.2) |
| Prompt does not fit | Sent anyway | `Failed`, `context_too_small` |
| Cancelled at any await | Task aborted | `Cancelled` |
| Checkpoint or journal cannot be written | Logged | `Failed`, `storage`, before the next effect |
| Worker panic | Error text | `Failed`, `worker_panic`, from the join result |

Error messages are limited to 8 KiB and carry no URL credentials, headers or request bodies.

### 7.4 Edit loop

One user input is one pulse, including an edit loop. Each attempt calls `run_rounds` with the same `PulseIo`. Rounds keep counting. The tool round limit applies to each attempt. Each validation run writes one `validation_result`.

| `EditLoopOutcome` | `End` |
| --- | --- |
| `Success` | `Completed` |
| `MaxTurnsReached` | `LimitReached` with the loop's own limit |
| `ApprovalDenied` | `Failed`, `approval_denied` |
| `Cancelled` | `Cancelled` |

### 7.5 Cancellation

1. [ ] P00. Keep the existing abort request and await the worker. On a successful join drain remaining updates and publish the returned result once, including usage on success. A late cancel cannot change that outcome.
2. [ ] On join failure call `abandon_pulse(&mut self, outcome: PulseOutcome)` before closing the document. Return if no pulse is active. Use only the entries since `advance_round_start`. For the last assistant message read structured IDs in block order. For text read `ToolCall` starts in entry order, once per ID. Never parse saved prose. For each ID, search this round backwards to its latest matching result or start. Copy the recorded output within the history cap and preserve its error flag. Never borrow a result from before that start.
3. [ ] For missing results use `Cancelled` on an aborted join and `Worker failed` on panic. Append ` before execution` for pending or approval-blocked calls. Otherwise append ` during execution, outcome unknown. Verify effects before retrying.` Set the error flag. Append one user message. For structured history use one answer block per call. For text join bounded `tool_result {name}` or `tool_error {name}` replies with a blank line as in [send_message_with_policy](https://github.com/aistar-au/vexcoder/blob/7e90e02ab3af3d242d9cc39484b76e88329d3c41/src/state/conversation/send_message.rs#L870-L906). Never dispatch a tool from this path. Finish the pulse once.
4. [ ] Run the [P00 checklist and controls](../tests/fixtures/runtime_contract/P00.md). Hold approval open for R2. Separately require the direct child to exit within five seconds of notification before another submission. Check the [asynchronous cleanup limit](https://github.com/aistar-au/vexcoder/blob/7e90e02ab3af3d242d9cc39484b76e88329d3c41/src/runtime/command.rs#L114-L132) and repeat both write forms on both protocols.
5. [ ] P04 and P06. Preserve these rules when moving closure to `TaskRun::finish`. Pass `cancel` through model slot acquisition, requests, stream items, approvals, tools and validation. Replace worker abort with cooperative cancellation. P12 must await process cleanup under section 10 before publishing closure.

### 7.6 `UiUpdate`

| Variant today | After P07 |
| --- | --- |
| New `Accepted(Arc<AcceptedFrame>)` | The only carrier of results |
| New `PulseClosed(Result<CommitReceipt, PersistError>)` | Replaces `PulseComplete`. Sent after the checkpoint |
| `TranscriptLine`, `StreamDelta`, `StreamBlockStart`, `StreamBlockDelta`, `StreamBlockComplete` | Removed. Frames |
| `ToolCallArgumentsUpdated`, `ServerMetadata` | Removed. Frames |
| `ToolApprovalRequest` | Removed. The `approval_request` frame opens the overlay. All surfaces answer through `decide` |
| `EditLoopComplete` | Removed. `validation_result` and `pulse_end` |
| `CommandSessionStarted`, `Attached`, `Finished` | Kept as control updates |
| `ContextCompacted` | Kept as a control update |
| `Error` | Kept for failures outside a pulse |

`ConversationStreamUpdate` is deleted. Control updates pass through `TaskHandle::control`, so their order against frames is fixed.

## 8. Delivery (P10)

**Prototype** · `src/runtime/delivery.rs`

- `publish` waits for a slot and then for bytes. The item moves only when both are held. The worker uses it for the UI queue, so a slow screen slows the run and loses nothing.
- `offer` never waits. The API adapter uses it for each stream. On `Full`, `Closed` or `TooLarge` it detaches that stream, logs the last position once and lets the run continue.
- The handle checks that each frame directly follows the last one it sent. A gap is `DeliveryError::Missed` and ends delivery, never the run.
- One POST has one stream, and there is no replay in v1. Each SSE event gets `id: {pulse}:{seq}`. A POST to `/v1/pulses` with a `Last-Event-ID` header is a reconnect and not a new request: answer 409 with reason `resume_unavailable` and start nothing. The client then reads the task through the existing task routes.
- [turns_handler](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/server/handlers/mod.rs#L315-L364) and [runtime_sse_response](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/server/sse.rs#L10-L22) take the bounded receiver. [emit_envelopes](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/local_api.rs#L187-L195) is deleted, and `on_accepted` offers `Arc<AcceptedFrame>`. The SSE encoder writes the validated bytes.
- The session-task watcher sends a completion update whose timestamp equals the last one (S8). After `Lagged` it reads the current state, sends it and continues. The buffer of 64 stays. No watcher at all is normal and is not reported.
- A frame that cannot be serialized is refused before it gets a position (`OrderError::Encode`), so a sent sequence has no silent gap. The pulse ends with `internal_order`. A test serializes every signal variant.
- A tool never runs again because a client missed its result.

**When the screen goes away (#458).**

| Case | Run | Approvals | Report |
| --- | --- | --- | --- |
| The user quits | Cancelled as in 7.5 | Denied | None |
| The queue closes without a quit | Continues to its end and commits | Denied, because nobody can answer | One warning with task ID and the number of dropped updates per kind. No content |
| An API stream closes | Continues | Stay open until answered or expired | One log line with the last position |

The stored document of a run whose screen closed must equal the document of a connected run. The send modules deny `clippy::let_underscore_must_use`, so a dropped send result fails the lint. All sends go through `publish`, `offer` or `control`.

## 9. Approvals (P11)

**Prototype** · `src/runtime/task_run/approvals.rs`

1. The worker opens a table entry with a random request ID and a `Binding`: pulse, call ID, tool, exact arguments, wire capability name and policy generation.
2. It submits `approval_request` with that ID, releases its model slot and waits.
3. `decide` compares capability and scope and removes the entry. A mismatch leaves it pending. An unknown, repeated or expired ID returns 409 with reason `no_pending_approval` from [approve_handler](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/server/handlers/mod.rs#L391-L450). An unknown task stays 404.
4. The worker alone writes `approval_resolved`, then the status, and only then redeems the grant.
5. `redeem` consumes the grant and compares the binding with the call that is about to run. A changed argument or policy denies it.

- **Expiry** is 600 seconds on a monotonic clock for the API, one constant `REMOTE_TTL`. A person may approve from a phone, and the wait costs little: the model slot is free (step 2), and the SSE keepalive holds the stream open. The TUI passes `None`. Headless runs decide at once from their flag.
- **After expiry** the call does not run, and the pulse ends with `Failed`, `approval_expired`. It does not go on, because a model that asks again would wait another 10 minutes for nobody. `plan_11_approval` uses a paused clock: a decision at 599 seconds runs the call once, and one at 600 seconds gets 409 and runs nothing.
- Interrupt, pulse end, a policy change and a closed controller revoke every entry. A missing controller denies: [request_tool_approval](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/tools/mod.rs#L43-L68) returns true today when no sender exists. **Prototype** returns false, and no existing test depended on the old value.
- A closed controller is a screen that went away. A closed API stream is not one, because `POST /v1/approve` still works. An approval that nobody answers expires.
- `--approve once` consumes itself on the first eligible call. `task` stays valid for that task and never covers repository credentials.
- **Worker gone.** Main already reports this as an `error` frame at [approve_handler](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/server/handlers/mod.rs#L432-L441), and P11 keeps it. If the decision cannot be delivered, the handler returns 409 with reason `approval_consumer_unavailable` and submits one `error` frame with that code, `recoverable: true` and the request ID. It is the only frame a handler submits. It goes through the task handle, which gives it a position. After the pulse has ended there is no frame, only the 409. `src/server/tests/approval.rs` lines 114 to 131 keep their assertions.
- **Repository scope.** P11 carries the one-use `Scope` of #493 inside `Binding`, and checks host, account, repository and operation again in `redeem`. Task-wide grants never cover it.
- **Production path (#466 C2, C4).** One test sends an admitted operation through the real registry and the real handler with a counted tool: one run for one approval, none after denial, repeat, cancel, expiry or a changed scope.

## 10. Commands and other effects (P12)

- One `supervise` function runs every child: streaming and one-shot commands, validation, hooks and Git. It starts a process group on Unix and a job on Windows.
- **Stop:** ask the group to stop, wait 5 seconds, force it, then wait up to 5 seconds for output. Today cancellation forces it at once and drops the readers at [run_streaming](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/command.rs#L225-L321).
- **Exit with an open pipe:** a descendant can hold the output pipe after the child exits. Wait 5 seconds, close the pipe and mark the result incomplete.
- Readers take 8 KiB chunks, keep the last bytes up to the cap and count the rest. They never wait for a display queue. Decode at the end, so a split character stays whole.
- A post-tool hook failure adds a notice. It never replaces the tool result (S6).
- **Blocking tools:** on timeout wait 5 more seconds for the thread. If it still runs, record `unknown`, end the pulse with `effect_unknown` and refuse the next pulse until it returns.

**Journal.** `<task>.run/effects` is an append-only file of JSON lines. The first line of a pulse is `{"open": pulse}`. Before a mutating tool runs, append and sync `{"call", "tool", "digest", "state": "dispatched"}`. Afterwards append `succeeded`, `failed` or `unknown`. Read-only tools are not recorded. `write_file`, `edit_file`, `apply_patch`, `rename_file`, `git_add`, `git_commit`, `run_command` and every MCP tool are mutating. On restart `dispatched` becomes `unknown`. Nothing is ever run again automatically. The checkpoint of a pulse empties the file.

No frames are written to disk. The checkpoint holds the reduced document and the journal holds what a restart must know. This replaces the frame segments in REF-03 P04 and P09, and it saves disk writes, in line with ADR-038.

## 11. Checkpoint, restart and numbering (P09)

**Prototype** · `src/runtime/task_run/checkpoint.rs`

```text
<state>/<task>.json                 summary for listings, unchanged format
<state>/<task>.run/lock             exclusive file lock
<state>/<task>.run/current          {"generation", "previous"}; its rename is the commit point
<state>/<task>.run/checkpoint-<20 digits>
<state>/<task>.run/effects
<state>/<task>.run/evidence/<uuid>
```

- `<task>.json` has four writers, so it cannot be the commit point REF-03 P09 proposed. The `.run` suffix keeps the folder out of [visit_state_files_in_dir](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/task_state/persist.rs#L72-L108).
- Commit at pulse end, after `finish`, outside every lock. Order: evidence, checkpoint file, folder sync, pointer, folder sync, then the summary.
- Two generations are kept. If the current one is damaged, load the previous one and show a degraded notice. A writer with a stale generation is refused.
- Durability is `Synced` on Linux and `Unverified` elsewhere. Never claim power-loss safety for the second.
- A failed commit keeps the run's outcome, shows a warning and does not offer resume.
- **Restart.** Load the checkpoint. If the journal has an open pulse, add it to history as failed, with its effects, and start at the next number. Clear `active_grants`.

| Surface | Task ID | Pulse | Model context |
| --- | --- | --- | --- |
| TUI, new | Generated | 1, then +1 | Continues |
| TUI, `/resume` | Restored | Checkpoint + 1 | Working set, as today |
| Headless | Generated, or restored by `--resume` | 1 or checkpoint + 1 | As today |
| API | From the request, or generated | 1 or checkpoint + 1 | Empty. History is not sent in v1 |

**Working set (#460).** A finished pulse does not prove that its working set was written. The checkpoint stores the working set's SHA-256 and pulse. `/resume`, `/compact` and `GET /v1/tasks/{id}/working-set` use one function, `load_working_set(dir, task) -> WorkingSetState`:

| State | When | `/resume` | API |
| --- | --- | --- | --- |
| `current` | File and checkpoint agree | Used | Record |
| `stale` | The file is valid and belongs to an earlier pulse | Used, with `Working set is from pulse 4 of 6` | Record with `state: "stale"` |
| `damaged` | It cannot be parsed | Previous generation if valid, otherwise an empty context, with one line that says so | `state: "damaged"`, no record |
| `missing` | No file | Empty context, one line | `state: "missing"` |

`state` is an optional field of `StateEnvelope` with a serde default. [write_working_set_sidecar](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/pulse.rs#L72-L84) returns `Result<(), PersistError>` and [commit_completed_turn](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/pulse.rs#L224-L280) no longer drops it. A failed write leaves the last valid file in place, because [write_bytes_safe](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/util.rs#L14-L47) syncs a temporary file and renames it. The user sees one warning for each failed commit. The run keeps its outcome and does not claim that it can be resumed.

An older task without a `.run` folder starts at the number of its stored pulses plus one. Its past outcomes show as unknown.

## 12. Remaining patches

Only the points REF-03 left open.

| Patch | Closed decision |
| --- | --- |
| P00 | [Pulse worker patch](https://github.com/aistar-au/vexcoder/commit/7e90e02ab3af3d242d9cc39484b76e88329d3c41) · §7.5 · [eight regressions and reference replay](../tests/fixtures/runtime_contract/P00.md) |
| P01 | Preserve the conversation-owned PulseLedger. Only the current pulse can use its accepted deliveries as edit proof. Test revocation and concurrent isolation under #500. |
| P02 | Remove the duplicate result write as part of P04 and require `plan_02_single_result`. |
| P06 | `build_task_context(config, task_id, profile)` replaces three constructors: [build_facade_runtime](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/facade.rs#L44-L79), [build_batch_runtime](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/batch_mode.rs#L457-L504) and the copy inside [run_batch](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/batch_mode.rs#L511-L630). Headless keeps HTTP hooks and undo off. All three discover the window |
| P05 | Also carries the boundary of 5.1 with both guards and the control, and 5.2, 5.3 and 5.4. The guards, the parser, `RoundFacts` and the evidence text are in the prototype |
| P08b | Persist numbered results under `<task>.run/evidence/` within 1 MiB per result and 16 MiB per task on disk. Keep the 4 MiB resident cap separate. Apply section 4.1 to missing reports and over-budget prompts. |
| P13 | Three reviews in the order REF-03 lists. The first covers the six existing operations with the argument lists in [git_ops.rs](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/tools/operator/git_ops.rs#L8-L91). Its results obey `result`. Use the selected registry and policy for every window, including `git_output` for paging (#467 D5). |
| P14 | Release keeps the task branch. [verify_released](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/worktree_lease/lifecycle.rs#L176-L202) requires that the original ref remain at the result OID after cleanup. Two items of #464 are added. `prune_owned(task)` removes a stale registration only when lease file, owner, path and common directory all match. Test that unrelated, locked and offline registrations survive. The lease stores `result_oid` and `integration_oid`, and the working set names both |
| P15 | Both stdio branches clear the environment and pass `PATH`, `HOME`, `USERPROFILE`, `SYSTEMROOT`, `TMPDIR`, `TEMP`, `TMP`, `LANG`, `LC_ALL` and the names configured for that server. At most 1 MiB per result |
| P16 | Only the refusing `admit` lands. No new sandbox dependency. Parallel tasks stay off, which also suits one model slot |
| P17 | As REF-03. Lookup order: environment, CLI account, then the old launcher account on macOS |
| P18 | Job name `tool-evidence-contract`. It runs the tests named for #455 E1 to E7 and E11 to E15 (section 16) and `run.sh prototype` until P04 lands. The Python validator moves to a requirements file with hashes: `jsonschema==4.26.0` and `rfc3339-validator==0.1.4`, as #455 asks. The job runs `dependency_direction_tests`, which finds forbidden imports in server tests that `make check-arch` misses (#465). Main already guards the all-zero base SHA and counts `*_tests.rs`. Making the job required needs a repository administrator |
| P19 | As REF-03, after P18, with the row key in 6.3. The upstream resize fix was not in a release when #449 was written, so test the locked version first. Needs a physical host |
| P20 | Extend the existing `tests/runtime_integration.rs` with child modules on the candidate. Add the [protocol matrix](REF-03-runtime-implementation.md#protocol-conformance-matrix), the ten-file budget run and the acceptance case of #495: one model request read by all three surfaces, two calls with equal output and different IDs, and a synthetic credential in an MCP diagnostic that reaches no output |
| P21 | Deferred. Discovery for the other three local servers, section 13 |

## 13. Deferred design: other local servers (P21)

Ask in this order with a 2 second limit each and stop at the first match. A match fixes the server kind for the process.

1. `GET /props` with `n_ctx > 0`: props server. Slots from `total_slots`.
2. `GET /api/v1/models` with `loaded_instances`: loaded-instances server. Window from the instance whose `id` is the configured model, slots from `config.parallel`. Never use `max_context_length`, which is the model's ceiling.
3. `GET /api/ps` with `models`: running-models server. Window from the entry whose `name` is the configured model. If it is not loaded, `POST /api/show` and use `serving_context_length` when present. Otherwise assume 4,096, the server's default below 23 GiB of video memory, and ask `/api/ps` again after the first response.
4. `GET /health` and `GET /v1/models` only: mlx-lm. Window 8,192 unless `VEX_CONTEXT_TOKENS` is set.

```rust
struct ModelLimits { window: u32, slots: usize, source: LimitSource, overflow: Overflow }
enum LimitSource { Props, LoadedInstance, RunningModel, Assumed }
enum Overflow { Refused, SilentCut, Unchecked, Unknown }
```

- **Running-models server.** Its compatible endpoints accept no window field and cut old messages without an error, so the budget and the truncation check in 4.1 are the only protection. When the window is 4,096, show one line at startup that names the server's own context setting. Using its native chat route to request a window is a separate proposal.
- **mlx-lm.** The cache grows with the prompt, and users report system crashes on Macs with long contexts. Never send more than `W`, whatever the model supports. Its messages use `reasoning` for reasoning text.
- **Test** `plan_21_discovery`: four recorded server fixtures, a model that is not loaded, a changed window and a server that answers nothing.

## 14. Upstream grounding

The naming gate excludes two project names and their links. For those, this table gives the revision and file, and the pull request body gives the links.

| Decision | Source |
| --- | --- |
| Refusal with `n_prompt_tokens` and `n_ctx`; reuse of the longest common prefix; `/props` fields | Props server at `b73db588ec6e54fec6a08850c596d951e0731901`: `tools/server/server-task.cpp` L1640-1648, `tools/server/server-context.cpp` L4416-4442 and L6100-6119 |
| Exact token counts exist at `/v1/chat/completions/input_tokens` and `/v1/messages/count_tokens`. Not used, because one more request per round costs more than the ratio | Same revision, `tools/server/server.cpp` L236-240 |
| Oldest messages are removed while system text and the last message stay | Running-models server at `4594b8afa0b82a8ba7eccb87d53c16a7a65ef0af`: `server/prompt.go` L32-90 |
| Default window 4,096 below 23 GiB of video memory; no window field in the compatible request; `serving_context_length` | Same revision, `server/routes.go` L2640-2648 and L1886-1901, and `type ChatCompletionRequest` L120-142 in the compatible API package |
| mlx-lm reports no window, checks no length and names the field `reasoning` | [server.py L1786-1796](https://github.com/ml-explore/mlx-lm/blob/bd0c171d51c5791b9640688ae23b915cf3fdf4b5/mlx_lm/server.py#L1786-L1796), [L1530-1538](https://github.com/ml-explore/mlx-lm/blob/bd0c171d51c5791b9640688ae23b915cf3fdf4b5/mlx_lm/server.py#L1530-L1538) |
| Long contexts can stop a Mac. Reports cover 24, 64 and 96 GB machines. The cause is under discussion and no limit was confirmed as merged | [mlx-lm issue 883](https://github.com/ml-explore/mlx-lm/issues/883) |
| A server picks its call parser by matching the chat template. Without a match no call is parsed | [mlx-lm issue 1293](https://github.com/ml-explore/mlx-lm/issues/1293) |
| Without a known template the server treats all output as answer text. A template that ends with the opening reasoning tag then sends reasoning with only the closing tag | Props server, issue 17832, maintainer comments |
| Clients should give tool execution errors to the model, so it can correct the call | [MCP 2025-11-25, tools, error handling](https://modelcontextprotocol.io/specification/2025-11-25/server/tools#error-handling) |
| Models use a way back to cut output. With a local 27B model, 26 of 35 runs asked for cut material 37 times, and 29 of those requests were for exact tool output. Runs that asked kept their direction more often (20 of 26 against 4 of 9). The authors call this exploratory | [Context compaction and task continuity](https://arxiv.org/pdf/2611.38421) |
| `Last-Event-ID` reports the last event a client received when it reconnects | [SSE specification](https://html.spec.whatwg.org/multipage/server-sent-events.html) |
| Loaded context differs from the model's ceiling | [Models endpoint](https://lmstudio.ai/docs/developer/rest/list) |
| Clearing old tool results on every turn lowered prefix reuse from 95.2% to 70.0% in one agent. Batched cuts keep most of it | [Residency Is Not Enough](https://arxiv.org/pdf/2612.11419) |
| Changing values in the system text and changing tools break prefix reuse | [Evaluation of prompt caching](https://arxiv.org/html/2601.06007v2). Its measurements use hosted models |
| Cache size is `2 × layers × KV heads × head size × bytes × tokens`. An 8B example needs 144 KiB per token: 1.1 GiB at 8,192 tokens, 2.3 GiB at 16,384 and 4.5 GiB at 32,768 | [Worked example](https://sebastianraschka.com/faq/docs/kv-cache-long-context-bottleneck.html). The first two values are computed from its figure |
| A standard mutex suits short state changes; an async one is for guards held across an await | [Tokio 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/mutex.rs#L24-L50), [forum answer](https://users.rust-lang.org/t/sync-mutex-in-async-program/66118) |
| Reserve before moving; weigh a queue by bytes | [reserve](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/mpsc/bounded.rs#L1087-L1125), [acquire_many_owned](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/semaphore.rs#L945) |
| Abort does not stop a blocking closure that has started | [JoinHandle::abort](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/runtime/task/join.rs#L201-L232) |
| An unanswered tool call breaks the next request | [Report in another agent SDK](https://github.com/strands-agents/sdk-python/issues/1069) |
| A descendant can hold the output pipe after its parent exits. Bound that wait | [Problem report](https://github.com/golang/go/issues/23019), [bounded-wait proposal](https://github.com/golang/go/issues/50436) |
| Folder sync after rename; no documented equivalent for folders on macOS | [Discussion of rename and sync](https://lwn.net/Articles/667800/), [developer forum thread](https://developer.apple.com/forums/thread/849633) |

## 15. Landing order

Follow the [implementation dependencies](REF-03-runtime-implementation.md#current-implementation-order) and the merge checklist in [PR #496](https://github.com/aistar-au/vexcoder/pull/496). Regression numbers group tests. A receipt belongs to the SHA that ran it. Repeat affected checks after integration. The specification can merge independently of implementation, followed by #505 on updated main.

| Order | Work | Required evidence |
| --- | --- | --- |
| 1 | Independent #500 and #502 prerequisites | Record deterministic read, isolation, pruning, fallback and recorded-response results before P03. Track model accuracy, performance, evidence completeness and permission to merge separately. Keep unmet criteria open. |
| 2 | **P03 on main after #496, #505 and deterministic checks** | [E1 and E11](#16-open-issues). Messages v1 and Chat Completions first. Require XML-style parameters, function JSON, tagged JSON, fragmentation and mixed-call negatives. Validate v1 requests, served schemas, emitted SSE and ordering. Reject `history_removed` on v1. Check the pinned #503 receipt dependency separately without requiring its port or issue closure. Merge P03 independently. |
| 3 | #503 integration | Use main containing #496, #505 and P03. Preserve ADR-055, the published v1 assets and recorded tests. Bind private admission observations to captured requests. Require deterministic suites, recorded replays, integrated checks and review before merge. Grade live accuracy separately in #510. After merge verify readback on main for each issue before closure. |
| 4 | P05 after #503 integration and deterministic readback for both issues. Then #490 identity and P04 with P02 and P10 | One parser and encoder per direction, one task writer, one reducer and bounded delivery. Require protocol parity, injected bypass failures and zero repeated effects. |
| 5 | P06 and P07 | Share initialization and consume the same accepted sequence. Port only the #494 projection. Verify exact capture equality and authorized output. |
| 6 | #493 scope, P11, P12, P08b durable storage and P09 | Version scoped approval separately, verify effect admission and restore one coherent checkpoint. |
| 7 | #492 lease state, P13, P14, P15 and P17 | Enforce Git, MCP and provider admission. Leave parallel mutation disabled. |
| 8 | P18 and P20 | Require all applicable [contract cases](#16-open-issues), ruleset evidence and an integrated execution. Keep outstanding host checks open. |
| Deferred | P19 after P18, P16 host qualification and P21 discovery | Keep independent host and discovery receipts. P16 refusal cases remain mandatory in P18. |

Use the [pinned PR evidence](REF-03-upstream.md#review-evidence) for source selection. Recheck conflicts and CI after every port. Keep `prototype.patch` as a test reference. Its unconnected worker paths and oversized test module preclude direct integration.

## 16. Open issues

[Issue snapshot](REF-03-upstream.md#issue-fingerprints) through 2026-12-26 00:28:39 UTC. See [later evidence](REF-03-upstream.md#integration-evidence) for #500 and #502. All rows are open except #462. Checked subitems and successful branch tests do not close an issue. The [implementation amendment](REF-03-runtime-implementation.md#current-implementation-order) applies to this table.

| Issue | Scope | Recorded evidence and remaining gate |
| --- | --- | --- |
| [#449](https://github.com/aistar-au/vexcoder/issues/449) | P19 after P18 | Scripted screen exists. Verify partial writes, resize, cursor, restore and physical scrollback against the locked implementation. |
| [#450](https://github.com/aistar-au/vexcoder/issues/450) | P03 to P11 and P18 | Track A-J below. Require all child evidence on the same integrated tree before closing. |
| [#451](https://github.com/aistar-au/vexcoder/issues/451) | P03 and P18 | A1-A10 recorded on #475 [5787642d](https://github.com/aistar-au/vexcoder/commit/5787642dd1903e504260276bb0e51ad56cd40455). Require 19 published v1 variants, 20 shape fixtures, four request variants and the ordered positive and negative corpora. |
| [#452](https://github.com/aistar-au/vexcoder/issues/452) | P03, P04, P05 and P18 | Validate native and written schemas before #490 correlation. #490 covers B10 on its branch. Complete B1-B9, including the ten B5 cases, resource authorization, explicit omissions, original timing and provider versus local identity. |
| [#453](https://github.com/aistar-au/vexcoder/issues/453) | P02 with P04 | Deduplicate by identity in both result arms. Two distinct calls with equal output survive. Reject conflicting replay. |
| [#454](https://github.com/aistar-au/vexcoder/issues/454) | P08 and P09 | #500 pages and #502 clearing cannot supply restart evidence. Retrieve line 39 by authorized reference or return an explicit denial without dispatch. |
| [#455](https://github.com/aistar-au/vexcoder/issues/455) | P03 and P18 | [Ruleset 29350156](https://github.com/aistar-au/vexcoder/rules/29350156) has ten baseline checks per the issue. E8-E10 need a failing control, passing PR and main runs, and proof the exact new check is required. |
| [#456](https://github.com/aistar-au/vexcoder/issues/456) | P03 and P18 | #477 [4caf9491](https://github.com/aistar-au/vexcoder/commit/4caf9491b651f835eda8d40228f8c55ff9e86bd2) covers F1-F6 and F8-F12. Keep F7 open for E11. Reject malformed envelopes, including gaps, before provider fallback. |
| [#457](https://github.com/aistar-au/vexcoder/issues/457) | P10 and E12 | Force queue saturation, stream error, passive disconnect and watch lag. Record delivery separately and never resubmit a pulse. |
| [#458](https://github.com/aistar-au/vexcoder/issues/458) | P07, P10 and E13 | Close the frontend before and after publication. Detect loss without changing the task result. |
| [#459](https://github.com/aistar-au/vexcoder/issues/459) | P11 and E14 | #476 [367ccaeb](https://github.com/aistar-au/vexcoder/commit/367ccaeb49aa549b27af9d42f89ee8cce82d93e7) covers I1-I7. HTTP 200 acknowledges submission only. Require 409 on closed receiver, zero execution and I8 CI evidence. |
| [#460](https://github.com/aistar-au/vexcoder/issues/460) | P09 and E15 | Retain #461 compaction coverage. Inject normal completion and restart failures, preserve the previous generation and disclose degraded recovery. |
| [#462](https://github.com/aistar-au/vexcoder/issues/462) | Closed, outside P18 | First-party Jiff work landed via #478 [21eb7415](https://github.com/aistar-au/vexcoder/commit/21eb7415f55937011a276b11de6e9d230c981f69) and OAuth removal via #482 [c643b6e3](https://github.com/aistar-au/vexcoder/commit/c643b6e3b6dda21c071d86c5cb4b14c3b90541a9). Check a future SDK graph under #472 separately. |
| [#463](https://github.com/aistar-au/vexcoder/issues/463) | P11 to P17 | Keep A-F independent. Require #469 verification last. The seven-tool registry covers only part of D. |
| [#464](https://github.com/aistar-au/vexcoder/issues/464) | P14 | A1-A4, A6 and A7 have receipts including #492. Verify stale ownership, result and integration OIDs and A5 isolation after #472. |
| [#465](https://github.com/aistar-au/vexcoder/issues/465) | P12, P13 and P18 | B1-B5 recorded. Reproduce the macOS handle warning with a named owner, enforce server-test imports and run B6 after #472. |
| [#466](https://github.com/aistar-au/vexcoder/issues/466) | P11, P15 and P17 | Require C2/C4 through the production registry with counted effects. Recheck C9 on the combined SHA. #493 preflight alone cannot grant authority. |
| [#467](https://github.com/aistar-au/vexcoder/issues/467) | P13 | D1-D5 require the operation inventory, permission classes, disposable bare remotes and failure readbacks. Enumerate remaining D2 operations including sparse checkout, submodules, bisect and LFS before closure. |
| [#468](https://github.com/aistar-au/vexcoder/issues/468) | P15 and P07 | Require E1-E5, authenticated discovery, explicit capability inventory, pagination and error fixtures, then one captured projection under #495. A gap in CLI support needs a separate dependency review. |
| [#469](https://github.com/aistar-au/vexcoder/issues/469) | P14 to P16 | Hold F1-F6 until #472 and A5. Require two isolated tasks, conflicting and disjoint changes, orchestrator-only integration and authorized disposable-host receipts. |
| [#472](https://github.com/aistar-au/vexcoder/issues/472) | P16 | No backend admitted here. Verify SDK graph, musl linking, compiler, telemetry, platform enforcement and the S5 owner decision. Linux and macOS may qualify independently. |
| [#474](https://github.com/aistar-au/vexcoder/issues/474) | P20 | Refresh the tracker from child receipts on the actual integration SHA. Preserve unresolved platform, provider and runtime gates. |
| [#484](https://github.com/aistar-au/vexcoder/issues/484) | P20 | Generator and portable publication remain proposals. Keep the tracked paths, raw URLs and file total current when adding, renaming or removing files. |
| [#485](https://github.com/aistar-au/vexcoder/issues/485) | P16 | W1-W3 establish restricted pipes. Keep agent PTY disabled until W4-W11 verify host identity, byte fidelity, containment and platform policy. |
| [#489](https://github.com/aistar-au/vexcoder/issues/489) | P20 | The checker recognizes 97 test files on main and 185 on [018020c9](https://github.com/aistar-au/vexcoder/commit/018020c9ca1361774ad9dfaf3c4badc6f0732176). Four still exceed 300 lines. Preserve discovery, count inline tests separately and require zero oversized files before tightening. |
| [#495](https://github.com/aistar-au/vexcoder/issues/495) | P03, P04, P05, P07 and P20 | One counted request, one ordered capture, SSE, TUI and JSONL equivalence, no replay effects. Separate executions remain diagnostic. |
| [#500](https://github.com/aistar-au/vexcoder/issues/500) | P01 and P08 | [Targeted reads](REF-03-runtime-implementation.md#targeted-reads-and-memory). Prove gap-free serialized bytes, concurrent pulse isolation, verified edits and the repeatable 16 GB comparison. Verify the tool budget separately at 4,096 and 8,192 before measuring. |
| [#502](https://github.com/aistar-au/vexcoder/issues/502) | P08 in memory only | [Clearing gates](REF-03-runtime-implementation.md#old-read-clearing). Storage marked checked with the combined regression at [018020c9](https://github.com/aistar-au/vexcoder/commit/018020c9ca1361774ad9dfaf3c4badc6f0732176). Seed 902 at [3ddbe334](https://github.com/aistar-au/vexcoder/commit/3ddbe33423fd601f41d318818776506120316515) cleared stale references but only five of six functions matched. Preserve the protected exchange test at [36aaa03e](https://github.com/aistar-au/vexcoder/commit/36aaa03e1ce166780ab81b8e8b8805d9ef39b271). The [first last_line repair](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8080456016) failed with 11 test failures. Seed 901 was interrupted and ungraded, then failed at five of six on a separate attempt. Preserve the [later regressions and grades](REF-03-upstream.md#integration-evidence). Complete the outstanding paired controls, repairs and both transports. Verify the integrated SHA independently of replay. |

The proposed `tool-evidence-contract` job for #455 must discover exactly one test per listed leaf name. Fail missing, duplicate, ignored, filtered or failed cases. E1 and E11 block work after P03 even before P18 makes the integrated check mandatory.

| Check | Test |
| --- | --- |
| E1 Schema and transport, E11 strict input | `runtime_schema_matches_types`, `served_envelope_matches_serialized_signals`, `plan_03_wire`, `plan_03_call_schemas` |
| E2 Typed results | `plan_05_evidence`, `plan_04_protocol_parity` |
| E3 One logical result | `plan_02_single_result`, `plan_04_replay` |
| E4 Context and cuts | `plan_08_budget` |
| E5 Equal views on three surfaces | `plan_07_three_views` |
| E6 Injection | `plan_00_no_downstream_parser`, `plan_05_single_egress`, `plan_05_visibility`, `plan_00_one_call_three_consumers`, `a_call_inside_a_tool_result_never_runs`, `a_broken_call_is_corrected_once_and_then_fails_the_pulse` |
| E7 Fixtures and diagnostics | `plan_18_contract` |
| E12 SSE delivery, E13 screen delivery | `plan_10_delivery` |
| E14 Approvals | `plan_11_approval` |
| E15 Working set | `plan_09_restart` |

## 17. Limits of this work

- The [earlier prototype](https://github.com/aistar-au/vexcoder/commit/0f51c8e39a4781797a98e37d281a9595b6a3c1f4) passed 885 library tests and 67 binary and integration tests on x86_64 Linux with Rust 1.97. Three existing tests changed: `local_summary.rs` (window 1,024 to 2,048), `local_endpoint_normalizes_tagged_text_tool_calls` (reads the request) and `normalise_qwen3_coder_tool_call_with_outer_wrapper` (no empty lines). One Git signing test was left out. It fails on unmodified main in the same container.
- P00 sent eight follow-up requests to a native server on one build and template. The first responses were scripted. On the P05 integration SHA run the ten-file case against a props server and record the reused and processed token counts it reports. On that same SHA record one real stream of a model that writes its calls as text.
- Not in the prototype: `loop_guard` ends (C2), the 16,384 ceiling (C8), the minimum window (C9), the shares for instructions and notes (C15), the ratio, the truncation check, streaming file reads, model slots, 5.3, the journal, the working-set states, `control`, `edit`, and the switch of the three surfaces.
- The [revised prototype](../tests/fixtures/runtime_contract/README.md#whole-suite) ran on macOS arm64. Its serial suite passed with one ignored probe. An earlier parallel run failed a log count. The rerun passed. Windows prototype, folder sync, job objects and process groups still need native receipts.
- Token counts use the bundled vocabulary. A model's own count can be higher, which the margin and the ratio cover.
