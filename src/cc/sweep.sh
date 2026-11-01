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

FLAGS=("${SYS[@]}" -I "$TREE/include" -I "$TREE/src"
       -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)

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
: > "$W/fails.txt"
for f in "$TREE"/src/*.c "$TREE"/src/unix/*.c; do
  [ -f "$f" ] || continue
  if timeout "$LIMIT" "$L" cc -fsyntax-only "${FLAGS[@]}" "$f" \
     >/dev/null 2>"$W/e.txt"; then
    ok=$((ok + 1))
    continue
  fi
  rc=$?
  fail=$((fail + 1))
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
