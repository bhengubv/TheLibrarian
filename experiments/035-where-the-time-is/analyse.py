#!/usr/bin/env python3
"""Experiment 035 - Plan 6 item A: where a build's compile time sits.

Three modes, all of them deliberately dull: the harness measures, this reads.

  units <compile_commands.json>
      One line per translation unit, tab separated:
          file, directory, compile argv, parse argv
      Both argvs are shell quoted so the harness can `eval set --` them.
      The compile argv keeps the tree's own flags and drops only what would
      write a file beside the source (-o and the -M dependency family). The
      parse argv is the same flags with -c, -o and the source file removed,
      which is what 029 handed the extractor.

  report <rows> <label> <bar> <clears-kb>
      The question item A asks: is a build's time where its FILES are?

  control <rows>
      029's two units against 029's own published bands.

Rows are: path, bytes, compile_ms, extract_ms, extract_inproc_ms.
"""

import json
import os
import shlex
import sys

# Flags that write something next to the source, or that name the output. The
# harness supplies its own -o under /tmp, and the dependency files are a write
# into the staged tree that nothing here reads.
DROP_WITH_ARG = {"-o", "-MF", "-MT", "-MQ"}
DROP_ALONE = {"-MD", "-MMD", "-MP", "-M", "-MM"}

# Plan 4's verdict: a derivation has to cost under this share of a compile,
# because identity's rebuilds over the timestamp rule's are 60/262 on libuv.
BAR_DEFAULT = 77.1


def units(path):
    with open(path) as f:
        db = json.load(f)
    seen = set()
    out = []
    for entry in db:
        src = entry.get("file")
        if not src:
            continue
        src = os.path.realpath(src)
        if src in seen:
            continue
        # A unit is a C or C++ translation unit. Anything else in a cmake
        # database - assembly, a resource script - is not what this measures.
        if os.path.splitext(src)[1].lower() not in (
            ".c", ".cc", ".cpp", ".cxx", ".c++", ".m", ".mm"
        ):
            continue
        seen.add(src)
        directory = entry.get("directory", ".")
        argv = entry.get("arguments")
        if argv is None:
            argv = shlex.split(entry.get("command", ""))
        argv = list(argv)

        compile_argv = []
        skip = False
        for arg in argv:
            if skip:
                skip = False
                continue
            if arg in DROP_WITH_ARG:
                skip = True
                continue
            if arg in DROP_ALONE:
                continue
            if arg.startswith("-o") and len(arg) > 2:
                continue
            compile_argv.append(arg)

        # The compiler, the flags, -c, and the source. Rewrite the source to
        # its real path so a relative entry still resolves after staging.
        rewritten = []
        for arg in compile_argv:
            if not arg.startswith("-") and os.path.realpath(
                os.path.join(directory, arg)
            ) == src:
                rewritten.append(src)
            else:
                rewritten.append(arg)
        compile_argv = rewritten

        parse_argv = [
            a for a in compile_argv[1:] if a != "-c" and a != src
        ]
        out.append(
            "\t".join(
                [
                    src,
                    directory,
                    shlex.join(compile_argv),
                    shlex.join(parse_argv),
                ]
            )
        )
    print("\n".join(out))


def read_rows(path):
    rows = []
    with open(path) as f:
        for line in f:
            parts = line.rstrip("\n").split("\t")
            if len(parts) < 5:
                continue
            rows.append(
                {
                    "path": parts[0],
                    "bytes": int(parts[1]),
                    "c": int(parts[2]),
                    "e": int(parts[3]),
                    "i": int(parts[4]),
                }
            )
    return rows


def pct(n, d):
    return 0.0 if d == 0 else n / d * 100.0


def report(rows_path, label, bar, clears_kb):
    rows = read_rows(rows_path)
    bar = float(bar)
    clears = int(clears_kb) * 1024
    n = len(rows)
    tc = sum(r["c"] for r in rows)
    te = sum(r["e"] for r in rows)
    ti = sum(r["i"] for r in rows)

    sizes = sorted(r["bytes"] for r in rows)
    def at(q):
        return sizes[min(len(sizes) - 1, int(q * len(sizes)))]

    print(f"  ---- {label}: {n} units, {tc / 1000:.1f} s of compile ----")
    print(
        f"  size      median {at(0.5) / 1024:.1f} KB   mean "
        f"{sum(sizes) / n / 1024:.1f} KB   p90 {at(0.9) / 1024:.1f} KB   "
        f"max {sizes[-1] / 1024:.1f} KB"
    )

    # The two summaries item A is about. FILE-weighted is what every figure in
    # Plans 4 and 5 quotes: each unit counts once, however long it takes.
    # TIME-weighted is the same units weighted by the time they actually cost,
    # which is what a build pays.
    fw = sum(pct(r["e"], r["c"]) for r in rows) / n
    tw = pct(te, tc)
    twi = pct(ti, tc)
    print()
    print(f"  FILE-weighted ratio   {fw:5.1f}%   "
          f"{'clears' if fw < bar else 'FAILS'} the {bar}% bar")
    print(f"  TIME-weighted ratio   {tw:5.1f}%   "
          f"{'clears' if tw < bar else 'FAILS'} the {bar}% bar")
    print(f"     the same, from the extractor's own in-process clock:"
          f" {twi:5.1f}%")
    print(f"  the move             {tw - fw:+5.1f} points")

    # Concentration: is a build's time in a minority of its files?
    by_time = sorted(rows, key=lambda r: r["c"], reverse=True)
    run, half = 0, None
    for i, r in enumerate(by_time, 1):
        run += r["c"]
        if half is None and run >= tc / 2:
            half = i
    top10 = sum(r["c"] for r in by_time[: max(1, n // 10)])
    print()
    print(f"  half of this build's compile time is in {half} of {n} units"
          f" ({pct(half, n):.1f}% of the files)")
    print(f"  the slowest 10% of units carry {pct(top10, tc):.1f}% of it")

    # Where the clearing units are.
    big = [r for r in rows if r["bytes"] >= clears]
    bigc = sum(r["c"] for r in big)
    good = [r for r in rows if r["c"] > 0 and pct(r["e"], r["c"]) < bar]
    goodc = sum(r["c"] for r in good)
    print()
    print(f"  units of {clears // 1024} KB or more: {len(big)} of {n}"
          f" ({pct(len(big), n):.1f}% of files), {pct(bigc, tc):.1f}% of the time")
    print(f"  units whose OWN ratio clears {bar}%: {len(good)} of {n}"
          f" ({pct(len(good), n):.1f}% of files), {pct(goodc, tc):.1f}% of the time")

    # The flatness check, which is requirement 1. Bucket sums, not per-unit
    # cells: a unit under about 100 ms is inside this machine's resolution.
    print()
    print("  ---- is extraction flat in unit size? bucket sums, not cells ----")
    edges = [0, 4, 8, 16, 32, 64, 128, 1 << 20]
    print(f"  {'SIZE':>12} {'UNITS':>6} {'COMPILE':>10} {'EXTRACT':>10}"
          f" {'MS/KB':>7} {'RATIO':>7}  VERDICT")
    for lo, hi in zip(edges, edges[1:]):
        b = [r for r in rows if lo * 1024 <= r["bytes"] < hi * 1024]
        if not b:
            continue
        bc = sum(r["c"] for r in b)
        be = sum(r["e"] for r in b)
        kb = sum(r["bytes"] for r in b) / 1024
        name = f"{lo}-{hi} KB" if hi < (1 << 20) else f"{lo}+ KB"
        ratio = pct(be, bc)
        print(f"  {name:>12} {len(b):>6} {bc / 1000:>9.1f}s {be / 1000:>9.1f}s"
              f" {be / kb:>7.2f} {ratio:>6.0f}%  "
              f"{'clears' if ratio < bar else 'FAILS'}")
    print("  MS/KB is extraction per kilobyte of source: flat means the walk")
    print("  does not grow faster than the file, which requirement 1 needs.")

    # The ten units that carry the most time, which is requirement 3.
    print()
    print("  ---- the ten units a build spends most on ----")
    print(f"  {'COMPILE':>9} {'EXTRACT':>9} {'RATIO':>6} {'KB':>7}  UNIT")
    for r in by_time[:10]:
        print(f"  {r['c']:>7}ms {r['e']:>7}ms {pct(r['e'], r['c']):>5.0f}%"
              f" {r['bytes'] / 1024:>7.1f}  {os.path.basename(r['path'])}")


def control(rows_path):
    # 029's published bands across seven optimisation levels, same tree, same
    # toolchain, on a machine 034 then measured this one 1.4x slower than.
    known = {
        "fs-poll.c": (59, 78, 52, 62),
        "linux.c": (96, 395, 72, 85),
    }
    rows = {os.path.basename(r["path"]): r for r in read_rows(rows_path)}
    for name, (clo, chi, elo, ehi) in known.items():
        r = rows.get(name)
        if not r:
            print(f"  {name}: not in this pass, so the control cannot run")
            continue
        def factor(v, lo, hi):
            if v < lo:
                return f"{lo / max(v, 1):.1f}x faster than"
            if v > hi:
                return f"{v / hi:.1f}x slower than"
            return "inside"
        print(f"  {name:<12} compile {r['c']:>4} ms, "
              f"{factor(r['c'], clo, chi)} 029's {clo}-{chi} ms")
        print(f"  {'':<12} extract {r['e']:>4} ms, "
              f"{factor(r['e'], elo, ehi)} 029's {elo}-{ehi} ms")


def frontend(rows_path, fe_path, label):
    """034's test over a whole tree, weighted by the time each unit costs.

    034 found that a parse is cheap against a compile exactly when the
    compile's dearness is CODEGEN dearness, and that clang's own front-end
    share says so in one number per unit. A tree whose front-end share is
    near 100% is 034's r5 at scale, and no amount of real git history makes it
    a fixture.
    """
    rows = {r["path"]: r for r in read_rows(rows_path)}
    shares = []
    with open(fe_path) as f:
        for line in f:
            path, _, share = line.rstrip("\n").partition("\t")
            if path in rows and share:
                shares.append((rows[path], float(share)))
    if not shares:
        print("  no front-end figures were read, so 034's test did not run")
        return
    tc = sum(r["c"] for r, _ in shares)
    # Weighted by compile time: a unit that costs a build nothing should not
    # get a vote equal to one that costs it a second.
    tw = sum(r["c"] * s for r, s in shares) / tc if tc else 0.0
    fw = sum(s for _, s in shares) / len(shares)
    worst = max(shares, key=lambda x: x[1])
    best = min(shares, key=lambda x: x[1])
    # The measured ratio from the same rows, so the test can be CHECKED rather
    # than trusted: 034 claims the front-end share predicts it.
    measured = pct(sum(r["e"] for r, _ in shares), tc)
    print(f"  {label}: clang's own front-end share over {len(shares)} units")
    print(f"     time-weighted {tw:5.1f}%   file-weighted {fw:5.1f}%")
    print(f"     highest {worst[1]:5.1f}%  {os.path.basename(worst[0]['path'])}")
    print(f"     lowest  {best[1]:5.1f}%  {os.path.basename(best[0]['path'])}")
    print(f"     the ratio this experiment MEASURED on the same units:"
          f" {measured:5.1f}%")
    print(f"     so 034's one-number test is {measured - tw:+.1f} points off"
          f" the measurement")
    print(f"     and against the {BAR_DEFAULT}% bar it predicts"
          f" {'CLEARS' if tw < BAR_DEFAULT else 'FAILS'}, measurement says"
          f" {'CLEARS' if measured < BAR_DEFAULT else 'FAILS'}")


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    mode = sys.argv[1]
    if mode == "units":
        units(sys.argv[2])
    elif mode == "report":
        report(sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5])
    elif mode == "control":
        control(sys.argv[2])
    elif mode == "frontend":
        frontend(sys.argv[2], sys.argv[3], sys.argv[4])
    else:
        sys.exit(f"unknown mode {mode}")
