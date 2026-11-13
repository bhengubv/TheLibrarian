#!/usr/bin/env bash
# IS IT THE COMPILER OR IS IT THE ORDER?
#
# `suite-windows.sh` runs the whole suite with g++'s build first and ours
# second, and one test - `spawn_exercise_sigchld_issue` - failed on our side
# and not on g++'s, twice in a row. Run on its own it fails under BOTH, so
# "flake" is not an answer either.
#
# A test that spawns children and waits for SIGCHLD can be made to fail by
# what the 484 tests before it left behind. So this runs the SAME two
# binaries the suite just linked, with the order REVERSED. If the failure
# follows the SECOND runner rather than the compiler, it is the order.
#
# Nothing is rebuilt: the binaries are the ones in the work directory, and
# the test program itself was built by g++ in both of them - only the libuv
# library inside differs.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
T=$HERE/uv-src
W=$HERE/uv-work
WATCH=${WATCH:-spawn_exercise_sigchld_issue}

for which in lib gcc; do
  [ -x "$W/uv_run_tests_$which" ] || { echo "no binary for $which"; exit 1; }
done
[ -s "$W/names.txt" ] || { echo "no test list; run suite-windows.sh first"; exit 1; }

cd "$T" || exit 1
echo "######## reversed: ours first, g++'s second ########"
for which in lib gcc; do
  p=0; fl=0; to=0
  : > "$W/order-fail-$which.txt"
  while read -r name; do
    [ -n "$name" ] || continue
    timeout 60 "$W/uv_run_tests_$which" "$name" > "$W/o.txt" 2>&1 < /dev/null
    rc=$?
    case $rc in
      0) p=$((p+1)) ;;
      124) to=$((to+1)); echo "$name" >> "$W/order-fail-$which.txt" ;;
      *) fl=$((fl+1)); echo "$name" >> "$W/order-fail-$which.txt" ;;
    esac
  done < "$W/names.txt"
  printf '%-10s pass=%d fail=%d timeout=%d\n' "$which" "$p" "$fl" "$to"
done

echo
echo "######## $WATCH ########"
for which in lib gcc; do
  if grep -qx "$WATCH" "$W/order-fail-$which.txt"; then
    echo "  $which: FAILED"
  else
    echo "  $which: passed"
  fi
done
echo
echo "######## failing under one and not the other ########"
diff "$W/order-fail-gcc.txt" "$W/order-fail-lib.txt" | sed 's/^/  /'
