#!/usr/bin/env bash
# Merge the slices of a parallel replay into the figure one sequential run
# would have printed.
#
# `SLICE=k/K bash run.sh` runs the kth contiguous piece of a history on its own
# clone, so K of them fit on K cores. Each slice records, for every
# (unit, commit) pair whose bytes changed, the digest of what that unit
# publishes - and a digest is a function of the bytes, so it does not depend on
# which slice computed it.
#
# What a slice CANNOT do is decide a verdict: it starts with an empty table, so
# the first time it meets a unit it calls the event "first" even where an
# earlier slice has already seen that unit. This reads every slice's events in
# GLOBAL commit order and applies the one rule the sequential harness applies -
# a unit whose digest equals the one it had last time was AVOIDED, otherwise it
# propagated - which reproduces the sequential answer exactly.
#
# Usage:  bash merge.sh <fixture> <scope> <exclude> <work-1> <work-2> ...
#
# e.g.  bash merge.sh /tmp/claude-fixtures/jsoup src/main/java \
#           ':!**/package-info.java' /tmp/librarian-049-java-{1,2,3,4,5,6}
set -u

FIXTURE=$1; SCOPE=$2; EXCLUDE=$3; shift 3
[ "$#" -ge 1 ] || { echo "no slice directories given"; exit 2; }
PY=${PY:-python}

ORDER=$(mktemp)
trap 'rm -f "$ORDER"' EXIT
git -C "$FIXTURE" log --first-parent --reverse --format=%H -- "$SCOPE" "$EXCLUDE" > "$ORDER"
echo "global order: $(grep -c . "$ORDER") commits out of $FIXTURE"

EVENTS=$(mktemp)
trap 'rm -f "$ORDER" "$EVENTS"' EXIT
for w in "$@"; do
  [ -f "$w/events.tsv" ] || { echo "no events.tsv under $w"; exit 1; }
  cat "$w/events.tsv" >> "$EVENTS"
  printf '  %-44s %s rows\n' "$w" "$(wc -l < "$w/events.tsv")"
done
echo

"$PY" - "$ORDER" "$EVENTS" <<'PY'
import sys

order = [l.strip() for l in open(sys.argv[1], encoding="utf-8") if l.strip()]
rank = {}
for i, sha in enumerate(order):
    rank[sha[:8]] = i

rows = []
seen = set()
for line in open(sys.argv[2], encoding="utf-8"):
    f = line.rstrip("\n").split("\t")
    if len(f) != 4:
        continue
    sha, unit, digest = f[0], f[1], f[2]
    if sha not in rank:
        print("  a commit no slice should have seen: %s %s" % (sha, unit))
        continue
    key = (sha, unit)
    if key in seen:          # two slices overlapping is a bug, not a tie
        print("  DUPLICATE (%s, %s) - slices overlap" % (sha, unit))
        continue
    seen.add(key)
    rows.append((rank[sha], sha, unit, digest))

rows.sort()

last = {}
first = avoided = moved = refused = 0
for _, sha, unit, digest in rows:
    if digest == "-":
        refused += 1
        continue
    if unit not in last:
        first += 1
    elif digest == last[unit]:
        avoided += 1
    else:
        moved += 1
    last[unit] = digest

events = avoided + moved
print("what the replay says, merged")
print("  %-38s %d" % ("unit-modification events", events))
print("  %-38s %d" % ("units first seen (added)", first))
print("  %-38s %d" % ("refused (no surface at that commit)", refused))
print("  %-38s %d" % ("its surface moved - propagates", moved))
print("  %-38s %d" % ("surface held - AVOIDED", avoided))
if events:
    print("  %-38s %d%%" % ("of the rebuilds timestamps would do",
                            avoided * 100 // events))
print("  %-38s %d" % ("distinct units", len(last)))
PY

echo
echo "Not a cost measurement: nothing here derives a DEPENDENT, so what an"
echo "avoided rebuild would have been worth is unmeasured."
