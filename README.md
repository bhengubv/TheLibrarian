# TheLibrarian

A compiler and build system that starts by asking the machine what it actually is,
and never does work twice for a thing that did not change.

## The problem

Three ceilings, found in the same month, none of them physical.

1. **1976.** Stuart Feldman's Make rebuilds anything whose input has a newer
   timestamp. Fifty years later the tools that run our builds still use that rule.
   Nobody checks whether the contents actually changed.
2. **Firmware.** Consumer graphics cards shipped for five years with
   professional-grade half-precision rates present in the silicon and switched off
   in firmware, to protect a price tier. The hardware was never the limit.
3. **Our own silicon.** Dedicated inference units sit idle on devices we ship,
   because the driver path was never wired, while the general-purpose cores do
   the work.

Each one held for years because nobody with a reason to look went and looked.

## What it is

TheLibrarian is named after the librarian of Alexandria and of Timbuktu: a
polyglot who holds many languages as a matter of course, recognises what is
already on the shelf by its substance rather than by the date on the envelope,
keeps a catalogue that persists and grows, answers a question instead of
processing a batch, records what is lost in every translation, and keeps the
marginalia attached to the work.

A translator only converts. A librarian *knows*.

## Try it, on your own tree, in any of the ten languages

```bash
cargo run -- scan <a directory>
```

No toolchain, nothing compiled. It reads every file in the range, works out what
each one publishes and which in-project files it imports, and writes down what
it found. Run it again after an edit and it says which files publish the same
surface as before - the files whose dependents do not need rebuilding.

```bash
cargo run -- surface <a file>
```

One file, every declaration it publishes, and the reason for any refusal.

```bash
cargo run -- access
cargo run -- free --apply -- <your build command>
```

What this process may use of the machine it is on - reachable processors, a
rate or memory cap, the scheduler queue, the speed throttle - and then the
three of those that belong to the process, lifted, with the build run
afterwards so that it inherits the lift. The same workload is measured before
and after, because a lift that moves a row and not the machine is not a lift.

On this repository, with one **comment** added to `src/identity.rs` between the
two runs:

```
  same key              25  nothing this file reads has moved
  same surface          26  dependents of these need no rebuild
  moved surface          0  these reach their dependents
```

And with `hash_bytes` given an extra **parameter** instead:

```
  same key              16  nothing this file reads has moved
  same surface          25  dependents of these need no rebuild
  moved surface          1  these reach their dependents
```

One file's surface moved and it reached nine dependents, which is the half that
must never be lost.

### How far each of the ten has got

All ten have been run against a real tree. That is rung 2 of 7, and the rest of
the distance is the point of this table - `librarian languages` prints it, with
a sentence per language saying what the next rung actually is.

| language | 1234567 | reached | unit | evidence |
| --- | --- | --- | --- | --- |
| C# | `+++++++` | **7 of 7** | assembly | CircleAI, 1764 of 1783 |
| ArkTS | `+++++++` | **7 of 7** | module | CircleAI, 1017 of 1021 |
| C | `+++++++` | **7 of 7** | translation unit | libuv, 369 of 369 |
| C++ | `+++++++` | **7 of 7** | translation unit | re2, 55 of 55 |
| Java | `+++++++` | **7 of 7** | class | circleone, 42 of 42 |
| Swift | `+++++++` | **7 of 7** | module | CircleAI, 577 of 578 |
| Go | `+++++++` | **7 of 7** | package | CircleAI, 539 of 539 |
| Python | `+++++++` | **7 of 7** | module | CircleAI, 977 of 981 |
| Kotlin | `+++++++` | **7 of 7** | file set | CircleAI, 580 of 581 |
| Rust | `+++++++` | **7 of 7** | crate | CircleAI, 496 of 496 |

**70 of 70 rungs. The outline is complete; the polish is not.**

Six of those arrived together, in
[046](experiments/046-kotlin-abi-and-rust-metadata/RESULT.md) and the unit
layer that came with it, and the shape of them is worth more than the number.

**The scanner keys the language's unit now, where the boundary is in the
tree** — a Go package is a directory, a Rust crate is its root, a Kotlin
source set is `src/<name>/kotlin`. A unit's surface is a digest over its
members' published surfaces, so an edit private to one file does not move the
package it sits in. No compiler is involved: on CircleAI that is 2 Go
packages over 539 files, 4 Kotlin source sets over 576, and 2 Rust crates over
363, each matching what the tree actually holds. **Every file in Rust's
`tests/` is its own crate**, which is Cargo's rule and which a directory
fallback got wrong until a real tree was scanned.

**An ambiguous import now cites every candidate instead of refusing.** Two
files answering one name used to make a file unsound, and an unsound file is
rebuilt every time AND loses every claim about its dependents. Citing both
pays the same rebuild and keeps the downstream answer, which is principle 7
rather than a trade. Python's last 2 unresolved imports of 981 went to **0**.

**Go and Python earned rung 5; Kotlin looked like a tie and was not.** A walk
of Python's own `ast` wastes **0 rebuilds of 4** against the scanner's 1 — the
scanner carries a public declaration's whole body, so it moves when a public
function's body is rewritten and it does not. `go doc -all` scored the same way
at the time, and that score was wrong in both directions: 051 and 052 measured
it missing inlined bodies, which cost it the route, and 056 measured the row
046 counted as its win — a public function's body rewritten — reaching a Go
dependent, because `Add` is small enough to inline. Go's route is the
compiler's own export data now, and it moves there correctly.

Kotlin's route, through the `jvm-abi-gen` plugin Gradle itself uses, wasted **1
of 5 exactly as the scanner does**, on a variant 046 named "a comment no
interface should carry". The rung stayed unearned across ten experiments on
the strength of that sentence, and the sentence was never measured.

**056 put a dependent in the harness, and the comment turns out to be a
change.** [056](experiments/056-kotlins-rung-5-at-the-dependent/RESULT.md)
compiles a dependent against every variant and digests its class file, which
is the only authority there is: if those bytes differ, a rebuild was owed. A
comment above a public `inline` function shifts its line numbers, the ABI keeps
them, and the dependent's own `SourceDebugExtension` moves with them —
`11#2,2:10` becomes `13#2,2:10`. Two bytes in the ABI, two in the dependent,
both for the same reason. Scored that way the route is **0 missed and 0 wasted
of 5** and the **scanner is 1 missed and 1 wasted**: not a tie, and the half
the scanner loses is the one that cannot be traded away. The same comment at
the **end** of the file moves neither, which is what makes the award precise
rather than lucky. Kotlin is **7 of 7**, and nothing in the product changed to
get it there.

051 and 052 had already established that soundness can only be checked at the
dependent. That discipline went into the **missed** column in both and never
into the **wasted** one, where a route is penalised for being right. What
moves across that comment is debug metadata, and the dependent's behaviour is
identical — so a project that defined its surface as
everything-except-debug-information would score it the other way. This one
cannot, because identity claims the shelf **is** what a rebuild would
produce.

**The same thing happens in Go, which makes it a class rather than a quirk.**
051 named the class as a fact the compiler copies across the unit boundary.
Two languages now say the fact includes **where the copied body was**: a
comment above an exported inlinable Go function moves the line attribution on
the dependent's instructions and the line numbers in its own inline tree, for
`pkg.Add` and for the private `pkg.helper` that `Add` calls. Go's export data
moves on it, correctly. **Swift is the open one** — a `.swiftinterface` is
regenerated source and carries `@inlinable` bodies without the lines they came
from, so a comment is invisible to the route while the dependent's debug
mapping may move. Named and unmeasured.

The rule the two measurements share is worth one sentence. **A comment's text
never reaches a dependent; a comment's line count does, when it sits above a
body that travels.** Rewording is free — 052 measured the export data holding
across a reworded one-line doc comment, and the dependent held with it.
Inserting or deleting a line is not.

**Two routes could miss a change, and the project had rejected that exact
defect before.** [051](experiments/051-the-inlining-class/RESULT.md) is the
class: a fact the compiler copies ACROSS the unit boundary, so that a
provider's edit changes what its dependent compiles to. `javap -public` was
kept away from Kotlin in 046 for precisely this — an `inline` function's body
is part of its contract — and it was sitting in **Java's** route by a second
door and in **Go's** by the first.

**Go's is measured and it is a missed change.** An exported function's body
goes from `x + y` to `x - y`, signature and doc comment untouched. The
compiler reports `inlining call to a.Add`, the dependent's binary changes, the
program's answer goes from **7 to -1**, and the published surface holds at
`2f914bb32a5c`. Go's export data carries inlinable bodies, which is how
cross-package inlining works at all, and `go doc` has never printed a body.
Rung 5 was withdrawn rather than unearned — better cannot mean
cheaper-and-unsound. Constants are not Go's problem: `go doc -all` renders
`const Limit = 1` and 051 measured the surface moving.

**Then the fallback turned out to be unsound as well, and that is the more
important finding.** 051 named the text scanner as Go's floor, because it
carries a public declaration's whole extent.
[052](experiments/052-go-export-data/RESULT.md) measured it missing a change:
**inlining is transitive.** A PRIVATE helper reached through an exported
inlinable function is inlined into the dependent too — `inlining call to
a.helper` — and the dependent's answer went from **7 to 34** while the
scanner held at `de5cf8b9ae69`. **A published surface cannot be computed from
visibility in this language.** That sentence is more general than Go: any
scheme asking "is this declaration public?" rather than "does the compiler
copy this across the boundary?" is unsound wherever inlining is transitive.
Kotlin escapes it only because the language forbids a public `inline`
function from touching private members. **Rust does not, and
[053](experiments/053-rust-and-visibility/RESULT.md) measured it**: a private
`helper` reached through a public generic and a public `#[inline]` function
went from `n * 1` to `n * 10`, the dependent's answers went from `4 5` to
`31 41`, its binary moved, and the scanner held at `d192badc9690`. 048's
recorded plan for Rust's rung 5 — drop public bodies except generics and
`#[inline]` — would not have fixed it, because the exposure is transitive
THROUGH those functions rather than inside them.

**And Rust cannot take Go's fix.** 052 keyed Go's export data because its
provenance lifts out in two ASCII lines. Rust's `.rmeta` **moves when a
comment is reworded** — 046 was right to reject it — and what makes it an
identity is the crate hash inside an unstable binary format, with no line to
lift. `rustdoc`'s JSON is nightly-gated and drops bodies, so it would miss the
same change. What is left is a reachability rule in our own scanner: a private
body belongs to the surface when it is reachable from any public generic or
`#[inline]` item.

**That rule is now in**, in
[054](experiments/054-reachability-in-the-scanner/RESULT.md), walked
transitively over the whole crate. Four cases, two that must move and two that
must hold: **4 of 4**, so it is sound and still holds on a private body
nothing exposes, which a conservative fix would not. 048's replay was re-run
through it and came back at **0 of 36, exactly as before** — the figure was
already zero because one public body edit moves the whole crate, so there was
nothing left for the widening to take.

Two things it found are worth more than the rule. A head-only version of the
test reported **zero** exposed declarations on a 362-file crate and looked
like it worked, because **29 of that crate's 30 public generic functions are
indented inside an `impl` block** and a Rust row here is a top-level item, so
the row IS the impl; reading the whole extent instead reports **1372**. And
the cross-file case this was meant to fix was never broken but
**over-reported**: a helper in another module must carry `pub(crate)`, which
this scanner reads as published — a separate imprecision, since no dependent
can name it.

**Rust reaches 7 of 7 on that**, and awarding it changed the rung as well as
the row — see the rungs below. It was left open for a day rather than decided
while implementing the thing it would score, because it changes what a rung
means for every language. Kotlin is unaffected: its toolchain does publish an
artifact, and its rung 5 fails on a measured tie rather than on wording.

**So Go's surface now comes from the compiler, and rung 5 is earned again.**
`go list -export -trimpath` names the archive its cache already holds,
`go tool pack x` takes `__.PKGDEF` out of it, and two header lines — the
object banner and the build id — are lifted before anything is hashed. On the
five variants it is **0 missed and 0 wasted**, against `go doc`'s 2 missed and
1 wasted and the scanner's 1 missed: the first route in the range to clear
rung 5 without a trade. The move it makes on a private body, which looked like
over-reporting when it was first measured, is the one route getting it right.
It compiles the package where `go doc` only typechecked it, which is what the
replay below spent 3h30 on.

**Go reached rung 7 at 14.9%, and the low figure is the finding.**
[055](experiments/055-a-go-history-replayed/RESULT.md) replayed **2253
commits** of pocketbase through that route: 1904 package edits a timestamp
rule would rebuild for, and the published surface held for **283**. Python's
replay said 85% on the same harness. Both are right, and 048's reading is why
— the figure is a property of the **commits**. The split by package says it in
one line: `tools/dbutils` holds 41%, `tools/search` 29%, `tools/filesystem`
24%, while `forms` holds 2% and `models/settings` 0%. A leaf utility's edits
are mostly bodies; `core` and `apis` **are** the product's API, so a commit
that touches them usually touches what a dependent sees. Principle 9's
inequality is per-unit, and this tree says identity pays for `tools/*` and not
for `core`. A system that claimed 85% everywhere would be the suspicious one.

**The run printed 15%, and the audit took it down.** All 287 avoided events
were read by diff, not sampled. Ten were flagged by a classifier that
deliberately over-flags, and every one was correct: four anonymous structs
inside `FetchAuthUser` bodies, a field on the **unexported** `providerInfo`, a
`CREATE INDEX` inside a SQL string, comment-only edits on `Config`'s exported
fields — and one exported `var` whose **value** changed, `DefaultSeparators`
going from four separators to one. That last one holds for a reason rather
than by luck: a package-level `var` in Go is writable from anywhere, so the
compiler cannot fold its value into a dependent, which compiles against the
type and links against the symbol. It is the exact mirror of Java's folded
constant — same edit, opposite answer, and the difference is a language rule.

**Four of the 287 were not real, and the defect was in the harness.** `git
log -1 <sha> -- <pathspec>` **walks**: when a commit's own diff has no
added-or-modified file, log prints the nearest ancestor that does. Two
commits of pocketbase are a pure deletion and a pure rename, so the replay
read an older commit's file list, re-surfaced those packages at today's bytes,
found them unchanged, and wrote down avoided rebuilds that do not exist.
Flattering direction, nothing complaining — the third time in this project.
`git show` resolves one object and never walks. The same defect was in 049's
harness, so **Python's figure is corrected to 2595 of 3039**, still 85%.

**57 events refused, and the reason is what compiling costs.** 43 of them are
a dependency that no longer builds with Go 1.27.3 — one line in
`golang.org/x/tools`, across eleven pinned versions — and not pocketbase's
code at all; the other 14 are commits whose code needed a dependency version
their own `go.mod` did not require. Refusing is principle 7 doing its job:
when certainty is unavailable the answer is "changed". But it names a
permanent limit. **A compiling route is hostage to a dependency graph that
ages**, where Python's parsing route reads a 2021 commit in 2026 without
asking anyone's permission.

**Java's was one flag, and 045's variants are why it survived.** `javac` folds
a `public static final` into every dependent — one of `LIMIT = 1` holds
`iconst_1` and never reads the field — and `javap -public` prints the name
without the value, so the surface held across `1` → `2`. `-constants` fixes
it. The reason it lasted three experiments is that 045's five variants change
a comment, a body, a private declaration and a new public declaration, and
**never a value**: all five pass for a route that drops them. The Collection
gained `v5-constant` and `v6-constvalue`, differing in one character, and the
other four declared routes were put through the same pair — ArkTS, Kotlin and
Go move, Python holds and is right to, since nothing folds a Python constant.
Swift holds and is **unmeasured**: its interface does not carry the value, so
it is sound only if a `public static let` does not cross a module boundary,
which is the expectation and not a measurement.

**Python reached rung 7 at 85%, the highest figure here, and it is the test
048's reading had to pass.** [049](experiments/049-a-python-history-replayed/RESULT.md)
replayed **1685 commits** of yt-dlp's core: 3039 module edits a timestamp rule
would rebuild for, and the published surface held for **2595** of them — four
events fewer than the run printed, corrected by 055's audit. 048
had argued its three near-zeros were the fixtures rather than the routes, from
a pair inside one repository - 28% for CircleAI's mature C# against 2% for its
recent Kotlin port - and that argument was open to the objection that it had
been built after the fact. This is its prediction, in a fourth language,
against a tree chosen for its maintenance history before any figure existed.
It could have come back at 2%.

The shape had to change to ask it. 047 and 048 replay ONE unit, which is right
for a module or a crate and wrong for a language whose unit is the file, and
their denominators were 3, 36 and 49. 049 counts **module-modification
events** - every (module, commit) pair whose bytes changed - and checks out
nothing at all, reading each version out of the object store, because 048
measured `git checkout` dominating its own clock.

**85% was audited before it was believed**, because 048's defect "failed in
the flattering direction" and this is the same shape of answer. A control on
one subdirectory first (67%, two of its avoided events read as diffs); **15 of
15 gap probes** agreeing with what was stated beforehand, the last four aimed
at the route's own documented exclusions; the three largest avoided events
read individually - all three a list of Chrome version strings, whose value
the route excludes by design; and every one of the 124 avoided events whose
diff touched a `def` or `class` line, four read in full and all four functions
nested inside a function body. The 81 refusals are one shape: a package
`__init__` publishing `from ._utils import *`, which the parse cannot follow,
so the product refuses rather than claim an empty surface. 055's audit later
took four events off the numerator and one off the refusals, which is in
049's RESULT.md; 85% did not move.

**Swift reached rung 7, and the replay avoided nothing.**
[047](experiments/047-a-swift-module-replayed/RESULT.md) walked 10 commits of
a real module: 3 touched its bytes, 3 moved its published surface, **0
avoided**. All three were a canonical wire format and two renames — public
API, every one. That is what a **three-file** module looks like, where nearly
everything is public and a scheme that skips private edits has nothing to
skip. The honest reading is not that identity is worthless for Swift but that
this fixture is too small to show what it buys, and the two are easy to
confuse. The larger Swift packages here cannot be measured on this machine:
CircleAI's imports CryptoKit, which is Apple-only, and aether-protocol's
targets need swift-crypto fetched.

**Rust's crate was replayed and avoided nothing, and that is about the
route.** [048](experiments/048-the-replay-generalised/RESULT.md) walked 43
commits of a **362-file** crate: 36 touched its bytes, 36 moved its published
surface, **0 avoided**. Swift's zero was a three-file fixture; this one is not.
Three scans say why — a statement inside a **public** function's body, in one
file of 362, moves the whole crate's surface; the same statement in a private
function does not. The scanner's surface carries a public item's whole extent,
which is sound and, at crate scale, ruinous: the unit layer did not introduce
that crudeness, it **amplified** it. Before this replay, preferring a declared
route for Rust was a preference. After it, it is the difference between 0% and
a number.

**Rust's own metadata was tested and rejected.** `rustc --emit=metadata` is
deterministic and safe and reports **four changes of four** — a private body
included — because a `.rmeta` carries the crate hash and is an identity rather
than a surface. The text scanner beats it. `rustdoc`'s JSON would be a real
surface and is nightly-gated, so it is a download and not a measurement.

The rungs, in the order they have to be climbed: **1** a route in `src/` -
**2** run against a real tree - **3** every in-project import resolved -
**4** the **best route's** unit is the language's unit - **5** a route better
than the scanner, **or where the toolchain publishes nothing, a scanner that
cannot miss a change** - **6** the determinism gate passes - **7** replayed
over real history.

Rung 5 had one clause until Rust earned it. "Better than the scanner" assumes
the scanner is the thing being improved on, which holds for nine of the ten;
Rust's toolchain publishes nothing usable, so for Rust the scanner IS the
route and a comparison against itself is not a measurement. The rung now says
what it was always for: not that a second artifact won a contest, but that the
route a dependent's key rests on cannot miss a change.

**Java reached 7 of 7, and the rung before it had to be fixed first.**
Writing the replay's audit meant asking what a false AVOIDED would look like,
and the answer was in the route: `javap -public` prints public members only, so
a **protected** signature change left the surface byte-identical while a
subclass in another package recompiled to different bytes, and a
**package-private** one was missed by `-protected` as well — Java's unit here
is the file, so a sibling in the same package is a dependent like any other.
`-package` is the only visibility that matches the dependent on all three
cases. That is the fourth route in this range caught missing a change, after
`go doc -all`, the Rust scanner and Kotlin's visibility reading, and all four
were found by compiling a dependent and looking at its bytes.

**Then the same 1425 commits of jsoup were replayed on both routes, which puts
a number on what an unsound surface buys you**: `-public` avoided 2299 of 3093
events and `-package` **1909 of the same 3093** — identical denominator,
because the event count is a property of the commits — so the defect was
inflating the figure by **390 events and 13 points**. 61% sits between Go's
14.9% and Python's 85%, with **13 refusals of 3106 attempts**, every cause
named: nine a private constructor jsoup's own history briefly left unreachable,
two a JDK-internal package a 2025 JDK no longer ships. The audit read **every**
one of the 1909 avoided events rather than a sample, and flagged 93; the same
classifier flags 102 of 120 propagating events, which is what makes the first
number mean anything.

**It ran in six parallel slices**, because three and a half hours of one javac
at a time on eight cores is not a measurement anybody waits for twice. A slice
cannot judge its own verdicts — it starts with an empty table — but a digest is
a function of the bytes, so the merge recomputes the verdicts in global commit
order and reproduces the sequential event count exactly.

**Swift reaches 7 of 7** through the route that asks the toolchain
for the interface it already publishes —
[045](experiments/045-declared-interfaces/RESULT.md) measures what that buys
over the text scanner, and it is the first time rung 5's word *better* has had a
number behind it: **0 wasted rebuilds of 4 for Swift and Java, 1 for ArkTS,
against 2 for the scanner in all three**. Java needs two declared tools rather
than one — `javac` writes class files that hold the bodies, and
`javap -public -constants` prints the signatures and the values `javac` folds
into dependents — so the route grew a second stage and a second `--`. That
second flag was missing until
[051](experiments/051-the-inlining-class/RESULT.md) and its absence was a
missed change, not a refinement; 045 was re-run with it and Java's verdicts
did not move.
ArkTS's one over-report is the compiler emitting `private entries;`, because a
private member decides class assignability — the language's rule, and the third
toolchain with that shape of ceiling after C#'s internal types and C++'s whole
classes.

ArkTS's two rungs were measured through stock TypeScript standing in for it,
because the OpenHarmony SDK download looked as though it had failed. It had
not — 4.0 GB of it was on the disk — so both were re-run through **ArkTS's own
compiler** (5.1.0.107, API 18, the patched TypeScript inside `ets-loader`). The
digests moved; **every verdict held**. The route now asks for a `.d.ets`, which
stock `tsc` cannot produce, so the stand-in can no longer answer under ArkTS's
name by accident.

**And that route could not compile a real HarmonyOS application, which took
until [058](experiments/058-two-histories-and-a-wall/RESULT.md) to find out.**
Two things were wrong and the second one mattered more. Its emit flags were
never the toolchain's — `--target ES2022 --module ESNext --strict`, where the
SDK's own `ets-loader/tsconfig.json` sets `es2021`, `commonjs` and no `strict`
at all; one file of a current app gave **134 errors** under ours and **none**
under the SDK's. But options passed as FLAGS cannot carry
`compilerOptions.ets`, the table of component names and builder forms through
which the patched compiler learns ArkUI has a declarative grammar, and tsc has
no flag for it. So `Column() {` inside `build()` was a syntax error — most of
an application. **The product grew a config-file mode**: the caller declares
the toolchain's own config the way it declares the compiler, the route derives
one and appends the unit's sources, and the config's digest goes into the
surface *and* the fingerprint, because a surface emitted under other settings
must not be recognised as this one. Over 24 sampled files of two trees the
parse errors go **9 to 0** and **6 to 0**, and on the current app surfacing
goes **6 to 10**.

Measuring that found a second defect beside it: `Artifact::PerSource` kept
every declaration file under the output directory, so the surface of one ArkTS
file was the surface of its whole closure — **11 artifacts for one source**,
ten of them another module's. 045's fixture was a single self-contained file,
where the two readings are identical. Java's arm has the same hazard, and
`javac -implicit:none` is what answers it there.

**ArkTS reached 7 of 7 last, and its rung is the weakest of the ten.**
[058](experiments/058-two-histories-and-a-wall/RESULT.md) replayed **2325
commits** of OpenHarmony's app samples against the API 11 SDK they were written
for: **2019 unit-modification events over 2838 units** - the second-largest
denominator here after Python's - and **99 avoided. Four percent, with 3509
refusals.** Both gates ran: every avoided event's diff read, 72 touching
nothing a dependent sees and 27 flagged, with the same classifier flagging 23
of 60 propagating events; the refusals bucket into ordinary API drift between
the samples' eras and one SDK.

The figure is low because **the history is additive** - samples are added once
and rarely edited, so most events are a unit's first appearance and there is
nothing for identity to avoid. That is 048's lesson about yt-dlp's 1043 site
extractors in another language, and 049 excluded those for exactly this reason.
Picking this tree for its commit count without checking the shape of its
history was my mistake, and the 4% is the honest consequence.

**Getting ArkTS there cost four trees, four SDKs and five defects of my own**,
every one found by running a gate rather than by reasoning about the code: a
route passing flags where the SDK's `ets` block has no flag; `PerSource`
keeping a whole closure, so one file's surface was eleven files'; a toolchain
config pinned to the tip, so only the tip's module aliases ever resolved; an
alias reader blind to `package.json`, where the older half of a history
declares its modules; and a clone that could not check out an **LFS**
repository, which made six slices spend 34 minutes each failing every checkout
and report a clean, plausible, entirely empty history. Three of those produced
a silent zero that looked exactly like a finding.

And one thing no amount of work here fixes: **OpenHarmony's own applications
cannot be compiled against a published SDK at all.** `PhotoAsset.open` is a
system member, and the public SDK strips them - measured on API 11, 18, 20 and
26, on a release branch as well as on master. Settings, Photos, Notes and
Launcher are all system apps, so the samples repository was the only buildable
ArkTS tree with real history within reach.

**Swift reaches 6 of 7** in
[044](experiments/044-swift-interface-in-the-product/RESULT.md): it already
emits a `.swiftinterface` — the artifact this project had to invent for C — and
`librarian swift-module` now keys a module on it, asking the compiler only when
the sources have moved.

Rung 4 reads *the best route's* unit, which is a correction: rungs 5 and 7 were
already scored that way, and scoring rung 4 against the scanner alone said C#
had the wrong unit while `librarian build <csproj>` had been keying assemblies
since the first week. It understated two languages rather than flattering them.

Rung 3 reads *the best route* too, for the same reason and as of
[057](experiments/057-the-imports-that-are-not-holes/RESULT.md). For eight
languages that is `scan`, and it moves when the tree does. For C and C++ the
scanner is the one route that cannot answer the rung's own question, so the
build is asked instead: CMake's `compile_commands.json` for what is compiled,
and the compiler's own dependency scan for what each unit opens. Rungs 5 to 7
each
name the experiment that established them. Nothing in the table is a judgement
about how finished something feels, which is why rung 4 is failed by five
languages whose figures otherwise look good: a Rust crate, a Go package, a C#
assembly, a Swift module and a Kotlin file set are all larger than a file, so
every per-file number for those describes something the compiler does not
build.

**Rung 6 passes for all ten**, as of
[experiment 043](experiments/043-determinism-six-languages/RESULT.md) — four
had it before that. Only Java, Kotlin and ArkTS reproduce with nothing turned
off; Go
moves 164,806 bytes between two builds of the same six lines until it is given
`-trimpath`, and Python's default `.pyc` differs by **four bytes at offset 10**,
which are the source's modification time.

The evidence tree is the largest one available per language, not the kindest.
**CircleAI is 6654 files across nine of the ten**, and it is where these figures
come from: 6623 keyed, 31 refused, **11 files with an unresolved import**, and
6612 of 6654 described soundly. Measured on smaller trees, two more languages
would clear rung 3 - which is why the big fixture is the one quoted. That
sentence read "16" and "6607" until
[057](experiments/057-the-imports-that-are-not-holes/RESULT.md) re-measured the
tree with the scanner reverted as well as fixed, and found the figure had been
stale for longer than this change: 11 and 6612 both before and after.

**Rung 3 is earned for C and C++, and it was earned by asking the build.** The
rung's sentence is *every in-project import resolved*, and for these two the
only route that had been consulted was the one that cannot answer it. libuv's
scan reports six files reading a z/OS header, and re2's reported 63 of 88
reading a dependency that is not in its checkout. So 057 asked CMake for its
own `compile_commands.json` — the build's statement of what it compiles, with
which flags — and handed every unit back to the compiler as a dependency scan,
which fails if it cannot find a header. **473 of libuv's 473 units found every
header they open, and 51 of re2's 51.** None of libuv's 473 is `os390.c`: the
build appends it only under `OS390`, with zoslib's include directory, so four
of the six are in files nothing here compiles and two sit behind `__MVS__`
branches that are never taken. re2's one remaining is `parse.cc`, whose ICU
includes are inside `#if defined(RE2_USE_ICU)` and re2 looks for ICU only when
that is ON. A unit compiled with a deliberately broken include fails in both
arms, so the zeros are measurements rather than silence. This is the scoring
rungs 4, 5 and 7 already use; rung 3 was the last one read off the scanner
alone.

**Before any of that, two blind spots of my own, both flattering.** libuv's
scan said four files had an unresolved include and the answer is six: C allows
whitespace between `#` and the directive name, libuv writes `# include` to show
nesting inside `#if`, and that line was not misread but **invisible** — no
import, no citation, and no hole where the header is absent. The same miss hid
`# define`, which is why libuv's published rows went from 4926 to 7087 when it
was fixed: 2161 macros had been going into the remainder, where one macro edit
moves every dependent. And re2's `app/app.ts` imports `./_re2` while
`app/_re2.d.ts` sits beside it — the index strips one extension, leaves
`_re2.d`, which no import ever spells. `.d.ts` is one name, TypeScript's own.
Three sessions running, the defect has failed in the direction that flatters
the result.

**re2's dependencies were put on disk, because this README said that was the
fixture.** The C++ entry has long claimed the 63 holes were the tree rather
than the route. 057 ran the claim: abseil-cpp 20250814.1, googletest 1.17.0,
benchmark 1.9.4 and pybind11 3.0.0 — the four versions re2's own
`MODULE.bazel` names — were fetched and placed beside it, and **63 became
one**. The five left in the dependencies' own files are the same classes
again, and one of them is worth the name: abseil's
`ABSL_STACKTRACE_INL_HEADER` is a macro that expands to a header name, which
no scanner of any sophistication resolves without running the preprocessor.

Go came out the cleanest in the range and the reason is the language rather
than the scanner. It states visibility in the identifier itself, so what is
exported needs no type knowledge to work out; and its own tooling rule - an
import path with no dot in its first element is the standard library - says
precisely which dependencies are someone else's. Four more languages resolve
every in-project import now, and each one needed a rule found by measurement -
C's include search, Python's leading dots, Rust's crate root, the C family's
shared headers. Go's were already written down. [LANGUAGES.md](docs/LANGUAGES.md) picked Go as the control for
a different reason, and it earns the name here too.

Two things it is honest about, in the output rather than in a footnote. A
**refused** file is rebuilt every time, and the count is printed per language. A
**folded** percentage is how much of a tree the scanner could not give a name
to and had to treat as one lump - sound, and worth little, because a file whose
remainder is most of it reports nearly every edit as public.

This is the rough outline and not a measured route. It is a scanner over text,
not a parser; where a real route exists for a language - `--derive libclang` for
C - that one is far more precise and this is not consulted. And it reports what
would *not* need rebuilding, never what that saved, because it compiles nothing
and so cannot know what a compile costs.

## Modules

| Module | What it does |
| --- | --- |
| **Assessments** | Inventories every hardware resource on a device and determines which of its limits are physical and which are imposed. |
| **Access** | What this process may actually use of that machine, which is a different number. Five rows, each liftable or with its owner named. |
| **Benchmarking** | Before-and-after measurement, for both the hardware and the compiled output. Owns the determinism gate. |
| **Compilations** | The front ends and lowering paths for the language range. |
| **Linker** | The last step for the five languages that reach machine code at build time. Two protocols, not five: the platform's linker, and Go's own. **Ours on ELF, end to end** - `src/cc/check.sh` links and runs 394 programs against static glibc with no `ld` involved, 394 passed and 0 failed. PE/COFF is the remaining distance there, and for Go the object format is read now, leaving `runtime.pclntab` and the moduledata. |
| **Packager** | The last step for the other five, which stop at a bytecode container. Four containers, because Java and Kotlin stop at the same `.class` files. **All four are written now**, each verified by the real reader: `javap` for a class file, CPython itself for a `.pyc`, `ark_disasm` for an `.abc`. |
| **Catalogue** | The memory. Persistent, content-addressed, grows across runs. Never starts empty. |
| **Citations** | What one piece of work depends on, and what it reads of it: the interface a dependency publishes, never its artifacts. |
| **Collection** | Frozen, versioned test programs per language, with the change patterns that language's cost actually hides behind. The control. |
| **Marginalia** | Every measurement, bound to the exact machine state it was taken on. |
| **Units** | What one translation unit reads, in a language that will not tell you. Keyed on the preprocessed form, because the cheaper-looking alternative is not cheaper. |
| **Interface** | What a header publishes, one identity per declaration, from the compiler's own AST. The piece the concept said did not exist for native code. |

The Catalogue is the product. The others feed it.

## Language range

Ten, chosen for diversity of compilation model rather than popularity:

C, C++, C#, Rust, Kotlin, Python, Java, Swift, ArkTS, Go.

See [docs/LANGUAGES.md](docs/LANGUAGES.md). The design is proved against the two
furthest apart — C and ArkTS — on the principle that if the contract survives
both extremes, everything between them is free.

## The suites

One command, every suite this project has, one number at the end:

```
bash tools/all.sh
```

`librarian harnesses` says what each one asks, how many questions that is, and
what has to be on the machine before it can be asked. The list itself is in
[src/harnesses.rs](src/harnesses.rs), and the runner takes it from there rather
than keeping a copy - a test asserts that, because two lists drift and the
drift reads as a pass. There is deliberately no table of them here for the same
reason.

A run is green only if all three hold:

- **every suite ran.** A missing toolchain is UNASKED and fails the run. A
  silent skip would make a machine with nothing installed the greenest of all.
- **nothing failed.** The suite's own exit status.
- **the count matches.** Each suite reports how many questions it actually put,
  and the register says how many it should. A suite that quietly asks fewer has
  lost them, not passed them - the failures are not failures, they are
  absences, and that is the shape of every false green this project has had.

**There are no rows that are not gates, and there used to be three.** The
sweeps over somebody else's tree printed counts and causes and claimed
nothing, which sounded careful and was not: they were the only harnesses
pointed at code nobody here wrote, and between them they held two files the
real compiler builds and ours could not. The tree printed every suite green
while a C compiler failed on real C. A declared gap explains a failure; it
does not recolour one.

**And a list that is total over its scripts can still be silent about its
subject.** Every suite was green - 1783 of 1783 questions - when the product
was asked whether it does the three things this page claims. It detected no
withheld capability, because the detector had never been made to fire; it
freed none, because `assess` says in its own help that it never lifts; and it
is cheaper than the incumbent in one language of ten. None of that was a
failing row, because none of it was a row. Three gates now ask those
questions directly:

| gate | asks | today |
| --- | --- | --- |
| `hostages` | does the detector fire when a limit is really in force, and stay quiet when none is | **15 of 15** |
| `freed` | does the lift free what is ours, refuse what is not, reach a child, and buy something measured | **10 of 10** |
| `efficiency` | ten languages: is the same work cheaper through this tree than through the tool people use today | **7 of 10** |

`efficiency` is the one number on this page that matters, and **what it counts
is not all the same strength of evidence.** Reading seven PASSes as one claim
would be the dishonesty the gate was built to prevent, so every row prints the
tier it was measured at:

| tier | what was compared | rows |
| --- | --- | --- |
| **history** | a real repository replayed commit by commit, both rules run, every served artifact byte-compared | **C and C++ - and both FAIL**, at 2.18x and 7.29x |
| **build** | a whole project built against the same project recognised | C# |
| **unit** | one unit's published surface derived against the same surface recognised | Java, Kotlin, Swift, Go, Python, ArkTS |

So the honest summary of today's run: **the mechanism is cheaper per unit in
nine languages, one of them at project level, and no language has been shown
cheaper over real history.** The two rows that were asked the hard question are
the two that fail, and they stay in the table so that no green run of it can be
read as a win.

Rust is the third failure and the only language with nothing to key: its
toolchain publishes no usable surface - 046 rejected `.rmeta`, 053 and 054
measured why - so the scanner is its route, and a scan is not a compile.

The six unit-tier rows needed no compiler of our own. Each drives the
language's own toolchain, keys what it publishes, and skips the toolchain when
the sources have not moved: **8362x for Java, 30753x for Kotlin, 6456x for
Swift, 3242x for ArkTS, 872x for Go, 371x for Python**, each the median of
three runs against three derivations, with the cost of a miss printed beside
it. What is left is to replay them, which is hours per language and the only
tier that settles anything.

## Status

It runs. `librarian build` recognises work it has seen before and hands back the
byte-identical artifact; `librarian measure` returns PASS or FAIL on whether the
shelf costs less than the work it replaces.

What is established, with the measurement attached:

| | |
| --- | --- |
| A withheld capability, found and freed | **The detector was blind to the clearest case there is, and a control found it in a minute.** Started under a Windows affinity mask of two processors - the mask read back as 3 against a system mask of 255, so the restriction was provably in force - `librarian assess` reported `cpu.logical 8 physical` and `imposed: none found`, while six of the eight were unreachable. Everything above it then plans against eight, so `--jobs auto` starts eight compilers on two processors. `librarian access` asks the question the inventory never did: how many of the machine's processors are reachable, whether a job object or cgroup caps the processor time or the memory, where the process sits in the scheduler, and whether the platform is deliberately running it slowly. `librarian free --apply` lifts the three that belong to the process - the mask, the priority class, the execution-speed throttle - **measured at 2.77x and 3.51x on the same workload before and after**, and a child started afterwards inherits the lift, which is the only reason lifting is worth doing. The two that do not belong to it - a job object's rate and memory caps, which cannot be relaxed from inside the job by anyone - are reported with their owner rather than pretended at. Every row is proved in both directions by `tools/hostages.sh`: the limit really in force and the row firing, nothing in force and no row crying wolf. **The rows are readings and not facts**, so no catalogue is invalidated: the same source under a two-processor mask produces byte-identical objects and merely takes longer, which is this project's own rule that an identity is over what can change an output. |
| Determinism gate | **Passing for C#, Swift and C — on Windows and on Linux.** Each language needed a different piece of embedded provenance turned off; C's holds without debug information. On Linux C needs **no flag at all**, where Windows needs `-mno-incremental-linker-compatible` to stop clang writing a clock into the COFF header. Debug information leaks the working directory on both. |
| Recognition | **4.2 ms** against a 5.5 s compile on a one-project tree — 1313x cheaper, and a build that recognises nothing pays 0.2% for the bookkeeping. |
| Propagation | **Six of nine** change patterns rebuilt a library and left its dependent on the shelf, with no disagreement against the control. |
| Real history | **28% of dependent rebuilds avoided** over 30 real commits of an 8-project graph, and identity was never worse than the timestamp rule on any commit. Three commits left the whole graph recognised — one of them in 0.4 s against 25. |
| C's headers | **Eight of forty-five** unit rebuilds across nine change patterns are genuinely needed — measured by comparing object bytes, not by reasoning about the source. A comment in a shared header rebuilds 49 units and changes none of them. |
| Real C history | **73.1% of unit rebuilds avoided over 99 real commits**, and the stronger gate holds: all **3588** units served from the shelf compiled to byte-identical objects, so no change was missed. Identity was never worse than the timestamp rule on any commit. |
| What it costs on real C history | **4.53x the wall time, 4.89x the processor time.** Both rules were run and alternated. Identity is three times as precise — 34.7% of its rebuilds are waste against the timestamp rule's 82.4%, measured by comparing object bytes — and it still loses, because the cost is paid per question asked. A derivation must get **5.6x cheaper** to break even on a shared-header commit. |
| What a derivation really costs | **A parse plus 83 MB of JSON.** `-ast-dump=json` is 906 ms against a 593 ms compile on libuv's median unit, because the AST holds `windows.h`'s declarations. 017 measured `-fsyntax-only` and 010 measured a fixture whose AST is a few KB; **both understate a real tree**, where one unit cold is **5.1–5.5x** a compile. |
| Where that cost sits | **70–80% of a derivation is a JSON round trip** — writing the AST out and reading it back. The parse is 18–26% and the walk 2–4%. So of the four routes available, a precompiled header is 206% of a compile, discarding the unread JSON is 161%, and the clang plugin alone straddles the 77% bar at 76–80%. **Only the plugin and a precompiled header together have room: 18%.** |
| What the fingerprint covers | **The headers a unit reads, not every header in the tree.** The broad form spent **47% of a replay's wall time** on four commits where nothing was stale and nothing was avoided; one cost 50.9 s to avoid nothing. Narrowed to the compiler's own dependency output, the replay is **55% faster** and those commits are **360x** cheaper, with precision unchanged. It recovers none of the shared-header cost, which is structural. |
| Native interface extraction | **It works, on two platforms, and it needed a real tree to be right.** Reproduced against glibc to the unit — 2 wasted of 290, the same 28 units genuinely moved — though the Collection's only system include is `<stdio.h>`, so that says less than it looks. Declaration-level identity over the compiler's AST wastes **2** rebuilds across 290 decisions where hashing the whole input wastes 160. But "never missed a change" was a fact about the Collection: pointed at libuv it hit **four defects, two of them silent wrong answers** — an enum published under a name no unit writes, and a macro hiding which file a declaration is in. Fixed, with the 37 units keyed and the consistency gate passing across them. |
| What it costs, warm | **0.2% of a compile.** A key is remembered against a fingerprint of the bytes it came from, so the compiler is asked only when those move. All six change scenarios cost less to decide than they avoid; touching a header is **39x** cheaper than the timestamp rule. |
| What it costs, cold | **At parity, by deferring.** A cold build derives no keys on the critical path, so its wall time is not measurably different from just compiling. Total processor time still roughly doubles, and a header change costs more to decide than to rebuild on this fixture. |
| How often the loss case happens | **35–46% of relevant commits**, measured over libuv's 5719. The header change that costs more to decide than to rebuild is roughly every other commit that touches the build at all — so it is not a corner. |
| And the commits that touch nothing | **A wash, not the win it was counted as.** 67.4% of libuv's history touches nothing a Windows build reads, and that was called a win on the assumption that a checkout moves every modification time. Measured: **git rewrote 254 files across 99 checkouts of a 483-file tree**. Ninja decides there is nothing to do in 85 ms; identity asks for 147 ms. |
| What identity is really competing with | **The denominator.** Every figure here is deciding-cost over compile-cost, and two plans went into shrinking the numerator. A precompiled header makes libuv's median unit compile 44% faster and its extraction only 34% faster, so the ratio goes **80% → 94%** and a straddling unit fails. Anything that makes compiling cheaper makes this case worse. The honest claim is **"worth running where compiling is expensive"** — measured rather than inferred, across seven optimisation levels, and it sharpens: extraction is flat to 1.2x while the compile moves 4.1x, but **`-O0` and `-O0 -g` cost 100% of a compile** on a median unit and `-flto` costs 86%. What makes a compile dear is optimisation and unit size, **not** debug information, and the debug build is the one developers spend the day in. |
| Why bigger units do not help | **On Windows they do not.** Parsing is 0.77–0.84 of a compile on units up to 111 KB, against 0.80–0.83 on 200-byte units, because **88–94% of a unit's parse is `windows.h`** and that does not scale with the unit. **On Linux they do** — parse/compile falls 0.72x → 0.21x from an 8 KB unit to a 75 KB one, because glibc's headers are a third of the size. The reason generalises; the conclusion was platform-bound. |
| Is the cost a Windows problem | **No.** Measured against glibc with a clang already on the machine: the AST is 3x smaller and the ratio does not improve, because the compile shrank too — 61 ms against 580 ms on the same unit. A full derivation is **253–384%** of a compile on Linux against 268.8% on Windows, and the JSON round trip is **79–86%** of it against 70–80%. **But the plugin route clears the bar at 49–62% of a compile on Linux** — gated over five repeats, clearing on all five — where it straddles at 76–80% on Windows. Marginal there, comfortable here. |
| A compiler of our own | **It builds libuv, and libuv's own test suite agrees with gcc's build of it.** All 35 units libuv's cmake lists for a Linux build compile, link into a `libuv.a`, and that archive runs libuv's suite at **426 passed, 57 failed, 1 timed out - the same three numbers gcc's build of the same 35 units gets on this machine, with no test failing under one library and passing under the other.** The 57 are this machine's floor and not a result: the test list declares every test on every platform, so the Windows and macOS ones fail identically under both and `tty` has no terminal in a non-interactive shell. gcc's build is run first every time for exactly that reason, from the same test objects with only the library swapped - which also makes every call into the library a gcc caller against a librarian callee, so the suite is the cross-ABI check carried out at library scale on 484 tests nobody chose. **Compiling every unit turned out to be a much weaker claim than it sounds, and the gap held three silent defects.** An array sized by its initialiser was never sized, so `static const char fmt[] = "%u.%u.%u.%u"` emitted ONE byte and `uv_inet_ntop` returned ENOSPC for every address - 191 of 484 tests, everything that formats, binds or connects. `__attribute__((packed))` was invisible, because glibc deletes every attribute unless `__GNUC__` or `__clang__` is defined, on the stated grounds that **"all of the ways we use this do fine if they are omitted"** - and that is false for `bits/epoll.h`, which packs `struct epoll_event`: 16 bytes with `data` at offset 8 where the KERNEL writes 12 with `data` at 4, so every epoll event was read shifted by four bytes. And the address of an external symbol used a RIP-relative `lea`, which cannot name something the dynamic linker owns. Only the third was loud. **Which unit carries a defect is now a measurement**: an archive of gcc's 35 objects with exactly one of librarian's swapped in, 35 times, named `linux.o` before any theory about what the assertion meant. The control suite is **363 of 363 cases** behaving identically to `cc`, compiled and run both ways, 46 of them added by this work and 40 of them the `cross` cases that are the only ones able to catch a wrong ABI. **44 of libuv's 62 units parse and all 44 compile**; 16 of the rest open another platform's headers, one reads a member only another backend has, and one needs the implicit-declaration rule C99 removed. The deliberate differences from `cc` are now written down in `cc/mod.rs` rather than left to be rediscovered: type qualifiers are dropped, `long double` is `double` so `max_align_t` is 8-aligned here against 16 there, the attributes that would change a type are refused by name rather than ignored, and `va_arg` of a struct is refused. [033](experiments/033-libuv-built-and-tested/RESULT.md) |
| What the key costs when the compiler is ours | **A walk over a tree the compile already built is 2.3–11.5% of a compile; a derivation that must DECIDE is 93–109% of one.** The first figure was published as 1.2–4.1% against a bar of 77% and both halves of that were wrong: it was measured against a debug binary, where a compile of `idna.c` takes 810–2465 ms against 151 ms in a release build, and it answers the narrower of the two questions. [038](experiments/038-wiring-the-own-parse-key/RESULT.md) found both by wiring the route into a build. What follows is the original row, with that correction standing over it. One process, one parse, two outputs: `librarian cc -c -o x.o --publish x.rows`. 030 measured a standalone extractor at **95–123%** because a second parse of the same source is 78–94% of a compile, and 031 got a clang plugin to **8–13%** after a two-hour 941 MB build of LLVM. Owning the compiler removes the second parse rather than optimising it. `D` is 30–147 ms and tracks **how much published surface the unit touches**, not how big the unit is. It had to be measured from inside the compiler: differencing two whole-compile wall times gave **−9.2% and +23.4% for the same work**, because the tree being compiled is behind WSL's 9p layer and `C` is mostly that I/O. |
| Does the key move when the object does | **Only after two harder mutations said no.** 032 mutates a header, recompiles every unit, and compares the object's sha256 against the key: a unit whose object moved and whose key did not would hand back an object built against a layout that no longer exists. Five plausible mutations — an unused declaration, a field added to `uv_buf_t`, an enum constant's value, a comment, a return type — reported **zero missed changes, and that was not evidence**. Two written to probe gaps visible in the code found **sixteen**: nine when a *called* function's parameter type changed, because the use set was seeded from each unit's own declarations and a call appears in no declaration; seven when a macro's body changed, because a macro is not a declaration at all. Both now report zero, with all sixteen in the correct column, 30 and 32 units still correctly left on the shelf, and **one extra wasted rebuild** as the entire price. |
| Does C++ pay the denominator in the front end | **No - and the plan's own kill criterion treats one question as two.** Plan 6 placed this item where it could end the native cost pursuit early: if a dear C++ compile is dear for front-end reasons, a parse pays for the dearness too and identity has no instance. Measured across six units from no templates to pure metaprogramming, under clang and g++, it **does not fire**. Template instantiation is not one kind of work. Instantiation **with bodies to emit** - an expression template, a container - is paid for by codegen: a parse is **13%** of that compile and clang's own front end is **7.1%** of it, the best case this project has measured in any language. Instantiation with **nothing to emit** - recursion over type lists, `constexpr` evaluation - is paid for by the front end at **99.6%**, and a parse pays all of it. The deciding property is not the language and not how many templates a unit has: the metaprogramming unit has **five times** the specialisations of the expression-template one and the opposite answer. Two independent instruments - a wall clock outside the compiler and clang's own `-ftime-report` inside it - agree on every cell above this machine's resolution, and neither would have been worth reporting alone: the first run of the harness timed **the cost of printing an error message** as a 32 ms compile, because `clang++` refuses `-std=c11`, and two back-to-back runs of the same cells differed by **8x** on inherited heat. [034](experiments/034-cpp-front-end/RESULT.md) |
| Where a build's compile time sits | **In a minority of its files, and it is worth 8 to 12 points - at optimisation only.** Every figure in Plans 4 and 5 is quoted on a median unit, which is not where a build's time is: half of libuv's optimised build time is in **10 of 35 units**. Weighted by time rather than by file the ratio goes **70.1% to 58.5%** on libuv and **76.3% to 68.3%** on a real C++ tree, both under the 77.1% bar - and **90.6% to 88.2%** on a debug build, which fails either way. The share of a build's time in units where a derivation is cheaper than the compile it avoids is **73.1% optimised and 19.7% debug**, so identity's case is the build a project ships and not the build a developer runs all day. What the favourable half rests on is also measured now rather than inferred from two units: extraction is nearly **constant per unit** - 40 to 57 ms whatever the size - so extraction per kilobyte falls **22-fold** from the smallest bucket to the largest. The ten dearest units in each tree are ordinary hand-written source, not one generated file. And C++ is genuinely dearer: **529 ms a unit against libuv's 74**, on units that are smaller. [035](experiments/035-where-the-time-is/RESULT.md) |
| Is the denominator reachable on Windows | **Not on a typical unit, at any optimisation level.** 029's seven levels re-run against the Windows SDK: `src/fs-poll.c` costs **81-93%** of its own compile to parse and clears the bar at **none** of them, where the same unit on Linux is 74-77%. The cause is visible in the two columns beside it - the parse is flat at 337-354 ms **and so is the compile**, 373-428 ms, because on Windows the compile is mostly the same `windows.h` parse the derivation pays for, so there is no denominator to move. The 109 KB unit does clear, 40-59% from `-O1`, where the compile moves 2.3x and the parse 1.2x. So **the platform decides the denominator, not the language**: Plan 6 went looking for a tree with a bigger one and the largest change available was the operating system. One 029 claim is now bounded to Linux - `-O0 -g` is not the worst row here, because debug information makes the compile dearer without making the parse dearer. [036](experiments/036-windows-denominator/RESULT.md) |
| What it costs on real C history, on Linux | **71.3% of rebuilds avoided, nothing missed, and 6.15x the wall time - worse than Windows.** The same 100 commits, the same harness parameterised by platform, the same two gates: identity rebuilt a subset of the timestamp rule's set on every commit and all **3361** units served from the shelf compiled to byte-identical objects. 362 rebuilds become **104** where **37** were needed, so the timestamp rule wastes 89.8% and identity 64.4%. And it is **dearer here than on Windows** - 6.15x wall and 7.33x processor against 4.53x and 4.89x - because the compile got **ten times cheaper** on this platform and the JSON round trip only three times cheaper. 027's finding in a third costume: anything that makes compiling cheaper makes this case worse. On the 11 commits that touch a shared header, **18 of 333** stale units actually moved an object - the timestamp rule wasting **94.6%** of them - and on **4 of the 11 no object moved at all**, so both rules worked for nothing. The bar on this platform is **74.8%** of a compile and the shipped route costs **387%**. [037](experiments/037-the-replay-on-linux/RESULT.md) |

| What a compile is actually made of, and what sharing it is worth | **A build of libuv runs 2.5-3.1x faster when one include is preprocessed once per build instead of once per unit, with every object byte-identical, every key unchanged and 032's eight mutations still clean.** Measured before it was built, which is why it is this cache and not the one 038 named: of a compile, **lexing is 26%, conditionals and macro expansion 58%**, the parse 11% and codegen **0.4%** - so a path-to-tokens cache was bounded at **27%** and a cache of a whole include's expansion at **86%**. 98.5% of the bytes a build reads are read again by another unit: **321 distinct files, opened 18,251 times.** Thirteen entries do all the work, because a hit on a big include replays its whole subtree. What makes it sound is that the state an include depends on is already recorded for the key - every macro it consulted, including the ones that were *not* defined, plus which files `#pragma once` had seen - and a replay happens only when every one still holds. **And it walks straight into 027's trap for the fifth time**: the walk that produces a key is unaffected, so dividing it by a compile three times cheaper takes 032's 2.3-11.5% to roughly 7-35%. [039](experiments/039-sharing-the-headers/RESULT.md) |

| Whether the machine is measured or only listed | **It was only listed, and the omission was the largest number in the project.** `assessments.rs` reported core counts, installed memory and a governor's name - every row a fact read out of a file - and `accelerator.* = unmeasured`. It now measures the cache hierarchy, memory copy bandwidth, and **what a stat and a 64 KB read cost in a named directory**: on this machine **1 µs and 4 µs on the local disk against 391 µs and 1937 µs on the mount the checkout lives on**, agreeing within 1% with an independent instrument, and classified **IMPOSED** - the hardware answers a stat in one microsecond, something in the way charges 391, and lifting it means moving the tree. Under WSL there is no `cpufreq` at all, so the module's two original examples of an imposed limit - a frequency ceiling and a governor - **cannot be read here**, and that is stated rather than guessed. One failing test then settled a rule worth more than the rows: **a cost reading must not be in a work identity.** Buckets are not stable either - under test-suite load a bandwidth reading crossed a bucket edge and the machine identity moved, which in a catalogue means every unit misses because the machine got busy - and the deeper reason is that **an identity is over what can change an output, not what can change a cost**: the same tree on both filesystems produces byte-identical objects nine times apart in wall time. [040](experiments/040-the-machine-measured/RESULT.md) |

| What it costs on real C++ history | **7.29x the wall time and 37.1% of rebuilds avoided - worse than C on both counts, on the tree Plan 6 went looking for.** 99 first-parent commits of re2, pinned to the last revision whose library needs no Abseil, through the same harness parameterised by fixture. Both gates hold: identity rebuilt a subset of the timestamp rule's set on every commit and all **2037** units served from the shelf compiled to byte-identical objects. 245 rebuilds become **154** where **79** were needed, so the timestamp rule wastes 67.8% and identity 48.7%. **A derivation here is relatively CHEAPER than on libuv - 227% of a compile against 387% - and the replay is dearer anyway**, because re2's median unit compiles in **11 ms** against the 529 ms a unit 035 measured on a real C++ tree, and 50 of 99 commits have nothing stale at all. **027's trap, a sixth time**: the plan wanted C++ for a bigger denominator and got a tree whose compiles are tiny. And before any of that, the route **could not key a single unit of C++**: a file-header comment and 22 implicit using-shadows are top-level nodes with no name, and the walk refused every unit over each in turn - the second one against a rule `interface.rs` had stated since 015 and never asked at its own top level. [041](experiments/041-a-cpp-tree-replayed/RESULT.md) |

| Whether a toolchain that already publishes an interface can simply be read | **Yes, and it found a hole in our own normalisation.** Swift emits a `.swiftinterface` — its public surface, in text, bodies stripped — and `librarian swift-module` keys a module on it. 003's five Collection variants reproduce through the product: a comment, a body change and a new private member leave the surface **identical**, a new public method moves it, and asking twice about an unchanged module runs **no compiler at all**. The hole: 6.4.1 writes its version into a FOURTH header line that nothing was lifting, so a compiler upgrade would still have moved every module's surface — which is exactly what [002](experiments/002-replay-circleai-core/REPLAY.md) measured as 0% on the .NET side before SourceLink was stripped. Found by emitting a real interface instead of trusting the one quoted in the earlier result. And 003's harness never checked the compiler's exit status, so a variant that did not compile read a stale artifact and passed; this one refuses with the compiler's own error. [044](experiments/044-swift-interface-in-the-product/RESULT.md) |

| Whether every toolchain in the range is reproducible enough to key on | **Gate 1 now passes for ten of ten languages**, where it passed for four. One harness, six new languages, two arms each - as it ships, and with whatever had to be turned off, named. **Java and Kotlin reproduce with nothing turned off**; Rust needs `-C link-arg=/DEBUG:NONE` and its 16 differing bytes are the `RSDS` PDB GUID, which is [008](experiments/008-c-determinism/RESULT.md)'s COFF clock in another costume; Go moves **164,806 bytes** until given `-trimpath`. And **Python's default is this project's whole argument in four bytes**: a `.pyc` is invalidated by comparing a clock reading, the four that differ sit at offset 10 and are the source's mtime, and the fix shipped in the standard library in 2017 is to hash the content instead. Two defects in the harness were mine - outputs named differently, so the linker wrote different debug names into them, and a failing arm that PASSED because nothing touched the source's mtime and the gate never reached its own case. [043](experiments/043-determinism-six-languages/RESULT.md) |

| Whether the cheaper extraction route runs on both platforms | **It does, it is in `src/`, and item 9's 610 MB download was four headers.** 026's libclang extractor - measured at parity with the JSON scheme on precision, 31 of 34 patterns against 30 with the same 0 missed - had only ever run on Linux. This machine already had a complete `libclang.dll` (**96 MB**, clang 21.1.6) inside the Swift toolchain this project already uses; what it was missing was **4 of libclang's 13 public headers, 27 KB**, every one of them included by `Index.h`. The port cost two POSIX functions - `strdup`, and `open_memstream`, which has no Windows equivalent at all - and found one defect: **`clang_Cursor_Evaluate` aborts on a string literal that is not one byte per character**, which `windows.h` is full of and POSIX headers have none of. A release libclang would not have aborted; it reads a UTF-16 buffer as bytes, and a key would have been built out of it on Windows only. Where the abort is was **measured, not assumed**: the first guard went on the function the assertion text names and it aborted again. The route ships **beside** the JSON one as `--derive libclang`, because a route is part of the key - `unit.scheme`, `unit.rules` and its own fingerprint index - so Plan 6's reason for deferring it (it invalidates every catalogue entry) stopped being true when the own-parse route established the per-route rules string. [042](experiments/042-the-libclang-scheme-on-windows/RESULT.md) |

The [kill criteria](docs/CONCEPT.md#kill-criteria) were written before any code
so that they could not be renegotiated afterwards. Three now have answers and
**one of the four fires**:

- **Content identity catches almost nothing — does not fire.** 28% of dependent
  rebuilds avoided across real history, never worse than the timestamp rule.
- **Interface extraction for native code does not fire.** What dependents can
  see is separable from what they cannot, for C, with confidence.
- **The bookkeeping costs more than it saves — FIRES, for C on real history.**
  Recognition is excellent: 73.1% of unit rebuilds avoided over 99 commits of
  libuv, identity wasting 34.7% of its rebuilds against the timestamp rule's
  82.4%, nothing missed. It still costs **4.53x the wall time and 4.89x the
  processor time**, because a derivation is a parse plus 83 MB of AST JSON.
  **Precision is not the problem and cannot be the fix** — even a perfect
  recogniser needs a derivation cheaper than a compile, and one costs 4.3 of
  them. Break-even needs **5.6x**. It does not fire for C#.
  **That reason is now gone, and the criterion is unresolved rather than
  fired.** The 4.53x was a parse plus 83 MB of AST JSON because the compiler
  belonged to somebody else; with a compiler of our own
  [032](experiments/032-key-from-our-own-parse/RESULT.md) measures a derivation
  at **1.2–4.1% of a compile** — 36x cheaper than break-even needs — because
  there is no second parse and no JSON. **That figure is now corrected by
  wiring it in**: it is the marginal cost of a WALK over a tree a compile had
  already built, and a derivation that decides whether to compile pays for a
  parse — **93-109% of our own compile**, because our compiler has almost no
  back end in cost terms, or 67-261% of clang's depending on unit size. The
  route is in `src/` behind a warning, and it is not correct yet: the published
  key covered the surface a unit uses and not the unit's own code, and a
  `static inline` function in a header carries its body into every includer.
  **All three are fixed and both gates pass** — 233 units served from the shelf
  byte-identical over 8 commits — and the third fix was in the compiler rather
  than the key: it emitted every unused `static` in every header, so no
  identity over *what a unit uses* could be precise enough. That was
  **110,320 bytes** of dead code in `libuv.a`, and libuv's suite is unchanged
  at 426/57/1 on both sides without it.
  [038](experiments/038-wiring-the-own-parse-key/RESULT.md) is the wiring, the
  three defects, and what is left: **81-105% of a derivation is headers every
  other unit in the same build has already parsed.**
  [Plan 4's verdict](docs/VERDICT-4.md) is the FAIL with the measurement
  attached.
  **A second replay has now run, on Linux, and it does not settle that
  question either** — because it measured the route the product ships rather
  than the one above. [037](experiments/037-the-replay-on-linux/RESULT.md):
  **71.3% avoided, both byte gates passing, 6.15x the wall time** — dearer than
  Windows, because the compile got ten times cheaper on this platform and the
  JSON round trip only three times cheaper, which is
  [027](experiments/027-precompiled-header/RESULT.md)'s denominator in a third
  costume.
  **The own-parse route has now replayed the same 100 commits, and the
  criterion fires again on a measurement rather than on an estimate:
  2.18x the wall time.** 362 rebuilds become **164** where 37 were needed -
  54.7% avoided, against the JSON route's 71.3% - and both gates pass over the
  full range, with all **3301** units served from the shelf byte-identical. It
  is **2.8x cheaper than the shipped route and it rebuilds 58 more units**, and
  both halves have one cause: this key hashes the unit's own bytes, so a comment
  in a `.c` file moves it. Cruder, and sound, which comes first. On the 60
  commits with nothing stale identity **loses by 492 ms** - 12 ms to ask against
  ninja's 3.6 ms to decide the same thing - and that is 016's majority of
  history.
  **And the cheap configuration - our compiler making the object and the key out
  of one parse, with the shelf on - avoids NOTHING: 362 rebuilds against the
  timestamp rule's 362.** Not a defect: that policy never spends a parse on a
  question, which is why its key is cheap, so a unit is recognised only when the
  cheap fingerprint hits - and the fingerprint misses exactly when a header
  moved, which is exactly when the timestamp rule rebuilds. Both gates still
  pass, with all **3103** served units byte-identical against *our own*
  compiler. **So the saving and the cheapness are the same resource spent
  twice**: a walk that falls out of compiling costs 2.3-11.5% and can avoid
  nothing, and a derivation that decides costs 93-109% and avoids 54.7%.
  [037](experiments/037-the-replay-on-linux/RESULT.md) carries all three arms.
  [Plan 6's verdict](docs/VERDICT-6.md) is where the route was set out.

**And one measurement bounds the small ones: this machine's own repeatability.**
[025](experiments/025-machine-resolution/RESULT.md) ran a single unchanging
workload and found the floor is **not a constant** — 20.7% in the morning,
**129.2%** the same evening, same harness and parallelism, the median moving
1471 → 3990 ms. The figures the conclusions rest on are ratios of totals summed
over 99 and 24 commits, which average that noise down and are not bounded by it;
**014's entire loss column is**, at 7–35% on single builds, with one row
changing sign across three runs.

So the piece everyone said was impossible is the piece that works, and the
boring part — paying for it — is where this fails. On real native history that
is now measured rather than open: recognition is right about three units in four
that the timestamp rule rebuilds for nothing, and asking costs four and a half
times what it saves.

**And the 5.6x is sitting in plain view.** The project's own declarations are
**10.46% of its unit's AST** — 903 of 11,025, where `winnt.h` alone is bigger
than every libuv header put together. Ninety percent of what each derivation
serialises, pipes and reads back is the Windows SDK, which the key already
declines to cover.

[Plan 5](docs/PLAN-5.md) is the one inequality that is left. Its first item is
answered — **no** — and item E is **started**: the clang plugin cannot work with
the toolchain available (0 exported symbols, and a plugin built against it
corrupts the heap), but the route is open without one. A standalone extractor on
libclang's C API — 17 KB, no install — agrees with the JSON pipeline on **748
project declarations exactly**. Its cost was first published as 46–91% of a
compile on a median unit and **that was the wrong binary**: it measured a tool
that parses and counts, not one that produces a key.
[030](experiments/030-publish-cost/RESULT.md) measures the real derivation at
**95–123%**, with the **parse alone at 78–94%** — so the standalone route is
closed by a second parse it cannot avoid, whatever this project does to its own
code. What a plugin would pay instead is **9–34%**, once `publish.c`'s linear
string sets were replaced with a hash index at byte-identical output; before
that it was 95% and would have failed too. Sharing a header's surface across the units that
read it removes 4% of a derivation, because a unit's own declarations and its
use-set come from its own AST and neither is shareable. The 32-dumps-for-one-
header arithmetic was right and was never the cost.

**The cost is a JSON round trip: 70–80% of a derivation is writing an AST out
and reading it back.** Which inverts the plan's ordering. Its three unblocked
items cannot reach the bar even combined; the clang plugin, deferred through
three plans on an environment decision, is the necessary one, and only the
plugin together with a precompiled header has room — 18% of a compile against a
bar of 77%.

**And it is not a Windows problem.** Against glibc the AST is three times
smaller and the ratio does not improve, because the compile shrinks too — a full
derivation is 300.6% of a compile there against 268.8% here, and the JSON round
trip is *more* dominant, at 86%. What **does** change is the plugin's margin:
**43% of a compile on Linux against 76–80% on Windows**, so the route that is a
coin flip on one platform clears the bar comfortably on the other.

Private while the concept settles. MIT licensed, so it can be opened without
relicensing when it is ready.

## Documents

- [Concept](docs/CONCEPT.md) — the principles, and what does and does not exist today
- [Architecture](docs/ARCHITECTURE.md) — the modules and the contracts between them
- [Languages](docs/LANGUAGES.md) — the range, and why these ten
- [Assessments](docs/ASSESSMENTS.md) — honest limits versus imposed ones
- [Benchmarking](docs/BENCHMARKING.md) — the gates that keep the numbers honest
- [On-device compilation](docs/ON-DEVICE.md) — the manufacturing thesis
- [Plan 1](docs/PLAN.md) — the first work, as a dependency graph. Complete.
- [Plan 2](docs/PLAN-2.md) — the three untested kill criteria, native interface
  extraction first. Complete.
- [Plan 2's verdict](docs/VERDICT-2.md) — PASS on native interface extraction;
  the bookkeeping criterion fires for C on a cold build. Its C++ section was
  reasoning, and [015](experiments/015-cpp/RESULT.md) has since measured it.
- [Plan 3](docs/PLAN-3.md) — the cold build: deriving keys where nobody is
  waiting, and whether any of it survives a parallel build. Complete except for
  two items blocked on a decision.
- [Plan 3's verdict](docs/VERDICT-3.md) — all three stopping criteria pass; the
  exit condition is half met, because no real C tree has been replayed. The
  common cases are 4–6x cheaper and a shared-header edit is 25% worse.
- [Plan 4](docs/PLAN-4.md) — a real tree, because Plan 3's exit condition was
  half met. libuv is the fixture, the loss case turns out to be common, 1,753
  commits of it build under one 2026 toolchain, and the replay measured says
  identity is precise and four and a half times too dear. Complete.
- [Plan 4's verdict](docs/VERDICT-4.md) — **FAIL on cost for C on real native
  history**, the first kill criterion to fire. The recognition holds and
  improves; a derivation has to get 5.6x cheaper, and 90% of what one moves is
  an AST the key never reads.
- [Plan 5's verdict](docs/VERDICT-5.md) — **a FAIL, and the question was the
  wrong shape.** No assumable route brings a derivation under a compile; two of
  four criteria fire. The denominator is the finding: anything that makes
  compiling cheaper makes this case worse, so the claim narrows to **"worth
  running where compiling is expensive"** — now measured across seven
  optimisation levels, which holds it and adds that a debug build is identity's
  worst case.
- [Plan 5](docs/PLAN-5.md) — one subject: can a derivation cost less than a
  compile? Two items are answered. Sharing a header's surface removes 4%, and
  the cost problem is not a Windows artefact — but the clang plugin, which
  straddles the bar on Windows, clears it comfortably on Linux.
- [Plan 6](docs/PLAN-6.md) — the other side of the inequality. Plan 5 could not
  move `D`, so this one goes looking for a tree where `C` is large — starting
  from the measurement that a tree fourteen times larger than libuv has
  **smaller** units, so every figure so far may have been quoted on the wrong
  summary statistic. **Partly overtaken before it started:**
  [031](experiments/031-clang-plugin/RESULT.md) moved `D` after all, by building
  the toolchain Plan 5 recorded as unassumable, so the next measurement is a
  replay rather than a fixture hunt. Complete.
- [Plan 6's verdict](docs/VERDICT-6.md) — **the denominator is reachable and
  the route in `src/` cannot reach it.** All seven items are measured: the
  fixture is libuv **on Linux**, because the only C++ candidate on this machine
  has one commit; `AnyPS5` was also the worse fixture. Three of the four
  criteria do not fire and the fourth fires only for the debug build. The
  replay avoids **71.3%** of rebuilds with both byte gates passing and costs
  **6.15x** — worse than Windows' 4.53x, because the compile got ten times
  cheaper here and the JSON round trip only three. Two routes clear the 74.8%
  bar and **neither is in `src/`**, so what remains is an architecture decision
  rather than a measurement.
- [What version 1 is](docs/VERSION-1.md) - the catalogue, the C and C# routes, and **the cost printed on every build**. It does not claim to be faster for C, because on real C history it is not. Version 2 is one thing: the inequality cleared for C on a real tree with both gates passing
- [Toolchains](docs/TOOLCHAINS.md) — where all ten live on this machine
- [Decisions](docs/DECISIONS.md) — what has been decided, and when
- [Open questions](docs/OPEN-QUESTIONS.md) — what has not
- [Gaps](docs/GAPS.md) — what stops this being a better compiler: **61 of them**, every line marked measured or read. Seven of the ten front ends could not read a real file of their own language at all, and six of those seven now get past line 1; every `-O`, `-g`, `-W` and `-fsanitize` flag is accepted and ignored; there is one target, no assembler of our own, and no program can be built from more than one translation unit. **Six rows are not refusals** — a C++ default member initialiser is ignored, destructors run in declaration order, a reference member is never bound, a global constructor never runs, the C comma operator does not yield a variable, and two C# programs compile and throw — which is principle 7's asymmetry one layer down, since a refusal costs a workaround and a wrong answer ships. Every line is a question a command puts: `librarian gaps` is the register, `bash tools/gaps.sh` is the answers, and that suite is red by the number still open. **The suite is audited too:** on 2026-11-29 eleven probes were closing on something a wrong answer satisfies — one of them on *parsing* where the row is about generating code — and tightening them is what found both new defects. **And on 2026-12-01 every row became a failing `cargo test`:** `src/missing/` asks all 61 in process, because a suite whose tests are written beside the code they cover can only confirm what exists — `cargo test` read 858 passed over all of the above. **And the first two rows then closed:** six of the ten front ends had no assignment statement, `n = 3 + 4`, and neither lowered form had a loop — the first being what a loop needs underneath it. All ten take both now, each program compiled **and run** for `librarian 7`: the stack form gained an `Op::While` that **holds its condition**, because a condition computed once outside the loop tests a value the body cannot change and the program spins; the register form needed no new instruction at all and instead a check that stops refusing a backwards jump — which cannot step over a write, only run a stretch again — and starts refusing a jump into the middle of a loop, which is what makes that argument hold rather than assume; and the three bytecode encoders each needed their own machine's way back, CPython a separate opcode carrying a positive distance, the JVM and Ark a signed offset they already had. **And on 2026-12-03 six front ends gained the character their own language writes everywhere** — Rust's `#[allow(...)]`, Java's `@SuppressWarnings`, Go's `n := 3 + 4`, Kotlin's `val n: Int`, ArkTS's `let n: number`, Python's trailing backslash — with the attributes and annotations **split rather than swallowed**: the ones that only change diagnostics are read, because this compiler emits none, and every one that changes the program is refused by name. **No row closed, and the failure count did not move.** Those rows ask for a real file read *whole*; the sigil was the first thing in the way, so clearing it moves the refusal — Rust now stops on `>`, Python on `\u` — and six tests that went green for a day were asking the sigil where their rows ask the file. They ask both now. **And the same day a third row closed:** both lowered forms had only six arithmetic operations and two comparisons — no ordering comparison, no bitwise operation, no shift, no logical and. All ten languages now compile **and run** a program built from `<`, `&&`, `&`, `|`, `<<` and `!=` for `librarian 7`. Four new operations per form and no more, because `!=` is a comparison with `== 0` over it rather than a fifth; and `&&` is where the two forms genuinely part — short-circuiting is control flow, so the stack form gained a structured `Op::AndAlso` holding its right side, while the register form gained nothing and its three front ends write jumps, with the destination set **before** the first one so the check that refuses a register written only on a skippable path still holds. Seven front ends, seven different precedence ladders and no two alike: Go has five binary levels, Swift puts `<<` above multiplication, Kotlin has no bitwise operators at all and reads `and`/`or`/`shl` as infix functions, Java's `&` is looser than `==` where Rust's is tighter, and Rust's `if` is an expression. `||` is still refused, by name, in all seven. The suite reads 952 asked, 890 passed, 62 failed — 57 open gaps and five rows wanting an assembler Windows has not got — and the tests that reported all three closed gaps are the tests that hold them closed

## Experiments

Every number in this repository comes from one of these, and each one says what
it does not show.

| | |
| --- | --- |
| [001](experiments/001-interface-stability/RESULT.md) | Which changes leave a C# interface byte-identical |
| [002](experiments/002-replay-circleai-core/REPLAY.md) | 30 real commits replayed: 16 of 29 left it identical |
| [003](experiments/003-swift-interface-stability/RESULT.md) | The same for Swift — and a **false PASS**, corrected by 005 |
| [004](experiments/004-recognition/RESULT.md) | The catalogue recognising work end to end |
| [005](experiments/005-swift-determinism/RESULT.md) | Swift's determinism gate, and what 003 got wrong |
| [006](experiments/006-propagation/RESULT.md) | Does a rebuild stop at the interface boundary? Six of nine |
| [007](experiments/007-variance/RESULT.md) | Gate 2, principle 9, and a 100x defect in our own code |
| [008](experiments/008-c-determinism/RESULT.md) | C's determinism gate, and what a header change really costs |
| [009](experiments/009-translation-unit-identity/RESULT.md) | Two answers to what a C unit reads; neither reaches the case that costs |
| [010](experiments/010-native-interface-extraction/RESULT.md) | Interface extraction for C: it works, and it costs more than it saves |
| [011](experiments/011-when-to-derive/RESULT.md) | Fixing that cost — and finding the cause I had named was 11% of it |
| [012](experiments/012-real-history-with-dependents/RESULT.md) | Real history over a project graph: 28% of dependent rebuilds avoided |
| [013](experiments/013-concurrency/RESULT.md) | Parallel builds: the ratios hold, and the measurement was harder than the result |
| [014](experiments/014-deferred-derivation/RESULT.md) | A cold build at parity, the common edits 4–6x cheaper — and two defects in how this project measures |
| [015](experiments/015-cpp/RESULT.md) | C++: the mechanism transfers, after refusing to key it at all until four defects were fixed |
| [016](experiments/016-libuv-fan-in/RESULT.md) | A real tree's shared headers: edited on 35–46% of relevant commits, so the loss case is common |
| [017](experiments/017-parse-against-compile/RESULT.md) | Real unit sizes do not amortise the parse, because 88–94% of it is `windows.h` |
| [018](experiments/018-commit-range/RESULT.md) | 1,753 commits of real C history build under one 2026 toolchain — and a harness defect that confirmed what was expected |
| [019](experiments/019-libuv-replay/RESULT.md) | Real C history replayed: 60.4% of unit rebuilds avoided, no change missed, and 47% of the wall time spent on commits that avoided nothing |
| [020](experiments/020-replay-measured/RESULT.md) | Both rules run over 99 commits: identity is 3x as precise, costs 4.5x, and a 43% bias in our own favour found in the harness |
| [021](experiments/021-derivation-phases/RESULT.md) | Where a derivation's time goes: a JSON round trip is 70–80% of it, so the plan's own first item removes 4% |
| [022](experiments/022-linux-derivation/RESULT.md) | The same question against glibc: the FAIL is not a Windows result, but the plugin route clears the bar on Linux |
| [023](experiments/023-linux-determinism/RESULT.md) | C's determinism gate on Linux: PASS with no flag, and a positive control that is the only reason the PASS means anything |
| [024](experiments/024-linux-precision/RESULT.md) | 010's precision question against glibc: identical to the unit, and the caveat is bigger than the result |
| [025](experiments/025-machine-resolution/RESULT.md) | What this machine can resolve: not a constant — 21% to 129% in a day — and a parallelism hypothesis raised and withdrawn in one experiment |
| [026](experiments/026-native-extractor/RESULT.md) | The plugin is closed on this toolchain; the route is open without one, and straddles the bar on a typical unit |
| [027](experiments/027-precompiled-header/RESULT.md) | A precompiled header makes the ratio **worse** on a typical unit — and identity competes with the denominator |
| [028](experiments/028-discard-unread/RESULT.md) | Discarding the unread JSON is capped at 34% of the read-back, and four route predictions are now 0 for 4 |
| [029](experiments/029-the-denominator/RESULT.md) | The narrowed claim measured against the denominator: it holds, and `-O0`, the debug build and `-flto` all fail on a median unit |
| [030](experiments/030-publish-cost/RESULT.md) | The derivation, not the parse: 026's 39–88% was the wrong binary, a standalone tool cannot clear the bar — and the container fix is what makes a plugin worth building |
| [031](experiments/031-clang-plugin/RESULT.md) | The plugin, built and measured: **8–13% of a compile**, the object byte-identical, 0 missed changes — and a third rendering catches 026 publishing keys that carry source positions |
| [032](experiments/032-key-from-our-own-parse/RESULT.md) | The key from the compiler's own parse: **1.2–4.1% of a compile** against a bar of 77%, and two mutations written to probe gaps found sixteen missed changes where five plausible ones found none |
| [033](experiments/033-libuv-built-and-tested/RESULT.md) | The compiler builds libuv and libuv's own suite agrees with gcc's build — after three silent defects, one of them a glibc comment that is false |
| [034](experiments/034-cpp-front-end/RESULT.md) | C++'s dearness is **codegen** dearness, not front-end dearness: a parse is **7-13%** of a deep expression-template compile and **99.6%** of a metaprogramming one, so Plan 6's first kill criterion does not fire |
| [035](experiments/035-where-the-time-is/RESULT.md) | Where a build's time actually sits: time-weighting beats file-weighting by 8-12 points, **73.1%** of an optimised build's time is in units that clear the bar and **19.7%** of a debug build's, and extraction per kilobyte falls 22-fold across the distribution |
| [036](experiments/036-windows-denominator/RESULT.md) | 029 on Windows: the **median unit fails at every optimisation level**, 81-93%, because the compile is dominated by the same header parse a derivation pays for - the platform decides the denominator, not the language |
| [038](experiments/038-wiring-the-own-parse-key/RESULT.md) | The own-parse key wired into the build. Three defects, and the third was not in the key: **the key cannot be more precise than the compiler's dead-code elimination**, and ours emitted every unused `static` in every header — 110,320 bytes of it. Both gates pass now, and **032's 1.2-4.1% is a marginal walk measured on a debug binary**: 2.3-11.5% of a release compile, where a deciding derivation is 93-109% of one |
| [037](experiments/037-the-replay-on-linux/RESULT.md) | The replay on Linux: **71.3% of rebuilds avoided, both byte gates passing, and 6.15x the wall time** - worse than Windows' 4.53x, because the compile got ten times cheaper and the JSON round trip only three. **94.6%** of what a shared-header commit rebuilds is unnecessary. **The own-parse route over the same 100 commits: 54.7% avoided at 2.18x, both gates passing, 3301 units byte-identical** |
| [041](experiments/041-a-cpp-tree-replayed/RESULT.md) | The replay over a C++ tree with real history - 99 commits of re2, pinned before its Abseil dependency. **37.1% avoided at 7.29x the wall time**, both gates passing over 2037 served units, and **worse than C on both counts** because re2's median unit compiles in 11 ms. It also found two shapes that refused every unit of C++ - an unattached comment and an implicit using-shadow - and the method lesson: **enumerate the class of defect before re-running the measurement**, which turned one run per shape into one survey |
| [045](experiments/045-declared-interfaces/RESULT.md) | The declared-interface route generalised — one `Route` per language rather than one module per language — plus Java through `javap` and ArkTS through its `.d.ets`, and the scanner's answer in the same table. **0 wasted of 4 for Swift and Java, 1 for ArkTS, 2 for the scanner in all three**, which is rung 5's word *better* measured rather than asserted. Re-run through ArkTS's own compiler once the SDK I had written off turned out to be on the disk: same verdicts, different digests. Four harness defects were mine: a `.bin` shim that cannot be exec'd, `tsc` refusing ArkTS's own extension, a patch script with a backslash in a heredoc — twice, against this project's own written note — and a name reader that took Java's return type for its declaration |
| [044](experiments/044-swift-interface-in-the-product/RESULT.md) | Rung 5 for Swift: the module interface its own compiler emits, consumed by `src/` rather than by a shell script. Reproduces 003's table through the product, adds the exit-status check 003 lacked, and lifts a third header line that was putting the compiler's version back into the content |
| [043](experiments/043-determinism-six-languages/RESULT.md) | Gate 1 for the six languages that had no gate: Java, Kotlin, Rust, Python, Go and ArkTS. **Ten of ten pass now.** One harness rather than six, which is 024's rule, and each language's condition is named rather than left in the experiment that found it. ArkTS's arm was a TypeScript stand-in and is now the OpenHarmony SDK's own compiler on a real `.ets` pair: it passes with nothing turned off, which only Java and Kotlin otherwise do |
| [042](experiments/042-the-libclang-scheme-on-windows/RESULT.md) | The libclang extraction route on Windows and in `src/`. **No download: the toolchain already had a 96 MB `libclang.dll` and was missing 27 KB of headers.** It found `clang_Cursor_Evaluate` aborting on a wide string literal - a crash on an asserts build, a UTF-16 buffer read as bytes on a release one - and 026's own precision and consistency gates re-run unchanged over the ported renderer: **31 caught, 3 wasted, 0 missed, 963 of 963 names consistent** |
| [040](experiments/040-the-machine-measured/RESULT.md) | The machine measured rather than listed: the cache hierarchy, memory bandwidth, and **a stat at 1 µs on the local disk against 391 µs on the mount the checkout lives on** - 391x, agreeing within 1% with an independent instrument, and classified **imposed**, because the hardware answers in one microsecond and something in the way charges for the rest. It also settled a rule: **a cost reading never goes into a work identity**, since the same tree on both filesystems produces byte-identical objects |
| [039](experiments/039-sharing-the-headers/RESULT.md) | One include, preprocessed once per build instead of once per unit: **a build of libuv runs 2.5-3.1x faster with every object byte-identical and every key unchanged**. Measured first, which is why it is this cache and not 038's: **lexing is 26% of a compile and macro expansion 58%**, so a path-to-tokens cache was worth 27% and this one 86%. And the control that corrected everything else - the same unit is **893 ms on a 9p mount against 100 ms on the local disk**, four fifths of it `is_file` calls searching the include path |

## Licence

MIT. See [LICENSE](LICENSE).
