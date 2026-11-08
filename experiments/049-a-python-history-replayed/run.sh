#!/usr/bin/env bash
# Experiment 049 — the replay, per UNIT rather than per commit.
#
# [047](../047-a-swift-module-replayed/RESULT.md) and
# [048](../048-the-replay-generalised/RESULT.md) replay ONE unit over a
# history, which is the right shape for a language whose unit is a module or a
# crate and the wrong shape for one whose unit is a file. 048's own reading of
# its three near-zeros was that the denominator was too small to say anything:
# 3 commits, 36, 49.
#
# Python's unit is the file, so a tree with 72 modules and 1685 commits offers
# **module-modification events** rather than commits — every (module, commit)
# pair where that module's bytes changed. That is the same question libuv's
# replay asked of 37 translation units, and it is the only shape under which a
# file-unit language can produce a figure worth printing.
#
# Two rules carried over from 047, and one added:
#
#   * the ORIGINAL is never checked out. 002's rule.
#   * the unit's sources are discovered per commit, never assumed.
#   * NOTHING is checked out at all. A commit's version of a module is read
#     out of the object store with `git show`, which is what makes 1685
#     commits affordable: a checkout of this tree moves 24,000 files to look
#     at the three that changed.
#
# Only modules whose bytes CHANGED are re-surfaced. That is not the identity
# rule being assumed — a surface is a function of the bytes, so a module whose
# bytes held cannot have moved, and recomputing it would prove nothing. The
# three-way comparison is untouched.
#
#   LANG_=python   `librarian interface --language python`, driven by Python's
#                  own `ast` through tools/py-surface.py. It PARSES rather than
#                  compiles, so no commit needs a dependency fetched, which is
#                  why this is the one replay in the range that costs nothing
#                  but wall time.
#
# Writes only under WORK.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"

LANG_=${LANG_:-${1:-python}}
case "$LANG_" in
  python)
    FIXTURE=${FIXTURE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/yt-dlp"}
    # The scope is yt_dlp/ WITHOUT extractor/. 1043 of this tree's 1124
    # modules are site extractors - one class each, added in bulk, and their
    # history is additive by construction. 048's finding was that an additive
    # history has nothing for identity to avoid, so including them would be
    # choosing the fixture to flatter the answer in the other direction.
    SCOPE=${SCOPE:-yt_dlp}
    EXCLUDE=${EXCLUDE:-:!yt_dlp/extractor}
    PATTERN='[.]py$'
    ;;
  *) echo "LANG_ must be python"; exit 2 ;;
esac

WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-049-$LANG_"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
[ -d "$FIXTURE/.git" ] || { echo "no git history at $FIXTURE"; exit 1; }

mkdir -p "$WORK"
LOCK="$WORK/.lock"
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK. Set WORK to run two at once."
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

CLONE="$WORK/clone"
CAT="$WORK/catalogue"
BLOB="$WORK/blob"
OUT="$WORK/out"
EVENTS="$WORK/events.tsv"
rm -rf "$CLONE" "$CAT" "$BLOB" "$OUT"
mkdir -p "$BLOB" "$OUT"
: > "$EVENTS"

git clone --quiet --no-hardlinks --no-checkout "$FIXTURE" "$CLONE" 2>/dev/null \
  || { echo "could not clone $FIXTURE"; exit 1; }

# ---------------------------------------------------------- per language ----
# What the unit publishes, through the product. The one thing that varies.
surface_of() {
  local file=$1 module=$2
  case "$LANG_" in
    python)
      "$BIN" interface "$(cygpath -w "$file")" --language python \
          --module-name "$module" --out "$(cygpath -w "$OUT")" \
          --root "$(cygpath -w "$BLOB")" --catalogue "$(cygpath -w "$CAT")" \
          --fresh -- python "$(cygpath -w "$ROOT/tools/py-surface.py")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
  esac
}

echo
echo "Experiment 049 — the replay per unit, for $LANG_"
echo "fixture  $FIXTURE"
echo "scope    $SCOPE, excluding ${EXCLUDE#:!}"
echo

COMMITS=$(git -C "$CLONE" log --first-parent --reverse --format=%H -- "$SCOPE" "$EXCLUDE")
nc=$(echo "$COMMITS" | grep -c .)
echo "$nc commits touch the scope, oldest first"
echo "every (module, commit) pair where the module's bytes changed is one event"
echo

declare -A SURF
events=0; moved=0; avoided=0; refused=0; first=0; ci=0
start=$(date +%s)

for sha in $COMMITS; do
  ci=$((ci + 1))
  # --first-parent makes a merge compare against the branch it landed on, so a
  # squashed pull request counts once rather than per upstream commit.
  changed=$(git -C "$CLONE" log -1 --first-parent --format='' --name-only \
              --diff-filter=AM "$sha" -- "$SCOPE" "$EXCLUDE" \
            | grep -E "$PATTERN")
  [ -z "$changed" ] && continue

  for rel in $changed; do
    dst="$BLOB/$rel"
    mkdir -p "$(dirname "$dst")"
    git -C "$CLONE" show "$sha:$rel" > "$dst" 2>/dev/null || continue
    module=$(basename "$rel" .py)

    s=$(surface_of "$dst" "$module")
    if [ -z "$s" ]; then
      refused=$((refused + 1))
      printf '%s\t%s\t%s\t%s\n' "${sha:0:8}" "$rel" "-" "REFUSED" >> "$EVENTS"
      continue
    fi

    prev=${SURF[$rel]:-}
    if [ -z "$prev" ]; then
      first=$((first + 1)); verdict="first"
    else
      events=$((events + 1))
      if [ "$s" = "$prev" ]; then
        avoided=$((avoided + 1)); verdict="AVOIDED"
      else
        moved=$((moved + 1)); verdict="propagates"
      fi
    fi
    SURF[$rel]="$s"
    printf '%s\t%s\t%s\t%s\n' "${sha:0:8}" "$rel" "$s" "$verdict" >> "$EVENTS"
  done

  if [ $((ci % 200)) -eq 0 ]; then
    printf '  %4d/%d commits   %d events   %d avoided   %ds\n' \
      "$ci" "$nc" "$events" "$avoided" "$(( $(date +%s) - start ))"
  fi
done

echo
echo "first twenty events"
head -20 "$EVENTS" | awk -F'\t' '{printf "  %-10s %-44s %-14s %s\n", $1, $2, $3, $4}'
echo
echo "what the replay says"
printf '  %-38s %s\n' "commits touching the scope" "$nc"
printf '  %-38s %s\n' "modules first seen (added)" "$first"
printf '  %-38s %s\n' "module-modification events" "$events"
printf '  %-38s %s\n' "refused (unparsable at that commit)" "$refused"
printf '  %-38s %s\n' "its surface moved - propagates" "$moved"
printf '  %-38s %s\n' "surface held - AVOIDED" "$avoided"
if [ "$events" -gt 0 ]; then
  printf '  %-38s %s%%\n' "of the rebuilds timestamps would do" \
    "$((avoided * 100 / events))"
fi
printf '  %-38s %ds\n' "wall" "$(( $(date +%s) - start ))"
echo
echo "every event is in $EVENTS"
echo
echo "Not a cost measurement: nothing here compiles a DEPENDENT, so what an"
echo "avoided rebuild would have been worth is unmeasured."
