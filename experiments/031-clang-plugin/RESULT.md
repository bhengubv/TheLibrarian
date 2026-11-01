# Experiment 031 — the published surface, extracted inside the compile

Fixture: `https://github.com/libuv/libuv` at `33395d14`, 44 of 62 units keyed
Toolchain: `clang 21.1.6` built here with `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS=ON`
Best of 7 per point, alternating, timed on `CLOCK_MONOTONIC`

## The plugin works, and it clears the bar

[030](../030-publish-cost/RESULT.md) closed every standalone route with one
number: a separate tool parses the unit a **second time**, and on libuv's median
unit that parse alone is **78–94% of the whole compile** with nothing extracted.
The bar is 77.1%, so no improvement to this project's own code can get under a
floor already at the ceiling. A plugin shares the compile's parse and pays only
the walk, the rendering and the use-set.

| | compile | with the plugin | marginal | of a compile | |
| --- | --- | --- | --- | --- | --- |
| `fs-poll.c` 8 KB | 134 ms | 152 ms | **18 ms** | **13%** | clears |
| `unix/core.c` 52 KB | 361 ms | 404 ms | **43 ms** | **12%** | clears |
| `unix/linux.c` 75 KB | 408 ms | 439 ms | **31 ms** | **8%** | clears |

**8–13% of a compile against a 77.1% bar.** 030 predicted 9–34% from arithmetic
on measured shares — and that method was **0 for 4** in this repository, so this
is the first time it has been right.

### And the object is byte-identical

"One parse, two products" is the claim, and it is gated the only way that means
anything: **3 of 3 objects byte-identical** with and without the plugin loaded.
A plugin that perturbs codegen is not a free rider, it is a different compiler.
It runs as `AddAfterMainAction`, so codegen still happens and the object is
still written.

### What the build cost

`llvmorg-21.1.6`, Release, X86 only, clang only: **2.5 GB of source, 941 MB of
build output, about two hours on 8 cores.** The gate it existed for:

```
exported clang symbols: 26529
AOSP's prebuilt, for comparison: 0
```

026 measured that blocker — a plugin against a host exporting nothing resolves
against its own second copy of LLVM, observed as heap corruption, *a successful
build producing a broken plugin*. That is a property of that build, not of
Linux, and it is now simply gone.

## This is a third rendering, and that is the point

| | renders from |
| --- | --- |
| `interface.rs` | arbitrary fields of clang's AST JSON, with an OMIT list of ten keys |
| `publish.c` (026) | libclang **cursors**, which expose no arbitrary node fields |
| this plugin | clang's own C++ AST, through its own **pretty printer** |

The claim under test is that **a header's published surface is a property of the
header**. A claim surviving three independent mechanisms is worth more than one
surviving three runs of the same mechanism — and the third mechanism is what
found the defect below.

Two defects this gets from the compiler rather than by fixing them:
`PrintingPolicy::AnonymousTagLocations = false` is clang's own switch for the
position leak that 017 and 026 each had to strip out of a string, and
`SourceManager::getExpansionLoc` means a macro cannot hide which file a
declaration is in — 017's second silent defect.

## Bad news for 026: it publishes keys containing absolute paths and line numbers

The agreement gate failed, 43 of 44 units disagreeing on the **whole** published
set. The disagreement is one-sided — **5 names 026 publishes and the plugin does
not, 0 the other way** — and they look like this:

```
43  enum (unnamed at /tmp/librarian-031/libuv/include/uv.h:874:1)
43  enum (unnamed at /tmp/librarian-031/libuv/include/uv.h:1359:1)
40  enum (unnamed at /tmp/librarian-031/libuv/src/uv-common.h:78:1)
35  enum (unnamed at /tmp/librarian-031/libuv/src/unix/internal.h:181:1)
```

**A published name carrying an absolute path and a line number.** It moves if
the tree moves and it moves when a header is reordered, which is the opposite of
what this project keys on. That is **017's fourth defect, fourth recurrence**,
and 026's `scrub_positions` does not catch it: it cleans type spellings during
*rendering* and never runs on the published **name**.

**And here is why 026's gate could not see it.** 026 reports *"963 published
names, 0 disagreeing, across 44 libuv units"* — a **consistency** gate, across
units. Every unit sees the same path and the same line, so every unit agrees,
and the gate passes. **A consistency gate cannot detect a defect that is
consistent.** It took a second scheme that does not leak positions to see it at
all, which is the argument for three renderings stated as a measurement rather
than as a principle.

## And the one real risk did not materialise

Beyond those 5, the plugin **cites** four names fewer than 026 on 34 units —
`uv_errno_t`, `uv_stdio_flags`, `uv_thread_create_flags`, `uv_loop_option`. All
four *are* published in whole mode, so it is the use-set, not the naming. Citing
fewer names is the direction that **ships a stale object**, and two attempts to
reason out the cause contradicted the data, so it was settled against object
bytes — 010's method, and the only gate this project accepts for a missed
change.

| pattern | objects moved | plugin missed | plugin wasted | 026 missed | 026 wasted |
| --- | --- | --- | --- | --- | --- |
| **P1** `uv_loop_option` values shifted | 3 | **0** | 0 | **0** | 0 |
| **P2** `uv_errno_t`'s `UV_ERRNO_MAX` changed | 0 | **0** | 34 | **0** | 34 |
| **P3** unused enumerator appended | 0 | **0** | **3** | **0** | 24 |

**0 missed changes, and on P3 the plugin wastes 3 rebuilds where 026 wastes
24.** The narrower use-set is *more* precise, not less, and the object bytes say
it is safe on these patterns.

Two controls make that readable rather than hopeful: two compiles of an
unchanged unit are byte-identical first, and **P1 is a positive control** — the
harness aborts if shifting every value of an enum moves no object, because a
clean sheet would then mean nothing.

## What this does not show

- **Precision on 010's scale.** This is 3 patterns over 44 units, and only
  **P1's 3 units actually moved object bytes**. 010's claim rests on 290
  decisions over two fixtures. "0 missed on 3 patterns" is evidence, not parity,
  and the thin part is exactly the object-moving column.
- **A replay.** No avoided-rebuild figure, so this is **not a cost verdict** the
  way [020](../020-replay-measured/RESULT.md) is. `D < C(1 − R/S)` on real
  history is still unmeasured for this route.
- **A comparable denominator.** This clang is a plain Release build; AOSP's
  prebuilt is `+pgo +bolt +lto` and compiles faster, so **these ratios are
  flattered by a slower host** and are not comparable with 030's. Both arms are
  printed so the denominator is visible rather than implied. 027 and 029 are the
  reason this caveat is load-bearing rather than polite.
- **Windows**, where `windows.h` is 88–94% of a parse and the only `libclang` on
  the machine is an `+Asserts` build.
- **Anything in `src/`.** No key, no fingerprint, no catalogue entry. The
  plugin writes rows to a file and the harness hashes them.
- **C++**, and **a floor** — best of 7, alternating, on a machine
  [025](../025-machine-resolution/RESULT.md) measured at 21–129% spread for one
  unchanging build. The 8–13% margins are far outside that; P3's 3-against-24 is
  a count, not a timing, so the floor does not apply to it.

## Run it

```bash
bash experiments/031-clang-plugin/build-llvm.sh     # about two hours, 13 GB
bash experiments/031-clang-plugin/run.sh            # the three gates
bash experiments/031-clang-plugin/whole-sets.sh     # naming vs use-set
bash experiments/031-clang-plugin/object-bytes.sh   # the missed-change gate
```

Inside WSL. `build-llvm.sh` creates one directory, defaults to
`/home/geektrading/llvm`, reads nothing of the AOSP tree and installs nothing.
The others hold a run lock and write only under `/tmp`.

Two harness defects worth not repeating. `build-llvm.sh` first piped ninja
through `| tail -40`, which emits nothing until its input ends, so a watch on
the build saw silence for thirty minutes while every line sat in the pipe; and
`object-bytes.sh`'s first patterns anchored with `$` against a **CRLF** checkout
on a Windows filesystem, so they edited nothing — caught only because the
harness refuses a pattern that changes no bytes.
