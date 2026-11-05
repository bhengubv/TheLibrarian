# Plan 6 — the verdict

[Plan 6](PLAN-6.md) had one question:

> **Is there a real tree where `D < C(1 − R/S)` holds?**

**Yes for the tree, yes for the platform, and no for the route this project
ships.** The denominator is reachable — measured, not argued — and the
derivation that is wired into `librarian build` cannot reach it.

## The seven items

| | item | measured | |
| --- | --- | --- | --- |
| **A** | where a build's compile time sits | time-weighting moves the ratio **8–12 points**; **73.1%** of an optimised build's time is in units that clear the bar, **19.7%** of a debug build's | [035](../experiments/035-where-the-time-is/RESULT.md) |
| **B** | does C++ pay the denominator in the front end | **no** — a parse is **13%** of a deep expression-template compile and **99.6%** of a metaprogramming one. The kill criterion does not fire | [034](../experiments/034-cpp-front-end/RESULT.md) |
| **C** | choose the fixture | **libuv, on Linux.** `AnyPS5` has **one commit** and cannot be replayed at any cost, and 035 measured it the worse fixture besides | [037](../experiments/037-the-replay-on-linux/RESULT.md) |
| **D** | which shared-header commits move object bytes | **18 of 333** stale units across 11 such commits. The timestamp rule wastes **94.6%** of them, and on **4 of the 11 no object moved at all** | [037](../experiments/037-the-replay-on-linux/RESULT.md) |
| **E** | the replay | **71.3% of rebuilds avoided, at 6.15x the wall time and 7.33x the processor time.** Both byte gates pass; **3361** units served from the shelf are byte-identical | [037](../experiments/037-the-replay-on-linux/RESULT.md) |
| **F** | 029 on Windows | the median unit **fails at every optimisation level**, 81–93%, because the compile is dominated by the same `windows.h` parse the derivation pays for | [036](../experiments/036-windows-denominator/RESULT.md) |
| **G** | the verdict | this document | |

## The inequality, on the platform chosen for it

`R/S` over the commits where it is decided is **84/333 = 0.252**, so the bar is
**74.8%** of a compile — slightly tighter than the 77.1% every figure in Plans
4 and 5 is quoted against.

| | ÷ a compile | against the 74.8% bar |
| --- | --- | --- |
| the JSON route, **which is what `librarian build` uses** | **387%** | fails by **5.2x** |
| libclang extraction, time-weighted over the whole tree ([035](../experiments/035-where-the-time-is/RESULT.md)) | **58.5%** | **clears** |
| the key from our own compiler's parse ([032](../experiments/032-key-from-our-own-parse/RESULT.md)) | **1.2–4.1%** | **see the correction below** |

> **Corrected 2026-11-06, by wiring it in.**
> [038](../experiments/038-wiring-the-own-parse-key/RESULT.md) put the
> own-parse route into `build-c` and the claim below did not survive contact
> with it, in two ways. **032's 1.2–4.1% is the marginal cost of a WALK over a
> tree a compile had already built**, not the cost of deciding whether to
> compile — and a deciding derivation pays for a parse, which on our own
> compiler is **93–109% of its own compile**, because it has almost no back end
> in cost terms. Against clang's `-O3` it is 67% on a 75 KB unit and 132–261%
> on smaller ones. And the route is **not correct yet**: 020's byte gate caught
> 49 units served stale because the published key covers the surface a unit
> uses and not the unit's own code, and after fixing that it caught 4 more,
> because a `static inline` function in a header carries its body into every
> includer and the key does not cover the body. The route is in `src/` behind a
> warning that names the defect.
>
> What stands: the JSON route costs 387% and loses; the bar is 74.8%; the
> remaining work is in `publish.rs` rather than in another plan of
> measurements. What does not: "clears by 18x", and "nothing about that step is
> a question about the world".

**Two routes clear this bar and neither is in `src/`.** That is the whole
content of this verdict. Plan 5 ended with no route at all; Plan 6 ends with the
route measured, the fixture chosen, the platform identified, the correctness
gates passing twice over — and the product still wired to the one route that
loses.

## Why the faster platform made it worse, which is the lesson

| | Windows ([020](../experiments/020-replay-measured/RESULT.md)) | Linux ([037](../experiments/037-the-replay-on-linux/RESULT.md)) |
| --- | --- | --- |
| the timestamp rule, 99 commits | 106.7 s | **19.5 s** |
| median unit, compile | 593 ms | **61 ms** |
| median unit, AST as JSON | 906 ms, 83 MB | **201 ms, 26 MB** |
| derivation ÷ compile | 1.92x | **3.87x** |
| the whole replay | 4.53x | **6.15x** |

The compile got **ten times cheaper** and the JSON round trip only three times
cheaper. [027](../experiments/027-precompiled-header/RESULT.md) said it first
and this is the third costume it has worn: **anything that makes compiling
cheaper makes identity's case worse** — and moving to the platform where
compiling is cheap is the largest such thing available.

So the two halves of this plan pull in opposite directions, and both are true:
Linux is where a *cheap* derivation clears the bar comfortably, and Linux is
where an *expensive* derivation fails it by more.

## The four criteria, written before the work

### The denominator rises in the front end — does not fire

[034](../experiments/034-cpp-front-end/RESULT.md) measured six units from no
templates to pure metaprogramming under two compilers at two optimisation
levels. The ratio is not flat: **13%** on deep expression templates against
**81%** on metaprogramming, with clang's own front-end share at **7.1%** and
**99.6%**.

The criterion treats template instantiation as one kind of work and it is two.
Instantiation **with a body to emit** is paid for by codegen, which a parse does
not pay for; instantiation with **nothing** to emit is paid for entirely by the
front end. Template count does not decide it — the metaprogramming unit has
**five times** the specialisations and the opposite answer.

### Time-weighting does not move the figure — fires for the debug build, not the release build

[035](../experiments/035-where-the-time-is/RESULT.md): weighted by the time each
unit costs rather than by counting each unit once, the ratio goes **70.1% →
58.5%** on libuv and **76.3% → 68.3%** on a C++ tree. Half of libuv's optimised
build time is in **10 of 35 units**, and **73.1%** of it is in units where a
derivation is cheaper than the compile it avoids.

On the debug build the same arithmetic gives **90.6% → 88.2%** and the share of
time in clearing units is **19.7%**. So this criterion fires for the
configuration a developer spends the day in, and the honest form names it:

> **Identity's case is the build a project ships, not the build a developer
> runs.**

The prediction behind item A was written down to be wrong, because
[021](../experiments/021-derivation-phases/RESULT.md)'s route arithmetic is 0
for 4 with three errors in this project's favour. **It held** — the first
prediction in this project's own favour that has — and it held **small**: eight
to twelve points, not a reversal.

### The winning tree is one nobody builds — does not fire, with a condition

035's ten dearest units in each tree are ordinary hand-written source —
`linux.c`, `fs.c`, `core.c`; `GuestModuleBuilder.cpp`, `MacOsImage.cpp`. No
generated file, no single pathological unit, no configuration chosen to flatter
the result: the flags are each tree's own, read from its
`compile_commands.json`.

The condition is the one above. The winning *configuration* is the optimised
build, and plenty of people build only the debug one.

### Precision regresses on the new tree — does not fire

[037](../experiments/037-the-replay-on-linux/RESULT.md) re-ran both of 020's
gates unchanged on a second platform: identity rebuilt a **subset** of the
timestamp rule's set on every commit compared, and all **3361** units served
from the shelf compiled to **byte-identical** objects. The rebuild counts land
within a unit or two of 020's Windows figures.

That is [024](../experiments/024-linux-precision/RESULT.md)'s finding a second
time, now over real history rather than over change patterns: **precision is a
property of the mechanism and not of the platform.**

## Exit condition

> A real tree replayed with `D < C(1 − R/S)` measured and both byte gates
> passing — or a FAIL saying the denominator is not reachable in real code.

**Both byte gates pass. The inequality is measured and it fails, at 6.15x.**
But the FAIL is not the one the exit condition anticipated: the denominator
**is** reachable in real code, on a real tree, under its own flags, and this
plan is the measurement that says so. What cannot reach it is the derivation the
product performs.

Plan 5's verdict said the claim "stops at managed code with the number
attached" if no large `C` could be found. One was found. The claim does not stop
there; it stops at **the route in `src/`**.

## What this bounds that was previously unbounded

Three axes, each measured here for the first time:

- **Platform.** Linux clears, Windows does not — the same tree, the same unit,
  the same bar: 74–77% against 81–93%, and on Windows the compile is flat
  across `-O` because it is mostly a header parse too. Every figure this
  project published before 029 was a Windows figure.
- **Optimisation level.** `-O3` clears with 73.1% of the build's time in
  clearing units; `-O0 -g` fails with 19.7%.
- **What makes a compile dear.** Not the language and not template count, but
  whether the dearness is **codegen** dearness. Clang's own front-end share
  answers it in one number per unit, and 035 calibrated that screen against
  real extraction: it runs 8 to 11 points optimistic, so a tree needs a share
  under about 66% to clear.

## What is next, and it is not a plan of measurements

**Done, and it did not hold.**
[038](../experiments/038-wiring-the-own-parse-key/RESULT.md) is that wiring.
The code is in `src/` — `--derive own-parse`, `--policy published`,
`cc --publish-key`, and `interface::own_parse` calling the compiler in process
— and both of this item's assumptions failed under 020's gates, as set out in
the correction at the top of this document.

**What is next is compiler work with a gate of its own**: a declaration defined
in a header needs its body in its rendering, and the mutation that proves it —
editing an inline function's body — is one none of 032's seven performs. After
that, the replay can be run for a number instead of for a defect.

The configuration the economics actually favour is `--policy published`, where
our compiler produces the object and the key from one parse and the walk is
2–11%. It is untested on real history because 020's byte gate recompiles with
the toolchain named on the command line, and under that policy the objects are
ours — so measuring it needs a replay whose baseline arm uses our compiler too.
That is a different harness and the honest next experiment.

Two things stay out of it, unchanged from Plan 5's verdict and recorded so they
are not quietly dropped:

- **Whether the libclang scheme ships beside the JSON one or replaces it.** It
  bumps `EXTRACTION_RULES` and invalidates every catalogue entry.
- **The C++ replay.** Item C could not run it: the only C++ tree on this
  machine has one commit. It needs a tree with real history, which is an
  acquisition rather than a measurement, and 034 and 035 now say exactly what
  to look for — real history, a cmake build, and a time-weighted front-end
  share under about 66%.
