#!/usr/bin/env bash
# TEN LANGUAGES: IS THE SAME WORK CHEAPER THROUGH THIS TREE THAN THROUGH THE
# TOOL PEOPLE USE TODAY?
#
# WHY THIS EXISTS, AND IT IS THE SAME REASON AS src/harnesses.rs. Asked "are
# all the tests green", this tree said yes - 1783 of 1783 questions, eleven
# suites, nothing red. Asked "so do we have a product", the answer was no, and
# not one of those questions was about the thing the product claims. Two of
# the three claims now have gates of their own - tools/hostages.sh and
# tools/freed.sh. This is the third, and it is the hard one.
#
# WHAT A ROW HAS TO DO TO BE GREEN. A measurement, in this run, saying the work
# costs less through this tree than through the incumbent. Not that a route
# exists, not that it is precise, not that it avoids rebuilds: precision that
# costs more than it saves is a loss, and this project has measured itself
# losing four times.
#
# THE EVIDENCE IS NOT THE SAME STRENGTH FOR EVERY ROW, AND THE TIER IS PRINTED
# BESIDE EACH ONE. Reading nine PASSes as one claim would be the dishonesty
# this gate was built to prevent.
#
#   build     a whole project built against the same project recognised.
#             `librarian measure`, which drives the toolchain for the work it
#             cannot avoid. C# only.
#   unit      one unit's published surface derived against the same surface
#             recognised. `librarian interface --cost`. The saving per unit
#             whose sources have not moved, which is the MECHANISM a build-level
#             saving is made of and is not the same claim.
#   history   a real repository replayed commit by commit, both rules run,
#             every served artifact byte-compared. Hours per language: 037,
#             041, 049, 055, 058. **Nothing passes at this tier**, and the two
#             rows measured at it FAILED.
#
# So the honest summary of a green run here is: the mechanism is cheaper per
# unit in nine languages, one of them at project level, and NO language has
# been shown cheaper over real history. The C and C++ rows exist to keep that
# sentence true - they are the only two that have been asked the hard question,
# and they are the two that fail.
#
# THE ONE RULE THAT KEEPS THIS HONEST. A row may be failed by a recorded figure
# and may NEVER be passed by one. A replay cannot run inside a suite; where one
# has already measured a loss, that loss fails the row here and the experiment
# is named. A row only ever goes green on a measurement taken IN THIS RUN,
# because a gate that passes on a number stored in a file passes by
# construction.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN"; exit 1; }
COLL=$SRC/collection
WORK=${WORK:-$SRC/tools/efficiency-work}
RUNS=${RUNS:-3}
ONLY=${ONLY:-}

mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT
CAT=$WORK/catalogue
rm -rf "$CAT"

# The same six invocations tools/declared.sh asks for verdicts, and the same
# change-pattern table it takes its fixtures from. Two harnesses, one table.
ONLY_SAVED=$ONLY
. "$HERE/toolchains.sh"
. "$HERE/patterns.sh"
ONLY=$ONLY_SAVED

pass=0
fail=0
FAILED=""

ok() { pass=$((pass + 1)); printf '  %-7s PASS  %-8s %s\n' "$1" "$2" "$3"; }
no() {
  fail=$((fail + 1))
  # The CAUSE and not the tier: the first version recorded $2 here, so the
  # summary read "c: history" and the reader had to go and find out why.
  FAILED="$FAILED  $1 ($2): $3"$'\n'
  printf '  %-7s FAIL  %-8s %s\n' "$1" "$2" "$3"
}

echo
printf '  %-7s %-5s %-8s %s\n' LANGUAGE '' TIER 'WHAT WAS MEASURED'
printf '  %-7s %-5s %-8s %s\n' ------- ----- -------- -----------------

# ------------------------------------------------------------------- C#
#
# The only row measured at BUILD tier: a whole project compiled against the
# same project recognised. It is also the row that shows the shape of the
# answer for the other nine - the route drives the toolchain's own compiler
# for the work it cannot avoid, keys what comes out, and hands back the
# byte-identical artifact. A route need not be a compiler of ours.
proj=$COLL/csharp/Library/Library.csproj
if [ ! -f "$proj" ]; then
  no c# build "collection/csharp/Library/Library.csproj is not in the tree"
elif ! command -v dotnet >/dev/null 2>&1; then
  no c# build "dotnet is not on PATH, so the only build-tier row cannot be measured"
else
  "$BIN" measure "$proj" --runs "$RUNS" --catalogue "$WORK/cs-cat" > "$WORK/cs.measure" 2>&1
  v=$(awk '$1 == "verdict" { print $2 }' "$WORK/cs.measure")
  line=$(grep -m1 'consulting is' "$WORK/cs.measure" | sed 's/^ *//')
  if [ "$v" = PASS ]; then
    ok c# build "$line"
  else
    no c# build "librarian measure returned '${v:-nothing}': $(tail -2 "$WORK/cs.measure" | tr '\n' ' ')"
  fi
fi

# ---------------------------------------------------- the six declared routes
#
# Each one runs its own toolchain, keys what it publishes, and skips the
# toolchain when the sources have not moved. `--cost` times both arms over the
# same unit and prints the principle 9 verdict.
#
# WHY THESE SIX AND NOT TEN. These are the languages whose toolchain publishes
# an interface we can read. Rust's publishes nothing usable - 046, 048, 053 and
# 054 - so the scanner IS its route and there is no second artifact to key. C
# and C++ have a compiler of our own instead, and they are below.
for lang in java kotlin swift go python arkts; do
  [ -z "$ONLY" ] || [ "$ONLY" = "$lang" ] || continue
  gone=$(missing_tool "$lang")
  if [ -n "$gone" ]; then
    no "$lang" unit "NO TOOLCHAIN: $gone"
    continue
  fi
  rel=$(pattern_path "$lang")
  src=$COLL/$rel
  if [ ! -f "$src" ]; then
    no "$lang" unit "no fixture at collection/$rel"
    continue
  fi
  d=$WORK/$lang
  rm -rf "$d"; mkdir -p "$d" || exit 1
  cp "$(dirname "$src")"/* "$d/" 2>/dev/null || exit 1
  if ! declared_invoke "$lang" "$d" "$(basename "$rel")" "$d/log" --cost --runs "$RUNS"; then
    no "$lang" unit "the route refused: $(grep -m1 -i error "$d/log" | tr -d '\r' | cut -c1-90)"
    continue
  fi
  v=$(awk '$1 == "verdict" { print $2 }' "$d/log")
  line=$(grep -m1 'saved per hit' "$d/log" | sed 's/^ *//' | tr -d '\r')
  if [ "$v" = PASS ]; then
    ok "$lang" unit "$line"
  else
    no "$lang" unit "verdict '${v:-nothing}': $(grep -m1 -E 'derive|consult' "$d/log" | tr -d '\r')"
  fi
done

# ------------------------------------------------------------- C and C++
#
# Both have a compiler of our own and both have a replay of real history
# behind them, so both questions are ANSWERED at the hardest tier there is.
# The answers are losses.
#
# These cannot be re-measured in a suite: 037 took three and a half hours over
# 100 commits of libuv and 041 ninety-nine of re2. A recorded figure may fail a
# row and may never pass one, so they fail here with the figure and the
# experiment named - and the day a replay comes back under 1.0 these rows still
# will not go green until something in a run says so.
if [ -z "$ONLY" ] || [ "$ONLY" = c ]; then
  no c history "a route exists and it is DEARER. The cheapest one measured is libclang: 037 replayed 100 commits of libuv on 2026-11-23 with DERIVE=libclang, compared 99, avoided 237 of 362 rebuilds (65.5%), passed both byte gates - 3340 units byte-identical - and still paid 1.21x the wall time and 1.25x the processor time of the timestamp rule it replaces. Our own compiler's key is 2.18x and the shipped JSON route 6.15x, so the gap has closed from 6.15x to 1.21x and has not been crossed"
fi
if [ -z "$ONLY" ] || [ "$ONLY" = c++ ]; then
  no c++ history "a route exists and it is DEARER. 041 replayed 99 commits of re2: 37.1% of rebuilds avoided, both byte gates passing, and 7.29x the wall time - worse than C on both counts, because re2's median unit compiles in 11 ms and there is no denominator to move"
fi

# ----------------------------------------------------------------- Rust
#
# The one language with no second artifact to key. Its toolchain publishes
# nothing usable - a `.rmeta` moves when a comment is reworded (046) and
# carries the crate hash, and rustdoc's JSON is nightly-gated and drops bodies
# - so the scanner IS Rust's route, and 054's reachability rule is what makes
# it sound. There is nothing here to be cheaper than: a scan is not a compile.
if [ -z "$ONLY" ] || [ "$ONLY" = rust ]; then
  no rust none "NO SECOND ARTIFACT TO KEY. The toolchain publishes no usable surface - 046 rejected .rmeta, 053 and 054 measured why - so the scanner is the route and a scan is not a compile. Green needs either a route that produces the artifact, or cargo's own fingerprint beaten on a measurement"
fi

echo
echo "What a green row here does and does not say:"
echo "  unit tier    consulting the shelf is cheaper than asking the toolchain"
echo "               about ONE unit whose sources have not moved."
echo "  build tier   the same, for a whole project build."
echo "  history tier NOTHING passes. The two rows asked the hard question"
echo "               failed it, at 2.18x and 7.29x, and they stay in this"
echo "               table so that no run of it can be read as a win."
echo
if [ -n "$FAILED" ]; then
  echo "failed:"
  printf '%s' "$FAILED"
fi
printf '%d pass, %d fail\n' "$pass" "$fail"

printf 'tally %s asked=%d failed=%d\n' efficiency "$((pass + fail))" "$fail"
[ "$fail" -eq 0 ]
