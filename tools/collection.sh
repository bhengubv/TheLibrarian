#!/usr/bin/env bash
# THE FROZEN COLLECTION, EVERY FILE, THROUGH THE PRODUCT.
#
# The Collection is the one range in this project where a refusal can only be
# ours. Every file in it was put there to be describable - ten languages, 100
# files - so "keyed 97 of 100" is never the input's fault and never a
# judgement call. It is the cheapest question the project can be asked, it
# takes under a second, and nothing ran it before a commit.
#
# WHAT IT ASSERTS, AND WHY EACH ONE.
#
#   refused 0     a file the scanner would not describe at all.
#   unresolved 0  a file it described while failing to find something the file
#                 itself imports. 047 is why that is a failure and not a
#                 detail: an import that is not followed is a dependency that
#                 is not in the key, and a dependency that is not in the key
#                 is a stale artifact waiting to be served.
#   keyed = files every file in the range answered.
#
# And `asked` is the number of files the scanner found in the range, not the
# number it managed to key. A range that silently narrows - a language
# dropped from the extension table, a directory the walk stops entering -
# would otherwise show as a clean 100%: the files it no longer looks at are
# not failures, they are absences. src/harnesses.rs declares what that number
# must be, and tools/all.sh compares the two.
#
# No toolchain: the scanner reads source text.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN"; exit 1; }
COLL=$SRC/collection
[ -d "$COLL" ] || { echo "no Collection at $COLL"; exit 1; }
WORK=${WORK:-$SRC/tools/collection-work}

mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

OUT=$WORK/scan.txt
if ! "$BIN" scan "$COLL" > "$OUT" 2>&1; then
  echo "the scan itself failed; see $OUT"
  tail -5 "$OUT"
  printf 'tally %s asked=%d failed=%d\n' collection 0 1
  exit 1
fi

# The per-language table ends in a `total` row: files keyed refused
# unresolved published folded.
read -r files keyed refused unresolved <<EOF
$(awk '$1 == "total" { print $2, $3, $4, $5 }' "$OUT")
EOF

if [ -z "${files:-}" ]; then
  echo "the scan printed no total row; see $OUT"
  printf 'tally %s asked=%d failed=%d\n' collection 0 1
  exit 1
fi

fail=$(( refused + unresolved + (files - keyed) ))

printf '\n%-12s %s\n' "collection" "$COLL"
printf '%-12s %s files in the range\n' "asked" "$files"
printf '%-12s %s\n' "keyed" "$keyed"
printf '%-12s %s %s\n' "refused" "$refused" "a file the scanner would not describe"
printf '%-12s %s %s\n' "unresolved" "$unresolved" "an import of its own it could not find"

if [ "$fail" -gt 0 ]; then
  echo
  echo "the rows that did not answer:"
  awk 'NF == 7 && $1 != "language" && $1 != "total" && ($4 != 0 || $5 != 0) {
         printf "  %-10s refused %s, unresolved %s\n", $1, $4, $5 }' "$OUT"
  echo
  echo "the whole scan: $OUT"
fi

echo
printf 'tally %s asked=%d failed=%d\n' collection "$files" "$fail"
[ "$fail" -eq 0 ]
