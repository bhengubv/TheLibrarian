# Plan 2 — the plan that tries to kill it

Plan 1 asked whether the idea works where a language is generous. It does.
Swift and C# both hand you an interface artifact, both are deterministic, and a
dependent keyed on what its dependency publishes stops six of nine rebuilds at
the boundary.

That is the easy half, and finishing it earned the right to stop citing it. The
[kill criteria](CONCEPT.md#kill-criteria) were written before any code, so that
they could not be renegotiated afterwards. Three of the four are still untested,
and one of them is the piece the concept itself calls the reason to build this
at all.

So Plan 2 is not "more languages". It is the three untested criteria, in the
order of how badly each would hurt.

## Where the kill criteria stand

| Criterion | Status | What is missing |
| --- | --- | --- |
| **Content identity catches almost nothing** | **Does not fire** | Answered by [experiment 012](../experiments/012-real-history-with-dependents/RESULT.md): replaying 30 real commits over an 8-project graph avoided **28%** of the dependent rebuilds the timestamp rule would do, and identity was never worse than timestamps on any commit. Three commits left the whole graph recognised in under half a second each. |
| **Interface extraction does not hold for native code** | **Does not fire, for C** | Nothing, for C. Answered by [experiment 010](../experiments/010-native-interface-extraction/RESULT.md): declaration-level identity wastes 2 rebuilds across 290 decisions where reading the whole input wastes 160, never missed a change, and was exact on all five patterns of the 49-unit program. C++ remains, on paper, in item H. |
| **The bookkeeping costs more than it saves** | **Passing for C#, FIRING for C** | For C# consulting is 1313x cheaper than the work ([007](../experiments/007-variance/RESULT.md)). For C, interface extraction costs **90% of a compile** ([010](../experiments/010-native-interface-extraction/RESULT.md)) — a compiler process per question and a 12 MB JSON AST through a pipe. No hit rate pays. A FAIL until an implementation exists that is measured and does better. |
| **Toolchains are not deterministic enough** | Passing, 3 of 10 | C passes with one flag, found in [experiment 008](../experiments/008-c-determinism/RESULT.md): clang writes the wall clock into every object file's COFF header. The pass holds at `-O2` **without debug information** — CodeView records embed the object's absolute path and the full command line, which no flag removes. `__DATE__`, archive order and link order were never reached. |

**Plan 2 is complete.** The verdict is [VERDICT-2.md](VERDICT-2.md):
interface extraction for native code is a **PASS** for C, and the bookkeeping
criterion **fires** for C on a cold build. Three of the four kill criteria now
have answers and one of those answers is a failure.

The plan was built to reach F, and F produced two findings rather than one:

- **The mechanism exists and is precise.** Declaration-level identity over the
  compiler's own view of a translation unit reaches the two patterns this plan
  called the money, and is exact over 245 decisions on the 49-unit program.
- **This way of paying for it is not viable.** It costs 90% of a compile, so
  principle 9 fires for C. The cause is a compiler process per question and an
  AST serialised as JSON — both things principle 4 says not to build — but a
  known cause is not a measurement, and it stands as a FAIL.

So the criterion the plan was written to test does not fire, and a criterion that
was passing now does. That is not a reframe: it is a different criterion, with
its own number, reported in the same words.

Both measurement items earned their keep by finding defects nobody was looking
for: B found a 100x cost in our own code and inverted what C expected about
where recognition's time goes, and D found that C's determinism gate can pass by
luck. A's change patterns then corrected two of my own expectations about which
units a header change reaches.

## The graph

Done: A, B, C, D, E, F, G, H.

```
  A. Collection v1 ──────┬──▶ D. Determinism gate ──▶ E. Identity for a
     (C, header-centred  │       (C, native)             translation unit
      change patterns)   │                                    │
                         └────────────────────────────────────▶│
                                                               ▼
  B. Variance harness ───┬──────────────────────────▶ F. Interface extraction
     (gate 2, N runs)    │                               for native code
                         │                                    │
                         ├──▶ G. Real history,                │
                         │       with dependents              │
                         │                                    │
  C. The shelf's cost ───┴────────────────────────────────────┼──▶ H. Verdict
     (principle 9, a number)                                  │
```

**Three roots, dependent on nothing: A, B, C.** Everything up to and including F
is done. G is unblocked and H now has most of what it needs.

## The work

### A. Collection v1 — C, and the patterns that actually cost — **done**

> Built as [collection/c](../collection/c/README.md) — `small` (1 unit),
> `medium` (5 units, 2 shared headers, 9 change patterns) and `large` (49 units
> over one header, generated and pinned by manifest). Measured in
> [experiment 008](../experiments/008-c-determinism/RESULT.md).
>
> **Eight of forty-five.** Nine change patterns on `medium` cost 45 compiles
> under the rule every C build uses today; eight of those 45 produce a different
> object file. On `large`, adding a comment to the shared header rebuilds all 49
> units and changes none of them, at a median cost of 12.2 seconds.
>
> Two rows of the table below were wrong, and the measurement said so. A
> `static inline` body rewritten to equivalent code moves nobody, because the
> optimiser erases the difference — so the row was kept as a floor and a second
> variant added that changes the value. And a struct layout change does not
> reach a unit that builds the struct positionally and never names a field.


Frozen C programs at three sizes, with a dependency structure: several
translation units including shared headers, so a change has somewhere to
propagate *to*.

The change patterns are the instrument, and for C they are not the same set as
for Swift. Changing a function body in a `.c` file already propagates to nothing
— only the link changes. The expensive case is the inverse, and it is the one
the patterns have to cover:

| Pattern | Who genuinely needs rebuilding |
| --- | --- |
| Comment in a shared header | nobody |
| Reordered declarations in a header | nobody |
| New declaration added to a header | nobody — no existing unit's meaning changed |
| `static inline` body changed in a header | only units that call it |
| Declaration changed that unit A uses and unit B does not | A only |
| Struct layout changed | every unit that uses the struct |
| Macro value changed | every unit that expands it |
| Function body changed in a `.c` file | nobody; the link changes |

Rows three and five are the money. Today every one of these rebuilds every unit
that includes the header, which is where the 47,000-step builds come from.

Depends on: nothing.

### B. Variance harness — gate 2, finally — **done**

> Implemented in [src/benchmarking.rs](../src/benchmarking.rs), run as
> `librarian measure`, measured in
> [experiment 007](../experiments/007-variance/RESULT.md). The compile arm's
> spread is 47% and 131% of its median on the two workloads, so single-run
> compile figures on this host were worth very little — and this project had
> been quoting them since experiment 001. Satisfied in form and not in
> substance: the host exposes no governor and no thermal zone, so a wide spread
> cannot be told from a throttled machine.


**Every number Plan 1 produced is a single run.** By
[BENCHMARKING.md](BENCHMARKING.md)'s own gate that makes each of them an
indication and not a measurement, and each result says so — but saying so is not
the same as fixing it.

N runs, with the distribution reported rather than a mean; machine state
recorded at the start and end of each run; and every discarded run recorded with
its reason, never silently dropped.

Then re-run Plan 1's headline figures through it. The 254 ms recognition and the
5692 ms compile either become measurements with a spread, or they get withdrawn.
Both outcomes are fine; carrying them forward as they are is not.

Gate 3 — two axes — needs a sentence rather than an item, because the
recognition path satisfies it by construction: what comes off the shelf is the
byte-identical artifact the real compiler produced, so output quality cannot
have changed. That is a proof, not a measurement, and it stops being one the
moment we generate anything ourselves. Stated here so it is not quietly assumed
later.

Depends on: nothing.

### C. The shelf's cost — principle 9, with a number — **done**

> **PASS**, in [experiment 007](../experiments/007-variance/RESULT.md).
> Consulting costs 4.2 ms against 5554.9 ms to do the work; a build that
> recognises nothing pays 12.2 ms, which is 0.2% of it. The shelf holds about
> 13.6 KB per work and costs roughly 2.5 KB per second of compile avoided.
>
> The phase breakdown inverted what this item expected. **Transfer dominates,
> not hashing** — four fifths of a recognition is copying output bytes back to
> disk, and hashing the inputs is half a millisecond. Narrowing the input set is
> worth doing for precision and would buy nothing in time; if recognition ever
> needs to be faster, the answer is hard links rather than copies.


The criterion nobody has looked at. Three things to measure:

- **Bytes held per work remembered**, and how that grows across a real replay.
  Objects deduplicate, so growth should be sub-linear in commits; if it is
  linear, the shelf is storing something it should not.
- **Bytes per second of compile avoided.** This is the actual ratio principle 9
  is about, and it is the one figure that decides whether the catalogue is an
  asset or a liability.
- **The cost of consulting it.** The ~250 ms recognition split into hashing
  inputs, the recall, and restoring outputs. If hashing dominates, the input set
  is the thing to narrow; if restoring dominates, the catalogue layout is.
`size_on_disk` was checked while this plan was being written, because a
principle 9 claim resting on an unverified measurement would be precisely the
mistake experiment 003 made. It is correct: 112,300 bytes on disk against
`0.1 MB` reported, over 19 objects and 14 manifests. The `0.0 MB` that a
two-project tree prints is a genuinely small catalogue and not a broken walk.

That leaves the three measurements above as the item, and none of them is
difficult — which is the uncomfortable part, because an untested kill criterion
that is also cheap to test has been untested by choice.

Depends on: nothing.

### D. Determinism gate — C, native — **done**

> **PASS**, in [experiment 008](../experiments/008-c-determinism/RESULT.md),
> with one flag and one stated precondition.
>
> The flag is `-mno-incremental-linker-compatible`: without it clang writes the
> wall clock into the COFF header's `TimeDateStamp` for MSVC's incremental
> linker. The first probe reported *identical* because both compilations landed
> in the same second — a gate that can pass by luck, which is experiment 003's
> mistake in a new language. The harness now decodes the field instead of
> compiling twice and hoping the clock ticks.
>
> The precondition is **no debug information**. With CodeView records the object
> embeds its own absolute path and the full command line verbatim, so no flag
> fixes it — adding `-ffile-prefix-map` makes it worse, because the flag appears
> in the embedded command line. That is a constraint on the caller rather than a
> setting, and the Compilations contract has to carry it.
>
> The toolchain choice and its reasons are recorded in
> [DECISIONS.md](DECISIONS.md) and [TOOLCHAINS.md](TOOLCHAINS.md). Nothing in any
> existing build environment was modified: every path is declared on the
> compiler's command line.


Build the Collection twice with a native toolchain, compare byte for byte.

C has known sources of non-determinism that Swift and C# do not: `__DATE__` and
`__TIME__`, absolute paths embedded in debug information, archive member order,
and link order. Each has a flag or a convention that addresses it, and finding
out which are needed is the item.

This gate may partially fail, and a partial failure is a finding rather than a
blocker: it tells us which build settings are a precondition for identity in C,
which is information the Compilations contract needs anyway.

The item also chooses **which native toolchain, on which host**, and records
why. It must not modify any existing build environment to do so.

Depends on: A.

### E. Identity for a translation unit — the include closure — **done**

> **Take the preprocessed form.** Both schemes are implemented in
> [src/units.rs](../src/units.rs) and measured in
> [experiment 009](../experiments/009-translation-unit-identity/RESULT.md).
> Neither ever missed a real change, so both are safe; the decision came down to
> something the plan did not anticipate.
>
> **Cost cannot decide between them.** The conservative scheme's only claimed
> advantage was being cheaper, and it is not — within 0.5% on 49 units. `-MM`
> runs the preprocessor too, because `#if` decides which headers are opened and
> only the preprocessor evaluates `#if`. It pays for an expansion and keeps a
> list of filenames instead.
>
> So precision decides, and the exact scheme wins: across 290 decisions the
> closure scheme wastes 258 rebuilds and the preprocessed scheme wastes 160.
> Two patterns it gets exactly right — a comment in a header moves nothing,
> and a changed macro moves exactly the units that expand it.
>
> **And it does not touch rows three and five below.** An added declaration, or
> a declaration changed that a unit does not use, moves every includer's key
> under both schemes, because the preprocessed text of every unit contains the
> whole header. The text really did change; the meaning did not. That is the
> finding that makes item F compulsory rather than merely next.
>
> The affordability number needs its qualifier. A preprocessor run is 1.3x
> cheaper than a compile, which implies a 77% break-even hit rate — against
> 0.08% for C#. But an **empty** translation unit costs 52.7 ms to preprocess
> and 59.2 ms to compile on this host, so nine tenths of both figures is process
> startup and the real work is 6 ms against 17 ms. The way to make identity
> cheap in C is not a cheaper question but not paying a process to ask one,
> which is principle 4 with a number attached.


A C source file's real inputs are whatever the preprocessor pulls in,
transitively, under the macros in force. That set cannot be read from the source
text.

[CONTRACT-VALIDATION.md](CONTRACT-VALIDATION.md) laid out the two honest
options and left the deciding number untaken:

- **Hash the preprocessed output.** Exact, and it costs a preprocessor run per
  file before you know whether you needed one.
- **Hash the file plus its include closure**, discovered from the compiler's own
  dependency output. Cheaper, and conservative: it includes headers the
  preprocessor would have skipped, so it over-reports change.

Implement both and measure. The question is specific and answerable: **is a
preprocessor run cheaper than the compile it might avoid?** If it is, the exact
option is affordable and the approximation is pointless. If it is not, we take
the conservative one and say what it costs us.

Depends on: A, D.

### F. Interface extraction for native code — **done**

> Built as [src/interface.rs](../src/interface.rs) on top of a small JSON reader
> ([src/json.rs](../src/json.rs)), measured in
> [experiment 010](../experiments/010-native-interface-extraction/RESULT.md).
>
> **Precision: 2 wasted rebuilds across 290 decisions**, against 160 for hashing
> the whole preprocessed input and 258 for whole-file hashing, with a ground
> truth of 28 and **zero missed changes**. Exact on all five patterns of the
> 49-unit program — 245 decisions, no waste. Both of this plan's money rows are
> reached: a declaration added that nothing calls moves nothing, and a
> declaration changed that two units use moves exactly those two.
>
> **Cost: about a compile, per key derived, so principle 9 fired.** Reported as
> a FAIL rather than as a caveat, and then addressed in
> [experiment 011](../experiments/011-when-to-derive/RESULT.md) by not deriving
> the key when the bytes have not moved: **0.2% of a compile** in the steady
> state, and every change scenario costs less to decide than it avoids. **A
> first build paid 62% extra**, a figure later corrected to 134% and then
> brought to parity in [Plan 3](PLAN-3.md) item A.
>
> 011 also refuted the cause named here and in my own recommendation.
> Serialising the AST is 11% of extraction; `-fsyntax-only` alone is 83% of a
> compile. Attacking the serialisation, as I proposed, would have bought 11% of
> a number that needed to fall by 99%.
>
> The floor below was not built. 009 had already measured that no refinement of
> *what a unit reads* reaches the money rows, and the floor is a refinement of
> exactly that, so it would have established a baseline already known to be
> worse than one we had. Said here rather than silently skipped.
>
> Three gates had to hold before precision meant anything, and one of them was
> added mid-experiment: **our own keys were not stable between runs**, because a
> clang AST spells node identifiers as pointers and one of the keys holding one
> was not on our omission list. It showed up as a precision failure. The
> omission list is now backed by a rule rather than a list of the addresses we
> thought of.
>
> The closest call was clang's own `isUsed` bit, which looks exactly like the
> relation this item needs and is set for functions but **not for types** — so
> taking it would have let a struct field reordering move no key at all.


The decider. The thing the concept says does not exist.

Two mechanisms, and the order matters because the cheap one is not a smaller
version of the expensive one — it answers different patterns:

**The floor: bodies elided.** Emit the header's preprocessed form with function
bodies stripped, and hash that. Buildable without a parser. It catches comments,
formatting, and `static inline` body changes.

It catches **none** of rows three and five from A — an added declaration, or a
changed declaration that this unit does not use. Those need per-declaration
identity on one side and, on the other, knowledge of which declarations each
unit actually references. Both require a parse. So the floor is a real
improvement on the status quo and it does not touch the case that costs, and
building it first is worth doing only because it is cheap and it establishes a
baseline to beat.

[Experiment 009](../experiments/009-translation-unit-identity/RESULT.md) turned
that paragraph from a prediction into a measurement, and it applies to more than
the floor: **the best available answer to "what does this unit read" leaves both
rows untouched.** Hashing the exact preprocessed text of a unit still moves
every includer's key when a declaration is added, because that declaration is in
every includer's text. No refinement of *reads* reaches it. Only **uses** does,
and that is this item.

**The answer: declaration-level identity**, using the compiler's own view of the
translation unit rather than a parser of our own. That is `ijar` for native
code, it is what principle 4 asks for — one system, not two that forget each
other — and it is the only mechanism that reaches the expensive patterns.

This is also where the imprecision found in
[experiment 006](../experiments/006-propagation/RESULT.md) gets closed rather
than merely recorded. The .NET reference assembly keeps internal types because
the toolchain cannot rule out `InternalsVisibleTo`, so one of nine patterns
propagated when nothing visible had changed; the ceiling was 7 of 9 and we
reached 6. Declaration-level identity is the same mechanism in both languages,
which means C is not a detour from the managed case — it is the general answer
the managed case also wants.

Depends on: E.

### G. Real history, with dependents — **done**

> **28% of the dependent rebuilds avoided**, in
> [experiment 012](../experiments/012-real-history-with-dependents/RESULT.md):
> 29 of 102 project-builds across 29 commits of CircleAI history, over an
> 8-project graph. Run as `librarian replay --graph`, which drives the same
> `build::run` that `librarian build` does.
>
> **Identity was never worse than the timestamp rule** on any commit, which is
> not guaranteed by the design and so was checked rather than assumed. Three
> commits left the entire graph recognised — one of them, a packaging attribute
> touched in all eight projects, in 0.4 s against about 25.
>
> Two limits that matter more than the average. **Version numbers are genuinely
> public**, so a `<Version>` bump propagates correctly and saves nothing;
> packaging churn defeats interface-level identity and this window of history is
> full of it. And **the root absorbs everything** — Hosting rebuilt in 25 of 29
> commits because every change in the graph reaches the leaf consumer, which
> makes this fixture close to the worst case for the measurement rather than the
> best.
>
> The comparison is in project-builds, which is what this item asks for. Seconds
> are not claimed: identity's own wall time was measured at 274.7 s, the
> timestamp rule's was not, and multiplying an average would be arithmetic
> rather than evidence.


Experiment 002 replayed 30 real commits and found 16 of 29 left the interface
byte-identical. It had no dependents, so it could count commits and nothing
else.

Replay a real multi-project tree and count what was actually avoided: per
commit, how many dependent projects' identities did not move. That converts the
central claim from "55% of commits were of the invisible kind" into "N% of
dependent rebuilds were avoided across real history", which is the strong form
of the first kill criterion and the only form a sceptic should accept.

The source repository is cloned and never modified, as the existing replay
already does.

Depends on: B, so the numbers are distributions rather than single runs.

### H. Verdict — **done**

> **[VERDICT-2.md](VERDICT-2.md). PASS** on interface extraction for native
> code, measured on C: 2 wasted rebuilds across 290 decisions where whole-file
> hashing wastes 258, with no missed changes and all three confidence gates
> holding.
>
> The other criteria restated there with their numbers: content identity avoids
> 28% of real dependent rebuilds, determinism passes for 3 of 10 languages, and
> **the bookkeeping criterion fires for C** — 0.2% of a compile warm, and cold
> worse than the 62% quoted at the time; see
> [014](../experiments/014-deferred-derivation/RESULT.md) for the correction and
> the fix.
>
> C++ is answered on paper and labelled as reasoning. The expectation in this
> plan was that templates would be the problem; they are one of four, and the
> general statement is sharper — in C++ far more of the implementation is
> genuinely part of the interface, and **`private` is not a compilation
> boundary** because it controls name lookup rather than object layout. One
> property written for C turned out to be what makes C++ safe: folding a name's
> declarations into one identity is exactly what an overload set requires. And
> C's best row does not transfer, because adding an overload can change what an
> existing call means.
>
> Also recorded there: a known imprecision nobody has yet been bitten by, since
> the folding is order-sensitive and reordering an overload set would rebuild
> its users for nothing.


**PASS or FAIL on "interface extraction holds for native code"**, measured for
C, with the measurement attached. Plus the other two criteria restated with the
numbers B, C and G produce.

C++ is answered **on paper**, in the manner of Plan 1's contract validation, and
the verdict says so rather than implying it was measured. The specific question
is templates: a template body in a header genuinely *is* needed by its
dependents, so the usual separation does not apply, and the honest answer may be
that C++ reaches a lower ceiling than C by the nature of the language rather
than any failing of the mechanism. That is a result, not an excuse, and it
belongs in the verdict in those words.

If F fails — if what dependents can see cannot be separated from what they
cannot, with confidence, for C — then the second kill criterion has fired and
the answer is a FAIL with the measurement attached. Not a pivot, not a reframe.

Depends on: F, B, C.

## What this plan does not include

- **The other seven languages.** [LANGUAGES.md](LANGUAGES.md) says Rust is
  studied second, and that ordering is deliberately deferred: it was written to
  put a second *correct* answer in hand before reconstructing one where it is
  absent, and we now have two. A third generous language tells us less than C's
  absence does, and every week spent on one is a week the only criterion that
  can kill the project stays untested. Rust is still read for how it tracks
  change at item granularity, which informs F — but as reading, not as an
  onboarding.
- **The scheduler.** Principle 5 is real and the stated reason for deferring it
  has expired: it was "cannot be measured before the determinism gate passes",
  and the gate now passes for two languages. It is deferred on a different
  ground, stated so it can be argued with — a scheduler for a system that cannot
  do interface extraction is polish on something that may not be worth building.
  It becomes the obvious next plan if H passes.
- **Any lowering of our own.** Existing compilers are still driven as they are.
  F reads the compiler's view of a translation unit; it does not replace it.
- **The query and editor interface.** The natural shape, and not on the critical
  path to a kill criterion.

## Exit condition

A PASS or FAIL on interface extraction for native code, measured on C, with a
distribution behind every number and a figure for what the shelf costs.

Then this plan is finished, and what follows depends on which of those two words
it produced.

**Met. PASS**, in [VERDICT-2.md](VERDICT-2.md) — and the word it produced is not
the one that decides what follows. The hard half works; paying for it on a cold
native tree does not, and that is what [Plan 3](PLAN-3.md) is about.
