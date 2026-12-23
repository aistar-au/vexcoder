#!/usr/bin/env bash
# Rebuild the historical sources in disposable copies. Never patch the checkout.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "$(git rev-parse --show-toplevel)"
case "${1:-}" in ""|--full) ;; *) echo "usage: bash $0 [--full]" >&2; exit 2 ;; esac
case "$(git branch --show-current)" in
  work/vexcoder-*) ;;
  *) echo "Use a fresh work/vexcoder-* sandbox checkout." >&2; exit 2 ;;
esac
base=0b43a89fb604ffddbc7fa9fc10e69b5102245383
stack=1882d12cf531dece2f10419f690a72bae4ca9567
heads=(
  b306b044f4f43d5282f685cd3f582a1523497ee8
  a009b8764a8a01f1e511b83cacaf7a6235714fdd
  6d8618981ec37544873bf753089c49143fcfd9fc
  57bb514eaa8082db57e4f6e7d466f9d84d2aa36a
  b7e064fbbc2f69955452a7251d1be09372cd609a
)
for rev in "$base" "$stack" "${heads[@]}"; do
  git cat-file -e "$rev^{commit}" || { echo "Missing $rev. Fetch the pinned inputs first." >&2; exit 1; }
done
test "$(git merge-base "${heads[3]}" "${heads[4]}")" = "$stack"
mkdir -p target
scratch="$(mktemp -d target/ref-02.XXXXXXXX)"
echo "Sources and logs in $scratch"
export CARGO_TARGET_DIR="$PWD/target" VEX_MODEL_TOKEN="" VEX_KEYRING_DISABLED=1
(
  export GIT_INDEX_FILE="$PWD/$scratch/index"
  git read-tree "$base"
  git checkout-index --all --prefix="$PWD/$scratch/main/"
  for head in "${heads[@]}"; do
    from=$base
    if [[ "$head" = "${heads[4]}" ]]; then from=$stack; fi
    echo "Apply $from..$head"
    git diff --no-ext-diff --binary --full-index "$from" "$head" -- . ':!TASKS/completed/REPO-RAW-URL-MAP.md' |
      git apply --3way --cached
  done
  tree="$(git write-tree)"
  echo "Combined tree $tree"
  test "$tree" = 772d6481e821ce7b608024520f2a964f71d930e0
  git checkout-index --all --prefix="$PWD/$scratch/combined/"
)
python3 "$here/compare_schemas.py" > "$scratch/schemas.txt"
cat "$scratch/schemas.txt"
diff -u "$here/schemas.txt" "$scratch/schemas.txt"
if [[ "${1:-}" = --full ]]; then
  (cd "$scratch/main" && python3 scripts/check_runtime_envelope.py)
  (
    cd "$scratch/combined"
    cargo check --locked --workspace --all-targets
    cargo nextest run --locked --no-fail-fast
    cargo test --locked --all-targets
    python3 scripts/check_runtime_envelope.py
    cargo build --locked --bin vex
  )
  python3 "$here/headless.py"
fi
for sample in main combined; do
  git apply --check --directory="$scratch/$sample" "$here/$sample.patch"
  git apply --directory="$scratch/$sample" "$here/$sample.patch"
  code=0
  log="$scratch/$sample.log"
  (cd "$scratch/$sample" && cargo test --locked --lib direction_audit_ -- --nocapture) > "$log" 2>&1 || code=$?
  echo "$sample exit $code"
  grep 'test result:' "$log" || tail -20 "$log"
  test "$code" = 101
  python3 - "$sample" "$log" <<'PY'
from pathlib import Path
import re
import sys

sample, path = sys.argv[1:]
output = Path(path).read_text()
expected = {
    "format": "ok",
    "ledger": "FAILED",
    "order": "FAILED",
    "requests": "ok" if sample == "main" else "FAILED",
    "result": "FAILED",
    "resume": "FAILED",
}
observed = re.findall(r"^test \S+::direction_audit_(\w+) \.\.\. (ok|FAILED)$", output, re.M)
if len(observed) != len(expected) or dict(observed) != expected:
    raise SystemExit(f"Unexpected probe results in {path}: {observed}")
for marker in ["unrelated read affected edit", "pulse 2 seq 3", "invalid_runtime_envelope",
               "left: Completed\n right: Cancelled", "one completion in the input\n  left: 2\n right: 1"]:
    if marker not in output:
        raise SystemExit(f"Missing assertion evidence in {path}: {marker}")
if sample == "combined" and "model requests\n  left: 2\n right: 1" not in output:
    raise SystemExit("Missing second request")
PY
done
echo "Historical probe results reproduced. Runtime acceptance remains open."
