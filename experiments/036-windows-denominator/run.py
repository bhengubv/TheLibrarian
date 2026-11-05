"""Experiment 036 - Plan 6, item F: 029 on Windows.

[029](../029-the-denominator/RESULT.md) measured seven optimisation levels on
Linux only, and its conclusion is now load-bearing in README, CONCEPT and two
verdicts:

    Content identity is worth running where compiling is expensive - and what
    makes a compile expensive is optimisation and unit size, not debug
    information.

THE PREDICTION, WRITTEN BEFORE THE RUN, AND IT IS PLAN 6'S OWN.

Windows is where `windows.h` is 88-94% of a parse
([017](../017-parse-against-compile/RESULT.md)), and that floor is the same
work whether the unit is 1.5 KB or 111 KB. So on Windows the parse should NOT
amortise with unit size the way it does against glibc, where 022 measured
0.72x falling to 0.21x while Windows fell only 0.76x to 0.50x. The ratio
should still fall as -O rises, because the floor does not care about -O and
codegen does - but it should start from a far worse place and the large unit
should help far less.

If that holds, 029's shape survives on Windows and its MAGNITUDE does not,
and every figure this project quotes from 029 is a Linux figure.

WHAT IS MEASURED, AND WHY THREE ARMS RATHER THAN TWO.

  -c              the compile, which is what identity avoids.
  -fsyntax-only   the FLOOR of a derivation: a parse with no walk and no
                  publish. 017 measured this arm on Windows and nothing else.
  front end       clang's own -ftime-report share of the same compile.
                  This stands in for the arm that cannot run here: 029's
                  third arm was 026's libclang extractor, and the only
                  libclang on this machine ships an INCOMPLETE clang-c header
                  set - `clang-c/ExternC.h` is simply absent, so the
                  extractor does not build. Writing a vendor header from
                  memory to get past that is not a measurement, so the arm is
                  dropped and named. 035 calibrated this substitute against
                  real extraction on two trees: the front-end share runs 8 to
                  11 points BELOW the measured ratio, so adding ten points to
                  it is the honest reading of what extraction would cost.

THE LEVELS are 029's seven, unchanged, including `-O0 -g`, which is the row
that changed 029's conclusion because it is the build a developer runs all
day.

THE CONTROL is 017's, unchanged: the `large` Collection is generated, verified
against its manifest, and its parse/compile ratio has to land in 0.70-0.95 or
the run aborts. 011 published 0.83 on that fixture. A new number on a new
platform from an unproven instrument is not a measurement.

THE TOOLCHAIN CAVEAT, which is 031's and is load-bearing here. The only clang
on this machine with a `libclang` is the Swift toolchain's `+Asserts` build,
and it is also the only clang on this machine at all. An assertions build is
slower in absolute terms - but both arms use the SAME compiler, so the
parse/compile ratio, which is what 029's conclusion is made of, is not
affected by it. Absolute milliseconds here are not comparable with 029's AOSP
+pgo +bolt +lto prebuilt and no sentence below rests on them.

It writes nothing to either tree: the Collection is generated into a scratch
directory and every object goes there.
"""
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))

LIBUV = os.environ.get("LIBUV", r"C:\Development\repos\reference\libuv")
TOOLCHAIN = os.environ.get(
    "TOOLCHAIN",
    r"C:\Users\user\AppData\Local\Programs\Swift\Toolchains\6.4.1+Asserts\usr")
CLANG = os.environ.get("CLANG", os.path.join(TOOLCHAIN, "bin", "clang.exe"))
VCTOOLS = os.environ.get(
    "VCTOOLS",
    r"C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC\14.51.36231")
WINSDK = os.environ.get("WINSDK", r"C:\Program Files (x86)\Windows Kits\10")
SDKVER = os.environ.get("SDKVER", "10.0.26100.0")
# 029's procedure: best of 7, arms alternating within each round.
N = int(os.environ.get("N", "7"))
CONTROL_RUNS = int(os.environ.get("CONTROL_RUNS", "3"))
BAR = float(os.environ.get("BAR", "77.1"))
CONTROL_MIN, CONTROL_MAX = 0.70, 0.95
# 035 measured clang's own front-end share against REAL extraction on two
# trees, three passes: the share ran 9.6, 10.7 and 8.1 points below the
# measured ratio. Ten points is that calibration, and it is the reason the
# estimated column is allowed to exist at all.
CALIBRATION = float(os.environ.get("CALIBRATION", "10"))

# 029's seven, in 029's order.
LEVELS = ["-O0", "-O0 -g", "-O1", "-O2", "-O3", "-O2 -g", "-O2 -flto"]

SCRATCH = os.path.join(tempfile.gettempdir(), "librarian-036")
os.makedirs(SCRATCH, exist_ok=True)
OBJ = os.path.join(SCRATCH, "unit.obj")


def die(msg):
    raise SystemExit("ABORTED: %s" % msg)


if not os.path.isdir(os.path.join(LIBUV, ".git")):
    die("no libuv checkout at %s - override with LIBUV" % LIBUV)
if not os.path.isfile(CLANG):
    die("no clang at %s - override with CLANG" % CLANG)
if not os.path.isdir(os.path.join(VCTOOLS, "include")):
    die("no MSVC headers at %s\\include" % VCTOOLS)
if not os.path.isdir(os.path.join(WINSDK, "Include", SDKVER)):
    die("no Windows SDK %s at %s" % (SDKVER, WINSDK))
if not os.path.isdir(os.path.join(TOOLCHAIN, "include", "clang-c")):
    die("no clang-c headers under %s\\include - this script reports whether "
        "029's extraction arm can run here, and cannot tell without them"
        % TOOLCHAIN)

SYSTEM_INCLUDES = [
    "-isystem", os.path.join(VCTOOLS, "include"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "ucrt"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "um"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "shared"),
]
BASE = ["--target=x86_64-pc-windows-msvc", "-std=c11",
        "-mno-incremental-linker-compatible"]
UV_FLAGS = ["-DWIN32_LEAN_AND_MEAN", "-D_WIN32_WINNT=0x0A00",
            "-D_CRT_DECLARE_NONSTDC_NAMES=0",
            "-I", "include", "-I", "src"] + SYSTEM_INCLUDES


def timed(argv, cwd):
    """Wall microseconds, and a failure is an abort rather than a slow row.

    034's first run timed the cost of printing an error message as a 32 ms
    compile, because the command it timed had failed.
    """
    t = time.perf_counter()
    r = subprocess.run(argv, cwd=cwd, capture_output=True, text=True)
    micros = int((time.perf_counter() - t) * 1_000_000)
    if r.returncode != 0:
        die("%s exited %d, so its timing is meaningless:\n  %s\n%s"
            % (os.path.basename(argv[0]), r.returncode,
               " ".join(argv[1:])[:300], (r.stderr or r.stdout)[:600]))
    return micros, r.stdout


def extractor_is_unavailable():
    """Why 029's third arm cannot run on this machine, checked rather than assumed.

    029 measured extraction with 026's libclang extractor. This machine has
    exactly one clang, the Swift toolchain's, and its `clang-c` header set is
    incomplete: `CXErrorCode.h` includes `clang-c/ExternC.h`, which is not
    shipped. So the extractor does not compile here. The front-end arm below
    stands in for it, with 035's calibration attached.
    """
    missing = os.path.join(TOOLCHAIN, "include", "clang-c", "ExternC.h")
    if os.path.isfile(missing):
        return None
    return ("this toolchain's clang-c headers are incomplete - "
            "%s is absent, so 026's extractor does not build and 029's "
            "extraction arm cannot be reproduced here" % missing)


def front_end_share(argv, cwd):
    """clang's own front-end share of a compile, as a percentage.

    The LAST parenthesised percentage on the "Front end" row: 034 took a fixed
    field index, which read the word "end" as a number wherever the report
    prints three time columns instead of four. 035 fixed it the same way.
    """
    r = subprocess.run(argv + ["-ftime-report"], cwd=cwd,
                       capture_output=True, text=True)
    text = (r.stderr or "") + (r.stdout or "")
    seen = False
    for line in text.splitlines():
        if "Clang time report" in line:
            seen = True
        if seen and "Front end" in line:
            shares = re.findall(r"\(\s*([0-9.]+)%\)", line)
            if shares:
                return float(shares[-1])
    return None


def control():
    """017's control, unchanged: 011's 0.83 on the `large` Collection."""
    collection = os.path.join(ROOT, "collection", "c", "large")
    if not os.path.isfile(os.path.join(collection, "generate.py")):
        die("no large Collection generator at %s" % collection)
    large = os.path.join(SCRATCH, "large")
    r = subprocess.run([sys.executable, os.path.join(collection, "generate.py"), large],
                       capture_output=True, text=True)
    if r.returncode != 0:
        die("the large Collection generator failed:\n%s" % r.stderr[:600])
    manifest = os.path.join(collection, "MANIFEST.sha256")
    r = subprocess.run(["sha256sum", "-c", manifest, "--quiet"], cwd=large,
                       capture_output=True, text=True)
    if r.returncode != 0:
        die("the generated Collection does not match its manifest:\n%s"
            % (r.stdout + r.stderr)[:600])
    units = sorted("src/" + f
                   for f in os.listdir(os.path.join(large, "src"))
                   if f.endswith(".c"))
    if not units:
        die("the large Collection has no units in src/")
    flags = ["-O2", "-I", "include"] + SYSTEM_INCLUDES
    syn = com = 0
    for unit in units:
        s, c = [], []
        for run in range(CONTROL_RUNS):
            pair = [("s", [CLANG] + BASE + flags + ["-fsyntax-only", unit]),
                    ("c", [CLANG] + BASE + flags + ["-c", unit, "-o", OBJ])]
            for i in range(2):
                name, argv = pair[(run + i) % 2]
                (s if name == "s" else c).append(timed(argv, large)[0])
        syn += statistics.median(s)
        com += statistics.median(c)
    ratio = syn / com
    print("---- the control: the `large` Collection, where 011 measured 0.83 ----")
    print("  %d units, %d rounds each, arms alternating: ratio %.2f"
          % (len(units), CONTROL_RUNS, ratio))
    if not (CONTROL_MIN <= ratio <= CONTROL_MAX):
        die("the control gives %.2f, outside %.2f-%.2f. 011 published 0.83 on "
            "this fixture, so the instrument is measuring something else and "
            "no figure below would mean anything." % (ratio, CONTROL_MIN, CONTROL_MAX))
    print("  CONTROL PASSES: the instrument reproduces a known number on a "
          "known input.")
    print()


def windows_units():
    """libuv's own Windows unit list, read from its CMakeLists as 017 read it."""
    text = open(os.path.join(LIBUV, "CMakeLists.txt"), encoding="utf-8").read()
    common = re.search(r"set\(uv_sources(.*?)\)", text, re.S)
    win = re.search(r"if\(WIN32\)(.*?)\nelse\(\)", text, re.S)
    if not common or not win:
        die("CMakeLists.txt no longer has the shape this script reads")
    units, seen = [], set()
    for u in (re.findall(r"(src/[\w./-]+\.c)", common.group(1))
              + re.findall(r"(src/[\w./-]+\.c)", win.group(1))):
        if u not in seen and os.path.isfile(os.path.join(LIBUV, u)):
            seen.add(u)
            units.append(u)
    units.sort(key=lambda u: os.path.getsize(os.path.join(LIBUV, u)))
    return units


def main():
    print("######## Experiment 036: 029 on Windows ########")
    v = subprocess.run([CLANG, "--version"], capture_output=True, text=True).stdout
    print("clang: %s" % v.splitlines()[0])
    print("       %s" % CLANG)
    print("bar:   %.1f%% of a compile, from Plan 4's verdict" % BAR)
    print()
    print("PREDICTION, stated before the run: windows.h is 88-94% of a parse")
    print("(017), and that floor does not care about -O or about unit size. So")
    print("029's SHAPE should survive - the ratio falling as -O rises - while")
    print("its MAGNITUDE should not, and the large unit should help far less")
    print("than it does against glibc.")
    print()

    why = extractor_is_unavailable()
    if why:
        print("029's EXTRACTION ARM CANNOT RUN HERE, and this is not a choice:")
        print("  %s." % why)
        print("  clang's own front-end share stands in for it. 035 calibrated")
        print("  that substitute against real extraction on two trees: it runs")
        print("  8 to 11 points BELOW the measured ratio, so the EXTR/C column")
        print("  below is the front-end share plus ten points, and it is an")
        print("  ESTIMATE in a table where every other number is measured.")
        print()
    else:
        print("this toolchain's clang-c headers are complete, so 029's")
        print("extraction arm could be run here directly - and this script")
        print("does not, which is now a gap rather than a constraint.")
        print()
    control()

    units = windows_units()
    chosen = []
    # The same 8 KB unit 029 measured, so one row is a direct platform
    # comparison rather than a different unit on a different system.
    for u in units:
        if os.path.basename(u) == "fs-poll.c":
            chosen.append(u)
    # And the largest Windows unit, which is the size axis.
    chosen.append(units[-1])

    for unit in chosen:
        path = os.path.join(LIBUV, unit)
        kb = os.path.getsize(path) / 1024.0
        print("=== %s  %.0f KB ===" % (unit, kb))
        print("  %-12s %10s %10s %9s %8s %9s  %s"
              % ("LEVEL", "COMPILE", "PARSE", "PARSE/C", "FRONT", "EXTR/C~",
                 "VERDICT"))
        rows = []
        for level in LEVELS:
            lf = level.split()
            arms = [
                ("c", [CLANG] + BASE + lf + UV_FLAGS + ["-c", unit, "-o", OBJ]),
                ("s", [CLANG] + BASE + lf + UV_FLAGS + ["-fsyntax-only", unit]),
            ]
            got = {k: [] for k, _ in arms}
            # One untimed run of each arm first: 034's dry run measured a cold
            # unit at 300 ms against a known 59-78 ms band, and a cold page
            # cache is not what this is interested in.
            for _, argv in arms:
                subprocess.run(argv, cwd=LIBUV, capture_output=True, text=True)
            for run in range(N):
                # Alternating within the round, and the order rotates, so no
                # arm is always measured on the cooler machine - 014's defect,
                # which DECISIONS records three times.
                for i in range(len(arms)):
                    name, argv = arms[(run + i) % len(arms)]
                    got[name].append(timed(argv, LIBUV)[0])
            c = min(got["c"]) / 1000.0
            s = min(got["s"]) / 1000.0
            sr = s / c * 100.0
            # Measured after the timed rounds, because -ftime-report changes
            # what the process does and this is a SHARE rather than a time.
            fe = front_end_share([CLANG] + BASE + lf + UV_FLAGS
                                 + ["-c", unit, "-o", OBJ], LIBUV)
            est = (fe + CALIBRATION) if fe is not None else None
            rows.append((level, c, s, sr, fe, est))
            print("  %-12s %7.0f ms %7.0f ms %8.0f%% %7s %8s  %s"
                  % (level, c, s, sr,
                     "-" if fe is None else "%.0f%%" % fe,
                     "-" if est is None else "%.0f%%" % est,
                     "-" if est is None else
                     ("clears" if est < BAR else "FAILS")))
        print()
        cs = [r[1] for r in rows]
        ss = [r[2] for r in rows]
        print("  compile %.0f-%.0f ms (%.1fx), parse %.0f-%.0f ms (%.1fx)"
              % (min(cs), max(cs), max(cs) / min(cs),
                 min(ss), max(ss), max(ss) / min(ss)))
        print("  The parse column is the check on the prediction: flat across")
        print("  -O means the ratio moves because the COMPILE moved. EXTR/C~ is")
        print("  the front-end share plus 035's %.0f-point calibration and is an"
              % CALIBRATION)
        print("  estimate, not a measurement; PARSE/C beside it is measured and")
        print("  is a floor, since a derivation is a parse plus a walk.")
        print()

    print("######## What this does not show ########")
    print("  - A replay on Windows, so no avoided-rebuild figure: R/S stays at")
    print("    libuv's 60/262 and the bar stays at %.1f%%." % BAR)
    print("  - A comparable toolchain. This clang is an +Asserts build and the")
    print("    AOSP prebuilt 029 used is +pgo +bolt +lto, so the two platforms'")
    print("    ABSOLUTE milliseconds are not comparable. The ratios within each")
    print("    platform are, which is what 029's conclusion is made of.")
    print("  - C++, link time, or more than two units.")
    print("  - REAL extraction. The extract arm could not run here, so the")
    print("    EXTR/C~ column is an estimate from clang's own front-end share")
    print("    plus 035's %.0f-point calibration. PARSE/C is measured and is a" % CALIBRATION)
    print("    floor. If the floor fails the bar, the FAIL is firm; where the")
    print("    floor clears and the estimate does not, Windows needs the real")
    print("    arm before anything is concluded from it.")


if __name__ == "__main__":
    main()
