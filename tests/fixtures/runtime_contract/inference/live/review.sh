#!/bin/bash
# review.sh OUT RESULTS...: checks published records without a model. For each folder with
# records it unpacks them into OUT, compares the SHA-256 sums and judges every run again.
# A run that fails is a result, not an error of this script. A sum that differs is an error.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ -z "$(ls -A "$out")" ] || { echo "$out is not empty"; exit 2; }
shift
export PYTHONDONTWRITEBYTECODE=1
for results in "$@"; do
  results=$(cd "$results" && pwd)
  name=$(echo "${results#*/live/results/}" | tr / -)
  mkdir -p "$out/$name/flat" "$out/$name/runs"
  for record in "$results"/*.record.json*; do
    file=$(basename "$record" .gz)
    case $record in
      *.gz) gzip -dc "$record" > "$out/$name/flat/$file" ;;
      *) cp "$record" "$out/$name/flat/$file" ;;
    esac
    run=${file%.record.json}
    mkdir -p "$out/$name/runs/${run%-*}"
    cp "$out/$name/flat/$file" "$out/$name/runs/${run%-*}/${run##*-}.record.json"
  done
  python3 - "$results" "$out/$name/flat/verdicts.json" <<'P'
import glob, json, sys
found = {}
for name in glob.glob(sys.argv[1] + "/verdicts*.json"):
    found.update(json.load(open(name)))
if found:
    json.dump(found, open(sys.argv[2], "w"), indent=1)
P
  echo "== $name"
  (cd "$out/$name/flat" && awk '!/as recorded/ {print $1 "  " $2}' "$results/records.sha256" | sha256sum --check --quiet --ignore-missing && echo "sums are right")
  python3 "$here/scenes.py" table "$out/$name"/runs/* > "$out/$name/table.txt" 2>&1 || true
  cat "$out/$name/table.txt"
done
