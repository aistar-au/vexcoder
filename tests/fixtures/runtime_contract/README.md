# Runtime contract receipts

[Specification](../../../TASKS/REF-04-runtime-contract.md) · Base [0b43a89fb604ffddbc7fa9fc10e69b5102245383](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383)

| File | Content |
| --- | --- |
| [P00.md](P00.md) | Seven review steps, pinned source links, controls and native replay commands |
| [results-p00.txt](results-p00.txt) | P00 failures, corrected results, process and model checks, mutation and replay outputs |
| `probes.patch` | Baseline observations. R2 holds an approval open. Only the baseline clears the stuck document before request two |
| `prototype.patch` | The same tests and a working version of the main decisions. A reference, not a merge candidate |
| `results-baseline.txt` | Output of the probes on main |
| `results-prototype.txt` | Output of the probes and the new unit tests on the prototype |
| `planted-parser.patch` | A second parser for the control. It avoids every word that the source test looks for |
| `run.sh` | Applies patches to a temporary worktree of the base and runs their tests |
| `SHA256SUMS` | Checksums that `run.sh` checks first |

## Recorded repairs in [#503](https://github.com/aistar-au/vexcoder/pull/503)

The [comparison](https://github.com/aistar-au/vexcoder/compare/7a32cae788525a2ab06333c0ff2b8523792e3e42...461f474200b04178b3215fc3b0cfc54a404b6e70) from [`7a32cae7`](https://github.com/aistar-au/vexcoder/commit/7a32cae788525a2ab06333c0ff2b8523792e3e42) to [`461f4742`](https://github.com/aistar-au/vexcoder/commit/461f474200b04178b3215fc3b0cfc54a404b6e70) covers 97 paths across 16 commits. The [argument tests](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/state/conversation/tools/arguments_tests.rs) account for the additional path since [`0d25d847`](https://github.com/aistar-au/vexcoder/commit/0d25d8477a26d3c122ae49d529899d9e4f571f42). Both v1 schemas and the Cargo inputs remain unchanged.

Verify the archived responses from the repository root before running the [replays](https://github.com/aistar-au/vexcoder/blob/461f474200b04178b3215fc3b0cfc54a404b6e70/src/server/tests/repairs/cases.rs).

```sh
git diff --shortstat 7a32cae7 461f4742
(cd tests/fixtures/runtime_contract/ingress && shasum -a 256 -c SHA256SUMS)
cargo test --locked --lib server::tests::repairs
```

[The merge criteria at `89190a32`](https://github.com/aistar-au/vexcoder/blob/89190a32cbfd6a65a94658bd3c355cf2cb6808b0/TASKS/REF-03-runtime-implementation.md#current-implementation-order) require scripted checks, recorded replays, integrated CI and review. [#500](https://github.com/aistar-au/vexcoder/issues/500) tracks the separate 240-row benchmark.

## Run

Needs Git, Bash, `shasum`, Rust 1.91 or later and the base commit in the local clone. Each run adds a temporary worktree and removes it at the end.

```bash
git fetch origin main
CARGO_TARGET_DIR="$PWD/target/contract-baseline" tests/fixtures/runtime_contract/run.sh baseline
CARGO_TARGET_DIR="$PWD/target/contract-prototype" tests/fixtures/runtime_contract/run.sh prototype
CARGO_TARGET_DIR="$PWD/target/contract-prototype" tests/fixtures/runtime_contract/run.sh control
git fetch --no-tags origin 7e90e02ab3af3d242d9cc39484b76e88329d3c41
CARGO_TARGET_DIR="$PWD/target/contract-prototype" tests/fixtures/runtime_contract/run.sh p00
```

Success ends with `baseline receipt matches`, `prototype receipt matches` `control passed` or `P00 passed on the prototype`. Random call IDs are masked and token counts are rounded.

Only `p00` requires the extra fetch. It overlays the three test files from the pinned pulse worker on the prototype. Its three constructed results need `evidence: None` and `duration_ms: None`. The assertions stay unchanged. The runner requires exactly eight passes. Native replay is opt-in on the implementation. See [P00](P00.md#repeat-on-the-implementation).

## Prompt size per request

Ten rounds, each reading one 400-line file, then an answer. The model is a scripted local HTTP server. The output limit is 1,024 tokens, system text 749 and tools 1,555. Counts vary by a few tokens between runs.

| Request | History on main | Unchanged start of the history | Over 8,192 | Over 4,096 |
| ---: | ---: | ---: | --- | --- |
| 1 | 14 | 0 | No | No |
| 2 | 984 | 14 | No | Yes |
| 3 | 1,954 | 984 | No | Yes |
| 4 | 2,922 | 1,954 | No | Yes |
| 5 | 3,890 | 2,922 | No | Yes |
| 6 | 4,858 | 3,890 | No | Yes |
| 7 | 5,826 | 4,858 | Yes | Yes |
| 8 | 6,782 | 0 | Yes | Yes |
| 9 | 6,780 | 0 | Yes | Yes |
| 10 | 6,780 | 0 | Yes | Yes |
| 11 | 6,782 | 0 | Yes | Yes |

"Unchanged start" counts the messages after the system text that equal the previous request, from the first one. A local server can reuse only that part. The receipt adds the rest over all requests as `prompt_tokens_to_process`. It is an estimate from the request bodies. No server measured it.

## What the model can read again

`contract_probe_recall.rs`, window 4,096:

| Probe | main | Prototype |
| --- | --- | --- |
| Line 39 of a 40-line search result, asked for after six file reads | In 0 of 9 requests | In the request after `read_file result:1 offset 39 limit 1` |
| The first file read again after a cut, same call | Loop-guard text | Content |
| The same with another `limit` | `No changes since last read` | Content |
| Seven file reads by a model that writes its calls as text, largest history | 6,600 tokens | 1,800 tokens |
| MCP tool error | `Tool outcome ToolError` | `unknown column: price` |
| MCP result of 20,004 bytes | `[content omitted]` | 20,004 bytes, then cut to the budget |

Calls written as text:

| Call | main | Prototype |
| --- | --- | --- |
| Complete, in one part | Runs | Runs |
| Complete, streamed in six parts | Lost. The run completes | Runs |
| Quoted in a code block | Runs, and the quotation disappears from the answer | Stays text |
| Broken JSON | Disappears. The run completes | One correction, then the pulse goes on or fails with `tool_call_in_text` |
| Followed by a native call in the same answer | Both run | Only the native one runs |

## One boundary

`plan_00_no_downstream_parser` reads the source. `plan_00_one_call_three_consumers` sends one call in seven forms and two protocols and compares what the API, headless output and the screen show. The final answer quotes another call in a code block, and the file that is read holds one too.

| Check | main | Prototype |
| --- | --- | --- |
| Lines outside the ingress that know a provider format | 18 in three files | 0 |
| API result equal to the native form | 0 of 13 | 13 of 13 |
| Headless result equal | 11 of 13 | 13 of 13 |
| Screen equal | 9 of 13 | 13 of 13 |
| Calls that run, for one call sent | 5, or 7 when it is sent in both ways | 1 |
| With a planted parser that avoids the searched words | | The source test passes and the behavior test fails |

On main the extra calls come from the quotation in the answer, which runs until a loop guard stops it. The behavior test fails there on its first form.

## Process memory

`footprint_probe` is ignored by default because its numbers depend on the host. One debug build on x86_64 Linux:

| Step | Resident memory |
| --- | ---: |
| Load the token vocabulary | +29,208 KiB |
| Build the search index of this repository | +10,524 KiB |
| Whole test process afterwards | 52,708 KiB |

```bash
cargo test --lib footprint_probe -- --ignored --nocapture
```

## Whole suite

Revised `prototype.patch` on macOS arm64, Rust 1.93.1, before adding the separate eight-test overlay

- [x] Apply the reference patch to the pinned base. Run `cargo test --locked --all-targets --no-fail-fast -- --test-threads=1`. 886 library and 67 other tests passed. Only `footprint_probe` was ignored. The same command without `-- --test-threads=1` passed on the revised patch.
- [ ] Investigate a parallel failure in [test_emit_log_value_writes_single_ndjson_record_per_line](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/api/logging.rs#L282-L304). One run saw six lines where two were expected. The single test and the full serial run passed. Shared logging is a possible cause. A subsequent run with the default thread count passed. The cause remains unconfirmed.

[Earlier prototype](https://github.com/aistar-au/vexcoder/commit/0f51c8e39a4781797a98e37d281a9595b6a3c1f4), `cargo test --locked --tests` on x86_64 Linux with Rust 1.97

885 library tests and 67 binary and integration tests passed. None failed. One memory probe is ignored by default.

- Three existing tests changed. `src/state/conversation/tests/history/local_summary.rs` used a window of 1,024 tokens, which cannot hold the system text and tools, and now uses 2,048. `local_endpoint_normalizes_tagged_text_tool_calls` reads the request instead of the stored history. `normalise_qwen3_coder_tool_call_with_outer_wrapper` expects no empty lines around the call.
- `operator_respects_configured_signing` was skipped. It fails on the unmodified base in the same container, so it says nothing about the prototype.
- `cargo clippy --all-targets -- -D warnings` fails on the prototype, mainly for code that is not called yet. It is a reference and not a merge candidate.
