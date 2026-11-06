#!/usr/bin/env python3
"""Experiment 039: where preprocessing's time goes, and how much of it repeats.

Reads what `run.sh` collected:

    $OUT/stage/<unit>.log     one `stage ... key=value` line per rep, plus a
                              `codegen_us=` line per rep
    $OUT/headers/<unit>.list  every file the preprocessor opened for that unit

and answers three things:

  1. The stage breakdown of a whole build of libuv - read, intern, lex, the
     include SEARCH, macro expansion, the parse, codegen.
  2. How much of the reading and lexing REPEATS across units, in files and in
     bytes.
  3. The bound on each of the two caches this makes possible: a path-to-tokens
     cache, which removes reads and lexes, and a cache of a whole include's
     EXPANSION keyed on the macro state it depended on, which removes the
     search and the expansion as well. Both are UPPER bounds: they assume a hit
     costs nothing, and reusing a token costs at least a copy.

A COMPILE IS pp + parse + codegen, and pp is read + intern + lex + find +
expand. A first version of this script summed every field it had, which counted
preprocessing twice and halved every share it printed.

THE MINIMUM OF EACH FIELD ACROSS REPS, not the mean. A mean folds in whatever
else the machine was doing; the minimum is the run that was least interrupted.
The spread is printed beside it so a reader can see whether the minimum was
lucky.
"""
import os
import sys

# The stages, in the order they happen. `pp_us` is their sum and is read from
# the log rather than added up, so a disagreement would show.
PP_PARTS = ["read_us", "intern_us", "lex_us", "find_us", "expand_us"]
KEYS = ["pp_us"] + PP_PARTS + ["parse_us", "codegen_us"]
NAMES = {
    "read_us": "read: open and read the bytes",
    "intern_us": "intern: keep the text for diagnostics",
    "lex_us": "lex: bytes to preprocessing tokens",
    "find_us": "find: search the include path",
    "expand_us": "expand: conditionals and macros",
    "parse_us": "parse: tokens to a tree",
    "codegen_us": "codegen: a tree to assembly",
}


def parse_stage(path):
    """-> list of dicts, one per rep."""
    reps = []
    cur = {}
    for line in open(path):
        if not line.startswith("stage "):
            continue
        fields = {}
        for tok in line.split():
            if "=" in tok:
                k, v = tok.split("=", 1)
                try:
                    fields[k] = int(v)
                except ValueError:
                    pass
        if "codegen_us" in fields:
            cur.update(fields)
            reps.append(cur)
            cur = {}
        else:
            cur = fields
    if cur:
        reps.append(cur)
    return reps


def collect(stage_dir):
    units = sorted(f[:-4] for f in os.listdir(stage_dir) if f.endswith(".log"))
    best, spread, static = {}, {}, {}
    for u in units:
        reps = [r for r in parse_stage(os.path.join(stage_dir, u + ".log"))
                if "pp_us" in r and "codegen_us" in r]
        if not reps:
            raise SystemExit("ABORTED: no complete rep for " + u)
        best[u] = {k: min(r.get(k, 0) for r in reps) for k in KEYS}
        whole = [r.get("pp_us", 0) + r.get("parse_us", 0) + r.get("codegen_us", 0)
                 for r in reps]
        spread[u] = (min(whole), max(whole))
        static[u] = {k: reps[0].get(k, 0) for k in ("files", "kb", "tokens", "finds")}
    return units, best, spread, static


def stages(units, best, label):
    tot = {k: sum(best[u][k] for u in units) for k in KEYS}
    whole = tot["pp_us"] + tot["parse_us"] + tot["codegen_us"]
    print("######## %s ########" % label)
    print()
    print("| stage | ms | share of a compile |")
    print("| --- | --- | --- |")
    for k in PP_PARTS:
        print("| %s | %.0f | %.1f%% |" % (NAMES[k], tot[k] / 1000.0,
                                          100.0 * tot[k] / whole))
    print("| *(preprocessing, all five)* | *%.0f* | *%.1f%%* |"
          % (tot["pp_us"] / 1000.0, 100.0 * tot["pp_us"] / whole))
    for k in ("parse_us", "codegen_us"):
        print("| %s | %.0f | %.1f%% |" % (NAMES[k], tot[k] / 1000.0,
                                          100.0 * tot[k] / whole))
    print("| **a whole compile** | **%.0f** | **100%%** |" % (whole / 1000.0,))
    print()
    return tot, whole


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "/tmp/librarian-039"
    units, best, spread, static = collect(os.path.join(out, "stage"))
    if not units:
        raise SystemExit("ABORTED: no stage logs under " + out)
    tot, whole = stages(units, best, "Where a whole build's time goes")

    # ------------------------------------------------------- the repetition
    head_dir = os.path.join(out, "headers")
    sizes = {}
    opens_total = bytes_total = 0
    seen_build = {}
    for u in units:
        path = os.path.join(head_dir, u + ".list")
        if not os.path.exists(path):
            raise SystemExit("ABORTED: no header list for " + u)
        opened = [p for p in (l.strip() for l in open(path)) if p and os.path.isfile(p)]
        if not opened:
            raise SystemExit("ABORTED: empty header list for " + u)
        for p in opened:
            sizes.setdefault(p, os.path.getsize(p))
        opens_total += len(opened)
        bytes_total += sum(sizes[p] for p in opened)
        for p in set(opened):
            seen_build[p] = seen_build.get(p, 0) + 1

    distinct_bytes = sum(sizes[p] for p in seen_build)
    shared = sum(1 for n in seen_build.values() if n > 1)
    shared_bytes = sum(sizes[p] for p, n in seen_build.items() if n > 1)

    print("######## How much of the reading and lexing repeats ########")
    print()
    print("| | files | KB |")
    print("| --- | --- | --- |")
    print("| opened, summed over every unit | %d | %.0f |"
          % (opens_total, bytes_total / 1024.0))
    print("| distinct across the whole build | %d | %.0f |"
          % (len(seen_build), distinct_bytes / 1024.0))
    print("| of those, opened by more than one unit | %d | %.0f |"
          % (shared, shared_bytes / 1024.0))
    print()
    repeat = 1.0 - (float(distinct_bytes) / bytes_total)
    print("Repeated share of the bytes read and lexed: **%.1f%%**" % (100.0 * repeat,))
    print()

    # -------------------------------------------------------------- the bounds
    tokens_cache = tot["read_us"] + tot["intern_us"] + tot["lex_us"]
    whole_cache = tokens_cache + tot["find_us"] + tot["expand_us"]
    print("######## What each cache could remove, at most ########")
    print()
    print("| cache | what it removes | ms | **bound** |")
    print("| --- | --- | --- | --- |")
    print("| path to tokens | read, intern, lex | %.0f | **%.1f%%** |"
          % (tokens_cache * repeat / 1000.0,
             100.0 * tokens_cache * repeat / whole))
    print("| an include's expansion, keyed on macro state | all of preprocessing"
          " | %.0f | **%.1f%%** |"
          % (whole_cache * repeat / 1000.0, 100.0 * whole_cache * repeat / whole))
    print()
    print("Sound for different reasons. Lexing is context-free, so a file's")
    print("tokens depend only on its bytes. An expansion depends on the macro")
    print("state it was entered with - which the preprocessor already records,")
    print("because `tested_macros` and `used_macros` exist for the key.")
    print()

    # ---------------------------------------------------------- the per-unit
    print("######## Per unit ########")
    print()
    print("| unit | KB | files | finds | read | lex | find | expand | parse | gen |"
          " whole | spread |")
    print("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    for u in sorted(units, key=lambda u: -best[u]["pp_us"]):
        b = best[u]
        lo, hi = spread[u]
        print("| %s | %d | %d | %d | %.0f | %.0f | %.0f | %.0f | %.0f | %.1f | %.0f"
              " | %.0f-%.0f |"
              % (u, static[u]["kb"], static[u]["files"], static[u]["finds"],
                 b["read_us"] / 1000.0, b["lex_us"] / 1000.0, b["find_us"] / 1000.0,
                 b["expand_us"] / 1000.0, b["parse_us"] / 1000.0,
                 b["codegen_us"] / 1000.0,
                 (b["pp_us"] + b["parse_us"] + b["codegen_us"]) / 1000.0,
                 lo / 1000.0, hi / 1000.0))
    print()
    print("Every column is milliseconds and is the minimum of %d reps."
          % (len(parse_stage(os.path.join(out, "stage", units[0] + ".log"))),))
    print()

    # ------------------------------------------------------ the filesystem arm
    other = os.path.join(out, "stage-9p")
    if os.path.isdir(other) and os.listdir(other):
        u2, b2, _, _ = collect(other)
        print("######## The control: the same units on the Windows mount ########")
        print()
        print("Not a digression. 038's figures were taken on a local copy and")
        print("this harness first measured the checkout on `/mnt/c`, which is a")
        print("9p mount: the same unit came to 893 ms against 100 ms, and the")
        print("difference landed in a bucket labelled macro expansion until the")
        print("include search was counted separately.")
        print()
        stages(u2, b2, "The same build, on the 9p mount")
    return 0


if __name__ == "__main__":
    sys.exit(main())
