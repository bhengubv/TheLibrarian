#!/usr/bin/env bash
# WHAT THE COMMENT COSTS, UNDER EACH POLICY, N TIMES.
#
# `join.sh` asserts WHICH units are rebuilt. This asks what the two policies
# cost for the same edit, because they answer it by doing different work:
#
#   published  rebuilds the three units that read the header
#   eager      parses all six to ask, and rebuilds none
#
# Our own parse is 93-109% of our own compile (experiment 038), so on a tree
# this small the two are expected to come out close, and which way is a
# question about this corpus rather than about the idea. One run of each said
# 290 against 74 ms and the next said 182 against 179, which is why this is N
# runs with every one printed rather than a number in a sentence.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/../.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
O=${O:-$HERE/work}
PRISTINE=$O/pristine
T=$O/cost-tree
N=${N:-5}
UNITS="a.cpp b.cpp c.cpp d.cpp e.cpp f.cpp"
AS=${AS:-clang}
AS_FLAG=${AS_FLAG:---target=x86_64-unknown-linux-gnu}
RES=$("$AS" -print-resource-dir 2>/dev/null)
[ -d "$PRISTINE" ] || bash "$HERE/tree.sh" "$PRISTINE" > /dev/null

reset_tree() {
  mkdir -p "$T" || exit 1
  rm -rf "$T/obj" || exit 1
  find "$T" -maxdepth 1 -type f -delete || exit 1
  cp "$PRISTINE"/* "$T/" || exit 1
}
build() {
  ( cd "$T" && "$BIN" build-c --root "$T" --catalogue "$CAT" \
      --policy "$1" --derive own-parse --per-unit \
      --key-isystem "$RES/include" \
      --key-assembler "$AS" --key-assembler-flag "$AS_FLAG" \
      $UNITS -- "$AS" "$AS_FLAG" -std=c++17 ) > "$O/cost.txt" 2>&1
}

# ALTERNATING between the policies, so a machine that drifts drifts across
# both rather than down one column.
declare -A seen
for policy in published eager; do seen[$policy]=""; done
for i in $(seq 1 "$N"); do
  for policy in published eager; do
    CAT=$O/cost-cat-$policy
    rm -rf "$CAT"; mkdir -p "$CAT"
    reset_tree
    build "$policy"                       # the baseline: everything on the shelf
    printf '\n// a comment nobody compiles\n' >> "$T/shared.h"
    rm -rf "$T/obj"
    build "$policy"                       # the one that is measured
    ms=$(awk -v p="$policy" '$1==p {print $6}' "$O/cost.txt")
    rebuilt=$(awk -F'\t' '$1=="unit" && $3=="compiled"' "$O/cost.txt" | wc -l)
    seen[$policy]="${seen[$policy]} $ms"
    printf 'run %d  %-10s %8s ms  %d unit(s) rebuilt\n' "$i" "$policy" "$ms" "$rebuilt"
  done
done
echo
for policy in published eager; do
  printf '%-10s%s\n' "$policy" "${seen[$policy]}"
done
