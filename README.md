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
- [Gaps](docs/GAPS.md) — what stops this being a better compiler: **64 of them**, every line marked measured or read. Seven of the ten front ends could not read a real file of their own language at all, and six of those seven now get past line 1; `-O2` and `-fsanitize=address` are not accepted and ignored any more either, nor are `-g` and `-W` — G-16, G-38, G-36 and G-37 closed, and every other `-fsanitize=` is now refused by name; there are **two targets** - a second code generator for AArch64 over the identical tree out of the identical parser, G-33 - and **three object formats**, ELF, COFF and Mach-O, G-43. **Six rows are not refusals** — a C++ default member initialiser is ignored, destructors run in declaration order, a reference member is never bound, a global constructor never runs, the C comma operator does not yield a variable, and two C# programs compile and throw — which is principle 7's asymmetry one layer down, since a refusal costs a workaround and a wrong answer ships. Every line is a question a command puts: `librarian gaps` is the register, `bash tools/gaps.sh` is the answers, and that suite is red by the number still open. **The suite is audited too:** on 2026-11-29 eleven probes were closing on something a wrong answer satisfies — one of them on *parsing* where the row is about generating code — and tightening them is what found both new defects. **And on 2026-12-01 every row became a failing `cargo test`:** `src/missing/` asks all 61 in process, because a suite whose tests are written beside the code they cover can only confirm what exists — `cargo test` read 858 passed over all of the above. **And the first two rows then closed:** six of the ten front ends had no assignment statement, `n = 3 + 4`, and neither lowered form had a loop — the first being what a loop needs underneath it. All ten take both now, each program compiled **and run** for `librarian 7`: the stack form gained an `Op::While` that **holds its condition**, because a condition computed once outside the loop tests a value the body cannot change and the program spins; the register form needed no new instruction at all and instead a check that stops refusing a backwards jump — which cannot step over a write, only run a stretch again — and starts refusing a jump into the middle of a loop, which is what makes that argument hold rather than assume; and the three bytecode encoders each needed their own machine's way back, CPython a separate opcode carrying a positive distance, the JVM and Ark a signed offset they already had. **And on 2026-12-03 six front ends gained the character their own language writes everywhere** — Rust's `#[allow(...)]`, Java's `@SuppressWarnings`, Go's `n := 3 + 4`, Kotlin's `val n: Int`, ArkTS's `let n: number`, Python's trailing backslash — with the attributes and annotations **split rather than swallowed**: the ones that only change diagnostics are read, because this compiler emits none, and every one that changes the program is refused by name. **No row closed, and the failure count did not move.** Those rows ask for a real file read *whole*; the sigil was the first thing in the way, so clearing it moves the refusal — Rust now stops on `>`, Python on `\u` — and six tests that went green for a day were asking the sigil where their rows ask the file. They ask both now. **And the same day a third row closed:** both lowered forms had only six arithmetic operations and two comparisons — no ordering comparison, no bitwise operation, no shift, no logical and. All ten languages now compile **and run** a program built from `<`, `&&`, `&`, `|`, `<<` and `!=` for `librarian 7`. Four new operations per form and no more, because `!=` is a comparison with `== 0` over it rather than a fifth; and `&&` is where the two forms genuinely part — short-circuiting is control flow, so the stack form gained a structured `Op::AndAlso` holding its right side, while the register form gained nothing and its three front ends write jumps, with the destination set **before** the first one so the check that refuses a register written only on a skippable path still holds. Seven front ends, seven different precedence ladders and no two alike: Go has five binary levels, Swift puts `<<` above multiplication, Kotlin has no bitwise operators at all and reads `and`/`or`/`shl` as infix functions, Java's `&` is looser than `==` where Rust's is tighter, and Rust's `if` is an expression. `||` is still refused, by name, in all seven. **And on 2026-12-04 nine more rows closed, in two batches.** First the six that were not refusals: a C++ default member initialiser is honoured, destructors run in declaration order (one `reverse()` removed twice — a double reversal that cancelled), a reference member is bound, a global object's constructor runs (nothing in this tree had ever written an `.init_array`), a C# object initialiser and a struct field store work, and the C comma operator yields a variable's value rather than its address — that last one the only operand site of 46 that was not calling `rvalue`. None of the six was hard; every one had been shipping a wrong answer, and five were found by comparing against g++, gcc or the real .NET runtime rather than against anybody's expectation. Then five refusals and four principles rows. **Dependency output** — `-M`, `-MM`, `-MD`, `-MMD`, `-MF`, `-MT` — where the facts were always there and the format was not, and the thing that made the first version worse than no rule at all was the host's own separator: a backslash is `make`'s escape, so a path joined with one was read under a name no file carries, which no tool reports. **Surviving a deep file**: 180 nested parentheses used to end the process with `thread 'main' has overflowed its stack` and nothing else; the work now runs on 64 MiB of its own and refuses past 1,000 levels by name, on all three front ends that read real source — C++ and C# had the same defect ten times further out, dying silently at 20,000. **Every error in one compile** rather than the first, with the count matching gcc on both files it was asked about. **A long branch** encoding on the JVM (`ifne +8; goto_w far`, because there is no `ifeq_w` and never was) and on CPython (three `EXTENDED_ARG`), both run — and still open on Ark, where all 256 single-byte opcodes were swept against `ark_disasm` and none reads as a five-byte `jmp`, so ±32 KiB is the machine's limit and the route is a trampoline, not an opcode. And four of the nine principles rows: **a cost model** that separates a fixed cost from a per-byte one and reports its own error (-4% and -7% on units it had not calibrated on, after one discarded compile dropped the fixed term from 11,428 µs to 1,200); **a plan over the work**, where the engine had existed since 040 and nothing could ask it; **a position query**, which is the path the architecture calls primary; and **what a compile costs in memory**, 5,864 KiB against a control's 41,236 — a figure that also showed why the other two report none of their own, since a process that measures the machine first has a peak of 530,264 KiB that cannot be taken back. **And on the evening of 2026-12-04, four more rows closed and one narrowed.** **Warnings**: `-Wall -Wextra` gives both the warnings the control gives, at the same lines and columns and in the same order, and still gives neither of the two it declines — and that was the work, because gcc 13.3 says nothing at all about `if (x += 2)` or `if ((x = 2))`, the AST cannot tell those from `if (x = 2)` (the compound form desugars to the same node; parentheses leave no node behind), so the fact is recorded as the `=` is read and cleared by `primary` when it reads a parenthesised expression. **More than one translation unit**: both routes a Makefile uses now build *and run* a two-unit program, because a command line with several inputs became a caller of the one-unit path rather than a branch inside it — so `cc m.c a.c -o p` and `cc -c` each then `cc m.o a.o -o p` end in the same link of the same objects, which is what makes the first one correct. That also **narrowed G-41**: a library named as a path now links and runs, a real `ar` archive and a real `-shared` object both measured, leaving that row open on three flags that are each real work rather than a pass-through. **C#'s `event`**, in both the forms C# writes it, with no new member shape — the field form *is* a delegate field, which is what the C# compiler itself generates, and the accessor form *is* `add_E`/`remove_E` taking a `value` parameter; the real 142-line file the row was measured on now reads whole, and the only thing refusing it is a type the compiler does not know, which is G-11. And **two probes that were passing on too little** were tightened: G-25's closed on a run whose own output said `separated=false` — one calibration point cannot tell a fixed cost from a per-byte one — so it brings its own three units now and asks for the model's error on the one it did not calibrate on; and fixing it found that two units differing in *file count* as well as size fit a line with a **negative** intercept, which is not a fixed cost at all but the per-byte term absorbing forty files' worth of opening, so `separated` now means what its name says. `cost` was also reading the `-isystem` *path* as a third unit, because it does not begin with a dash. The suite reads 960 asked, 910 passed, 50 failed — forty-six gap rows that are open or cannot be asked on a host with no gcc, and five rows wanting an assembler Windows has not got.  **And on 2026-12-05 two more rows closed, both of them the same lesson twice.** **G-23** said the own-parse key missed a `static inline` body, which 020's byte gate had made the most serious row on the page; a four-build control — cold, unchanged, body changed, unchanged — gives the per-unit verdicts `compiled`, `recognised`, **`compiled`**, `recognised`, all four right, and what reported otherwise was the probe grepping the output for `RECOGNISED`, a **column header** printed whatever happened. A false FAIL is the same lie as a false PASS, and this one invented a stale-artifact bug in the exact place the byte gate says to look. **G-24** was then unblocked by that measurement, since the missed body was the whole reason the cheap derivation sat behind a flag: `build-c` now derives with **own-parse** by default, 7.9–9.8% of a compile against the other route's 74.8%, which is principle 9 wired rather than stated. Making it a default rather than a default in name took one more fix — own-parse needs the system include path, so every plain build refused until the caller ran `src/cc/sysinclude.sh` by hand, and `Ours::asked_of` now puts that script's own question to **the toolchain named after `--` on the same command line**, resolves each directory under `LIBRARIAN_ROOT` so a Windows binary can use a distro compiler's reply, and prints what it got, because a key fact nobody is shown is ambient state wearing a declaration's clothes. Both rows had also been failing on a third thing: `toolchain_cc` in the suite read a variable the wrapper sets only inside itself, so it returned a bare `cc` the Windows binary could not find, and `error: program not found` was recorded twice as a defect in the thing being tested.  **And G-30 closed the same day, which is four C constructs and the longest piece of the batch.** A **bit-field** is read and written rather than refused — lowered in the parser into a shift and a mask over its storage unit and a read-modify-write of it, so the code generator learned nothing new — and the read was the worse half, never refused at all: it loaded the whole unit and returned whatever the neighbours held, which no case here would have caught. Taking a bit-field's address is still refused, because C forbids it. **`_Generic`** is a real primary expression now, selecting on compatibility after lvalue conversion, evaluating nothing but the branch it picks, and refusing two matching associations rather than taking whichever was written first. **`_Alignas`** reaches the frame slot, the `.align` directive and the record layout, as a floor and never a ceiling — and is refused by name above 16 bytes on a local, because %rbp is 16-aligned and no more, so a 32-byte slot would be right half the time, which works in testing and faults in the field. **`_Complex`** is one record of two parts, and that is the ABI rather than a stand-in for it: the psABI classifies a complex number exactly as a struct of two of its part type, so size, passing, returning and member access came free and the work was the arithmetic — every operator lowered onto the parts, each operand bound first so `f() * z` calls `f` once, imaginary constants in the lexer because `<complex.h>`'s `I` expands to `1.0iF`, ordering refused because a complex number has none, and **division emitted as the call to libgcc's `__divdc3` that gcc itself emits**, since the schoolbook formula overflows for operands whose squares do not fit even when the answer does and would have matched the control only in the middle of the range. Twenty new cases in `src/cc/check.sh` hold all four to gcc 13.3's own answers, with the suite at 423 of 423 — and one of those cases had to be rewritten, because `v.a++ + v.a` is undefined and the control's 13 against our 12 was the one kind of failing case worth nothing at all.  **And G-31 narrowed from four C++ constructs to two.** `nullptr` works, and the fix was its *type*: it was a `void *` zero, and a `void *` does not implicitly convert to another pointer in C++ — the difference from C, and the reason `(int *)malloc(...)` carries a cast in C++ code — so `int *p = nullptr;` was refused as "cannot convert void* to int*". It is `std::nullptr_t` now, converting to any pointer and to `bool` and to nothing else, because typing it `int` would have compiled that line and accepted `int n = nullptr;`, which C++ forbids, and made an overload set of `f(int)` and `f(char *)` pick the `int`. **Aggregate initialisation** works too: `S s{3, 4}` on a class with no constructor assigns its members in order, a short brace value-initialises the rest and `S e{}` zeroes everything, five shapes measured identical to g++ — and the old message blamed the program for the one thing it did not do, since an aggregate *has* no constructor and that is what makes the brace mean that. Both limits are said out loud: the tail must be scalar, and the private-member condition is not checked because nothing records member access, which accepts a program g++ rejects rather than producing a wrong answer. **And later that day G-31 closed outright, on the two that were left.** A **lambda** is a class — the standard's own definition, a unique type whose members are the captures and whose `operator()` is the body — so the whole of it is a closure class and one function built from parts this compiler already had, and nothing in the back end changed. It is desugared in **lowering** rather than the parser, because the three things a lambda needs are three things only the symbol table knows: the closure's name, which has to be stable across translation units (`__lambda_{enclosing mangled symbol}_{n}`, so two units reading one `inline` function agree and two functions never collide), what `[=]` and `[&]` actually capture, and the deduced return type — that last a speculative bind of the body with every piece of per-function state saved and the error list truncated after, and no body emitted for a lambda met during it. A by-reference capture is a reference member, which this compiler already stores as a pointer and reads through, so `[&]` needed no new storage class. Eleven shapes measured identical to g++, and a capture-less lambda converts to a plain function pointer through the `_FUN` static the Itanium ABI names for it; a capture pack and an init-capture are refused by name. **Multiple inheritance** came with the whole of what it means: a subobject per base, pointer adjustment in both directions that preserves null, one secondary vtable group per polymorphic base after the first with its own negative offset-to-top, `_ZThn<d>_` thunks for an override reached through a secondary base, and `delete` through the **deleting-destructor slot** — the old path freed the pointer it happened to hold and aborted at run time in glibc with `free(): invalid pointer`, found only because the control was run beside it. Layout matches g++ on all fourteen shapes, **tail-padding reuse and the empty base optimisation included**, both out of one mechanism that is gcc's own: an "as base" record of size dsize, so the ordinary layout rules give the right offsets *and* a byte copy of a base subobject copies the right number of bytes. One narrow refusal is left, a polymorphic base written second. **Three wrong answers fell out on the way, all of them single-inheritance bugs older than this row:** `int p = 10, q = 20;` declared **neither** name, because a declaration with several declarators was lowered as a block and a block is a scope; a `virtual` function on a class whose only base was non-polymorphic got **no vptr field**, so the first virtual call read a function pointer out of a data member and segfaulted; and `sizeof` differed from g++ on four of the fourteen layout shapes. **And G-32 closed the same day, which is five C# constructs and four wrong answers nobody was looking for.** The **interface call** that row was named after turned out not to be about interfaces: a class's base list was parsed and **dropped** — `TypeDecl.bases` had no reader at all — so every declared type extended `System.Object` whatever it was written to extend. Recording it closed four things in one change: the conversion `I i = new C();` needs, the InterfaceImpl row the runtime checks at type load, member lookup through a base chain, and the `virtual newslot final` an implementing method has to carry, because the runtime matches an interface slot against nothing less. The split between base class and interface happens in the binder and can happen nowhere else — C# writes one comma-separated list and marks neither, and which is which depends on what the names resolve to. A **field of a generic class** went straight to `set_V` and reported a missing setter for something that never had one; a field is not a property. An **array initialiser** is legal in a declaration and nowhere else, because only the declared type says what the elements are, so it is read exactly there and `var xs = { 3, 4 }` is refused by name. **LINQ** needed no new call shape, no new instruction and nothing in the emitter, because `xs.Sum()` is not a member of `xs`: it is `Enumerable.Sum(xs)`, a static method called with the receiver in front — twenty-six methods including the `Func<T,bool>` predicate forms, measured over an array and over a `List<int>`, with three things that are each a wrong answer otherwise: a signature written in the **definition's** terms (`!!0`, not `int32`) or the runtime reports `MissingMethodException` for a method the platform certainly has; an array satisfying `IEnumerable<T>` by the runtime's own doing and not by any metadata; and a lambda argument getting its delegate type from the extension method's parameter. A **selector** — `Select`, `OrderBy`, `Sum(x => …)` — is refused by name, because its result type is a second type parameter only the lambda's body decides and a guess would compile. And **`async`**, where the state machine already worked and the entry point did not: `async Task Main` is not an entry point the CLI accepts, so a second method is generated that calls it and blocks on its awaiter, which is what csc does rather than relaxing the rule; and the awaiter is now worked out **from the awaited type** instead of assumed to be `TaskAwaiter`, which is true of a `Task` and of nothing else — `await Task.Yield()` is the counter-example, its awaiter being a struct nested inside `YieldAwaitable`, needing a TypeRef scoped to its enclosing TypeRef rather than to the assembly. **The four wrong answers all compiled and ran before:** `int p = 3, q = 4;` declared **neither** name, a declaration with several declarators having been lowered as a block and a block being a scope — the same defect the C++ front end had, found the same day; an inherited field was invisible by its bare name inside a derived method; `override` was parsed and dropped, so an override took a **new** vtable slot instead of the base's and `B b = new D(); b.V()` printed the older answer; and the dropped base list was the fourth. **And G-45 closed the same day, which is the class-file container and a row that had been mis-stated as one attribute away.** The class file is **version 52** now, it loads, a branching method carries a `StackMapTable` and a crash in our Java output says `T.java:5` - which is line 5 and is the divide. The version is the row rather than a number in a header: from 50 the verifier **type-checks** against the frames instead of inferring them, so a frame that is written is a frame that is checked - and 52 rather than exactly 50 is deliberate, because at 50 a JVM falls back to the inference verifier and a *wrong* map loads anyway, which would have closed this row on nothing. The frames are recorded **by the encoder as it writes bytes**, which is what javac does and what a disassembler cannot: every arm of the emitter knows what it pops and pushes, so the state is kept beside the bytes rather than recovered by a second abstract interpretation. `full_frame` only, because the six compressed shapes each encode a different delta against a different part of the frame before and one mistake writes a table that **loads** and describes the wrong state; a local one path assigned and another did not is `top` where they meet, which is the verifier's own rule. **The line table was the harder half, not the easier one.** The attribute is four bytes an entry; the *source lines did not exist* - the shared lexer returned tokens with no positions in them at all, so any table written from the encoder would have been invented, and an invented line number sends a reader to the wrong statement with a real one's authority. What went in is a lexer that returns the lines **beside** the tokens rather than inside them - a line is not part of what a token *is*, and a field inside would be one every parser in this tree ignores in every arm - and an `Op::Line` marker a front end puts in front of a statement's operations, pushing nothing and popping nothing so it can sit between any two without changing the frame the container is asked for. The Ark encoder and the CPython one **drop** it, which is correct rather than a gap: Ark's record holds no debug information at all, and CPython's `co_linetable` is a varint delta stream rather than a table of offsets. **Four wrong answers were found on the way.** A marker emitted *after* a statement's bytes attributes every statement to the one before it, off by exactly one and plausible in a stack trace. A marker in front of a statement that emits nothing, which a `Scanner` declaration does, attributes the *next* statement's bytes to the declaration's line. Two statements with no bytes between them give one offset two lines and the JVM picks whichever it likes. And **the row's own cargo test asked for a `StackMapTable` on the straight-line demo**, which no correct compiler writes - JVMS 4.7.4 says the attribute may be absent where no instruction is reachable two ways, and javac leaves it out of that method too - so that test was a false FAIL, the same lie as a false PASS and paid by whoever tried the row next; each attribute is asked of the program it is about now, and the line of a real stack trace rather than of `javap`. **And G-19 closed the same day, which is floating point in all ten languages and the row where the ten disagree most.** Two halves of seven, added as doubles, compiled **and run** everywhere: `Kind::Float` in the stack form, `RegOp::Float`, `AddF`, `SubF`, `MulF`, `DivF`, `IntToFloat` and `FloatToInt` in the register one, and the three bytecode machines and the x86-64 encoder each writing their own spelling. **The arithmetic was the easy half.** Each program had to be written in its own language, because a front end that followed one language's rule compiles the other nine's into wrong answers that all look like answers — Java widens an `int` in an expression *and* in a declaration; Kotlin widens in an expression, refuses to in a declaration, and has no cast syntax at all, only `.toInt()` and `.toDouble()`; Python's `/` is **true** division and returns a float for two ints where Java's and Go's floor; Rust, Swift and Go promote **nothing**, so `d + 3` compiles in none of the three; ArkTS has **one** number type and it is a double, so `let a: number = 3.5` is correct there and this reader refused it in its own words until that row closed. **Four wrong answers were found by running, not by reading.** A `Double` in a StackMapTable frame is **one** verification_type_info entry and **two** local slots, so a frame that counted entries put every later local in the wrong place and the verifier threw. CPython's marshal `TYPE_FLOAT` is a **decimal string** and `TYPE_BINARY_FLOAT` the eight bytes, so the obvious tag wrote a `.pyc` that imported and held a different number. `cvtsd2si` **rounds** where `cvttsd2siq` truncates — 4 against 3 for 3.9, and only one of them is right for every language here. And Ark's `fldai` is 0x63, `ldai` being 0x62 with the disassembler's own mnemonic table putting them adjacent, which was a justified guess until the real VM ran the program and printed the right number. **One thing is left and it is named rather than approximated:** printing a double from a *native* binary is refused in the Rust, Swift and Go front ends, because all three format a double by **shortest round trip** and no `printf` conversion does that — `%g` rounds to six significant digits and `%.17g` pads 7.0 out to `7.0000000000000000`. The JVM, CPython and Ark front ends print the double itself, each of those runtimes carrying the algorithm. **And G-36 closed the same day, which is debug information and the first flag to come out of the driver's accepted-and-ignored list.** `cc -c -g` now writes 178 bytes of `.debug_info`, sixteen line-table entries and the three sections beside them — and **gdb uses them**: it stops at `dbg.c:15`, prints a struct as `{x = 3, y = 4}`, an array as `{1, 2, 3, 4}` and an enumeration as `green` rather than `1`, and a division by zero in our output names `crash.c:4`, which is the divide. **The work is split between two programs and that is the design:** `.debug_line` is built by the *assembler* from `.file` and `.loc` directives, because a `.loc` names a line at a point in the instruction stream and only the assembler knows the byte offset that point lands at once instruction lengths are settled — a compiler writing the line program itself would be writing addresses nobody has chosen yet — while the DIE tree is written here, because nothing in an assembler knows a C program's types. Every type this compiler has is described, which is what makes the row closed rather than narrowed: base types with their own encodings so a `char` prints as a character and a `_Bool` as `true`, pointers, arrays, structs with members at their offsets, unions, enumerations with their enumerators, function types, and incomplete records as declarations. **Version 4 and not the 5 gcc 13 writes**, because 5 moved file names into a section and the directive that declares them is understood by some assemblers, by others only behind a flag, and by older ones not at all — and a unit whose `.debug_info` says 5 while its assembler-built `.debug_line` came out as 4 is not a mismatch a reader can be relied on to forgive. **Four wrong answers avoided by measuring rather than reasoning:** a subrange's bound is the *last valid index*, so an array of ten is nine and the count would have printed every array one element long with a neighbour's bytes as the last; a signed LEB's length is what the encoder's own loop writes and not bits over seven, which gets -1 and 64 wrong and moves every DIE after them; the first DIE is at eleven, the header's size, and a reference computed from zero lands inside the header; and the unit's end label has to be written back in `.text`, because the string pool had left the output in `.rodata` and a code range measured between two sections is an assembler error, which would have failed every program with a string in it. **And the row's own probe was lying too:** `readelf -S` numbers a section `[ 6]` with a space and `[11]` without one, so the column a name lands in depends on its index — the test for `.debug_info`'s size read `$2`, true only for a two-digit index, and answered `no `.debug_info` bytes` about an object that had 111 of them. The second false FAIL this register has found in two days. **And G-21 closed the same day, which is exceptions on three virtual machines.** A Java and a Kotlin program divide by zero inside a `try` and catch `ArithmeticException`, a Python one catches `ZeroDivisionError`, an ArkTS one throws `new Error("x")` and catches it — and all four **run**, on a real JVM, on CPython 3.12 and on the Ark virtual machine, each printing `librarian 7` out of its handler. **None of the three machines has an instruction that opens a `try`**, which is the fact the row is shaped by: the guarded range, the handler's address and the depth to unwind to live in a *table* beside the code — the JVM's `exception_table`, CPython's `co_exceptiontable` (`SETUP_FINALLY` was removed in 3.11), Ark's try blocks in the code item — so a front end that parsed `try` and dropped it would compile, run and print the wrong answer with the handler sitting there as unreachable code. What is caught is a **kind and not a class name**, because the three share no exception hierarchy: a division by zero is `ArithmeticException` on the JVM, `ZeroDivisionError` in CPython, and **nothing at all** on Ark, which runs JavaScript's arithmetic where `7 / 0` is `Infinity` — so that kind is refused there **by name** rather than written as a handler the runtime can never enter, and the ArkTS program is the one that throws. `except Exception:` is accepted in Python and refused on the JVM, and both are right: Python's sits above everything an ordinary program raises, Java's is a *sibling* of `Error`. **The control is what the row turns on** — the same bodies with the handler taken off have to FAIL, or a compiler whose `/` quietly did not fault would compute 7, print it, and satisfy every question about a handler without entering one. **Four wrong answers found by running:** Ark's `newobjrange` is 0x08 and 0x09 *printed the right answer*, because 0x09 is `newlexenv` and takes one operand, so the count and the register were eaten as `ldtrue` and `ldnull` and the body threw `null`, which `catch (e)` catches — `ark_disasm` read the bytes back and a sweep of all 256 single-byte opcodes found the one that reads as `newobjrange 0x1, 0x2, v1`; a JVM refused a method ending in `throw` with `Expecting a stack map frame`, the encoder having appended the `return` it owes a method that falls off its end, where nothing falls into an instruction after an unconditional raise; the frame at a handler has **exactly one** entry on its stack, because the machine clears the operand stack before entering, which is also why a `try` inside an expression is refused; and CPython's exception-table varint is six-bit chunks with 0x40 on every byte but the last and 0x80 on an entry's first byte, settled against a control with **forty statements** in it, because every value in a short program's table fits in one chunk and a one-chunk encoding cannot be told from four other schemes. The exception *object* is dropped rather than bound, `finally` and a second `catch` are refused by name, and the **native side already unwinds** — our C++ writes `.cfi_personality`, `__cxa_throw` and a `.gcc_except_table` with landing pads, and C# has had `try`/`catch`/`finally` in its own binder throughout — so the row's old wording was about the stack form and its four languages.  **And G-42 closed on 2026-12-05, which is the PE import directory.** A PE this linker writes now has one, and a program that calls into a DLL links here and **runs on Windows**: both calling shapes, a compiler's `__declspec(dllimport)` reference to `__imp_WriteFile` resolving to the address table and a bare prototype's call to `WriteFile` reaching a six-byte `jmp qword [rip+disp32]` thunk written into `.text`, each printing `librarian 7` out of `kernel32.dll`. Two objects against `kernel32` and `user32` together print; `AclUI.Lib` records `EditSecurity` **by ordinal**, so that cell carries the top bit and the image holds no name at all, and the program exits 7; `DnsGlobals` is **data** in `dnsapi.dll`, read through `__imp_`, while the same name called by itself is refused by name rather than given a thunk that jumps to a variable — more than `lld-link` manages, which answers that object with `undefined symbol: DnsGlobals`. `crate::linker::PeLinker` is what `cc::driver` calls for a COFF object now, so **`link.exe` and `lld-link` are not called for one at all** — and **whether a PE link is in play is read from the objects rather than from the host**, which took two runs of the gap suite to get right. Forking on the host alone opened seven closed rows, because the Windows binary of this compiler cross-compiles through a distro's assembler and so handed ELF objects to the PE writer: `machine 0x457f, and this writer emits x86-64 (0x8664) only`, `0x457f` being the first two bytes of an ELF magic read as a COFF machine field. Forking on the format alone opened one, `_Complex: /lib/x86_64-linux-gnu/libm.so.6: The system cannot find the path specified`, because `OwnLinker` opens the platform's own startup files itself and from a Windows process those are across the boundary — `libm.a` on Ubuntu is a linker script naming `libm.so.6`, and no path translation reaches inside one. So an ELF link from a Windows process still goes to the toolchain, exactly as it did before. Which DLL a name lives in is **read from the platform's own library** rather than tabulated: `kernel32.lib` is an `ar` archive of 1401 members, 1396 of them short imports of twenty bytes and two strings, and a table of names in our source would be a second copy of somebody else's export list, wrong the day a name moved. **Three wrong answers found by running it:** the marker of a short import is the SECOND sixteen-bit word and not the first — `Sig1` is a machine field holding zero — and the reader that tested the first found *no imports at all* in a library of 1,396 of them; a section's extent is the LARGER of its virtual and raw sizes, and a reader taking the first section that merely starts below an address read `.text` as a directory entry; and `.idata` has to be WRITABLE, because the loader overwrites the address table in place, so a read-only one is the shape that looks right and faults as the process starts. **The control is the row** — the same objects linked without the library have to FAIL, or a linker resolving undefined names to zero would produce an image nobody ran, and the freestanding milestone still holds beside it: an object with no imports links to a two-section image that exits 7. What is left is the **ABI of the code generator and not the link**: `crate::cc::x86` emits GNU assembly for the SysV ABI and `crate::asm` assembles exactly that, so every object it writes is ELF, and a PE object of our own needs a code generator emitting the Windows ABI plus a COFF object writer.

**And on 2026-12-06 every front end grew a second function — G-10, and G-09 with it.** All seven declare one, call it from the entry point, and compile, link or load and **run** for `librarian 7`: `rust`, `swift` and `go` through the register form to x64 assembly and a real linker, `java` and `kotlin` through the stack form to a class file the verifier accepts, `python` to CPython 3.12 bytecode, `arkts` to Ark bytecode the real runtime executes. **The shared form grew four operations and not one.** Two calls, because a callee of the same unit can be *checked* — the name exists, the arity matches — where an external one is the linker's business; and two returns, because what `main` hands the operating system keeps eight bits while what a caller reads is a whole value, so a single operation would make a function returning 256 hand its caller a zero. **Four defects came out of writing it, and every one was a wrong program rather than a refusal.** All three register-form front ends hardcoded `v0` for a `printf` format string, and a function's first parameter *is* `v0`, so a one-argument function would have overwritten the format with its own argument. Signatures have to be collected in a pre-pass over **tokens**, because none of these languages constrains declaration order and every probe declares the helper above `main`. Swift's argument labels are part of the signature — `seven(n: 3)`, not `seven(3)` — so a positional reader would have accepted a program `swiftc` refuses. And an **Ark method's arguments live above its frame**, so the frame cannot be measured by what the body touched when a parameter's register is placed against that measurement: `twice(3)` printed `NaN` until the argument registers stopped counting toward it. The Ark opcodes came from sweeping all 256 single-byte values past `ark_disasm`, and `definefunc` was one of the **thirty-seven the disassembler aborts on** — which is what found it, since those three crash only because each carries a method id that resolves through the region index and the swept file's index held strings. **What is still absent is named:** no class, struct or enum, no imports or modules, no visibility; a non-entry JVM method that *reads* standard input is refused by name, because the one `Scanner` lives in `main`'s frame; Swift's implicit single-expression return and Kotlin's `= expr` body are refused rather than read; and Python's `->` is optional, as it is in Python, so an unannotated `def` cannot be called above itself.

**And on 2026-12-06 the code got a quarter smaller — G-34, still open.** libuv's `fs.c` was **19,036** lines of assembly against the control compiler's 7,894; it is now **13,879** against the same 7,894, which is **1.7x** where it was 2.4x. At `-O2` it is 13,263 against 6,130, **2.1x** where it was 2.9x. Counting *instructions* rather than lines, because the directives are CFI and debug information and not code: **9,933 against 3,837**, 2.6x where it was 3.8x. **Five changes, and every one is a shape the emitter was writing and did not need.** A place the machine can **name** is one instruction: `p->flags` was the address of `p`, then the field's offset added, then a load through the result, where `movl 104(%r12), %eax` is the whole of it — `add` went from 1,165 to **318**. A condition **branches** instead of being computed: `if (a < b)` used to materialise a 0 or a 1 and then compare that with zero, and `&&` did it twice over and then tested the number it had just made; `setcc` went from 337 to **13** against the control's 6. An assignment to a slot keeps no address across the right-hand side — there were **630** of those round trips in one unit. A constant or a register operand is named rather than pushed and popped, and **for a commutative operation either side will do**, which is where the win actually was: every array index is `base + i * width` with the base — a pointer parameter, which the register allocator keeps in a register — on the *left*, so the foldable side was always the wrong one. Swapping is sound because a direct operand has no code and no effect, so there is nothing to reorder. And **`%al` is set only for a callee that might be variadic**: it used to be set before every call, 354 instructions against the control's 5, each writing a register nothing reads; the rule is the ABI's and exact, and `has_proto` is the other half of it, because `int f();` may reach a variadic definition. 354 became **2**. **All 423 cases of `src/cc/check.sh` compile, run and agree with the control at both levels** after every one of those. **What is left is the expression stack**, and it is the whole of the remaining distance: 1,159 pushes and 1,155 pops against 134 and 239, and 4,088 `mov` against 1,405. Every intermediate still goes to memory. The row stays open because its probe asks for parity, and 1.7x is not parity.

**And on 2026-12-06 this compiler started VECTORISING — G-29.** The loop every vectoriser is measured on, `for (int i = 0; i < n; i++) a[i] += b[i]`, emits a **packed operation** at `-O2`, and over a million ints 300 times the program runs in **69 ms against 626 at `-O0`** — **9.1x** — and **level with the control compiler's `-O2`, which takes 71**. All four builds print the same number. A 9.1x gain cannot come from anywhere but the packed loop executing, which is the measurement this row needed: a vector instruction that is emitted and then jumped over is a vector instruction nothing ran. **What it is is a vector loop in FRONT of the scalar one**, and the scalar loop is left exactly as it was: the vector block runs four or two elements at a time while a whole vector still fits before the bound, and leaves the counter where it stopped, so the untouched scalar loop finishes the remainder. There is **no epilogue to get wrong**, an odd tail needs no special case, and **giving up is free** — every test the recogniser cannot satisfy jumps past the block to the program that was already correct. **The aliasing question is settled at RUN TIME because it cannot be settled anywhere else:** `const int *b` is a promise about what the function writes and says nothing about whether `b` aliases `a`. Both spans start at the same element and are the same length, so they are disjoint exactly when the distance between the bases is at least the span in bytes — one subtract, one absolute value, one unsigned compare, outside the loop. A source that is the *same local* as the destination needs no check (the spans are identical, not overlapping, and checking would mean `+=` never vectorised), and neither do two different local arrays, which are two different objects. It covers four and eight-byte elements, `+ - & | ^` on integers and `+ - * /` on floats, a copy, a broadcast constant, a pointer or local array base; it refuses one and two-byte elements, integer multiply and divide, reductions, VLAs and anything not unit-stride — each for a reason written down rather than left out. **Twenty-three cases in `check.sh` hold it and all 450 pass at BOTH levels**, which is the test and not an accident: the same programs compile scalar at `-O0` and vectorised at `-O2` and both are compared against the same control answer, three of them over spans that overlap forwards, backwards and exactly. The assembler had none of this: three `movdqu` forms and nineteen packed operations went into `crate::asm`, **every byte taken from GNU as on this host** rather than from a manual. **And it cost G-16 its criterion**, which is recorded rather than quietly fixed: that row asked for *fewer lines* at `-O2`, the vectoriser made the same unit 114 against 83, and more text with a nine-times-faster program is not a regression — so G-16 now asks the two questions it actually is, both stricter than a line count.

**And the same work closed a row of its own — G-35, which asks about the CLOCK and not the line count.** The benchmarking gate's second axis had never had a gate: our output used to run at **1.0 to 2.1x** the control compiler's time at the same level on an arithmetic loop and **1.2 to 1.7x** on a call-and-memory one. After those five changes it is **0.81 to 0.84x** (366-370 ms against 441-454) and **parity** (59-77 ms against 60-77), three runs on a quiet machine, best of three each — **no slower than the control at the same level on either shape, and faster on one**. The two axes turn out to be one axis as long as every intermediate value is a memory round trip. **The distance to the control's `-O2` is not closed and that row does not ask for it:** 1.45-1.59x and 6.6-8.6x, the second because at `-O2` the control *inlines* the four-line function that loop calls 16 million times and this compiler inlines nothing at all. **Both programs agree on the answer on every run**, which matters more than either time.

**And on 2026-12-06 an Ark record could hold a field — G-46.** `class R { v: number = 7 }`, an object of it and `r.v` read back compile and **RUN on the Ark host for `librarian 7`**, which is the standard this row closed on rather than a file that merely disassembles. The stack form grew **three operations** — `DefineClass`, `NewObjectInto`, `LoadFieldOf` — with a `Lit` beside them for a field's constant, and the encoder writes the class with `defineclasswithbuffer` over a literal array plus **a constructor nothing in the source wrote**: the method that stores each field's constant into `this`. That constructor is **`es2abc`'s own, instruction for instruction** — `ldai 0x7; stobjbyname 0x0, "v", a2; lda a2; return` — compared as text out of two `ark_disasm` listings of the same five lines. **The container was wrong in two places and neither had ever been exercised,** because nothing here had written a literal array before: the count is **twice** the number of literals (measured — `es2abc` wrote 6 for three integers and 2 for one) where this wrote the number itself, and `literalarray_idx_off` is **absent**, the array being reached through the method-string-literal region index. **And there are two unpacked SDKs on this machine, which is here because it cost a wrong turn:** the Linux one writes and reads bytecode version **24.0.0.0** — what the writer measured, and what the Ark host is linked against — while the Windows one is **older**, writes 13.0.1.0 and refuses ours outright, so a reader reached in that order calls a correct file broken. Both tools are now found through one helper that tries the matching SDK first, and **G-21 reaches the reader the same way and says so when there is none**, instead of skipping the Ark try block in silence while its message claimed three tables read back. What is refused is refused **by name**: a field initialiser that is not a literal (it would need a constructor body with `this` in it, and the stack form has no operation that carries `this`), a method, a constructor of its own, `extends`, a field with no initialiser, a class inside a function, a class declared twice, an argument to `new R()`, and a whole object handed to anything.

**And on 2026-12-06 a `.pyc` could be asked for an older Python — G-47.** `emit python --python 3.10` writes a file **CPython 3.10.11 runs**, and that is what closed the row: nine programmes — integer and float arithmetic, a `def`, a `while`, an `if`, comparisons, a list with a subscript assigned, and a body whose jumps reach past 255 instructions — each print on 3.10 exactly what the interpreter prints for the source, and all ten still print the same on 3.12.3. A version decides **three things that have to agree**: the code-object layout (3.8-to-3.10 field order, `nlocals` and `varnames` where 3.11 has `localsplusnames` and `localspluskinds`, no `qualname` and no exception table), the magic number, and the opcodes. 3.10 has **no** `RESUME`, `CALL`, `BINARY_OP`, `RETURN_CONST`, `JUMP_BACKWARD` or `PUSH_NULL`; it has one opcode per binary operator, a conditional jump carrying a **position** where 3.12's carries a distance, `CALL_FUNCTION` with no NULL beneath the callable, and a `MAKE_FUNCTION` that pops a qualified name off the stack. **That last one is why this row needed an interpreter and not a checklist:** with 3.11's shape under a 3.10 magic, 3.10.11 **segfaulted** — no message at all — on a file whose magic, layout and opcodes all checked out. So the probe finds a real 3.10 on the machine and refuses to close the row without one. What it refuses it refuses **by name, with the reason**: a `try`, because 3.10 keeps handlers on a block stack and `SETUP_FINALLY` is not written here — and the container refuses the same body from its own side, so both halves say no; and every version there is no interpreter here to run — 3.8 and 3.9, which share 3.10's layout and *not its magic*, and 3.11 and 3.13, which share 3.12's layout and *not its opcodes*. A near miss in either direction is a file that is accepted and broken.

**And on 2026-12-06 the hardening flags stopped lying — G-38.** `-fsanitize=address` used to be accepted, the program used to **link**, and nine bytes written into an eight-byte buffer used to run **silently** where the control compiler reports a stack-buffer-overflow: a command line asking to be protected was answered yes, given nothing, and handed a binary that claimed to be sanitized. Both flags now do what they say. **`-fstack-protector` and its two other spellings put one guard word at the top of the frame**, read from `%fs:40` where glibc keeps the per-thread guard — not a global, because a global would be the same value in every thread and readable by anything that can read memory, when the point of a guard is that the program cannot say what it is. It is checked at the single return label every `return` jumps to, so one copy covers every path out, and a mismatch calls libc's own **`__stack_chk_fail`**: `nm` finds that symbol in our object where it finds it in the control's, and the overflow ends in `*** stack smashing detected ***: terminated` exactly as the control's build does. **`-fsanitize=address` puts sixteen bytes of red zone above every array**, filled with 0xf1 on the way in and compared piece for piece on the way out; the frame grows *downward*, so a write past the end of an array goes *up*, and the zone is allocated before its array and therefore sits above it. The report goes to file descriptor 2 with `write` and then `abort`, and not through stdio, because `abort` is not required to flush a buffered stream and a message lost is a message lost exactly when it matters. **Three things this is not, and all three are in the message it prints.** It is not AddressSanitizer: no shadow memory, no instrumented allocator, no poisoning, so a heap overflow, a use-after-free, an overflow of a global and any **read** past an array are all invisible. The check is at the return and not at the store, so it names no address — printing one would print the red zone's address as though it were the program's mistake. And the three spellings of the protector are one strength here, the strongest of them, never weaker than what was asked. **And every other sanitizer is now refused by name**, with what *is* implemented in the message, because a swallowed `-fsanitize=undefined` is the same lie the swallowed `-fsanitize=address` was. **It needed the assembler too:** `%fs:40` has no base register, and a segment override with an absolute displacement was not a form this tree could assemble — prefix `0x64` in front of the REX byte, mod=00 with rm=100 for a SIB, and a SIB with base=101 and index=100 for no base, no index and four bytes of displacement. Six spellings, 53 bytes, **byte-identical with `as`**.

**And on 2026-12-06 the compiler's memory started outliving the compiler — G-28.** `--share-headers` built a shelf of preprocessed headers and threw it away when the process ended, so every run of a build began by reading `stdio.h` again; the row said *no compiler state outlives a process* and it was right. Now a batch given a `--rows` directory writes `headers.shelf` beside the published rows when it finishes and reads it when the next one starts. A unit that is `#include <stdio.h>` opens **40 header files in the first process and none in the second** — 58 ms against 5 ms. **What keeps it honest is a digest and not a clock:** every entry records a SHA-256 of each file it opened and the load checks them, so a changed header drops its entry and that unit is preprocessed again — `src/identity.rs` already holds the rule that a timestamp is not an identity, and a cache that trusts mtime is the same mistake in a different place. The format's version sits in the first bytes after the magic, because a cache format that fails quietly answers with a *different program*. **Two numbers are worth stating plainly.** The floor for a file-backed shelf is **256** tokens where the in-memory one is 4096: the 4096 buys back memory an entry holds for the rest of a run, while a file holds it only while it is written and read, and the re-parse it saves is the whole of the next process's work on that header rather than a second visit inside one. Under the old floor this unit shelved nothing at all and the row could not close, which is how the two costs were found to be different costs. And **an entry carries the source text of every file under it** — a token's location means nothing without the text it came from — which is why 2,544 tokens are **246 KB** on disk. That is the price of keeping diagnostics right across the boundary, and it has not been measured against a format that stores each file's text once instead of once per entry.

**And on 2026-12-06 all seven front ends got an array — G-11's first half.** Each binds an array of two numbers, indexes it by a constant, and compiles, links or loads and **runs** for `librarian 7`. **Both intermediate forms grew three operations, and they are not the same three.** In the register form the storage *is* a run of frame slots and the array's value is its **address**: `Array { dst, base, len }` takes the address of the run, and `Index` and `SetIndex` reach element *k* at `-8 * k` from it. In the stack form the array is a **named local** — `NewArray { len }`, then `IndexOf { name, at }` and `SetIndexOf { name, at }` — because an element is a value on the stack, and the array it goes into has to be *named* rather than held. **The index is a constant, and that is the narrowing this leaves.** A computed index needs a bounds check, and a bounds check needs something to raise: the register form has no panic and the Ark form has no `undefined` worth emitting. So `Func::check` keeps the length of every run and **proves** each index instead — an index past the end is refused where it is written, which is stricter than ArkTS, where it hands back `undefined` and the program carries on, and the same answer Rust, Go, Java and Kotlin give for a literal whose length they know. **Seven languages and five different literals**, which was most of the work: Rust `[3, 4]`, Swift `[3, 4]`, Go `[]int{3, 4}` *and* `[2]int{3, 4}` — a slice and an array, two different things in Go and the only literal here where the brackets carry the type and the braces the elements — Java `int[] xs = {3, 4}`, Kotlin `intArrayOf(3, 4)`, which is a **call**, the one language of the seven where making an array and reading one share no syntax, Python `[3, 4]`, ArkTS `[3, 4]` under a `number[]` annotation. The lexers of Swift, Go, Kotlin and ArkTS had never read `[` at all, so the row measured as closed four times over before any of the rest of it ran. **And Go gained `fmt.Println` on the way**, which is how Go actually prints: the builtin `print` this front end started with writes to standard error and puts a space between two operands only when neither is a string, where `Println` puts one between every pair — reading either as the other compiles a program whose output differs by a character from the one on the page. **What is still absent is named:** an array of numbers and no other element type, so no array of strings and no nesting; a fixed length, so no `len`, `length`, `size`, `count` or `push`; no slice, no iteration over one, no printing a whole array, and no `new int[n]` or `IntArray(n)`, since a length decided at run time is a different form. A whole array handed to anything is refused **by name**, in each language's own words, rather than read as its address. **And the row's other two words are not answered**: it also said *no structs, no generics*, and neither is an array — a struct is a layout with named fields of different types and a generic is a type with a parameter. Neither is left without a question: a struct in the small front ends is what G-46 asks for, and both are what G-01 asks for on a real Rust tree, where `geometry.rs` stops on `Rect` not being a type this reads and on `>` as the generic bracket.

**And on 2026-12-06 `-O2` stopped being a lie — G-16.** It used to produce assembly byte-identical to no flag at all, along with `-O0`, `-O1`, `-O3`, `-Os` and `-Ofast`: the driver accepted the whole family and ignored it, so a build that passed `-O2` believed it got an optimiser. Now `-O2` emits **42** lines where no flag emits **49**, and all **423** cases of `src/cc/check.sh` compile, **run** and agree with the control compiler **at both levels** — which is the question that matters about an optimiser, not the line count. **What it is is a peephole pass**, and `src/cc/peephole.rs` says at the top of the file what it is not: there is still no optimiser over an intermediate form, because this emitter builds a `String` and leaves no instruction list to walk, so the pass **reads the lines back**. That limitation is stated rather than hidden — every rule is refused the moment it cannot see what it needs — and a peephole pass is not a stand-in for the real thing: `gcc` has one too, after everything else, because some shapes are only visible once the instructions exist. **Five rules, each of which only ever shortens.** A push straight into an adjacent pop becomes a move, which is the commonest shape here after `mov` because a call pops its last pushed argument immediately. An address computed and read one instruction later becomes one load: `lea -16(%rbp), %rax` then `mov (%rax), %rax` is `mov -16(%rbp), %rax`, which is *every* read of a local this compiler did not promote. The stack round trip round a binary operation goes two ways — where the pop is into `%rdi` and the next instruction operates on it, five instructions become two and the operation **names the source itself**; otherwise the pushed value is materialised at the pop instead of carried there through memory. A constant goes straight to its destination rather than through `%rax`. And a jump to the label below it goes. **What stops each one is the whole of the work**: a source register must be untouched in between, which the write set over-reports on purpose; a frame slot needs nothing in between that writes **memory**, since a store through a pointer could be to that slot; `%rsp` is not `%rbp`, because the push the rule removes *moves* the stack pointer; a slot may be read narrower than it was loaded and not wider, because the upper bytes of a narrow load are zeroes the load wrote; a `.cfi` directive in between stops everything, because one of those describes the stack depth the rule is changing; and a label **ends a run** — every label inside a function here begins with `.L`, so the first version read `.Lret.f:` as a directive and reasoned across a join, which is why `jmp .Lret.f` survived its own rule until a test asked. **Two defects it found elsewhere.** The rule order is not arbitrary: the reload rule run first takes the `mov %r12d, %eax` that the stack rule needs in order to see which register the pushed value came from, so it removed one line and blocked four. And folding a constant into the operation that reads it produced `imul $4, %eax`, which our assembler refused — **97 of the 423 cases** at `-O2`, every one of them that cause and nothing else — so the assembler learned the form: `0x6b` with a signed byte, `0x69` with a signed double word, three operands with two of them the same, and **byte-identical with `as`** over ten spellings. **On a real translation unit it is worth 5.7%**: libuv's `fs.c` goes from 19,036 lines to **17,945**. That does not close G-34 and is not meant to — 3,570 of the lines left are a push and a pop whose partner is far away, and getting rid of those is a change to the emitter rather than a pass after it.

**And on 2026-12-06 the C compiler got a register allocator — G-17.** `cc::x86::promote` gives a scalar local one of the five callee-saved registers — `%rbx`, `%r12`, `%r13`, `%r14`, `%r15` — for the whole of a function, so a two-argument function now names the frame **not once** where it named it five times before. **Callee-saved is the design and not a convenience:** the ABI promises those five survive a call, so a register held for a whole function needs no liveness analysis and no interference graph, and the cost is one push and one pop paid once. **The soundness rule is one sentence — a register has no address.** Every access to a local goes through `addr()`, which produces an address, so a local is promotable only when every one of its nodes has one of exactly three parents, the three for which the emitter has a register path; `addr()` **returns an error** if it is ever handed a promoted local, which is the backstop that keeps the analysis and the emitter from drifting apart quietly, and the matches carry no wildcard, so a new expression kind breaks the build rather than being promotable by default. Inline assembly anywhere refuses the whole function, because a clobber list can name `r12`; so does a `try` or a `throw`, because a landing pad is entered from the unwinder. **It found five defects, four of them by running programs rather than by reading the output:** a stack-passed parameter read at a constant 16 from `%rbp` when pushing *k* registers moves `%rbp` 8*k* lower; an odd number of saves leaving `%rbp` 8-byte aligned, which made a variadic function's `movaps` **fault**; that pad then never dropped, so `ret` took it as the return address; CFI incomplete *between* the pushes, where an unwinder may be asked from any instruction; and a promoted local still described to DWARF by a frame offset where it has to be `DW_OP_reg0 + n`. **All 423 cases of `src/cc/check.sh` compile, run and agree with the real compiler**, libuv's `fs.c` came down from 19,798 lines of assembly to 19,036, and the arithmetic benchmark from 2.2x the control's `-O2` to 1.8x. What is left is the expression stack: every intermediate value still goes to memory.

**And on 2026-12-06 our linker learned `-shared`, `-l` and `-pie` — G-41.** The first thing measuring them properly found was that this row's earlier reading had been taken off **gcc**. `crate::linker::linker_for` hands an ELF link to `OwnLinker` only `if cfg!(target_os = "linux")`, and every ELF link this suite had ever made came out of the **Windows** binary — so when a library named as a path linked and ran on 2026-12-04, the thing that linked it was the toolchain. A native build answers for itself: `CARGO_TARGET_DIR=$HOME/lib-target cargo build --release` inside WSL writes a working Linux binary in 31 seconds, and `tools/native.sh` **finds** one and deliberately refuses to build one, so the suite never grows a compiler as a side effect of being run. **`-shared`** writes an `ET_DYN` with `.hash`, `.dynsym`, `.dynstr`, `.dynamic`, a `PT_DYNAMIC` and section headers, publishing three functions under a `SONAME` — **gcc links a program against ours and the loader loads it**, with the control's answer from the same source; the file is not marked executable, because a shared object is mapped and not run, and a library holding an absolute address is refused by name rather than left to fail at load. **`-l<name>`** is resolved on the **toolchain's own search path** out of `cc -print-search-dirs` (seventeen directories, and the `=` that opens the list is part of the format), archive before shared because the link is static, in the order the command line gave: `-lm` runs, our own `libsev41.a` through `-L.` runs, and `-lnosuchlibraryanywhere` is refused in gcc's own words. **`-pie`** writes an `ET_DYN` carrying `DF_1_PIE` and turns 1,127 absolute addresses into **1,189 `R_X86_64_RELATIVE` relocations we computed ourselves** — the control's static-pie carries 1,094, which is the cross-check that the list is the program's own addresses and not a gesture. **And the probe does not stop at a successful link, because a link is not the claim:** the program is run **twice** and must report a different address for its own code each time, against a `-no-pie` control from the same source that must report the same address twice. It does — `0x797f57646700`, `0x76f2a007e700`, `0x7c857aa99700`, against a control fixed at `0x404720`. **Four defects the control found that a successful link would have hidden.** `crtbeginT.o` carries a 32-bit absolute reference to `__TMC_END__` that no loader can fix, and asking `cc -static-pie -###` which files *it* uses — `rcrt1.o crti.o crtbeginS.o crtendS.o crtn.o` — was the difference between a refusal and a program. Nothing relaxed GOTPCRELX, so `_start`'s `call *__libc_start_main@GOTPCREL(%rip)` went through a GOT slot nothing had relocated yet and the program died at `rip 0x6bb0`; `ld` rewrites `ff 15` to `67 e8` — an `addr32 call`, the prefix padding five bytes into six — and `48 8b 3d` to `48 8d 3d`, a `lea`, the displacement arithmetic untouched because the instruction's **end** has not moved. `_GLOBAL_OFFSET_TABLE_[0]` must hold the **link-time** address of `_DYNAMIC` and carry no relocation, because glibc's `elf_machine_dynamic()` is `return _GLOBAL_OFFSET_TABLE_[0];`; ours was absent from the symbol table and resolving to zero, so glibc read the ELF header's first eight bytes as `_DYNAMIC` and tripped `ELFW(R_TYPE) (reloc->r_info) == R_X86_64_RELATIVE` at `dl-machine.h:503`. And the two `PT_LOAD`s **overlapped** — appending the dynamic tables grew the executable segment past the address the writable one already had, so the loader mapped `.data` over `.rela.dyn`; the tables go in the writable segment now, the only one that can still grow, and a non-overlap check refuses the image rather than shipping one that maps over itself. **One false measurement, caught by a control, and worth the same space as the bugs:** the report line read `0 absolute address(es) written` because a patch script asserted partway through and therefore wrote **nothing**, leaving the counters unwired — a program holding `static int *p = &seven;`, whose object `readelf -r` shows carrying an `R_X86_64_64`, is what exposed it, and the same link then reported 1,140. Measure before fixing cuts both ways. **What is still not here is named:** no `DT_NEEDED` and no PLT, so our `-pie` is a *static* pie and our shared object publishes without importing, and a shared object handed in as an **input** is still refused in its own words rather than linked.

**And on 2026-12-06 a suite written by other people ran under this compiler — G-54.** libuv's own test suite: 36 library sources and 190 test sources, 226 files, 545 cases, a runner nobody here wrote. Both compilers built all 226 files from the file lists libuv's own `CMakeLists.txt` gives, with the same flags, on the same machine, in the same run; both runners planned 545 cases and **passed 490 and failed 55**, and `comm -3` over the two failure lists printed nothing — not one case differs. The 55 are libuv's own: they want a network, a `/dev/shm` and a process table this WSL filesystem does not give, and the control fails them too, which is why the control's number is in the gate rather than a zero. **It found three defects, and all three are fixed.** A declaration without `extern` after an `extern` one was dropped instead of defining the object, so `char ep[sizeof(ep)]` linked to nothing (C11 6.9.2); every symbol we emitted was `NOTYPE size=0`, because `.type` and `.size` were read and thrown away, which `nm` and a debugger both read as nothing being there; and a string literal holding a byte above 0x7f was UTF-8-encoded **twice**, so `"straße.de"` came out four bytes longer than the source gave - the lexer decoded the source's bytes into `char`s and the writer encoded them again. Each one has a case in `src/cc/check.sh` carrying the real bytes, not an escape, because an escape never broke. **One thing the suite found was not ours:** two cases take 31 seconds instead of 0.07, and they take 31 seconds for the control as well once the control is linked `-static` - libuv resolves `pwritev` with `dlsym(RTLD_DEFAULT, ...)` and a static image gets nothing back, so it falls back to one `pwrite` per buffer, 54,321 writes over 9P instead of 54. Four of my own mistakes are written into the row: a hand-written source list that quietly dropped the backend the control needed, an anchor that matched the benchmark list instead of the test list, one flat object list where libuv builds an archive, and editing the script while bash was running it.

**And on 2026-12-06 three more languages got a real tree to be asked about — G-08.** Eight of the ten now have one, up from five. What changed is not the corpus but what the corpus IS: a list of ROOTS read where they already sit, rather than a directory things are copied into — because `reference` is a read-only tree and copying 8,000 files to answer a question about one of them is a cost with nothing on the other side. Go is answered by the Go toolchain's own `src`, 8,088 files written by the Go team; Java by AOSP's Dialer, 1,168 files carrying *Copyright The Android Open Source Project*; ArkTS by Huawei's SDK, 128 `.d.ets` — and that one is recorded as **declarations only**, which is a weaker answer than the other two and says so in the row rather than being counted as equal. **What was looked at and REJECTED is in the row as well**, because the rejections are the measurement: this project's own 4,110 Java files are ours and prove nothing about reading other people's code; Gradle's 403 Kotlin files are the only `.kt` anywhere on the disk and every one is a *generated* `kotlin-dsl` accessor; and Visual Studio's 1,433 `.cs` are 1,303 item templates holding `$safeitemname$` where the template engine substitutes, with a 144-byte median over the 130 that are real. Kotlin was then **the only language left without a tree** — one of ten, named, not rounded away — and it is the one that closed the row. C# was answered later the same day by **scriban 7.2.4 in the NuGet cache**: a templating engine by Alexandre Mutel under BSD-2-Clause, 170 `.cs` files with a 2,170-byte median, a lexer and a parser and a runtime. A package cache is a peculiar place to keep a corpus and it is the honest one — the tree is on this disk, it was not fetched for this, and it is read where it sits. **And Kotlin was the tenth, and the only one of the ten that had to be FETCHED**, which is worth separating from the other nine: every search of this disk found Kotlin **compiled** — no kotlin sources jar in the Gradle cache, and the only `.kt` on the machine our own `aether-protocol` plus Gradle's 403 generated accessors — because a toolchain ships its standard library built rather than as source. `kotlin-stdlib-2.2.21-sources.jar` is the published sources artefact of the compiler **already installed here**, which makes it the same library this project would compile against: 374 `.kt` files, a 2,902-byte median, 713 KiB, one download, and the version matched to the toolchain rather than being the newest thing published. G-08 is closed, and the four rows that named it as the reason they could not be asked — G-03, G-04, G-05 and G-07 — are all asked now, and all four stop in a parser. The three that gained one, G-03, G-04 and G-07, each said in so many words that this was what they were waiting for, and can be asked for the first time.

**And on 2026-12-07 three rows were added because of a failure in somebody else's tree — G-62, G-63 and G-64.** A bug in `ggml` made its GPU path about twenty-five times slower, and no command in this project would have printed a different number for it. Nothing was an open row going unfixed: the register had **no row about an accelerator at all**, which is the worse of the two failures the gaps page is built to prevent — a gap that was never written down cannot come back, because it was never there. **G-62** is the row the regression actually names: two revisions of one source, **one constant apart**, giving the identical answer, built by our own code generator and run — **11 ms against 414 to 448 ms, about 38x** — and every figure this project computes about the two is the same or within 1.2%: 161 preprocessed bytes against 163, **72 lines of assembly against 72**, byte-identical once the constants are normalised, and `librarian cost` reporting 924 us against 898, so the one figure that moved went **2.8% the wrong way**. That is not a defect in the cost model, which predicts **compile** microseconds and says so in its own first line; the gap is that nothing here predicts or measures the other thing. **And the ceiling is already measured**, which is what makes it a gap rather than a wish: `librarian assess` reads this machine's Iris Xe at 1.41 TFLOP/s FMA, 4.75 TOP/s int8 and 45.1 GB/s read, sustained at 94%. What is missing is the **achieved** side. **G-63** is the dialect: a `.cu` with a kernel and an `add<<<16, 256>>>` launch is refused as malformed C, `expected ;, found void`, naming neither CUDA nor the launch — and the silent half is worse, because `build-c` routes by extension and a `.cu` whose `__global__` is defined empty **compiled**, 2,023 bytes of x86-64 with the kernel as an ordinary host function. **G-64** is the corpus, and the row said the opposite of the truth when it was written: it claimed the corpus held no `.cu`, `.cuh`, `.cl`, `.metal`, `.comp` or `.hip` at all, and its own probe found **eight GLSL compute shaders the first time it ran**, under `reference/AnyPS5/core/libs/prx/libSceAgcDriver`. **The cause was a depth, not the corpus:** the helper that first search used stops at **depth 3** on purpose — the corpus is somebody else's whole source tree — and the shaders are at **depth 7**. So the row now asks what was actually asked for, whether a real accelerator file is **read**, and **all eight are refused on line 1 with `unknown directive #version`** — the C preprocessor calling a GLSL shader bad C, which is a worse answer than a refusal. All three were measured the day they were written, all three are open, and all three arrived as failing tests rather than as a sentence in a report.

**And on 2026-12-06 this compiler got a SECOND CODE GENERATOR, for the architecture every device this project is being built for - G-33.** `src/cc/a64.rs` emits AArch64 from the **identical tree out of the identical parser**, and nothing in the front end knows there are two. It is judged on programs that **RUN**: `ARCH=aarch64 bash src/cc/check.sh` compiles each case with `cc -S --target=aarch64-linux-gnu`, hands the assembly to `aarch64-linux-gnu-gcc` to assemble and link, runs it under `qemu-aarch64`, and compares the exit status with `aarch64-linux-gnu-gcc` building and running the same source - **415 of 436 agree**, and the suite is in the register as `check-aarch64`, red by 21. **The toolchain and the CONTROL went in before a line of the backend was written**, and that order is the point: there was no cross assembler, no cross gcc, no `objdump` for the architecture and no `qemu` on this machine, and this row's own probe asked only for assembly **text** - which a generator wrong in every instruction would have satisfied. The probe asks by running now. **Three things in it are not the other backend with different register names.** `.align` means a **power of two** here and a byte count on x86-64, so copying the x86 line would have over-aligned every object by a factor of its own alignment - which assembles, runs, and is visible only in a section's size. AAPCS64 counts the two register files **separately**, so `f(long x 8, double d)` has nine parameters and every one of them is in a register. And a record by value follows three ordered questions rather than System V's eightbyte classification: a **homogeneous floating aggregate** of one to four members goes one per vector register, sixteen bytes or fewer goes in that many general registers, and anything larger is **copied by the caller and passed as a pointer**, with a return value that size written through the caller's `x8`. **That classification was measured against the cross compiler over fourteen shapes before it was written**, and the case that decided its shape was a `union { double a; double b; }` - which arrives in `d0` as ONE member, so the count has to come from the object's SIZE and not from counting its leaves. **Four defects the control found that reading the assembly would not have:** a pointer increment that moved one BYTE instead of one element, a `_Bool` truncated instead of normalised, `_Alignas(32)` **accepted** by a frame that is only sixteen-byte aligned, and a floating-point argument past the eighth refused by the caller while the callee had already laid a slot out for it. Twenty-five record shapes were run against the control before the 450 were spent on them, and all twenty-five agreed on the first build. **And what is left is 21 cases, counted and named rather than rounded into a percentage:** ten are **variadic functions**, every one stopping at `va_start`, which needs the AAPCS64 register save area and a `va_list` of five fields rather than System V's single pointer; seven are **variable-length arrays**, refused by the name of the array, because `sp` would have to move inside the frame and every local here is addressed at a fixed offset from `x29` on the assumption that it does not; and four are **inline assembly**, which is not work pending at all — the template holds instructions for the other architecture and cannot be translated, so the refusal is the end of it. Three of the 21 are negative cases counted *vague* rather than wrong: the suite wants the refusal to name a detail inside a feature and gets one naming the whole feature, because the coarser refusal fires first. **Nothing in the 21 is silently wrong** — each stops with a message naming the construct and the reason — and records by value, floating arguments past the eighth and `_Alignas` on a local are not among them: they were, and they are not now.

**And on 2026-12-06 the assembly we emit came within a fifth of the control's — G-34.** libuv's `fs.c` with no optimisation flag was **19,036 lines** that morning, 13,983 after the first round of work, and is **9,329 against gcc's 7,894** now — **1.18x**, from 2.4x; counting instructions rather than lines, which is the number that matters because the directives are CFI and debug and not code, **7,414 against 6,175**. Eight changes in the second round, each a shape the emitter was writing and did not need: a `jmp` to the next instruction and a label nothing names are pruned once the unit is written; a string constant is emitted only if something names it; a cast of a literal is folded (462 of this unit's 488 sign-extensions were `(long) <literal>`); an argument whose value is one instruction goes straight into its register; the three-instruction epilogue is `leave`; a negated literal is folded; and a field offset folds into the load, so `p->f` is `104(%r12)`. **The eighth is the interesting one, and it is better code rather than a smaller file:** the register promoter was taking the first five eligible locals **in declaration order**, so 301 registers across the unit bought 336 folded `mov`s — 1.1 each — while an index used fifty times sat in a frame slot. It counts accesses now, and the threshold was **measured over six values rather than argued**: 9,745 lines at two accesses, 9,463 at four, 9,360 at six, **9,309 at eight**, 9,352 at twelve, and 10,665 at twenty — that climb at the top, where almost nothing is promoted and every access becomes its own `mov`, is the measurement saying promotion pays for itself. **A per-mnemonic reading of what is left would be a lie and the two-sided count is not:** our `mov` is **336 BELOW** the control's, and the control carries 88 `endbr64`, 89 `test`, 27 `nop`, 18 `xor`, 20 `salq` and 9 `jns` we never emit — `cmp` looks +304 and is mostly gcc spelling the same zero-test as `test`. What is actually left is push and pop, +698, and **the expression stack is not the part of that it looked like**: gcc at `-O0` keeps an intermediate in a frame slot with two `mov`s where we push and pop, two instructions either way, which is exactly why our `mov` count is the lower one. **Three ideas measured near zero and ONE OF THEM WAS A MISCOMPILE**, written into the row because all three were expected to be the win. Evaluating the left side first with the right going into `%r11` saved 0. A frame slot named as an operand *across a call* — sound because nothing holds an unaddressed local's address — beats the control on the shape it targets (`n + g(x)` is 10 instructions against gcc's 13) and changed `fs.c` by **nothing**, because what is left there is `->field` reads across calls and a field is exactly what it excludes: a callee can write one and no walk here says otherwise. That is real alias analysis, and it is the honest wall. **And the third parked a pending right-hand side in `%r11` before the left side ran**, guarded by `no_effects` on the stated grounds that the predicate "excludes every shape that writes %r11". It does not — a wide bit-field read loads a mask too big for an immediate into `%r11`, and has no side effects — so `bitfield_wide`, a 40-bit field, returned the **mask** instead of the value. It bought 17 instructions and it is gone. *"Has no side effects" is not "does not touch this register."* The row stays open, because it asks for parity and 1.18x is not parity.

**And the measurement itself was wrong for five hours on 2026-12-06, which is the worst thing on this page and the reason there is now a gate.** Every G-34 step above was reported as verified against 450 `check.sh` cases at both levels. `tools/chk.sh` and the whole 61-row gap suite reach this compiler through `tools/librarian-via-windows.sh`, which runs `target/release/librarian.exe` — and `cargo build --release` run *inside the distro* writes an ELF at `target/release/librarian` and leaves the `.exe` beside it untouched. So a regression script that rebuilt "the Windows binary" from in there rebuilt nothing of the kind, and four green tallies plus a `49 closed, 12 open` were facts about a compiler built at midday. **The shim now REFUSES a `WIN_BIN` older than any `.rs` or `Cargo.toml`**, prints both timestamps and names the one command that fixes it, and exits 126 rather than warning — because a suite that warns still prints a tally, and the tally is what gets quoted. Re-asked against a current binary the same hour, it found **one real miscompile** (the `%r11` parking path above) and then **450 of 450 at both levels with 62 of 62 on both sweeps**. A stale measurement that looks like a result is worse than no measurement.

**Two rows then lost their criteria to their own baseline getting better, and only one was re-cut.** **G-17** asked for *zero* frame references in `int f(int a, int b) { return a * b + a; }`; with the promoter counting uses it emits five, and the three programs measure as 0 references and 12 instructions if both locals are promoted, 5 and 10 as it stands, and 5 and 12 for gcc 13.3 at `-O0`. The old question asked for a program **two instructions longer than the one we emit**, and for a shape the control does not produce either — x86 operates on memory, and a slot named as an operand is the machine being used rather than traffic to remove. Its probe is now a comparison against `cc` on both counts, which cannot be satisfied by a worse program, and the row closed on it. **G-16** went the other way: `-O2` and no flag are now **byte-identical at 26 lines** on its program, where gcc writes 44 at `-O0` and 32 at `-O2` — our unoptimised output is shorter than the control's optimised one, so the peephole pass has nothing left to remove. That criterion compares the compiler **against itself**, which a better `-O0` fails; it is the second criterion this row has lost that way. **It then closed, and what closed it was a defect in the compiler rather than a new question.** The sixth peephole rule — a value stored into a frame slot and read straight back keeps the store and drops the load — is **wrong for a `volatile` local**, where the reload *is* the meaning of the qualifier, so the rule was refused for any function holding one. Asking which functions those were showed `src/cc/parse.rs` had been **discarding `volatile` entirely** for as long as its dropped-qualifier list had existed: every `volatile` object in every program this compiler had ever built was an ordinary one, which is a miscompile of exactly the code that cannot tolerate it — a memory-mapped register, a flag a signal handler writes. The qualifier is recorded now and the rule asks about it, `-O2` emits **25** lines where no flag emits **26**, and the row is closed on what actually matters: all **450** cases compile, **run** and agree with the control **at both levels**, with 62 of 62 on both sweeps. The criterion it lost twice is still a bad criterion, and it is not the one it closed on.

**And G-13's named cause is fixed, three times over, and the row is still open for a reason now worth stating.** libstdc++'s five core headers used to stop on the first declaration they reach: `bits/memoryfwd.h:64:20: expected a name, found >`, which is `template<typename>` — legal, written constantly by the library, and a name the parser demanded. Three fixes, each the next thing in the way: the unnamed parameter, whose name is **empty rather than invented**, because substitution is by name so an empty one can never match anything on the page where `__T0` would put a name in scope a header could also write; `template<> class allocator<void>;` at `memoryfwd.h:67`, a specialisation declared with no body, reported as a specialisation of a *function* because the parser wanted a `{` before it would believe a class was there; and `typedef basic_string<char> string;` at `stringfwd.h:77`, which failed as *"a typedef needs a name"* about a line that has one, because a forward-declared class **template** was never registered as a template and its `<` read as a less-than. It now stops at `bits/postypes.h:113`, `operator streamoff() const` — and that one is refused **on purpose**: a conversion read and dropped changes which overload wins, everywhere and silently. `tinyxml2.cpp` still compiles throughout. **The row is not closable by a chain of small fixes**, which is worth saying after three of them moved it three files: those headers are the core of libstdc++ as GCC 13 ships it, which means SFINAE, variadic templates, constexpr, noexcept specifications and concepts.

**And on 2026-12-06 Go's own linker ate what we write — G-48.** `emit go` to a `.a` writes a Go object archive — `__.PKGDEF` and `_go_.o`, the format `cmd/internal/goobj` reads — and **`go tool link -importcfg` links it against the real Go runtime for a binary that runs and prints `librarian 7`**, measured on linux/amd64 by the suite and on windows/amd64 by hand with the go1.27.3 toolchain on this machine. `crate::gowrite` writes the object and `crate::gox64` compiles our own register form to amd64 **under Go's ABI**, which differs from `crate::x64` in three ways that matter: a stack check against `0x10(R14)` with a `runtime.morestack_noctxt` tail, arguments in registers, and no `printf` — printing is `runtime.printlock`, `printstring` with a pointer and a length, `printint`, `printunlock`. **Every byte of metadata is computed here rather than copied:** the FuncInfo, the unsafe-point and stack-map tables, the frame's pointer bitmap, a DWARF function DIE with an `R_DWTXTADDR_U1` relocation, a DWARF line program, and the four pc-value tables through a new `crate::gopcln::program` — which **reproduces the control's bytes exactly**, `go tool compile`'s pcsp for the same function being `02071007202f1f010f0900` and ours the same eleven. **Four things the control settled, each of them a refusal from the real linker first.** The first line is compared **as text** and must carry the whole flag string or `cmd/link` says `linked object header mismatch`; its first words name the **target's** operating system, which is why `--go-os` exists and why the probe asks `go env GOOS` rather than guessing, the two toolchains on this machine differing in that one word and nothing else. A metadata symbol must carry an **empty name**, as Go's own objects do, or the linker demands a Go type for `main..funcinfo` and then panics writing the pc tables. And **a text symbol must carry DWARF or `cmd/link` panics** — `trying to get oreader for invalid sym 0` — which is not optional, since `go tool compile -dwarf=false` emits those symbols anyway. **What is still absent is named**, and each piece is refused **by name** with its own reason: reading input, because Go's runtime has no `scanf`; `StrToInt`, because that is `strconv`; floats, because printing one is `runtime.printfloat` and a shortest round trip; string equality, because that is two string headers; arrays and indexing, because the frame's pointer bitmap would have to describe the run; a call to our own function, because that is a second text symbol with its own frame, stack check, pointer map and line table; and a return with a value, because Go's `main` returns nothing. **cgo is still untried.** And the older route is **still there and still as this row first described it**: `emit go` to an executable goes through `crate::x64` and carries no DWARF, no section headers and no Go type for a writable symbol — the archive is the route into a Go build, and the archive is what is measured.

**And on 2026-12-05 the assembler became ours too — G-40.** `crate::asm` reads the assembly **both** code generators in this tree write and `crate::asm::object` writes a relocatable ELF object; `crate::linker::assemble` spawns nothing and has no fallback, so `--assembler` can name a path with nothing at it and the program still links and runs. **The scope was measured before a line was written:** the 317 single-line cases in `src/cc/check.sh` come to 26,026 lines of assembly holding **73 mnemonics in 125 (mnemonic, operand-shape) pairs**, six of which are four fifths of every line — and anything outside the set is refused *by name*, because an assembler that dropped a line it did not understand would write an object missing an instruction and a program that runs. **The control is the platform's own assembler over our own text, byte for byte in `.text` and in `.eh_frame`: 317 of 317 identical in both, none differing, none refused.** It took eleven rounds and found **thirteen defects, and three of them only running the program found** — `.bss` was left out of every object, because asking whether a section's bytes are empty leaves out the one section that has none by definition, so a `static int m[4096]` had no storage, its symbol fell into `.text`, and a benchmark **segfaulted with a `.text` byte-identical to the control's**; and `.loc` was refused, which is not a comment to drop — our own `-g` writes `.debug_line` **empty** with a label at offset zero and leaves the line program to the assembler, as gcc and clang do, so dropping it took a closed row from `gdb` stopping at `dbg.c:15` to `cc -c -g refused the program`, and the assembler builds the DWARF line program itself now. The seven the bytes found: `movq %xmm0, %rax` encoded as `mov %rax, %rax`, so the value never left the vector register; a call to a **global** in the same section with its displacement written in, which cannot be interposed; `lock` before the operand-size prefix instead of after; branch relaxation that started from the **long** form and shrank, settling three bytes too big at *every* jump instead of starting short and growing; a local pc-relative reference left as a relocation; `rep; nop` read as two instructions; and `shr %rdx` by one taking an immediate rather than `d1 /5`. **And four more came out on 2026-12-06, every one of them uncovered by G-17 changing the prologue, which is the argument for a register the whole tree is asked against rather than a suite per component.** `.note.GNU-stack` was dropped with every other `.note` — that section carries no bytes and its *presence* is the message, so without it GNU ld warns `missing .note.GNU-stack section implies executable stack` and gives the program an executable stack: a security property lost to a section with nothing in it. A relocation **suffix was kept as part of the symbol name**, so `puts—PLT` became a relocation against a symbol literally called `puts—PLT` — which linked only because GNU ld strips it back off as a courtesy, and failed outright on `environ—GOTPCREL`; a suffix is a request for a *different relocation* against the bare name, and anything outside the set is refused by name. A **widening from a register** had no encoding at all, because until a local lived in a register every widening had a memory source. **And `.eh_frame` was never written:** every `.cfi_*` directive the C generator emits on purpose was read and dropped, so gdb had been guessing the frame layout for the whole life of this compiler, and the guess stopped being true the day saved registers went in front of `%rbp`. It is built from the directives now, as `.debug_line` is built from `.loc`, with both CIE shapes and one FDE per function — and the part no reading of the format gives you is the padding: each record pads to 4, the **section** pads to 8, and the final record's length counts that section padding.   `tools/gaps.sh`, beside the toolchain, reads **52 closed of 66**, `src/cc/check.sh` 450 of 450 at both levels, `src/cc/sweep.sh` 62 asked and 0 failed, `ARCH=aarch64 src/cc/check.sh` **415 of 436**, and `cargo test` 1073 passed of 1105 — the 31 being 25 `missing::` tests and six `emitter::` cases, of which **twelve** name open rows — G-01 to G-07, G-34, and G-62 to G-65, the thirteenth open row being G-13, whose own test passes because what cargo can ask of it is narrower than what the row claims — and the other 13 `missing::` tests cover rows the suite has closed beside the toolchain and cannot pass in process here because an ELF link needs the platform's own startup files and on this host they are across the WSL boundary, and the six `emitter::` cases want a `cc` on PATH, which Windows does not have. No row is open in the suite while its own test passes. **And on 2026-12-07 one row became two, because the criterion of the first seven could not be met by a right answer:** G-01 to G-07 required `librarian emit` to produce a RUNNABLE ARTIFACT from a median-sized file out of somebody else's tree, and six of the seven files they pick are library or declaration modules — `geometry.rs` is `pub enum` and `impl`, `Charsets.kt` is an `object` of constants, `ExceptionPrompt.d.ets` is `export declare` and no code at all — none of which declares an entry point or ever will, while the rows' own sentences said **READS EVERY BYTE OF A REAL FILE**. `librarian read <language> <file>` is the half that was missing: every token consumed by a reader that understood it, every declaration parsed **and lowered**, and nothing required of the whole. **Nothing was loosened to split them** — the zero-statement refusal that stops a gate over a program's output from passing on an empty file sits exactly where it sat, in each front end's `compile`, which is what `emit` still goes through — and **the artifact question is G-65**, measured the same day over a real file that IS a program: **0 of 7**, four languages refused and three with no runnable program in the corpus at all. **The split closed nothing**: all seven rows ran OPEN with the refusals they already had, because not one of those files ever reached the entry-point gate. **And on 2026-12-08 the question under all seven got a name: what does each language CONSIST of, and how much of it do we read?** Two of the ten front ends are built from the language - `crate::cc` has a preprocessor and a 5,000-line parser, `crate::cs` a 7,000-line binder - and the other seven share one token reader over a subset small enough that the token grammar is the same for all of them. That is a phrasebook, and **nothing in the tree could be asked what was in it**, so the only way to find out was to run a parser and see where it stopped. `src/dictionary.rs` is the vocabulary of all ten - a feature, a smallest whole file that uses it, and a mark **`cargo test` produces by running that file through the front end** rather than by anybody writing it down, so the record cannot drift from the compiler. `librarian dictionary` reads **54 of 124**: the C family 35 of 36, the seven small front ends 19 of 88 - Rust 2 of 12, Java 2 of 13, Python 2 of 13. Writing it found two restrictions no row had, both of them rules the language does not have: Go refuses a function with no result and reads only `print`, never `println`; Java refuses a class with no access modifier. **A mark of `read` is not a working feature** - the file was lexed, parsed and lowered, and reading a `trait` declaration is not implementing traits. **And then the denominator turned out to be mine, so it was replaced by the standards' own.** `tools/grammars.py` reads the published grammar of each of the ten - N1570 Annex A, the C++ working draft's grammar summary, ECMA-334's annex, the Rust Reference, the Swift book's reference manual, the Go specification out of the toolchain, JLS chapter 19, the Kotlin specification's own ANTLR grammar and CPython's `python.gram`, and for ArkTS - which Huawei publishes no grammar for - the community `tree-sitter-arkts` over the `tree-sitter-javascript` 0.23.1 base it extends, which is said out loud wherever the number appears - and emits `src/grammars.rs`: **3,077 productions**, each spelled as its document spells it. Every sample now names the production it reaches and a test fails when that name is in no document, which four of the first 124 were not. **The ten front ends read 54 of 3,077** - c 11 of 126, c++ 12 of 410, c# 12 of 435, rust 2 of 351, swift 3 of 399, go 4 of 166, java 2 of 249, kotlin 3 of 468, python 2 of 192, arkts 3 of 281 - and that is **G-66**, measured the day it went in. It is a floor, because 3,023 of those productions have no sample and a production nobody asked about counts as unread: tight for the seven small front ends, and loose for the C family, whose own 450-case suite asks far more of them than twelve samples do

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
