# Experiment 036 — 029 on Windows

Fixture: `https://github.com/libuv/libuv` at `33395d14`, `src/fs-poll.c` (8 KB
— the same unit [029](../029-the-denominator/RESULT.md) measured) and
`src/win/fs.c` (109 KB, the largest Windows unit)
Toolchain: `clang 21.1.6` (+Asserts), target `x86_64-pc-windows-msvc`, MSVC
14.51.36231, Windows SDK 10.0.26100.0
Control: the `large` Collection, [017](../017-parse-against-compile/RESULT.md)'s
gate, unchanged — **0.81 against 011's 0.83**
Best of 7 per cell, arms alternating within each round, order rotating

[Plan 6](../../docs/PLAN-6.md#f-029-on-windows) item F. 029 measured seven
optimisation levels on Linux only, and its conclusion is load-bearing in
README, CONCEPT and two verdicts.

## The prediction, which was the plan's own

> Windows is where `windows.h` is 88–94% of a parse (017), and that floor is
> the same work whether the unit is 1.5 KB or 111 KB. So 029's **shape** should
> survive — the ratio falling as `-O` rises — while its **magnitude** should
> not.

## The answer: the shape survives on the large unit and is absent on the median one

### `src/fs-poll.c`, 8 KB — the unit 029 measured

| level | compile | parse | parse ÷ compile | front end | extraction, est. |
| --- | --- | --- | --- | --- | --- |
| `-O0` | 373 ms | 348 ms | 93% | 95% | 105% |
| `-O0 -g` | 428 ms | 349 ms | 81% | 92% | 102% |
| `-O1` | 400 ms | 343 ms | 86% | 88% | 98% |
| `-O2` | 391 ms | 341 ms | 87% | 86% | 96% |
| `-O3` | 408 ms | 354 ms | 87% | 86% | 96% |
| `-O2 -g` | 415 ms | 344 ms | 83% | 83% | 93% |
| `-O2 -flto` | 375 ms | 337 ms | 90% | 92% | 102% |

**Every level fails the 77.1% bar, and the ratio does not fall.** The reason is
in the first two columns: the parse is flat at 337–354 ms (**1.1x**) and *so is
the compile*, 373–428 ms (**1.1x**). On Windows the compile is dominated by the
same header parse the derivation pays for, so there is no denominator to move.

029's finding on this same unit was 74–77% — at the bar, clearing at three
levels. **On Windows it is 81–93% and clears at none.**

### `src/win/fs.c`, 109 KB — the largest Windows unit

| level | compile | parse | parse ÷ compile | front end | extraction, est. |
| --- | --- | --- | --- | --- | --- |
| `-O0` | 491 ms | 405 ms | 83% | 82% | 92% |
| `-O0 -g` | 530 ms | 404 ms | 76% | 78% | 88% |
| `-O1` | 790 ms | 399 ms | **50%** | 47% | 57% |
| `-O2` | 883 ms | 404 ms | **46%** | 42% | 52% |
| `-O3` | 906 ms | 420 ms | **46%** | 41% | 51% |
| `-O2 -g` | 1107 ms | 444 ms | **40%** | 37% | 47% |
| `-O2 -flto` | 806 ms | 475 ms | **59%** | 55% | 65% |

Here 029's mechanism is intact and visible: the compile moves **2.3x** across
the levels while the parse moves **1.2x**, so the ratio falls from 83% to 40%
and clears from `-O1` onward. 029's Linux figures for its 75 KB unit were
21–35%; Windows gets to 40–59% on a unit half again as large.

## What this changes in 029's own words

029 concluded:

> Content identity is worth running where compiling is expensive — and what
> makes a compile expensive is **optimisation and unit size**, not debug
> information.

That survives, with one word promoted:

> …and on Windows **unit size is not one factor of two, it is the whole
> condition.** Optimisation cannot help a unit whose compile is already mostly
> a parse, and on this platform the median unit is one.

Two sharper statements fall out:

- **The platform decides the denominator, not the language.** The same tree,
  the same unit, the same bar: 74–77% on Linux and 81–93% on Windows. Plan 6
  went looking for a tree with a large denominator, and the largest single
  change available was a change of operating system.
- **`-O0 -g` is not the worst row on Windows.** 029 found `-O0 -g` the killer
  at 100%, and here it is 81% against `-O0`'s 93% and `-flto`'s 90% — because
  debug information makes the compile dearer without making the parse dearer,
  which on a parse-dominated platform helps the ratio. The claim "debug
  information is not what makes a compile expensive" is a Linux claim.

## The arm that could not run, and what stands in for it

029's third arm is [026](../026-native-extractor/RESULT.md)'s libclang
extractor, which measures a parse **and** a walk. It cannot be built on this
machine: the only clang here is the Swift toolchain's, and its `clang-c` header
set is incomplete — `CXErrorCode.h` includes `clang-c/ExternC.h`, which is not
shipped. Writing a vendor header from memory to get past that is not a
measurement, so the arm is **dropped and named** rather than approximated
quietly.

What stands in is clang's own front-end share, which
[035](../035-where-the-time-is/RESULT.md) calibrated against real extraction on
two trees and three passes: the share runs **8.1 to 10.7 points below** the
measured ratio. The `extraction, est.` column is that share plus ten points,
and it is the only estimated column in either table.

**It does not change either verdict.** On the 8 KB unit the *measured* floor —
a parse with no walk at all — already fails the bar at 81–93%, so the FAIL is
firm whatever a walk costs. On the 109 KB unit the floor clears at 40–50% and
the estimate clears at 47–57%, so both say the same thing; a real extraction
arm would sharpen the number and cannot plausibly cross the bar from 57%.

## What this does not show

- **No replay on Windows**, so no avoided-rebuild figure. `R/S` stays at
  libuv's 60/262 and the bar stays at 77.1% — which is itself a Windows number,
  from [020](../020-replay-measured/RESULT.md).
- **Real extraction**, for the reason above. The floor is measured; the
  derivation is not.
- **A comparable toolchain.** This clang is `+Asserts`; 029's is AOSP's
  `+pgo +bolt +lto` prebuilt. **Absolute milliseconds across the two platforms
  are not comparable** and no sentence here rests on them — both arms of every
  ratio use the same compiler, which is what makes the ratios comparable.
- **Two units.** The median and the largest, chosen for continuity with 029
  and 020 rather than as a distribution. [035](../035-where-the-time-is/RESULT.md)
  is the distribution, and it is Linux-only.
- **No C++ and no link time.** `-flto` moves codegen into the link, which this
  does not measure, so its row understates what an LTO build pays in total.

## Run it

```bash
python experiments/036-windows-denominator/run.py
```

Needs `clang`, an MSVC toolset with headers, a Windows SDK, and a libuv
checkout. Override `LIBUV`, `TOOLCHAIN`, `CLANG`, `VCTOOLS`, `WINSDK`,
`SDKVER`, `N`, `CONTROL_RUNS` or `CALIBRATION`. It generates the `large`
Collection into a scratch directory and **verifies every byte against
`MANIFEST.sha256`** before timing anything, then aborts if the control does not
reproduce 011's ratio. It writes nothing to either tree, and it aborts on any
command that exits non-zero rather than reporting its time.
