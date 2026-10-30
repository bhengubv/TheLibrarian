#!/usr/bin/env bash
#
# Experiment 011 - does identity beat the timestamp rule in C, scenario by
# scenario, once the cost of deciding is counted?
#
# Experiment 010 found that interface extraction for C is precise and that
# deriving a key costs about as much as compiling the unit - 87% on units of
# ordinary header weight. A scheme that derives every key on every build
# therefore cannot pay, and the decomposition said no implementation trick
# changes that: parsing alone is most of a compile at this unit size, and most
# of the parse is starting the process.
#
# So the key is now remembered against a cheap fingerprint of the bytes it was
# derived from, and the compiler is asked only when those bytes move. That makes
# the steady state 0.2% of a compile. It also means the fingerprint is
# deliberately over-broad - every project header, not only the ones a unit
# includes - so editing any header costs a derivation for every unit.
#
# Which leaves a question arithmetic cannot answer: per scenario, is the time
# spent deciding less than the time it saves? Both halves are measured here:
#
#   DECIDE   wall time for a pass that computes every unit's key and reports
#            which ones moved
#   AVOIDED  wall time to compile the units the timestamp rule would rebuild
#            but identity would not
#
# A scenario pays when DECIDE < AVOIDED. Nothing is modelled.
#
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
C="$ROOT/collection/c"
LIBRARIAN="$ROOT/target/release/librarian.exe"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-011}"

die() { echo "ABORTED: $*" >&2; exit 1; }

CLANG="${CLANG:-clang}"
VCTOOLS="${VCTOOLS:-/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231}"
WINSDK="${WINSDK:-/c/Program Files (x86)/Windows Kits/10}"
SDKVER="${SDKVER:-10.0.26100.0}"

[ -x "$LIBRARIAN" ] || die "no librarian at $LIBRARIAN - cargo build --release first"
command -v "$CLANG" >/dev/null || die "no clang on PATH"
[ -d "$VCTOOLS/include" ] || die "no MSVC headers at $VCTOOLS/include"

CFLAGS=(--target=x86_64-pc-windows-msvc -std=c17 -O2
        -mno-incremental-linker-compatible
        -isystem "$VCTOOLS/include"
        -isystem "$WINSDK/Include/$SDKVER/ucrt"
        -isystem "$WINSDK/Include/$SDKVER/um"
        -isystem "$WINSDK/Include/$SDKVER/shared")

echo "toolchain: $("$CLANG" --version | head -1)"
echo "fixture:   the large Collection, 49 units over one shared header"
echo

# A run lock. This experiment clears $WORK and then measures inside it, so two
# concurrent runs delete each other's trees mid-flight - and the symptom is not
# an error about collisions but empty variables and a plausible-looking table.
# 018 recorded this as "my probe raced itself"; 010 rediscovered it. Set WORK to
# run two of these at once on purpose.
LOCK="$WORK/run.lock"
if [ -e "$LOCK" ]; then
  die "$LOCK exists: another run is using $WORK, or one was killed. Remove it, \
or set WORK to a directory of your own."
fi
rm -rf "$WORK" || die "cannot clear $WORK"
mkdir -p "$WORK" || die "cannot create $WORK"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT
CAT="$WORK/catalogue"
TREE="$WORK/tree"

python "$C/large/generate.py" "$TREE" >/dev/null || die "the generator failed"
( cd "$TREE" && sha256sum -c "$C/large/MANIFEST.sha256" --quiet ) \
  || die "the generated tree does not match its manifest"

SOURCES=()
for f in "$TREE"/src/*.c; do SOURCES+=("src/$(basename "$f")"); done
UNITS=${#SOURCES[@]}

now_ms() { date +%s%N | cut -c1-13; }

RUNS=3

# Median of RUNS values read from stdin. BENCHMARKING.md's second gate: this
# host's compile spread was measured at 23% of its median in experiment 008, so
# a margin narrower than that is not a result. On a single run the narrowest row
# here came out at 25%, which is too close to quote.
median() { sort -n | sed -n "$(( (RUNS + 1) / 2 ))p"; }

stage() {                  # stage <dir> [variant]
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t/obj" || return 1
  cp -r "$TREE/include" "$TREE/src" "$t/" || return 1
  if [ -n "$v" ]; then cp -r "$TREE/variants/$v/." "$t/" || return 1; fi
}

# A deciding pass: every unit's key, with the fingerprint index in play.
# Returns "<milliseconds> <keys-file>".
decide() {                 # decide <dir> <out>
  local t="$1" out="$2" start end
  start="$(now_ms)"
  ( cd "$t" && "$LIBRARIAN" unit --scheme declarations --root . "${SOURCES[@]}" \
      --catalogue "$CAT" -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) >"$out" 2>&1 \
    || { sed 's/^/    /' "$out" >&2; return 1; }
  end="$(now_ms)"
  echo $((end - start))
}

unit_keys() { awk '$1 ~ /\.c$/ { print $1, $2 }' "$1"; }

# Compile a named list of units, and report the milliseconds.
compile_these() {          # compile_these <dir> <unit...>
  local t="$1"; shift
  local start end f
  start="$(now_ms)"
  for f in "$@"; do
    "$CLANG" "${CFLAGS[@]}" -I"$t/include" -c "$t/$f" \
      -o "$t/obj/$(basename "${f%.c}").o" || return 1
  done
  end="$(now_ms)"
  echo $((end - start))
}

# ------------------------------------------------------------------- baseline

echo "######## Baseline: the first build, with nothing on the shelf ########"
echo
stage "$WORK/base" || die "cannot stage"
cold_decide="$(decide "$WORK/base" "$WORK/base.keys")" || die "the deciding pass failed"
unit_keys "$WORK/base.keys" >"$WORK/base.units"
n_keys=$(wc -l <"$WORK/base.units")
[ "$n_keys" -eq "$UNITS" ] || die "expected $UNITS keys, got $n_keys"
# FLOOR_RUNS repetitions of compiling all the units, which is this experiment's
# one unchanging configuration. More than a scenario gets, because three samples
# of a distribution rarely reach its extremes and a thin band is exactly what
# makes a margin look real.
#
# This block already repeated the same build; it was just reporting the median
# and throwing the spread away. The spread is the number that says which of the
# verdicts below mean anything. 025 found it ranging from 21% to 129% on this
# machine within one day, so it is measured here, in this run, rather than cited.
FLOOR_RUNS="${FLOOR_RUNS:-12}"
full_times=()
for r in $(seq "$FLOOR_RUNS"); do
  full_times+=( "$(compile_these "$WORK/base" "${SOURCES[@]}")" ) || die "the build failed"
done
printf '%s\n' "${full_times[@]}" | sort -n >"$WORK/floor"
full_compile="$(awk '{a[NR]=$1} END {print (NR%2) ? a[(NR+1)/2] : int((a[NR/2]+a[NR/2+1])/2)}' "$WORK/floor")"
FLOOR_LO="$(head -1 "$WORK/floor")"
FLOOR_HI="$(tail -1 "$WORK/floor")"
FLOOR=$(awk -v lo="$FLOOR_LO" -v hi="$FLOOR_HI" -v md="$full_compile" \
  'BEGIN { printf "%.0f", (hi - lo) / md * 100 }')
echo "  deciding, nothing remembered   ${cold_decide} ms   ($UNITS keys derived)"
echo "  compiling all $UNITS units        ${full_compile} ms   (median of $FLOOR_RUNS, ${FLOOR_LO}-${FLOOR_HI} ms)"
echo "  so a first build pays           $(( cold_decide * 100 / full_compile ))% extra to learn the keys"
echo
echo "  THE RESOLUTION FLOOR: ${FLOOR}% of the median."
echo
echo "  That is the spread of the same build repeated $FLOOR_RUNS times. A scenario"
echo "  below only pays by a margin larger than this; a thinner margin is a"
echo "  statement about the machine. Deciding and avoiding are both timed"
echo "  quantities, so a margin has to clear the noise in both."
echo

# Snapshot the catalogue now that it holds the baseline's notes, so each
# scenario can be decided from the same starting point as many times as it
# takes to report a median.
CAT_BASE="$WORK/catalogue-baseline"
cp -r "$CAT" "$CAT_BASE" || die "cannot snapshot the catalogue"

# A second pass with nothing changed, to show the steady state.
warm_decide="$(decide "$WORK/base" "$WORK/base2.keys")" || die "the second pass failed"
if ! cmp -s <(unit_keys "$WORK/base.keys") <(unit_keys "$WORK/base2.keys"); then
  die "the same tree produced different keys on a second pass"
fi
echo "  deciding again, nothing changed ${warm_decide} ms   (every key from the index)"
echo "  against a timestamp rule that also rebuilds nothing, so this is the tax"
echo "  a build pays for asking: $(( warm_decide * 100 / full_compile ))% of a full build"
echo

# ------------------------------------------------------------------ scenarios

echo "######## Per scenario: is deciding cheaper than what it avoids? ########"
echo
echo "  Every figure is the median of $RUNS runs."
echo
printf '  %-26s %-9s %-9s %-10s %-10s %s\n' \
       SCENARIO MOVED DECIDE AVOIDED TIMESTAMP VERDICT
pays=0
unmeasurable=0
loses=0

# scenario <slug> <label> <variant|touch>
#
# The slug is the directory name and the label is what gets printed. They are
# separate because the first attempt used the label for both, and a working
# directory called "header touched, same bytes" is a path with spaces and a
# comma in it - which the compiler would not open.
scenario() {
  # Separate statements: bash expands every word of a `local` before assigning
  # any of them, so `t="$WORK/s-$slug"` on the same line reads an unset slug.
  local slug="$1"
  local label="$2"
  local variant="$3"
  local t="$WORK/s-$slug"
  if [ "$variant" = touch ]; then
    stage "$t" || die "cannot stage $label"
    # The case the timestamp rule gets wrong by construction: the bytes are
    # identical and only the clock moved.
    touch "$t/include/lib.h" || die "cannot touch the header"
  else
    stage "$t" "$variant" || die "cannot stage $label"
  fi

  # Decide repeatedly, each time from a catalogue that holds the baseline's
  # notes but not this scenario's, so every run is a true first decide. Without
  # the reset the second run would be answered from the index and the median
  # would measure the cache rather than the derivation.
  local ms moved=() name times=() r
  for r in $(seq "$RUNS"); do
    rm -rf "$CAT" || die "cannot clear the catalogue"
    cp -r "$CAT_BASE" "$CAT" || die "cannot reset the catalogue"
    times+=( "$(decide "$t" "$t/keys")" ) || die "deciding failed for $label"
  done
  ms="$(printf '%s\n' "${times[@]}" | median)"
  while read -r unit key; do
    local before
    before="$(awk -v u="$unit" '$1==u {print $2}' "$WORK/base.units")"
    [ -n "$before" ] || die "no baseline key for $unit"
    if [ "$before" != "$key" ]; then moved+=("$unit"); fi
  done < <(unit_keys "$t/keys")

  local n=${#moved[@]}
  # What the timestamp rule would rebuild: every unit, because the header is
  # newer than every object. What identity avoids is the difference.
  local avoided_list=()
  for name in "${SOURCES[@]}"; do
    local hit=no m
    for m in ${moved[@]+"${moved[@]}"}; do [ "$m" = "$name" ] && hit=yes; done
    [ "$hit" = no ] && avoided_list+=("$name")
  done

  local avoided=0 timestamp
  if [ ${#avoided_list[@]} -gt 0 ]; then
    local atimes=()
    for r in $(seq "$RUNS"); do
      atimes+=( "$(compile_these "$t" "${avoided_list[@]}")" ) \
        || die "compiling failed for $label"
    done
    avoided="$(printf '%s\n' "${atimes[@]}" | median)"
  fi
  timestamp="$full_compile"

  # Three verdicts, not two. "Pays" and "loses" both assert a difference, and a
  # difference smaller than the floor measured above is not one. The margin is
  # taken against the larger of the two, which is the conservative direction.
  local verdict margin
  margin=$(awk -v d="$ms" -v a="$avoided" -v f="$FLOOR" 'BEGIN {
    big = (d > a) ? d : a
    if (big == 0) { print "0 flat"; exit }
    m = (a - d) / big * 100
    am = (m < 0) ? -m : m
    printf "%.0f %s", m, (am >= f + 0) ? "clear" : "noise"
  }')
  local pct="${margin% *}" resolved="${margin#* }"
  if [ "$resolved" = "noise" ]; then
    verdict="pays by ${pct}%, BELOW the ${FLOOR}% floor"
    unmeasurable=$((unmeasurable + 1))
    [ "$ms" -lt "$avoided" ] || verdict="loses by ${pct}%, BELOW the ${FLOOR}% floor"
  elif [ "$ms" -lt "$avoided" ]; then
    verdict="pays by ${pct}%"; pays=$((pays + 1))
  else
    verdict="LOSES by ${pct}%"; loses=$((loses + 1))
  fi
  printf '  %-26s %-9s %-9s %-10s %-10s %s\n' \
         "$label" "$n of $UNITS" "${ms} ms" "${avoided} ms" "${timestamp} ms" "$verdict"
}

scenario touched  "header touched, same bytes" touch
scenario comment  "comment added"              c1-comment
scenario newdecl  "declaration added"          c2-new-decl
scenario layout   "struct reordered"           c3-struct-layout
scenario macro    "macro changed"              c4-macro-value
scenario inline   "inline body changed"        c5-inline-body
echo

echo "  scenarios that pay measurably    $pays"
echo "  scenarios below the floor        $unmeasurable   (this machine cannot tell)"
echo "  scenarios that lose measurably   $loses"
echo

# ------------------------------------------------------------------- verdict

echo "######## Result ########"
if [ "$loses" -eq 0 ]; then
  echo "  verdict  PASS - deciding cost less than it avoided in every scenario"
else
  echo "  verdict  MIXED - $loses of $((pays + loses)) scenarios cost more to decide than they saved"
  echo
  echo "  That is a real result and not a failure of the mechanism. Deciding needs a"
  echo "  compiler process per unit whose bytes moved, and these units compile in"
  echo "  roughly one process-worth of time, so the ratio is set by the fixture. A"
  echo "  translation unit of ordinary size compiles for far longer than it parses."
  echo "  Measuring that needs a real tree, which is item G."
fi
echo
echo "What is NOT shown: a real tree, linking, any build that does something other"
echo "than compile, and the case where two units disagree about a header's macros."
