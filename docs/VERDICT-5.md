# Plan 5 — the verdict

[Plan 5](PLAN-5.md) had one question and five routes to it:

> **Can a derivation cost less than a compile?**

**No — and the question was the wrong shape.**

## The five routes, measured

| | route | measured | |
| --- | --- | --- | --- |
| **A** | one extraction per header | removes **4%** of a derivation | [026b](../experiments/026-native-extractor/RESULT.md) |
| **B** | discard the unread JSON | capped at **228–266%** of a compile | [028](../experiments/028-discard-unread/RESULT.md) |
| **C** | a precompiled header | **raises** the ratio, 80% → 94% | [027](../experiments/027-precompiled-header/RESULT.md) |
| **D** | Linux | the FAIL is **not** platform-specific | [022](../experiments/022-linux-derivation/RESULT.md) |
| **E** | the plugin | **closed** on the available toolchain; the route around it is **95–123%**, not the 39–88% first published | [026](../experiments/026-native-extractor/RESULT.md) · [030](../experiments/030-publish-cost/RESULT.md) |

The bar is `D < C(1 − R/S)` — **0.77 of a compile** over libuv's shared-header
commits. Nothing available without an environment decision comes near it.

Item **F**, re-measuring over 020's 99 commits, is **moot**: no route delivered
a change worth re-measuring. Recorded rather than quietly dropped.

## The four criteria, written before the work

### A header's published surface is not a property of the header — does not fire

[019](../experiments/019-libuv-replay/RESULT.md) measured it across 37 units and
[026](../experiments/026-native-extractor/RESULT.md) confirmed it on a second,
independent scheme: **963 published names, 0 rendering more than one way, across
44 libuv units.** Item A failed for an entirely different reason — what sharing
the surface removes is the walk, and the walk is 4%.

**And a third scheme found what both gates missed.**
[031](../experiments/031-clang-plugin/RESULT.md) extracts the same surface from
inside the compile and disagrees with 026 on **43 of 44 units** — one-sided, 5
names 026 publishes and the plugin does not, 0 the other way. They are names
like `enum (unnamed at /path/uv.h:874:1)`: **a published key carrying an
absolute path and a line number**, which moves when a header is reordered. 017's
fourth defect, fourth recurrence, and 026's `scrub_positions` never runs on the
published *name*.

The methodological point is the durable one. 026's gate is a **consistency**
gate across units, and every unit sees the same path and line, so every unit
agrees and the gate passes. **A consistency gate cannot detect a defect that is
consistent.** Only an independent rendering could, which is the argument for
three schemes stated as a measurement rather than a principle.

### Break-even is not reached — **fires**

This is the FAIL, and it is the plan's subject. A derivation is **269% to 445%**
of a compile through the JSON scheme and — restated by
[030](../experiments/030-publish-cost/RESULT.md) — **95% to 123%** through the
standalone extractor on a unit of libuv's median size. The bar is 77%.

**The 39–88% first published here was the wrong binary.** It is `extract.c`,
which parses and counts; a derivation has to produce a key, which is
`publish.c`. The extractor does not straddle the bar on a typical unit. It
fails it, at every optimisation level, and the **parse alone is 78–94% of a
compile** there — so no improvement to this project's code can bring a
standalone tool under the bar. It clears only on large units at `-O2`.

### The fix costs precision — does not fire

[026](../experiments/026-native-extractor/RESULT.md): **31 moved, 3 wasted, 0
wrong** over the same 290 decisions 010 measures, against 010's 30/2/0, with the
245-decision large fixture **exact**. Whatever is wrong with the economics,
nothing was traded away to get them.

### The only route left is a toolchain this project cannot assume — **fires, and has since been overtaken**

The plugin is the only route that reaches the bar, and it needs an LLVM built
with `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS`. On Windows that is an ABI dead end
against the `+Asserts` toolchain in use; on Linux it is an ordinary cmake build
of hours and tens of GB. So the claim narrows the way this criterion
anticipated: **it holds for trees whose toolchain is ours to pin.**

> **The toolchain was then built, and the criterion reads differently.**
> [031](../experiments/031-clang-plugin/RESULT.md): `llvmorg-21.1.6`, Release,
> X86 only, **941 MB of build output and about two hours on 8 cores**, exporting
> **26529** clang symbols against the prebuilt's 0. That is not a toolchain this
> project cannot assume; it is an afternoon. What the criterion correctly named
> is that the claim holds only where somebody is **willing** to pin a toolchain
> — which is a smaller promise than "native", and still true.
>
> And the plugin measures **8–13% of a compile** against the 77.1% bar, with the
> object **byte-identical** on 3 of 3 units with it loaded. 030's 9–34%
> prediction was right, which is the first time the route arithmetic has been.
> There is still **no replay**, so `D < C(1 − R/S)` on real history remains
> unmeasured for this route and this verdict's FAIL is not yet overturned.

## The finding that outlives the plan: identity competes with the denominator

Plan 5 spent five items trying to shrink `D`. 027 measured the thing that makes
that the wrong target.

**A precompiled header made libuv's median unit compile 44% faster and its
extraction only 34% faster, so the ratio went from 80% to 94%.** A unit that was
straddling the bar failed it — not because deriving got worse, but because
compiling got better.

`C` is on the **right-hand side of the inequality**, and this project does not
control it. Every improvement to a compiler raises every ratio in this
repository with none of our own measurements changing: a faster front end,
cached header parsing, module maps, better hardware on the compile path.

It cuts the other way, and that is the usable half. **A tree whose compiles are
expensive is where identity pays.** 020 measured 4.53x on libuv at `-O2` —
small C units over a large system-header surface, which is close to the *worst*
fixture this project could have chosen for the thing it is trying to prove.

So the honest claim is not "content identity is worth running" and not "it is
not". It is:

> **Content identity is worth running where compiling is expensive.**

That is narrower than anything Plans 1 to 4 stated, and it is the first version
of the claim that the measurements actually support.

### Measured rather than inferred — and it sharpens twice more against us

The paragraphs above were written from **one data point read backwards**: 027
made the compile cheaper and the ratio got worse, so a dearer compile should
make it better. That is the same move as 021's route arithmetic, which is 0 for
4. So [029](../experiments/029-the-denominator/RESULT.md) varied the denominator
directly, with the prediction written into the harness before the run.

**The prediction held.** Extraction is flat to within **1.2x** across `-O0`
through `-O2 -flto` on both units while the compile moves up to **4.1x**, so the
ratio moves because the compile moved.

| level | `fs-poll.c` 8 KB | `unix/linux.c` 75 KB |
| --- | --- | --- |
| `-O0` | **100%** fails | **85%** fails |
| `-O0 -g` — *the debug build* | **100%** fails | 71% clears |
| `-O1` | 74% | 31% |
| `-O2` | 74% | 25% |
| `-O2 -g` | 77% — *at the bar* | 22% |
| `-O2 -flto` | **86%** fails | 35% |

Two things that change the claim as stated above:

- **At `-O0` identity costs what compiling costs.** On the median unit the ratio
  is **100%**, and `-O0 -g` — the build a developer spends the day in — is also
  100%. A debug build is not an expensive compile; it is the cheapest and the
  commonest.
- **Unit size matters as much as optimisation.** The 8 KB unit sits at
  **74–77%** wherever it clears, inside the bar's own noise; the 75 KB unit is
  at **21–35%** once any optimisation is on. libuv's median unit is 8.7 KB.

And `-flto` fails the median unit at **86%**, because codegen moves to link time
and the per-unit compile gets cheaper — 027's effect in a second form.

So the claim this verdict can carry is:

> **Content identity is worth running where compiling is expensive — and what
> makes a compile expensive is optimisation and unit size, not debug
> information. On a typical unit at `-O0`, it costs about what compiling
> costs.**

## What has to be restated

| published | where | restated |
| --- | --- | --- |
| the plugin route at **49–62%** of a compile | [022](../experiments/022-linux-derivation/RESULT.md) | **46–91%** measured with a real tool; 43.1% before that was one ungated sample |
| item B at **161–209%** | [021](../experiments/021-derivation-phases/RESULT.md) | **228–266%** — it assumed 90% of the read-back could go; the scan floor says a third |
| a precompiled header **reduces** the loss | 021 | it **raises** the ratio on a typical unit |
| parallelism explains 014's noise floor | [025](../experiments/025-machine-resolution/RESULT.md) | withdrawn — the ordering inverted under alternation |
| "identity is worth running" | Plans 1–4, passim | **"where compiling is expensive"** |
| "where compiling is expensive", inferred from 027 | this verdict, above | measured in [029](../experiments/029-the-denominator/RESULT.md): it **holds**, and adds that `-O0`, `-O0 -g` and `-flto` fail on a median unit |
| the standalone extractor at **39–88%** of a compile | this verdict and [026](../experiments/026-native-extractor/RESULT.md) | **95–123%** in [030](../experiments/030-publish-cost/RESULT.md). The figure was `extract.c`, which counts declarations; a derivation is `publish.c`, which produces a key |
| "position does not leak", and **963 names, 0 disagreements** | [026](../experiments/026-native-extractor/RESULT.md) | 026 publishes **5 names containing absolute paths and line numbers** ([031](../experiments/031-clang-plugin/RESULT.md)). Its gate is a consistency gate and the defect is consistent across units |
| the plugin needs **a toolchain this project cannot assume** | this verdict | built in [031](../experiments/031-clang-plugin/RESULT.md): about two hours and 941 MB, exporting 26529 clang symbols against the prebuilt's 0 |

**021's route arithmetic is 0 for 4, and three of the four errors favoured us.**
The decomposition under it is sound — four shares, measured, reconciling. The
step from shares to *what a route would cost* is where the bias lives, and it
points the same way every other error in this sequence has pointed. **A route
priced by arithmetic on measured shares is a hypothesis**, and this one has
never once been right.

## What Plan 5 built anyway

The plugin's closure forced a better route, and it works:

- a standalone extractor on libclang's C API — **17 KB, plain gcc, no install,
  no symbol export, no ABI matching**;
- a second extraction scheme at **parity on precision** with the shipped one;
- **0 disagreements** on libuv's published surface, with `publish_names`'
  four rules ported and uncitable declarations at **0**;
- and four defects libuv found that nine change patterns could not — unfolded
  redeclarations, source paths inside keys, uncitable declarations silently
  dropped, and a naming requirement wrongly applied to a unit's own
  declarations.

None of it is in `src/`. No key is computed, no fingerprint, no catalogue.

## The exit condition

> *020 re-run over its own 99 commits with `D < C` measured, or a FAIL saying
> content identity is not worth running on native code.*

**A FAIL, with the second clause narrowed.** `D < C` is not reached by any route
this project can assume. The claim is not that identity is worthless on native
code — 020's 73.1% avoided and 026's 0 missed changes say otherwise — but that
**on a tree like libuv it costs more than it saves, and the reason is as much
about how cheap the compile is as about how dear the derivation is.**

## What the next plan is

Not another route. Two things, and the first is a fixture:

- **A tree where the denominator is large.** 027 says the claim can only hold
  where compiling is expensive, and every figure in Plans 4 and 5 comes from
  8 KB C units over `windows.h` or glibc. Template-heavy C++, or a tree built
  with LTO, is where the ratio has room — and [015](../experiments/015-cpp/RESULT.md)
  already named template-heavy code as C++'s unknown.
- **The plugin, if the environment decision is made.** It is the only route that
  reaches the bar, it is now much better evidenced on Linux than the Windows
  attempt that was declined, and 026 has the walk ready to move into it.

**And 030 changes what the plugin is worth, in the one direction this project
has not seen before.** The standalone route is closed by a parse it cannot
avoid. What a plugin pays instead is this project's own work, and after the
linear string sets in `publish.c` were replaced with a hash index — **byte-
identical output over 44 libuv units and 6704 rows** — that work measures
**9–34% of a compile on six of six rows**. Before the index it was **95% on a
median unit at `-O0`**, a FAIL. So the container work was the precondition for
the plugin being worth building at all, and it was ordinary engineering rather
than an environment decision. The 9–34% is still arithmetic on measured shares,
which is 0 for 4 here.

And one thing deliberately still not decided here: whether the libclang scheme
ships beside the JSON one or replaces it. That bumps `EXTRACTION_RULES` and
invalidates every catalogue entry, and it is an architecture decision rather
than a measurement.
