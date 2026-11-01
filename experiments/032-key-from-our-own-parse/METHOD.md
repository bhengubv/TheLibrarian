# 032 - the key from our own parse: what is measured and why

This file is the method. `RESULT.md` holds the numbers, and is written after
the run rather than before it.

## The question

Does the key move exactly when the object moves, and what does it cost to
produce?

Everything before this experiment measured somebody else's compiler.
[026](../026-native-extractor/) drove `clang` as a process.
[030](../030-publish-cost/RESULT.md) measured what that costs and found the
floor is already the ceiling: a separate tool parses the unit a **second**
time, and that parse alone is 78-94% of a whole compile, against a bar of
**0.77 of a compile**. [031](../031-clang-plugin/RESULT.md) got inside the
compile as a clang plugin and paid 8-13% - after a two-hour, 941 MB build of
LLVM with `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS=ON`, which is a toolchain nobody
can be asked to have.

This measures ours, where the walk and the code generator read the same tree.

## The bar, restated

Identity pays when `D < C(1 - R/S)`.

- `C` is a compile.
- `D` is what producing the key costs.
- `R/S` is how often a shared header's change actually reaches a unit; 029
  measured it as 60/262 over libuv's shared-header commits.

So the bar is `D < 0.77 C`. Perfect recognition (`R = 0`) moves the bar to
exactly `1.0 C` and no further, which is why precision was exhausted as a
lever and `C` - or rather `D` - was the only thing left to change.

## What is measured

### Correctness, which comes first

For each mutation of a header, every unit is recompiled and two things are
compared against the baseline: the **sha256 of the object file** and the
**key**. Four outcomes:

| object | key | meaning |
| --- | --- | --- |
| moved | moved | correct rebuild |
| same | same | correct skip - the saving |
| moved | same | **MISSED CHANGE**, the only fatal outcome |
| same | moved | a wasted rebuild: costs time, cannot be wrong |

A missed change means the catalogue would hand back an object built against a
layout that no longer exists. That is the failure this project exists to
avoid, and no cost figure means anything until that column is zero.

### The mutations

- **M1 an unused declaration added.** Nothing may change. A key that moves
  here is the defect that rebuilds the world because somebody added a line to
  a shared header - which is exactly the cost `R/S` measures.
- **M2 a field added to `uv_buf_t`.** Every field after it moves, so every
  unit that touches one must rebuild. **This is the positive control**: if M2
  moves no object, the run aborts, because a key that did not move proves
  nothing against a mutation that changed nothing.
- **M3 an enum constant's value.** A unit writes `UV_RUN_DEFAULT` and the
  enum's own name appears nowhere in it. [017](../017-parse-against-compile/RESULT.md)
  found that as a shipped silent failure, so it is a mutation here.
- **M4 a comment added.** Nothing may change. The cheapest possible test for
  a file position in the key - a defect this repository has now found four
  times, most recently in 031's second gate, where 43 of 44 units disagreed
  because one renderer leaked `(unnamed at uv.h:874:1)`.
- **M5 `uv_run`'s return type.** A prototype change that reaches every unit
  that CALLS it, which is the case a key built from a unit's own declarations
  cannot see: the called function is named nowhere except in a function body.

### The cost

`cc -c` against `cc -c --publish`, median of several rounds, with the two
measurements **alternating inside each round**. Measuring all of one and then
all of the other attributes a machine that got slower halfway through to the
change in the command - which is [022](../022-linux-derivation/RESULT.md)'s lesson, learned when
an A/B across two runs made a 2x slower machine look like a result.

The timing helper is 030's `timeit.c`: `CLOCK_MONOTONIC`, with the child's
exit status checked, printing `-1` rather than a time on failure. A run that
contains a non-positive sample reports nothing at all, because
`fs-poll.c 8KB 109 ms 74 ms -1976 ms 68% clears` is what a clock step looks
like when nothing refuses it.

## What this experiment does not measure

- **Whether the key is useful on real history.** That needs a replay over
  libuv's commits, which is a separate experiment. Plan 5's FAIL stands until
  that is run.
- **Units this compiler cannot compile.** 39 of libuv's 62 compile today; the
  rest are other-platform files and three front-end gaps. The denominator is
  stated in the output rather than implied.
- **Anything about `-O2`.** This compiler does not optimise, so `C` here is
  smaller than a real compile's `C` - which makes `D/C` look WORSE than it
  would be against an optimising compiler, not better. That is the honest
  direction for the number to be wrong in.
