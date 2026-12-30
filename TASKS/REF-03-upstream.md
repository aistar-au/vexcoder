# Runtime decisions and upstream evidence

[Revision ledger](#revision-ledger) | [Wire control](#wire-control) | [Recorded trials](#recorded-trials) | [Benchmark protocol](#benchmark-protocol)

Sources for local servers, context size and delivery were added in [REF-04 section 14](REF-04-runtime-contract.md#14-upstream-grounding).

[Patch checklist](REF-03-runtime-implementation.md) · [Baseline](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383) · [Candidate revisions and experiments](../tests/fixtures/runtime_audit/README.md)

## Coverage

| Review step | Evidence and limits |
| --- | --- |
| Account for all Rust sources | [304 paths](../tests/fixtures/runtime_spec/production.tsv) at the baseline. 204 production, build, shared type and launcher files. 100 test or support files. The [source index](../tests/fixtures/runtime_spec/source-index.zip) contains two UTF-8 tables. Look up any definition by path, owner and first/last line in `functions.tsv`. Append `#Lfirst-Llast` to its baseline blob URL. |
| Check calls in both directions | [113 selected compiler pairs](../tests/fixtures/runtime_spec/calls.tsv) and 24,203 filtered pairs in `mir.tsv`. Search the caller, then its callee and trait implementations in the function index. Counts refer to emitted call sites. A call site can execute many times or never run. The main checklist links the exact source definitions, including alternative modes. |
| Check lexical coverage | Tree-sitter 0.25.2 with the Rust grammar 0.24.0 indexed 1,824 functions and signatures. The parse buffer used an equal-width alias for `&raw` immediately before `)` or `[`. Source bytes supplied names and ranges. No parse errors remained. Exclusions cover test directories, test files and support, marked test items, the mock client and test-only lazy handle. Conditional branches may overlap. Macro expansions and dynamic dispatch require separate inspection. |
| Check resolved usage | [103 direct declarations](../tests/fixtures/runtime_spec/dependencies.tsv) across the root workspace, 96 ordinary and seven development. Compare declared features, host resolution and package revision with [the manifest](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/Cargo.toml#L1-L106) and [lockfile](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/Cargo.lock#L1-L12). The separate [launcher workspace](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/packaging/macos/Cargo.toml#L1-L18) uses `anyhow = "1"`. File markers and `name::` counts scan whole source text, including inline tests. Zero matches cannot justify removal. Missing revisions mean unavailable metadata. |
| Establish portability | [Release matrix](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/.github/workflows/release.yml#L80-L104) covers both Linux musl targets, both macOS targets and x86_64 Windows MSVC and GNU. The recorded compiler evidence covers the default library and CLI on arm64 macOS only. Review the launcher and inactive host branches by source. Require native P16 and P19 receipts separately. |

- [ ] Use the [remote checkout procedure](../tests/fixtures/runtime_audit/README.md#3-reproduce-from-the-remote). Check the new bundle before running its Python file. Use `git ls-tree` on the baseline for file inventory. Run the three Cargo commands below in a disposable feature checkout of that exact revision with the locked crates available. Compare ranges and calls using the recorded Rust 1.93.1 toolchain. Compiler printing varies across releases.

```bash
(cd tests/fixtures/runtime_spec && shasum -a 256 -c SHA256SUMS)
python3 tests/fixtures/runtime_spec/verify.py audit
git ls-tree -r --name-only 0b43a89fb604ffddbc7fa9fc10e69b5102245383 | grep '\.rs$'
```

```bash
cargo metadata --format-version 1 --locked --offline --filter-platform aarch64-apple-darwin
cargo rustc --locked --offline --lib -- --emit=mir
cargo rustc --locked --offline --bin vex -- --emit=mir
```

- [ ] Inspect `target/debug/deps/*.mir` for assignments with a return edge. Group closures with their parent. Omit paths containing host details, adapter noise and overlong names. Treat the stored tables as a navigation aid. Source inspection and the specific experiments below establish findings.
- [ ] Retain every production path outside the named changes. Keep bootstrap, configuration precedence, workspace discovery, init, doctor, local hook installation, help, skills, search and indexing, clipboard and presentation helpers under their current owners. Apply P05 to output, P08 to model input and P12–P16 to task-initiated execution, including calls from these modules. Keep build, packaging and release code separate from runtime authority.
- [ ] Keep Rust 1.91 and the root workspace dependency declarations. Use the [existing runtime imports](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/tokio.rs#L1-L25) for Tokio additions including semaphore permits and joins. Reuse the existing cancellation dependency. For P15 retain #493’s [workspace sha2 requirement](https://github.com/aistar-au/vexcoder/blob/57bb514eaa8082db57e4f6e7d466f9d84d2aa36a/Cargo.toml#L74-L77) and [inheritance](https://github.com/aistar-au/vexcoder/blob/57bb514eaa8082db57e4f6e7d466f9d84d2aa36a/Cargo.toml#L322-L327), version 0.11.3 with default features off. The [baseline lockfile](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/Cargo.lock#L4479-L4485) already includes this version transitively. No additional production crate is proposed for P01–P15 or P17–P20. P16 has a separate admission decision. Preserve the dependency checks, license rule and locked builds. Keep parser tooling outside the shipped graph.

Source links for crates use the revision and relative path in each downloaded crate’s `.cargo_vcs_info.json`. Documentation and forum links explain API contracts and tradeoffs. Fixes below supply specific regression cases. A merged upstream change alone establishes neither its presence in a locked package nor a local test result. Numeric bounds, patch order and the scoped API version are proposed project choices.

## Ownership

- [ ] **P01, P02, P04**. Follow [Tokio’s shared-state guidance](https://tokio.rs/tokio/tutorial/shared-state) and the [resource ownership discussion](https://users.rust-lang.org/t/sharing-a-resource-through-arc-mutex-or-mpsc-and-oneshot-channels/101521). Use the existing task worker for sequencing and a short synchronous lock for in-memory transitions. A global mutex still lets separate tasks see the same ledger. A second actor would need another queue, cancellation protocol and ordering rule. Check the [anchor and completion controls](../tests/fixtures/runtime_audit/results.txt#L15-L32).
- [ ] **P06, P07**. A single worker owns effects. Pass immutable frames to existing modes in process. [RFC 9110 §9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2) restricts automatic retries of non-idempotent requests. An internal POST for each view introduces repeat submission and listener availability concerns. The [two-execution control](../tests/fixtures/runtime_audit/results.txt#L80-L84) establishes why matching answers alone cannot close #495.
- [ ] **P18, P20**. Preserve the existing suite. [Nextest filter expressions](https://nexte.st/docs/filtersets/) select tests. Check the full list for unique, enabled names first. Record absent-test rejection independently. A successful text merge only proves patch application. Repeat the full checks on the combined tree.

## Wire

- [ ] **P03**. [RFC 8259 §4](https://www.rfc-editor.org/rfc/rfc8259.html#section-4) describes inconsistent handling of duplicate member names. [Value deserialization · 1.0.157](https://github.com/serde-rs/json/blob/fb0e0849a5f39efdf2847519d762fd130ec9f290/src/value/de.rs#L130-L145) inserts into a map, losing occurrence counts. Reject duplicates recursively during parsing. The ordered `pulse`, `seq`, `frame_id` and parent rules belong to the [local protocol](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/src/runtime/json_handoff.rs#L26-L50). JSON and SSE cannot enforce those transitions.
- [ ] **P03, P11, P18**. Apply [RFC 3339 §5.6](https://www.rfc-editor.org/rfc/rfc3339.html#section-5.6) through [Draft 2020-12 format assertion](https://json-schema.org/draft/2020-12/json-schema-validation#section-7.2), [Rust validation options · 0.65.0](https://github.com/Stranger6667/jsonschema/blob/37f9b146aef84fc790b8482a0d24fbeadfe12933/crates/jsonschema/src/options.rs#L441-L462) and [Python format checking](https://python-jsonschema.readthedocs.io/en/stable/validate/#validating-formats). Compare [default results](../tests/fixtures/runtime_audit/schemas.txt) with [explicit validation](../tests/fixtures/runtime_spec/format-control.txt). The [upstream schema correction](https://github.com/Stranger6667/jsonschema/commit/2e4746258f7b68c0feae28495f3cf5e40f5e21ef) concerns schema builds. Check data instances separately. A strict v1 reader rejects the candidate scope field. Use an independently identified v2 for repository decisions.
- [ ] **P07**. Retain newline-delimited CLI output. [RFC 7464 §2](https://www.rfc-editor.org/rfc/rfc7464.html#section-2) uses record separators. Switching formats would change existing consumer framing. Compare parsed records and a separate byte fixture.

## Privacy

- [ ] **P05**. [RFC 9457 §5](https://www.rfc-editor.org/rfc/rfc9457.html#section-5) describes the disclosure risk in error details. Classify fields before splitting a stream, and project diagnostics from an allowlist. Pattern matching after serialization misses data split over chunks. Apply this design to public results and telemetry even where the project uses a different error format.
- [ ] **P05, P15**. [RFC 9110 §15.4](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.4) allows method-preserving redirects. The [client default](https://docs.rs/reqwest/latest/reqwest/redirect/struct.Policy.html) follows redirects. Use [Policy::none · 0.13.2](https://github.com/seanmonstar/reqwest/blob/ad83b63824385a4e5758d263db707549bbe59ba7/src/redirect.rs#L46-L63) through [ClientBuilder::redirect · 0.13.2](https://github.com/seanmonstar/reqwest/blob/ad83b63824385a4e5758d263db707549bbe59ba7/src/async_impl/client.rs#L1371-L1384). An origin check on the first URL alone cannot authorize a second destination.
- [ ] **P17**. [CWE-214](https://cwe.mitre.org/data/definitions/214.html) covers process arguments carrying sensitive information. Shell quoting preserves a value in the script argument. Resolve the secret at the consuming CLI. [Entry lookup · 3.6.3](https://github.com/hwchen/keyring-rs/blob/315cbdf6c6a9153d8c9f88b56568f29862d3e39d/src/lib.rs#L417-L434) and [lookup errors · 3.6.3](https://github.com/hwchen/keyring-rs/blob/315cbdf6c6a9153d8c9f88b56568f29862d3e39d/src/error.rs#L28-L43) distinguish a missing entry from inaccessible storage. Only a confirmed miss qualifies for a compatibility lookup. Synthetic tests must also cover storage denial.

## Delivery

- [ ] **P06, P10**. Use [bounded send · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/mpsc/bounded.rs#L785-L830), [reservation · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/mpsc/bounded.rs#L1109-L1125) and [permit handoff · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/mpsc/bounded.rs#L1712-L1732). Losing a cancellation race can drop the value passed to `send`. Acquire capacity first. Exercise cancellation while queued and receiver closure with outstanding permits. See [the cancellation discussion](https://github.com/tokio-rs/tokio/pull/5947), [documentation correction](https://github.com/tokio-rs/tokio/commit/0fe24fcffaa98cea639f9e3b38c9c4e93305fa0d), [receiver wakeup review](https://github.com/tokio-rs/tokio/pull/8260#pullrequestreview-4663679338) and [correction](https://github.com/tokio-rs/tokio/commit/dac81bf8c8de0a3e35f1626643674ba9faf9569c).
- [ ] **P10**. Use [try_send · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/mpsc/bounded.rs#L924-L938) for bounded observers and optional updates. [broadcast receive · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/broadcast.rs#L1478-L1514) can report lag. Refresh authorized state after missed notifications. The [channel lifetime discussion](https://users.rust-lang.org/t/tokio-channel-not-working/104783) motivates a fixture that drops the last sender and waits for shutdown.
- [ ] **P07, P10**. Preserve [Event data and JSON encoding · 0.8.8](https://github.com/tokio-rs/axum/blob/d07863f97d2649c414d2cdd162d1a10750e29a25/axum/src/response/sse.rs#L224-L271). Give already serialized JSON to `data` once. Include CR, LF, escaped quotes and split UTF-8 in the corpus after the [multiline review](https://github.com/tokio-rs/axum/pull/2992) and [framing correction](https://github.com/tokio-rs/axum/commit/04fee944adc7a11c9b5e474de662c9aaefea0742). [EventSource last-event-ID](https://html.spec.whatwg.org/multipage/server-sent-events.html#the-last-event-id-header) describes reconnection. An ID in the JSON body conveys no delivery acknowledgment or POST replay authority.

## Storage

- [ ] **P08**. [File metadata](https://doc.rust-lang.org/std/fs/struct.Metadata.html#method.modified) exposes modification time. A writer can [set it explicitly](https://doc.rust-lang.org/std/fs/struct.File.html#method.set_modified). The [same-metadata probe](../tests/fixtures/runtime_spec/baseline.txt#L12-L16) makes a length and time cache unsafe as an edit precondition. Use authorized current content. Retain the bounded working excerpt separately from authorized evidence.
- [ ] **P09**. Use [NamedTempFile persistence · 3.27.0](https://github.com/Stebalien/tempfile/blob/5c8fa12eb584931b4f1bccfde87eb72fbfa7dc61/src/file/mod.rs#L729-L782) in the destination directory. [Rename](https://doc.rust-lang.org/std/fs/fn.rename.html) is a one-path operation. [File sync](https://doc.rust-lang.org/std/fs/struct.File.html#method.sync_all) and [directory sync on Linux](https://man7.org/linux/man-pages/man2/fsync.2.html) have different scope. The [replacement discussion](https://users.rust-lang.org/t/how-to-write-replace-files-atomically/42821) examines interruption windows. Publish the generation pointer last. Independent sidecar replacements can leave a mixed generation. On a host without verified directory durability report uncertain durability and preserve the previous generation.

## Approval

- [ ] **P11**. [oneshot reply · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/oneshot.rs#L590-L642) consumes the sender. Success alone cannot prove the receiver executed a call. Compare the live binding again at dispatch and consume once there. The [helper results](../tests/fixtures/runtime_spec/baseline.txt#L7-L20) justify independent missing-sender and repeated-scope fixtures. Keep transport delivery, authorization and actual execution as distinct states.
- [ ] **P11, P15**. [RFC 9700 §2.3](https://www.rfc-editor.org/rfc/rfc9700.html#section-2.3) recommends restricting token privileges. Apply that principle locally with task, repository, account and operation equality. The local binding is a project rule. A token lookup or registry entry alone supplies no approval.

## Process

- [ ] **P06, P12**. [CancellationToken · 0.7.18](https://github.com/tokio-rs/tokio/blob/9cc02cc88d083113cd9889a74b382e39e430e180/tokio-util/src/sync/cancellation_token.rs#L185-L210) signals cooperating work. [JoinHandle abort · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/runtime/task/join.rs#L201-L232) cannot interrupt a started [blocking closure · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/task/blocking.rs#L198-L227). [Runtime guidance](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html) explains shutdown waits. Retain ownership through cancellation and report uncertain effects before retry.
- [ ] **P12**. Use [explicit child environment · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/process/mod.rs#L506-L531) and [child wait · 1.54.1](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/process/mod.rs#L1353-L1408). Drop any taken stdin explicitly. Test a child waiting for EOF and both pipes filling before exit. The [shutdown discussion](https://github.com/tokio-rs/tokio/pull/8619) and [stdin correction](https://github.com/tokio-rs/tokio/commit/0271c4b410c385830195a5559c413c2c1960d465) illustrate why dropping a writer and awaiting a process need separate assertions. Parent exit alone leaves descendants unaccounted for.

## Git

- [ ] **P13**. [Diff exit codes](https://git-scm.com/docs/git-diff#Documentation/git-diff.txt---exit-code) and [ancestry queries](https://git-scm.com/docs/git-merge-base#Documentation/git-merge-base.txt---is-ancestor) attach different meanings to status 1. Use native porcelain and byte-preserving path handling. A blanket success or failure conversion loses those distinctions. Pin operations to explicit working directories, revisions and typed arguments.
- [ ] **P14**. [Linked worktree refs](https://git-scm.com/docs/git-worktree#_refs) include shared names. A different path cannot isolate updates to those refs. Use [expected old values](https://git-scm.com/docs/git-update-ref) on ref changes plus task ownership checks around lease mutations. Exercise [failed branch creation cleanup](https://github.com/git/git/commit/da2211be7461762a47b67449cc3a518b8942ec84) and [relative path repair](https://github.com/git/git/commit/e6df1ee2c13405ef7077256fef49424f69d61125). Keep uncertain leases for inspection. Avoid broad prune during task release.

## Provider

- [ ] **P03, P08, P15**. [JSON-RPC request IDs](https://www.jsonrpc.org/specification#request_object) correlate a request and response. [MCP tool results](https://modelcontextprotocol.io/specification/2025-11-25/server/tools#structured-content) can include structured content and text. Keep both under one task-local call ID with explicit error state. Deduplication by rendered text would collapse distinct calls. Follow [pagination links](https://docs.github.com/en/rest/using-the-rest-api/using-pagination-in-the-rest-api) within the P15 cap and approved origin.
- [ ] **P12, P15**. Keep [MCP stdio framing](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) separate from diagnostics and honor [shutdown order](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle#shutdown). Compare [graceful shutdown · 3.13.0](https://github.com/modelcontextprotocol/rust-sdk/blob/c0bce99bd8ac5b0f2b7cebe5fb35d4b66bde357a/crates/rmcp/src/transport/child_process.rs#L98-L136) with [spawn and close · 3.13.0](https://github.com/modelcontextprotocol/rust-sdk/blob/c0bce99bd8ac5b0f2b7cebe5fb35d4b66bde357a/crates/rmcp/src/transport/child_process.rs#L189-L239). Include a direct server and a wrapper with descendants. See [graceful signal discussion](https://github.com/modelcontextprotocol/rust-sdk/pull/1379), [signal change](https://github.com/modelcontextprotocol/rust-sdk/commit/b166e815c57fc3f0f28d01e936f6bf6286d7d517), [wrapper review](https://github.com/modelcontextprotocol/rust-sdk/pull/1653#pullrequestreview-6351661408) and [launcher correction](https://github.com/modelcontextprotocol/rust-sdk/commit/14e9d6dc4fc21ab3a6eae5cd96415538c45d226a). Keep containment and host qualification outside the transport.

## Isolation

- [ ] **P16**. The [pinned V1 transport table](https://github.com/microsoft/mxc/blob/d666552e8d88074f337ac522973341221f5f15cb/docs/api-reference/rust/v1/api.md#L16-L39) distinguishes inherited streams, pipes and PTY. Evaluate [live pipes](https://github.com/microsoft/mxc/blob/d666552e8d88074f337ac522973341221f5f15cb/docs/api-reference/rust/v1/api.md#L257-L264) first. [Tool discovery](https://github.com/microsoft/mxc/blob/d666552e8d88074f337ac522973341221f5f15cb/docs/api-reference/rust/v1/api.md#L75-L87) can add writable paths. Supply a minimal environment, inspect the effective grant list and reject extra writes. Check [job membership and breakaway](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects) with a real descendant. Preserve the Windows agent PTY restriction. The upstream API describes possibilities, with local support still unverified.

## Display

- [ ] **P19**. Keep the locked Ratatui 0.30.2 and [core 0.1.2 source tree](https://github.com/ratatui/ratatui/tree/e665c36cb14752a61cd777fbd06dbef8474f2add/ratatui-core). Inspect `inline.rs:109 insert_before`, `resize.rs:23 resize` and `render.rs:189 try_draw`. Track insertion separately from drawing. [Horizontal shrink report](https://github.com/ratatui/ratatui/issues/2666), [maintainer review](https://github.com/ratatui/ratatui/pull/2670#pullrequestreview-5003121855) and [resize change](https://github.com/ratatui/ratatui/commit/b45e20c16291a9369affb7d963cda7f2ed97d701) supply the width-only regression case. Compare the pinned code with a candidate containing that change before a separate dependency update. A custom rendering engine would require another lifecycle and cursor owner.
- [ ] **P19**. Use [extended graphemes · 1.13.2](https://github.com/unicode-rs/unicode-segmentation/blob/d446fa8f0089b10fb1f971a452e7ccd995646f7a/src/lib.rs#L89-L107) and the locked width implementation. [UAX #29](https://www.unicode.org/reports/tr29/) defines segmentation and [UAX #11](https://www.unicode.org/reports/tr11/) describes width ambiguity. Keep grapheme fixtures and host measurements distinct. A buffer test cannot establish native scrollback behavior.

## Experimental evidence

[Back to implementation](REF-03-runtime-implementation.md#current-implementation-order) | [Review inputs](REF-03-runtime-implementation.md#review-inputs)

### Rust schema dependencies

Use [main’s lockfile](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/Cargo.lock) for P03 and the [read review lockfile](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/Cargo.lock) for the separate comparison. Both pin the four versions below. Recheck them on each new base. The upstream links identify the exact implementation of each operation.

| Crate | Source | Consequence for P03 |
| --- | --- | --- |
| `serde 1.0.228` | [a866b336](https://github.com/serde-rs/serde/blob/a866b336f14aa57a07f0d0be9f8762746e64ecb4/serde_core/src/de/mod.rs#L1837-L1860) | In `Visitor::visit_map` use `MapAccess` to check decoded keys before insertion. Recurse through maps and sequences. |
| `serde_json 1.0.157` | [fb0e0849](https://github.com/serde-rs/json/blob/fb0e0849a5f39efdf2847519d762fd130ec9f290/src/value/de.rs#L121-L144) | A repeated member can overwrite the first value. Require duplicate detection before converting strict input into `Value`, including escaped spellings of the same key. |
| `schemars 1.2.2` | [ed618631](https://github.com/GREsau/schemars/blob/ed6186319d5ebf1959a03f558df375d2bb5c44a6/schemars/src/generate.rs#L178-L186) | `for_serialize` selects the output contract. Test deserialization and HTTP admission independently. |
| `jsonschema 0.65.0` | [37f9b146](https://github.com/Stranger6667/jsonschema/blob/37f9b146aef84fc790b8482a0d24fbeadfe12933/crates/jsonschema/src/options.rs#L449-L461) | Enable `should_validate_formats(true)` and require a rejected invalid date before processing the corpus. |

### Archived SSE validation

[Producer 5aed2b81](https://github.com/aistar-au/vexcoder/blob/018020c9ca1361774ad9dfaf3c4badc6f0732176/tests/fixtures/runtime_contract/inference/live/README.md#L5-L15) recorded two local API captures. Each contains 333 decoded envelopes from four model requests and three tool calls. Under [0b43a89f](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383) each capture fails on 81 argument deltas, seven status updates, three starts and three completions. Under [018020c9](https://github.com/aistar-au/vexcoder/commit/018020c9ca1361774ad9dfaf3c4badc6f0732176) both captures pass all 333 schema checks. These counts measure schema compatibility only. Use the [separate wire control](#wire-control) for pruning and dates. Test raw SSE framing, duplicate keys and event order independently.

Run from the repository root in the strict Python environment below. Keep the archived bytes unchanged. Require zero v1 schema errors on newly emitted integration captures. Mapping identifiers inside the verifier invalidates the result.

```python
import json, subprocess
from collections import Counter
from jsonschema import Draft202012Validator, FormatChecker

def load(pin, path):
    return json.loads(subprocess.check_output(["git", "show", pin + ":" + path]))

main, candidate = "0b43a89fb604ffddbc7fa9fc10e69b5102245383", "018020c9ca1361774ad9dfaf3c4badc6f0732176"
failed = Counter(tool_call_arguments_delta=81, tool_call_status_updated=7,
                 tool_call_started=3, tool_call_completed=3)
for pin, expected in [(main, failed), (candidate, Counter())]:
    reader = Draft202012Validator(load(pin, "schemas/runtime_envelope_v1.json"),
                                  format_checker=FormatChecker())
    for protocol in ("chat", "messages"):
        path = f"tests/fixtures/runtime_contract/inference/live/{protocol}.record.json"
        frames = [row["event"] for row in load(candidate, path)["events"]]
        errors = Counter(f["signal"]["type"] for f in frames if not reader.is_valid(f))
        assert len(frames) == 333 and errors == expected, (pin, protocol, errors)
        print(pin[:8], protocol, sum(errors.values()), len(frames))
```


**Recheck at [3ddbe334](https://github.com/aistar-au/vexcoder/commit/3ddbe33423fd601f41d318818776506120316515).** Replacing the candidate SHA in the probe above reproduced zero schema errors in both sets of 333 events. The main reader still rejected 94 in each set. The producer remains [5aed2b81](https://github.com/aistar-au/vexcoder/commit/5aed2b817ad3b54b9c7b9b0e9b0a85e145722c71). The #502 change does not resolve P03. The [plan at adf3470f](https://github.com/aistar-au/vexcoder/commit/adf3470f8f1a134dc955e77e2376da29946cacfe) passed the local reference audit for 304 Rust paths, 318 pinned ranges and 20 numbered fixtures. With the #502 and schema audit updates the same verifier checked 336 pinned ranges. The documentation branch passed `make check-git-drift` with seven control tests.

**Reproduction checks.** The two strict date controls passed with the versions below. Verified 237 entries in four fixture manifests at [018020c9](https://github.com/aistar-au/vexcoder/commit/018020c9ca1361774ad9dfaf3c4badc6f0732176). The separate [ingress manifest](https://github.com/aistar-au/vexcoder/blob/36aaa03e1ce166780ab81b8e8b8805d9ef39b271/tests/fixtures/runtime_contract/ingress/SHA256SUMS#L1-L19) contributes another 19 entries. All 256 checksums passed at `36aaa03e`. The fixture subtrees are identical at [3ddbe334](https://github.com/aistar-au/vexcoder/commit/3ddbe33423fd601f41d318818776506120316515). The documentation workflow checks passed for 512 tracked paths, 66 ADR files and 30 runner selections.

**Ordering and content at [5aed2b81](https://github.com/aistar-au/vexcoder/commit/5aed2b817ad3b54b9c7b9b0e9b0a85e145722c71).** Each capture contains one task and one pulse with contiguous positions 1–333, bounded by `pulse_start` and `pulse_end`. Both contain four `thinking` block starts. Require zero such blocks on the corrected public stream under P05. Schema validity alone permits these blocks.

**Request routing.** All four recorded POSTs per model API returned HTTP 200. Each Messages request starts with a user message. Each Chat request starts with system and user messages. Verify tool arguments and result pairing independently of HTTP status.

### Native tool call round trips

At [5aed2b81](https://github.com/aistar-au/vexcoder/commit/5aed2b817ad3b54b9c7b9b0e9b0a85e145722c71) all six calls in the two captures match the tool schema and arguments on the next request. All six results reference the preceding call within that request. **Zero of six preserve the inbound provider ID.** Both adapters use the runtime ID for both halves of each outbound pair. HTTP 200 therefore proves neither ID preservation nor v1 compatibility.

Run the following after [archived SSE validation](#archived-sse-validation). This offline control reads only the recorded single-line data format. Keep the historical inequality assertion. On new captures require the original provider ID on the request pair and a separate v1-compatible runtime ID in the accepted stream. Validate both mappings before dispatching a subsequent round.

```python
# Execute after the archived SSE validation block.
for protocol in ("chat", "messages"):
    log = load(candidate, f"tests/fixtures/runtime_contract/inference/live/{protocol}.record.json")
    req = log["requests"]
    events = [row["event"] for row in log["events"]]
    starts = [f for f in events if f["signal"]["type"] == "tool_call_started"]
    assert len(starts) == 3 and len(req) == 4
    for i, start in enumerate(starts):
        signal = start["signal"]
        local_id = signal["tool_call_id"]
        related = [f for f in events if f.get("parent_frame_id") == start["frame_id"]
                   and f["signal"].get("tool_call_id") == local_id]
        args = json.loads("".join(f["signal"]["delta"] for f in related
                                  if f["signal"]["type"] == "tool_call_arguments_delta"))
        assert sum(f["signal"]["type"] == "tool_call_completed" for f in related) == 1
        follow = req[i + 1]["request"]
        assistant, result = follow["messages"][-2:]
        # The archived provider responses contain one JSON value per data line.
        data = [json.loads(line[6:]) for line in req[i]["response"].splitlines()
                if line.startswith("data: {")]
        if protocol == "chat":
            ids = [t["id"] for d in data for choice in d.get("choices", [])
                   for t in choice.get("delta", {}).get("tool_calls", []) if t.get("id")]
            call, = assistant["tool_calls"]
            assert result["role"] == "tool" and result["tool_call_id"] == call["id"]
            name = call["function"]["name"]
            assert json.loads(call["function"]["arguments"]) == args
            schema, = [t["function"]["parameters"] for t in follow["tools"]
                       if t["function"]["name"] == name]
        else:
            ids = [d["content_block"]["id"] for d in data
                   if d.get("content_block", {}).get("type") == "tool_use"]
            call, = [p for p in assistant["content"] if p["type"] == "tool_use"]
            answer, = [p for p in result["content"] if p["type"] == "tool_result"]
            assert result["role"] == "user" and answer["tool_use_id"] == call["id"]
            name = call["name"]
            assert call["input"] == args
            schema, = [t["input_schema"] for t in follow["tools"] if t["name"] == name]
        assert assistant["role"] == "assistant" and name == signal["tool_name"]
        Draft202012Validator(schema).validate(args)
        assert len(ids) == 1 and ids[0] != call["id"] == local_id
        print(protocol, i + 1, name, "paired with runtime ID")
```

### Replay corpus and block lifecycle

The [December 25 replay report](https://github.com/aistar-au/vexcoder/blob/2098528c8d4956c2abd07c791d4f4fe4b9bda40c/tests/fixtures/runtime_contract/ingress/results-replay.txt#L1-L21) tests **provider answers**. This independent check reads the archived **runtime output** from the [same manifest](https://github.com/aistar-au/vexcoder/blob/2098528c8d4956c2abd07c791d4f4fe4b9bda40c/tests/fixtures/runtime_contract/ingress/replay-records.txt#L1-L5). Each pin locates archive bytes. Do not attribute those runs to a reader revision or add these counts to the overlapping trial sets below.

| Protocol | Records | Responses | Envelopes | Rejected by published v1 | Rejected by 36aaa03e | Call starts | Thinking starts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Messages v1 | 107 | 933 | 120,502 | 38,175 | 0 | 831 | 874 |
| Chat Completions | 114 | 1,010 | 133,153 | 43,221 | 0 | 904 | 1,010 |

**Provider input.** All 831 Messages `tool_use` starts omit `input` and have indexed fragments. At block stop 821 assemblies decode to objects and 10 fail JSON parsing. All 904 Chat starts carry an ID, name and function discriminator. Another 39,198 indexed fragments omit the ID and discriminator. These counts describe the recorded server. They justify the [P03 presence tests](REF-03-runtime-implementation.md#p03-tool-call-schemas). Parsing an object alone establishes neither schema validity nor authorization.

Every record has one task and pulse with consecutive positions. Every record also contains a thinking block and reuses at least one transcript block index. All 1,735 call starts use the widened ID. In the two 333-frame controls, each has 18 block starts and 11 completions. For example, positions 54 and 56 both start block 2 without an intervening close. [Section 6](REF-04-runtime-contract.md#6-order-of-events-p04) requires a single pulse-wide text index sequence. These are independent failures of the proposed lifecycle and C3 visibility rules even where the candidate schema passes.

<details>
<summary>Reproduce the archive counts from a full clone</summary>

Run with assertions enabled in the [P18 environment](REF-03-runtime-implementation.md#acceptance). Check both readers against unchanged decoded events. Verify the negative date control in [Wire control](#wire-control) first. For a new implementation replay the original **responses** into the production entry point and validate fresh output separately. Require zero published v1 errors, zero private blocks, zero reused text indices and one close per start. Never repair an archive to make a reader pass.

```python
import gzip, hashlib, json, re, subprocess
from collections import Counter
from jsonschema import Draft202012Validator, FormatChecker

# Only for the single-line data records in this manifest.
native = Counter()
def native_fields(record):
    for request in record["requests"]:
        pending = {}
        for line in request["response"].splitlines():
            if not line.startswith("data: {"):
                continue
            data = json.loads(line[6:])
            if record["protocol"] == "chat":
                for choice in data.get("choices", []):
                    for call in choice.get("delta", {}).get("tool_calls", []):
                        assert choice["index"] == 0 and isinstance(call["index"], int)
                        assert isinstance(call["function"]["arguments"], str)
                        if call.get("id"):
                            assert call["type"] == "function" and call["function"]["name"]
                            native["chat_start"] += 1
                        else:
                            assert "type" not in call
                            native["chat_continuation"] += 1
                continue
            block, delta = data.get("content_block", {}), data.get("delta", {})
            index = data.get("index")
            if block.get("type") == "tool_use":
                assert block["id"] and block["name"] and "input" not in block
                assert index is not None and index not in pending
                pending[index] = []
            if delta.get("type") == "input_json_delta":
                pending[index].append(delta["partial_json"])
            if data.get("type") == "content_block_stop" and index in pending:
                parts = pending.pop(index)
                assert parts
                try:
                    assert isinstance(json.loads("".join(parts)), dict)
                    native["messages_object"] += 1
                except json.JSONDecodeError:
                    native["messages_invalid"] += 1
        assert not pending

def git(*args):
    return subprocess.check_output(["git", *args])

archive = "2098528c8d4956c2abd07c791d4f4fe4b9bda40c"
pins = {p[:8]: p for p in (
    "91c8c976200ca15c407a2f981f9d24b1b5fc9b7b", "ee695a9a127adcf5e477648cba642b60e9599071",
    "07e9acf1709962860073e76aa14103c81e0e31c9", "9d755f9f430e83194be768e96b21a8c884cd3d03")}
root = "tests/fixtures/runtime_contract/"
manifest = git("show", archive + ":" + root + "ingress/replay-records.txt").decode()
readers = [Draft202012Validator(json.loads(git("show", rev + ":schemas/runtime_envelope_v1.json")),
                                format_checker=FormatChecker()) for rev in (
    "0b43a89fb604ffddbc7fa9fc10e69b5102245383", "36aaa03e1ce166780ab81b8e8b8805d9ef39b271")]
seen, totals = set(), {"messages": Counter(), "chat": Counter()}
for line in manifest.splitlines()[3:]:
    if not line.strip():
        continue
    if line.startswith("Commit ") or line == "This commit":
        pin = archive if line == "This commit" else pins[line.split()[1]]
        continue
    count, blob, digest, name = line.split()
    ref = pin + ":" + root + "inference/live/" + name
    assert ref not in seen and git("rev-parse", ref).decode().startswith(blob)
    seen.add(ref)
    data = git("show", ref)
    if name.endswith(".gz"):
        data = gzip.decompress(data)
    assert hashlib.sha256(data).hexdigest() == digest
    record = json.loads(data)
    native_fields(record)
    assert len(record["requests"]) == int(count) and all(r["response"] for r in record["requests"])
    frames = [row["event"] for row in record["events"]]
    assert len({(f["task_id"], f["pulse"]) for f in frames}) == 1
    assert all(f["seq"] == i for i, f in enumerate(frames, 1))
    signals = [f["signal"] for f in frames]
    starts = [s for s in signals if s["type"] == "transcript_block_start"]
    assert len({s["index"] for s in starts}) < len(starts)
    thinking = sum(s["block"]["type"] == "thinking" for s in starts)
    calls = [s["tool_call_id"] for s in signals if s["type"] == "tool_call_started"]
    assert thinking and all(re.fullmatch("tx_[0-9a-f]{32}", c) for c in calls)
    old, new = [sum(not v.is_valid(f) for f in frames) for v in readers]
    totals[record["protocol"]].update(records=1, responses=int(count), frames=len(frames),
                                      published=old, candidate=new, calls=len(calls), thinking=thinking)
assert totals["messages"] == Counter(records=107, responses=933, frames=120502, published=38175,
                                      candidate=0, calls=831, thinking=874)
assert totals["chat"] == Counter(records=114, responses=1010, frames=133153, published=43221,
                                  candidate=0, calls=904, thinking=1010)
assert native == Counter(messages_object=821, messages_invalid=10,
                         chat_start=904, chat_continuation=39198)
print(totals, native)
```

</details>

### Wire control

[39b36c73](https://github.com/aistar-au/vexcoder/commit/39b36c7340a946066ae8c0c3dc3e68e9fdd381b7) widens the call ID grammar, [215e203f](https://github.com/aistar-au/vexcoder/commit/215e203f8f5ef0ef69fbb9374dabdb6ea786e3f3) describes whole-prompt input and [fa8a577f](https://github.com/aistar-au/vexcoder/commit/fa8a577fb75c959d1aaa441d9f78e1982648fb19) adds a twentieth variant. The [candidate serializer fixture](https://github.com/aistar-au/vexcoder/blob/6414cc1194f31d6464b50bcb67a6ff6a33c1f215/src/server/tests/schema.rs#L110-L134) and [main v1](https://github.com/aistar-au/vexcoder/blob/0b43a89fb604ffddbc7fa9fc10e69b5102245383/schemas/runtime_envelope_v1.json#L478-L486) disagree. The schema-only probe reproduced the four results per row with Python jsonschema 4.26.0. A parser accepting its own output cannot establish compatibility with existing readers.

| Reader | Legacy start | 32-hex start | History removal | Bad date without format enforcement |
| --- | --- | --- | --- | --- |
| main | accept | reject | reject | accept |
| #502 candidate | accept | accept | accept | accept |

Run in the REF-04 P18 validator environment. The date assertion is a required negative control. The negative control failed on both schemas without the optional date checker. In an isolated environment with `jsonschema==4.26.0`, `rfc3339-validator==0.1.4` and `six==1.17.0`, the probe passed on both. This verifies the schema examples only. CI must activate the checker explicitly. Keep historical `verify.py formats` in its separate pinned environment.

```python
import json, subprocess
from jsonschema import Draft202012Validator, FormatChecker
base = "0b43a89fb604ffddbc7fa9fc10e69b5102245383"
head = "6414cc1194f31d6464b50bcb67a6ff6a33c1f215"
time = "2026-04-25T02:20:30Z"
frame = dict(version=1, task_id="schema-task", pulse=1, seq=2,
             frame_id="evt:schema-task:1:2", emitted_at=time, source="runtime")
start = dict(type="tool_call_started", tool_call_id="tx_1_9a2f",
             tool_name="read_file", arguments={}, status="pending", started_at=time)
new = dict(start, tool_call_id="tx_0123456789ab4def8123456789abcdef")
cut = dict(type="history_removed", messages_before=13, messages_after=7, reason="window")
for pin, extended in [(base, False), (head, True)]:
    schema = json.loads(subprocess.check_output(
        ["git", "show", pin + ":schemas/runtime_envelope_v1.json"]))
    check = Draft202012Validator(schema)
    bad = dict(frame, signal=start, emitted_at="not-a-date")
    assert [check.is_valid(dict(frame, signal=s)) for s in [start, new, cut]] == [True, extended, extended]
    assert check.is_valid(bad)
    strict = Draft202012Validator(schema, format_checker=FormatChecker())
    assert strict.is_valid(dict(frame, signal=start))
    assert any(e.json_path == "$.emitted_at" and e.validator == "format"
               for e in strict.iter_errors(bad)), "RFC 3339 check inactive"
```

### Independent source checks

- The props server at `b73db588ec6e54fec6a08850c596d951e0731901`, `tools/server/server.cpp` lines 235-240 registers `/v1/chat/completions/input_tokens` and `/v1/messages/count_tokens`. Its `tools/server/server-task.cpp` lines 1640-1648 populate `n_prompt_tokens` and `n_ctx` on context refusal. Use [the captured body](https://github.com/aistar-au/vexcoder/blob/6414cc1194f31d6464b50bcb67a6ff6a33c1f215/tests/fixtures/runtime_contract/inference/issue500/real_edits.py#L450-L462) on the corresponding route. A count does not prove identical token IDs or prefix reuse. See [the server references in #496](https://github.com/aistar-au/vexcoder/pull/496).
- [Tokio JoinHandle](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/runtime/task/join.rs#L188-L193) distinguishes queued and running blocking tasks. Test cancellation both before a worker starts and after a write starts. Require the actual joined result for the latter. [Bounded sender permits](https://github.com/tokio-rs/tokio/blob/b53b2001ed2ccfd9b87e32a0c6da1a1eebdc80b8/tokio/src/sync/mpsc/bounded.rs#L1087-L1109) reserve item capacity. P10 must test its separate byte limit.
- [JSON Schema 2020-12 format vocabulary](https://json-schema.org/draft/2020-12/json-schema-validation#section-7.2) permits annotation without assertion. Require the malformed date control above and a real served-schema round trip. [Event stream processing](https://html.spec.whatwg.org/multipage/server-sent-events.html#event-stream-interpretation) defines event boundaries. Task ordering, replay and backpressure are repository requirements.

### Recorded trials

These are counts from published verdicts after checking record SHA-256 and verdict key sets across **469 records in 15 selected directories**. No new inference or model-quality claim follows. The rows overlap in tasks and use different builds. Do not pool the scores. Paths below are under [live/results](https://github.com/aistar-au/vexcoder/tree/6414cc1194f31d6464b50bcb67a6ff6a33c1f215/tests/fixtures/runtime_contract/inference/live/results). Read each path from its **archive** revision.

| Program | Archive revision and directories | Published outcome |
| --- | --- | --- |
| [3d71415a](https://github.com/aistar-au/vexcoder/commit/3d71415a0dd6a586bc938219c346d0391699c4d2) | [6414cc11](https://github.com/aistar-au/vexcoder/commit/6414cc1194f31d6464b50bcb67a6ff6a33c1f215) `3d71415`, its `pairs-12`, `pairs-24`, `rounds-24` and [6ff29f99](https://github.com/aistar-au/vexcoder/commit/6ff29f99dc81635f646f7f3587294f5828e18efb) `3d71415-machine-3`, `3d71415-rounds-24-machine-3` | 68/73 at 12 rounds and 10/10 at 24. Five failed tasks were paired. In those pairs request 2 already differs in generated IDs. Compare the first 12 message sequences only after a consistent bijection of call IDs across the run. |
| [88105d68](https://github.com/aistar-au/vexcoder/commit/88105d68584d7eed5f00d6803524a37cb75b27a9) and [99e0caf9](https://github.com/aistar-au/vexcoder/commit/99e0caf9a22ad1ceb4f3e474a57fce89e1985ee1) | [6414cc11](https://github.com/aistar-au/vexcoder/commit/6414cc1194f31d6464b50bcb67a6ff6a33c1f215) `88105d6`, `99e0caf` and [6ff29f99](https://github.com/aistar-au/vexcoder/commit/6ff29f99dc81635f646f7f3587294f5828e18efb) `99e0caf-machine-3` | CPU 30/32. Retain cut seed 2 Chat and seed 1 Messages as failing controls. |
| [88105d68](https://github.com/aistar-au/vexcoder/commit/88105d68584d7eed5f00d6803524a37cb75b27a9) | [b4b7256b](https://github.com/aistar-au/vexcoder/commit/b4b7256b460b5c31f1cb92d9be460cfb1e2b278b) `88105d6-mac-cpu`, `88105d6-mac-metal-2` | M4 CPU 6/6 and two accelerated layers 6/6. The older statement that no Mac was measured has limited scope. |
| [ee695a9a](https://github.com/aistar-au/vexcoder/commit/ee695a9a127adcf5e477648cba642b60e9599071) | [b4b7256b](https://github.com/aistar-au/vexcoder/commit/b4b7256b460b5c31f1cb92d9be460cfb1e2b278b) `ee695a9-t4` and [6414cc11](https://github.com/aistar-au/vexcoder/commit/6414cc1194f31d6464b50bcb67a6ff6a33c1f215) `ee695a9-l4`, `ee695a9-l4-seeds` | T4 30/32, L4 31/32, L4 new seeds 266/274 with 46 of 320 unrun. These runs predate #500. |
| [6c7cdb43](https://github.com/aistar-au/vexcoder/commit/6c7cdb439d4adff882090d6d4e900a87589af763) | [9d755f9f](https://github.com/aistar-au/vexcoder/commit/9d755f9f430e83194be768e96b21a8c884cd3d03) `6c7cdb4` | 4/4 surveys with local tools disabled on the response request, seeds 4 and 5 on both protocols. This patch is absent from [6414cc11](https://github.com/aistar-au/vexcoder/commit/6414cc1194f31d6464b50bcb67a6ff6a33c1f215). Before porting, test seeds 3, 5 and 114 plus both cut failures. Count and serialize the same selection. No tool dispatch on that request or change to remote requests. |

For each directory use its own `records.sha256`. The machine-3 manifests list each file twice, once as recorded and once as published. Use the published digest and count the record once. The [archive notes](https://github.com/aistar-au/vexcoder/blob/6ff29f99dc81635f646f7f3587294f5828e18efb/tests/fixtures/runtime_contract/inference/live/results/README.md#L5-L11) describe replacing work paths with `WORK`. Of 71 machine-3 records, 16 have different original and published digests. Only the published bytes are verifiable here. Combine plain and compressed verdicts within each directory. For example, `3d71415` contains two plain records and eleven compressed ones. Use Python 3.11 or later from the root of a full checkout, with assertions enabled.

```python
import gzip, hashlib, io, json, subprocess, tarfile
root = "tests/fixtures/runtime_contract/inference/live/results/"
groups = {
    "6414cc1194f31d6464b50bcb67a6ff6a33c1f215": [
        "3d71415", "3d71415/pairs-12", "3d71415/pairs-24", "3d71415/rounds-24",
        "88105d6", "99e0caf", "ee695a9-l4", "ee695a9-l4-seeds"],
    "6ff29f99dc81635f646f7f3587294f5828e18efb": ["99e0caf-machine-3", "3d71415-machine-3", "3d71415-rounds-24-machine-3"],
    "9d755f9f430e83194be768e96b21a8c884cd3d03": ["6c7cdb4"],
    "b4b7256b460b5c31f1cb92d9be460cfb1e2b278b": ["88105d6-mac-cpu", "88105d6-mac-metal-2", "ee695a9-t4"],
}
def git(*args):
    return subprocess.check_output(["git", *args])

def check(pin, folder):
    path = pin + ":" + root + folder + "/"
    names = git("ls-tree", "--name-only", path).decode().splitlines()
    def read(name):
        return git("show", path + name)
    hashes, verdicts = {}, {}
    def record(name, body):
        assert name.endswith(".record.json") and name not in hashes, name
        hashes[name] = hashlib.sha256(body).hexdigest()
    for name in names:
        if name.endswith(".record.json.gz"):
            record(name[:-3], gzip.decompress(read(name)))
        elif name.endswith(".record.json"):
            record(name, read(name))
        elif name == "records.tar.xz":
            with tarfile.open(fileobj=io.BytesIO(read(name)), mode="r:xz") as archive:
                for item in archive:
                    if item.isfile():
                        record(item.name, archive.extractfile(item).read())
        elif name in ("verdicts.json", "verdicts-compressed.json", "verdicts-archive.json"):
            part = json.loads(read(name))
            assert not verdicts.keys() & part.keys()
            verdicts.update(part)
    listed = set()
    changed = 0
    for line in read("records.sha256").decode().splitlines():
        digest, name, *label = line.split()
        if label == ["as", "recorded"]:
            changed += hashes[name] != digest
        else:
            assert hashes[name] == digest, (folder, name)
        key = (name, " ".join(label))
        assert key not in listed
        listed.add(key)
    labels = ["as recorded", "as published, unpacked"] if folder.endswith("machine-3") else [""]
    assert listed == {(k, label) for k in hashes for label in labels}
    assert changed == {"3d71415-machine-3": 14, "3d71415-rounds-24-machine-3": 2}.get(folder, 0)
    assert hashes and {k.removesuffix(".record.json") for k in hashes} == verdicts.keys()
    print(folder, sum(v == [] for v in verdicts.values()), "of", len(hashes))
    return len(hashes)

assert sum(check(pin, folder) for pin in groups for folder in groups[pin]) == 469
```

For a judge rerun place verified files flat in a fresh directory with the combined verdicts named `verdicts.json`. Run `VEX_LIVE_RESULTS="$DIR" cargo test --locked --test runtime_integration every_record_has_the_verdict_that_is_published` and require one selected and passed test. [The reader](https://github.com/aistar-au/vexcoder/blob/6414cc1194f31d6464b50bcb67a6ff6a33c1f215/tests/runtime_integration/live.rs#L42-L68) skips compressed files. The directory may otherwise pass with zero records.

### Benchmark protocol

**#500 profile preflight.** The [measured prompt cost](https://github.com/aistar-au/vexcoder/issues/500) was 3,479 to 3,496 tokens in 35 Chat sessions with the full tool list. Even the lower bound exceeds the 2,816 prompt tokens in the [4,096 design example](REF-04-runtime-contract.md#41-request-budget) before any results. The [candidate budget](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/src/runtime/token_budget.rs#L1-L50) instead reserves 512 output tokens and 256 margin at 4,096, leaving 3,328. Neither calculation qualifies that full list. The candidate assumes 8,192 when local discovery has no setting. That assumption cannot establish the host window.

Use [one server slot](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/tests/fixtures/runtime_contract/inference/issue500/matrix.py#L80-L86) and [matching client configuration](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/tests/fixtures/runtime_contract/inference/issue500/matrix.py#L130-L137). Before timing, capture the actual encoded prompt for each API with both the targeted and full registries at explicit 4,096 and 8,192. Confirm the per-slot report, output reserve and margin. Require the fixed prompt plus two result allowances to fit. Record a refusal and the shortfall on failure. Use targeted 4,096 for the primary study only after it fits. Do not silently change the selected tools, count a refusal as a timed win or pool rows across windows. If the required profile fails preflight, keep it open and measure 8,192 in a separately named arm. The #502 study uses 8,192 independently. The C5 default is unchanged.

Use the candidate's [matrix driver](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/tests/fixtures/runtime_contract/inference/issue500/matrix.py#L117-L145) separately from #502. Set VEX to the reviewed binary, PREVIEW to its compiled `source_edits` test executable, SOURCE to a full clone containing [c7041a7b](https://github.com/aistar-au/vexcoder/commit/c7041a7b3fbf13b4b43589b52ca6fcbb88046717), SERVER and MODEL to absolute paths, OUT to a new directory path and THREADS to the same fixed CPU thread count in both arms. Log their hashes, build options, template, OS, sampling settings and effective placement. Reject a reused output directory because the driver reuses old `pair.json` files.

```bash
set -eu
: "${VEX:?}" "${PREVIEW:?}" "${SOURCE:?}" "${SERVER:?}" "${MODEL:?}" "${OUT:?}" "${THREADS:?}"
test ! -e "$OUT"
export VEX PREVIEW SOURCE SERVER MODEL
export ARGS="--device none -ngl 0 --no-op-offload --no-kv-offload -t $THREADS -tb $THREADS -lm mmap --no-repack" CONTEXT=4096 COUNT=1 REPEATS=2 TOOLS=targeted
python3 tests/fixtures/runtime_contract/inference/issue500/matrix.py "$OUT" \
  locate hint patch guided hunks supplied control rust repeated tabs crlf \
  no_final_newline cancel middle compare
```

Record the server command and memory peak in each row. Keep mapped and private memory separate. A shared file cache can reduce the amount charged to the benchmark's memory group. Check the full workload before reporting a 16 GB fit.

1. Expect 240 rows (15 kinds x 2 protocols x 2 worker bounds x 2 cache states x 2 repeats). Reject missing or duplicate keys. Validate each raw request, emitted result, exact file bytes, native index and HEAD. The `middle` answer is `KX-4711-Q`. It is separate from the Unicode fixture. Require one end per call on cancellation too. Score all failed and interrupted trials separately. Report paired latency only for two correct rows.
2. The matrix runs separate tasks. Add a distinct combined locate, range read and comparison with a dependent lookup and an unchanged repeat. Report cold server versus warm server explicitly. Do not assume a cold OS disk cache. Pin the same seed, project, model, thread count and host. On 16 GB total reserve 4 GB for other applications, one slot and a 64 MiB aggregate retained-result ceiling. Measure CPU-only first and shared graphics separately. Under pressure reduce workers then context, change the model in a new arm or refuse. Never hide missing bytes or swap pressure.
3. Record wall time and time to first useful result from submission, model turns, calls, fresh and cached input, output, request bytes, recovered evidence, bytes scanned, OS reads, retained bytes, peak process-tree RSS, minimum available memory and swap deltas. The current driver leaves three byte counters null, totals attempts without exclusion filtering and includes harness work in elapsed time. Instrument missing counters and record an independent monotonic interval before drawing speed conclusions. Preserve null for unavailable data. Report first-request tokens against 2,048 as a target. Count-route failures and server startup errors cannot become performance wins.

## Revision ledger

[Current implementation order](REF-03-runtime-implementation.md#current-implementation-order) | [Issue decisions](REF-04-runtime-contract.md#16-open-issues) | [Issue fingerprints](#issue-fingerprints)

For the current inputs use [review inputs](REF-03-runtime-implementation.md#review-inputs) and [integration evidence](#integration-evidence). Historical snapshot on 2026-12-25 at 23:14 UTC, before the documentation update to #496. All 39 heads from the GitHub branch listing and remote refs. Each link targets a full commit ID. For the 15 names beginning with the review namespace excluded by the naming check, the table prints the suffix after the first slash. Recover the exact name from the ref at the pin. The PR column records the open review and its base at capture. A dash means no open PR for that head.

Counts are **unique to head / unique to main**, from `git rev-list --left-right --count HEAD_SHA...MAIN_SHA`. The last column tests reachability from the #502 candidate. A tip on a separate line of history can contain equivalent changes. Only ancestry counts here.

| Ref or suffix | Pinned commit | Commits | Open PR and target | In candidate |
| --- | --- | ---: | --- | --- |
| `main` | [0b43a89f](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383) | 0 / 0 | - | yes |
| `modest-cerf-bemnvp` | [20ca177f](https://github.com/aistar-au/vexcoder/commit/20ca177fc70c67c6ac5365946675dbce7795bb53) | 40 / 0 | [#498](https://github.com/aistar-au/vexcoder/pull/498) to #496 (draft) | yes |
| `ref05-bounded-arguments` | [50961d16](https://github.com/aistar-au/vexcoder/commit/50961d1631fe24d235957fcfd6d877ba65c918a7) | 36 / 0 | - | yes |
| `ref05-equal-events` | [91c8c976](https://github.com/aistar-au/vexcoder/commit/91c8c976200ca15c407a2f981f9d24b1b5fc9b7b) | 54 / 0 | - | no |
| `ref05-one-path` | [ee695a9a](https://github.com/aistar-au/vexcoder/commit/ee695a9a127adcf5e477648cba642b60e9599071) | 133 / 0 | - | yes |
| `ref05-stack-1-bounded-arguments` | [8aab6ea5](https://github.com/aistar-au/vexcoder/commit/8aab6ea5384924c771efa303d7aa97a71c1a3857) | 52 / 0 | [#499](https://github.com/aistar-au/vexcoder/pull/499) to #498 | yes |
| `ref05-stack-2-cancel-order` | [4f7ad355](https://github.com/aistar-au/vexcoder/commit/4f7ad355140d1a80e22c22d7348079c3bcee45c5) | 64 / 0 | - | yes |
| `ref05-stack-2-equal-events` | [cf25281c](https://github.com/aistar-au/vexcoder/commit/cf25281c9c3e7b6cf566c433ac0cf9a1356a0e86) | 61 / 0 | - | yes |
| `ref05-stack-2-readbacks` | [3d71415a](https://github.com/aistar-au/vexcoder/commit/3d71415a0dd6a586bc938219c346d0391699c4d2) | 72 / 0 | - | yes |
| `ref05-stack-3-recovery` | [b4b7256b](https://github.com/aistar-au/vexcoder/commit/b4b7256b460b5c31f1cb92d9be460cfb1e2b278b) | 95 / 0 | - | no |
| `ref05-stack-3-window-tests` | [ff2cab19](https://github.com/aistar-au/vexcoder/commit/ff2cab194e476c61dcedf07a41467ffb5e826ab1) | 65 / 0 | - | yes |
| `ref05-stack-4-final-request` | [9d755f9f](https://github.com/aistar-au/vexcoder/commit/9d755f9f430e83194be768e96b21a8c884cd3d03) | 94 / 0 | - | no |
| `ref05-stack-5-patches` | [5a06a316](https://github.com/aistar-au/vexcoder/commit/5a06a316d1d0e9f7e2cde84ee43cf0960cad6b5d) | 151 / 0 | - | yes |
| `ref05-stack-6-git-tools` | [5d56344b](https://github.com/aistar-au/vexcoder/commit/5d56344b92b70b3a45a651770359ea5e987d924c) | 161 / 0 | - | yes |
| `ref05-stack-checkpoint` | [7c241688](https://github.com/aistar-au/vexcoder/commit/7c241688376dd456e1b368bc65426510f96f1ad2) | 67 / 1751 | - | no |
| `vexcoder-gpu-run-prep-ud9bca` | [3f6d2391](https://github.com/aistar-au/vexcoder/commit/3f6d2391db1e9ae2189b17d8d5f471cdd0205b67) | 149 / 0 | - | yes |
| `work/adr-051-design-doc-drift` | [bf9e0cc6](https://github.com/aistar-au/vexcoder/commit/bf9e0cc6eb9c5db897bac4610ffeaef371b65bba) | 21 / 82 | - | no |
| `work/protocol-research-kb` | [87ffc79d](https://github.com/aistar-au/vexcoder/commit/87ffc79d273278e4cda7f7bcb4fafae7b0d0ca9c) | 1 / 0 | [#501](https://github.com/aistar-au/vexcoder/pull/501) to main (draft) | no |
| `work/vexcoder-admission-regressions` | [57bb514e](https://github.com/aistar-au/vexcoder/commit/57bb514eaa8082db57e4f6e7d466f9d84d2aa36a) | 8 / 0 | [#493](https://github.com/aistar-au/vexcoder/pull/493) to main (draft) | no |
| `work/vexcoder-adr-051-batch1` | [a05b3622](https://github.com/aistar-au/vexcoder/commit/a05b3622c9aace23ac2ddcacabed46cfb91b17ef) | 0 / 162 | - | yes |
| `work/vexcoder-batch-replay` | [b7e064fb](https://github.com/aistar-au/vexcoder/commit/b7e064fbbc2f69955452a7251d1be09372cd609a) | 9 / 0 | [#494](https://github.com/aistar-au/vexcoder/pull/494) to #493 (draft) | no |
| `work/vexcoder-cancel-fix` | [7e90e02a](https://github.com/aistar-au/vexcoder/commit/7e90e02ab3af3d242d9cc39484b76e88329d3c41) | 4 / 0 | [#497](https://github.com/aistar-au/vexcoder/pull/497) to main (draft) | yes |
| `work/vexcoder-clear-old-reads` | [018020c9](https://github.com/aistar-au/vexcoder/commit/018020c9ca1361774ad9dfaf3c4badc6f0732176) | 182 / 0 | - | yes |
| `work/vexcoder-codebase-search-query-filters` | [861e5b42](https://github.com/aistar-au/vexcoder/commit/861e5b42332771460f9b47e4f9f0f4279954132b) | 0 / 209 | - | yes |
| `work/vexcoder-edit-location-cache` | [196a0acc](https://github.com/aistar-au/vexcoder/commit/196a0accbcffe6334141e9bd31a888bbe53349cb) | 0 / 192 | - | yes |
| `work/vexcoder-evidence-boundaries` | [b306b044](https://github.com/aistar-au/vexcoder/commit/b306b044f4f43d5282f685cd3f582a1523497ee8) | 2 / 0 | [#490](https://github.com/aistar-au/vexcoder/pull/490) to main | no |
| `work/vexcoder-fix-headless-render-consistency` | [01d265aa](https://github.com/aistar-au/vexcoder/commit/01d265aa59389a198f2a77402e8c6c31a7fa1ac0) | 1 / 191 | - | no |
| `work/vexcoder-fix-history-prune-undo-leak` | [e3e105c2](https://github.com/aistar-au/vexcoder/commit/e3e105c22ba10fd0e9f39fbad68b5b7a213fc5e4) | 1 / 249 | - | no |
| `work/vexcoder-fix-tool-call-history-markup` | [6f432da9](https://github.com/aistar-au/vexcoder/commit/6f432da954a6032cf89891f188904bc47d38748f) | 1 / 202 | - | no |
| `work/vexcoder-git-roadmap-status` | [a009b876](https://github.com/aistar-au/vexcoder/commit/a009b8764a8a01f1e511b83cacaf7a6235714fdd) | 2 / 0 | [#491](https://github.com/aistar-au/vexcoder/pull/491) to main (draft) | no |
| `work/vexcoder-ingress-fidelity` | [4caf9491](https://github.com/aistar-au/vexcoder/commit/4caf9491b651f835eda8d40228f8c55ff9e86bd2) | 0 / 40 | - | yes |
| `work/vexcoder-lease-verification` | [6d861898](https://github.com/aistar-au/vexcoder/commit/6d8618981ec37544873bf753089c49143fcfd9fc) | 2 / 0 | [#492](https://github.com/aistar-au/vexcoder/pull/492) to main (draft) | no |
| `work/vexcoder-native-git-invocation` | [0515b864](https://github.com/aistar-au/vexcoder/commit/0515b864133609683a63aa6991fe554b29c3debf) | 0 / 35 | - | yes |
| `work/vexcoder-pr430-compaction-followup` | [2355a040](https://github.com/aistar-au/vexcoder/commit/2355a040a0f78f1b8fd94b4d3920dacc30600752) | 0 / 216 | - | yes |
| `work/vexcoder-ratatui-api-followup` | [0386d26b](https://github.com/aistar-au/vexcoder/commit/0386d26bc8114288b87fb3ca6d608a642276a017) | 1 / 179 | - | no |
| `work/vexcoder-ratatui-api-top10` | [08f06b83](https://github.com/aistar-au/vexcoder/commit/08f06b830f752d842a9be9f97910220528757a50) | 0 / 180 | - | yes |
| `work/vexcoder-runtime-direction` | [34653600](https://github.com/aistar-au/vexcoder/commit/34653600674ab74b950e0e006300710dc1881bac) | 9 / 0 | [#496](https://github.com/aistar-au/vexcoder/pull/496) to main (draft) | yes |
| `work/vexcoder-targeted-reads` | [7477698c](https://github.com/aistar-au/vexcoder/commit/7477698cb6e5e58dfd227676161bc488dcb15594) | 178 / 0 | - | yes |
| `work/vexcoder-transcript-ansi-overstrike` | [a5797191](https://github.com/aistar-au/vexcoder/commit/a5797191252fc95d69272abe4eeb03afe1c6f3c2) | 0 / 203 | - | yes |

### Specification revisions

Audit range [34653600](https://github.com/aistar-au/vexcoder/commit/34653600674ab74b950e0e006300710dc1881bac) through [adf3470f](https://github.com/aistar-au/vexcoder/commit/adf3470f8f1a134dc955e77e2376da29946cacfe) on #496. All three commits modify Markdown only. The [branch table](#revision-ledger) preserves the earlier snapshot. Checked the direct parent of each commit, its changed paths, whitespace, all 512 inventory rows and the 20 numbered test declarations. Across the five linked documents, verified 365 repository source ranges at [47aefe2c](https://github.com/aistar-au/vexcoder/commit/47aefe2cb9c7e281f57c69e470625ab55b3ad4f8), 366 at [a9efbdc8](https://github.com/aistar-au/vexcoder/commit/a9efbdc8148e128a756c367b6c719890abc5746e) and 408 at [adf3470f](https://github.com/aistar-au/vexcoder/commit/adf3470f8f1a134dc955e77e2376da29946cacfe). Counts include repeated links. These checks establish that the referenced lines exist. They do not exercise Rust behavior.

| Commit | Scope | Verification |
| --- | --- | --- |
| [47aefe2c](https://github.com/aistar-au/vexcoder/commit/47aefe2cb9c7e281f57c69e470625ab55b3ad4f8) | REF-02 checklist, REF-03 plan and sources, REF-04 contract, tracked-file map | [Reference check](https://github.com/aistar-au/vexcoder/actions/runs/51863100997), [documentation build](https://github.com/aistar-au/vexcoder/actions/runs/51863100977) and [architecture](https://github.com/aistar-au/vexcoder/actions/runs/51863100995) passed. [CI](https://github.com/aistar-au/vexcoder/actions/runs/51863100987) was cancelled when the next revision entered the same [PR concurrency group](https://github.com/aistar-au/vexcoder/blob/47aefe2cb9c7e281f57c69e470625ab55b3ad4f8/.github/workflows/ci.yml#L9-L11). |
| [a9efbdc8](https://github.com/aistar-au/vexcoder/commit/a9efbdc8148e128a756c367b6c719890abc5746e) | Trial records, strict schema controls and file map | [Reference check](https://github.com/aistar-au/vexcoder/actions/runs/51863640610), [documentation build](https://github.com/aistar-au/vexcoder/actions/runs/51863640611), [architecture](https://github.com/aistar-au/vexcoder/actions/runs/51863640619) and [CI](https://github.com/aistar-au/vexcoder/actions/runs/51863640646) passed. |
| [adf3470f](https://github.com/aistar-au/vexcoder/commit/adf3470f8f1a134dc955e77e2376da29946cacfe) | P03, parser and egress ownership, written calls, checklist, ADR-055 and file map | [Reference check](https://github.com/aistar-au/vexcoder/actions/runs/51866954924), [documentation build](https://github.com/aistar-au/vexcoder/actions/runs/51866954932), [architecture](https://github.com/aistar-au/vexcoder/actions/runs/51866954920) and [CI](https://github.com/aistar-au/vexcoder/actions/runs/51866954931) passed, including Windows packaging. |
| [a4db260d](https://github.com/aistar-au/vexcoder/commit/a4db260d1616251bbbde53d2aa568aa7e809c4a0) | Follow-up to `adf3470f`. Restored the [Internet inference exclusion](https://github.com/aistar-au/vexcoder/blob/a4db260d1616251bbbde53d2aa568aa7e809c4a0/TASKS/REF-04-runtime-contract.md#L28) and pinned the protected exchange test. | [Reference check](https://github.com/aistar-au/vexcoder/actions/runs/51871615413), [documentation build](https://github.com/aistar-au/vexcoder/actions/runs/51871615427), [architecture](https://github.com/aistar-au/vexcoder/actions/runs/51871615407) and [CI](https://github.com/aistar-au/vexcoder/actions/runs/51871615429) passed. |

The [#502 fix](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079298893) and [seed 902 comparison](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079516305) postdate the branch snapshot. See the [pruning criteria](REF-03-runtime-implementation.md#old-read-clearing). A successful documentation revision does not satisfy any proposed Rust test. The P03 discovery guard accepted one simulated valid inventory and rejected five simulated inventories with missing, duplicate, ignored, benchmark or filtered entries. This tests the guard only. The Rust fixtures remain implementation requirements.

### Review evidence

The runs below belong to the original heads above. They cover only workflows returned for the pull request event. Checks on a new head must be read again. #494 diverges from #493 at [1882d12c](https://github.com/aistar-au/vexcoder/commit/1882d12cf531dece2f10419f690a72bae4ca9567). #498 includes #497 via [40e29cc3](https://github.com/aistar-au/vexcoder/commit/40e29cc3e5c3d9166f33d74c40a902b1ae581ef1). #499 has #498 as its base. Applying all three as independent patches repeats changes.

| PR | Successful / returned | Failed runs or representative success |
| --- | ---: | --- |
| #490 | 3 / 3 | [ci 48946903997](https://github.com/aistar-au/vexcoder/actions/runs/48946903997) |
| #491 | 3 / 3 | [ci 48949208650](https://github.com/aistar-au/vexcoder/actions/runs/48949208650) |
| #492 | 3 / 3 | [ci 48948902986](https://github.com/aistar-au/vexcoder/actions/runs/48948902986) |
| #493 | 3 / 4 | [ci 48962035860](https://github.com/aistar-au/vexcoder/actions/runs/48962035860) |
| #494 | 2 / 3 | [Architecture Contracts 48961319290](https://github.com/aistar-au/vexcoder/actions/runs/48961319290) |
| #496 | 4 / 4 | [ci 51448264970](https://github.com/aistar-au/vexcoder/actions/runs/51448264970) |
| #497 | 3 / 3 | [ci 51447185091](https://github.com/aistar-au/vexcoder/actions/runs/51447185091) |
| #498 | 5 / 5 | [ci 51532182176](https://github.com/aistar-au/vexcoder/actions/runs/51532182176) |
| #499 | 5 / 5 | [ci 51540122232](https://github.com/aistar-au/vexcoder/actions/runs/51540122232) |
| #501 | 1 / 4 | [doc-ref-check 51797387720](https://github.com/aistar-au/vexcoder/actions/runs/51797387720), [Architecture Contracts 51797387616](https://github.com/aistar-au/vexcoder/actions/runs/51797387616), [ci 51797387614](https://github.com/aistar-au/vexcoder/actions/runs/51797387614) |

### Tree and artifact locks

Use the commit to obtain the tree. Check the SHA-256 of the bytes returned by `git show COMMIT:PATH`. Lockfiles vary across the stack. In particular [4e6b6844](https://github.com/aistar-au/vexcoder/commit/4e6b68444b5de8252f05bb6d86d0c59e5dc555dd) changes uuid and [3f6d2391](https://github.com/aistar-au/vexcoder/commit/3f6d2391db1e9ae2189b17d8d5f471cdd0205b67) adds a dev dependency on vt100. Keep each checkout locked. Do not transplant a lockfile or count a test dependency as production code.

| Role | Git tree | Cargo.lock SHA-256 | schemas/runtime_envelope_v1.json SHA-256 |
| --- | --- | --- | --- |
| main [0b43a89f](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383) | `06fc230435eabe0b0bca9cc8e1215ced13f65c93` | `e9abd9732e77765736e563354932dae1cb6bc6a7c1ee112d21467f9cd1c44652` | `72c29c2213cace01a4e4d256b68d6ffd1ca40361d48cc659aaa742c8de46deee` |
| plan [34653600](https://github.com/aistar-au/vexcoder/commit/34653600674ab74b950e0e006300710dc1881bac) | `6606f638fb29eb130abc87b12eb634b89b8da8df` | `e9abd9732e77765736e563354932dae1cb6bc6a7c1ee112d21467f9cd1c44652` | `72c29c2213cace01a4e4d256b68d6ffd1ca40361d48cc659aaa742c8de46deee` |
| Git tools [5d56344b](https://github.com/aistar-au/vexcoder/commit/5d56344b92b70b3a45a651770359ea5e987d924c) | `fd6cea32aee3d443617bbc1defc3add481c51b38` | `75000f89ccdbc664c600dc1a7bfff6c38e8db11f327e40ba43a820285960ad47` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |
| control [7477698c](https://github.com/aistar-au/vexcoder/commit/7477698cb6e5e58dfd227676161bc488dcb15594) | `472ecc960a41059262cf479d2f13c8260539ebc9` | `1dc44300b2ec2ed031346549129e330c4cfcd51f6a98880ef5dbb32eb2d3edcd` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |
| diagnostic [6414cc11](https://github.com/aistar-au/vexcoder/commit/6414cc1194f31d6464b50bcb67a6ff6a33c1f215) | `ce05d7ca2e5d2c7c15d5f0ad2ea5591146224865` | `1dc44300b2ec2ed031346549129e330c4cfcd51f6a98880ef5dbb32eb2d3edcd` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |
| Historical candidate [018020c9](https://github.com/aistar-au/vexcoder/commit/018020c9ca1361774ad9dfaf3c4badc6f0732176) | `4a6125c97185835bc99522299a643cfba99e8c5a` | `1dc44300b2ec2ed031346549129e330c4cfcd51f6a98880ef5dbb32eb2d3edcd` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |
| #502 fix [3ddbe334](https://github.com/aistar-au/vexcoder/commit/3ddbe33423fd601f41d318818776506120316515) | `6a0de439e62a5b5e5b23c981ba627dddda928fec` | `1dc44300b2ec2ed031346549129e330c4cfcd51f6a98880ef5dbb32eb2d3edcd` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |
| Protected exchange [36aaa03e](https://github.com/aistar-au/vexcoder/commit/36aaa03e1ce166780ab81b8e8b8805d9ef39b271) | `fcbf0125abcbd3c3a4e2037bda40137298847c72` | `1dc44300b2ec2ed031346549129e330c4cfcd51f6a98880ef5dbb32eb2d3edcd` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |
| Order correction [1e9b07ec](https://github.com/aistar-au/vexcoder/commit/1e9b07ece3f613c07365a5b3306497c6e08a7072) | `bd7faf5a292cd491fd1ad7f51e4f099b08b07028` | `e9abd9732e77765736e563354932dae1cb6bc6a7c1ee112d21467f9cd1c44652` | `72c29c2213cace01a4e4d256b68d6ffd1ca40361d48cc659aaa742c8de46deee` |
| P03 boundary [e1852895](https://github.com/aistar-au/vexcoder/commit/e18528950f0f2620054fd5a1928522722a060cf3) | `b678a16c38eb431a7733e28868d69eca643da5ec` | `e9abd9732e77765736e563354932dae1cb6bc6a7c1ee112d21467f9cd1c44652` | `72c29c2213cace01a4e4d256b68d6ffd1ca40361d48cc659aaa742c8de46deee` |
| #505 decisions [1325587b](https://github.com/aistar-au/vexcoder/commit/1325587b80032b5a53b34bd8b4af306d74b9e975) | `b911e28d9eadf4a1d2381119d6bca4314fe8ef9e` | `e9abd9732e77765736e563354932dae1cb6bc6a7c1ee112d21467f9cd1c44652` | `72c29c2213cace01a4e4d256b68d6ffd1ca40361d48cc659aaa742c8de46deee` |
| #503 review base [f027a429](https://github.com/aistar-au/vexcoder/commit/f027a4296dde80f36236d27f40425b6fdf12e130) | `4924156ec95a79c6fcc34fc35678b440d16cd3b5` | `1dc44300b2ec2ed031346549129e330c4cfcd51f6a98880ef5dbb32eb2d3edcd` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |
| First complete native run [cd839da6](https://github.com/aistar-au/vexcoder/commit/cd839da648facf1e79650d2aceedc18cb69d1b3b) | `ba2ff9afc7cd2b47df9cc60c95f041dce2af724f` | `1dc44300b2ec2ed031346549129e330c4cfcd51f6a98880ef5dbb32eb2d3edcd` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |
| #503 deterministic head [98ab5560](https://github.com/aistar-au/vexcoder/commit/98ab55600eaa021c882a62708b9a4264e28dabab) | `dbb35920161996c8a61d1aa610e0b8c258de2bdd` | `1dc44300b2ec2ed031346549129e330c4cfcd51f6a98880ef5dbb32eb2d3edcd` | `dacf04395b5b918b10f76a3e035314a72d61c54ca126700a8bde6dbad0fcc4bd` |

**#502 evidence after the branch snapshot.** [36aaa03e](https://github.com/aistar-au/vexcoder/commit/36aaa03e1ce166780ab81b8e8b8805d9ef39b271) adds the admission regression to [3ddbe334](https://github.com/aistar-au/vexcoder/commit/3ddbe33423fd601f41d318818776506120316515). The [live trial](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8080145291) used [3ddbe334](https://github.com/aistar-au/vexcoder/commit/3ddbe33423fd601f41d318818776506120316515). The issue reports these SHA-256 values. Verify the corresponding bytes before replay.

| Reported input | SHA-256 |
| --- | --- |
| Binary at `3ddbe334` | `2d507920fe56875db098571a8b709c04ed75f1d55e4db0b6297f5a306cb0bb29` |
| `long-seed902-3ddbe334.tgz` | `25bcf3d5a83714feeb360433d6bf20fe78e8ff922498b481999219f8de2d287a` |
| `replay-request8.tgz` | `207a4da095f178b52a5c735503d62de5bd0a3d747e4493b4e757ec01498b942e` |

The [first repair report](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8080456016) adds `repair-last_line-3ddbe334.tgz`, reported SHA-256 `e7576d60439dac9908bef765a2ec854c9b95802c86c27b3f4d816f56ef813d29`. This archive is absent from the tracked fixtures. Keep it separate from the seed 902 trial.

### Independent read check

The [test-only patch](../tests/fixtures/runtime_spec/read-prerequisites.patch) reuses the [receiver from #503](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/src/api/client/tests/protocol.rs#L191-L219) on [the control](https://github.com/aistar-au/vexcoder/commit/7477698cb6e5e58dfd227676161bc488dcb15594). In a fresh disposable feature worktree at that control, set `PATCH` to the absolute path of the patch from the reviewed specification. Keep the existing manifests unchanged.

```bash
set -eu
test "$(git rev-parse HEAD)" = 7477698cb6e5e58dfd227676161bc488dcb15594
test -z "$(git status --porcelain)"
test "$(shasum -a 256 "$PATCH" | cut -d' ' -f1)" = ae52be7080f7da53a095a189091cb9df1f5be3a08efc4b91ab964a97cef40e15
git apply --check "$PATCH"
git apply "$PATCH"
cargo nextest run --locked --lib --no-fail-fast --success-output immediate --no-tests fail \
  -E 'test(/tests::(comparisons|token_budget|read_pages|read_cursor|read_evidence|two_readers|two_workspaces)::/) | test(a_request_has_only_the_fields_of_its_protocol)'
```

All 49 selected tests passed in 6.051 s (18.198 s with build and discovery, 1,074 filtered). Require both new tests by name. `both_receivers_can_reconstruct_every_source_byte` used 33, 74 and 196 pages at 1,200, 600 and 300 characters to recover 54,890 bytes. A mixed-width 717-byte file with tabs, CRLF, LF and no final LF took 2, 2 and 4 pages. Each page used both HTTP receivers. Compare call IDs, delivered IDs, projected lengths and digests. Follow only the delivered continuation across compaction. The receiver deliberately returns 400 to prevent a retry. The page driver separately simulates an accepted answer. These are deterministic checks of requests and state, with no model grade or measured server tokens.

`simultaneous_readers_in_one_workspace_keep_separate_edit_proof` ran two conversations against the same repeated text. Clearing one denied its ambiguous edit. The other changed only the first occurrence. File mode, index, HEAD and branch tip stayed unchanged. This exercises the edit operator. Keep the approval path and the integrated readback in the acceptance run.

### Integration evidence

These are comparisons of immutable Git objects and hosted jobs. The [merge checklist](https://github.com/aistar-au/vexcoder/pull/496) lives in the PR description. Recheck the actual bases and heads before integration.

| Input | What the evidence establishes |
| --- | --- |
| [e48c9069](https://github.com/aistar-au/vexcoder/commit/e48c9069682d6adc27b3764cf475c93fa10b9d65) and [1325587b](https://github.com/aistar-au/vexcoder/commit/1325587b80032b5a53b34bd8b4af306d74b9e975) | #496 had [11 successful jobs](https://github.com/aistar-au/vexcoder/pull/496/checks?sha=e48c9069682d6adc27b3764cf475c93fa10b9d65). #505 had [10](https://github.com/aistar-au/vexcoder/pull/505/checks?sha=1325587b80032b5a53b34bd8b4af306d74b9e975). #505 changes ADR-023, its amendment, the ADR-033 amendment, the index and the map. Recheck the decisions and inventory against main after #496. |
| [7477698c](https://github.com/aistar-au/vexcoder/commit/7477698cb6e5e58dfd227676161bc488dcb15594) and [f027a429](https://github.com/aistar-au/vexcoder/commit/f027a4296dde80f36236d27f40425b6fdf12e130) | The separated #503 review base matches the control in source, crates, manifests, lock, schemas and tests. Its ADR tree and the one at [cd839da6](https://github.com/aistar-au/vexcoder/commit/cd839da648facf1e79650d2aceedc18cb69d1b3b) match main at [0b43a89f](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383). This comparison supersedes the earlier six-path drift finding only for these trees. |
| [7357b8ec](https://github.com/aistar-au/vexcoder/commit/7357b8ec0fd50e044bcf38b70ae123ad3b594ad1) and [731451e2](https://github.com/aistar-au/vexcoder/commit/731451e2e574672a48b0e8630fd4c35b16657eb5) | The [deterministic report](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8081308016) separates response playback from live grading. The later fix retains real questions and the fitting suffix, checks both serialized formats and uses the pruned prefix for fallback. Keep the [two failing controls](REF-03-runtime-implementation.md#old-read-clearing). |
| [2054e7b9](https://github.com/aistar-au/vexcoder/commit/2054e7b92393c1586cd9513d7ff2b35f756736cd) and [a990ee1d](https://github.com/aistar-au/vexcoder/commit/a990ee1ddb2a790283395210bb0d4eeaa5cb5bfa) | Compare file identity across open handles and release or charge retained bytes before waking the next reader. The [native run](https://github.com/aistar-au/vexcoder/actions/runs/51884769384/job/160412260920) at `a990ee1d` passed the replacement and worker cases but failed printed evidence. |
| [fa20ecac](https://github.com/aistar-au/vexcoder/commit/fa20ecac02d6430e7ceaf1e50f1b8fcf03a3a1eb) | The evidence test now checks complete LF or CRLF blocks. The [Windows job](https://github.com/aistar-au/vexcoder/actions/runs/51886674782/job/160418362876) still failed in `a_command_runs_once_and_its_output_is_the_result`. It read `"ran \r\n"` instead of `"ran\r\n"`. Ten other jobs passed. Forty tests were left unrun after the failure. |
| [cd839da6](https://github.com/aistar-au/vexcoder/commit/cd839da648facf1e79650d2aceedc18cb69d1b3b) | The [redirect fixture](https://github.com/aistar-au/vexcoder/blob/cd839da648facf1e79650d2aceedc18cb69d1b3b/tests/runtime_integration/screen_tests.rs#L98-L111) removes the trailing space and still compares bytes. The native job now runs locked without fail-fast. [Hosted checks](https://github.com/aistar-au/vexcoder/pull/503/checks?sha=cd839da648facf1e79650d2aceedc18cb69d1b3b) apply to this head only. The published v1 discrepancy remains because its schema files match `36aaa03e`. |

**Native result at `cd839da6`.** The [Windows suite](https://github.com/aistar-au/vexcoder/actions/runs/51888475338/job/160424082961) ran all 1,282 selected tests. It reported 1,278 passes, four failures and two additional skips. The redirected-output case passed. The [fixture map](https://github.com/aistar-au/vexcoder/blob/cd839da648facf1e79650d2aceedc18cb69d1b3b/tests/source_edits.rs#L43-L59) uses the native spelling of a relative path. The search expected backslashes where the result used slashes. Both [edit lookups](https://github.com/aistar-au/vexcoder/blob/cd839da648facf1e79650d2aceedc18cb69d1b3b/tests/source_edits.rs#L150-L178) failed on missing keys for [slash-separated names](https://github.com/aistar-au/vexcoder/blob/cd839da648facf1e79650d2aceedc18cb69d1b3b/tests/source_edits.rs#L13-L15). The separate [resize assertion](https://github.com/aistar-au/vexcoder/blob/cd839da648facf1e79650d2aceedc18cb69d1b3b/tests/runtime_integration/screen_tests.rs#L128-L141) timed out waiting for one header and one input. Verify the path comparison and resize independently. These failures block that implementation head.

**Native result at [98ab5560](https://github.com/aistar-au/vexcoder/commit/98ab55600eaa021c882a62708b9a4264e28dabab).** The [source fixture](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/tests/source_edits.rs#L43-L64) compares repository-relative paths with consistent separators. The [resize test](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/tests/runtime_integration/screen_tests.rs#L121-L143) checks physical rows. The [Windows job](https://github.com/aistar-au/vexcoder/actions/runs/51890631474/job/160431013129) passed all 1,282 selected tests with two opt-in skips in 11 min 48 s using `--locked --no-fail-fast`. All [11 checks](https://github.com/aistar-au/vexcoder/pull/503/checks?sha=98ab55600eaa021c882a62708b9a4264e28dabab) passed. Both locked local runners passed 1,300 tests each. The [issue record](https://github.com/aistar-au/vexcoder/issues/502) separates the deterministic pruning result from live grades. This head uses review base `f027a429`. It does not include the P03 port or establish #500 acceptance.

**Independent reproduction.** On the specification checkout at [1e9b07ec](https://github.com/aistar-au/vexcoder/commit/1e9b07ece3f613c07365a5b3306497c6e08a7072), the [full reproduction](../tests/fixtures/runtime_audit/README.md#3-reproduce-from-the-remote) rebuilt tree `772d6481e821ce7b608024520f2a964f71d930e0`. Both locked runners passed 943 tests before applying the historical probes. Each headless format made one loopback request. The six probes produced the expected four failures on main and five on the combined tree. The wrapper passed in 182.62 s. This preserves the failure controls.

**Merge simulation.** With Git 2.56.1, `git merge-tree --write-tree --name-only e48c9069 1325587b` returned 0. Substituting `cd839da6` as the second argument returned 1. REF-04 and the map had content conflicts. ADR-055 had a modify/delete conflict. This compares #496 and #503 directly. The review base of #503 is `f027a429`. Repeating with `1e9b07ec` and `1325587b` produced a clean tree. Comparing `1e9b07ec` with `98ab5560` reproduced all three conflicts. At `e1852895` and `1325587b`, preview tree `610a6a4e3a1de67f661b9d7c38f45a89bb36accb` passed the 512-path inventory and 66-file ADR checks. The direct comparison of `e1852895` with `98ab5560` still conflicted in those same three paths. Repeat on the actual integrated main with P03, preserve ADR-055 and the accepted amendments, apply the current contract to REF-04, then regenerate the map from tracked files. Check clean automatic resolutions too, especially REF-02. An overlap on a historical comparison cannot establish the final conflict set.

**Pinned 901 evidence.** The [interrupted run](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8081308016) was ungraded. Its reported archive SHA-256 is `afceacb4ad137b9f63bd53290d8f4d767822e61a5024f2a966c3c4cd9ea85556`. The [separate run](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8081723670) on [3ddbe334](https://github.com/aistar-au/vexcoder/commit/3ddbe33423fd601f41d318818776506120316515) failed with five of six functions correct. Its reported archive SHA-256 is `8c00e0409eb25cc42f0907fc529f25648b6aae462265b479df3824aeb0c71918`. Both 901 and 902 produced the same incorrect edit before the first cut. The recorded shutdown error remains separate. The first `last_line` repair failed. Keep the incomplete control and remaining cells visible. Never infer live success from the edited project's passing tests or from replay.

**Reproduce the deterministic checks.** The five manifests at `cd839da6` and `98ab5560` retain all 256 entries from `36aaa03e` and add the two [response fixtures](https://github.com/aistar-au/vexcoder/blob/98ab55600eaa021c882a62708b9a4264e28dabab/tests/fixtures/runtime_contract/ingress/SHA256SUMS#L4-L10). The 22 complete responses in `long-901.json.gz` have archive SHA-256 `0e22681b783f111fdba40b92ae06e20c589c1e0db512d779cf7fcdca5694cbf0`. The digest for `repairs.json.gz` is `a1ad3a261a392007891150ea85b98d21de12558e80fefaa40104c0e0ae18847f`. These files are distinct from the operator archives above. Check each SHA256SUMS from its own directory. Confirm the twelve original cases, the two additional controls and the seven recorded cases by name before running the filters on the #503 checkout. Preserve unexpected failures and report skipped tests.

```bash
set -eu
test "$(git rev-parse HEAD)" = 98ab55600eaa021c882a62708b9a4264e28dabab
for suite in runtime_audit runtime_spec runtime_contract runtime_contract/inference runtime_contract/ingress
do
  (cd "tests/fixtures/$suite" && sha256sum -c SHA256SUMS)
done
cargo nextest list --locked --workspace --message-format json
cargo nextest run --locked --workspace --no-fail-fast --no-tests fail \
  -E 'test(/(admission::contract_tests|tests::(old_reads|known_reads)|session::cleared)::/) | test(cut_keeps_the_real_question_or_drops_the_pulse)'
cargo nextest run --locked --test runtime_integration --no-fail-fast --no-tests fail \
  -E 'test(/repairs::cases::/)'
```

Repeat at the integrated SHA after updating the pin. Confirm the [v1 receipt migration](REF-03-runtime-implementation.md#p03-schema-correctness). Run the full repository gates separately. No filtered run confers permission to merge.

### Issue fingerprints

Git commits cannot freeze a mutable issue. The following snapshot covers all 28 issues including closed #462, and 52 discussion comments through 2026-12-26 00:28:39 UTC. Each digest covers the state, body and ordered comment IDs and bodies returned by GitHub, excluding rendered HTML, reactions and author details. Recompute from the REST issue and all pages of comments. On mismatch inspect the edit, update the affected decision and repeat its checks. Preserve this snapshot as historical evidence.

```python
import hashlib, json
def fingerprint(issue, comments):
    def clean(s):
        return (s or "").replace("\r\n", "\n").rstrip()
    rows = sorted([[int(c["id"]), clean(c["body"])] for c in comments])
    data = [issue["state"], clean(issue["body"]), rows]
    return hashlib.sha256(json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode()).hexdigest()
```

| Issue | State | Updated UTC | Comments | SHA-256 |
| --- | --- | --- | ---: | --- |
| [#449](https://github.com/aistar-au/vexcoder/issues/449) | open | 2026-12-11T05:41:16Z | 2 | `e4df5e7ac6bde3e433c2b67a9738ed9eb4958317ac0b0c83b07fb14c5c5705f8` |
| [#450](https://github.com/aistar-au/vexcoder/issues/450) | open | 2026-12-12T09:29:51Z | 1 | `97e7b9eca79cfa503b53f777e0b516d96e962f3ec5df7d85ba384c2113817e4b` |
| [#451](https://github.com/aistar-au/vexcoder/issues/451) | open | 2026-12-12T00:26:58Z | 4 | `7cd823fc34daad3fc032b559c9f6b576004ece2388c5fca60927cbc5485fd9db` |
| [#452](https://github.com/aistar-au/vexcoder/issues/452) | open | 2026-12-12T10:02:30Z | 1 | `04477c13cf1c7a6a6b0072c78ab7e2698c2123753f18c5fcedca8640d3537373` |
| [#453](https://github.com/aistar-au/vexcoder/issues/453) | open | 2026-12-12T10:02:11Z | 1 | `924c657cb8997837a7304a859e4d306b91ae05575e5289df3bc1f0bbc725a36f` |
| [#454](https://github.com/aistar-au/vexcoder/issues/454) | open | 2026-12-11T05:41:15Z | 1 | `8b8401fc9d33603b85d68c2f2d8d1bbab74e82723344c882ea9bb50e333ecad3` |
| [#455](https://github.com/aistar-au/vexcoder/issues/455) | open | 2026-12-12T10:02:33Z | 1 | `fb88fd443abeb373190982190f166ee2e29a2c13c9de14139a914af952b9d850` |
| [#456](https://github.com/aistar-au/vexcoder/issues/456) | open | 2026-12-12T01:29:55Z | 4 | `b199cc3c47e6cf9d472e7591d304bd27ba49d9eee0c9c0250d2b6156c5b177d1` |
| [#457](https://github.com/aistar-au/vexcoder/issues/457) | open | 2026-12-11T05:41:43Z | 1 | `d1f10545952efbe3a3f992170917ecefba5286ad65880c998bd63ade19132c92` |
| [#458](https://github.com/aistar-au/vexcoder/issues/458) | open | 2026-12-12T10:02:35Z | 1 | `35b35b1b01293a9339b7bb7e4d62d16cc91e2ea6031cc27423956a99aba5f6f3` |
| [#459](https://github.com/aistar-au/vexcoder/issues/459) | open | 2026-12-12T10:02:38Z | 2 | `5e03154e5f0007b6f517ac49ac8eab49f6624006fcc06ea855978294ec997948` |
| [#460](https://github.com/aistar-au/vexcoder/issues/460) | open | 2026-12-11T09:23:04Z | 1 | `2c906f3a62697edcffa38d4a5f202209595f597f02694c6992d899625b17795e` |
| [#462](https://github.com/aistar-au/vexcoder/issues/462) | closed | 2026-12-12T06:33:53Z | 7 | `b5336415f6001161ee76106414188e34791ac49f7f726f97df88f13d0e7a42ab` |
| [#463](https://github.com/aistar-au/vexcoder/issues/463) | open | 2026-12-12T10:02:21Z | 1 | `c87178097b9a0224eefdd18319e1d28b9cc0c30fa50d8daba41acb6b3127dd52` |
| [#464](https://github.com/aistar-au/vexcoder/issues/464) | open | 2026-12-12T10:02:23Z | 2 | `3cfe52a2af713bcf6ac95c4b4f632f351dab58bf374b9cd2a186b9b087b2ad18` |
| [#465](https://github.com/aistar-au/vexcoder/issues/465) | open | 2026-12-12T10:02:18Z | 8 | `62f4d11ec6e487a25e3d7c3640b67723135b154d3e01d5a029f6f8d3a72ff576` |
| [#466](https://github.com/aistar-au/vexcoder/issues/466) | open | 2026-12-12T10:14:45Z | 3 | `366c731674279f8dc7b77cc5e864d7c0eda18fb7eafb12aaefc994e503058620` |
| [#467](https://github.com/aistar-au/vexcoder/issues/467) | open | 2026-12-12T10:02:25Z | 0 | `a0d84d979d8566e03356a1431f966f6d7c5a4c2decbf138f1610130f9d7ccca5` |
| [#468](https://github.com/aistar-au/vexcoder/issues/468) | open | 2026-12-12T10:02:14Z | 0 | `c41b8e7c6f144f1fd775ac158ff77ab20ed0073579ac1c12e61063c2f5d2b5e3` |
| [#469](https://github.com/aistar-au/vexcoder/issues/469) | open | 2026-12-12T10:02:27Z | 0 | `df238123667e4c5d8cd5e1096eea92c59662896359fa4a6af42a0bd7bad55053` |
| [#472](https://github.com/aistar-au/vexcoder/issues/472) | open | 2026-12-12T06:56:40Z | 2 | `a714ffa992215dd6669884965e940c1ba63c4e75c95480792b658f66eed94964` |
| [#474](https://github.com/aistar-au/vexcoder/issues/474) | open | 2026-12-12T09:29:48Z | 0 | `26974dbde2e6f28a197fa06657082562646cc13e3bd3f219ff72d4a7e1699c4f` |
| [#484](https://github.com/aistar-au/vexcoder/issues/484) | open | 2026-12-12T05:27:40Z | 0 | `b30a80eec8c710a63c13c2173a3954c1c077f57c4de991223f28440fb1204230` |
| [#485](https://github.com/aistar-au/vexcoder/issues/485) | open | 2026-12-12T06:32:29Z | 0 | `9e87d2071d28a13679a464ff4b82117489f426f1dccd8ad6a9123507b5959bcd` |
| [#489](https://github.com/aistar-au/vexcoder/issues/489) | open | 2026-12-12T07:13:43Z | 0 | `3bc74cd0dc717b521f9f7c9de8f05a6815bfdc1b6746412dcf15a90b3756d23c` |
| [#495](https://github.com/aistar-au/vexcoder/issues/495) | open | 2026-12-12T10:01:06Z | 0 | `c511ba7f433070baa2c5d1559fd96a87286887ef6304df2561a188aceb0939e8` |
| [#500](https://github.com/aistar-au/vexcoder/issues/500) | open | 2026-12-25T09:15:40Z | 1 | `27e3c41b5767a6a6a821950a6f40c09ccb4c3ca6846b5959f207bfe684a1b969` |
| [#502](https://github.com/aistar-au/vexcoder/issues/502) | open | 2026-12-26T00:28:39Z | 8 | `d90b8a89f8a0b576d008662888f1c8867426fddf44b6c1b51cd9840658d2f6cd` |

**Historical issue check.** The #500 fingerprint matched at that check. At 2026-12-26 00:44:43 UTC #502 was open with nine comments and digest `4745085acc6e1cb1aaea3b1c4a5aad6f6d05648be874cfd803d2db3804900df7`. Excluding only comment 8080456016 reproduces the eight-comment digest above.
