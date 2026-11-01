#!/usr/bin/env bash
#
# Experiment 030 - what does a libclang DERIVATION cost, as opposed to a parse?
#
# WHY THIS EXISTS, AND IT IS A CORRECTION.
#
# 026 reports the libclang route at 39-88% of a compile and [Plan 5's
# verdict](../../docs/VERDICT-5.md) carries that figure. 026's own run.sh says
# what it measured, in its closing lines:
#
#     "What is NOT shown: ... any extraction - the tool counts declarations and
#      attributes them to files, it does not hash a published surface"
#
# That is `extract.c`: parse, walk the top level, count. A DERIVATION has to
# produce a key, which is `publish.c` - 703 lines that render each declaration's
# whole subtree, scrub source positions out of anonymous type spellings, fold
# redeclarations, apply publish_names' four rules, and close the use-set
# transitively. None of that has ever been measured against a compile.
#
# So "the derivation is 39-88% of a compile" is a figure for the wrong binary,
# and it was about to be the basis for re-running 020's 99-commit replay.
#
# THE PREDICTION, WRITTEN BEFORE THE RUN.
#
# publish will cost materially more than extract, and the gap will be dominated
# by THIS PROJECT'S OWN DATA STRUCTURES rather than by libclang. publish.c says
# so itself at line 77: `shas` is a linear scan over the string set, `sadd`
# calls it per word, `top` finds a declaration by scanning every declaration
# already pushed, and `use_set` is a fixpoint loop with linear scans nested
# inside it. On the 30-row fixture it was validated against that is free; libuv
# publishes 748.
#
# Which matters because of WHY it matters: if the gap is our own containers, it
# is ordinary engineering and a hash set fixes it. If the gap is libclang -
# rendering subtrees, canonicalising types, evaluating expressions - it is
# inherent and the route is worse than Plan 5 recorded.
#
# THE DECOMPOSITION IS FREE.
#
#   extract           = parse + a trivial walk          -> the PARSE FLOOR
#   publish           = parse + render + sets + use-set -> the DERIVATION
#   publish - extract = what this project's scheme adds
#
# Nothing else distinguishes those two, and no profiler is needed to read it.
#
# -O0 and -O2 are both measured. 029 found -O0 is the configuration developers
# spend the day in and is identity's worst case, and -O2 is what every figure in
# Plans 4 and 5 is quoted at, so a figure at one of them alone is a figure
# chosen rather than measured.
#
# It installs nothing and writes only under $OUT.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
E26=${E26:-/mnt/c/Development/repos/TheLibrarian/experiments/026-native-extractor}
OUT=${OUT:-/tmp/librarian-030}
N=${N:-7}
BAR=77.1
LIBUV="$OUT/libuv"

HERE=$(cd "$(dirname "$0")" && pwd)
HERE_TIMEIT="$HERE/timeit.c"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
command -v gcc >/dev/null 2>&1 || die "no gcc"
[ -f "$E26/extract.c" ] || die "no extract.c at $E26"
[ -f "$E26/publish.c" ] || die "no publish.c at $E26"
[ -f "$HERE_TIMEIT" ] || die "no timeit.c at $HERE_TIMEIT"

LOCK="$OUT/run.lock"
[ -e "$LOCK" ] && die "$LOCK exists: another run is using $OUT, or one was \
killed. Remove it, or set OUT to a directory of your own."
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

if [ ! -d "$LIBUV/src" ]; then
  [ -d "$SRC" ] || die "no libuv at $SRC; set SRC"
  mkdir -p "$LIBUV"
  cp -r "$SRC/include" "$SRC/src" "$LIBUV/" || die "cannot stage libuv"
fi

# Remove the target BEFORE building. 003's defect, fifth recurrence: a failed
# build leaves the previous binary in place and `[ -x ]` tests a file, not an
# outcome, so the run measures the last successful build and says nothing.
RD=$("$P/bin/clang" -print-resource-dir)
for t in extract publish; do
  rm -f "$OUT/$t"
  gcc -O2 -o "$OUT/$t" "$E26/$t.c" \
    -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -15
  [ -x "$OUT/$t" ] || die "$t.c did not build"
done

# The instrument, and it is here because this harness got it wrong first.
#
# `date +%s%N` reads CLOCK_REALTIME, which STEPS - and WSL 2 resyncs its clock
# after the host sleeps. The first run of this experiment took a backward step
# of about two seconds inside the loop and, because `best` is the minimum of N,
# printed `-1976 ms ... clears`: a negative duration reported as clearing the
# bar. timeit.c uses CLOCK_MONOTONIC, which cannot step backwards, and it
# CHECKS THE CHILD'S EXIT STATUS, which the shell idiom threw away - so a
# command that failed instantly measured as a fast one, 003's defect for the
# sixth time.
rm -f "$OUT/timeit"
gcc -O2 -o "$OUT/timeit" "$HERE_TIMEIT" 2>&1 | head -10
[ -x "$OUT/timeit" ] || die "timeit.c did not build"

BASE=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
      -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")

ms() { "$OUT/timeit" "$@"; }
best() { sort -n | head -1; }

# Results must not survive a run. The first version appended to rows-all, so the
# summary table silently mixed a one-round probe with a seven-round run.
: > "$OUT/rows-all"

echo "######## Experiment 030: the derivation, not the parse ########"
echo "clang: $("$P/bin/clang" --version 2>&1 | head -1)"
echo "bar:   ${BAR}% of a compile, from Plan 4's verdict"
echo
echo "PREDICTION, stated before the run: publish costs materially more than"
echo "extract, and the gap is this project's own linear string sets rather than"
echo "libclang. publish.c line 77 says so; libuv publishes 748 names against the"
echo "30-row fixture the containers were chosen for."
echo

for lvl in "-O0" "-O2"; do
  # shellcheck disable=SC2086
  LF=($lvl)
  echo "=== $lvl ==="
  printf '  %-14s %5s %8s %8s %8s %7s %7s  %s\n' \
         UNIT SIZE COMPILE PARSE DERIVE 'PARSE%' 'DERIVE%' VERDICT
  for u in src/fs-poll.c src/unix/core.c src/unix/linux.c; do
    f="$LIBUV/$u"
    [ -f "$f" ] || { echo "  skip $u"; continue; }
    kb=$(( $(stat -c %s "$f") / 1024 ))
    : > "$OUT/c"; : > "$OUT/e"; : > "$OUT/p"
    for i in $(seq "$N"); do
      # Alternating within the round. A sequential block on this machine
      # measures thermal drift and prints it as a result - 025, twice.
      ms "$P/bin/clang" "${BASE[@]}" "${LF[@]}" -c "$f" -o "$OUT/u.o" >> "$OUT/c"
      ms "$OUT/extract" "$LIBUV" "$f" "${BASE[@]}" "${LF[@]}" >> "$OUT/e"
      ms "$OUT/publish" "$LIBUV" "$f" "$OUT/rows" "${BASE[@]}" "${LF[@]}" >> "$OUT/p"
    done
    # Refuse the whole run on any non-positive sample. timeit prints -1 for a
    # child that did not exit 0, and a clock that misbehaves is a reason to
    # stop rather than to take the minimum of what is left - which is how
    # -1976 ms came to be printed as "clears".
    for s in c e p; do
      bad=$(awk '$1 <= 0 { n++ } END { print n+0 }' "$OUT/$s")
      [ "$bad" = "0" ] || die "$bad non-positive sample(s) in $OUT/$s for \
$u at $lvl: a failed child or a clock step. Nothing is reported from a run \
that contains one."
    done
    C=$(best < "$OUT/c"); E=$(best < "$OUT/e"); D=$(best < "$OUT/p")
    [ "$C" -gt 0 ] || die "compile measured 0 ms for $u at $lvl"

    # publish must have produced a key, not merely exited 0. A derivation that
    # publishes nothing is not a cheap derivation, it is a failed one - and
    # 003's false PASS was exactly an output-shaped check standing in for a
    # result.
    rows=$(grep -c -E '^(UNIT|PUB)\b' "$OUT/rows" 2>/dev/null || echo 0)
    [ "$rows" -gt 0 ] || die "publish emitted no UNIT/PUB rows for $u at $lvl"

    awk -v u="$(basename "$u")" -v kb="$kb" -v c="$C" -v e="$E" -v d="$D" \
        -v bar="$BAR" -v rows="$rows" 'BEGIN {
      pe = e / c * 100; pd = d / c * 100
      printf "  %-14s %2dKB %6d ms %5d ms %5d ms %6.0f%% %6.0f%%  %s\n",
             u, kb, c, e, d, pe, pd, (pd < bar) ? "clears" : "FAILS" }'
    echo "$lvl $(basename "$u") $kb $C $E $D $rows" >> "$OUT/rows-all"
  done
  echo
done

echo "######## What the gap says, and it is the point of the experiment ########"
echo
printf '  %-14s %-6s %9s %9s %9s  %s\n' UNIT LEVEL PARSE 'OUR CODE' DERIVE 'OUR SHARE'
awk '{ gap = $6 - $5
       printf "  %-14s %-6s %6d ms %6d ms %6d ms %8.0f%%\n",
              $2, $1, $5, gap, $6, ($6 > 0 ? gap / $6 * 100 : 0) }' "$OUT/rows-all"
echo
echo "  PARSE is extract.c: parse plus a trivial walk, so it is the floor any"
echo "  standalone tool pays. OUR CODE is publish minus extract: rendering"
echo "  subtrees, scrubbing positions, folding redeclarations, publish_names,"
echo "  and closing the use-set, through linear string sets."
echo
echo "  If OUR SHARE dominates, the cost is this project's containers and a hash"
echo "  set is ordinary engineering. If PARSE dominates, the route is near its"
echo "  floor already and 026's 39-88% was close after all."
echo
echo "What is NOT shown: a plugin, which shares the compile's parse instead of"
echo "paying its own; Windows, where windows.h is 88-94% of a parse and the only"
echo "libclang on the machine is an +Asserts build; a replay, so no avoided-"
echo "rebuild figure and no cost verdict; and a floor - best of $N per point,"
echo "alternating, on a machine 025 measured at 21-129% spread for one build."
