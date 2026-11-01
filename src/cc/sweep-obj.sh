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

FLAGS=("${SYS[@]}" -I "$TREE/include" -I "$TREE/src"
       -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)

ok=0
fail=0
: > "$W/fails.txt"
for f in "$TREE"/src/*.c "$TREE"/src/unix/*.c; do
  [ -f "$f" ] || continue
  if timeout 30 "$L" cc -fsyntax-only "${FLAGS[@]}" "$f" >/dev/null 2>"$W/e.txt"; then
    ok=$((ok + 1))
  else
    fail=$((fail + 1))
    printf '%s\t%s\n' "$(basename "$f")" \
      "$(head -1 "$W/e.txt" | sed 's/^error: //')" >> "$W/fails.txt"
  fi
done

total=$((ok + fail))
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
