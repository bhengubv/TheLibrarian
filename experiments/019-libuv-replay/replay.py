"""Experiment 019 - replaying real C history over a graph of translation units.

Plan 4 item C. `librarian replay --graph` is .NET-shaped: it walks
`ProjectReference` edges and shells `dotnet build`. For C there are no project
edges. The graph is translation units, the edges are each unit's include
closure, and the stale set is per unit rather than per project.

THE THREE THINGS THE PLAN SAYS HAVE TO HOLD, AND HOW EACH IS DONE HERE.

The unit list and flags come from the project. Every commit is configured with
cmake and the units are read from `compile_commands.json`. 016 showed a glob of
`src/` gives 87 units where a Windows build compiles 37, so a glob would be
measuring a library nobody builds. Only the `uv_a` target is replayed: cmake
emits the same 37 units twice, once per library target, and counting both would
double every figure.

Identity is never worse than the timestamp rule on any commit. This is a
correctness claim, not a performance one, so it is checked per unit and not per
count: REBUILT must be a subset of STALE. A count cannot see identity rebuilding
something the timestamp rule would have left alone. If the subset check fails
the run says so and exits non-zero.

Link time is reported. Every figure this project has published counts compiles.
libuv builds a library, and a ratio that leaves out the archive step is not a
build system's ratio.

WHAT STALE MEANS HERE, AND WHY IT IS NOT "EVERYTHING".

A replay checks out each commit, which is what CI does and what switching
branches does. `git checkout` rewrites only the files that differ, so what goes
stale is every unit whose dependency closure contains a file this commit
touched. The closure comes from the compiler's own `-MM` output, not from
reading `#include` lines, because `#if` decides what is included and `#if` is
evaluated by the thing we are trying to avoid running.

Getting this wrong in our own favour would be the easiest way to report a
flattering number, so three things are deliberate:

  - A unit with no closure on record is stale. Unknown is never "unchanged".
  - A commit that changes the build files makes every unit stale under both
    rules, because the flags themselves may have moved.
  - The first commit of a range has no predecessor, so every unit is stale and
    the commit is reported but excluded from the totals.

It clones the fixture into a scratch directory and checks out commits THERE.
It writes nothing to either tree.
"""
import csv
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))

LIBUV = os.environ.get("LIBUV", r"C:\Development\repos\reference\libuv")
HEAD_REV = os.environ.get("HEAD_REV", "33395d14")
COMMITS = int(os.environ.get("COMMITS", "25"))
# Compile every recognised unit anyway and compare the bytes. Off by default
# because it does exactly the work identity avoided, so it roughly doubles the
# run; on when the question is whether identity is right rather than cheap.
VERIFY = os.environ.get("VERIFY_OBJECTS", "") not in ("", "0", "no")

BUILDTOOLS = os.environ.get(
    "BUILDTOOLS",
    r"C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools")
MSVC = os.environ.get("MSVC", "14.51.36231")
WINSDK = os.environ.get("WINSDK", r"C:\Program Files (x86)\Windows Kits\10")
SDKVER = os.environ.get("SDKVER", "10.0.26100.0")
LLVM = os.environ.get(
    "LLVM",
    r"C:\Users\user\AppData\Local\Programs\Swift\Toolchains"
    r"\6.4.1+Asserts\usr\bin")

CMAKE = os.environ.get("CMAKE", os.path.join(
    BUILDTOOLS, "Common7", "IDE", "CommonExtensions", "Microsoft", "CMake",
    "CMake", "bin", "cmake.exe"))
NINJA = os.environ.get("NINJA", os.path.join(
    BUILDTOOLS, "Common7", "IDE", "CommonExtensions", "Microsoft", "CMake",
    "Ninja", "ninja.exe"))
CLANG_CL = os.path.join(LLVM, "clang-cl.exe")
LLVM_LIB = os.path.join(LLVM, "llvm-lib.exe")
LIBRARIAN = os.environ.get(
    "LIBRARIAN", os.path.join(ROOT, "target", "release", "librarian.exe"))

SCRATCH = os.path.join(tempfile.gettempdir(), "librarian-019")
WORK = os.path.join(SCRATCH, "libuv-work")
BUILD = os.path.join(SCRATCH, "cmake")
CATALOGUE = os.path.join(SCRATCH, "catalogue")
LOCK = os.path.join(SCRATCH, "run.lock")
CSV_PATH = os.path.join(SCRATCH, "commits.csv")
LOGS = os.path.join(SCRATCH, "logs")

# Files that, when touched, can change the unit list or the flags. A commit
# touching one of these is re-configured and treated as stale everywhere.
BUILD_FILES = ("CMakeLists.txt", "cmake/")


def fwd(p):
    return p.replace("\\", "/")


def toolchain_env():
    """The declared toolchain, identical to experiment 018's, so the builds in
    this replay are the builds that experiment proved buildable."""
    env = dict(os.environ)
    env["INCLUDE"] = ";".join([
        os.path.join(BUILDTOOLS, "VC", "Tools", "MSVC", MSVC, "include"),
        os.path.join(WINSDK, "Include", SDKVER, "ucrt"),
        os.path.join(WINSDK, "Include", SDKVER, "um"),
        os.path.join(WINSDK, "Include", SDKVER, "shared"),
        os.path.join(WINSDK, "Include", SDKVER, "winrt"),
    ])
    env["LIB"] = ";".join([
        os.path.join(BUILDTOOLS, "VC", "Tools", "MSVC", MSVC, "lib", "x64"),
        os.path.join(WINSDK, "Lib", SDKVER, "ucrt", "x64"),
        os.path.join(WINSDK, "Lib", SDKVER, "um", "x64"),
    ])
    return env


ENV = None  # filled in main, so a missing toolchain fails once and loudly


def git(*args, check=True):
    r = subprocess.run(["git", "-C", WORK, *args], capture_output=True,
                       text=True)
    if check and r.returncode != 0:
        sys.exit(f"git {' '.join(args[:2])} failed: {r.stderr.strip()}")
    return r.stdout.strip()


def checkout(sha):
    """Check out sha and prove it.

    A failed checkout that goes unnoticed measures the previous commit's tree
    and files the result under this commit's sha. Experiment 018 lost a whole
    run to exactly that.
    """
    lock = os.path.join(WORK, ".git", "index.lock")
    if os.path.exists(lock):
        sys.exit(f"{lock} exists: another git is running, or a previous run "
                 f"was killed")
    git("checkout", "--quiet", "--force", sha)
    git("clean", "-xfdq")
    at = git("rev-parse", "HEAD")
    if at != sha:
        sys.exit(f"asked for {sha} and the tree is at {at or '<unknown>'}")


def configure():
    """Configure with cmake and return (units, flags) read from the project."""
    shutil.rmtree(BUILD, ignore_errors=True)
    log = os.path.join(LOGS, "configure.log")
    with open(log, "w", encoding="utf-8", errors="replace") as f:
        rc = subprocess.call([
            CMAKE, "-G", "Ninja", "-S", fwd(WORK), "-B", fwd(BUILD),
            "-DCMAKE_MAKE_PROGRAM=" + fwd(NINJA),
            "-DCMAKE_C_COMPILER=" + fwd(CLANG_CL),
            "-DCMAKE_CXX_COMPILER=" + fwd(CLANG_CL),
            "-DCMAKE_LINKER=" + fwd(os.path.join(LLVM, "lld-link.exe")),
            "-DCMAKE_AR=" + fwd(LLVM_LIB),
            "-DCMAKE_RC_COMPILER=" + fwd(
                os.path.join(WINSDK, "bin", SDKVER, "x64", "rc.exe")),
            "-DCMAKE_BUILD_TYPE=Release",
            "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON",
            "-DBUILD_TESTING=OFF",
            "-DENABLE_CLANG_TIDY=OFF",
            "-DCMAKE_POLICY_VERSION_MINIMUM=3.10",
        ], stdout=f, stderr=subprocess.STDOUT, env=ENV, cwd=SCRATCH)
    if rc != 0:
        return None, None
    return read_compile_commands()


def read_compile_commands():
    """The unit list and the flags, from the project rather than from a glob.

    Only the static target. cmake emits every unit twice, once for `uv` and
    once for `uv_a`, with identical flags; replaying both would double every
    count and halve nothing.
    """
    p = os.path.join(BUILD, "compile_commands.json")
    if not os.path.exists(p):
        return None, None
    entries = [e for e in json.load(open(p, encoding="utf-8"))
               if "uv_a.dir" in e.get("output", "").replace("\\", "/")
               or "uv_a.dir" in e.get("command", "").replace("\\", "/")]
    if not entries:
        return None, None

    units, flagsets = [], set()
    for e in entries:
        units.append(os.path.normpath(e["file"]))
        flagsets.add(tuple(shared_flags(e["command"])))
    # One flag list for the whole target, or we are not looking at one target.
    # A silent disagreement here would mean the key was computed under flags
    # the unit was not compiled with.
    if len(flagsets) != 1:
        sys.exit(f"the {len(entries)} units of uv_a disagree about their flags "
                 f"in {len(flagsets)} ways; this harness assumes one target "
                 f"means one flag list")
    units.sort()
    flags = list(next(iter(flagsets)))
    # ONE FLAG THE PROJECT DOES NOT SET, AND WHY IT IS NOT CHEATING.
    #
    # libuv's cmake flags produce objects that are not reproducible: two
    # compiles of the same unit differ by one byte at offset 4, which is the
    # COFF header's TimeDateStamp. Experiment 008 established this and
    # docs/TOOLCHAINS.md records it. Without the flag there is no such thing as
    # "the object this input produces", so there is nothing for content
    # identity to be the identity OF, and the verification below can never
    # pass.
    #
    # It is appended to both arms, for every commit, and it changes no code
    # generation - only whether the wall clock is written into the header. The
    # first run of this experiment left it out and reported 852 missed changes,
    # 37 of them on commits where nothing had changed at all.
    flags.append("-mno-incremental-linker-compatible")
    return units, flags


def shared_flags(command):
    """Everything from a cmake compile command except what is per unit.

    Dropped: the compiler itself, the source, the object path (`/Fo`), and the
    PDB path (`/Fd`). The PDB matters beyond tidiness - experiment 008 showed
    debug information defeats content identity, because the object embeds its
    own absolute path and the whole command line.
    """
    parts = command.split()
    out, i = [], 1
    while i < len(parts):
        p = parts[i]
        low = p.lower()
        if low.startswith(("/fo", "-fo", "/fd", "-fd", "/fs", "-fs")):
            i += 1
            continue
        if p == "-c":
            i += 2       # -c <source>
            continue
        if low.endswith((".c", ".cc", ".cpp")):
            i += 1
            continue
        out.append(p)
        i += 1
    return out


def closure(unit, flags):
    """The project headers this unit reads, from the compiler's own -MM.

    `/clang:-MM` and not `-MM`: clang-cl ignores the latter with a warning and
    prints no rule at all, so the closure would come back empty and every unit
    would look untouched by every header change.
    """
    r = subprocess.run([CLANG_CL, *flags, "/clang:-MM", unit],
                       capture_output=True, text=True, env=ENV, cwd=SCRATCH)
    if r.returncode != 0 or not r.stdout.strip():
        return None
    text = r.stdout.replace("\\\r\n", " ").replace("\\\n", " ")
    rhs = text.split(":", 2)[-1] if text[1:2] == ":" else text.split(":", 1)[-1]
    files = set()
    for tok in rhs.split():
        tok = tok.strip().rstrip("\\")
        if tok and not tok.endswith(":"):
            files.add(os.path.normpath(tok))
    return files


def relative(path):
    try:
        return fwd(os.path.relpath(path, WORK))
    except ValueError:
        return fwd(path)


def changed_files(prev, sha):
    """What this commit rewrote. --no-renames deliberately.

    With rename detection on, a moved file is reported once at its destination,
    so a file moved out of a directory leaves it looking untouched. The
    timestamp rule sees a deletion and an addition, so we must too. The same
    defect was found and fixed on the managed path in experiment 012.
    """
    out = git("diff", "--name-only", "--no-renames", prev, sha)
    return {fwd(l.strip()) for l in out.splitlines() if l.strip()}


def build_identity(units, flags, per_unit=True):
    """The identity arm: the real `librarian build-c`, not a model of it."""
    args = [LIBRARIAN, "build-c", *units,
            "--root", WORK, "--catalogue", CATALOGUE,
            "--policy", "deferred", "--jobs", "4"]
    if per_unit:
        args.append("--per-unit")
    args += ["--", CLANG_CL, *flags]
    r = subprocess.run(args, capture_output=True, text=True, env=ENV,
                       cwd=SCRATCH)
    if r.returncode != 0:
        return None, r.stderr.strip()[:300] or r.stdout.strip()[-300:]
    verdicts, timing = {}, (0, 0)
    for line in r.stdout.splitlines():
        if line.startswith("unit\t"):
            _, path, verdict, _derived = (line.split("\t") + ["-"])[:4]
            verdicts[os.path.normpath(path)] = verdict
        elif line.startswith("time\t"):
            _, wall, deferred = line.split("\t")
            timing = (int(wall), int(deferred))
    if len(verdicts) != len(units):
        return None, (f"build-c reported {len(verdicts)} verdicts for "
                      f"{len(units)} units")
    return verdicts, timing


def link(units):
    """Archive the objects into the static library, timed.

    The objects are where `native::build` puts them: obj/<stem>.o under the
    root it was given. A missing object is a failure rather than a smaller
    library, because a link of 36 of 37 units is not this library.
    """
    objs = []
    for u in units:
        stem = os.path.splitext(os.path.basename(u))[0]
        o = os.path.join(WORK, "obj", stem + ".o")
        if not os.path.exists(o):
            return None, f"no object for {relative(u)}"
        objs.append(o)
    out = os.path.join(SCRATCH, "libuv_a.lib")
    if os.path.exists(out):
        os.remove(out)
    t0 = time.time()
    r = subprocess.run([LLVM_LIB, "/OUT:" + out, *objs],
                       capture_output=True, text=True, env=ENV, cwd=SCRATCH)
    us = int((time.time() - t0) * 1_000_000)
    if r.returncode != 0:
        return None, r.stderr.strip()[:200]
    return us, out


def determinism_control(unit, flags):
    """Two compiles of one unit must agree, byte for byte, before anything else.

    Run with a pause between them, because the defect this catches is a clock
    written into the object: compiles close enough together would agree by
    accident and the control would pass without testing anything.
    """
    out = []
    for n in (1, 2):
        o = os.path.join(SCRATCH, f"control{n}.o")
        r = subprocess.run([CLANG_CL, *flags, "-c", unit, "-o", o],
                           capture_output=True, text=True, env=ENV, cwd=SCRATCH)
        if r.returncode != 0:
            sys.exit(f"the control unit {relative(unit)} would not compile: "
                     f"{r.stderr.strip()[:200]}")
        out.append(open(o, "rb").read())
        if n == 1:
            time.sleep(1.2)
    if out[0] != out[1]:
        differ = sum(1 for a, b in zip(out[0], out[1]) if a != b)
        first = next((i for i, (a, b) in enumerate(zip(out[0], out[1]))
                      if a != b), -1)
        sys.exit(
            f"the toolchain is not deterministic: two compiles of "
            f"{relative(unit)} differ in {differ} byte(s), first at offset "
            f"{first}. Offset 4 is the COFF header's TimeDateStamp. Nothing "
            f"measured below this would mean anything, so the run stops here.")
    print(f"control: two compiles of {relative(unit)} are byte-identical "
          f"({len(out[0])} bytes), so a served object can be checked against a "
          f"fresh one")


def verify_objects(units, recognised, flags):
    """Compile each recognised unit fresh and compare the bytes.

    The subset check catches identity being WORSE than the timestamp rule. It
    cannot catch identity being WRONG - a unit left on the shelf whose object
    would have come out different is a missed change, and that is the failure
    that matters, because it is silent and it ships.

    So every unit identity declined to rebuild is compiled anyway, into a
    throwaway path, and the bytes are compared against the object that was
    served. This is the whole point of experiment 008's determinism gate being
    green for C: without byte-identical output from identical input there would
    be nothing to compare and no way to run this check at all.

    Returns the list of units whose served object disagrees with a fresh
    compile. It is expensive by construction - it does the work identity
    avoided - and it is a correctness gate rather than a measurement.
    """
    wrong = []
    scratch = os.path.join(SCRATCH, "verify")
    os.makedirs(scratch, exist_ok=True)
    for u in sorted(recognised):
        stem = os.path.splitext(os.path.basename(u))[0]
        served = os.path.join(WORK, "obj", stem + ".o")
        fresh = os.path.join(scratch, stem + ".o")
        if os.path.exists(fresh):
            os.remove(fresh)
        r = subprocess.run([CLANG_CL, *flags, "-c", u, "-o", fresh],
                           capture_output=True, text=True, env=ENV,
                           cwd=SCRATCH)
        if r.returncode != 0 or not os.path.exists(fresh):
            wrong.append((u, "would not compile"))
            continue
        if not os.path.exists(served):
            wrong.append((u, "nothing was served"))
            continue
        with open(served, "rb") as a, open(fresh, "rb") as b:
            if a.read() != b.read():
                wrong.append((u, "served bytes differ from a fresh compile"))
    return wrong


def stems_collide(units):
    """`native::build` writes obj/<stem>.o, flat. Two units with the same stem
    would share one object and the replay would be measuring nonsense."""
    seen = {}
    for u in units:
        stem = os.path.splitext(os.path.basename(u))[0].lower()
        if stem in seen:
            return (seen[stem], u)
        seen[stem] = u
    return None


def main():
    global ENV
    for tool, what in ((CMAKE, "cmake"), (NINJA, "ninja"),
                       (CLANG_CL, "clang-cl"), (LLVM_LIB, "llvm-lib"),
                       (LIBRARIAN, "librarian")):
        if not os.path.exists(tool):
            sys.exit(f"{what} is not at {tool}; build it or set the override")
    ENV = toolchain_env()

    os.makedirs(SCRATCH, exist_ok=True)
    if os.path.exists(LOCK):
        sys.exit(f"{LOCK} exists: another run is in progress or one was killed")
    with open(LOCK, "w", encoding="utf-8") as f:
        f.write(str(os.getpid()))
    os.makedirs(LOGS, exist_ok=True)
    try:
        run()
    finally:
        os.remove(LOCK)


def run():
    if not os.path.isdir(os.path.join(WORK, ".git")):
        print("cloning the fixture into the scratch directory")
        subprocess.check_call(["git", "clone", "--quiet", LIBUV, WORK])
    checkout(git("rev-parse", HEAD_REV))

    history = git("rev-list", "--first-parent", f"-n{COMMITS}",
                  HEAD_REV).splitlines()
    history.reverse()   # oldest first, so the replay reads forwards in time
    print(f"replaying {len(history)} first-parent commits of {LIBUV}, "
          f"oldest first, ending at {HEAD_REV}")
    print(f"catalogue {CATALOGUE} (fresh)")
    shutil.rmtree(CATALOGUE, ignore_errors=True)

    # The control, before any measurement. If the toolchain does not produce
    # the same bytes from the same input, every "missed change" this run could
    # report would be noise and every "recognised" would be unverifiable. 017
    # aborts when its control does not reproduce 011's ratio; this is the same
    # rule applied to the thing that has to be true first.
    control_units, control_flags = configure()
    if control_units is None:
        sys.exit(f"HEAD does not configure; see {LOGS}\\configure.log")
    determinism_control(control_units[0], control_flags)

    rows = []
    closures, last_flags, last_units = {}, None, None
    prev = None
    print()
    print(f"{'#':>3} {'COMMIT':<9} {'DATE':<11} {'UNITS':>5} {'STALE':>5} "
          f"{'REBUILT':>7} {'RECOG':>5} {'WALL':>9} {'LINK':>8}  NOTE")

    for n, sha in enumerate(history, 1):
        checkout(sha)
        date = git("show", "-s", "--format=%cs", sha)
        touched = changed_files(prev, sha) if prev else None

        build_moved = touched is None or any(
            t.startswith(BUILD_FILES) or t == "CMakeLists.txt" for t in touched)
        if build_moved or last_units is None:
            units, flags = configure()
            if units is None:
                print(f"{n:>3} {sha[:8]:<9} {date:<11} "
                      f"{'-':>5} {'-':>5} {'-':>7} {'-':>5} {'-':>9} {'-':>8}"
                      f"  skip: does not configure")
                rows.append(dict(n=n, sha=sha, date=date, note="does not configure"))
                prev = sha
                continue
            last_units, last_flags = units, flags
            closures = {}          # the flags moved, so every closure is stale
        else:
            units, flags = last_units, last_flags

        collision = stems_collide(units)
        if collision:
            sys.exit(f"two units share an object path: {collision[0]} and "
                     f"{collision[1]}. native::build writes obj/<stem>.o flat, "
                     f"so this replay would measure one overwriting the other.")

        # ---- the timestamp rule, per unit
        if touched is None:
            stale = set(units)
            why = "first commit: no predecessor"
        elif build_moved:
            stale = set(units)
            why = "build files moved"
        else:
            stale = set()
            for u in units:
                c = closures.get(u)
                if c is None:
                    c = closure(u, flags)
                    if c is None:
                        # Unknown is not "unchanged".
                        stale.add(u)
                        continue
                    closures[u] = c
                if any(relative(f) in touched for f in c):
                    stale.add(u)
            why = ""

        # ---- the identity arm
        verdicts, detail = build_identity(units, flags)
        if verdicts is None:
            print(f"{n:>3} {sha[:8]:<9} {date:<11} {len(units):>5} "
                  f"{len(stale):>5} {'-':>7} {'-':>5} {'-':>9} {'-':>8}"
                  f"  skip: {detail}")
            rows.append(dict(n=n, sha=sha, date=date, units=len(units),
                             stale=len(stale),
                             note=f"build-c failed: {detail}"))
            prev = sha
            continue
        wall_us, deferred_us = detail

        rebuilt = {u for u, v in verdicts.items() if v == "compiled"}
        recognised = {u for u, v in verdicts.items() if v == "recognised"}

        # ---- the two correctness claims, per unit and not per count
        worse = rebuilt - stale
        wrong = verify_objects(units, recognised, flags) if VERIFY else []
        link_us, link_detail = link(units)

        note = why
        if worse:
            note = (f"WORSE THAN TIMESTAMP on {len(worse)}: "
                    + ", ".join(sorted(relative(w) for w in worse)[:3]))
        if wrong:
            note = ((note + "; " if note else "")
                    + f"MISSED A CHANGE on {len(wrong)}: "
                    + ", ".join(f"{relative(u)} ({w})" for u, w in wrong[:3]))
        if link_us is None:
            note = (note + "; " if note else "") + f"link failed: {link_detail}"

        print(f"{n:>3} {sha[:8]:<9} {date:<11} {len(units):>5} {len(stale):>5} "
              f"{len(rebuilt):>7} {len(recognised):>5} {ms(wall_us):>6} ms "
              f"{'-' if link_us is None else ms(link_us):>5} ms  {note}")
        rows.append(dict(n=n, sha=sha, date=date, units=len(units),
                         stale=len(stale), rebuilt=len(rebuilt),
                         recognised=len(recognised),
                         wall_us=wall_us, deferred_us=deferred_us,
                         link_us=link_us or 0, verified=len(recognised) if VERIFY else 0,
                         worse=len(worse), wrong=len(wrong), note=note))
        prev = sha

    record(rows)
    summarise(rows)


def ms(us):
    return f"{us // 1000}"


def record(rows):
    cols = ["n", "sha", "date", "units", "stale", "rebuilt", "recognised",
            "wall_us", "deferred_us", "link_us", "verified", "worse", "wrong",
            "note"]
    with open(CSV_PATH, "w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=cols, extrasaction="ignore")
        w.writeheader()
        for r in rows:
            w.writerow({c: r.get(c, "") for c in cols})
    print(f"\nwritten {CSV_PATH}")


def summarise(rows):
    # The first commit has no predecessor, so its "everything is stale" is an
    # artefact of where the range starts rather than a fact about the commit.
    usable = [r for r in rows if "rebuilt" in r and r["n"] > 1]
    print()
    if not usable:
        sys.exit("no commit produced both numbers, so there is nothing to "
                 "compare and this is not a measurement")
    stale = sum(r["stale"] for r in usable)
    rebuilt = sum(r["rebuilt"] for r in usable)
    worse = sum(r["worse"] for r in usable)
    wrong = sum(r["wrong"] for r in usable)
    verified = sum(r["verified"] for r in usable)
    link = sum(r["link_us"] for r in usable)
    wall = sum(r["wall_us"] for r in usable)
    deferred = sum(r["deferred_us"] for r in usable)
    skipped = [r for r in rows if "rebuilt" not in r]
    print(f"  commits compared     {len(usable)} of {len(rows)} "
          f"(the first of the range is excluded: no predecessor"
          + (f"; {len(skipped)} skipped" if skipped else "") + ")")
    print(f"  unit rebuilds, Make  {stale}")
    print(f"  unit rebuilds, ours  {rebuilt}")
    if stale:
        print(f"  avoided              {stale - rebuilt} "
              f"({(stale - rebuilt) / stale * 100:.1f}% of what the timestamp "
              f"rule would rebuild)")
    print(f"  wall                 {ms(wall)} ms to the last object, "
          f"{ms(deferred)} ms of bookkeeping after it - never added together")
    print(f"  link                 {ms(link)} ms over {len(usable)} commits, "
          f"{ms(link // len(usable))} ms each.")
    if wall:
        print(f"  the link is          {link / wall * 100:.1f}% of the wall "
              f"time it is added to, and it is paid by both rules on every "
              f"commit where any object moved")
    print()
    failed = False
    if worse:
        print(f"  FAIL: identity rebuilt {worse} unit(s) the timestamp rule "
              f"would have left alone. That is a correctness story, not a "
              f"cost one, and principle 7 makes it the headline.")
        failed = True
    else:
        print("  PASS: on every commit compared, identity rebuilt a subset of "
              "what the timestamp rule would have rebuilt.")
    if not VERIFY:
        # Saying nothing here would let a reader take the subset check for a
        # correctness result. It is not one: it cannot see a missed change.
        print("  NOT CHECKED: whether any unit left on the shelf would have "
              "compiled to different bytes. Re-run with VERIFY_OBJECTS=1.")
    elif wrong:
        print(f"  FAIL: {wrong} unit(s) were served from the shelf and would "
              f"have compiled to different bytes. That is a missed change, "
              f"which is the silent failure this whole project exists to "
              f"avoid.")
        failed = True
    else:
        print(f"  PASS: all {verified} units served from the shelf compiled to "
              f"byte-identical objects when compiled anyway.")
    if failed:
        sys.exit(1)


if __name__ == "__main__":
    main()
