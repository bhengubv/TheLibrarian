#!/usr/bin/env bash
# THE SUITE'S OWN TEST, MANY TIMES, ALTERNATING.
#
# `tally.sh` runs a cut-down body of my own writing; this runs the real thing
# through libuv's own runner - the same oracle 033's suite uses - so nothing
# about my version of the test can be the explanation.
#
# Alternating, because a machine that drifts must drift across both builds.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
E=$(cd "$HERE/../033-libuv-built-and-tested" && pwd)
W=$E/uv-work
O=${O:-$HERE/work}
N=${N:-20}
T=${T:-spawn_exercise_sigchld_issue}
mkdir -p "$O"

for which in gcc lib; do
  [ -x "$W/uv_run_tests_$which" ] || { echo "no uv_run_tests_$which"; exit 1; }
done

declare -A pass fail hang
for which in gcc lib; do pass[$which]=0; fail[$which]=0; hang[$which]=0; done

cd "$E/uv-src" || exit 1
for i in $(seq 1 "$N"); do
  for which in gcc lib; do
    timeout 60 "$W/uv_run_tests_$which" "$T" > "$O/s-$which.txt" 2>&1 < /dev/null
    rc=$?
    case $rc in
      0) pass[$which]=$(( ${pass[$which]} + 1 )) ;;
      124) hang[$which]=$(( ${hang[$which]} + 1 )) ;;
      *) fail[$which]=$(( ${fail[$which]} + 1 )) ;;
    esac
  done
done

echo "######## $T, $N runs each, alternating ########"
for which in gcc lib; do
  printf '%-4s pass=%-3d fail=%-3d hang=%-3d\n' \
    "$which" "${pass[$which]}" "${fail[$which]}" "${hang[$which]}"
done
