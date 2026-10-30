"""Experiment 020's two single-unit probes, which the replay does not contain.

The replay measures both rules over 99 commits. Two of the numbers this
experiment publishes are not measurable that way, and they were taken with
throwaway scripts while the replay ran. Both are load-bearing - one is the cost
of a derivation through the binary that performs it, the other decides what the
next plan should build - so they belong in the repository rather than in a shell
history. README.md promises that every number here comes from an experiment.

  cold        One unit, cold, through `librarian build-c`, against one compile
              of the same unit. The compiler probes in measure.py account for a
              derivation costing about twice a compile; the whole-build figure
              is 6.26x. The gap is librarian reading back the AST the compiler
              wrote, and only this probe can see it. One unit and not 37,
              because 37 at --jobs 4 hides the per-unit cost behind the
              scheduler.

  ast         How much of a unit's AST is the project's, and how much is the
              Windows SDK. A precompiled header would remove the parse of
              `windows.h` but not the serialising of its declarations, so
              knowing which half is bigger decides whether a PCH is the fix or
              the smaller half of it.

Run either or both:  python probes.py [cold] [ast]   (default: both)

It reuses measure.py's toolchain, flags and fixture handling, so the probes run
under exactly the configuration the replay ran under. It writes nothing to
either tree.
"""
import json
import os
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import measure as m


def setup():
    """The fixture at HEAD_REV, configured, with the project's own flags."""
    for tool, what in ((m.CMAKE, "cmake"), (m.NINJA, "ninja"),
                       (m.CLANG_CL, "clang-cl"), (m.LIBRARIAN, "librarian")):
        if not os.path.exists(tool):
            sys.exit(f"{what} is not at {tool}; build it or set the override")
    m.ENV = m.toolchain_env()
    m.CPU = m.Processor()
    os.makedirs(m.SCRATCH, exist_ok=True)
    os.makedirs(m.LOGS, exist_ok=True)
    if not os.path.isdir(os.path.join(m.WORK, ".git")):
        print("cloning the fixture into the scratch directory")
        subprocess.check_call(["git", "clone", "--quiet", m.LIBUV, m.WORK])
    m.checkout(m.git("rev-parse", m.HEAD_REV))
    units, flags = m.configure()
    if units is None:
        sys.exit(f"{m.HEAD_REV} does not configure; see "
                 f"{os.path.join(m.LOGS, 'configure.log')}")
    return units, flags


def cold(units, flags):
    """One unit's derivation, through the binary that performs it."""
    unit = next((u for u in units
                 if os.path.basename(u) == "fs-poll.c"), units[0])
    probe_cat = os.path.join(m.SCRATCH, "probe-catalogue")

    def timed(args):
        mark = m.CPU.mark()
        r = subprocess.run(args, capture_output=True, text=True, env=m.ENV,
                           cwd=m.SCRATCH)
        cpu, wall = m.CPU.since(mark)
        return cpu, wall, r

    print(f"\n  one unit, cold, against one compile of it: "
          f"{m.relative(unit)}")
    c_cpu, c_wall, r = timed([m.CLANG_CL, *flags, "-c", unit, "-o",
                              os.path.join(m.SCRATCH, "probe.o")])
    if r.returncode != 0:
        sys.exit(f"the probe unit would not compile: {r.stderr.strip()[:200]}")
    print(f"    compile                 cpu {c_cpu//1000:>6} ms   "
          f"wall {c_wall//1000:>6} ms")

    def build_c():
        return timed([m.LIBRARIAN, "build-c", unit, "--root", m.WORK,
                      "--catalogue", probe_cat, "--policy", "deferred",
                      "--jobs", "1", "--", m.CLANG_CL, *flags])

    shutil.rmtree(probe_cat, ignore_errors=True)
    d_cpu, d_wall, r = build_c()
    if r.returncode != 0:
        sys.exit(f"build-c failed cold: {r.stderr.strip()[:300]}")
    print(f"    build-c, cold           cpu {d_cpu//1000:>6} ms   "
          f"wall {d_wall//1000:>6} ms")
    w_cpu, w_wall, r = build_c()
    if r.returncode != 0:
        sys.exit(f"build-c failed warm: {r.stderr.strip()[:300]}")
    print(f"    build-c, warm           cpu {w_cpu//1000:>6} ms   "
          f"wall {w_wall//1000:>6} ms")
    if not c_cpu:
        sys.exit("the compile was measured at zero processor time, so the "
                 "measurement is wrong and the ratios below would be too")
    print(f"\n    cold / compile          {d_cpu / c_cpu:5.2f}x   <- what a "
          f"derivation costs through the binary")
    print(f"    the derivation itself   {(d_cpu - c_cpu)//1000} ms of "
          f"processor time on top of compiling")
    print(f"    warm / compile          {w_cpu / c_cpu:5.3f}x")
    if d_cpu <= c_cpu:
        sys.exit("a cold build-c measured no dearer than a compile, which "
                 "contradicts every other measurement in this experiment; the "
                 "catalogue was probably not cleared")


def ast(units, flags):
    """A unit's AST, attributed by the source file each declaration came from.

    clang delta-encodes locations - a declaration omits `file` when it is the
    same as the previous one - so the top-level list is walked in order with
    the current file carried forward. Getting that wrong attributes everything
    to the first file, and the answer would look precise and mean nothing.
    """
    unit = next((u for u in units
                 if os.path.basename(u) == "stream.c"), units[-1])
    print(f"\n  whose declarations are in the AST of {m.relative(unit)}")
    r = subprocess.run([m.CLANG_CL, *flags, "-Xclang", "-ast-dump=json",
                        "-fsyntax-only", unit],
                       capture_output=True, env=m.ENV, cwd=m.SCRATCH)
    if r.returncode != 0 or not r.stdout:
        sys.exit(f"the AST dump produced nothing: {r.stderr[:200]!r}")
    print(f"    {len(r.stdout)/1048576:.1f} MB of JSON on stdout")

    top = json.loads(r.stdout).get("inner", [])
    project = os.path.normcase(m.WORK)
    current, by_file, total = "<none>", {}, 0
    for decl in top:
        loc = decl.get("loc") or {}
        f = loc.get("file") or (decl.get("range") or {}).get(
            "begin", {}).get("file")
        if f:
            current = f
        size = len(json.dumps(decl, separators=(",", ":")))
        total += size
        row = by_file.setdefault(current, [0, 0])
        row[0] += size
        row[1] += 1

    def is_ours(path):
        return os.path.normcase(os.path.abspath(path)).startswith(project)

    ours = sum(v[0] for k, v in by_file.items() if is_ours(k))
    ours_n = sum(v[1] for k, v in by_file.items() if is_ours(k))
    # The parts must sum to the whole, or the delta-encoded locations were
    # mishandled and every figure here is an artefact of that.
    if sum(v[1] for v in by_file.values()) != len(top):
        sys.exit("the declarations do not sum to the top-level count, so the "
                 "attribution is wrong")
    print(f"    {len(top)} top-level declarations across {len(by_file)} source "
          f"files, {total/1048576:.1f} MB re-serialised")
    print(f"    the project's own       {ours/1024:>8.0f} KB  {ours_n:>6} decls")
    print(f"    everything else         {(total-ours)/1048576:>8.1f} MB  "
          f"{len(top)-ours_n:>6} decls")
    if total:
        print(f"\n    the project is {ours/total*100:.2f}% of its own unit's "
              f"AST, so the rest is what a derivation pays to serialise, pipe "
              f"and parse back for a key that does not cover it")
    print("\n    largest contributors:")
    for k, (sz, n) in sorted(by_file.items(), key=lambda kv: -kv[1][0])[:6]:
        print(f"      {sz/1048576:7.2f} MB {n:>6} decls  "
              f"{os.path.basename(k)}{'   <- ours' if is_ours(k) else ''}")


def main():
    want = [a for a in sys.argv[1:] if not a.startswith("-")] or ["cold", "ast"]
    unknown = [w for w in want if w not in ("cold", "ast")]
    if unknown:
        sys.exit(f"unknown probe(s): {', '.join(unknown)}. "
                 f"Expected 'cold', 'ast', or neither for both.")
    units, flags = setup()
    m.processor_control()
    if "cold" in want:
        cold(units, flags)
    if "ast" in want:
        ast(units, flags)


if __name__ == "__main__":
    main()
