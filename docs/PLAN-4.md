# Plan 4 — a real tree

[VERDICT-3.md](VERDICT-3.md) passed all three of Plan 3's stopping criteria and
left its exit condition **half met**. The missing half was item C: a replay of
real C history. It never ran, because it needed a repository that builds at
every commit in range under one declared toolchain, and choosing one was a
decision rather than a guess.

That decision is made. This plan is the other half.

> **Plan 3 named the scheduler as the obvious Plan 4**, on the grounds that
> deferring the derivation removed the objection to it. That is still true and
> this is still not it, because an exit condition that is half met is not met.
> Recorded rather than quietly reassigned, in the manner of
> [Plan 3's own revision note](PLAN-3.md#what-is-already-known-about-the-fix-and-what-is-not).

## The one question this plan has to answer

**Does any of this hold on code nobody wrote for us?**

Every precision figure in this repository comes from change patterns chosen by
hand on programs written to contain them. 2 wasted rebuilds of 290 for C, 9 of
55 for C++ — both on five-line units in a frozen Collection. The gap between
"exact on nine hand-chosen patterns" and "N% on real commits" is exactly the gap
Plan 2 closed for C# and left open for native code.

## What is already known before this plan starts, and it is not encouraging

[Experiment 016](../experiments/016-libuv-fan-in/RESULT.md) answered the
question Plan 3's verdict named as deciding, before any of this plan was
written, because it needed no replay machinery and no compiler run.

**Shared headers are edited on 35% to 46% of the commits a Windows build of
libuv cares about.** Identity loses 7% to 25% on exactly that case. So the loss
is not a corner to be noted and moved past — it is roughly every other relevant
commit, and the premise that it was rare is dead.

Two measured facts cut the other way:

- **67.4% of libuv's history touches nothing a Windows build reads**, because
  the tree carries every platform and most commits are somebody else's. Under a
  replay that checks out each commit — what CI does, and what switching branches
  does — every modification time moves, so Make rebuilds all 37 units and
  identity rebuilds none. Edited in place instead, those commits are a tie.
- **The units are of ordinary size at last.** Median 8.7 KB, largest 111 KB,
  against the roughly 200 bytes every published cost figure was measured on.
  Whether compiling dominates parsing at that size is the single number most
  likely to change a published conclusion, and 016 does not measure it.

## The fixture

`https://github.com/libuv/libuv`, checked out read-only at
`C:\Development\repos\reference\libuv`.

| | |
| --- | --- |
| Units a Windows build compiles | **37** — 12 common, 25 Windows, from the project's own `CMakeLists.txt` |
| Project headers reached | 19; **17 shared**, 2 private |
| History | 5719 commits, merges excluded |
| External dependencies | **none** — Windows system libraries only |
| Compile commands | the project already sets `CMAKE_EXPORT_COMPILE_COMMANDS ON` |
| clang-cl | anticipated by the build, which branches on `CMAKE_C_COMPILER_FRONTEND_VARIANT` |

Chosen over curl (240 units, needs flags to drop every dependency), mbedTLS (no
CI at all, and its development branch needs a generator run before it builds),
Lua (no CMake, no CI, slow history) and fmt (C++, and a different question).

**All 37 units preprocess cleanly** under
`--target=x86_64-pc-windows-msvc -std=c11` with libuv's own defines and the
declared toolchain — 37 attempts, 0 failures, measured in 016. That answers the
preprocessor and says nothing about codegen or linking.

**And all 37 now key, which they did not when this plan was written.** The
mechanism refused the fixture outright over `typedef union { ... } uv_cond_t;`,
and fixing that found three more defects — two of them silent wrong answers, one
caught by the consistency gate on its first real tree. The four are recorded in
[DECISIONS](DECISIONS.md); what matters to this plan is that items C and D are
no longer blocked, and that the published surface is now a property of the
header across all 37 units rather than of whoever read it.

**What this fixture cannot measure, stated now.** libuv is one library with no
internal project graph, so there are no `ProjectReference` edges and no
dependents. [Experiment 012](../experiments/012-real-history-with-dependents/RESULT.md)'s
28% is a count of avoided *dependent project* rebuilds across an 8-project
graph; this plan measures avoided *translation unit* rebuilds inside one
library. **They are different quantities and this plan may not compare them.**
The cross-project interface boundary stays proven only on the managed path.

## The graph

```
  A. Parse against compile ────────▶ (can invalidate the plan's premise)
     on real unit sizes              │   DONE - and it fails
     (37 units, no replay)           │
                                     ▼
  B. A range that builds ──▶ C. The unit-graph ──▶ D. Replay ──▶ E. Verdict
     DONE - 1,753 commits       replay             measured      DONE - FAIL
                                DONE - 60.4%       DONE -        on cost;
                                avoided            4.53x dearer  criterion 3
                                                                 fires
```

**Two roots, and A goes first** for the same reason concurrency went first in
Plan 3: if the loss 016 just priced at 46% of commits turns out to be an
artefact of 200-byte units, this plan is aimed at a problem that does not exist
at the sizes people write.

## The work

### A. Parse against compile, on units of ordinary size — **done, and it fails**

> **The ratio does not fall with unit size.** Measured in
> [experiment 017](../experiments/017-parse-against-compile/RESULT.md) over
> three whole runs: libuv at `-O2` gives **0.77, 0.77, 0.84** against a control
> of **0.80, 0.83, 0.81** on 200-byte units. A 75-fold range of unit size and
> parsing is about four fifths of a compile in both.
>
> **So 0.83 was never an artefact of a toy fixture**, and with
> [016](../experiments/016-libuv-fan-in/RESULT.md)'s 35–46% the header-change
> loss is structural rather than a corner.
>
> **The cause is measured, not reasoned.** Every unit includes `uv.h` →
> `uv/win.h` → `windows.h`, and parsing that and nothing else costs 434 ms
> against a median unit's whole parse of 495 ms: **88% to 94% of a unit's parse
> is the system headers.** Unit size cannot amortise a cost that does not scale
> with unit size.
>
> **Two routes remain and the plan did not name the second.** A′, the plugin,
> as stated below. And **precompiled headers**, which this experiment makes the
> obvious candidate and does not test: paying the floor once per build rather
> than once per unit would leave compiling dominated by codegen, which
> derivation has none of.
>
> **The largest caveat is that this may be a Windows result rather than a C
> one.** The floor is `windows.h`. The same library against glibc includes a
> handful of small POSIX headers, and the ratio could genuinely fall there.
>
> **And a harness defect of the kind this project keeps finding**: the floor
> probe was measured in its own block and reported `-O0`'s floor as 174% of a
> whole unit's parse, which is impossible. Same cause as 014's, third disguise.
> It is now a third arm inside the same rotation.

### A. Parse against compile — the original statement

Every loss this project has reported is set by one ratio. `-fsyntax-only` is
**83% of a full compile** on the `large` Collection
([011](../experiments/011-when-to-derive/RESULT.md)), so deriving a key costs
about what compiling costs, and 49 derivations can never beat 49 compiles. That
ratio is 0.83 **by construction**: the units are five lines, so there is nothing
to generate code for.

`src/win/fs.c` is 111 KB. Measure, per unit and across the 37:

- `-fsyntax-only` against `-c`, which is the ratio itself.
- The derivation cost against the compile cost, which is what principle 9 reads.
- Both at the parallelism the machine has, per
  [013](../experiments/013-concurrency/RESULT.md).

**This needs no replay machinery, no catalogue and no commit range** — it is 37
units at one commit, and it is the cheapest item in the plan.

If the ratio falls far enough, the header-change loss shrinks or inverts and
016's 46% stops mattering. If it does not, the loss is structural, A' is the only
route left, and the honest claim becomes narrower than "native".

Depends on: nothing.

### B. A commit range that builds — **done, and the gate does not fail**

> **The toolchain is not what stops it.** Measured in
> [experiment 018](../experiments/018-commit-range/RESULT.md): today's clang
> 21.1.6, cmake 4.3.1 and a 2024 Windows SDK configure and build libuv back to
> **`7e6681f7`, 2018-06-14 — the commit that introduced CMake to libuv.** Its
> parent has no `CMakeLists.txt` at all. So the range available is **1,753
> commits over 8.4 years**, a third of libuv's history, and the boundary is
> structural rather than a property of the compiler.
>
> **Rule 1 cost nothing.** Refusing to pin a historical toolchain per commit was
> supposed to be the expensive honest choice; a 2026 clang against 2018 source
> turns out to need no concession beyond declaring a C++ compiler the project
> briefly needed.
>
> **Contiguity is sampled, not proven.** 20 commits were built across the range
> and all 20 passed. Proving every one of the 1,753 is roughly 11 hours serial
> and is not run. A bisect cannot substitute: one bad commit inside the passing
> region ends a contiguous range while everything older still builds.
>
> **The unit count moves** — 37 at HEAD, 35 by 2021, 34 by 2019, 33 at the
> boundary. Item C must take each commit's unit list from its own
> `compile_commands.json`, not from HEAD's.
>
> **And a harness defect that nearly got published as a finding.** The first
> clean-looking answer put the boundary at `edbf2934`, 2019-10-04 — which is the
> commit `project(libuv LANGUAGES C)`. Before it a bare `project(libuv)` enables
> C++, cmake auto-detected `clang++` beside `clang-cl` and refused the mixed
> frontend variants. **"A 2026 clang stops working on 2019 source" is exactly
> what this item predicted**, so nothing about the number prompted a second
> look. Declaring `CMAKE_CXX_COMPILER` moved the boundary 356 commits further
> back.

### B. A commit range that builds — the original statement

Nothing in 016 was built. Establish the longest contiguous range of commits,
walking back from `33395d14`, that configures and builds under **one** declared
toolchain.

This is a real risk rather than a formality. libuv's history reaches back to
2011; `_WIN32_WINNT=0x0A00`, C11 and a 2024 Windows SDK will stop working some
distance back, and the range that survives may be shorter than the replay needs.

Two rules for it:

1. **The toolchain is declared once and not moved.** Pinning a historical
   toolchain per commit would measure a configuration nobody builds and would
   make every number incomparable with 008 through 015.
2. **The range is reported as found, not as needed.** If it is 40 commits, the
   replay is 40 commits and the result says so.

Depends on: nothing.

### C. The unit-graph replay — **done, and it found a warm cost nobody priced**

> **The machinery works and all three requirements hold.** Measured in
> [experiment 019](../experiments/019-libuv-replay/RESULT.md) over 24 commits:
> the timestamp rule would perform **91** unit rebuilds, identity performed
> **36**, so **55 were avoided — 60.4%**. Identity was never worse than the
> timestamp rule on any commit, checked per unit rather than per count.
>
> **And the gate this project had never run on a real tree passes.** Every unit
> identity declined to rebuild was compiled anyway and the bytes compared:
> **852 objects, all byte-identical.** The subset check catches identity being
> worse; only this catches identity being *wrong*, which is the failure that
> ships.
>
> **Bad news, and it is not the cold-build cost Plan 3 deferred — now fixed.**
> 47% of the run's wall time went on **four commits where nothing was stale and
> nothing was avoided** — 34 to 51 seconds each. `headers_of` hashed every
> header under the project root into one digest, and libuv's root holds
> `src/unix/`, `test/` and `docs/` as well as the 19 headers a Windows build
> reads. A commit touching `test/test-list.h` moved the digest, all 37
> fingerprints missed, and 37 compiler derivations ran to conclude nothing
> changed. `418f0720` — five unix files, none of them compiled or included on
> Windows — cost **50.9 seconds for zero avoided rebuilds.** 010 and 015 could
> not see this: every header in the Collection is read by every one of its
> units.
>
> **The fingerprint now covers only the headers a unit reads**, taken from the
> compiler's own dependency output riding along with the AST dump. Re-measured:
> **344.0 s → 155.2 s, 55% less**, and those four commits went from **162.6 s to
> 0.45 s — 360x**, from 47% of the run to 0.3%. `418f0720` costs 144 ms.
> Precision did not move — still 55 of 91 avoided, still 852 objects verified
> byte-identical — which is the check that matters, because an unsound
> narrowing would have *raised* the avoided count.
>
> **And it recovered none of the structural loss, which is the more important
> half.** The three shared-header commits cost 143.8 s before and 145.3 s after.
> When `src/uv-common.h` moves, 32 units read it, all 32 fingerprints miss
> *correctly*, and 32 derivations run at roughly a compile each — 017's ratio on
> the case 016 puts at 35–46% of relevant commits. The waste was ours and is
> gone; what is left is the cost the second kill criterion already fires on.
>
> **Only 4 of 24 commits made anything stale**, which is 016's 67.4% appearing
> in a live replay. Three of those four were shared-header edits, the case
> Plan 3 measured identity losing on cost — and on precision it wins clearly:
> `winapi.h` went stale in 26 units and mattered to 2.
>
> **The link is 40 ms, 0.3% of the wall time**, and both rules pay it.
>
> **Two harness defects**, one of which invented 852 failures: libuv's cmake
> flags omit `-mno-incremental-linker-compatible`, so two compiles of a unit
> differ by one byte at offset 4 — the COFF `TimeDateStamp`. It was in this
> project's own TOOLCHAINS.md and the harness did not use it. The run now
> aborts on a determinism control rather than reporting a verification of
> something unverifiable.

### C. The unit-graph replay — the original statement

`replay --graph` is .NET-shaped: it walks `ProjectReference` edges and shells
`dotnet build`. For C the graph is translation units, the edges come from
`compile_commands.json` and each unit's include closure, and the stale closure
becomes per unit rather than per project.

What has to hold:

- **The unit list and flags come from the project**, via
  `compile_commands.json`, not from a glob. 016 showed a glob of `src/` gives 87
  units where a Windows build compiles 37.
- **Identity is never worse than the timestamp rule on any commit.** 012
  established that on the managed path and it is a correctness claim here, not a
  performance one.
- **Link time is reported.** Every figure so far counts compiles. libuv builds a
  library, and a ratio that excludes the link is not a build system's ratio.

Depends on: B.

### D. The replay, measured — **done, and identity loses on cost**

> **Identity is three times as precise and four and a half times as dear.**
> Measured in [experiment 020](../experiments/020-replay-measured/RESULT.md)
> over 99 commits, both rules run and alternated:
>
> | | timestamp rule | identity | needed |
> | --- | --- | --- | --- |
> | Unit rebuilds | 279 | **75** | **49** |
> | Wasted | 230 — 82.4% | 26 — 34.7% | — |
> | Wall | **106.7 s** | **483.2 s — 4.53x** | — |
> | Processor | **314.5 s** | **1537.0 s — 4.89x** | — |
>
> **73.1% of rebuilds avoided** — better than 019's 60.4% on four times the
> range — and it still loses, because the cost is paid per question asked rather
> than per answer that turns out wrong. Identity wins only when a derivation
> costs less than `C(1 − R/S)`; over the eight shared-header commits that is
> **0.77 of a compile**, and a derivation measures **4.3**. **It has to get 5.6x
> cheaper before precision of any degree pays.** `efec5297` says it without
> arithmetic: 32 units stale, identity recognised all 32, no object moved, and
> it paid 49.3 s against 17.1 s.
>
> **A derivation is a parse plus 83 MB of JSON, and 017 measured the cheaper
> half.** `-ast-dump=json` is 906 ms against a 593 ms compile on the median unit
> and emits **83 MB** — 126 MB on the largest — because the AST holds
> `windows.h`'s declarations. 017's 0.77–0.84 reproduces here (0.76) and is not
> what a derivation costs. One unit cold through the binary is **5.1–5.5x** a
> compile in processor time over two runs; the 37-unit cold build is **6.26x**,
> at 1.06x the wall. 010's 87%–116% was measured where the AST was a few KB. **Both are
> understatements on a real tree.**
>
> **Which commits move object bytes: almost none.** 24 of 99 commits made
> anything stale and **49 objects moved in total**. Two of the eight
> shared-header commits moved **no object at all** — the rule rebuilt 67 units
> for nothing and identity derived 67 keys to find out. On `version.h`, read by
> 35 units, exactly **one** object moved and identity found it. 008's result
> generalises to a real tree.
>
> **And one row is the whole case for content identity.** `7a02ab5f` is a
> *revert*: the object moved relative to its predecessor, identity recognised
> the reverted content from the catalogue and served the right bytes without
> compiling — 0.2 s against 0.9 s, verified. A timestamp cannot see a revert.
>
> **016's 67.4% is a wash, not a win.** Measured from the filesystem: **git
> rewrote 254 files across 99 checkouts of a ~483-file tree**, about 2.6 a
> commit. A checkout writes only what differs, so on the 75 commits where
> nothing is stale ninja decides that for a measured 85 ms and identity asks for
> 147 ms. 016's framing holds for a *fresh* CI checkout and not for a checkout
> between adjacent commits, which is what a replay and a branch switch do.
>
> **Both correctness gates hold on four times the range**: 0 units where
> identity was worse than the timestamp rule, and **3588** objects served from
> the shelf verified byte-identical.
>
> **And a 43% bias in this project's own favour, found and fixed.** The first
> run said 2.35x. 019's rule of making every unit stale whenever a build file
> moved put **43% of the timestamp rule's whole wall time** on 8 commits, and on
> 6 of them the flags had not moved at all. 018 wrote that lesson down one
> experiment earlier, and asking which commits carried the baseline's cost is
> the only reason it was caught.

### D. The replay, measured — the original statement

Over the range B establishes: unit rebuilds the timestamp rule performs, unit
rebuilds identity performs, and the difference, per commit. Wall time and total
processor time both, every time, per Plan 3's item A.

Two things 016 leaves for this item:

- **Which of those shared-header commits move object bytes.**
  [008](../experiments/008-c-determinism/RESULT.md) showed a comment in a shared header
  moves nothing. Some share of the 859 shared-header commits cost identity the
  derivation and nothing else; some move most objects and identity wins. 016
  cannot tell them apart and this item must.
- **Whether the checkout framing holds.** The 67.4% is a win only if the replay
  checks out each commit. Measure it that way and say so.

Depends on: B, C.

### E. Verdict — **done, and it is a FAIL on cost**

> [VERDICT-4.md](VERDICT-4.md). **The mechanism holds on code nobody wrote for
> us; the economics do not.** Precision transferred and improved — 73.1% of unit
> rebuilds avoided, 34.7% of identity's own rebuilds wasted against the
> timestamp rule's 82.4%, 0 commits worse, 3588 objects verified byte-identical.
> Cost failed and got four times worse than the Collection predicted: **4.53x
> wall, 4.89x processor.**
>
> **Kill criterion 3 fires for C on real native history**, reported as a FAIL
> with the measurement attached, as CONCEPT.md requires. It does not fire for
> C#. The other three do not fire.
>
> **Precision cannot rescue it**, and that is the finding to carry forward: even
> a perfect recogniser needs a derivation cheaper than a compile, and one costs
> **4.3** of them. Break-even needs **5.6x**.
>
> **Where the 5.6x is sitting:** the project's own declarations are **10.46% of
> its unit's AST** — 903 of 11,025 top-level declarations, 4.35 MB of 40.6 MB,
> where `winnt.h` alone is 6.97 MB. Ninety percent of what every derivation
> serialises, pipes and parses back is the Windows SDK, which the key
> **already declines to cover** by 019's sixth safety case.
>
> **Six published figures restated**, each where a reader meets it, including
> VERDICT-3's prediction that a larger unit would make every losing row flip —
> it widens instead, +25% to +356% — and CONCEPT.md's kill-criteria table.
>
> **Exit condition met, both halves**, where Plan 3's was an honest incomplete.
> The work that follows is [Plan 5](PLAN-5.md), which has one subject: can a
> derivation cost less than a compile?

### E. Verdict — the original statement

Whether identity on real native history is worth running, with the number
attached, and whether anything published in Plans 1 to 3 has to be restated.

Depends on: A, B, C, D.

## What would make this plan stop

Written before the work, in the manner of
[CONCEPT.md](CONCEPT.md#kill-criteria), so they cannot be renegotiated
afterwards.

- **Real history avoids almost nothing.** If the replay avoids a negligible
  share of unit rebuilds, then the precision measured on the Collection was an
  artefact of hand-chosen patterns, and the honest form is a FAIL with the
  number against 010's 2-of-290.

  **Does not fire.** [020](../experiments/020-replay-measured/RESULT.md):
  **73.1%** of unit rebuilds avoided over 99 commits, and identity's own waste
  is 34.7% against the timestamp rule's 82.4%, measured by comparing object
  bytes rather than by reasoning about sources. Precision is the part that
  works.
- **Parse still dominates at real unit sizes.** If deriving a key still costs
  about a compile on a 111 KB unit, the header-change loss is structural rather
  than a property of a toy fixture. 016's 46% then makes it the typical case,
  and the claim narrows to trees that rarely touch shared headers — which is not
  the claim this project has been making.

  **Fires, on Windows, and 020 prices it.**
  [017](../experiments/017-parse-against-compile/RESULT.md): 0.77–0.84 on units
  up to 111 KB against 0.80–0.83 on 200-byte units, because 88–94% of a unit's
  parse is `windows.h` rather than the unit.
  [020](../experiments/020-replay-measured/RESULT.md) then measured the step 017
  left out — a derivation is a parse *plus* 83–126 MB of AST JSON — and ran both
  rules over 99 real commits: **4.53x the wall time, 4.89x the processor time**,
  and a derivation must get **5.6x cheaper** to break even on the shared-header
  case. The criterion fires with a number attached. The criterion is **not** renegotiated
  to exclude this — it fires, and the narrowed claim is the honest one until
  either A′ or a precompiled header changes the number. What stops it being
  final is stated rather than assumed: this is one platform, and the floor is a
  property of the Windows SDK.
- **No usable commit range exists.** If a real C tree cannot be built across a
  sequence of commits under one declared toolchain, then this project cannot
  measure real native history without pinning historical toolchains per commit.
  That is a different project, and this plan would say so rather than quietly
  pinning them and reporting a number.

  **Does not fire.**
  [018](../experiments/018-commit-range/RESULT.md): 1,753 commits over 8.4
  years build under one declared toolchain, and the boundary is the arrival of
  libuv's CMake build rather than anything about the compiler. Nothing was
  pinned per commit. Contiguity across all 1,753 is sampled at 20 points and
  not proven, which is stated there rather than rounded up.
- **Identity is worse than the timestamp rule on some commit.** One commit where
  identity rebuilds more than Make is both a cost story and a correctness story,
  and principle 7 means it gets reported as the headline rather than as an
  average.

  **Does not fire over the range replayed so far.**
  [019](../experiments/019-libuv-replay/RESULT.md): 0 units on 24 commits,
  checked per unit rather than per count. The stronger check also passes — 852
  objects served from the shelf were compiled anyway and came out
  byte-identical, so no change was missed either.

## Exit condition

A replay of real C history with a number in it, and the parse-to-compile ratio
measured on units of ordinary size.

## What this plan does not include

- **A'. The clang plugin.** Still the fallback, still blocked on the same
  environment decision: a clang with matching development headers, obtained
  without touching any existing build environment. Item A decides whether it is
  needed at all.
- **Real C++ history.** [015](../experiments/015-cpp/RESULT.md) measured C++ on
  a Collection and named template-heavy code as the unknown. fmt is the obvious
  fixture and it answers a different question than this plan asks.
- **The scheduler.** Deferred a fourth time, and for the first time on grounds
  that are not about the scheduler: the exit condition above is not met.
- **The other seven languages.** Unchanged from
  [LANGUAGES.md](LANGUAGES.md).
- **A shared or remote catalogue.** Single machine, as in Plan 3.
- **The cross-project boundary for native code.** The fixture cannot reach it,
  as stated above. It needs a native tree with a real project graph, and naming
  one is a decision for a later plan.
