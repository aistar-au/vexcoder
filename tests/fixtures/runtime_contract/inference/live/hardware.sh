#!/bin/bash
# hardware.sh OUT LAYERS "SCENE PROTOCOL SEED"...: the same tasks on other hardware, on Linux and macOS.
# LAYERS is cpu (no graphics processor), a number of layers for the graphics processor, or all.
# SERVER=program of the props server  MODEL=model file  VEX=program (default: target/release/vex)
# WINDOW (8192), PORT (8080), START (600, seconds that the server may take to load the model).
# Only the options of the server differ between two setups.
# A finished run is skipped while its record has the noted sum. Other files of a run are kept as .unfinished.
# A file OUT/STOP ends the queue after the current run.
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
options="$place --no-repack --ctx-size ${WINDOW:-8192} --parallel 1 --cache-ram 0 --jinja -lv 4"
unset HTTP_PROXY HTTPS_PROXY ALL_PROXY http_proxy https_proxy all_proxy
sum() { if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -c1-64; }
swap() { sysctl -n vm.swapusage 2> /dev/null || awk '/^Swap/ {printf "%s ", $0}' /proc/meminfo; }
# The libraries that the running server has loaded, without those of the system, each with its sum.
libraries() {
  if [ -r "/proc/$1/maps" ]; then awk '{print $6}' "/proc/$1/maps"; else lsof -p "$1" -Fn 2> /dev/null | sed -n 's/^n//p'; fi |
    grep -E '\.(so|dylib)[0-9.]*$' | grep -vE '^/(usr/)?lib|^/System' | sort -u | while read -r file; do echo "$(basename "$file") $(sum "$file")"; done
}
# Buffers on a graphics processor, from the log of the server: "NAME KIND MiB". Memory of the host is left out.
buffers() {
  sed -nE 's/.*[ :]([A-Za-z0-9_]+) +(model|KV|compute) buffer size = +([0-9.]+) MiB.*/\1 \2 \3/p' "$1" |
    grep -vE '^(CPU|BLAS|AMX|[A-Za-z0-9]+_Host )' | awk '{last[$1 " " $2] = $3} END {for (b in last) print b, last[b]}' | sort
}
# The server names the number of layers that was asked for, also without a graphics processor.
# So a setup is right only if the buffers show it too.
placed() {
  model=$(buffers "$1" | grep -c ' model ' || true)
  count=$(sed -nE 's/.*offloaded ([0-9]+)\/([0-9]+) layers.*/\1 \2/p' "$1" | tail -1)
  case $layers in
    cpu) [ -z "$(buffers "$1")" ] ;;
    all) [ "$model" -gt 0 ] && [ -n "$count" ] && [ "${count% *}" = "${count#* }" ] ;;
    0) [ "$model" -eq 0 ] ;;
    *) [ "$model" -gt 0 ] && [ "${count% *}" = "$layers" ] ;;
  esac
}
machine() { sysctl -n machdep.cpu.brand_string hw.memsize 2> /dev/null || grep -m1 "model name" /proc/cpuinfo; }

if curl -s -m 2 "http://127.0.0.1:$PORT/health" > /dev/null; then
  echo "a server is running on port $PORT, stop it first"
  exit 1
fi
# Made anew each time, so that a folder never mixes two programs, models, servers or setups.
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
if [ ! -s "$out/setup.txt" ]; then
  mv "$out/setup.txt.new" "$out/setup.txt"
elif ! diff "$out/setup.txt" "$out/setup.txt.new"; then
  echo "$out has runs of another setup. Use a new folder."
  exit 1
fi
rm -f "$out/setup.txt.new"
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
  record=$out/$run.record.json
  if [ -s "$record" ] && [ "$(cat "$record.sha256" 2> /dev/null)" = "$(sum "$record")" ]; then continue; fi
  [ ! -e "$out/STOP" ] || { echo "stopped before $job"; exit 0; }
  old=$(date +%s).unfinished
  for file in "$record" "$record.sha256" "$out/$run.txt" "$out/$run.server.log"; do
    [ ! -e "$file" ] || mv "$file" "$file.$old"
  done
  before=$(swap)
  # shellcheck disable=SC2086
  "$SERVER" -m "$MODEL" --alias local/default --host 127.0.0.1 --port "$PORT" $options --seed "$seed" > "$out/$run.server.log" 2>&1 &
  server=$!
  limit=$(($(date +%s) + ${START:-600}))
  until curl -sf -m 5 "http://127.0.0.1:$PORT/health" > /dev/null; do
    kill -0 "$server" || { tail -5 "$out/$run.server.log"; exit 1; }
    [ "$(date +%s)" -lt "$limit" ] || { echo "the server was not ready in ${START:-600} s, see $out/$run.server.log"; exit 1; }
    sleep 1
  done
  if ! placed "$out/$run.server.log"; then
    echo "$run: the server did not place the model as asked ($layers). It reports:"
    grep -E "offloaded|buffer size" "$out/$run.server.log" || echo "nothing"
    exit 1
  fi
  libraries "$server" > "$out/libraries.txt.new"
  [ -e "$out/libraries.txt" ] || cp "$out/libraries.txt.new" "$out/libraries.txt"
  diff "$out/libraries.txt" "$out/libraries.txt.new" || { echo "the server has loaded other libraries than before"; exit 1; }
  rm "$out/libraries.txt.new"
  start=$(date +%s)
  (cd "$repo" && LIVE_SCENE=$scene LIVE_PROTOCOL=$protocol LIVE_SERVER=http://127.0.0.1:$PORT \
    LIVE_RECORD=$record LIVE_PROGRAM=$VEX \
    recorder record_a_task_of_a_real_model --ignored --nocapture) > "$out/$run.txt" 2>&1 &
  recording=$!
  peak=0
  while kill -0 "$recording" 2> /dev/null; do
    now=$(ps -o rss= -p "$server" | tr -d ' ')
    [ "${now:-0}" -le "$peak" ] || peak=$now
    sleep 2
  done
  if wait "$recording" && [ -s "$record" ]; then
    sum "$record" > "$record.sha256"
  else
    echo "the recorder failed, see $out/$run.txt"
  fi
  seconds=$(($(date +%s) - start))
  kill "$server"
  wait "$server" 2> /dev/null || true
  server=
  verdict=$(grep -E "^$scene (ChatCompat|MessagesV1): " "$out/$run.txt" || echo "no verdict")
  device=$(buffers "$out/$run.server.log" | awk '{mib += $3; text = text " " $1 " " $2 " " $3} END {if (NR) printf "%d MiB:%s", mib, text; else printf "none"}')
  # At its end the server prints the memory of each device: the total that it may use, free and used.
  grep -E "memory_breakdown.*\|   - |recommendedMaxWorkingSetSize" "$out/$run.server.log" > "$out/$run.memory.txt" || true
  echo "$run | $layers | $verdict | ${seconds} s | server memory $((peak / 1024)) MiB | buffers on the graphics processor $device | swap before: $before | swap after: $(swap)" | tee -a "$out/runs.txt"
done
echo "An empty list [] is a passed run. Every other entry names a cause."
