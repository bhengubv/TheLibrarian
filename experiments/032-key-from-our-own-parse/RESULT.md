# 032 — the key from our own parse

[METHOD.md](METHOD.md) states what is measured and why, and was written before
the numbers existed.

**The cost side of the inequality has moved by an order of magnitude, and the
gate found sixteen missed changes that five plausible mutations did not.**

## What was measured

The gate ran on the 39 of libuv's 62 units that compiled when it ran, and it
established that for itself: `run.sh` compiles each unit to an object before
including it, so this denominator is sound.

**A number quoted beside it was not.** The sweep that reported "44 of 62 units
COMPILE" was running `-fsyntax-only` - the parse rate, measured twice - because
the edit that was supposed to give it `-c` silently did not apply and nothing
checked. The real figures, once the harness compiled, were **44 parse, 40
compile** - the four units that parsed and did not compile being one gap, a
struct passed or returned by value. The harness now refuses to report a rate
when no object file was written.

**That gap is closed, so the two numbers are now the same number for a reason
rather than by accident: 44 parse and 44 compile.** System V's eightbyte
classification is implemented, and the compiler's choices are checked against
`cc`'s the only way they can be - by compiling one half of a call with each
compiler and linking the two, in both directions, so that the two halves have
to agree with the ABI rather than with each other.

## Correctness, which comes first

For each mutation of a header, every unit is recompiled and two things are
compared against the baseline: the sha256 of the object, and the key. A unit
whose **object moved and whose key did not** is a missed change — the
catalogue would hand back an object built against a layout that no longer
exists — and it is the only one of the four outcomes that is fatal.

### The first five mutations, and why their clean sheet proved nothing

| mutation | object+key | neither | **missed** | wasted | broke |
| --- | --- | --- | --- | --- | --- |
| M1 an unused declaration added | 0 | 39 | **0** | 0 | 0 |
| M2 a field added to `uv_buf_t` | 1 | 32 | **0** | 5 | 1 |
| M3 an enum constant's value | 1 | 38 | **0** | 0 | 0 |
| M4 a comment added | 0 | 39 | **0** | 0 | 0 |
| M5 `uv_run`'s return type | 0 | 38 | **0** | 1 | 0 |

Read on its own, that table says the key is correct. It does not say that.

- **M1 and M4 are the saving.** Adding an unused declaration or a comment to
  `uv.h` moved no object and no key across all 39 units. A key that moved here
  would be the defect that rebuilds the world for a comment, and four earlier
  experiments found exactly that defect by leaking a file position into a
  rendering.
- **M2 is the positive control**, and it is the row to be careful about. One
  object moved — `fs-poll.o`, the only compiling unit that touches those
  fields — and its key moved with it. Five more keys moved without their
  objects moving: units that cite `uv_buf_t` without emitting layout-dependent
  code. That is the safe direction: a wasted rebuild costs time and cannot be
  wrong. The one unit that **broke** is `core.c`, which asserts
  `sizeof(uv_buf_t) == sizeof(struct iovec)`; the mutation is genuinely
  invalid C for libuv, and the gate reports that rather than averaging it away.
- **M3 is precise.** Changing `UV_RUN_DEFAULT` from 0 to 5 moved exactly one
  object and exactly one key, with nothing wasted. An enum is published under
  every one of its constants, because a unit writes `UV_RUN_DEFAULT` and the
  enum's own name appears nowhere in it — 017's shipped silent failure.
- **M5 proved nothing, and says so.** No object moved, so a key that did not
  move is not evidence. `uv_run` is *called* by no unit that compiles here,
  only defined by one — and at the time this compiler did not compare a
  definition against an earlier declaration, so the definition's own signature
  governed the code and nothing changed. The mutation that was meant to test a
  called function's prototype tested nothing, which is why M6 exists. **That
  gap is now closed**: a conflicting redeclaration is a diagnostic, so the same
  mutation would be refused rather than silently accepted.

### The two mutations that did prove something

| mutation | object+key | neither | **missed** | wasted | broke |
| --- | --- | --- | --- | --- | --- |
| M6 a called function's parameter | 0 | 30 | **9** | 0 | 0 |
| M7 a macro's body | 0 | 32 | **7** | 0 | 0 |

**Sixteen missed changes.** Both are the fatal outcome, and both were
predicted from reading the code rather than found by luck — which is the only
reason the mutations that expose them were written.

- **M6 — `void* uv__malloc(size_t)` became `void* uv__malloc(double)`.** Every
  caller now has to convert its size and pass it in an SSE register, so nine
  objects moved. Not one of those nine keys moved, because the use set was
  seeded from each unit's own **declarations** — and a unit's dependence on a
  function it *calls* exists nowhere except in the body of a function. There
  is no declaration of `core.c`'s own that mentions `uv__malloc`.
- **M7 — a flag dropped from `uv__is_closing`.** Seven objects moved and no
  key did, because **a macro is not a declaration** and appears nowhere in the
  published surface at all.

Missed: `idna`, `threadpool`, `core`, `getaddrinfo`, `os390-proctitle`,
`pipe`, `process`, `proctitle`, `thread` (M6) and `fs-poll`, `threadpool`,
`timer`, `core`, `pipe`, `poll`, `signal` (M7).

### What was changed, and the same gate afterwards

Two fixes, each aimed at one of the two gaps:

- **The use set is seeded from every identifier the unit itself writes**, taken
  from the token stream rather than from its declarations. Simpler and strictly
  safer: an identifier that appears for any reason counts, so the seed can only
  be too large.
- **Macros are in the key.** Every macro the compilation expanded is recorded
  as it expands, with its parameter list and body, and so is every name a
  conditional asked about — because a unit that took the `#else` branch of
  `#ifdef HAVE_X` depends on `HAVE_X` not being defined just as much as it
  would depend on its value. Builtins are excluded: `__LINE__` is a property
  of the compiler, and recording it would put a line number in the key.

The same gate, against the same seven mutations, with both fixes in:

| mutation | object+key | neither | **missed** | wasted | broke |
| --- | --- | --- | --- | --- | --- |
| M1 an unused declaration added | 0 | 39 | **0** | 0 | 0 |
| M2 a field added to `uv_buf_t` | 1 | 31 | **0** | 6 | 1 |
| M3 an enum constant's value | 1 | 38 | **0** | 0 | 0 |
| M4 a comment added | 0 | 39 | **0** | 0 | 0 |
| M5 `uv_run`'s return type | 0 | 38 | **0** | 1 | 0 |
| **M6 a called function's parameter** | **9** | 30 | **0** | 0 | 0 |
| **M7 a macro's body** | **7** | 32 | **0** | 0 | 0 |

**16 missed changes to none.** Both fixed rows moved wholesale from the fatal
column to the correct one: all nine units M6 affects and all seven M7 affects
now move their keys with their objects, and **not one extra unit was dragged
in** — 30 and 32 respectively are still correctly left on the shelf.

The widened seed costs exactly one more wasted rebuild, on M2. That is the
whole price: one unit whose key moves when its object does not, against
sixteen it stops getting wrong.

## What the key costs, and how the measurement had to change

The first figures came from differencing two whole-compile wall times, seven
alternating rounds each, median per unit, on `CLOCK_MONOTONIC` with the child's
status checked. They were **5.5% to 17.7%** of a compile against a bar of 77%,
which already clears it by a wide margin. A later run of the same measurement,
on a busier machine, produced this:

| unit | compile | +key | D/C |
| --- | --- | --- | --- |
| `fs-poll.c` | 1839 ms | 1850 ms | 0.6% |
| `loop-watcher.c` | 1826 ms | 1842 ms | 0.9% |
| `poll.c` | 2049 ms | 2030 ms | **−0.9%** |
| `signal.c` | 3726 ms | 4359 ms | 17.0% |
| `threadpool.c` | 2788 ms | 2532 ms | **−9.2%** |
| `core.c` | 2911 ms | 3593 ms | 23.4% |

**A negative cost is a measurement reporting its own noise.** The same work
came out at −9.2% and +23.4%, and the compile of a 4 KB unit took longer than
one of 15 KB. The load average while this ran was 1.2, so it is not contention:
the tree being compiled lives on a Windows filesystem reached through WSL's 9p
layer, where the same header read twice can differ by hundreds of milliseconds
depending on what is cached. `C` is mostly that I/O. `D` is pure in-process
work and writes one small file, which is why the two behave so differently —
and why seven rounds and alternation are not enough here. They handle a machine
that drifts; they do not handle one whose variance is thirty times the signal.
[025](../025-machine-resolution/RESULT.md) measured this floor directly and it
is not a constant: **20.7% in the morning and 129.2% the same evening**, same
harness, same workload. A cost of a few percent was never going to be visible
through it, and that experiment said so before this one started.

A linear scan had also been removed from the macro recording between the two
runs — a list scanned once per expansion, against tens of thousands of
expansions per unit — and the low rows looked like that paying off. **It was
not.** The direct measurement below puts `D` at the same 55 ms afterwards as
the first table's difference implied before, so the second table is noise and
nothing more, and the first table was about right. This is written down because
the wrong reading was the attractive one.

So the compiler now reports the derivation's own elapsed time, in microseconds,
from inside the run that did it — `--publish-timing`, reporting only, with
nothing deciding anything from it. That resolves `D` directly instead of as the
difference of two nearly equal seconds. Nine rounds each, medians:

| unit | KB | C | D | D/C | rows | used names | macros |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `idna.c` | 13 | 2465 ms | 30 ms | **1.22%** | 25 | 100 | 1238 |
| `signal.c` | 15 | 3368 ms | 60 ms | **1.79%** | 97 | 213 | 1309 |
| `timer.c` | 5 | 2445 ms | 45 ms | **1.82%** | 54 | 182 | 1245 |
| `loop-watcher.c` | 4 | 2722 ms | 59 ms | **2.16%** | 60 | 188 | 1274 |
| `poll.c` | 4 | 2782 ms | 62 ms | **2.21%** | 46 | 196 | 1286 |
| `tcp.c` | 18 | 3033 ms | 75 ms | **2.46%** | 112 | 300 | 1314 |
| `threadpool.c` | 11 | 2604 ms | 67 ms | **2.56%** | 125 | 293 | 1284 |
| `fs-poll.c` | 8 | 2066 ms | 56 ms | **2.69%** | 66 | 242 | 1277 |
| `core.c` | 52 | 3588 ms | 147 ms | **4.10%** | 369 | 730 | 2044 |

**1.2% to 4.1% of a compile, against a bar of 77%.**

`D` is **not** flat, which is worth saying because the first three rows
measured looked like it was. It ranges 30 ms to 147 ms — five times — and what
it tracks is **how much published surface the unit touches**, not how big the
unit is: `idna.c` is 13 KB and cites 100 names for 30 ms, while `signal.c` is
15 KB and cites 213 for 60 ms. The floor is the macro table, which no unit
escapes: every one of them expands at least 1238 macros, because that is what
including glibc's headers costs.

For comparison, on the same question: a standalone extractor is **95–123%**
(030, where the second parse alone is 78–94% of a compile), and a clang plugin
is **8–13%** (031) — after a two-hour, 941 MB build of LLVM with
`LLVM_EXPORT_SYMBOLS_FOR_PLUGINS=ON`. This is better than the plugin's number
without the plugin, because the walk and the code generator read the same tree.

## An eighth mutation, and two corrections — 2026-11-06

**M8: an inline function's body.** Every mutation above changes a declaration,
a macro or a layout. None changes a **body**, so the published rendering could
omit bodies entirely and this gate would pass — and it did, with the seven
clean rows above, until
[038](../038-wiring-the-own-parse-key/RESULT.md) wired the route into a build
and real history served four units from the shelf with stale objects.

| mutation | object+key | neither | **missed** | wasted |
| --- | --- | --- | --- | --- |
| **M8 `uv__queue_empty`'s body** | **11** | **33** | **0** | **0** |

It took three fixes to make that row clean, and the third was not in the key:
a body digest in the rendering, the body's identifiers in the closure, and
**dead-code elimination in the compiler** — because this compiler emitted
every `static` function in every header it read, so every object depended on
the text of every inline function whether the unit called it or not. No key
over *what a unit uses* can be more precise than that. `libuv.a` lost
**110,320 bytes** of code it never needed when that was fixed.

**This harness measured a debug binary.** `L` defaulted to
`/tmp/librarian-target/debug/librarian`, where a compile of `idna.c` takes
810–2465 ms against **151 ms** in a release build. The walk is nearly the same
in both, so the cost table above is a real measurement of the wrong
denominator: **2.3% to 11.5%** of a release compile, not 1.2% to 4.1%. The
default is the release binary now and the harness says which build it measured.

**And the figure answers a narrower question than it was quoted for.** It is
the marginal cost of a walk over a tree a compile had already built. A
derivation that decides *whether* to compile pays for a parse, and our parse is
93–109% of our own compile. 038 has that decomposition.

## What this does not say

- **It is not a replay.** `D < C(1 − R/S)` is measured here against synthetic
  mutations, not against libuv's real history. [Plan 5](../../docs/PLAN-5.md)'s
  FAIL stands until a replay is run; what has changed is the term that made it
  fail.
- **`C` is our compile, and our compiler does not optimise.** A real `-O2`
  compile is several times dearer, so `D/C` against one would be *smaller*.
  The number above is pessimistic, which is the honest direction for it to be
  wrong in.
- **Most of `D` is work that is thrown away.** Every one of the 4162 rows a
  unit's headers declare is rendered, and 242 end up used. Rendering lazily is
  an obvious saving and has not been done, so this is an upper bound rather
  than a floor.
- **The macro fix has a cost none of these mutations exercises.** Every name a
  conditional asked about goes into the key, and a unit reading glibc's headers
  asks about 662 of them, and expands 1277 macros. Adding a single `#ifdef FOO`
  block to a shared header would therefore move the key of every unit that
  reads it, whether or not the
  block does anything — a wasted rebuild rather than a missed change, so the
  safe direction, but it is unmeasured and a mutation that adds a conditional
  belongs in the next run of this gate.
- **18 of libuv's 62 units do not compile here**, and 16 of them cannot compile
  on Linux at all: they open `mach/mach.h`, `FindDirectory.h`, `kvm.h` and
  thirteen other platforms' headers. Of the three that remain, one
  (`posix-poll.c`) reads a `uv_loop_s` member that exists only where that
  backend is used, and one (`bsd-proctitle.c`) calls `setproctitle`, which no
  header on this machine declares — `cc` compiles it with a warning under its
  default standard and this compiler refuses it, which is a deliberate
  difference and not a defect. The last one needed designated initialisers,
  which libuv's `linux.c` uses to build a `uv_cpu_info_t`; those are now
  implemented and it compiles, which is what takes the count to 44. Both sweeps name
  their failures and group the causes, because twenty units failing for one
  reason is an afternoon and twenty reasons is a different project.
