#!/usr/bin/env bash
#
# Experiment 010 - interface extraction for native code. The decider.
#
# Plan 2 item F, and the second kill criterion from CONCEPT.md, written before
# any code so that it could not be renegotiated afterwards:
#
#   "Interface extraction does not hold for native code."
#
# C has no module system and emits no artifact stating a translation unit's
# public surface. Experiment 009 closed the cheaper directions: hashing the
# exact preprocessed text of a unit - the best available answer to *what does
# this unit read* - still rebuilds all 49 units of a 49-unit program when a
# declaration nobody calls is added to the shared header, because the new line
# genuinely is in every unit's text.
#
# So this asks a different question, per declaration. Each project header
# declaration gets its own identity over its own subtree of the compiler's AST,
# with positions and per-unit usage flags removed; each unit's key cites only
# the declarations it uses. Implemented in src/interface.rs, driven here through
# `librarian unit --scheme declarations`.
#
# Three things have to hold, in this order, and the first two are gates:
#
#   1. A declaration's published identity must be a property of the HEADER and
#      not of whichever unit the compiler was asked about. If `rect` hashes
#      differently when read from area.c and from main.c, "what this header
#      publishes" is not a thing.
#   2. No scheme may ever miss a real change. A key that fails to move when the
#      object moved is a stale artifact served as a hit.
#   3. Only then does precision count, against the object bytes - which mean
#      something only because experiment 008's determinism gate passes.
#
# Nothing here modifies a build environment. Nothing writes to the repository.
#
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
C="$ROOT/collection/c"
# Overridable so this experiment can run on a platform other than the one it
# was written on. Experiment 024 runs it against glibc with a Linux build of the
# binary; the defaults here are untouched, so the Windows figures this result
# publishes come out of the same command they always did.
LIBRARIAN="${LIBRARIAN:-$ROOT/target/release/librarian.exe}"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-010}"
CAT="$WORK/catalogue"

die() { echo "ABORTED: $*" >&2; exit 1; }

CLANG="${CLANG:-clang}"
VCTOOLS="${VCTOOLS:-/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231}"
WINSDK="${WINSDK:-/c/Program Files (x86)/Windows Kits/10}"
SDKVER="${SDKVER:-10.0.26100.0}"

[ -x "$LIBRARIAN" ] || die "no librarian at $LIBRARIAN - cargo build --release first"
command -v "$CLANG" >/dev/null || die "no clang at $CLANG"

if [ -n "${CFLAGS_OVERRIDE:-}" ]; then
  # Another platform's toolchain, supplied whole. The MSVC checks below are
  # about this experiment's default toolchain rather than about the experiment,
  # so they do not apply. 023 established that C on Linux needs no determinism
  # flag, which is why an override is allowed to omit one.
  read -r -a CFLAGS <<< "$CFLAGS_OVERRIDE"
else
  [ -d "$VCTOOLS/include" ] || die "no MSVC headers at $VCTOOLS/include"
  # Experiment 008's flags exactly, so the object-byte ground truth transfers.
  CFLAGS=(--target=x86_64-pc-windows-msvc -std=c17 -O2
          -mno-incremental-linker-compatible
          -isystem "$VCTOOLS/include"
          -isystem "$WINSDK/Include/$SDKVER/ucrt"
          -isystem "$WINSDK/Include/$SDKVER/um"
          -isystem "$WINSDK/Include/$SDKVER/shared")
fi

echo "toolchain: $("$CLANG" --version | head -1)"
echo "flags:     ${CFLAGS[*]}"
echo "schemes:   closure and preprocessed (009), declarations (new)"
echo

# A run lock, because this experiment clears $WORK and then measures inside it.
#
# Two concurrent runs sharing one $WORK is not a theory: it happened while 024
# was being written. The second run's `rm -rf` deleted the first's tree
# mid-flight, the key lookups came back empty, and bash reported
# `syntax error near unexpected token ')'` from an arithmetic expression whose
# array subscript had become the empty string. Nothing in that message points
# at a collision, and the run had already printed two thirds of a plausible
# table before it died.
#
# 018 recorded the same defect - "my probe raced itself" - and 019 and 020 were
# given locks because of it. This one was not, and the lesson had to be learned
# twice.
LOCK="$WORK/run.lock"
if [ -e "$LOCK" ]; then
  die "$LOCK exists: another run of this experiment is using $WORK, or one was \
killed. Remove it, or set WORK to a directory of your own."
fi
rm -rf "$WORK" || die "cannot clear $WORK"
mkdir -p "$WORK" || die "cannot create $WORK"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT
mkdir -p "$CAT" || die "cannot create $WORK"

SCHEMES=(closure preprocessed declarations)

# keys <tree> [--fresh] <source...>  ->  "<unit> <scheme> <identity>" lines
#
# A declaration-level key is now remembered against a cheap fingerprint of the
# bytes it came from, so asking twice normally asks the compiler once. --fresh
# bypasses that, which the stability gate needs: a cache agreeing with itself is
# not evidence that a derivation is deterministic.
keys() {
  local tree="$1"; shift
  local fresh=""
  if [ "${1:-}" = "--fresh" ]; then fresh="--fresh"; shift; fi
  (
    cd "$tree" || exit 1
    "$LIBRARIAN" unit "$@" --catalogue "$CAT" \
      -- "$CLANG" "${CFLAGS[@]}" -Iinclude | awk 'NR > 1 { print $1, $2, $3 }'
    # The declarations scheme prints a different shape - a key plus the
    # declarations it cites - so it is asked for separately and reshaped here.
    "$LIBRARIAN" unit --scheme declarations --root . $fresh "$@" --catalogue "$CAT" \
      -- "$CLANG" "${CFLAGS[@]}" -Iinclude \
      | awk '$1 ~ /\.c$/ { print $1, "declarations", $2 }'
  )
}

object_hash() { sha256sum "$1" | cut -c1-12; }

classify() {   # <object moved> <key moved>
  if [ "$1" = "$2" ]; then echo correct
  elif [ "$1" = no ]; then echo wasted
  else echo WRONG
  fi
}

# ===================================================================== medium

MEDIUM_UNITS=(area perim scale name main)
SOURCES=(src/area.c src/perim.c src/scale.c src/name.c src/main.c)
PATTERNS=(01-header-comment 02-header-reorder 03-header-new-decl
          04-inline-same-result 05-inline-new-result 06-decl-changed
          07-struct-layout 08-macro-value 09-c-body)

stage_medium() {
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t/obj" || return 1
  cp -r "$C/medium/include" "$C/medium/src" "$t/" || return 1
  if [ -n "$v" ]; then cp -r "$C/medium/variants/$v/." "$t/" || return 1; fi
}

compile_medium() {
  local t="$1" f
  for f in "${MEDIUM_UNITS[@]}"; do
    "$CLANG" "${CFLAGS[@]}" -I"$t/include" -c "$t/src/$f.c" -o "$t/obj/$f.o" || return 1
  done
}

stage_medium "$WORK/base" || die "cannot stage medium"
compile_medium "$WORK/base" || die "the medium program did not compile"

# ---------------------------------------------------------------------- gate 0
#
# Our own extraction has to be deterministic before anything it says can be
# read, exactly as 008 required of the compiler. This gate was added after the
# first run of this experiment reported that two units moved for a change to a
# comment: a clang AST spells node identifiers as pointers, and one of the keys
# holding one was not on the omission list, so those two units' keys changed on
# every run. The pattern table showed it as a precision failure, which is a
# confusing way to learn that your own output is not stable.
echo "######## Gate 0: are our own keys stable between runs? ########"
echo
keys "$WORK/base" --fresh "${SOURCES[@]}" >"$WORK/stable-1.keys" || die "cannot compute keys"
keys "$WORK/base" --fresh "${SOURCES[@]}" >"$WORK/stable-2.keys" || die "cannot compute keys"
if cmp -s "$WORK/stable-1.keys" "$WORK/stable-2.keys"; then
  echo "  all three schemes: identical over two runs of the same tree"
else
  echo "  UNSTABLE - the same input produced different keys:"
  diff "$WORK/stable-1.keys" "$WORK/stable-2.keys" | sed 's/^/    /'
  die "an identity that moves on its own cannot measure anything"
fi
echo

echo "######## Gate 1: is a published declaration a property of its header? ########"
echo
# The tool exits non-zero if a declaration's identity depends on who read it.
( cd "$WORK/base" && "$LIBRARIAN" unit --scheme declarations --root . "${SOURCES[@]}" \
    --catalogue "$CAT" -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) \
  || die "the published surface is not a property of the header"
echo

keys "$WORK/base" "${SOURCES[@]}" >"$WORK/base.keys" || die "cannot compute baseline keys"
for s in "${SCHEMES[@]}"; do
  n=$(awk -v s="$s" '$2==s' "$WORK/base.keys" | wc -l)
  [ "$n" -eq 5 ] || die "expected 5 $s keys, got $n"
done

echo "######## Gate 2 and precision: five units, nine patterns ########"
echo
printf '  %-22s %-14s %-7s %-7s %-6s %s\n' \
       PATTERN SCHEME MOVED WASTED WRONG "WHO MOVED"
declare -A MOVED_TOTAL WASTED_TOTAL WRONG_TOTAL
for s in "${SCHEMES[@]}"; do MOVED_TOTAL[$s]=0; WASTED_TOTAL[$s]=0; WRONG_TOTAL[$s]=0; done
truth_total=0

for p in "${PATTERNS[@]}"; do
  t="$WORK/p-$p"
  stage_medium "$t" "$p" || die "cannot stage $p"
  compile_medium "$t" || die "$p does not compile"
  keys "$t" "${SOURCES[@]}" >"$t/keys" || die "cannot compute keys for $p"

  declare -A truth=()
  truth_here=0
  for f in "${MEDIUM_UNITS[@]}"; do
    if [ "$(object_hash "$t/obj/$f.o")" != "$(object_hash "$WORK/base/obj/$f.o")" ]; then
      truth[$f]=yes; truth_here=$((truth_here + 1))
    else
      truth[$f]=no
    fi
  done
  truth_total=$((truth_total + truth_here))

  for s in "${SCHEMES[@]}"; do
    moved=0; wasted=0; wrong=0; who=""
    for i in "${!MEDIUM_UNITS[@]}"; do
      f="${MEDIUM_UNITS[$i]}"; src="${SOURCES[$i]}"
      before="$(awk -v u="$src" -v s="$s" '$1==u && $2==s {print $3}' "$WORK/base.keys")"
      after="$(awk -v u="$src" -v s="$s" '$1==u && $2==s {print $3}' "$t/keys")"
      [ -n "$before" ] && [ -n "$after" ] || die "no $s key for $src in $p"
      if [ "$before" != "$after" ]; then mk=yes; moved=$((moved + 1)); who="$who $f"; else mk=no; fi
      case "$(classify "${truth[$f]}" "$mk")" in
        wasted) wasted=$((wasted + 1)) ;;
        WRONG)  wrong=$((wrong + 1)); echo "      WRONG: $s missed a real change in $f" ;;
      esac
    done
    MOVED_TOTAL[$s]=$(( MOVED_TOTAL[$s] + moved ))
    WASTED_TOTAL[$s]=$(( WASTED_TOTAL[$s] + wasted ))
    WRONG_TOTAL[$s]=$(( WRONG_TOTAL[$s] + wrong ))
    printf '  %-22s %-14s %-7s %-7s %-6s %s\n' \
           "$p" "$s" "$moved of 5" "$wasted" "$wrong" "${who# }"
  done
  printf '  %-22s %-14s %-7s\n' "$p" "(the compiler)" "$truth_here of 5"
done
echo
echo "  decisions                  45"
echo "  units the compiler moved   $truth_total"
for s in "${SCHEMES[@]}"; do
  printf '  %-14s moved %-5s wasted %-5s wrong %s\n' \
         "$s" "${MOVED_TOTAL[$s]}" "${WASTED_TOTAL[$s]}" "${WRONG_TOTAL[$s]}"
done
echo

# ====================================================================== large

echo "######## The same, over 49 units and one shared header ########"
echo
L="$WORK/large"
# `python` on Windows, where `python3` is a Store alias stub; `python3` on
# Ubuntu, where `python` does not exist at all. Defaulted rather than detected,
# so the Windows arm runs the command it always did.
"${PYTHON:-python}" "$C/large/generate.py" "$L/tree" >/dev/null \
  || die "the generator failed: ${PYTHON:-python} is not on PATH, or it is"
( cd "$L/tree" && sha256sum -c "$C/large/MANIFEST.sha256" --quiet ) \
  || die "the generated tree does not match its manifest"
echo "  generated tree verified against MANIFEST.sha256"

LARGE_SOURCES=()
for f in "$L/tree"/src/*.c; do LARGE_SOURCES+=("src/$(basename "$f")"); done
LARGE_UNITS=${#LARGE_SOURCES[@]}
LARGE_PATTERNS=(c1-comment c2-new-decl c3-struct-layout c4-macro-value c5-inline-body)

stage_large() {
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t/obj" || return 1
  cp -r "$L/tree/include" "$L/tree/src" "$t/" || return 1
  if [ -n "$v" ]; then cp -r "$L/tree/variants/$v/." "$t/" || return 1; fi
}

compile_large() {
  local t="$1" f
  for f in "$t"/src/*.c; do
    "$CLANG" "${CFLAGS[@]}" -I"$t/include" -c "$f" \
      -o "$t/obj/$(basename "${f%.c}").o" || return 1
  done
}

stage_large "$L/base" || die "cannot stage large"
compile_large "$L/base" || die "the large program did not compile"
keys "$L/base" "${LARGE_SOURCES[@]}" >"$L/base.keys" || die "cannot compute large baseline keys"
echo "  baseline: $LARGE_UNITS units, three schemes"
echo

printf '  %-18s %-14s %-11s %-8s %s\n' PATTERN SCHEME MOVED WASTED WRONG
for p in "${LARGE_PATTERNS[@]}"; do
  t="$L/$p"
  stage_large "$t" "$p" || die "cannot stage $p"
  compile_large "$t" || die "$p does not compile"
  keys "$t" "${LARGE_SOURCES[@]}" >"$t/keys" || die "cannot compute keys for $p"

  declare -A ltruth=()
  truth_here=0
  for o in "$t"/obj/*.o; do
    name="$(basename "${o%.o}")"
    if [ "$(object_hash "$o")" != "$(object_hash "$L/base/obj/$name.o")" ]; then
      ltruth[$name]=yes; truth_here=$((truth_here + 1))
    else
      ltruth[$name]=no
    fi
  done
  truth_total=$((truth_total + truth_here))

  for s in "${SCHEMES[@]}"; do
    moved=0; wasted=0; wrong=0
    for src in "${LARGE_SOURCES[@]}"; do
      name="$(basename "${src%.c}")"
      before="$(awk -v u="$src" -v s="$s" '$1==u && $2==s {print $3}' "$L/base.keys")"
      after="$(awk -v u="$src" -v s="$s" '$1==u && $2==s {print $3}' "$t/keys")"
      [ -n "$before" ] && [ -n "$after" ] || die "no $s key for $src in $p"
      if [ "$before" != "$after" ]; then mk=yes; moved=$((moved + 1)); else mk=no; fi
      case "$(classify "${ltruth[$name]}" "$mk")" in
        wasted) wasted=$((wasted + 1)) ;;
        WRONG)  wrong=$((wrong + 1)); echo "      WRONG: $s missed a real change in $name" ;;
      esac
    done
    MOVED_TOTAL[$s]=$(( MOVED_TOTAL[$s] + moved ))
    WASTED_TOTAL[$s]=$(( WASTED_TOTAL[$s] + wasted ))
    WRONG_TOTAL[$s]=$(( WRONG_TOTAL[$s] + wrong ))
    printf '  %-18s %-14s %-11s %-8s %s\n' \
           "$p" "$s" "$moved of $LARGE_UNITS" "$wasted" "$wrong"
  done
  printf '  %-18s %-14s %-11s\n' "$p" "(the compiler)" "$truth_here of $LARGE_UNITS"
done
echo

# ================================================= what extraction costs

echo "######## What interface extraction costs ########"
echo
echo "  --- medium, 5 units ---"
( cd "$WORK/base" && "$LIBRARIAN" unit --scheme declarations --cost --runs 5 --root . \
    "${SOURCES[@]}" -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) | sed 's/^/  /' \
  || die "the cost measurement failed"
echo
# medium's figure is dominated by its one unit that includes stdio.h, whose AST
# arrives as 12 MB of JSON. large has 48 units that include nothing from the
# SDK, so its figure is the one to read for a unit of ordinary header weight.
echo "  --- large, $LARGE_UNITS units ---"
( cd "$L/base" && "$LIBRARIAN" unit --scheme declarations --cost --runs 3 --root . \
    "${LARGE_SOURCES[@]}" -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) >"$WORK/large-cost.txt" \
  || die "the cost measurement failed on large"
tail -8 "$WORK/large-cost.txt" | sed 's/^/  /'
echo

# ===================================================================== verdict

total=$(( 45 + ${#LARGE_PATTERNS[@]} * LARGE_UNITS ))
echo "######## Result: the second kill criterion ########"
echo "  decisions over both sizes  $total"
echo "  units the compiler moved   $truth_total"
for s in "${SCHEMES[@]}"; do
  printf '  %-14s moved %-5s wasted %-5s WRONG %s\n' \
         "$s" "${MOVED_TOTAL[$s]}" "${WASTED_TOTAL[$s]}" "${WRONG_TOTAL[$s]}"
done
echo

wrong_any=0
for s in "${SCHEMES[@]}"; do wrong_any=$(( wrong_any + WRONG_TOTAL[$s] )); done
if [ "$wrong_any" -ne 0 ]; then
  echo "  verdict  FAIL - a scheme missed a real change. That is principle 7's silent"
  echo "           failure and it disqualifies the scheme whatever it saves."
  exit 1
fi

# The criterion is about whether extraction HOLDS, so the test is whether the
# declaration-level scheme reaches the compiler's own answer - not whether it is
# merely better than the alternatives.
decl_wasted=${WASTED_TOTAL[declarations]}
pre_wasted=${WASTED_TOTAL[preprocessed]}
if [ "$decl_wasted" -ge "$pre_wasted" ]; then
  echo "  verdict  FAIL - declaration-level identity is no more precise than hashing"
  echo "           the preprocessed text, so extraction bought nothing."
  exit 1
fi
echo "  criterion 2: interface extraction does not hold for native code"
echo "     DOES NOT FIRE for C. What dependents can see is separable from what they"
echo "     cannot, with confidence: $decl_wasted wasted rebuilds against $pre_wasted for reading the"
echo "     whole input, zero missed changes, a published surface that does not depend"
echo "     on who read it, and our own keys stable between runs."
echo
# Reporting only the criterion this item was aimed at would be reporting the
# half that passed. Principle 9 is measured above and it does not pass for C in
# this implementation, so it is stated here in the same breath and in the same
# words the project uses everywhere else.
echo "  criterion 3: the bookkeeping costs more than it saves"
echo "     Deriving a key costs about as much as compiling the unit - 87% on units of"
echo "     ordinary header weight, 116% on the Collection's five - so a scheme that"
echo "     derives every key on every build cannot pay. No implementation trick makes"
echo "     asking the compiler cheap: parsing alone is most of a compile at this size."
echo "     So the key is remembered against a cheap fingerprint of the bytes it came"
echo "     from, and the compiler is asked only when those bytes move. The steady"
echo "     state is 0.2% of a compile, which is the figure C# is measured on."
echo "     What that is worth per scenario is experiment 011."
echo
echo "So: the mechanism exists, it is precise, and deriving it is expensive enough"
echo "that WHEN it is derived matters as much as what it computes."
echo
echo "What is NOT shown: real history, C++ templates, conditional compilation,"
echo "command-line macros, and any implementation that does not serialise an AST."
