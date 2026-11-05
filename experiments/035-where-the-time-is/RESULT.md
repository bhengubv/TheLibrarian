# Experiment 035 — where does a build's compile time actually sit?

Fixtures: `https://github.com/libuv/libuv` at `33395d14`, 35 units, and
`AnyPS5` — C++20, cmake — 69 units
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158), `cmake 3.28.3`, Ubuntu
24.04 under WSL 2
Flags: each tree's **own** `compile_commands.json`, so Release is the tree's
Release and not a flag set this harness chose
Best of 3 per unit, compile and extraction alternating within each round
Extraction: [026](../026-native-extractor/RESULT.md)'s libclang extractor — a
parse **and** a walk in one process, which is the quantity
[029](../029-the-denominator/RESULT.md) measured

[Plan 6](../../docs/PLAN-6.md#a-where-a-builds-compile-time-actually-sits)
item A. Every figure in Plans 4 and 5 is quoted on a **median unit**, and Plan
6 says that is the wrong statistic.

## The prediction, which was the plan's own, and which it wrote down to be wrong

> Large units cost superlinearly and there are few of them, so a minority of
> files may carry a majority of the wall time — and those are exactly 029's
> clearing rows. **If extraction is near-flat in unit size then the
> time-weighted figure must beat the file-weighted one.**
>
> That is a prediction and it is written here to be wrong. 021's route
> arithmetic is 0 for 4 with three errors in this project's favour, and this
> one points the same way all three of those did.

## The answer: it holds, and it is worth 8 to 12 points — not a transformation

| | file-weighted | **time-weighted** | the move | bar |
| --- | --- | --- | --- | --- |
| libuv, its own Release (`-O3`) | 70.1% | **58.5%** | −11.6 | clears |
| libuv, its own Debug (`-O0 -g`) | 90.6% | **88.2%** | −2.3 | **FAILS** |
| AnyPS5, its own Release (`-O3`) | 76.3% | **68.3%** | −8.0 | clears |

The bar is **77.1%** of a compile. Time-weighting is real and it is not large:
it is worth about ten points where optimisation is on, and **two points where
it is not**.

**A build's time is in a minority of its files, as predicted.** Half of
libuv's Release compile time is in **10 of 35 units**, and half of AnyPS5's in
**21 of 69**. But the concentration is milder than "superlinear" suggests: the
slowest tenth of units carries 20.2% of libuv's time and 22.0% of AnyPS5's,
not half of it.

### Where the clearing units are, which is the figure item A exists to produce

| | units that clear | share of files | **share of the build's time** |
| --- | --- | --- | --- |
| libuv Release | 20 of 35 | 57.1% | **73.1%** |
| libuv Debug | 5 of 35 | 14.3% | **19.7%** |
| AnyPS5 Release | 31 of 69 | 44.9% | **61.9%** |

Plan 6's second kill criterion is: *if the share of a build's time in units
large enough to clear is small, the median unit was the right summary all
along.* On an optimised build it is **73.1%** and the criterion does not fire.
On a debug build it is **19.7%** and **it does**.

So the honest form of item A's answer is a split one, and it sharpens 029
rather than overturning it:

> **Time-weighting moves the figure, and it moves it on the build a project
> ships rather than on the build a developer runs all day.** Three quarters of
> an optimised build's time is in units where a derivation is cheaper than the
> compile it avoids. One fifth of a debug build's is.

## Requirement 1: extraction really is flat in unit size

This is what the whole favourable half rests on, and 029 had two units to say
it with. Thirty-five:

| libuv Release | units | compile | extract | **extract ms per KB** | ratio |
| --- | --- | --- | --- | --- | --- |
| 0–4 KB | 11 | 0.5 s | 0.4 s | **16.10** | 94% |
| 4–8 KB | 7 | 0.4 s | 0.3 s | **8.66** | 80% |
| 8–16 KB | 8 | 0.6 s | 0.4 s | **3.69** | 59% |
| 16–32 KB | 3 | 0.3 s | 0.1 s | **1.87** | 49% |
| 32–64 KB | 5 | 0.7 s | 0.2 s | **0.98** | 35% |
| 64–128 KB | 1 | 0.2 s | 0.1 s | **0.73** | 26% |

**Extraction per kilobyte falls 22-fold across the distribution**, which is
another way of saying extraction is nearly *constant per unit*: 40 to 57 ms
whatever the unit's size, because what it is mostly doing is parsing the
headers every unit includes. AnyPS5 says the same thing over a 10-fold fall,
138.53 down to 13.34 ms/KB.

That is the mechanism 017 found on Windows, with its sign reversed by the size
of the headers: a fixed cost per unit is a *catastrophe* when `windows.h` makes
it 88–94% of a parse, and it is a *gift* when the unit is 75 KB of code in
front of a handful of POSIX headers.

## Requirement 3: the large units are ordinary code

| libuv Release | | AnyPS5 Release | |
| --- | --- | --- | --- |
| `linux.c` 75 KB | 214 ms, ratio 26% | `GuestModuleBuilder.cpp` 24 KB | 2127 ms, ratio 31% |
| `fs.c` 61 KB | 173 ms, 29% | `MacOsImage.cpp` 38 KB | 1416 ms, 36% |
| `core.c` 52 KB | 136 ms, 33% | `GuestImageReader.cpp` 21 KB | 1214 ms, 44% |

**No generated file, no single pathological unit.** The dearest unit in each
tree is hand-written source doing the thing the project exists to do, which is
what Plan 6 asked for: a 287 KB generated file carrying a tenth of a build's
time would have been a fact about one tree rather than about C or C++.

And **C++ is genuinely dearer**: AnyPS5's mean unit costs **529 ms** against
libuv's **74 ms**, seven times as much, on units that are *smaller* — 5.5 KB
median against 6.8 KB. 034 said C++'s dearness is usually codegen dearness;
this is that claim on a real tree.

## 034's one-number test, checked against a measurement for the first time

[034](../034-cpp-front-end/RESULT.md) ended by offering item C a cheap screen:
clang's own front-end share, one number per unit, no replay and no catalogue.
This experiment has both numbers for the same units, so the screen can be
**calibrated** rather than believed:

| | front-end share, time-weighted | ratio measured | the screen is | agree? |
| --- | --- | --- | --- | --- |
| libuv Release | 48.9% | 58.5% | **+9.6** optimistic | both clear |
| libuv Debug | 77.6% | 88.2% | **+10.7** optimistic | both fail |
| AnyPS5 Release | 60.2% | 68.3% | **+8.1** optimistic | both clear |

**It works, and it flatters.** The screen agrees with the measurement on all
three passes, and it is consistently 8 to 11 points below it — the walk, and
starting a process, are what the compiler's own report does not count. So the
usable form of 034's test is:

> A tree whose time-weighted front-end share is under about **66%** will clear
> the 77.1% bar. One above it will not.

Per unit the spread is wide — `version.c` is 88.8% front end and `linux.c`
20.1% in the same tree — which is why the share is weighted by the time each
unit costs, and why a single unit's figure decides nothing.

## What this does not show

- **No derivation was run, only a parse and a walk.** A real derivation also
  publishes. [032](../032-key-from-our-own-parse/RESULT.md) measured that at
  1.2–4.1% of a compile once the compiler is ours, but through the JSON
  pipeline [020](../020-replay-measured/RESULT.md) measured the whole thing at
  **1.92x** a compile. Every figure here is a **lower bound** on `D`, and
  which bound it is near depends on a route that is not in `src/`.
- **No replay, so `R/S` is still libuv's 60/262 from Windows**, and the bar
  stays at 77.1% because this experiment cannot move it. The inequality is not
  decided here — that is item E.
- **AnyPS5 is 69 of its 1254 units.** Eight of its `3rdparty` submodules are
  empty in this checkout, so cmake cannot configure the whole tree; the
  harness fell back to the project's own `ANYPS5_RELINKER_ONLY=ON` and says so
  in its output. It is also a **single-commit** checkout, so it cannot be
  replayed at all and is not a candidate for item C.
- **No link time.** `-flto` moves codegen into the link, where 029 measured
  the ratio rising back to 86% on a median unit.
- **Release here is `-O3`**, because that is what cmake's Release means, and
  029's published rows are `-O2`. The two are adjacent in 029 (74% and 76% on
  the 8 KB unit) and are not the same flag.
- **One machine, and the control says how far off it is.** `linux.c` landed
  **inside** 029's 96–395 ms band; `fs-poll.c` at 57 ms against 59–78, and the
  extraction arm 1.2–1.4x faster than 029's. That is a machine in a slightly
  better state than 029's, where 034's was 1.4x worse.
- **Best of 3, and cells under about 100 ms are inside
  [025](../025-machine-resolution/RESULT.md)'s resolution.** Every claim above
  is a bucket sum or a tree total for that reason. The per-unit rows are
  written to `/tmp/librarian-035/*.rows` for anyone who wants to disagree with
  one.

## A defect the control found, and one the levels found

**The extractor silently refused every unit of both trees** on the first run:
libclang does not infer the AOSP prebuilt's builtin headers from the driver's
path, so every parse failed on `'stddef.h' file not found` and 026's tool
correctly declined to report counts for a unit that did not parse. Nothing was
timed and the harness aborted, which is the behaviour 026 was written to have.
`-resource-dir` is now passed, as 029 passed it.

**034's front-end extraction read the word `end` as a number** at `-O0 -g`,
where `-ftime-report` prints three time columns instead of four and a fixed
field index lands two words to the left. It now takes the last parenthesised
percentage on the row, which is the same quantity in both shapes. 034's own
figures are unaffected — they are all `-O0 -g` and `-O2` cells that printed a
number — but the instrument was wrong for a shape it had not met.

## Run it

```bash
bash experiments/035-where-the-time-is/run.sh
```

Inside WSL, or on any Linux with the AOSP clang prebuilt, `cmake`, `ninja`,
`gcc` for building the extractor, and `python3`. Override `P`, `REPO`,
`REFERENCE`, `OUT`, `N`, `NBIG` or `CLEARS_KB`. `LIMIT=3` times the first
three units of each tree, which is how this harness was checked before it was
trusted with 69 of them, and `FE_ONLY=1` runs 034's screen over rows a
previous pass left.

It holds a run lock, installs nothing, reads the trees and the toolchain
read-only, and writes only under `/tmp` — the sources are staged there first,
because [030](../030-publish-cost/RESULT.md) measured WSL's 9p layer turning
the same work into −9.2% and +23.4%. Every unit is compiled once untimed
before it is timed, and a unit that does not compile, or that the extractor
refuses, is **named and excluded** rather than timed.
