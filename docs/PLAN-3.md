# Plan 3 — making the native path worth running

Plan 1 proved the idea where a language is generous. Plan 2 tried to kill it and
failed on the criterion everyone expected to fire, while a criterion nobody
worried about fired instead. [VERDICT-2.md](VERDICT-2.md) is the record.

So this plan has one subject, and it is not a new capability. It is the measured
failure Plan 2 left behind.

## The one number this plan has to move

**A cold C build costs 62% extra.**

Principle 8 promises that a cold catalogue behaves exactly like the status quo.
`librarian measure`'s own principle 9 verdict allows 25% for a build that
recognises nothing. 62% fails both, and the cause is measured rather than
guessed: the object and the AST come from two separate compiler invocations, so a
cold build parses every unit twice. `-fsyntax-only` alone is 83% of a full
compile ([011](../experiments/011-when-to-derive/RESULT.md)), so the parse *is*
the work and there is no implementation trick that makes asking cheap.

Everything else in this plan either threatens that number's meaning or tests
whether the fix generalises.

## What is already known about the fix, and what is not

The obvious conclusion from Plan 2 was "own the front end". Before writing a
plan around that, the cheaper routes were checked, because a plan premised on
the largest possible answer is a plan that cannot be wrong early.

**clang already supports what is needed.** `clang -cc1 -add-plugin <name>` runs
a named plugin action *in addition to the default action* — one invocation, one
parse, both the object file and whatever the plugin computes. That is exactly
"one parse, two products", and it needs no fork of clang and no parser of our
own. This is a much smaller piece of work than owning a front end, and the plan
is shaped around testing it first.

**But not on this host, yet.** The clang in use is the one shipped with the Swift
toolchain, and it carries `libclang.dll` and no clang or LLVM development
headers. A plugin has to be built against the headers of the *same* LLVM version
that loads it — 21.1.6 here — and that ABI match is not negotiable.

So item A has a precondition that is an environment decision rather than
engineering, and it is named here rather than discovered halfway: **a clang with
matching development headers has to exist somewhere, and obtaining one must not
modify any existing build environment.** That is a decision to be asked for, not
taken.

**Two routes already ruled out by measurement:**

- **libclang alone.** The C API can parse in-process and hand us an AST, which
  removes the 12 MB of JSON and the subprocess. [011](../experiments/011-when-to-derive/RESULT.md)
  priced those at 11% and a process each. It cannot emit an object, so the unit
  is still parsed twice and the 62% becomes perhaps 50%. Not enough, and worth
  recording so nobody spends a week finding that out.
- **Deriving the key from the object instead of the AST.** The object exists
  anyway, and its relocations name the external symbols the unit references —
  which looks like a free use-set. It is not: a struct's layout is not a symbol,
  so a unit that depends on `struct rect`'s field order appears to depend on
  nothing. That is a false negative, which is the one failure principle 7 exists
  to prevent, so this is rejected on correctness rather than on cost.

## The graph

```
  B. Concurrency ──────────▶ (validates or invalidates every number so far)
     (does the problem        │
      exist in parallel?)     │
                              ▼
  A. One parse, two ──────────┬──────────▶ E. Verdict
     products (the decider)   │
                              │
  C. Real C history ──────────┤
     (012, for the native     │
      path)                   │
                              │
  D. C++ measured ────────────┘
     (Collection, gate,
      change patterns)
```

**Two roots: A and B. B goes first**, and the reason is the point of the whole
exercise: if the problem does not exist in the regime people actually build in,
the plan is aimed at nothing.

**B is done, and the premise holds.**
[Experiment 013](../experiments/013-concurrency/RESULT.md): extraction
parallelises exactly as well as compiling — both 2.5x from 1 job to 8 on four
physical cores — so the cold tax is flat at 90–97% across every level, with
every band overlapping. The best case at any parallelism is 83%, against the 25%
principle 9 allows. Item A is aimed at a real problem.

## The work

### B. Concurrency — does any of this survive a parallel build? — **done**

> **Yes, and nothing published has to be withdrawn.** Measured in
> [experiment 013](../experiments/013-concurrency/RESULT.md).
>
> The cold tax is **unchanged by parallelism**: 90–97% at 1, 2, 4, 8 and 16
> jobs, every band overlapping, because extraction and compiling speed up by the
> same 2.5x. That was not a safe assumption — extraction parses megabytes of
> JSON on our own thread rather than in a compiler process, and could have
> scaled differently.
>
> The **warm consult holds**, which was the thing most at risk: 0.12% to 0.25%
> of a compile at every level, with wall time improving to 8 jobs. Mild
> contention is visible past the machine's thread count and is named rather than
> rounded away. Principle 9's pass for the steady state survives.
>
> [012](../experiments/012-real-history-with-dependents/RESULT.md)'s 28% needed
> no defence: it is a count of project-builds, and a build avoided is avoided at
> any parallelism. What does change is how **wall times** in 008–012 should be
> read — all serial, and a real build of the `large` fixture takes 1240 ms
> rather than 3070.
>
> The measurement was harder than the result. Five attempts; the medians are not
> reproducible between whole runs and one point varied by 127% across its own
> runs. The harness now carries a band per point and **refuses to report a trend
> when a point's spread exceeds 50%** — three of the four attempts that produced
> bands pass that guard and all three reach the same conclusion, which is the
> claim, rather than any one run's numbers.


### B. Concurrency — the original statement

**Every figure this project has produced is one unit or one project at a time.**
Nobody builds that way. A real build compiles sixteen things at once, and that
changes the arithmetic on both sides of every comparison already made.

Three specific things to measure, on `large` and on the CircleAI graph:

- **Does extraction parallelise as well as compiling?** Both are mostly
  compiler processes, so plausibly yes — but extraction also reads and parses
  12 MB of JSON per unit that includes a system header, which is our work on our
  thread, and that may not scale the same way.
- **Does the 62% hold at 16-way?** It could improve, because the second parse
  overlaps with the first build's tail. It could worsen, because twice the
  processes compete for the same cores.
- **Does the steady state hold?** A 0.2% consult is a file hash and a lookup.
  Under contention, 232 of them against a shared catalogue directory may not be
  0.2% any more, and the fingerprint index has never been touched by two
  processes at once.

This item can **invalidate the plan's premise**, and that is why it is first
rather than last. A result that says "serial measurement overstated the problem"
is as valuable as one that says it understated it.

Depends on: nothing.

### A. One parse, two products — the decider

Build a clang plugin that computes a translation unit's declaration-level key
during the same parse that produces its object file, via `-add-plugin`.

Success is specific and already has its number: **a cold C build costing under
25% extra**, which is the bar `librarian measure` already enforces for C#, and
ideally near zero because the parse is shared rather than repeated.

What has to be established on the way:

1. **A clang with matching development headers**, obtained without touching any
   existing build environment. An environment decision, to be asked for.
2. **The plugin produces the same key the subprocess path does.** Byte-identical
   against [010](../experiments/010-native-interface-extraction/RESULT.md)'s
   output on the whole Collection, or the plugin is a second opinion rather than
   the same mechanism made cheap. This is the gate, and it is cheap: both paths
   exist, so they can be compared directly.
3. **The object is unaffected.** `-add-plugin` is documented as running in
   addition to the default action; that it does not perturb codegen must be
   checked by comparing object bytes with and without the plugin, because
   [008](../experiments/008-c-determinism/RESULT.md) is what makes that
   comparison meaningful and it would be absurd not to use it.

Depends on: B, for the target number to be the right one.

### C. Real C history — 012, for the native path

[Experiment 012](../experiments/012-real-history-with-dependents/RESULT.md)
replayed real history and avoided 28% of dependent rebuilds — on the managed
path, where the toolchain hands over an interface artifact.

C's precision figure, 2 wasted of 290, is measured on **synthetic change
patterns on a five-line Collection**. What a real C codebase's history does is
unknown, and the gap between "exact on nine hand-chosen patterns" and "N% on
real commits" is exactly the gap Plan 2 closed for C# and left open for C.

The replay machinery is currently .NET-shaped: `replay --graph` walks
`ProjectReference` edges and shells `dotnet build`. For C it needs a unit graph
rather than a project graph, and the stale closure becomes per translation unit.

Needs a real C repository with history. **Which one is a decision, not a
guess** — it has to build at every commit in range with one declared toolchain,
which is a stronger requirement than it sounds and is why this item names it as
a precondition.

Depends on: nothing technically. Worth more after A, because replaying a path
that costs 62% to start measures a configuration we intend to change.

### D. C++ measured

[VERDICT-2.md](VERDICT-2.md#c-on-paper) answers C++ on paper and says so. It
concludes that the mechanism transfers without widening and that **the ceiling
is lower because more of C++'s implementation is genuinely part of its
interface** — templates, `inline` and `constexpr` bodies, default arguments, and
private data members, since `private` controls name lookup rather than object
layout.

That is reasoning. Turning it into a result needs what C got:

- A **Collection** with C++'s own change patterns: a template body changed, a
  private member added, an overload added to an existing name, a `constexpr`
  body changed, a public method body changed in a `.cpp`.
- A **determinism gate**, which C++ has not passed and which has sources beyond
  C's — vague linkage, template instantiation order, and whatever the
  implementation does with inline functions it emits in several objects.
- The **change patterns measured against object bytes**, as
  [010](../experiments/010-native-interface-extraction/RESULT.md) did.

Two predictions written down now so they can be wrong later: the overload row
will move every user of the name, and the private-member row will move every
unit that constructs the class. If either does *not*, something in the mechanism
is less safe than the verdict claims.

Depends on: nothing.

### E. Verdict

Whether principle 9 passes for C on a cold tree, with the measurement attached,
and whether the native claim is "native" or "C and C-like code".

Depends on: A, B, C.

## What would make this plan stop

Written before the work, in the manner of
[CONCEPT.md](CONCEPT.md#kill-criteria), so they cannot be renegotiated.

- **The cold build cannot be brought under principle 8's bar.** If one parse
  cannot produce both the object and the key — or can, and the result is still
  above 25% — then the native path is a research result and not a build system.
  The honest form of that is a FAIL with the number, and the project would ship
  for managed languages and say plainly that C is not ready.
- **Parallelism erases the saving.** If a 16-way build removes identity's
  advantage, every figure in Plans 1 and 2 was measured in a regime nobody
  builds in, and the claims have to be restated or withdrawn.
- **C++ reaches a ceiling that makes the mechanism pointless there.** If
  template-heavy code gains essentially nothing, the claim is not "native code",
  it is "C and code written like C", and the verdict says so in those words.

## Exit condition

A measured answer to whether a cold native build can be as cheap as the status
quo, and a replay of real C history with a number in it.

## What this plan does not include

- **The other seven languages.** Rust, Kotlin, Python, Java, ArkTS and Go remain
  where [LANGUAGES.md](LANGUAGES.md) left them. Three languages have carried
  every finding so far and a fourth would not change a verdict.
- **The scheduler.** Principle 5, deferred for the third time, and the ground
  has moved again: it was "polish on something that may not be worth building",
  then "polish on something that may not be worth running". If A passes, that
  objection is gone and the scheduler is the obvious Plan 4.
- **The query and editor interface.** Still the natural shape, still not on the
  critical path.
- **A remote or shared catalogue.** Single machine first; the identity scheme is
  what makes sharing possible, and nothing about sharing is blocked by not
  having done it.
- **Any lowering of our own.** Item A hosts clang's parse; it does not replace
  it. "Owning the front end" in this plan means running inside the compiler's
  own invocation, not writing a compiler.
