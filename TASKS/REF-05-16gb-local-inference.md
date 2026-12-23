# Local inference on a 16 GB host

**Proposed for [#495](https://github.com/aistar-au/vexcoder/issues/495)** · Amends [the runtime contract](REF-04-runtime-contract.md) · [Patch plan](REF-03-runtime-implementation.md)

Source links are pinned to [0b43a89fb604ffddbc7fa9fc10e69b5102245383](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383). Contract sections refer to REF-04 at [34653600674ab74b950e0e006300710dc1881bac](https://github.com/aistar-au/vexcoder/blob/34653600674ab74b950e0e006300710dc1881bac/TASKS/REF-04-runtime-contract.md). The props server is pinned to `b73db588ec6e54fec6a08850c596d951e0731901`.

REF-04 covers hosts with 16 to 32 GB. This file sets the smaller target: one host with 16 GB that runs the model server, Vexcoder, an editor and the project's builds, with no internet inference. It wins over REF-04 only for the rows in section 2. Everything else in REF-04 stands. 16 GB is the floor. On larger hosts Vexcoder scales up by itself, as section 3.4 describes.

- **Source**: read at the pin. **Run**: executed for this review. **Report**: stated by users or maintainers upstream. **Planning value**: chosen here and not measured.
- No model was run for this file. Section 8 lists the receipts that are still needed.

## 1. Audit result

The direction of REF-04 holds: one ingress, one owner per task, a fixed prompt start and rare cuts. The props server claims in its section 14 match the pinned source. Seven gaps matter on a 16 GB host.

| ID | Gap | Evidence | Closed by |
| --- | --- | --- | --- |
| G1 | The server's own defaults are too large for this host. It keeps up to 8,192 MiB of old prompts in host memory and opens four slots. REF-04 budgets only the Vexcoder process | **Source** · `common/common.h` L688, `tools/server/server.cpp` L156-160 | Section 3 |
| G2 | REF-04 4.7 takes `total_slots` permits. With automatic slots the cache is one shared pool and each slot reports the whole pool as its window. Four full requests need four times the memory that exists, so the server pauses and recomputes them. `/props` does not say that the pool is shared | **Source** · the context source L467-471, `tools/server/server-context.cpp` L5109 and L6101-6140 | 2, D1 |
| G3 | `reasoning_budget = 0` sends no field, and the server's default is no limit. REF-04 5 then drops the reasoning, so a round can spend its whole output on text nobody sees and end as `empty_answer`. A positive value is sent as a number in `reasoning_effort`, where the server expects text and ignores it | **Source** · [create_stream](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L680-L686), `tools/server/server-common.cpp` L1708-1709 and L1740-1751, `common/arg.cpp` L3946 | 2, D2 |
| G4 | Both local profiles stop at a closing code fence. The server reports that stop as a normal end, so an answer is cut after its first code block and the run reports success. A call written as text that writes a Markdown file is cut in the same way | **Source** · [local-balanced.toml](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/models/local-balanced.toml#L6), [local-tagged.toml](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/models/local-tagged.toml#L6), `tools/server/server-task.cpp` L385 and L467 | 2, D3 |
| G5 | At 8,192 tokens an answer has at most 2,048. A `write_file` call that is longer is cut, and the pulse fails at once, with no chance to send a smaller one | **Source** · [incomplete reply with calls](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/send_message.rs#L407-L416) | 2, D4 |
| G6 | `http://[::1]:8080` is treated as an internet endpoint. The URL library returns the host with brackets, so neither the text comparison nor the address parser accepts it. None of the local rules would apply | **Run** · `url` 2 returns `"[::1]"` and parsing it fails · [is_local_endpoint_url](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/util.rs#L69-L99) | 2, D5 |
| G7 | REF-04 4.1 reads the refused prompt's numbers from the body, but main turns the body into a message and keeps at most 300 characters. REF-04 4.1 and 13 also disagree on `VEX_CONTEXT_TOKENS` when the server reports no window | **Source** · [map_api_status_error](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L963-L1039) | 2, D6 and D7 |

**What a smaller Vexcoder ceiling can and cannot do.** The server allocates its cache for the full window when it loads the model (its cache source, L263-264). C8 and `VEX_CONTEXT_TOKENS` limit prompt processing time. They free no memory. Memory is decided by the server's start options, so section 3 sets those.

## 2. Decisions

D1, D5, D6 and D7 are corrections. **D2, D3, D4 and D8 change what users see. D8 also changes C8 above 16 GB. They extend the 20 choices of REF-04 section 3. They are proposed.** Merging this file accepts them. If the owner rejects one, delete its row and its test. No other row depends on it.

| ID | Decision | Replaces | Patch | Test |
| --- | --- | --- | --- | --- |
| D1 | `ModelSlots` always has one permit, whatever `total_slots` says. It is released before an approval wait, as in REF-04 | 4.7, number of permits | P06 | `plan_06_one_model_request` |
| D2 | Local requests always state the reasoning limit from the profile. 0 means none. Section 5 has the fields | Nothing. New | P08a | `plan_08_reasoning_limit` |
| D3 | `stop_sequences = []` in both local profiles. The setting stays for users who add their own | Nothing. New | P08a | `plan_08_local_profiles` |
| D4 | A call cut by the output limit does not run. The model is told once per pulse and may send a smaller one. A second one ends the pulse with `incomplete_response`. Local endpoints only | 7.3, row "Incomplete reply with calls" | P08a | `plan_08_cut_call` |
| D5 | `is_local_endpoint_url` matches on `Url::host()` and not on `host_str()`. IPv6 loopback, link-local and unique-local addresses become local | Nothing. New | P08a | `plan_08_ipv6_loopback` |
| D6 | A refused prompt is a typed error, `ContextExceeded`, read from the whole body | 4.1, "Overflow answer", how it is read | P08a | `plan_08_budget` |
| D7 | `VEX_CONTEXT_TOKENS` is the window when the server reports none. When the server reports one, the smaller wins | 4.1, "Unknown window" | P08a | `plan_08_budget` |
| D8 | Without `VEX_CONTEXT_TOKENS`, the ceiling follows the memory of the host: 16,384 at 16 GB, 32,768 from 24 GB, 65,536 from 48 GB. Section 3.4 | C8, the fixed default ceiling | P08a | `plan_08_host_scale` |

**Unchanged, checked for this host**

- At 16 GB the default ceiling stays 16,384 (C8) and the minimum 2,048 (C9). A lower ceiling frees no memory.
- The local read timeout stays [600 seconds](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/net/http_client.rs#L6). It counts silence and not total time. Chat-compat requests already ask for progress events, which end the silence during a long prompt.
- Exact token count routes stay unused. The ratio corrects itself from the first response.
- No quantized cache, disk cache or context shift is required or assumed.
- Non-local endpoints keep their present behavior and get no new work.

## 3. Memory plan

### 3.1 Whole host

| Part | GiB | Basis |
| --- | ---: | --- |
| System, editor, browser and builds | 5.0 | Planning value |
| Vexcoder | 0.25 | Planning value. Section 6 checks it |
| Model server | 10.75 | The rest |

The model server's share holds weights, cache and compute buffers. With 0.75 GiB planned for buffers:

`largest weights = 10.75 - 0.75 - cache`

The cache takes `2 x layers x KV heads x head size x bytes x tokens`. REF-04 section 14 gives 144 KiB per token for one 8B example at 16 bits. Use the value the server logs at start for any other model.

| Window | Cache at 144 KiB per token | Largest weights file | Fits |
| ---: | ---: | ---: | --- |
| 4,096 | 0.56 GiB | 9.4 GiB | Only when a larger model is worth the short window |
| **8,192** | 1.13 GiB | 8.8 GiB | **Default.** 7B to 14B at about 4 bits |
| 16,384 | 2.25 GiB | 7.7 GiB | 7B to 8B at about 4 to 6 bits |
| 32,768 | 4.50 GiB | 5.5 GiB | Not recommended. Vexcoder uses 16,384 of it unless told otherwise |

On Macs the graphics processor may use only part of the memory. Reports put it at about 75 percent, and one 16 GB machine reported 11.8 GB. The 10.75 GiB share stays below that. Do not raise the system limit to fit a larger model.

### 3.2 Server start options

Vexcoder does not start the server. `docs/src/quick-start.md` gets a section "16 GB hosts" with these options:

```text
--parallel 1 --ctx-size 8192 --cache-ram 0 --jinja
```

| Option | Why | Without it |
| --- | --- | --- |
| `--parallel 1` | One slot and one full window. Vexcoder sends one request at a time (D1) | Four slots |
| `--ctx-size 8192` | Fixes the cache size | The model's training window, which may be reduced to fit |
| `--cache-ram 0` | Turns off the copy of old prompts in host memory. The slot still reuses the start of its last prompt, and that is the reuse REF-04 4.2 relies on | Up to 8,192 MiB. Before a fix merged on July 7, 2026, one entry could exceed even that |
| `--jinja` | The server needs the model's template to read native calls. On by default at the pin. Older builds need it | REF-04 5.2 reads written calls instead |

The cost of `--cache-ram 0`: two tasks that take turns process their prompts again. That is accepted, because one task at a time is the normal case here.

### 3.3 Startup check

Add `total_slots: u32` to `LocalServerProps` and `ServerInfo` in [mod.rs](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L25-L62) with a serde default of 0. After discovery, `startup_notes(&ServerInfo, &ModelBudget) -> Vec<String>` in `model_budget.rs` returns these lines. Each surface shows them once: the TUI as a notice, headless and API on stderr. None stops the run.

| Condition | Line |
| --- | --- |
| Always, local | `Context: 8192 tokens, 6656 for the prompt, 1024 for the answer.` |
| `total_slots > 1` | `The model server has 4 slots. Vexcoder uses one. On a 16 GB host start it with --parallel 1.` |
| No window reported and no setting | `The model server reports no context size. Using 4096. Set VEX_CONTEXT_TOKENS to the size it was started with.` |
| Reported window above the ceiling, no setting | `The model server has 32768 tokens. Using 16384. A smaller --ctx-size frees memory.` |
| Reported window below half the ceiling, server on this host, 22 GiB or more | `This host has 31 GiB. The model server may have room for --ctx-size 32768.` |
| Host memory below 14 GiB | `This host has 7 GiB. Vexcoder is tuned for 16 GB or more.` |

`--cache-ram` is not visible in `/props`, so only the document covers it.

### 3.4 Scaling up from the floor (D8)

At startup Vexcoder reads the memory of the host once and picks the ceiling. The user sets nothing. The effective window is the smaller of this ceiling and the window the server reports, so a larger host never sends more than the server accepts.

| Host | Memory read | Ceiling | Kept for the rest | Suggested `--ctx-size` | Largest weights at that size |
| ---: | --- | ---: | ---: | ---: | ---: |
| **16 GB, the floor** | Below 22 GiB, or unknown | 16,384 | 5 GiB | 8,192 | 8.8 GiB |
| 24 GB | 22 to 44 GiB | 32,768 | 6 GiB | 32,768 | 12.5 GiB |
| 32 GB | 22 to 44 GiB | 32,768 | 8 GiB | 32,768 | 18.5 GiB |
| 48 GB | 44 GiB or more | 65,536 | 12 GiB | 65,536 | 26.0 GiB |
| 64 GB or more | 44 GiB or more | 65,536 | 16 GiB | 65,536 | 38.0 GiB |

The weights use the formula and the example cache of 3.1, with 0.25 GiB for Vexcoder. All limits here are planning values. The model server's share stays at or below 75 percent of the host in every row.

**Follows by itself** from the window, with no further setting:

| Part | At 8,192 | At 16,384 | At 32,768 and above |
| --- | --- | --- | --- |
| Prompt, output and cut size | Section 4 | Section 4 | Section 4 |
| One tool result | 704 to 832 | 1,408 to 1,792 | 2,048, the maximum |
| Advertised tools and system text | Six tools, short text | All, full text | All, full text |
| Project instructions and notes | One eighth of the prompt | Same | Same |

**Does not follow**

- The server's own window. Vexcoder does not start or restart the server. It prints the suggestion of 3.3, and the user changes `--ctx-size`.
- Parallel requests. One permit at every size (D1), because memory for a second window is better spent on the first.
- The process limits of REF-04 4.6.

**Rules**

1. `VEX_CONTEXT_TOKENS` always replaces the ceiling, up or down. Above 65,536 it is the only way.
2. Use the host's memory only when the model endpoint is loopback. For any other address, private networks included, the ceiling is 16,384, because the memory belongs to another machine.
3. Read memory with `sysinfo` 0.38.4 (MIT), `default-features = false`, feature `system`. It is already in `Cargo.lock` through `human-panic`, so it adds a direct dependency and no new package. Declare it in `[workspace.dependencies]` and inherit it. Use the container's limit when it is lower.
4. Read it once per process. Nothing changes size during a task because free memory changed, since a new window or tool set would lose the reused prompt start.

`plan_08_host_scale` passes memory values as arguments and covers: every row, unknown memory, a private network address on a 64 GB host, a server window below the ceiling, and a setting above and below it.

## 4. Budget module

This replaces `src/runtime/model_budget.rs` in the prototype, which has no ceiling, host scale, minimum, ratio or typed refusal. **Run**: it compiles as shown and its tests pass for the values in this section. The tests move with it.

```rust
pub(crate) const ASSUMED_WINDOW: usize = 4_096;
pub(crate) const MINIMUM_WINDOW: usize = 2_048;
pub(crate) const COMPACT_WINDOW: usize = 8_192;
/// The floor of the scale: hosts with 16 GB, and servers on another machine.
pub(crate) const BASE_CEILING: usize = 16_384;

/// Default ceiling for a model server on this host. `total_mib` is 0 when it is unknown.
pub(crate) fn host_ceiling(total_mib: u64) -> usize {
    match total_mib / 1024 {
        0..22 => BASE_CEILING,
        22..44 => 32_768,
        _ => 65_536,
    }
}

/// Physical memory, or the container's limit when that is lower.
pub(crate) fn host_memory_mib() -> u64 {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let physical = system.total_memory();
    let limit = system.cgroup_limits().map_or(physical, |c| c.total_memory);
    let bytes = if limit == 0 {
        physical
    } else {
        physical.min(limit)
    };
    bytes / (1024 * 1024)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModelBudget {
    pub window: usize,
    pub output: usize,
    pub prompt: usize,
    pub after_cut: usize,
    pub result: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowTooSmall(pub usize);

impl ModelBudget {
    /// `reported` is 0 when the server names no window. `setting` is `VEX_CONTEXT_TOKENS`.
    /// `ceiling` is `host_ceiling`, or `BASE_CEILING` when the server is not on this host.
    pub(crate) fn resolve(
        reported: usize,
        setting: Option<usize>,
        ceiling: usize,
        requested_output: usize,
    ) -> Result<Self, WindowTooSmall> {
        let window = match reported {
            0 => setting.unwrap_or(ASSUMED_WINDOW),
            known => known.min(setting.unwrap_or(ceiling)),
        };
        if window < MINIMUM_WINDOW {
            return Err(WindowTooSmall(window));
        }
        let output = requested_output.min(window / 4).max(256);
        let prompt = window - output - window / 16;
        Ok(Self {
            window,
            output,
            prompt,
            after_cut: prompt * 7 / 10,
            result: (prompt / 8).clamp(256, 2_048),
        })
    }

    pub(crate) fn compact(&self) -> bool {
        self.window <= COMPACT_WINDOW
    }
}

/// Model tokens per locally counted token. It only grows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TokenRatio(f32);

impl Default for TokenRatio {
    fn default() -> Self {
        Self(1.0)
    }
}

impl TokenRatio {
    pub(crate) fn observe(&mut self, reported: usize, counted: usize) {
        if reported > 0 && counted > 0 {
            self.0 = (reported as f32 / counted as f32)
                .max(self.0)
                .clamp(1.0, 2.0);
        }
    }

    pub(crate) fn apply(self, counted: usize) -> usize {
        (counted as f32 * self.0).ceil() as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct ContextExceeded {
    pub n_prompt_tokens: usize,
    pub n_ctx: usize,
}

impl ContextExceeded {
    /// Reads the whole body, before it is shortened for display.
    pub(crate) fn from_body(body: &str) -> Option<Self> {
        let root: serde_json::Value = serde_json::from_str(body).ok()?;
        let error = root.get("error")?;
        if error.get("type")?.as_str()? != "exceed_context_size_error" {
            return None;
        }
        serde_json::from_value(error.clone()).ok()
    }
}
```

`requested_output` is `VEX_MAX_TOKENS` or the profile's `max_tokens`. The built-in local default is [1,024](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/types/model_profile.rs#L39-L42). The shipped local profiles say 4,096. REF-04's table shows only the second case:

| Window | Requested | Output | Prompt | After a cut | One result |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 2,048 | 1,024 | 512 | 1,408 | 985 | 256 |
| 4,096 | 1,024 | 1,024 | 2,816 | 1,971 | 352 |
| 8,192 | 1,024 | 1,024 | 6,656 | 4,659 | 832 |
| 8,192 | 4,096 | 2,048 | 5,632 | 3,942 | 704 |
| 16,384 | 1,024 | 1,024 | 14,336 | 10,035 | 1,792 |
| 16,384 | 4,096 | 4,096 | 11,264 | 7,884 | 1,408 |
| 32,768 | 4,096 | 4,096 | 26,624 | 18,636 | 2,048 |
| 65,536 | 4,096 | 4,096 | 57,344 | 40,140 | 2,048 |

**Where each value lives**

| Value | Owner | Changes |
| --- | --- | --- |
| Reported window, slots | `ApiClient::server_info` | Discovery, a refused prompt |
| Ceiling | `ApiClient`, set in its constructor | Never |
| `ModelBudget` | Computed by `ApiClient::budget()`. Not stored | With the window |
| Tool set and system text | `ApiClient`, chosen with `budget().compact()` | Only when the window crosses 8,192 |
| `TokenRatio` | `ConversationManager`, one per task | After each response with usage. Reset when the model name changes |
| Token count of a message | Beside the message in `ConversationManager` | When a cut rewrites that message |

**Refused prompt.** In [map_api_status_error](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L963-L1039) call `ContextExceeded::from_body(body)` before the text check. On a match return `anyhow::Error::new(exceeded).context(message)`, which needs `Display` and `Error` on the type. The worker asks `error.downcast_ref::<ContextExceeded>()`, then in this order:

1. Set the reported window to `n_ctx`. Call `ratio.observe(n_prompt_tokens, counted)`.
2. Resolve the budget again. `WindowTooSmall` ends the pulse with `context_too_small`.
3. Run `fit_history` with a forced cut, even if the new count seems to fit.
4. Send once more. A second refusal ends the pulse with `context_too_small` and both numbers.

[is_context_overflow](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L1041-L1048) stays for local servers that send no numbers. They get one forced cut and one more attempt. Non-local endpoints keep the present three-step retry.

## 5. Request fields for local endpoints

All of this is in [create_stream](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/client/mod.rs#L600-L826). `n` is the profile's `reasoning_budget`, limited to `output / 2` so an answer always has room.

| Field | Chat-compat | Messages-v1 |
| --- | --- | --- |
| Output limit | `max_tokens`: `budget.output` | Same |
| Reasoning limit (D2) | `reasoning_budget_tokens: n` | `thinking: {"type": "enabled", "budget_tokens": n}` |
| Usage | `stream_options: {"include_usage": true}` | Always sent by the server |
| Prompt reuse | `cache_prompt: true`, as today | On by default |
| Progress and timings | As today | Not requested |
| `reasoning_effort` | No longer sent | Never sent |

- `n = 0` is sent. At the pin the server then ends reasoning at once. A template without reasoning tags ignores the field.
- A server that does not know these fields may ignore them. Then REF-04 5 still drops the reasoning, and `empty_answer` names the profile setting.
- Add `reasoning_budget_tokens` to the names that [logging.rs](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/logging.rs#L90-L100) reports. It is a number and holds no content.

**Cut call (D4).** The condition is: local endpoint, stop reason `length` or `max_tokens` as `RoundFacts` reports it, and at least one call in the round. Other incomplete reasons still fail at once.

1. Store the assistant text of the round, or `[tool call cut at the output limit]` when there is none. Do not store the partial call.
2. Add one user message: `Your tool call was cut at 1024 tokens and did not run. Send a smaller one. Use edit_file, or write the file in parts.` The number is `budget.output`.
3. Finish the started call in the document as an error with the text `Cut at the output limit. Not run.`
4. Ask again. The round counts toward the round limit. This allowance is separate from the one for a broken written call (C17).

## 6. Vexcoder's own memory

REF-04 4.6 limits each holder. This adds one check of the total: peak resident memory of a release build stays at or below 256 MiB for the ten-file run of REF-04 4.2, with this repository as the workspace. That is a planning value. Record the measured number in the P08a pull request and lower the limit to twice that number, never raise it without a decision.

- Load the token vocabulary (about 29 MiB in the REF-04 receipts) once, through [default_encoder](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/token_count.rs#L17-L19).
- Build the search index on the first `codebase_search` call and not at startup when the budget is compact. That tool is not advertised at or below 8,192 tokens (C5). The calls to move are in [facade.rs](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/app/facade.rs#L49) and [batch_mode.rs](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/batch_mode.rs#L471) with [its copy](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/batch_mode.rs#L545).
- Vexcoder does not limit the memory of commands it runs. The 5 GiB share covers them. Capture stays capped at [50 KiB](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/state/conversation/tools/config.rs#L1).

## 7. P08a as commits

One pull request, seven commits, in this order. Each compiles and passes the gate. P00 lands first. Names marked * come from the prototype.

| # | Files | Do | Done when |
| ---: | --- | --- | --- |
| 1 | `src/util.rs`, `models/local-*.toml` | D5 and D3 | `plan_08_ipv6_loopback`: `http://[::1]:8080/v1`, `http://[fe80::1]:8080` and `http://[fd00::1]:8080` are local, `http://[2001:db8::1]:8080` is not. `plan_08_local_profiles`: both files load with no stop text |
| 2 | `src/runtime/model_budget.rs`, `src/runtime.rs`, `src/config.rs`, `src/config/load/`, `Cargo.toml` | Sections 3.4 and 4, `context_tokens` and `VEX_CONTEXT_TOKENS` (2,048 or more, else a configuration error) | The unit tests of section 4 and `plan_08_host_scale` pass |
| 3 | `src/api/client/mod.rs`, `src/api/client/tools.rs`, `src/api/logging.rs` | `budget()`*, `advertised_for_local`*, `COMPACT_SYSTEM_PROMPT`*, section 5 fields, `ContextExceeded`, `total_slots` | `plan_08_reasoning_limit` reads the JSON body for 0, 512 and 4,096 in both protocols. A non-local body is the same bytes as before |
| 4 | `src/runtime/context.rs`, `src/app/facade.rs`, `src/batch_mode.rs` | Discovery before the first request on all three surfaces, startup notes, index on first use | One `/props` request per process and surface. The API uses the reported window (S4) |
| 5 | `src/state/conversation/results.rs`*, `state.rs`, `history.rs` | `ResultStore`*, `local_result`*, `request_messages`* | Result cases of REF-04 4.9 |
| 6 | `history.rs`, `send_message.rs` | `fit_history`* with the ratio, `CutNote`*, forced cut, refused prompt, D4, nudge answers (S2). Local calls to the old pruning, condensing and compaction go away | `plan_08_budget`, `plan_08_cut_call`, ten-file run: no request over the window |
| 7 | `src/tools/operator/file_ops.rs`, `docs/src/configuration.md`, `docs/src/quick-start.md`, ADR-047 amendment | Reads through a 64 KiB buffer, documents, section 3.2 | A 300 MiB file read at line 5 adds less than 2 MiB. File map updated |

Change these parts of the prototype while porting:

- `fit_history` compares plain counts. Use `ratio.apply(total)` in every comparison.
- `fit_history` counts every message again for each request. Keep the count beside the message.
- `budget()` passes `max_tokens` through `resolve_max_tokens`, which applies the old three-quarter rule. For local endpoints pass the requested value directly.
- Mock streams return before the body is built, so a test with a mock cannot check fields. Use the scripted HTTP server of `contract_probe_budget.rs`.

**`plan_08_cut_call`.** The server sends half of a `write_file` call and stops with the length reason. Assert: no file, one correction, and the second request holds no partial call. Then a complete smaller call runs once. In the second case the server cuts twice: the pulse fails with `incomplete_response` and no file exists. Both protocols.

**`plan_06_one_model_request`.** The server reports four slots. Two API tasks start together. Assert: never two open model requests, both finish, and a task that waits for approval does not hold the permit.

## 8. Receipts from a real 16 GB host

These need hardware and a model, so an implementer cannot replace them with a mock. P08a does not merge without rows 1 to 4. This is the run that REF-04 section 17 already asks for, with the options of 3.2.

| # | Run | Record | Pass |
| ---: | --- | --- | --- |
| 1 | Ten-file case at 8,192 | `timings.cache_n` and `timings.prompt_n` for each request | No refusal. Between cuts, `prompt_n` is below 1,500 |
| 2 | Same run | Peak resident memory of Vexcoder and of the server, swap use before and after | Vexcoder within section 6. No growth in swap |
| 3 | A reasoning model with `reasoning_budget = 0` | Generated tokens and visible text of three answers | No `empty_answer` |
| 4 | An answer with two code blocks, `local-balanced` | The answer | Both blocks are complete |
| 5 | Row 1 with the server's default options | Same as rows 1 and 2 | None. It shows what 3.2 saves |

The limit of 1,500 in row 1 is a planning value: one result of at most 832 tokens, the call and the template text. Use a model with ordinary attention for it. A model with sliding-window or recurrent layers can reuse a changed prompt only from a server checkpoint, so record such a model separately.

Row 1 on a host with 32 GB or more checks D8. It is wanted, and it does not block P08a.

Write to each receipt: machine, system version, server revision, model file with size and SHA-256, full start command, and Vexcoder commit. If row 1 or 2 fails, change the window in 3.2 first and not the formulas in section 4.

## 9. Sources

Links to the props server stay in the pull request body, because the naming gate excludes that project's name.

| Claim | Source | Kind |
| --- | --- | --- |
| Four slots and a shared pool when the number is automatic | `tools/server/server.cpp` L156-160 and upstream issue 17989 | Source, report |
| A shared pool gives every slot the whole window | `n_ctx_seq` in the context source, L467-471 | Source |
| 8,192 MiB of host memory for old prompts, and it is optional | `common/common.h` L688, `common/arg.cpp` L1759-1767 | Source |
| That limit was not strict before July 7, 2026 | Upstream pull request 25070 | Report |
| The cache is allocated for the whole window at load | The cache source, L263-264 | Source |
| Reasoning limit per request, both protocols | `tools/server/server-common.cpp` L1740-1751, `tools/server/server-chat.cpp` L660-666 | Source |
| A text field with a number in it falls back to its default | `tools/server/server-common.h` L46-58 | Source |
| A stop text ends with the normal reason | `tools/server/server-task.cpp` L385 and L467 | Source |
| Refusal is HTTP 400 with both numbers under `error` | `tools/server/server-common.cpp` L133-136, `tools/server/server-task.cpp` L1640-1648 | Source |
| Graphics memory is about 75 percent of a Mac's memory, 11.8 GB on one 16 GB machine | User guides. The system vendor publishes no figure | Report |
