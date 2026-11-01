#!/usr/bin/env bash
#
# The container change, measured as a control and a treatment IN ONE RUN.
#
# The first attempt compared two separate runs of run.sh and the machine was
# roughly twice as slow in the second - compile 88 ms to 182 ms on the same
# unit. 025 measured this machine's spread for a single unchanging workload at
# 21% one morning and 129% the same evening, so a before/after read across two
# runs is a comparison of machine states with the change buried in it.
#
# 022 is the reason this is possible at all: a ratio of quantities measured
# together is better conditioned than either, because the drift partly cancels.
# So both binaries run in the same round, alternating, against the same compile.
#
#   publish-before   linear string sets, insertion-ordered array scanned
#   publish-after    the same output, with an open-addressed index beside it
#
# Both are already built by equivalence.sh, which also proved them BYTE-
# IDENTICAL over 44 libuv units and 6704 rows. This measures only the cost.
#
# It installs nothing and writes only under $OUT.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
OUT=${OUT:-/tmp/librarian-030}
N=${N:-7}
BAR=77.1
LIBUV="$OUT/libuv"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
[ -x "$OUT/timeit" ] || die "no timeit at $OUT/timeit; run run.sh first"
[ -x "$OUT/extract" ] || die "no extract at $OUT/extract; run run.sh first"
for b in before after; do
  [ -x "$OUT/publish-$b" ] || die "no $OUT/publish-$b; run equivalence.sh $b"
done
[ -d "$LIBUV/src" ] || die "no libuv staged at $LIBUV"

LOCK="$OUT/ab.lock"
[ -e "$LOCK" ] && die "$LOCK exists: another run is using $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

RD=$("$P/bin/clang" -print-resource-dir)
BASE=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
      -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")
ms() { "$OUT/timeit" "$@"; }
best() { sort -n | head -1; }

echo "######## 030 A/B: the container change, in one run ########"
echo "bar: ${BAR}% of a compile. Both binaries proved byte-identical first."
echo
: > "$OUT/ab-rows"
for lvl in "-O0" "-O2"; do
  # shellcheck disable=SC2086
  LF=($lvl)
  echo "=== $lvl ==="
  printf '  %-14s %5s %8s %8s %9s %9s  %s\n' \
         UNIT SIZE COMPILE PARSE 'BEFORE' 'AFTER' 'AFTER vs BAR'
  for u in src/fs-poll.c src/unix/core.c src/unix/linux.c; do
    f="$LIBUV/$u"
    [ -f "$f" ] || { echo "  skip $u"; continue; }
    kb=$(( $(stat -c %s "$f") / 1024 ))
    : > "$OUT/ac"; : > "$OUT/ae"; : > "$OUT/ab"; : > "$OUT/aa"
    for i in $(seq "$N"); do
      ms "$P/bin/clang" "${BASE[@]}" "${LF[@]}" -c "$f" -o "$OUT/u.o" >> "$OUT/ac"
      ms "$OUT/extract" "$LIBUV" "$f" "${BASE[@]}" "${LF[@]}" >> "$OUT/ae"
      ms "$OUT/publish-before" "$LIBUV" "$f" "$OUT/rb" "${BASE[@]}" "${LF[@]}" >> "$OUT/ab"
      ms "$OUT/publish-after"  "$LIBUV" "$f" "$OUT/ra" "${BASE[@]}" "${LF[@]}" >> "$OUT/aa"
    done
    for s in ac ae ab aa; do
      bad=$(awk '$1 <= 0 { n++ } END { print n+0 }' "$OUT/$s")
      [ "$bad" = "0" ] || die "$bad non-positive sample(s) in $OUT/$s for $u at $lvl"
    done
    # The gate travels with the measurement: a faster binary that publishes
    # different rows is a wrong answer, not an optimisation.
    cmp -s "$OUT/rb" "$OUT/ra" || die "publish-before and publish-after \
disagree on $u - the change is not behaviour-preserving and no timing from \
this run means anything"
    C=$(best < "$OUT/ac"); E=$(best < "$OUT/ae")
    B=$(best < "$OUT/ab"); A=$(best < "$OUT/aa")
    awk -v u="$(basename "$u")" -v kb="$kb" -v c="$C" -v e="$E" -v b="$B" \
        -v a="$A" -v bar="$BAR" 'BEGIN {
      printf "  %-14s %2dKB %6d ms %5d ms %4d/%3.0f%% %4d/%3.0f%%  %s\n",
             u, kb, c, e, b, b/c*100, a, a/c*100,
             (a/c*100 < bar) ? "clears" : "FAILS" }'
    echo "$lvl $(basename "$u") $C $E $B $A" >> "$OUT/ab-rows"
  done
  echo
done

echo "######## What a plugin would pay ########"
echo
echo "  A plugin shares the COMPILE's parse instead of paying a second one, so"
echo "  what it pays is this file's own work: publish minus extract. That is"
echo "  arithmetic on measured shares, and arithmetic on measured shares is 0"
echo "  for 4 in this repository - so it is a bound to be tested by building"
echo "  the thing, not a result."
echo
printf '  %-14s %-6s %9s %9s %11s  %s\n' UNIT LEVEL COMPILE 'OUR WORK' 'OF COMPILE' VERDICT
awk -v bar="$BAR" '{ w = $6 - $4; if (w < 0) w = 0
       printf "  %-14s %-6s %6d ms %6d ms %9.0f%%  %s\n",
              $2, $1, $3, w, w / $3 * 100,
              (w / $3 * 100 < bar) ? "clears" : "FAILS" }' "$OUT/ab-rows"
echo
echo "What is NOT shown: a plugin, Windows, a replay, and a floor - best of $N"
echo "per point, alternating, on a machine 025 measured at 21-129% spread."
