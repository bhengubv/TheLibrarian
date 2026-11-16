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
  touching the hardware. Where there is a dispatch path, this module now
  measures that precision rather than citing it —
  [see what it found](#the-precisions-a-model-actually-runs-in).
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
   to pull. And where a declaration cannot settle a cause, a transfer can
   sometimes settle whether the cause matters — which is what
   [the storage row](#the-storage-path-measured-by-transfer) does to that very
   example.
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

Step 2 says measure by running work, and for a long time one unit could not be
reached: there was no dispatch path to a graphics unit in this tool — no queue,
no kernel to submit — so the graphics rows were an inventory and `gpu.compute`
stayed **unmeasured with the reason attached**. There is a dispatch path now,
and what it found is below. An inference unit that is present and driven is
still in the old position, and its row still says so.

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

## The graphics unit, measured

`src/gpu.rs` loads an OpenCL runtime if the machine has one, builds a kernel of
eight independent fused-multiply-add chains, runs it and times it. On the machine
this was written for it measures **1.10–1.34 TFLOP/s** of single-precision
arithmetic across a dozen runs, against the device's own declarations of 96
compute units at 1300 MHz. The low end of that is a busy machine, not a
different unit.

**No percentage of peak is reported, and that is deliberate.** A fraction needs
the architecture's floating-point lanes per compute unit, and nothing here
measures it. What the row does instead is show the arithmetic: the measured rate
works out at about **4.4 to 5.4 fused multiply-adds per declared compute unit
per declared megahertz**, the two declarations are named as declarations, and the
verdict is left to somebody holding a datasheet. Inventing the constant would be
the same sin as believing the firmware's 1690 MHz.

### Three ways a measurement like this lies

**The compiler deletes the work.** An arithmetic loop whose result nobody
inspects is one an optimiser may remove, and a benchmark of nothing reports a
spectacular rate. `black_box` and `inline(never)` guard the CPU rows; neither
exists on a device compiler we do not control. So the kernel runs at **two loop
lengths and the rate comes from the difference** — if the extra work added no
time, the extra work was not done, and the reading is withheld. On this machine
doubling the loop adds 108–111% of the time, so the work is being done. That
check is this module's `black_box`.

**Fixed overhead is counted as work.** Queueing, launching and waiting cost the
same whatever the kernel does, and on a short dispatch that is most of the
elapsed time. Taking the rate from the difference cancels it, because both runs
paid it once.

**The wrong device answers.** This machine enumerates *two* OpenCL platforms for
one piece of silicon: the vendor's runtime, declaring 96 units at 1300 MHz, and a
Direct3D translation layer, declaring **one unit at 12 MHz** for the same chip.
Picking the first device enumerated would have been a coin toss between a
measurement and a translation layer. Every device gets a timed probe and the
fastest is measured properly — chosen by measurement, which is the only tie-break
this project trusts. A near tie is broken by name rather than by chance, because
the choice must not vary between two assessments of one machine.

### The precisions a model actually runs in

Single precision is the figure every datasheet quotes and very nearly the figure
nothing runs. A model's weights are half-precision or eight-bit, so two more
kernels were written, and all three rows count two operations per fused
multiply-add the way a vendor counts them — which is the only reason they are
comparable at all.

| row | measured here | against single precision |
| --- | --- | --- |
| `gpu.fma_flops_per_s` | 1102–1306 GFLOP/s | — |
| `gpu.half_flops_per_s` | 920–1004 G ops/s | **0.77–0.84×** |
| `gpu.int8_ops_per_s` | 4247–5116 G ops/s | **3.6–3.9×** |

**The ratios are steadier than the figures they come from**, and that is the
column to read. The absolutes move by a sixth across those runs — the lowest of
them is the assessment whose processor control failed at 177%, a machine busy
enough to change under its own measurement — while the two ratios move by a
twelfth, because a disturbed machine slows all three precisions at once and a
ratio of two readings from one run divides the disturbance out. Every figure
above is a reading that passed its own two-length control; none is a refused one.

The eight-bit kernel is `dot_acc_sat` on a `char4` pair — the primitive every
vendor calls DP4A, and the reason an eight-bit model is faster than a sixteen-bit
one by more than its memory saving. It is deliberately not named FLOP/s, because
those are not floating-point operations and the name would make the figure look
comparable in a way it is not. `gpu.fp64` reads `absent`: the device does not
advertise `cl_khr_fp64`, so it has no double precision to measure — a capability
the silicon lacks, not a measurement this module skipped.

**Half precision measuring below single is the interesting row, and no verdict is
drawn from it.** The taxonomy above names the half-precision cap on consumer
graphics parts as the clean example of a price-tier limit, and this is the first
machine where this module can measure that precision at all. It is slower here
than single. At least three things produce that same reading — a part with no
separate half pipeline, which converts to single and back; a cap of exactly the
kind the taxonomy describes; and a kernel of the wrong shape for this
architecture — and nothing here separates them. So the figure is reported and the
cause is not guessed, for the reason step 5 of the method gives.

That is not a theoretical worry, because the first version of the kernel *was* the
wrong shape and said so in the numbers. Eight `half8` accumulators is 128 bytes
of live vector register per work item, and it measured **173 billion** operations
a second against **735 billion** for four accumulators — four times slower for
twice the nominal parallelism, which is the signature of a register file spilling
to memory. Both widths are run now and the faster is reported, because peak
throughput is the maximum over sensible configurations and measuring one
configuration measures the configuration.

### What the unit can read, which is the ceiling on a token

An arithmetic rate says what a unit could do if the data were already in its
registers. Producing one token reads every weight in a model once, so the figure
that decides how fast that goes is bandwidth and not arithmetic.

`gpu.read_gb_s` streams a 256 MB buffer past every cache on the unit at two pass
counts and takes the difference, so launch cost cancels. It reads **43.4–50.8
GB/s**. Set beside the TFLOP/s above, that is the constraint and the arithmetic
is not. Generating a token reads every weight once, so a model of N gigabytes
cannot be read more than about 43/N to 50/N times a second however fast the unit
multiplies: a 2 GB model has a ceiling near **22 to 25 tokens a second** on this
unit, before a single multiply is counted.

This unit has no private memory, which makes the row the system's own bus being
measured, shared with the cores. So it gets the same falsifier the processor's
bandwidth row gets, and for a better reason: it is reading the very modules whose
rated speed sets the ceiling. **It read 54.1 GB/s against a 51.2 ceiling before
that check was there** — which is not a fast unit but part of the buffer being
served from a cache.

### Two thresholds that were wrong, and how the module found out

The decay row started as a call to the CPU's `sustained_class`, whose rule is
that a closing window faster than its opening one proves no measurement
happened. On a processor that is right — a part pulling itself back cannot finish
faster than it started. **On a graphics unit it is wrong.** A unit at rest sits in
a low power state and ramps up when work arrives, so three consecutive runs
reported 103%, 104% and 105% against that classifier's limit of 105. The unit is
now warmed before the opening reading, so both ends measure a working device, and
the graphics rows have their own classifier that names a ramp instead of calling
it a lie.

The lower edge was wrong for the same reason in the other direction. Four
assessments gave 101%, 100%, 105% and 95% for the same work, so a `decays`
threshold at 95 would have reported thermal protection on one run in four from
nothing but scatter. The line is at 90, which is outside the measurement's own
spread — and a real shortfall is `Physical` and respected, because a unit sharing
its power budget with the cores is physics and not a price tier.

### Why none of it is in the identity

`gpu.compute` was a fact for about an hour. It survived one test run and failed
the next: under the load of the rest of the suite one assessment's dispatch was
refused by a busy device and the next one's succeeded, so the row moved between
`?` and `96 units` and **the machine identity moved with it**. In a real
catalogue that means every unit misses because the graphics driver was briefly
busy.

The precedent was already in the module two functions away. `storage.link` is a
reading because a link can downshift between assessments; `display.mode` is one
for the same reason. **A row whose value can legitimately differ between two
assessments of one machine belongs in the report, not in the identity** — and a
dispatch a loaded machine may refuse is such a row. The deeper reason is the
module's own: an identity is over what can change an *output*, and nothing here
compiles anything on the graphics unit, so its throughput changes no byte of any
artifact. If a route through it is ever built, that route joins the work's key the
way `libclang`'s does.

So the canonical form carries `gpu.model` and `gpu.dedicated_mb`, which come from
enumeration and do not flicker. **Which** graphics unit is fitted is a fact about
the machine. What it managed this afternoon is not. The dispatch row leaving is
what moved the canonical form to `librarian-description-v5`.

## Making the two units comparable

The obvious thing to do with a graphics unit's throughput is to compare it
against the processor's, and for a while those two numbers were not comparable.
`cpu.chain_ops_per_s` measures a *dependent* chain of integer arithmetic on
purpose — it answers "how fast is one thing after another", which is what a
compiler's inner loops mostly are — and it is not a floating-point rate.

Two rows make the comparison possible. `cpu.vector_bits` reads **512** here, from
the processor's own feature bits rather than from a model name, and it is a fact:
how wide the vector units are is a property of the silicon.
`cpu.fp32_flops_per_s` measures fused multiply-add across every core with the
same two-length control the graphics kernels use, because an FMA loop is exactly
the loop an optimiser is entitled to delete.

**It read 4.3 GFLOP/s the first time it ran**, against the roughly 380 that four
cores of sixteen single-precision lanes imply. Neither the silicon nor the
kernel was at fault: `cargo build` is a debug build at `opt-level = 0`, where
eight 256-bit accumulators in an array never reach registers and every iteration
round-trips through memory. An unoptimised build measures the build.

The consequence is why that became a guard rather than a footnote. The whole
purpose of the row is to make the graphics figure mean something, and 4.3 against
the unit's 890 at the time would have claimed a **two-hundred-fold advantage for
offloading that does not exist** — and somebody would have acted on it. An
unoptimised binary now withholds the row outright and names the reason.

**And on this machine the control refuses the row more often than it accepts
it**, which is the interesting part rather than a footnote. Six assessments of
one unchanging part gave these:

| control ratio | row |
| --- | --- |
| 18% | refused, would have printed 1358 GFLOP/s |
| 31% | refused, would have printed 862 GFLOP/s |
| 98% | **measured: 288 GFLOP/s** |
| 138% | **measured: 229 GFLOP/s** |
| 219% | refused, would have printed 237 GFLOP/s |
| the doubled loop was not slower at all | no figure |

Two things in that table are worth more than the measurement. **The lower the
ratio, the higher the number refused** — which is arithmetic and not
coincidence, since the rate is operations divided by the *difference* between
the two times, and a difference that collapses sends the quotient to the moon.
A guard that let those through would publish 1358 GFLOP/s for this part. And
**the two accepted runs agree to within 25%** at 229 and 288, against the
roughly 380 the topology implies, while the four refused ones span a factor of
six. The control is separating the cases it exists to separate.

So the ratio this row exists to supply is available on the runs where the
control passes and withheld on the runs where it does not, which is the honest
shape for it to have. Those two runs read 229 and 288 GFLOP/s against the unit's
1102 to 1306, so single precision on the graphics unit is worth **between about
four and six times** the cores here. It is given as a span rather than a figure
on purpose: no assessment yet holds an accepted processor rate and a graphics
rate from the same run, and a ratio across two runs of one machine is two
measurements of two moments.

### Two defects in how the row explained itself

Both were found by reading the refused rows rather than by a test failing, and
both are fixed.

**It named one cause for two edges.** All three sites that report a failed
two-length control — this row, and the graphics unit's two — said the
arithmetic had been *folded away*, whichever way the ratio went. That is the
diagnosis for the low edge only. An optimiser that deletes a loop makes the
extra work free, so the ratio collapses toward zero; it cannot make the extra
work cost **more** than proportionally. A ratio above the band is the machine
changing between the two runs, and somebody told their optimiser ate a loop
when the truth is a busy machine goes and reads disassembly instead of running
it again on a quiet box. All three sites now share one function that names the
edge that fired, and a test pins both.

**And it denied that the part has the instruction.** The row had a third
branch, for when no rate could be computed at all, whose sentence read *this
build has no fused-multiply-add path for this architecture*. Three different
things reached it. The processor may genuinely lack the feature bits the loop is
built from; this build may measure no such rate for the architecture at all;
or — the sixth run in the table above — the doubled loop finishes no slower than
the single one, so there is no difference to divide the work by. That third
route printed a sentence denying this part has FMA **two rows under a
`cpu.vector_bits` of 512 that says it has AVX-512**. A module whose purpose is
to stop a machine being described by a wrong declaration had issued one itself,
and it is the worse of the two defects on this page: the first misnamed a
cause, this one asserted an absent capability.

The cause now travels with the refusal, and the distinction it carries is the
one this module draws everywhere else. Two of the three causes mean *nothing was
timed*, and those keep the wording for [a row that is present and
unanswered](#a-probe-implies-a-row). The third means *a probe ran and came back
with nothing usable*, which is a different claim about the machine and must not
borrow the first's words. Its sentence now says what the timings did, and says
outright that the part advertises the instruction and both loops ran — leaving
a folded loop and a clock too coarse to separate two runs as the two candidates
it cannot choose between.

**It could not have been caught on a machine**, which is why the row is now
built by a pure function over the cause. The only one of the three reproducible
here is the feature-bit case, whose sentence was the one that happened to be
right; a test that exercises the real probe can never reach the branch that was
wrong. Both branches are now constructed directly in a test instead, which also
holds them against each other — the defect was two causes sharing one sentence,
so the test asserts they do not.

## The two figures a bandwidth number is not

`memory.copy_mb_s` is one thread copying, and the row calls itself a floor
because a single core cannot keep enough requests outstanding to saturate a
controller several can. Two rows now fill the gap it names.

**Peak** is every core copying at once, which is what a parallel build and the
graphics unit actually compete for. Here `memory.threads_copy_mb_s` reads
**31,163–31,511 MB/s** against the single thread's **30,261–31,125** — a
ratio of about **1.0**, so on this machine one core reaches essentially all of
the copy bandwidth, and that floor is measured to be nearly tight. Both figures
are **62% of the 51,200 MB/s** the fitted modules allow at their rated speed,
so the shortfall is not a lack of threads. What it is, this module does not say.

Getting there needed a correction that only an impossible number made visible.
The first version let each thread time its own best-of-three copy and took the
slowest, and nothing in that made the copies concurrent: a thread's fastest
attempt could land in a moment when the others had finished, so the figure mixed
contended and uncontended copies. **It reported 61,985 MB/s on a machine whose
two channels cannot carry 51,200** — caught by the falsifier and not by
inspection, which is the whole argument for having one. Every thread now waits at
a barrier and one clock covers the set, so "at once" is made true rather than
assumed.

**Latency** is the figure no bandwidth number predicts. `memory.latency_ns` reads
**19.1–22.4 ns**: a dependent chase through a random permutation of a 64 MB
buffer, five times this part's last level, so every load misses and nothing can
run ahead. A random permutation rather than a stride, because a stride is what a
prefetcher exists to defeat and a prefetched chase measures bandwidth wearing
latency's clothes. A machine with ample bandwidth still stalls on every load in
pointer-heavy code, which is most of a compiler.

## A probe implies a row

The module's own header has said from the start that a fact which cannot be
measured is *recorded as unmeasured — never guessed, never quietly omitted*. It
was quietly omitted in **twelve places**: an `if let Some` with no else, a
`match` with a `_ => {}`, an early `return`. Seven of the twelve were facts.

That is not untidiness, it is the identity bug wearing a different hat. Six of
those facts came from the single memoised platform probe, so on a machine where
that probe fails — a slow shell, a locked-down host, no PowerShell at all — they
were not reported as unknown. They were dropped, the canonical form lost six
lines, and **the same machine hashed to a different identity**. A seventh,
`gpu.model`, was worse: an empty probe replaced two facts with one differently
named row.

### Why the existing test could not catch it

`description_is_stable_across_calls` compares two assessments and names any row
that moved. It is blind to this by construction: `windows_facts` is a
`OnceLock`, so two assessments **in one process** read the same map and always
agree. The fault appears only across runs — which is exactly where a catalogue
lives.

The probe cannot be made to fail from a test, so the row builders were made pure
functions over `Option`s — `memory_ceiling_rows`, `links_rows`, `display_row` —
and the test hands them nothing. What it asserts is that **the row names do not
depend on what was found**, that every unanswered row carries its reasoning, and
that an unread probe never becomes a proposal to lift something.

### Where the line is

"A row for what we might not have" has no natural end: no NPU, no discrete GPU,
no InfiniBand, no TPU, forever. The boundary is **a probe implies a row, present
or absent; no probe implies no row**. If the module has a check for a resource,
that resource gets a row whether or not the check answered. If it has no check,
there is no row — and that is honest, because a row asserting the absence of
something never looked for would be the datasheet problem with its sign flipped.

This is also why the gate on the Windows graphics rows is `cfg!(windows)` and
not `win("gpu.model").is_some()`. Windows is where that probe exists, so Windows
is where those rows exist, answered or not.

On the machine this was written for nothing changed: **33 rows and 21 facts as
the inventory then stood**, `b62135c16766` across repeated runs, because every
one of those probes answers here. The fix only bites where one does not — which
is the only place it was ever broken. What the same machine reports now is at
[the description version](#the-description-version).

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

Real-time scanning was the next suspicion, and an exclusion was added for the
tree to test it. **The test was void: the tree was already excluded.** The
machine's exclusion list turned out to hold `C:\Development` and
`C:\Deployment` from long before any of this, so the new entry was nested
inside an existing one and changed nothing because nothing was being scanned
there in the first place.

That accident supplied a better experiment than the one intended. One
directory on the volume is excluded and another is not, so they can simply be
compared, paired and alternating, with the same binary:

| path | scanned? | cached `GetFileAttributesW` |
| --- | --- | --- |
| `C:\Development\repos\TheLibrarian` | no, excluded | 19.6 µs, 24.5 µs |
| `C:\Users\...\Temp` | yes | 20.7 µs, 22.9 µs |

Identical within noise, with the ordering flipping between passes.
**Real-time scanning costs nothing measurable on a cached metadata query
here**, shown by comparison rather than by intervention.

The third suspicion was that the floor was not about files at all — that every
kernel transition on the machine is expensive, which virtualisation-based
security can do. Measured against `GetProcessTimes`, a real syscall that
touches no filesystem: **0.3 µs against 40 µs for the stat in the same run.**
The transition is not the cost. Over 98% of it is inside the filesystem path.

So three causes have been proposed and all three are rejected by measurement:
the call we make, real-time scanning of the path, and the cost of a syscall.
What is left is the filter stack on the volume — eight filters attached to
`C:`, none of them third-party — together with 8.3 short-name creation and
last-access-time updates, both of which are enabled. Separating those needs
kernel tracing, so the cause stays recorded as not established rather than
guessed at a fourth time.

Three lessons are worth more than the answer would have been:

- **Check that an intervention happened before crediting it.** The exclusion
  was reported as applied and was genuinely redundant; a before-and-after on
  that path alone would have produced a 45% improvement attributed to a
  setting that did nothing.
- **An intervention has to be measured against a control that did not receive
  it.** The control is what showed the improvement was the machine going
  quiet — the earlier 40–53 µs figures were taken while a build of this
  project was running.
- **These readings move by a factor of two with machine load**, the same way
  the core rate does — which is why they now carry the same kind of guard,
  described below.

## Withholding a filesystem verdict, and two signals that could not do it

The thresholds that separate `local` from `slow` from `translated` are fixed
numbers — 20 µs and 150 µs — applied to a reading that moves by a factor of
two with load. The same directory on the same disk measured 40–53 µs under a
build of this project and 19–25 µs at rest, which lands on both sides of the
first threshold. At the far end the consequence is worse than a mislabel: a
`translated` classification is an **imposed** limit, so a contended machine
would propose moving somebody's tree off a disk that was never slow.

So the filesystem rows now withhold their classification when the machine was
not free enough for the reading to mean anything, exactly as the core rate
does. Finding a signal for that took three attempts and two of them are worth
recording, because both looked obviously right.

**The spread of the timings themselves does not separate the cases.** A loaded
run measured 48.0 µs median against 69.2 at p90, a ratio of 1.44; a quiet run
measured 20.7 against 33.1, a ratio of 1.60. The busier machine had the
tighter spread.

**The system's idle counter does not work on this machine.**
`GetSystemTimes` reported an idle delta of exactly zero over windows from
10 ms to 600 ms while its total advanced correctly, and WMI's
`Win32_PerfRawData_PerfOS_Processor` reported an idle delta of exactly zero
over three one-second samples. Both therefore claimed 100% busy while
per-process accounting put the machine at about half that. A guard built on
either would have fired on every run on every machine — which is worse than
no guard, because withholding every verdict looks like caution.

**What works is a loop of pure arithmetic**, run for a fifth of a second
before the probes, measured by how much of its own wall time it spent on a
processor. A free machine gives a busy thread almost all of a core; a
contended one does not, and the shortfall is the thing that inflates a stat.
Under eight spinners it reads 8%; free, it reads 75–87%.

The stat loop was the first candidate for that measurement and is the wrong
one. In the same moment, the arithmetic loop was on a processor 75–87% of its
wall time while a loop of cached stats managed 60–62%: **stats are partly
off-processor by nature**, so a threshold set on them fires on a machine that
is merely ordinarily busy. Arithmetic has no such excuse — when it is off a
processor, something else is on one.

Two honest limits. The 70% line is a judgment, not a measurement. And the
figure is read once per assessment, just before the probes rather than during
them, so a load that comes and goes inside one assessment will not be caught;
that is a limit of the check and not a claim about the machine.

## The storage path, measured by transfer

`storage.link` compares two declarations with each other — the generation the
link trained at against the generation the device advertises — and on this
machine that comparison finds a real gap: **gen 3 x4 where the drive offers gen 4
x4**, which reads as bandwidth withheld. It is still two registers agreeing about
a third, and this module's own history says what that is worth.

So `storage.write_mb_s` writes 64 MB into the directory being assessed, flushes
it to the device, and times it. It reads **909–920 MB/s** on a quiet machine and
**240–473 MB/s** while this project's own test suite was running — one figure
moving by a factor of four with load, which is why the row reports its spread
beside it.

**And it inverts the row above it.** 920 MB/s down a link that carries 3940 is
23% of it, so the generation `storage.link` reports as withheld cannot be what is
costing anything here: raising a link nothing is filling speeds up nothing. The
row says so — *at under half the link, the link is not the constraint* — and the
clause is suppressed where the transfer is near the ceiling, which is the case
where that capability gap would be the lever. Only a transfer measurement tells
those two machines apart.

### The control this module uses everywhere is invalid for a write

The first version took the rate from the difference between a 32 MB write and a
64 MB one, the way every other rate here is taken, and the leftover intercept
gave a per-file cost for free. It produced **84, 231 and 210 MB/s** on three
consecutive assessments of one machine, and per-file costs of **-146.76, +2150.94
and -12.64 ms**: three answers for one unchanging machine, two of them negative.

The control assumes the part that is not proportional to the work is *fixed*. For
a write it is not, and the phases were timed separately rather than reasoned
about: flushing a 32 MB file took **29–313 ms** against **48–123 ms** for a
64 MB one, because `FlushFileBuffers` flushes what the whole volume has dirty
and not only this file. The variation is the size of the signal.

What replaced it is best-of-three at one length. The fastest pass is the one least
disturbed; the slow ones are measuring the rest of the machine, and the spread is
reported so that a best-of never makes a noisy machine look quiet.

**The per-file row went with the probe that could not measure it.** A probe
implies a row and no probe implies no row, so a row whose only instrument has
been measured invalid is removed rather than left reading `?` — and a test pins
that it must not come back on two points. Measuring it honestly needs its own
probe over many small files.

### A floor and a burst, and both words were measured

The figure goes through the page cache and the volume flush the way a compiler's
own writes do, rather than around them, so it is a floor on what the device can do
and never a ceiling. The size of that was measured rather than asserted: the same
writes without the flush read about **1300 MB/s**, and across six passes the
writing process itself accounted for **41% of the wall clock** in its own CPU
time, copying bytes into the page cache. A little under half of this row is the
software path rather than the device.

**The scanner was the obvious suspect and it is innocent**, which is worth
recording because the next person will suspect it too. Real-time protection is on
here and the exclusion list needs an administrator to read, so it looked like the
whole explanation. Its service spent **0.00 CPU seconds** across six timed 64 MB
writes. What is left is the software path above and a volume that is **85% full**
— a consumer part shrinks its fast write region as it fills — and neither of
those is this module's to fix or to guess between, so the row reports the figure
and says where the constraint is *not*.

It is a burst as well as a floor: 64 MB fits inside that fast write region, so the
sustained figure is lower and is not measured here. There is no
`storage.read_mb_s` row for the matching reason — a read cannot be timed honestly
while the page cache still holds what was just written, and this module cannot
evict it.

### The falsifier, and the one thing it cannot catch

`declared_link_ceiling_mb_s` multiplies the trained generation's per-lane rate by
the trained width, *after* the link's own coding overhead: gen 3 is 985 MB/s a
lane and not 1000. A ceiling that ignored the encoding would sit too high to
falsify anything. A figure above it is a wrong measurement and not a fast machine,
and the row names the two causes that produce one — bytes that never left RAM, or
a directory that is not on the device being described.

What it cannot catch is the one that matters most. On a link this fast an
unflushed write would read about 1300 MB/s and pass the ceiling comfortably, so
nothing in the falsifier stands behind the flush. Only `sync_all` returning
success does, which is worth stating where somebody might otherwise read the
check as covering more than it does.

### What it costs, measured

**192 MB and 0.22–0.61 s** per assessment. The test suite went from **34 to 42
seconds** and writes about **2.9 GB** per run across its assessments. Whether that
matters for wear is a question about the part's rated endurance, which nothing
here reads — the bytes are stated so that somebody holding the datasheet can
answer it.

Three independent implementations agree on the figure — this module's, a
buffered-and-flushed .NET write, and a write-through one — which is the control
that says the flush strategy is not what is being measured.

The probe runs **last** in the assessment, for the opposite reason the core rate
runs first: it makes the machine busy with device traffic rather than with
arithmetic, and it is the only row here that writes to the disk at all. The cost
of that ordering is that two assessments back to back can leave the second one's
core rate disturbed by the first one's writes, which is a limit of the ordering
and not a claim about the machine.

And it is a reading rather than a fact, so **the machine identity did not move**.
What a drive managed this afternoon is not what the machine is — the same argument
the graphics rows get, applied to the row most likely to be quoted as a drive's
speed.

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

## The heat this machine will not show

Every decay figure in this report — the core rate's, the graphics unit's, the
filesystem's spread — would be explained by temperature if temperature could be
read. Gate 2 wants the thermal state recorded at both ends of every run, and on
Linux `volatile_state` reads it from sysfs. On Windows it returned `unreadable`
and the module left it there, which reads as *we did not look*.

Four sources were tried and all four are empty here.
`MSAcpi_ThermalZoneTemperature` returns no instances; the thermal-zone
performance counter has no instance; its WMI equivalent returns none; and
`Win32_TemperatureProbe` returns five "Numeric Sensor" entries with every reading
blank — the classic stub.

So `thermal.max_millicelsius` names what was tried and stays unmeasured, which is
a different and far more useful statement than silence: it tells the next person
a kernel driver is the only remaining route, rather than sending them to look for
an easier source that is not there. It is the platform's limit, not this
module's. A reading and not a fact, because installing such a driver would change
the answer without changing the machine.

**The consequence is carried through every other row.** Nothing in this report may
call a shortfall thermal, because nothing here can see the heat. They are stated
as decay, and the word is never upgraded.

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
- **v5** — two changes in one version, because nothing was committed between them
  and minting a version that never described a machine would put a line in this
  history that never existed. The graphics dispatch row **left** the canonical
  form, since it is a reading rather than a fact; and every probe now produces
  its row whether or not it found anything, which touched ten sites, six of them
  facts. Identities move by one row leaving and by unanswered rows arriving, not
  by any row changing value.
- **v6** — the processor's power policy on Windows, and the vector width.
  `cpu.governor` was `?` on every Windows machine — true and useless, since the
  platform publishes an active power scheme, a boost mode and a throttle
  ceiling — so that row gains a value; `cpu.max_freq_pct` arrives beside it as
  the Windows counterpart of a cpufreq ceiling below the silicon's own maximum,
  which is the one genuine imposed limit that was going unchecked here; and
  `cpu.vector_bits` joins as a fact. **A second invalidation in two commits**,
  taken deliberately rather than smuggled: v5 is committed, so a catalogue
  recorded against it exists and must not answer a v6 question.

Where the cache hierarchy comes from is itself a decision. WMI was the obvious
source and is the wrong one: its sizes are widely wrong, it publishes no L1 at
all, and — the part that settles it — **it cannot say which cores share which
cache**, which is the only question the row exists to answer. Eight cores
sharing one 12 MB cache is a different machine from eight cores with 12 MB
each, and a scheduler told the total without the sharing has been told
nothing. The figures come from where the operating system itself gets them,
and every field is range-checked before it is believed, because a wrong cache
fact would be inherited by every identity in the catalogue.

On the machine this was written for, v6 reports **44 rows, 23 of them facts**,
hashing to `cd4296766d00` across repeated runs. On a quiet run that is 30
physical, 6 unrestricted, 7 unmeasured and one misdeclared, with **nothing
imposed found by the checks that ran**. Those class counts shift slightly between
runs as the sustained rows withhold a verdict or give one; the identity does not
shift at all, which is the entire point of keeping them out of it.

The rows withholding a verdict are the useful part of the report rather than its
gaps, and **this page no longer lists them**. It used to, and that was the
problem: a gap written down in prose is a gap no test can check, so the suite
could only ever report work already finished. Nothing failed when a gap quietly
closed, and nothing failed when a probe that cannot read was added without a
word about it.

They are now declared in the code, in `GAPS` in `src/assessments.rs`, where two
tests make the declaration binding. One fails when a row declared unreadable
starts reading — the gap closed, and the record has to move. The other fails
when any unmeasured row has no entry at all, which is the direction that makes
the register complete rather than decorative. It refused the suite the first
time it ran, over a row nobody had thought of: `gpu.fp64` answers when the
dispatch path reaches the unit and withholds when nothing reached it.

Each entry carries what is missing and the condition that would close it — a
condition, never a promise about when. Two of them have no row at all, because
the absence is the gap: long-horizon decay, which `cpu.sustained_pct` cannot see
through a one-second window, and the Linux loader branch in `src/gpu.rs`, which
compiles and has never executed.

## Why this runs before anything else

A compiler is a target description plus a cost model. Both come from here. Build
on an unaudited device and every optimisation above is tuned against a machine
that does not exist, and profile-guided work bakes the cap permanently into the
artifact.

The ordering can overlap in implementation, but the *measurement* cannot: a
compiler change cannot be validated on a capped machine, because the control is
then the wrong floor.
