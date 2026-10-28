# Experiment 007 — gate 2, and principle 9's first number

Toolchain: `dotnet 10.0.401`  |  N = 5 per arm, per workload
Machine Description: `4b84a1069fe3`  |  Host: Windows 11, 4 physical cores, SMT on

Plan 2, items B and C. Every figure this project had produced was a single run.
Each result said so, which was honest — and saying so was doing the work the
measurement should have been doing.

```
######## Library — one project, no citations ########

=== compile (cold shelf each run) ===
  min/med/max 4188.2 / 5554.9 / 6779.7 ms
  spread      46.7% of the median
  phases      identify 0.9  recall 0.1  transfer 11.2  compile 5541.1 ms (median)

=== recognise (warm shelf) ===
  min/med/max 3.7 / 4.2 / 5.2 ms
  spread      36.2% of the median
  phases      identify 0.5  recall 0.3  transfer 3.4  compile 0.0 ms (median)

=== Principle 9 ===
  saved per hit      5550.7 ms, consulting is 1313x cheaper
  cost of a miss     12.2 ms of bookkeeping on a build that recognised nothing
  shelf              13735 bytes over 1 work and 2 objects
  per second saved   2474 bytes
  verdict            PASS

######## App — two projects, App citing Library ########

=== compile (cold shelf each run) ===
  min/med/max 5920.1 / 10159.8 / 19262.4 ms
  spread      131.3% of the median
  phases      identify 1.7  recall 0.1  transfer 26.6  compile 10116.3 ms (median)

=== recognise (warm shelf) ===
  min/med/max 6.3 / 7.0 / 7.6 ms
  spread      19.4% of the median
  phases      identify 0.8  recall 0.5  transfer 5.4  compile 0.0 ms (median)

=== Principle 9 ===
  saved per hit      10152.8 ms, consulting is 1452x cheaper
  cost of a miss     28.4 ms of bookkeeping on a build that recognised nothing
  shelf              27204 bytes over 2 works and 4 objects
  per second saved   2679 bytes
  verdict            PASS
```

## Principle 9 holds, and now there is a number

The third kill criterion is **PASS** for both workloads. Consulting the shelf
costs 4.2 ms against 5554.9 ms to do the work — three orders of magnitude — and
a build that recognises *nothing* pays 12.2 ms for our bookkeeping, which is
0.2% of it. That second figure is the one principle 8 cares about: it is what a
user with a cold catalogue pays for a promise of the status quo, and 0.2% is
close enough to free to defend.

The shelf costs about **13.6 KB per work remembered**, near-identical across
both workloads, and roughly **2.5 KB per second of compile avoided**. That is
not a pass or a fail, it is a price, and a reader can judge it against what a
second of their time is worth.

## The first measurement found a 100x defect in our own code

The run before the one quoted above reported recognition at **427 ms**, of which
`identify` was 421 ms — to walk two small files and hash them.

It was not hashing. `identify` asks for the toolchain's version so it can go in
the identity, and `dotnet --version` is a subprocess costing about 400 ms. It
was being called **twice per project per build**: once to build the identity,
once to record the measurement. On a recognition that was the entire cost.

Cached per process — the toolchain cannot change while we run — recognition went
from 427 ms to **4.2 ms**.

So every recognition figure this project has published was wrong by two orders
of magnitude, and wrong in the unflattering direction. The 254 ms in
[experiment 004](../004-recognition/RESULT.md) and the ~370 ms in
[experiment 006](../006-propagation/RESULT.md) were almost entirely two
subprocess launches. The real cost of recognising a build is single-digit
milliseconds.

This is the second time our own bookkeeping has been the expensive part — the
first was Assessments shelling out to PowerShell per build, which cost 10x. Both
were found by instrumenting rather than by reasoning, and this one was found by
the phase breakdown **in the same commit that added it**. Principle 9 applies to
us before it applies to anyone else, and apparently we need the instrument
pointed at ourselves more than once.

## Where recognition's cost actually is

Item C asked the question and the phases answer it:

| Phase | Library | App |
| --- | --- | --- |
| identify (walk, normalise, hash) | 0.5 ms | 0.8 ms |
| recall (ask the shelf) | 0.3 ms | 0.5 ms |
| transfer (bytes back to disk) | **3.4 ms** | **5.4 ms** |

**Transfer dominates, not hashing.** Four fifths of a recognition is copying
output bytes out of the object store and onto disk. Hashing the inputs is half a
millisecond.

That inverts what the plan expected. Narrowing the input set — the substance
question still open in [OPEN-QUESTIONS.md](../../docs/OPEN-QUESTIONS.md) — would
buy almost nothing in time; it is worth doing for *precision*, so that fewer
things change identity, but not for speed. If recognition is ever too slow, the
thing to change is how outputs get back to the working tree, and the obvious
answers are hard links or reflinks rather than copies.

Worth having found before optimising the wrong half.

## What this does to the earlier results

The **conclusions** of experiments 001 to 006 stand: all of them are comparisons
of hashes, and which hash changed does not depend on how long anything took. Six
of nine ripples still stop at the boundary; 55% of real commits still left the
interface byte-identical.

Every **timing** figure in them is superseded by this one. They are single runs,
and two of them were measuring a subprocess.

## The honest limit of this run

```
  cpu.cur_freq_khz           unreadable
  cpu.governor               unreadable
  thermal.max_millicelsius   unreadable
```

Gate 2 requires the governor and thermal state recorded at both ends of every
run. This host exposes neither, so the harness records that it could not read
them — and the consequence is real: **the spread cannot be attributed.**

And the spread is the finding. The compile arm ran at **46.7%** of its median on
one workload and **131.3%** on the other, with a single run reaching 19.3
seconds against a 5.9-second minimum. Across the two runs of this experiment the
App compile median itself moved from 8.4 s to 10.2 s. A single-run compile
figure on this host is worth very little, and this project has been quoting them
since experiment 001.

The recognise arm is tight by comparison — 19% to 36% of a 4–7 ms median, which
is ±1 ms and near the floor of what the harness can resolve. That is also why
everything is now measured in microseconds: at an 8 ms median, whole-millisecond
resolution quantises a figure to within 12% of itself, and the reported spread
would be the clock's rather than the machine's.

So **gate 2 is satisfied in form and not in substance.** The distributions are
real, the discard mechanism works and nothing is dropped silently — but until
this harness runs somewhere the governor and thermal zone are readable, a wide
spread cannot be told from a throttled machine. That is an argument for running
it on Linux and on a handset, and it is the first time the on-device thesis has
had a reason that is not aspirational.

## What this does not show

- **One host, one toolchain.** Windows and .NET 10. Nothing here says the
  overhead is this small anywhere else, and the compile variance is plainly
  host-specific.
- **N = 5.** Enough to expose a 131% spread; not enough to characterise its
  shape.
- **No energy, no peak memory.** Gate 3's cost axis lists both and neither is
  measured. Wall time is the only dimension here.
- **Small workloads.** 13.6 KB per work on a two-file project says little about
  what the shelf costs on a real tree, which is what
  [item G](../../docs/PLAN-2.md) is for.
