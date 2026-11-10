"""Audit a Java replay's AVOIDED events. Reads only.

A false AVOIDED is the defect that fails in the FLATTERING direction: the
unit's bytes changed in a way a dependent compiles against, and the surface
held anyway. This project has now found four routes doing exactly that, Java's
own `javap -public` among them, so enumerating the class is not optional.

Every AVOIDED event's diff is classified, and any changed line that could be
part of what another file can SEE is flagged to be read by hand. What another
file can see, for Java, is everything except `private` - a sibling in the same
package reads package-private members and a subclass anywhere reads protected
ones, which is why the route asks javap for `-package`.

The classifier is deliberately crude and over-flags: a local variable
declaration inside a method body looks exactly like a package-private field,
and telling them apart needs a parser. That is the right way round. A flag
costs one diff to read; a miss costs the figure.

    python java-audit.py <fixture> <scope> <work-dir>...

Several work directories because a sliced replay has one per slice; their
events are read together and the fixture gives the global commit order.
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


# A changed line that could be part of what another FILE can see. Java's unit
# here is the file, so that is everything a sibling or a subclass reads:
# public, protected and package-private alike.
VISIBLE = [
    re.compile(r"^\s*(public|protected)\s"),                      # stated
    re.compile(r"^\s*(abstract\s+|final\s+|sealed\s+|static\s+)*"
               r"(class|interface|enum|record|@interface)\s"),     # a type
    re.compile(r"^\s*(static|final|abstract|synchronized|default|"
               r"transient|volatile|native)\b.*[;({]"),            # a member
    re.compile(r"^\s{2,}[A-Za-z_$][\w$<>,.\[\]]*(\s*\.\s*\w+)*\s+"
               r"[a-zA-Z_$]\w*\s*[;=(]"),                          # bare member
    re.compile(r"^\s+[A-Z][A-Z0-9_]{2,}\s*[,;(]"),                 # enum constant
    re.compile(r"^\s*throws\s"),                                   # a signature's tail
]
# `private` is the one thing no other file can reach, so a line that says so
# is not a change to the surface however else it reads.
PRIVATE = re.compile(r"\bprivate\b")

# A STATEMENT, not a declaration. The bare-member pattern above cannot tell
# `Comment comment = new Comment(…)` inside a method from a package-private
# field, and a first pass flagged 812 of 1909 avoided events on exactly that -
# `return text;` among them, because `return` reads as a type and `text` as a
# name. A gate that flags 43% of its input is not a gate.
#
# So a line whose first word can only begin a statement is not a declaration.
# This is still crude and still over-flags a local declaration with a plain
# type, which is the right way round.
STATEMENT = re.compile(
    r"^\s*(return|if|else|for|while|do|switch|case|default:|break|continue|"
    r"throw|new|try|catch|finally|assert|this|super|synchronized\s*\(|"
    r"System\.|}|\)|\{)")
# A line that is only a continuation - an argument, a chained call, a string -
# cannot be a declaration either.
CONTINUATION = re.compile(r"^\s*([.&|?:+]|\"|'|\w+\s*[,)]\s*;?\s*$)")


BLOBS = {}


def depths(rev, path):
    """Brace depth at the start of every line of a file, 1-based.

    A member of a type sits at depth 1 - inside the type's own braces and
    nothing else. A local variable sits at 2 or more, inside a method. Nothing
    else separates `StringBuilder commentAccum = null;` in a method body from a
    package-private field, and the first two passes of this audit flagged 812
    and then 711 of 1909 events on exactly that confusion.

    Crude in the ways a regex is crude: a brace inside a string literal or a
    comment counts. Those are rare in Java and they only ever move a line
    DEEPER, which drops a flag rather than inventing one - so the error is in
    the direction that costs a read, not the direction that hides a miss.
    """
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
    """(changed lines in the unit's own file, the subset that looks visible)"""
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
        at = new_at if side == "+" else old_at
        changed.append((side, at, line))
        if side == "+":
            new_at += 1
        else:
            old_at += 1

    flagged = []
    for side, at, l in changed:
        body = l[1:]
        if PRIVATE.search(body):
            continue
        if STATEMENT.search(body) or CONTINUATION.search(body):
            continue
        if not any(p.search(body) for p in VISIBLE):
            continue
        # At the type's own level, or inside a method?
        rev = sha if side == "+" else sha + "^"
        table = depths(rev, unit)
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

# The verdicts are recomputed here for the same reason merge.sh recomputes
# them: a slice starts with an empty table, so its own "first" and "AVOIDED"
# are slice-local. The digests are not.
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

# ------------------------------------------- A. every AVOIDED event, all of them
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
print("   %4d  nothing another file can see - bodies, comments, private members"
      % len(clean))
print("   %4d  a line that LOOKS visible - read each one" % len(suspect))
print("   %4d  NO diff for this unit at this commit" % len(empty))
for sha, unit, n, ex in suspect[:40]:
    print("     %s  %-46s %3d lines   %s"
          % (sha, unit.split("/")[-1], n, ex[0].strip()[:52]))
if len(suspect) > 40:
    print("     ... and %d more, all of them in the events file" % (len(suspect) - 40))
for sha, unit in empty[:10]:
    print("     %s  %-46s  no diff" % (sha, unit.split("/")[-1]))

# ------------------------------------------- B. the classifier is not vacuous
random.seed(7)
sample = random.sample(moved, min(120, len(moved)))
mflag = sum(1 for sha, unit in sample if classify(unit, sha)[1])
print()
print("B. the same classifier on %d propagating events: %d flagged"
      % (len(sample), mflag))
print("   near zero here would mean A proves nothing")

# ------------------------------------------- C. the largest holds
print()
print("C. the ten largest AVOIDED diffs that flagged nothing")
for sha, unit, n in sorted(clean, key=lambda r: -r[2])[:10]:
    print("   %s  %-52s %4d changed lines" % (sha, unit, n))
