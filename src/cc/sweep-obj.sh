#!/usr/bin/env bash
#
# COMPILE every unit of a real tree to an object and report what stopped it.
#
# The parse sweep answers "can the front end read real code". This answers the
# only question after that: can the back end emit it. Same tree, same flags,
# one letter different in the command - and the failures are a work list
# ordered by how many units each one costs, rather than by which gap is most
# interesting to fill.
#
# A compiler that parses its author's test file is a compiler that parses its
# author's test file. This repository has written that sentence five times about
# a Collection; this is the version of it that applies to the compiler.
#
# It reports the FAILURE CAUSES grouped and counted, not just a pass rate,
# because twenty units failing for one reason is one afternoon and twenty units
# failing for twenty reasons is a different project.
set -u

L=${L:-/tmp/librarian-target/debug/librarian}
TREE=${TREE:-/mnt/c/Development/repos/reference/libuv}
HERE=$(cd "$(dirname "$0")" && pwd)
W=${W:-/tmp/librarian-sweep-obj}

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$L" ] || die "no librarian at $L; build it first"
[ -d "$TREE" ] || die "no tree at $TREE"
mkdir -p "$W" || die "cannot create $W"

mapfile -t SYS < <(bash "$HERE/sysinclude.sh")
[ "${#SYS[@]}" -gt 0 ] || die "the toolchain reported no system include path"

TREEFLAGS=(-I "$TREE/include" -I "$TREE/src"
           -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)
FLAGS=("${SYS[@]}" "${TREEFLAGS[@]}")

# THE CONTROL, WHICH DECIDES WHOSE FAILURE A FAILURE IS.
#
# Most of what a portability library cannot build on a Linux host is not a gap
# in any compiler: this tree carries sources for Windows, AIX, Darwin, the
# BSDs, Haiku, Hurd, OS/390, QNX and Solaris, and the real compiler cannot
# build those here either. Counting them against us would bury the handful that
# are actually ours.
#
# So every failure is put to the real compiler, which is this project's rule
# everywhere else: a file it also fails is the input, and a file it builds is
# ours. The control is given the TREE flags and not our system include path,
# because its own is built in - the two are then asked the same question about
# the same file. Guessing from the error text instead got two of three wrong
# the first time anybody tried it.
CC=${CC:-cc}
command -v "$CC" >/dev/null 2>&1 || die "no control compiler $CC; CC=<cc> to name one"

# THIS SCRIPT SPENT ITS WHOLE LIFE RUNNING `-fsyntax-only`.
#
# It was generated from sweep.sh by replacing the command, and that replacement
# silently did not apply: the pattern had a line continuation in it that the
# generating script had already eaten, and nothing asserted that it took. So
# "44 of 62 units COMPILE" was the parse rate measured a second time, and "the
# back end adds no failures of its own" was never measured at all. It went into
# a commit and into the README before anybody looked at this line.
#
# The lesson is the one this repository keeps relearning: a harness nobody
# checks against what it claims to measure will agree with you.
#
# A TIMEOUT IS NOT A REFUSAL either. `thread.c` is 48524 tokens from 443 files
# and exceeded the old 30s limit on a loaded machine, which dropped the rate by
# one and explained itself with an empty line in the failure list.
LIMIT=${LIMIT:-120}
ok=0
fail=0
timedout=0
ours=0
theirs=0
: > "$W/fails.txt"
: > "$W/ours.txt"
for f in "$TREE"/src/*.c "$TREE"/src/unix/*.c; do
  [ -f "$f" ] || continue
  if timeout "$LIMIT" "$L" cc -c -o "$W/$(basename "$f" .c).o"      "${FLAGS[@]}" "$f" >/dev/null 2>"$W/e.txt"; then
    ok=$((ok + 1))
    continue
  fi
  rc=$?
  fail=$((fail + 1))
  if [ "$rc" != "124" ]; then
    # The control decides it, and the verdict is recorded per file rather than
    # inferred from the grouped causes below.
    if "$CC" -w -fsyntax-only "${TREEFLAGS[@]}" "$f" >/dev/null 2>&1; then
      ours=$((ours + 1))
      printf '%s\t%s\n' "$(basename "$f")" \
        "$(head -1 "$W/e.txt" | sed 's/^error: //')" >> "$W/ours.txt"
    else
      theirs=$((theirs + 1))
    fi
  fi
  if [ "$rc" = "124" ]; then
    timedout=$((timedout + 1))
    printf '%s	TIMED OUT after %ss - not a refusal
' "$(basename "$f")" "$LIMIT"       >> "$W/fails.txt"
  else
    printf '%s	%s
' "$(basename "$f")"       "$(head -1 "$W/e.txt" | sed 's/^error: //')" >> "$W/fails.txt"
  fi
done

# A SELF-CHECK ON THIS HARNESS, because the absence of one is what let it
# measure the wrong thing for a day: if units were reported as compiled and no
# object file exists, the command being run is not the command this script says
# it runs.
if [ "$ok" -gt 0 ]; then
  objs=$(ls "$W"/*.o 2>/dev/null | wc -l)
  [ "$objs" -gt 0 ] || die "$ok unit(s) reported as compiled and not one object file was written. This harness is not measuring what it claims to."
fi

total=$((ok + fail))
if [ "$timedout" -gt 0 ]; then
  echo "NOTE: $timedout unit(s) TIMED OUT rather than being refused, so this"
  echo "      rate is a floor and not a measurement. Re-run on a quiet machine."
  echo
fi
echo "######## $(basename "$TREE"): $ok of $total units COMPILE ########"
echo
if [ "$fail" -gt 0 ]; then
  echo "The distinct causes, counted - because twenty units failing for one"
  echo "reason is an afternoon and twenty reasons is a different project:"
  echo
  cut -f2 "$W/fails.txt" \
    | sed 's/:[0-9]\+:[0-9]\+:/:/' \
    | sed "s/\`[^\`]*\`/\`X\`/g" \
    | sed 's/[0-9]\+/N/g' \
    | sort | uniq -c | sort -rn | head -15 | sed 's/^/  /'
  echo
  # Every failure in full, because the grouped form above hides exactly the
  # part needed to fix one: it replaces the name in `X has not been declared`
  # with an X. An earlier version of this script tried to print one example per
  # group by rebuilding a grep pattern out of the collapsed one; it matched
  # nothing and printed an empty section, which is worse than printing
  # everything.
  echo "Each one in full:"
  sed 's/^/    /' "$W/fails.txt"
  echo
  echo "  the full list: $W/fails.txt"
fi

# ---------------------------------------------------------------- the gate
#
# THERE IS NO THIRD COLOUR.
#
# This harness spent its life as a "report": it counted what our sweep
# could not read, printed the list, and exited 0. The register called it a row
# with no number that means green, and the runner named it at the end of every
# run while claiming nothing about it.
#
# That is a false green with the paperwork filled in. If the tests are green
# the thing works; if it does not work the tests are red. A file the control
# compiles and we do not is a FAILURE, and declaring the gap in a register
# does not change its colour - it only explains it.
#
# `asked` is every unit put to both compilers. `failed` is the files the
# control built and we did not. The only way to green is to build them.

echo
printf '%-10s %5s  %s\n' "theirs" "$theirs" "the control cannot build them either"
printf '%-10s %5s  %s\n' "FAILED" "$ours" "the control builds them and we do not"
if [ "$ours" -gt 0 ]; then
  echo
  echo "what this compiler cannot compile that the control can"
  sed 's/^/  /' "$W/ours.txt"
fi
echo
printf 'tally %s asked=%d failed=%d\n' sweep-obj "$((ok + theirs + ours))" "$ours"
# A timeout measured nothing, so it is a shortfall in `asked` rather than a
# pass - the runner's count check is what turns that red.
[ "$ours" -eq 0 ] && [ "$timedout" -eq 0 ]
