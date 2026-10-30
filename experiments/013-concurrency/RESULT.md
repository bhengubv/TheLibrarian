# Experiment 013 — does any of this survive a parallel build?

Toolchain: `clang 21.1.6`  |  Fixture: the `large` Collection, 49 units
Machine: 11th Gen Intel i7-1165G7 — **4 physical cores, 8 logical**
5 runs per point, median reported, with a band

Plan 3 item B, placed before the fix rather than after it.

Every figure this project had produced was measured one unit or one project at a
time. Nobody builds that way. The question is not whether a parallel build is
faster — it is whether **extraction and compiling speed up by the same factor**,
because the cold tax is their ratio, and a tax that only looks a certain size
serially is not a finding.

**Answer: parallelism changes nothing about the ratio, and Plan 3's premise
holds.**

> **The bands widen under load, and that cuts at the conclusion too.
> 2026-10-31.** Re-run after hours of continuous work, the cold tax bands came
> back **92-119%, 81-112%, 81-219%, 78-117%, 44-215%** against the 83-106%
> below.
>
> Every band still overlaps, which is what this result reads as "extraction
> parallelises exactly as well as compiling". **But an overlapping band is a
> null result, and a null result from a wide instrument is not a finding of
> equality - it is an absence of resolution.** With bands 100 points wide, a
> genuine difference of 50% between two job counts would also show as
> overlapping. So the honest statement is **not distinguishable from flat on
> this machine**, which is weaker than flat and is all the data support.
>
> What does survive unchanged is the direction and the mechanism: extraction and
> compiling both speed up with jobs and both saturate where the machine runs out
> of threads. That is a shape, not a ratio, and a wide instrument still sees it.
>
> [025](../025-machine-resolution/RESULT.md) measured the floor behind this and
> found it is not a constant - 21% to 129% in one day.

## The sweep

```
   JOBS    COMPILE     SYNTAX    EXTRACT      WARM  COLD TAX  WARM TAX   SPREAD
      1  3069.7 ms  2510.1 ms  2755.1 ms    3.8 ms       90%     0.12%       8%
        cold tax band 83%-97%
      2  1749.1 ms  1545.9 ms  1689.7 ms    2.7 ms       97%     0.15%       9%
        cold tax band 89%-106%
      4  1359.8 ms  1142.5 ms  1292.5 ms    2.5 ms       95%     0.19%      12%
        cold tax band 90%-104%
      8  1240.0 ms  1039.4 ms  1122.8 ms    2.6 ms       91%     0.21%      18%
        cold tax band 84%-111%
     16  1213.7 ms  1014.8 ms  1145.5 ms    3.1 ms       94%     0.25%      22%
        cold tax band 84%-120%

  cold tax, across every level of parallelism: 83% to 120%
  worst within-point spread: 22%
  every band overlaps at 90%-97%
  PREMISE HOLDS. The best case at any parallelism is 83%, against the 25% that
  principle 9's verdict allows for a build recognising nothing.
```

**Extraction parallelises exactly as well as compiling.** From 1 job to 8:
compile 3069.7 → 1240.0 ms, extraction 2755.1 → 1122.8 ms. Both 2.5x, which is
what 4 physical cores give, and the ratio between them is flat at 90–97% the
whole way. There was a real possibility it would not be: extraction reads and
parses megabytes of JSON per unit that includes a system header, which is our
work on our thread rather than a compiler process, and it could have scaled
differently. It does not.

**Both saturate at 8 and stop.** 16 jobs buys 26 ms over 8 on a machine with 8
logical processors, as expected.

## The warm consult holds, which was the thing most at risk

A steady-state consult is a file hash and a directory read, and several hundred
of those against one catalogue is a regime the fingerprint index had never been
in. If it had degraded, the 0.2% figure in
[experiment 011](../011-when-to-derive/RESULT.md) would have been an artifact of
measuring one at a time — and principle 9's pass for C would have gone with it.

It holds: **0.12% to 0.25% of a compile at every level.** The wall time even
improves, 3.8 → 2.6 ms at 8 jobs.

There is mild contention, and it is worth naming rather than rounding away: the
warm tax roughly doubles from 1 job to 16, and the wall time at 16 jobs (3.1 ms)
is worse than at 8 (2.6 ms). So the index does start to contend past the
machine's thread count. At these magnitudes it does not matter, and the honest
form is that it is visible rather than absent.

## What this does not change, and what it does

**Nothing in Plans 1 and 2 is withdrawn.** Two reasons, and they are different:

- [Experiment 012](../012-real-history-with-dependents/RESULT.md)'s 28% is a
  count of project-builds. Counts do not change with parallelism — a build
  avoided is avoided whether you run one at a time or sixteen. That claim was
  parallelism-invariant and still is.
- [Experiment 011](../011-when-to-derive/RESULT.md)'s ratios survive directly,
  measured here at every level.

**What does change is how the wall times should be read.** Every duration in
008 through 012 is a serial figure on this host. A real build of this fixture
takes 1240 ms rather than 3069. The ratios transfer; the seconds do not, and
nothing in those results should be quoted as what a build costs.

## The measurement was harder than the result

This experiment was run five times and the first four could not be reported.

| Attempt | Cold-tax medians, 1/2/4/8/16 jobs | Worst spread |
| --- | --- | --- |
| 1, three runs per point | 91 / 115 / 90 / 129 / 109 | not measured |
| 2, five runs per point | 67 / 87 / 78 / 95 / 73 | 47% |
| 3 | 66 / 89 / 123 / 113 / 66 | **127%** |
| 4 | 86 / 76 / 105 / 83 / 89 | 38% |
| 5, reported above | 90 / 97 / 95 / 91 / 94 | 22% |

The medians were not reproducible between whole runs of the experiment, and
attempt 3 had a point that varied by 127% across its own five runs. I came close
to reading a trend off attempt 1 — the numbers rise to 129% at 8 jobs and fall
again, which looks like a story about saturation and is noise.

Three things were added because of that, and they are the durable part of this
experiment:

- **A band per point**, from the worst case of each arm, so a reader can see
  whether two rows differ at all. In the reported run every band overlaps at
  90–97%, which is the actual finding; the medians wandering between 90 and 97
  mean nothing.
- **A stability guard.** If any point's spread exceeds 50%, the harness reports
  **no measurement** of how parallelism affects the tax rather than a trend.
  This matters because the alternative is choosing between runs, and the guard
  is what makes the choice principled rather than aesthetic.

  Of the four attempts that produced bands, **three pass the guard — 2, 4 and
  5 — and all three conclude that every band overlaps** (at 79–82%, 82–94% and
  90–97% respectively). Only attempt 3, with its 127% point, is refused. So the
  *conclusion* is reproducible across every readable attempt even though the
  medians are not, which is the distinction the bands exist to draw.
- **The spread is read from the last field, not a counted column.** Attempt 4's
  guard printed 8% when the table said 38%, because counting columns across a
  row mixing `"3069.7 ms"` pairs with bare percentages landed on the warm time.
  The guard was reading the wrong number entirely, and it is the fourth defect
  in this project found by a figure that looked slightly wrong rather than by a
  failure.

The confound I can name: attempts 1 to 3 ran while this machine was doing other
work of mine — a 30-commit replay, cargo builds. Attempt 5 ran quiet. **A
four-core laptop under load cannot measure a 10% difference in a ratio**, and
the guard is what keeps that from becoming a published trend.

## What this does not show

- **A real build.** `COMPILE` is 49 compiles. A build also links, generates,
  copies and tests, and the shape of its parallelism is not a flat batch of
  identical work.
- **Scale beyond the machine.** 49 units on 8 logical processors. A tree with
  thousands of units and a build farm is a different regime, and the saturation
  visible here at 8 says nothing about it.
- **Several processes rather than several threads.** The threads are the
  librarian's own, inside one process. A real build may run several librarians,
  and then the catalogue is shared between processes rather than threads — which
  the index has never been tested under. `write_once` stages and renames for
  exactly this reason, and that is a design intention rather than a measurement.
- **More than four physical cores.** The one machine, again.
- **Whether the ratio holds for a unit of ordinary size.** These are five-line
  translation units, as everywhere else in the C line.

## Run it

```bash
bash experiments/013-concurrency/run.sh
```

`RUNS=5` by default. Needs `cargo build --release`, `clang`, an MSVC toolset and
a Windows SDK. Run it on a quiet machine — on a loaded one it will tell you it
cannot measure, which is the correct answer rather than a failure.
