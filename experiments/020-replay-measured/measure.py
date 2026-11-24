"""Experiment 020 - the replay measured.

Plan 4 item D. Experiment 019 built the replay and counted what each rule would
rebuild. It did not run the other rule, it reported wall time only, and it could
not say which of the commits it priced actually needed the work. This does all
three.

WHAT THIS ADDS TO 019, AND WHY EACH ONE CHANGES WHAT CAN BE CLAIMED.

The timestamp rule is executed rather than counted. 019 computed a stale set and
compared counts against it. A count is not a cost: 37 compiles of `src/win/fs.c`
and 37 of a 200-byte unit are the same count. So the stale set is compiled, at
the same parallelism, with the same flags, and linked - and the two arms are
alternated, because 014 measured its baseline outside the alternation and the
correction cost 11 points.

Total processor time is reported alongside wall time, per Plan 3 item A. Wall
time is what somebody waits for; processor time is what the machine did, and on
a laptop that is heat. A job object accounts for every process spawned, this
process's own CPU subtracted out. The procedure is controlled against a workload
whose processor time is known by construction before anything else runs.

Object bytes are compared across commits, which is the question 016 could not
answer. 008 showed a comment in a shared header moves no object. So of the units
the timestamp rule rebuilds on a shared-header commit, some number genuinely
needed it and the rest are the waste both rules are measured against. That makes
the comparison three-way - Make rebuilds N, identity rebuilds M, K were needed -
and K is the only one of the three that is a property of the commit rather than
of a build system.

The checkout framing is measured rather than asserted. 016 says a checkout moves
every file's modification time, so the timestamp rule rebuilds all 37 units on
every commit, and that is where its 67.4% comes from. It is stated there as a
condition, not a measurement. Here the filesystem is read after each checkout
and the files git actually rewrote are counted.

It clones the fixture into a scratch directory and checks out commits THERE.
It writes nothing to either tree.
"""
import csv
import ctypes
import hashlib
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

# PLATFORM selects the toolchain and the processor-time accounting, and
# NOTHING else: every policy, every gate and every printed line below is
# shared. 024 established this pattern - parameterise the harness rather
# than copy it - because two copies drift and the first figure that
# disagrees is then impossible to attribute to the platform rather than to
# the divergence. The Windows defaults are the ones 020 published with.
PLATFORM = os.environ.get("PLATFORM", "windows")
if PLATFORM not in ("windows", "linux"):
    sys.exit("PLATFORM must be windows or linux, not %r" % PLATFORM)
LINUX = PLATFORM == "linux"
if not LINUX:
    from ctypes import wintypes
else:
    import resource

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))

LIBUV = os.environ.get("LIBUV", r"C:\Development\repos\reference\libuv")
HEAD_REV = os.environ.get("HEAD_REV", "33395d14")
# THE FIXTURE, which until experiment 041 was libuv and nothing else.
#
# Every default below is libuv's, so a run that names no fixture
# reproduces the figure 020 and 037 published, in the same scratch
# directory, from the same code. 041 supplies a C++ tree instead, and the
# only things it has to say are the tree, the revision, the cmake target
# and whatever switch turns that project's tests off.
#
# LIBUV is still read, because three experiment scripts and two documents
# name it, and a parameter nobody can spell is not a parameter.
FIXTURE = os.environ.get("FIXTURE", "libuv")
TREE = os.environ.get("TREE") or LIBUV
LIBUV = TREE
# The cmake target whose units are replayed. cmake emits every unit once
# per library target with identical flags, so this is what picks one.
TARGET = os.environ.get("TARGET", "uv_a")
TARGET_DIR = os.environ.get("TARGET_DIR", TARGET + ".dir")
# The two archives this harness writes itself, one per arm.
LIB_PREFIX = os.environ.get("LIB_PREFIX", "lib" + TARGET + "-")
# Whatever else this project needs told. libuv needs nothing; re2 needs
# RE2_BUILD_TESTING=OFF, because BUILD_TESTING=OFF does not reach it.
EXTRA_CMAKE = shlex.split(os.environ.get("EXTRA_CMAKE", ""))
# The language the fixture is written in, which is asked of the driver
# and not guessed: the system include path for C++ carries the standard
# library's headers and the C one does not, so our own compiler would
# fail on the first #include <string> of a C++ tree if this said c.
LANG = os.environ.get("LANG_", "c")
if LANG not in ("c", "c++"):
    sys.exit("LANG_ must be c or c++, not %r" % LANG)
COMMITS = int(os.environ.get("COMMITS", "100"))
JOBS = int(os.environ.get("JOBS", "4"))
# Compile every recognised unit anyway and compare the bytes. On by default
# here: 019 ran this gate over 24 commits and this run covers 100, so leaving
# it off would extend the precision claim onto commits the gate never saw.
VERIFY = os.environ.get("VERIFY_OBJECTS", "1") not in ("", "0", "no")
# Which parser answers "what does this unit use". The default is the route 020
# published and 037 measured at 387% of a compile, so a run that names none
# reproduces this file's own figure.
#
# WHICH NAMES ARE LEGAL IS NOT DECIDED HERE, AND IT USED TO BE. This line sat
# under it:
#
#     if DERIVE not in ("ast-json", "own-parse"):
#         sys.exit("DERIVE must be ast-json or own-parse, not %r" % DERIVE)
#
# A tuple of two, in the harness that produces every cost figure this project
# quotes. The route it left out is the only one measured UNDER the bar this
# project has to clear - 58.5% of a compile, time-weighted, on this harness's
# own fixture, against a 74.8% bar (035). So the cheapest route in the tree
# could not be replayed, and tools/efficiency.sh failed C at 2.18x and C++ at
# 7.29x on figures from the two routes that are dearer, with nothing in either
# row saying a third existed.
#
# The list is now asked of the binary, below, once it has been resolved - the
# same way tools/all.sh asks it for the suite register instead of keeping one.
DERIVE = os.environ.get("DERIVE", "ast-json")
# WHICH COMPILER MAKES THE OBJECTS, which is a different question from which
# parser answers "what does this unit use".
#
#   deferred   the toolchain named on the command line compiles; our compiler
#              is only asked for a key. Every figure 020, 027 and 037 publish.
#   published  OUR compiler makes the object and the key out of one parse. The
#              route native.rs calls Published, and the only one where identity
#              costs nothing but a walk - but it builds what our own compiler
#              can build and compares against a baseline compiled by clang, so the
#              RATIO it produces is two compilers deep and the gates are what it
#              is for.
POLICY = os.environ.get("POLICY", "deferred")
if POLICY not in ("deferred", "eager", "published"):
    sys.exit("POLICY must be deferred, eager or published, not %r" % POLICY)
# Share preprocessed includes across the units of one build - experiment 039.
# Our compiler only, so it does nothing unless POLICY or DERIVE reaches it.
SHARE_HEADERS = os.environ.get("SHARE_HEADERS", "0") not in ("", "0", "no")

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

# On Linux the same five tools, from wherever this machine keeps them. The
# driver is a plain clang rather than clang-cl, the archiver is ar rather
# than llvm-lib, and there is no resource compiler in the picture at all.
if LINUX:
    CMAKE = os.environ.get("CMAKE", "cmake")
    NINJA = os.environ.get("NINJA", "ninja")
    CLANG_CL = os.environ.get(
        "CC_DRIVER",
        "/home/geektrading/android/prebuilts/clang/host/linux-x86/"
        "clang-r574158/bin/clang")
    # Absolute, resolved here. cmake writes CMAKE_AR into the ninja file as
    # given, and ninja runs it from the BUILD directory, so a bare "ar" became
    # /tmp/librarian-020/ar and the archive step failed - which cost the
    # no-op floor its measurement and nothing else, silently, because the
    # floor is allowed to be unavailable.
    LLVM_LIB = os.environ.get("AR") or shutil.which("ar") or "ar"
    if not os.path.isabs(LLVM_LIB):
        LLVM_LIB = shutil.which(LLVM_LIB) or LLVM_LIB
    LIBRARIAN = os.environ.get(
        "LIBRARIAN", os.path.join(ROOT, "target", "release", "librarian"))

def product_routes(binary):
    """The routes this binary offers, asked of this binary.

    One line per route: the name, a tab, and `our-parse` when that route
    parses with our own compiler. Both facts are declared in
    `src/native.rs::Route` and printed by `librarian routes`, so this harness
    holds neither.

    A failure here is fatal and says so. A harness that cannot tell which
    routes exist has no business deciding that one of them does not.
    """
    r = subprocess.run([binary, "routes"], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit("`%s routes` failed, so this harness cannot be told which "
                 "routes exist: %s"
                 % (binary, ((r.stderr or "") + (r.stdout or "")).strip()[:300]))
    offered = {}
    for line in r.stdout.splitlines():
        parts = line.split("\t")
        name = parts[0].strip()
        if name:
            offered[name] = len(parts) > 1 and parts[1].strip() == "our-parse"
    if not offered:
        sys.exit("`%s routes` printed nothing" % binary)
    return offered


ROUTES = product_routes(LIBRARIAN)
if DERIVE not in ROUTES:
    sys.exit("DERIVE must be one of %s, not %r - that list came from `%s routes`"
             % (", ".join(sorted(ROUTES)), DERIVE, LIBRARIAN))

# The driver is the one name this harness uses for "the C compiler", so
# that the platform appears in one place rather than at every call site.
DRIVER = CLANG_CL
ARCHIVER = LLVM_LIB

# libuv keeps the directory it has always had, so 020's and 037's runs
# land where their logs say they do; another fixture gets its own.
SCRATCH = os.path.join(tempfile.gettempdir(),
                       "librarian-020" if FIXTURE == "libuv"
                       else "librarian-020-" + FIXTURE)
WORK = os.path.join(SCRATCH, FIXTURE + "-work")
BUILD = os.path.join(SCRATCH, "cmake")
CATALOGUE = os.path.join(SCRATCH, "catalogue")
BASE_OBJ = os.path.join(SCRATCH, "base-obj")
VERIFY_OBJ = os.path.join(SCRATCH, "verify-obj")
LOCK = os.path.join(SCRATCH, "run.lock")
CSV_PATH = os.path.join(SCRATCH, "commits.csv")
LOGS = os.path.join(SCRATCH, "logs")

BUILD_FILES = ("CMakeLists.txt", "cmake/")
# An ar archive is .a and a lib is .lib. Only the filename differs.
LIB_EXT = ".a" if LINUX else ".lib"

# ---------------------------------------------------------------- processor time

kernel32 = None if LINUX else ctypes.WinDLL("kernel32", use_last_error=True)
JobObjectBasicAccountingInformation = 1

# Every signature declared. Left to ctypes' defaults a HANDLE is passed as a
# 32-bit int and a 64-bit handle is silently truncated; the first run of the
# control for this failed with ERROR_INVALID_HANDLE for exactly that reason,
# which in a less careful harness would have surfaced as a processor time of
# zero rather than as an error.
if not LINUX:
  kernel32.CreateJobObjectW.restype = wintypes.HANDLE
  kernel32.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
  kernel32.GetCurrentProcess.restype = wintypes.HANDLE
  kernel32.GetCurrentProcess.argtypes = []
  kernel32.AssignProcessToJobObject.restype = wintypes.BOOL
  kernel32.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
  kernel32.QueryInformationJobObject.restype = wintypes.BOOL
  kernel32.QueryInformationJobObject.argtypes = [
    wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD,
    ctypes.POINTER(wintypes.DWORD)]


if not LINUX:
  class ACCOUNTING(ctypes.Structure):
    _fields_ = [
        ("TotalUserTime", ctypes.c_int64),
        ("TotalKernelTime", ctypes.c_int64),
        ("ThisPeriodTotalUserTime", ctypes.c_int64),
        ("ThisPeriodTotalKernelTime", ctypes.c_int64),
        ("TotalPageFaultCount", wintypes.DWORD),
        ("TotalProcesses", wintypes.DWORD),
        ("ActiveProcesses", wintypes.DWORD),
        ("TotalTerminatedProcesses", wintypes.DWORD),
    ]


class Processor:
    """Wall and total processor time of everything this process spawns.

    `time.process_time()` reports this process only and every compile happens
    in a child, so it would report roughly zero. `GetProcessTimes` on a child
    reports that child only, and both ninja and librarian spawn their own
    children. A job object accounts for every process that ran in it, including
    ones that have exited; the current process joins the job before anything is
    spawned, so no child can start outside it.
    """

    def __init__(self):
        if LINUX:
            self.job = None
            return
        self.job = kernel32.CreateJobObjectW(None, None)
        if not self.job:
            raise OSError(f"CreateJobObject failed: {ctypes.get_last_error()}")
        if not kernel32.AssignProcessToJobObject(
                self.job, kernel32.GetCurrentProcess()):
            raise OSError(
                f"AssignProcessToJobObject failed: {ctypes.get_last_error()}")

    def _job_us(self):
        if LINUX:
            # getrusage(RUSAGE_CHILDREN) is the same quantity a job object
            # reports: user plus system time of every child this process
            # has waited for, and of their children in turn, which is why
            # ninja's and librarian's own children are counted. It is
            # cumulative and monotonic, so the deltas below work
            # unchanged. processor_control() proves all of that against a
            # workload of known cost before anything else runs, and it is
            # the same control the Windows arm passes.
            r = resource.getrusage(resource.RUSAGE_CHILDREN)
            return int((r.ru_utime + r.ru_stime) * 1_000_000)
        info = ACCOUNTING()
        if not kernel32.QueryInformationJobObject(
                self.job, JobObjectBasicAccountingInformation,
                ctypes.byref(info), ctypes.sizeof(info), None):
            raise OSError(
                f"QueryInformationJobObject failed: {ctypes.get_last_error()}")
        return (info.TotalUserTime + info.TotalKernelTime) // 10

    def mark(self):
        return (self._job_us(), int(time.process_time() * 1_000_000),
                time.perf_counter())

    def since(self, mark):
        """(processor us spent by children, wall us) since mark.

        This process's own CPU is subtracted. It is the harness, and charging
        the harness to the thing being measured would flatter whichever arm the
        harness happened to do least work for.
        """
        job, own, wall = self.mark()
        return (max(0, (job - mark[0]) - (own - mark[1])),
                int((wall - mark[2]) * 1_000_000))


CPU = None      # filled in main
ENV = None      # filled in main, so a missing toolchain fails once and loudly
KEY_ISYSTEM = []  # filled in main, and only when DERIVE asks for it

BURN = ("import time\n"
        "t = time.process_time()\n"
        "x = 0\n"
        "while time.process_time() - t < %f:\n"
        "    x += 1\n")


def processor_control():
    """Prove the processor-time procedure against a workload of known cost.

    Three assumptions - that a job accounts for grandchildren, that its
    counters survive the child exiting, and that a delta with our own CPU
    subtracted is the children's - are each wrong in a way that would be
    invisible in a result. N children each burning T seconds must account for
    about N*T, and processor time must come apart from wall time, or what is
    being reported as processor time is wall time wearing a hat.
    """
    def burn(seconds):
        subprocess.run([sys.executable, "-c", BURN % seconds],
                       capture_output=True)

    m = CPU.mark()
    burn(1.0)
    one_cpu, one_wall = CPU.since(m)

    m = CPU.mark()
    with ThreadPoolExecutor(max_workers=4) as pool:
        list(pool.map(burn, [1.0] * 4))
    four_cpu, four_wall = CPU.since(m)

    print(f"control: 1 child x 1.0s -> cpu {one_cpu/1e6:.2f}s "
          f"wall {one_wall/1e6:.2f}s; 4 children x 1.0s -> cpu "
          f"{four_cpu/1e6:.2f}s wall {four_wall/1e6:.2f}s")
    if not 0.9 <= one_cpu / 1e6 <= 1.6:
        sys.exit(f"one child burning 1.0s of processor time was measured at "
                 f"{one_cpu/1e6:.2f}s, so the measurement is wrong and every "
                 f"processor figure below it would be wrong too")
    if not 3.5 <= four_cpu / 1e6 <= 5.5:
        sys.exit(f"four children burning 1.0s each were measured at "
                 f"{four_cpu/1e6:.2f}s, so spawned work is not being accounted")
    if four_cpu <= four_wall * 1.8:
        sys.exit(f"processor time {four_cpu/1e6:.2f}s did not come apart from "
                 f"wall time {four_wall/1e6:.2f}s on a workload that is four "
                 f"times parallel, so this is measuring wall time twice")


# ---------------------------------------------------------------- the fixture

def fwd(p):
    return p.replace("\\", "/")


def key_isystem():
    """The system include path our own compiler needs, asked of the toolchain.

    `src/cc/sysinclude.sh` says why this is not a guess: a distribution puts
    the multiarch headers in /usr/include/x86_64-linux-gnu and the compiler's
    own stddef.h inside its installation, which moves with every release. The
    list is read from the driver standing next to us and passed as declared
    facts, which is also how it gets into the key.
    """
    # ASKED OF THE ROUTE, NOT OF ITS NAME. This read `if DERIVE !=
    # "own-parse"`, which is correct about that route and silently wrong the
    # moment another one parses with our compiler - and wrong already for
    # POLICY=published, where OUR compiler makes the object whichever route
    # computes the key. `build-c` refuses that combination for want of the
    # include path, so a published run with any other route died on an error
    # this function could have prevented.
    if not (ROUTES.get(DERIVE, False) or POLICY == "published"):
        return []
    r = subprocess.run([DRIVER, "-E", "-Wp,-v", "-x" + LANG, os.devnull],
                       capture_output=True, text=True)
    text = (r.stderr or "") + (r.stdout or "")
    dirs, inside = [], False
    for line in text.splitlines():
        if line.startswith("#include <...> search starts here"):
            inside = True
            continue
        if line.startswith("End of search list"):
            break
        if inside and line.startswith(" "):
            d = line.strip()
            if os.path.isdir(d):
                dirs.append(d)
    if not dirs:
        sys.exit("could not read the system include path out of %s, and our own "
                 "compiler cannot parse anything without it" % DRIVER)
    return dirs


def toolchain_env():
    """The declared toolchain, identical to 018's and 019's, so these builds
    are the builds experiment 018 proved buildable.

    On Linux the compiler finds its own headers and libraries, so there is
    nothing to declare and nothing is invented.
    """
    env = dict(os.environ)
    if LINUX:
        return env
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


def rewritten_since(t0):
    """Tracked files whose modification time moved, read from the filesystem.

    This is the measurement 016 did not make. Its 67.4% holds only if a
    checkout moves every file's modification time, which is stated there as a
    condition on the number rather than as something anybody looked at.
    """
    moved = 0
    total = 0
    for dirpath, dirnames, filenames in os.walk(WORK):
        if ".git" in dirnames:
            dirnames.remove(".git")
        for fn in filenames:
            p = os.path.join(dirpath, fn)
            try:
                mt = os.path.getmtime(p)
            except OSError:
                continue
            total += 1
            if mt >= t0:
                moved += 1
    return moved, total


def configure():
    """Configure with cmake and return (units, flags) read from the project."""
    shutil.rmtree(BUILD, ignore_errors=True)
    log = os.path.join(LOGS, "configure.log")
    common = [
        CMAKE, "-G", "Ninja", "-S", fwd(WORK), "-B", fwd(BUILD),
        "-DCMAKE_MAKE_PROGRAM=" + fwd(NINJA),
        "-DCMAKE_C_COMPILER=" + fwd(DRIVER),
        "-DCMAKE_CXX_COMPILER=" + fwd(DRIVER),
        "-DCMAKE_AR=" + fwd(ARCHIVER),
        "-DCMAKE_BUILD_TYPE=Release",
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON",
        "-DBUILD_TESTING=OFF",
        "-DENABLE_CLANG_TIDY=OFF",
        "-DCMAKE_POLICY_VERSION_MINIMUM=3.10",
    ] + EXTRA_CMAKE
    # Windows needs its linker and its resource compiler named; Linux has
    # neither in this picture.
    #
    # The C++ compiler is the same driver as the C one, which was harmless
    # while libuv was the only fixture because libuv compiles no C++. 041
    # compiles nothing else, and it is still right: clang decides C++ from
    # the input, and this clang built re2's 23 units and archived
    # libre2.a in 3.65 seconds before this parameter was written. clang++
    # differs in what it LINKS, and this harness links nothing.
    if not LINUX:
        common += [
            "-DCMAKE_LINKER=" + fwd(os.path.join(LLVM, "lld-link.exe")),
            "-DCMAKE_RC_COMPILER=" + fwd(
                os.path.join(WINSDK, "bin", SDKVER, "x64", "rc.exe")),
        ]
    with open(log, "w", encoding="utf-8", errors="replace") as f:
        rc = subprocess.call(common, stdout=f, stderr=subprocess.STDOUT,
                             env=ENV, cwd=SCRATCH)
    if rc != 0:
        return None, None
    return read_compile_commands()


def read_compile_commands():
    """The unit list and the flags, from the project rather than from a glob.

    Only the static target: cmake emits every unit twice, once per library
    target, with identical flags, and replaying both would double every count.
    """
    p = os.path.join(BUILD, "compile_commands.json")
    if not os.path.exists(p):
        return None, None
    entries = [e for e in json.load(open(p, encoding="utf-8"))
               if TARGET_DIR in e.get("output", "").replace("\\", "/")
               or TARGET_DIR in e.get("command", "").replace("\\", "/")]
    if not entries:
        return None, None

    units, flagsets = [], set()
    for e in entries:
        units.append(os.path.normpath(e["file"]))
        flagsets.add(tuple(shared_flags(e["command"])))
    if len(flagsets) != 1:
        sys.exit(f"the {len(entries)} units of {TARGET} disagree about their flags "
                 f"in {len(flagsets)} ways; this harness assumes one target "
                 f"means one flag list")
    units.sort()
    flags = list(next(iter(flagsets)))
    # libuv's cmake flags produce objects that are not reproducible: two
    # compiles differ by one byte at offset 4, the COFF TimeDateStamp.
    # Experiment 008 established this and docs/TOOLCHAINS.md records it.
    # Without it there is no such thing as "the object this input produces",
    # so there is nothing for identity to be the identity OF - and 019's first
    # run left it out and reported 852 missed changes.
    #
    # 023 measured the same gate on Linux and it passes with NO flag, so
    # adding one there would be carrying a Windows workaround onto a
    # platform that does not need it - and -mno-incremental-linker-compatible
    # is about COFF, which ELF objects do not have.
    if not LINUX:
        flags.append("-mno-incremental-linker-compatible")
    return units, flags


def shared_flags(command):
    """Everything from a cmake compile command except what is per unit.

    Dropped: the compiler, the source, the object path and the PDB path. The
    PDB matters beyond tidiness - 008 showed debug information defeats content
    identity, because the object embeds its own absolute path.
    """
    parts = command.split()
    out, i = [], 1
    while i < len(parts):
        p = parts[i]
        low = p.lower()
        if low.startswith(("/fo", "-fo", "/fd", "-fd", "/fs", "-fs")):
            i += 1
            continue
        # clang-cl names its output /Fo<path>, one token, which the line above
        # drops. A plain driver names it `-o <path>`, two tokens, and cmake
        # also asks it for a dependency file with `-MD -MT <t> -MF <f>`. Left
        # in, every compile below would carry a second -o and write a .d file
        # into the harness's working directory - and the per-unit object path
        # would be part of what this function calls SHARED flags, which is
        # exactly what it exists to strip.
        if LINUX and p in ("-o", "-MT", "-MQ", "-MF"):
            i += 2
            continue
        if LINUX and p in ("-MD", "-MMD", "-MP"):
            i += 1
            continue
        if p == "-c":
            i += 2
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
    prints no rule at all, so every closure would come back empty and every
    unit would look untouched by every header change.
    """
    # /clang:-MM for clang-cl, plain -MM for a plain clang driver. The
    # docstring above is why this matters: the wrong one prints no rule at
    # all, every closure comes back empty, and every unit looks untouched
    # by every header change.
    mm = "-MM" if LINUX else "/clang:-MM"
    r = subprocess.run([DRIVER, *flags, mm, unit],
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


def digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def stems_collide(units):
    """`native::build` writes obj/<stem>.o, flat. Two units with the same stem
    would share one object and this would be measuring one overwriting the
    other."""
    seen = {}
    for u in units:
        stem = os.path.splitext(os.path.basename(u))[0].lower()
        if stem in seen:
            return (seen[stem], u)
        seen[stem] = u
    return None


# ---------------------------------------------------------------- the two arms

def compile_one(unit, flags, out_dir, with_ours=False):
    stem = os.path.splitext(os.path.basename(unit))[0]
    o = os.path.join(out_dir, stem + ".o")
    if os.path.exists(o):
        os.remove(o)
    # THE GATE HAS TO USE THE COMPILER THAT MADE WHAT IT IS CHECKING. Under
    # POLICY=published the objects on the shelf came from our compiler, so
    # recompiling them with clang and comparing bytes would fail on every unit
    # and prove nothing about identity.
    if with_ours:
        ours = [LIBRARIAN, "cc"]
        for d in KEY_ISYSTEM:
            ours += ["-isystem", d]
        cmd = ours + [*flags, "-c", unit, "-o", o]
    else:
        cmd = [DRIVER, *flags, "-c", unit, "-o", o]
    r = subprocess.run(cmd, capture_output=True, text=True, env=ENV,
                       cwd=SCRATCH)
    if r.returncode != 0 or not os.path.exists(o):
        return unit, None, r.stderr.strip()[:200]
    return unit, o, None


def build_timestamp(units, stale, flags):
    """The timestamp rule, run rather than counted.

    Make compiles every stale unit and relinks if any object moved. Nothing
    stale means nothing happens and no link, which is the honest reading of the
    rule and is also where it beats identity: identity still has to ask.

    Returns (wall_us, cpu_us, link_us, hashes, failures). `hashes` is the new
    object digest per unit compiled, which is what makes the object-bytes
    question answerable at all.
    """
    os.makedirs(BASE_OBJ, exist_ok=True)
    order = sorted(stale)
    mark = CPU.mark()
    results = []
    if order:
        with ThreadPoolExecutor(max_workers=JOBS) as pool:
            results = list(pool.map(
                lambda u: compile_one(u, flags, BASE_OBJ), order))
    cpu_us, wall_us = CPU.since(mark)

    failures = [(u, why) for u, o, why in results if o is None]
    hashes = {u: digest(o) for u, o, why in results if o is not None}

    link_us = 0
    if order and not failures:
        link_us, detail = archive(units, BASE_OBJ,
                                  LIB_PREFIX + "base" + LIB_EXT)
        if link_us is None:
            failures.append((units[0], f"link: {detail}"))
            link_us = 0
    return wall_us, cpu_us, link_us, hashes, failures


def build_identity(units, flags):
    """The identity arm: the real `librarian build-c`, not a model of it."""
    args = [LIBRARIAN, "build-c", *units,
            "--root", WORK, "--catalogue", CATALOGUE,
            "--policy", POLICY, "--jobs", str(JOBS), "--per-unit",
            "--derive", DERIVE]
    if SHARE_HEADERS:
        args.append("--share-headers")
    for d in KEY_ISYSTEM:
        args += ["--key-isystem", d]
    args += ["--", DRIVER, *flags]
    mark = CPU.mark()
    r = subprocess.run(args, capture_output=True, text=True, env=ENV,
                       cwd=SCRATCH)
    cpu_us, proc_wall_us = CPU.since(mark)
    if r.returncode != 0:
        return None, (r.stderr.strip()[:300] or r.stdout.strip()[-300:])
    verdicts, wall_us, deferred_us = {}, 0, 0
    for line in r.stdout.splitlines():
        if line.startswith("unit\t"):
            _, path, verdict, _derived = (line.split("\t") + ["-"])[:4]
            verdicts[os.path.normpath(path)] = verdict
        elif line.startswith("time\t"):
            _, wall, deferred = line.split("\t")
            wall_us, deferred_us = int(wall), int(deferred)
    if len(verdicts) != len(units):
        return None, (f"build-c reported {len(verdicts)} verdicts for "
                      f"{len(units)} units")

    rebuilt = {u for u, v in verdicts.items() if v == "compiled"}
    link_us = 0
    if rebuilt:
        link_us, detail = archive(units, os.path.join(WORK, "obj"),
                                  LIB_PREFIX + "identity" + LIB_EXT)
        if link_us is None:
            return None, f"link: {detail}"
    return verdicts, dict(wall_us=wall_us, deferred_us=deferred_us,
                          cpu_us=cpu_us, proc_wall_us=proc_wall_us,
                          link_us=link_us)


def archive(units, obj_dir, name):
    """Archive the objects into the static library, timed.

    A missing object is a failure rather than a smaller library, because a link
    of 36 of 37 units is not this library.
    """
    objs = []
    for u in units:
        stem = os.path.splitext(os.path.basename(u))[0]
        o = os.path.join(obj_dir, stem + ".o")
        if not os.path.exists(o):
            return None, f"no object for {relative(u)} in {obj_dir}"
        objs.append(o)
    out = os.path.join(SCRATCH, name)
    if os.path.exists(out):
        os.remove(out)
    # llvm-lib takes /OUT:, ar takes rcs and the archive first. Same
    # archive, two command lines.
    argv = ([ARCHIVER, "rcs", out, *objs] if LINUX
            else [ARCHIVER, "/OUT:" + out, *objs])
    if LINUX and os.path.exists(out):
        os.remove(out)
    t0 = time.perf_counter()
    r = subprocess.run(argv, capture_output=True, text=True, env=ENV,
                       cwd=SCRATCH)
    us = int((time.perf_counter() - t0) * 1_000_000)
    if r.returncode != 0:
        return None, r.stderr.strip()[:200]
    return us, out


# ---------------------------------------------------------------- the gates

def determinism_control(unit, flags):
    """Two compiles of one unit must agree, byte for byte, before anything.

    Run with a pause between them, because the defect this catches is a clock
    written into the object: compiles close enough together would agree by
    accident and the control would pass without testing anything.
    """
    out = []
    for n in (1, 2):
        o = os.path.join(SCRATCH, f"control{n}.o")
        r = subprocess.run([DRIVER, *flags, "-c", unit, "-o", o],
                           capture_output=True, text=True, env=ENV,
                           cwd=SCRATCH)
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
            f"{first}. On Windows offset 4 is the COFF header's TimeDateStamp; "
            f"on Linux 023 passed this gate with no flag at all, so a failure "
            f"here is new. Nothing measured below this would mean anything, "
            f"so the run stops here.")
    print(f"control: two compiles of {relative(unit)} are byte-identical "
          f"({len(out[0])} bytes), so a served object can be checked against a "
          f"fresh one")


def derivation_probe(units, flags):
    """What a derivation actually pays for, step by step, on real units.

    The shakedown of this experiment measured identity's cold build at 5.6x the
    timestamp rule's processor time. Experiment 010 published a derivation
    costing 87% to 116% of a compile and 017 put the parse at 0.77-0.84 of one,
    and neither can produce 5.6x. Publishing the ratio without decomposing it
    would be the third time this project reported a number it had not taken
    apart.

    The step 017 did not measure is the one that costs: a derivation is not a
    parse, it is a parse plus writing the AST out as JSON, and on a unit that
    includes `windows.h` that JSON is the size of the Windows SDK's
    declarations rather than the size of the unit.

    Measured on the median unit and the largest, since 017's whole question was
    whether unit size amortises the cost.
    """
    sized = sorted(units, key=lambda u: os.path.getsize(u))
    picks = [("median", sized[len(sized) // 2]), ("largest", sized[-1])]
    out = []
    print()
    print("  what a derivation pays for, per unit:")
    for label, unit in picks:
        def step(args):
            mark = CPU.mark()
            r = subprocess.run([DRIVER, *flags, *args], capture_output=True,
                               env=ENV, cwd=SCRATCH)
            cpu, _ = CPU.since(mark)
            return cpu, len(r.stdout)

        compile_us, _ = step(["-c", unit, "-o", os.path.join(SCRATCH,
                                                             "probe.o")])
        parse_us, _ = step(["-fsyntax-only", unit])
        # /EP is clang-cl's "preprocess to stdout, no line markers"; -E -P
        # is the same thing for a plain driver.
        pre_us, pre_sz = step((["-E", "-P"] if LINUX else ["/EP"]) + [unit])
        ast_us, ast_sz = step(["-Xclang", "-ast-dump=json", "-fsyntax-only",
                               unit])
        kb = os.path.getsize(unit) // 1024
        print(f"    {label:<8} {relative(unit):<22} {kb:>4} KB   "
              f"compile {compile_us//1000:>5} ms   parse {parse_us//1000:>5} ms"
              f"   /EP {pre_us//1000:>4} ms   ast-dump {ast_us//1000:>5} ms "
              f"({ast_sz/1048576:.0f} MB of JSON)")
        if compile_us:
            print(f"    {'':<8} {'':<22} {'':>4}      "
                  f"parse/compile {parse_us/compile_us:.2f}x   "
                  f"(ast+/EP)/compile {(ast_us+pre_us)/compile_us:.2f}x "
                  f"<- what a derivation costs in compiler time alone")
        out.append(dict(label=label, unit=relative(unit), kb=kb,
                        compile_us=compile_us, parse_us=parse_us,
                        pre_us=pre_us, ast_us=ast_us, ast_bytes=ast_sz,
                        pre_bytes=pre_sz))
    return out


def no_op_floor():
    """What the timestamp rule costs when it decides there is nothing to do.

    The baseline arm compiles the stale set, so on a commit with nothing stale
    it is charged microseconds. A real timestamp build is not free there: ninja
    loads its log, stats every input and every output, and only then concludes
    the same thing. Charging it zero would flatter it on the majority of this
    range - and those commits are the one place identity loses outright, so the
    floor it loses against has to be measured rather than assumed to be zero.

    Built once with ninja, then invoked twice more with nothing changed.
    """
    log = os.path.join(LOGS, "ninja.log")
    with open(log, "w", encoding="utf-8", errors="replace") as f:
        rc = subprocess.call([NINJA, "-C", fwd(BUILD), TARGET], stdout=f,
                             stderr=subprocess.STDOUT, env=ENV, cwd=SCRATCH)
    if rc != 0:
        print(f"  no-op floor: ninja would not build {TARGET}, so the floor is "
              f"not measured; see {log}")
        return None
    taken = []
    for _ in range(2):
        mark = CPU.mark()
        with open(log, "a", encoding="utf-8", errors="replace") as f:
            subprocess.call([NINJA, "-C", fwd(BUILD), TARGET], stdout=f,
                            stderr=subprocess.STDOUT, env=ENV, cwd=SCRATCH)
        cpu, wall = CPU.since(mark)
        taken.append((wall, cpu))
    wall = min(t[0] for t in taken)
    cpu = min(t[1] for t in taken)
    print(f"  no-op floor: ninja with nothing to do costs {wall/1000:.0f} ms "
          f"wall, {cpu/1000:.0f} ms processor, over 37 units and the archive")
    return wall, cpu


def verify_objects(recognised, flags):
    """Compile each recognised unit fresh and compare the bytes.

    The subset check catches identity being WORSE than the timestamp rule. It
    cannot catch identity being WRONG - a unit left on the shelf whose object
    would have come out different is a missed change, and that is the failure
    that matters, because it is silent and it ships.

    Expensive by construction: it does exactly the work identity avoided. It is
    a correctness gate and not a measurement, so it runs after both arms and
    outside every timer.
    """
    os.makedirs(VERIFY_OBJ, exist_ok=True)
    wrong = []
    with ThreadPoolExecutor(max_workers=JOBS) as pool:
        results = list(pool.map(
            lambda u: compile_one(u, flags, VERIFY_OBJ,
                                  with_ours=(POLICY == "published")),
            sorted(recognised)))
    for u, fresh, why in results:
        stem = os.path.splitext(os.path.basename(u))[0]
        served = os.path.join(WORK, "obj", stem + ".o")
        if fresh is None:
            wrong.append((u, "would not compile"))
            continue
        if not os.path.exists(served):
            wrong.append((u, "nothing was served"))
            continue
        with open(served, "rb") as a, open(fresh, "rb") as b:
            if a.read() != b.read():
                wrong.append((u, "served bytes differ from a fresh compile"))
    return wrong


# ---------------------------------------------------------------- the run

def main():
    global ENV, CPU
    for tool, what in ((CMAKE, "cmake"), (NINJA, "ninja"),
                       (DRIVER, "the C driver"), (ARCHIVER, "the archiver"),
                       (LIBRARIAN, "librarian")):
        # On Linux cmake, ninja and ar are ordinarily names on PATH rather
        # than absolute paths, so a name that resolves is as good as a file
        # that exists. A name that resolves to nothing still fails here.
        if os.path.exists(tool) or (LINUX and shutil.which(tool)):
            continue
        sys.exit(f"{what} is not at {tool}; build it or set the override")
    ENV = toolchain_env()
    CPU = Processor()
    global KEY_ISYSTEM
    KEY_ISYSTEM = key_isystem()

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
    processor_control()

    if not os.path.isdir(os.path.join(WORK, ".git")):
        print("cloning the fixture into the scratch directory")
        subprocess.check_call(["git", "clone", "--quiet", TREE, WORK])
    checkout(git("rev-parse", HEAD_REV))

    history = git("rev-list", "--first-parent", f"-n{COMMITS}",
                  HEAD_REV).splitlines()
    history.reverse()
    print(f"replaying {len(history)} first-parent commits of {TREE}, "
          f"oldest first, ending at {HEAD_REV}, --jobs {JOBS}")
    print(f"platform {PLATFORM}, driver {DRIVER}, derive {DERIVE}, "
          f"policy {POLICY}, share-headers {SHARE_HEADERS}")
    if KEY_ISYSTEM:
        print(f"our compiler's system include path: {len(KEY_ISYSTEM)} directories, "
              f"read from {os.path.basename(DRIVER)}")
    print(f"catalogue {CATALOGUE} (fresh), baseline objects {BASE_OBJ} (fresh)")
    shutil.rmtree(CATALOGUE, ignore_errors=True)
    shutil.rmtree(BASE_OBJ, ignore_errors=True)
    shutil.rmtree(VERIFY_OBJ, ignore_errors=True)

    control_units, control_flags = configure()
    if control_units is None:
        sys.exit("HEAD does not configure; see "
                 + os.path.join(LOGS, "configure.log"))
    determinism_control(control_units[0], control_flags)
    probe = derivation_probe(control_units, control_flags)
    floor = no_op_floor()

    rows = []
    closures, last_flags, last_units = {}, None, None
    prev = None
    obj_hash = {}        # unit -> digest of its object as of the last commit
    print()
    # ST stale, RB rebuilt by identity, MV objects whose bytes actually moved.
    # MAKE_W/MAKE_C and OURS_W/OURS_C are wall and processor milliseconds;
    # OURS_D is the bookkeeping that followed the last object, which OURS_C
    # includes and OURS_W does not. REWR is how many files the checkout
    # rewrote, which is the 016 framing question.
    print(f"{'#':>4} {'COMMIT':<9} {'DATE':<11} {'ST':>3} {'RB':>3} {'MV':>3} "
          f"{'MAKE_W':>7} {'MAKE_C':>7} {'OURS_W':>7} {'OURS_D':>7} "
          f"{'OURS_C':>7} {'REWR':>5}  NOTE")

    for n, sha in enumerate(history, 1):
        t_checkout = time.time() - 1.0   # filesystem clocks are coarse
        checkout(sha)
        moved_files, tracked_files = rewritten_since(t_checkout)
        date = git("show", "-s", "--format=%cs", sha)
        touched = changed_files(prev, sha) if prev else None

        # ---- re-configure when a build file moved, and ask whether it
        #      actually changed anything.
        #
        # 019 treated any commit touching `CMakeLists.txt` or `cmake/` as
        # making every unit stale, on the grounds that the flags may have
        # moved. "May have" was doing the work. The first run of THIS
        # experiment showed what that costs: 8 of 99 commits were classified
        # that way and they carried 43% of the timestamp rule's whole wall
        # time, and on 6 of the 8 the flags had not moved at all - identity
        # rebuilt nothing, no object changed, and ninja would have rebuilt
        # nothing either, because it rebuilds a target when its command line
        # changes and these command lines were identical.
        #
        # So the harness was charging the rule it is measured against 58.9
        # seconds of wall time and 204.3 seconds of processor time that no
        # build system would spend - a bias of 43% in our own favour, in the
        # direction that makes our result look better. The flags are now
        # compared, and everything goes stale only when they really moved.
        build_moved = touched is None or any(
            t.startswith(BUILD_FILES) or t == "CMakeLists.txt" for t in touched)
        flags_moved = units_added = False
        if build_moved or last_units is None:
            units, flags = configure()
            if units is None:
                print(f"{n:>4} {sha[:8]:<9} {date:<11}  skip: does not "
                      f"configure")
                rows.append(dict(n=n, sha=sha, date=date,
                                 note="does not configure"))
                prev = sha
                continue
            flags_moved = last_flags is not None and flags != last_flags
            # A unit the previous commit did not have has no object, so it is
            # stale under either rule however the flags came out.
            units_added = (set(units) - set(last_units or ())) if last_units \
                else set()
            if flags_moved:
                closures = {}      # the flags decide what gets included
            last_units, last_flags = units, flags
        else:
            units, flags = last_units, last_flags
            units_added = set()

        collision = stems_collide(units)
        if collision:
            sys.exit(f"two units share an object path: {collision[0]} and "
                     f"{collision[1]}. native::build writes obj/<stem>.o flat, "
                     f"so this replay would measure one overwriting the other.")

        # ---- the closures, for every unit, on every commit.
        #
        # 019 filled these lazily inside the stale loop, which it skipped
        # whenever the whole tree was stale anyway. That was free there because
        # nothing else read them. Here they also decide which headers a commit
        # touched that more than one unit reads, so a commit with no closures
        # on record would be classified as touching no shared header - and the
        # commits it would happen on are exactly the ones where the flags moved.
        unknown = set()
        for u in units:
            if u not in closures:
                c = closure(u, flags)
                if c is None:
                    unknown.add(u)          # unknown is never "unchanged"
                    continue
                closures[u] = c

        # ---- the timestamp rule's stale set, per unit
        if touched is None:
            stale, why = set(units), "first commit: no predecessor"
        elif flags_moved:
            stale, why = set(units), "the flags moved"
        else:
            stale, why = set(unknown) | set(units_added), ""
            if build_moved:
                why = "build files moved, flags did not"
            for u in units:
                c = closures.get(u)
                if c is not None and any(relative(f) in touched for f in c):
                    stale.add(u)

        # Which headers this commit touched that more than one unit reads. 016
        # counted these from the tree; here they come from the closures the
        # compiler produced for this commit's own unit list.
        shared_hit = []
        if touched:
            reads = {}
            for u, c in closures.items():
                for f in c:
                    r = relative(f)
                    if r.endswith((".h", ".hh", ".hpp")):
                        reads.setdefault(r, set()).add(u)
            shared_hit = sorted(h for h in touched
                                if len(reads.get(h, ())) > 1)

        # ---- the two arms, alternated.
        #
        # Whichever runs first reads the sources cold and warms the file cache
        # for the other. 014 measured its baseline outside the alternation and
        # the correction cost 11 points, so the order swaps every commit and
        # the bias cancels across the range rather than accruing to one arm.
        base_first = (n % 2 == 1)
        base = ident = None
        for which in (("make", "ours") if base_first else ("ours", "make")):
            if which == "make":
                base = build_timestamp(units, stale, flags)
            else:
                ident = build_identity(units, flags)

        base_wall, base_cpu, base_link, new_hashes, base_fail = base
        verdicts, detail = ident
        if verdicts is None:
            print(f"{n:>4} {sha[:8]:<9} {date:<11}  skip: {detail}")
            rows.append(dict(n=n, sha=sha, date=date, units=len(units),
                             stale=len(stale),
                             note=f"build-c failed: {detail}"))
            prev = sha
            continue

        rebuilt = {u for u, v in verdicts.items() if v == "compiled"}
        recognised = {u for u, v in verdicts.items() if v == "recognised"}

        # ---- which objects actually moved, which is 016's open question
        moved = sorted(u for u, h in new_hashes.items()
                       if obj_hash.get(u) is not None and obj_hash[u] != h)
        first_seen = sum(1 for u in new_hashes if u not in obj_hash)
        obj_hash.update(new_hashes)

        # ---- the two correctness claims, per unit and not per count
        worse = rebuilt - stale
        wrong = verify_objects(recognised, flags) if VERIFY else []

        note = why
        if base_fail:
            note = ((note + "; " if note else "")
                    + f"baseline failed on {len(base_fail)}: "
                    + relative(base_fail[0][0]) + " " + base_fail[0][1][:80])
        if shared_hit:
            note = ((note + "; " if note else "")
                    + "shared: " + ",".join(h.split("/")[-1]
                                            for h in shared_hit[:3]))
        if worse:
            note = (f"WORSE THAN TIMESTAMP on {len(worse)}: "
                    + ", ".join(sorted(relative(w) for w in worse)[:3]))
        if wrong:
            note = ((note + "; " if note else "")
                    + f"MISSED A CHANGE on {len(wrong)}: "
                    + ", ".join(f"{relative(u)} ({w})" for u, w in wrong[:3]))

        print(f"{n:>4} {sha[:8]:<9} {date:<11} {len(stale):>3} "
              f"{len(rebuilt):>3} {len(moved):>3} "
              f"{ms(base_wall + base_link):>7} {ms(base_cpu):>7} "
              f"{ms(detail['wall_us']):>7} {ms(detail['deferred_us']):>7} "
              f"{ms(detail['cpu_us']):>7} {moved_files:>5}  {note}")
        rows.append(dict(
            n=n, sha=sha, date=date, units=len(units), stale=len(stale),
            rebuilt=len(rebuilt), recognised=len(recognised),
            objects_moved=len(moved), objects_first_seen=first_seen,
            base_wall_us=base_wall, base_cpu_us=base_cpu,
            base_link_us=base_link, base_first=int(base_first),
            ours_wall_us=detail["wall_us"], ours_cpu_us=detail["cpu_us"],
            ours_deferred_us=detail["deferred_us"],
            ours_proc_wall_us=detail["proc_wall_us"],
            ours_link_us=detail["link_us"],
            files_rewritten=moved_files, files_tracked=tracked_files,
            files_changed=len(touched) if touched is not None else "",
            shared_headers=" ".join(shared_hit), verified=len(recognised)
            if VERIFY else 0, worse=len(worse), wrong=len(wrong),
            base_failed=len(base_fail), note=note))
        prev = sha

    record(rows)
    summarise(rows, floor)


def ms(us):
    return f"{us // 1000}"


def record(rows):
    cols = ["n", "sha", "date", "units", "stale", "rebuilt", "recognised",
            "objects_moved", "objects_first_seen", "base_wall_us",
            "base_cpu_us", "base_link_us", "base_first", "ours_wall_us",
            "ours_cpu_us", "ours_deferred_us", "ours_proc_wall_us",
            "ours_link_us", "files_rewritten", "files_tracked",
            "files_changed", "shared_headers", "verified", "worse", "wrong",
            "base_failed", "note"]
    with open(CSV_PATH, "w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=cols, extrasaction="ignore")
        w.writeheader()
        for r in rows:
            w.writerow({c: r.get(c, "") for c in cols})
    print(f"\nwritten {CSV_PATH}")


def summarise(rows, floor=None):
    usable = [r for r in rows if "rebuilt" in r and r["n"] > 1]
    print()
    if not usable:
        sys.exit("no commit produced both numbers, so there is nothing to "
                 "compare and this is not a measurement")

    def total(key):
        return sum(r[key] for r in usable)

    stale, rebuilt = total("stale"), total("rebuilt")
    moved = total("objects_moved")
    bw = total("base_wall_us") + total("base_link_us")
    bc = total("base_cpu_us")
    ow, oc = total("ours_wall_us"), total("ours_cpu_us")
    od, ol = total("ours_deferred_us"), total("ours_link_us")
    skipped = [r for r in rows if "rebuilt" not in r]

    print(f"######## Result: the replay measured ########")
    print(f"  commits compared     {len(usable)} of {len(rows)} "
          f"(the first of the range is excluded: no predecessor"
          + (f"; {len(skipped)} skipped" if skipped else "") + ")")
    print()
    print(f"  unit rebuilds, Make  {stale}")
    print(f"  unit rebuilds, ours  {rebuilt}")
    print(f"  objects that moved   {moved}  <- what the commits actually needed")
    if stale:
        print(f"  avoided              {stale - rebuilt} "
              f"({(stale - rebuilt) / stale * 100:.1f}% of the timestamp rule)")
        print(f"  Make's waste         {stale - moved} of {stale} "
              f"({(stale - moved) / stale * 100:.1f}%)")
    if rebuilt:
        print(f"  ours, waste          {rebuilt - moved} of {rebuilt} "
              f"({(rebuilt - moved) / rebuilt * 100:.1f}%)")
    print()
    print(f"  wall, Make           {ms(bw)} ms   (compiles plus the link)")
    print(f"  wall, ours           {ms(ow)} ms   to the last object; "
          f"{ms(od)} ms of bookkeeping after it, never added in")
    # A ratio against a denominator near zero is not a measurement of either
    # rule, it is a measurement of the denominator. The shakedown of this
    # experiment printed "23004x OURS IS DEARER" for 552 ms against 0, which
    # is true and tells a reader nothing.
    FLOOR = 1_000_000
    print(f"  wall ratio           " + (
        f"{ow / bw:.2f}x ({'ours is cheaper' if ow < bw else 'OURS IS DEARER'})"
        if bw >= FLOOR else
        f"not a number: the timestamp rule did {ms(bw)} ms of work over this "
        f"range, so the absolute figures above are the comparison"))
    print(f"  processor, Make      {ms(bc)} ms")
    print(f"  processor, ours      {ms(oc)} ms   (everything, bookkeeping "
          f"included)")
    print(f"  processor ratio      " + (
        f"{oc / bc:.2f}x ({'ours is cheaper' if oc < bc else 'OURS IS DEARER'})"
        if bc >= FLOOR else
        f"not a number: the timestamp rule spent {ms(bc)} ms over this range"))
    print(f"  link, ours           {ms(ol)} ms over {len(usable)} commits")

    # ---- the shared-header commits, which is what item D exists for
    shared = [r for r in usable if r["shared_headers"]]
    quiet = [r for r in usable if r["stale"] == 0]
    print()
    print(f"  commits touching a shared header   {len(shared)} of "
          f"{len(usable)}")
    if shared:
        sw = sum(r["base_wall_us"] + r["base_link_us"] for r in shared)
        ow2 = sum(r["ours_wall_us"] for r in shared)
        sc = sum(r["base_cpu_us"] for r in shared)
        oc2 = sum(r["ours_cpu_us"] for r in shared)
        print(f"    stale {sum(r['stale'] for r in shared)}, "
              f"ours rebuilt {sum(r['rebuilt'] for r in shared)}, "
              f"objects moved {sum(r['objects_moved'] for r in shared)}")
        print(f"    wall      Make {ms(sw)} ms   ours {ms(ow2)} ms"
              + (f"   {ow2/sw:.2f}x" if sw else ""))
        print(f"    processor Make {ms(sc)} ms   ours {ms(oc2)} ms"
              + (f"   {oc2/sc:.2f}x" if sc else ""))
        zero = [r for r in shared if r["objects_moved"] == 0]
        print(f"    of these, {len(zero)} moved no object at all: the "
              f"derivation bought nothing, and Make's rebuild bought nothing "
              f"either")
    print(f"  commits with nothing stale         {len(quiet)} of "
          f"{len(usable)}")
    if quiet:
        qo = sum(r["ours_wall_us"] for r in quiet)
        qc = sum(r["ours_cpu_us"] for r in quiet)
        qb = sum(r["base_wall_us"] for r in quiet)
        # Against the measured floor, not against zero. The baseline arm
        # compiles the stale set, so with nothing stale it is charged
        # microseconds; a real timestamp build still stats the tree.
        fw = floor[0] * len(quiet) if floor else 0
        fc = floor[1] * len(quiet) if floor else 0
        print(f"    ours asks and pays {ms(qo)} ms wall, {ms(qc)} ms processor"
              f" over {len(quiet)} commits ({qo / len(quiet) / 1000:.0f} ms "
              f"each)")
        if floor:
            print(f"    ninja, deciding the same thing, pays {ms(fw)} ms wall,"
                  f" {ms(fc)} ms processor (the measured no-op floor x "
                  f"{len(quiet)})")
            verdict = ("identity LOSES" if qo > fw else "identity wins")
            print(f"    so on these commits {verdict}, by "
                  f"{ms(abs(qo - fw))} ms wall over the range. This is 016's "
                  f"67.4% of history, and it is close to a wash rather than "
                  f"the large win 016 counted on, because a checkout between "
                  f"adjacent commits does not move every modification time.")
        else:
            print(f"    the baseline compiled nothing and was charged "
                  f"{ms(qb)} ms, and the no-op floor was not measured, so "
                  f"these commits carry no comparison")

    # ---- the checkout framing, measured
    rew = [r for r in usable if r["files_changed"] != ""]
    print()
    if rew:
        tot_rew = sum(r["files_rewritten"] for r in rew)
        tot_chg = sum(int(r["files_changed"]) for r in rew)
        tracked = max(r["files_tracked"] for r in rew)
        print(f"  checkout framing     git rewrote {tot_rew} file(s) over "
              f"{len(rew)} checkouts against {tot_chg} the diff names, in a "
              f"tree of ~{tracked} files")
        if tot_rew <= tot_chg * 1.5:
            print(f"                       so a checkout does NOT move every "
                  f"modification time: 016's condition on its 67.4% does not "
                  f"hold for a checkout between adjacent commits")
        else:
            print(f"                       so a checkout moves far more than "
                  f"the diff, and 016's framing holds")

    print()
    failed = False
    worse, wrong = total("worse"), total("wrong")
    verified = total("verified")
    basefail = total("base_failed")
    if worse:
        print(f"  FAIL: identity rebuilt {worse} unit(s) the timestamp rule "
              f"would have left alone. That is a correctness story, not a cost "
              f"one, and principle 7 makes it the headline.")
        failed = True
    else:
        print("  PASS: on every commit compared, identity rebuilt a subset of "
              "what the timestamp rule would have rebuilt.")
    if not VERIFY:
        print("  NOT CHECKED: whether any unit left on the shelf would have "
              "compiled to different bytes. Re-run with VERIFY_OBJECTS=1.")
    elif wrong:
        print(f"  FAIL: {wrong} unit(s) were served from the shelf and would "
              f"have compiled to different bytes. That is a missed change, "
              f"which is the silent failure this project exists to avoid.")
        failed = True
    else:
        print(f"  PASS: all {verified} units served from the shelf compiled to "
              f"byte-identical objects when compiled anyway.")
    if basefail:
        print(f"  NOTE: the baseline arm failed to compile on {basefail} "
              f"commit(s); those rows carry a baseline of what did compile and "
              f"are not a clean comparison.")
    if failed:
        sys.exit(1)


if __name__ == "__main__":
    main()
