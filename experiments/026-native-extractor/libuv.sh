#!/usr/bin/env bash
#
# Experiment 026c - the libclang scheme on a real tree.
#
# `patterns.sh` validated it on the medium Collection: 8 of 9 patterns exact, 0
# missed changes. That is not enough, and this project knows exactly why.
#
# 010 concluded "interface extraction works for C" with 2 wasted rebuilds of 290
# and ZERO missed changes. Pointed at libuv it hit **four defects, two of them
# silent wrong answers**: an enum published under a tag no unit writes, a
# typedef'd anonymous tag the walk refused outright, an anonymous member spelled
# with its own source position, and a macro hiding which file a declaration came
# from. The Collection has none of those constructions - it has **0 anonymous
# declarations** - so nothing in it could have caught them.
#
# A second scheme validated only on the Collection has the first one's blind
# spot. So this points it at libuv and asks the three questions a real tree can
# answer:
#
#   1. DOES IT KEY THEM AT ALL? The JSON walk refused the whole library over the
#      first `typedef union { ... } uv_cond_t;`. A refusal is a result.
#
#   2. HOW MANY DECLARATIONS HAVE NO CITABLE NAME? Every one is a declaration
#      nobody can cite and therefore nobody can be excluded from - the hole the
#      four defects lived in. libuv had 26 of that shape.
#
#   3. IS A HEADER'S SURFACE THE SAME FROM EVERY UNIT? This is
#      `published_consistently`, the gate that caught two of the four, and the
#      one the whole mechanism rests on: if a declaration renders differently
#      depending on which .c file was compiled, then "what this header
#      publishes" is not a thing and nothing above it means anything.
#
# It installs nothing and writes only under $OUT.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
OUT=${OUT:-/tmp/librarian-026c}
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LIBUV="$OUT/libuv"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
command -v gcc >/dev/null 2>&1 || die "no gcc"

LOCK="$OUT/run.lock"
if [ -e "$LOCK" ]; then
  die "$LOCK exists: another run is using $OUT, or one was killed."
fi
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

if [ ! -d "$LIBUV/src" ]; then
  [ -d "$SRC" ] || die "no libuv at $SRC; set SRC"
  mkdir -p "$LIBUV"
  cp -r "$SRC/include" "$SRC/src" "$LIBUV/" || die "cannot stage libuv"
fi

# The stale binary goes first and gcc's status is checked, not the presence of
# a file. A failed build left a previous binary in place once already and the
# run carried on against it - 003's defect, and the fourth recurrence in a day.
rm -f "$OUT/publish"
RD=$("$P/bin/clang" -print-resource-dir)
gcc -O2 -o "$OUT/publish" "$HERE/publish.c" \
  -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -20 || true
[ -x "$OUT/publish" ] || die "publish.c did not build; see the errors above"

FLAGS=(-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
       -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src" -resource-dir "$RD")

echo "######## 026c: the libclang scheme on libuv ########"
echo "clang: $("$P/bin/clang" --version 2>&1 | head -1)"
echo

# libuv's unix units. Globbed and then each one tried, because the Windows
# build's 37 are a different list and a glob of src/ gives units no build
# compiles - 016 measured that a glob gives 87 where a Windows build compiles
# 37. Every unit that does not parse is counted rather than quietly dropped.
UNITS=()
for f in "$LIBUV"/src/*.c "$LIBUV"/src/unix/*.c; do
  [ -f "$f" ] && UNITS+=("$f")
done
echo "  ${#UNITS[@]} candidate units from src/ and src/unix/"
echo

keyed=0; refused=0; failed=0
: > "$OUT/all.txt"
: > "$OUT/refusals.txt"
for u in "${UNITS[@]}"; do
  rel="${u#$LIBUV/}"
  if "$OUT/publish" --whole "$LIBUV" "$u" "$OUT/one.txt" "${FLAGS[@]}" \
       2>"$OUT/one.err"; then
    keyed=$((keyed + 1))
    # Tag each row with its unit so the consistency gate can name who disagreed.
    sed "s|^|$rel\t|" "$OUT/one.txt" >> "$OUT/all.txt"
  else
    if grep -q "publishes no name\|cannot be keyed" "$OUT/one.err" 2>/dev/null; then
      refused=$((refused + 1))
      echo "$rel: $(head -1 "$OUT/one.err")" >> "$OUT/refusals.txt"
    else
      failed=$((failed + 1))
      echo "$rel: $(head -1 "$OUT/one.err")" >> "$OUT/refusals.txt"
    fi
  fi
done

echo "=== 1. does it key them? ==="
echo "  keyed            $keyed of ${#UNITS[@]}"
echo "  refused          $refused   (a declaration with no citable name)"
echo "  would not parse  $failed   (not a scheme result: these need the"
echo "                             project's own flags per unit, which only"
echo "                             its build system has)"
if [ "$failed" -gt 0 ]; then
  echo "  first few:"
  head -3 "$OUT/refusals.txt" | sed 's/^/    /'
fi
echo

echo "=== 2. declarations with no citable name ==="
anon=$(awk -F'\t' '$2=="ANON" {s+=$3} END {print s+0}' "$OUT/all.txt")
echo "  $anon  across the units that keyed"
echo "  The JSON walk refused libuv over the first of these. 26 of libuv's"
echo "  published declarations are the typedef'd-anonymous-tag shape, and the"
echo "  medium Collection has none at all."
echo

echo "=== 3. the consistency gate: is a header's surface unit-independent? ==="
echo "  For every published name, the rendering from every unit that sees it."
echo "  More than one distinct rendering means the surface depends on who read"
echo "  it, and then there is no such thing as what a header publishes."
awk -F'\t' '$2=="PUB" { key=$3; print key "\t" $4 }' "$OUT/all.txt" \
  | sort -u > "$OUT/distinct.txt"
total=$(cut -f1 "$OUT/distinct.txt" | sort -u | wc -l)
bad=$(cut -f1 "$OUT/distinct.txt" | sort | uniq -d | wc -l)
echo "  distinct published names        $total"
echo "  names with >1 rendering         $bad"
if [ "$bad" -gt 0 ]; then
  echo "  the first few, with how many renderings each:"
  cut -f1 "$OUT/distinct.txt" | sort | uniq -c | awk '$1>1' | sort -rn \
    | head -8 | sed 's/^/    /'
fi
echo

echo "######## Result ########"
if [ "$keyed" -eq 0 ]; then
  echo "  FAIL: nothing keyed. The scheme does not survive a real tree."
  exit 1
fi
if [ "$bad" -gt 0 ]; then
  echo "  FAIL: $bad published name(s) render differently depending on which"
  echo "  unit was compiled. That is the gate the whole mechanism rests on, and"
  echo "  it is the defect class that cost 010 two silent wrong answers. The"
  echo "  scheme is not usable until this is zero."
  exit 1
fi
echo "  PASS: $total published names, each rendering identically from every one"
echo "  of the $keyed units that keyed, and $anon declarations with no citable"
echo "  name - which this scheme counts where the JSON walk refuses."
echo
echo "What is NOT shown: a key (nothing is hashed), any cost figure, precision"
echo "against object bytes on this tree, and the Windows unit list - these are"
echo "libuv's unix units, not the 37 a Windows build compiles."
