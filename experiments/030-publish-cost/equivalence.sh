#!/usr/bin/env bash
#
# Dump publish.c's output for every libuv unit it can key, under a label.
#
# A faster binary that publishes different rows is not an optimisation, it is a
# wrong answer wearing one. So the container change is gated on BYTE-IDENTICAL
# output over a real tree rather than on 026's nine change patterns, which the
# medium Collection has already been shown not to exercise - it missed unfolded
# redeclarations and source paths inside keys until libuv was pointed at it.
#
# Usage:  bash equivalence.sh <label>
# Then:   diff -r $OUT/rows-before $OUT/rows-after
#
# Units that REFUSE are recorded as refusals, by name, because a change that
# turns a refusal into a row - or the reverse - is exactly the kind of drift
# this is meant to catch.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
E26=${E26:-/mnt/c/Development/repos/TheLibrarian/experiments/026-native-extractor}
OUT=${OUT:-/tmp/librarian-030}
LIBUV="$OUT/libuv"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ $# -eq 1 ] || die "usage: $0 <label>"
LABEL=$1
[ -x "$P/bin/clang" ] || die "no clang at $P"
[ -f "$E26/publish.c" ] || die "no publish.c at $E26"

mkdir -p "$OUT" || die "cannot create $OUT"
if [ ! -d "$LIBUV/src" ]; then
  [ -d "$SRC" ] || die "no libuv at $SRC; set SRC"
  mkdir -p "$LIBUV"
  cp -r "$SRC/include" "$SRC/src" "$LIBUV/" || die "cannot stage libuv"
fi

RD=$("$P/bin/clang" -print-resource-dir)
BIN="$OUT/publish-$LABEL"
rm -f "$BIN"
gcc -O2 -o "$BIN" "$E26/publish.c" \
  -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -20
[ -x "$BIN" ] || die "publish.c did not build"

BASE=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
      -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")

DIR="$OUT/rows-$LABEL"
rm -rf "$DIR"; mkdir -p "$DIR" || die "cannot create $DIR"
: > "$DIR/_refused"

keyed=0; refused=0
for f in "$LIBUV"/src/*.c "$LIBUV"/src/unix/*.c; do
  [ -f "$f" ] || continue
  name=$(echo "${f#$LIBUV/}" | tr '/' '_')
  if "$BIN" "$LIBUV" "$f" "$DIR/$name" "${BASE[@]}" 2>/dev/null; then
    keyed=$((keyed + 1))
  else
    rm -f "$DIR/$name"
    echo "${f#$LIBUV/}" >> "$DIR/_refused"
    refused=$((refused + 1))
  fi
done

rows=$(cat "$DIR"/*.c 2>/dev/null | grep -c -E '^(UNIT|PUB)\b' || echo 0)
[ "$keyed" -gt 0 ] || die "no unit keyed; nothing to compare"
echo "$LABEL: $keyed units keyed, $refused refused, $rows rows total -> $DIR"
