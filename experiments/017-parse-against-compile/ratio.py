"""Experiment 017 - does compiling dominate parsing on units of ordinary size?

Plan 4 item A. Every loss this project has published is set by one ratio.
`-fsyntax-only` is 83% of a full compile on the `large` Collection
([011](../011-when-to-derive/RESULT.md)), so deriving a key costs about what
compiling costs and 49 derivations can never beat 49 compiles.

That 0.83 is 0.83 BY CONSTRUCTION: the Collection's units are five lines, so
there is almost nothing to generate code for. libuv's median unit is 8.7 KB and
its largest is 111 KB. If the ratio falls with size, the header-change loss
shrinks or inverts and 016's 46% stops mattering. If it does not, the loss is
structural.

Two things this harness does deliberately.

THE CONTROL RUNS FIRST, on the Collection, and the run aborts if it does not
reproduce 011's ratio. A new number on a new fixture from an unproven instrument
is not a measurement. The band is wide (0.70-0.95) because 011 took a single
median and this takes five.

THE TWO ARMS ALTERNATE, per the rule 014 cost this project twice: four cores
under sustained load throttle, so an arm measured in its own block inherits a
different machine from the arm it is compared with. Here syntax and compile
alternate within each unit, and the order rotates between runs so neither arm is
always first.

It compiles into a scratch directory and writes nothing to either tree.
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
CLANG = os.environ.get("CLANG", "clang")
VCTOOLS = os.environ.get(
    "VCTOOLS",
    r"C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC\14.51.36231")
WINSDK = os.environ.get("WINSDK", r"C:\Program Files (x86)\Windows Kits\10")
SDKVER = os.environ.get("SDKVER", "10.0.26100.0")
RUNS = int(os.environ.get("RUNS", "5"))

# The band the control has to land in to prove the instrument. 011 published
# 0.83 from a single median; five medians on a machine that throttles will not
# land on 0.83 exactly, and a band this wide still fails loudly if the harness
# is measuring the wrong thing.
CONTROL_MIN, CONTROL_MAX = 0.70, 0.95

# 013's guard, carried: a point whose range exceeds this share of its own median
# cannot carry a per-unit claim. It does not abort the run, because the total
# over 37 units is an average and survives noise an individual row does not.
SPREAD_GUARD = 50.0

SCRATCH = os.path.join(tempfile.gettempdir(), "librarian-017")
os.makedirs(SCRATCH, exist_ok=True)
OBJ = os.path.join(SCRATCH, "unit.o")


def die(msg):
    raise SystemExit("ABORTED: %s" % msg)


if not os.path.isdir(os.path.join(LIBUV, ".git")):
    die("no libuv checkout at %s - override with LIBUV" % LIBUV)
if not os.path.isdir(os.path.join(VCTOOLS, "include")):
    die("no MSVC headers at %s\\include" % VCTOOLS)
if not os.path.isdir(os.path.join(WINSDK, "Include", SDKVER)):
    die("no Windows SDK %s at %s" % (SDKVER, WINSDK))
if RUNS < 2:
    die("RUNS must be at least 2 for a band to mean anything")

SYSTEM_INCLUDES = [
    "-isystem", os.path.join(VCTOOLS, "include"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "ucrt"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "um"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "shared"),
]

# -mno-incremental-linker-compatible is carried from 008, where the COFF
# TimeDateStamp was shown to be a wall clock. It is not needed for a timing
# measurement, and it is kept so these invocations are the same ones every
# other experiment in this repository times.
BASE = ["--target=x86_64-pc-windows-msvc", "-std=c11",
        "-mno-incremental-linker-compatible"]


def timed(argv, cwd):
    t = time.perf_counter()
    r = subprocess.run(argv, cwd=cwd, capture_output=True, text=True)
    micros = int((time.perf_counter() - t) * 1_000_000)
    if r.returncode != 0:
        die("%s failed in %s:\n%s" % (argv[0], cwd, r.stderr[:600]))
    return micros


def measure(unit, cwd, flags, extra=None):
    """Each arm's samples, the arms alternating and the order rotating.

    `extra` is an optional third arm measured in the same rotation. It carries
    the floor probe, and it is measured here rather than once at the end for
    the reason DECISIONS records twice over: a baseline measured in its own
    block inherits a different machine from the thing it is compared with. The
    first version of this script measured the floor at the end and reported
    that -O0's floor was 174% of a whole unit's parse, which is impossible -
    parsing uv.h alone cannot cost more than parsing a unit that includes it.
    That impossibility is what a baseline outside the alternation looks like
    when it is caught.
    """
    arms = [("syntax", [CLANG] + BASE + flags + ["-fsyntax-only", unit]),
            ("compile", [CLANG] + BASE + flags + ["-c", unit, "-o", OBJ])]
    if extra is not None:
        arms.append(("floor", extra))
    out = {name: [] for name, _ in arms}
    for run in range(RUNS):
        # Rotate, so no arm is always measured on the cooler machine.
        for i in range(len(arms)):
            name, argv = arms[(run + i) % len(arms)]
            out[name].append(timed(argv, cwd))
    return out


def band(xs):
    return statistics.median(xs), min(xs), max(xs)


def spread_pct(lo, hi, median):
    """013's measure: a point's range as a share of its own median."""
    return 100.0 * (hi - lo) / median if median else 0.0


def ms(micros):
    return micros / 1000.0


def report(title, units, cwd, flags, show_rows=True, floor_argv=None):
    print("######## %s ########" % title)
    print()
    if show_rows:
        print("%-28s %8s %9s %7s %9s %7s %6s"
              % ("UNIT", "BYTES", "SYNTAX", "SPREAD", "COMPILE", "SPREAD", "RATIO"))
    syntax_total = compile_total = 0
    rows, worst_spread, floor_samples = [], 0.0, []
    for unit in units:
        size = os.path.getsize(os.path.join(cwd, unit))
        arms = measure(unit, cwd, flags, extra=floor_argv)
        syntax, compiled = arms["syntax"], arms["compile"]
        floor_samples.extend(arms.get("floor", []))
        sm, slo, shi = band(syntax)
        cm, clo, chi = band(compiled)
        ss, cs = spread_pct(slo, shi, sm), spread_pct(clo, chi, cm)
        worst_spread = max(worst_spread, ss, cs)
        syntax_total += sm
        compile_total += cm
        rows.append((unit, size, sm, cm, ss, cs))
        if show_rows:
            print("%-28s %8d %6.0f ms %6.0f%% %6.0f ms %6.0f%% %6.2f"
                  % (unit, size, ms(sm), ss, ms(cm), cs, sm / cm))
    overall = syntax_total / compile_total
    print()
    print("  units            %d" % len(units))
    print("  syntax total     %.0f ms" % ms(syntax_total))
    print("  compile total    %.0f ms" % ms(compile_total))
    print("  RATIO            %.2f   (parse as a share of a full compile)" % overall)
    print("  worst spread     %.0f%% of its own median, over %d runs" % (worst_spread, RUNS))
    if worst_spread > SPREAD_GUARD:
        print("  ** NOT REPORTABLE PER UNIT: a point varying by more than %.0f%% of itself"
              % SPREAD_GUARD)
        print("     cannot carry a per-unit claim. The total is an average over %d units"
              % len(units))
        print("     and survives; individual rows above do not.")
    floor = None
    if floor_samples:
        fm, flo, fhi = band(floor_samples)
        median_unit_parse = statistics.median(r[2] for r in rows)
        floor = (fm, flo, fhi, median_unit_parse)
        print("  floor            %.0f ms (%.0f-%.0f over %d samples, interleaved)"
              % (ms(fm), ms(flo), ms(fhi), len(floor_samples)))
        print("                   parsing uv.h and nothing else; a median unit parses in"
              " %.0f ms," % ms(median_unit_parse))
        print("                   so %.0f%% of a unit's parse is the system headers rather"
              " than the unit" % (100.0 * fm / median_unit_parse))
    print()
    return overall, rows, worst_spread, floor


# ------------------------------------------------------------------ the control

# The `large` Collection is a generator plus a manifest rather than 49 committed
# files, so materialise it and verify every byte before timing anything on it.
# A control measured on an unverified tree is not a control.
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

control_units = sorted(
    "src/" + f for f in os.listdir(os.path.join(large, "src")) if f.endswith(".c"))
if not control_units:
    die("the large Collection has no units in src/")

control_flags = ["-O2", "-I", "include"] + SYSTEM_INCLUDES
control_ratio, _, _, _ = report(
    "Control: the `large` Collection, where 011 measured 0.83",
    control_units, large, control_flags, show_rows=False)

if not (CONTROL_MIN <= control_ratio <= CONTROL_MAX):
    die("the control gives %.2f, outside %.2f-%.2f. 011 published 0.83 on this "
        "fixture, so the instrument is measuring something else and no figure "
        "below would mean anything." % (control_ratio, CONTROL_MIN, CONTROL_MAX))
print("  CONTROL PASSES: %.2f is within %.2f-%.2f of 011's 0.83, so the "
      "instrument reproduces\n  a known number on a known input.\n"
      % (control_ratio, CONTROL_MIN, CONTROL_MAX))

# ------------------------------------------------------------------- the subject

CMAKE_LIST = re.compile(r"set\(uv_sources(.*?)\)", re.S)
CMAKE_WIN = re.compile(r"if\(WIN32\)(.*?)\nelse\(\)", re.S)
CMAKE_SRC = re.compile(r"(src/[\w./-]+\.c)")

text = open(os.path.join(LIBUV, "CMakeLists.txt"), encoding="utf-8").read()
common, win = CMAKE_LIST.search(text), CMAKE_WIN.search(text)
if not common or not win:
    die("CMakeLists.txt no longer has the shape this script reads")
units, seen = [], set()
for u in CMAKE_SRC.findall(common.group(1)) + CMAKE_SRC.findall(win.group(1)):
    if u not in seen and os.path.isfile(os.path.join(LIBUV, u)):
        seen.add(u)
        units.append(u)
units.sort(key=lambda u: os.path.getsize(os.path.join(LIBUV, u)))

uv_flags_base = ["-DWIN32_LEAN_AND_MEAN", "-D_WIN32_WINNT=0x0A00",
                 "-D_CRT_DECLARE_NONSTDC_NAMES=0",
                 "-I", "include", "-I", "src"] + SYSTEM_INCLUDES

# The floor every unit pays before it has any code of its own. uv.h includes
# uv/win.h, which includes windows.h, and that is tens of thousands of lines of
# system header in front of every one of the 37 units. If the floor is most of
# a unit's parse, then the ratio has almost nothing to do with unit size and the
# premise of this item - that larger units would amortise the parse - is wrong
# for this platform. Measured rather than asserted, because it is the whole
# explanation.
FLOOR = os.path.join(SCRATCH, "floor.c")
with open(FLOOR, "w", encoding="utf-8", newline="\n") as f:
    f.write('#include "uv.h"\n')
EMPTY = os.path.join(SCRATCH, "empty.c")
with open(EMPTY, "w", encoding="utf-8", newline="\n") as f:
    f.write("int librarian_017_empty(void) { return 0; }\n")

results = {}
for opt in ("-O2", "-O0"):
    label = ("libuv, %s - %s" % (opt, "what a release build does" if opt == "-O2"
                                 else "what a debug build does"))
    flags = [opt] + uv_flags_base
    # The floor rides along as a third arm in the same rotation, so it is
    # measured across the whole run rather than in a block of its own.
    floor_argv = [CLANG] + BASE + flags + ["-fsyntax-only", FLOOR]
    results[opt] = report(label, units, LIBUV, flags, floor_argv=floor_argv)

print("######## What clang costs before it reads anything of ours ########")
print()
for opt in ("-O2", "-O0"):
    empty = measure(EMPTY, LIBUV, [opt] + SYSTEM_INCLUDES)
    print("  %s  an empty unit: %.0f ms syntax, %.0f ms compile  (process start and exit)"
          % (opt, ms(band(empty["syntax"])[0]), ms(band(empty["compile"])[0])))
print()

# ------------------------------------------------------------------- the answer

print("######## Does the ratio fall with unit size? ########")
print()
print("%-8s %11s %10s %10s %9s" % ("OPT", "SMALLEST 9", "MIDDLE 19", "LARGEST 9", "ALL 37"))
for opt in ("-O2", "-O0"):
    overall, rows, _, _ = results[opt]

    def bucket(sl):
        return sum(r[2] for r in sl) / sum(r[3] for r in sl)

    print("%-8s %11.2f %10.2f %10.2f %9.2f"
          % (opt, bucket(rows[:9]), bucket(rows[9:28]), bucket(rows[28:]), overall))
print()
print("  rows are sorted by unit size, so the three buckets are size bands:")
o2 = results["-O2"][1]
print("    smallest 9: %d - %d bytes" % (o2[0][1], o2[8][1]))
print("    middle 19:  %d - %d bytes" % (o2[9][1], o2[27][1]))
print("    largest 9:  %d - %d bytes" % (o2[28][1], o2[-1][1]))
print()
print("  the control, five-line units:   %.2f" % control_ratio)
print("  libuv at -O2, release:          %.2f" % results["-O2"][0])
print("  libuv at -O0, debug:            %.2f" % results["-O0"][0])
print()
print("  the share of a unit's parse that is the system headers, not the unit:")
for opt in ("-O2", "-O0"):
    _, _, _, floor = results[opt]
    if floor is None:
        continue
    fm, flo, fhi, median_parse = floor
    share = 100.0 * fm / median_parse
    print("    %s  floor %.0f ms (%.0f-%.0f) against a median unit's %.0f ms = %.0f%%"
          % (opt, ms(fm), ms(flo), ms(fhi), ms(median_parse), share))
    if share > 100.0:
        print("        ** IMPOSSIBLE: parsing uv.h alone cannot cost more than parsing a")
        print("           unit that includes it. The floor is noise-dominated here and")
        print("           no share may be quoted from this run.")
print()
print("  runs per arm per unit: %d, arms alternating, order rotated between runs" % RUNS)
worst = max(results["-O2"][2], results["-O0"][2])
print("  worst per-unit spread across both opt levels: %.0f%%" % worst)
