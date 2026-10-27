# Concept

## Six principles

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
