#!/usr/bin/env bash
# A REPLAY, OVER A HISTORY WHOSE ANSWERS ARE KNOWN, IN ALL TEN LANGUAGES.
#
# Closes the gap that no replay ran in any automated suite. Rung 7 is 10 of 10
# and every one of those replays is a hand-run harness over a real tree:
# libuv 73%, jsoup 61% at 3.5 hours on eight cores, yt-dlp 85%, Kotlin at 104
# minutes. Nothing anybody runs before a commit replays anything at all, so
# the machinery that walks a history, computes a surface per commit and
# decides AVOIDED or PROPAGATES had no fast gate over it.
#
# WHAT THIS IS, PRECISELY. A git repository is built per language from the
# frozen pattern fixture, one commit per change pattern, alternating with the
# baseline so that every transition is exactly ONE pattern applied or
# reverted. Then it is replayed commit by commit - checkout, compute the
# surface, compare with the previous commit - and both the per-transition
# verdict and the totals are asserted against what patterns.sh says each
# pattern must do.
#
# WHAT IT IS NOT. It is not a measurement of what identity saves. The history
# is constructed, so the percentage it produces is a property of the table
# above it and means nothing about real code; 048 is the experiment that
# established that "what does identity avoid" has no answer independent of
# what the commits do, and a synthetic history is the clearest case of that.
# What this gate asserts is that the replay machinery gets the KNOWN answers
# right, which is the part a real replay cannot check because it has no
# ground truth to check against.
#
# No toolchain: the scanner route reads source text.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
. "$HERE/patterns.sh"
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN"; exit 1; }
COLL=$SRC/collection
WORK=${WORK:-$SRC/tools/replay-work}
ONLY=${ONLY:-}

command -v git >/dev/null 2>&1 || { echo "no git on PATH"; exit 1; }

mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

surface_of() {
  "$BIN" surface "$1" 2>/dev/null | awk '$1 == "surface" { print $2 }'
}

pass=0; fail=0; unasked=0
FAILED=""; UNASKED=""

printf '\n%-8s %-7s %-11s %-9s %-7s %s\n' LANGUAGE COMMITS TRANSITION EXPECTED GOT ''
printf '%-8s %-7s %-11s %-9s %-7s %s\n' -------- ------- ----------- --------- ------- ''

for lang in $(pattern_languages); do
  [ -z "$ONLY" ] || [ "$ONLY" = "$lang" ] || continue
  rel=$(pattern_path "$lang")
  src=$COLL/$rel
  base=$(basename "$rel")
  tag=$(echo "$lang" | tr -d '+#')
  repo=$WORK/$tag
  rm -rf "$repo"; mkdir -p "$repo" || exit 1

  if [ ! -f "$src" ]; then
    printf '%-8s %s\n' "$lang" "NO FIXTURE at collection/$rel"
    unasked=$((unasked + 1)); UNASKED="$UNASKED  $lang: collection/$rel is not there"$'\n'
    continue
  fi

  # ---- the history -------------------------------------------------------
  #
  # Baseline, pattern, baseline, pattern, ... so that each step is one
  # pattern's change in one direction or the other. A cumulative history
  # would make every step two changes - the previous pattern reverted and
  # the next applied - and then a verdict could not be attributed.
  # core.autocrlf off, because this machine's git rewrites LF to CRLF on
  # checkout and the surface is a function of the bytes. A fixture that comes
  # back from a commit with different line endings than it went in with is a
  # change the harness made, not one the history has.
  ( cd "$repo" && git init -q && git config user.email t@example.com &&
    git config user.name t && git config commit.gpgsign false &&
    git config core.autocrlf false && git config core.eol lf ) || exit 1

  # `expected` collects one line per transition: pattern|expectation
  # OUTSIDE the repository. Written inside it, it became a tracked file and
  # every commit carried the harness's own bookkeeping.
  expected=$WORK/$tag.expected
  : > "$expected"

  cp "$(dirname "$src")"/* "$repo/" 2>/dev/null || exit 1
  ( cd "$repo" && git add -A && git commit -q -m "baseline" ) || exit 1
  commits=1
  broken=""

  while IFS='|' read -r l pattern expect before after; do
    [ -n "${pattern:-}" ] || continue
    cp "$src" "$repo/$base" || exit 1
    if ! pattern_apply "$repo/$base" "$before" "$after" 2>"$repo/.err"; then
      broken="$broken $pattern"
      cp "$src" "$repo/$base"
      continue
    fi
    ( cd "$repo" && git add -A && git commit -q -m "$pattern" ) || exit 1
    commits=$((commits + 1))
    printf '%s|%s\n' "$pattern" "$expect" >> "$expected"
    # Back to the baseline, which is the same pattern in reverse.
    cp "$(dirname "$src")"/* "$repo/" 2>/dev/null || exit 1
    ( cd "$repo" && git add -A && git commit -q -m "revert-$pattern" ) || exit 1
    commits=$((commits + 1))
    printf '%s|%s\n' "revert-$pattern" "$expect" >> "$expected"
  done <<< "$(pattern_rows_for "$lang")"

  if [ -n "$broken" ]; then
    printf '%-8s %s\n' "$lang" "PATTERNS WOULD NOT APPLY:$broken"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: could not build a commit for:$broken"$'\n'
    continue
  fi

  # ---- the replay --------------------------------------------------------
  #
  # Oldest first, one checkout per commit, the surface computed from the
  # working tree as it stands at that commit. The original is never checked
  # out: this IS the clone, built here.
  mapfile -t revs < <(cd "$repo" && git rev-list --reverse HEAD)
  if [ "${#revs[@]}" -ne "$commits" ]; then
    printf '%-8s %s\n' "$lang" "HISTORY IS NOT WHAT WAS BUILT: ${#revs[@]} of $commits"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: ${#revs[@]} commits in the repository, $commits were made"$'\n'
    continue
  fi

  prev=""
  i=0
  avoided=0; propagated=0; recorded=0
  while [ "$i" -lt "${#revs[@]}" ]; do
    ( cd "$repo" && git checkout -q "${revs[$i]}" -- . ) || exit 1
    now=$(surface_of "$repo/$base")
    if [ -z "$now" ]; then
      printf '%-8s %s\n' "$lang" "NO SURFACE at commit $i"
      unasked=$((unasked + 1))
      UNASKED="$UNASKED  $lang: the scanner said nothing at commit $i"$'\n'
      prev=""
      break
    fi
    if [ "$i" -gt 0 ]; then
      row=$(sed -n "${i}p" "$expected" | tr -d '')
      pattern=${row%%|*}
      expect=${row##*|}
      if [ "$now" = "$prev" ]; then got=avoided; else got=propagates; fi
      case $expect in
        record) recorded=$((recorded + 1)) ;;
        hold)
          if [ "$got" = avoided ]; then
            pass=$((pass + 1)); avoided=$((avoided + 1))
          else
            fail=$((fail + 1)); propagated=$((propagated + 1))
            FAILED="$FAILED  $lang $pattern: the replay rebuilt a commit that changed nothing a dependent sees"$'\n'
            printf '%-8s %-7s %-11s %-9s %-7s\n' "$lang" "$i" "$pattern" "$expect" "$got"
          fi
          ;;
        move)
          if [ "$got" = propagates ]; then
            pass=$((pass + 1)); propagated=$((propagated + 1))
          else
            fail=$((fail + 1)); avoided=$((avoided + 1))
            FAILED="$FAILED  $lang $pattern: THE REPLAY SERVED A COMMIT THAT REALLY CHANGED"$'\n'
            printf '%-8s %-7s %-11s %-9s %-7s\n' "$lang" "$i" "$pattern" "$expect" "$got"
          fi
          ;;
      esac
    fi
    prev=$now
    i=$((i + 1))
  done
  [ -n "$prev" ] || continue

  # ---- the totals, which are the point of a replay ----------------------
  want_avoided=$(awk -F'|' '$2 == "hold" { n++ } END { print n + 0 }' "$expected")
  want_prop=$(awk -F'|' '$2 == "move" { n++ } END { print n + 0 }' "$expected")
  if [ "$avoided" -eq "$want_avoided" ] && [ "$propagated" -eq "$want_prop" ]; then
    pass=$((pass + 1))
    printf '%-8s %-7s %-11s %-9s %-7s %s\n' "$lang" "$commits" "TOTALS" \
      "$want_avoided/$want_prop" "ok" \
      "$avoided avoided, $propagated propagated, $recorded recorded"
  else
    fail=$((fail + 1))
    FAILED="$FAILED  $lang totals: wanted $want_avoided avoided and $want_prop propagated, got $avoided and $propagated"$'\n'
    printf '%-8s %-7s %-11s %-9s %-7s\n' "$lang" "$commits" "TOTALS" \
      "$want_avoided/$want_prop" "WRONG"
  fi
done

echo
if [ -n "$UNASKED" ]; then
  echo "unasked - a history that could not be built or walked is not a pass:"
  printf '%s' "$UNASKED"
fi
if [ -n "$FAILED" ]; then
  echo "failed:"
  printf '%s' "$FAILED"
fi
printf '%d pass, %d fail, %d unasked\n' "$pass" "$fail" "$unasked"

# The one line tools/all.sh reads. `asked` counts the transitions actually
# walked plus the ten totals, so a history that could not be built is a
# shortfall against src/harnesses.rs rather than a smaller green run.
printf 'tally %s asked=%d failed=%d\n' replay "$((pass + fail))" "$fail"
[ "$fail" -eq 0 ] && [ "$unasked" -eq 0 ]
