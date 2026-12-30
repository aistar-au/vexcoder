# Read matrix for [#500](https://github.com/aistar-au/vexcoder/issues/500)

This branch ports the read counters and measurement driver from
[75fba951](https://github.com/aistar-au/vexcoder/commit/75fba951591c2decfae7fc4ec9082d5c36e45eed)
onto [7faaa7ed](https://github.com/aistar-au/vexcoder/commit/7faaa7ed0d4a358b3820501cbd772587dcf39a50).
The [benchmark protocol](../../../../../TASKS/REF-03-upstream.md#benchmark-protocol)
defines the 15 tasks, two API protocols, two reader limits, cold and warm
servers and two repeats. The 240 assignments use the same source revision,
[c7041a7b](https://github.com/aistar-au/vexcoder/commit/c7041a7b3fbf13b4b43589b52ca6fcbb88046717).

## Scripted checks

Run from the repository root. Use a full clone for SOURCE. The preview test
uses the production patch proposal and checks the original bytes again.

```bash
set -eu
F=tests/fixtures/runtime_contract/inference/issue500
export SOURCE="$PWD" VEX="${CARGO_TARGET_DIR:-target}/debug/vex"
export VEX="$(python3 -c 'import pathlib,sys;print(pathlib.Path(sys.argv[1]).resolve())' "$VEX")"
cargo build --locked --bin vex
PREVIEW=$(cargo test --locked --lib --no-run --message-format=json |
  python3 -c 'import json,sys; print(next(o["executable"] for o in map(json.loads,sys.stdin) if o.get("executable") and o["target"]["name"]=="vexcoder"))')
export PREVIEW
OUT=$(mktemp -d)
python3 -B -m unittest discover -s "$F" -p test_matrix.py
python3 -B "$F/real_edits.py" mock "$OUT/scripted"
python3 -B "$F/preflight.py" "$OUT/prompts"
```

The preflight collects 120 first requests. Count each saved request with
the server endpoint for that API. Verify one slot and both window sizes.
Reserve output, margin and two results before deciding whether the selected
profile fits. Measure the full workload under the memory cap, including the
client, driver and server. Keep the model, template, seed, CPU placement
and server options fixed.

## Measurements

Run the protocol command with a fresh output directory and STOP_AT set to
the absolute start deadline in Unix seconds. The driver checks the deadline
before each row and again before submission. Each row has its own record.
The driver grades both repeats of locate before the other tasks. Retain
partial rows in place. Use separate directories for additional windows.

One client serves one pulse. VEX_READ_METRICS=1 records bytes read through
the source reader, retained bytes at the accepted pulse end and the peak
reservation. The OS counter measures storage bytes for the client process.
The process tree RSS includes shared pages in each process. Missing values
stay null. The measured interval runs from pulse submission to the final
envelope. Harness time includes setup, verification and token counting.
Use paired times only when both rows have complete measurements and correct
answers. Keep the combined lookup and repeat separate from the matrix.
