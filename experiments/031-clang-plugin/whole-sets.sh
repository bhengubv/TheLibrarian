#!/usr/bin/env bash
#
# Naming defect, or use-set difference? Compare the WHOLE published sets.
#
# Gate 2 compared cited rows, which conflates two different claims:
#
#   "a header's surface is a property of the header"  -> the whole set
#   "this unit uses these parts of it"                -> the cited subset
#
# Only the first is what three independent renderings are supposed to agree on.
# If the whole sets match and only the cited sets differ, the naming is right
# and the schemes disagree about citation - which still matters, because citing
# FEWER names is the direction that ships a stale object.
set -u

OUT=${OUT:-/tmp/librarian-031}
LIBUV="$OUT/libuv"
AOSP=${AOSP:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
BUILD=${BUILD:-/home/geektrading/llvm/build}
CLANG="$BUILD/bin/clang"
PLUGIN="$OUT/librarian-publish.so"
HERE=$(cd "$(dirname "$0")" && pwd)
SRC=${SRC:-/home/geektrading/llvm/llvm-project}

LIBUV_SRC=${LIBUV_SRC:-/mnt/c/Development/repos/reference/libuv}
E26=${E26:-/mnt/c/Development/repos/TheLibrarian/experiments/026-native-extractor}

die() { echo "ABORTED: $*" >&2; exit 1; }

# Stage from scratch rather than depending on a previous run. WSL restarted
# between runs and cleared /tmp, taking the staged tree and both binaries with
# it - every harness in this repository writes under /tmp, which is fine for
# isolation and means nothing survives a restart.
mkdir -p "$OUT" || die "cannot create $OUT"
if [ ! -d "$LIBUV/src" ]; then
  [ -d "$LIBUV_SRC" ] || die "no libuv at $LIBUV_SRC"
  mkdir -p "$LIBUV"
  cp -r "$LIBUV_SRC/include" "$LIBUV_SRC/src" "$LIBUV/" || die "cannot stage libuv"
fi
if [ ! -x "$OUT/publish26" ]; then
  rm -f "$OUT/publish26"
  gcc -O2 -o "$OUT/publish26" "$E26/publish.c" \
    -I"$AOSP/include" -L"$AOSP/lib" -lclang -Wl,-rpath,"$AOSP/lib" 2>&1 | head -10
  [ -x "$OUT/publish26" ] || die "026's publish.c did not build"
fi

# Rebuild the plugin: whole=1 was just added.
rm -f "$PLUGIN"
g++ -std=c++17 -fno-rtti -fPIC -shared -O2 -o "$PLUGIN" \
    "$HERE/publish-plugin.cpp" \
    -I"$SRC/clang/include" -I"$BUILD/tools/clang/include" \
    -I"$SRC/llvm/include" -I"$BUILD/include" \
    -D_GNU_SOURCE -D__STDC_CONSTANT_MACROS -D__STDC_FORMAT_MACROS \
    -D__STDC_LIMIT_MACROS 2>&1 | head -30
[ -f "$PLUGIN" ] || die "the plugin did not rebuild"

RD=$("$CLANG" -print-resource-dir)
RD26=$("$AOSP/bin/clang" -print-resource-dir)
B=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE -DNDEBUG
   -I"$LIBUV/include" -I"$LIBUV/src")

whole_agree=0; whole_differ=0; cited_agree=0; cited_differ=0
: > "$OUT/w-only26"; : > "$OUT/w-onlypl"
for f in "$LIBUV"/src/*.c "$LIBUV"/src/unix/*.c; do
  [ -f "$f" ] || continue

  # 026, whole and cited
  "$OUT/publish26" --whole "$LIBUV" "$f" "$OUT/w26" "${B[@]}" \
    -resource-dir "$RD26" >/dev/null 2>&1 || continue
  "$OUT/publish26" "$LIBUV" "$f" "$OUT/c26" "${B[@]}" \
    -resource-dir "$RD26" >/dev/null 2>&1 || continue

  # the plugin, whole and cited
  for mode in whole cited; do
    extra=()
    [ "$mode" = whole ] && extra=(-Xclang -plugin-arg-librarian-publish
                                  -Xclang whole=1)
    "$CLANG" "${B[@]}" -resource-dir "$RD" -O2 \
      -Xclang -load -Xclang "$PLUGIN" \
      -Xclang -add-plugin -Xclang librarian-publish \
      -Xclang -plugin-arg-librarian-publish -Xclang "root=$LIBUV" \
      -Xclang -plugin-arg-librarian-publish -Xclang "out=$OUT/$mode-pl" \
      "${extra[@]}" -fsyntax-only "$f" >/dev/null 2>&1 || continue 2
  done

  for p in w26:x1 c26:x2 whole-pl:x3 cited-pl:x4; do
    src=${p%%:*}; dst=${p##*:}
    awk -F'\t' '/^PUB/ { print $2 }' "$OUT/$src" | sort -u > "$OUT/$dst"
  done

  if cmp -s "$OUT/x1" "$OUT/x3"; then whole_agree=$((whole_agree + 1))
  else
    whole_differ=$((whole_differ + 1))
    comm -23 "$OUT/x1" "$OUT/x3" >> "$OUT/w-only26"
    comm -13 "$OUT/x1" "$OUT/x3" >> "$OUT/w-onlypl"
  fi
  if cmp -s "$OUT/x2" "$OUT/x4"; then cited_agree=$((cited_agree + 1))
  else cited_differ=$((cited_differ + 1)); fi
done

echo
echo "########  Whole published sets  vs  cited subsets  ########"
echo
printf '  %-28s %8s %10s\n' '' AGREE DISAGREE
printf '  %-28s %8d %10d\n' 'WHOLE published set' "$whole_agree" "$whole_differ"
printf '  %-28s %8d %10d\n' 'CITED subset (the use-set)' "$cited_agree" "$cited_differ"
echo
if [ "$whole_differ" -eq 0 ]; then
  echo "  The NAMING agrees on every unit. The disagreement is entirely in the"
  echo "  use-set: the two schemes differ about what a unit CITES, not about"
  echo "  what a header publishes. 'A header's surface is a property of the"
  echo "  header' survives a third independent rendering."
else
  echo "  The naming itself differs on $whole_differ unit(s). Distinct names:"
  echo "    only 026:       $(sort -u "$OUT/w-only26" | grep -c . || true)"
  echo "    only the plugin: $(sort -u "$OUT/w-onlypl" | grep -c . || true)"
  echo
  echo "  commonest only in 026:"
  sort "$OUT/w-only26" | uniq -c | sort -rn | head -8 | sed 's/^/      /'
  echo "  commonest only in the plugin:"
  sort "$OUT/w-onlypl" | uniq -c | sort -rn | head -8 | sed 's/^/      /'
fi
echo
echo "Citing FEWER names than a scheme validated against object bytes is the"
echo "direction that ships a stale object, so a difference here is not settled"
echo "by argument - it is settled against object bytes, which is 010's method"
echo "and the only gate this project accepts for a missed change."
