#!/bin/bash
# hardware.sh OUT LAYERS "SCENE PROTOCOL SEED"...: the same tasks on other hardware, on Linux and macOS.
# LAYERS is cpu (no graphics processor), a number of layers for the graphics processor, or all.
# SERVER=program of the props server  MODEL=model file  VEX=program (default: target/release/vex)
# WINDOW (8192), PORT (8080). Only the options of the server differ between two setups.
# Finished runs are skipped. A file OUT/STOP ends the queue after the current run.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../../.." && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
layers=$2
shift 2
: "${SERVER:?names the server program}" "${MODEL:?names the model file}"
VEX=${VEX:-$repo/target/release/vex}
PORT=${PORT:-8080}
case $layers in
  cpu) place="--device none" ;;
  all) place="-ngl 999" ;;
  *[!0-9]* | "") echo "LAYERS is cpu, a number or all"; exit 2 ;;
  *) place="-ngl $layers" ;;
esac
options="$place --no-repack --ctx-size ${WINDOW:-8192} --parallel 1 --cache-ram 0 --jinja"
unset HTTP_PROXY HTTPS_PROXY ALL_PROXY http_proxy https_proxy all_proxy
sum() { if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -c1-64; }
swap() { sysctl -n vm.swapusage 2> /dev/null || awk '/^Swap/ {printf "%s ", $0}' /proc/meminfo; }
machine() { sysctl -n machdep.cpu.brand_string hw.memsize 2> /dev/null || grep -m1 "model name" /proc/cpuinfo; }

if curl -s -m 2 "http://127.0.0.1:$PORT/health" > /dev/null; then
  echo "a server is running on port $PORT, stop it first"
  exit 1
fi
if [ ! -s "$out/setup.txt" ]; then
  {
    echo "commit: $(git -C "$repo" rev-parse HEAD)"
    echo "changed files: $(git -C "$repo" status --porcelain --untracked-files=no | wc -l | tr -d ' ')"
    echo "program: $(sum "$VEX")"
    echo "model: $(basename "$MODEL") $(wc -c < "$MODEL" | tr -d ' ') bytes $(sum "$MODEL")"
    echo "server: $("$SERVER" --version 2>&1 | grep -m1 version || true) $(sum "$SERVER")"
    echo "server options: $options --seed SEED"
    echo "system: $(uname -srm)"
    echo "machine: $(machine | tr '\n' ' ')"
  } > "$out/setup.txt.new"
  mv "$out/setup.txt.new" "$out/setup.txt"
fi
grep -qF "server options: $options --seed SEED" "$out/setup.txt" || { echo "$out has runs with other options"; exit 1; }
cat "$out/setup.txt"
# Compiled before the server has the memory.
[ -n "${RECORDER:-}" ] || (cd "$repo" && cargo test --test runtime_integration --no-run)
recorder() {
  if [ -n "${RECORDER:-}" ]; then
    "$RECORDER" "$@"
  else
    cargo test --quiet --test runtime_integration -- "$@"
  fi
}

server=
trap '[ -z "$server" ] || kill "$server" 2> /dev/null || true' EXIT
for job in "$@"; do
  read -r scene protocol seed <<< "$job"
  run=$scene-$seed-$protocol
  [ ! -s "$out/$run.record.json" ] || continue
  [ ! -e "$out/STOP" ] || { echo "stopped before $job"; exit 0; }
  before=$(swap)
  # shellcheck disable=SC2086
  "$SERVER" -m "$MODEL" --alias local/default --host 127.0.0.1 --port "$PORT" $options --seed "$seed" > "$out/$run.server.log" 2>&1 &
  server=$!
  until curl -sf "http://127.0.0.1:$PORT/health" > /dev/null; do
    kill -0 "$server" || { tail -5 "$out/$run.server.log"; exit 1; }
    sleep 1
  done
  start=$(date +%s)
  (cd "$repo" && LIVE_SCENE=$scene LIVE_PROTOCOL=$protocol LIVE_SERVER=http://127.0.0.1:$PORT \
    LIVE_RECORD=$out/$run.record.json LIVE_PROGRAM=$VEX \
    recorder record_a_task_of_a_real_model --ignored --nocapture) > "$out/$run.txt" 2>&1 &
  recording=$!
  peak=0
  while kill -0 "$recording" 2> /dev/null; do
    now=$(ps -o rss= -p "$server" | tr -d ' ')
    [ "${now:-0}" -le "$peak" ] || peak=$now
    sleep 2
  done
  wait "$recording" || echo "the recorder failed, see $out/$run.txt"
  seconds=$(($(date +%s) - start))
  kill "$server"
  wait "$server" 2> /dev/null || true
  server=
  verdict=$(grep -E "^$scene (ChatCompat|MessagesV1): " "$out/$run.txt" || echo "no verdict")
  echo "$run | $layers | $verdict | ${seconds} s | server memory $((peak / 1024)) MiB | swap before: $before | swap after: $(swap)" | tee -a "$out/runs.txt"
done
echo "An empty list [] is a passed run. Every other entry names a cause."
