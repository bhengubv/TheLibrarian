#!/usr/bin/env bash
# THE SCANNER ROUTE, TEN LANGUAGES, SEVEN CHANGE PATTERNS EACH.
#
# Closes the gap that four of the ten - Go, Kotlin, Python and Rust - had no
# change patterns at all, so the only questions anybody could ask them were
# "the same bytes twice" and "a comment". Those four are also the four whose
# replays scored lowest (Rust 0%, Kotlin 2%, Go 14.9%), and until now nothing
# separated "the route is coarse" from "we never asked it the interesting
# question".
#
# The patterns and the reason each one expects what it expects are in
# tools/patterns.sh. In short: a comment, whitespace and a private body must
# NOT move the surface; a new public declaration, a changed signature and a
# changed public constant MUST; a public body is reported rather than gated,
# because it is interface in some of these languages and not in others.
#
# This needs no toolchain: the scanner reads source text. The DECLARED routes,
# which ask the language's own compiler, are tools/declared.sh.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
. "$HERE/patterns.sh"
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN"; exit 1; }
COLL=$SRC/collection
WORK=${WORK:-$SRC/tools/scanner-work}
ONLY=${ONLY:-}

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

published_rows() {
  "$BIN" surface "$1" 2>/dev/null | awk '
    /^published / { inside = 1; next }
    /^keyable/    { inside = 0 }
    inside && $1 == "yes" { n++ }
    END { print n + 0 }'
}

pass=0; fail=0; unasked=0
FAILED=""; UNASKED=""

printf '\n%-8s %-11s %-9s %-7s %s\n' LANGUAGE PATTERN EXPECTED GOT ''
printf '%-8s %-11s %-9s %-7s %s\n' -------- ----------- --------- ------- ''

for lang in $(pattern_languages); do
  [ -z "$ONLY" ] || [ "$ONLY" = "$lang" ] || continue
  rel=$(pattern_path "$lang")
  src=$COLL/$rel
  base=$(basename "$rel")
  d=$WORK/$(echo "$lang" | tr -d '+#')
  rm -rf "$d"; mkdir -p "$d" || exit 1

  if [ ! -f "$src" ]; then
    printf '%-8s %s\n' "$lang" "NO FIXTURE at collection/$rel"
    unasked=$((unasked + 1)); UNASKED="$UNASKED  $lang: collection/$rel is not there"$'\n'
    continue
  fi

  cp "$(dirname "$src")"/* "$d/" 2>/dev/null || exit 1
  baseline=$(surface_of "$d/$base")
  rows=$(published_rows "$d/$base")
  if [ -z "$baseline" ] || [ "$rows" -eq 0 ]; then
    printf '%-8s %s\n' "$lang" "PUBLISHES NOTHING - collection/$rel cannot answer"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: collection/$rel declares nothing a dependent can see"$'\n'
    continue
  fi

  # The same bytes twice, before anything is changed. A surface that is not a
  # function of the bytes is not a surface and every row below would be noise.
  again=$(surface_of "$d/$base")
  if [ "$again" = "$baseline" ]; then
    pass=$((pass + 1))
    printf '%-8s %-11s %-9s %-7s %s\n' "$lang" "same-bytes" hold held "$rows published"
  else
    fail=$((fail + 1))
    FAILED="$FAILED  $lang same-bytes: the same bytes gave two surfaces"$'\n'
    printf '%-8s %-11s %-9s %-7s\n' "$lang" "same-bytes" hold MOVED
  fi

  while IFS='|' read -r l pattern expect before after; do
    [ -n "${pattern:-}" ] || continue
    v=$d/$pattern
    mkdir -p "$v" || exit 1
    # The whole fixture DIRECTORY, because a language whose unit is a
    # package needs its module file beside the source. Go without a
    # go.mod is `go: cannot find main module`, which reads as a path
    # problem and is a fixture one.
    cp "$(dirname "$src")"/* "$v/" 2>/dev/null || exit 1
    if ! pattern_apply "$v/$base" "$before" "$after" 2>"$v/err"; then
      printf '%-8s %-11s %-9s %-7s %s\n' "$lang" "$pattern" "$expect" UNASKED \
        "$(tr -d '\n' < "$v/err")"
      unasked=$((unasked + 1))
      UNASKED="$UNASKED  $lang $pattern: $(tr -d '\n' < "$v/err")"$'\n'
      continue
    fi
    after_id=$(surface_of "$v/$base")
    if [ -z "$after_id" ]; then
      printf '%-8s %-11s %-9s %-7s\n' "$lang" "$pattern" "$expect" NOSURFACE
      unasked=$((unasked + 1))
      UNASKED="$UNASKED  $lang $pattern: the scanner said nothing about the variant"$'\n'
      continue
    fi
    if [ "$after_id" = "$baseline" ]; then got=held; else got=moved; fi

    case $expect in
      record)
        printf '%-8s %-11s %-9s %-7s %s\n' "$lang" "$pattern" "$expect" "$got" \
          "reported, not gated"
        ;;
      hold)
        if [ "$got" = held ]; then pass=$((pass + 1)); else
          fail=$((fail + 1))
          FAILED="$FAILED  $lang $pattern: the surface moved on a change no dependent can see"$'\n'
        fi
        printf '%-8s %-11s %-9s %-7s\n' "$lang" "$pattern" "$expect" "$got"
        ;;
      move)
        if [ "$got" = moved ]; then pass=$((pass + 1)); else
          fail=$((fail + 1))
          FAILED="$FAILED  $lang $pattern: A REAL CHANGE DID NOT MOVE THE SURFACE"$'\n'
        fi
        printf '%-8s %-11s %-9s %-7s\n' "$lang" "$pattern" "$expect" "$got"
        ;;
    esac
  done <<< "$(pattern_rows_for "$lang")"
done

echo
if [ -n "$UNASKED" ]; then
  echo "unasked - a pattern that could not be applied is not a pass:"
  printf '%s' "$UNASKED"
fi
if [ -n "$FAILED" ]; then
  echo "failed:"
  printf '%s' "$FAILED"
fi
printf '%d pass, %d fail, %d unasked\n' "$pass" "$fail" "$unasked"

# The one line tools/all.sh reads. `asked` leaves out what could not be
# asked: a pattern that would not apply is not a pass, and src/harnesses.rs
# declares the number so that losing one shows up as a shortfall.
printf 'tally %s asked=%d failed=%d\n' scanner "$((pass + fail))" "$fail"
[ "$fail" -eq 0 ] && [ "$unasked" -eq 0 ]
