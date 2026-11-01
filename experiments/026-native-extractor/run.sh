#!/usr/bin/env bash
#
# Experiment 026 - Plan 5 item E, by the route that is actually open.
#
# THE PLUGIN ROUTE IS CLOSED ON THIS TOOLCHAIN, AND THE FAILURE IS WORTH THE
# PARAGRAPH.
#
# AOSP's prebuilt clang ships 683 clang headers, 2000 LLVM headers,
# `FrontendPluginRegistry.h`, `libclang-cpp.so`, `libLLVM-21.so`, and accepts
# `-Xclang -load`. Everything looks present. A plugin built against it compiles
# to a 29 KB shared object, loads, and then:
#
#   error: unable to find plugin 'librarian-count'
#   double free or corruption (!prev)
#   malloc_consolidate(): unaligned fastbin chunk detected
#
# `nm -D` on `clang-21` says why: **0 exported clang symbols, 0
# FrontendPluginRegistry.** It was not built with
# LLVM_EXPORT_SYMBOLS_FOR_PLUGINS, so a plugin's undefined symbols cannot
# resolve against the host. Linking the plugin against libclang-cpp.so instead
# gives the process a SECOND copy of LLVM: the plugin registers into its own
# registry, which is why clang cannot find it, and two sets of LLVM globals
# corrupt the heap. A successful build that produces a broken plugin.
#
# That is a property of this build, not of Linux - LLVM supports plugins on unix.
#
# BUT THE CONSTRAINT WAS NEVER "A PLUGIN".
#
# 021 and 022 measured that 70-86% of a derivation is writing an AST out as JSON
# and reading it back, and the figure they gate - 49-62% of a compile - is
# `(parse + walk) / compile` where the parse is a SEPARATE one. A standalone
# tool that parses the unit itself and walks the AST in process pays exactly
# that, needs no symbol export, no plugin and no install: `libclang.so` is here
# and exports the C API, which links with plain gcc and needs no ABI matching.
#
# A plugin would still be strictly better, because it shares the compile's parse
# rather than paying its own. This is the route the measurement already models.
#
# It installs nothing, reads one toolchain and libuv read-only, and writes only
# under /tmp.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
OUT=${OUT:-/tmp/librarian-026}
LIBUV="$OUT/libuv"
N=${N:-15}

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
[ -f "$P/include/clang-c/Index.h" ] || die "no libclang headers under $P/include"
command -v gcc >/dev/null 2>&1 || die "no gcc to build the extractor with"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

LOCK="$OUT/run.lock"
if [ -e "$LOCK" ]; then
  die "$LOCK exists: another run is using $OUT, or one was killed. Remove it, \
or set OUT to a directory of your own."
fi
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

# /tmp does not survive between wsl.exe invocations, so libuv is staged rather
# than assumed.
if [ ! -d "$LIBUV/src" ]; then
  [ -d "$SRC" ] || die "no libuv at $SRC; set SRC"
  mkdir -p "$LIBUV"
  cp -r "$SRC/include" "$SRC/src" "$LIBUV/" || die "cannot stage libuv"
fi

# The resource directory. The clang DRIVER supplies this implicitly; libclang
# does not, and without it the parse fails on `stddef.h`. The extractor refuses
# to report counts from a parse that produced errors, which is how this was
# found rather than silently producing a smaller number.
RD=$("$P/bin/clang" -print-resource-dir)
[ -d "$RD/include" ] || die "no resource dir at $RD"

FLAGS=(-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
       -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")

echo "######## Experiment 026: the extractor, in process, no JSON ########"
echo "clang:  $("$P/bin/clang" --version 2>&1 | head -1)"
echo "libclang: $(ls -la "$P/lib/libclang.so" | awk '{print $5}') bytes, C API"
echo

echo "=== building against libclang's C API, with plain gcc ==="
gcc -O2 -o "$OUT/extract" "$HERE/extract.c" \
  -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -10
[ -x "$OUT/extract" ] || die "the extractor did not build"
echo "  built $(ls -la "$OUT/extract" | awk '{print $5}') bytes - no plugin, no"
echo "  symbol export, no ABI matching, nothing installed"
echo

echo "=== does it see the same AST the JSON pipeline saw? ==="
"$OUT/extract" "$LIBUV" "$LIBUV/src/fs-poll.c" "${FLAGS[@]}" \
  || die "the extractor refused; see the error above"
echo "  022, through the JSON pipeline on this unit:"
echo "    3790 top-level declarations, 748 of them libuv's"
echo "  The PROJECT count is the one that has to agree - it is what a key is"
echo "  made of. The totals need not: libclang's cursor visitor and the JSON"
echo "  dump do not enumerate implicit and builtin declarations identically."
echo

echo "=== what it costs, $N rounds, extract and compile adjacent ==="
echo "  Adjacent so the ratio's numerator and denominator share machine state:"
echo "  022's stability run measured a ratio varying by 23% where its own"
echo "  denominator varied by 111%, because the drift partly cancels."
echo
printf '  %-16s %6s %26s %9s\n' UNIT SIZE "RATIO min-max (median)" VERDICT
BAR=77.1
for u in src/fs-poll.c src/unix/core.c src/unix/linux.c; do
  [ -f "$LIBUV/$u" ] || { echo "  skip $u: not present"; continue; }
  : > "$OUT/r"
  for i in $(seq "$N"); do
    e=$("$OUT/extract" "$LIBUV" "$LIBUV/$u" "${FLAGS[@]}" 2>/dev/null \
        | grep -oE '[0-9]+ ms' | grep -oE '[0-9]+')
    t0=$(date +%s%N)
    "$P/bin/clang" "${FLAGS[@]}" -c "$LIBUV/$u" -o "$OUT/u.o" 2>/dev/null
    t1=$(date +%s%N)
    c=$(( (t1 - t0) / 1000000 ))
    [ -n "$e" ] && [ "$c" -gt 0 ] \
      && awk "BEGIN{printf \"%.1f\n\", $e / $c * 100}" >> "$OUT/r"
  done
  n=$(wc -l < "$OUT/r")
  [ "$n" -ge 3 ] || die "only $n usable rounds for $u"
  sort -n "$OUT/r" -o "$OUT/r"
  kb=$(( $(stat -c %s "$LIBUV/$u") / 1024 ))
  awk -v u="$(basename "$u")" -v kb="$kb" -v bar="$BAR" -v n="$n" '{a[NR]=$1} END {
    md = (NR%2) ? a[(NR+1)/2] : (a[NR/2]+a[NR/2+1])/2
    if (a[NR] < bar)      v = "clears"
    else if (a[1] >= bar) v = "FAILS"
    else                  v = "STRADDLES"
    printf "  %-16s %4dK  %10.0f%%-%.0f%% (median %.0f%%) %9s  n=%d\n",
           u, kb, a[1], a[NR], md, v, n }' "$OUT/r"
done
echo
echo "  The bar from Plan 4's verdict is ${BAR}%. 022 predicted this route at"
echo "  49-62% of a compile, from (parse + walk) / compile."
echo
echo "What is NOT shown: a plugin, which would share the compile's parse instead"
echo "of paying its own and is strictly cheaper than this; any extraction - the"
echo "tool counts declarations and attributes them to files, it does not hash a"
echo "published surface; and a quiet machine."
