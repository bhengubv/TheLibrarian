#!/usr/bin/env bash
#
# Experiment 028 - Plan 5 item B: what discarding the unread JSON can save.
#
# Item B proposes streaming the AST dump and discarding the declarations that
# are not the project's - 90% of them on Windows, 75% on Linux - instead of
# building them and throwing them away. 021 priced it at 161-209% of a compile,
# still a loss. That arithmetic has since been wrong three times: the plugin
# route (predicted 49-62%, measured 46-91%), the parallelism sweep (a trend that
# inverted under alternation), and the precompiled header (predicted to help,
# measured to hurt). So the figure is not evidence either way.
#
# WHAT BOUNDS IT, AND IT IS NOT THE 90%.
#
# A streaming parser still READS AND SCANS every byte, because skipping a
# subtree means finding where it ends. What it saves is BUILDING the nodes it
# discards. So the ceiling is the build cost and the floor is the scan cost, and
# `scan.c` measures both over a real dump.
#
# And 027's finding applies directly: item B shrinks the NUMERATOR, which is the
# lever that turned out not to matter when the denominator moves.
#
# It installs nothing and writes only under $OUT.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
OUT=${OUT:-/tmp/librarian-028}
RUNS=${RUNS:-5}
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LIBUV="$OUT/libuv"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
command -v gcc >/dev/null 2>&1 || die "no gcc"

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

rm -f "$OUT/scan"
gcc -O2 -o "$OUT/scan" "$HERE/scan.c" 2>&1 | head -10 || true
[ -x "$OUT/scan" ] || die "scan.c did not build"

RD=$("$P/bin/clang" -print-resource-dir)
FLAGS=(-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
       -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")

echo "######## Experiment 028: what item B can save ########"
echo "clang: $("$P/bin/clang" --version 2>&1 | head -1)"
echo

for u in src/fs-poll.c src/unix/linux.c; do
  f="$LIBUV/$u"
  [ -f "$f" ] || { echo "  skip $u"; continue; }
  echo "=== $(basename "$u") ==="
  "$P/bin/clang" "${FLAGS[@]}" -Xclang -ast-dump=json -fsyntax-only "$f" \
    > "$OUT/ast.json" 2>/dev/null
  [ -s "$OUT/ast.json" ] || die "no AST dump for $u"
  "$OUT/scan" "$OUT/ast.json" "$RUNS" || die "the scan failed for $u"
  echo
done

echo "######## Reading this ########"
echo "  The scan is what a streaming parser cannot avoid: to skip a subtree it"
echo "  has to find the end of it. So the percentage above is the MOST item B"
echo "  could remove from the read-back, and the read-back is one of four shares"
echo "  021 measured - parse, serialise, read back, walk."
echo
echo "  022 measured the read-back at 33.8% of a derivation on Linux. Item B's"
echo "  ceiling is that share times the fraction above, and nothing else moves:"
echo "  the compiler still writes the whole dump, because -ast-dump=json has no"
echo "  filter, which is what 026's extractor avoids by not using JSON at all."
echo
echo "What is NOT shown: src/json.rs, which is the parser that would actually"
echo "change. This is C, so the absolute times do not carry across; the ratio of"
echo "scanning to building does, because both parsers scan the same bytes and"
echo "both allocate per node. And the build arm models allocation only - a real"
echo "parser also builds maps and vectors - so it is a floor on the build cost,"
echo "which makes the saving above an OVER-estimate of item B's ceiling."
