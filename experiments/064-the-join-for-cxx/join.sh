#!/usr/bin/env bash
# THE JOIN, FOR C++: does identity decide, and does our own compiler compile?
#
# Six cases over six units, under BOTH policies, because the two answer
# different questions and reporting one of them as "the" answer would hide the
# trade:
#
#   published  never spends a parse on a question. The cheap fingerprint over
#              a unit's closure recognises, or the unit is compiled and its
#              key falls out of that same compile. A comment in a header
#              therefore costs a rebuild - the fingerprint is over bytes.
#   eager      spends a parse when the fingerprint misses, and asks the key.
#              A comment in a header costs a parse instead of a compile, which
#              is the only way the declaration-level key can be consumed.
#
# The cases, and who reads what:
#
#   shared.h   a b c        maths.h   b d        text.h   e f
#
# WHY NOT TINYXML2. It is two units, and a skip needs more than one unit to be
# visible at all. tinyxml2 is the gate for the compiler being able to read real
# C++, which experiment 061 holds; this is the gate for the build's decisions.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/../.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
O=${O:-$HERE/work}
PRISTINE=$O/pristine
T=$O/tree
UNITS="a.cpp b.cpp c.cpp d.cpp e.cpp f.cpp"
[ -x "$BIN" ] || { echo "NO BINARY at $BIN"; exit 1; }

# The assembler. There is no `as` on this host; clang targeted at Linux
# assembles the System V our compiler emits. Declared on the command line, so
# which one was used is a fact in every key rather than ambient state.
AS=${AS:-clang}
AS_FLAG=${AS_FLAG:---target=x86_64-unknown-linux-gnu}
RES=$("$AS" -print-resource-dir 2>/dev/null)
[ -n "$RES" ] || { echo "no resource dir from $AS"; exit 1; }

rm -rf "$O"; mkdir -p "$O"
bash "$HERE/tree.sh" "$PRISTINE" > /dev/null || exit 1

ALL_COMPILED="a.cpp=compiled b.cpp=compiled c.cpp=compiled d.cpp=compiled e.cpp=compiled f.cpp=compiled"
ALL_RECOGNISED="a.cpp=recognised b.cpp=recognised c.cpp=recognised d.cpp=recognised e.cpp=recognised f.cpp=recognised"
ABC_COMPILED="a.cpp=compiled b.cpp=compiled c.cpp=compiled d.cpp=recognised e.cpp=recognised f.cpp=recognised"
BD_COMPILED="a.cpp=recognised b.cpp=compiled c.cpp=recognised d.cpp=compiled e.cpp=recognised f.cpp=recognised"

# The tree, back to pristine. NOT `rm -rf "$T"` - a shell sitting in that
# directory makes the remove fail on Windows, the copy then lands on top of
# whatever was there, and a case runs against a tree the harness believes it
# reset. It said `Device or resource busy` and carried on, which is the kind of
# quiet that invalidates a result.
reset_tree() {
  mkdir -p "$T" || exit 1
  rm -rf "$T/obj" || exit 1
  find "$T" -maxdepth 1 -type f -delete || exit 1
  cp "$PRISTINE"/* "$T/" || exit 1
  left=$(find "$T" -maxdepth 1 -type f | wc -l)
  [ "$left" = 9 ] || { echo "TREE NOT RESET: $left file(s)"; exit 1; }
}

# One build, under one policy. Leaves its raw output in $O/last.txt.
build() {
  ( cd "$T" && "$BIN" build-c --root "$T" --catalogue "$CAT" \
      --policy "$1" --derive own-parse --per-unit \
      --key-isystem "$RES/include" \
      --key-assembler "$AS" --key-assembler-flag "$AS_FLAG" \
      $UNITS \
      -- "$AS" "$AS_FLAG" -std=c++17 ) > "$O/last.txt" 2>&1
}
verdicts() { awk -F'\t' '$1=="unit" {printf "%s=%s ", $2, $3}' "$O/last.txt" | sed 's/ $//'; }
wall_ms() { awk -v p="$1" '$1==p {print $6}' "$O/last.txt"; }

pass=0; fail=0
gate() { # gate <name> <expected> <got>
  if [ "$2" = "$3" ]; then printf '  PASS  %s\n' "$1"; pass=$((pass+1))
  else printf '  FAIL  %s\n          expected %s\n          got      %s\n' "$1" "$2" "$3"; fail=$((fail+1)); fi
}

# An edit, applied to a tree that a build has just recognised whole, so the
# only thing in the answer is what the edit caused.
from_baseline() { # from_baseline <policy> <edit>
  reset_tree
  build "$1"
  base=$(verdicts)
  [ "$base" = "$ALL_RECOGNISED" ] || echo "          BASELINE NOT CLEAN: $base"
  eval "$2"
  rm -rf "$T/obj"
  build "$1"
}

COMMENT="printf '\n// a comment nobody compiles\n' >> \"\$T/shared.h\""
UNUSED="printf '\nstruct Unused { int x; int y; };\nint never_called(int n);\n' >> \"\$T/shared.h\""
FIELD="sed -i 's/    int height;/    long height;/' \"\$T/shared.h\""
BODY="sed -i 's/return n \* 2;/return n + n;/' \"\$T/maths.h\""

for policy in published eager; do
  CAT=$O/catalogue-$policy
  rm -rf "$CAT"; mkdir -p "$CAT"
  echo "################ --policy $policy ################"

  reset_tree
  build "$policy"
  gate "a cold build compiles all six" "$ALL_COMPILED" "$(verdicts)"
  cold_ms=$(wall_ms "$policy")

  # The objects the cold build produced, for the byte gate.
  rm -rf "$O/fresh-$policy"; mkdir -p "$O/fresh-$policy"; cp "$T/obj"/*.o "$O/fresh-$policy/"
  rm -rf "$T/obj"
  build "$policy"
  gate "an untouched tree compiles nothing" "$ALL_RECOGNISED" "$(verdicts)"
  warm_ms=$(wall_ms "$policy")

  differ=0
  for o in "$O/fresh-$policy"/*.o; do
    n=$(basename "$o")
    cmp -s "$o" "$T/obj/$n" || { echo "          $n DIFFERS"; differ=$((differ+1)); }
  done
  gate "every object off the shelf is byte-identical" "0" "$differ"

  # A comment and an unused declaration are the two cases the two policies
  # answer differently, so each is asserted against what its own policy owes.
  if [ "$policy" = eager ]; then want_comment=$ALL_RECOGNISED; want_unused=$ALL_RECOGNISED
  else want_comment=$ABC_COMPILED; want_unused=$ABC_COMPILED; fi

  from_baseline "$policy" "$COMMENT"
  gate "a comment in a shared header" "$want_comment" "$(verdicts)"
  comment_ms=$(wall_ms "$policy")

  from_baseline "$policy" "$UNUSED"
  gate "a declaration nobody uses" "$want_unused" "$(verdicts)"

  from_baseline "$policy" "$FIELD"
  gate "a used field rebuilds exactly its readers" "$ABC_COMPILED" "$(verdicts)"

  from_baseline "$policy" "$BODY"
  gate "an inline body rebuilds exactly its callers" "$BD_COMPILED" "$(verdicts)"

  printf '  cost  cold %s ms, untouched %s ms, after a comment %s ms\n' \
    "$cold_ms" "$warm_ms" "$comment_ms"
  echo
done

# ------------------------------------------------- the compiler's determinism
#
# Everything above rests on the same source producing the same object. If it
# does not, a shelf is a way of serving one of several possible answers, and
# the byte gate above would have been comparing a restored object against a
# fresh one that happened to match.
echo "################ determinism ################"
CAT=$O/catalogue-det-1
rm -rf "$CAT" "$O/det-1"; mkdir -p "$CAT" "$O/det-1"
reset_tree
build published
cp "$T/obj"/*.o "$O/det-1/"
CAT=$O/catalogue-det-2
rm -rf "$CAT" "$O/det-2"; mkdir -p "$CAT" "$O/det-2"
reset_tree
build published
cp "$T/obj"/*.o "$O/det-2/"
differ=0
for o in "$O/det-1"/*.o; do
  n=$(basename "$o")
  cmp -s "$o" "$O/det-2/$n" || { echo "          $n DIFFERS"; differ=$((differ+1)); }
done
gate "two cold builds produce the same six objects" "0" "$differ"
echo

echo "################ the verdict ################"
printf '%d gate(s) passed, %d failed\n' "$pass" "$fail"
[ "$fail" = 0 ] && echo PASS || echo FAIL
exit "$fail"
