# Experiment 034 — does C++ pay the denominator in the front end?

Fixture: six translation units written for this experiment, in
[gradient/](gradient/), from no templates to pure metaprogramming
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158) and `g++ 13.3.0`, Ubuntu
24.04 under WSL 2
Best of 7 per cell, compile and parse alternating within each round, 45 s idle
before each toolchain

[Plan 6](../../docs/PLAN-6.md#b-does-c-pay-the-denominator-in-the-front-end)
item B, which the plan placed where it could **fire early and cheaply** and end
the native cost pursuit.

## The prediction, which was the plan's own

> The flatness [029](../029-the-denominator/RESULT.md) measured is flatness
> against **codegen**, which `-fsyntax-only` skips. Template instantiation is
> **front-end** work, which a parse pays in full. So on template-heavy code
> both sides of the ratio may rise together, and C++ would be libuv's trap in a
> second form: dear compiles whose dearness extraction also pays for.
>
> **If the ratio is flat across that gradient, C++ is not the fixture** and
> this plan's answer is that the denominator is unreachable in real code.

## The answer: it is not flat, and the kill criterion does not fire

| rung | decls | template specialisations | parse ÷ compile, `-O2` | clang's own front-end share |
| --- | --- | --- | --- | --- |
| `r0` no templates at all | 714 | 0 | 64% | 35.2% |
| `r1` light use of the standard library | 16,711 | 7,156 | 73% | 60.9% |
| `r2` heavy use of the standard library | 59,559 | 27,103 | 53% | 33.8% |
| `r3` expression templates | 1,191 | 146 | 42% | 23.4% |
| `r4` **deep expression templates** | 9,096 | 1,733 | **13%** | **7.1%** |
| `r5` **pure metaprogramming** | 14,708 | 9,061 | **81%** | **99.6%** |

The bar is **77.1%** of a compile. Under `g++` the same shape: `r4` at **9%**
at both levels, `r5` at **87–113%**.

**Template instantiation is not one kind of work, and the plan's criterion
treats it as one.** It splits exactly down the middle of the thing that
matters:

- **Instantiation that produces code** — an expression template, a container,
  anything with a body to emit — is paid for by **codegen**, and the front end
  does 7% of it. `r4` builds a distinct type per operator and then asks the
  optimiser to collapse the whole tree, so the compile is 960 ms and the parse
  is 116 ms. This is the **best case this project has ever measured** on any
  language, better than libuv's large C unit.
- **Instantiation that produces no code** — recursion over type lists,
  `constexpr` evaluation, anything whose answer is a number the front end
  works out — is paid for **entirely by the front end**, 99.6% of it, and a
  parse pays every bit of it. `r5` is the case the plan feared, and it is real.

So the answer to item B is **no, with a condition**: C++'s dearness is
*usually* codegen dearness, which a parse does not pay for. The denominator is
reachable. What decides it is not the language and not how many templates a
unit instantiates — `r5` has five times `r4`'s specialisations and the
opposite answer — but **whether those instantiations have bodies to emit**.

### The two instruments agree, and that is the result's spine

`RATIO` is a wall clock outside the compiler. `FRONT-END` is clang's own
`-ftime-report`, measured inside one process and immune to the load that moves
a wall clock. They are independent, and on every cell that is above this
machine's resolution they agree in magnitude: 13% against 7.1% on `r4`, 81%
against 99.6% on `r5`, 22% against 20.9% on libuv's large C unit, 72% against
65.2% on its median one.

**Neither number alone would have been worth reporting on this machine.**

## The machine is why this experiment has a control at all

The first run of this harness reported a C control of **32 ms** against 029's
known 59–78 ms. That was not a fast machine: `clang++` refuses `-std=c11`
outright and `g++` compiled libuv's C as C++ and died on a `void*` conversion,
so 32 ms was **the cost of printing an error message, timed as a compile.**
Three defects came out of that one disagreement:

1. **The C control was never compiled.** Each toolchain's **C driver** is used
   for it now, which is what 029 used.
2. **`ms` timed commands that failed.** It aborts the run instead. A timing of
   a failed command is not a slow measurement, it is a wrong one.
3. **The front-end column was a dash in every cell.** The awk took the field
   before last, which is the word `Front`.

A fourth came from running it twice: the same cells differed by **up to 8x**,
the second run inheriting the first's heat. So the ratio is now computed **per
round** — each compile and the parse beside it, timed adjacently — and
reported as the median of seven with its spread, because drift that moves both
halves together leaves the ratio alone. The harness idles 45 s before each
toolchain, and it prints how far its own control sits from 029's band: **1.4x**
on the run above.

**Cells whose compile is under about 100 ms carry no weight.** `r0` at 43 ms
has a per-round range of 65–114%, and 114% is a parse costing more than a
compile that contains it, which cannot happen. That is
[025](../025-machine-resolution/RESULT.md)'s resolution floor, and on those
cells the front-end column is the only readable instrument. The cells the
conclusion rests on are the tight ones: `r4` at 16–21% and 6–11%.

## What this changes

- **Plan 6's first kill criterion does not fire.** The native cost pursuit
  continues, and item C — choosing the fixture — is now a question with a
  shape: not "which C++ tree is big" but **"which C++ tree's dearness is
  codegen dearness"**.
- **It gives item C a test to apply.** `-ftime-report`'s front-end share is one
  number per unit, needs no replay and no catalogue, and separates a tree that
  would pay from one that would not. A tree whose front-end share is near 100%
  is `r5` at scale, and no amount of real git history makes it a fixture.
- **It does not overturn anything.** 029's condition stands with its term
  sharpened: a compile is dear in a way identity can use when the dearness is
  **optimisation, unit size, or instantiation with bodies to emit**.

## What this does not show

- **These six units were written for this experiment.** They are a designed
  axis, not a sample of anything, and `r5` is explicitly the asymptote rather
  than a plausible translation unit — its own comment says so. A real tree is
  item C and this experiment is what tells item C where to look.
- **No derivation was run, only its floor.** `-fsyntax-only` is a parse without
  the walk or the publish. For C those are 1.2–4.1% of a compile once the
  compiler is ours ([032](../032-key-from-our-own-parse/RESULT.md)), but there
  is **no C++ front end of our own**, so a C++ derivation pays a separate parse
  and this floor is the right figure to read — a lower bound, and the real
  derivation sits above it.
- **No replay, so no avoided-rebuild figure.** `R/S` for a C++ tree is
  unmeasured, and the bar moves with it.
- **No link time.** `-flto` moves codegen into the link, which is 029's `-O2
  -flto` row and would push these ratios back up.
- **Windows is untouched**, where [017](../017-parse-against-compile/RESULT.md)
  measured `windows.h` as 88–94% of a parse. That is the platform most likely
  to change this shape, and it is Plan 6's item F.
- **One machine, in a state 1.4x off the one 029 measured on.** Every absolute
  millisecond here is comparable only within this run.

## Run it

```bash
bash experiments/034-cpp-front-end/run.sh
```

Inside WSL, or on any Linux with the AOSP clang prebuilt and `g++`. Override
`P`, `REPO`, `LIBUV_SRC`, `OUT`, `N` or `COOL`. It holds a run lock, installs
nothing, reads the toolchain and libuv read-only, and writes only under `/tmp`
— the sources are staged there first, because
[030](../030-publish-cost/RESULT.md) measured WSL's 9p layer turning the same
work into −9.2% and +23.4%.

Set `COOL=0` to measure without the idle periods and watch the `RANGE` column
widen. Every rung is linked and **run** before anything is timed, and the
harness aborts if one of them prints nothing: a rung nobody ran is a rung
nobody checked.
