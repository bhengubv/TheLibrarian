"""Audit an ArkTS replay's AVOIDED events. Reads only.

The same gate as java-audit.py and for the same reason: a false AVOIDED is the
defect that fails in the flattering direction, and this project has caught four
routes doing it.

What counts as visible is wider here than anywhere else in the range, and
[045](../045-declared-interfaces/RESULT.md) is why: a `.d.ets` carries PRIVATE
member names, because a private member decides class assignability in ArkTS.
So every member of an exported type is part of the surface, and there is no
`private` exclusion to make - the opposite of Java, where `private` is the one
thing no other file can read.

    python arkts-audit.py <fixture> <scope> <work-dir>...

Several work directories because a sliced replay has one per slice; the
fixture gives the global commit order.
"""

import io
import os
import random
import re
import subprocess
import sys

# A source line can hold any language's text, and this prints excerpts of
# them. On a cp1252 console that killed the run after section A with a
# UnicodeEncodeError - the two control sections, which are what make
# section A mean anything, never ran at all.
sys.stdout.reconfigure(encoding="utf-8", errors="replace")

FIXTURE = sys.argv[1].replace("\\", "/")
SCOPE = sys.argv[2]
WORKS = [w.replace("\\", "/") for w in sys.argv[3:]]


def git(*args):
    p = subprocess.run(("git", "-C", FIXTURE) + args, capture_output=True)
    return p.stdout.decode("utf-8", "replace")


# A changed line that could be part of what a dependent sees.
VISIBLE = [
    re.compile(r"^\s*export\b"),                                   # stated
    re.compile(r"^\s*(declare|public|protected|private)\b"),       # all of them
    re.compile(r"^\s*@[A-Z]\w*"),                                  # a decorator
    re.compile(r"^\s*(abstract\s+)?(class|interface|enum|struct|type|namespace)\s"),
    re.compile(r"^\s{2,4}[A-Za-z_$][\w$]*\s*[?!]?\s*[:(]"),        # a member
    re.compile(r"^\s{2,4}(get|set)\s+[A-Za-z_$]"),                 # an accessor
    re.compile(r"^\s*[A-Z][A-Z0-9_]{2,}\s*[,=]"),                  # an enum member
]
STATEMENT = re.compile(
    r"^\s*(return|if|else|for|while|do|switch|case|default:|break|continue|"
    r"throw|new|try|catch|finally|this\.|super\.|await|console\.|}|\)|\{)")
CONTINUATION = re.compile(r"^\s*([.&|?:+]|\"|'|`|\w+\s*[,)]\s*;?\s*$)")

BLOBS = {}


def depths(rev, path):
    """Brace depth at the start of every line, 1-based. See java-audit.py."""
    key = (rev, path)
    if key in BLOBS:
        return BLOBS[key]
    text = git("show", "%s:%s" % (rev, path))
    out = [0]
    depth = 0
    for line in text.split("\n"):
        out.append(depth)
        stripped = re.sub(r"//.*$", "", line)
        depth += stripped.count("{") - stripped.count("}")
    BLOBS[key] = out
    return out


def classify(unit, sha):
    raw = git("diff", "--unified=0", sha + "^", sha, "--", unit)
    changed = []
    cur = None
    old_at = new_at = 0
    for line in raw.split("\n"):
        if line.startswith("+++ b/"):
            cur = line[6:].strip()
            continue
        if line.startswith("--- ") or line.startswith("+++ "):
            continue
        if line.startswith("@@"):
            m = re.match(r"@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@", line)
            if m:
                old_at, new_at = int(m.group(1)), int(m.group(2))
            continue
        if not line or line[0] not in "+-" or cur is None or cur != unit:
            continue
        side = line[0]
        changed.append((side, new_at if side == "+" else old_at, line))
        if side == "+":
            new_at += 1
        else:
            old_at += 1

    flagged = []
    for side, at, l in changed:
        body = l[1:]
        if STATEMENT.search(body) or CONTINUATION.search(body):
            continue
        if not any(p.search(body) for p in VISIBLE):
            continue
        table = depths(sha if side == "+" else sha + "^", unit)
        if at < len(table) and table[at] > 1:
            continue
        flagged.append(l)
    return [l for _, _, l in changed], flagged


order = {}
for i, sha in enumerate(git("log", "--first-parent", "--reverse", "--format=%H",
                            "--", SCOPE).split()):
    order[sha[:8]] = i

rows = []
for w in WORKS:
    path = os.path.join(w, "events.tsv")
    if not os.path.exists(path):
        print("no events.tsv under " + w)
        continue
    for line in io.open(path, encoding="utf-8"):
        f = line.rstrip("\n").split("\t")
        if len(f) == 4 and f[0] in order:
            rows.append((order[f[0]], f[0], f[1], f[2]))
rows.sort()

last = {}
avoided, moved = [], []
refused = 0
for _, sha, unit, digest in rows:
    if digest == "-":
        refused += 1
        continue
    if unit in last:
        (avoided if digest == last[unit] else moved).append((sha, unit))
    last[unit] = digest

print("events in file %d   avoided %d   propagates %d   refused %d"
      % (len(rows), len(avoided), len(moved), refused))

clean, suspect, empty = [], [], []
for sha, unit in avoided:
    changed, flagged = classify(unit, sha)
    if not changed:
        empty.append((sha, unit))
    elif flagged:
        suspect.append((sha, unit, len(changed), flagged[:4]))
    else:
        clean.append((sha, unit, len(changed)))

print()
print("A. every AVOIDED event, by what its diff touched")
print("   %4d  nothing a dependent sees - bodies, comments, local code" % len(clean))
print("   %4d  a line that LOOKS visible - read each one" % len(suspect))
print("   %4d  NO diff for this unit at this commit" % len(empty))
for sha, unit, n, ex in suspect[:40]:
    print("     %s  %-40s %3d lines   %s"
          % (sha, unit.split("/")[-1], n, ex[0].strip()[:50]))
if len(suspect) > 40:
    print("     ... and %d more" % (len(suspect) - 40))

random.seed(7)
sample = random.sample(moved, min(60, len(moved)))
mflag = sum(1 for sha, unit in sample if classify(unit, sha)[1])
print()
print("B. the same classifier on %d propagating events: %d flagged"
      % (len(sample), mflag))
print("   near zero here would mean A proves nothing")

print()
print("C. the ten largest AVOIDED diffs that flagged nothing")
for sha, unit, n in sorted(clean, key=lambda r: -r[2])[:10]:
    print("   %s  %-56s %4d changed lines" % (sha, unit, n))
