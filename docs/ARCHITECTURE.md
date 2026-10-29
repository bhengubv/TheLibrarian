# Architecture

Nine modules. The Catalogue is the product; the others exist to fill it and to
keep what is in it honest.

```
        Assessments ──────── Description ────────┐
     (what the machine is)                       │
                                                 ▼
        Collection ────────────────────────▶ Compilations
     (frozen test inputs)                        │
                            Units ───────────────▶│
                 (what one unit reads,           │ work units
                  where the language             │
                  will not say)                  │
                        Interface ───────────────▶│
                 (what a header publishes,       │
                  per declaration)               │
                        Citations ───────────────▶│
                 (who cites whom, and            │
                  what they read of it)          ▼
                                             Catalogue
                                   (identity ▸ outputs + interface)
                                                 │
                                                 ▼
                                           Benchmarking
                                      (two axes, N runs)
                                                 │
                                                 ▼
                                            Marginalia
                                   (measurement + machine state)
```

## Assessments

Inventories every hardware resource on a device, then determines for each one
whether its limit is physical or imposed.

Output is a **Description**: the measured truth about the machine, in a form
every layer above can consume. Not a datasheet, not a vendor declaration —
measurement.

The module reports two classes of limit and never conflates them. See
[ASSESSMENTS.md](ASSESSMENTS.md).

## Benchmarking

Before-and-after measurement, for the hardware and for the compiled output.

Owns three gates that the whole project depends on, documented in
[BENCHMARKING.md](BENCHMARKING.md):

- **Determinism.** Build the same input twice; outputs must be byte-identical.
  Passing for C#, Swift and C — each after turning off a different piece of
  embedded provenance, and C's pass holds only without debug information.
- **Variance.** Every number is N runs with a reported distribution. Implemented
  as `librarian measure`: a distribution needs at least two usable runs or it
  reports no measurement rather than a mean of one, a run that answered a
  different question than the arm asked is discarded *with its reason printed*,
  and volatile machine state is probed at both ends of every run — a run whose
  state moved is flagged and kept, because dropping the unstable ones would
  select for the quiet ones and report a spread the machine does not have.
- **Two axes.** Measure the cost of compiling *and* the speed of the result.
  Satisfied by construction on the recognition path, since what comes off the
  shelf is the byte-identical artifact the compiler produced — a proof rather
  than a measurement, and one that expires the moment this project generates
  anything itself.

It also answers principle 9, because a principle that has to be measured
continuously belongs in the tool rather than in a document. `librarian measure`
returns PASS or FAIL on it. See
[experiment 007](../experiments/007-variance/RESULT.md).

## Compilations

Front ends and lowering paths for the language range.

The contract is defined by the differences between languages, not by their
commonality. No language is the reference implementation that the others adapt
to. Specifically: C is not the shape of the system, and the fact that most
existing intermediate representations are C-shaped is a known failure to avoid,
not a precedent to follow.

A language is onboarded by supplying three things and nothing else:

1. **Identity.** How a unit of work in this language is reduced to an identity —
   what counts as its substance, and what is incidental. For C this is
   [Units](#units), and the answer took a measurement to settle.
2. **Interface extraction.** How to separate what dependents can see from what
   they cannot, so a change confined to the invisible part stops there. Swift and
   C# hand over an artifact; for C it is [Interface](#interface-extraction), and
   it had to be built.
3. **Lowering.** How the language reaches the target, consuming the Description.

If a language cannot be expressed in those three without widening them, the
contract is wrong and gets fixed. That is the point of running ten.

**C++ was the first real test of that, and the contract held.** Onboarding it
needed no fourth thing: identity and lowering came over unchanged, and interface
extraction needed four new rules inside the existing module rather than a new
shape ([015](../experiments/015-cpp/RESULT.md)). What it did expose is that
"interface extraction" has a part nobody had named — **which declarations in the
compiler's view are the author's, and which the reading unit caused to exist.**
C answers that with two flags. C++ answers it four ways.

## Units

What a single translation unit reads, in a language that will not tell you.

Swift and C# hand over a unit's inputs. C does not: a `.c` file's real inputs
are whatever the preprocessor pulls in, transitively, under the macros in force,
and `#if` decides that set. Only the preprocessor evaluates `#if`, so the answer
costs a compiler process however it is obtained.

Two schemes, both implemented, both safe — neither missed a real change in any
pattern at either Collection size:

- **closure** — the source plus every project header `-MM` says it opens, each
  hashed whole.
- **preprocessed** — the expansion itself, hashed as one thing.

The second is used, and the reason is that the first is **not cheaper**. `-MM`
runs the preprocessor too; it pays for an expansion and keeps a list of
filenames. With cost equal, precision decides, and the exact scheme wastes 160
rebuilds across 290 decisions where the conservative one wastes 258. Measured in
[experiment 009](../experiments/009-translation-unit-identity/RESULT.md).

**What neither scheme reaches is the point of the module's existence.** Add a
declaration to a shared header and every includer's expansion contains a new
line, so every key moves although no object does. That is not a flaw to be
fixed: the text really did change. It is the boundary of identity-over-inputs,
and crossing it means knowing which declarations a unit *uses* — interface
extraction, not identity.

## Interface extraction

Separating what dependents can see from what they cannot, where the language
provides nothing.

Swift emits a module interface and C# a reference assembly. C emits neither: a
header is pasted in as text, and the language has no statement of a translation
unit's public surface. This is the module the concept said does not exist, and
the kill criterion the project was built to test.

It asks two questions of the compiler's own AST rather than of a parser of our
own, because a second parser is a second opinion and the compiler's is the one
that counts:

- **What does this header publish?** One identity per declaration, over that
  declaration's own subtree, with positions and per-unit flags removed so that
  moving a declaration does not change it.
- **Which of those does this unit use?** The unit cites only those, so a change
  to a declaration it never refers to does not reach it.

Measured in
[experiment 010](../experiments/010-native-interface-extraction/RESULT.md): 2
wasted rebuilds across 290 decisions where hashing the whole preprocessed input
wastes 160, zero missed changes, and exact over the 49-unit program.

**Deriving a key costs about as much as compiling the unit**, and nothing about
the implementation changes that: `-fsyntax-only` alone is 83% of a compile on
these units, so the compiler's understanding is the work and code generation is
the cheap part. Serialising the AST — the cause the first result named — is 11%
of it.

So the key is not re-derived when it need not be. The Catalogue remembers
`fingerprint → key` over the bytes the key came from, and the compiler is asked
only when those bytes move. The steady state is **0.2% of a compile**, and every
change scenario costs less to decide than it avoids
([experiment 011](../experiments/011-when-to-derive/RESULT.md)).

**A cold build is at parity in the time anybody waits**, because the keys it
derives are needed by the *next* build and are derived off the critical path —
[experiment 014](../experiments/014-deferred-derivation/RESULT.md). Total
processor time is 2.25x: the work moved rather than went away, and both numbers
are reported for that reason.

**The two common cases are 4–6x cheaper than rebuilding.** Editing one
implementation file leaves every project header untouched, so 48 of 49
fingerprints still hit. That row was missing from every experiment until the
verdict was written, because all the change scenarios edited the shared header —
the one case where the over-broad fingerprint can answer for nothing.

**What remains a loss is the header change**, by 7% to 25%. Deriving a key costs
about what compiling one of these units costs, so spending 49 derivations to
avoid 49 compiles cannot win. No placement of the work fixes that — only sharing
the compiler's own parse, or translation units large enough that compiling
dominates parsing, and a five-line Collection cannot show the second.

Two things it will not do. It drops clang's own `isUsed` bit, which looks exactly
like the dependency relation and is not set for types, so trusting it would let a
struct field reordering move no key. And it refuses rather than guessing when a
type is spelled with its own source position in it, since that would put back
what dropping positions took out.

**C++ turned `isUsed` from a special case into the module's central problem.**
A reading unit can cause nodes to appear in a header's subtree, and C only ever
does it with flags. C++ does it structurally, and
[experiment 015](../experiments/015-cpp/RESULT.md) found four shapes of the same
fact — a usage flag, a template instantiation recorded as a child of its
template, a special member the compiler synthesised because some unit needed
one, and a `needsImplicit` bit saying it had not synthesised it yet. Each is
dropped, and each is safe to drop for one reason: what is dropped is derived
from what is kept. An instantiation is the pattern plus its arguments; a
synthesised copy constructor is a function of the fields. Nothing the author
wrote is in any of them.

All four were caught by the gate rather than by reading the compiler's
documentation, and until all four were fixed the tool **refused to key C++ at
all**. That is the intended behaviour and the reason the gate is a gate.

The walk therefore distinguishes a *scope* from a *declaration*. `namespace` and
`extern "C"` are walked through, so what a C++ header publishes is its
declarations rather than one identity per namespace. A class is not: `private`
controls name lookup rather than object layout, so a private field changes the
object's size and a virtual function changes its vtable. Every member is part of
what a class publishes, which is the ceiling for C++ and a property of the
language rather than of this module.

## Citations

What one piece of work depends on, and what it reads of it.

A scholar citing another work cites the published text, not the author's drafts.
If the author rewrites a paragraph without touching the sentence you quoted, your
citation still holds and your own work does not need rewriting.

That is the mechanism. A work's identity carries one `cite` per dependency,
holding the identity of the **interface** that dependency publishes — never its
artifacts. A dependency whose method bodies changed publishes the same interface,
so the dependent's identity does not move and the rebuild stops at the boundary.
A dependency whose public surface changed publishes a different one, so it does
move and the change propagates.

Projects are therefore visited dependencies first: a dependent cannot be
identified until it is known what its dependencies publish.

Two refusals, both expensive and both required. A citation that cannot be
resolved is an error rather than a shorter key, and a dependency whose interface
the Catalogue cannot name forces a rebuild. Being keyed on a dependency we cannot
describe is being keyed on nothing, and principle 7 does not care that the
alternative was cheaper.

Measured synthetically in
[experiment 006](../experiments/006-propagation/RESULT.md) — six of nine change
patterns stopped at the boundary — and on real history in
[experiment 012](../experiments/012-real-history-with-dependents/RESULT.md),
where 30 commits over an 8-project graph avoided 28% of the dependent rebuilds
the timestamp rule would do, and identity was never worse than timestamps on any
commit.

Two things bound the saving, and neither is a flaw in the mechanism. **Graph
shape**: a change reaches the leaf consumer almost always, so a narrow chain
ending in one root avoids less than a wide graph with independent leaves.
**Packaging churn**: a `<Version>` is genuinely visible to dependents, so a
version bump propagates correctly and saves nothing.

## Catalogue

The memory. Content-addressed, persistent, grows across runs, never starts empty.

A manifest records what a work produced *and which of those outputs is its
interface*, because the interface is what dependents key on and a work that
cannot name one cannot be cited.

Two properties do the work:

- A unit of work is keyed by its **identity** — the substance of its inputs, the
  command, the environment, and the Description of the machine it targets.
  Never by time, never by path, never by order of arrival.
- An identity that is **expensive to derive** is remembered against a cheap
  fingerprint of the bytes it was derived from, so the derivation runs only when
  those bytes move. Not a second cache: the key is a deterministic function of
  those bytes, so the fingerprint is the same question asked cheaply. Needed
  because a C translation unit's key costs a compiler process where a C#
  project's costs a file hash.
  The fingerprint therefore has to cover **the version of the rules that derive
  the key**, and did not until
  [experiment 015](../experiments/015-cpp/RESULT.md) caught it: a key is only a
  function of those bytes for a given version of the walk, so changing the walk
  served keys the old walk had computed and reported them as hits. Principle 7's
  silent failure arriving through the cache rather than through the compiler,
  and the second time in this project that a cache was the most dangerous
  component in it.
- Something already held is **recognised**, not recomputed. A work unit whose
  identity is present is returned from the shelf.

The Description belongs in the key. A result produced for a capped machine is not
a valid result for an uncapped one, and silently reusing it is the exact mistake
the project exists to stop.

## Collection

Frozen, versioned test programs per language, at several sizes. The control.

Before-and-after is meaningless without an unchanging input. The Collection is
pinned and changes only deliberately, with a version bump that invalidates
affected measurements rather than quietly mixing them.

It also carries the **change patterns**, and they are not the same set in every
language. In Swift and C# the interesting change is a method body, because the
saving is that the interface does not move. In C that case is already free, and
the expense is a shared header: a change to any line of it rebuilds every unit
that includes it, whether or not that unit could care. So C's patterns are
header-centred — a macro, a struct layout, a `static inline` body, a declaration
one unit uses and another does not — and the Collection is shaped so that each
can be attributed to exactly the units it affects.

C++ is where "not the same set" stops being a caveat. Its patterns are a
template body, a private member, an overload added to an existing name, a
`constexpr` body and a virtual function added to a class template — five cases
C has no vocabulary for. See [the C++ Collection](../collection/cpp/README.md).

**A fixture has to be checked for exercising the case it was built for.** The
C++ Collection was built to exercise vague linkage through a function template,
and at `-O2` the optimiser inlined it and emitted nothing, so the determinism
gate passed without ever asking the question
([015](../experiments/015-cpp/RESULT.md)). A polymorphic class template is what
survives, and the harness now verifies that some symbol really is defined in
more than one object rather than taking the fixture's word for it.

Once the determinism gate passes for a language, the Collection yields a ground
truth rather than an assertion: a unit genuinely needs rebuilding if and only if
its object file would differ, which is a fact on disk. The hand-written
expectation is kept alongside as a control, and the measurement wins. In
[experiment 008](../experiments/008-c-determinism/RESULT.md) it won twice, both
times against the assumption that a change to the source implies a change to the
object.

## Marginalia

Every measurement, bound to the exact machine state it was taken on — including
whether caps were lifted, which governor was active, and what the thermal state
was.

Without this, numbers from a capped and an uncapped machine get averaged
together and the dataset becomes worthless while still looking usable. This is
the module that makes the project honest, and it is the one most likely to be
skipped under time pressure.

## Interface

A librarian answers a query rather than processing a batch. An editor's language
server is a query interface over a program. That is the same shape — which means
the editor-facing interface is not something bolted on afterwards, it is the
interface the concept already implies.

Consequence: the query path is primary and the batch path is a caller of it, not
the other way round.

## What is deliberately not here

- No scheduler yet. Cost-in-every-dimension scheduling is principle 5 and it is
  real work. The original reason for deferring it — that it could not be
  measured before the determinism gate passed — expired when that gate passed
  for Swift and C#. It is deferred now because a scheduler for a system that
  cannot do interface extraction is polish on something that may not be worth
  building. See [PLAN-2.md](PLAN-2.md).
- No remote or shared catalogue. Single-machine first; the identity scheme is
  what makes sharing possible later, so getting identity right is the
  prerequisite and distribution is not.
