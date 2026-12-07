# Decisions

Settled calls, newest first. A decision recorded here is acted on without being
re-litigated. If one turns out to be wrong it is superseded by a new entry, not
quietly edited.

---

## 2026-10-28 — First interface study run in C#, not Swift

Neither Swift nor Rust is installed on the Windows machine, and the only other
toolchain host is the WSL instance that builds AOSP. Installing a compiler into
that is a change to a build environment, which is not ours to make unasked.

.NET 10 was already present, and C# ships *reference assemblies*: an assembly
with implementation stripped, carrying only what dependents can see. That is the
same artifact as Swift's module interface and the same idea as interface-only
rebuilding for Java — and it is used in production to skip downstream
compilation, so it is a known-good control rather than a substitute.

Prove the procedure against what is on disk before asking for anything to be
installed. Swift remains the richest informant and the study still happens; this
answered the cheapest and most urgent question first.

Result in [experiments/001-interface-stability](../experiments/001-interface-stability/RESULT.md).

## 2026-10-28 — TheLibrarian is written in Rust

**Rejected:** C++, Go, and the JVM and CLR languages.

On-device compilation is a stated goal, and Rust cross-compiles to handsets with
no runtime to ship — which on its own rules out the managed languages. The work
itself is graph traversal, hashing, content-addressed storage and concurrency,
which is where Rust is strongest. Principle 7 says never serve a wrong answer,
and that deserves a language where invariants can be encoded in types and where
memory corruption is not among the failure modes. The nearest prior art to our
keystone problem — query-driven incremental compilation at item granularity —
is rustc itself.

C++ was rejected despite being the language of every existing compiler
infrastructure we will eventually need to link against. Writing a polyglot
system in C++ guarantees thinking in C-shaped terms, which is the exact failure
this project documents. Interop is good enough to drive those toolchains as
processes now and link against them later.

**The honest cost:** the bias does not disappear, it changes shape. Rust is
strict and module-based, and thinking in it will make us underestimate how
little C tells us. The mitigation is that the first language we study is Swift,
not Rust, and that C validates the contract before it is locked. Rust's own
compile times are also slow, which is a daily irony for a project about build
speed.

## 2026-10-28 — Swift first, then validate against C and ArkTS

**Supersedes** the extremes decision of 2026-10-27, which said C and ArkTS come
up together.

Define the contract against the *richest* informant first. Swift already ships
a module interface: a generated artifact containing exactly a module's public
surface with the implementation stripped out. That is the thing we would
otherwise have to invent for native code, existing and working — so we study a
correct answer before reconstructing one where it is absent.

Starting at C would have defined the contract against the poorest informant, and
whatever survived would have been shaped by what C cannot say. That is the
C-shaped failure, arrived at from a different direction.

The extremes insight is kept, moved one step later: C and ArkTS validate the
contract before it is locked, rather than shaping it. Rust is studied second,
having solved the same problem differently.

## 2026-10-28 — Inference fails toward "changed"

Where a property is recovered from behaviour rather than read from the source,
and certainty is not available, the answer is that the thing changed. Recorded
as principle 7 in [CONCEPT.md](CONCEPT.md).

Python is the honest floor: anything can be replaced at runtime, so what
dependents can see is not fully answerable even in principle. That is a property
of the language, recorded as a measured limit rather than hidden. C is expected
to land closer to Python than to Swift.

## 2026-10-28 — Cross-machine catalogue sharing is dropped, not parked

The machine Description is part of an identity, so a shared shelf hits almost
nothing by construction, and it contradicts the on-device thesis by reintroducing
central manufacturing. It also imports the whole supply-chain trust question for
an unmeasured benefit.

Only the device-independent front of the pipeline — parsing, type checking,
interface extraction — is shareable in principle. If that ever looks worth it, it
returns as a proposal with a number attached.

## 2026-10-27 — MIT, and private for now

MIT licence from the first commit, repository private while the concept settles.

Permissive was chosen over copyleft deliberately. The value here is the method,
not any one implementation, and the method spreads faster if nobody has to ask a
lawyer first. Licensing at the start also means the repository can be opened
later without relicensing or chasing contributors for consent.

## 2026-10-27 — The project is called TheLibrarian

The guiding image is the librarian of Alexandria and of Timbuktu: polyglot by
nature, recognises what is already held by substance rather than by arrival date,
keeps a catalogue that persists and grows, answers a query instead of processing a
batch, records the loss in every translation, keeps the marginalia attached to the
work.

A translator only converts. A librarian knows.

## 2026-10-27 — Documentation first

The repository starts as documents. Nothing is implemented until the concept and
the contracts are written down and agreed.

## 2026-10-27 — Six modules, and the Catalogue is the product

Assessments, Benchmarking and Compilations were the original three. Catalogue,
Collection and Marginalia were added because the first three assess, measure and
compile but none of them *remembers* — and without memory this is a test harness
with a good name, not a librarian.

## 2026-10-27 — Ten languages from the start, not one

**Rejected:** prove the loop on one language first, then widen.

**Reason:** an architecture built around one language becomes the shape of the
whole system, and every language after it arrives as a special case bolted on.
Four days of success buys a trap. Thirty days of resistance buys a design that
generalises.

The range is C, C++, C#, Rust, Kotlin, Python, Java, Swift, ArkTS, Go — chosen
for diversity of compilation model rather than popularity.

## 2026-10-27 — Prove against the extremes, not the middle

**Superseded 2026-10-28 by "Swift first, then validate against C and ArkTS".**
The instinct was kept; the starting point was wrong. Left here because the
reasoning still explains why C and ArkTS have the job they have.

C and ArkTS are brought up together, being the two furthest apart in the range.
If the contract survives both simultaneously, everything between them is free.
Starting with the comfortable middle means the extremes break the design in week
four, when it is expensive to change.

This is not a retreat to one language. It is two, chosen to be maximally hostile
to each other.

## 2026-10-27 — ArkTS for OpenHarmony; Cangjie tracked, not slotted

ArkTS is OpenHarmony's application language today. Cangjie is the newer language
being pushed for the later HarmonyOS line and will matter in a couple of years.
Worth tracking; not worth a slot yet.

## 2026-10-27 — Go is the control, not a popularity pick

Go's toolchain already recognises work by content rather than timestamp, and its
compiler is self-hosted rather than built on a shared backend. It is therefore a
known-good upper bound: if TheLibrarian cannot match Go on Go's own terms, we
learn it early and against a target that has already solved the problem.

## 2026-10-27 — Three gates, in from the first line of code

Determinism, variance and two-axis measurement. Each will sink the project if
added later. See [BENCHMARKING.md](BENCHMARKING.md).

## 2026-10-27 — The honest/imposed taxonomy lives in the module

Assessments classifies limits itself rather than leaving the call to whoever is
at the keyboard. Imposed limits — price-tier segmentation, access walls, unwired
units, conservative defaults — are proposed for lifting. Physical limits —
thermal and power protection, binning, bandwidth, topology — are respected.

Lifting an imposed cap is not abuse: the capability was bought. Lifting a thermal
protection is not liberation, it is destroying a device.

## 2026-10-27 — Time is never a primitive

Identity of content throughout. No layer of this system may use a timestamp to
decide whether work is needed.

## 2026-10-27 — Single machine first, shared shelf later

**Superseded 2026-10-28 by "Cross-machine catalogue sharing is dropped, not
parked".** "Later" was an assumption, not a conclusion.

No remote or distributed catalogue yet. The identity scheme is what makes sharing
possible, so identity is the prerequisite and distribution is not a parallel
track.

## 2026-10-28 — A dependent keys on what its dependencies publish

Not on their artifacts. A work's identity carries a `cite` line per dependency,
holding the identity of that dependency's **interface** — the artifact that
contains only what dependents can see.

This was two things at once, and the smaller one was the bug. Before it, a
dependent's identity did not mention its dependencies at all: change a library,
rebuild a consumer, and the consumer would be *recognised*, because nothing in
its own key had moved. A stale artifact served as a hit, which is precisely the
failure principle 7 exists to prevent.

The larger one is the saving. [Experiment 006](../experiments/006-propagation/RESULT.md)
measures it: six of nine change patterns rebuilt the library and left the
consumer on the shelf, against nine of nine under the timestamp rule.

A citation that cannot be resolved is an error, and a dependency whose interface
the catalogue cannot name forces a rebuild. Both are the expensive direction and
both are the only correct one: being keyed on a dependency we cannot describe is
being keyed on nothing.

## 2026-10-28 — A validation gate gets its own catalogue

Proving every frozen input compiles before trusting it as a control — 005's
lesson — populates the shelf with every answer the experiment is about to ask
for. Validation and measurement therefore never share a catalogue.

Found by experiment 006's control reporting FAIL on its first run. Recorded as a
decision rather than a fix because it is a property every future harness needs,
and the shape of it is general: a measurement must not be contaminated by its
own setup.

## 2026-10-28 — Plan 1 is complete, and Plan 2 is the kill criteria

Plan 1's exit condition is met. Plan 2 does not add languages; it takes the
three [kill criteria](CONCEPT.md#kill-criteria) that are still untested, in the
order of how badly each would hurt. See [PLAN-2.md](PLAN-2.md).

The reasoning is that the easy half is finished. Both languages measured so far
hand us an interface artifact, so neither can answer the criterion the concept
itself calls the reason to build this. Continuing to collect generous languages
would read as progress while leaving the project's own stated stop condition
untouched.

## 2026-10-28 — Rust-second is deferred, and the reason is stated

**Supersedes the ordering in [LANGUAGES.md](LANGUAGES.md)**, which puts Rust
second.

That ordering was written to get a second *correct* answer in hand before trying
to reconstruct one where it is absent. We now have two — Swift's module
interface and the .NET reference assembly — so the premise is satisfied. A third
generous language tells us less than C's absence does.

Rust is still read for how it tracks change at item granularity, because that
informs declaration-level identity. As reading, not as an onboarding.

## 2026-10-28 — The scheduler's justification expired, and it is deferred anyway

The stated reason for holding back principle 5 was that it "cannot be measured
before the determinism gate passes". The gate now passes for Swift and C#, so
that reason is spent and carrying it forward would be dishonest.

It is deferred on a different ground, recorded here so it can be argued with: a
scheduler for a system that cannot do interface extraction is polish on
something that may not be worth building. It becomes the obvious next plan if
Plan 2 passes.

## 2026-10-28 — Everything is measured in microseconds, reported in milliseconds

The two ends of what this project compares are four orders of magnitude apart:
a recognition is single-digit milliseconds and a compile is seconds. At an 8 ms
median, whole-millisecond resolution quantises a figure to within 12% of itself,
and the reported spread is then the clock's rather than the machine's.

So durations are microseconds internally and printed as milliseconds to one
decimal. Gate 2 is about reporting a spread that can be trusted, and a harness
whose resolution floor is a material share of the thing it measures is not one.

## 2026-10-28 — Principle 9 is a verdict in the tool, not a judgment in a document

`librarian measure` returns PASS or FAIL on principle 9 and exits non-zero on a
FAIL. Two conditions, both of which have to hold:

- Consulting the shelf must cost less than the work it replaces.
- Our bookkeeping on a build that recognises **nothing** must not be a material
  share of that build — currently 25%. That cost is paid by every user who never
  gets a hit, and principle 8 promises them the status quo rather than a tax.

The second condition is the one a cache would normally never check, and it is
the one that keeps principle 8 honest. Measured at 0.2% in
[experiment 007](../experiments/007-variance/RESULT.md).

## 2026-10-28 — Transfer dominates recognition, so the input set is a precision question

The phase breakdown says four fifths of a recognition is copying output bytes
back to the working tree, and that hashing every input file costs half a
millisecond.

This changes what the open question about an identity's *substance* is for.
Narrowing it — hashing declarations rather than whole files — is worth doing so
that fewer things change identity, which is precision. It is not worth doing for
speed, and the plan had assumed otherwise. If recognition ever needs to be
faster the answer is hard links or reflinks instead of copies.

## 2026-10-28 — C is compiled by clang with every toolchain path declared

Plan 2 item D had to choose a native toolchain and a host, and record why.

**clang 21.1.6**, the one already installed with the Swift toolchain, targeting
`x86_64-pc-windows-msvc`, with the MSVC tools directory, the Windows SDK
directory and the SDK version given as command-line arguments.

The deciding property is that it changes no environment. No developer prompt, no
`vcvarsall`, no `INCLUDE` or `LIB`, nothing set for any process but the
compiler's own. A toolchain configured by ambient state is a toolchain whose
identity cannot be written down, which is an odd foundation for a system built
on content identity — and every declared path is a fact that can go straight
into the key, the same resolution this project already reached for SourceLink
and for the Swift compiler version.

MSVC `cl.exe` was rejected because it needs that environment. The Android NDK's
clang was rejected more reluctantly: it is entirely self-contained and needs
nothing declared at all, but its output cannot be executed on the measurement
host, so every "does the restored artifact actually run" check would acquire a
device dependency. That belongs to a later item.

## 2026-10-28 — Which units need rebuilding is measured, never asserted

Once the determinism gate passes for a language, "does this unit need
rebuilding?" stops being a question about semantics and becomes a fact on disk:
compile the baseline, compile the variant, compare the object bytes.

So the change-pattern tables are measurements with a hand-written expectation
carried alongside as a control, in the manner of
[experiment 006](../experiments/006-propagation/RESULT.md). When the two
disagree, **the measurement wins and the expectation is a finding**.

It won twice on the first run of
[experiment 008](../experiments/008-c-determinism/RESULT.md), both times against
the same unexamined assumption — that changing the source changes the object. A
`static inline` body rewritten to equivalent code moved nothing, because the
optimiser erases the difference. A struct layout change did not reach a unit
that builds the struct positionally and never names a field.

Neither is a subtlety a source-level rule would have got right, which is the
argument for this being the standing method rather than a one-off: object
identity is strictly more precise than anything we could infer from the text.

## 2026-10-28 — A determinism gate must not be able to pass by luck

The first probe of C's determinism reported byte-identical objects. It was
wrong: clang writes the wall clock into the COFF header's `TimeDateStamp`, and
both compilations had simply landed in the same second.

A gate that passes whenever two runs are fast enough is worse than no gate,
because it produces a PASS that nobody doubts — which is exactly what
[experiment 003](../experiments/003-swift-interface-stability/RESULT.md) did.

So the harness does not demonstrate the defect by compiling twice and waiting
for the clock to tick. It decodes the field and compares it against `date +%s`.
The general rule: **a check whose outcome depends on timing is not a check**, and
where a timestamp is suspected the field is read directly rather than inferred
from two runs agreeing or disagreeing.

## 2026-10-28 — A C translation unit is keyed on its preprocessed form

Of the two options [CONTRACT-VALIDATION.md](CONTRACT-VALIDATION.md) named, take
the exact one: hash what the preprocessor produced, not the source plus a list
of the headers it opened.

The reason is not the one the plan expected. It is not that the exact option is
worth paying more for — **it does not cost more.** Measured in
[experiment 009](../experiments/009-translation-unit-identity/RESULT.md), the two
schemes are within 0.5% of each other on 49 units. `-MM` has to run the
preprocessor, because `#if` decides which headers are opened and only the
preprocessor evaluates `#if`, so the conservative scheme pays for an expansion
and then keeps a list of filenames instead of the answer.

Its entire justification was being cheaper. With that gone, precision is the only
axis left, and the exact scheme wastes 160 rebuilds across 290 decisions where
the closure scheme wastes 258.

Both are safe: neither missed a real change in any pattern at either size.

## 2026-10-28 — The cost of asking is a process, not a question

Experiment 009's cost figures look bad for C: a preprocessor run is only 1.3x
cheaper than a compile, which implies a break-even hit rate of 77%. The
equivalent figure for C# is 0.08%.

Almost none of that gap is about C. An **empty** translation unit costs 52.7 ms
to preprocess and 59.2 ms to compile on this host, so of the medium Collection's
58 ms preprocess and 76 ms compile, roughly 53 and 59 are the fixed cost of
starting a clang process. The work itself is about 6 ms against 17 ms.

Two consequences, both recorded so they are not rediscovered:

- **Percentages from small translation units are not transferable.** The right
  form is "one process plus the preprocessing, against one process plus the
  compiling", which scales; the ratio does not. Quoting 77% without the floor
  beside it would be the single-run mistake in a new costume.
- **Principle 4 now has a number.** The way to make identity cheap in a language
  that needs a compiler to answer "what do I read" is not to find a cheaper
  question — both questions cost the same — it is to stop paying 53 ms to ask
  one. That is the persistent-compiler argument, and it is the first time this
  project has had a figure for it rather than a conviction.

## 2026-10-28 — No refinement of "what a unit reads" reaches C's expensive case

The two identity schemes differ in precision, and both move every includer's key
when a declaration is **added** to a shared header, or when a declaration that
one unit uses and another does not is **changed**.

For the exact scheme this is not a limitation to be engineered away. The
preprocessed text of a unit contains the whole header, so a new line in the
header is a new line in that unit's text. The text genuinely changed. The
meaning of a unit that never referred to that declaration did not, and no scheme
that hashes text can tell those apart.

Plan 2 named those two patterns as the money. So the conclusion is structural:
**identity over inputs cannot reach them, however exact it is.** Only knowing
which declarations a unit *uses* can, which is interface extraction, which is
item F and the criterion that can still kill the project.

Worth stating as a decision rather than a result because it closes a direction:
there is no third, cleverer answer to "what does this unit read" worth looking
for. The next work is a different question.

## 2026-10-28 — Interface extraction for C is declaration-level identity over the compiler's AST

A project header publishes one identity per declaration, computed over that
declaration's own subtree of clang's AST with positions and per-unit flags
removed. A translation unit's key cites only the declarations it uses, found by
over-approximating from names and closed transitively.

Measured in
[experiment 010](../experiments/010-native-interface-extraction/RESULT.md): 2
wasted rebuilds across 290 decisions against 160 for hashing the whole
preprocessed input, zero missed changes, and exact on all five patterns of the
49-unit program.

The citation mechanism is the one [Citations](../src/citations.rs) already used
between projects, at a finer granularity. Nothing in the identity scheme needed
widening, which is the Compilations contract surviving its hardest case.

## 2026-10-28 — Clang's `isUsed` bit is not the dependency relation, and taking it would have been silent

A clang AST marks a function declaration `isUsed` in the dump of the unit that
calls it. It looks exactly like "which declarations does this unit depend on",
and it is not.

The bit is set for functions and variables that are **called or read**, and not
for types. `area.c` depends on the layout of `struct rect`; the `rect`
declaration carries no `isUsed` at all. Keying on the bit would have meant a
field reordering moved no key and a stale object came off the shelf — principle
7's silent failure, arriving in the shape of the answer.

So the flag is **dropped** from the canonical form rather than used, for a second
reason as well: it describes the unit being compiled, not the declaration, so
keeping it would make a header's published surface depend on which `.c` file
read it.

Recorded because the next person to look at a clang AST will see that bit and
think what I thought.

## 2026-10-28 — No value spelled like an address may reach a hash

Position-bearing keys were dropped from the AST by name — `id`, `loc`, `range`,
`previousDecl` and others. That list turned out to be a list of the addresses we
had thought of: `referencedMemberDecl` also holds a pointer, and the two units in
the Collection that reach a struct field through `->` therefore had keys that
changed on every run.

The rule now is categorical: **any string spelled `0x` followed by hex digits is
an address and the key holding it is skipped**, whatever the key is called. The
test for it is written against an invented key name, because the point is that
it does not depend on having guessed right.

How this was found is the part worth keeping. It appeared as a *precision*
failure — the pattern table said two units rebuilt for a change to a comment —
and the real fault was that our own output was not deterministic. So the
experiment now runs a stability gate on our own keys before it measures anything,
in the same spirit as 008's gate on the compiler. We require determinism of
toolchains and had not required it of ourselves.

## 2026-10-28 — Principle 9 fires for C, and that is reported rather than explained away

Interface extraction costs 90% of a compile on units of ordinary header weight
and 109% on the Collection's five. A hit rate cannot exceed 100%, so there is no
rate at which this implementation pays, and the tool says so in those words
rather than printing "pays above a 109% hit rate".

The cause is known: a compiler process per question, and an AST delivered as JSON
through a pipe — `main.c` produces 12.2 MB of it for nine lines, because
`stdio.h` is in it. Both are what principle 4 says not to build, and the fix is
an in-process view that is never serialised.

**A known cause is not a measurement.** Principle 9 is a verdict in the tool
precisely so that it cannot be argued around, and for C it currently returns a
failure. It stands as a FAIL until an implementation exists that is measured and
does better. The alternative — writing "we know how to fix it" into a result —
is how a project starts believing its own plans.

## 2026-10-29 — An expensive key is remembered against a cheap fingerprint of its inputs

A C declaration-level key costs a compiler process to derive, and experiment 010
measured that at about the cost of compiling the unit. No implementation trick
changes it: `-fsyntax-only` alone is 83% of a full compile on these units, so
the compiler's understanding is most of the work and code generation is the
cheap part.

So the key is not re-derived when it does not have to be. The catalogue
remembers `fingerprint → key`, where the fingerprint is a hash of the unit's
source, every project header and the declared environment. The key is a
deterministic function of exactly those bytes — a property
[experiment 010's gate 0](../experiments/010-native-interface-extraction/RESULT.md)
checks on every run — so the same fingerprint means the same key without asking
anyone.

Measured in [experiment 011](../experiments/011-when-to-derive/RESULT.md): the
steady state falls from about a compile to **0.2% of one**, 439x cheaper than
deriving, and all six change scenarios cost less to decide than they avoid.

The fingerprint is **over-broad on purpose**: it covers every project header,
not only the ones a unit includes, because finding out which it includes costs
the process we are avoiding. Editing any header therefore invalidates every
unit's fingerprint. That is written down here because it is the kind of
limitation that is obvious in the code and invisible in the numbers.

## 2026-10-29 — I recommended the wrong fix, and the instrumentation said so

Experiment 010 named two causes for extraction's cost — a compiler process per
question, and an AST serialised as JSON — and I recommended attacking the
second, on the strength of `main.c` producing 12.2 MB of JSON for nine lines.

Measured apart: serialising is **48 ms of a 440 ms extraction**, and an
implementation that never serialised anything would still cost **104% of a
compile**, because parsing is 83% of one. The eliminable overhead was 11% of a
number that needed to fall by 99%.

Taking that recommendation would have meant a libclang dependency — a C API
binding in a project with one dependency — bought with 11%.

Third time in this project that instrumenting beat reasoning: Assessments
shelling out to PowerShell, `dotnet --version` costing 100x of a recognition,
and now this. The rule is not "measure before optimising", which everybody says.
It is **measure before believing your own account of a cause**, including one
you wrote into a result and a plan.

## 2026-10-29 — A shared input is hashed once per build, not once per unit

The first fingerprint hashed every project header for every unit, which made the
cheap path O(units x headers). On a fixture with one header that is 5.6 ms a
unit and looks fine. On a tree with thousands it is the whole cost.

Hashing the header set once and folding in a single digest took it to 0.14 ms a
unit — 40x, from fixing the shape rather than the constant. Recorded because the
measurement that would have caught it does not exist: the Collection has one
header, and nothing in the fixture distinguishes O(n) from O(n²) when n is 1.
The next shared-input hash should be written this way without needing to be
measured first.

## 2026-10-29 — The timestamp rule's baseline is the stale closure, not the whole graph

Experiment 012 divides by what the timestamp rule would rebuild, so that number
decides the result and had to be built in the other side's favour.

It is **not** "every project, every commit". `git checkout` only rewrites files
that differ between the two commits, so what goes stale is the projects the
commit touched plus every project downstream of them. Claiming the whole graph
would have roughly tripled the reported saving on this history and would have
been indefensible.

Two bugs in computing it, both found before the number was believed, and both in
the direction of understating the result:

- An empty pathspec made `git log --` list the entire history, because
  `citations::graph` strips the Windows extended-length prefix that
  `canonicalize` adds and every `strip_prefix` silently failed. It now refuses
  unless the located directories number exactly the projects in the graph. **A
  pathspec we failed to build is not a pathspec that matches everything.**
- `git diff --name-only` reports a renamed file once, at its destination, so a
  file moved *out* of a project left that project looking untouched. Fixed with
  `--no-renames`, which is what a timestamp rule actually sees.

The general rule, which both bugs are instances of: **when a measurement cannot
read what it asked for, it must refuse rather than default.** Each of these
defaulted to "nothing changed", which is the most dangerous possible default for
a question about what changed.

## 2026-10-29 — A version number is content, not provenance

Experiment 002 found that SourceLink stamping a commit hash into a .NET assembly
defeated recognition, and the answer was to lift it into declared environment:
the fact was real but it was in the wrong place.

`<Version>` is not that. It lands in the assembly's metadata and therefore in
the reference assembly, so a dependent genuinely can see it, and a bump
genuinely does change the published surface. Experiment 012 shows the cost
plainly: "Cut CircleAI.Inference 3.6.0" propagates to all four stale projects
and avoids nothing.

So it stays in the content, and the consequence is recorded rather than
engineered around: **a repository that bumps versions on every release will see
less of this saving than one that does not.** Lifting a version out of content
the way a commit hash was lifted would be serving a stale artifact to a
dependent that can read the version, which is principle 7 failing for the sake
of a better number.

## 2026-10-29 — A component ABI-coupled to the user's compiler is a liability, not a fix

Plan 3's first draft made a clang plugin its opening move. `-add-plugin` runs a
plugin action in addition to the default one, so the key would be computed during
the same parse that emits the object — which genuinely removes the second parse
instead of moving it. It is the better fix on the axis it was chosen for.

It was demoted to a fallback on an axis I had not weighed. **A plugin is
ABI-coupled to the exact clang that loads it**, so it has to be rebuilt for every
clang version a user has. This project's whole posture is to work with the
toolchain already on the machine, and it has spent three experiments insisting
that toolchain versions be *declared* rather than assumed. A component that
breaks on a toolchain upgrade is a heavier liability than the 90% it fixes.

So item A is now **deferring the derivation off the critical path**: a cold build
compiles everything regardless and the keys decide nothing during it, so they can
be computed where nobody is waiting. It is honest about what it does and does not
do — it moves the work rather than removing it, so both wall time and total CPU
get reported, and if total CPU is what matters then only the plugin answers.

What prompted this is worth recording with it. The plan was written, committed,
and then questioned with "why add LLVM?" — and the honest answer, "to build the
plugin", was enough to expose that I had asserted rather than tested what a cold
build actually needs. **The install was the visible cost and the ABI coupling was
the real one.** A plan is not evidence, and this one needed revising within a day
of being committed.

## 2026-10-29 — A baseline must run through the same code as the thing it measures

Twice now a shell loop has flattered this project's numbers.
[Experiment 011](../experiments/011-when-to-derive/RESULT.md) compared one
librarian process deriving 49 keys against a bash `for` loop spawning one clang
per unit. MSYS fork costs about 37 ms a unit on this host, so the baseline ran at
100 ms a unit where the same compiles in process take 63. Everything divided by
it looked better than it was, and three published claims were wrong: the cold tax
was 134% rather than 62%, and the header-change scenarios lose rather than paying
by 1.3–1.6x.

The first version of
[014](../experiments/014-deferred-derivation/RESULT.md) repeated the mistake with
`xargs`, and that time it was caught because the deferred policy came out
**faster** than the status quo. A policy that does strictly more work than
compiling cannot beat compiling, so the baseline was wrong rather than the
policy.

The rule is now in the code rather than in a resolution: **`--policy compile`
runs the status quo through the same code path**, doing no fingerprint, no lookup
and no recording, so the difference between it and any other policy is exactly
the bookkeeping. A baseline that is a different program with a different process
model is not a baseline.

## 2026-10-29 — Two arms of a comparison alternate, because this machine throttles

014's second version ran five builds under one policy and then five under the
other. The policy measured second came out 11% worse, and came back when the two
were alternated within each run — four cores under sustained load throttle, and
whichever arm goes second inherits a hotter machine.

[Experiment 008](../experiments/008-c-determinism/RESULT.md) established that
this host exposes no governor and no thermal zone, so Marginalia cannot record
the drift and it has to be **designed out** instead. Alternating does not remove
it; it applies it to both arms equally, which is all a comparison needs.

Recorded because the first instinct was to add runs, and more runs of a biased
order would have produced a tighter wrong answer.


## 2026-10-29 — A published surface excludes everything the reader caused to exist

Four times in one experiment, C++ broke the published surface in the same way
and wore a different disguise each time. The gate caught all four, and the tool
refused to key C++ at all until they were fixed
([015](../experiments/015-cpp/RESULT.md)).

| What the reading unit causes | How clang marks it |
| --- | --- |
| a usage flag on a declaration it used | `isUsed`, `isReferenced` |
| a template instantiation | nothing — a child carrying template arguments |
| a special member it needed synthesised | `isImplicit` |
| the absence of one it has not synthesised yet | `needsImplicit` |

The rule is one sentence: **a header's published identity covers what the author
wrote and nothing the reader caused.** Each of the four is safe to drop for the
same reason — what is dropped is derived from what is kept. An instantiation is
the pattern plus its arguments and the pattern is hashed; a synthesised copy
constructor is a function of the fields and the fields are hashed.

Recorded as a decision rather than four fixes because the fourth took five
minutes once the rule was written down and the first took an afternoon. C only
ever does this with flags, which is why the C implementation had an omission list
rather than a principle.

## 2026-10-29 — A check that names a symbol can only answer about the construct you guessed

Plan 3 named vague linkage as a C++ determinism source, so
[015](../experiments/015-cpp/RESULT.md)'s gate looked for one mangled symbol —
`??$twice@H@shape@@YAHH@Z` — in two objects. It found it in neither, because at
`-O2` clang inlines a one-line function template and emits no COMDAT at all.

Asked generally — *which symbols are defined in more than one object* — the
answer across the whole fixture was none, other than `@feat.00`, a COFF feature
flag. The byte comparison had been passing the entire time without ever covering
the case the plan said to cover.

So the check asks the general question and knows exactly one name, the one it
excludes. A probe then established by measurement which construct survives
`-O2`: a polymorphic class template does, taking the address of a function
template instantiation does not, and a large `inline` function is inlined
anyway.

The same shape as 007's `isUsed` lesson and 010's `referencedMemberDecl`
lesson: a list of the things we thought of is not a rule.

## 2026-10-29 — The fingerprint covers the version of the rules that derive the key

The index maps bytes to a key and skips the compiler, which is sound because a
key is a deterministic function of those bytes — **for a given version of the
walk**. It did not cover the walk's version, so the first run after fixing the
C++ namespace defect returned the broken keys and reported them as hits.

Nothing was wrong with the cache. It answered exactly the question it had been
asked, which was the wrong question. Principle 7's silent failure arriving
through the cache rather than through the compiler, and the second time in this
project that a cache was the most dangerous component in it.

`EXTRACTION_RULES` is now part of every fingerprint, and a test fails when the
omission or scope tables move so the version cannot be forgotten. The test
cannot see a change to the rendering code and says so — that part is still a
human remembering, which is recorded as a weakness rather than claimed as
covered.

It was found by looking at a `FROM index` column and asking why a number had not
changed. No gate was watching for it.

## 2026-10-29 — A baseline belongs inside the alternation, not before it

The third time a baseline has flattered this project's numbers, and the second
time in the same experiment.

[014](../experiments/014-deferred-derivation/RESULT.md) already recorded that
two arms of a comparison must alternate, because four cores under sustained
load throttle and whichever arm goes second inherits a hotter machine. That fix
was applied *between the two policies* and not between a policy and the thing it
is compared against: the status quo was measured once, in its own block, before
any scenario ran. It therefore got the coolest machine of the run, and every
policy was measured against a baseline taken under better conditions than
itself.

It was caught while writing Plan 3's verdict, by running the experiment three
times and getting cold-build figures of +24%, +19% and +46% for the same code.
A conclusion that moves by a factor of two between runs is not a conclusion.

**The fixed comparison vindicated the original conclusion and improved it** —
+13% with bands overlapping, against the published +24% — so the defect had been
inflating the cost rather than hiding it. That is worth recording precisely,
because the temptation on finding a measurement defect is to assume it was
flattering. This one was not, and the only way to know which was to fix it.

`--policy compile` now runs inside the same alternation as `eager` and
`deferred`, so **every scenario carries its own baseline** and the comparison is
always within one block on one machine state. The figure measured up front is
still printed, labelled as being for scale and explicitly not the comparator.

The general rule, now stated once rather than rediscovered per experiment: **a
comparison is only valid between measurements interleaved on the same machine.**
Not the same host, not the same script — the same alternation. Anything measured
in its own block is context, not a comparator.

## 2026-10-29 — libuv is Plan 4's fixture, and the question it answers is not 012's

`https://github.com/libuv/libuv`, read-only at
`C:\Development\repos\reference\libuv`. Chosen over curl, mbedTLS, Lua and fmt
on four properties, three of which were measured rather than assumed in
[016](../experiments/016-libuv-fan-in/RESULT.md): zero external dependencies, a
unit list the project itself declares, 37 units that all preprocess cleanly
under the declared toolchain, and a shared-header hierarchy with `uv.h` read by
35 of those 37.

**It cannot answer the question 012 answered, and the plan says so up front.**
libuv is one library with no internal project graph, so there are no dependent
projects to leave on the shelf. 012's 28% counts avoided *project* rebuilds
across a graph; Plan 4 counts avoided *translation unit* rebuilds inside one
library. Naming that before the measurement exists is the point — the two
numbers will look comparable when both are published, and they are not.

The cross-project interface boundary therefore stays proven on the managed path
only. A native tree with a real project graph is a separate decision.

## 2026-10-29 — Ask the preprocessor what a unit reads, never the text

[016](../experiments/016-libuv-fan-in/RESULT.md) set out to answer the one
question Plan 3's verdict called deciding — how often a shared header is really
edited — and its first answer was **51.5%** of relevant commits. Resolving the
same includes with `clang -MM` gives **46.1%**.

The cause is that `uv.h` picks its platform header with `#if`. A textual scan of
`#include "..."` lines reaches `include/uv/darwin.h` and `src/unix/internal.h`,
so a Windows build appeared to share headers with every unix-only commit in
libuv's history. The textual closure is 30 headers; the real one is 19.

[009](../experiments/009-translation-unit-identity/RESULT.md) already decided
that a unit is keyed on its *preprocessed* form. This is the same fact arriving
one level up, in a measurement rather than in a key: **any question of the shape
"what does this unit read" is a question for the preprocessor**, including the
ones asked in a harness that never compiles anything.

Caught before publishing rather than after, which is a first for this project —
and only because the two methods were both run instead of the cheap one being
trusted.

## 2026-10-29 — A floor is a baseline, and that is the third disguise

[014](../experiments/014-deferred-derivation/RESULT.md) learned that two arms of
a comparison must alternate. The entry above learned that a *baseline* is one of
those arms. [017](../experiments/017-parse-against-compile/RESULT.md) found the
same fact wearing a third costume: a **floor probe** — what every unit pays
before its own first line — is also a baseline, and it was measured in its own
block at the end of the run.

It reported that parsing `uv.h` alone costs **174% of a whole unit's parse**,
which cannot be true, since that unit includes `uv.h` and then its own code. The
companion figure at `-O2` was 96%, which is plausible, and which would have been
published without the impossible one sitting next to it.

The impossibility is the only reason it was caught. A baseline outside the
alternation does not usually produce a number you can refute from first
principles — it produces one that is merely wrong.

The rule stands as written and now has a wider reading: **anything a measurement
is divided by is an arm of that comparison, and every arm alternates.** Not the
status quo only, not the policy only — whatever sits in the denominator. The
harness now carries the floor as a third arm in the same rotation and refuses to
print a share above 100%.

## 2026-10-29 — The C mechanism cannot key the commonest struct idiom in C

Pointed at its first real tree, interface extraction **refused to key libuv at
all**. `include/uv/win.h` contains `typedef union { ... } uv_cond_t;` — a record
with no name of its own, named by the typedef that follows it —
and [interface.rs](../src/interface.rs) returns an error rather than publish a
declaration it cannot cite.

**The refusal is correct and the gap is ours.** An unnamed declaration cannot be
named in anybody's use-set, so it cannot be excluded from anybody's key; keying
around it would be a silent false negative, which is the one failure principle 7
exists to prevent. It failed loudly, which is what it is supposed to do.

But `typedef struct { ... } name;` is one of the most common constructions in C.
Every Collection program this project has ever used writes `struct rect { ... }`
with a tag, so nine change patterns, 290 decisions and five experiments never
reached it. **010's "interface extraction works for C" was measured on a fixture
that happens to avoid the idiom most C headers are written in.**

Recorded now, before it is fixed, because the shape of the lesson is older than
the bug: a Collection written to exercise a mechanism will exercise the
mechanism its author was thinking about. 007's `isUsed`, 010's
`referencedMemberDecl`, 015's four reader-dependence defects and this are the
same finding five times — **the list of things we thought of is not a rule**,
and only code nobody wrote for us can say so.

## 2026-10-29 — The real tree held three more defects, and two were wrong answers

The entry above recorded the typedef refusal before it was fixed. Fixing it
walked into two further defects and one more refusal, and the shape of the set
matters more than any single one of them.

**What a declaration is called is not its `name`.** `typedef union { ... }
uv_cond_t;` produces an unnamed tag followed by the typedef that names it, and
clang states the link itself as `ownedTagDecl`, so it is taken from the compiler
rather than paired by position. 26 of libuv's published declarations are this
shape. A **loud refusal**, which is what made us look.

**An enum was published under a name nobody writes.** A unit writes
`UV_HANDLE_CLOSING`; clang reports that as an `EnumConstantDecl` of that name
whose type is plain `int`. The enum's own name appears nowhere in the reading
unit, so the enum was published, nobody cited it, and **a changed constant moved
no key while the object bytes moved.** Measured on a two-file fixture: the key
held at `eb8d42ac67a5` across `A = 1` and `A = 7`, and the objects differed. A
**wrong answer**, shipped, and nothing in the project would have told us. An
enum is now published under its constants as well as its tag.

**A macro hid which file a declaration was in.** Clang writes `loc.file` only
when the file changes, and a declaration that came out of a macro has no `file`
at all — only `spellingLoc` and `expansionLoc`. Clang then never writes `file`
again, because from its point of view nothing changed, so **every declaration
after it inherits the wrong file for the rest of the unit.** `src/win/signal.c`
opens with `RB_HEAD(...)`, so all 1,187 of its own definitions were published as
`src/win/req-inl.h`'s surface and ten names hashed differently depending on who
read them. A **wrong answer**, caught by `published_consistently` — the gate
earning its existence on the first real tree it was pointed at.

**An anonymous member's type is spelled with its position.** `struct { ... }
unused_;` inside `uv_cond_t` is spelled `struct uv_cond_t::(unnamed at
…\win.h:251:3)`, and `check_spelling` refused any such spelling. That refused
all 37 units over 11,939 spellings in four forms, most of them Windows SDK types
reaching in through a field. The position is now stripped and the tag word and
enclosing type kept, which is the treatment `loc` and `range` already get; the
refusal remains as the net for a shape the normaliser does not recognise. Asked
before changing, because a refusal is a safeguard and narrowing one on our own
judgment is not ours to do.

**Two of the four were wrong answers rather than refusals, and that is the
finding.** 010 concluded "interface extraction works for C" with 2 wasted
rebuilds of 290 and *zero missed changes*. That was true of the Collection, which
has no enum, no anonymous member, no typedef'd tag and no declaration-producing
macro — four constructions that are ordinary in every C header anybody ships. The
honest restatement is that **the mechanism was exact on the constructions we
thought of**, and the two it did not think of failed silently.

What makes it bearable is that both silent failures became visible the moment
real code arrived, and one of them was caught by a gate written for exactly this
and never before fired. What does not make it bearable: nothing in 010 could have
caught them, because 010 wrote its own fixture. The lesson is the one five
entries now repeat and this one prices — **a Collection exercises its author's
imagination** — and the answer is not a longer list of patterns. It is a real
tree, earlier.

After the fix all 37 units key, the consistency gate passes across all 37, and
010 and 015 are unchanged at 2 of 290 and 9 of 55 with zero wrong.

## 2026-10-30 — The expected answer gets the same audit as the surprising one

[Plan 4](PLAN-4.md) item B was written as a gate that might fail. libuv's history
reaches back to 2011; `_WIN32_WINNT=0x0A00`, C11 and a 2024 Windows SDK were
expected to stop working some distance back, and the plan said so in as many
words: *"This is a real risk rather than a formality."*

[018](../experiments/018-commit-range/RESULT.md) measured it and the gate does
not fail. Today's clang 21.1.6, cmake 4.3.1, ninja and a 2024 SDK build libuv
back to `7e6681f7`, 2018-06-14 — **the commit that introduced CMake to libuv.**
1,753 commits, 8.4 years, a third of the history, and the boundary is the absence
of a build system rather than anything about the compiler. Rule 1's refusal to
pin a historical toolchain per commit, which looked like the expensive honest
choice, cost nothing at all.

**But the first clean-looking answer was wrong, and it was wrong in the direction
the plan predicted.** The harness put the boundary at `edbf2934`, 2019-10-04. That
commit is `project(libuv LANGUAGES C)`. Before it, a bare `project(libuv)` enables
C++ as well; the harness declared a C compiler and nothing for C++, cmake
auto-detected `clang++` beside `clang-cl`, and cmake 4 refuses to mix a GNU and
an MSVC frontend variant. Declaring `CMAKE_CXX_COMPILER` moved the boundary 356
commits further back.

Four harness defects in four experiments now, and this one is a different kind.
[017](../experiments/017-parse-against-compile/RESULT.md)'s floor probe reported
174% of a quantity it cannot exceed; that is impossible on its face and was
caught in minutes. [014](../experiments/014-deferred-derivation/RESULT.md)'s
baseline inherited a different machine, which showed up as a ratio that moved by
a factor of two between opt levels. Both were caught because the number was
*absurd*.

**This one was not absurd. It was the hypothesis.** "A 2026 clang stops working
on 2019 source" is precisely what item B was written to discover, so the number
arrived already explained, and an explained number does not prompt a second look.
It was caught only because the boundary fell on a suspiciously tidy landmark and
the landmark was checked against the project's own history.

So the rule this project already had — *measure, do not reason* — is not enough
on its own, because the measurement here was real. The addition is: **a result
that confirms what you expected is audited exactly as hard as one that does not,
and preferably harder, because nothing about it makes you look.** Three of the
four harness defects were caught by their own implausibility. That is not a
method; it is luck with a good temperament, and it does not scale to the cases
where the wrong answer is the one you were hoping for.

What is still open, and stated rather than rounded up: **contiguity across all
1,753 commits is sampled at 20 points, not proven.** All 20 passed. Proving the
rest is about 11 hours serial, a bisect cannot substitute for it because one bad
commit inside the passing region ends a contiguous range while everything older
still builds, and item D's replay has to build every commit in the range anyway.

## 2026-10-30 — The fingerprint is too broad, and a real replay is what showed it

[Plan 4](PLAN-4.md) item C built the unit-graph replay and ran it over 24 real
libuv commits. [019](../experiments/019-libuv-replay/RESULT.md) has the numbers:
**55 of 91 unit rebuilds avoided, 60.4%**, identity never worse than the
timestamp rule on any commit, and — for the first time on a real tree — the
stronger gate run and passed: **852 objects served from the shelf were compiled
anyway and came out byte-identical**, so no change was missed.

That gate is the one worth having. The subset check, `REBUILT ⊆ STALE`, catches
identity being *worse* than Make. It cannot catch identity being *wrong*, and a
unit left on the shelf whose object would have differed is a silent failure that
ships. Running it is only possible because
[008](../experiments/008-c-determinism/RESULT.md) established byte-identical
output for C; without that there is nothing to compare.

**The finding that matters is a cost, and it is not the one Plan 3 deferred.**
47% of the run's wall time went on four commits where nothing was stale and
nothing was avoided — 34 to 51 seconds each. `headers_of` hashes *every* header
under the project root into one digest, and that digest is in every unit's
fingerprint. libuv's root holds `src/unix/`, `test/` and `docs/` alongside the 19
headers a Windows build actually reads. So a commit touching `test/test-list.h`
moves the digest, all 37 fingerprints miss, and 37 compiler derivations run to
establish that nothing changed. `418f0720` — *"unix: remove O_CLOEXEC fallback
code"*, five files, none of them compiled or included on Windows — cost **50.9
seconds to avoid nothing.**

Plan 3 priced the cold build and moved the derivation off the critical path.
This is a *warm* build paying full derivation on a commit it should not have
looked at twice, and deferral does not help: the units are all recorded, so the
policy derives. The fix is to narrow what the fingerprint covers to the headers
a unit's own closure contains, which is a design change and not this item's.

**Why 010 and 015 could not have found it.** Every header in the Collection is
read by every one of its units, so there is no such thing there as a header
change that cannot matter. The breadth of the fingerprint was invisible because
the fixture had no breadth. That is the same sentence as the entry of 2026-10-29
and it is now the sixth time: **a Collection exercises its author's
imagination.** What is new is that this time the imagination failed about a
*cost* rather than about a correctness case.

**And the harness invented 852 failures before it found anything real.** The
first full run reported a missed change on nearly every unit, including on
commits where nothing had changed at all. libuv's cmake flags omit
`-mno-incremental-linker-compatible`, so two compiles of the same unit differ by
one byte at offset 4 — the COFF header's `TimeDateStamp`. This project's own
`docs/TOOLCHAINS.md` records that flag and names that defect, and the harness did
not use it.

The lesson is not "add the flag". It is that the harness had no control. 017
refuses to publish a ratio when its control does not reproduce 011's; this
harness now compiles one unit twice, a second apart, and **aborts** if the bytes
differ, naming offset 4 when that is where they differ. A verification of
something unverifiable is worse than no verification, because it produces a
number.

**A live defect in shipped code, found the same way.** `compile_commands.json`
from a cmake build is MSVC-dialect and `units.rs` was written for the GNU
driver. `-MM` is ignored by clang-cl with a warning, so an include closure comes
back empty and every unit looks untouched by every header change. Worse,
`-E -P` **exits 0 with zero bytes**: in the MSVC dialect `/P` means *write the
expansion to a file*, so the driver accepts it and prints nothing, and a key
hashed from that output is the hash of the empty string — identical for every
unit in the tree, so every unit would recognise every other.
`Scheme::Preprocessed` now refuses an empty expansion instead of hashing it, and
`Toolchain` carries the dialect. Two drivers, three probes, and two of the
differences fail silently.

## 2026-10-30 — The fingerprint now covers what a unit reads, and that was half the cost

The entry above found it: 47% of a replay's wall time went on four commits where
nothing was stale and nothing was avoided, because `headers_of` hashed every
header under the project root into one digest and put that digest in every
unit's fingerprint.

Narrowed, and re-measured on the same 24 commits.

```
  wall over 24 commits          344.0 s  ->  155.2 s   (55% less)
  the four no-op commits        162.6 s  ->    0.45 s  (360x)
  their share of the run            47%  ->    0.3%
  the three shared-header       143.8 s  ->  145.3 s   (unchanged)
  unit rebuilds avoided        55 of 91  ->  55 of 91  (identical)
  objects verified identical         852 ->  852       (identical)
```

**The closure comes from the preprocessor, not the parser, and that is not a
detail.** A header containing only macros publishes no declaration, so it never
appears in `published` — and `d6d3959f` is a real libuv commit that changes a
buffer size in `src/uv-common.h`. The expansion lands in the reading unit's own
AST so its key does move, but a fingerprint built from the declarations would
not have covered that header, would have hit, and the moved key would never have
been computed. Deriving the closure from what the walk found would have been the
obvious implementation and a silent missed change.

It costs nothing, because `-MD -MF` rides along with the AST dump: one compiler
process produces both the key and the exact dependency list. The list is
recorded against the unit's *name* rather than its contents, because the point
is to know what a unit reads **before** hashing anything.

**Precision did not move, and that is the check.** An unsound narrowing shows up
as *more* avoided — units recognised that should have been rebuilt. The avoided
count stayed at exactly 55 of 91 and all 852 served objects still verify
byte-identical. The change altered when the compiler is asked, not what the key
says. Six safety cases are written down in `fingerprint`'s doc with one test
each, including the one that is easy to miss: a new header appearing on disk can
shadow one a unit already reads through `-I` order without any file in that
unit's closure changing, which is why a digest of every project header's *path*
is in the narrow fingerprint.

**What it does not fix is the more important half.** The three shared-header
commits cost the same before and after. When `src/uv-common.h` moves, 32 units
read it, all 32 fingerprints miss *correctly*, and 32 derivations run at roughly
a compile each. That is [017](../experiments/017-parse-against-compile/RESULT.md)'s
ratio applied to the case
[016](../experiments/016-libuv-fan-in/RESULT.md) prices at 35–46% of relevant
commits, and Plan 4's second kill criterion already fires on it.

So the 47% was **our** waste and it is gone. What remains is the real cost, and
no amount of narrowing reaches it: the only routes left are the ones 017 named —
the clang plugin, or a precompiled header that stops `windows.h` being 88–94% of
every parse.

One decision recorded rather than left implicit: the fingerprint's scheme line
moved to `v2`. A v1 note says "the whole tree has not moved" and a v2 note says
"this unit's closure has not moved"; reading one as the other would serve a key
that was never computed from what it claims. The broad form is still there as
the fallback for a unit whose closure has never been recorded, because being too
broad costs a derivation while being too narrow serves a stale key, and only one
of those is a wrong answer.

## 2026-10-31 — Identity is three times as precise and four and a half times as dear

[Experiment 020](../experiments/020-replay-measured/RESULT.md), Plan 4 item D.
019 counted what each rule would rebuild; this runs both over 99 commits of
libuv, reports processor time beside wall time, and compares object bytes
across commits to see what the commits actually needed.

| over 99 commits | timestamp rule | identity | needed |
| --- | --- | --- | --- |
| Unit rebuilds | 279 | **75** | **49** |
| Wasted | 230 — 82.4% | 26 — 34.7% | — |
| Wall | **106.7 s** | **483.2 s — 4.53x** | — |
| Processor | **314.5 s** | **1537.0 s — 4.89x** | — |

**Precision is not the problem and cannot be the fix.** Identity avoids 73.1% of
the rebuilds — better than 019's 60.4% on a longer range — and still loses,
because the cost is paid per question asked rather than per answer that turns
out to be wrong. Writing `S` for the rule's rebuilds, `R` for identity's, `C`
for a compile and `D` for a derivation, identity wins only when `D < C(1 − R/S)`.
Over the eight shared-header commits that is `D < 0.77C`, and `D` measures
**4.3C**. **The derivation has to get 5.6x cheaper before precision of any
degree pays on that case.**

`efec5297` states it without any arithmetic: 32 units stale, identity
recognised **all 32**, **no object moved** — it was exactly right about every
unit — and it paid 49.3 s against the rule's 17.1 s.

## 2026-10-31 — A derivation is a parse plus 83 MB of JSON, and two published ratios understate it

017 measured `-fsyntax-only` against `-c` and published 0.77–0.84. That
reproduces on libuv's median unit (0.76) and **it is not what a derivation
costs**. A derivation is a parse *plus writing the AST out as JSON*, and on a
unit that includes `windows.h` that JSON is **83 MB** on the median unit and
**126 MB** on the largest. Serialising it costs more than parsing it: 906 ms
against 453 ms, where the whole compile is 593 ms.

Through the binary, one unit cold is **5.1–5.5x** the processor time of compiling
it; the whole 37-unit cold build is **6.26x**, at 1.06x the wall time. About
two thirds of the excess is the compiler, the rest is librarian reading that
JSON back.

010's 87%–116% is sound for what it measured: a Collection of five-line units
whose AST is a few KB and contains none of `windows.h`. **Both figures are
understatements on a real tree**, and the restatement belongs where a reader
meets them, so 017's and 010's results now say so.

The practical consequence is that the routes 017 named are not optimisations,
they are the condition for this working at all on native code. A precompiled
header or the clang plugin has to deliver that 5.6x.

## 2026-10-31 — 016's 67.4% is a wash, because a checkout does not touch the tree

016 reported that 67.4% of libuv's history touches nothing a Windows build
reads, and attached a condition: it is a win **only if** the replay checks out
each commit, because "a checkout moves every file's modification time, so Make
rebuilds all 37 units and identity rebuilds none". The condition was stated and
never measured.

**Measured from the filesystem after each of 99 checkouts: git rewrote 254
files in a ~483-file tree**, about 2.6 a commit, against 256 named by the diff —
the two missing are deletions, which remove a file rather than touch it. `git
checkout` writes only what differs.

So on the 75 commits where nothing is stale, ninja decides there is nothing to
do for a **measured** 85 ms, and identity asks for 147 ms. Identity loses 4.6 s
of wall time and 25.8 s of processor time over those commits. A small constant
loss, not the largest win in the file.

016's framing holds for a *fresh* CI checkout, which writes the whole tree. It
does not hold for a checkout between adjacent commits — which is what a replay,
a branch switch and an incremental CI job all do. **The number stays; the
conclusion drawn from it does not.**

## 2026-10-31 — Ask which commits carried a favourable total

020's first run put the loss at 2.35x. It is 4.53x, and the difference was our
own harness being generous to us.

019 made every unit stale on any commit touching `CMakeLists.txt` or `cmake/`,
because the flags *may* have moved. Measured: **8 of 99 commits were classified
that way and they carried 43% of the timestamp rule's entire wall time**, and on
**6 of the 8 the flags had not moved at all** — identity rebuilt nothing, no
object changed, and ninja would have rebuilt nothing either, since it rebuilds a
target when its command line changes. The harness was charging the rule it is
measured against **58.9 s of wall and 204.3 s of processor time no build system
would spend.**

The flags are now compared between commits, and everything goes stale only when
they really moved; a unit the previous commit did not have is stale regardless,
because it has no object.

**This is 018's lesson recurring one experiment later.** Identity ahead of the
timestamp rule on build-file commits is what the thesis predicts, so nothing
about the first number invited a second look. What found it was asking **which
commits carried the baseline's cost** — a question worth asking of any
favourable total, and the only reason this one was asked is that 018 wrote the
same lesson down.

A second defect, caught by a control rather than by a result: the processor-time
measurement passes a 64-bit `HANDLE` to a Windows job object, and left to
ctypes' defaults it was truncated to 32 bits. Here it failed loudly. In a less
careful harness the same defect reports a **processor time of zero**, because a
per-process reading of work done in children *is* zero — which is exactly the
figure this experiment exists to produce. The control refuses to proceed unless
N children each burning T seconds account for about N·T and processor time comes
apart from wall time.

## 2026-10-31 — Kill criterion 3 fires, and it is recorded as a FAIL

[Plan 4's verdict](VERDICT-4.md). CONCEPT.md says of the four kill criteria:
"Any of these is a stop, reported as a FAIL with the measurement attached. Not a
pivot, not a reframe." **The bookkeeping criterion fires for C on real native
history**, and the measurement is 4.53x the wall time and 4.89x the processor
time over 99 commits of libuv with both rules run and alternated.

It does **not** fire for C#, where consulting is 1313x cheaper than the work and
28% of dependent rebuilds are avoided over real history. The other three
criteria do not fire, and the one everybody expected to — interface extraction
for native code — is stronger than when Plan 4 began: 3588 objects served from
the shelf over real history, every one byte-identical to a fresh compile.

So the claim narrows, openly and with the number attached, rather than quietly:
**content identity is proven correct and precise on real C history, and it is
not yet worth running there.** The criterion's status table in
[CONCEPT.md](CONCEPT.md#where-they-stand-2026-10-31) now says so, because a
reader of that file alone would otherwise not know that one of the four has
fired.

What is *not* restated is every precision figure. 010's 2-of-290, 015's 9-of-55,
008's eight-of-forty-five and 012's 28% are hash and byte comparisons; the first
two reproduced exactly after all of this plan's changes.

## 2026-10-31 — The next plan is not a cheaper parse, it is not moving the SDK

Plan 3 framed A′, the clang plugin, as *one parse, two products* — worth about
the cost of a second parse. Measured, that undersells it by most of its value.

The AST of `src/win/stream.c` holds **11,025 top-level declarations. 903 are the
project's** — 4.35 MB of 40.6 MB attributed, **10.46%**. `winnt.h` alone is 2,331
declarations and 6.97 MB, larger than every libuv header put together.

**So 90% of what every derivation serialises, pipes and parses back is the
Windows SDK — and the key already declines to cover it.** 019's sixth safety
case is explicit that a header outside the project is not covered, because the
compiler and SDK versions stand for that tree. The pipeline moves 75 MB a unit
of declarations the design has already decided not to read, 37 times a build.

That is the whole 5.6x, in plain view, and it reframes what to build next: not
*share the parse*, which is the smaller half, but **ask the compiler for the 903
declarations instead of all 11,025.**

The precompiled header stays the cheap control to run first, because it tests
the half that needs no LLVM install — and because this reasoning predicts it
will not be enough, which is exactly the kind of prediction this project has a
poor record on and should therefore measure.

## 2026-10-31 — Item A removes 4% of a derivation, and the premise was never the problem

[Experiment 021](../experiments/021-derivation-phases/RESULT.md), Plan 5 item A.
The item proposed extracting a header's published surface once rather than once
per reading unit, on the arithmetic that when `src/uv-common.h` moves, 32 units
read it and this project runs 32 AST dumps to extract one header's surface 32
times.

**That arithmetic is correct and it is not the cost.** Each of those 32 dumps is
needed for its own unit's declarations regardless of the header: a unit's
identity is its **own** declarations plus the set of published names it **uses**,
and `interface::view` produces both from that unit's own AST. Neither is
shareable. What per-header extraction shares is the `published` map, which is
the **walk** — and the walk is **2–4% of a derivation** across four runs.

| | of a derivation |
| --- | --- |
| parse | 25.8% |
| serialise the AST as JSON | 25.7% |
| read that JSON back | 44.5% |
| **walk — what item A shares** | **4.1%** |

**The kill criterion written for this item caught the wrong failure.** Plan 5's
first criterion was that a header's surface might not be a property of the
header. It is one — 019 measured it across all 37 units with a gate written for
exactly that. The premise held; the conclusion did not follow from it. Criteria
written before the work are a floor, not a substitute for measuring the share
the saving has to come out of.

**And the number was available before the item was written.** `Phases` has
separated dump, read and walk since experiment 010, and
`librarian unit --cost --scheme declarations` prints the whole split. Nothing
had to be built to find this out. The plan was written from arithmetic about
units and headers rather than from the measurement already in the tool.

## 2026-10-31 — The cost is a JSON round trip, and no single route clears the bar

021 priced every route Plan 5 names from one decomposition, because the same
four numbers answer all of them.

**Writing an AST out as JSON and reading it back is 70–80% of a derivation.**
The parse — what 017 measured and what a precompiled header addresses — is
18–26%. The split *between* writing and reading is not claimed: serialising is a
residual, because no flag separates producing an AST from writing it out, and
the two halves trade places between runs while their sum stays inside ten
points.

| route | removes | of a compile | |
| --- | --- | --- | --- |
| A share the published surface | the walk | 257.9% | loss |
| B discard 90% of the JSON unread | 90% of the read-back | 161.1% | loss |
| C a precompiled header | 90% of the parse | 206.4% | loss |
| E the plugin — no JSON at all | serialise and read back | **80.2%** | on the bar |
| **C and E together** | 90% of the parse, serialise, read back | **17.8%** | **clears** |

The plugin alone measured 76.1%, 77.4% and 80.2% across runs against a bar of
77.1%. It **straddles** the bar, and on a machine whose runs of this experiment
disagree by a third that is not a claim either way. Only the plugin **and** a
precompiled header have room in them.

Both figures are arithmetic on measured shares and not measurements of the
routes: no plugin exists and nothing here built a precompiled header. What is
measured is the decomposition they would act on.

**This inverts Plan 5's ordering, and that is the finding about planning.** A, B
and C were put first because they need nothing this machine lacks. They cannot
reach the bar even combined, and the item blocked on an environment decision is
the necessary one. The plan ordered its work by what was convenient to start
rather than by where the cost was — so the environment decision it deferred to
item E is not a postscript, it is the plan.

What follows for items B and C is **not** recorded as settled here. Repricing an
item is a measurement; dropping one is a change to an agreed plan.

## 2026-10-31 — The cost FAIL is not a Windows result, and it needed no install

[Experiment 022](../experiments/022-linux-derivation/RESULT.md), Plan 5 item D.
The largest open flank [Plan 4's verdict](VERDICT-4.md) named was that every
ratio in it is dominated by `windows.h`, and that against glibc the numbers
could be genuinely different.

**They are not.** A derivation in compiler time alone is **0.90x to 2.54x** a
compile on Linux against 1.41x to 2.06x on Windows. Every row is above the 0.77
bar. The AST against glibc is about three times smaller — 27–48 MB against
85–126 MB — and the ratio does not improve, because **the compile shrank too**:
61 ms against 580 ms on the same unit. Both the derivation and the compile are
dominated by reading and processing the system headers, so making those smaller
shrinks both.

**One thing does change, and it is the useful half.** The plugin route — parse
and walk, no JSON — is **0.21x to 0.72x** on Linux against the straddling
0.76–0.80x 021 measured on Windows. It clears the bar on all three Linux units.
So the plugin is a marginal call on Windows and a comfortable win on Linux, and
the difference is entirely how big the system headers are.

**And 017's conclusion was platform-bound in exactly the way 017 said it might
be.** It concluded that unit size does not amortise the parse; on Linux
parse/compile falls 0.72x → 0.21x as units grow 8 KB → 75 KB, against Windows'
0.76x → 0.50x. **Its reason generalises better than its conclusion**: the parse
is dominated by the system headers, so whether size helps depends on how big
those are. Its own largest stated caveat was this, and it was right.

**It cost nothing to find out.** An AOSP prebuilt clang 21.0.0 was already on
the machine — a near match for the Windows side's 21.1.6, and far closer than
Ubuntu 24.04's apt clang, which is 18. So the apt install that was authorised
was not performed, because it was not needed and would have modified the
environment AOSP builds in for a worse version match. Nothing was installed,
nothing configured, and the AOSP tree was read for one binary and not modified.

## 2026-10-31 — A control on one unit is not a control

022's first pass at its filesystem control compared a single unit over `/mnt/c`
against a local copy, read **2.18x against 2.23x**, and concluded the mount did
not affect the ratio. The full run over three units reads **2.31x against
2.54x** — the mount slows the compile more than it slows the dump, so it
*flatters* the ratio by about 10%, and which column gets published depends on
knowing that.

The figures in that result are the local-disk ones for that reason. The lesson
is narrow and worth keeping: a control run on one point of a three-point
measurement tests the harness, not the thing the harness is about to claim.

## 2026-10-31 — The plugin clears the bar on Linux, and that needed no install either

[Experiment 022](../experiments/022-linux-derivation/RESULT.md), second half.
`librarian` was a Windows binary, so 022's first figures were the compiler's
side only and left nearly half a derivation unmeasured. **AOSP ships prebuilt
cargo and rustc 1.88.0**, and every crate the lockfile needs for x86_64-linux
was already in the Windows cargo cache, so it builds there offline in 13 seconds
with nothing installed and nothing downloaded. `libc 0.2.191` is in the lockfile
and not the cache because `cpufeatures` only wants it for aarch64-linux and
android; an x86_64 build never asks.

| | Linux | Windows |
| --- | --- | --- |
| parse | **9.2%** | 25.8% |
| serialise | 51.8% | 25.7% |
| read back | 33.8% | 44.5% |
| walk | 5.2% | 4.1% |
| derivation / compile | **300.6%** | 268.8% |

**The JSON round trip is 86% of a derivation here against 70-80% on Windows** -
*more* dominant, because the compile is nine times faster while the AST is only
three times smaller. The parse is 9.2%, so a precompiled header is even less use
here than there.

**And the plugin alone clears the bar: 43% of a compile against 77%**, where 021
measured it straddling at 76-80% on Windows. 43% to 51% across runs.

> **The 43% is superseded, 2026-11-01.** Gated over five whole repeats the
> figure is **49-62%, median 55%** - that sample was the low end of a range. The
> conclusion is unchanged and now holds on 5 of 5 repeats with 15 points to
> spare. See *The plugin's 43% was one sample*. So the
route that is a coin flip on Windows is comfortable on Linux, it no longer needs
a precompiled header beside it to pay, and the difference is entirely how big
the system headers are.

**The GNU driver path ran on real code for the first time.** 019 split the
dialect because clang-cl needed `/clang:-MM`, `/EP` and `/clang:-MD`, and found
two of three MSVC spellings failing silently. The GNU spellings had only ever
run against the Collection. All three units keyed, and the warm path answered in
0.03% of a compile.

What is **not** established on Linux: determinism. 008's gate is green for C on
Windows with `-mno-incremental-linker-compatible`, which stops clang writing a
clock into a COFF header; ELF carries no such field and the flag is not passed,
but that is a reason to expect the gate to pass rather than a measurement that
it does. Nothing there compares two compiles of one input, so 022 supports a
cost claim on Linux and not a recognition one.

## 2026-10-31 — A reconciliation guard is worth more than the number it guards

022's route arithmetic is computed by the harness, and `P + S + R + W` must equal
the measured derivation because `S` is a residual. That guard refused the run
**twice in succession**, both times on its author: first reading the warm column
as the read-back, then reading the literal `ms` as the parse, which awk coerces
to zero so the gap was exactly `P`.

Either would have printed a route table that looked entirely reasonable - the
same shape, the same verdicts, plausible percentages. Neither is the kind of
mistake a reader could catch. **The guard is the only reason this result is not
wrong**, and it cost four lines.

Two further things cost a run each and are worth writing down:

- **`/tmp` does not survive between `wsl.exe` invocations.** The distro shuts
  down and comes back empty. `decompose.sh` rebuilds and re-stages every time
  for that reason - and a silent rebuild hid an earlier failure for two runs.
- **A CRLF shell script fails without mentioning line endings, and I fixed the
  wrong thing.** A script rewritten through Python's text mode came back CRLF,
  and bash reported `set: -: invalid option` and a missing command whose name
  was a carriage return. The reflex was that `.gitattributes` lacked a rule —
  so it was overwritten with a six-line file. It had carried
  `* text=auto eol=lf` and an explicit `*.sh text eol=lf` from the start, in 33
  lines that also covered every source extension and the binary types. **Git
  normalises on checkout and on commit; it does not police a write to a file
  already in the working tree**, so no attribute could have prevented this.
  Restored from HEAD. The actual fix is to write shell scripts as bytes, never
  through a text-mode writer — and the actual lesson is the one already in this
  file: look at the target before overwriting it, especially when the change is
  a guess at a cause.

## 2026-10-31 - C's determinism gate passes on Linux, with no flag

[Experiment 023](../experiments/023-linux-determinism/RESULT.md). 022 measured
what a derivation costs against glibc and stated what it could not claim:
nothing there compared two compiles of one input, so it supported a cost claim
and not a recognition one.

**The gate passes on all three libuv unix units - byte-identical, two compiles
more than a second apart, from two different working directories - and it needed
no determinism flag.** On Windows it needs
`-mno-incremental-linker-compatible`, because clang writes the wall clock into
the COFF header's `TimeDateStamp`. ELF has no such field. So on Linux the
configuration this project keys on is the project's own flags unmodified, which
is one fewer departure from "the flags come from the project" than the Windows
path has.

**Debug information leaks the working directory on both platforms.** With `-g`,
two objects compiled from different directories differ in `.debug_str`, and the
directory is in there as a whole entry. Not a gate failure - `-g` is absent from
the configuration that is keyed - but a build that wants debug information needs
`-ffile-prefix-map` first.

## 2026-10-31 - A gate that can only say PASS is not a gate

023's first arm is a positive control: a unit containing `__TIME__`, which is
genuinely nondeterministic across a second boundary. **If the gate reports it
identical, the run stops and reports nothing else.** It caught it - one byte, in
`.rodata.str1.1`, because 1.2 seconds apart changes one digit of the seconds.

This is written down because the alternative has happened twice here.
[003](../experiments/003-swift-interface-stability/RESULT.md) reported a PASS
for an input that never compiled, because it looked for an output file instead
of checking an exit status. 008's own first probe reported two objects identical
because both compiles landed inside the same second - a gate that passes most of
the time and fails at random.

So three things are machinery rather than comments: the positive control runs
first and aborts on success, every pair's separation is **asserted** to exceed
one second rather than hoped for, and every exit status is checked with a
missing object treated as a failure.

One byte of signal is also the useful figure to keep. A real nondeterminism can
be that small, which is why a gate comparing file sizes, or spot-checking a
header, would have passed.

## 2026-10-31 - 010 reproduces against glibc to the unit, and the caveat is bigger

[Experiment 024](../experiments/024-linux-precision/RESULT.md). Every precision
figure this project had published was a Windows measurement. 010's harness, run
against glibc with an AOSP clang 21.0.0:

| over 290 decisions | Linux | Windows |
| --- | --- | --- |
| units the compiler moved | **28** | 28 |
| closure | 286 / 258 / 0 | 286 / 258 / 0 |
| preprocessed | 188 / 160 / 0 | 188 / 160 / 0 |
| **declarations** | **30 / 2 / 0** | 30 / 2 / 0 |

Identical, including the ground truth: the same 28 units genuinely needed
rebuilding on both platforms, measured by object bytes.

**Only runnable because of 023.** 010 decides whether a rebuild was needed by
comparing object bytes, so it needs the same input to give the same object. 023
established that on Linux with no flag. Without it there is nothing to compare.

**And the caveat is bigger than the result.** Every `#include` in the C
Collection is one of its own except `<stdio.h>`, so swapping the Windows SDK for
glibc swaps one header and the fixtures' own dominate every key. Exact agreement
is close to what should be expected, and it is **not** evidence about code that
leans on the system headers - which is where 020 and 022 measured the project's
own declarations at 10.46% and 25.34% of a unit's AST. The strong form of this
question is libuv's 37 units replayed on Linux, and it is not done.

That is 010's own restatement arriving a fourth time: a Collection exercises its
author's imagination.

## 2026-10-31 - Parameterise the harness, do not copy it

024 needed 010 run against another toolchain. Copying 372 lines of change
patterns and object-byte comparison to change a target triple would leave two
harnesses drifting, and the first figure that disagreed would be impossible to
attribute - platform, or divergence?

So 010 is parameterised in three places, with its Windows defaults untouched:
`LIBRARIAN`, `CLANG`/`CFLAGS_OVERRIDE`, and `PYTHON`. 024 supplies the Linux
toolchain and nothing else, so any difference in the numbers is the platform.
**And the Windows arm was re-run afterwards rather than assumed intact**, because
a parameterisation that quietly changes a default is how a published figure moves
without anybody noticing.

Two harness lessons, each of which cost a run:

- **`python` is not `python3`, in both directions.** 010 generates its large
  fixture with `python`, which is right on Windows where `python3` is a Store
  alias stub, and absent on Ubuntu 24.04 where `python` does not exist at all.
  Now `"${PYTHON:-python}"`, defaulted rather than detected.
- **A WSL run's stderr can arrive before its stdout.** The generator's failure
  was on lines **1 and 2** of an 87-line log, above everything that preceded it
  in time, because stderr is unbuffered while stdout through a pipe is
  block-buffered. `tail` and a `sed` range from the end both showed a run that
  merely stopped, with no error anywhere. The instinct on a truncated log is to
  read the end; here the answer was at the top.

## 2026-10-31 - 010 raced itself, and 018 had already written this down

While 024 was being written, 010's Windows arm failed with
`syntax error near unexpected token ')'` from an arithmetic expression two
hundred lines from anything that had been edited. The obvious reading was that
the parameterisation had broken it.

**It had not.** HEAD's copy and the edited one were run side by side, placed in
the same directory so their relative paths resolved identically, and both
completed cleanly with identical output; `bash -n` parsed both without
complaint.

The cause was **two concurrent runs sharing one `$WORK`**. 010 clears that
directory and then measures inside it, so the second run's `rm -rf` deleted the
first's tree mid-flight: key lookups came back empty, an array subscript became
the empty string inside `$(( ))`, and bash reported a syntax error. Nothing in
that message points at a collision, and the run had already printed two thirds
of a plausible table.

**018 recorded this defect under "my probe raced itself", and 019 and 020 were
given run locks because of it. 010 was not.** It has one now - a lock file in
`$WORK`, checked before the directory is cleared, removed on exit - verified
both ways: the Windows arm completes to its published figures, and a second run
against a locked `$WORK` exits 1.

Two things worth keeping from this:

**A lesson recorded in one experiment is not applied to the others.** 018's
entry says what went wrong and what to do; nothing carried it back to the
harness that already had the same shape. Writing it down is not the same as
fixing it everywhere it applies.

**The control was worth running for a reason other than the one it was run
for.** It was run to check that parameterising had not moved a published figure.
It had not. What it actually found was a race that would otherwise have stayed
in the harness, waiting for the next person to run two experiments at once.

## 2026-10-31 - The lock audit: nine harnesses had the same defect

010 raced itself because it clears `$WORK` and then measures inside it, with
nothing stopping a second run. 018 had recorded that defect and 019 and 020 were
given locks for it. The obvious next question is how many other harnesses are
the same shape, and the answer is **nine**.

| | |
| --- | --- |
| Locked now | 006, 007, 008, 009, 010, 011, 013, 014, 015, 023 |
| Already locked | 018, 019, 020's `measure.py` |
| Safe by construction | 005 - `WORK="$(mktemp -d)"`, unique per run |
| Nothing to clear | 001, 016, 017, 021, 024 |

Every one of the nine had a fixed scratch path, cleared it, and then measured
inside it. `$WORK` is now overridable in each, so two runs can be given separate
directories on purpose, and the lock is checked **before** the clear with the
trap installed **after** it - so a refusing run cannot delete the lock of the
run it collided with. Verified: all ten refuse with a message naming the
collision, exit 1, and leave the other run's lock in place.

Two things this audit says beyond the fix:

**A lesson recorded in one experiment does not apply itself to the others.**
018's entry says exactly what went wrong and what to do about it. Nothing
carried it back to the eight harnesses that already had the same shape, and 010
had to rediscover it two plans later. Writing it down is not fixing it.

**The symptom does not point at the cause.** A collision shows up as empty
variables and a plausible-looking table, or - as it did here - as
`syntax error near unexpected token ')'` from an arithmetic expression two
hundred lines from anything that changed. The first conclusion was that a
parameterisation had broken the harness. It had not.

Of the ten, 008, 009, 010 and 015 were run end to end immediately. The other
five - 006, 007, 011, 013, 014 - were initially left syntax-checked and
lock-verified only, on the grounds that each is a multi-run cost measurement of
many minutes and the change was character-identical. **They were then run too**,
sequentially so their timings would mean something, and what came back is the
entry below. All ten harnesses have now been run end to end with their locks in
place.

## 2026-10-31 - Re-running the five: every count reproduced, two bands did not

The lock audit left 006, 007, 011, 013 and 014 syntax-checked but not re-run.
They were then run, sequentially, so their timings would not corrupt each
other. All five exit 0 with no lock complaint, and the result splits cleanly.

**The counts and verdicts reproduce, everywhere.**

| | |
| --- | --- |
| 006 | 9 patterns, **6 stopped**, **0 disagreements with 001**, PASS |
| 007 | PASS both workloads, N=5; 13602 bytes per work against a published 13.6 KB |
| 011 | PASS - deciding cost less than it avoided in every scenario |
| 014 | every RECOG count identical: 48/1 on one implementation file, 49/0 on both header edits, **41/8** on the struct reordering, 0/49 cold |

That last row matters most: 014's own stated requirement is that recognition
must match between the eager and deferred policies on every warm row, and it
does. **Nothing about what the mechanism recognises moved.**

**Two published timing bands did not reproduce, and both moved against us.**

013's cold tax band, published as 83-97%, 89-106%, 90-104% across job counts,
came back **92-119%, 81-112%, 81-219%, 78-117%, 44-215%**. The claim those bands
support - that extraction parallelises as well as compiling, every band
overlapping - still holds. The tight "90-97%" does not.

014's cold block is the sharper one. Published: compile **1307 ms (1249-1464)**
against deferred **1482 ms (1370-1789)** - overlapping, which is the whole basis
for "the cold deferred build is not measurably different from the status quo".
Today: compile **1550 ms (1541-1591)** against deferred **1694 ms (1679-2790)**.
**+9% on medians and the bands do not overlap.**

This is not a comparison across runs. 014 measures its compile row *inside* each
scenario block precisely so the policies see one machine state - that was 014's
own correction, worth 11 points when it was made. So the disjoint bands are a
real within-block result, on this machine state, and every warm row moved the
same way: one implementation file 4.4x cheaper becomes **2.9x**, a comment in the
header +7% becomes **+23%**, a declaration added +10% becomes **+23%**, the
struct reordering +25% becomes **+35%**.

**Every one of those moved against identity**, which is consistent with the
derivation path - compiler processes and large ASTs - being more sensitive to a
loaded machine than plain compiling is.

**What is not claimed.** This does not show 014's published figures are wrong,
and they are not restated here: one run on a machine that has been working for
hours is no better evidence than the run it would be overturning. What it shows
is that **a conclusion resting on two bands overlapping is a property of the
machine state it was measured in**, and "not measurably different" is the most
fragile sentence in this repository. Settling it needs an alternation on a quiet
machine, which is what 014 already does by design and is not what today was.

## 2026-10-31 - This machine resolves 21%, so three published rows never meant anything

> **The 21% is superseded, later the same day.** The method below stands and the
> number does not: the same harness on the same configuration measured **129.2%**
> hours later. See *The floor is not a constant, and I published it as one*.

Re-running 014 did not reproduce its cold-build claim: published +13% with
overlapping bands, re-measured +9% with disjoint ones. The reflex is to decide
which run was right.

[Experiment 025](../experiments/025-machine-resolution/RESULT.md) asked the
prior question instead - how much do two runs of ONE UNCHANGING configuration
differ here? One workload, 49 units, no catalogue touched, 25 runs:

| | |
| --- | --- |
| min / median / max | **1276 / 1471 / 1581 ms** |
| spread | **20.7% of the median** |
| worst pair | **1.24x apart** |

**So neither 014 run measured anything.** +13% and +9% are both inside a 21%
floor, and three runs apiece cannot tell a real difference from a tight sample
sitting next to a loose one - which is exactly the shape today's run had, with
compile at 1541-1591 and deferred at 1679-2790. The two runs do not disagree;
they are two samples from a distribution wider than the effect.

014's *wording* turns out to be exactly right for a reason it did not give.
"Not measurably different" is literally true: not that the policies are equal,
but that this instrument cannot resolve them.

**007 corroborated it the same day**, independently: its own re-run reported a
**22.9% spread** on a C# workload - different language, different toolchain,
same machine, same floor.

**What is affected, and what is not.** Nothing load-bearing: Plan 4's FAIL is
4.53x, twenty times the floor, and every figure the project's conclusions rest
on clears it widely. What is affected is the bottom of one range - CONCEPT and
VERDICT-3 describe a shared-header edit as "7-25% worse", and the 7%, 10% and
13% rows are below resolution while the 25% is marginal. VERDICT-3 already said
"bands overlap" for the +10% row, which was the right call for the right reason;
the +7% row said "worse" without it, and now does not.

The direction of this correction is worth noticing: **it weakens the
Collection's figures and leaves the real tree's untouched.** The marginal numbers
were always the ones measured on 200-byte units.

## 2026-10-31 - Gate 2 needs a companion, and it is one block

Gate 2 requires a distribution rather than a single number, and 013 and 014 both
honour it - every figure ships with a band. It did not catch this.

**A distribution describes the runs it contains. It does not say what the
instrument can tell apart.** Two bands of three runs each can fail to overlap by
chance when the floor is 21%, and printing both bands reveals nothing about
that: a reader sees two intervals that do not touch and concludes a difference.

So the gate gains a companion, now in BENCHMARKING: **before claiming a
difference, measure the spread of the unchanged configuration and check the
difference exceeds it.** One extra block in a harness, and it would have
prevented a verdict resting on a 13% overlap.

What it cost to find: a session long enough to load the machine, a re-run that
disagreed with a committed figure, and the discipline not to pick a winner
between two runs that were both measuring noise.

## 2026-10-31 - The floor is not a constant, and I published it as one

An hour after committing "this machine resolves 21%", the same harness on the
same unchanging configuration at the same `--jobs 4` measured **129.2%**. The
median moved from 1471 ms to 3990 ms: not slightly noisier, **2.7x slower and
six times less repeatable**, within one day.

So the entry above was right about the method and wrong about the result. **A
floor measured once is a sample of a quantity that varies as much as the things
it was meant to bound.** 025's result no longer claims a number.

**What this changes.** The companion gate is not "measure the floor once and
cite it" - a stale floor is worse than none, because it reads as authority. It
is **measure the floor in the same run, from the same unchanged configuration,
and report every difference against it.** 014 now does exactly that, and its own
run reported 62.8% and marked three of its six rows *not measurable* rather than
inheriting this morning's 20.7%.

**And the floor is per build, which is what keeps the load-bearing figures
intact for the right reason.** It is measured on one build of a few seconds. A
ratio of totals summed over many builds averages that noise down, so
[020](../experiments/020-replay-measured/RESULT.md)'s 4.53x over **99 commits**
is a fundamentally better-conditioned measurement and is not bounded by this.
What is bounded is 014's whole loss column: single builds at 7-35%, and the
comment-in-header row **changed sign across three runs** - +7%, +23%, -6.5%. A
quantity that changes sign is not a small effect measured imprecisely.

## 2026-10-31 - I made 014's documented mistake, one experiment after writing it down

025 swept `--jobs` 1, 2, 4, 8 to test whether 014's oversubscription explains
its noise. Sequentially: 64.8%, 80.6%, 54.1%, 116.4% - 8 jobs clearly worst, the
hypothesis apparently confirmed.

Round-robin, the ordering **inverted**: 72.0%, 42.7%, **129.2%**, 62.1%. `jobs=4`
worst, `jobs=2` best, no trend. **The hypothesis is withdrawn.** The sequential
sweep was measuring thermal drift - the `jobs=1` block alone put four minutes of
sustained load on the machine before `jobs=2` started.

014's harness carries a comment warning about precisely this, about precisely
this machine: *"running one policy entirely after the other measures the machine
warming up as much as the policy... alternating does not remove the drift, it
applies it to both equally."*

That makes three: 014's first version, 013's five attempts, and this one -
committed one experiment after a decision entry titled "a lesson recorded in one
experiment is not applied to the others". **Reading the warning is not the same
as applying it**, and the sequential form is the one that feels natural every
time, because it is easier to write and the output looks like a trend.

The only defence that has worked here is structural: alternation built into the
harness, as 014 and 020 have it, so the natural thing to write is also the
correct one. `SWEEP` in 025 is round-robin and there is no sequential option.

## 2026-10-31 - 011 gated: two of six margins survive, and a null result reread

The floor gate was added to 014 and then, one entry later, to exactly one
experiment. 011 and 013 make timing claims too. Applying it:

**011's headline was "every change scenario costs less to decide than it
avoids".** Its harness now measures the spread of the same 49-unit build
repeated 12 times - **35% on this machine** - and reports every margin against
it:

| scenario | margin | |
| --- | --- | --- |
| header touched, same bytes | **+97%** | clear |
| declaration added | **+36%** | clear, barely |
| struct reordered | +34% | below the floor |
| macro changed | +32% | below |
| comment added | +29% | below |
| inline body changed | +22% | below |

**Two pay measurably; four are statements about the machine.**

**What it does not mean, and the distinction matters.** "Below the floor" is not
"does not pay", and **all six margins point the same way** - six of six
positive. That is collective evidence the direction is real even where no single
magnitude is. It is weak evidence and not a test: the scenarios share one
baseline compile figure and their avoided-sets overlap, so they are not
independent. The honest form is that the *direction* is consistent across six
and the *magnitudes* resolve in two.

**013 needed a different correction, not a gate.** Its conclusion is that
extraction parallelises exactly as well as compiling, read off bands that all
overlap. **An overlapping band is a null result, and a null result from a wide
instrument is not equality - it is an absence of resolution.** With bands 100
points wide a genuine 50% difference would also overlap. So it now reads "not
distinguishable from flat on this machine", which is weaker than flat and is
what the data support. The shape - both speed up, both saturate at the thread
count - survives, because a wide instrument still sees a shape.

**And one number corroborated the whole per-build argument.** 011's floor is 35%
on an 18-second workload where 025 measured 21-129% on a 1.5-4 second one. A
longer build averages the noise down. That is the mechanism that keeps 020's
4.53x over 99 commits well conditioned, and it was predicted by 025 before 011
measured it - the first thing in this sequence to go the way it was expected to.

## 2026-11-01 - The plugin's 43% was one sample. It is 49-62%, and it still clears

The figure this project kept citing as the reason to build a clang plugin -
**43% of a compile on Linux** - had never been gated. It was a ratio of 3-run
medians from a single run, on a WSL machine whose resolution floor was never
measured, and 025 had just found the Windows floor ranging 21% to 129% in a day.
A number that decides an investment should not be an ungated sample.

Repeating the whole decomposition five times:

| | |
| --- | --- |
| plugin share, min / median / max | **49.1% / 55.2% / 62.0%** |
| its own spread | 23.4% of the median |
| the compile floor it divides by | **110.8%** - min 221, max 550 ms, worst pair 2.49x |
| derivation / compile | 253-384%, where 300.6% was quoted |
| JSON round trip | 79-86%, where 86% was quoted |
| against Plan 4's 77.1% bar | **clears on 5 of 5**, worst case 62.0% |

**So 43.1% was the low end of a range and the conclusion survives anyway.** The
figure to carry is 49-62%; the claim that the plugin route clears the bar on
Linux holds on every repeat, with 15 points to spare at its worst. Every quoted
figure in 022 was at the favourable end of its range, which is the fourth time
today a number of ours leaned our way.

## 2026-11-01 - A ratio is better conditioned than either of its parts

The useful discovery is not the restatement, it is why the restatement is small.

The Linux compile alone varies by **110.8%** here. The ratio `(parse + walk) /
compile` varies by **23.4%**. Numerator and denominator are measured in the same
run under the same machine state, so the drift that dominates either one
**partly cancels in the quotient**.

That is why a ratio taken within a run survives a machine this noisy when an
absolute time does not, and it is the same property that makes
[020](../experiments/020-replay-measured/RESULT.md)'s 4.53x - a ratio of two
totals, each summed over 99 commits - the best-conditioned figure in this
repository.

**Two design choices made for other reasons turn out to be the ones that
survived.** 022 reports ratios within a run because comparing absolute times
across platforms is meaningless; 020 alternates its two arms per commit because
014's baseline had sat outside its own alternation. Neither was chosen for noise
immunity. Both have it.

So the rule worth keeping is narrower than "report distributions": **prefer a
ratio of quantities measured together over a difference of quantities measured
apart.** The floor gate catches a claim that cannot be resolved; this avoids
needing it.

What is still not bounded: only the compile's floor was measured, not the AST
dump's. The cancellation is inferred from the quotient being steadier than its
denominator, not measured on both halves.

## 2026-11-01 - The plugin is closed on this toolchain. The route is open without it

[Experiment 026](../experiments/026-native-extractor/RESULT.md), Plan 5 item E,
started after three plans of deferral.

**On Linux the plugin needed no install**, which is why it was finally tried:
AOSP's prebuilt clang ships 683 clang headers, 2000 LLVM headers,
`FrontendPluginRegistry.h`, `libclang-cpp.so`, accepts `-Xclang -load`, and has
assertions off so a normally-built plugin matches by default. Everything looked
present.

**It compiles to a 29 KB shared object, loads, and corrupts the heap.**
`nm -D` on `clang-21`: **0 exported clang symbols, 0 FrontendPluginRegistry.**
Not built with `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS`, so the plugin's undefined
symbols have nothing to resolve against; linking it against `libclang-cpp.so` -
which is what made the build succeed - gives the process a second copy of LLVM,
the plugin registers into its own registry, and two sets of LLVM globals corrupt
the heap. **A successful build that produces a broken plugin, failing as memory
corruption rather than as anything naming the cause.** A property of this build,
not of Linux.

**But the constraint was never "a plugin", and noticing that is the finding.**
021 and 022 measured the cost as the JSON round trip - 70-86% of a derivation -
and the figure they gate is `(parse + walk) / compile` with a **separate** parse.
That is precisely what a standalone tool pays. `libclang.so` is here and exports
the C API: **17 KB, plain gcc, nothing installed, no ABI matching, no symbol
export needed.**

**And it agrees with the JSON pipeline on the number a key is made of: 748
project declarations, exactly.** Two entirely different mechanisms - one
serialising 27 MB of JSON and parsing it back in Rust, one walking cursors in
process in C. The totals differ (3542 against 3790) because libclang's visitor
and `-ast-dump=json` do not enumerate implicit declarations identically, and a
result that needed those to match would be measuring the enumeration.

| unit | size | ratio (median) | |
| --- | --- | --- | --- |
| `src/fs-poll.c` | 8 KB | **46-91% (70%)** | **straddles 77.1%** |
| `src/unix/core.c` | 52 KB | 30-51% (33%) | clears |
| `src/unix/linux.c` | 75 KB | 12-34% (22%) | clears |

**022's prediction of 49-62% was wrong in both directions** - far too
pessimistic on large units, too optimistic on the small one - and **the
straddling case is the typical one**, because 016 measured libuv's median unit at
8.7 KB. So item E is **begun and not won**: the route clears comfortably on large
units and does not clearly clear on a typical one.

Not measured, and it cuts in our favour, so it is stated and not leaned on: each
invocation loads a 125 MB `libclang.so`, 138 ms cold against 50 ms warm, and a
build linking it into one process would pay that once for 37 units rather than
37 times.

## 2026-11-01 - A refusal gate saved the only number that mattered

026's extractor failed first with `fatal error: 'stddef.h' file not found`. The
clang **driver** passes `-resource-dir` implicitly; libclang does not, so a tool
has to.

What matters is how it surfaced. The extractor refuses to report counts from a
parse that produced errors, so it said so and exited. **Without that check it
would have reported a smaller and entirely plausible declaration count from a
half-parsed unit** - and 748, the one figure that corroborates the whole route
against the JSON pipeline, would have been some other number with nothing to
mark it wrong.

003 reported a PASS for an input that never compiled, by looking for an output
file instead of checking a status. This is that lesson built in rather than
written down - which, after a day in which three recorded lessons had to be
relearned, is the only form that has worked.

## 2026-11-01 - The walk ports onto cursors: 0 missed changes, and position does not leak

> **"Position does not leak" was wrong, later the same day.** It rested on
> patterns 01 and 02 passing, and they passed while an anonymous member's
> type spelling carried a source path and line number - because the medium
> fixture has no anonymous members. libuv found it in one run. See *libuv
> found two defects in one run that nine patterns could not*.

[026](../experiments/026-native-extractor/RESULT.md), continued. Porting
`interface.rs`'s walk onto libclang is **not a port**: that walk renders a
canonical string from arbitrary fields of clang's AST JSON, with an `OMIT` list
of ten keys each added because a measurement failed. The cursor API exposes
kind, spelling, type and children - not arbitrary node fields. A byte-identical
rendering is impossible, so this is a **second scheme** whose keys differ, and
one that has to earn its own validation.

Run over 010's nine change patterns, against what 010 measured in **object
bytes**: **0 missed changes.** Patterns 01 (a header comment), 02 (a header
reordered), 08 (a macro's value) and 09 (a `.c` body) come out **exact**.

Five patterns over-report, and that is the spike's omission rather than the
scheme's: it compares each unit's **whole published surface** instead of the
transitive use-set it cites, so any change to any published declaration moves
every unit. The evidence is which rows are exact - 08 and 09 are precisely the
patterns whose change lands in a unit's **own** declarations rather than in the
shared header, and every over-reporting row is a header change. The use-set is
the next piece; whether it then reaches 010's 2-of-290 is unmeasured.

**The first version missed four patterns and one cause explained all four.** It
rendered signatures only, and missed an inline body changing, an inline body
changing its result, a macro's value, and a `.c` file's own body.
`interface.rs` renders a declaration's **entire subtree**, and a signature is
not a subtree: an inline function in a header publishes its body because the
body is inlined into callers, and a macro is not a declaration at all but its
value lands in the expanded body of whoever uses it. `clang_Cursor_Evaluate` is
what makes the macro case work - the literal in the expanded body evaluates to
the new value, where the source token would still spell the macro's name.

**Two things the cursor API gives for free, and they are the two that cost this
project the most.** Five of `OMIT`'s ten keys - `isUsed`, `isReferenced`,
`needsImplicit`, `needsOverloadResolution`, the ids - exist to strip per-unit
contamination that made a header's surface depend on which `.c` file read it.
**The cursor API does not expose those flags at all**, and a cursor carries no
addresses: the class of defect `published_consistently` was written to catch is
absent by construction rather than by a list of things we thought of. And
**position appeared not to leak** - patterns 01 and 02 came out exact, which was
the real risk in rendering whole subtrees. **That conclusion was wrong**, and
the entry below records how: those two patterns passed while an anonymous
member's type spelling carried its own path and line number, because the medium
fixture has no anonymous members to carry one. Two patterns written to catch
position leakage passed on a scheme that embedded line numbers.

What this fixture cannot exercise: it has **0 anonymous declarations**, so none
of the four `publish_names` rules that 010 and 017 found defects in is tested
here. libuv had 26 declarations of that shape and refused the whole library over
the first one.

## 2026-11-01 - The use-set lands: 8 of 9 patterns exact, 0 missed

[026](../experiments/026-native-extractor/RESULT.md), continued. The spike's
five over-reporting patterns were attributed to its missing transitive use-set
rather than to the scheme. Implementing it confirms the attribution:

| | whole surface | the use-set |
| --- | --- | --- |
| missed changes | **0** | **0** |
| patterns over-reporting | 5 | **1** |
| published rows at the base | 30 | **13** |

**8 of 9 exact.** In 010's own units, 11 units moved across 45 decisions against
010's 10. The one extra is `name.c` on the struct reordering, pulled in by a
word in a canonical type spelling - the over-approximation this scheme
documents, and the direction it is allowed to be wrong in, because
over-approximation costs a rebuild and the other direction ships a stale object.

The closure matters and is not decoration: a cited declaration may name another,
and a change to that one reaches the unit through the first. Leaving it out is a
false negative.

**What this does not establish is parity with 010.** 010's 2-wasted-of-290 is
measured over two fixtures and 290 decisions; this is one fixture and 45. The
nine-pattern comparison is like-for-like and nothing more. And this fixture has
**0 anonymous declarations**, so none of the four `publish_names` rules that 010
and 017 found defects in is exercised - libuv had 26 of that shape and refused
the whole library over the first.

## 2026-11-01 - A failed build was survived on a stale binary, which is 003 again

While implementing the use-set, `publish.c` failed to compile - `CXEvalResultKind`
is a typedef of an anonymous enum, so `enum CXEvalResultKind` is an incomplete
type. The harness printed the compiler errors **and carried on**, producing a
full nine-pattern table.

Two causes, both the same shape:

- `gcc ... 2>&1 | head -10` discards gcc's exit status through the pipe.
- The guard was `[ -x "$OUT/publish" ]` - the presence of a **file** rather
  than the success of a **build** - and a previous run's binary was still there.

So the run measured the old scheme while reporting on the new one. **That is
003's defect exactly**: it reported a PASS for an input that never compiled by
looking for an output file instead of checking a status, and it is the lesson
this project has now relearned four times in one day.

Fixed by removing the binary before building and keeping the guard honest about
what it proves. The pattern worth extracting: **a guard that tests for an
artifact instead of an outcome passes whenever a previous run left one behind**,
and every harness that builds something before measuring it has that hole unless
it clears the target first.

## 2026-11-01 - libuv found two defects in one run that nine patterns could not

[026](../experiments/026-native-extractor/RESULT.md), continued. The libclang
scheme was 8 of 9 patterns exact with 0 missed changes on the medium Collection.
Pointed at libuv's unix units, the consistency gate failed immediately: **70 of
679 published names rendering more than one way.**

**Defect 1: redeclarations were not folded.** Diagnosed rather than guessed -
every unit produced *both* `(StructDecl uv_write_s)` and
`(StructDecl uv_write_s (FieldDecl data...) ...)`, a forward declaration and its
later definition. Not units disagreeing; one name declared twice in each, which
libuv's headers are full of and the Collection has none of. `interface.rs` says
it outright: "A name can be declared more than once in a header. Fold the
redeclarations together rather than letting the last one win."

**Defect 2: anonymous type spellings carried a source path and line number.**

    (UnionDecl union (anonymous at /tmp/.../libuv/include/uv.h:1523:3))

A path and a line number **inside a key**. It would depend on where the tree
sits on disk and would **move when a header is reordered** - the opposite of
what this project keys on. This is 017's fourth defect verbatim: `unused_`
inside `uv_cond_t` spelled `struct uv_cond_t::(unnamed at ...win.h:251:3)`,
fixed there by stripping the position and keeping the tag word.

**Patterns 01 and 02 - a comment added, a header reordered - passed EXACT with
that defect live**, because the medium fixture has no anonymous members. That is
the argument for a real tree in one sentence, and it is the fifth time in this
session that pointing something at libuv found what a fixture could not.

After both fixes: **679 published names, 0 rendering more than one way, 44 of 62
units keyed** (the other 18 are other platforms' units, needing flags only
libuv's build has). The nine patterns re-run unchanged at 8 of 9 exact - which
had to be checked, because both fixes changed the rendering.

**One hole stays open and it is the silent kind.** `interface.rs` refuses a
declaration it cannot name, because one nobody can cite is one nobody can be
excluded from. This scheme **counts** them: 29 across the units that keyed,
against the 26 the JSON walk found on the Windows units. Counting was deliberate
for a spike and is not acceptable in a scheme. The fix is `publish_names` -
publishing under every name a unit could write, its own, the typedef's if it has
none, each of its enumerators' - which are the four rules 010 and 017 found
defects in, and **none is ported**. Until then those 29 are excluded from every
key silently.

## 2026-11-01 - publish_names ported, the hole closed, and one more port defect

[026](../experiments/026-native-extractor/RESULT.md), continued. The libclang
scheme was **counting** declarations it could not name - 29 of them - where
`interface.rs` refuses, because one nobody can cite is one nobody can be
excluded from. The four rules are now ported:

| | before | after |
| --- | --- | --- |
| declarations with no citable name | **29** | **0** |
| distinct published names | 679 | **963** |
| names rendering more than one way | 0 | **0** |
| the nine patterns | 8 of 9 exact | unchanged |

The typedef-owner relation comes from `clang_getTypeDeclaration` on the
typedef's underlying type - the compiler stating it, not a positional pairing,
which is principle 4. Enums publish under **every enumerator**, because nothing
refers to an enum by its tag and 017 found that as a shipped silent failure.
Published names rising 679 to 963 is those two rules working.

**And adding them exposed a defect in the port.** Five units refused over
`an unnamed StaticAssert`. Traced rather than guessed: `src/uv-common.h`
includes `<assert.h>`, glibc defines `static_assert`, so libuv's STATIC_ASSERT
takes its C11 branch and becomes a bare unnamed `_Static_assert` in
`src/thread-common.c:31` - where the fallback branch would have been a *named*
function declaration.

`interface.rs` never refuses that, and the reason is the defect: **the unit's
own declarations never go through `publish_names`.** They go straight into one
`own_stream`, unnamed, because a declaration in the `.c` file is published to
nobody - hashed wholesale into the unit's own identity, with nothing for a
dependent to cite. Only **header** declarations have to be nameable. The port
applied the requirement to everything.

One thing this says about the original scheme, worth recording: because it never
asks, **a `_Static_assert` in a `.c` file is never refused by it**, and all of
libuv's are in `.c` files. One in a header would be - so that path is still
unexercised on the construction `publish_names`' own documentation names first.

## 2026-11-01 - The libclang scheme measures at parity: 31/3/0 against 010's 30/2/0

[026](../experiments/026-native-extractor/RESULT.md), concluded. Every earlier
comparison was against 010's **published table**, which is a comparison with a
conclusion rather than with the ground truth under it. 010's figure comes from
compiling every unit and comparing **object bytes** - a rebuild is needed
exactly when the object comes out different, and that is a fact about the
compiler.

Measured the same way, over the same two fixtures and patterns, 290 decisions:

| | moved | wasted | WRONG |
| --- | --- | --- | --- |
| **the libclang scheme** | **31** | **3** | **0** |
| 010, the JSON scheme | 30 | 2 | 0 |

**Parity within one wasted rebuild of 290, and zero missed changes.**

The split matters more than the total: the **large fixture - 245 of the 290
decisions - is exact on all five patterns**, truth and moved identical, 0
wasted. The entire difference is **one unit, `name.c`, on the medium struct
reordering**, where a word in a canonical type spelling pulls it into the
use-set. That is the documented over-approximation and the direction a
conservative scheme is allowed to be wrong in.

The harness runs its own determinism control first, because object bytes are
ground truth only if the same input gives the same object. 023 established that
on this platform; this re-checks it in the same run rather than citing it -
which is the in-run gate 025 argued for, applied where it is load-bearing.

**Nothing in src/ is touched.** The key is a hash of the rendering computed in
the harness, so the number exists without deciding whether this scheme ships
beside the JSON one or replaces it. That is an architecture decision with a
catalogue-invalidation cost attached, and it is not a measurement.

## 2026-11-01 - The amortisation is 4 ms, and it does not rescue the straddle

026 reported the extractor at 46-91% of a compile on a unit of libuv's median
size - straddling Plan 4's 77.1% bar - and named one unmeasured factor that cuts
in our favour: each invocation maps a 125 MB `libclang.so`, so a build of 37
units pays that once if it is one process and 37 times if it is not. 022 left it
unquantified deliberately, because guessing in our own favour is how five
figures in this sequence went wrong.

**Measured: 4 ms per invocation.** Taken as the difference between an empty
`main` linked against libclang and one not, because the dynamic linker maps the
library *before* `main` runs and no timer inside the process can see it. 40
alternating runs each; the link is checked with `ldd` rather than assumed,
because `--as-needed` drops an unused dependency and the measurement would then
be of two empty programs.

Against the median unit's 61-120 ms compile that is **3 to 7 percentage
points**: the 46-91% band (median 70%) becomes roughly **39-88% (median 66%)**.
**It still straddles the bar.** The term is real and it is small, and the parse
and walk it leaves behind are the bulk of the figure.

**It also corrects an inference.** The 138 ms cold against 50 ms warm observed in
026 was read as the cost of mapping the library. It is not - mapping costs 4 ms,
and that gap was the page cache warming pages already mapped. Two effects, and
only the smaller is what a batch removes.

So the favourable hedge is closed, in the direction that does not help: item E's
cost verdict on a typical unit stands as a straddle rather than a clearance.

## 2026-11-01 - Stop writing shell and C through a Python heredoc

Five times in this session a `backslash-n` written inside a Python heredoc
reached a file as a real newline, breaking a C string literal or an awk program.
Twice it cost a build; once the repair itself dropped a closing quote and had to
be rolled back from git.

The cause is three escaping layers - the Bash tool, the heredoc, Python's string
literal - and the fix is not to be more careful in them. **Whole files go through
the file-writing tool, which has no escaping layers.** Patch scripts stay for
Markdown, where no escapes are needed.

Worth recording next to the other recurrences, because it is the same shape as
all of them: the careful-this-time approach failed five times, and the
structural one worked immediately.

## 2026-11-01 - The precompiled header makes it worse, and the reason generalises

[Experiment 027](../experiments/027-precompiled-header/RESULT.md), Plan 5 item
C. 017 named the PCH as the obvious untested route; 021 priced it at 206-276% of
a compile by arithmetic, and 022 called it "even less use" on Linux where the
parse is 9.2% of a derivation. Both treated it as helping less than hoped.

**It does not help. On the median unit it raises the ratio from 80% to 94%.**

| unit | compile | +PCH | extract | +PCH | ratio | +PCH |
| --- | --- | --- | --- | --- | --- | --- |
| `fs-poll.c` 8 KB | 84 ms | **47 ms** | 67 ms | 44 ms | 80% | **94%** |
| `unix/core.c` 52 KB | 204 ms | 161 ms | 70 ms | 55 ms | 34% | 34% |
| `unix/linux.c` 75 KB | 317 ms | 281 ms | 81 ms | 62 ms | 26% | **22%** |

The PCH makes the compile 44% faster and the extraction 34% faster on that unit,
so **the denominator shrank more than the numerator**. A unit that straddled the
77.1% bar now fails it. That is 021's arithmetic wrong a third time - after the
plugin route (predicted 49-62%, measured 46-91%) and the parallelism sweep - and
this time in a direction nobody had priced at all.

**The general form is the finding, and it is uncomfortable.** Every figure in
Plans 4 and 5 is a ratio: what deciding costs against what compiling costs. Two
plans have gone into shrinking the numerator - narrowing the fingerprint,
sharing the parse, dropping the JSON, batching the process. **The denominator is
not fixed. Anything that makes a compiler faster makes this project's case
worse**, with none of our own numbers changing: a faster front end, cached header
parsing, module maps, better hardware on the compile path.

It cuts the other way and the honest version says so: **a tree whose compiles
are expensive is where identity pays.** 020 measured 4.53x on libuv at -O2; a
template-heavy tree, or one built with LTO, has a larger denominator and is a
better case. So the claim available is not "identity is worth running" but
**"identity is worth running where compiling is expensive"** - narrower than any
plan has stated, and it should be stated that way.

## 2026-11-01 - A null result from an ignored PCH would have looked like a result

027's first control compiled the prefix HEADER with `-include-pch`. That
conflicts - the PCH injects declarations the header then re-declares, and clang
refuses for a reason that has nothing to do with whether the PCH works - so the
run aborted reporting the PCH unusable.

The failure mode it was written against is worse than the false abort: **a PCH
that is silently ignored makes every figure identical**, which reads as "a PCH
changes nothing" and is really two runs of one configuration reported as two.

The control that works is a `.c` file naming `uv_loop_t`, including nothing,
compiled with no `-I` at all - it can only resolve that type from the PCH. Same
shape as 025's positive control and 023's: show the instrument detecting
something before trusting it to detect nothing.

## 2026-11-01 - Item B is capped at 228-266%, and 021's route arithmetic is 0 for 4

[Experiment 028](../experiments/028-discard-unread/RESULT.md), Plan 5 item B.
It proposes streaming the AST dump and discarding the 75-90% of declarations
that are not the project's. 021 priced it at 161-209% of a compile.

**A streaming parser cannot avoid the scan.** To skip a subtree it has to find
where the subtree ends, and that means reading every byte in between. What it
saves is *building* the discarded nodes - and that is a third of the read-back,
not all of it:

| | `fs-poll.c` 27 MB | `unix/linux.c` 48 MB |
| --- | --- | --- |
| scan only | 31 ms | 55 ms |
| scan + per-node allocation | 47 ms | 84 ms |
| **the scan is** | **66%** | **66%** |

Two dumps of very different sizes agreeing to the percentage point is what makes
that a bound rather than a sample. Carried through the measured shares, item B
removes 15.1% of a derivation on Windows and 11.5% on Linux: **268.8% to about
228%**, and **300.6% to about 266%**, of a compile. Nowhere near the 77.1% bar,
and the compiler still serialises the whole dump regardless, because
`-ast-dump=json` has no filter.

**The more useful finding is about the predictions.** 021's route arithmetic is
now 0 for 4:

| prediction | measured |
| --- | --- |
| the plugin route at 49-62% | **46-91%** |
| parallelism explains 014's floor | ordering **inverted** under alternation |
| a precompiled header reduces the loss | **raises** the ratio 80% to 94% |
| item B at 161-209% | **228-266%** |

Four predictions, four wrong, and **three of the four in the project's own
favour.** The decomposition underneath is sound - 021's four shares are measured
and they reconcile - but the step from shares to "what a route would cost" has a
systematic bias, pointing the same way every other error in this sequence has
pointed.

So: **a route priced by arithmetic on measured shares is a hypothesis, and this
one has never been right.** Plan 5 is now fully answered, and the only route
that reaches the bar is the plugin, which is closed on the available toolchain.

## 2026-11-01 - Plan 5's verdict: a FAIL, and the question was the wrong shape

[VERDICT-5.md](VERDICT-5.md). Five routes measured for bringing a derivation
under a compile:

| | route | measured |
| --- | --- | --- |
| A | one extraction per header | removes **4%** |
| B | discard the unread JSON | capped at **228-266%** of a compile |
| C | a precompiled header | **raises** the ratio, 80% to 94% |
| D | Linux | the FAIL is **not** platform-specific |
| E | the plugin | **closed** on the toolchain; the route around it straddles at 39-88% |

The bar is 77%. Two of the four criteria fire - **break-even is not reached**,
and **the only route that reaches it needs a toolchain we cannot assume**. Two
do not: a header's surface *is* a property of the header, confirmed on a second
independent scheme at 963 names with 0 disagreements, and nothing was traded
away on precision - 026 measures 31/3/0 against 010's 30/2/0. Item F is moot
because no route delivered a change worth re-measuring, recorded rather than
quietly dropped.

**The denominator is the finding.** Plan 5 spent five items shrinking `D`. 027
measured why that is the wrong target: `C` is on the right-hand side of the
inequality and this project does not control it. So the claim the measurements
support is narrower than anything Plans 1 to 4 stated:

> **Content identity is worth running where compiling is expensive.**

And it reframes the fixture. 020's 4.53x comes from 8 KB C units over a large
system-header surface - close to the *worst* case this project could have chosen
for the thing it is trying to prove. The next plan needs a tree where the
denominator is large, which 015 already named as C++'s unknown.

Five figures restated, listed in the verdict. The sharpest is that **021's route
arithmetic is 0 for 4 with three errors in our favour**: a route priced by
arithmetic on measured shares is a hypothesis, not a result.

What the plan built anyway, because the plugin's closure forced a better route:
a standalone extractor on libclang's C API - 17 KB, no install, no symbol
export - at parity on precision with the shipped scheme, with `publish_names`
ported and uncitable declarations at 0. None of it is in src/, and no key is
computed.

## 2026-11-01 - The narrowed claim measured: it holds, and the debug build is the worst case

[Experiment 029](../experiments/029-the-denominator/RESULT.md). The verdict
written an hour earlier narrowed this project's claim to *"content identity is
worth running where compiling is expensive"* - from **one data point read
backwards**: 027 made the compile cheaper and the ratio got worse, so a dearer
compile should make it better.

That is the same move as 021's route arithmetic, and that is 0 for 4 with three
errors in our favour. So the denominator was varied directly, with the prediction
written into the harness before the run.

**It held.** Extraction is flat to within 1.2x across `-O0` to `-O2 -flto` on
both units while the compile moves up to 4.1x. The ratio moves because the
compile moved, which is what the verdict claimed.

| level | `fs-poll.c` 8 KB | `unix/linux.c` 75 KB |
| --- | --- | --- |
| `-O0` | **100%** fails | **85%** fails |
| `-O0 -g` - *the debug build* | **100%** fails | 71% clears |
| `-O1` | 74% | 31% |
| `-O2` | 74% | 25% |
| `-O2 -g` | 77% - *at the bar* | 22% |
| `-O2 -flto` | **86%** fails | 35% |

**But it sharpens twice more against us, and the first is the one that matters.**
At `-O0` identity costs what compiling costs - and `-O0 -g`, which is the build a
developer spends the whole day in, is also 100%. A debug build is not an
expensive compile; it is the cheapest one and the commonest. The verdict's claim
was true and incomplete.

Second, **unit size matters as much as optimisation**: the 8 KB unit sits at
74-77% wherever it clears, inside the bar's own noise, while the 75 KB unit is at
21-35% once any optimisation is on. libuv's median unit is 8.7 KB. So the
condition is not "optimisation is on" but **"units are large AND optimisation is
on"**. And `-flto` fails the median unit at 86%, because codegen moves to link
time and the per-unit compile gets cheaper - 027's denominator effect in a second
form.

So the claim, restated:

> **Content identity is worth running where compiling is expensive - and what
> makes a compile expensive is optimisation and unit size, not debug
> information. On a typical unit at `-O0` it costs about what compiling costs.**

Two process notes worth keeping. The first version of this harness measured `-O0`
and `-O2 -g` and **neither of those is a build anybody does**; `-O0 -g` was added
afterwards and it is the row that changed the conclusion. And this is the first
prediction in the sequence that was written down before the run and then held -
which is only worth something because the four before it were written down and
did not.

---

## 2026-11-06 - Measure where the time is before building the cache that saves it

[038](../experiments/038-wiring-the-own-parse-key/RESULT.md) ended with a lever
and an argument: 81-105% of a derivation is headers every other unit in the same
build has already parsed, lexing is context-free, so a cache from path to token
stream is sound where a cache of expanded output would not be.

The argument was correct and it would have been the wrong build.
[039](../experiments/039-sharing-the-headers/RESULT.md) made the preprocessor
count its own time first: **lexing is 26% of a compile and conditionals and
macro expansion are 58%**. A perfect path-to-tokens cache was bounded at 27%; a
cache of a whole include's expansion, keyed on the macro state it was entered
with, was bounded at 86%. The second one was built and removed 66-68%.

The rule this settles, and it is the third time this repository has paid for it:
**a sound argument about a mechanism says nothing about its size.** 017 and 032
both published a real figure for work that was not the work they meant. An
instrument that counts the stages goes in before the optimisation that claims
one of them.

## 2026-11-06 - A cost reading never goes into a work identity

`assessments.rs` now measures the machine rather than only listing it: the cache
hierarchy, memory copy bandwidth, and what a stat and a 64 KB read cost in a
named directory. The first version put those readings into the Description's
canonical form as coarse buckets, on the reasoning that a bucket is stable where
a reading is not.

**It is not stable either.** Under the load of the rest of the test suite a
bandwidth reading crossed a bucket edge and the machine identity moved - which
in a real catalogue means every unit misses because the machine got busy. The
stability test caught it, which is what that test is for.

The deeper reason is the one to keep: **an identity is over what can change an
output, not over what can change a cost.** 039 compiled the same tree on a 9p
mount and on a local disk - nine times apart in wall time, **byte-identical
objects**. So a filesystem's speed must not move a key. Readings are reported,
and belong to a scheduler; the identity gets facts.

## 2026-11-06 - Nothing is measured on /mnt/c again

039's first run compiled libuv where it lives, on the Windows mount, and
measured 893 ms for a unit that takes 100 ms on the local disk. Four fifths of
the difference was `is_file` calls searching the include path, and the harness
nearly published a 9p mount as a property of a compiler.

Every experiment that times compilation copies the tree to the local disk first
and says so. Where the mount itself is the subject, it is a named control beside
the real measurement rather than the measurement.

## 2026-11-06 - The shared-header shelf is off by default

`--share-headers` on `cc-batch` and on `build-c`, and nowhere on by default.

The gate is strong - every object byte-identical, every key unchanged, 032's
eight mutations clean, and both replay gates passing over 100 commits with it
on - and a cache of preprocessed output is still the kind of thing that is wrong
in a way nobody notices. Turning it on for every build is a decision to take
deliberately, with a reason of its own, rather than as a side effect of the
experiment that measured it.

## 2026-11-06 - The cheap key and the saving are the same resource spent twice

`native.rs`'s `Published` policy is the only arrangement where a key costs
nothing but a walk: our compiler makes the object and the key out of one parse
and never spends a parse on a question. Over 100 commits of libuv it avoids
**nothing** - 362 rebuilds against the timestamp rule's 362
([037](../experiments/037-the-replay-on-linux/RESULT.md)).

That is structural, not a defect to fix. Never asking is what makes the key
cheap. A unit is then recognised only when the cheap fingerprint hits, and the
fingerprint misses exactly when a header moved - which is exactly when the
timestamp rule rebuilds. So the two rules agree on every unit and identity's
recognition set is the timestamp rule's skip set.

| | the key costs | it can avoid |
| --- | --- | --- |
| a walk, as a by-product of compiling | 2.3-11.5% of a compile | nothing |
| a derivation that decides | 93-109% of a compile | 54.7% of the rebuilds |

So no route is to be quoted as "cheap" without saying which of the two
questions it answers. That conflation is what
[038](../experiments/038-wiring-the-own-parse-key/RESULT.md) found in 032's
headline, and this is the same error seen from the other end.

## 2026-11-06 - A C++ fixture is pinned before its dependency, not after

Plan 6 item 8 named re2 as the C++ tree with real history. re2 took on Abseil
on 2023-05-17: `49d776b` put `absl/` includes into `re2/` and `util/`, and
`552c2b8` added `find_package(absl REQUIRED)` two days later. From there on,
building re2 means building Abseil first.

The window therefore **ends at `b76a3ea`**, the last commit whose library needs
nothing but a C++ compiler, and runs back 100 first-parent commits to
2021-05-21. Two years of real history, 23 C++ units, zero extra downloads.

The alternative was a second tree: clone Abseil, build it, and make every arm
of the measurement depend on it. That was refused for two reasons, and the
second is the one that matters. A 70 MB download and an Abseil build per arm is
a cost; **putting a second project's headers into every number is a different
measurement.** 041 is about re2.

A fixture is pinned by what it needs, not by what its HEAD happens to be, and
020's harness already had `HEAD_REV` as a parameter for exactly this.

## 2026-11-06 - The libclang scheme ships BESIDE the JSON one, and invalidates nothing

Plan 6 and [VERDICT-5](VERDICT-5.md) both deferred this with the same reason:
the libclang scheme "bumps `EXTRACTION_RULES` and invalidates every catalogue
entry, which is an architecture decision and not a measurement".

**That reason no longer holds, and the code is where it was checked.** When it
was written there was one global `EXTRACTION_RULES`. The own-parse route then
established the pattern that settles this: a route puts its own rules string
and its own scheme name into every `Work`
(`own-parse-v2-publish-rows-macros-tested-bodies`), so two routes cannot share
a key space by accident. A third route costs one constant and one match arm.

So `--derive libclang` ships beside `ast-json` and `own-parse`, with:

- `unit.scheme = libclang` and
  `unit.rules = libclang-v1-cursor-subtree-typedef-tags-enum-constants` in
  every key, and
- its own fingerprint index kind, `unit-fingerprints-libclang`. The rules
  string keeps the KEYS apart; the index kind keeps the INDEX apart, because a
  note says "the bytes this key came from have not moved" and does not say
  which route computed the key.

It does not replace the JSON route, for two reasons that are properties of the
route rather than of its precision:

- **It needs a shared library the JSON route does not.** 96 MB on Windows, 125
  MB on Linux. The JSON route needs only a clang driver, which a C build has by
  definition.
- **It is the only unsafe code in this program.** A dynamically loaded C API
  cannot be anything else. Confined to `src/libclang.rs`, with a safe surface
  above it.

Precision was never the argument either way: 026 measured the two at parity,
31 of 34 patterns against 30, with the same 0 missed.

## 2026-11-06 - Four headers, not 610 MB

Plan 6 item 9 was "a complete libclang for Windows", costed as the LLVM 23.1.5
win64 installer at 610 MB. It was not needed. The Swift toolchain this project
already uses for `clang-cl`, `llvm-lib` and `lld-link` ships `libclang.dll`
(96 MB), `libclang.lib` and clang 21.1.6.

What it does not ship is four of libclang's thirteen public headers -
`ExternC.h`, `CXDiagnostic.h`, `CXFile.h`, `CXSourceLocation.h`, **27 KB** -
and `Index.h` includes all four, so nothing using the C API compiles. That is a
packaging gap in one toolchain, not a missing libclang.

The rule this is an instance of: **look on the disk before costing a download.**
The 610 MB figure was arrived at by reasoning about what a complete toolchain
contains, having searched for neither the DLL nor the headers.

## 2026-11-06 - clang_Cursor_Evaluate aborts on a wide string literal

[042](../experiments/042-the-libclang-scheme-on-windows/RESULT.md). Pointing
026's extractor at a Windows translation unit aborted the process inside
libclang:

```
Assertion failed: (isUnevaluated() || getCharByteWidth() == 1) &&
  "This function is used in places that assume strings use char",
  clang/AST/Expr.h, line 1900
```

`windows.h` is full of `L"..."` literals; POSIX headers have none, which is why
Linux never reached it.

Two things about the fix are worth keeping:

- **Where the abort is was measured, not assumed.** The first fix guarded
  `clang_EvalResult_getAsStr`, which is the function whose name appears in the
  assertion text. It aborted again. A four-line reproducer and a probe printing
  before and after each call put it in `clang_Cursor_Evaluate` itself, on the
  implicit cast around the literal. The guard has to come before the Evaluate
  call, which means asking whether the expression CONTAINS a wide literal
  rather than whether it is one.
- **A release libclang would not have aborted, and that is worse.** It does
  not assert; it reads a UTF-16 buffer as bytes. A key would have been built
  out of it, on Windows only, and nothing would have said so. The
  asserts-enabled toolchain turned a silent wrong answer into a crash.

Where the literal cannot be evaluated it is rendered from its own tokens. A
token's spelling is text and not a position. Inside a macro expansion the
extent spells the macro's NAME rather than its value, so a wide string macro
reaches a unit the way every macro already does - through the mentions set and
the macro's own published row.

## 2026-11-06 - What version 1 is: the cost is printed, not claimed away

[VERSION-1.md](VERSION-1.md). Version 1 is the catalogue, the C and C# routes,
and **the cost printed on every build**. It does not claim to be faster for C,
because on real C history it is not: 4.53x the wall time on Windows, 6.15x on
Linux, 2.18x by the own-parse route, against a bar of 74.8%.

What it does claim is measured: 13,353 units served from the shelf across four
100-commit replays, all byte-identical, zero missed changes; a rebuild set that
is a subset of the timestamp rule's on every commit of every replay; 54.7-73.1%
of rebuilds avoided; and a machine description that says what is being withheld
and lifts nothing.

The alternative was to call version 1 "the C# product, with C experimental".
That was refused because it is the same facts arranged to avoid saying the
uncomfortable one. A version that prints 4.53x on every build cannot be
misread; a version that calls C experimental can be.

Version 2 is one thing: the inequality cleared for C on a real tree with both
gates passing.

## 2026-11-06 - The scheduler decides one number, and only now that there is something to decide from

Deferred in every plan from 1 to 6 with the correct reason - **scheduling
cannot change a ratio** - and that is still true. `src/schedule.rs` moves
neither side of `D < C(1 - R/S)` and computes no key.

What changed is that [040](../experiments/040-the-machine-measured/RESULT.md)
gave it something to read. It decides how many compilers to run, from
`cpu.physical` and the unit count, and it starts from physical cores rather
than logical ones because 040 measured why: `cache.l1.data 48K shared by cpu
0-1`, 8 logical against 4 physical, SMT on. A second compiler on an SMT sibling
gets no second cache, and compilation is memory bound.

Two refusals are in the code and in its tests:

- **It never overrides a number a person gave.** `--jobs 8` is 8. The plan says
  what it would have chosen and then does as it is told.
- **It never moves work.** When the project sits on a filesystem 040 classified
  `IMPOSED` - 391 microseconds for a stat against 1 - it says so and proposes
  moving the tree, which 039 measured at 9x. It does not reduce the job count
  for it, because no number of jobs fixes a translation layer, and it does not
  move anything, because `assessments.rs` lifts nothing and neither does this.

It also does not reduce jobs to fit the last level cache. It reports
`l3_kib_per_job` and stops there: this project has not measured a per-compile
working set, and a limit derived from a figure nobody measured is the guess
that `assessments.rs` exists to refuse.

## 2026-11-06 - A comment and an implicit declaration are not declarations

[041](../experiments/041-a-cpp-tree-replayed/RESULT.md). Pointed at a C++ tree
with real history, the JSON route could not key a single unit of it, twice, for
two different reasons:

| | |
| --- | --- |
| run 1, all 100 commits | `an unnamed FullComment in re2/re2.h` |
| run 2, all 100 commits | `an unnamed UsingShadowDecl in re2/re2.h` |

Neither is a change, a cost or a precision problem. Both are **shapes** the
walk had never been shown, because C does not produce them at a file's top
level and libuv was the only real tree this route had ever seen.

`EXTRACTION_RULES` is now
`declarations-v6-...-comments-and-implicit-skipped`, and an existing catalogue
is invalidated, which is the correct consequence of a different walk.

Two things are worth more than the rules themselves.

**The second rule was already in the file.** `is_synthesised` has said since
015 that it is "applied at every depth rather than only under a class, because
the flag means the same thing wherever it appears". It was applied at every
depth inside a rendered subtree and nowhere in the walk's own top-level loop.
The rule the file states and the rule the file applies had come apart, and only
a second language could show it. A stated rule that one code path does not ask
is not a rule.

**Both are matched by shape, not by a table.** A kind ending in `Comment`; a
node flagged `isImplicit`. Clang has a dozen comment kinds and C++ has more
implicit declarations than anybody has listed, so a table of the ones seen so
far is exactly how this gap was made.

## 2026-11-06 - Enumerate the shapes before re-running the measurement

Run 2 of 041 cost a full 100-commit replay to discover one node kind, because
the walk refuses on the first unnameable declaration and a replay only ever
shows the first one. Two runs, two kinds, and no reason to believe the third
would be the last.

So before run 3, a sixty-line script did what the walk does - descend the
transparent scopes, ask each top-level node for a citable name - over all 23
units at once, and printed every kind that had none:

| | |
| --- | --- |
| before the two rules | `UsingShadowDecl`, 22 occurrences, all in `re2/re2.h` |
| after them | none - every unit would key |

The rule: **when a measurement is gated by a class of defect, enumerate the
class before re-running the measurement.** A harness that reports the first
failure is a debugger, not a survey, and iterating against it costs one run per
instance. This is the same mistake as 032's five plausible mutations finding
nothing: the instrument decided what could be found.

## 2026-11-06 - A fixture chosen for history is not a fixture chosen for dearness

[041](../experiments/041-a-cpp-tree-replayed/RESULT.md) measured the C++ replay
Plan 6 asked for, and it came out **worse than C on both counts**: 37.1% of
rebuilds avoided at **7.29x** the wall time, against 71.3% at 6.15x on libuv.

The reasoning that sent the plan looking for C++ was sound as far as it went: a
C++ unit parses more header than a C unit, so a derivation that must parse pays
more, and the compile it avoids should cost more too. **The second half did not
happen.** re2's median unit compiles in **11 ms** - against the 529 ms a unit
[035](../experiments/035-where-the-time-is/RESULT.md) measured on a real C++
tree - and 50 of 99 commits have nothing stale at all.

So the derivation is relatively CHEAPER here than on libuv, **227% of a compile
against 387%**, and the replay is dearer anyway. That is 027's trap for the
sixth time, and this time it was walked into by the fixture rather than by an
optimisation.

The decision to record is about choosing fixtures. **A replay needs history, a
denominator needs dearness, and this project has no tree with both.** 035's C++
tree has one commit, so it cannot be replayed at any price; re2 has 1165
commits and 11 ms compiles. Item C of Plan 6 chose re2 on the history axis
without checking the other, and the result is a sound measurement of a
situation nobody is in.

What follows from it: **a future fixture is qualified on both axes before a
replay is run** - commits on the first-parent path, and a median compile in the
hundreds of milliseconds rather than tens. The cost of getting that wrong is a
whole replay, and 041 spent three.

## 2026-11-17 - The suites gate the product, not only its parts

Every suite was green - 1783 of 1783 questions, eleven gates, nothing red -
and the product did not do the three things this repository says it does. It
detected no withheld capability, freed none, and is cheaper than the
incumbent toolchain in one language of ten. **None of that was a failing row,
because none of it was a row.**

The register in [src/harnesses.rs](../src/harnesses.rs) was built so that
"are all the tests green" would have an answer, and it is total over the
scripts in the tree - a test asserts that. Totality over the parts is not
coverage of the subject. Every existing suite asks whether a mechanism is
correct: does a surface move when it should, is an object byte-identical, is
a refusal attributed to the right compiler. Necessary, all of it, and not one
of them is the claim.

So three gates were added and they are named after the claim rather than
after a module: `hostages` (15 questions), `freed` (10) and `efficiency`
(10). The first two are green. **`efficiency` is red by nine and is meant to
be**: seven languages have no route here that produces an artifact at all,
and the two that do have been measured losing - 2.18x the wall time on libuv
and 7.29x on re2.

**Two rules came out of writing them.**

A gate may be **failed** by a recorded figure and may never be **passed** by
one. A replay of real history takes three and a half hours and cannot run
inside a suite, so where one has already measured a loss that loss fails the
row and the experiment is named. A row that went green on a number stored in
a file would pass by construction, which is the defect this register exists
to prevent.

And a detector needs a **positive control or it is a function nobody has
called**. `librarian assess` reported `imposed: none found by the checks that
ran` on this machine, and that sentence is identical whether the detector
works or is broken. Made to fire - a two-processor affinity mask, provably in
force - it reported eight logical processors, physical, nothing imposed. The
control found in a minute what no amount of reading the code had found in
weeks. Every one of the five new access rows is now put in force and seen to
fire, and seen not to fire when nothing is.

**And this project lifted a limit for the first time.** Assessments' standing
rule is that it measures, classifies and reports and never lifts, which is
right for thermals and wrong for a mask this process is wearing. Three of the
five access limits belong to the process and are lifted, measured at 2.77x
and 3.51x on the same workload before and after; the two that belong to a job
object cannot be relaxed from inside it by anybody and are reported with
their owner instead.


## 2026-11-17 - A cost comparison across the mount measures the mount

The C row of `tools/efficiency.sh` failed on a figure recorded in experiment
037 rather than on a measurement, because a replay of real history takes three
and a half hours. That is safe - a recorded figure may only ever fail a row,
never pass one - and it is still not a measurement, so the question this
project is named after was being answered out of a file. The decision was to
measure it instead.

**The obvious way to do that was wrong, and a control caught it before any
number was published.** Our compiler was a Windows binary and gcc lives in the
distro, so a head-to-head meant one of them reading the tree across the mount
between them. Measured - same gcc, same flags, same `core.c`, three runs each:

```text
through /mnt/c        1092, 1224, 1221 ms
on the distro's disk   382,  412,  415 ms
```

**2.9x, and none of it is compiler.** Our side reading `C:` natively against
gcc reading `/mnt/c` would have handed us threefold before a line was parsed.
That is this project's recurring defect in a sixth costume: it fails in the
flattering direction, and this time it would have produced the first good
number anyone here had seen.

So a fair comparison needs librarian running natively on Linux, which needs a
Rust toolchain in the distro. That was asked for and granted, and the binary
exists: rustc 1.100.0, a 5.1 MB ELF, built in 23.65 s with the target
directory on the distro's own disk.

**What follows from it, beyond the one measurement.** Every cost figure this
project has published for its own compiler was taken through that boundary -
037's 6.15x and 2.18x, 041's 7.29x. If our side read `C:` natively while the
control read `/mnt/c`, those losses are UNDERSTATED and the real figures are
worse. That is now a question with a way to answer it rather than a worry, and
it is not yet answered: performance was parked in favour of getting the tree
working on both platforms first.

And one thing was checked before asking for the toolchain: there is no usable
Windows-side control. The only clang on this host is `6.4.1+Asserts` inside
the Swift toolchain - an asserts build, and it would compile against MSVC
headers for a Windows target while ours emits System V against the WSL
sysroot. A different problem, not a control.

## 2026-11-17 - The access gates ask the same questions on both platforms

`tools/hostages.sh` and `tools/freed.sh` were Windows-only, and reported every
question UNASKED on Linux. That fails a run, so it was honest - and it made
the untested half of a brand-new module look like the tested half, which is
the shape this project keeps catching.

Both now ask their 15 and 10 questions on **both** platforms, each one against
a restriction really in force:

| limit | Windows | Linux |
| --- | --- | --- |
| affinity | `start /affinity 3` | `taskset -c 0,1` |
| priority | `start /low` | `nice -n 10` |
| rate cap | a job object it creates | `systemd-run --user CPUQuota=20%` |
| memory cap | a job object it creates | `systemd-run --user MemoryMax=512M` |
| throttle | a per-process EcoQoS state | none - and that is the answer |

**Three things were measured rather than assumed, and each changed the
design.** A process in `init.scope` cannot move itself into a cgroup it
creates, even one under a slice it owns: the common ancestor is the root, and
the write is refused - so the route is `systemd-run --user` and not a cgroup of
our own. A bare `systemd-run` sends the unit's stdout to the journal and the
gate read nothing, which looked exactly like a detector that had not fired;
`--pipe` is required. And `RLIMIT_NICE` is 0 on an ordinary account, so
lowering a nice value is privileged: the Linux priority lift is REFUSED, and
the right behaviour is to try, fail, and name CAP_SYS_NICE as the owner. That
is a different right answer to the same question, not a question skipped.

**Two rows differ by platform and both differences are checked.** Linux has no
execution-speed throttle, so the row must say so in words rather than quietly
read `unrestricted` as though it had looked, and it must never appear among
the things withheld. Windows allows a process to raise its own priority class
and Linux does not.


## 2026-11-17 - The suite ran in the distro for the first time, and found four of its own defects

The whole suite had only ever run on the Windows host. `check`, `sweep` and
`sweep-obj` ran IN the distro, but they reached a Windows binary through a
shim; nothing had ever run the register end to end on Linux. With a native
build it took one run: **6 green, 7 red, 1 unasked**, and every red had a
cause worth having.

**`python` is spelled differently on the two hosts, and three suites lost
every question to it.** Windows has `python` and a `python3` that is a Store
alias stub; the distro has `python3` and no `python` at all. `ten.sh` and
`patterns.sh` called it unqualified, so `ten` asked **0 of 30**, `scanner`
**10 of 67** and `replay` **0 of 124** - all with `python: command not found`
in the GOT column. Nothing failed, which is the point: a lost question reads
as nothing having gone wrong, and only the register's count check turned it
red. `declared.sh` already had a `PY` chooser and the other two did not, which
is the second list this project keeps finding.

**A default path existed on only one host.** `tools/compiler.sh` defaulted its
tree to `/c/Development/...`, which is Git Bash's spelling; the distro spells
the same drive `/mnt/c`. `classifier` and `front-end` aborted before printing
a tally, and the runner reported them SILENT - correctly, and it looked like a
broken harness rather than a wrong path. `sweep.sh` and `sweep-obj.sh` had the
`/mnt/c` spelling and worked, so the two halves of one question had disagreed
since they were written.

**The gap register was written on Windows and only ever checked there.**
`power.policy_agent` declares that a vendor power agent sets the package's
envelope from unreadable firmware tables. In the distro there is no such agent
and nothing is restricting anything, so the row reads `unrestricted` - and the
test that exists to catch a gap going stale fired, saying the gap had closed.
It had not closed; it does not apply. Entries now name the platforms they are
about, and nearly all of them name none, because a question no operating
system answers is a gap wherever you stand.

**And ten rows went unread because a virtual machine has no parts.** No
cpufreq, no graphics unit, no display mode, no storage device, no memory
slots - every one of them reading on the Windows host beside it, on the same
silicon. That is not work owed. A machine with no graphics unit reporting
`gpu = ?` is a machine with no graphics unit, and a register that called it a
gap would be a backlog of other people's hardware. This module's own
distinction, applied to itself: a limit of the machine is not a limit of the
code.

So those ten are a separate list, and the thing that keeps it from excusing a
regression is **directional**: each entry names the platforms the row must
still read on, and where that includes the platform underfoot the row is
asserted to read. A Windows regression that stopped the graphics unit being
enumerated still fails the suite.

**That list got the same lesson wrong twice before it was right.** Its first
version demanded every entry name a row this module reports; its second that
every entry read on some platform. Both failed on Windows, because
`cpu.max_freq_khz` is cpufreq's own row name and `gpu` is emitted ONLY when
nothing was enumerated - neither exists on a machine with the part. **A list
of row names is not portable just because the questions are.**

**What is left is not a defect.** `declared` asks 6 of its 34 questions in the
distro and `efficiency` none of its 10, because the distro has javac and
python3 and no swiftc, kotlinc, go, tsc or dotnet. Those rows stay red there
until the toolchains exist there, which is an environment decision and not a
code one.


## 2026-11-17 - `command -v` answers what is on PATH, not what is installed

`tools/declared.sh` reported six missing toolchains in the distro. Every one
of them was there, and `docs/TOOLCHAINS.md` had listed all six since 28
October - Swift 6.4.1 in `/usr/local/swift`, the Kotlin compiler jar in
`/usr/local/kotlinc`, the OpenHarmony SDK unpacked in `/opt`. Four of them were
simply not on `PATH`.

**A Swift toolchain was already downloading before that page was read.** It was
stopped, and nothing was lost but the bandwidth; the .NET SDK was genuinely
absent and is a real addition, and Go was reinstalled at the same version the
page already recorded. The order was wrong in a way this project has a rule
about: what is on disk gets checked before anything is fetched.

**The defect behind it is the interesting part.** `missing_tool` asked
`command -v swiftc`, and a probe written around `command -v` reports a
toolchain that is installed-but-not-on-PATH identically to one that is not
installed. That is the same shape as this session's other findings: a check
whose negative answer has two causes and does not distinguish them. The routes
now DECLARE each tool by path per host, which is this repository's own rule
about the toolchain being a fact in the key rather than ambient state - and it
is the rule that would have prevented the detour.

**With the paths right, all six routes answer in the distro: 34 of 34.**

And one real defect came out of running them there. OpenHarmony's SDK in the
distro is 26.0.0.38-Beta where the Windows one is 5.1.0.107, and its
`ets-loader/tsconfig.json` has a **trailing comma** - `},` then `]` at byte
26796. A tsconfig is JSONC: TypeScript's own parser accepts comments and
trailing commas, so a strict JSON reader made the ArkTS route work on one host
and refuse on the other over one byte. `src/json.rs` now accepts exactly one
comma, and only immediately before a close; `[1,,2]`, `[,]` and `[1,2,,]` are
still refused, and the case that used to be on the malformed list carries a
note saying why it moved.


## 2026-11-17 - Nine of ten languages, and the tier is printed beside every row

`tools/efficiency.sh` passed 1 of 10. Seven rows failed with "no compiling
route in this tree", which was true of a compiler of OUR OWN and false of the
thing that matters: six of those languages already have a route here that runs
their own toolchain, keys what it publishes, and skips the toolchain when the
sources have not moved. What was missing was not a compiler. **It was a
clock.**

`librarian interface --cost` is that clock. Two arms over one unit - derive
(fingerprint, toolchain, key) against consult (fingerprint, one shelf lookup) -
each a distribution over `--runs`, with the principle 9 verdict and the cost of
a MISS printed, because a shelf that saves a second on a hit and costs one on a
miss has helped nobody. Measured: **Java 8362x, Kotlin 30753x, Swift 6456x,
ArkTS 3242x, Go 872x, Python 371x**, misses at 0.02% of a derivation and below.

**And the thing that keeps this from being a false green is the TIER.** Nine
rows passing would otherwise read as one claim, and they are not one claim:

- **history** - a real repository replayed commit by commit, both rules run,
  every served artifact byte-compared. **Nothing passes here.** C and C++ are
  the only two rows ever asked this question and both FAILED, at 2.18x and
  7.29x. They stay in the table for exactly that reason.
- **build** - a whole project built against the same project recognised. C#.
- **unit** - one unit's surface derived against the same surface recognised.
  The six above. The mechanism a build-level saving is made of, and NOT the
  same claim.

A row's tier is printed beside its verdict and the gate's own output says, in
words, what a green row does and does not say. The alternative was seven new
PASSes that looked like the product being finished.

**Two predictions of mine were wrong and the measurement said so.** I expected
Python and Go to be the hard cases, because CPython already invalidates a
`.pyc` by content hash and `go build` has a content-addressed cache - both
incumbents already doing the thing we sell. At UNIT tier both pass
comfortably, because deriving the published surface runs their toolchain and
consulting does not. The caution was right about build tier and wrong about
this one, which is why the tier is on the row.

**And one refactor came out of it.** The six invocations now live in
`tools/toolchains.sh`, sourced by `declared.sh` (which asks whether their
verdicts are right) and by `efficiency.sh` (which asks what they cost). Two
copies of a toolchain command drift the day one of them is fixed, which is the
reason `tools/patterns.sh` is one table.


## The linker stops calling ld

`cc::driver` now links through `crate::linker::OwnLinker`, which hands the
inputs to `crate::elf`. On an ELF host no other linker is in the chain.
`src/cc/check.sh` links and RUNS **394 programs against static glibc that way:
394 passed, 0 failed.** The platform is asked only where its own `crt1.o`,
`crti.o`, `crtbeginT.o`, `libc.a`, `libgcc.a` and terminators live. That query
returns a path; the reading, resolving, relocating and writing are ours, and
those files are the platform's C library, which no linker invents.

**Three defects stood between a link that completed and a program that ran,
and every one of them was silent.**

A `.tbss` section advanced the data cursor by its **file** length instead of
its memory length, so the uninitialised half of the thread-local template
overlapped the global offset table. The slot it landed on was
`__rela_iplt_end`, so glibc's ifunc loop compared a start above its end, ran
zero times, left all 37 slots null, and the program called address zero inside
`__libc_setup_tls`. Four stages of symptom pointed away from the cause. What
found it was a guard that refuses any relocation that would write inside the
linker's own tables - which is now permanent, and names the symbol, the
address, the section and the offset.

Initialised and uninitialised thread-local sections were laid out interleaved.
`PT_TLS` cannot describe that: it carries one file length and one memory
length, and the loader copies the first `filesz` bytes to the start of the
block, so every `.tdata` must precede every `.tbss` or an initialised variable
reads zero in every thread. The layout is two passes now and there is a check
that refuses a link where an initialised TLS section lands past `filesz`,
because nothing else would complain until something dereferenced it.

And sections were placed **object by object instead of grouped by name.** This
is the one that mattered most and it is a plain misreading of what a linker
does. glibc builds `_init` from two halves: `crti.o` carries the prologue and
`crtn.o` carries `add $8,%rsp; ret`. Placing section by section in object order
put four hundred objects between them, so `_init` ran its prologue and fell
into its own padding - two zero bytes, which decode as `add %al,(%rax)` and
fault with `%rax` zero. A linker groups input sections by name and concatenates
each group in command-line order. Grouping by name fixed `_init`, and the
394-program suite went from a segfault to green in the same run.

**The lesson worth keeping is about which measurement to take.** I spent
several rounds reasoning about thread-local offsets from the disassembly, and
twice built a story that the next reading contradicted. What settled it each
time was comparing against `ld`'s output for the same inputs: our `PT_TLS` is
byte-for-byte what `ld` emits, which retired the template as a suspect in one
command after I had theorised about it for three. The control was available
from the start.

`libm.a` on a GNU system is a **linker script**, not an archive -
`GROUP ( libm-2.39.a libmvec.a )` - so `crate::elf` reads `INPUT` and `GROUP`
and expands them, comments first so a path inside one is not taken for an
input. A `-lfoo` inside a script is refused **by name**: this linker is given
its inputs as paths and has no search path to resolve that against, and saying
so beats failing to open a file called `-lm`.

**What is still not ours: PE/COFF.** `SystemLinker` builds a command line for
the platform's linker and is what runs on Windows. `PROTOCOLS` records the
protocol as `Partly` naming exactly that, and nothing else.

## The packager register was understating itself

It carried `implemented: false` for the `.class` and `.pyc` rows while
`crate::classfile` was writing class files `javap -v -p` reads and
`crate::pyc` was writing `.pyc` files CPython 3.12.3 imports and runs. A
register can be wrong in both directions and this was the quiet one.

It also had no field for the distinction `crate::linker::PROTOCOLS` carries, so
it could not say the thing that actually needs saying: **three of the four
containers have a writer in this tree that the real runtime accepts, and only
one of them has a front end in this tree feeding it.** `Done` is on
`Container` now. CIL is `Ours`. `.class` and `.pyc` are `Partly`, each naming
the missing front end and the evidence for the half that exists. `.abc` is
`No`, naming both halves it would need.

A test caught the first attempt at this: the register said `true` while the
class's own `writes_today` still said `false`, and the assertion's message -
"which is how a stage nobody wrote comes to look written" - is the whole reason
that test exists.

## Go's object format, read

`crate::goobj` reads it. The register had said since the chain was declared
that the Go protocol needed "a reader for Go's own object format", and that
sentence is retired.

**What `go tool compile -o x.o` writes is not an object.** It is an `ar`
archive holding `__.PKGDEF`, the export data another compilation reads, and
`_go_.o`, the object - and `crate::elf` already walked `ar`, so the archive was
never the obstacle. Each member then opens with a **text preamble** rather than
a binary header: the magic sits 147 bytes into a real file, and the first thing
this reader did was check byte zero, see `go objec` and report the wrong kind of
file.

The magic is `\0go120ld` on a **1.27.3** toolchain, because it names the format
revision rather than the release. Reading a version out of it would have dated
the file wrong by seven releases.

**`librarian goobj` agrees with `go tool nm`** on every named symbol and kind in
a real object, including `gclocals·g5+hNtRBP6YXNjfog7aZjQ==` - a symbol whose
name is a hash of its own contents, which the first version of the reader
stepped straight over. Its symbol count was short and nothing said so. Go keys
those definitions on content exactly as this project keys a unit on content,
which makes them the most interesting rows in the file and the worst ones to
drop silently.

**The symbol-kind table was written from memory and every wrong name read like
a real one.** It called `main..inittask` a string where it is no-pointer data,
and a one-line program's DWARF function and line entries "go func". The report
looked entirely plausible. What caught it was running `go tool nm` on the same
object and seeing `D`. It is pinned to `cmd/internal/objabi/symkind.go` now,
with a test that asserts the three names it used to give are *not* what it gives
- a mistake that reads well needs a test that names it, or it comes back.

**What is still missing is not the reader.** A Go executable is not the sum of
its objects: the runtime reads `runtime.pclntab` and a moduledata at start-up to
find functions, types and interface tables, `cmd/link` synthesises both, and
without them the runtime cannot take its first step. `GoLinker` still refuses,
and its refusal names that now.

**A test was keeping a stale sentence alive.** It required the refusal to
contain the words "object format" and "ELF". That was right while the reader was
the gap and became a lie the day the reader landed - the test would have failed
anyone who told the truth. It pins `pclntab` and `moduledata` now, and the
lesson is that a test over a *reason* has to be revisited when the reason is
dealt with, not only when the code changes.

## The fourth container, and why it was measured rather than read

`crate::abc` writes Ark bytecode and `ark_disasm` - the SDK's own reader - reads
it back: it prints our named record, attributes our method to it, and
disassembles both bodies to `returnundefined`. All four of the Packager's
containers now have a writer the real reader accepts.

**The published description is for bytecode 12.0.6.0 and the SDK installed here
writes 24.0.0.0.** Seven major versions apart. A writer built from the document
alone would have been confidently wrong about a version it had never seen, so
every number came out of a file `es2abc` produced on this machine:

- The checksum is an **Adler-32 of everything from byte 12 onwards** - past the
  magic and past the checksum field itself. Computed over the real file it came
  to `0x41016565`, which is what the file stores. That one computation settled
  both the algorithm and its range.
- `num_literalarrays`, `literalarray_idx_off` and the region header's four
  reserved words are **`0xffffffff`** where they do not apply. Zero is the
  reasonable guess and it would have written a file claiming a literal array
  index at offset zero.
- A method's second `u16` is a **proto index**, set to `0xffff` because
  ECMAScript methods are untyped. The 010 Editor template calls that field
  `reserved`, which is exactly how it looks if every file you have seen is
  ECMAScript - and it is why nothing here needs a proto item at all.
- `returnundefined` is opcode **`0x65`**, read out of the real file's own
  one-byte code item rather than guessed from a mnemonic table.
- Class items are **not aligned**. The real file put them at 140, 189, 239, 287
  and 338.

**The step that made the difference was parsing the real file first.** Before
writing a byte, the documented layout was used to walk `a.abc` field by field:
every name decoded, every offset consistent, the region header sensible, the
method's code item reading vregs 0, args 3, size 1, instruction `0x65`. A layout
that cannot read the real file cannot write one either. That parse is what
turned a description into a measurement, and it is the same move that retired
the TLS template as a suspect in the linker work: compare against the real
thing early, rather than reasoning forward from a document.

**One verification was not enough on its own.** `ark_disasm` reads a file
holding only the global record and prints no records at all - and so does the
real `es2abc` output, which has five classes and lists four. The disassembler
omits `_GLOBAL`. A file with only that record therefore cannot show that the
record was read rather than assumed, so the command takes a second, named record
and the check looks for it by name.

Not written: fields, literal arrays, annotations, debug information, line number
programs, try blocks. And nothing in this tree compiles ArkTS into it, so the
row is `Partly` with the front end named - the same shape as `.class` and
`.pyc`, where the container is ours and the thing feeding it is not.

## The lower chain stops saying "ours" for ten languages

The Emitter, Lowering, Binder, Parser and Lexer rows each printed **"ours"**
beside ten languages. Three of the ten have a front end in this tree - C and
C++ in `src/cc`, C# in `src/cs`. The other seven have no lexer, no parser and
no binder here at all.

**The row's `languages` is the SCOPE of the hand-off**, not a claim about what
is written. It answers "who shares this step", which is the whole reason the
chain groups by hand-off rather than by language - and one boolean,
`implemented`, was turning that list into the word "ours" on screen. The same
defect the containers had, in five more places, and the one the register's
three-way `Done` exists to prevent.

So every row in the lower chain carries `ours_for` - which of the languages it
covers are actually written - and `done`. A test holds the three to each other:
a row may claim the whole step only when it is written for every language it
covers, anything short of that must name the gap in more than thirty
characters, and the printed tag comes from `done`. The table now reads
`2 of 5`, `1 of 5`, `3 of 10`, with the missing work named.

**The one honest "ours" in the lower chain is the row with the smallest
scope.** The preprocessor covers C and C++ and is written for both: 2 of 2.
Everything with a wider scope is partial. That ordering is worth noticing,
because the wide rows were the ones that read best.

**Reading the output found a bug the registers could not.** `stages` worked out
each row's short name by searching its hand-off text for a word:

```rust
if s.hands_on_to.contains("machine") { "register" } else { "stack" }
```

The stack row's hand-off reads "the Emitter's virtual-machine class", which
contains "machine" - so the **stack row printed `register`**, and had done
since the module was written. Every test passed throughout, because the
register and the class agreed with each other and neither of them was what was
wrong. A label worked out from a sentence is wrong the first time somebody
edits the sentence, so both registers state their own `tag` now, with a test
that pins the two names and asserts the stack row's hand-off still contains the
word that caused it - checking the live trap rather than a tidied one.

`crate::scan` reads all ten languages and that is a different thing, which the
gap text says in as many words: it matches the top-level shapes it is shown,
**refuses** anything else, and reports the refusal count as the honest measure
of how far a route has got. Something that can refuse a declaration and carry
on is not parsing the language. Nor is consuming another binder's answer out of
`javap`'s output or a `.swiftinterface` the same as having a binder - six of
the declared routes do exactly that, and the binder row was quietly collapsing
the distinction.

And `crate::harnesses` declared the cargo suite at **604 cases** against 647
actually run, which `tools/all.sh` compares. Updated, because a gate that
disagrees with the thing it gates is a red gate whoever is right.

## Five proofs named, three met

The five open items in Linker and Packager were written down with a proof each,
so progress would have a denominator instead of reading as progress. This is
what each one came to.

**1. Go, proof = a Go program we link runs. NOT MET.**
`crate::gopcln` builds `runtime.pclntab` and Go's own `debug/gosym` reads it
back - three functions with their entries, ends, files and lines, and a program
counter inside the second one resolving to it. The format was measured from the
binary `go build` produced here before a byte was written: `funcnameOffset` of
**72** is what fixes the header's length, and parsing the real table resolved
`internal/abi.BoundsDecode` at entry offset 0 with a sentinel of `0x7cb61`, the
size of the text. Two encodings are easy to get subtly wrong and both are
commented where they are written: **a pc-value program's value starts at -1**,
so a stack offset of zero encodes as a delta of +1 and not as zero, and a zero
delta on any entry but the first ends the program; and **a file number goes
through two tables**, `pcfile` indexing `cutab` at the function's own
`cuOffset` to find an offset into `filetab`. What is still missing is
`runtime.firstmoduledata`, Go's relocations across the 31 packages a
hello-world pulls in, and those packages' objects laid out. They are reachable
- content-addressed in the build cache - so the obstacle is work, not access.

**2. PE/COFF, proof = a Windows program we link runs. MET.**
`crate::coff` reads COFF objects and writes a PE. A freestanding object
compiled by clang, linked by us, **exits with 7** - the same first milestone
`crate::elf` was held to. It needs no import directory because a Windows entry
point's return value becomes the process's exit status - which is how far this
got first, and nothing else is reached that way. Two things in the format
are the whole shape of it: a section name over eight bytes is stored as
`/19`, a slash and a decimal offset into the string table; and **the symbol
table is not an array of symbols** - an entry says how many auxiliary records
follow and each takes an index of its own, so a reader stepping 18 bytes at a
time reads them as symbols. The first parser written here did exactly that and
reported a symbol called `!` with a value of 1,188,355,586, which is `.text`'s
auxiliary record read as a name and a value. The auxiliary slots are kept as
`None` rather than removed, because a relocation names a symbol by its raw
index and closing the gap renumbers everything after the first one. Still
**And the import directory arrived on 2026-12-05**, so a program that calls
into a DLL links here and runs: `crate::coff::imports` reads the platform's own
import library - `kernel32.lib` is an `ar` archive of 1401 members, 1396 of
them short imports of twenty bytes and two strings - `link` writes the
directory, the two tables and a six-byte `jmp qword [rip+disp32]` thunk for
every name an object calls by itself, and `crate::linker::PeLinker` is what
`cc::driver` calls on that host, so `link.exe` is not. The marker of a short
import is its **second** sixteen-bit word, not the first, and the reader that
tested the first found no imports at all in a library of 1,396 of them.
**Which linker runs is read from the objects and from the host, and both
halves cost a suite run.** Forking on the host alone sent ELF objects to the
PE writer, because the Windows binary of this compiler cross-compiles through
a distro's assembler - seven closed rows of `tools/gaps.sh` opened with
`machine 0x457f`, an ELF magic read as a COFF machine field. Forking on the
format alone sent an ELF link from a Windows process to `OwnLinker`, which
opens the platform's own startup files itself, and `libm.a` on Ubuntu is a
linker script naming `libm.so.6` that no path translation reaches inside:
`The system cannot find the path specified`. Still
missing: base relocations, so the image is fixed at its base; an exception
directory, so no unwinding; and a PE object of our own, because
`crate::cc::x86` emits GNU assembly for the SysV ABI and `crate::asm`
assembles exactly that, so every object this tree writes is ELF.

**And the assembler became ours on 2026-12-05 — G-40.** `crate::asm` reads the
assembly *both* code generators in this tree write and `crate::asm::object`
writes a relocatable ELF object; `crate::linker::assemble` spawns nothing and
**has no fallback**, because an assembler that handed a line it could not
encode to another program would make the step look ours while somebody else
did the hard part. **The scope was measured before a line was written:** the
317 single-line cases in `src/cc/check.sh` come to 26,026 lines of assembly
holding 73 mnemonics in 125 (mnemonic, operand-shape) pairs, six of which are
four fifths of every line. **The control is the platform's own assembler over
our own text, byte for byte in `.text`: 317 of 317 identical.** Nine defects
came out of nine rounds, and the two worst were found not by comparing bytes
but by *running the program*: `.bss` was left out of every object because its
bytes are empty by definition, so a `static int m[4096]` had no storage and
its symbol fell into `.text` — a benchmark segfaulted with a `.text`
byte-identical to the control's. And `.loc` was refused, which is not a
comment to drop: our own `-g` writes `.debug_line` **empty** with a label at
offset zero and leaves the line program to the assembler, exactly as gcc and
clang do, so dropping it took a closed row from `gdb` stopping at `dbg.c:15`
to `cc -c -g refused the program`. The assembler now builds the DWARF line
program itself. The seven the bytes found were: `movq %xmm0, %rax` encoded as
`mov %rax, %rax`, the `q` read as a width suffix, so the value never left the
vector register; a call to a **global** in the same section with its
displacement written in, which cannot be interposed; `lock` before the
operand-size prefix instead of after; **branch relaxation started from the
long form and shrank**, which settles three bytes too big at *every* jump
rather than the shortest layout, so it starts short and grows and growth is
one-way; a local pc-relative reference left as a relocation where the control
resolves it; `rep; nop` read as two instructions; and `shr %rdx` by one
encoded with an immediate rather than as `d1 /5`.

**3. `.class`, proof = `java` executes it. MET.**
`java -cp . Demo` prints `librarian 7` from a class we wrote, with no Java
source anywhere. Getting there needed a change of shape: **a method body cannot
be written without constant-pool indices**, because `getstatic` and
`invokevirtual` carry them - and `write` built the pool itself, so the only
bodies it could write were ones referring to nothing. That is why the first
class this module produced had a `main` whose whole body was `return`, and why
`javap` reading it proved only that the container was well formed. The pool can
be seeded by the caller now.

**4. `.pyc`, proof = CPython runs a real body. MET.**
CPython 3.12.3 imports a **sourceless** `.pyc` we wrote and runs it: a module
that defines `add(a, b)`, calls it and prints `librarian 7`, and `m.add(20,22)`
returns 42 afterwards. That exercises what `x = 1` could not - a nested code
object, a string constant, a name table, parameters and therefore
`localspluskinds`, which 3.11 added and which `marshal.loads` does not
validate: getting it wrong segfaults the interpreter rather than failing. The
opcodes and line table were taken from CPython's own compile of the source, not
written from a mnemonic table.

**5. `.abc`, proof = the Ark runtime executes it. NOT MET, and not available
here.**
`ark_disasm` reads a file we wrote and disassembles its body **identically** to
`es2abc`'s own output for the same program - `tryldglobalbyname` of `print`,
`lda.str`, `callarg1` - which means both string operands resolve through the
method-string-literal region index, a section this writer emitted as size zero
while the only body it could write was a bare return. But the Linux SDK ships
`es2abc`, `ark_aot_compiler` and `ark_disasm` and **no VM**, and
`ark_aot_compiler` will not start because `libshared_libz.so` is not in the SDK
either. So this row rests on a reader where the other three rest on a runtime.
That is weaker, and the register says so.

**What the exercise was actually for.** Three of the five turned out to be
reachable in one sitting and two did not, and that was not knowable from the
outside - which is the argument for naming the proof first. Without it, a
reader and a disassembler had been standing in for a runtime on three rows at
once, and each of those rows read as finished.

## Rust links, and what it took

`rustc -C linker=...` hands this linker its own link line - three objects,
nineteen rlibs and static glibc - and the program it produces prints and exits
0, the same as rustc's own link. So the Linker serves C, C++ and Rust on ELF.

A freestanding Rust object linked and ran immediately. **The standard library
did not**, and the refusal named why: `relocation type 20 (TLSLD,
thread-local, local dynamic)`. This linker did the initial-exec thread-local
model - `TPOFF32` and `GOTTPOFF` - and glibc only needs that. Rust's std uses
the local-dynamic and general-dynamic models as well.

**In a static link those relax away.** Both models exist to ask the dynamic
linker a question - "where is this module's thread-local block" - and a static
link has exactly one module, so the answer is a constant: the thread pointer.
GNU ld performs the same relaxation.

The two sequences were **measured out of Rust's own standard library**, not
taken from the specification. Local dynamic is
`48 8d 3d <disp32>` / `e8 <disp32>` - twelve bytes, displacement three in -
and becomes three `0x66` prefixes plus `mov %fs:0,%rax`, which is exactly
twelve. General dynamic is `66 48 8d 3d <disp32>` / `66 66 48 e8 <disp32>` -
sixteen bytes, displacement four in - and becomes `mov %fs:0,%rax` plus
`lea tpoff(%rax),%rax`, nine and seven.

Two things about this were easy to get wrong and are commented where they live.
**The call stops existing**, so the relocation against `__tls_get_addr` must be
skipped - patching it would write a displacement into the middle of a `mov`.
And the `DTPOFF32` relocations that follow a local-dynamic sequence are offsets
from the module's block, while the relaxed code holds the **thread pointer** -
which on this architecture sits past the end of the block. Leaving them
block-relative would read a valid address belonging to something else and never
fault.

**The attempt also caught a stale error message.** The refusal that reported
the TLSLD said "what is missing is thread-local storage ... and ifunc
resolution" - both of which had landed several rounds earlier. It was naming
two things the linker does while refusing a link for a third reason. An error
message is a claim about the program and goes out of date exactly like a
comment.

That leaves Swift as the only language in this protocol untested, and only for
want of a toolchain: it emits ELF objects and there is no `swiftc` on the Linux
host here.

## The bottom layer closes: ten of ten

`tools/layer.sh` asks one question ten times - does our final step produce
something the real runtime runs - and it now answers PASS ten times. The three
that were open were ArkTS, Go and Swift, and each failed for a different kind
of reason.

**This supersedes two claims above.** "`.abc`, proof = the Ark runtime executes
it. NOT MET, and not available here" is met, and the SDK did have the runtime
all along. And "Swift as the only language in this protocol untested, and only
for want of a toolchain" is tested: there is a `swiftc` on the Linux host.

### ArkTS: the runtime was on the disk, unextracted

The SDK ships no program that RUNS an `.abc` - that part was right. What was
wrong was the conclusion. The Ark virtual machine is in the previewer package
as `libark_jsruntime.so`, 33 MB, with `JSNApi::CreateJSVM`, `Execute` and
`DestroyJSVM` exported, and the package was already on this machine as an
unextracted zip beside four others. So the missing piece was twenty lines of
host program, which `tools/arkhost.sh` now builds.

Three things had to come together and each had been read as a wall:

- **The runtime.** Nothing had to be downloaded.
- **Its zlib.** The library imports eighteen symbols from a `shared_libz`, and
  three of them - `unzOpenFile`, `unzCloseFile`, `unzLocateFile2` - do not
  exist in zlib. They are OpenHarmony's own additions to minizip, so the
  library is built from Huawei's zlib rather than the system one. Guessing
  those three signatures was the alternative and would have been wrong.
- **Its headers.** `jsnapi.h` reaches into two repositories, and one header on
  the way specialises a member template in class scope - legal to Clang,
  refused by GCC. The shim in `tools/ark/` moves those specialisations to
  namespace scope and computes the same offsets; the fetched sources are not
  edited.

Then our own container failed on the runtime's validator, and the defect was
a shadowed variable: the list of literal-array offsets and the list of string
offsets were both called `literal_offs`, so by the time the header was written
the name meant the strings. The file claimed two literal arrays beside an index
offset of `0xffffffff` - two arrays and no way to reach them - and the runtime
refuses exactly that pair. `ark_disasm` had been reading the same file happily
for days.

### Go: four defects, each invisible in the link report

The program linked at 5.6 MB with every count in the report correct, and died
four separate deaths.

1. **992 thread-local relocations were never written.** `R_TLS_LE` is the one
   relocation type with no target symbol - its value is a fixed offset from the
   thread pointer - and the code resolved the target first and forgave a
   missing one. `runtime.rt0_go` writes `0x123` through `g` and reads the same
   word back by its absolute address; with the offset left at zero the two
   disagreed and it called `runtime.abort` before anything printed.

2. **`runtime.gcdata` and `runtime.gcbss` were zero.** They are built by the
   linker out of every global's Go type, and this looked them up by name,
   found nothing, and wrote the default. `runtime.modulesinit` hands both to
   `runGCProg` during start-up, so the program segfaulted in the garbage
   collector before `main` existed. `crate::gogcprog` builds them now, as GC
   programs in the Lempel-Ziv encoding `cmd/internal/gcprog` defines.

3. **Resolution knew which of the four definition tables it had looked in and
   threw the answer away.** Every caller then guessed - own table, then
   short-hashed, then hashed, then no-package, first one with anything at that
   index winning - and the own table nearly always has something. A pc-value
   program is content-addressed, so a function's stack-pointer table lives in
   the hashed table, and what came back was an unrelated symbol's bytes read as
   a pc-value program. The runtime started the scheduler and the collector,
   then threw `invalid runtime symbol table` out of `pcvalue`. Fixing it took
   the pclntab from 3.1 MB to 963 KB, because most of what was being interned
   was garbage.

4. **`runtime.lastmoduledatap` and `moduledata.inittasks` were zero.** The
   first is a pointer the linker writes to the last moduledata; `runtime.main`
   reads it before its loop over the modules, walked one past the end of a
   one-element list and faulted inside `runtime.main` itself. The second is the
   package-init schedule, and without it no package's `init` ran - including the
   runtime's own, which sets the function pointers `exithook` calls on the way
   out. `println(7)` printed correctly and the program then faulted during
   shutdown.

`crate::linker::GoLinker` does the step now instead of refusing by name, and
`go tool link` is never called. It refuses one thing: a link with no
`importcfg`, because an archive does not say what package it is.

### Swift: a weak definition was overwriting a weak definition

1,008 objects once the archives are walked, and it segfaulted in
`__nearbyint_c` - a maths function, in a program that does no arithmetic,
called from `__libc_start_main`.

glibc defines `nearbyint` twice and both are weak: once as an IFUNC whose
value is the resolver that picks an implementation for the processor, and once
as a plain alias of `__nearbyint_c`. Only a STRONG definition may override a
weak one; two weak definitions are first-come. That arm was missing, so the
last one seen won and the alias replaced the ifunc. The name stayed on the
ifunc list - that comes from the symbol kinds - so `.rela.iplt` carried an
entry whose resolver was the generic implementation. glibc calls every entry in
that table before the thread pointer exists, and `__nearbyint_c` opens by
reading the stack guard out of thread-local storage.

The control was what made this findable: `gcc -static` with the same inputs
produces a working binary with 54 ifunc relocations against our 138, and
comparing the two addend lists named the symbol in one step.

### What the gate was wrong about

The Go row had been reporting FAIL for a linked, working program. Go's builtin
`println` writes to standard ERROR - it is the only way to print without
importing anything, which is why the test program uses it - and the row threw
stderr away. A gate can be wrong in the direction that costs days.

## The graphics unit was never four to six times the cores

The claim was `docs/ASSESSMENTS.md`: *single precision on the graphics unit is
worth between about four and six times the cores here.* The contradiction was
`docs/BENCHMARKING.md`, two documents away: *compute-bound stages gained between
a sixth and a third; the bandwidth-bound stage gained nothing at all.* Both were
ours and both were published.

Five sequential assessments of one unchanging part settled it. The graphics rate
moved by 1.09x and the processor rate by 2.33x, and the ratio between them
tracked the processor's own two-length control ratio at r = 0.954 — a control of
79% gave 3.23x and one of 139% gave 5.18x. **The published span was the control
ratio.** It was also wider than the band that admits a reading is tight, so the
claim fit inside the instrument's own error.

The defect was a convention in two places. `crate::gpu` warms its device for
200 ms before the opening reading and times a calibrated 40 ms window, with the
reason written out at the warm-up. `assessments::fma_rate` timed two
uncalibrated three-millisecond loops from cold, and three milliseconds is inside
the frequency transition an all-core vector load provokes — so the two loops the
rate is a difference of were timed on opposite sides of it. The window and the
warm-up are now two shared constants with a test asserting both sides read them,
and the row is calibrated and warmed like the unit it is compared against.

**Fixed, measured, and the second cause was in the same file.** The warm-up and
the calibrated window alone took the ratio's correlation with the control from
0.954 to 0.514 and left the rate still spanning 1.35x - a real improvement on
the cause it targeted and not a settled row, which is what the measurement said
rather than what the fix hoped. The remainder was a thread-timing convention:
each thread timed itself and the slowest was taken, exactly what `memory_depth`
had been fixed for one row away, and a maximum over eight samples biases the two
windows differently, so the subtraction amplifies the bias instead of cancelling
it. With one clock over a barrier and three tries per window: five of five
accepted, the processor rate spanning **1.10x** against 1.49x, and every run
implying an all-core clock within 7% of the 2800 MHz printed on the part against
a previous spread of 2.07 to 3.08 GHz. The published span is withdrawn; the
measured ratio is **3.61x to 4.65x** and three of the five runs read 3.61x.

**And about 3.7x does not transfer.** `gpu.dedicated_mb`
is 0: the unit reads over the cores' own bus at 38 to 51 GB/s against the
modules' rated 51.2, so it sits at the machine's memory ceiling already. The
measured rows divide into a break-even arithmetic intensity of about 31 FLOP per
byte for the unit against about 14 for the cores; a token is about two. The
bandwidth-bound stage gaining nothing was never a surprise — it was arithmetic
nobody had done.

Two lessons, and the second is the one that generalises. A ratio inherits the
scatter of its worse-measured half undivided, so a span that looks like a
property of silicon is worth checking against the control ratios that produced
it. And a measurement convention stated in one module's comment and not in the
other's is not a convention — it is a coincidence waiting to lapse.

## A local lives in a register, and what that uncovered

**2026-12-06.** `cc::x86::promote` gives a scalar local one of the five
callee-saved registers — `%rbx`, `%r12`, `%r13`, `%r14`, `%r15` — for the whole
of a function. A two-argument function names the frame **not once** where it
named it five times before. G-17 is closed.

**Callee-saved is the decision, and it is the reason this is 440 lines and not
a term project.** The ABI promises those five survive a call, so a register
held for the whole of a function needs no liveness analysis, no interference
graph and no spilling: the cost is one push and one pop, paid once in the
prologue and epilogue. A caller-saved register would have bought more registers
and demanded all of that machinery to use them, and this compiler does not yet
have an expression stack worth allocating across.

**The soundness rule is one sentence: a register has no address.** Every access
to a local goes through `addr()`, which produces an address, so a local is
promotable only when every one of its nodes has one of exactly three parents —
`Load(Local)`, the left of `Assign(Local, _)`, the place of
`PostIncDec(Local, _)` — the three for which `expr()` has a register path.
Two things make the rule hold rather than merely be stated. `addr()` **returns
an error** if it is ever handed a promoted local, so the analysis and the
emitter cannot drift apart quietly; and the matches carry no wildcard, so a new
`ExprKind` breaks the build rather than being promotable by default. Inline
assembly anywhere refuses the whole function, because a clobber list can name
`r12`. So does a `try` or a `throw`, because a landing pad is entered from the
unwinder and not from the function's own control flow.

**Five defects, four of them found by running programs and not by reading the
output.** A stack-passed parameter was read at a constant 16 above `%rbp`, but
pushing *k* registers before `push %rbp` moves `%rbp` 8*k* lower, so every
stack argument, every variadic spill and every `DW_OP_fbreg` offset was wrong by
that much. An odd number of saves left `%rbp` only 8-byte aligned and a
variadic function's `movaps` into the register save area **faulted** — the fix
pads *before* the pushes, because what has to stay 16-byte aligned is the frame
pointer and not merely the stack pointer. Then the pad was never dropped and
`ret` took it as the return address: nearly every program segfaulted. The CFI
was incomplete between the pushes, where an unwinder may be asked from any
instruction. And a promoted local was still described to DWARF by a frame
offset, where a debugger would have printed whatever else that part of the
frame held.

**And changing the prologue found four more defects in the assembler, one
closed row away.** `.note.GNU-stack` was being dropped, which gave every
program an executable stack; relocation suffixes were being kept as part of the
symbol name, which linked only because GNU ld strips them off as a courtesy;
widenings from a register had no encoding at all, because until now every
widening had a memory source; and **`.eh_frame` was never written**, so every
`.cfi_*` directive this compiler emits on purpose was a comment and gdb had
been reading the frame layout off a heuristic — CFA = `%rbp+16` — that happened
to be true of every prologue written until this one. G-36 caught it by going
red: `gdb did not read the struct` while every location in `.debug_info` was
correct.

**The lesson is the register, not the allocator.** None of those four would
have been found by a suite that tested the assembler against its own
expectations, and none of them is in the component that changed. A register
asked of the whole tree on every run is what turned one feature into five
defects found and fixed. The other lesson is smaller and older: measure two
samples before theorising about a format. `.eh_frame` records pad to 4 while
the **section** pads to 8, and the final record's length counts that section
padding — a rule no reading of the specification gives you, and padding every
record to 8 left 229 of 317 cases differing.

**Measured:** 423 of 423 `src/cc/check.sh` cases compile, run and agree with
the real compiler; 317 of 317 byte-comparison cases are byte-identical to the
platform assembler in `.text` **and** in `.eh_frame`; `tools/gaps.sh` reads 36
closed and 25 open; `cargo test` reads 998 passed of 1039. libuv's `fs.c` came
down from 19,798 lines of assembly to 19,036, and the arithmetic benchmark from
2.2x the control's `-O2` to 1.8x. What is left is the expression stack: every
intermediate value still goes to memory, and that is most of what G-34 counts.
