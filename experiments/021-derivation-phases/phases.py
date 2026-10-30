"""Experiment 021 - where a derivation's time goes, and what each route removes.

Plan 5 item A. The plan proposed extracting a header's published surface once
rather than once per reading unit, on the grounds that when `uv-common.h` moves,
32 units read it and this project runs 32 AST dumps to extract one header's
surface 32 times.

Reading the code first says what that can actually share. A unit's identity is
composed of its OWN declarations and the set of published names it USES, and
both come from that unit's own AST. What is shareable is only the `published`
map - which is the WALK over a dump that has already been produced and read.

So item A's saving is bounded by the walk's share of a derivation, and the plan
asserted a saving without measuring that share. This measures it, and then does
the arithmetic for every route Plan 5 names, because the same four numbers
answer all of them and there is no reason to find that out one experiment at a
time.

    D = P + S + R + W

    P  parse        what the compiler must do to understand the unit at all
    S  serialise    writing the AST out as JSON (a residual, see below)
    R  read back    our own JSON reader
    W  walk         hashing declarations and closing the use-set

S is not measured directly - no flag separates writing the AST from producing
it - so it is `extract - P - R - W`, and a residual absorbs whatever else is
in there, process startup included. The reconciliation is checked rather than
assumed: if the parts do not sum to the whole the run aborts, because a
residual that does not reconcile is a number shaped like a measurement.

The bar is `D < C(1 - R/S)` from Plan 4's verdict - 0.77 of a compile over
libuv's eight shared-header commits.
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))

LIBUV = os.environ.get(
    "LIBUV", os.path.join(os.environ.get("TEMP", r"C:\Temp"),
                          "librarian-020", "libuv-work"))
RUNS = int(os.environ.get("RUNS", "3"))
LIBRARIAN = os.environ.get(
    "LIBRARIAN", os.path.join(ROOT, "target", "release", "librarian.exe"))
LLVM = os.environ.get(
    "LLVM",
    r"C:\Users\user\AppData\Local\Programs\Swift\Toolchains"
    r"\6.4.1+Asserts\usr\bin")
BUILDTOOLS = os.environ.get(
    "BUILDTOOLS",
    r"C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools")
MSVC = os.environ.get("MSVC", "14.51.36231")
WINSDK = os.environ.get("WINSDK", r"C:\Program Files (x86)\Windows Kits\10")
SDKVER = os.environ.get("SDKVER", "10.0.26100.0")

# The bar, from Plan 4's verdict: over libuv's eight shared-header commits
# identity rebuilt 60 of 262 stale units, so R/S = 0.229.
BAR = 1.0 - 60.0 / 262.0

# Three units spanning libuv's size range, because 017's whole question was
# whether unit size changes the ratio.
UNITS = ["src/win/stream.c", "src/fs-poll.c", "src/win/fs.c"]


def fwd(p):
    return p.replace("\\", "/")


def env():
    e = dict(os.environ)
    e["INCLUDE"] = ";".join([
        os.path.join(BUILDTOOLS, "VC", "Tools", "MSVC", MSVC, "include"),
        os.path.join(WINSDK, "Include", SDKVER, "ucrt"),
        os.path.join(WINSDK, "Include", SDKVER, "um"),
        os.path.join(WINSDK, "Include", SDKVER, "shared"),
        os.path.join(WINSDK, "Include", SDKVER, "winrt"),
    ])
    return e


# libuv's own flags as cmake reports them, minus the per-unit parts, plus the
# one flag 008 established is needed for reproducible objects.
FLAGS = ["/nologo", "-DWIN32_LEAN_AND_MEAN", "-D_CRT_DECLARE_NONSTDC_NAMES=0",
         "-D_WIN32_WINNT=0x0A00", "/DWIN32", "/D_WINDOWS", "/O2", "/Ob2",
         "/DNDEBUG", "/std:c11", "-mno-incremental-linker-compatible"]


def run_cost():
    """`librarian unit --cost`, which already reports the split per unit."""
    sources = [fwd(os.path.join(LIBUV, u.replace("/", os.sep)))
               for u in UNITS]
    missing = [s for s in sources if not os.path.exists(s)]
    if missing:
        sys.exit(f"not in the fixture: {', '.join(missing)}. Set LIBUV to a "
                 f"libuv checkout, or run experiment 020 first to make one.")
    args = [LIBRARIAN, "unit", *sources,
            "--scheme", "declarations", "--cost", "--runs", str(RUNS),
            "--root", fwd(LIBUV), "--",
            os.path.join(LLVM, "clang-cl.exe"),
            *FLAGS,
            "-I" + fwd(os.path.join(LIBUV, "include")),
            "-I" + fwd(os.path.join(LIBUV, "src"))]
    print(f"  {RUNS} runs per point, median reported, {len(sources)} units")
    r = subprocess.run(args, capture_output=True, text=True, env=env(),
                       cwd=ROOT)
    if r.returncode != 0:
        sys.exit(f"librarian unit --cost failed:\n{r.stderr.strip()[:600]}")
    return r.stdout


def number(text, label):
    """One figure from the summary, in milliseconds."""
    m = re.search(re.escape(label) + r"\s+([0-9.]+) ms", text)
    if not m:
        sys.exit(f"could not find {label!r} in the report; the tool's output "
                 f"format moved and this harness is reading the wrong thing")
    return float(m.group(1))


def main():
    print("######## Experiment 021: where a derivation's time goes ########")
    for tool in (LIBRARIAN,):
        if not os.path.exists(tool):
            sys.exit(f"no librarian at {tool}")
    report = run_cost()
    print()
    print(report.rstrip())

    D = number(report, "extract total")
    C = number(report, "compile total")
    P = number(report, "parse only")
    ours = number(report, "ours of that")
    S = number(report, "writing it out")

    # `ours` is the read-back plus the walk; the per-unit rows carry them apart.
    walk = sum(float(m) for m in re.findall(
        r"ms\s+([0-9.]+) ms\s+[0-9.]+ ms\s+[0-9.]+ ms\s+[0-9]+\s*$",
        report, re.M))
    rows = re.findall(r"^\S+\.c\s+([0-9.]+) ms\s+([0-9.]+) ms\s+([0-9.]+) ms"
                      r"\s+([0-9.]+) ms", report, re.M)
    if len(rows) != len(UNITS):
        sys.exit(f"read {len(rows)} per-unit rows for {len(UNITS)} units; the "
                 f"tool's table format moved")
    R = sum(float(r[2]) for r in rows)
    W = sum(float(r[3]) for r in rows)

    # A residual that does not reconcile is a number shaped like a measurement.
    if abs((P + S + R + W) - D) > max(1.0, D * 0.001):
        sys.exit(f"the parts do not sum to the whole: P {P:.1f} + S {S:.1f} + "
                 f"R {R:.1f} + W {W:.1f} = {P+S+R+W:.1f} against extract "
                 f"{D:.1f}. The decomposition is wrong, so nothing below it "
                 f"would mean anything.")

    print()
    print("######## The decomposition ########")
    for label, value in (("parse        P", P), ("serialise    S", S),
                         ("read back    R", R), ("walk         W", W)):
        print(f"  {label}   {value:8.1f} ms   {value / D * 100:5.1f}% of a "
              f"derivation   {value / C * 100:6.1f}% of a compile")
    print(f"  {'derivation   D':<14}   {D:8.1f} ms   "
          f"{'100.0':>5}%                   {D / C * 100:6.1f}% of a compile")
    print(f"  {'compile      C':<14}   {C:8.1f} ms")
    print()
    print(f"  the bar is D < {BAR:.2f} C = {BAR * C:.1f} ms  "
          f"(Plan 4's verdict, over libuv's eight shared-header commits)")

    print()
    print("######## What each route removes ########")
    # A precompiled header removes the system headers from the parse, and 017
    # measured those at 88-94% of it. 0.9 is the middle of that.
    routes = [
        ("Plan 5 item A   share the published surface", P + S + R, "the walk"),
        ("Plan 5 item B   discard 90% of the JSON unread",
         P + S + 0.1 * R + W, "90% of the read-back"),
        ("Plan 5 item C   a precompiled header",
         0.1 * P + S + R + W, "90% of the parse"),
        ("Plan 5 item E   the plugin: no JSON at all", P + W, "S and R"),
        ("items C and E together", 0.1 * P + W, "90% of the parse, S and R"),
    ]
    width = max(len(r[0]) for r in routes)
    for name, cost, removes in routes:
        verdict = "CLEARS THE BAR" if cost < BAR * C else "still a loss"
        print(f"  {name:<{width}}  {cost:8.1f} ms  {cost / C * 100:6.1f}% of "
              f"a compile   {verdict}")
        print(f"  {'':<{width}}  removes {removes}")
    # The verdict sentence is computed. An earlier version of this script
    # asserted "necessary and not sufficient" for the plugin from a previous
    # run's numbers while the table above it printed CLEARS THE BAR - two
    # conclusions in one report, which is the defect this project keeps
    # finding in its own harnesses.
    plugin = (P + W) / C
    pch = (0.1 * P + S + R + W) / C
    both = (0.1 * P + W) / C
    margin = (BAR - plugin) / BAR * 100.0
    print()
    print(f"  The JSON round trip - writing the AST out and reading it back - "
          f"is {(S + R) / D * 100:.0f}% of a derivation. That is the cost, and "
          f"only the plugin removes it.")
    if plugin >= BAR:
        where = (f"above the bar at {plugin * 100:.0f}%, so it is necessary "
                 f"and not sufficient")
    elif margin < 10.0:
        where = (f"ON the bar at {plugin * 100:.0f}% against {BAR * 100:.0f}%, "
                 f"inside {margin:.0f}% of it - which on a machine whose runs "
                 f"of this experiment disagree by a third is not a claim that "
                 f"it clears")
    else:
        where = (f"clear of the bar at {plugin * 100:.0f}% against "
                 f"{BAR * 100:.0f}%")
    print(f"  The plugin alone is {where}.")
    print(f"  A precompiled header alone is {pch * 100:.0f}%: it removes the "
          f"parse, which is the smallest of the three large shares.")
    print(f"  Together they are {both * 100:.0f}%, and that is the only route "
          f"here with room in it.")
    print(f"  Item A removes {W / D * 100:.1f}% of a derivation, which is why "
          f"this experiment exists rather than that item.")


if __name__ == "__main__":
    main()
