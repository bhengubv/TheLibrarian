#!/usr/bin/env bash
#
# Gate 2 failed: 10 of 44 units agree, 34 differ, and the first difference is a
# name 026 publishes and the plugin does not. Fewer names is the direction that
# SHIPS A STALE OBJECT, so this asks three questions before anything is changed:
#
#   1. Is it one-sided? If the plugin's set is always a subset, the cause is a
#      name it never reaches. If it is two-sided, the two schemes disagree about
#      what a unit uses.
#   2. Is it publish_names or the use-set? The whole published set and the cited
#      subset are different claims, and only the first is "a header's surface is
#      a property of the header".
#   3. What kind of name? One pattern across 34 units is a defect; 34 patterns
#      is a design problem.
set -u

OUT=${OUT:-/tmp/librarian-031}
LIBUV="$OUT/libuv"
AOSP=${AOSP:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
BUILD=${BUILD:-/home/geektrading/llvm/build}
CLANG="$BUILD/bin/clang"
PLUGIN="$OUT/librarian-publish.so"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$OUT/publish26" ] || die "no publish26; run run.sh first"
[ -f "$PLUGIN" ] || die "no plugin; run run.sh first"

RD=$("$CLANG" -print-resource-dir)
RD26=$("$AOSP/bin/clang" -print-resource-dir)
B=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE -DNDEBUG
   -I"$LIBUV/include" -I"$LIBUV/src")

only26_all="$OUT/only26-all"; onlypl_all="$OUT/onlypl-all"
: > "$only26_all"; : > "$onlypl_all"
printf '%-16s %7s %7s %9s %9s\n' UNIT 026 PLUGIN 'ONLY 026' 'ONLY PLUGIN'
n=0
for f in "$LIBUV"/src/*.c "$LIBUV"/src/unix/*.c; do
  [ -f "$f" ] || continue
  "$OUT/publish26" "$LIBUV" "$f" "$OUT/d26" "${B[@]}" -resource-dir "$RD26" \
    >/dev/null 2>&1 || continue
  "$CLANG" "${B[@]}" -resource-dir "$RD" -O2 \
    -Xclang -load -Xclang "$PLUGIN" \
    -Xclang -add-plugin -Xclang librarian-publish \
    -Xclang -plugin-arg-librarian-publish -Xclang "root=$LIBUV" \
    -Xclang -plugin-arg-librarian-publish -Xclang "out=$OUT/dpl" \
    -fsyntax-only "$f" >/dev/null 2>&1 || continue
  awk -F'\t' '/^PUB/ { print $2 }' "$OUT/d26" | sort -u > "$OUT/x26"
  awk -F'\t' '/^PUB/ { print $2 }' "$OUT/dpl" | sort -u > "$OUT/xpl"
  a=$(wc -l < "$OUT/x26"); b=$(wc -l < "$OUT/xpl")
  o26=$(comm -23 "$OUT/x26" "$OUT/xpl"); opl=$(comm -13 "$OUT/x26" "$OUT/xpl")
  c26=$(printf '%s' "$o26" | grep -c . || true)
  cpl=$(printf '%s' "$opl" | grep -c . || true)
  [ "$c26" = "0" ] && [ "$cpl" = "0" ] && continue
  n=$((n + 1))
  [ "$n" -le 8 ] && printf '%-16s %7d %7d %9s %9s\n' \
    "$(basename "$f")" "$a" "$b" "$c26" "$cpl"
  printf '%s\n' "$o26" | grep . >> "$only26_all" || true
  printf '%s\n' "$opl" | grep . >> "$onlypl_all" || true
done

echo
echo "=== is it one-sided? ==="
echo "  distinct names ONLY 026 publishes:   $(sort -u "$only26_all" | grep -c .)"
echo "  distinct names ONLY the plugin does: $(sort -u "$onlypl_all" | grep -c .)"
echo
echo "=== the 15 commonest names 026 has and the plugin lacks ==="
sort "$only26_all" | uniq -c | sort -rn | head -15 | sed 's/^/  /'
echo
echo "=== the 15 commonest the plugin has and 026 lacks ==="
sort "$onlypl_all" | uniq -c | sort -rn | head -15 | sed 's/^/  /'
echo
echo "=== publish_names or the use-set? ==="
echo "Taking one missing name and asking whether the plugin published it AT ALL"
echo "(as a row) versus merely not citing it. A row that exists but is not cited"
echo "is a USE-SET difference; a row that does not exist is a NAMING defect."
miss=$(sort "$only26_all" | uniq -c | sort -rn | head -1 | awk '{print $2}')
echo "  name under test: $miss"
"$CLANG" "${B[@]}" -resource-dir "$RD" -O2 \
  -Xclang -load -Xclang "$PLUGIN" \
  -Xclang -add-plugin -Xclang librarian-publish \
  -Xclang -plugin-arg-librarian-publish -Xclang "root=$LIBUV" \
  -Xclang -plugin-arg-librarian-publish -Xclang "out=$OUT/dpl2" \
  -fsyntax-only "$LIBUV/src/fs-poll.c" >/dev/null 2>&1
if grep -qP "^PUB\t\Q$miss\E\t" "$OUT/dpl2"; then
  echo "  the plugin DOES publish it -> not a naming defect"
else
  echo "  the plugin publishes no row named $miss in fs-poll.c"
  echo "  -> either a naming defect, or it is correctly absent and 026 is"
  echo "     over-citing. Grep the header to see which:"
  grep -rn "\b$miss\b" "$LIBUV/include" 2>/dev/null | head -3 | sed 's/^/     /'
fi
