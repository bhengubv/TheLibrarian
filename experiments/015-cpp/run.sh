#!/usr/bin/env bash
#
# Experiment 015 - C++ measured. Plan 3 item D.
#
# VERDICT-2 answered C++ on paper and said so: it concluded that the mechanism
# transfers without widening, and that the ceiling is lower than C's because
# more of C++'s implementation is genuinely part of its interface - templates,
# inline and constexpr bodies, and private data members, since `private`
# controls name lookup rather than object layout.
#
# That is reasoning. This turns it into a result, by asking C++ the same
# questions C was asked, in the same order:
#
#   - Determinism. Does the compiler reproduce its output byte for byte? C++
#     adds sources C has none of - vague linkage, where the same entity is
#     emitted into several objects.
#   - The published surface. Is a declaration's identity a property of the
#     HEADER rather than of whichever unit the compiler was asked about? This
#     is the gate C++ failed outright, four times, and RESULT.md explains why.
#   - Our own keys. Are they stable between two runs of the same input?
#   - Only then precision, against object bytes.
#
# The gates are named rather than numbered here on purpose. BENCHMARKING.md
# calls determinism gate 1, and experiment 010 calls the published-surface
# check gate 1, so a number in this file would mean one thing to a reader of
# that document and another to a reader of that experiment.
#
# Two predictions are carried as a control, written in VERDICT-2 before any C++
# was measured. Where the control and the measurement disagree, the measurement
# wins and the disagreement is the finding.
#
# Nothing here modifies a build environment. Every path the compiler needs is
# declared on its command line. Nothing writes to the repository.
#
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
CPP="$ROOT/collection/cpp"
LIBRARIAN="$ROOT/target/release/librarian.exe"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-015}"
CAT="$WORK/catalogue"

die() { echo "ABORTED: $*" >&2; exit 1; }

CLANG="${CLANG:-clang}"
VCTOOLS="${VCTOOLS:-/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231}"
WINSDK="${WINSDK:-/c/Program Files (x86)/Windows Kits/10}"
SDKVER="${SDKVER:-10.0.26100.0}"

[ -x "$LIBRARIAN" ] || die "no librarian at $LIBRARIAN - cargo build --release first"
command -v "$CLANG" >/dev/null || die "no clang on PATH"
[ -d "$VCTOOLS/include" ] || die "no MSVC headers at $VCTOOLS/include"
[ -d "$WINSDK/Include/$SDKVER" ] || die "no Windows SDK $SDKVER at $WINSDK"

# -mno-incremental-linker-compatible is carried from experiment 008, where the
# COFF TimeDateStamp was shown to be a wall clock by decoding the field. It is
# a property of the object writer rather than of the language, so it is needed
# here for the same reason and is not re-derived; the gate below checks that it
# worked rather than assuming it.
#
# -std=c++20 and -O2. The MSVC C++ headers are needed as well as the SDK's C
# ones, which is the extra -isystem compared with 008.
CXXFLAGS=(--target=x86_64-pc-windows-msvc -std=c++20 -O2
          -mno-incremental-linker-compatible
          -isystem "$VCTOOLS/include"
          -isystem "$WINSDK/Include/$SDKVER/ucrt"
          -isystem "$WINSDK/Include/$SDKVER/um"
          -isystem "$WINSDK/Include/$SDKVER/shared")
LDFLAGS=(-L "$VCTOOLS/lib/x64"
         -L "$WINSDK/Lib/$SDKVER/ucrt/x64"
         -L "$WINSDK/Lib/$SDKVER/um/x64"
         -fuse-ld=lld)

cxx() { "$CLANG" "${CXXFLAGS[@]}" "$@"; }
hash_of() { sha256sum "$1" | cut -c1-12; }

echo "toolchain: $("$CLANG" --version | head -1)"
echo "target:    x86_64-pc-windows-msvc"
echo "msvc:      $(basename "$VCTOOLS")"
echo "winsdk:    $SDKVER"
echo "flags:     -std=c++20 -O2 -mno-incremental-linker-compatible"
echo "schemes:   closure, preprocessed, declarations"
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

# ====================================================================== small
#
# The floor. One unit, no project headers.

echo "######## Determinism: does the same input give the same bytes? ########"
echo
mkdir -p "$WORK/small"
cp "$CPP/small/main.cpp" "$WORK/small/" || die "no small program"
(
  cd "$WORK/small" || exit 1
  cxx -c main.cpp -o a.o || exit 1
  cxx -c main.cpp -o b.o || exit 1
  cxx "${LDFLAGS[@]}" a.o -o a.exe || exit 1
  cxx "${LDFLAGS[@]}" b.o -o b.exe || exit 1
) || die "the small C++ program did not compile or link"

gate=PASS
sa="$(hash_of "$WORK/small/a.o")"; sb="$(hash_of "$WORK/small/b.o")"
ea="$(hash_of "$WORK/small/a.exe")"; eb="$(hash_of "$WORK/small/b.exe")"
if [ "$sa" = "$sb" ]; then v=identical; else v=DIFFER; gate=FAIL; fi
printf '  small  object  %s  %s  %s\n' "$sa" "$sb" "$v"
if [ "$ea" = "$eb" ]; then v=identical; else v=DIFFER; gate=FAIL; fi
printf '  small  binary  %s  %s  %s\n' "$ea" "$eb" "$v"
"$WORK/small/a.exe" >"$WORK/small/out.txt" 2>&1 || die "the small program does not run"
echo "  small  runs    $(cat "$WORK/small/out.txt")"
printf '  COFF TimeDateStamp with the flag  %s   (008 decoded this field and found a clock)\n' \
  "$(od -A n -t u4 -N 4 -j 4 "$WORK/small/a.o" | tr -d ' ')"
echo

# ===================================================================== medium
#
# Five units over two project headers, and the C++ change patterns.

UNITS=(area perim scale name main)
SOURCES=(src/area.cpp src/perim.cpp src/scale.cpp src/name.cpp src/main.cpp)
PATTERNS=(01-header-comment 02-header-reorder 03-new-decl 04-template-body
          05-private-member 06-overload-added 07-constexpr-body
          08-constant-value 09-inline-method-body 10-cpp-body
          11-virtual-added)

stage() {                  # stage <tree> [variant]
  local t="$1" v="${2:-}"
  rm -rf "$t"; mkdir -p "$t/obj" || return 1
  cp -r "$CPP/medium/include" "$CPP/medium/src" "$t/" || return 1
  if [ -n "$v" ]; then cp -r "$CPP/medium/variants/$v/." "$t/" || return 1; fi
}

compile() {                # compile <tree>
  local t="$1" f
  for f in "${UNITS[@]}"; do
    cxx -I"$t/include" -c "$t/src/$f.cpp" -o "$t/obj/$f.o" || return 1
  done
}

link_and_run() {           # link_and_run <tree>  -> echoes the program's output
  local t="$1"
  cxx "${LDFLAGS[@]}" "$t"/obj/*.o -o "$t/shape.exe" || return 1
  "$t/shape.exe" 2>&1
}

echo "######## Determinism, continued: five units, a link, and vague linkage ########"
echo
stage "$WORK/m1" || die "cannot stage medium"
stage "$WORK/m2" || die "cannot stage medium"
compile "$WORK/m1" || die "the medium C++ program did not compile"
compile "$WORK/m2" || die "the medium C++ program did not compile on the second run"

for f in "${UNITS[@]}"; do
  h1="$(hash_of "$WORK/m1/obj/$f.o")"; h2="$(hash_of "$WORK/m2/obj/$f.o")"
  if [ "$h1" = "$h2" ]; then v=identical; else v=DIFFER; gate=FAIL; fi
  printf '  %-6s %s  %s  %s\n' "$f" "$h1" "$h2" "$v"
done
BASE_OUT="$(link_and_run "$WORK/m1")" || die "the medium program does not link or run"
l1="$(hash_of "$WORK/m1/shape.exe")"
link_and_run "$WORK/m2" >/dev/null || die "the second tree does not link"
l2="$(hash_of "$WORK/m2/shape.exe")"
if [ "$l1" = "$l2" ]; then v=identical; else v=DIFFER; gate=FAIL; fi
printf '  %-6s %s  %s  %s\n' "link" "$l1" "$l2" "$v"
echo "  runs   $BASE_OUT"
echo

# The C++-specific risk, checked rather than asserted: under vague linkage the
# same entity is emitted into several objects and the linker keeps one. If the
# fixture does not actually produce that, the gate above cleared a question
# nobody asked - which is the failure mode experiment 003 shipped.
#
# Asked as "which symbols are defined in more than one object" rather than by
# naming a symbol, because the first version of this check named
# ??$twice@H@shape@@YAHH@Z and reported NOT EXERCISED: at -O2 the optimiser
# inlines a one-line template and emits no COMDAT at all. Naming the symbol
# meant the check could only answer about the construct I had guessed.
#
# @feat.00 is a COFF feature flag that every object carries. It is excluded by
# name, which is the one name this check is allowed to know.
echo "  --- is vague linkage actually exercised? ---"
# Resolved once and checked for real. -print-prog-name exits 0 and echoes a
# path whether or not anything is there, so trusting its status is how a check
# reports a pass on a host that has no tool.
NM="$("$CLANG" -print-prog-name=llvm-nm)"
if [ ! -x "$NM" ]; then
  echo "  NO MEASUREMENT - llvm-nm is not at $NM, so which objects define what was"
  echo "  not read. The byte comparison above still stands; what is unverified is"
  echo "  that it covered vague linkage at all."
  gate="PASS (vague linkage unverified)"
else
  for o in "$WORK/m1"/obj/*.o; do
    "$NM" --defined-only "$o" 2>/dev/null \
      | awk -v f="$(basename "$o")" '{ $1=""; print f, $0 }'
  done >"$WORK/defs.txt"
  awk '{ name=""; for (i=3; i<=NF; i++) name = name (i>3 ? " " : "") $i
         if (name == "@feat.00") next
         holders[name] = holders[name] " " $1; seen[name]++ }
       END { for (k in seen) if (seen[k] > 1) printf "  %-44s %s\n", substr(k, 1, 44), holders[k] }' \
      "$WORK/defs.txt" | sort >"$WORK/shared.txt"
  shared=$(grep -c "" "$WORK/shared.txt")
  if [ "$shared" -gt 0 ]; then
    head -6 "$WORK/shared.txt"
    [ "$shared" -gt 6 ] && echo "  ... and $((shared - 6)) more"
    echo "  $shared symbols are defined in more than one object, and every object"
    echo "  reproduced byte for byte above, so the gate covers vague linkage."
  else
    echo "  NOT EXERCISED - no symbol is defined in two objects. The gate above says"
    echo "  nothing about vague linkage, so it is not claimed."
    gate="PASS (vague linkage unverified)"
  fi
fi
echo
case "$gate" in
  PASS*) ;;
  *) die "without determinism the patterns below mean nothing" ;;
esac
echo "  determinism gate: $gate"
echo

# ------------------------------------------------------------- our own keys
#
# keys <tree> [--fresh] <source...>  ->  "<unit> <scheme> <identity>" lines

keys() {
  local tree="$1"; shift
  local fresh=""
  if [ "${1:-}" = "--fresh" ]; then fresh="--fresh"; shift; fi
  (
    cd "$tree" || exit 1
    "$LIBRARIAN" unit "$@" --catalogue "$CAT" \
      -- "$CLANG" "${CXXFLAGS[@]}" -Iinclude | awk 'NR > 1 { print $1, $2, $3 }'
    "$LIBRARIAN" unit --scheme declarations --root . $fresh "$@" --catalogue "$CAT" \
      -- "$CLANG" "${CXXFLAGS[@]}" -Iinclude \
      | awk '$1 ~ /\.cpp$/ { print $1, "declarations", $2 }'
  )
}

SCHEMES=(closure preprocessed declarations)

echo "######## The published surface: is a declaration a property of its header? ########"
echo
# The tool exits non-zero if a declaration's identity depends on who read it.
# This is the gate C++ failed on the first three runs, for three different
# reasons, and it is asked before the stability gate below only because
# `keys()` ignores the exit status of the commands in its pipeline: a
# consistency failure would otherwise print twice, in the middle of a gate
# that was passing, which is a confusing way to be told the truth.
( cd "$WORK/m1" && "$LIBRARIAN" unit --scheme declarations --root . --fresh "${SOURCES[@]}" \
    --catalogue "$CAT" -- "$CLANG" "${CXXFLAGS[@]}" -Iinclude ) \
  || die "the published surface is not a property of the header"
echo

echo "######## Our own keys: are they stable between runs? ########"
echo
keys "$WORK/m1" --fresh "${SOURCES[@]}" >"$WORK/stable-1.keys" || die "cannot compute keys"
keys "$WORK/m1" --fresh "${SOURCES[@]}" >"$WORK/stable-2.keys" || die "cannot compute keys"
if cmp -s "$WORK/stable-1.keys" "$WORK/stable-2.keys"; then
  echo "  all three schemes: identical over two runs of the same tree"
else
  echo "  UNSTABLE - the same input produced different keys:"
  diff "$WORK/stable-1.keys" "$WORK/stable-2.keys" | sed 's/^/    /'
  die "an identity that moves on its own cannot measure anything"
fi
echo

keys "$WORK/m1" "${SOURCES[@]}" >"$WORK/base.keys" || die "cannot compute baseline keys"
for s in "${SCHEMES[@]}"; do
  n=$(awk -v s="$s" '$2==s' "$WORK/base.keys" | wc -l)
  [ "$n" -eq 5 ] || die "expected 5 $s keys, got $n"
done

# ----------------------------------------------------------- the patterns
#
# The control, from collection/cpp/README.md. Two of these rows are
# VERDICT-2's written predictions.

declare -A EXPECTED=(
  [01-header-comment]=""
  [02-header-reorder]=""
  [03-new-decl]=""
  [04-template-body]="main perim"
  [05-private-member]="main"
  [06-overload-added]=""
  [07-constexpr-body]="scale"
  [08-constant-value]="scale"
  [09-inline-method-body]="area"
  [10-cpp-body]="perim"
  [11-virtual-added]="main perim"
)

classify() {   # <object moved> <key moved>
  if [ "$1" = "$2" ]; then echo correct
  elif [ "$1" = no ]; then echo wasted
  else echo WRONG
  fi
}

echo "######## The change patterns, measured against object bytes ########"
echo
printf '  %-22s %-7s %-22s %s\n' CHANGE CHANGED "UNITS WHOSE OBJECT MOVED" CONTROL
disagreements=0
truth_total=0
declare -A MOVED_TOTAL WASTED_TOTAL WRONG_TOTAL
for s in "${SCHEMES[@]}"; do MOVED_TOTAL[$s]=0; WASTED_TOTAL[$s]=0; WRONG_TOTAL[$s]=0; done

for p in "${PATTERNS[@]}"; do
  t="$WORK/p-$p"
  stage "$t" "$p" || die "cannot stage $p"
  compile "$t" || die "$p does not compile - it cannot serve as a pattern"
  keys "$t" "${SOURCES[@]}" >"$t/keys" || die "cannot compute keys for $p"

  declare -A truth=()
  moved=""
  truth_here=0
  for f in "${UNITS[@]}"; do
    if [ "$(hash_of "$t/obj/$f.o")" != "$(hash_of "$WORK/m1/obj/$f.o")" ]; then
      truth[$f]=yes; moved="$moved $f"; truth_here=$((truth_here + 1))
    else
      truth[$f]=no
    fi
  done
  truth_total=$((truth_total + truth_here))
  # Sorted, so comparing against the control compares sets rather than the
  # order this loop happens to visit units in.
  moved="$(echo $(printf '%s\n' $moved | sort))"
  want="${EXPECTED[$p]}"
  if [ "$moved" = "$want" ]; then
    control=agrees
  else
    control="DISAGREES - expected '${want:-none}'"
    disagreements=$((disagreements + 1))
  fi
  printf '  %-22s %-7s %-22s %s\n' "$p" "$truth_here of 5" "${moved:-none}" "$control"

  out="$(link_and_run "$t")"
  if [ -z "$out" ]; then
    echo "      the program built from $p does not link or run"
    disagreements=$((disagreements + 1))
  elif [ "$out" != "$BASE_OUT" ]; then
    echo "      output changed: $out"
  fi

  for s in "${SCHEMES[@]}"; do
    km=0; wasted=0; wrong=0; who=""
    for i in "${!UNITS[@]}"; do
      f="${UNITS[$i]}"; src="${SOURCES[$i]}"
      before="$(awk -v u="$src" -v s="$s" '$1==u && $2==s {print $3}' "$WORK/base.keys")"
      after="$(awk -v u="$src" -v s="$s" '$1==u && $2==s {print $3}' "$t/keys")"
      [ -n "$before" ] && [ -n "$after" ] || die "no $s key for $src in $p"
      if [ "$before" != "$after" ]; then mk=yes; km=$((km + 1)); who="$who $f"; else mk=no; fi
      case "$(classify "${truth[$f]}" "$mk")" in
        wasted) wasted=$((wasted + 1)) ;;
        WRONG)  wrong=$((wrong + 1)); echo "      WRONG: $s missed a real change in $f" ;;
      esac
    done
    MOVED_TOTAL[$s]=$(( MOVED_TOTAL[$s] + km ))
    WASTED_TOTAL[$s]=$(( WASTED_TOTAL[$s] + wasted ))
    WRONG_TOTAL[$s]=$(( WRONG_TOTAL[$s] + wrong ))
    printf '      %-18s %-7s wasted %-3s wrong %-3s %s\n' \
           "$s" "$km of 5" "$wasted" "$wrong" "${who# }"
  done
done
echo

DECISIONS=$(( ${#PATTERNS[@]} * 5 ))
echo "  patterns                       ${#PATTERNS[@]}"
echo "  decisions per scheme           $DECISIONS"
echo "  units rebuilt today            $DECISIONS   (every unit that includes the header)"
echo "  units the compiler moved       $truth_total"
echo "  disagreements with the control $disagreements"
for s in "${SCHEMES[@]}"; do
  printf '  %-14s moved %-5s wasted %-5s wrong %s\n' \
         "$s" "${MOVED_TOTAL[$s]}" "${WASTED_TOTAL[$s]}" "${WRONG_TOTAL[$s]}"
done
echo

# ================================================= what extraction costs

echo "######## What interface extraction costs, in C++ ########"
echo
( cd "$WORK/m1" && "$LIBRARIAN" unit --scheme declarations --cost --runs 3 --root . \
    "${SOURCES[@]}" -- "$CLANG" "${CXXFLAGS[@]}" -Iinclude ) | sed 's/^/  /' \
  || die "the cost measurement failed"
echo
echo "  Read the per-unit rows, not the total: main.cpp includes <cstdio>, whose AST"
echo "  arrives as megabytes of JSON, and there is no large C++ fixture to average it"
echo "  out. A cost-at-scale claim for C++ is not made here."
echo

# ===================================================================== verdict

echo "######## Result: C++ measured ########"
echo "  determinism (C++, clang, this target)  $gate"
echo "  disagreements with the written control      $disagreements"
for s in "${SCHEMES[@]}"; do
  printf '  %-14s moved %-5s wasted %-5s WRONG %s\n' \
         "$s" "${MOVED_TOTAL[$s]}" "${WASTED_TOTAL[$s]}" "${WRONG_TOTAL[$s]}"
done
echo

wrong_any=0
for s in "${SCHEMES[@]}"; do wrong_any=$(( wrong_any + WRONG_TOTAL[$s] )); done
if [ "$wrong_any" -ne 0 ]; then
  echo "  verdict  FAIL - a scheme missed a real change in C++. That is principle 7's"
  echo "           silent failure and it disqualifies the scheme whatever it saves."
  exit 1
fi
if [ "$disagreements" -ne 0 ]; then
  echo "  verdict  the control and the measurement disagree. The measurement wins;"
  echo "           read the rows above and fix the control, or the fixture."
  exit 1
fi

decl=${WASTED_TOTAL[declarations]}
pre=${WASTED_TOTAL[preprocessed]}
clo=${WASTED_TOTAL[closure]}
echo "  interface extraction wastes $decl rebuilds of $DECISIONS where reading the whole"
echo "  preprocessed input wastes $pre and hashing the include closure wastes $clo."
if [ "$decl" -ge "$pre" ]; then
  echo
  echo "  criterion: C++ reaches a ceiling that makes the mechanism pointless there."
  echo "     FIRES. Declaration-level identity is no more precise than hashing the"
  echo "     preprocessed text, so for C++ the claim is 'C and code written like C'."
  exit 1
fi
echo
echo "  the mechanism transfers to C++, and the ceiling is lower than C's. Which"
echo "  rows set that ceiling is the subject of RESULT.md."
echo
echo "What is NOT shown: a large C++ fixture, so no cost-at-scale claim; real C++"
echo "history; modules; and anything about build time, which is experiment 014's"
echo "question asked of a language this one has only sized."
