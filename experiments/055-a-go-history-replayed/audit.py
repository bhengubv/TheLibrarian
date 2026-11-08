"""Audit a Go replay's AVOIDED events. Reads only.

A false AVOIDED is the defect that fails in the FLATTERING direction: the
unit's bytes changed in a way a dependent compiles against, and the surface
held anyway. 048 found one of those by looking; 041's lesson is to enumerate
the class before re-running the measurement. So every AVOIDED event's diff is
classified, and anything touching a line that could be part of what a
dependent sees is flagged to be read by hand.

The classifier is deliberately crude and over-flags: an anonymous struct
inside a function body looks exactly like an exported struct's field, and
telling them apart needs a parser. That is the right way round. A flag costs
one diff to read; a miss costs the figure.

    python experiments/055-a-go-history-replayed/audit.py <work-dir>

<work-dir> is the replay's WORK: it holds clone/ and events.tsv.
"""
import os
import random
import re
import subprocess
import sys

WORK = (sys.argv[1] if len(sys.argv) > 1 else ".").replace("\\", "/")
CLONE = WORK + "/clone"
EVENTS = WORK + "/events.tsv"


def git(*args):
    p = subprocess.run(("git", "-C", CLONE) + args, capture_output=True)
    return p.stdout.decode("utf-8", "replace")


# A changed line that could be part of what a dependent sees.
EXPORTED = [
    re.compile(r"^\s*func\s+(\([^)]*\)\s*)?[A-Z]"),     # exported fn/method
    re.compile(r"^\s*type\s+[A-Z]"),                     # exported type
    re.compile(r"^\s*(const|var)\s+\(?[A-Z]"),           # exported const/var
    re.compile(r"^\s+[A-Z][A-Za-z0-9_]*\s+[\[\]\*\w]"),  # struct field
    re.compile(r"^\s+[A-Z][A-Za-z0-9_]*\("),             # interface method
]


def classify(unit, sha):
    """(changed lines in the unit's OWN non-test .go files, flagged subset)"""
    raw = git("diff", "--unified=0", sha + "^", sha, "--", unit)
    changed = []
    cur = None
    for line in raw.split("\n"):
        if line.startswith("+++ b/"):
            cur = line[6:].strip()
            continue
        if line.startswith("--- ") or line.startswith("+++ "):
            continue
        if not line or line[0] not in "+-" or cur is None:
            continue
        if not cur.endswith(".go") or cur.endswith("_test.go"):
            continue
        # a file in a SUBdirectory belongs to another package
        if (os.path.dirname(cur) or ".") != unit:
            continue
        changed.append(line)
    return changed, [l for l in changed
                     if any(p.search(l[1:]) for p in EXPORTED)]


rows = [l.rstrip("\n").split("\t") for l in open(EVENTS, encoding="utf-8")]
rows = [r for r in rows if len(r) == 4]
avoided = [r for r in rows if r[3] == "AVOIDED"]
moved = [r for r in rows if r[3] == "propagates"]
print("events in file %d   avoided %d   propagates %d"
      % (len(rows), len(avoided), len(moved)))

# -------------------------------------------- A. every AVOIDED event, all of them
clean, suspect, empty = [], [], []
for sha, unit, dig, _v in avoided:
    changed, flagged = classify(unit, sha)
    if not changed:
        empty.append((sha, unit))
    elif flagged:
        suspect.append((sha, unit, len(changed), flagged[:4]))
    else:
        clean.append((sha, unit, len(changed)))

print()
print("A. every AVOIDED event, by what its diff touched")
print("   %4d  nothing exported - bodies, comments, private declarations"
      % len(clean))
print("   %4d  a line that LOOKS exported - read each one" % len(suspect))
print("   %4d  NO diff for this unit at this commit - see D" % len(empty))
for sha, unit, n, ex in suspect:
    print("     %s  %-28s %3d lines   %s"
          % (sha, unit, n, ex[0].strip()[:58]))
for sha, unit in empty:
    print("     %s  %-28s  no diff" % (sha, unit))

# -------------------------------------------- B. the classifier is not vacuous
random.seed(7)
sample = random.sample(moved, min(120, len(moved)))
mflag = sum(1 for sha, unit, d, v in sample if classify(unit, sha)[1])
print()
print("B. the same classifier on 120 propagating events: %d flagged" % mflag)
print("   near zero here would mean A proves nothing")

# -------------------------------------------- C. the largest holds
print()
print("C. the ten largest AVOIDED diffs that flagged nothing")
for sha, unit, n in sorted(clean, key=lambda r: -r[2])[:10]:
    print("   %s  %-40s %4d changed lines" % (sha, unit, n))

# -------------------------------------------- D. where the walk can lie
# `git log -1 <sha> -- <pathspec>` walks to an ancestor when the commit's own
# diff matches nothing. Any commit with no A/M file at all triggers it.
print()
print("D. commits whose own diff has NO added-or-modified file")
print("   (the harness's old `git log -1` reported an ANCESTOR's files here)")
# NOT from HEAD. The replay leaves the clone detached at whatever commit it
# stopped on, and why-refused.sh moves it again, so a walk from HEAD covers
# a prefix of the history and quietly reports a smaller number. The tip the
# replay itself walked is the clone's default branch.
tip = (git("rev-parse", "--verify", "--quiet", "refs/remotes/origin/HEAD").strip()
       or git("rev-parse", "--verify", "--quiet", "refs/heads/master").strip()
       or "HEAD")
shas = git("log", "--first-parent", "--reverse", "--format=%H", tip,
           "--", ".", ":!**/testdata/**").split()
bad = []
for s in shas:
    if not git("show", "--first-parent", "--format=", "--name-only",
               "--diff-filter=AM", s, "--", ".", ":!**/testdata/**").split():
        bad.append(s)
for s in bad:
    sub = git("log", "-1", "--format=%h %s", s).strip()
    ev = [r for r in rows if s.startswith(r[0])]
    print("   %-52s %s" % (sub[:52],
                           ", ".join(r[1] + " " + r[3] for r in ev) or "no events"))
print("   %d such commits of %d" % (len(bad), len(shas)))

# -------------------------------------------- E. the refusals
print()
print("E. the refusals, by unit")
ref = {}
for sha, unit, dig, v in rows:
    if v == "REFUSED":
        ref[unit] = ref.get(unit, 0) + 1
for unit, n in sorted(ref.items(), key=lambda kv: -kv[1]):
    print("   %4d  %s" % (n, unit))
print("   a refusal needs its own `go list -export` to say WHY; run")
print("   experiments/055-a-go-history-replayed/why-refused.sh " + WORK)
