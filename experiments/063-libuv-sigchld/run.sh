#!/usr/bin/env bash
# `repro.c` against each of the two archives 033 already built.
#
# The program is compiled by gcc BOTH times - only the libuv inside differs,
# exactly as in 033's suite, so anything that differs is the library.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
E=$(cd "$HERE/../033-libuv-built-and-tested" && pwd)
T=$E/uv-src
W=$E/uv-work
O=${O:-$HERE/work}
N=${N:-3}
mkdir -p "$O"

for which in gcc lib; do
  [ -f "$W/libuv_$which.a" ] || { echo "no libuv_$which.a; run 033 first"; exit 1; }
  gcc -w -o "$O/repro-$which" -I "$T/include" -I "$T/src" \
    -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE \
    "$HERE/repro.c" "$W/libuv_$which.a" \
    -lpthread -ldl -lrt -lm -lutil || exit 1
done

cd "$T" || exit 1
for i in $(seq 1 "$N"); do
  for which in gcc lib; do
    echo "######## run $i, $which ########"
    timeout 60 "$O/repro-$which" < /dev/null 2>&1 | sed 's/^/  /'
    echo "  rc=${PIPESTATUS[0]}"
  done
done
