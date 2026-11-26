# Experiment 067, the gate: a key rebuilt from header surfaces, across a
# history, with OBJECT BYTES as ground truth.
#
# WHY OBJECT BYTES AND NOT A VERDICT OF OUR OWN. 010 established the only
# evidence this project accepts for a missed change: run the change patterns
# against what the compiler actually produced, and count. Its own numbers, over
# 290 decisions: 28 units the compiler moved, closure moved 286 and wasted 258,
# preprocessed moved 188 and wasted 160, declarations moved 30 and wasted 2,
# and WRONG was 0 for all three. A scheme is not judged by whether its keys
# look sensible. It is judged by whether an object moved when its key did not.
#
# THE FOUR CLASSES, per unit per commit, and only one of them is fatal:
#
#   HELD    the key did not move and the object did not move. The right
#           answer, and the one that saves the compile.
#   MOVED   the key moved and the object moved. Also right: the rebuild
#           noticed, and the compile had to happen anyway.
#   WASTED  the key moved and the object did not. Not wrong - a compile
#           happened that need not have - and the quantity that decides
#           whether this lever is worth anything.
#   WRONG   the object moved and the key did not. A stale object served as
#           current. ZERO IS THE ONLY PASS, and a single one closes the lever
#           no matter what the cost columns say.
#
# TWO CLASSES THAT ARE NOT VERDICTS, and leaving them out would be the
# arithmetic trick this project keeps catching:
#
#   PARSED  the unit's own bytes moved. The fingerprint misses, the timestamp
#           rule rebuilds, and a key rebuilt from a stale `own` would be a
#           lie - which is why `own` is recorded and compared here rather
#           than trusted. These units are a cost, never a saving.
#   REFUSED `rebuild_key` would not answer: a header no surface reached, a
#           macro that moved, two parsers, or a name two surfaces disagree
#           about. Also a cost. A scheme whose refusals cover every unit is
#           the timestamp rule with extra steps, and this column is what
#           shows that rather than hiding it inside a pass.
#
# AND THE COST, WHICH IS THE WHOLE POINT. The inequality is D < C(1 - R/S): a
# derivation has to cost less than a compile times the fraction of rebuilds
# avoided. 037 measured the bar at 74.8% on this fixture and the route at
# 1.21x, because it asked 333 questions to avoid 249 compiles. Here the
# questions are counted: header parses and refused units, against the unit
# parses they replace and the compiles they avoid.
import hashlib
import os
import subprocess
import sys
import time

BIN = os.environ["BIN"]
TREE = os.environ["TREE"]
WORK = os.environ["WORK"]
CC = os.environ["CC_DRIVER"]
COMMIT = os.environ["COMMIT"]
COMMITS = int(os.environ["COMMITS"])
HEADERS = os.environ["HEADERS"]
FLAGS_PY = os.path.join(
    os.path.dirname(os.path.abspath(__file__)),
    "..",
    "066-the-surface-per-header",
    "flags.py",
)


def die(why):
    print("ABORTED: %s" % why, file=sys.stderr)
    raise SystemExit(1)


def run(argv, cwd=None):
    return subprocess.run(
        argv,
        cwd=cwd,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        errors="replace",
    )


def git(*args):
    r = run(["git"] + list(args), cwd=TREE)
    if r.returncode != 0:
        die("git %s: %s" % (" ".join(args), r.stdout.strip()))
    return r.stdout


def sha(path):
    try:
        with open(path, "rb") as f:
            return hashlib.sha256(f.read()).hexdigest()[:16]
    except OSError:
        return None


# ----------------------------------------------------------------- the range
#
# OLDEST FIRST, ending at COMMIT. Each step asks about the move from one commit
# to the next, which is the question a build answers: the tree was this, it is
# now that, what has to be rebuilt.
line = git("log", "--format=%H", "-n", str(COMMITS), COMMIT)
commits = [c for c in line.split() if c]
commits.reverse()
if len(commits) < 2:
    die("a history of %d commit(s) has no step in it" % len(commits))
print("commits: %d, %s..%s" % (len(commits), commits[0][:8], commits[-1][:8]))

header_rel = [r.strip() for r in open(HEADERS) if r.strip()]


def configure():
    """The project's own compile lines, re-read at every commit.

    NOT READ ONCE AND REUSED. A commit can add a unit or change a flag, and a
    harness holding the first commit's answer would compile one tree and ask
    about another. It costs a cmake per commit and buys the right to say the
    units are the build's units.
    """
    r = run(
        [
            "cmake",
            "-S",
            ".",
            "-B",
            "build",
            "-G",
            "Ninja",
            "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON",
            "-DCMAKE_BUILD_TYPE=Release",
        ],
        cwd=TREE,
    )
    cdb = os.path.join(TREE, "build", "compile_commands.json")
    if r.returncode != 0 or not os.path.exists(cdb):
        return None, "cmake: %s" % " / ".join(r.stdout.strip().splitlines()[-2:])
    r = run([sys.executable, FLAGS_PY, cdb, TREE, WORK])
    if r.returncode != 0:
        return None, "flags.py: %s" % r.stdout.strip()
    units = [u.strip() for u in open(os.path.join(WORK, "units.txt")) if u.strip()]
    flags = open(os.path.join(WORK, "flags.txt")).read().split()
    return (units, flags), None


def objects(units, flags, where):
    """Compile every unit and hash what came out.

    THE GROUND TRUTH, AND IT IS NOT FREE: this is a full build of the fixture
    at every commit. A gate that asked something cheaper would be asking about
    its own opinion.
    """
    os.makedirs(where, exist_ok=True)
    out = {}
    failed = []
    started = time.monotonic()
    for u in units:
        obj = os.path.join(where, hashlib.sha256(u.encode()).hexdigest()[:16] + ".o")
        r = run([CC] + flags + ["-c", u, "-o", obj])
        if r.returncode != 0:
            failed.append((u, r.stdout.strip().splitlines()[-1:]))
            continue
        out[u] = sha(obj)
    return out, failed, time.monotonic() - started


def header_args():
    args = []
    for rel in header_rel:
        p = os.path.join(TREE, rel)
        if os.path.exists(p):
            args += ["--header", p]
    return args


def rebuild_check(extra, flags):
    """THIS COMMIT'S FLAGS, not the first commit's.

    The parse and the compile have to be under the same flags or a key that
    moved says nothing about an object that moved. The first draft of this
    harness read the flags once, from the environment, and would have compiled
    each commit with its own flags while parsing every commit with the oldest.
    """
    argv = [BIN, "rebuild-check"] + extra + ["--root", TREE, "--"] + [CC] + flags
    started = time.monotonic()
    r = run(argv)
    return r, time.monotonic() - started


def verdicts(text):
    """What `rebuild-check --from` said, per unit.

    Parsed from the rows the command prints rather than from a format invented
    for this harness: one producer of these words, and a change to them shows
    up here as units nobody classified rather than as a silent zero. The count
    is checked against the units asked about, below.
    """
    out = {}
    for line in text.splitlines():
        f = line.split()
        if len(f) < 3 or not f[0].startswith("/"):
            continue
        if "same key" in line:
            out[f[0]] = ("same", f[-1])
        elif "MOVED" in line:
            out[f[0]] = ("moved", f[-1])
        elif "must be parsed" in line:
            out[f[0]] = ("refused", line.split("must be parsed:", 1)[1].strip())
    return out


# -------------------------------------------------------------- the walk
total = {"HELD": 0, "MOVED": 0, "WASTED": 0, "WRONG": 0, "PARSED": 0, "REFUSED": 0}
wrong_rows = []
cost = {"rebuild": 0.0, "record": 0.0, "compile": 0.0}
steps = 0
prev = None  # (record path, unit -> source sha, unit -> object sha)

for n, commit in enumerate(commits):
    git("checkout", "-q", commit)
    conf, why = configure()
    if conf is None:
        print("%2d %s  SKIP  %s" % (n, commit[:8], why))
        continue
    units, flags = conf
    sources = {u: sha(u) for u in units}
    objs, failed, compile_s = objects(units, flags, os.path.join(WORK, "obj", commit[:8]))
    cost["compile"] += compile_s
    if failed:
        # A unit that will not compile has no ground truth at this commit, and
        # a gate over the units that happened to compile is a gate that cannot
        # fail. Said, counted, and excluded from this step only.
        print(
            "%2d %s  note: %d unit(s) would not compile here, excluded from this step"
            % (n, commit[:8], len(failed))
        )

    if prev is not None:
        prev_record, prev_sources, prev_objs = prev
        r, secs = rebuild_check(["--from", prev_record] + header_args(), flags)
        cost["rebuild"] += secs
        said = verdicts(r.stdout)
        with open(os.path.join(WORK, "from-%s.log" % commit[:8]), "w") as f:
            f.write(r.stdout)

        step = {k: 0 for k in total}
        unclassified = []
        for u in units:
            if u not in prev_sources or u not in prev_objs or u not in objs:
                continue  # new or unbuildable at one end: no step to judge
            if sources[u] != prev_sources[u]:
                step["PARSED"] += 1
                continue
            moved_object = objs[u] != prev_objs[u]
            verdict = said.get(u)
            if verdict is None:
                unclassified.append(u)
                continue
            if verdict[0] == "refused":
                step["REFUSED"] += 1
            elif verdict[0] == "moved":
                step["WASTED" if not moved_object else "MOVED"] += 1
            else:
                if moved_object:
                    step["WRONG"] += 1
                    wrong_rows.append((commit[:8], u, verdict[1]))
                else:
                    step["HELD"] += 1
        if unclassified:
            # NOT SILENT. A unit the command said nothing about is a question
            # not asked, and `tools/all.sh` exists because this project has
            # counted those as answers before.
            print(
                "%2d %s  note: %d unit(s) got no row from rebuild-check: %s"
                % (
                    n,
                    commit[:8],
                    len(unclassified),
                    ", ".join(os.path.basename(u) for u in unclassified[:4]),
                )
            )
        for k in step:
            total[k] += step[k]
        steps += 1
        print(
            "%2d %s  held %3d  moved %3d  wasted %3d  WRONG %3d  parsed %3d  refused %3d  (%.1fs)"
            % (
                n,
                commit[:8],
                step["HELD"],
                step["MOVED"],
                step["WASTED"],
                step["WRONG"],
                step["PARSED"],
                step["REFUSED"],
                secs,
            )
        )

    # THIS COMMIT'S RECORD, for the next step - and the control again, because
    # writing it parses every unit and compares the two keys. The agreement
    # question is therefore asked once per commit rather than once per run.
    record = os.path.join(WORK, "record-%s.txt" % commit[:8])
    r, secs = rebuild_check(units + header_args() + ["--record", record], flags)
    cost["record"] += secs
    with open(os.path.join(WORK, "record-%s.log" % commit[:8]), "w") as f:
        f.write(r.stdout)
    if r.returncode != 0 or not os.path.exists(record):
        last = r.stdout.strip().splitlines()[-3:]
        die(
            "at %s the control failed or wrote no record, so the next step would "
            "compare against nothing: %s" % (commit[:8], " / ".join(last))
        )
    prev = (record, sources, objs)

# ------------------------------------------------------------------ the answer
print()
print("==== %d step(s) over %d commit(s) ====" % (steps, len(commits)))
if steps == 0:
    die("no step was judged, so nothing was measured")
judged = sum(total[k] for k in total)
print("  HELD    %5d  key held, object held - the compile this saves" % total["HELD"])
print("  MOVED   %5d  key moved, object moved - noticed, and right" % total["MOVED"])
print("  WASTED  %5d  key moved, object held - a compile that need not have run" % total["WASTED"])
print("  WRONG   %5d  object moved, key held - a stale object served" % total["WRONG"])
print("  PARSED  %5d  the unit's own bytes moved; it is compiled anyway" % total["PARSED"])
print("  REFUSED %5d  rebuild_key would not answer; the unit is parsed" % total["REFUSED"])
print("  total   %5d decisions" % judged)
print()
print(
    "  cost    %.1fs rebuilding from records, %.1fs parsing to write them, %.1fs compiling"
    % (cost["rebuild"], cost["record"], cost["compile"])
)
answered = total["HELD"] + total["MOVED"] + total["WASTED"] + total["WRONG"]
if answered:
    print(
        "          %d of %d decisions answered without parsing the unit (%.1f%%)"
        % (answered, judged, 100.0 * answered / judged)
    )
print()
if total["WRONG"]:
    print("GATE FAIL - %d object(s) moved while the rebuilt key held:" % total["WRONG"])
    for commit, unit, detail in wrong_rows[:20]:
        print("  %s  %s  %s" % (commit, unit, detail))
    print()
    print(
        "This closes the lever. A key that does not move when the object moves "
        "serves a stale object, and no cost column above is worth anything "
        "against that."
    )
    raise SystemExit(1)
print("GATE PASS - no object moved while its rebuilt key held, over %d decisions" % judged)
print()
print(
    "WHAT THIS DOES AND DOES NOT EARN. It earns the index the right to consult "
    "a header's surface, which 066 said it did not have. It does NOT say the C "
    "row is green: that is 037's replay, wall time against the timestamp rule, "
    "and the figures above are what it would be run to confirm."
)
