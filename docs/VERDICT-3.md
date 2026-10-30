# Plan 3 — the verdict

Plan 3 item E. [Plan 2](PLAN-2.md) proved the piece everyone expected to be
impossible and failed on the one nobody worried about: **paying for it.** Plan 3
had one subject, the cold native build, and three ways it could stop.

## The number the plan was written to move

> **A cold C build costs 134% extra.**

**Moved, in the time anybody waits, and not removed.**

A cold build no longer waits for the keys it derives, because nothing in that
build needs them — they are for the next one. Deriving them off the critical
path ([experiment 014](../experiments/014-deferred-derivation/RESULT.md)) puts
the cold build's wall time **inside the status quo's band**: 1482 ms against
1307 ms, +13%, overlapping. Eager derivation costs +107% and does not overlap.

**Total processor time is 2.25x.** The work moved rather than went away, and
both numbers are printed for that reason. On a build server that is free; on a
laptop it is heat and battery.

**And the plan's premise was answered more favourably than the plan assumed**,
because the premise was measured on the wrong set of scenarios. See
[the row that was missing](#the-row-that-was-missing-and-what-it-changed).

## The three criteria, with the numbers

Written in [Plan 3](PLAN-3.md#what-would-make-this-plan-stop) before the work,
in the manner of [CONCEPT.md](CONCEPT.md#kill-criteria), so they could not be
renegotiated.

### The cold build cannot be brought under principle 8's bar — does not fire

Principle 8 promises a cold catalogue behaves exactly like the status quo, and
`librarian measure` puts the limit at 25% extra for a build that recognises
nothing.

**1482 ms (1370–1789) against a status quo of 1307 ms (1249–1464)** measured in
the same alternation — **+13% on medians, with the bands overlapping.** Eager
derivation is 2704 ms, +107%, and does not overlap.

So the criterion does not fire, and the claim the bands support is the simple
one: **the cold deferred build is not measurably different from the status
quo.** Principle 8's promise, in the only form this machine can certify.

**That number is 11 points better than the one published in item A**, and the
reason is a defect in the measurement rather than a change to the code. 014
measured the status quo once, in its own block, before any scenario ran — so it
got the coolest machine of the run and every policy was compared against a
figure taken under better conditions than itself. Running the same code three
times against that baseline gave **+24%, +19% and +46%**. A conclusion that
moves by a factor of two between runs is not a conclusion.

Worth stating because the instinct on finding a measurement defect is to assume
it was flattering. **This one was pessimistic**, and the only way to find out
which was to fix it. `--policy compile` now runs inside the same alternation as
the policies it is compared with.

What the criterion does *not* cover, and what this verdict will not let pass as
covered: the 2.25x of total processor time. Principle 8 is about the build
somebody waits for, so the criterion is satisfied — but a criterion satisfied is
not a cost avoided.

### Parallelism erases the saving — does not fire

[Experiment 013](../experiments/013-concurrency/RESULT.md). The cold tax is flat
at 90–97% across 1, 2, 4, 8 and 16 jobs, every band overlapping, because
extraction and compiling both speed up by the same 2.5x on four physical cores.
The warm consult holds at 0.12–0.25% of a compile at every level.

[012](../experiments/012-real-history-with-dependents/RESULT.md)'s 28% needed no
defence: it counts project-builds avoided, and a build avoided is avoided at any
parallelism.

What did change is how the *wall times* in 008–012 should be read. All of them
are serial, and a real build of the 49-unit fixture takes 1240 ms rather than
3070.

### C++ reaches a ceiling that makes the mechanism pointless there — does not fire

[Experiment 015](../experiments/015-cpp/RESULT.md). Declaration-level identity
wastes 9 rebuilds of 55 against 37 for hashing the preprocessed text, with zero
missed changes, and determinism passes with the same single flag C needed.

**So the claim is "native", not "C and code written like C"** — with the ceiling
stated: C++ is about four times as imprecise as C on the like-for-like fixture.
Templates were not the cause and are exact on every row that touches them. The
cost is a class being published whole and an overload set folding under its
name, and only the first of those has a cheaper answer available.

The honest boundary on that claim: C++ is measured on one five-unit fixture.
Template-heavy code, modules, and any C++ tree of real size are untouched.

## Where principle 9 stands for C

Principle 9 is the one that fired in Plan 2, so it gets the table rather than a
sentence. Every row is the deferred policy against **rebuilding everything,
measured beside it on the same machine state**
([014](../experiments/014-deferred-derivation/RESULT.md)).

| What changed | Identity | Rebuilding | Reading |
| --- | --- | --- | --- |
| nothing | 215 ms | 1360 ms | **6.3x cheaper** |
| one implementation file | 351 ms | 1533 ms | **4.4x cheaper** |
| a declaration added to the shared header | 1416 ms | 1289 ms | +10%, bands overlap |
| a comment in the shared header | 1421 ms | 1330 ms | +7%, **below the floor** |
| a struct's layout in the shared header | 1713 ms | 1366 ms | **+25% worse** |
| nothing on the shelf at all (cold) | 1482 ms | 1307 ms | +13%, bands overlap |

**Principle 9 passes for C, with a boundary rather than a caveat.** The system
is cheaper than what it replaces in the two cases a developer spends their day
in, indistinguishable from it in two more, and **measurably worse when a shared
header is edited in a way that moves objects.**

> **The four small rows are below this machine's resolution, measured
> 2026-10-31.** [025](../experiments/025-machine-resolution/RESULT.md) ran one
> unchanging configuration repeatedly and found the floor is **not a constant**:
> 20.7% in the morning, **129.2%** the same evening, same harness and same
> parallelism. The +7%, +10%, +13% and +25% rows are all inside the evening
> figure, and on a re-run the comment-in-header row **changed sign** - +7%, then
> +23%, then -6.5%. The 6.3x and 4.4x rows clear every floor measured by two
> orders of magnitude.
>
> So **the shape of principle 9 for C stands and the percentages do not.** The
> two rows this table calls indistinguishable are indistinguishable; the word
> "measurably" does not belong to any of the loss rows on this machine. What
> survives is the real-tree figure, which is a ratio of totals summed over 99
> commits rather than two single builds: [020](../experiments/020-replay-measured/RESULT.md)'s
> **4.53x**.

### The row that was missing, and what it changed

**Every change scenario in 011 and in 014's first version was a header edit.**
That is not a small omission. The fingerprint is deliberately over-broad — it
covers every project header, because finding out which ones a unit includes
costs the compiler process being avoided — so a header edit invalidates all 49
units by design. The entire scenario set was measuring the one case where the
index can answer for nothing.

Editing a single implementation file is the commonest thing anyone does to a C
tree, and it was in no experiment. Measured, 48 of 49 fingerprints still hit:
48 units come off the shelf, one key is re-derived, one unit is compiled, and it
is **4.4x cheaper**.

So the header-change loss is real and it is **the uncommon case**, not the
typical one. Both of this project's previous statements about it — 011's "every
scenario pays" and 014's "the header-change cases lose" — were drawn from a
scenario set that could not have told the difference.

### Why the loss is where it is

Deriving a key costs about what compiling one of these units costs, because
`-fsyntax-only` is 83% of a compile on a five-line unit
([011](../experiments/011-when-to-derive/RESULT.md)). Spending 49 derivations to
avoid 49 compiles cannot win, however the work is arranged. `struct-reordered`
is the sharpest form: identity correctly recognises 41 of 49 units, and still
loses by 25%, because the 49 derivations cost more than the 41 compiles they
saved.

Two things change that, and neither is an implementation detail:

- **Share the parse** — item A', where the key costs almost nothing because the
  compiler was parsing anyway. Blocked on an environment decision, and this
  result raises what it would buy.
- **Translation units of ordinary size.** The whole loss rests on derivation
  costing about one compile, which is true only because compiling five lines
  costs about what parsing them costs. On a unit that compiles for a second,
  derivation is a fraction of it and every losing row flips. **This fixture
  cannot show that.** Item C can.

  > **Measured, 2026-10-31, and this was wrong in the other direction.** Nothing
  > flips. [017](../experiments/017-parse-against-compile/RESULT.md) found the
  > parse is 0.77–0.84 of a compile on units up to 111 KB, because 88–94% of it
  > is `windows.h`, and [020](../experiments/020-replay-measured/RESULT.md)
  > found the step 017 left out: a derivation is a parse **plus** 83 MB of AST
  > JSON, of which 90% is the Windows SDK. Over 99 real commits the losing row
  > does not flip, it widens — **+25% becomes +356%** — and the whole range
  > costs **4.53x**. Neither half of a derivation scales down with the unit, so
  > unit size was never going to rescue it.

## What this verdict had to correct on its way out

Writing it changed three things that were already committed, which is recorded
here rather than left to a reader to notice.

- **014's scenario set was the wrong shape**, and so was 011's before it. All
  header edits. Fixed by adding `one-unit-body` to the Collection, and it is
  now the strongest row in the table.
- **014's baseline sat outside the alternation**, so three runs of the same code
  disagreed by a factor of two. Fixed, and the fixed figure is better than the
  published one.
- **014 documented `RUNS=5` as its default** when the script defaults to 3, so
  anyone reproducing the published table with the documented command got
  different bands.

None of those changed a conclusion. All three changed a number, and two of them
were defects in how this project measures rather than in what it built — which
is the pattern across all three plans now: **the mechanism has been right more
often than the measurement of it.**

## What Plan 3 did not answer

**Two of its own items, and both are blocked on a decision rather than on
engineering.** Neither is recorded as done, deferred or dropped.

- **C — real C history.** The replay machinery is .NET-shaped: `replay --graph`
  walks `ProjectReference` edges and shells `dotnet build`. For C it needs a
  unit graph. The blocker is not that: it is that the experiment needs a real C
  repository that **builds at every commit in a range under one declared
  toolchain**, which is a stronger requirement than it sounds, and choosing one
  is a decision rather than a guess.
- **A' — one parse, two products.** The clang plugin, which is the only route
  that removes the second parse rather than moving it. It needs a clang with
  matching development headers obtained **without modifying any existing build
  environment**, which is an environment decision. Its real cost remains the ABI
  coupling rather than the install: a component that breaks on a toolchain
  upgrade, in a build system whose whole posture is to use the toolchain already
  on the machine.

**And several things the completed items left behind:**

- **A durable deferred worker.** The deferred bookkeeping runs before the
  command returns, so it is deferred past the objects and not past the build. An
  interrupted build loses it and the next build pays full price — wasteful,
  never wrong, and not the background worker Plan 3 describes. Until it exists,
  the deferred policy is a measurement rather than a feature.
- **Translation units of ordinary size.** The whole header-change argument turns
  on derivation costing about one compile, which is true because compiling five
  lines costs about what parsing them costs. This fixture cannot show what
  happens on a unit that compiles for a second, and that is the single fact the
  remaining loss depends on.
- **Linking, or any build that does something other than compile.** 49 compiles
  and nothing else.
- **Energy.** `TOTAL` is a wall-clock proxy for work done, not a measurement of
  what it costs a battery — and the doubling of total processor time is exactly
  the claim that wants one.
- **More than one machine.** Every figure is from one laptop with four physical
  cores, no exposed governor and no thermal zone.
- **The other seven languages**, the scheduler, the query interface, and any
  lowering of our own. All excluded by the plan and still excluded.

## The exit condition

Plan 3's exit condition was *"a measured answer to whether a cold native build
can be as cheap as the status quo, and a replay of real C history with a number
in it."*

**Half met.**

The first half is answered: yes in the time anybody waits, no in total
processor time, with both numbers reported. The second half is **not done** —
item C never ran, because it needs a real C repository and choosing one is a
decision rather than a guess.

So this verdict is not the end of the question Plan 3 asked. It is a PASS on
all three of the plan's own stopping criteria and an honest *incomplete* on the
plan's exit condition, and those are different things. A reader who only wanted
"did it stop" gets no; a reader who wanted "is it proven on real code" still
gets no.

## What the next plan is

**Not the scheduler**, for the third time, and the ground has moved again.
[Plan 2's verdict](VERDICT-2.md#the-exit-condition) deferred it as "polish on
something that may not be worth running", because the header-change case cost
more to decide than to rebuild. That is now known to be the *uncommon* case, so
the objection has weakened — but it has been replaced by a better one. Every
remaining open question in this project has the same answer: **a real tree.**

> ### Corrected, 2026-10-29, later the same day
>
> **"That is now known to be the uncommon case" was not known. It was assumed,
> and it is wrong.**
>
> [Experiment 016](../experiments/016-libuv-fan-in/RESULT.md) measured the
> frequency over libuv's 5719 commits: **35% to 46% of the commits a Windows
> build cares about touch a shared header** — 46.1% over all history, 35.0%
> over the last 200. That is roughly every other relevant commit, not an
> uncommon case.
>
> The error was visible in this document before it was measured. Two paragraphs
> below, the same section lists "**how often is a shared header actually
> edited?**" as a question only a real tree can answer, and says that number
> decides whether the loss matters. A verdict cannot call a case uncommon and
> name its frequency as unknown and deciding, four lines apart. It did.
>
> Where it came from: 014's scenario set was 4 header edits out of 6, and
> adding `one-unit-body` made the non-header case the strongest row in the
> table. "The common case wins" is true and was measured. "The losing case is
> uncommon" does not follow from it, and nothing measured it until 016.
>
> **What this changes.** Nothing in the six-row table, and nothing in the three
> stopping criteria — those are measurements. It changes the *weight* of the
> loss: principle 9's boundary for C is not a corner to note and move past, and
> whether it matters now rests entirely on whether compiling dominates parsing
> at real unit sizes, which is [Plan 4](PLAN-4.md) item A and is still
> unmeasured.
>
> The pattern this verdict names below — that the mechanism has been right more
> often than the measurement of it — now has one more entry, and this one is
> not a measurement defect. It is an unmeasured adjective in a document whose
> whole purpose was to separate the two.

- Is the header-change loss real, or an artifact of five-line units? A real tree.
- Does identity's 28% on a project graph hold per translation unit? A real tree.
- Is C++'s four-times-lower ceiling the language or the fixture? A real tree.
- Is the deferred policy's doubled processor time acceptable? A real tree, on a
  machine somebody is waiting at.
- **How often is a shared header actually edited?** A real tree — and that
  number decides whether the one measured loss matters at all.

Item C was one item inside Plan 3. On this evidence it is the whole of Plan 4,
and it needs one thing this project cannot decide for itself: a C or C++
repository with history that builds at every commit under one declared
toolchain.
