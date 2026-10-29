# Plan 3 — making the native path worth running

Plan 1 proved the idea where a language is generous. Plan 2 tried to kill it and
failed on the criterion everyone expected to fire, while a criterion nobody
worried about fired instead. [VERDICT-2.md](VERDICT-2.md) is the record.

So this plan has one subject, and it is not a new capability. It is the measured
failure Plan 2 left behind.

## The one number this plan has to move

**A cold C build costs 134% extra.**

> The figure this plan was written around was 62%, from
> [experiment 011](../experiments/011-when-to-derive/RESULT.md). It was wrong:
> 011 divided by a compile arm measured through a shell loop that was slower
> than the compiler. Like for like it is 134%, and the premise is worse rather
> than better. See [014](../experiments/014-deferred-derivation/RESULT.md).
>
> **Corrected again, 2026-10-29, and this time downward.** With the baseline
> measured in the same alternation as the policy it is compared with, eager
> derivation costs **+107%** rather than 134%, and the deferred policy this plan
> produced costs **+13% with overlapping bands**. The 134% carried a baseline
> measured once before any scenario, on the coolest machine of the run. See
> [VERDICT-3.md](VERDICT-3.md).

Principle 8 promises that a cold catalogue behaves exactly like the status quo.
`librarian measure`'s own principle 9 verdict allows 25% for a build that
recognises nothing. 134% fails both, and the cause is measured rather than
guessed: the object and the AST come from two separate compiler invocations, so a
cold build parses every unit twice. `-fsyntax-only` alone is 83% of a full
compile ([011](../experiments/011-when-to-derive/RESULT.md)), so the parse *is*
the work and there is no implementation trick that makes asking cheap.

Everything else in this plan either threatens that number's meaning or tests
whether the fix generalises.

## What is already known about the fix, and what is not

> **Revised, 2026-10-29.** The first version of this section made a clang plugin
> item A and the whole plan's first move, on the strength of its being smaller
> than owning a front end. Asked why that needed an LLVM install, the honest
> answer turned out to be "to build the plugin", and the question exposed two
> cheaper routes and one cost of the plugin I had not weighed. **Item A is now
> deferred derivation; the plugin is the fallback.** The original reasoning is
> kept below rather than deleted, because a plan that quietly rewrites its own
> premise is a plan nobody can audit.

**What the cold build actually needs is the question I asserted rather than
tested.** A cold build compiles every unit regardless — the keys decide nothing
*during* it. They are needed by the *next* build. So the work can happen after
the build the user waits for, or alongside it, and principle 8's promise is
about the build you wait for.

**clang already supports the other answer.** `clang -cc1 -add-plugin <name>`
runs a named plugin action *in addition to the default action* — one invocation,
one parse, both the object file and whatever the plugin computes. That genuinely
removes the second parse rather than moving it, and it needs no fork of clang
and no parser of our own.

**Its cost is worse than it first looked, and it is not the install.** A plugin
is ABI-coupled to the exact clang that loads it, so it has to be rebuilt for
every clang version a user has. For a build system whose whole posture is to
work with the toolchain already on the machine — and which has spent three
experiments insisting that toolchain versions be *declared* rather than assumed
— a component that breaks on a toolchain upgrade is a heavier liability than the
90% it fixes. That is why it is the fallback and not the first move.

The install is a real precondition too, and it is an environment decision rather
than engineering: **a clang with matching development headers has to exist
somewhere, and obtaining one must not modify any existing build environment.**
Named here rather than discovered halfway, and not to be taken without being
asked for.

**Three routes ruled out:**

- **A shared catalogue, so that almost no build is cold.** The 90% is a one-time
  cost per configuration, and if CI or a colleague has already paid it, nobody
  else's build is cold. But this changes *who pays* rather than what it costs,
  it does nothing for a first build on a new machine, and distribution is a plan
  of its own that Plan 2 excluded deliberately. Rejected as an answer to this
  criterion while remaining a good idea on its own terms.

- **libclang alone.** The C API can parse in-process and hand us an AST, which
  removes the 12 MB of JSON and the subprocess. [011](../experiments/011-when-to-derive/RESULT.md)
  priced those at 11% and a process each. It cannot emit an object, so the unit
  is still parsed twice, so the tax falls by a fraction of itself. Not enough, and worth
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
  A. Derive off the ──────────┬──────────▶ E. Verdict
     critical path            │
     (A' the plugin, only     │
      if A is not enough)     │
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
- **Does the tax hold at 16-way?** It could improve, because the second parse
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

### A. Derive off the critical path — **done**

> **The build somebody waits for is the status-quo build.** Measured in
> [experiment 014](../experiments/014-deferred-derivation/RESULT.md): a cold
> build's wall time is **1482 ms (1370–1789) against a status quo of 1307 ms
> (1249–1464)**, bands overlapping, so not measurably different. Eager is
> 2704 ms and does not overlap. (First published as 1708 against 1380; the
> baseline was measured outside the alternation, which cost 11 points. See
> [VERDICT-3.md](VERDICT-3.md).) Recognition is unchanged on every
> warm scenario, so nothing was given up to get it.
>
> **Total processor time is 2.25x**, and the result reports it: the same work, in
> a different place. On a build server that is free; on a laptop it is heat.
>
> **And it exposed that the header-change case is a loss**, which 011's bad
> baseline had hidden. Deriving a key costs about one compile of these units, so
> 49 derivations to avoid 49 compiles cannot win: a loss of **7% to 25%**,
> largest on the struct reordering where identity correctly recognises 41 of 49
> and still loses, because the derivations cost more than the compiles they
> saved. Deferring cannot help there — a header change is exactly where the
> derivation cannot be skipped. Only A', or units large enough that compiling
> dominates parsing, which is what item C would show.
>
> **But the common cases were never measured, and they win.** Editing one
> implementation file leaves every header untouched, so 48 of 49 fingerprints
> hit: **4.4x cheaper** than rebuilding. A no-change build is 6.3x. Every
> scenario in 011 and in this item's first version was a header edit, which
> invalidates every fingerprint by design — so the whole set measured the one
> case where the index can answer for nothing. Added as `one-unit-body` while
> writing [the verdict](VERDICT-3.md).
>
> Five harness defects found on the way, all of them the harness biasing its own
> comparison: an `xargs` baseline slower than the work, policies measured in
> sequence rather than alternating, **the baseline measured outside the
> alternation entirely**, **a scenario set that was all header edits**, and
> three python patches that silently did not apply.


### A. Derive off the critical path — the original statement

A cold build compiles every unit regardless, and the keys decide nothing during
it — they are needed by the next build. So derive them where nobody is waiting:
after the build completes, or on spare threads alongside it.

Success is the bar `librarian measure` already enforces for C#: **a cold C build
costing under 25% extra in the time the user waits**, measured the way
[013](../experiments/013-concurrency/RESULT.md) measures, at the parallelism the
machine has.

What has to be established:

1. **The build the user waits for is the status-quo build.** Not "faster than
   before" — the same. Measured as wall time to the last object, with key
   derivation excluded from that boundary and reported separately.
2. **The keys are all there before they are needed.** A key derived lazily and
   then not finished is worse than no key: the next build misses, pays full
   price, and the catalogue looks broken rather than cold. So the deferred work
   has to be durable across an interrupted build, and that is a correctness
   requirement rather than a performance one.
3. **Total work is reported, not hidden.** This moves the 90% rather than
   removing it. On CI that is free; on a laptop it is heat and battery, and a
   result that quotes only wall time would be the two-axes gate failing in a new
   costume. Both numbers, every time.

**Its honest limit, stated before it is built:** if total CPU matters and not
just wall time, this is not a fix and A' is the only answer.

Depends on: B, for the target number to be the right one.

### A'. One parse, two products — only if A is not enough

Build a clang plugin that computes the key during the same parse that produces
the object, via `-add-plugin`. This genuinely removes the second parse instead of
moving it.

Held as the fallback because of the ABI coupling described above, not because of
the install. Three things to establish, two of them gates:

1. **A clang with matching development headers**, obtained without touching any
   existing build environment. An environment decision, to be asked for.
2. **The plugin produces the same key the subprocess path does.** Byte-identical
   against [010](../experiments/010-native-interface-extraction/RESULT.md)'s
   output over the whole Collection, or the plugin is a second opinion rather
   than the same mechanism made cheap. Cheap to check: both paths exist.
3. **The object is unaffected.** `-add-plugin` is documented as running in
   addition to the default action; that it does not perturb codegen has to be
   checked by comparing object bytes with and without it, which only means
   something because [008](../experiments/008-c-determinism/RESULT.md) passes.

Depends on: A, failing.

### C. Real C history — 012, for the native path — **not run; carried to Plan 4**

> **The decision this item named as a precondition has been made.**
> `https://github.com/libuv/libuv` is the fixture, characterised in
> [016](../experiments/016-libuv-fan-in/RESULT.md) and picked up by
> [Plan 4](PLAN-4.md). The item is left unrun here rather than
> retrospectively marked done, because Plan 3's verdict was written
> without it and says so.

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
that costs more to start than to compile measures a configuration we intend to
change.

### D. C++ measured — **done**

> **The mechanism transfers, the verdict's reasoning held, and the ceiling has
> a number.** Measured in [experiment 015](../experiments/015-cpp/RESULT.md).
>
> Declaration-level identity wastes **9 rebuilds of 55** where hashing the
> preprocessed text wastes 37 and the include closure 42, with **zero missed
> changes**. The compiler moved 9; identity moved 18, exactly twice what it had
> to. C wastes 2 of 45 on the same five-unit shape, so **C++ is about four times
> as imprecise as C and still five times better than the best alternative.** All
> 11 patterns agreed with the control, so nothing had to be corrected.
>
> **Both written predictions held.** The private-member row moved every unit
> that constructs the class and no other; the overload row moved every user of
> the name and no object at all.
>
> **The ceiling is three rows and two causes.** A class is published whole, which
> costs 4 of the 9 — and that one has a clear next move, splitting a class's
> layout from its members' bodies. An overload set is folded under its name,
> which costs the other 5, and that one does not: overload resolution is a
> property of the whole candidate set, so keying on anything narrower means
> reproducing resolution.
>
> **The determinism gate passes with the same single flag C needed**, and the
> first version of the vague-linkage check was worthless: it named one mangled
> symbol and reported NOT EXERCISED, because at -O2 clang inlines a one-line
> template and emits no COMDAT at all. Asked generally — which symbols are
> defined in more than one object — the answer across the fixture was none. A
> polymorphic class template is what survives -O2, so the Collection gained one,
> and the gate now covers 8 shared symbols.
>
> **The mechanism refused to key C++ at all until four defects were fixed**, each
> the same fact in a different disguise: a reading unit can cause nodes to
> appear in a header's subtree. C does it only with flags. And the fingerprint
> index served keys derived by the old rules as if they were current, which was
> found by looking at a `FROM index` column rather than by any gate.
>
> **Cost is the same regime as C**, not a worse one: deriving a key is 121–122%
> of a compile over two runs, consulting the index 0.11–0.17%. The precision
> figures reproduced exactly across both runs; the cost figures did not, and are
> reported as bands.
>
> Not shown: cost at scale, real C++ history, modules, and templates at the
> depth where "more of the implementation is interface" stops being a sentence.


### D. C++ measured — the original statement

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

### E. Verdict — **done**

> [VERDICT-3.md](VERDICT-3.md). **All three of this plan's stopping criteria
> pass, and the plan's exit condition is half met** — those are different
> things and the verdict keeps them apart.
>
> **Written with C missing, and it says so.** Item E depends on A, B and C, and
> item C never ran: it needs a real C repository that builds at every commit
> under one declared toolchain, and choosing one is a decision rather than a
> guess. So the verdict answers "did the plan stop" with no, and "is this
> proven on real code" with no as well.
>
> **The native claim is "native"** — C++ measured, the criterion does not fire
> — with the ceiling stated rather than buried.
>
> **And writing it found that the scenario set was the wrong shape.** Every
> change scenario in 011 and 014 edited the shared header, which invalidates
> every unit's fingerprint by design, so the whole set measured only the case
> where the index can answer for nothing. The commonest change a person makes —
> editing one implementation file — was absent. Measured, it is the strongest
> row in the table, and the header-change loss is the uncommon case rather than
> the typical one.

### E. Verdict — the original statement

Whether principle 9 passes for C on a cold tree, with the measurement attached,
and whether the native claim is "native" or "C and C-like code".

Depends on: A, B, C.

## What would make this plan stop

Written before the work, in the manner of
[CONCEPT.md](CONCEPT.md#kill-criteria), so they cannot be renegotiated.

- **The cold build cannot be brought under principle 8's bar.** If neither
  deferring the derivation nor sharing the parse brings the build the user waits
  for under 25% — then the native path is a research result and not a build
  system.
  The honest form of that is a FAIL with the number, and the project would ship
  for managed languages and say plainly that C is not ready.
- **Parallelism erases the saving.** If a 16-way build removes identity's
  advantage, every figure in Plans 1 and 2 was measured in a regime nobody
  builds in, and the claims have to be restated or withdrawn.
- **C++ reaches a ceiling that makes the mechanism pointless there.** If
  template-heavy code gains essentially nothing, the claim is not "native code",
  it is "C and code written like C", and the verdict says so in those words.

  **Does not fire**, measured in
  [experiment 015](../experiments/015-cpp/RESULT.md): 9 wasted rebuilds of 55
  against 37 for the best alternative. The ceiling is real and four times C's,
  and it is set by a class being published whole and an overload set being
  folded — not by templates, which were exact on all three rows that touch
  them. What remains untested is template-heavy code rather than templates, and
  the kill criterion is not renegotiated to cover that: it is named as not
  shown.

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
