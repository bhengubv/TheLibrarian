"""Experiment 018 - how far back does a real C tree build under one toolchain?

Plan 4 item B, which the plan calls a gate rather than a formality. Items C and
D replay real C history; a replay needs a contiguous range of commits that
configure and build, and nothing in 016 or 017 built anything at all.

TWO RULES, FROM THE PLAN, AND THEY ARE WHY THIS IS NOT A BISECT.

The toolchain is declared once and not moved. Pinning a historical toolchain
per commit would measure a configuration nobody builds and would make every
number incomparable with 008 through 017. So the range is a property of today's
toolchain against old source, which is what CI and a developer switching
branches actually experience.

The range is reported as found, not as needed. If it is 40 commits the replay
is 40 commits and this says so.

A BISECT WOULD BE WRONG HERE. Bisection assumes the property is monotone - that
once it builds it builds all the way back. It is not: one bad commit in the
middle ends a contiguous range while everything older still builds. So the walk
goes one commit at a time and stops at the first failure, and a cheap
exponential probe is used only to size the walk before paying for it.

THE CONTROL RUNS FIRST. HEAD must build before any older commit is attempted,
per the rule 017 encodes: a new number from an unproven instrument is not a
measurement. If HEAD does not build the harness aborts rather than reporting a
range of zero as if it were a fact about libuv.

THREE GUARDS AGAINST THE HARNESS LYING, each of which has already caught this
harness lying once:

  A LOCK. The first version of this experiment was run twice concurrently by
  accident. Two processes checked out different commits in one clone and built
  into one directory, and the result was a CSV with two contradictory rows for
  the same commit - one FAIL, one PASS. Nothing about that run was a
  measurement. A second instance now refuses to start.

  THE CHECKOUT IS VERIFIED. `git checkout` can fail - a stale index.lock is
  enough - and a build that follows a failed checkout silently measures the
  previous commit's tree and reports it under this commit's sha. The walk now
  reads HEAD back and aborts if it is not what it asked for.

  THE BUILD DIRECTORY IS NEW, NOT CLEANED. Removing it can fail on Windows
  while anything still holds a handle, and a partial removal leaves cmake
  cache entries from another commit. Each visit gets its own directory and the
  old one is removed afterwards on a best-effort basis.

It clones the fixture into a scratch directory and checks out commits THERE.
It writes nothing to either tree.
"""
import csv
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))

LIBUV = os.environ.get("LIBUV", r"C:\Development\repos\reference\libuv")
HEAD_REV = os.environ.get("HEAD_REV", "33395d14")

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

# How far the walk goes before it stops and reports what it has. A commit costs
# about 35 seconds, so this is a budget rather than a belief about libuv.
MAX_COMMITS = int(os.environ.get("MAX_COMMITS", "400"))

# Offsets the probe visits to size the walk. A failure is cheap because it
# fails in configure.
PROBE = [int(x) for x in os.environ.get(
    "PROBE", "1,10,50,100,250,500,1000,1500,1750,2000,3000,5000").split(",")]

SCRATCH = os.path.join(tempfile.gettempdir(), "librarian-018")
WORK = os.path.join(SCRATCH, "libuv-work")
LOCK = os.path.join(SCRATCH, "run.lock")
CSV_PATH = os.path.join(SCRATCH, "commits.csv")


def fwd(p):
    """cmake rejects a backslash inside a quoted string as an escape."""
    return p.replace("\\", "/")


def toolchain_env():
    """The declared toolchain, on the command line and in INCLUDE/LIB only.

    Nothing is written to the user's environment. clang-cl on this install
    accepts -vctoolsdir and -winsdkdir and then ignores them, per
    docs/TOOLCHAINS.md, so the paths have to arrive this way.
    """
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


def run(args, env, log):
    with open(log, "w", encoding="utf-8", errors="replace") as f:
        return subprocess.call(args, stdout=f, stderr=subprocess.STDOUT,
                               env=env, cwd=SCRATCH)


def build(tag):
    """Configure and build the library targets at whatever is checked out.

    Returns (result, seconds, units, build_dir). The phase matters: a configure
    failure is cmake or the project's own build files, a build failure is the
    compiler.
    """
    out = os.path.join(SCRATCH, "b-" + tag)
    shutil.rmtree(out, ignore_errors=True)
    if os.path.isdir(out):
        return "FAIL harness (build dir not removable)", 0.0, 0, out
    env = toolchain_env()
    t0 = time.time()
    rc = run([
        CMAKE, "-G", "Ninja", "-S", fwd(WORK), "-B", fwd(out),
        "-DCMAKE_MAKE_PROGRAM=" + fwd(NINJA),
        "-DCMAKE_C_COMPILER=" + fwd(os.path.join(LLVM, "clang-cl.exe")),
        # C++ is declared although libuv is a C project, because before
        # 2019-10-04 its CMakeLists said `project(libuv)` with no LANGUAGES,
        # which enables CXX as well. Left undeclared, cmake auto-detects
        # clang++ - the GNU frontend variant - alongside clang-cl, and cmake 4
        # refuses the mix. The first version of this harness omitted it and
        # found a "boundary" that was exactly the commit adding LANGUAGES C:
        # a property of the harness reported as a property of libuv. One
        # value, passed for every commit including HEAD, so rule 1 holds.
        "-DCMAKE_CXX_COMPILER=" + fwd(os.path.join(LLVM, "clang-cl.exe")),
        "-DCMAKE_LINKER=" + fwd(os.path.join(LLVM, "lld-link.exe")),
        "-DCMAKE_AR=" + fwd(os.path.join(LLVM, "llvm-lib.exe")),
        "-DCMAKE_RC_COMPILER=" + fwd(
            os.path.join(WINSDK, "bin", SDKVER, "x64", "rc.exe")),
        "-DCMAKE_BUILD_TYPE=Release",
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON",
        "-DBUILD_TESTING=OFF",
        "-DENABLE_CLANG_TIDY=OFF",
        # cmake 4 refuses cmake_minimum_required below 3.5, and libuv asked for
        # 2.8.12 from 2019-09-18 to 2023-05-19. This is cmake's own escape
        # hatch, and it is part of the declared toolchain rather than a per
        # commit concession: one value, passed for every commit including HEAD.
        "-DCMAKE_POLICY_VERSION_MINIMUM=3.10",
    ], env, out + ".configure.log")
    if rc != 0:
        return "FAIL configure", time.time() - t0, 0, out
    rc = run([CMAKE, "--build", fwd(out)], env, out + ".build.log")
    secs = time.time() - t0
    units = count_units(out)
    if rc != 0:
        return "FAIL build", secs, units, out
    return "PASS", secs, units, out


def count_units(out):
    d = os.path.join(out, "CMakeFiles", "uv_a.dir")
    if not os.path.isdir(d):
        return 0
    return sum(1 for _, _, fs in os.walk(d) for f in fs if f.endswith(".obj"))


def git(*args):
    r = subprocess.run(["git", "-C", WORK, *args], capture_output=True,
                       text=True)
    return r.returncode, r.stdout.strip(), r.stderr.strip()


def checkout(sha):
    """Check out sha and prove it. A failed checkout that goes unnoticed makes
    every row after it a measurement of the wrong tree."""
    lock = os.path.join(WORK, ".git", "index.lock")
    if os.path.exists(lock):
        sys.exit(f"{lock} exists, so another git is running or a previous run "
                 f"was killed. Remove it before continuing.")
    git("checkout", "--quiet", "--force", sha)
    git("clean", "-xfdq")
    _, at, _ = git("rev-parse", "HEAD")
    if at != sha:
        sys.exit(f"asked for {sha} and the tree is at {at or '<unknown>'}, so "
                 f"nothing measured from here would be about {sha[:8]}")


def prepare():
    os.makedirs(SCRATCH, exist_ok=True)
    if os.path.exists(LOCK):
        sys.exit(f"{LOCK} exists: another run of this experiment is in "
                 f"progress, or one was killed. Two concurrent runs share one "
                 f"clone and one build directory and produce contradictory "
                 f"rows for the same commit, which is how this was found.")
    with open(LOCK, "w", encoding="utf-8") as f:
        f.write(str(os.getpid()))
    if not os.path.isdir(os.path.join(WORK, ".git")):
        print("cloning the fixture into the scratch directory")
        subprocess.check_call(["git", "clone", "--quiet", LIBUV, WORK])
    checkout(full(HEAD_REV))
    _, history, _ = git("rev-list", "--first-parent", "HEAD")
    history = history.splitlines()
    print(f"fixture {LIBUV} at {HEAD_REV}: {len(history)} first-parent commits")
    return history


def full(rev):
    _, sha, _ = git("rev-parse", rev)
    return sha


def date_of(sha):
    _, d, _ = git("show", "-s", "--format=%cs", sha)
    return d


def record(rows):
    new = not os.path.exists(CSV_PATH)
    with open(CSV_PATH, "a", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        if new:
            w.writerow(["offset", "sha", "date", "result", "seconds", "units"])
        w.writerows(rows)


def visit(history, offset, keep_logs_for=()):
    sha = history[offset]
    checkout(sha)
    date = date_of(sha)
    result, secs, units, out = build(str(offset))
    print(f"  offset {offset:>5}  {sha[:8]}  {date}  {result:<16}"
          f"  {secs:5.1f}s  {units:>2}u", flush=True)
    if offset not in keep_logs_for and result == "PASS":
        shutil.rmtree(out, ignore_errors=True)
    return [offset, sha, date, result, round(secs, 1), units]


def main():
    history = prepare()
    try:
        print("\ncontrol: HEAD must build before any older commit is attempted")
        row = visit(history, 0, keep_logs_for=(0,))
        rows = [row]
        if row[3] != "PASS":
            sys.exit("HEAD does not build under the declared toolchain, so no "
                     "range measured below it would mean anything.")

        mode = sys.argv[1] if len(sys.argv) > 1 else "walk"

        if mode == "probe":
            print("\nprobe: sizing the walk, and not itself a range")
            for off in PROBE:
                if off < len(history):
                    rows.append(visit(history, off))
            record(rows)
            print("\nthe probe says where to spend the walk's budget and "
                  "nothing more: a contiguous range needs every commit in it "
                  "built, and these are a dozen samples of five thousand.")
            return

        if mode == "boundary":
            # Narrow the transition the probe bracketed, to turn "somewhere
            # between 1000 and 1500 commits" into a cost the walk can be
            # budgeted against.
            #
            # THIS IS STILL A PROBE AND NOT THE RANGE. It assumes the property
            # is monotone, which the docstring above says it is not: a lone
            # failure inside the passing region ends a contiguous range while
            # everything older still builds. What it yields is the furthest
            # offset known to build and the nearest known to fail, which is a
            # bound on the walk's cost rather than a measurement of the range.
            lo, hi = (int(x) for x in
                      os.environ.get("BRACKET", "1000,1500").split(","))
            print(f"\nboundary: narrowing the probe's bracket {lo}..{hi}. "
                  f"Monotone is assumed here and only here.")
            rows.append(visit(history, lo))
            if rows[-1][3] != "PASS":
                sys.exit(f"offset {lo} was supposed to be the passing end of "
                         f"the bracket and it did not build")
            rows.append(visit(history, hi))
            if rows[-1][3] == "PASS":
                sys.exit(f"offset {hi} was supposed to be the failing end of "
                         f"the bracket and it built")
            while hi - lo > 1:
                mid = (lo + hi) // 2
                row = visit(history, mid)
                rows.append(row)
                if row[3] == "PASS":
                    lo = mid
                else:
                    hi = mid
            record(rows)
            print(f"\nfurthest offset known to build: {lo} "
                  f"({history[lo][:8]}, {date_of(history[lo])})")
            print(f"nearest offset known to fail:   {hi} "
                  f"({history[hi][:8]}, {date_of(history[hi])})")
            print(f"\nso a contiguous walk to the boundary is at most {hi} "
                  f"commits, which at the times above is roughly "
                  f"{hi * 35 / 3600:.1f} hours. That is the cost of item B's "
                  f"actual claim; everything above it is a sample.")
            return

        print(f"\nwalk: one commit at a time, stopping at the first failure "
              f"(budget {MAX_COMMITS})")
        last_ok = 0
        for off in range(1, min(MAX_COMMITS + 1, len(history))):
            row = visit(history, off)
            rows.append(row)
            if row[3] != "PASS":
                record(rows)
                print(f"\nthe range ends at offset {off}: {row[1][:8]} "
                      f"{row[2]} {row[3]}")
                print(f"contiguous range that builds: {last_ok + 1} commits, "
                      f"{history[last_ok][:8]} ({date_of(history[last_ok])}) "
                      f"back to HEAD {history[0][:8]}"
                      if last_ok else "no commit older than HEAD builds")
                return
            last_ok = off
        record(rows)
        print(f"\nbudget reached with no failure: at least {last_ok + 1} "
              f"commits build, {history[last_ok][:8]} "
              f"({date_of(history[last_ok])}) back to HEAD {history[0][:8]}. "
              f"Raise MAX_COMMITS to continue.")
    finally:
        os.remove(LOCK)


if __name__ == "__main__":
    main()
