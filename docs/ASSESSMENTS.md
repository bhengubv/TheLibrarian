# Assessments

Inventory every hardware resource on a device, then determine for each one
whether its limit is physical or imposed.

Output is the **Description**: the measured truth about the machine, consumed by
every layer above.

## Inventory first, hunt second

The module is an inventory, not a hunt. Every compute unit, accelerator, codec,
memory domain and clock domain is listed first. Then one question is asked of
each: **physical or imposed?**

Hunting finds what you were already looking for. An inventory finds the unit
nobody remembered was there — which, on a de-Googled image with no wired driver
path, is the likely finding.

## The taxonomy

The distinction is built into the module, not left to judgment at the time.

### Imposed — dishonest, and lifting them is not abuse

A limit that exists to protect a price tier or a product boundary is a lie told
in firmware about what you bought. Removing it takes nothing from anyone.

- **Price-tier segmentation.** The capability is present in the silicon and
  disabled in firmware so that a more expensive part can be sold. The
  half-precision and brain-float caps on consumer graphics parts are the clean
  example: present in the silicon, switched off for five years, lifted without
  touching the hardware.
- **Access walls.** A unit that works but is reachable only through a vendor
  software stack, often behind signing. Nothing is throttled; you simply are not
  given the door.
- **Unwired units.** An accelerator physically present and completely idle
  because no driver path was ever built. Not throttled, not gated — forgotten.
  Worse than a cap, because it is 100% of a unit rather than half of one. This
  is the one the module can now catch by itself: where the platform enumerates
  an inference unit *and* reports it unreachable, the whole unit is idle and a
  driver path is the lever, so the row is imposed and says so.
- **Conservative defaults.** A governor or power policy set low by a build
  rather than by the hardware's actual envelope.

### Physical — honest, and respected

- **Thermal and power protection.** The limit that stops the device cooking.
  Never lifted. A device destroyed by us is not a finding.
- **Binning.** Units fused off because they failed test. The capability is
  genuinely absent.
- **Memory bandwidth.** Not a policy. The firmware unlocks referenced above
  moved compute and moved bandwidth not at all, which is exactly why some
  workloads gained 36% and others gained nothing.
- **Physical topology.** Core counts, cache sizes, interconnect width.

### Misdeclared — the number is wrong, and nothing is throttled

A third case, found on the first laptop this module was pointed at and absent
from the taxonomy until then. The hardware is not capped and no policy is
holding it back: **the platform simply states the wrong figure**, and every
layer above believes it.

A Dell Latitude 3520 reports its processor's maximum clock as **1690 MHz**
through SMBIOS and again in the registry, and names the part in that same
registry key as an **i7-1165G7 @ 2.80GHz**. One platform, one key, two numbers,
40% apart. Nothing is unlocked by noticing — the clock was always whatever it
was. What was wrong was the description, and a compiler is a target description
plus a cost model.

It is a category of its own rather than a kind of imposed limit, because the
remedy is different and so is the audience:

- An **imposed** limit is a proposal. Something is held back and there is a
  lever, so the module lists it for lifting.
- A **misdeclared** figure is a retraction. There is no lever and nothing to
  lift; the number is simply not to be believed, and everything that consumed
  it has to be told. Handing it to a scheduler as a proposal would have the
  scheduler act on a figure rather than disbelieve it.

Two of the platform's own declarations disagreeing is provable without a cycle
counter, which is why the check compares them rather than measuring a clock.
The real frequency needs MSR access. Catching that the number on offer is not
the part's needs only two reads and the willingness to distrust both.

**And then it is measured.** Two declarations disagreeing says distrust both;
it does not say which is wrong. Where the platform publishes a performance
counter against its own nominal clock, it does. On the Latitude that counter
reads **130–151%** of the 1690 MHz the platform calls its maximum, so the
cores are measurably running above the figure — the low number is the wrong
one and nothing is being held back.

The ratio is established. **The absolute clock is not**, because the
percentage is relative to the same unverified nominal, and printing "2383 MHz"
out of 141% of 1690 would be inventing a measurement from two numbers neither
of which is trusted. The report says that in the row.

The frequency counter beside it is worth naming as the third contradiction: it
reported 1690, 1627 and 1565 across samples and never once went above the
declared maximum, while the performance counter said the cores were 38% past
it. Anything on that machine reading a current clock sees a figure the cores
are measurably above.

Reading the counter costs four seconds, so **it is only read where the two
declarations already disagree.** A machine whose platform tells a consistent
story does not pay for the confirmation.

## Method

The approach that worked on the graphics unlock, generalised:

1. **Enumerate** what the device says it has.
2. **Measure** what each unit actually does, by running work on it — not by
   reading a declaration.
3. **Compare** against the same silicon in its unrestricted form where such a
   comparison exists: a professional-tier part on the same die, a vendor
   reference figure, or the unit's own theoretical rate from its topology.
4. **Separate** a gap that reflects a cap from a gap that reflects thermals,
   bandwidth or binning. A measurement taken while throttling is not evidence of
   a cap.
5. **Classify** against the taxonomy above and record the reasoning, not just
   the verdict. Where a gap is measured and its cause is not established, the
   cause is recorded as unmeasured rather than guessed — a drive advertising
   gen 4 on a link trained at gen 3 is a measured fact, and whether the port
   is gen 3 in silicon or held there by firmware decides physical against
   imposed. Guessing would put a proposal in front of somebody with no lever
   to pull.
6. **Report.** The module proposes lifting only imposed limits, and reports
   physical ones as context.

## Safety rules

- The module never lifts a thermal or power protection, under any flag.
- Any lift is reversible and is recorded in the [Marginalia](ARCHITECTURE.md) so
  that measurements taken before and after are never mixed.
- An unlock is proved on a device we can afford to lose before it touches one we
  cannot. The control device is never modified — its refusal is the finding.
- A measurement taken during an unlock is tagged with the unlock, because a
  result produced on an uncapped machine is not a valid result for a capped one.

## Enumeration is not measurement

Step 2 says measure by running work, and some units cannot be reached. There is
no dispatch path to a graphics unit in this tool — no queue, no kernel to
submit — so the graphics rows are an inventory and `gpu.compute` stays
**unmeasured with the reason attached**. The same holds for an inference unit
that is present and driven.

Absence is the same problem pointing the other way. Where nothing enumerates as
an inference unit, the row records *that nothing was enumerated* — not that the
machine has none. A unit hidden by firmware and a unit that was never fitted
are indistinguishable from the operating system, and the part's own datasheet
is the next place to look rather than this row.

That row is load-bearing. An enumeration that passes itself off as a
measurement is exactly how a machine ends up described by its datasheet again,
which is the thing this module exists to prevent. A long list of correctly
named hardware is not a measured machine, and the report has to say so where
somebody reading it will see it.

## Measuring has to be cheap enough to be run

A tool that charges a minute to say what a machine is does not get run, and an
inventory nobody runs is worth nothing. The first version of the platform
probe took about **fifty seconds**. Every source in it was then timed rather
than reasoned about, and three were replaced by something measured to be
faster for the same answer:

| source | was | now |
| --- | --- | --- |
| CPU model, clock and core count | `Win32_Processor`, 9.3 s | the registry and the kernel's topology API, free |
| drive model and bus | `Get-PhysicalDisk`, 18.4 s | `Win32_DiskDrive`, 0.4 s |
| PCIe link speed and width | `Get-PnpDevice` + `Get-PnpDeviceProperty`, 20.6 s | `Win32_PnPEntity`'s own CIM method, 2.3 s |

**Eight seconds, from about a hundred and seventy on a loaded machine** — and
the description's identity is byte-identical before and after, which is the
proof that what changed was the cost and not the machine.

The link speeds are the instructive one. The data was never expensive; the
PowerShell module wrapping it was. The same values come back through plain
CIM, named rather than numbered.

Two things were left exactly as they were, because measuring said so.
`Get-Service` takes 0.8 s and the obvious replacement for it took 7.1 s, nine
times worse. And the registry turned out not to persist the PCIe link
properties at all — which was checked before it was believed, and is the only
reason the CIM route was looked for.

## What is charged below our own code

The filesystem rows report a stat at **40–50 microseconds** on a local NVMe
drive, where a local disk should answer in single digits. The obvious
suspicion was ours to fix: `Path::is_file()` opens a file handle on Windows,
and every filesystem filter driver on the machine sits on the open path, so a
call that only reads attributes should have been far cheaper.

It was measured and it is not. `GetFileAttributesW`, which opens nothing, came
back at **49 µs against 51 µs** for an existing file and was *slower* for a
missing one. The cost is charged below both calls, by a filter driver or the
volume, and no choice of call in our source avoids it.

That is a finding, and it is also the end of what this module may do about it.
The lever is a real-time scanning exclusion or a volume that does its scanning
asynchronously — both of them settings on somebody's machine, which this
module reports and never changes.

## A measurement the tool spoiled itself

Step 4 says a measurement taken while throttling is not evidence of a cap. The
first version of the sustained-rate row obeyed that and was still wrong,
because of what sat in front of it: reading the platform launches a shell, that
shell did over a minute of real work, and the core measurement ran immediately
afterwards on a machine the tool had just loaded and heated.

It returned **172%** — the closing window faster than the opening one — and
classified the machine `unrestricted`. A machine pulling itself back cannot
finish faster than it started, so that figure was not a clean bill of health;
it was a measurement whose control conditions were never met, reported as a
pass.

Two things came out of it, and both are in the module:

- **The measurement runs before anything that makes the machine busy.** The
  tool is part of the machine while it is running.
- **A ratio above 100% is a failed test, not a pass.** It reports as
  unmeasured, with the reason. No measurement is a wrong test, and a wrong
  test has no verdict to give.

## The description version

The canonical form carries its own version, and adding a resource moves it. A
description that omits a resource is not a smaller version of one that includes
it — it is a different claim about what the machine is.

- **v2** — CPU topology, caches, memory, memory bandwidth, filesystem,
  platform. No graphics unit, no display, no link speeds, no
  declared-against-measured check.
- **v3** — adds the graphics unit, the panel, link speeds against the
  capability of what is on them, the memory ceiling and clock, a vendor power
  policy agent, the measured core rate and its decay, and the misdeclaration
  check.
- **v4** — adds the cache hierarchy and the sharing that goes with it on
  platforms with no sysfs, and a named verdict on the inference unit in place
  of an unread row. **Every machine identity moved on purpose at v3 and again
  here**: a catalogue recorded against a machine with no known cache
  hierarchy must not answer for one with a known hierarchy.

Where the cache hierarchy comes from is itself a decision. WMI was the obvious
source and is the wrong one: its sizes are widely wrong, it publishes no L1 at
all, and — the part that settles it — **it cannot say which cores share which
cache**, which is the only question the row exists to answer. Eight cores
sharing one 12 MB cache is a different machine from eight cores with 12 MB
each, and a scheduler told the total without the sharing has been told
nothing. The figures come from where the operating system itself gets them,
and every field is range-checked before it is believed, because a wrong cache
fact would be inherited by every identity in the catalogue.

## Why this runs before anything else

A compiler is a target description plus a cost model. Both come from here. Build
on an unaudited device and every optimisation above is tuned against a machine
that does not exist, and profile-guided work bakes the cap permanently into the
artifact.

The ordering can overlap in implementation, but the *measurement* cannot: a
compiler change cannot be validated on a capped machine, because the control is
then the wrong floor.
