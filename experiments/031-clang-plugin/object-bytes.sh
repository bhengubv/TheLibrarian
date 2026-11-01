#!/usr/bin/env bash
#
# Does the plugin's use-set MISS A CHANGE? Settled against object bytes.
#
# The plugin cites four names fewer than 026 on 34 of 44 libuv units -
# uv_errno_t, uv_stdio_flags, uv_thread_create_flags, uv_loop_option. All four
# ARE published in whole mode, so it is the use-set and not the naming. Citing
# fewer names is the direction that SHIPS A STALE OBJECT, and two attempts to
# reason out the cause contradicted the data, so this stops arguing.
#
# 010's method, and the only gate this project accepts for a missed change:
# change a declaration, then for every unit ask two independent questions.
#
#   did the KEY move?     the scheme's own answer
#   did the OBJECT move?  the truth, from the compiler
#
#   object moved, key did not  ->  MISSED CHANGE. Fatal. A stale artifact
#                                  served as a cache hit, which is the only
#                                  failure mode this project treats as fatal.
#   key moved, object did not  ->  wasted rebuild. The acceptable direction.
#
# 026 runs as the control on the same patterns, so the comparison is between
# two schemes on one tree rather than between a scheme and a hope.
#
# THE PATTERNS, AND WHAT EACH IS EXPECTED TO DO, WRITTEN BEFORE THE RUN.
#
#   P1  uv_loop_option's first value 0 -> 1, which SHIFTS all three. Units that
#       switch on UV_METRICS_IDLE_TIME or UV_LOOP_USE_IO_URING_SQPOLL must
#       change object bytes. This is the positive control: if NO object moves on
#       P1, the harness is not testing anything and says so.
#   P2  uv_errno_t's UV_ERRNO_MAX = UV__EOF - 1 -> - 2. One enumerator's value
#       in the enum whose typedef name the plugin does not cite. Few units are
#       expected to move, which is what makes it the interesting case.
#   P3  a new, unused enumerator appended to uv_loop_option. The enum's text
#       changes and no existing value does, so NO object should move - this
#       measures waste, and a scheme reporting a missed change here would be
#       reporting one that cannot exist.
#
# It installs nothing and writes only under $OUT.
set -u

OUT=${OUT:-/tmp/librarian-031-bytes}
LIBUV_SRC=${LIBUV_SRC:-/mnt/c/Development/repos/reference/libuv}
E26=${E26:-/mnt/c/Development/repos/TheLibrarian/experiments/026-native-extractor}
AOSP=${AOSP:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
BUILD=${BUILD:-/home/geektrading/llvm/build}
SRC=${SRC:-/home/geektrading/llvm/llvm-project}
HERE=$(cd "$(dirname "$0")" && pwd)
CLANG="$BUILD/bin/clang"
LIBUV="$OUT/libuv"
PLUGIN="$OUT/librarian-publish.so"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$CLANG" ] || die "no clang at $CLANG"

LOCK="$OUT/run.lock"
[ -e "$LOCK" ] && die "$LOCK exists: another run is using $OUT"
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

rm -rf "$LIBUV"; mkdir -p "$LIBUV"
cp -r "$LIBUV_SRC/include" "$LIBUV_SRC/src" "$LIBUV/" || die "cannot stage libuv"
cp -r "$LIBUV/include" "$OUT/include.orig"
cp -r "$LIBUV/src" "$OUT/src.orig"

rm -f "$PLUGIN"
g++ -std=c++17 -fno-rtti -fPIC -shared -O2 -o "$PLUGIN" \
    "$HERE/publish-plugin.cpp" \
    -I"$SRC/clang/include" -I"$BUILD/tools/clang/include" \
    -I"$SRC/llvm/include" -I"$BUILD/include" -D_GNU_SOURCE \
    -D__STDC_CONSTANT_MACROS -D__STDC_FORMAT_MACROS -D__STDC_LIMIT_MACROS \
    2>&1 | head -20
[ -f "$PLUGIN" ] || die "the plugin did not build"

rm -f "$OUT/publish26"
gcc -O2 -o "$OUT/publish26" "$E26/publish.c" \
  -I"$AOSP/include" -L"$AOSP/lib" -lclang -Wl,-rpath,"$AOSP/lib" 2>&1 | head -10
[ -x "$OUT/publish26" ] || die "026's publish.c did not build"

RD=$("$CLANG" -print-resource-dir)
RD26=$("$AOSP/bin/clang" -print-resource-dir)
B=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE -DNDEBUG
   -I"$LIBUV/include" -I"$LIBUV/src")

units=()
for f in "$LIBUV"/src/*.c "$LIBUV"/src/unix/*.c; do
  [ -f "$f" ] || continue
  units+=("$f")
done
[ "${#units[@]}" -gt 0 ] || die "no units"

# state <tag>: for every unit, the plugin key, 026's key, and the object hash.
state() {
  local tag=$1 f u
  : > "$OUT/k-pl-$tag"; : > "$OUT/k-26-$tag"; : > "$OUT/obj-$tag"
  for f in "${units[@]}"; do
    u=$(basename "$f")
    if "$CLANG" "${B[@]}" -resource-dir "$RD" \
         -Xclang -load -Xclang "$PLUGIN" \
         -Xclang -add-plugin -Xclang librarian-publish \
         -Xclang -plugin-arg-librarian-publish -Xclang "root=$LIBUV" \
         -Xclang -plugin-arg-librarian-publish -Xclang "out=$OUT/r" \
         -fsyntax-only "$f" >/dev/null 2>&1; then
      echo "$u $(sha256sum < "$OUT/r" | cut -d' ' -f1)" >> "$OUT/k-pl-$tag"
    fi
    if "$OUT/publish26" "$LIBUV" "$f" "$OUT/r26" "${B[@]}" \
         -resource-dir "$RD26" >/dev/null 2>&1; then
      echo "$u $(sha256sum < "$OUT/r26" | cut -d' ' -f1)" >> "$OUT/k-26-$tag"
    fi
    if "$CLANG" "${B[@]}" -resource-dir "$RD" -O2 -c "$f" -o "$OUT/o.o" \
         >/dev/null 2>&1; then
      echo "$u $(sha256sum < "$OUT/o.o" | cut -d' ' -f1)" >> "$OUT/obj-$tag"
    fi
  done
}

restore() {
  rm -rf "$LIBUV/include" "$LIBUV/src"
  cp -r "$OUT/include.orig" "$LIBUV/include"
  cp -r "$OUT/src.orig" "$LIBUV/src"
}

echo "######## Control: are these objects reproducible at all? ########"
"$CLANG" "${B[@]}" -resource-dir "$RD" -O2 -c "${units[0]}" -o "$OUT/c1.o" \
  2>/dev/null || die "control compile failed"
sleep 1
"$CLANG" "${B[@]}" -resource-dir "$RD" -O2 -c "${units[0]}" -o "$OUT/c2.o" \
  2>/dev/null || die "control compile failed"
cmp -s "$OUT/c1.o" "$OUT/c2.o" \
  || die "two compiles of an unchanged unit differ, so 'the object moved' means \
nothing and no verdict from this run would either. 023 says C needs no flag on \
Linux; this clang is a fresh build and that is now in question."
echo "  PASS: two compiles of an unchanged unit are byte-identical."
echo

echo "capturing the baseline over ${#units[@]} units ..."
state base
echo "  plugin keyed $(wc -l < "$OUT/k-pl-base"), 026 keyed \
$(wc -l < "$OUT/k-26-base"), objects $(wc -l < "$OUT/obj-base")"
echo

# NOT anchored with $. The reference checkout lives on a Windows filesystem and
# is CRLF, so every line ends `,\r` and `$` matches after the CR, not before it.
# The first run of this harness edited nothing and its own refusal caught it -
# which is the recorded lesson about CRLF checkouts for the second time, after
# 42 voice sidecars once failed their SHA for the same reason.
apply() {
  case $1 in
  P1) sed -i 's/UV_LOOP_BLOCK_SIGNAL = 0,/UV_LOOP_BLOCK_SIGNAL = 1,/' \
        "$LIBUV/include/uv.h" ;;
  P2) sed -i 's/UV_ERRNO_MAX = UV__EOF - 1/UV_ERRNO_MAX = UV__EOF - 2/' \
        "$LIBUV/include/uv.h" ;;
  P3) sed -i 's/} uv_loop_option;/  ,UV_LOOP_LIBRARIAN_PROBE\n} uv_loop_option;/' \
        "$LIBUV/include/uv.h" ;;
  esac
}

for p in P1 P2 P3; do
  restore
  apply "$p"
  # A pattern that did not change the file is a pattern that tested nothing.
  if diff -q "$OUT/include.orig/uv.h" "$LIBUV/include/uv.h" >/dev/null; then
    die "$p changed nothing in uv.h; the declaration it targets is not spelled \
the way this harness assumes, and a pattern that edits nothing would report a \
clean PASS for every scheme"
  fi
  state "$p"

  echo "=== $p ==="
  for scheme in pl 26; do
    moved_obj=0; missed=0; wasted=0; first_miss=""
    while read -r u h; do
      ob=$(awk -v u="$u" '$1 == u { print $2 }' "$OUT/obj-base")
      op=$(awk -v u="$u" '$1 == u { print $2 }' "$OUT/obj-$p")
      kb=$(awk -v u="$u" '$1 == u { print $2 }' "$OUT/k-$scheme-base")
      kp=$(awk -v u="$u" '$1 == u { print $2 }' "$OUT/k-$scheme-$p")
      [ -n "$ob" ] && [ -n "$op" ] && [ -n "$kb" ] && [ -n "$kp" ] || continue
      objm=0; keym=0
      [ "$ob" != "$op" ] && objm=1
      [ "$kb" != "$kp" ] && keym=1
      [ "$objm" = 1 ] && moved_obj=$((moved_obj + 1))
      if [ "$objm" = 1 ] && [ "$keym" = 0 ]; then
        missed=$((missed + 1)); [ -n "$first_miss" ] || first_miss=$u
      fi
      [ "$objm" = 0 ] && [ "$keym" = 1 ] && wasted=$((wasted + 1))
    done < "$OUT/obj-base"
    name=$([ "$scheme" = pl ] && echo "the plugin" || echo "026")
    printf '  %-12s objects moved %2d   MISSED %2d%s   wasted %2d\n' \
      "$name" "$moved_obj" "$missed" \
      "$([ -n "$first_miss" ] && echo " ($first_miss)" || echo "")" "$wasted"
  done
  # The positive control, per pattern rather than at the end.
  om=$(while read -r u _; do
         ob=$(awk -v u="$u" '$1 == u { print $2 }' "$OUT/obj-base")
         op=$(awk -v u="$u" '$1 == u { print $2 }' "$OUT/obj-$p")
         [ -n "$op" ] && [ "$ob" != "$op" ] && echo x
       done < "$OUT/obj-base" | grep -c x || true)
  if [ "$p" = P1 ] && [ "$om" = "0" ]; then
    die "P1 moved no object bytes. It is this harness's positive control - if \
shifting every value of uv_loop_option changes nothing, the patterns are not \
reaching the compiler and a clean sheet below would mean nothing."
  fi
  if [ "$p" = P3 ] && [ "$om" != "0" ]; then
    echo "  NOTE: P3 moved $om object(s) although it only appends an unused"
    echo "  enumerator. Expected 0 - the expectation was wrong, not the result."
  fi
  echo
done
restore

echo "######## Reading this ########"
echo "  MISSED is the only fatal column: the object changed and the key did"
echo "  not, so the shelf would serve a stale artifact as a cache hit."
echo "  wasted is the acceptable direction - a rebuild that was not needed."
echo
echo "What is NOT shown: a replay, so no cost figure; the other 5 names, since"
echo "026's position-bearing ones are its defect and not a disagreement to"
echo "settle; and Windows."
