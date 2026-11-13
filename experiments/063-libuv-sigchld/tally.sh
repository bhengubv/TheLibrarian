#!/usr/bin/env bash
# HOW OFTEN, under each build.
#
# `run.sh` prints what one run did; this one asks the only question that
# separates "a defect in librarian's output" from "this machine does not
# deliver SIGCHLD reliably": run the same body many times, ALTERNATING
# between the two builds so a machine that drifts drifts across both, and
# count.
#
# If the two counts are alike, the compiler is not the variable.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
E=$(cd "$HERE/../033-libuv-built-and-tested" && pwd)
T=$E/uv-src
W=$E/uv-work
O=${O:-$HERE/work}
N=${N:-20}
mkdir -p "$O"

for which in gcc lib; do
  [ -f "$W/libuv_$which.a" ] || { echo "no libuv_$which.a; run 033 first"; exit 1; }
  gcc -w -o "$O/repro-$which" -I "$T/include" -I "$T/src" \
    -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE \
    "$HERE/repro.c" "$W/libuv_$which.a" \
    -lpthread -ldl -lrt -lm -lutil || exit 1
done

declare -A pass fail hang
for which in gcc lib; do pass[$which]=0; fail[$which]=0; hang[$which]=0; done

cd "$T" || exit 1
for i in $(seq 1 "$N"); do
  for which in gcc lib; do
    timeout 30 "$O/repro-$which" > "$O/t-$which.txt" 2>&1 < /dev/null
    rc=$?
    case $rc in
      0) pass[$which]=$(( ${pass[$which]} + 1 )) ;;
      124) hang[$which]=$(( ${hang[$which]} + 1 )) ;;
      *) fail[$which]=$(( ${fail[$which]} + 1 )) ;;
    esac
  done
done

echo "######## $N runs each, alternating ########"
for which in gcc lib; do
  printf '%-4s pass=%-3d fail=%-3d hang=%-3d\n' \
    "$which" "${pass[$which]}" "${fail[$which]}" "${hang[$which]}"
done
