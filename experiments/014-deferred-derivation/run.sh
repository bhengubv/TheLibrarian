#!/usr/bin/env bash
#
# Experiment 014 - is the build somebody waits for the status-quo build?
#
# Plan 3 item A. Experiment 011 left a cold C build costing about 90% extra, and
# 013 showed parallelism does not change that ratio. The observation this tests
# is that a cold build does not need the keys at all: it compiles every unit
# regardless, and the keys are needed by the NEXT build.
#
# So deriving is skipped exactly when it cannot help - a unit never recorded
# before has nothing for a key to hit - and the key is derived afterwards, off
# the critical path. src/native.rs holds the policy and the reasoning.
#
# Two policies, measured by the same code so the comparison is not between two
# implementations:
#
#   eager     derive whenever the cheap fingerprint misses, before deciding
#             whether to compile. What 011 measured.
#   deferred  derive only when it could hit.
#
# Three numbers per run, and the third is why gate 3 exists:
#
#   WALL      time to the last object on disk - the build somebody waits for
#   DEFERRED  bookkeeping that followed, which the build did not need
#   TOTAL     everything the machine did, whether or not anybody waited
#
# Several scenarios, because a policy that wins on the cold build by giving up
# the saving everywhere else would be worse than the problem.
#
# `one-unit-body` was added while writing Plan 3's verdict, and it should have
# been here from the start. Every other change scenario in this experiment - and
# in 011 before it - edits the shared header, which invalidates every unit's
# fingerprint by design. So the whole set measured only the case where the index
# can answer for nothing, and the commonest change a person makes was absent.
# A verdict on "is this cheaper than what it replaces" drawn from header edits
# alone would have answered a question nobody asked.
#
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
C="$ROOT/collection/c"
LIBRARIAN="$ROOT/target/release/librarian.exe"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-014}"

die() { echo "ABORTED: $*" >&2; exit 1; }

CLANG="${CLANG:-clang}"
VCTOOLS="${VCTOOLS:-/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231}"
WINSDK="${WINSDK:-/c/Program Files (x86)/Windows Kits/10}"
SDKVER="${SDKVER:-10.0.26100.0}"
JOBS="${JOBS:-8}"
RUNS="${RUNS:-3}"
# The floor: how much two runs of ONE UNCHANGING configuration differ here.
# More runs than a scenario gets, because three samples of a distribution
# rarely reach its extremes and a thin band is exactly what makes a difference
# look real. 025 measured 20.7% on this machine with 25; 15 is the compromise
# between that and the time this experiment already takes.
FLOOR_RUNS="${FLOOR_RUNS:-15}"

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
echo "machine:   $(nproc) logical processors, --jobs $JOBS"
echo "runs:      $RUNS per point, median reported"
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
python "$C/large/generate.py" "$WORK/tree" >/dev/null || die "the generator failed"
( cd "$WORK/tree" && sha256sum -c "$C/large/MANIFEST.sha256" --quiet ) \
  || die "the generated tree does not match its manifest"

SOURCES=()
for f in "$WORK/tree"/src/*.c; do SOURCES+=("src/$(basename "$f")"); done
echo "fixture:   the large Collection, ${#SOURCES[@]} units over one shared header"
echo

stage() {                  # stage <dir> [variant]
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t" || return 1
  cp -r "$WORK/tree/include" "$WORK/tree/src" "$t/" || return 1
  if [ -n "$v" ]; then cp -r "$WORK/tree/variants/$v/." "$t/" || return 1; fi
}

# build <dir> <catalogue> <policy> -> the librarian's one data row
build() {
  local t="$1" cat="$2" pol="$3"
  ( cd "$t" && "$LIBRARIAN" build-c "${SOURCES[@]}" --root . --catalogue "$cat" \
      --jobs "$JOBS" --policy "$pol" \
      -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) 2>&1 | awk 'NR == 2'
}

# The status quo, through the SAME code: --policy compile does no fingerprint,
# no lookup and no recording, so the difference between it and the others is
# exactly the bookkeeping.
#
# The first version of this spawned one clang per unit with xargs. MSYS fork
# overhead made that baseline slower than the work itself, and the deferred
# policy came out FASTER than the status quo - which is not a result, it is a
# broken comparison. Experiment 011 has the same flaw.
status_quo() {
  local t="$1" row
  stage "$t" || return 1
  rm -rf "$WORK/cat-baseline"
  row="$(build "$t" "$WORK/cat-baseline" compile)" || return 1
  printf '%s' "$row" | awk '{print $6}' | cut -d. -f1
}

median() { sort -n | sed -n "$(( (RUNS + 1) / 2 ))p"; }

echo "######## The status quo, for scale only ########"
echo
echo "  Measured here, before any scenario, which is exactly why it is NOT the"
echo "  comparator: a figure taken on the coolest machine of the run flatters"
echo "  everything measured after it. Each scenario below carries its own compile"
echo "  row, measured in the same alternation as the policies it is compared with."
echo
sq=()
for r in $(seq "$FLOOR_RUNS"); do sq+=( "$(status_quo "$WORK/sq")" ); done
printf '%s\n' "${sq[@]}" | sort -n > "$WORK/floor"
SQ="$(awk '{a[NR]=$1} END {print (NR%2) ? a[(NR+1)/2] : int((a[NR/2]+a[NR/2+1])/2)}' "$WORK/floor")"
SQ_LO="$(head -1 "$WORK/floor")"
SQ_HI="$(tail -1 "$WORK/floor")"
# The resolution floor, in percent. Every difference this experiment reports is
# measured against it below.
FLOOR=$(awk -v lo="$SQ_LO" -v hi="$SQ_HI" -v md="$SQ" \
  'BEGIN { printf "%.1f", (hi - lo) / md * 100 }')
echo "  ${#SOURCES[@]} units compiled at --jobs $JOBS, --policy compile"
echo "  ${SQ} ms (median of $FLOOR_RUNS, ${SQ_LO}-${SQ_HI} ms)"
echo "  This is what WALL has to match. Not beat - match."
echo
echo "  THE RESOLUTION FLOOR: ${FLOOR}% of the median."
echo
echo "  That is the spread of ONE UNCHANGING configuration over $FLOOR_RUNS runs, and"
echo "  it bounds every difference below. Gate 2 asks for a distribution instead"
echo "  of a single number and this experiment has always given one - but a"
echo "  distribution describes the runs it contains, it does not say what the"
echo "  instrument can tell apart. Two bands of $RUNS runs can fail to overlap by"
echo "  chance when the floor is this wide, and printing both reveals nothing"
echo "  about that. This experiment published a cold build at +13% with"
echo "  overlapping bands; a re-run gave +9% with disjoint ones; 025 then"
echo "  measured the floor at 20.7% and neither figure survived it."
echo

# ------------------------------------------------------------------ scenarios

printf '  %-22s %-9s %-6s %-8s %-8s %-20s %-10s %s\n' \
       SCENARIO POLICY RECOG COMPILE DERIVED "WALL (min-max)" DEFERRED TOTAL
# One run does both policies, alternating, rather than all of one and then all
# of the other.
#
# The first version ran five eager builds and then five deferred ones, and the
# deferred figure came out 56% worse than the same policy measured right after
# the baseline. Four cores under sustained load throttle, so running one policy
# entirely after the other measures the machine warming up as much as the
# policy. Experiment 008 established that this host exposes no thermal zone, so
# the drift cannot be recorded and has to be designed out instead.
#
# Alternating does not remove the drift. It applies it to both policies equally,
# which is what a comparison needs.
#
# `compile` is IN the alternation, and was not when this experiment was first
# published. The status quo was measured once in its own block before any
# scenario ran, so it got the coolest machine and every policy was compared
# against a baseline measured under better conditions than itself. That is the
# same defect this comment describes, left in place one level up: fixed between
# two policies and missed between a policy and the baseline. It is why the
# published "bands overlapping, not measurably different" did not replicate -
# see the correction in RESULT.md.
run_scenario() {           # run_scenario <label> <variant|same> <cold|warm>
  local label="$1" variant="$2" mode="$3"
  local pol r
  local compile_walls=() eager_walls=() deferred_walls=()
  local compile_defs=() eager_defs=() deferred_defs=()
  local compile_tots=() eager_tots=() deferred_tots=()
  local compile_cols="" eager_cols="" deferred_cols=""

  for r in $(seq "$RUNS"); do
    for pol in compile eager deferred; do
      local cat="$WORK/cat-$label-$pol-$r"
      rm -rf "$cat"
      if [ "$mode" = warm ]; then
        # Populate from the baseline tree first, so the scenario measures a
        # build against a shelf rather than a cold one.
        stage "$WORK/warm-$pol" || die "cannot stage"
        build "$WORK/warm-$pol" "$cat" "$pol" >/dev/null || die "warm-up failed"
        if [ "$variant" = same ]; then
          stage "$WORK/run-$pol" || die "cannot stage"
        else
          stage "$WORK/run-$pol" "$variant" || die "cannot stage"
        fi
      else
        stage "$WORK/run-$pol" || die "cannot stage"
      fi
      local row
      row="$(build "$WORK/run-$pol" "$cat" "$pol")" || die "$label/$pol failed"
      [ -n "$row" ] || die "no data row for $label/$pol"
      local w d t cols
      w=$(printf '%s' "$row" | awk '{print $6}' | cut -d. -f1)
      d=$(printf '%s' "$row" | awk '{print $8}' | cut -d. -f1)
      t=$(printf '%s' "$row" | awk '{print $10}' | cut -d. -f1)
      cols="$(printf '%s' "$row" | awk '{print $3, $4, $5}')"
      case "$pol" in
        compile)
          compile_walls+=( "$w" ); compile_defs+=( "$d" ); compile_tots+=( "$t" )
          compile_cols="$cols" ;;
        eager)
          eager_walls+=( "$w" ); eager_defs+=( "$d" ); eager_tots+=( "$t" )
          eager_cols="$cols" ;;
        deferred)
          deferred_walls+=( "$w" ); deferred_defs+=( "$d" ); deferred_tots+=( "$t" )
          deferred_cols="$cols" ;;
      esac
    done
  done

  report_row "$label" compile  "$compile_cols"  "${compile_walls[*]}"  "${compile_defs[*]}"  "${compile_tots[*]}"
  report_row "$label" eager    "$eager_cols"    "${eager_walls[*]}"    "${eager_defs[*]}"    "${eager_tots[*]}"
  report_row "$label" deferred "$deferred_cols" "${deferred_walls[*]}" "${deferred_defs[*]}" "${deferred_tots[*]}"
  echo
}

# A band, not a bare median. Experiment 013 took five attempts to learn that on
# this machine, and the lesson does not stop applying one level up.
report_row() {             # report_row <label> <policy> "<recog comp der>" "<walls>" "<defs>" "<tots>"
  local label="$1" pol="$2" cols="$3"
  local wmed wlo whi
  wmed=$(printf '%s\n' $4 | median)
  wlo=$(printf '%s\n' $4 | sort -n | head -1)
  whi=$(printf '%s\n' $4 | sort -n | tail -1)
  # Kept so each difference can be measured against the floor after the table.
  # Without this the reader has to do that arithmetic by hand, which is how a
  # 13% difference got published as a result.
  printf '%s %s %s\n' "$label" "$pol" "$wmed" >> "$WORK/medians"
  # shellcheck disable=SC2086
  printf '  %-22s %-9s %-6s %-8s %-8s %-20s %-10s %s\n' \
    "$label" "$pol" $cols \
    "${wmed} ms (${wlo}-${whi})" \
    "$(printf '%s\n' $5 | median) ms" \
    "$(printf '%s\n' $6 | median) ms"
}

run_scenario "cold-empty-shelf"     same          cold
run_scenario "nothing-changed"      same          warm
run_scenario "one-unit-body"        c6-one-unit-body warm
run_scenario "comment-in-header"    c1-comment    warm
run_scenario "declaration-added"    c2-new-decl   warm
run_scenario "struct-reordered"     c3-struct-layout warm
echo

# ------------------------------------------------------------------- verdict

echo "######## Every difference, against the floor ########"
echo
echo "  deferred against the compile row measured beside it, per scenario."
printf '  %-22s %10s %10s %9s  %s\n' SCENARIO COMPILE DEFERRED DIFF VERDICT
awk -v floor="$FLOOR" '
  { med[$1 " " $2] = $3; if (!seen[$1]++) order[++n] = $1 }
  END {
    for (i = 1; i <= n; i++) {
      s = order[i]
      c = med[s " compile"]; d = med[s " deferred"]
      if (c + 0 == 0) continue
      diff = (d - c) / c * 100
      a = (diff < 0) ? -diff : diff
      # A ratio is the honest form once a difference is large; a percentage is
      # the honest form when it is near the floor. Both are printed so neither
      # flatters.
      if (a >= floor + 0) v = sprintf("above the %.1f%% floor", floor)
      else                v = sprintf("BELOW the %.1f%% floor - not measurable", floor)
      printf "  %-22s %7d ms %7d ms %+8.1f%%  %s\n", s, c, d, diff, v
    }
  }' "$WORK/medians"
echo
echo "  A row below the floor is not a row where the policies are equal. It is a"
echo "  row where this machine cannot tell, and saying so is the difference"
echo "  between a measurement and a number."
echo

echo "######## Result ########"
echo "  reference status quo, measured first and NOT the comparator: ${SQ} ms"
echo "  resolution floor over $FLOOR_RUNS runs of it: ${FLOOR}%"
echo
echo "  Compare WITHIN a scenario block, never across them. Each block holds its"
echo "  own compile row, so the three policies there saw the same machine."
echo
echo "  Read the cold block first. Item A succeeds if deferred WALL is close to"
echo "  that block's compile row and eager is well above it - and if deferred"
echo "  TOTAL is honest about the work still being done."
echo
echo "  Then read the warm blocks. A policy that won the cold build by giving up"
echo "  recognition everywhere else would be worse than the problem it solved,"
echo "  so RECOG must match between eager and deferred on every warm row."
echo
echo "What is NOT shown: a durable deferred worker - the bookkeeping here runs"
echo "before the command returns, so an interrupted build loses it and the next"
echo "one pays full price; linking; a tree larger than this machine's threads;"
echo "and energy, which is what TOTAL is a proxy for and not a measurement of."
