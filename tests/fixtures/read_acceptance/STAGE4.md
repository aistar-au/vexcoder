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
One directory per scheduled ID prevents a rerun from replacing a first
attempt in the scorecard. Keep original recordings immutable.

Freeze the actual host and build settings in profile.json before collecting
evidence. Include the SHA-256 of manifest.json as manifest, both client
digests as control and candidate, and the model, tokenizer, template,
backend, quantization, sampling, rng, reasoning, os, threads, host, cpu and
slot. Use immutable identifiers and independently verify their provenance.
Neither arm is selected by the generator.

Each attempt directory needs the files described under #502 in README.md.
Use 55eb721b as the worktree base. Also supply attempt.json with assignment
(the complete schedule row), profile (SHA-256 of profile.json), build, source,
complete and costs. Only complete original live recordings can earn credit.
The cost fields are shown in test_stage4.py. Use seconds from admission,
inclusive whole_input, and bytes for the memory fields. Record memory as
[seconds, bytes] pairs at both boundaries and at least every second. Supply
the group peak, swap growth, minimum available memory and maximum retained
bytes independently. Sampling gaps preclude a passing result.

## Interpretation

The report keeps 20 scheduled attempts per group per arm. Failed attempts
contribute to measured cost. Missing or incomplete evidence stays visible.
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
