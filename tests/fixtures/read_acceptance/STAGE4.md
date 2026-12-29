# REF-06 stage 4 offline fixtures

From this directory use a fresh directory for each manifest.

```sh
python3 -B stage4.py prepare /path/to/fresh-fixtures
python3 -B stage4.py validate /path/to/fresh-fixtures
python3 -B stage4.py score /path/to/fresh-fixtures /path/to/recordings
```

These commands never start a client or a server. The first two require local
Git objects 55eb721b and 72d14017. They verify the archive digest and the
three original Rust files before constructing any expected changes. Keep
the historical five-of-six output as a failing control only.

Each workload has the verbatim instruction and three whole files in each
of before/ and expected/. In a separate clean checkout of 55eb721b, apply
only the before/ files. For each repair run its exact Rust test on both
versions. Require one failure on the input and one pass on the restoration.
Use the following selection for the six renames. Require a nonempty result
from each module.

```sh
cargo test --offline --locked --lib -- tools::scan:: tools::pages:: state::conversation::tests::patch
```

## Recordings

The schedule has 320 first attempts. Both arms share a pair ID. The starting
arm alternates within each group. An ungraded warm-up belongs outside its
row. Preserve interruptions, setup failures and repetitions separately.
Keep original recordings immutable in separate directories named by
assignment ID. A directory name alone cannot establish provenance.

Freeze the actual host and build settings in profile.json before collecting
evidence. Include the SHA-256 of manifest.json as manifest, both client
digests as control and candidate, and the model, tokenizer, template,
backend, quantization, sampling, rng, reasoning, os, threads, host, cpu and
slot. The slot count must be the integer 1 in the profile and every
recording. Independently verify the origin of the profile and capture IDs.
Neither arm is selected by the generator.

Each attempt directory needs the files described under #502 in README.md.
Use 55eb721b as the worktree base. Also supply attempt.json with assignment
(the complete schedule row), profile (SHA-256 of profile.json), build, source,
complete, costs and manifest_sha256. For live results use source `live`.
The digest covers the exact bytes of recording.json.

For an interrupted assignment, set `source` to `interrupted`, `complete` to
false, `costs` to an empty object and `reason` to the interruption category.
Record a cancelled verdict and the inventory of every available file. The
last exchange may be incomplete. The checker validates the recorded IDs
and digests. It counts the assignment as ungraded in its original group
of 20. The group remains ineligible for release.

- recording.json holds an independent capture ID (`id`), `started_ns`
  (positive Unix time in nanoseconds), `assignment` (the scheduled ID),
  `profile`, `build`, `slot` and `files`. Map every relative file path to
  its lowercase SHA-256 in `files`. Omit only attempt.json and recording.json.
- Each round-NN directory holds the raw request.json, response.sse and
  exchange.json. Record an independent exchange `id`, recording ID
  (`recording`), `started_ns` and zero-based `ordinal` at capture time.
- verdict.json links `recording` and `assignment` to the recorded
  `status` of `verified`, `failed`, `unverified`, `cancelled` or `limit`.
  For the control retain the independent grader's verdict. A successful
  pulse end alone does not establish a verified result.

Before grading, the checker rejects a missing assignment or verdict, a
missing raw exchange, a digest mismatch, an invalid slot count or reuse
of an ID, raw file or timed exchange. Identical requests and replies can
occur independently. Preserve the original capture metadata outside this
directory for review. These checks cannot authenticate a fabricated capture
with newly assigned IDs, times and digests.

The cost fields are shown in test_stage4.py. Use seconds from admission,
inclusive whole_input, and bytes for the memory fields. Record memory as
[seconds, bytes] pairs at both boundaries and at least every second. Supply
the group peak, swap growth, minimum available memory and maximum retained
bytes independently. Sampling gaps preclude a passing result.

## Interpretation

The report keeps 20 scheduled attempts per group per arm. Failed attempts
contribute to measured cost. After the recording checks pass, incomplete
traces remain visible as ungraded.
The report uses weighted cache reuse, nearest-rank p95, matched correct pairs
for timings, and trapezoidal integration for GiB-hours. Unknown denominators
remain unavailable. The 18/20 comparison is a proposal pending review.
A passing calculation grants no approval to begin the study or widen the
profile. This sample is separate from #500 and #502.

The offline checks cover native streamed calls. Written calls and incomplete
captures need independent review. A clipped response without a complete
exchange cannot earn credit. Preserve its recorded outcome separately.
For long, the checker conservatively requires the recorded before and after
reads for every rename. Keep a gate stop with no final model read visible for
review against the agreed readback policy.

### Host profiles

For several hosts, replace `profile.json` with `profiles/<host>.json`, one file
per machine. Each attempt identifies the exact profile bytes by SHA-256.
Both clients in a pair must use the same profile. The model, tokenizer,
template, backend, quantization, sampling, random number generator, reasoning
settings and fixture manifest match across hosts.

Record the distinct source revisions as
`control_commit` and `candidate_commit` in every profile, including single-host
archives. Use the same two full lowercase 40-character Git IDs across the sample.
Each host records its own binary digests in `control` and `candidate`, plus
its operating system, processor and thread count.

The checker verifies capture identities across the entire archive. Read
`by_host` for paired timing, elapsed totals and GiB-hours. These fields are
empty at group level when a group spans machines. The 20 first attempts
per client still determine each group's accuracy.
