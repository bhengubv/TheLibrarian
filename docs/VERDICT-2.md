# Plan 2 — the verdict

Plan 2 item H. The plan was written to try to kill the project, against
[kill criteria](CONCEPT.md#kill-criteria) fixed before any code existed so they
could not be renegotiated afterwards.

## The question the plan existed to answer

> **Interface extraction does not hold for native code.** If what dependents can
> see cannot be separated from what they cannot, with confidence, for C and C++,
> then the piece that makes this worth building is not available.

**PASS, for C. The criterion does not fire.**

Measured in
[experiment 010](../experiments/010-native-interface-extraction/RESULT.md).
Declaration-level identity over the compiler's own view of a translation unit:

| | Wasted rebuilds, of 290 decisions |
| --- | --- |
| Whole-file hashing | 258 |
| Hashing the exact preprocessed text | 160 |
| **Declaration-level identity** | **2** |
| What the compiler actually did | 28 — the floor |

Zero missed changes in any pattern at either Collection size. Exact on all five
patterns of the 49-unit program: 245 decisions, no waste. Both of the patterns
this plan called the money are reached — a declaration added that nothing calls
moves nothing, and a declaration changed that two units use moves exactly those
two.

"With confidence" needed three gates before precision meant anything, and all
three hold: our own keys are stable between runs, a declaration's published
identity does not depend on which unit the compiler was asked about, and no
scheme ever missed a real change.

## The other three criteria, with the numbers

**Content identity catches almost nothing — does not fire.**
[Experiment 012](../experiments/012-real-history-with-dependents/RESULT.md)
replayed 30 real commits of CircleAI over an 8-project graph: the timestamp rule
would do 102 project-builds, identity did 73, so **28% were avoided** — and
identity was never worse than the timestamp rule on any commit. Three commits
left the entire graph recognised, one of them in 0.4 s against about 25.

**Toolchains are not deterministic enough — does not fire, 3 of 10.** C#, Swift
and C all reproduce byte for byte, each after removing a different piece of
embedded provenance: a commit hash stamped by SourceLink, a compiler version
written into a module interface, and in C a wall clock written into every object
file's COFF header. C's pass holds at `-O2` **without debug information**;
CodeView records embed the object's own path and the full command line, which no
flag removes. [Experiment 008](../experiments/008-c-determinism/RESULT.md).

**The bookkeeping costs more than it saves — fires, for C, in half.**

This is the one that is not clean, and the plan says a stop is reported as a FAIL
with the measurement attached rather than as a pivot.

- Steady state: **0.2% of a compile**, 439x cheaper than deriving the key, and
  all six change scenarios cost less to decide than they avoid
  ([011](../experiments/011-when-to-derive/RESULT.md)).
- A first build: **62% extra** as written here, and that figure was wrong. It
  was measured against a shell loop slower than the compiler; like for like it
  is **134%**, corrected in [011](../experiments/011-when-to-derive/RESULT.md).
  A cold build was then brought to parity by deriving the keys off the critical
  path ([014](../experiments/014-deferred-derivation/RESULT.md)) — but the
  header-change case costs more to decide than to rebuild, which the original
  figure had hidden.

The cause is measured, not guessed: the object and the AST come from two
separate compiler invocations, so a cold C build parses every unit twice.
`-fsyntax-only` alone is 83% of a full compile on these units, so the parse is
the work and there is no implementation trick that makes asking cheap. One parse
producing both the object and the key is not available to a caller of
`clang -c`.

**So the project's own measurement says its native path is not yet worth
running on a cold tree.** That is the honest state and it is not softened here.

## C++, on paper

The plan requires C++ to be answered in the manner of Plan 1's contract
validation, and to say plainly that it was reasoned about rather than measured.
**Nothing in this section was measured. No C++ was compiled.**

> **Measured since, and this section held.**
> [Experiment 015](../experiments/015-cpp/RESULT.md) compiled C++ against the
> three gates and eleven change patterns. The mechanism transfers, nothing
> missed a real change, and the ceiling is lower with a number on it: **9 wasted
> rebuilds of 55**, against 37 for hashing the preprocessed text. Both
> predictions this section wrote down to be wrong about were right — the
> private-member row moved every unit that constructs the class and no other,
> and the overload row moved every user of the name and no object at all.
>
> Two things it did not anticipate, both in the same direction. **The fold on an
> overload name propagates a type dependency**: a unit that names no class at
> all cites `Rect` through `describe`'s folded identity, and moves with it.
> And **templates were not the problem** — all three rows that touch them are
> exact. The ceiling is set by a class being published whole and an overload set
> being folded, which is this section's third and first bullets rather than its
> premise about templates.
>
> It also cost four defects in the walk, none of which this section foresaw. The
> reasoning about *what C++ publishes* was sound; what it missed was that a
> reading unit can cause nodes to appear in a header's AST, and that C does that
> only with flags.

### The mechanism transfers without widening

Declaration-level identity asks the compiler for its view of a translation unit,
takes one identity per declaration from its own AST subtree, and has each unit
cite only what it uses. None of that assumes C. clang parses C++ into the same
AST shape, and the three gates — stable keys, a published surface independent of
its reader, no missed changes — are language-agnostic.

One property of the C implementation turns out to be what makes C++ safe, and it
was not put there for C++. Declarations sharing a name are **folded into one
identity** rather than kept separately — written for C's forward-declaration
case. In C++ that is exactly what an **overload set** requires: adding
`foo(double)` next to `foo(int)` can change which function an existing call
resolves to, so a unit that calls `foo` at all must rebuild. Because the name's
identity folds every declaration of it, adding an overload moves that identity
and every user of the name is rebuilt. Correct, and not by luck — the same
reasoning that made redeclarations fold is the reasoning overload sets need.

It also means **C's best row does not transfer**. In C, a declaration added that
nothing calls moves nothing. In C++, adding an overload to an existing name
moves every unit that uses that name, because it may have changed what their
calls mean.

### The ceiling is lower, and the reason is the language

The expectation in the plan was that templates would be the problem. They are
one of four, and the general statement is sharper than the template case alone:

**In C++, far more of the implementation is genuinely part of the interface.**

- **Templates.** A template body in a header is instantiated in the consumer's
  translation unit, so the body really is needed by dependents. Changing it
  genuinely changes what every instantiating unit produces. The mechanism
  handles this correctly and saves nothing, exactly as it handles C's
  `static inline`.
- **`inline` and `constexpr` bodies, and in-class member definitions.** Same
  shape. A `constexpr` function must be visible to be evaluated.
- **Private data members.** This is the one worth stating loudly: **`private` is
  not a compilation boundary.** It controls name lookup, not object layout.
  Adding a private field changes the size and layout of the class, so every unit
  that constructs, sizes or embeds it must rebuild — even though no consumer's
  code can name the field. "What dependents can see" is not "what is public".
- **Default arguments** are substituted at the call site, so they are the
  caller's business too.

None of these is a failing of extraction. Each is a case where the thing that
changed is genuinely visible, and a mechanism that stopped the rebuild would be
serving a wrong answer. **The honest form is that C++ reaches a lower ceiling
than C by the nature of the language, not by any weakness in the mechanism** —
and that is a result, not an excuse.

### Two places C++ does better than C

- **C++20 modules.** `import` gives a real module interface unit, and a compiler
  emits a binary module interface for it — an actual artifact stating the
  surface, which is what Swift has and C does not. A codebase on modules moves
  from "harder than C" to "as easy as Swift", and the extraction work is reading
  an artifact rather than reconstructing one.
- **Pimpl, and `extern template`.** Both exist to create a real boundary where
  the language does not give one, and both would restore the saving: a Pimpl
  class's private state is not in the header, and `extern template` moves
  instantiation out of the consumer. **So the benefit is partly a property of how
  the codebase is written**, which is not something this project can claim credit
  for or be blamed for, and it should be said before anyone measures a template-
  heavy tree and concludes the mechanism failed.

### What would have to be measured to turn this into a result

A C++ Collection with the change patterns that matter there — a template body
changed, a private member added, an overload added to an existing name, a
`constexpr` body changed — against the object-byte ground truth, exactly as
[008](../experiments/008-c-determinism/RESULT.md) and
[010](../experiments/010-native-interface-extraction/RESULT.md) did for C. Plus
the determinism gate, which C++ has not passed and which has its own sources
beyond C's.

Until that exists, the C++ paragraph above is reasoning and is labelled as such.

## A known imprecision, recorded rather than found later

Folding a name's declarations happens in source order, so **reordering two
declarations of the same name changes that name's identity** and rebuilds every
unit that uses it. Reordering *different* declarations is free — each has its own
identity and the citation list is sorted — which is what
[010](../experiments/010-native-interface-extraction/RESULT.md)'s
`02-header-reorder` row measures at 0 of 5.

In C a name is rarely declared twice, so this costs nothing in practice. In C++,
reordering an overload set would rebuild its users for no reason. Fixable by
folding a sorted set of declaration bodies rather than the source sequence, and
not fixed, because nothing has measured that it matters.

## What Plan 2 did not answer

- **The cold build.** Measured, failing, and left open. The only fix that does
  not parse twice is producing the object and the key from one parse, which means
  owning the front end rather than driving it.
- **C++ measured.** See above.
- **The other seven languages.** Rust, Kotlin, Python, Java, ArkTS, Go are
  untouched by this plan, deliberately.
- **A real C tree.** [012](../experiments/012-real-history-with-dependents/RESULT.md)
  replayed real history for the managed path. No C project's history has been
  replayed, so C's 2-of-290 precision is measured on synthetic change patterns
  and its real-world rate is unknown.
- **Scheduling, the query interface, and any lowering of our own.** All excluded
  by the plan and still excluded.
- **Concurrency.** Every figure in this plan is one unit or one project at a
  time. A build that compiles sixteen things at once changes the arithmetic on
  both sides of every comparison here.

## The exit condition

Plan 2's exit condition was *"a PASS or FAIL on interface extraction for native
code, measured on C, with a distribution behind every number and a figure for
what the shelf costs."*

**Met. PASS.** The piece the concept said does not exist for native code exists,
is precise to within 2 wasted rebuilds of 290, and never served a stale answer.

And the thing that nearly nobody would have predicted at the start: **the hard
half was the easy one.** Separating what dependents can see from what they
cannot — the part the concept called the reason to build this at all — works.
Paying for it is the open problem, and the project's own principle 9 verdict
currently returns a failure for C on a cold tree.

What follows depends on that, not on this verdict. A scheduler
([principle 5](CONCEPT.md)) is the obvious next plan and was deferred on the
ground that it would be "polish on something that may not be worth building" —
that ground has moved, but a scheduler over a native path whose header-change
case costs more to decide than to rebuild would be polish on something that is
not yet worth running. The honest
next plan is the one the cold build points at.

That is [Plan 3](PLAN-3.md). It turns out to be smaller than "own the front
end": clang's `-add-plugin` runs a plugin action *in addition to* the default
one, so the key can be computed during the same parse that emits the object,
with no fork and no parser of our own. Plan 3 also puts a question ahead of that
fix which this verdict cannot answer — **every number in Plans 1 and 2 was
measured one unit at a time**, and nobody builds that way.
