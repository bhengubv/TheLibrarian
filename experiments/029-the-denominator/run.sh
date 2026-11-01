#!/usr/bin/env bash
#
# Experiment 029 - does the claim VERDICT-5 just made actually hold?
#
# [Plan 5's verdict](../../docs/VERDICT-5.md) narrows this project's claim to:
#
#     Content identity is worth running where compiling is expensive.
#
# That rests on ONE data point read in reverse: 027 made the compile cheaper
# with a precompiled header and the ratio got worse, so a dearer compile should
# make it better. A claim derived that way is exactly what 021's route
# arithmetic was, and that is 0 for 4 with three errors in this project's
# favour. So it gets measured.
#
# THE PREDICTION, WRITTEN BEFORE THE RUN.
#
# Extraction is `-fsyntax-only` plus a walk: it parses, it does not generate
# code. Optimisation level should therefore move the COMPILE a lot and the
# EXTRACTION barely at all, so the ratio should fall as -O rises, and there
# should be a level at which it crosses the 77% bar.
#
# If that is wrong - if extraction tracks the compile, or the ratio is flat -
# then VERDICT-5's narrowed claim is wrong too and has to be restated. The
# point of writing the prediction down is that it can be.
#
# WHAT IS VARIED, AND WHY EACH ONE.
#
#   -O0 -O1 -O2 -O3   the codegen axis, which is what identity avoids
#   -O0 -g            what a developer's debug build actually is, and the
#                     configuration they spend the day in. Added after a first
#                     run measured -O0 and -O2 -g separately, and neither of
#                     those is a build anybody does.
#   -O2 -g            optimised with debug information, which 023 showed
#                     defeats identity but which release builds ship
#   -O2 -flto         where codegen moves to link time, so the per-unit compile
#                     may NOT rise - the interesting case for a claim about
#                     expensive compiles
#
# Extraction is measured once per unit, not per level: it is the same
# `-fsyntax-only` parse every time. That is checked rather than assumed - if it
# moves with -O, the assumption is wrong and the run says so.
#
# It installs nothing and writes only under $OUT.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
EXTRACT_SRC=${EXTRACT_SRC:-/mnt/c/Development/repos/TheLibrarian/experiments/026-native-extractor/extract.c}
OUT=${OUT:-/tmp/librarian-029}
N=${N:-7}
BAR=77.1
LIBUV="$OUT/libuv"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
command -v gcc >/dev/null 2>&1 || die "no gcc"
[ -f "$EXTRACT_SRC" ] || die "no extractor at $EXTRACT_SRC"

LOCK="$OUT/run.lock"
[ -e "$LOCK" ] && die "$LOCK exists: another run is using $OUT"
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

if [ ! -d "$LIBUV/src" ]; then
  [ -d "$SRC" ] || die "no libuv at $SRC; set SRC"
  mkdir -p "$LIBUV"
  cp -r "$SRC/include" "$SRC/src" "$LIBUV/" || die "cannot stage libuv"
fi

rm -f "$OUT/extract"
RD=$("$P/bin/clang" -print-resource-dir)
gcc -O2 -o "$OUT/extract" "$EXTRACT_SRC" \
  -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -15 || true
[ -x "$OUT/extract" ] || die "the extractor did not build"

BASE=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
      -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")

ms() { local t0 t1; t0=$(date +%s%N); "$@" >/dev/null 2>&1; t1=$(date +%s%N)
       echo $(( (t1 - t0) / 1000000 )); }
best() { sort -n | head -1; }

echo "######## Experiment 029: the ratio against the denominator ########"
echo "clang: $("$P/bin/clang" --version 2>&1 | head -1)"
echo "bar:   ${BAR}% of a compile, from Plan 4's verdict"
echo
echo "PREDICTION, stated before the run: extraction is -fsyntax-only plus a"
echo "walk, so it should barely move with -O while the compile rises, and the"
echo "ratio should fall and cross the bar at some level."
echo

for u in src/fs-poll.c src/unix/linux.c; do
  f="$LIBUV/$u"
  [ -f "$f" ] || { echo "  skip $u"; continue; }
  kb=$(( $(stat -c %s "$f") / 1024 ))
  echo "=== $(basename "$u")  ${kb} KB ==="
  printf '  %-12s %10s %10s %9s  %s\n' LEVEL COMPILE EXTRACT RATIO VERDICT
  for lvl in "-O0" "-O0 -g" "-O1" "-O2" "-O3" "-O2 -g" "-O2 -flto"; do
    # shellcheck disable=SC2086
    LF=($lvl)
    : > "$OUT/c"; : > "$OUT/e"
    for i in $(seq "$N"); do
      # Alternating within the round: a sequential block on this machine
      # measures thermal drift and prints it as a result - 025, twice.
      ms "$P/bin/clang" "${BASE[@]}" "${LF[@]}" -c "$f" -o "$OUT/u.o" >> "$OUT/c"
      ms "$OUT/extract" "$LIBUV" "$f" "${BASE[@]}" "${LF[@]}" >> "$OUT/e"
    done
    C=$(best < "$OUT/c"); E=$(best < "$OUT/e")
    [ "$C" -gt 0 ] || die "compile measured at 0 ms for $lvl"
    awk -v l="$lvl" -v c="$C" -v e="$E" -v bar="$BAR" 'BEGIN {
      r = e / c * 100
      printf "  %-12s %7d ms %7d ms %8.0f%%  %s\n", l, c, e, r,
             (r < bar) ? "clears" : "FAILS" }'
    echo "$lvl $C $E" >> "$OUT/rows-$(basename "$u")"
  done
  echo
done

echo "######## Reading this ########"
echo "  The extraction column is the check on the prediction. If it is flat"
echo "  across -O levels then the ratio moves because the compile moved, which"
echo "  is what VERDICT-5 claims. If it tracks the compile, the claim is wrong."
echo
for u in fs-poll.c linux.c; do
  r="$OUT/rows-$u"
  [ -f "$r" ] || continue
  awk -v u="$u" '{ if (NR==1 || $(NF) < emin) emin=$(NF); if ($(NF) > emax) emax=$(NF)
                   if (NR==1 || $(NF-1) < cmin) cmin=$(NF-1); if ($(NF-1) > cmax) cmax=$(NF-1) }
    END { printf "  %-12s compile %d-%d ms (%.1fx), extract %d-%d ms (%.1fx)\n",
                 u, cmin, cmax, cmax/cmin, emin, emax, emax/emin }' "$r"
done
echo
echo "What is NOT shown: C++, where compiles are dearer still and 015 named"
echo "template-heavy code as the unknown; a replay, so no avoided-rebuild"
echo "figure; link time, which -flto moves work into and which this does not"
echo "measure; and a floor - best of $N per point, alternating, on a machine 025"
echo "measured at 21-129% spread for a single build."
