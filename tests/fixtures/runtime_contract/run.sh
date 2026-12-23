#!/usr/bin/env bash
# Usage: run.sh baseline|prototype|control|p00
# Applies patches to a disposable checkout of the pinned base. baseline and prototype compare the
# receipt. control plants a second parser in the prototype and succeeds only if a test catches it.
set -euo pipefail

base=0b43a89fb604ffddbc7fa9fc10e69b5102245383
here="$(cd "$(dirname "$0")" && pwd)"
case "${1:-}" in
  baseline) patches=(probes.patch); filters=(contract_probe plan_00) ;;
  prototype) patches=(prototype.patch); filters=(contract_probe plan_00 runtime::task_run runtime::delivery runtime::model_budget strict_json conversation::results cut_note text_normaliser written_calls tool_evidence::tests) ;;
  p00) patches=(prototype.patch) ;;
  control) patches=(prototype.patch planted-parser.patch) ;;
  *) echo "usage: run.sh baseline|prototype|control|p00" >&2; exit 2 ;;
esac

(cd "$here" && shasum -a 256 -c SHA256SUMS)
root="$(git -C "$here" rev-parse --show-toplevel)"
work="$(mktemp -d)"
trap 'cd /; git -C "$root" worktree remove --force "$work/src" >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
git -C "$root" worktree add --quiet --detach "$work/src" "$base"
cd "$work/src"
for patch in "${patches[@]}"; do git apply "$here/$patch"; done

if [ "$1" = p00 ]; then
  # Reuse the exact production regressions with the prototype's separate ingress.
  fix=d7a176c768d0c3898f78d51c595c96444adfad01
  git cat-file -e "$fix^{commit}" || { echo "Fetch the P00 commit $fix first" >&2; exit 1; }
  git archive "$fix" src/runtime/context/tests/early_stop.rs \
    src/runtime/context/tests/early_stop/round.rs src/state/conversation/tests/abandon.rs | tar -xf -
  # The prototype extends the result variant. Supply its two absent optional
  # fields on the two constructed records without changing any assertions.
  fixture=src/state/conversation/tests/abandon.rs
  awk '{ print } /entries.push\(PulseEntry::ToolResult \{/ {
      print "        evidence: None, duration_ms: None,"
      n++
  } END { if (n != 2) exit 1 }' "$fixture" > "$work/abandon.rs"
  mv "$work/abandon.rs" "$fixture"
  printf '\nmod early_stop;\n' >> src/runtime/context/tests.rs
  printf '\nmod abandon;\n' >> src/state/conversation/tests/mod.rs
  cargo test --locked --lib -- runtime::context::tests::early_stop:: \
    state::conversation::tests::abandon:: --test-threads=1 --show-output | tee "$work/p00.log"
  grep -q '^test result: ok\. 6 passed; 0 failed; 0 ignored;' "$work/p00.log"
  echo "P00 passed on the prototype"
  exit 0
fi

if [ "$1" = control ]; then
  cargo test --locked --test ingress_boundary_tests
  if cargo test --locked --lib plan_00_one_call_three_consumers > "$work/actual.txt" 2>&1; then
    echo "the planted parser was not caught" >&2
    exit 1
  fi
  grep 'plan_00_one_call_three_consumers ... FAILED' "$work/actual.txt"
  echo "control passed: the scan misses the planted parser and the behavior test catches it"
  exit 0
fi

{
  for filter in "${filters[@]}"; do
    cargo test --locked --lib "$filter" -- --nocapture --test-threads=1 2>/dev/null || true
  done
  # The scan counts provider words outside the ingress. It fails on main.
  cargo test --locked --test ingress_boundary_tests -- --test-threads=1 > "$work/scan.txt" 2>/dev/null || true
  sed -nE 's/^(src\/[^:]+):[0-9]+: (.*)/outside the ingress: \1 \2/p' "$work/scan.txt" | LC_ALL=C sort | uniq -c | sed -E 's/^ +//'
  grep '^test ' "$work/scan.txt"
} | sed -E '/^$/d; s/; [0-9]+ filtered out; finished in .*//; s/[[:space:]]+$//' > "$work/actual.txt"
diff -u "$here/results-$1.txt" "$work/actual.txt"
echo "$1 receipt matches"
