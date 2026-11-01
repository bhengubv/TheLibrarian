#!/usr/bin/env bash
#
# Experiment 027 - Plan 5 item C: does a precompiled header change the ratio?
#
# 017 named the precompiled header as the obvious untested route and did not
# test it. 021 priced it by arithmetic at 206-276% of a compile - a loss - on
# the grounds that it removes the PARSE, which is the smallest of the three
# large shares. 022 went further: on Linux the parse is 9.2% of a derivation, so
# a PCH is "even less use here than there".
#
# WHY THAT ARITHMETIC IS NOT GOOD ENOUGH TO CLOSE THE ITEM.
#
# The same arithmetic has been wrong twice in this sequence, both times in a way
# a measurement caught:
#
#   021 predicted the plugin route at 49-62% of a compile. Measured with a real
#   tool: 46-91% on a typical unit - wrong in both directions.
#
#   025 swept parallelism sequentially and produced a clean trend. Alternating,
#   the ordering inverted and the hypothesis was withdrawn.
#
# A prediction from a source with that record is a reason to measure, not a
# reason to skip. So this measures it.
#
# WHAT IS MEASURED, AND BOTH SIDES OF IT.
#
# A PCH could help two different things and 021 only priced one:
#
#   the COMPILE, which is the denominator of every ratio in Plans 4 and 5. If a
#   PCH speeds the compile up more than the extraction, every ratio gets WORSE.
#
#   the EXTRACTION, through libclang's own -include-pch.
#
# So both are measured with and without, alternating, and the ratio is reported
# both ways. A PCH that halves both changes nothing; one that halves only the
# compile makes this project's case worse, and that possibility is the reason to
# run it rather than reason about it.
#
# It installs nothing and writes only under $OUT.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
EXTRACT_SRC=${EXTRACT_SRC:-/mnt/c/Development/repos/TheLibrarian/experiments/026-native-extractor/extract.c}
OUT=${OUT:-/tmp/librarian-027}
N=${N:-9}
LIBUV="$OUT/libuv"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
command -v gcc >/dev/null 2>&1 || die "no gcc"
[ -f "$EXTRACT_SRC" ] || die "no extractor source at $EXTRACT_SRC"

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

FLAGS=(-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
       -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")

# The prefix. libuv's units all include "uv-common.h", which pulls uv.h,
# assert.h, stddef.h, stdlib.h and the platform header - which is where 022
# measured 75% of the AST coming from. Precompiling that is the most a PCH can
# do for this tree.
cat > "$OUT/prefix.h" <<'H'
#include "uv-common.h"
H

echo "######## Experiment 027: the precompiled header ########"
echo "clang: $("$P/bin/clang" --version 2>&1 | head -1)"
echo
echo "=== building the PCH of uv-common.h ==="
"$P/bin/clang" "${FLAGS[@]}" -x c-header "$OUT/prefix.h" -o "$OUT/prefix.pch" \
  2>&1 | head -10
[ -s "$OUT/prefix.pch" ] || die "the PCH did not build"
echo "  $(ls -la "$OUT/prefix.pch" | awk '{print $5}') bytes"
echo

# A PCH that is silently ignored would make every figure below identical and
# read as "a PCH changes nothing". Proved rather than assumed: with
# -include-pch and a deliberately broken include path, a unit that needs the
# prefix must still compile, which it can only do from the PCH.
echo "=== control: is the PCH actually being used? ==="
# A .c that names a uv.h type and includes NOTHING, compiled with no -I. It can
# only resolve uv_loop_t from the PCH, so if it compiles the PCH is live and if
# it does not the PCH is being ignored - in which case every figure below would
# be two runs of one configuration reported as two.
#
# The first version of this control compiled the prefix HEADER itself with
# -include-pch, which conflicts: the PCH injects the same declarations the
# header then re-declares, and clang refuses for a reason that has nothing to
# do with whether the PCH works.
cat > "$OUT/needs-prefix.c" <<'C'
uv_loop_t *librarian_probe(void) { return 0; }
C
if "$P/bin/clang" -O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 \
     -D_LARGEFILE_SOURCE -DNDEBUG -resource-dir "$RD" \
     -include-pch "$OUT/prefix.pch" -fsyntax-only "$OUT/needs-prefix.c" \
     2>"$OUT/ctl.err"; then
  echo "  a unit naming uv_loop_t with no #include and no -I compiles, so the"
  echo "  PCH is supplying the declarations"
else
  echo "  the control unit did not compile:"
  head -3 "$OUT/ctl.err" | sed 's/^/    /'
  die "the PCH is not being consumed; every figure below would be two runs of \
the same configuration reported as two"
fi
echo

ms() { local t0 t1; t0=$(date +%s%N); "$@" >/dev/null 2>&1; t1=$(date +%s%N)
       echo $(( (t1 - t0) / 1000000 )); }

best() { sort -n | head -1; }

echo "=== compile and extraction, with and without, alternating ==="
printf '  %-16s %10s %10s %10s %10s %9s %9s\n' \
  UNIT "COMPILE" "+PCH" "EXTRACT" "+PCH" "RATIO" "+PCH"
for u in src/fs-poll.c src/unix/core.c src/unix/linux.c; do
  f="$LIBUV/$u"
  [ -f "$f" ] || { echo "  skip $u"; continue; }
  : > "$OUT/c"; : > "$OUT/cp"; : > "$OUT/e"; : > "$OUT/ep"
  for i in $(seq "$N"); do
    # Alternating within each round: a sequential block measures drift and
    # prints it as a result, which 025 established twice.
    ms "$P/bin/clang" "${FLAGS[@]}" -c "$f" -o "$OUT/u.o" >> "$OUT/c"
    ms "$P/bin/clang" "${FLAGS[@]}" -include-pch "$OUT/prefix.pch" \
       -c "$f" -o "$OUT/u.o" >> "$OUT/cp"
    ms "$OUT/extract" "$LIBUV" "$f" "${FLAGS[@]}" >> "$OUT/e"
    ms "$OUT/extract" "$LIBUV" "$f" "${FLAGS[@]}" \
       -include-pch "$OUT/prefix.pch" >> "$OUT/ep"
  done
  C=$(best < "$OUT/c"); CP=$(best < "$OUT/cp")
  E=$(best < "$OUT/e"); EP=$(best < "$OUT/ep")
  kb=$(( $(stat -c %s "$f") / 1024 ))
  awk -v n="$(basename "$u") ${kb}K" -v c="$C" -v cp="$CP" -v e="$E" -v ep="$EP" 'BEGIN {
    r  = (c  > 0) ? e  / c  * 100 : 0
    rp = (cp > 0) ? ep / cp * 100 : 0
    printf "  %-16s %7d ms %7d ms %7d ms %7d ms %8.0f%% %8.0f%%\n",
           n, c, cp, e, ep, r, rp }'
done

echo
echo "  Best of $N per point, alternating. The bar from Plan 4 is 77.1%."
echo
echo "What is NOT shown: a PCH in libuv's own build - this is -include-pch on"
echo "the command line, not a change to its CMakeLists; the Windows side, where"
echo "022 measured the parse at 25.8% of a derivation rather than 9.2%; and any"
echo "precision figure, which a PCH cannot affect because it changes what is"
echo "parsed from, not what is published."
