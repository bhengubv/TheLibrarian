#!/usr/bin/env bash
# DOES THE SUITE CONTEXT MATTER, AND WHICH PART OF IT?
#
# Standalone, `spawn_exercise_sigchld_issue` fails under BOTH builds, twenty
# runs each. Inside 033's full suite it passes under gcc's and fails under
# ours, three runs, both orders. So something the other 483 tests do first is
# what lets it pass at all.
#
# This runs a PREFIX of the suite - every test whose name matches `$PRE`, in
# the suite's own order - and then the test itself, for each build, and says
# whether it passed. `$PRE` narrows until the context that matters is named.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
E=$(cd "$HERE/../033-libuv-built-and-tested" && pwd)
W=$E/uv-work
O=${O:-$HERE/work}
N=${N:-3}
PRE=${PRE:-^spawn_}
T=${T:-spawn_exercise_sigchld_issue}
mkdir -p "$O"
[ -s "$W/names.txt" ] || { echo "no names.txt; run 033 first"; exit 1; }

grep -E "$PRE" "$W/names.txt" | grep -vx "$T" > "$O/pre.txt"
echo "context: $(wc -l < "$O/pre.txt") tests matching $PRE, then $T"

cd "$E/uv-src" || exit 1
for i in $(seq 1 "$N"); do
  for which in gcc lib; do
    while read -r name; do
      [ -n "$name" ] || continue
      timeout 60 "$W/uv_run_tests_$which" "$name" > /dev/null 2>&1 < /dev/null
    done < "$O/pre.txt"
    timeout 60 "$W/uv_run_tests_$which" "$T" > "$O/c-$which.txt" 2>&1 < /dev/null
    rc=$?
    printf 'run %d  %-4s rc=%-4d %s\n' "$i" "$which" "$rc" \
      "$([ "$rc" = 0 ] && echo PASS || echo FAIL)"
  done
done
