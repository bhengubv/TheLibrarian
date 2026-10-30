# Experiment 011 — when to derive a key, and what that is worth

Toolchain: `clang 21.1.6`  |  Target: `x86_64-pc-windows-msvc`
Fixture: the `large` Collection — 49 units over one shared header
Every figure is the median of 3 runs.

> ## Gated against this machine's floor, 2026-10-31: 2 of 6 margins survive.
>
> This result's headline is that **every change scenario costs less to decide
> than it avoids**. The harness now measures its own resolution floor - the
> spread of the same 49-unit build repeated 12 times - and reports every margin
> against it. On this machine the floor came out **35%**, and:
>
> | scenario | decide | avoided | margin | |
> | --- | --- | --- | --- | --- |
> | header touched, same bytes | 473 ms | 16690 ms | **+97%** | clear |
> | declaration added | 10783 ms | 16720 ms | **+36%** | clear, barely |
> | struct reordered | 10753 ms | 16260 ms | +34% | **below the floor** |
> | macro changed | 10311 ms | 15198 ms | +32% | **below** |
> | comment added | 10351 ms | 14624 ms | +29% | **below** |
> | inline body changed | 10919 ms | 13950 ms | +22% | **below** |
>
> So **two scenarios pay measurably and four are statements about the machine.**
>
> **What that does not mean.** "Below the floor" is not "does not pay". And all
> six margins point the **same way** - six of six positive - which is collective
> evidence that the direction is real even where no single magnitude is. It is
> weak evidence and not a test: these scenarios share one baseline compile
> figure and their avoided-sets overlap, so they are not independent samples.
> The honest form is that the *direction* is consistent across six scenarios and
> the *magnitudes* are resolvable in two.
>
> **One thing this corroborates.** The floor here is 35% on an 18-second
> workload, where [025](../025-machine-resolution/RESULT.md) measured 21-129% on
> a 1.5-4 second one. A longer build averages the noise down, which is the
> mechanism 025 names and the reason
> [020](../020-replay-measured/RESULT.md)'s 4.53x over 99 commits is far better
> conditioned than any of the rows above.
>
> ## Restated, 2026-10-31: the 11% is a property of this fixture's AST.
>
> This experiment reports serialising the AST as **11% of extraction**, and that
> is correct for the `large` Collection, whose units are five lines and whose
> ASTs are a few KB. It does not hold on a real tree.
> [020](../020-replay-measured/RESULT.md) measured libuv: the AST of a unit that
> includes `windows.h` is **83 MB** on the median unit and 126 MB on the largest,
> `-ast-dump=json` costs **906 ms against a 453 ms parse**, and handling that
> JSON — writing it and reading it back — is roughly **59% of a derivation**. The
> decision below not to build a plugin to buy 11% was right at the time and on
> this fixture; on native code with system headers the plugin is buying most of
> the cost, not a tenth of it.
>
> ## Corrected, 2026-10-29. Read this first.
>
> **The compile arm below was measured through a shell loop and the loop was
> slower than the compiler.** `compile_these` spawns one clang per unit from a
> bash `for`, which costs about 37 ms of MSYS fork per unit on this host — 100 ms
> a unit against the 63 ms that
> [013](../013-concurrency/RESULT.md) measures in process. Everything divided by
> that baseline looked better than it was. Three claims below are withdrawn:
>
> | Claim below | Corrected, in [014](../014-deferred-derivation/RESULT.md) |
> | --- | --- |
> | "A first build pays 62% extra" | **134%**, like for like |
> | "All six scenarios cost less to decide than they avoid" | **The header-change cases lose**, by 7–25% measured fairly |
> | "The exact option pays above a 72% hit rate" | Same bad ratio, equally overstated |
>
> The 62% was never comparable to 013's 90% either: 90% is extraction *divided
> by* compiling, while a cold build does extraction *plus* compiling, so the tax
> is roughly one plus the ratio.
>
> **What stands, unaffected:** the fingerprint index itself; the **0.2%**
> consulting figure, which is an absolute measurement rather than a ratio against
> the bad baseline; the phase decomposition showing parsing is 83% of a compile;
> and the finding that serialising the AST is 11% of extraction, not the bulk of
> it. One clarification on the 0.2%: that is the cost of *consulting*.
> Recognising also restores the object to disk, which 014 measures end to end at
> **14%** of a compile.
>
> Also serial. Every duration below is one unit at a time, and
> [013](../013-concurrency/RESULT.md) shows a real build of this fixture is about
> 2.5x faster.
>
> **And every one of the six scenarios below is a header edit**, which
> invalidates every unit's fingerprint by design — so this table measures only
> the case where the index can answer for nothing. The commonest change anyone
> makes, editing one implementation file, is absent from it, and when it was
> finally measured it came out **4.4x cheaper** than rebuilding
> ([014](../014-deferred-derivation/RESULT.md)). The scenario set was the wrong
> shape, which is a worse defect than the baseline: a bad baseline gives you a
> wrong number, a bad scenario set gives you an answer to a question nobody
> asked.

[Experiment 010](../010-native-interface-extraction/RESULT.md) found interface
extraction for C precise and unaffordable: deriving a key cost about as much as
compiling the unit, so principle 9 fired. This is the attempt to fix that, and
the measurement of what the fix is worth.

**Two results.**

1. **The steady state is fixed.** A build where nothing changed now costs
   **146 ms of deciding against a 4919 ms build — 2%**, and every one of six
   change scenarios costs less to decide than it avoids. Principle 9's first
   condition passes for C.
2. **A first build is not fixed.** It pays **62% extra** to learn 49 keys it
   then has nothing to compare against. Principle 8 says a cold catalogue
   behaves exactly like the status quo, and 62% is not that. Principle 9's
   second condition — that a build recognising nothing is not taxed — still
   fires for C.

## The hypothesis I had, and why it was wrong

010 named two causes for the cost and I recommended attacking the first:
serialising the AST as JSON, since `main.c` produces 12.2 MB of it for nine
lines. The decomposition says that was the wrong target.

```
UNIT                 EXTRACT     WARM   PARSE    WALK   SYNTAX  COMPILE  DUMP KB
src/area.c           58.9 ms   0.1 ms  0.3 ms  0.4 ms  57.3 ms  68.8 ms       35
src/perim.c          56.5 ms   0.1 ms  0.3 ms  0.4 ms  56.5 ms  70.2 ms       34
src/scale.c          57.1 ms   0.1 ms  0.2 ms  0.4 ms  55.3 ms  68.5 ms       30
src/name.c           58.4 ms   0.1 ms  0.2 ms  0.4 ms  57.6 ms  68.2 ms       25
src/main.c          209.5 ms   0.1 ms 75.3 ms  1.0 ms  86.5 ms 102.5 ms    12216

  extract total      440.5 ms
  compile total      378.3 ms
  parse only         313.2 ms   (the compiler understanding the unit, no AST written)
  ours of that       78.8 ms    (reading the JSON back and walking it)
  writing it out     48.4 ms    (extract, less parsing and less our own work)
  the floor          104% of a compile, if the AST were never serialised
```

`SYNTAX` is `-fsyntax-only`: the compiler understanding the unit, with no AST
written and no code generated. It is **313 of 378 ms — 83% of a full compile.**
Code generation on these units is the cheap part.

So serialising costs 48 ms of a 440 ms extraction, and an implementation that
never serialised anything would still cost 104% of a compile. **The eliminable
overhead was 11%, and the floor was above 100% without it.** Had I gone
straight for libclang, as I recommended, I would have taken on a C API
dependency to buy 11% of a number that needed to fall by 99%.

The right lever was somewhere else entirely, and the decomposition is the only
reason I know that. This is the third time in this project that instrumenting
beat reasoning — the others being Assessments shelling out to PowerShell and the
`dotnet --version` call that was 100x of a recognition.

## What the fix is

Stop asking the compiler.

A key is a deterministic function of the bytes it was derived from — which
010's gate 0 checks on every run — so a hash of exactly those bytes determines
it. The catalogue now remembers `fingerprint → key`, and the compiler is asked
only when the fingerprint misses.

The fingerprint covers the unit's own source, every project header, and the
declared environment. It is **deliberately over-broad**: finding out which
headers a unit actually includes costs a compiler process, which is the cost
being avoided. The consequence is stated rather than discovered — editing any
project header invalidates every unit's fingerprint.

One detail worth keeping. The first version hashed every header *per unit*,
which made the cheap path O(units × headers): **5.6 ms a unit**, invisible on a
fixture with one header and fatal on a tree with thousands. Hashing the header
set once per build and folding in a single digest took it to **0.14 ms** — a 40x
difference that came from fixing the shape rather than the constant.

## The steady state

```
  deciding, nothing remembered   3093 ms   (49 keys derived)
  compiling all 49 units         4919 ms   (median of 3)
  so a first build pays            62% extra to learn the keys

  deciding again, nothing changed 146 ms   (every key from the index)
  a build pays for asking: 2% of a full build
```

Per unit that is **0.2% of a compile, 439x cheaper than deriving the same key.**
For comparison, C# recognition is 4.2 ms against a 5554.9 ms compile — 0.08%. C
is now within a factor of three of the language that hands you an interface
artifact, having started two orders of magnitude away.

## Per scenario: is deciding cheaper than what it avoids?

`DECIDE` is the wall time of a pass that computes all 49 keys and reports which
moved. `AVOIDED` is the wall time to compile the units the timestamp rule would
rebuild and identity would not. Both measured; nothing modelled.

```
  SCENARIO                   MOVED     DECIDE    AVOIDED    TIMESTAMP  VERDICT
  header touched, same bytes 0 of 49   131 ms    5060 ms    4919 ms    pays
  comment added              0 of 49   3201 ms   5092 ms    4919 ms    pays
  declaration added          0 of 49   3149 ms   5058 ms    4919 ms    pays
  struct reordered           8 of 49   3141 ms   4239 ms    4919 ms    pays
  macro changed              8 of 49   3153 ms   4174 ms    4919 ms    pays
  inline body changed        4 of 49   3071 ms   4573 ms    4919 ms    pays

  scenarios that pay    6
  scenarios that lose   0
```

**Every scenario pays.** The narrowest margin is 32%, against a compile spread
measured at 23% of its median in [008](../008-c-determinism/RESULT.md) — so the
margin clears the noise, which a single run would not have established. The
first run of this harness reported a 25% margin on that row, which is exactly
the kind of figure that should not be quoted.

**The first row is the one the timestamp rule exists to get wrong.** `touch` a
header and its bytes are identical; Make rebuilds all 49 units because the
header is newer. Identity spends 131 ms, rebuilds nothing, and is **39x
cheaper**. No fingerprint moved, so no compiler ran at all.

The other five pay differently. The header's bytes really changed, so every
fingerprint misses and all 49 keys are derived — 3.1 s of deciding. That buys
between 4.2 and 5.1 s of avoided compiling. A 1.3–1.6x win, which is real and
much smaller than the first row, and the reason is the fixture: these units
compile in roughly the time it takes to parse them. **A translation unit of
ordinary size compiles for far longer than it parses, so the margin on real
code should be wider — and this Collection cannot show that.**

## What is still broken

**A first build pays 62%.** Principle 8 is explicit that a cold catalogue
behaves exactly like the status quo, and `librarian measure`'s principle 9
verdict puts the limit at 25% for exactly this case. C fails it.

The cause is structural rather than incidental: the object and the AST come from
two separate compiler invocations, so a cold build parses every unit twice —
once to compile it and once to key it. An in-process design would produce both
from one parse. That is the first argument in this project for owning the front
end that rests on a measurement rather than on principle 4 alone.

It is also the first place where the honest answer is "this is not fixed", with
a number, rather than "the cause is known". The cause being known is what
experiment 010's result already said, and saying it again is not progress.

## What this does not show

- **A real tree.** Six synthetic scenarios on 49 generated units. The margins
  are set by the parse-to-compile ratio, which is 0.83 on this fixture by
  construction, and the whole point of item G is to measure it where it is real.
- **Linking, or any build that does something other than compile.** `AVOIDED`
  counts compiles. A real build also links, generates, copies and tests.
- **Two units disagreeing about a header.** No `-D` on the command line and no
  `#if` in the Collection, so the case where the same header means different
  things to different units is untested — and that is the case the over-broad
  fingerprint would handle worst.
- **Concurrency.** Every figure is one unit at a time. A build that compiles 16
  units at once changes the arithmetic of both halves, and not necessarily by
  the same factor.
- **The first build.** Measured, reported as a failure, not addressed.

## Run it

```bash
bash experiments/011-when-to-derive/run.sh
```

Needs `cargo build --release` first, plus `clang`, an MSVC toolset with headers
and a Windows SDK. Override `CLANG`, `VCTOOLS`, `WINSDK` or `SDKVER` to point it
elsewhere. It writes only to `$TMPDIR/librarian-011`.
