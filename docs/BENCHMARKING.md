# Benchmarking

Before-and-after measurement, for the hardware and for the compiled output.

This module owns three gates. Each of them will sink the project if it is added
later, so each is in from the first line of code.

## The run lock

Every harness that clears a scratch directory and then measures inside it holds
a lock file in that directory for the duration, checked before the clear. Two
concurrent runs of one experiment would otherwise delete each other's trees
mid-flight, and the symptom is not an error about collisions - it is empty
variables, a plausible-looking table, and in one case a bash syntax error two
hundred lines from anything that had changed.

018 recorded this as "my probe raced itself". It recurred in 010 two plans
later, because the lesson had been written down in one experiment and applied to
two. Ten harnesses hold locks now, all ten run end to end with the lock in
place; `WORK` is overridable in each, so running two at once is a matter of
giving them separate directories rather than of removing a safeguard.

**And the run that verified them found something about these gates.** Re-running
the five timing experiments after hours of continuous load reproduced every
*count* exactly and did not reproduce two published *bands*: 013's cold tax
widened from 83-106% to 44-219%, and 014's cold deferred build, whose published
claim is that it is "not measurably different" from the status quo, came out
+9% with **disjoint** bands. Gate 2 asks for a distribution rather than a single
number; this says a distribution is a property of the machine state it was taken
in, and that a conclusion resting on two bands overlapping is the first thing to
re-check on a tired machine.

## Gate 1: Determinism

**Build the same input twice. Compare the outputs byte for byte.**

If a toolchain is not reproducible, nothing content-based can work at all. An
identity scheme over non-deterministic outputs is building on sand: the same
input produces a different artifact, so nothing is ever recognised, and the
catalogue grows without ever paying for itself.

This is a gate, not a feature. A language whose toolchain fails it is recorded as
failing and its non-determinism is tracked down before it is onboarded —
embedded timestamps, absolute paths, hash ordering, parallelism-dependent output
are the usual sources.

It is also cheap to test, which is the main argument for doing it first.

**Passing for TEN of ten, as of [experiment 043](../experiments/043-determinism-six-languages/RESULT.md).**
Four had it before that one: C#, Swift, C and C++. Each of the first three needed
something turned off, and the sources were different every time — a commit hash
stamped in by SourceLink, a compiler version written into the module interface,
and in C a wall clock written into every object file's header. The flag that
each one needs is part of the language's onboarding, not a detail of the
experiment that found it.

**C++ needed nothing C had not already needed**, which was not the expected
answer: vague linkage, template instantiation order and inline emission all
contributed nothing, and the same single flag carried the gate
([experiment 015](../experiments/015-cpp/RESULT.md)).

A gate can also pass only under conditions, and those conditions are part of the
result rather than a footnote to it. C reproduces at `-O2` **without debug
information**; with CodeView debug records the object embeds its own absolute
path and the full command line, which no flag removes. See
[experiment 008](../experiments/008-c-determinism/RESULT.md).

**And a gate has to be checked for covering what it claims.** 015's first
version verified vague linkage by looking for one mangled symbol in two objects
and found it in neither, because `-O2` inlines a one-line template and emits no
COMDAT. The byte comparison was passing throughout without ever reaching the
case. A gate now asks the general question — is any symbol defined in more than
one object — because a check that names what it is looking for can only answer
about the construct its author guessed.

## The resolution floor, which gate 2 does not give you

Gate 2 asks for a distribution instead of a single number. **A distribution
describes the runs it contains; it does not say what the instrument can tell
apart.** Two bands of three runs each can fail to overlap by chance, and
printing both bands reveals nothing about that - the reader sees two intervals
that do not touch and concludes a difference.

[025](../experiments/025-machine-resolution/RESULT.md) measured the floor on
one unchanging configuration, and **it is not a constant**: 20.7% in the
morning and **129.2%** the same evening, same harness, same `--jobs 4`, with
the median moving from 1471 ms to 3990 ms. A floor measured once is a sample
too.

**So the gate is not "measure the floor once and cite it". It is: measure the
floor in the same run, from the same unchanged configuration, and report every
difference against it.** 014 now does, which is why its own run reported 62.8%
rather than inheriting a stale 20.7%, and why three of its six rows came back
marked *not measurable*.

**And the floor is per build.** It is measured on one build of a few seconds. A
figure summed over many builds averages the noise down, which is why 020's
4.53x over **99 commits** is far better conditioned than any single-build
comparison and is not bounded by this at all. What is bounded is 014's loss
column: single builds, 7-35%, and the comment-in-header row **changed sign**
across three runs - +7%, +23%, -6.5%. A quantity that changes sign is not a
small effect measured imprecisely.

## Gate 2: Variance, not single numbers

**Every measurement is N runs with a reported distribution.**

On a phone, thermal state changes everything. A single run is not a measurement
and a single number is noise wearing the clothes of a finding.

- Report the distribution, not only a mean.
- Record thermal state and governor at the start and end of every run.
- Discard nothing silently. A discarded run is recorded with its reason.

### Every duration is serial unless it says otherwise

Added after [experiment 013](../experiments/013-concurrency/RESULT.md), which
measured what a parallel build does to these figures. Two things it established
and one it warns about:

- **Ratios transfer, wall times do not.** Extraction and compiling speed up by
  the same factor, so the ratios in 008 through 012 hold at any parallelism. The
  seconds in them are one-unit-at-a-time on one laptop, and a real build of the
  same fixture is about 2.5x faster. No duration in those results should be
  quoted as what a build costs.
- **Counts are parallelism-invariant.** A rebuild avoided is avoided whether you
  run one at a time or sixteen, which is why
  [012](../experiments/012-real-history-with-dependents/RESULT.md)'s 28% needed
  no defence.
- **A loaded machine cannot measure a ratio to 10%.** Five attempts at 013 gave
  medians that were not reproducible between whole runs, and one point varied by
  127% across its own five. A band per point and a refusal above 50% spread are
  now part of the harness, because the alternative is choosing the run that
  looks tidiest.

## Gate 3: Two axes on every change

**Measure the cost of compiling and the speed of the result.**

A change that halves the build and slows the produced binary is a loss.
Measuring one axis hides it, and the axis people measure is always the one that
flatters the change.

| Axis | What is measured |
| --- | --- |
| **Cost to produce** | Work done to compile: wall time, steps executed, steps avoided, peak memory, energy. |
| **Quality of output** | How fast and how small the result is, measured by running it. |

Both axes, every time, or the result is not reported.

## Before and after

The only valid comparison is against the [Collection](ARCHITECTURE.md) — frozen,
versioned inputs. A measurement against a moving input measures nothing.

Every before-and-after pair records:

- The Collection version.
- The full machine **Description**, including which caps were lifted.
- The thermal and governor state.
- The toolchain identity.

A pair whose two halves differ in any of these is not a pair. This is the rule
that the [Marginalia](ARCHITECTURE.md) exists to enforce, and it is the one most
likely to be skipped under pressure.

## Hardware measurement

Assessments produces claims about what a unit can do. Benchmarking is what turns
those into numbers, and the same three gates apply.

One lesson is already banked from the graphics unlock: the headline figure and
the useful figure are different. Compute-bound stages gained between a sixth and
a third; the bandwidth-bound stage gained nothing at all. Report the workload
alongside the number or the number means nothing.

## Reporting

- Only **PASS** or **FAIL**. No measurement means the test was wrong, not that
  the result is pending.
- A number is never reported without the workload, the machine state and the
  distribution it came from.
- Unfinished work of our own is never labelled as blocked.
