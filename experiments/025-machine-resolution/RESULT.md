# Experiment 025 — what difference can this machine actually resolve?

Workload: `librarian build-c --policy compile` over the 49-unit C Collection —
no catalogue touched, so every run is byte-identical work
Toolchain: `clang 21.1.6`, 014's flags exactly
8 logical processors, 4 physical, and the machine in ordinary use: 27 Chrome
processes, 21 ChatGPT, build servers left by 006 and 007, and an Intel thermal
daemon with 15 hours of cumulative CPU

Re-running [014](../014-deferred-derivation/RESULT.md) after a long session did
not reproduce its central claim. Published: a cold deferred build at
**1482 ms (1370–1789)** against a status quo of **1307 ms (1249–1464)** —
overlapping, which is the whole basis for *"not measurably different"*.
Re-measured: **1550 ms (1541–1591)** against **1694 ms (1679–2790)** — +9%, and
the bands disjoint.

The reflex is to decide which run was right. The reflex is wrong: neither run
answers the question it appears to, because neither establishes how much two
runs of **one unchanging configuration** differ here.

## The answer: there is no single floor. It ranged from 21% to 129% in one day

| when | `--jobs` | min / median / max | spread |
| --- | --- | --- | --- |
| morning, 25 runs | 4 | 1276 / 1471 / 1581 ms | **20.7%** |
| evening, 9 rounds | 4 | 3260 / 3990 / 8415 ms | **129.2%** |
| evening, 9 rounds | 1 | 10675 / 12091 / 19380 ms | 72.0% |
| evening, 9 rounds | 2 | 5798 / 6301 / 8491 ms | 42.7% |
| evening, 9 rounds | 8 | 2250 / 3047 / 4143 ms | 62.1% |

**The same configuration, the same harness, the same machine: 20.7% and 129.2%,
hours apart.** The median moved from 1471 ms to 3990 ms — the machine was not
slightly noisier in the evening, it was 2.7x slower and six times less
repeatable.

So the figure this result first published — "the floor is 20.7%" — was itself a
single sample of a quantity that varies as much as the things it was meant to
bound. **The floor is not a constant and this result no longer claims one.**

## What that does and does not reach, and the distinction is per-build

The floor above is measured on **one build of 1.5–4 seconds**. A figure summed
over many builds averages the noise down, and most of this project's
load-bearing numbers are exactly that:

| | | |
| --- | --- | --- |
| [020](../020-replay-measured/RESULT.md) identity costs **4.53x** wall, over **99 commits** | 353% | **summed over 99 builds** — far better protected than any single-build floor |
| [019](../019-libuv-replay/RESULT.md) narrowing the fingerprint, **55% off**, over **24 commits** | 122% | summed over 24 builds |
| 014 a no-change build **6.3x cheaper** | 530% | single build, clears even 129% |
| 014 one implementation file **4.4x** / **2.9x** / **3.5x** cheaper | 190–340% | single build, clears |
| 014 cold deferred **+13%** / **+9%** / **+22%** | 9–22% | **single build, below every floor measured** |
| 014 a comment in the header **+7%** / **+23%** / **−6.5%** | 7–23% | **below** — and it changed sign between runs |
| 014 a declaration added **+10%** / **+23%** / **+7%** | 7–23% | **below** |
| 014 a struct reordering **+25%** / **+35%** / **+22%** | 22–35% | **below the evening floor** |

**Nothing the project's conclusions rest on is affected**, and for a reason
worth stating precisely: 020's 4.53x is a ratio of two totals each summed over
99 builds, which is a fundamentally better-conditioned measurement than
comparing two single builds. The floor here does not bound it.

**Everything in 014's loss column is affected.** Those are single-build
comparisons in the 7–35% range, and the comment-in-header row **changed sign**
between runs — +7%, then +23%, then −6.5%. A quantity that changes sign across
three measurements is not a small effect being measured imprecisely; it is
noise.

## The parallelism hypothesis, raised and withdrawn in one experiment

014 runs at `--jobs 8` and measured a 62.8% floor; this experiment at `--jobs 4`
had measured 20.7%. The obvious explanation is oversubscription — 8 jobs on 4
physical cores.

**Swept sequentially, the numbers supported it**: 64.8%, 80.6%, 54.1%, 116.4% at
1, 2, 4 and 8 jobs, with 8 clearly worst.

**Swept round-robin, the ordering inverted**: 72.0%, 42.7%, **129.2%**, 62.1%.
`--jobs 4` is now the worst and `--jobs 2` the best. There is no trend, and the
hypothesis is withdrawn.

The sequential sweep was measuring thermal drift. The `jobs=1` block alone put
four minutes of sustained load on the machine before `jobs=2` began, and by the
time `jobs=4` ran its median had tripled from the morning's figure.

**014's harness carries a comment warning about precisely this, about precisely
this machine** — *"running one policy entirely after the other measures the
machine warming up as much as the policy… alternating does not remove the
drift, it applies it to both equally"* — and the mistake was made again here,
one experiment after writing a decision entry about lessons not transferring
between harnesses. That is three times in this project: 014's first version,
013's five attempts, and this.

## What this means for the gates

[Gate 2](../../docs/BENCHMARKING.md) requires a distribution rather than a
single number, and 013 and 014 both honour it. It is not enough, and neither is
a one-off floor:

- **A distribution describes the runs it contains.** It does not say what the
  instrument can tell apart. Two bands of three runs can fail to overlap by
  chance when the floor is 60%.
- **A floor measured once is a sample too.** This one varied 6x in a day.

So the companion gate is not "measure the floor once and cite it". It is
**measure the floor in the same run, from the same unchanged configuration, and
report every difference against it** — which 014 now does, and which is why its
floor came out 62.8% on its own run rather than inheriting a stale 20.7%.

## What this does not show

- **A quiet machine**, or any claim about one. Every figure here is this machine
  in ordinary use. A quiet machine would have a lower floor and nothing here
  says how much lower.
- **That the effects below the floor are zero.** "Not measurable here" is not
  "absent". Deferring may well cost 9% on a cold build.
- **A cause for the drift.** The machine throttles — `dptf_helper` is running
  and 008 established this host exposes no thermal zone, so the drift cannot be
  read, only designed around.
- **Anything about the Linux side.** 022, 023 and 024 ran under WSL 2 and their
  floor is unmeasured. 022's figures are ratios within a single run, which is
  the right shape for a noisy machine, but no floor was taken there.
- **A floor for other workloads.** 49 small units. A longer build averages more
  and should do better; a shorter one worse.

## Run it

```bash
bash experiments/025-machine-resolution/run.sh                 # one level
SWEEP="1 2 4 8" RUNS=9 bash experiments/025-machine-resolution/run.sh   # alternating
```

`RUNS` defaults to 25, `JOBS` to 4. `SWEEP` alternates the levels round-robin,
which is the only form that is a comparison. Override `LIBRARIAN`, `CLANG`,
`WORK`, `PYTHON`, `VCTOOLS`, `WINSDK` or `SDKVER`. It holds a run lock, installs
nothing, and writes only under `$WORK`.

It prints what else was running when it started, because a floor is a property
of the machine state it was measured in — which this experiment has now
demonstrated twice, once by accident.
