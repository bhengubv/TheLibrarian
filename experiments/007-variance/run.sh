#!/usr/bin/env bash
#
# Experiment 007 - gate 2, and principle 9's first number
#
# Every figure this project produced before this experiment was a single run.
# Each result said so, which was honest, and saying so was doing the work the
# measurement should have been doing. BENCHMARKING.md requires N runs with the
# distribution reported, the machine state recorded at both ends of every run,
# and nothing discarded silently.
#
# This re-runs Plan 1's two headline workloads through that harness:
#
#   - Library  - one project, no citations. The figure experiment 004 reported.
#   - App      - two projects, App citing Library. Experiment 006's workload.
#
# And it answers principle 9, which had no number at all: is consulting the
# shelf cheaper than the work it avoids, and what does a build that recognises
# nothing pay for our bookkeeping?
#
# Same rules as 006. Every exit status is checked. The Collection is copied to
# a scratch directory and nothing writes to the repository.

set -u

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
LIBRARIAN="$REPO/target/release/librarian.exe"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-007}"
TREE="$WORK/csharp"
RUNS="${RUNS:-5}"

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$LIBRARIAN" ] || die "no librarian at $LIBRARIAN - build it first: cargo build --release"
command -v dotnet >/dev/null || die "dotnet is not on PATH"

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
cp -r "$REPO/collection/csharp" "$TREE" || die "cannot copy the Collection"
rm -rf "$TREE/Library/obj" "$TREE/Library/bin" "$TREE/App/obj" "$TREE/App/bin"

echo "toolchain: dotnet $(dotnet --version)"
echo "runs:      $RUNS per arm, per workload"
echo

# Each workload gets its own catalogue, so the shelf figures are that
# workload's and not a running total of everything measured so far.
measure() {
  local name="$1" project="$2" cat="$WORK/cat-$1"
  "$LIBRARIAN" assess --catalogue "$cat" >"$WORK/assess-$name.txt" 2>&1 \
    || die "assess failed for $name - see $WORK/assess-$name.txt"

  echo "######## $name ########"
  "$LIBRARIAN" measure "$project" --runs "$RUNS" --catalogue "$cat" 2>&1
  local status=$?
  echo
  # measure exits non-zero when principle 9 fails. That is a FAIL to report,
  # not an error to hide.
  if [ $status -ne 0 ]; then
    echo "  principle 9 FAILED for $name"
    return 1
  fi
  return 0
}

failed=0
measure Library "$TREE/Library/Library.csproj" || failed=$((failed + 1))
measure App "$TREE/App/App.csproj" || failed=$((failed + 1))

echo "=== Result ==="
if [ "$failed" -ne 0 ]; then
  echo "  verdict    FAIL - principle 9 did not hold for $failed of 2 workloads"
  exit 1
fi
echo "  verdict    PASS - both workloads, N=$RUNS, distributions reported"
echo
echo "The machine state rows above are the honest limit of this run: this host"
echo "exposes no governor and no thermal zone, so the spread cannot be"
echo "attributed. Gate 2 is satisfied in form and not in substance until the"
echo "same harness runs somewhere those are readable."
