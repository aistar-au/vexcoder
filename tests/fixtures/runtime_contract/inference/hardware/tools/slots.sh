#!/bin/bash
# fitting and memory with several slots and the options for experts. No live run beside it
W=PATH; cd $W; M=MODEL_FILE; O=fit-slots.txt
[ -e $O ] && { echo "$O exists"; exit 1; }
pgrep -f 'NAME-server|\./runs.sh /tmp' >/dev/null && { echo "a run is going on"; exit 1; }
f(){ echo "== fit-params $*"; timeout 300 build/bin/NAME-fit-params -m $M --device none --no-repack "$@" 2>&1 | grep -E 'fit_impl|fit_params|^-c|error'; }
{ f -c 8192 -np 1; f -c 8192 -np 2; f -c 8192 -np 4; f -c 8192 -np 2 -no-kvu; f -np 1; f -np 4; f -np 4 -no-kvu
  f -c 8192 -np 1 --cpu-moe; f -c 8192 -np 1 --n-cpu-moe 24; f --cpu-moe; f --fit-target 2500 --fit-ctx 8192; f --fit-target 3437 --fit-ctx 2048; } > $O
oom(){ grep -h oom_kill /sys/fs/cgroup/memory/memory.oom_control /sys/fs/cgroup/memory.events 2>/dev/null | tr '\n' ' '; }
oom; echo
python3 run2_slots.py | tee memory-slots.txt
oom; echo
