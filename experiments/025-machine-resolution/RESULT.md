# Experiment 025 — what difference can this machine actually resolve?

Workload: `librarian build-c --policy compile` over the 49-unit C Collection —
no catalogue touched, so every run is byte-identical work
Toolchain: `clang 21.1.6`, 014's flags exactly
25 runs, 8 logical processors, and the machine in ordinary use: 27 Chrome
processes, 21 ChatGPT, 7 `dotnet`, 1 `VBCSCompiler`

Re-running [014](../014-deferred-derivation/RESULT.md) after a long session did
not reproduce its central claim. Published: a cold deferred build at
**1482 ms (1370–1789)** against a status quo of **1307 ms (1249–1464)** —
overlapping, which is the whole basis for *"not measurably different"*.
Re-measured: **1550 ms (1541–1591)** against **1694 ms (1679–2790)** — +9%, and
the bands disjoint.

The reflex is to decide which run was right. The reflex is wrong, and this
experiment exists because neither run answers the question it appears to.

## The answer: 20.7%, so the question was never measurable here

| | |
| --- | --- |
| runs | 25 |
| min / median / max | **1276 / 1471 / 1581 ms** |
| spread | **20.7% of the median** |
| worst pair | **1.24x apart** |

**One unchanging configuration varies by 21% on this machine.** So:

- 014's published cold result, **+13% with overlapping bands** — inside the floor.
- Today's re-measurement, **+9% with disjoint bands** — inside the floor.
- **Neither establishes whether deferring costs anything on a cold build.**

The two runs do not disagree. They are two samples from a distribution wider
than the effect either was trying to see, and three runs apiece cannot tell
them apart. 014's *wording* — "not measurably different" — turns out to be
exactly right, for a reason it did not give: not that the policies are equal,
but that this instrument cannot resolve them.

**An independent corroboration arrived the same day.**
[007](../007-variance/RESULT.md) is this project's variance experiment, and its
own re-run reported a **22.9% spread** on its C# workload — a different
language, a different toolchain, the same machine, and the same floor.

## What this does and does not reach

The floor is 21%, so a published figure is measurable here only if it clears
that. Sorting them:

| | | |
| --- | --- | --- |
| [020](../020-replay-measured/RESULT.md) identity costs **4.53x** wall, **4.89x** processor | 353% | **well clear** |
| [019](../019-libuv-replay/RESULT.md) narrowing the fingerprint, **55% off** a replay | 55% | **clear** |
| 014 a no-change build **6.3x cheaper** | 530% | **clear** |
| 014 one implementation file **4.4x cheaper** (2.9x today) | 190–340% | **clear** |
| 014 eager cold build **2.07x** (2.4x today) | 107–140% | **clear** |
| [021](../021-derivation-phases/RESULT.md)/[022](../022-linux-derivation/RESULT.md) derivation ratios, 0.90–4.45x | 90–345% | **clear** |
| 014 a struct reordering **+25% worse** | 25% | **marginal** |
| 014 a declaration added **+10%**, stated as bands overlapping | 10% | **below** |
| 014 a comment in the header **+7% worse** | 7% | **below** |
| 014 cold deferred **+13%** / **+9%** | 9–13% | **below** |

**Nothing load-bearing is affected.** Plan 4's FAIL is 4.53x — twenty times the
floor. Every figure the project's conclusions rest on clears it by a wide
margin.

**What is affected is the bottom of one range.** CONCEPT and
[VERDICT-3](../../docs/VERDICT-3.md) both describe editing a shared header as
"7–25% worse". The 7% and 10% ends of that are below this machine's resolution;
only the 25% is even marginally above. VERDICT-3 already says "bands overlap"
for the +10% row, which was the right call made for the right reason. The +7%
row is stated as "worse" without that caveat, and should not be.

And the direction of the correction is worth noting: it makes the
**Collection's** loss figures weaker and leaves the **real tree's** untouched.
The marginal numbers were always the ones measured on 200-byte units.

## Why gate 2 did not catch this

[Gate 2](../../docs/BENCHMARKING.md) requires a distribution rather than a
single number, and 013 and 014 both honour it — every figure above ships with a
band.

**A distribution describes the runs it contains. It does not say what the
instrument can tell apart.** Two bands of three runs each can fail to overlap
by chance when the floor is 21%, and reporting both bands reveals nothing about
that: the reader sees two intervals that do not touch and concludes a
difference. Today's 014 run is exactly that shape — compile came out unusually
tight at 1541–1591 while deferred came out wide at 1679–2790, and three runs
cannot distinguish a real 9% from a tight sample next to a loose one.

So gate 2 needs a companion, and it is cheap: **before claiming a difference,
measure the spread of the unchanged configuration and check the difference
exceeds it.** That is one extra block in a harness and it is now in
BENCHMARKING.

## What this does not show

- **A quiet machine.** The load listed above was present throughout — Chrome,
  ChatGPT, build servers left by 006 and 007, and an Intel thermal daemon with
  15 hours of cumulative CPU on a machine that throttles. **This is the floor of
  this machine in ordinary use**, which is the only floor that matters for
  figures measured on it, and it is not a hardware limit. A quiet machine would
  have a lower one, and no figure here says how much lower.
- **That the effects below the floor are zero.** "Not measurable here" is not
  "absent". Deferring may well cost 9% on a cold build; this machine cannot say.
- **Anything about the Linux side.** 022, 023 and 024 ran under WSL 2 with its
  own scheduler, and their floor is unmeasured. 022's figures are ratios within
  one run, which is the right shape for a noisy machine, but no floor was taken.
- **A per-workload floor.** One workload, 49 small units at `--jobs 4`. A longer
  build averages over noise and should have a tighter floor; a shorter one
  worse.
- **25 runs is not a distribution of distributions.** The spread of the spread
  is unmeasured.

## Run it

```bash
bash experiments/025-machine-resolution/run.sh
```

`RUNS` defaults to 25. Override `LIBRARIAN`, `CLANG`, `WORK`, `PYTHON`,
`VCTOOLS`, `WINSDK` or `SDKVER`. It holds a run lock, installs nothing, and
writes only under `$WORK`.

It also prints what else was running when it started, because a floor is a
property of the machine state it was measured in and saying so is the
difference between a caveat and a footnote.
