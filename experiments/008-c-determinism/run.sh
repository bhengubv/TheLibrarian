#!/usr/bin/env bash
#
# Experiment 008 - the determinism gate for C, and the ground truth for C's
# change patterns.
#
# Plan 2 item D asks whether a native toolchain reproduces its output byte for
# byte, because without that, identity has nothing to key on. Item A asks which
# units a header change genuinely affects. The two belong in one harness: the
# second question is only answerable because the first one passes. "These two
# object files differ" means nothing until "the same input gives the same
# object file" has been established.
#
# Nothing here modifies a build environment. Every path the compiler needs is
# declared on its command line - no developer prompt, no vcvarsall, no INCLUDE
# or LIB, nothing set for any process but the compiler's own. That is not
# fastidiousness: a toolchain configured by ambient state is a toolchain whose
# identity we cannot write down.
#
# Rules carried from 003, 005 and 006, each learned by getting it wrong:
#   - Every command's exit status is checked. Looking for an output file
#     instead is how 003 reported a PASS for an input that never compiled.
#   - A control is proved before it is trusted.
#   - A measurement never shares state with its own setup.
#
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
C="$ROOT/collection/c"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-008}"

die() { echo "ABORTED: $*" >&2; exit 1; }

# ------------------------------------------------------------- the toolchain
#
# clang 21.1.6, as shipped with the Swift toolchain already on this host. The
# same binary whose Swift front end passed the determinism gate in 005, so C's
# answer is comparable rather than a different vendor's.
#
# Chosen over the two alternatives for reasons worth recording:
#   - MSVC cl.exe needs a developer environment, which means environment
#     variables. A build whose inputs include ambient state cannot be keyed.
#   - The Android NDK's clang is self-contained and needs nothing declared, but
#     its output cannot be executed on the measurement host, so the "does the
#     restored artifact actually run" check from 006 would have to become "does
#     a device say so". That dependency belongs to a later item, not this one.
#
CLANG="${CLANG:-clang}"
VCTOOLS="${VCTOOLS:-/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231}"
WINSDK="${WINSDK:-/c/Program Files (x86)/Windows Kits/10}"
SDKVER="${SDKVER:-10.0.26100.0}"

command -v "$CLANG" >/dev/null || die "no clang on PATH"
[ -d "$VCTOOLS/include" ] || die "no MSVC headers at $VCTOOLS/include"
[ -d "$WINSDK/Include/$SDKVER" ] || die "no Windows SDK $SDKVER at $WINSDK"

# -mno-incremental-linker-compatible is the whole determinism story for C on
# this target, and the gate below shows why rather than asserting it.
CFLAGS=(--target=x86_64-pc-windows-msvc -std=c17 -O2
        -mno-incremental-linker-compatible
        -isystem "$VCTOOLS/include"
        -isystem "$WINSDK/Include/$SDKVER/ucrt"
        -isystem "$WINSDK/Include/$SDKVER/um"
        -isystem "$WINSDK/Include/$SDKVER/shared")
LDFLAGS=(-L "$VCTOOLS/lib/x64"
         -L "$WINSDK/Lib/$SDKVER/ucrt/x64"
         -L "$WINSDK/Lib/$SDKVER/um/x64"
         -fuse-ld=lld)

cc() { "$CLANG" "${CFLAGS[@]}" "$@"; }
hash_of() { sha256sum "$1" | cut -c1-12; }
now_ms() { date +%s%N | cut -c1-13; }

echo "toolchain: $("$CLANG" --version | head -1)"
echo "target:    x86_64-pc-windows-msvc"
echo "msvc:      $(basename "$VCTOOLS")"
echo "winsdk:    $SDKVER"
echo "flags:     -std=c17 -O2 -mno-incremental-linker-compatible"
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

# ====================================================================== small
#
# The floor. One unit, no headers of our own, nothing to propagate anywhere.
# If this does not reproduce, nothing below it means anything.

echo "######## Gate 1: does the same input give the same bytes? ########"
echo
mkdir -p "$WORK/small"
cp "$C/small/main.c" "$WORK/small/" || die "no small program"
(
  cd "$WORK/small" || exit 1
  cc -c main.c -o a.o || exit 1
  cc -c main.c -o b.o || exit 1
  cc "${LDFLAGS[@]}" a.o -o a.exe || exit 1
  cc "${LDFLAGS[@]}" b.o -o b.exe || exit 1
) || die "the small program did not compile"

sa="$(hash_of "$WORK/small/a.o")"; sb="$(hash_of "$WORK/small/b.o")"
ea="$(hash_of "$WORK/small/a.exe")"; eb="$(hash_of "$WORK/small/b.exe")"
printf '  small  object  %s  %s  %s\n' "$sa" "$sb" \
  "$([ "$sa" = "$sb" ] && echo identical || echo DIFFER)"
printf '  small  binary  %s  %s  %s\n' "$ea" "$eb" \
  "$([ "$ea" = "$eb" ] && echo identical || echo DIFFER)"
"$WORK/small/a.exe" >"$WORK/small/out.txt" 2>&1 || die "the small program does not run"
echo "  small  runs    $(cat "$WORK/small/out.txt")"
echo

# ------------------------------------------- the defect the flag is there for
#
# Without -mno-incremental-linker-compatible, clang writes a wall clock into
# the COFF header's TimeDateStamp field for MSVC's incremental linker. Two
# compilations in the same second agree and two a second apart do not, so a
# naive gate passes most of the time and fails at random - precisely the shape
# of failure experiment 003 produced, where a lucky run was read as a result.
#
# Shown here by decoding the field rather than by compiling twice and waiting,
# because a demonstration that depends on timing is the same mistake again.

echo "  --- why that flag is in the command line ---"
UNFLAGGED=()
for f in "${CFLAGS[@]}"; do
  [ "$f" = "-mno-incremental-linker-compatible" ] || UNFLAGGED+=("$f")
done
(
  cd "$WORK/small" || exit 1
  "$CLANG" "${UNFLAGGED[@]}" -c main.c -o stamped.o
) || die "the unflagged compile failed"
stamp="$(od -A n -t u4 -N 4 -j 4 "$WORK/small/stamped.o" | tr -d ' ')"
wall="$(date +%s)"
printf '  COFF TimeDateStamp without the flag  %s  (%s UTC)\n' \
       "$stamp" "$(date -u -d "@$stamp" '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo '?')"
printf '  wall clock at this moment            %s\n' "$wall"
if [ "$wall" -gt "$stamp" ]; then drift=$((wall - stamp)); else drift=$((stamp - wall)); fi
if [ "$drift" -le 5 ]; then
  echo "  that field is a clock, not content. Within ${drift}s of now."
else
  echo "  NOTE: the field is ${drift}s from now - it may not be a clock here."
fi
printf '  with the flag                        %s\n' \
  "$(od -A n -t u4 -N 4 -j 4 "$WORK/small/a.o" | tr -d ' ')"
echo

# ===================================================================== medium
#
# Five units over two shared headers, and the change patterns.

MEDIUM_UNITS=(area perim scale name main)

build_medium() {           # build_medium <tree>  -> objects into <tree>/obj
  local t="$1" f
  for f in "${MEDIUM_UNITS[@]}"; do
    cc -I"$t/include" -c "$t/src/$f.c" -o "$t/obj/$f.o" || return 1
  done
  cc "${LDFLAGS[@]}" "$t"/obj/*.o -o "$t/shape.exe" || return 1
}

fresh_medium() {           # fresh_medium <tree> [variant]
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t/obj" || return 1
  cp -r "$C/medium/include" "$C/medium/src" "$t/" || return 1
  if [ -n "$v" ]; then
    cp -r "$C/medium/variants/$v/." "$t/" || return 1
  fi
}

echo "######## Gate 1 (continued): five units and a link ########"
echo
fresh_medium "$WORK/m1" || die "cannot stage medium"
fresh_medium "$WORK/m2" || die "cannot stage medium"
build_medium "$WORK/m1" || die "the medium program did not compile"
build_medium "$WORK/m2" || die "the medium program did not compile on the second run"

gate=PASS
for f in "${MEDIUM_UNITS[@]}"; do
  h1="$(hash_of "$WORK/m1/obj/$f.o")"; h2="$(hash_of "$WORK/m2/obj/$f.o")"
  if [ "$h1" = "$h2" ]; then v=identical; else v=DIFFER; gate=FAIL; fi
  printf '  %-6s %s  %s  %s\n' "$f" "$h1" "$h2" "$v"
done
l1="$(hash_of "$WORK/m1/shape.exe")"; l2="$(hash_of "$WORK/m2/shape.exe")"
if [ "$l1" = "$l2" ]; then v=identical; else v=DIFFER; gate=FAIL; fi
printf '  %-6s %s  %s  %s\n' "link" "$l1" "$l2" "$v"
"$WORK/m1/shape.exe" >"$WORK/m1/out.txt" 2>&1 || die "the medium program does not run"
BASE_OUT="$(cat "$WORK/m1/out.txt")"
echo "  runs   $BASE_OUT"
echo
echo "  determinism gate: $gate"
echo
[ "$gate" = PASS ] || die "without determinism the change patterns below mean nothing"

# ------------------------------------------------------------ the patterns
#
# The ground truth is not a table anyone wrote down. A unit genuinely needs
# rebuilding if and only if its object file would differ, and with the gate
# above passing, that is a fact we can read off the disk.
#
# The expectation below is carried as a control, in the manner of 006. A
# disagreement between what was expected and what was measured is a finding,
# and the measurement wins. It won twice on the first run, and both times the
# expectation had quietly assumed that a change to the source implies a change
# to the object. It does not:
#
#   - 04 rewrites a static inline body to code the optimiser cannot tell apart,
#     and no caller moves. The row is kept, because "a body change nobody has
#     to rebuild for" is a real case and a useful floor; 05 is the one that
#     exercises "only the callers".
#   - 07 swaps two struct fields, and main does not move - it builds the struct
#     positionally and never names a field, so its bytes are unchanged. A
#     layout change does not reach a unit that only constructs.

declare -A EXPECTED=(
  [01-header-comment]=""
  [02-header-reorder]=""
  [03-header-new-decl]=""
  [04-inline-same-result]=""
  [05-inline-new-result]="scale"
  [06-decl-changed]="main perim"
  [07-struct-layout]="area perim"
  [08-macro-value]="area scale"
  [09-c-body]="area"
)
PATTERNS=(01-header-comment 02-header-reorder 03-header-new-decl
          04-inline-same-result 05-inline-new-result 06-decl-changed
          07-struct-layout 08-macro-value 09-c-body)

echo "######## The change patterns, measured ########"
echo
printf '  %-22s %-7s %-24s %s\n' CHANGE CHANGED "UNITS WHOSE OBJECT MOVED" CONTROL
disagreements=0
total_moved=0
for p in "${PATTERNS[@]}"; do
  t="$WORK/p-$p"
  fresh_medium "$t" "$p" || die "cannot stage $p"
  build_medium "$t" || die "$p does not compile - it cannot serve as a pattern"
  moved=""
  for f in "${MEDIUM_UNITS[@]}"; do
    if [ "$(hash_of "$t/obj/$f.o")" != "$(hash_of "$WORK/m1/obj/$f.o")" ]; then
      moved="$moved $f"
    fi
  done
  # Sorted, so that comparing against the control compares sets and not the
  # order this loop happens to visit units in.
  moved="$(printf '%s\n' $moved | sort | tr '\n' ' ')"
  moved="$(echo $moved)"
  n=$(printf '%s' "$moved" | wc -w)
  total_moved=$((total_moved + n))
  want="${EXPECTED[$p]}"
  if [ "$moved" = "$want" ]; then
    control=agrees
  else
    control="DISAGREES - expected '${want:-none}'"
    disagreements=$((disagreements + 1))
  fi
  printf '  %-22s %-7s %-24s %s\n' "$p" "$n of 5" "${moved:-none}" "$control"
  # Every pattern's program is executed, not merely linked. A pattern that
  # produces a binary nobody ran is a pattern nobody checked.
  if ! "$t/shape.exe" >"$t/out.txt" 2>&1; then
    echo "      the program built from $p does not run"
    disagreements=$((disagreements + 1))
  elif [ "$(cat "$t/out.txt")" != "$BASE_OUT" ]; then
    echo "      output changed: $(cat "$t/out.txt")"
  fi
done
echo

n=${#PATTERNS[@]}
echo "  patterns                       $n"
echo "  units rebuilt today            $((n * 5))   (every unit that includes the header)"
echo "  units that actually move       $total_moved"
echo "  disagreements with the control $disagreements"
echo

# ====================================================================== large
#
# 49 units over one shared header. medium can say which units a header change
# affects; it cannot say what the difference costs, because five compiles is
# five compiles. This can.

echo "######## What it costs: 49 units over one header ########"
echo
L="$WORK/large"
python "$C/large/generate.py" "$L/tree" >/dev/null || die "the generator failed"
( cd "$L/tree" && sha256sum -c "$C/large/MANIFEST.sha256" --quiet ) \
  || die "the generated tree does not match its manifest - it is not frozen"
echo "  generated tree verified against MANIFEST.sha256"

stage_large() {            # stage_large <tree> [variant]
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t/obj" || return 1
  cp -r "$L/tree/include" "$L/tree/src" "$t/" || return 1
  if [ -n "$v" ]; then
    cp -r "$L/tree/variants/$v/." "$t/" || return 1
  fi
}

build_large() {            # build_large <tree> -> echoes the milliseconds taken
  local t="$1" f start end
  start="$(now_ms)"
  for f in "$t"/src/*.c; do
    cc -I"$t/include" -c "$f" -o "$t/obj/$(basename "${f%.c}").o" || return 1
  done
  cc "${LDFLAGS[@]}" "$t"/obj/*.o -o "$t/large.exe" || return 1
  end="$(now_ms)"
  echo $((end - start))
}

stage_large "$L/base" || die "cannot stage large"
UNIT_COUNT=$(ls "$L/base"/src/*.c | wc -l)

# Three timed builds, not one. Experiment 007 measured this host's compile
# spread at 47% and 131% of its median, so a single figure here would be an
# indication dressed as a measurement - which is exactly what BENCHMARKING.md's
# second gate exists to stop, and what every number in Plan 1 was guilty of.
RUNS=3
times=()
for i in $(seq "$RUNS"); do
  stage_large "$L/base" || die "cannot stage large"
  ms="$(build_large "$L/base")" || die "the large program did not compile"
  times+=("$ms")
done
"$L/base/large.exe" >"$L/base/out.txt" 2>&1 || die "the large program does not run"
sorted=($(printf '%s\n' "${times[@]}" | sort -n))
FULL_MS="${sorted[1]}"
printf '  %s units, %s builds   min/med/max %s / %s / %s ms   (%s)\n' \
       "$UNIT_COUNT" "$RUNS" "${sorted[0]}" "$FULL_MS" "${sorted[2]}" \
       "$(cat "$L/base/out.txt")"
spread=$(( (sorted[2] - sorted[0]) * 100 / FULL_MS ))
echo "  spread ${spread}% of the median; the median is used below"
echo

declare -A LARGE_EXPECTED=(
  [c1-comment]=0
  [c2-new-decl]=0
  [c3-struct-layout]=8
  [c4-macro-value]=8
  [c5-inline-body]=4
)
LARGE_PATTERNS=(c1-comment c2-new-decl c3-struct-layout c4-macro-value c5-inline-body)

printf '  %-18s %-12s %-12s %-10s %s\n' CHANGE MOVED TODAY AVOIDABLE CONTROL
for p in "${LARGE_PATTERNS[@]}"; do
  t="$L/$p"
  stage_large "$t" "$p" || die "cannot stage $p"
  build_large "$t" >/dev/null || die "$p does not compile"
  moved=0
  for o in "$t"/obj/*.o; do
    b="$L/base/obj/$(basename "$o")"
    [ -f "$b" ] || die "no baseline object for $(basename "$o")"
    if [ "$(hash_of "$o")" != "$(hash_of "$b")" ]; then moved=$((moved + 1)); fi
  done
  want="${LARGE_EXPECTED[$p]}"
  if [ "$moved" -eq "$want" ]; then
    control=agrees
  else
    control="DISAGREES - expected $want"
    disagreements=$((disagreements + 1))
  fi
  saved=$(( (UNIT_COUNT - moved) * FULL_MS / UNIT_COUNT ))
  printf '  %-18s %-12s %-12s %-10s %s\n' \
         "$p" "$moved of $UNIT_COUNT" "$UNIT_COUNT of $UNIT_COUNT" "~${saved} ms" "$control"
  if ! "$t/large.exe" >"$t/out.txt" 2>&1; then
    echo "      the program built from $p does not run"
    disagreements=$((disagreements + 1))
  fi
done
echo

# ===================================================================== verdict

echo "######## Result ########"
echo "  determinism gate (C, clang, this target)   $gate"
echo "  disagreements with the written control     $disagreements"
if [ "$gate" != PASS ] || [ "$disagreements" -ne 0 ]; then
  echo "  verdict                                    FAIL"
  exit 1
fi
echo "  verdict                                    PASS"
echo
echo "The gate holds and the ground truth is on disk. What is NOT shown here is"
echo "any mechanism that reads it: nothing in this experiment infers which units"
echo "to skip. It establishes the number such a mechanism would have to reach."
