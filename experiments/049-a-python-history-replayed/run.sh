#!/usr/bin/env bash
# The replay, per UNIT rather than per commit.
#
# [047](../047-a-swift-module-replayed/RESULT.md) and
# [048](../048-the-replay-generalised/RESULT.md) replay ONE unit over a
# history, which is the right shape for a language whose unit is a module or a
# crate and the wrong shape for one whose unit is a file or a directory. 048's
# own reading of its three near-zeros was that the denominator was too small to
# say anything: 3 commits, 36, 49.
#
# So this counts **unit-modification events** - every (unit, commit) pair where
# that unit's bytes changed - which is the same question libuv's replay asked
# of 37 translation units, and the only shape under which a file-unit or
# package-unit language can produce a figure worth printing.
#
#   LANG_=python   [049](RESULT.md). The unit is the FILE. `librarian
#                  interface --language python`, driven by Python's own `ast`
#                  through tools/py-surface.py. It PARSES rather than compiles,
#                  so no commit needs a dependency fetched and nothing is ever
#                  checked out: each version is read straight out of the object
#                  store. 1685 commits in 31 minutes.
#   LANG_=go       The unit is the DIRECTORY, through Go's own export data -
#                  `go list -export -trimpath` and `go tool pack x`, which
#                  [052](../052-go-export-data/RESULT.md) made Go's route.
#                  It COMPILES the package, so unlike Python's arm it needs
#                  the whole module present and its dependencies resolvable,
#                  which is why this arm checks out each commit and Python's
#                  arm does not.
#
#                  Its figure is
#                  [055](../055-a-go-history-replayed/RESULT.md): 283 of
#                  1904 events avoided over 2253 commits of pocketbase,
#                  14.9%, in 3h30. The control had given 50% of 14 events on
#                  tools/cron through `go doc -all`, which 051 then measured
#                  MISSING A CHANGE - a reminder that a control proves the
#                  procedure and not the answer.
#
# Three rules, two carried over from 047 and one that the Python arm adds:
#
#   * the ORIGINAL is never checked out. 002's rule.
#   * the unit's sources are discovered per commit, never assumed.
#   * where the route allows it, NOTHING is checked out at all. 048 measured
#     `git checkout` dominating its own clock, and a checkout of yt-dlp moves
#     24,000 files to look at the three that changed.
#
# Only units whose bytes CHANGED are re-surfaced. That is not the identity rule
# being assumed - a surface is a function of the bytes, so a unit whose bytes
# held cannot have moved, and recomputing it would prove nothing. The
# three-way comparison is untouched.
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
    PATTERN=${PATTERN:-'[.]py$'}
    REJECT=${REJECT:-}
    UNIT=file
    CHECKOUT=no
    ;;
  go)
    FIXTURE=${FIXTURE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/pocketbase"}
    SCOPE=${SCOPE:-.}
    # Nothing is excluded by path. A Go tree's additive bulk is not in one
    # directory the way yt-dlp's extractors are.
    EXCLUDE=${EXCLUDE:-:!**/testdata/**}
    PATTERN=${PATTERN:-'[.]go$'}
    # A _test.go file is compiled into the test binary and not into the
    # package, so it is not part of what dependents can see.
    REJECT=${REJECT:-'_test[.]go$'}
    UNIT=dir
    CHECKOUT=yes
    GO=${GO:-go}
    command -v "$GO" >/dev/null || { echo "go is not on PATH"; exit 1; }
    ;;
  *) echo "LANG_ must be python or go"; exit 2 ;;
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

if [ "$CHECKOUT" = yes ]; then
  git clone --quiet --no-hardlinks "$FIXTURE" "$CLONE" 2>/dev/null \
    || { echo "could not clone $FIXTURE"; exit 1; }
else
  git clone --quiet --no-hardlinks --no-checkout "$FIXTURE" "$CLONE" 2>/dev/null \
    || { echo "could not clone $FIXTURE"; exit 1; }
fi

# ---------------------------------------------------------- per language ----
# Which unit a changed file belongs to. The address the surface is keyed on.
unit_of() {
  # The newline is load-bearing. Without it the caller's loop concatenates
  # every changed path into one string, `sort -u` sees a single line, and
  # every commit that touched two files produces NO event instead of one or
  # two. It cost 65 of 179 events in the Python control and nothing
  # complained - the run just reported a smaller, plausible number.
  case "$UNIT" in
    file) printf '%s\n' "$1" ;;
    dir)  dirname "$1" ;;
  esac
}

# A name for the unit, for the route's --module-name.
module_of() {
  case "$UNIT" in
    file) basename "$1" | sed 's/[.][^.]*$//' ;;
    dir)  if [ "$1" = "." ]; then echo root; else basename "$1"; fi ;;
  esac
}

# What the unit publishes, through the product. The one thing that varies.
surface_of() {
  local target=$1 module=$2
  case "$LANG_" in
    python)
      "$BIN" interface "$(cygpath -w "$target")" --language python \
          --module-name "$module" --out "$(cygpath -w "$OUT")" \
          --root "$(cygpath -w "$BLOB")" --catalogue "$(cygpath -w "$CAT")" \
          --fresh -- python "$(cygpath -w "$ROOT/tools/py-surface.py")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
    go)
      # `go list` needs a main module, so it runs from the clone's root. The
      # route's source is the package DIRECTORY, which is Go's own unit.
      #
      # TWO tools, after two `--`: `go list -export` names the archive and
      # `go tool pack x` takes the interface out of it. A refiner is a fact
      # in the key like the compiler is, which is why the product makes it be
      # declared rather than inferred.
      ( cd "$CLONE" && "$BIN" interface "$(cygpath -w "$target")" --language go \
          --module-name "$module" --out "$(cygpath -w "$OUT")" \
          --root "$(cygpath -w "$CLONE")" --catalogue "$(cygpath -w "$CAT")" \
          --fresh -- "$GO" -- "$GO" tool pack 2>/dev/null ) \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
  esac
}

echo
echo "The replay per unit, for $LANG_   (unit = $UNIT)"
echo "fixture  $FIXTURE"
echo "scope    $SCOPE, excluding ${EXCLUDE#:!}"
echo

COMMITS=$(git -C "$CLONE" log --first-parent --reverse --format=%H -- "$SCOPE" "$EXCLUDE")
nc=$(echo "$COMMITS" | grep -c .)
echo "$nc commits touch the scope, oldest first"
echo "every (unit, commit) pair where the unit's bytes changed is one event"
echo

declare -A SURF
events=0; moved=0; avoided=0; refused=0; first=0; ci=0
start=$(date +%s)

for sha in $COMMITS; do
  ci=$((ci + 1))
  # --first-parent makes a merge compare against the branch it landed on, so a
  # squashed pull request counts once rather than per upstream commit.
  #
  # `show`, not `log -1`. `git log -1 <sha> -- <pathspec>` WALKS: when the
  # commit's own diff has nothing matching the pathspec and the
  # --diff-filter, log does not print it - it prints the nearest ANCESTOR
  # that does. A commit that only DELETES or only RENAMES has no A/M file at
  # all, so the harness read an older commit's file list, re-surfaced those
  # units at today's bytes, and recorded a hold. Four spurious AVOIDED in
  # 055's Go replay, and four plus a refusal in 049's Python one, every one
  # of them in the flattering direction. `git show` resolves a single object and never
  # walks; checked against `git diff <sha>^ <sha>` on a merge in both
  # fixtures, including the root commit, which still enumerates everything.
  changed=$(git -C "$CLONE" show --first-parent --format='' --name-only \
              --diff-filter=AM "$sha" -- "$SCOPE" "$EXCLUDE" \
            | grep -E "$PATTERN")
  [ -n "$REJECT" ] && changed=$(printf '%s\n' "$changed" | grep -vE "$REJECT")
  [ -z "$changed" ] && continue

  # Several changed files can share one unit - that is the whole point of a
  # directory unit - and the unit is surfaced ONCE per commit.
  units=$(for rel in $changed; do unit_of "$rel"; done | sort -u)

  if [ "$CHECKOUT" = yes ]; then
    git -C "$CLONE" checkout --quiet --force "$sha" 2>/dev/null || continue
  else
    for rel in $changed; do
      mkdir -p "$BLOB/$(dirname "$rel")"
      git -C "$CLONE" show "$sha:$rel" > "$BLOB/$rel" 2>/dev/null || true
    done
  fi

  for u in $units; do
    module=$(module_of "$u")
    if [ "$CHECKOUT" = yes ]; then target="$CLONE/$u"; else target="$BLOB/$u"; fi
    [ -e "$target" ] || continue

    s=$(surface_of "$target" "$module")
    if [ -z "$s" ]; then
      refused=$((refused + 1))
      printf '%s\t%s\t%s\t%s\n' "${sha:0:8}" "$u" "-" "REFUSED" >> "$EVENTS"
      continue
    fi

    prev=${SURF[$u]:-}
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
    SURF[$u]="$s"
    printf '%s\t%s\t%s\t%s\n' "${sha:0:8}" "$u" "$s" "$verdict" >> "$EVENTS"
  done

  if [ $((ci % 100)) -eq 0 ]; then
    printf '  %4d/%d commits   %d events   %d avoided   %d refused   %ds\n' \
      "$ci" "$nc" "$events" "$avoided" "$refused" "$(( $(date +%s) - start ))"
  fi
done

echo
echo "first twenty events"
head -20 "$EVENTS" | awk -F'\t' '{printf "  %-10s %-44s %-14s %s\n", $1, $2, $3, $4}'
echo
echo "what the replay says"
printf '  %-38s %s\n' "commits touching the scope" "$nc"
printf '  %-38s %s\n' "units first seen (added)" "$first"
printf '  %-38s %s\n' "unit-modification events" "$events"
printf '  %-38s %s\n' "refused (no surface at that commit)" "$refused"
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
echo "Not a cost measurement: nothing here derives a DEPENDENT, so what an"
echo "avoided rebuild would have been worth is unmeasured."
