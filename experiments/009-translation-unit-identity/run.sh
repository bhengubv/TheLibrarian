#!/usr/bin/env bash
#
# Experiment 009 - identity for a C translation unit: both answers, measured.
#
# Plan 2 item E. A C source file's real inputs are whatever the preprocessor
# pulls in, transitively, under the macros in force, and that set cannot be read
# from the source text. CONTRACT-VALIDATION.md named two honest ways out and
# left the deciding number untaken:
#
#   closure       the source plus every project header the compiler says it
#                 opens, each hashed whole. Conservative by construction.
#   preprocessed  what the preprocessor actually produced, hashed as one thing.
#                 Exact, and it costs a preprocessor run to find out.
#
# Both are implemented in src/units.rs and driven here through `librarian unit`,
# so this measures the real code rather than a shell reimplementation of it.
#
# Two questions, in this order:
#
#   1. Is either scheme WRONG? A key that fails to move when the object moved is
#      a stale artifact served as a hit - principle 7's silent failure, and it
#      disqualifies a scheme whatever it costs. The ground truth is the object
#      bytes, which experiment 008's determinism gate is what makes readable.
#   2. Is a preprocessor run cheaper than the compile it might avoid? If it is,
#      the exact option is affordable and the approximation is pointless.
#
# Nothing here modifies a build environment: every toolchain path is declared on
# the compiler's command line. Nothing writes to the repository.
#
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
C="$ROOT/collection/c"
LIBRARIAN="$ROOT/target/release/librarian.exe"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-009}"
CAT="$WORK/catalogue"

die() { echo "ABORTED: $*" >&2; exit 1; }

CLANG="${CLANG:-clang}"
VCTOOLS="${VCTOOLS:-/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231}"
WINSDK="${WINSDK:-/c/Program Files (x86)/Windows Kits/10}"
SDKVER="${SDKVER:-10.0.26100.0}"

[ -x "$LIBRARIAN" ] || die "no librarian at $LIBRARIAN - cargo build --release first"
command -v "$CLANG" >/dev/null || die "no clang on PATH"
[ -d "$VCTOOLS/include" ] || die "no MSVC headers at $VCTOOLS/include"

# Exactly experiment 008's flags. A different configuration would measure a
# different thing and the object-byte ground truth would not transfer.
CFLAGS=(--target=x86_64-pc-windows-msvc -std=c17 -O2
        -mno-incremental-linker-compatible
        -isystem "$VCTOOLS/include"
        -isystem "$WINSDK/Include/$SDKVER/ucrt"
        -isystem "$WINSDK/Include/$SDKVER/um"
        -isystem "$WINSDK/Include/$SDKVER/shared")

echo "toolchain: $("$CLANG" --version | head -1)"
echo "flags:     -std=c17 -O2 -mno-incremental-linker-compatible"
echo "ground truth: object bytes, which only mean anything because 008 passes"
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
mkdir -p "$CAT" || die "cannot create $WORK"

# ------------------------------------------------------------------ helpers

# keys <tree> <include-dir> <source...>  ->  "<unit> <scheme> <identity>" lines
keys() {
  local tree="$1" inc="$2"; shift 2
  ( cd "$tree" && "$LIBRARIAN" unit "$@" --catalogue "$CAT" \
      -- "$CLANG" "${CFLAGS[@]}" -I"$inc" ) \
    | awk 'NR > 1 { print $1, $2, $3 }'
}

object_hash() { sha256sum "$1" | cut -c1-12; }

# A scheme's decision for one unit, against what the compiler actually did.
#   moved_object  moved_key  ->  verdict
classify() {
  if [ "$1" = yes ] && [ "$2" = yes ]; then echo correct
  elif [ "$1" = no ] && [ "$2" = no ]; then echo correct
  elif [ "$1" = no ] && [ "$2" = yes ]; then echo wasted
  else echo WRONG
  fi
}

# ===================================================================== medium

MEDIUM_UNITS=(area perim scale name main)
SOURCES=(src/area.c src/perim.c src/scale.c src/name.c src/main.c)
PATTERNS=(01-header-comment 02-header-reorder 03-header-new-decl
          04-inline-same-result 05-inline-new-result 06-decl-changed
          07-struct-layout 08-macro-value 09-c-body)

stage_medium() {           # stage_medium <tree> [variant]
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t/obj" || return 1
  cp -r "$C/medium/include" "$C/medium/src" "$t/" || return 1
  if [ -n "$v" ]; then
    cp -r "$C/medium/variants/$v/." "$t/" || return 1
  fi
}

compile_medium() {         # compile_medium <tree>
  local t="$1" f
  for f in "${MEDIUM_UNITS[@]}"; do
    "$CLANG" "${CFLAGS[@]}" -I"$t/include" -c "$t/src/$f.c" -o "$t/obj/$f.o" \
      || return 1
  done
}

echo "######## Gate: does either scheme ever miss a change? ########"
echo
stage_medium "$WORK/base" || die "cannot stage medium"
compile_medium "$WORK/base" || die "the medium program did not compile"
keys "$WORK/base" include "${SOURCES[@]}" >"$WORK/base.keys" \
  || die "cannot compute baseline keys"
[ -s "$WORK/base.keys" ] || die "baseline keys are empty"
echo "  baseline: 5 units, both schemes"
sed 's/^/    /' "$WORK/base.keys"
echo

printf '  %-22s %-14s %-6s %-7s %-7s %s\n' \
       PATTERN SCHEME MOVED WASTED WRONG "WHO THE KEY MOVED FOR"
declare -A WASTED_TOTAL=([closure]=0 [preprocessed]=0)
declare -A WRONG_TOTAL=([closure]=0 [preprocessed]=0)
declare -A MOVED_TOTAL=([closure]=0 [preprocessed]=0)
truth_total=0

for p in "${PATTERNS[@]}"; do
  t="$WORK/p-$p"
  stage_medium "$t" "$p" || die "cannot stage $p"
  compile_medium "$t" || die "$p does not compile"
  keys "$t" include "${SOURCES[@]}" >"$t/keys" || die "cannot compute keys for $p"

  # The compiler's answer first, so the schemes are judged against it.
  declare -A truth=()
  for f in "${MEDIUM_UNITS[@]}"; do
    if [ "$(object_hash "$t/obj/$f.o")" != "$(object_hash "$WORK/base/obj/$f.o")" ]; then
      truth[$f]=yes; truth_total=$((truth_total + 1))
    else
      truth[$f]=no
    fi
  done

  for scheme in closure preprocessed; do
    moved=0; wasted=0; wrong=0; who=""
    for i in "${!MEDIUM_UNITS[@]}"; do
      f="${MEDIUM_UNITS[$i]}"; src="${SOURCES[$i]}"
      before="$(awk -v u="$src" -v s="$scheme" '$1==u && $2==s {print $3}' "$WORK/base.keys")"
      after="$(awk -v u="$src" -v s="$scheme" '$1==u && $2==s {print $3}' "$t/keys")"
      [ -n "$before" ] && [ -n "$after" ] || die "no $scheme key for $src in $p"
      if [ "$before" != "$after" ]; then
        moved_key=yes; moved=$((moved + 1)); who="$who $f"
      else
        moved_key=no
      fi
      case "$(classify "${truth[$f]}" "$moved_key")" in
        wasted) wasted=$((wasted + 1)) ;;
        WRONG)  wrong=$((wrong + 1)); echo "      WRONG: $scheme missed a real change in $f" ;;
      esac
    done
    MOVED_TOTAL[$scheme]=$(( MOVED_TOTAL[$scheme] + moved ))
    WASTED_TOTAL[$scheme]=$(( WASTED_TOTAL[$scheme] + wasted ))
    WRONG_TOTAL[$scheme]=$(( WRONG_TOTAL[$scheme] + wrong ))
    printf '  %-22s %-14s %-6s %-7s %-7s %s\n' \
           "$p" "$scheme" "$moved of 5" "$wasted" "$wrong" "${who# }"
  done
done
echo

decisions=$(( ${#PATTERNS[@]} * 5 ))
echo "  decisions                  $decisions   (9 patterns x 5 units)"
echo "  units the compiler moved   $truth_total"
for scheme in closure preprocessed; do
  printf '  %-14s keys moved %-4s wasted %-4s wrong %s\n' \
         "$scheme" "${MOVED_TOTAL[$scheme]}" "${WASTED_TOTAL[$scheme]}" "${WRONG_TOTAL[$scheme]}"
done
echo

# ====================================================================== large
#
# The same question at a scale where the waste is seconds rather than a count.

echo "######## The same, over 49 units and one shared header ########"
echo
L="$WORK/large"
python "$C/large/generate.py" "$L/tree" >/dev/null || die "the generator failed"
( cd "$L/tree" && sha256sum -c "$C/large/MANIFEST.sha256" --quiet ) \
  || die "the generated tree does not match its manifest - it is not frozen"
echo "  generated tree verified against MANIFEST.sha256"

LARGE_SOURCES=()
for f in "$L/tree"/src/*.c; do LARGE_SOURCES+=("src/$(basename "$f")"); done
LARGE_UNITS=${#LARGE_SOURCES[@]}
LARGE_PATTERNS=(c1-comment c2-new-decl c3-struct-layout c4-macro-value c5-inline-body)

stage_large() {            # stage_large <tree> [variant]
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t/obj" || return 1
  cp -r "$L/tree/include" "$L/tree/src" "$t/" || return 1
  if [ -n "$v" ]; then
    cp -r "$L/tree/variants/$v/." "$t/" || return 1
  fi
}

compile_large() {          # compile_large <tree>
  local t="$1" f
  for f in "$t"/src/*.c; do
    "$CLANG" "${CFLAGS[@]}" -I"$t/include" -c "$f" \
      -o "$t/obj/$(basename "${f%.c}").o" || return 1
  done
}

stage_large "$L/base" || die "cannot stage large"
compile_large "$L/base" || die "the large program did not compile"
keys "$L/base" include "${LARGE_SOURCES[@]}" >"$L/base.keys" \
  || die "cannot compute baseline keys for large"
echo "  baseline: $LARGE_UNITS units, both schemes"
echo

printf '  %-18s %-14s %-10s %-8s %s\n' PATTERN SCHEME MOVED WASTED WRONG
for p in "${LARGE_PATTERNS[@]}"; do
  t="$L/$p"
  stage_large "$t" "$p" || die "cannot stage $p"
  compile_large "$t" || die "$p does not compile"
  keys "$t" include "${LARGE_SOURCES[@]}" >"$t/keys" || die "cannot compute keys for $p"

  truth_moved=0
  declare -A ltruth=()
  for o in "$t"/obj/*.o; do
    name="$(basename "${o%.o}")"
    if [ "$(object_hash "$o")" != "$(object_hash "$L/base/obj/$name.o")" ]; then
      ltruth[$name]=yes; truth_moved=$((truth_moved + 1))
    else
      ltruth[$name]=no
    fi
  done

  for scheme in closure preprocessed; do
    moved=0; wasted=0; wrong=0
    for src in "${LARGE_SOURCES[@]}"; do
      name="$(basename "${src%.c}")"
      before="$(awk -v u="$src" -v s="$scheme" '$1==u && $2==s {print $3}' "$L/base.keys")"
      after="$(awk -v u="$src" -v s="$scheme" '$1==u && $2==s {print $3}' "$t/keys")"
      [ -n "$before" ] && [ -n "$after" ] || die "no $scheme key for $src in $p"
      if [ "$before" != "$after" ]; then moved_key=yes; moved=$((moved + 1));
      else moved_key=no; fi
      case "$(classify "${ltruth[$name]}" "$moved_key")" in
        wasted) wasted=$((wasted + 1)) ;;
        WRONG)  wrong=$((wrong + 1)); echo "      WRONG: $scheme missed a real change in $name" ;;
      esac
    done
    MOVED_TOTAL[$scheme]=$(( MOVED_TOTAL[$scheme] + moved ))
    WASTED_TOTAL[$scheme]=$(( WASTED_TOTAL[$scheme] + wasted ))
    WRONG_TOTAL[$scheme]=$(( WRONG_TOTAL[$scheme] + wrong ))
    printf '  %-18s %-14s %-10s %-8s %s\n' \
           "$p" "$scheme" "$moved of $LARGE_UNITS" "$wasted" "$wrong"
  done
  printf '  %-18s %-14s %-10s\n' "$p" "(the compiler)" "$truth_moved of $LARGE_UNITS"
done
echo

# =================================================== what each scheme costs

echo "######## The deciding number: what does each scheme cost? ########"
echo
# The floor first. Every one of these numbers includes starting a clang process,
# and at this unit size that is not a rounding error - it is most of the figure.
# Measuring it with an empty translation unit separates the fixed cost of asking
# a compiler anything from the cost of the question, so the ratios below can be
# read as a function of unit size rather than as a property of C.
echo "  --- the floor: an empty translation unit ---"
mkdir -p "$WORK/empty" && : >"$WORK/empty/empty.c" || die "cannot write the empty unit"
( cd "$WORK/empty" && "$LIBRARIAN" unit --cost --runs 5 empty.c \
    -- "$CLANG" "${CFLAGS[@]}" ) | sed 's/^/  /' \
  || die "the floor measurement failed"
echo
echo "  --- medium, 5 units, 5 runs each ---"
( cd "$WORK/base" && "$LIBRARIAN" unit --cost --runs 5 "${SOURCES[@]}" \
    -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) || die "the cost measurement failed"
echo
echo "  --- large, $LARGE_UNITS units, 3 runs each ---"
( cd "$L/base" && "$LIBRARIAN" unit --cost --runs 3 "${LARGE_SOURCES[@]}" \
    -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) >"$WORK/large-cost.txt" \
  || die "the cost measurement failed on large"
tail -20 "$WORK/large-cost.txt" | sed 's/^/  /'
echo

# ===================================================================== verdict

echo "######## Result ########"
total_decisions=$(( decisions + ${#LARGE_PATTERNS[@]} * LARGE_UNITS ))
echo "  decisions over both sizes  $total_decisions"
for scheme in closure preprocessed; do
  printf '  %-14s keys moved %-5s wasted %-5s WRONG %s\n' \
         "$scheme" "${MOVED_TOTAL[$scheme]}" "${WASTED_TOTAL[$scheme]}" "${WRONG_TOTAL[$scheme]}"
done
echo
wrong_any=$(( WRONG_TOTAL[closure] + WRONG_TOTAL[preprocessed] ))
if [ "$wrong_any" -ne 0 ]; then
  echo "  verdict                    FAIL - a scheme missed a real change, which is"
  echo "                             principle 7's silent failure and disqualifies it"
  exit 1
fi
echo "  verdict                    PASS - neither scheme ever missed a real change"
echo
echo "Neither scheme is interface extraction. Both decide what a unit's OWN key"
echo "covers; whether a change can be confined to a part its dependents cannot"
echo "see is item F, and nothing here touches it."
