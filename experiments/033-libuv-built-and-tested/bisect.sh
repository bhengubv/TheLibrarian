#!/usr/bin/env bash
# WHICH UNIT CARRIES THE DEFECT, by substitution rather than by reasoning.
#
# The archive is gcc's 35 objects with exactly ONE of librarian's swapped in.
# If the test fails, that unit's code is where the defect is. It costs 35 links
# and 35 runs and needs no theory about what the assertion means.
set -u
W=/tmp/libuv-lib
B=/tmp/libuv-bisect
T=${T:-poll_duplex}
rm -rf "$B"; mkdir -p "$B"
cd /tmp/libuv-src || exit 1
for o in "$W"/lib/*.o; do
  u=$(basename "$o")
  cp "$W"/gcc/*.o "$B/" 2>/dev/null
  cp "$o" "$B/$u"
  rm -f "$B/a.a"
  ar rcs "$B/a.a" "$B"/*.o 2>/dev/null
  if ! gcc -o "$B/t" "$W"/test/*.o "$B/a.a" -lpthread -ldl -lrt -lm -lutil 2>/dev/null; then
    printf '%-28s LINK FAILED\n' "$u"
    continue
  fi
  timeout 60 "$B/t" "$T" > "$B/o.txt" 2>&1
  rc=$?
  [ "$rc" = 0 ] || printf '%-28s FAILS (exit %s)\n' "$u" "$rc"
done
echo "done: every unit not listed above passed $T on its own"
