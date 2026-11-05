#!/usr/bin/env bash
#
# Experiment 035 - Plan 6, item A: where does a build's compile time actually
# sit?
#
# Every figure in Plans 4 and 5 is quoted on a MEDIAN unit. Plan 6 says that
# is the wrong statistic:
#
#     The median unit is not where a build's time is. Large units cost
#     superlinearly and there are few of them, so a minority of files may
#     carry a majority of the wall time - and those are exactly 029's
#     clearing rows.
#
# THE PREDICTION, WRITTEN BEFORE THE RUN, AND IT IS PLAN 6'S OWN - which also
# records that it is pointing the same way as 021's route arithmetic, which is
# 0 for 4 with three errors in this project's favour:
#
#     If extraction is near-flat in unit size then the time-weighted figure
#     must beat the file-weighted one.
#
# WHAT IS MEASURED, AND WHY EACH PIECE.
#
#   -c                 the compile, which is what identity avoids. Under the
#                      tree's OWN cmake flags, taken from
#                      compile_commands.json, because "what a build costs" is
#                      not a flag set this harness gets to choose.
#   extract            026's libclang extractor: a real derivation's parse AND
#                      walk, in one process, which is what 029 measured. Not
#                      -fsyntax-only, which is only its floor. It refuses to
#                      report counts for a unit that did not parse cleanly, so
#                      a unit it rejects is named and excluded rather than
#                      timed.
#   its own ms         the extractor prints its in-process milliseconds. That
#                      is a second instrument on the same quantity, measured
#                      inside the process and immune to the fork and exec the
#                      wall clock includes - 034's two-instrument discipline.
#
# WHAT THE REPORT HAS TO ANSWER, and each is a way this fails:
#
#   1. Does extraction stay flat in unit size ACROSS THE DISTRIBUTION, not
#      just at the two units 029 measured? A large unit has more declarations,
#      so the walk and the use-set both grow. If extraction grows with size,
#      the favourable half cancels and the median was the right summary.
#   2. Is the share of a build's TIME in units that clear the bar large? If it
#      is small, Plans 4 and 5 were quoting the right statistic after all, and
#      the honest form of this experiment is a FAIL naming the share.
#   3. Are the large units pathological? A 287 KB generated file carrying a
#      tenth of a build's time is a fact about one tree, not about C++.
#
# THE CONTROL. libuv is the tree with a known answer: 029 measured
# src/fs-poll.c at 59-78 ms and src/unix/linux.c at 96-395 ms across seven
# optimisation levels. This harness prints its own figures for those two units
# against those bands. If it disagrees badly, it is the harness that is wrong
# and nothing else here can be read - and the factor is printed either way,
# because 034 found this machine running 1.4x slower than the state 029
# measured on.
#
# It installs nothing, reads the trees and the toolchain read-only, and writes
# only under $OUT. Sources are staged into $OUT first: the repositories are
# behind WSL's 9p layer, and 030 measured that layer turning the same work
# into -9.2% and +23.4%.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
REFERENCE=${REFERENCE:-/mnt/c/Development/repos/reference}
OUT=${OUT:-/tmp/librarian-035}
EXTRACT_SRC=${EXTRACT_SRC:-$REPO/experiments/026-native-extractor/extract.c}
# Rounds per unit. libuv is 87 units and affords best-of-3; a tree of 1254
# units does not, and the report's claims are bucket SUMS over many units
# rather than any single cell, which is what makes N=1 readable there. Every
# unit gets an untimed warm-up either way: 034's first dry run measured a cold
# fs-poll.c at 300 ms against 029's 59-78.
N=${N:-3}
NBIG=${NBIG:-1}
BIG_FROM=${BIG_FROM:-400}
# A dry run knob: LIMIT=3 times the first three units of each tree, which is
# how this harness was checked before it was trusted with 1254 of them.
LIMIT=${LIMIT:-0}
# FE_ONLY=1 runs only 034's front-end test, over rows a previous pass left,
# so the question "is this tree's dearness codegen dearness" can be asked of
# a tree without timing it again.
FE_ONLY=${FE_ONLY:-0}
BAR=77.1
# The size 029 needs to clear comfortably. Its 75 KB unit sits at 21-35% once
# any optimisation is on; its 8 KB unit sits at 74-77%, at the bar.
CLEARS_KB=${CLEARS_KB:-64}
TREES=${TREES:-libuv anyps5}

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
[ -x "$P/bin/clang++" ] || die "no clang++ at $P"
command -v cmake >/dev/null 2>&1 || die "no cmake"
command -v ninja >/dev/null 2>&1 || die "no ninja"
command -v python3 >/dev/null 2>&1 || die "no python3"
command -v gcc >/dev/null 2>&1 || die "no gcc, which builds the extractor"
[ -f "$EXTRACT_SRC" ] || die "no extractor source at $EXTRACT_SRC"
[ -f "$REPO/experiments/035-where-the-time-is/analyse.py" ] || die "no analyse.py"

LOCK="$OUT/run.lock"
[ -e "$LOCK" ] && die "$LOCK exists: another run is using $OUT"
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

RD=$("$P/bin/clang" -print-resource-dir) || die "cannot read clang's resource dir"

rm -f "$OUT/extract"
gcc -O2 -o "$OUT/extract" "$EXTRACT_SRC" \
  -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -15 || true
[ -x "$OUT/extract" ] || die "the extractor did not build"

# A timing of a command that FAILED is not a slow measurement, it is a wrong
# one. 034's first run timed the cost of printing an error message as a 32 ms
# compile.
ms() {
  local t0 t1 rc
  t0=$(date +%s%N); "$@" > "$OUT/last-out" 2> "$OUT/last-err"; rc=$?; t1=$(date +%s%N)
  [ "$rc" = 0 ] || return "$rc"
  echo $(( (t1 - t0) / 1000000 ))
}
best() { sort -n | head -1; }

echo "######## Experiment 035: where does a build's compile time sit? ########"
echo "clang: $("$P/bin/clang" --version 2>&1 | head -1)"
echo "cmake: $(cmake --version 2>&1 | head -1)"
echo "bar:   ${BAR}% of a compile, from Plan 4's verdict"
echo "load:  $(cut -d' ' -f1-3 /proc/loadavg)"
echo
echo "PREDICTION, stated before the run and taken from Plan 6 item A: large"
echo "units cost superlinearly and there are few of them, so a minority of"
echo "files should carry a majority of a build's wall time, and the"
echo "TIME-weighted ratio should beat the FILE-weighted one. Plan 6 records"
echo "that this points the same way as 021's route arithmetic, which is 0 for"
echo "4 with three errors in this project's favour."
echo

# stage <name> <source dir>
stage() {
  local name="$1" src="$2"
  [ -d "$src" ] || die "no tree at $src"
  if [ ! -d "$OUT/$name/src" ]; then
    mkdir -p "$OUT/$name"
    cp -r "$src" "$OUT/$name/src" || die "cannot stage $name"
    rm -rf "$OUT/$name/src/.git"
  fi
}

# configure <name> <build type> <extra cmake args...>
configure() {
  local name="$1" type="$2"; shift 2
  local b="$OUT/$name/build-$type"
  if [ ! -f "$b/compile_commands.json" ]; then
    cmake -S "$OUT/$name/src" -B "$b" -G Ninja \
      -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
      -DCMAKE_BUILD_TYPE="$type" \
      -DCMAKE_C_COMPILER="$P/bin/clang" \
      -DCMAKE_CXX_COMPILER="$P/bin/clang++" \
      "$@" > "$b.cmake.log" 2>&1
  fi
  [ -f "$b/compile_commands.json" ] || return 1
  echo "$b"
}

# One pass over a tree. Writes $OUT/<name>-<type>.rows:
#   path<TAB>bytes<TAB>compile_ms<TAB>extract_ms<TAB>extract_inproc_ms
pass() {
  local name="$1" type="$2" b="$3" rounds="$4"
  local rows="$OUT/$name-$type.rows" skipped="$OUT/$name-$type.skipped"
  : > "$rows"; : > "$skipped"

  python3 "$REPO/experiments/035-where-the-time-is/analyse.py" units \
    "$b/compile_commands.json" > "$OUT/$name-$type.units" \
    || die "cannot read $b/compile_commands.json"
  if [ "$LIMIT" != 0 ]; then
    mv "$OUT/$name-$type.units" "$OUT/$name-$type.units.all"
    head -n "$LIMIT" "$OUT/$name-$type.units.all" > "$OUT/$name-$type.units"
    echo "  LIMIT=$LIMIT: a dry run over the first $LIMIT units only"
  fi
  local total; total=$(wc -l < "$OUT/$name-$type.units")
  [ "$total" -gt 0 ] || die "$name $type: compile_commands.json lists no units"
  echo "  $total units, $rounds round(s) each, under the tree's own $type flags"

  local done=0 file dir cargs pargs C E I i t
  while IFS=$'\t' read -r file dir cargs pargs; do
    done=$((done + 1))
    [ $((done % 100)) = 0 ] && echo "    ... $done / $total"
    # The compile argv and the parse argv, both built by analyse.py from the
    # tree's own compile_commands.json. CC is the compiler and its flags; EX
    # is the same flags without -c, -o or the source, which is what 029
    # handed the extractor.
    local CC EX
    eval "CC=($cargs)"
    eval "EX=($pargs)"
    # The warm-up is also the gate: a unit that does not compile is named and
    # excluded, never timed.
    if ! ( cd "$dir" && "${CC[@]}" -o "$OUT/u.o" ) > /dev/null 2>&1; then
      echo "$file	did not compile" >> "$skipped"; continue
    fi
    # -resource-dir is not optional here: libclang does not infer the AOSP
    # prebuilt's builtin headers from the driver's path, so without it every
    # unit fails on "'stddef.h' file not found" and the extractor refuses the
    # whole tree. 029 passed it for the same reason.
    if ! ( cd "$dir" && "$OUT/extract" "$OUT/$name/src" "$file" \
             "${EX[@]}" -resource-dir "$RD" ) > /dev/null 2>&1; then
      echo "$file	the extractor refused it" >> "$skipped"; continue
    fi
    : > "$OUT/c"; : > "$OUT/e"; : > "$OUT/p"
    for i in $(seq "$rounds"); do
      # Alternating within the round: a sequential block on this machine
      # measures thermal drift and prints it as a result - 025, twice.
      t=$( cd "$dir" && ms "${CC[@]}" -o "$OUT/u.o" ) || \
        { echo "$file	compile failed when timed" >> "$skipped"; continue 2; }
      echo "$t" >> "$OUT/c"
      t=$( cd "$dir" && ms "$OUT/extract" "$OUT/$name/src" "$file" \
             "${EX[@]}" -resource-dir "$RD" ) || \
        { echo "$file	extract failed when timed" >> "$skipped"; continue 2; }
      echo "$t" >> "$OUT/e"
      # The extractor's own in-process figure, from the same run the wall
      # clock above timed.
      sed -n 's/.*, \([0-9]*\) ms in process/\1/p' "$OUT/last-out" >> "$OUT/p"
    done
    C=$(best < "$OUT/c"); E=$(best < "$OUT/e"); I=$(best < "$OUT/p")
    printf '%s\t%s\t%s\t%s\t%s\n' \
      "$file" "$(stat -c %s "$file")" "$C" "$E" "${I:-0}" >> "$rows"
  done < "$OUT/$name-$type.units"

  local kept; kept=$(wc -l < "$rows")
  echo "  timed $kept of $total; $(wc -l < "$skipped") excluded"
  [ -s "$skipped" ] && sed 's/^/      /' "$skipped" | head -12
  [ "$kept" -gt 0 ] || die "$name $type: nothing was timed"
}

# 034's test, applied to a whole tree rather than to six units written for it.
#
# 034 found that what decides whether a parse is cheap against a compile is
# not the language and not template count but whether the compile's dearness
# is CODEGEN dearness - and that clang's own -ftime-report answers that in one
# number per unit, with no replay and no catalogue. This is that number,
# weighted by the time each unit actually costs, which is the only weighting
# item A trusts.
#
# It needs the rows from a timing pass, so it runs after one. FE_ONLY=1 skips
# the timing and runs just this over rows that are already there.
fe_pass() {
  local name="$1" type="$2"
  local rows="$OUT/$name-$type.rows" out="$OUT/$name-$type.fe"
  [ -s "$rows" ] || { echo "  no rows for $name $type, so 034's test cannot run"
                      return 0; }
  : > "$out"
  local file dir cargs pargs CC fe
  while IFS=$'\t' read -r file dir cargs pargs; do
    grep -qF "$file	" "$rows" || continue
    eval "CC=($cargs)"
    # The LAST parenthesised percentage on the "Front end" row. 034 took a
    # fixed field number, which worked at -O2 and read the word "end" as a
    # number at -O0 -g, where the report prints three time columns instead of
    # four. A position that depends on the report's shape is the wrong
    # instrument; the last percentage on the row is the same quantity in both
    # shapes.
    fe=$( cd "$dir" && "${CC[@]}" -o "$OUT/u.o" -ftime-report 2>&1 \
          | awk '/Clang time report/ { f = 1 }
                 f && /Front end/ {
                   n = split($0, a, /[()]/)
                   for (i = n; i > 0; i--)
                     if (a[i] ~ /%/) { gsub(/[ %]/, "", a[i]); print a[i]; exit }
                   exit
                 }' )
    [ -n "$fe" ] && printf '%s\t%s\n' "$file" "$fe" >> "$out"
  done < "$OUT/$name-$type.units"
  python3 "$REPO/experiments/035-where-the-time-is/analyse.py" frontend \
    "$rows" "$out" "$name $type"
}

for tree in $TREES; do
  case "$tree" in
    libuv)
      echo "================ libuv - the control, C, 5820 commits ================"
      stage libuv "$REFERENCE/libuv"
      for type in Release Debug; do
        echo "---- libuv, $type ----"
        b=$(configure libuv "$type" -DLIBUV_BUILD_TESTS=OFF) || {
          echo "  cmake failed; see $OUT/libuv/build-$type.cmake.log"
          sed 's/^/      /' "$OUT/libuv/build-$type.cmake.log" | tail -8
          continue
        }
        if [ "$FE_ONLY" != 1 ]; then
          pass libuv "$type" "$b" "$N"
          python3 "$REPO/experiments/035-where-the-time-is/analyse.py" report \
            "$OUT/libuv-$type.rows" "libuv $type" "$BAR" "$CLEARS_KB"
          echo
          echo "  ---- the control: 029's two units, same tree, known answer ----"
          python3 "$REPO/experiments/035-where-the-time-is/analyse.py" control \
            "$OUT/libuv-$type.rows"
          echo
        fi
        echo "  ---- 034's test: is this tree's dearness codegen dearness? ----"
        fe_pass libuv "$type"
        echo
      done
      ;;
    anyps5)
      echo "================ AnyPS5 - C++20, the tree Plan 6 names ================"
      stage anyps5 "$REFERENCE/AnyPS5"
      echo "---- AnyPS5, Release ----"
      # The whole tree does not configure on this machine: eight of its
      # 3rdparty submodules are empty in this checkout, and cmake stops at
      # libjpeg-turbo. Fetching them is a download nobody asked for, so the
      # harness falls back to the tree's own dependency-free option and SAYS
      # which configuration it measured. 1254 units is the tree; what is
      # measured here is the part of it that builds without a network.
      if ! b=$(configure anyps5 Release); then
        echo "  the whole tree does not configure here:"
        sed -n 's/^\(CMake Error\|  No download info given.*\)$/      \1/p' \
          "$OUT/anyps5/build-Release.cmake.log" | head -3
        echo "  falling back to ANYPS5_RELINKER_ONLY=ON, the tree's own option"
        echo "  for building without third-party dependencies."
        rm -rf "$OUT/anyps5/build-Release"
        if ! b=$(configure anyps5 Release -DANYPS5_RELINKER_ONLY=ON); then
          echo "  that does not configure either, so there are no real compile"
          echo "  commands for this tree and this harness will not invent any."
          sed 's/^/      /' "$OUT/anyps5/build-Release.cmake.log" | tail -12
          continue
        fi
        echo "  measuring the dependency-free subset, not all 1254 units"
      fi
      u=$(python3 "$REPO/experiments/035-where-the-time-is/analyse.py" units \
            "$b/compile_commands.json" | wc -l)
      r=$N; [ "$u" -ge "$BIG_FROM" ] && r=$NBIG
      if [ "$FE_ONLY" != 1 ]; then
        pass anyps5 Release "$b" "$r"
        python3 "$REPO/experiments/035-where-the-time-is/analyse.py" report \
          "$OUT/anyps5-Release.rows" "AnyPS5 Release" "$BAR" "$CLEARS_KB"
        echo
      fi
      echo "  ---- 034's test: is this tree's dearness codegen dearness? ----"
      fe_pass anyps5 Release
      echo
      ;;
  esac
done

echo "######## What this does not show ########"
echo "  - A replay. No avoided-rebuild figure, so nothing here is a cost"
echo "    verdict the way 020 is: R/S stays at libuv's 60/262 and the bar"
echo "    stays at ${BAR}%."
echo "  - Link time, which a build also pays and this does not measure."
echo "  - One machine. 034 measured this one 1.4x off the state 029 ran on,"
echo "    so absolute milliseconds are comparable only within one run; the"
echo "    control prints the factor."
echo "  - Cells under about 100 ms are inside this machine's resolution"
echo "    (025). Every claim in the report above is a bucket SUM over many"
echo "    units for exactly that reason, and the per-unit rows are in"
echo "    $OUT/*.rows for anyone who wants to disagree."
