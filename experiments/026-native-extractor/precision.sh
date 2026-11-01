#!/usr/bin/env bash
#
# Experiment 026d - the libclang scheme's precision, in 010's own units.
#
# Everything so far compared this scheme against 010's PUBLISHED table. That is
# a comparison with a conclusion, not with the ground truth underneath it. 010's
# figure - 2 wasted rebuilds across 290 decisions - is measured by compiling
# every unit and comparing OBJECT BYTES, because a rebuild is needed exactly
# when the object would come out different, and that is a fact about the
# compiler rather than about anybody's reasoning.
#
# So this measures the same way, over the same two fixtures and the same change
# patterns, and reports in the same three columns:
#
#   MOVED    the key moved
#   WASTED   the key moved and the object did not - costs a rebuild
#   WRONG    the object moved and the key did NOT - A MISSED CHANGE
#
# The asymmetry is the whole point. WASTED costs time; WRONG ships a stale
# artifact, and it is the only one that makes a scheme unusable.
#
# 9 patterns x 5 units + 5 patterns x 49 units = 290 decisions, which is 010's
# 290 exactly, so the figures are directly comparable.
#
# WHAT THIS DOES NOT DO: touch src/. The key is computed here, by hashing the
# rendering `publish.c` emits, so the number can exist without deciding whether
# this scheme ships beside the JSON one or replaces it - which is an
# architecture decision with a catalogue-invalidation cost attached.
#
# It relies on 023: object bytes are only ground truth if the same input gives
# the same object, and 023 measured that on this platform, with no flag.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
OUT=${OUT:-/tmp/librarian-026d}
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
command -v gcc >/dev/null 2>&1 || die "no gcc"
command -v python3 >/dev/null 2>&1 || die "no python3 for the large generator"
command -v sha256sum >/dev/null 2>&1 || die "no sha256sum"

LOCK="$OUT/run.lock"
[ -e "$LOCK" ] && die "$LOCK exists: another run is using $OUT, or one was killed."
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

rm -f "$OUT/publish"
RD=$("$P/bin/clang" -print-resource-dir)
gcc -O2 -o "$OUT/publish" "$HERE/publish.c" \
  -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -20 || true
[ -x "$OUT/publish" ] || die "publish.c did not build; see the errors above"

CF=(-std=c17 -O2 -resource-dir "$RD")

# The determinism control, before anything is compared. Object bytes are ground
# truth only if the same input gives the same object; 023 measured that on this
# platform and this re-checks it here, because a comparison built on a
# non-reproducible compiler measures the clock.
printf 'int f(void){return 1;}\n' > "$OUT/det.c"
"$P/bin/clang" "${CF[@]}" -c "$OUT/det.c" -o "$OUT/d1.o" || die "control failed"
sleep 1.2
"$P/bin/clang" "${CF[@]}" -c "$OUT/det.c" -o "$OUT/d2.o" || die "control failed"
cmp -s "$OUT/d1.o" "$OUT/d2.o" \
  || die "two compiles a second apart differ: object bytes are not ground truth \
here and nothing below would mean anything"
echo "control: two compiles a second apart are byte-identical"
echo

# key <tree> <unit-relative> -> the unit's key: its own rows plus the published
# rows it cites, hashed. The use-set is publish.c's; this only hashes it.
key() {
  local t="$1" u="$2"
  "$OUT/publish" "$t" "$t/src/$u" - "${CF[@]}" -I"$t/include" 2>/dev/null \
    | sort | sha256sum | cut -c1-16
}

obj() {
  local t="$1" u="$2"
  "$P/bin/clang" "${CF[@]}" -I"$t/include" -c "$t/src/$u" -o "$OUT/o.o" \
    2>/dev/null || return 1
  sha256sum "$OUT/o.o" | cut -c1-16
}

MOVED=0; WASTED=0; WRONG=0; DECISIONS=0

measure() {               # measure <label> <base-tree> <variant-tree> <units...>
  local label="$1" b="$2" v="$3"; shift 3
  local u moved=0 wasted=0 wrong=0 n=0 truth=0
  for u in "$@"; do
    local kb ka ob oa
    kb=$(key "$b" "$u"); ka=$(key "$v" "$u")
    ob=$(obj "$b" "$u") || die "$label: $u will not compile in the base"
    oa=$(obj "$v" "$u") || die "$label: $u will not compile in $label"
    [ -n "$kb" ] && [ -n "$ka" ] || die "$label: no key for $u"
    n=$((n + 1))
    local km=no om=no
    [ "$kb" != "$ka" ] && km=yes
    [ "$ob" != "$oa" ] && om=yes
    [ "$om" = yes ] && truth=$((truth + 1))
    if [ "$km" = yes ]; then
      moved=$((moved + 1))
      [ "$om" = no ] && wasted=$((wasted + 1))
    elif [ "$om" = yes ]; then
      wrong=$((wrong + 1))
      echo "      WRONG: $u object moved, key did not"
    fi
  done
  printf '  %-22s %6s %8s %8s %8s\n' "$label" "$truth of $n" "$moved" "$wasted" "$wrong"
  MOVED=$((MOVED + moved)); WASTED=$((WASTED + wasted))
  WRONG=$((WRONG + wrong)); DECISIONS=$((DECISIONS + n))
}

# ----------------------------------------------------------------- medium
C="$REPO/collection/c/medium"
[ -d "$C/src" ] || die "no medium fixture"
MU=(area.c perim.c scale.c name.c main.c)
stage_m() { rm -rf "$2"; mkdir -p "$2"; cp -r "$C/include" "$C/src" "$2/" || return 1
            [ -n "${3:-}" ] && cp -r "$C/variants/$3/." "$2/"; return 0; }
stage_m x "$OUT/m-base" || die "cannot stage medium"

echo "######## 026d: precision against object bytes, 010's own method ########"
echo
echo "  --- medium, ${#MU[@]} units, 9 patterns ---"
printf '  %-22s %6s %8s %8s %8s\n' PATTERN "TRUTH" "MOVED" "WASTED" "WRONG"
for p in 01-header-comment 02-header-reorder 03-header-new-decl \
         04-inline-same-result 05-inline-new-result 06-decl-changed \
         07-struct-layout 08-macro-value 09-c-body; do
  [ -d "$C/variants/$p" ] || continue
  stage_m x "$OUT/m-$p" "$p" || die "cannot stage $p"
  measure "$p" "$OUT/m-base" "$OUT/m-$p" "${MU[@]}"
done

# ----------------------------------------------------------------- large
L="$REPO/collection/c/large"
if [ -f "$L/generate.py" ]; then
  python3 "$L/generate.py" "$OUT/l-tree" >/dev/null || die "the generator failed"
  ( cd "$OUT/l-tree" && sha256sum -c "$L/MANIFEST.sha256" --quiet ) \
    || die "the generated tree does not match its manifest"
  LU=()
  for f in "$OUT/l-tree"/src/*.c; do LU+=("$(basename "$f")"); done
  stage_l() { rm -rf "$2"; mkdir -p "$2"
              cp -r "$OUT/l-tree/include" "$OUT/l-tree/src" "$2/" || return 1
              [ -n "${3:-}" ] && cp -r "$OUT/l-tree/variants/$3/." "$2/"; return 0; }
  stage_l x "$OUT/l-base" || die "cannot stage large"
  echo
  echo "  --- large, ${#LU[@]} units, 5 patterns ---"
  printf '  %-22s %6s %8s %8s %8s\n' PATTERN "TRUTH" "MOVED" "WASTED" "WRONG"
  for p in c1-comment c2-new-decl c3-struct-layout c4-macro-value c5-inline-body; do
    [ -d "$OUT/l-tree/variants/$p" ] || continue
    stage_l x "$OUT/l-$p" "$p" || die "cannot stage $p"
    measure "$p" "$OUT/l-base" "$OUT/l-$p" "${LU[@]}"
  done
fi

echo
echo "######## Result ########"
printf '  decisions over both sizes   %s\n' "$DECISIONS"
printf '  declarations   moved %-5s wasted %-5s WRONG %s\n' "$MOVED" "$WASTED" "$WRONG"
echo
echo "  010, the JSON scheme, same fixtures and patterns, same method:"
echo "    declarations   moved 30    wasted 2     WRONG 0"
echo
if [ "$WRONG" -gt 0 ]; then
  echo "  FAIL: $WRONG missed change(s). The object bytes moved and the key did"
  echo "  not, which ships a stale artifact. That is the failure this project"
  echo "  exists to avoid and it makes the scheme unusable."
  exit 1
fi
echo "  No missed changes. Imprecision costs rebuilds, not correctness."
echo
echo "What is NOT shown: a fingerprint or a catalogue - the key here is a hash of"
echo "the rendering, computed in this harness, so nothing in src/ is touched and"
echo "no decision is taken about whether this scheme ships beside the JSON one."
