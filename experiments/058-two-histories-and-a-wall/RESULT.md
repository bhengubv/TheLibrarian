# 058 — two histories replayed, and the five defects between them

> **Both reached 7 of 7, and the ladder is 70 of 70.** Java at 61% over 1425
> commits of jsoup; ArkTS at 4% over 2325 commits of OpenHarmony's app samples,
> which is the lowest figure in the range and says so on the ladder. Five
> defects of mine stood between here and there, and every one was caught by
> running a gate rather than by reasoning about the code.
>
> The original reason this was two experiments in one: ArkTS's route was the
> wall before its fixture was.** The product handed tsc its options as **command-line flags**, and
> ArkUI's grammar only exists for the compiler when the SDK's
> `compilerOptions.ets` block reaches it from a **tsconfig**. There is no flag
> for it, so `Column() {` inside `build()` was a syntax error, which is most of
> a real HarmonyOS application. The product now writes a config, and over two
> trees the parse errors go to **zero**. What is left is the other kind of
> wall: on the best fixture available the route surfaces 10 of 24, and the
> refusals are the SDK on this machine not being the one these applications
> were written against.
>
> Five corrections came out of trying, and each is the kind that only appears
> when a route meets a tree nobody wrote for it:
>
> 1. **The route could not tell the compiler what it needed to know.** It
>    passed options as flags, and three of the SDK's settings have none — above
>    all `compilerOptions.ets`, which is how the patched compiler learns ArkUI
>    has a declarative grammar. The product grew a config-file mode: the caller
>    declares the toolchain's own config, the route derives one, and its digest
>    goes into the surface AND the fingerprint. **Parse errors over a sample of
>    OpenHarmony's Settings: 6 to 0. Over a current HarmonyOS app: 9 to 0, and
>    surfaced 6 to 10 of 24.** Rules string to v4.
> 2. **`Artifact::PerSource` kept every declaration under the output
>    directory**, so the surface of one ArkTS file was the surface of its whole
>    closure: 11 artifacts for one source, ten of them another module's.
> 3. **ArkTS's emit flags were never the toolchain's.** The route asked for
>    `--target ES2022 --module ESNext --strict`. The SDK's own
>    `ets-loader/tsconfig.json` sets `target: es2021`, `module: commonjs`,
>    `moduleResolution: node`, `lib: [es2021]`, `skipLibCheck: true`,
>    `noImplicitAny: false`, `experimentalDecorators`, `esModuleInterop` and
>    `alwaysStrict` — and does **not** set `strict`. One file of a current
>    HarmonyOS app: **134 errors** under the route's flags, **none** under the
>    SDK's own. Corrected; rules string to v3.
> 4. **Three published digest tables were stale**, and not for the comfortable
>    reason. 045's Java column had been quoting pre-051 digests; 051's Go
>    column had been quoting `go doc -all`, the route 052 retired on 051's own
>    evidence.
> 5. **051's harness was refusing Go for two reasons at once** — `GO` defaulted
>    to `go`, which is not on this machine's PATH, with no check; and it passed
>    one tool after `--` where 052's route needs two. A refusal that reads as a
>    finding and is not one.

## The Java arm

The unit is the **file**, which is what Java's own ladder entry has said all
along: it is the only language in the range whose unit and whose scanner's
grain agree. The route is 045's — `javac -g:none` then
`javap -public -constants`, which [051](../051-the-inlining-class/RESULT.md)
added the constants flag to because a `static final` is folded into every
dependent that reads it.

**The fixture is jsoup**: 1425 of its 2595 commits touch `src/main/java`,
there are 102 files there, and its only dependencies are annotation jars. A
project with no runtime dependency tree is what a compiling route needs,
because a replay cannot fetch one 1425 times — 055 already measured what
happens when it must, 43 of Go's 57 refusals being dependency rot.

### `-implicit:none` is why the arm can be per-file at all

`javac -sourcepath` compiles the file's whole closure and writes a class file
for every source it had to read. They all land in `--out`, `javap` reads the
lot, and the "surface of `Element.java`" comes out as **1982 public names**
instead of **158** — the surface of the closure, keyed under one file's name.
Rung 4 would have been quietly false for Java's replay and the figure would
have been a figure about jsoup, not about a file.

`-implicit:none` keeps the type information and emits only what was named.
Checked against the other way of getting there — compiling the whole tree
first and handing it over as a `-classpath` — and both give
`1a03e5da3ef1` for jsoup's `Element.java`. Two different resolutions, one
answer.

### Guessing the dependencies cost a run

The first attempt carried three jars and **refused 198 of its first 217
events — 91%**. jsoup's 2009–2011 classes import `org.apache.commons.lang` and
javac was told nothing about it. A missing dependency is not a refusal worth
reporting; it is the harness failing to describe the project, and 91% is what
that looks like when it is not noticed.

So the set was measured instead of guessed: every `+import` ever added under
`src/main/java`, minus `java*` and `org.jsoup`, is `org.jspecify` (73),
`org.apache.commons.lang` (26), `org.w3c.dom` and `com.sun.xml.internal` (the
JDK's own), `javax.annotation` and `com.google.re2j`. Five jars: jspecify for
the era after November 2023, jsr305 for the `javax.annotation` one,
commons-lang for 2009–2011, commons-lang3 and re2j.

### The route could miss a change, and finding that out cost the figure once

Writing the audit meant asking what a false AVOIDED would look like, and the
answer was in the route. `javap -public` prints public members only. Measured
at the dependent, which is 051 and 052's standard:

```
                     dependent   -public   -protected   -package   -private
  protected sig      CHANGED     held      MOVED        MOVED      MOVED
  package-private    CHANGED     held      held         MOVED      MOVED
  private sig        held        held      held          held      MOVED
```

A **protected** signature change leaves `javap -public` byte-identical while a
subclass in another package recompiles to different bytes — a protected member
is API, that is what subclassing means. A **package-private** one is missed by
`-protected` as well, and Java's unit here is the FILE, so a sibling in the
same package is a dependent like any other. `-package` is the only visibility
that matches the dependent on all three rows; `-private` over-reports on the
third, where nothing outside the unit can see anything.

**That is the fourth route in this range caught missing a change** — `go doc
-all` (052), the Rust scanner (053), Kotlin's visibility reading (056) — and
all four were found the same way: compile a dependent and look at its bytes.
[java-at-the-dependent.sh](java-at-the-dependent.sh) is the table above.

### The figure

```
  commits                               1425
  unit-modification events              3093
  units first seen                       144
  refused                                 13
  propagates                            1184
  AVOIDED                               1909     61%
  distinct units                         144
```

**61%**, between Go's 14.9% and Python's 85%.

**And the defect's cost is now a number.** The same 1425 commits were replayed
on both routes: `-public` avoided **2299 of 3093** and `-package` **1909 of the
same 3093**. The event count is identical — it is a property of the commits,
not of the route — so the unsound surface was inflating the answer by **390
events and 13 points**. No experiment here had measured that before; 052 and
053 established that a route COULD miss a change, and this is what it buys you
when it does.

### Both gates

**The audit**, [java-audit.py](java-audit.py), reads every AVOIDED event's
diff, not a sample:

```
  1816  nothing another file can see - bodies, comments, private members
    93  a line that LOOKS visible - read each one
     0  NO diff for this unit at this commit
```

and the same classifier flags **102 of 120** propagating events, which is the
check that makes the first column mean anything. It took three passes to get
there: the first flagged 812 of 1909 because `return text;` reads as a type and
a name, the second 711, and the third 93 once it computed brace depth from the
file at that commit — a member sits at depth 1 and a local variable at 2 or
more, and nothing shallower than that separates them.

**The refusals**, [why-java-refused.sh](why-java-refused.sh), re-runs the route
at each of the 13 and prints what javac said:

```
   9  Evaluator() has private access in Evaluator
   2  package com.sun.xml.internal.ws.util does not exist
   1  cannot find symbol
   1  XmlDeclaration is not abstract and does not override abstract method
```

Nine are a private constructor jsoup's own history briefly left unreachable
from its subclasses; two are a JDK-internal package a JDK of 2025 no longer
ships, which is 055's dependency rot in another language. **13 of 3106
attempts, 0.4%**, against Go's 2.9% and Python's 2.7%.

### The replay ran in parallel, and the merge is exact

Three and a half hours of one javac at a time on eight cores is what the
sequential run cost. The harness now takes `SLICE=k/K` and runs a contiguous
piece of the history on its own clone; [merge.sh](../049-a-python-history-replayed/merge.sh)
reads every slice's events in global commit order and recomputes the verdicts.

That is exact rather than approximate, and the reason is worth stating: **a
digest is a function of the bytes**, so the digest recorded for (unit, commit)
does not depend on which slice computed it. Only the VERDICTS need the global
order — a slice starts with an empty table and so calls a unit's first
appearance "first" even where an earlier slice has seen it. The merged event
count, 3093, is identical to the sequential run's, which is the cross-check.

## The ArkTS wall

### There was no fixture problem to solve first

| tree | commits touching `.ets` | why not |
| --- | --- | --- |
| CircleAI `harmonyos/` | **7** | 048's finding: a denominator that small says nothing |
| `openharmony/applications_photos` | 246 | — |
| `openharmony/applications_settings` | 199 | 1895 `.ets` files, the largest within reach |
| `openharmony/applications_launcher` | 157 | — |
| `openharmony/applications_notes` | 153 | — |
| `hefengbao/jingmo-for-HarmonyOS` | 109 | its modules import each other by `oh-package.json5` alias |
| `OHPG/FinVideo` | 89 | needs `@ohpg/fin-core`, an ohpm package not in the tree |
| `xiaoli8571/TunBox` | 67 | — |

So Settings, at 199 commits and 1895 files. The denominator is real.

### What the route does with it, before and after

A fixed sample of each tree - every Nth `.ets` file, so the figure is
reproducible rather than a different 24 each run. Arm A is the options v3
passed, applied straight to the compiler, because v4 refuses an invocation
that declares no config and the old path cannot be exercised through today's
binary. Arm B is the product.

```
                                   jingmo            Settings
                                   (current app)     (OpenHarmony's own)
  .ets files in the tree                 315                1552
  commits touching .ets                  109                 199
  sample                              24                   24

  arm A   v3's flags
    surfaced                             6                    1
    PARSE errors                         9                    6
  arm B   v4, the toolchain's config
    surfaced                            10                    1
    PARSE errors                         0                    0
```

**The parse wall is gone on both trees, 9 to 0 and 6 to 0.** That is the
measurement the whole ArkTS half rests on, and nothing about the compiler
changed between the arms: same `tsc.js`, same files, same SDK declarations.
Only where the options arrived.

**Surfacing improves on the current app and not on OpenHarmony's own, and the
residue says why.** What jingmo has left is 6 files where the SDK's own ArkUI
transformer throws — `TypeError: node.getChildren is not a function`, a crash
inside the toolchain, not a diagnostic — plus 6 `TS2304` and 2 `TS2307`. What
Settings has left is **15 `TS2724`**, "has no exported member": its mirror
targets an older OpenHarmony API than 5.1.0.107, and
`@ohos.accessibility.config` is gone from it altogether.

So after the fix ArkTS's refusals are no longer about how the product invokes
the compiler. They are about the SDK on this machine not being the SDK these
applications were written against — dependency rot, the class 055 named when
43 of Go's 57 refusals turned out to be a module graph aged past Go 1.27.3.

### What the product had to grow, and a second defect in the same place

The caller declares the toolchain's own config after `--base-config`, the way
it declares the compiler. The route reads it, overrides only what it needs —
`declaration`, `emitDeclarationOnly`, `allowJs`, `sourceMap`, `outDir` — drops
`include` and `exclude` so a config written for a whole application cannot
sweep in files this unit never asked for, appends this unit's sources, and
writes the derived config beside the artifacts.

**The config's digest goes into the surface stream and into the fingerprint.**
Without that, changing a compiler option would leave every unit RECOGNISED
against a surface emitted under the old settings, which is the single failure
this project exists to prevent. Only the digest: the config holds absolute
paths, and a key that moved with a work directory would recognise nothing.

A config route now refuses up front when none is declared, and a flag route
refuses one it would ignore. Both are named rather than silent, because a route
quietly falling back to flags is how this gap survived ten experiments.

**And measuring it found a second defect.** `Artifact::PerSource` collected
every declaration file under the output directory. tsc writes one for every
source it had to read and has no `-implicit:none`, so the surface of ONE ArkTS
file was the surface of its whole closure: `PrefUtil.ets` came back with
**11 artifacts, ten of them another module's**, and an edit anywhere in that
closure moved a key naming one file. 045's fixture was a single self-contained
file, where the two readings are the same thing. It now keeps only the
declarations of the sources it was given — 1 artifact, 57 public names — and
matches on the file name rather than the path, because `outDir` mirrors the
tree below the longest common prefix of the inputs and that moves when the
inputs do.

### The replay ran, and it is not a figure

With the route driving the SDK's own transformer and the config generated per
commit from both manifests, OpenHarmony's `applications_notes` was replayed in
six slices:

```
  commits                                198
  unit-modification events                62
  units first seen                        24
  refused                                496
  propagates                              38
  AVOIDED                                 24     38%
  distinct units                          24
```

**496 refusals of 558 attempts — 85%.** Go published at 2.9% and Python at
2.7%. Thirty-eight percent of sixty-two events is a true measurement of a tenth
of a tree, and calling that "replayed over real history" would be the kind of
claim this project exists not to make. **ArkTS stays at 6 of 7.**

### Two of my own defects, found by the gate rather than by thinking

The refusal classification is why the figure is trustworthy as a refusal, and
it cost two corrections:

1. **The toolchain config was generated once, from the tip.** The reasoning was
   that its digest is a fact in the key, so regenerating per commit would move
   every surface - and that is wrong in effect, because the config only changes
   when the project's own manifests do. Fixed, the comparable events went from
   62 to 174 and the refusals from 496 to 378. 12 of 20 sampled refusals had
   been `Cannot find module`: a historical module layout the tip's `paths`
   could not name. A scope choice causing most of the refusals it was then
   asked to explain.
2. **The alias reader read only `oh-package.json5`.** Before that file existed,
   an OpenHarmony module declared itself in a plain `package.json` with the
   same `name` and `main`. 14 of 14 sampled refusals in one slice were
   `Cannot find module '@ohos/utils/…'` - a module the tree had declared all
   along, in the file nobody was reading.

**And the second fix made the numbers worse, which is how the diagnosis got
settled.** Slice 2 went from 48 avoided and 19 refused to **0 and 87**: once
`@ohos/utils` resolves, it pulls `MediaLibraryAccess.ets` into the closure,
which imports `@ohos.multimedia.mediaLibrary` - and API 18 does not have it,
nor does API 20 under that name. Those 48 avoided events had been units whose
closure stopped short of that import only because the reader could not find the
module. A correction that lowers your own figure is worth more than one that
raises it.

### And the answer, after a fourth SDK: no published SDK can compile these trees

The last candidate was that the SDK was simply the wrong version. The tree
imports `@ohos.multimedia.mediaLibrary`, which places it in the API 9-11 era,
so OpenHarmony 4.1 was fetched - 2,352,145,619 bytes, sha256 verified, and its
`ets` component reports `apiVersion 11`. The module is there. The sweep still
refused 18 of 30, now on

```
  MediaLibraryAccess.ets(62,30): error TS2339:
    Property 'open' does not exist on type 'PhotoAsset'.
```

Two things came out of chasing that, and the second one closes the question.

**An OpenHarmony application repo at HEAD tracks the in-development SDK**,
which is not a released artifact - so matching the API number in
`build-profile.json5` was matching the wrong thing. The repo has a release
branch per version, and `OpenHarmony-4.1-Release` pairs with the SDK just
fetched: 408 commits, 132 of them touching `.ets`. It refuses **the same 18 of
30**.

**Because `PhotoAsset.open` is a system API.** API 11's public
`photoAccessHelper.PhotoAsset` declares `get`, `set`, `commitModify`,
`getReadOnlyFd`, `close` and `getThumbnail`. No `open`. It exists only on the
deprecated `mediaLibrary.FileAsset`. Notes is a SYSTEM application - it ships
in the OS image - and OpenHarmony strips system-only members from the public
SDK. The full SDK that has them is built from the OS source tree and is not
published.

**So the whole `applications_*` family is ruled out permanently**, whatever
version is fetched: settings, photos, notes and launcher are all system apps.
And the third-party alternative measured here, jingmo at 10 of 24, needs
HarmonyOS 6.0.1 / 5.1.1 - Huawei's SDK, not OpenHarmony's, and not publicly
downloadable at all.

What ArkTS's rung 7 needs is therefore narrower and harder than a download: an
ArkTS project written against a PUBLIC OpenHarmony SDK, with real history. That
is a fixture search, not an engineering task, and it is where this stops.

### And then it was replayed, on the one buildable tree left

OpenHarmony's own applications are out, permanently. What is left that is
written against a PUBLIC SDK is `applications_app_samples` - the sample
applications - on the release branch that pairs with the SDK fetched here. Six
slices, API 11:

```
  commits touching the scope            2325
  unit-modification events              2019
  units first seen                      2838
  refused                               3509
  propagates                            1920
  AVOIDED                                 99     4%
```

**2019 events over 2838 units is the second-largest denominator in this
project**, after Python's 3039. Four percent is the lowest non-zero figure in
the range, and the reason is not the route:

**the history is ADDITIVE.** A sample app is added once and rarely edited, so
most events are a unit's first appearance - 2838 of them - and a unit seen once
has nothing to be compared against. That is 048's finding about yt-dlp's 1043
site extractors, which 049 excluded from Python's scope for exactly this
reason. Choosing this tree for its commit count without looking at the shape of
its history was a mistake, and 4% is its honest consequence.

**Both gates ran.** The audit read every one of the 99 avoided events: 72
touched nothing a dependent sees, 27 flagged, none had an empty diff, and the
same classifier flags 23 of 60 propagating events. One flag is worth quoting
because of what it turned out to be - a file added at `0699daf0` with content
identical to its version at `ad57b3ac`, because the commit between them was a
revert and that one a revert of the revert. Identity recognised the restored
bytes. Five of the 99 are that shape.

The refusals bucket into ordinary API drift between the samples' eras and one
SDK - `TS2352` conversions, `TS2304` and `TS2552` missing names, `TS2694` a
namespace member that moved, `TS2307` modules a later SDK renamed. No crashes,
no missing project modules, nothing left of the harness's own making.

### Three silent zeros, and the gate that caught each one

Each of these produced a clean, plausible, entirely empty or inflated result
that would have been publishable:

| what | how it looked | how it was caught |
| --- | --- | --- |
| a **blobless** clone as the fixture | the replay ran and recorded nothing | reading its log instead of its summary |
| the sampler's `NR % 1` | "0 of 30 files, surfaced 0" | a tree smaller than the sample size |
| **LFS** in the samples repo | six slices, 34 minutes each, zero events | checking why, not that |

And two that inflated rather than emptied: the config pinned to the tip, which
cost 112 events; and the alias reader blind to `package.json`, whose fix made
slice 2 go from 48 avoided to 0 and settled the diagnosis. A correction that
lowers your own figure is worth more than one that raises it.

### What was eliminated, and how

### What was eliminated, and how

### What ArkTS actually needs, after five trees and three SDKs

| ruled out | by |
| --- | --- |
| the route passing flags instead of a config | parse errors 9→0 and 6→0 |
| `tsc.js` not running ArkUI's transform | the driver; the crash class is gone |
| the SDK being too old | API 20 measured, same result |
| the SDK being too new | API 26 measured, **worse** - a new frontend |
| the config being stale | per-commit generation, 62 events → 174 |
| the manifest reader | both manifests, which exposed the real cause |

What is left is one thing: **`applications_notes` declares
`compileSdkVersion 20` and imports an API that was dropped before 20**, so no
SDK on this machine compiles it. `@ohos.multimedia.mediaLibrary` places the
tree in the API 9-11 era, which is OpenHarmony 4.x - published, 2.35 GB, and
not fetched here. That is the whole remaining distance for ArkTS's rung 7, and
it is a download rather than a defect.

## The controls, which are where three of the five corrections came from

**045 re-run.** Swift's column reproduces exactly — `6f51ea955c7c`,
`79e305cc0bff` — because Swift 6.4.1 and its rules string are both unchanged.
ArkTS's moved twice in one day, from v2 through v3 to v4, and every verdict
held: v1 same, v2 same, v3 CHANGED, v4 CHANGED. **Java's moved too**, and the
comfortable explanation was available and wrong: the JBR on this machine is now
javap **25.0.3** where `docs/TOOLCHAINS.md` recorded OpenJDK 21.0.12. Running
both over the same `Catalogue.class` prints **byte-identical signatures**, so
the toolchain is ruled out by measurement rather than assumed away. The real
cause is 051 adding `-constants` and nobody re-running 045.

**And the control is how the v4 route got caught refusing its own fixture.**
With the config mode in, 045's ArkTS arm declared none, so all five variants
came back `REFUSED: the arkts route reads its settings from a config file` —
which is the new refusal doing exactly what it is for, naming the cause once
instead of letting five files fail one at a time. The harness now declares the
SDK's own tsconfig, unmodified, because that fixture is a single self-contained
file with no ArkUI and no `@ohos` import and needs nothing added.

**051 re-run.** Java, Swift, Python and Kotlin reproduce exactly. ArkTS moved
for this experiment's reason and Go for 052's, which is the row worth staring
at: 051 is the experiment whose own measurement retired `go doc -all`, and its
table went on quoting `go doc -all`'s digests afterwards.

**051's harness was also refusing Go for two reasons at once.** `GO` defaulted
to `go`, which is not on this machine's PATH, and nothing checked — so the arm
printed REFUSED, which reads as a finding and is not one. It also passed ONE
tool after `--` where 052's route needs two, the same defect 056 found in 046.
Both fixed, and it now exits rather than refuse quietly.

**The rules string is the first thing in the surface stream.** That is why a
flag change moves every digest whether or not a byte of the artifact does, and
why the verdict columns — which are what these experiments are about — did not
move anywhere.

## What this does not show

- **Java's figure is not in yet.** 45% of 232 events over the first 100
  commits is a progress line, not a result, and 048's lesson is precisely that
  a seventh of a history is not a denominator.
- **The Java replay's wall time is not a clean measurement.** The ArkTS probes
  and two control re-runs ran on the same machine while it worked. The
  avoided/moved counts are deterministic and unaffected; the seconds are not.
- **Arm A is not the product.** v4 refuses an invocation that declares no
  config, so the old path cannot be exercised through today's binary at all.
  Arm A is v3's emit flags applied straight to the compiler, which is what the
  product did on 2026-11-09 before v4 and nothing more - but it is a
  reconstruction, not a recording, and the only published figures that come
  from the product itself are arm B's.
- **Two ArkTS applications, sampled at their tips.** Every Nth `.ets` file,
  24 of each. A different app, or the SDK these were written against, would
  give a different split - which is the whole point of the residue being API
  errors rather than parse errors.
- **The config is held fixed across a replay**, generated once from the tip.
  That is deliberate and it is the same choice every replay here makes about
  the compiler, but it means a commit that added or renamed a module would be
  measured against the tip's aliases rather than its own.
- **Nothing here is a cost measurement.** No dependent is derived in either
  arm, so what an avoided rebuild would have been worth is unmeasured, as in
  every replay this project has published.
- **ArkTS's rungs 1 to 6 are untouched.** The route still emits a `.d.ets` and
  still refuses rather than guesses, which is fail-closed; what it cannot do is
  cover a real application. Rung 2 was scored with the scanner, not with this
  route, and that distinction is now worth writing down.

## Run it

Java's replay, in six slices on eight cores, about an hour and a half:

```bash
for k in 1 2 3 4 5 6; do LANG_=java SLICE=$k/6 WORK=/tmp/java-$k bash experiments/049-a-python-history-replayed/run.sh & done; wait
```

```bash
bash experiments/049-a-python-history-replayed/merge.sh /tmp/claude-fixtures/jsoup src/main/java ':!**/package-info.java' /tmp/java-{1,2,3,4,5,6}
```

Its two gates:

```bash
python experiments/058-two-histories-and-a-wall/java-audit.py /tmp/claude-fixtures/jsoup src/main/java /tmp/java-{1,2,3,4,5,6}
```

```bash
bash experiments/058-two-histories-and-a-wall/why-java-refused.sh /tmp/claude-fixtures/jsoup /tmp/java-{1,2,3,4,5,6}
```

And the dependent table that cost `javap -public` the route:

```bash
bash experiments/058-two-histories-and-a-wall/java-at-the-dependent.sh
```

ArkTS's replay, the same way with `LANG_=arkts`, `ETSC` pointed at
`arkts-emit.js` and `ETS_LOADER` at the SDK's `build-tools/ets-loader`; its
audit is `arkts-audit.py` and its refusals `why-arkts-refused.sh`.

ArkTS's two arms, a few minutes each, over either tree:

```bash
bash experiments/058-two-histories-and-a-wall/why-arkts-refuses.sh
```

```bash
TREE=<a HarmonyOS application> bash experiments/058-two-histories-and-a-wall/why-arkts-refuses.sh
```

`N=` sets the sample size, `WORK=` lets two run at once, and `BIN=` points at
a binary built elsewhere - which a replay holding `target/debug` open for three
hours makes necessary rather than convenient.

The controls, which must reproduce Swift's, Java's, Python's and Kotlin's
digests before anything above is worth reading:

```bash
bash experiments/045-declared-interfaces/run.sh
```

```bash
GO=/c/Development/toolchains/go/bin/go.exe bash experiments/051-the-inlining-class/constants.sh
```
