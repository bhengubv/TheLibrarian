#!/usr/bin/env bash
#
# Experiment 031 - the published surface extracted from inside the compile.
#
# 030 closed every standalone route with one number: a separate tool parses the
# unit a SECOND time, and on libuv's median unit that parse alone is 78-94% of
# the whole compile with nothing extracted. The bar is 77.1%, so no improvement
# to this project's code can get under a floor that is already at the ceiling.
#
# A plugin shares the compile's parse. 030 priced what is left - the walk, the
# rendering, the use-set - at 9-34% of a compile. That is arithmetic on measured
# shares, and arithmetic on measured shares is 0 FOR 4 in this repository. This
# runs the thing instead.
#
# THREE GATES, AND THE FIRST TWO COME BEFORE ANY TIMING IS REPORTED.
#
#   1. THE OBJECT MUST BE BYTE-IDENTICAL with and without the plugin. "One
#      parse, two products" is the claim; a plugin that perturbs codegen is not
#      a free rider, it is a different compiler. Nothing in this project has
#      ever been allowed to be cheaper and different.
#
#   2. THE PUBLISHED NAMES MUST AGREE with 026's cursor scheme over a real tree.
#      This is a THIRD rendering - clang's own pretty printer - so the strings
#      cannot match, but the SET OF NAMES is the claim under test: a header's
#      surface is a property of the header. 026 measured 963 names with 0
#      disagreements over 44 libuv units.
#
#   3. Only then, the cost, against THIS clang's own compile.
#
# WHY THAT LAST CLAUSE MATTERS. This clang is a plain Release build; AOSP's
# prebuilt is +pgo +bolt +lto. Ours compiles more slowly, which RAISES the
# denominator and flatters every ratio - 027 and 029's effect exactly. So the
# figure here is not comparable with 030's, and the harness prints both arms so
# a reader can see the denominator it was measured against.
#
# It installs nothing and writes only under $OUT.
set -u

LLVM=${LLVM:-/home/geektrading/llvm}
SRC=${SRC:-$LLVM/llvm-project}
BUILD=${BUILD:-$LLVM/build}
LIBUV_SRC=${LIBUV_SRC:-/mnt/c/Development/repos/reference/libuv}
E26=${E26:-/mnt/c/Development/repos/TheLibrarian/experiments/026-native-extractor}
E30=${E30:-/mnt/c/Development/repos/TheLibrarian/experiments/030-publish-cost}
AOSP=${AOSP:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
OUT=${OUT:-/tmp/librarian-031}
N=${N:-7}
BAR=77.1
LIBUV="$OUT/libuv"
HERE=$(cd "$(dirname "$0")" && pwd)

die() { echo "ABORTED: $*" >&2; exit 1; }
CLANG="$BUILD/bin/clang"
[ -x "$CLANG" ] || die "no clang at $CLANG; run build-llvm.sh"
[ -f "$HERE/publish-plugin.cpp" ] || die "no publish-plugin.cpp at $HERE"
command -v g++ >/dev/null 2>&1 || die "no g++"

LOCK="$OUT/run.lock"
[ -e "$LOCK" ] && die "$LOCK exists: another run is using $OUT"
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

# The gate the whole build existed for, re-checked here rather than trusted:
# 026's failure was a plugin that loaded and then corrupted the heap, because
# the host exported nothing for it to resolve against.
exported=$(nm -D --defined-only "$BUILD/bin/clang-21" 2>/dev/null | grep -c clang)
[ "${exported:-0}" -ge 1000 ] \
  || die "this clang exports $exported clang symbols; a plugin cannot resolve \
against it and would link a second copy of LLVM. See 026."
echo "host clang exports $exported clang symbols (AOSP's prebuilt: 0)"

if [ ! -d "$LIBUV/src" ]; then
  [ -d "$LIBUV_SRC" ] || die "no libuv at $LIBUV_SRC"
  mkdir -p "$LIBUV"
  cp -r "$LIBUV_SRC/include" "$LIBUV_SRC/src" "$LIBUV/" || die "cannot stage libuv"
fi

# ---------------------------------------------------------------- the plugin
# Remove the target first. A failed build leaving the previous .so in place and
# `[ -f ]` standing in for an outcome is 003's defect, at seven recurrences.
PLUGIN="$OUT/librarian-publish.so"
rm -f "$PLUGIN"
echo "building the plugin against $(basename "$BUILD") ..."
g++ -std=c++17 -fno-rtti -fPIC -shared -O2 \
    -o "$PLUGIN" "$HERE/publish-plugin.cpp" \
    -I"$SRC/clang/include" -I"$BUILD/tools/clang/include" \
    -I"$SRC/llvm/include" -I"$BUILD/include" \
    -D_GNU_SOURCE -D__STDC_CONSTANT_MACROS -D__STDC_FORMAT_MACROS \
    -D__STDC_LIMIT_MACROS 2>&1 | head -40
[ -f "$PLUGIN" ] || die "the plugin did not build"
echo "  $(stat -c %s "$PLUGIN") bytes"

# timeit, for the reason 030 records: date +%s%N reads CLOCK_REALTIME, WSL
# resyncs it, and a backward step printed -1976 ms as "clears".
rm -f "$OUT/timeit"
gcc -O2 -o "$OUT/timeit" "$E30/timeit.c" 2>&1 | head -10
[ -x "$OUT/timeit" ] || die "timeit.c did not build"
ms() { "$OUT/timeit" "$@"; }
best() { sort -n | head -1; }

RD=$("$CLANG" -print-resource-dir)
BASE=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
      -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")
plugin_args() {   # $1 = output rows path
  echo -Xclang -load -Xclang "$PLUGIN" \
       -Xclang -add-plugin -Xclang librarian-publish \
       -Xclang -plugin-arg-librarian-publish -Xclang "root=$LIBUV" \
       -Xclang -plugin-arg-librarian-publish -Xclang "out=$1"
}

echo
echo "######## GATE 1: does the plugin change the object? ########"
echo
gate1_units=0
for u in src/fs-poll.c src/unix/core.c src/unix/linux.c; do
  f="$LIBUV/$u"
  [ -f "$f" ] || { echo "  skip $u"; continue; }
  "$CLANG" "${BASE[@]}" -O2 -c "$f" -o "$OUT/plain.o" 2>"$OUT/e1" \
    || { cat "$OUT/e1" | head -20; die "plain compile of $u failed"; }
  # shellcheck disable=SC2046
  "$CLANG" "${BASE[@]}" -O2 $(plugin_args "$OUT/rows-plugin") \
    -c "$f" -o "$OUT/withplugin.o" 2>"$OUT/e2" \
    || { cat "$OUT/e2" | head -30; die "compile of $u WITH the plugin failed"; }
  [ -s "$OUT/rows-plugin" ] || die "the plugin produced no rows for $u"
  if cmp -s "$OUT/plain.o" "$OUT/withplugin.o"; then
    printf '  %-16s object identical, %6s rows published\n' \
      "$(basename "$u")" "$(grep -c -E '^(UNIT|PUB)' "$OUT/rows-plugin")"
    gate1_units=$((gate1_units + 1))
  else
    die "$u: the object DIFFERS with the plugin loaded. One parse two products \
is the whole claim, and a plugin that perturbs codegen is a different compiler."
  fi
done
[ "$gate1_units" -gt 0 ] || die "gate 1 ran on no units"
echo
echo "  PASS: $gate1_units of $gate1_units objects byte-identical. The plugin is"
echo "  a passenger on the compile, not a change to it."

echo
echo "######## GATE 2: do the published names agree with 026's scheme? ########"
echo
# 026's cursor scheme, built here so both are measured on the same tree.
rm -f "$OUT/publish26"
gcc -O2 -o "$OUT/publish26" "$E26/publish.c" \
  -I"$AOSP/include" -L"$AOSP/lib" -lclang -Wl,-rpath,"$AOSP/lib" 2>&1 | head -10
if [ ! -x "$OUT/publish26" ]; then
  echo "  SKIPPED: 026's scheme did not build (needs AOSP's libclang at $AOSP)."
  echo "  Gate 2 is the claim that a header's surface is a property of the"
  echo "  header, and skipping it is recorded rather than quietly passed."
  gate2=skipped
else
  RD26=$("$AOSP/bin/clang" -print-resource-dir)
  agree=0; differ=0; first=""
  for f in "$LIBUV"/src/*.c "$LIBUV"/src/unix/*.c; do
    [ -f "$f" ] || continue
    "$OUT/publish26" "$LIBUV" "$f" "$OUT/n26" "${BASE[@]/-resource-dir $RD/}" \
      -resource-dir "$RD26" >/dev/null 2>&1 || continue
    # shellcheck disable=SC2046
    "$CLANG" "${BASE[@]}" -O2 $(plugin_args "$OUT/npl") -fsyntax-only "$f" \
      >/dev/null 2>&1 || continue
    awk -F'\t' '/^PUB/ { print $2 }' "$OUT/n26" | sort -u > "$OUT/s26"
    awk -F'\t' '/^PUB/ { print $2 }' "$OUT/npl" | sort -u > "$OUT/spl"
    if cmp -s "$OUT/s26" "$OUT/spl"; then
      agree=$((agree + 1))
    else
      differ=$((differ + 1))
      [ -n "$first" ] || first=$(basename "$f")
    fi
  done
  total=$((agree + differ))
  echo "  units where both schemes keyed: $total"
  echo "  published-name sets identical:  $agree"
  echo "  disagreeing:                    $differ${first:+  (first: $first)}"
  gate2=$([ "$differ" -eq 0 ] && echo pass || echo "differ=$differ")
  if [ "$differ" -ne 0 ]; then
    echo
    echo "  NOT a pass. Three renderings of one idea are the point of this"
    echo "  experiment, and the set of names is the part that must not move."
    diff "$OUT/s26" "$OUT/spl" | head -12 | sed 's/^/    /'
  fi
fi

echo
echo "######## GATE 3: what does it cost, on THIS clang's compile? ########"
echo
printf '  %-14s %5s %9s %11s %9s %8s  %s\n' \
       UNIT SIZE COMPILE 'WITH PLUGIN' MARGINAL 'OF COMP' VERDICT
: > "$OUT/rows-all"
for u in src/fs-poll.c src/unix/core.c src/unix/linux.c; do
  f="$LIBUV/$u"
  [ -f "$f" ] || continue
  kb=$(( $(stat -c %s "$f") / 1024 ))
  : > "$OUT/a"; : > "$OUT/b"
  for i in $(seq "$N"); do
    # Alternating within the round: a sequential block on this machine measures
    # thermal drift and prints it as a result - 025, twice.
    ms "$CLANG" "${BASE[@]}" -O2 -c "$f" -o "$OUT/u.o" >> "$OUT/a"
    # shellcheck disable=SC2046
    ms "$CLANG" "${BASE[@]}" -O2 $(plugin_args "$OUT/rows") -c "$f" \
       -o "$OUT/u2.o" >> "$OUT/b"
  done
  for s in a b; do
    bad=$(awk '$1 <= 0 { n++ } END { print n+0 }' "$OUT/$s")
    [ "$bad" = "0" ] || die "$bad non-positive sample(s) in $OUT/$s for $u"
  done
  A=$(best < "$OUT/a"); B=$(best < "$OUT/b")
  awk -v u="$(basename "$u")" -v kb="$kb" -v a="$A" -v b="$B" -v bar="$BAR" 'BEGIN {
    m = b - a; if (m < 0) m = 0
    printf "  %-14s %2dKB %6d ms %8d ms %6d ms %7.0f%%  %s\n",
           u, kb, a, b, m, m / a * 100, (m / a * 100 < bar) ? "clears" : "FAILS" }'
  echo "$(basename "$u") $kb $A $B" >> "$OUT/rows-all"
done

echo
echo "######## Reading this ########"
echo "  gate 1 (object identical): PASS on $gate1_units units"
echo "  gate 2 (names agree):      ${gate2:-not run}"
echo
echo "  MARGINAL is the plugin's whole cost: the walk, clang's pretty printer,"
echo "  the use-set. It pays NO parse, which is what 030 showed closes every"
echo "  standalone route - 78-94% of a compile for the second parse alone."
echo
echo "  The denominator is THIS clang, a plain Release build. AOSP's prebuilt is"
echo "  +pgo +bolt +lto and compiles faster, so these ratios are NOT comparable"
echo "  with 030's and are flattered by the slower host. Both arms are printed"
echo "  so the denominator is visible rather than implied."
echo
echo "What is NOT shown: a replay, so no avoided-rebuild figure and no cost"
echo "verdict; Windows; a key, a fingerprint or a catalogue entry - nothing here"
echo "is in src/; and a floor - best of $N per point, alternating, on a machine"
echo "025 measured at 21-129% spread for one unchanging build."
