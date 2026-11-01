#!/usr/bin/env bash
#
# Experiment 022, third part - is the plugin's 43% stable, and what is the
# Linux floor?
#
# `decompose.sh` produced the figure this project keeps citing as the reason to
# build a clang plugin: the plugin route costs **43% of a compile on Linux**,
# where [021](../021-derivation-phases/RESULT.md) measured it straddling the
# 0.77 bar at 76-80% on Windows. That figure decides whether an LLVM build is
# worth doing.
#
# It has never been gated. It is a ratio of 3-run medians taken in one run, on a
# machine under WSL whose resolution floor was never measured, and
# [025](../025-machine-resolution/RESULT.md) found the Windows floor ranging
# from 21% to 129% within a day. A number that decides an investment should not
# be a single sample of an ungated quantity.
#
# So two things, in one WSL session because /tmp does not survive between them:
#
#   THE FLOOR. One unchanging configuration - compiling the same unit - repeated
#   N times. The spread is what any single-run ratio here is worth.
#
#   THE FIGURE. The whole decomposition repeated N times, reporting the spread
#   of the plugin share rather than one value of it.
#
# Both alternate where they compare. Today's lesson, three times over: a
# sequential sweep measures thermal drift and prints it as a trend.
#
# It installs nothing and writes only under /tmp.
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CC=${CC:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/bin/clang}
LIBUV=${LIBUV:-/tmp/librarian-022/libuv}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
OUT=${OUT:-/tmp/librarian-022-stab}
REPEATS=${REPEATS:-5}
FLOOR_RUNS=${FLOOR_RUNS:-12}

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$CC" ] || die "no clang at $CC"
mkdir -p "$OUT" || die "cannot create $OUT"

if [ ! -d "$LIBUV/src" ]; then
  [ -d "$SRC" ] || die "no libuv at $SRC; set SRC"
  mkdir -p "$LIBUV"
  cp -r "$SRC/include" "$SRC/src" "$LIBUV/" || die "cannot stage libuv"
fi

FLAGS=(-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
       -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src")
UNIT="$LIBUV/src/fs-poll.c"
[ -f "$UNIT" ] || die "no $UNIT"

echo "######## 022c: the Linux floor, and whether 43% is a number ########"
echo "clang: $("$CC" --version 2>&1 | head -1)"
echo

# ------------------------------------------------------------------- the floor
echo "=== the floor: one unchanging compile, $FLOOR_RUNS times ==="
for i in $(seq "$FLOOR_RUNS"); do
  t0=$(date +%s%N)
  "$CC" "${FLAGS[@]}" -c "$UNIT" -o "$OUT/f.o" >/dev/null 2>&1 \
    || die "the floor compile failed"
  t1=$(date +%s%N)
  echo $(( (t1 - t0) / 1000000 ))
done | sort -n > "$OUT/floor"
awk '{a[NR]=$1} END {
  md = (NR%2) ? a[(NR+1)/2] : int((a[NR/2]+a[NR/2+1])/2)
  printf "  min / med / max   %d / %d / %d ms\n", a[1], md, a[NR]
  printf "  spread            %.1f%% of the median\n", (a[NR]-a[1])/md*100
  printf "  worst pair        %.2fx apart\n", a[NR]/a[1]
}' "$OUT/floor"
FLOOR=$(awk '{a[NR]=$1} END {
  md = (NR%2) ? a[(NR+1)/2] : int((a[NR/2]+a[NR/2+1])/2)
  printf "%.1f", (a[NR]-a[1])/md*100 }' "$OUT/floor")
echo

# ------------------------------------------------- the figure, repeated
echo "=== the plugin share, $REPEATS whole decompositions ==="
echo "  Each repeat runs decompose.sh end to end. The plugin route is (P+W)/C:"
echo "  parse plus walk, no JSON. 43.1% was one sample of it."
echo
printf '  %-8s %10s %10s %10s %10s\n' REPEAT "PLUGIN %" "D/C %" "ROUND %" "FLOOR?"
: > "$OUT/shares"
for i in $(seq "$REPEATS"); do
  log="$OUT/run-$i.log"
  bash "$HERE/decompose.sh" > "$log" 2>&1 || die "repeat $i failed; see $log"
  # The route table decompose.sh prints is parsed rather than recomputed, so
  # this measures the published figure and not a second implementation of it.
  plugin=$(grep -oE 'E:the-plugin--no-JSON-at-all[ ]+[0-9.]+ ms[ ]+[0-9.]+' "$log" \
           | awk '{print $NF}')
  dc=$(grep -oE 'derivation   D.*of a compile' "$log" | awk '{print $(NF-3)}')
  round=$(grep -oE 'JSON round trip is [0-9]+%' "$log" | grep -oE '[0-9]+')
  [ -n "$plugin" ] || die "repeat $i printed no plugin row; see $log"
  printf '  %-8s %10s %10s %10s %10s\n' "$i" "$plugin" "${dc:-?}" "${round:-?}" ""
  echo "$plugin" >> "$OUT/shares"
done

echo
sort -n "$OUT/shares" > "$OUT/shares-sorted"
awk -v floor="$FLOOR" '{a[NR]=$1} END {
  md = (NR%2) ? a[(NR+1)/2] : (a[NR/2]+a[NR/2+1])/2
  spread = (a[NR]-a[1])/md*100
  printf "  plugin share      min / med / max   %.1f%% / %.1f%% / %.1f%%\n", a[1], md, a[NR]
  printf "  its own spread    %.1f%% of the median, against a compile floor of %.1f%%\n", spread, floor
  print  ""
  bar = 77.1
  if (a[NR] < bar)      v = "CLEARS the bar on every repeat"
  else if (a[1] >= bar) v = "FAILS the bar on every repeat"
  else                  v = "STRADDLES the bar across repeats"
  printf "  against the %.1f%% bar from Plan 4: %s\n", bar, v
  print  ""
  if (a[NR] < bar)
    print "  So the plugin route is clear of the bar on Linux across every repeat,"
  else
    print "  So the single 43.1% sample does not settle it,"
  print  "  and the figure to carry is the range rather than one sample of it."
}' "$OUT/shares-sorted"
echo
echo "What is NOT shown: a quiet machine, WSL 2 scheduling, or a floor for the"
echo "AST dump itself - only for the compile it is divided by. Both halves of"
echo "the ratio carry noise and only one of them is bounded here."
