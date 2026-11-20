#!/usr/bin/env bash
# THE TEN LANGUAGES, THROUGH THE PRODUCT, IN SECONDS.
#
# One claim per language, asked three ways:
#
#   the same source again          the surface must NOT move
#   a comment added                the surface must NOT move
#   a signature changed            the surface MUST move
#
# The third is principle 7 and it is the one that must never fail: a surface
# that holds across a signature change is a dependent served a stale artifact,
# which is the single failure this project cannot have. The first two are what
# the project is FOR - if they moved, nothing would ever be recognised and the
# catalogue would grow without paying for itself.
#
# WHAT THIS IS NOT. This drives the text scanner, which is the route that needs
# no toolchain and therefore the only one that can be asked about ten languages
# on one machine in one run. Six of the ten also have a DECLARED route - the
# toolchain's own statement of what a unit publishes - and those are measured
# in their own experiments, named per language at the end of this run and NOT
# exercised here. Nothing below should be read as covering them.
#
# `cargo test` asks these same three questions in process, against fixtures
# written beside the tests. This asks them through the CLI, over the frozen
# Collection, which is the path a person actually uses.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN"; exit 1; }
COLL=$SRC/collection
WORK=${WORK:-$SRC/tools/ten-work}

# A lock, as BENCHMARKING.md requires of any harness that clears a directory
# and then measures inside it. Two runs deleting each other's tree does not
# surface as a collision - it surfaces as empty variables and a plausible
# table.
mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

# language | fixture | line comment | the declaration | what to change it to
#
# The change is a RETURN TYPE or a parameter list wherever the language has
# one, because that is a change no dependent can be indifferent to. The
# comment is the language's OWN line comment: Python's `#` and ArkTS's `//`
# are not interchangeable, which is the kind of detail a table makes visible
# and a loop over one syntax gets silently wrong.
#
# Nothing here writes to the Collection. Each fixture is copied into the work
# directory and the copy is edited, because the Collection is frozen and a
# measurement against a moving input measures nothing.
CASES="
c|c/small/main.c|//|int main(void)|int main(int argc, char **argv)
c++|cpp/small/main.cpp|//|constexpr int grow(int n)|constexpr long grow(int n)
c#|csharp/Library/Api.cs|//|public void Add(string key, string value)|public void Add(string key, long value)
java|java/Lib.java|//|public static int add(int a, int b)|public static long add(int a, int b)
kotlin|kotlin/lib.kt|//|fun add(a: Int, b: Int): Int|fun add(a: Int, b: Int): Long
rust|rust/library.rs|//|pub fn add(a: i32, b: i32) -> i32|pub fn add(a: i32, b: i32) -> i64
swift|swift/v0-baseline.swift|//|public func describe() -> String|public func describe() -> [String]
go|go/lib.go|//|func Add(a, b int) int|func Add(a, b int) int64
python|python/lib.py|#|def add(a, b):|def add(a, b, c):
arkts|arkts/lib.ets|//|export function add(a: number, b: number): number|export function add(a: number, b: number): string
"

# Where each language's DECLARED route is measured, which is not here.
DECLARED="
c|010, 020, 037, 038, 064 - our own compiler's parse, one key per declaration
c++|015, 060, 064 - the same, with four more rules for what a READING unit caused
c#|001, 006, 012 - a reference assembly
java|045, 051, 058 - javac, then javap -package -constants
kotlin|046, 048, 056 - the jvm-abi-gen plugin, which keeps inline bodies
rust|046, 048, 053, 054 - NONE. The toolchain publishes nothing usable: a .rmeta
swift|045, 047 - the toolchain emits a .swiftinterface and we read it
go|052, 055 - export data, __.PKGDEF lifted out of the archive
python|049 - a walk of Python's own ast, printed by tools/py-surface.py
arkts|058 - the patched TypeScript in the SDK's ets-loader, through a tsconfig
"

surface_of() {
  "$BIN" surface "$1" 2>/dev/null | awk '$1 == "surface" { print $2 }'
}

# HOW MANY DECLARATIONS A FIXTURE ACTUALLY PUBLISHES.
#
# A fixture that publishes NOTHING has an empty surface, and an empty surface
# is a constant: the first two questions pass for free and the third cannot
# possibly pass. So this is asked first, and a fixture that cannot answer is
# reported UNASKED rather than as a pass. That is 015's lesson, which cost
# weeks of a determinism gate passing without ever reaching its own case.
published_rows() {
  "$BIN" surface "$1" 2>/dev/null | awk '
    /^published / { inside = 1; next }
    /^keyable/    { inside = 0 }
    inside && $1 == "yes" { n++ }
    END { print n + 0 }'
}

# PYTHON IS SPELLED DIFFERENTLY ON THE TWO HOSTS THIS SUITE RUNS ON.
#
# Windows has `python`, and a `python3` that is a Store alias stub which exits
# without running anything. The distro has `python3` and no `python` at all. So
# `python` first, then `python3`, and never one spelling hardcoded: the first
# run of this suite inside WSL lost 30 of 30 questions to `python: command not
# found`, and a lost question reads as nothing having failed.
PY=${PY:-$(command -v python 2>/dev/null || command -v python3 2>/dev/null)}
[ -n "$PY" ] || { echo "no python on PATH, under either spelling"; exit 1; }

edit_one() {
  "$PY" - "$1" "$2" "$3" <<'PY'
import sys
path, before, after = sys.argv[1], sys.argv[2], sys.argv[3]
text = open(path, 'rb').read().decode('utf-8')
if text.count(before) != 1:
    sys.stderr.write('appears %d times: %s\n' % (text.count(before), before))
    raise SystemExit(1)
open(path, 'wb').write(text.replace(before, after).encode('utf-8'))
PY
}

pass=0
fail=0
unasked=0
FAILED=""
UNASKED=""

printf '\n%-8s %-8s %-8s %-10s %s\n' LANGUAGE AGAIN COMMENT SIGNATURE FIXTURE
printf '%-8s %-8s %-8s %-10s %s\n' -------- -------- -------- ---------- -------

while IFS='|' read -r lang fixture comment from to; do
  [ -n "$lang" ] || continue
  src=$COLL/$fixture
  d=$WORK/$(echo "$lang" | tr -d '+#')
  base=$(basename "$fixture")
  rm -rf "$d"
  mkdir -p "$d" || exit 1

  if [ ! -f "$src" ]; then
    printf '%-8s %s\n' "$lang" "NO FIXTURE at collection/$fixture"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: collection/$fixture is not there"$'\n'
    continue
  fi
  cp "$src" "$d/$base" || exit 1

  first=$(surface_of "$d/$base")
  if [ -z "$first" ]; then
    printf '%-8s %s\n' "$lang" "NO SURFACE for collection/$fixture"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: the scanner said nothing about it"$'\n'
    continue
  fi

  rows=$(published_rows "$d/$base")
  if [ "$rows" -eq 0 ]; then
    printf '%-8s %s\n' "$lang" "PUBLISHES NOTHING - collection/$fixture"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: collection/$fixture declares nothing a dependent can see, so its surface is a constant and no change could move it"$'\n'
    continue
  fi

  # The same bytes again. A surface that is not a function of the bytes is not
  # a surface, and every other row here would be measuring noise.
  again=$(surface_of "$d/$base")

  # A comment. The scanner must not see it.
  printf '%s a comment nobody compiles\n' "$comment" >> "$d/$base"
  commented=$(surface_of "$d/$base")

  # A signature. The scanner MUST see it. The fixture is restored first, so
  # this is the signature change alone and not the comment as well.
  cp "$src" "$d/$base" || exit 1
  if ! edit_one "$d/$base" "$from" "$to" 2>"$d/edit.err"; then
    printf '%-8s %s\n' "$lang" "CANNOT EDIT - $(tr -d '\n' < "$d/edit.err")"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: the fixture no longer declares: $from"$'\n'
    continue
  fi
  changed=$(surface_of "$d/$base")

  a_ok=same;  [ "$again" = "$first" ]     || a_ok=MOVED
  c_ok=same;  [ "$commented" = "$first" ] || c_ok=MOVED
  s_ok=moved; [ "$changed" = "$first" ]   && s_ok=HELD
  printf '%-8s %-8s %-8s %-10s %s (%s published)\n' \
    "$lang" "$a_ok" "$c_ok" "$s_ok" "collection/$fixture" "$rows"

  if [ "$a_ok" = same ]; then pass=$((pass + 1)); else
    fail=$((fail + 1)); FAILED="$FAILED  $lang: the same bytes gave two surfaces"$'\n'
  fi
  if [ "$c_ok" = same ]; then pass=$((pass + 1)); else
    fail=$((fail + 1)); FAILED="$FAILED  $lang: a comment moved the surface"$'\n'
  fi
  if [ "$s_ok" = moved ]; then pass=$((pass + 1)); else
    fail=$((fail + 1))
    FAILED="$FAILED  $lang: A SIGNATURE CHANGE DID NOT MOVE THE SURFACE"$'\n'
  fi
done <<< "$CASES"

echo
echo "The DECLARED route per language, which this run does not exercise:"
while IFS='|' read -r lang where; do
  [ -n "$lang" ] || continue
  printf '  %-8s %s\n' "$lang" "$where"
done <<< "$DECLARED"

echo
if [ -n "$UNASKED" ]; then
  echo "unasked - a fixture that cannot answer is not a pass:"
  printf '%s' "$UNASKED"
fi
if [ -n "$FAILED" ]; then
  echo "failed:"
  printf '%s' "$FAILED"
fi
printf '%d pass, %d fail, %d unasked\n' "$pass" "$fail" "$unasked"

# The one line tools/all.sh reads, in the shape every suite prints. `asked`
# leaves out what could not be asked, because a fixture that cannot answer is
# not a question answered - and src/harnesses.rs declares the number, so a
# suite that quietly asks fewer comes up short rather than green.
printf 'tally %s asked=%d failed=%d\n' ten "$((pass + fail))" "$fail"
[ "$fail" -eq 0 ] && [ "$unasked" -eq 0 ]
