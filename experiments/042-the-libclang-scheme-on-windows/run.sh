#!/usr/bin/env bash
#
# Experiment 042, the Linux arm - THE REGRESSION GATE.
#
# 042 is about Windows. This script is the half that makes the Windows half
# safe to believe: porting `publish.c` off two POSIX functions and guarding one
# libclang call changed the extractor's code, and a renderer that emits one
# byte differently is a different key. So 026's own gates re-run here, from
# 026's own scripts, over 026's own fixtures.
#
# WHAT CHANGED IN publish.c, AND WHY EACH CHANGE COULD HAVE MOVED A KEY
#
#   open_memstream -> a growable buffer. The renderer wrote a declaration into
#     a FILE*; POSIX has open_memstream and Windows has no equivalent at all -
#     no fmemopen, no funopen, no way to hand stdio a buffer. Now both
#     platforms append to the same buffer. Every write site changed.
#
#   strdup -> _strdup on Windows only. A macro, no behaviour.
#
#   clang_Cursor_Evaluate guarded. THE ONE THAT MATTERS. It aborts on a string
#     literal that is not one byte per character, in libclang's own assertion,
#     and the guard renders such a literal from its own tokens instead. On
#     Linux the guard never fires - POSIX headers have no wide literals - so
#     these gates prove the change is inert where it is not needed, and the
#     Windows arm proves it is sufficient where it is.
#
# PASS is 026's published numbers unchanged: 31 of 34 patterns caught, 3
# wasted, 0 missed, and the consistency gate holding across libuv's units.
#
# It installs nothing, reads the toolchain and libuv read-only, and writes only
# under /tmp.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
LIBUV=${LIBUV:-/mnt/c/Development/repos/reference/libuv}
H="$REPO/experiments/026-native-extractor"

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$P/bin/clang" ] || die "no clang at $P"
[ -f "$H/publish.c" ] || die "no 026 harness under $REPO"
[ -d "$LIBUV/.git" ] || die "no libuv checkout at $LIBUV"
command -v gcc >/dev/null 2>&1 || die "no gcc"

echo "######## 042, Linux arm: 026's gates over the ported extractor ########"
echo "publish.c $(md5sum "$H/publish.c" | cut -c1-12)"
echo

# The first thing to establish is that it still BUILDS with a plain gcc against
# a complete libclang, because 026's claim was "17 KB, plain gcc, no install"
# and a port that needed a C++ compiler or a new flag would have cost that.
OUT=${OUT:-/tmp/librarian-042}
mkdir -p "$OUT"
rm -f "$OUT/publish"
gcc -O2 -o "$OUT/publish" "$H/publish.c" \
  -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -20
[ -x "$OUT/publish" ] || die "publish.c no longer builds with plain gcc"
echo "builds with plain gcc: $(stat -c %s "$OUT/publish") bytes"
echo

# One more control that costs nothing and would have caught a buffer bug: the
# same unit extracted twice must produce the same bytes. The growable buffer is
# new code on this platform too.
RD="$("$P/bin/clang" -print-resource-dir)"
# 026's own flags for libuv, verbatim. The first version of this control
# invented a shorter list and the extractor refused the unit on
# `unknown type name 'pthread_rwlock_t'` - libuv needs _GNU_SOURCE. A
# control that fails because the control is wrong says nothing about
# what it was meant to check.
CF=(-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
    -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")
for r in 1 2; do
  "$OUT/publish" "$LIBUV" "$LIBUV/src/uv-common.c" "$OUT/lin-$r.txt" "${CF[@]}" \
    >/dev/null 2>&1 || die "the ported extractor failed on src/uv-common.c"
done
if cmp -s "$OUT/lin-1.txt" "$OUT/lin-2.txt"; then
  echo "two extractions of src/uv-common.c are byte-identical: $(wc -l < "$OUT/lin-1.txt") rows, $(stat -c %s "$OUT/lin-1.txt") bytes"
else
  die "two extractions of the same unit differ; the new buffer is not stable"
fi
echo

echo "######## 026d's precision gate, re-run ########"
P="$P" REPO="$REPO" bash "$H/precision.sh" || die "026d's precision gate failed"

echo
echo "######## 026's consistency gate over libuv, re-run ########"
P="$P" REPO="$REPO" LIBUV="$LIBUV" bash "$H/libuv.sh" \
  || die "026's libuv gate failed"

echo
echo "042 Linux arm complete. Compare the two gate summaries above against"
echo "026's RESULT.md: 31 caught, 3 wasted, 0 missed, and the consistency gate"
echo "holding. Anything else is a regression from the Windows port."
