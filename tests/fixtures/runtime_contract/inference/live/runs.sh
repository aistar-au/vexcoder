#!/bin/bash
# runs.sh OUT "SCENE PROTOCOL SEED"... : recorded runs one after the other, a fresh server each. Finished runs are skipped.
# VEX=program  SERVER=program of the props server  MODEL=model file  REPO=checkout of the revision of the program (default: this one)  PORT, WINDOW
H=$(cd "$(dirname "$0")" && pwd); OUT=$(mkdir -p "$1" && cd "$1" && pwd); shift; export VEX SERVER MODEL REPO=${REPO:-$(cd "$H/../../../../.." && pwd)} PYTHONDONTWRITEBYTECODE=1
PORT=${PORT:-8080}; export OPTIONS="--device none --no-repack --ctx-size ${WINDOW:-8192} --parallel 1 --cache-ram 0 --jinja -lv 4"; unset HTTP_PROXY HTTPS_PROXY http_proxy https_proxy ALL_PROXY all_proxy
curl -s -m 2 http://127.0.0.1:$PORT/health >/dev/null && { echo "a server is running, stop"; exit 1; }
# The scene `survey` always asks about the same revision of this repository.
export SOURCE=$OUT/source; [ -d "$SOURCE" ] || { mkdir "$SOURCE" && git -C "$REPO" archive cf25281c9c3e7b6cf566c433ac0cf9a1356a0e86 src Cargo.toml README.md | tar -x -C "$SOURCE" || exit 1; }
[ -s "$OUT/setup.json" ] || python3 "$H/setup.py" write "$OUT/setup.json" || exit 1
for job in "$@"; do set -- $job; O=$OUT/$1-$3; mkdir -p "$O"; [ -s "$O/$2.run.json" ] && continue; [ -e "$OUT/STOP" ] && { echo "stopped before $job"; exit 0; }
 python3 "$H/setup.py" check "$OUT/setup.json" || exit 1
 "$SERVER" -m "$MODEL" --alias local/default --host 127.0.0.1 --port $PORT $OPTIONS --seed $3 > "$O/$2.server.log" 2>&1 & pid=$!
 until curl -sf http://127.0.0.1:$PORT/health >/dev/null; do kill -0 $pid || exit 1; sleep 1; done
 load=$(cut -d' ' -f1 /proc/loadavg); t0=$(date +%s)
 SCENE=$1 timeout 2400 python3 "$H/scenes.py" record "$O" $2 http://127.0.0.1:$PORT; code=$?
 t1=$(date +%s); peak=$(awk '/VmHWM/{print int($2/1024)}' /proc/$pid/status); private=$(awk '/RssAnon/{print int($2/1024)}' /proc/$pid/status); disk=$(awk '/^read_bytes/{print int($2/1048576)}' /proc/$pid/io); kill $pid; wait $pid 2>/dev/null
 printf '{"scene":"%s","protocol":"%s","seed":%d,"recorder_exit":%d,"seconds":%d,"peak_mib":%d,"private_mib":%d,"disk_read_mib":%d,"load_before":%s}\n' $1 $2 $3 $code $((t1-t0)) $peak $private $disk $load | tee "$O/$2.run.json"
done; echo runs-done
