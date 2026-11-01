# Concept

## Why this exists

This is not a performance project. The numbers are the argument, not the point.

Three ceilings, found in the same month, none of them physical: a 1976 rebuild
rule still live in the tools that run our builds, firmware caps hiding
capability that was present in the silicon all along, and accelerators sitting
idle for want of a driver path. What they have in common is not a technical
failure. It is that once a position is held, withholding pays better than
advancing.

Nokia held the hardware, the operating system and the distribution, so the
rational move was to ration. That broke open in about eighteen months, and what
followed moved further in five years than the decade before it had. Then the
disruptor finished building its own enclosure — no sideloading, a toll on every
transaction, nothing serviceable — and the phone has been the same phone ever
since. Twenty years on we are at the same point in the cycle, and this time no
competitor is coming. The only thing that has forced any opening at all was
legislation: partial, and in one region.

The graphics unlock is the clue, because it is the first time the gap has been
*measurable*. Withholding is normally invisible — you cannot measure a
counterfactual, so you never learn what your machine could have done. Here
somebody put a number on it. Identical silicon, half the capability, five years.

The loss compounds, which is why it reads as stunting rather than inefficiency.
Half the rate is not half the work; it is half the iterations, and iterations
are the unit of progress in anything that advances by trying things. It was also
means-tested in reverse: pay ten thousand and receive the capability, buy
second-hand and be denied half of your own hardware. That is the exact inversion
of how a technology is supposed to spread.

And the deepest cost appears in no benchmark, because it is the work nobody
started. People calibrate what they attempt against what their equipment appears
able to do. Cap the equipment and you cap the ambition — the experiment that was
never run leaves no trace. The limit is put into the firmware first, and then it
becomes the expectation.

So the purpose is access, not speed. Measure what you already own, take what was
always yours, and give the method away so that it cannot be enclosed again. The
licence and the Assessments module are the same decision, made twice.

## Nine principles

### 1. A machine that knows itself

The device does not report what it is permitted to be. It reports what it is.
Every unit, every real rate, discovered by measurement rather than read off a
declaration. Discovery, not datasheet.

### 2. Truth as the input to everything above

That measured self-description is what every layer above optimises against.
No layer is allowed to hold its own private, inherited belief about the machine.
One truth, propagated.

This is not a performance concern, it is a correctness concern. A compiler is a
target description plus a cost model. Cap the hardware and both inputs are
corrupted — the compiler then does its job perfectly, against a machine that
does not exist. If half-precision issue rates are capped, the cost model says
those paths are slow, so different tiling is chosen, different vectorisation,
sometimes the fast units are avoided altogether. The generated code is optimal
for the lie. And a unit the compiler believes is absent cannot be targeted at
any optimisation level.

Profile-guided and autotuned builds are worse: they *measure* the capped machine
and bake the cap into the chosen kernels permanently. The cap outlives itself
inside the artifact, and ships.

### 3. Identity, not chronology

Work is recognised by what it *is*, never by when it happened.

Time is the wrong primitive and always was. It was adopted because it was cheap
to read, not because it was correct. Identity means a thing that has not changed
cannot cause anything to happen — ever, regardless of what any clock says.

### 4. One system, not two that forget each other

The thing that translates and the thing that organises the translating are the
same system, and it remembers.

Today these are two programs that refuse to talk. The build system knows nothing
about what is *inside* a file. The compiler knows nothing about the graph. Every
rebuild throws away everything the compiler learned last time. That boundary is
the real inherited artifact; timestamps are only its most visible symptom.

### 5. Cost in every dimension, not one number

Work is scheduled against what it actually consumes — compute, memory,
bandwidth, heat, contention — not against a single count of jobs.

A build of fifty thousand steps scheduled by one integer cannot distinguish a
200MB compile from a 2MB copy, cannot tell a physical core from a sibling
thread, and has no notion of cache pressure. Two compilers placed on one
physical core evict each other's working set; the work is memory-bound, not
arithmetic-bound, so the parallelism that looks free is not.

### 6. Universality as a vantage point, not a compromise

Breadth across many languages and many targets is what reveals which
distinctions are real and which are one grammar's accident.

Someone who speaks twenty languages is not worse at any of them than the person
who speaks one. They are better at nineteen, roughly equal at the twentieth, and
they can see structure the monolingual speaker cannot — who mistakes their own
accidents for the shape of thought. The breadth is the expertise.

The common objection is that a universal compiler cannot be optimal. It smuggles
in a baseline that has never existed: there is no optimal compiler at all, for
any single language. The honest comparison is universal against specialised, and
it is not close.

### 7. Never serve a wrong answer

This whole system is a recognition engine, and recognition has two failure modes
that are not equal.

Failing to recognise something costs a recompile. Recognising something
*wrongly* serves a stale artifact, says nothing about it, and ships.

Every later decision about identity trades against this asymmetry, so it is
stated here rather than left to whoever is at the keyboard on the day. A
librarian who confidently hands you the wrong manuscript is worse than one who
says the shelf is empty.

The operational form: **when a property is recovered by inference rather than
read from the source, and certainty is not available, the answer is "changed".**
Languages that tell us less do not get a worse version of the answer. They get a
more conservative one — fewer things recognised, nothing wrongly recognised.

### 8. Degrade, never fail closed

A cold catalogue, no network, an unaudited machine, a toolchain that fails the
determinism gate — in every one of those cases the system still builds. Worse,
but it builds.

Nothing in this design may become a dependency whose absence stops work. The
value is additive by construction: with nothing in the catalogue, the behaviour
is exactly the status quo, and everything above that is earned.

### 9. The system must be cheaper than what it replaces

Hashing, storage, lookup and bookkeeping are real costs. A catalogue that costs
more to consult than the work it avoids is a loss wearing the clothes of an
optimisation.

This is a principle rather than an implementation note because it has to be
measured continuously, not discovered late. The librarian must be cheaper than
the clerk, with a number attached.

## The librarian

The specification is better stated as a person than as a system.

- **Polyglot by nature, not by accommodation.** Many languages held as a matter
  of course, because breadth is what produces the insight.
- **Recognises what is already held.** A work arrives; the librarian sees it is a
  copy of something on the shelf and does not copy it again. By substance, by
  recognition. The catalogue is ordered by subject and author, and the order of
  arrival is simply irrelevant.
- **The catalogue persists and grows.** Each librarian inherits it. Nobody starts
  with an empty room.
- **Answers a question, not a batch.** Someone asks what is known about a thing;
  the librarian finds or derives exactly that and leaves the rest untouched.
  Nothing is processed because it happened to be in the pile.
- **Records the loss in a translation.** A rendering is never passed off as the
  original. Both are kept and the difference is part of the catalogue.
- **The marginalia are the point.** A manuscript carries its accumulated
  corrections, and the next copyist inherits them. Every measurement stays
  attached to the work.
- **Knows the shape of the whole collection.** What is missing, what is
  duplicated, what contradicts what.

What we have today is the opposite: a clerk who arrives each morning with no
memory, is handed a stack sorted by the date stamped on the envelope, copies
every page whether or not an identical copy sits on the shelf behind him, speaks
one language, and burns the shelf when he leaves.

## Non-goals

Four lines that save a month of scope drift.

- **Not a package manager.** Dependency resolution and distribution are someone
  else's problem and a famously large one.
- **Not a new language.** Nothing here requires anybody to write anything
  differently.
- **Not a distributed build farm.** Single machine. Sharing a catalogue between
  machines was considered and dropped: the machine Description is part of an
  identity, so cross-machine reuse hits almost nothing by construction, and it
  imports the entire supply-chain trust problem for an unmeasured benefit. It
  can return later as a proposal with a number attached.
- **Not a replacement for every toolchain on day one.** Existing compilers are
  driven as they are, for as long as that answers the question.

## Kill criteria

What result would prove this wrong. Written before building, so that it cannot
be renegotiated afterwards.

- **Content identity catches almost nothing.** If, measured against the
  Collection on real change patterns, recognising work by content rather than by
  time avoids only a marginal share of the work, the central claim is false and
  no amount of engineering rescues it.
- **Interface extraction does not hold for native code.** If what dependents can
  see cannot be separated from what they cannot, with confidence, for C and C++,
  then the piece that makes this worth building is not available.
- **The bookkeeping costs more than it saves.** Principle 9, failing.
- **The toolchains are not deterministic enough to build on.** If the same input
  cannot be made to produce the same output, identity has nothing to key on.

Any of these is a stop, reported as a FAIL with the measurement attached. Not a
pivot, not a reframe.

### Where they stand, 2026-10-31

The wording above is not edited — that is the point of writing it first. This is
a status, recorded here because a reader of this file alone would otherwise not
know that one of the four has fired.

| Criterion | Status |
| --- | --- |
| Content identity catches almost nothing | **Does not fire.** [012](../experiments/012-real-history-with-dependents/RESULT.md) replayed 30 real commits over an 8-project graph and avoided 28% of the dependent rebuilds the timestamp rule would do — 29 of 102 project-builds — with identity never worse than timestamps on any commit. Three commits left the whole graph recognised. The ceiling is set by graph shape and by packaging churn: a `<Version>` bump is genuinely public and propagates. |
| Interface extraction does not hold for native code | **Does not fire, for C or C++, and for C on two platforms.** [024](../experiments/024-linux-precision/RESULT.md) reproduced 010 against glibc to the unit: 2 wasted of 290, the same 28 units genuinely moved. The Collection's only system include is `<stdio.h>`, so it is a weaker result than exact agreement suggests. [010](../experiments/010-native-interface-extraction/RESULT.md): declaration-level identity over the compiler's own AST wastes 2 rebuilds across 290 decisions against 160 for reading the whole input, with no missed changes. [015](../experiments/015-cpp/RESULT.md) measured C++ and the criterion does not fire there either — 9 wasted of 55 against 37 for reading the whole input, zero missed changes — but the ceiling is about four times C's, and templates were not the cause: a class is published whole and an overload set folds under its name. Template-*heavy* code remains unmeasured. |
| The bookkeeping costs more than it saves | **FIRES, for C on real history. Passing for C#.** For C# consulting the shelf is 1313x cheaper than the work ([007](../experiments/007-variance/RESULT.md)) and 28% of dependent rebuilds are avoided over real history ([012](../experiments/012-real-history-with-dependents/RESULT.md)). For C, measured over 99 real commits of libuv with both rules run and alternated ([020](../experiments/020-replay-measured/RESULT.md)): identity costs **4.53x the wall time and 4.89x the processor time**, and a shared-header edit is **4.56x worse** rather than the 7–25% measured on the Collection - none of which is reliably measurable, since [025](../experiments/025-machine-resolution/RESULT.md) found this machine's resolution floor ranging from **20.7% to 129%** within one day, and the comment-in-header row changing sign across three runs. Precision is not the problem and cannot be the fix — identity wastes 34.7% of its rebuilds where the timestamp rule wastes 82.4%, and still loses, because the cost is paid per question asked. **A derivation must get 5.6x cheaper.** The earlier figures from [014](../experiments/014-deferred-derivation/RESULT.md) hold for the Collection and are restated in [Plan 4's verdict](VERDICT-4.md#what-has-to-be-restated-from-plans-1-to-3). |
| The toolchains are not deterministic enough | **Passing, 4 of 10, and now on two platforms.** C#, Swift, C and C++, each after removing a different piece of embedded provenance; C's holds without debug information ([008](../experiments/008-c-determinism/RESULT.md)) and C++ needed the same single flag C did, with vague linkage and template instantiation contributing nothing ([015](../experiments/015-cpp/RESULT.md)). C on **Linux** needs no flag at all ([023](../experiments/023-linux-determinism/RESULT.md)) — ELF has no field for the clock that COFF carries — and debug information leaks the working directory on both platforms. |

The honest summary is that the piece everyone expected to be impossible works,
and the part nobody worried about — paying for it — is where this fails. One of
the four criteria now fires.

**And [Plan 5's verdict](VERDICT-5.md) narrows the claim rather than the
mechanism.** Five routes were measured for bringing a derivation under a compile
and none that this project can assume reaches it. The reason is not only that
deriving is dear: a precompiled header made libuv's median unit compile 44%
faster and its extraction 34% faster, so the ratio got **worse**. The compile
cost is on the other side of the inequality and this project does not control
it. What the measurements support is **"content identity is worth running where
compiling is expensive"** — and libuv at `-O2`, small C units over a large
system-header surface, is close to the worst fixture available for proving it.

**The unmeasured question has been measured, and it went the wrong way.** This
paragraph previously called the loss "a narrower problem than it looked" and
named one open question: whether editing a shared header behaves the same on
units larger than five lines. It does not behave the same — it is **four times
worse**, because a derivation is a parse *plus* serialising an AST that is 90%
Windows SDK, and neither half scales down with the unit.
[Plan 4's verdict](VERDICT-4.md) is the FAIL with the measurement attached.

**What has been consistently wrong is the measurement rather than the
mechanism.** Across three plans: a lucky run read as a determinism pass, a
`dotnet --version` call costing 100x a recognition, two baselines that were
shell loops, a baseline measured outside its own comparison, and a scenario set
that omitted the commonest change anyone makes. Every one was caught, and none
of them was caught by reasoning — they were caught by a figure that looked
wrong.

Plan 2 is finished and its verdict is [VERDICT-2.md](VERDICT-2.md), whose C++
section was reasoning and has since been measured by
[015](../experiments/015-cpp/RESULT.md) — which found its conclusions right and
its premise about templates wrong.

Plan 3 is finished too, apart from two items blocked on decisions that are not
ours to make, and its verdict is [VERDICT-3.md](VERDICT-3.md): all three
stopping criteria pass, and the exit condition is **half met**, because no real
C tree has been replayed.

## What exists, and what does not

Being precise about this is practical. Treat the whole field as greenfield and
the first month goes on rebuilding things that already work.

### Already exists and ships

- Content-based rebuild stopping, as an opt-in in existing build tools.
- Compilation caches keyed on preprocessed source, compiler and flags.
- Remote action caching: hash an action, ask a server whether anyone has run it.
- Fully content-addressed build systems.
- Multi-level intermediate representations with per-dialect lowering, built by
  people who had already failed at a single universal representation.
- Compilers derived by specialising an interpreter — the 1971 result, in
  production.
- Interface-only rebuilding for one managed language: strip the method bodies,
  hash what remains, and a body change never touches anything downstream.

### Does not exist

- Interface-only rebuilding for native code. Change a one-line function body in
  a header today and every dependent translation unit recompiles, although
  nothing they depend on changed.
- Code generation that accounts for simultaneous multithreading. Every
  production scheduling model assumes the core belongs exclusively to its
  thread. Simultaneous multithreading reached consumer silicon in 2002.
- A build scheduler that knows physical cores from sibling threads, or an
  action's memory footprint, instead of one integer.
- Persistent compiler incremental state shared across a whole build rather than
  within one invocation.
- A hardware capability audit as a standing first step before any build.

### And the assembly does not exist

The parts above are lying in unrelated projects that do not talk to each other,
because people solved local problems. Nobody holds the idea that a build should
begin by asking the machine what it actually is and carry that truth all the way
up. The concept has no owner.
