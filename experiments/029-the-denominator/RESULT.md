# Experiment 029 — the ratio against the denominator

Fixture: `https://github.com/libuv/libuv` at `33395d14`, `src/fs-poll.c` (8 KB)
and `src/unix/linux.c` (75 KB)
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158), Ubuntu 24.04.4 under WSL 2
Best of 7 per point, compile and extraction alternating within each round

[Plan 5's verdict](../../docs/VERDICT-5.md) narrowed this project's claim to
*"content identity is worth running where compiling is expensive"* — and that
rested on **one data point read backwards**: 027 made the compile cheaper and
the ratio got worse, so a dearer compile should make it better.

A claim derived that way is exactly what 021's route arithmetic was, and that
is **0 for 4 with three errors in this project's favour**. So it was measured,
with the prediction written into the harness first.

## The prediction held

> Extraction is `-fsyntax-only` plus a walk: it parses, it does not generate
> code. Optimisation should move the **compile** a lot and the **extraction**
> barely at all, so the ratio should fall as `-O` rises.

| | compile | extract |
| --- | --- | --- |
| `fs-poll.c` 8 KB | 59–78 ms (**1.3x**) | 52–62 ms (**1.2x**) |
| `unix/linux.c` 75 KB | 96–395 ms (**4.1x**) | 72–85 ms (**1.2x**) |

Extraction is flat to within 1.2x on both units while the compile moves up to
4.1x. **The ratio moves because the denominator moves**, which is what
VERDICT-5 claimed and what this now measures rather than infers.

## But it sharpens the claim, and not in our favour

| level | `fs-poll.c` 8 KB | `unix/linux.c` 75 KB |
| --- | --- | --- |
| `-O0` | **100%** fails | **85%** fails |
| `-O0 -g` — *the debug build* | **100%** fails | 71% clears |
| `-O1` | 74% clears | 31% clears |
| `-O2` | 74% clears | 25% clears |
| `-O3` | 76% clears | 26% clears |
| `-O2 -g` | 77% — *at the bar* | 22% clears |
| `-O2 -flto` | **86%** fails | 35% clears |

The bar is **77.1%**.

**Three things this says that VERDICT-5 did not.**

**1. At `-O0` identity costs what compiling costs.** On the median unit the
ratio is **100%** — and `-O0 -g`, which is the build a developer runs all day,
is also 100%. The verdict's claim is true but incomplete: a debug build is not
an expensive compile, it is the cheapest one, and it is the commonest.

**2. Unit size matters as much as optimisation.** The 8 KB unit sits at
**74–77%** at every level where it clears — inside the noise of the bar
everywhere. The 75 KB unit is at **21–35%** once any optimisation is on. So the
condition is not "optimisation is on" but **"units are large *and* optimisation
is on"**, and libuv's median unit is 8.7 KB.

**3. LTO fails the median unit, at 86%.** Codegen moves to link time, so the
per-unit compile gets cheaper — 027's denominator effect in a second form, and
the case this experiment flagged in advance as the interesting one.

So the honest refinement:

> **Content identity is worth running where compiling is expensive — and what
> makes a compile expensive is optimisation and unit size, not debug
> information. On a typical unit at `-O0`, which is what a developer builds all
> day, it costs about what compiling costs.**

## What this does not show

- **C++**, where compiles are dearer still and
  [015](../015-cpp/RESULT.md) named template-heavy code as the unknown. That is
  the fixture VERDICT-5 says the next plan needs, and this measures only the
  axis, not that tree.
- **A replay.** No avoided-rebuild figure, so nothing here is a cost verdict
  the way [020](../020-replay-measured/RESULT.md) is. It measures one ratio at
  several denominators.
- **Link time.** `-flto` moves work into the link and this does not measure the
  link, so its 86% understates what an LTO build pays in total — in the
  direction that makes identity look worse at the unit level and possibly
  better across a build.
- **A floor.** Best of 7 per point, alternating, on a machine
  [025](../025-machine-resolution/RESULT.md) measured at 21–129% spread for a
  single build. The large unit's spread across levels (4.1x) is far outside
  that; **the 8 KB unit's 74–77% band is not**, so "it sits at the bar" is the
  strongest claim available there, not "it clears".
- **Two units on one platform**, and the Windows figures are untouched.

## Run it

```bash
bash experiments/029-the-denominator/run.sh
```

Inside WSL, or on any Linux with a clang whose `libclang.so` and `clang-c`
headers are present, plus `gcc`. Override `P`, `SRC`, `EXTRACT_SRC`, `OUT` or
`N`. It holds a run lock, installs nothing, reads the toolchain and libuv
read-only, and writes only under `/tmp`.

The extraction column is the control: the harness prints its spread across
levels, so a reader can see whether extraction really is flat rather than take
the prediction's word for it. A first version measured `-O0` and `-O2 -g`
separately and **neither of those is a build anybody does** — `-O0 -g` was added
after, and it is the row that changed the conclusion.
