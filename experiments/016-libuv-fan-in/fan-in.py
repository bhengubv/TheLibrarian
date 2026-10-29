"""Experiment 016 - what a real tree's shared headers cost, before any replay.

Plan 3's verdict named one question as the deciding one and said it had never
been asked: HOW OFTEN IS A SHARED HEADER ACTUALLY EDITED? Identity loses 7% to
25% on a shared-header edit and wins 4.4x to 6.3x on everything else, so the
frequency decides whether the loss matters at all.

This answers it for libuv's Windows build, from history, before Plan 4 builds
any replay machinery. It compiles nothing and links nothing.

Two things it is careful about.

The include closure is asked of the PREPROCESSOR, not scanned out of the text.
libuv's uv.h selects its platform header with #if, so a textual scan counts
include/uv/darwin.h and src/unix/internal.h among the shared headers of a
Windows build. That inflates the only number this script exists to produce: the
textual scan says 51.5% of relevant commits touch a shared header and the
preprocessor says 46.1%, and the difference is unix-only commits being counted
against a Windows build.

The unit list is taken from the project's own CMakeLists.txt WIN32 branch rather
than from a glob of src/, because src/ holds every platform's units and a glob
would key 87 units a Windows build never compiles.

Reads only. Writes nothing - not to the repository, and not to the fixture.
"""
import collections
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))

LIBUV = os.environ.get("LIBUV", r"C:\Development\repos\reference\libuv")
CLANG = os.environ.get("CLANG", "clang")
VCTOOLS = os.environ.get(
    "VCTOOLS",
    r"C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC\14.51.36231")
WINSDK = os.environ.get("WINSDK", r"C:\Program Files (x86)\Windows Kits\10")
SDKVER = os.environ.get("SDKVER", "10.0.26100.0")


def die(msg):
    raise SystemExit("ABORTED: %s" % msg)


if not os.path.isdir(os.path.join(LIBUV, ".git")):
    die("no libuv checkout at %s - override with LIBUV" % LIBUV)
if not os.path.isdir(os.path.join(VCTOOLS, "include")):
    die("no MSVC headers at %s\\include" % VCTOOLS)
if not os.path.isdir(os.path.join(WINSDK, "Include", SDKVER)):
    die("no Windows SDK %s at %s" % (SDKVER, WINSDK))

# libuv's own Windows defines, from CMakeLists.txt. They matter here rather than
# being cosmetic: _WIN32_WINNT selects which SDK declarations exist, and getting
# it wrong changes which headers the preprocessor reaches.
CFLAGS = [
    "--target=x86_64-pc-windows-msvc", "-std=c11",
    "-DWIN32_LEAN_AND_MEAN", "-D_WIN32_WINNT=0x0A00",
    "-D_CRT_DECLARE_NONSTDC_NAMES=0",
    "-I", os.path.join(LIBUV, "include"),
    "-I", os.path.join(LIBUV, "src"),
    "-isystem", os.path.join(VCTOOLS, "include"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "ucrt"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "um"),
    "-isystem", os.path.join(WINSDK, "Include", SDKVER, "shared"),
]

CMAKE_LIST = re.compile(r"set\(uv_sources(.*?)\)", re.S)
CMAKE_WIN = re.compile(r"if\(WIN32\)(.*?)\nelse\(\)", re.S)
CMAKE_SRC = re.compile(r"(src/[\w./-]+\.c)")


def units_from_cmakelists():
    """The 37 units a Windows build of libuv compiles, per the project itself."""
    text = open(os.path.join(LIBUV, "CMakeLists.txt"), encoding="utf-8").read()
    common = CMAKE_LIST.search(text)
    win = CMAKE_WIN.search(text)
    if not common or not win:
        die("CMakeLists.txt no longer has the shape this script reads - "
            "check set(uv_sources ...) and if(WIN32)")
    found = CMAKE_SRC.findall(common.group(1)) + CMAKE_SRC.findall(win.group(1))
    # The WIN32 branch also appends src/win/snprintf.c to uv_test_sources; the
    # library compiles it once either way, and a duplicate would double-count
    # its headers' fan-in.
    out, seen = [], set()
    for u in found:
        if u not in seen and os.path.isfile(os.path.join(LIBUV, u)):
            seen.add(u)
            out.append(u)
    return out


def repo_relative(path):
    prefix = os.path.normcase(os.path.normpath(LIBUV))
    p = os.path.normpath(path.replace("\\", "/"))
    if not os.path.normcase(p).startswith(prefix):
        return None  # a system header: not our concern
    return os.path.relpath(p, prefix).replace("\\", "/")


def closure(unit):
    """Every project header this unit reads, per clang -MM."""
    r = subprocess.run([CLANG] + CFLAGS + ["-MM", os.path.join(LIBUV, unit)],
                       capture_output=True, text=True)
    if r.returncode != 0:
        die("clang -MM failed on %s:\n%s" % (unit, r.stderr[:500]))
    body = r.stdout.split(":", 1)[1] if ":" in r.stdout else r.stdout
    out = set()
    for tok in body.replace("\\\n", " ").split():
        if tok == "\\":
            continue
        rel = repo_relative(tok)
        if rel and rel != unit and re.match(r"^(include|src)/", rel):
            out.add(rel)
    return out


UNITS = units_from_cmakelists()
head = subprocess.run(["git", "-C", LIBUV, "log", "--format=%H %s", "-1"],
                      capture_output=True, text=True, check=True).stdout.strip()

print("fixture  https://github.com/libuv/libuv")
print("at       %s" % LIBUV)
print("head     %s" % head)
print("clang    %s" % subprocess.run([CLANG, "--version"], capture_output=True,
                                     text=True).stdout.splitlines()[0])
print()

closures = {u: closure(u) for u in UNITS}
fanin = collections.Counter()
for hs in closures.values():
    for h in hs:
        fanin[h] += 1

units = set(UNITS)
shared = {h for h, n in fanin.items() if n >= 2}
private = {h for h, n in fanin.items() if n == 1}

print("units a Windows build compiles: %d" % len(UNITS))
print("project headers it reaches:     %d" % len(fanin))
print()
print("%-30s %s" % ("HEADER", "UNITS THAT READ IT"))
for h, n in fanin.most_common():
    print("%-30s %d" % (h, n))
print()
print("shared headers (>=2 units): %d" % len(shared))
print("private headers (1 unit):   %d  %s" % (len(private), sorted(private)))

no_headers = sorted(u for u, hs in closures.items() if not hs)
print("units reading no project header at all: %d  %s" % (len(no_headers), no_headers))

sizes = sorted(((os.path.getsize(os.path.join(LIBUV, u)), u) for u in UNITS), reverse=True)
median = sizes[len(sizes) // 2]
print()
print("unit bytes: total %d, median %d (%s), largest %s %d, smallest %s %d"
      % (sum(s for s, _ in sizes), median[0], median[1],
         sizes[0][1], sizes[0][0], sizes[-1][1], sizes[-1][0]))
print("  for comparison, the `large` Collection's units are about 200 bytes each")

log = subprocess.run(["git", "-C", LIBUV, "log", "--no-merges", "--name-only",
                      "--format=@@%H"], capture_output=True, text=True, check=True).stdout
commits, cur = [], None
for line in log.splitlines():
    if line.startswith("@@"):
        cur = (line[2:], set())
        commits.append(cur)
    elif line.strip() and cur is not None:
        cur[1].add(line.strip().replace("\\", "/"))

watched = units | shared | private
untouched = sum(1 for _, files in commits if not (files & watched))
print()
print("commits in history, merges excluded: %d" % len(commits))
print("  touching nothing a Windows build reads: %d (%.1f%%)"
      % (untouched, 100.0 * untouched / len(commits)))
print("  -- those are the commits where a Windows build recognises everything")
print()
print("%-12s %9s %20s %20s %16s"
      % ("WINDOW", "RELEVANT", "SHARED HEADER", "UNITS ONLY", "PRIVATE HEADER"))
for label, window in (("all history", commits), ("last 1000", commits[:1000]),
                      ("last 500", commits[:500]), ("last 200", commits[:200])):
    rel = sh = pv = uo = 0
    for _, files in window:
        ts, tp, tu = bool(files & shared), bool(files & private), bool(files & units)
        if not (ts or tp or tu):
            continue
        rel += 1
        if ts:
            sh += 1          # every reader's fingerprint misses
        elif tp:
            pv += 1          # one reader's fingerprint misses
        else:
            uo += 1          # no header moved: the index answers for the rest
    if rel == 0:
        print("%-12s %9d" % (label, 0))
        continue
    print("%-12s %9d %12d (%4.1f%%) %12d (%4.1f%%) %9d (%4.1f%%)"
          % (label, rel, sh, 100.0 * sh / rel, uo, 100.0 * uo / rel,
             pv, 100.0 * pv / rel))

print()
print("most-edited shared headers, all history:")
top = collections.Counter()
for _, files in commits:
    for f in files & shared:
        top[f] += 1
for h, n in top.most_common(8):
    print("  %-26s %4d commits   read by %2d units" % (h, n, fanin[h]))
