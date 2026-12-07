#!/usr/bin/env bash
#
# Parse every unit of a real tree and report what stopped it.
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
W=${W:-/tmp/librarian-sweep}

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$L" ] || die "no librarian at $L; build it first"
[ -d "$TREE" ] || die "no tree at $TREE"
mkdir -p "$W" || die "cannot create $W"

mapfile -t SYS < <(bash "$HERE/sysinclude.sh")
[ "${#SYS[@]}" -gt 0 ] || die "the toolchain reported no system include path"

TREEFLAGS=(-I "$TREE/include" -I "$TREE/src"
           -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)
# `OPT` IS HOW THIS SWEEP IS RUN TWICE, for the reason `check.sh` gives: the
# peephole pass G-16 closed with has to read a real tree's assembly and not
# only the suite's.
OPT=${OPT:-}
FLAGS=(${OPT:+$OPT} "${SYS[@]}" "${TREEFLAGS[@]}")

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

# A TIMEOUT IS NOT A REFUSAL, and reporting one as a bare failure with an empty
# message is a false FAIL - as misleading as a false PASS and harder to notice,
# because it reads as a finding. `thread.c` is 48524 tokens from 443 files, and
# on a loaded machine it took longer than the limit; the rate dropped by one and
# the cause was an empty line in the failure list. The limit is now stated, the
# exit status is read, and a timeout says so.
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
  if timeout "$LIMIT" "$L" cc -fsyntax-only "${FLAGS[@]}" "$f" \
     >/dev/null 2>"$W/e.txt"; then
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
    printf '%s\tTIMED OUT after %ss - not a refusal\n' "$(basename "$f")" "$LIMIT" \
      >> "$W/fails.txt"
  else
    printf '%s\t%s\n' "$(basename "$f")" \
      "$(head -1 "$W/e.txt" | sed 's/^error: //')" >> "$W/fails.txt"
  fi
done

total=$((ok + fail))
if [ "$timedout" -gt 0 ]; then
  echo "NOTE: $timedout unit(s) TIMED OUT rather than being refused, so this"
  echo "      rate is a floor and not a measurement. Re-run on a quiet machine."
  echo
fi
echo "######## $(basename "$TREE"): $ok of $total units parse ########"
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
  echo "what this compiler cannot parse that the control can"
  sed 's/^/  /' "$W/ours.txt"
fi
echo
printf 'tally %s asked=%d failed=%d\n' sweep "$((ok + theirs + ours))" "$ours"
# A timeout measured nothing, so it is a shortfall in `asked` rather than a
# pass - the runner's count check is what turns that red.
[ "$ours" -eq 0 ] && [ "$timedout" -eq 0 ]
