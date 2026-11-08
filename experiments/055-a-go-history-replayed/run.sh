#!/usr/bin/env bash
# Experiment 055 — Go's history replayed through the sound route.
#
# 024's rule is one harness parameterised, never one per language, so there is
# no replay harness here: this drives
# [049](../049-a-python-history-replayed/run.sh) with `LANG_=go` and then
# audits what it produced. The harness counts unit-modification events - every
# (package, commit) pair whose .go bytes changed - and asks whether the
# package's published surface moved.
#
# The route is [052](../052-go-export-data/RESULT.md)'s: `go list -export
# -trimpath` names the archive the compiler wrote, `go tool pack x` takes
# `__.PKGDEF` out of it, and src/normalise.rs lifts the two header lines as
# provenance. Not `go doc -all`, which 051 measured missing an inlined body
# and 052 measured missing 5 changes of 14.
#
# **This COMPILES, which is why it is slow and why it can refuse.** Python's
# arm parses and checks out nothing; this one checks out every commit and
# builds the package and its whole dependency graph. 2253 commits took 3h30 on
# this machine. Budget for that before starting it.
#
# Three things happen, in order:
#
#   1. the replay            49's harness, LANG_=go
#   2. the audit             audit.py, every AVOIDED event's diff classified
#   3. the refusals          why-refused.sh, each one re-run for its reason
#
# Step 2 is not optional. 048's defect failed in the FLATTERING direction and
# so does this one's: the walk bug audit.py section D looks for inflates
# AVOIDED and nothing complains.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
GO=${GO:-go}
FIXTURE=${FIXTURE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/pocketbase"}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-055"}

[ -x "$ROOT/target/debug/librarian.exe" ] || { echo "build it first: cargo build"; exit 1; }
[ -d "$FIXTURE/.git" ] || { echo "no git history at $FIXTURE"; exit 1; }
command -v "$GO" >/dev/null || { echo "go is not on PATH"; exit 1; }

echo "=============================================== 1. the replay"
LANG_=go FIXTURE="$FIXTURE" WORK="$WORK" GO="$GO" \
  bash "$ROOT/experiments/049-a-python-history-replayed/run.sh" || exit 1

echo
echo "=============================================== 2. the audit"
python "$(cygpath -w "$HERE/audit.py" 2>/dev/null || echo "$HERE/audit.py")" "$WORK"

echo
echo "=============================================== 3. the refusals"
GO="$GO" bash "$HERE/why-refused.sh" "$WORK"
