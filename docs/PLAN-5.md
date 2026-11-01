# Plan 5 — making a derivation cheaper than a compile

[Plan 4's verdict](VERDICT-4.md) is the first FAIL in this project. Content
identity on real C history is correct and precise — 73.1% of unit rebuilds
avoided, 34.7% of its own rebuilds wasted against the timestamp rule's 82.4%,
nothing missed across 3588 byte comparisons — and it costs **4.53x the wall time
and 4.89x the processor time** of the rule it replaces.

Plan 5 has one subject, and for the first time it is not a question about
whether the mechanism works.

## The one question this plan has to answer

**Can a derivation cost less than a compile?**

Everything rests on that inequality and nothing else does. Writing `S` for the
units the timestamp rule rebuilds, `R` for the units identity rebuilds, `C` for
a compile and `D` for a derivation, identity pays `S·D + R·C` against `S·C`, so
it wins only when

    D < C · (1 − R/S)

Even a perfect recogniser — `R = 0`, every unit correctly left on the shelf —
needs `D < C`. Over libuv's eight shared-header commits `R/S` is 60/262, so the
bar is **0.77 of a compile**, and `D` measures **4.3**. The gap is **5.6x** and
it is the only number in this project that matters now.

## What is already known, and it is unusually specific

[020](../experiments/020-replay-measured/RESULT.md) took a derivation apart. On
libuv's median unit, against a 593 ms compile:

| | |
| --- | --- |
| parse — `-fsyntax-only` | 453 ms, of which 88–94% is `windows.h` ([017](../experiments/017-parse-against-compile/RESULT.md)) |
| serialise the AST — `-ast-dump=json` | **906 ms, 83 MB** |
| preprocess — `/EP` | 234 ms |
| read that JSON back, in our own code | ~700–900 ms |

And the measurement that says where to aim:

| the AST of `src/win/stream.c` | |
| --- | --- |
| Top-level declarations | **11,025** |
| The project's own | **903 — 10.46%** |
| `winnt.h` alone | 2,331 — 6.97 MB, more than every libuv header together |

**Ninety percent of what a derivation serialises, pipes and parses back is the
Windows SDK, and the key already declines to cover it** — 019's sixth safety
case says a header outside the project is not covered, because the compiler and
SDK versions stand for that tree.

**Which gives this plan an arithmetic floor, stated before any work.** Even if
our own read-back cost went to zero, the compiler's AST dump alone is 906 ms
against a bar of 457 ms. **No amount of fixing our side reaches break-even while
one AST dump per unit is in the path.** So the plan's main route cannot be
"make the derivation faster". It has to be "ask for fewer of them".

## The route that falls out of 019, and it needs no new toolchain

019 established, with a gate that had never fired before and did fire here, that
**what a header publishes is a property of the header and not of the unit that
read it**: after the four defects were fixed, all 37 units key and the
consistency gate passes across all 37.

020 then established that **cost is paid per derivation**.

Put together: when `src/uv-common.h` moves, 32 units read it, and this project
currently runs **32 AST dumps to extract one header's surface 32 times.** If the
surface is a property of the header, one dump can serve all 32 — and the number
of dumps needed on any commit is bounded by the number of *headers* in play,
which for libuv is 19 against 37 units.

On `efec5297` that is the difference between 32 derivations at 49.3 s and
perhaps two at a few seconds, against the timestamp rule's 17.1 s. **That would
turn the sharpest loss in Plan 4 into a win.**

**This is a prediction, and predictions in this project have a poor record.**
VERDICT-3 predicted that units of ordinary size would make every losing row
flip; they widened it from +25% to +356%. 011 predicted the AST serialisation
was 11% of the cost and declined a plugin on those grounds; it is roughly 59% on
a real tree. So the arithmetic above is written down here in order to be
measured, not in order to be believed.

## The graph

Every item is now answered. A removes 4%; B is capped at 228-266%; C makes the
ratio worse; D shows the FAIL is not platform-specific; E is parity on precision
and a straddle on cost. **The only route that reaches the bar is the plugin, and
it is closed on the available toolchain.**

```
  A. One extraction per header ──┐  DONE - removes 4%, does not work
     not per reading unit        │
                                 │
  B. Stop reading the 90% ───────┼──▶ F. Re-measure ──▶ G. Verdict
     that is not ours            │      over 020's
     priced at 161%              │      own 99 commits
                                 │
  C. The precompiled header ─────┘
     priced at 206%

  D. Linux          ──┐ DONE - no install needed; the FAIL is not
     the FAIL holds    │        platform-specific, but the plugin
                       │        route clears the bar on Linux
  E. A', the plugin  ──┘ STARTED. The plugin is closed on this
     toolchain (0 exported symbols); the standalone
     extractor is open with no install, and measures
     46-91% on a typical unit, 12-51% on large ones
```

A, B and C need nothing this machine does not have. D and E need a decision that
is not mine to make, and Plan 3's verdict was criticised in its own text for
letting such items go unrecorded, so they are items here and not omissions.

## The work

### A. One extraction per header — **done, and it does not work**

> **It removes 2–4% of a derivation.** Measured in
> [experiment 021](../experiments/021-derivation-phases/RESULT.md). A unit's
> identity is composed of its **own** declarations and the set of published
> names it **uses**, and `interface::view` produces both from that unit's own
> AST. Neither is shareable. What per-header extraction shares is the
> `published` map, which is the **walk** — and the walk is 192 ms of a 4741 ms
> derivation.
>
> | | of a derivation |
> | --- | --- |
> | parse | 25.8% |
> | serialise the AST as JSON | 25.7% |
> | read that JSON back | 44.5% |
> | **walk — what this item shares** | **4.1%** |
>
> **The premise held and the conclusion did not follow from it.** The criterion
> written below for this item was that a header's surface might not be a
> property of the header; 019 had already measured that it is. The 32 dumps for
> one header are real and each is needed for its own unit's declarations
> regardless of the header, so sharing the surface removes none of them.
>
> **And the number was available before the item was written.** `Phases` has
> measured this split since 010 and `librarian unit --cost` prints it. The plan
> asserted a saving without looking at the share it had to come out of.

### A. One extraction per header — the original statement

Key a unit on its own bytes plus the **published surfaces of the headers it
reads**, where each header's surface is extracted once and remembered against
`(header content, toolchain, machine)`. On a commit that moves a header, dump
the AST of one unit that reads it, extract the surface of every header in that
unit's closure, and compose the other readers' keys from what is already
remembered.

What has to hold, and each is a way this fails:

- **The surface really is unit-independent.** Measured for libuv's 37 units by
  019's consistency gate. The general case is a header whose surface depends on
  macros the including unit defined first, and this must **detect** that rather
  than assume it away: when two units disagree about a header, the per-header
  cache is wrong for that header and the work has to fall back to per-unit.
- **The fallback is per header, not per tree.** One ill-behaved header must not
  cost the saving on the other eighteen.
- **Precision does not move.** 020's gates re-run: `REBUILT ⊆ STALE` per unit,
  and every recognised unit compiled anyway and compared byte for byte. An
  unsound change shows up as *more* avoided, which is the check 019's narrowing
  passed and the reason to run it here.

Depends on: nothing.

### B. Stop reading the 90% that is not ours — **done, and it is capped far above the bar**

> **At most 34% of the read-back**, measured in
> [experiment 028](../experiments/028-discard-unread/RESULT.md). A streaming
> parser cannot avoid the **scan**: to skip a subtree it must find where the
> subtree ends, and that means reading every byte in between. What it saves is
> *building* the discarded nodes.
>
> | | `fs-poll.c` 27 MB | `unix/linux.c` 48 MB |
> | --- | --- | --- |
> | scan only | 31 ms | 55 ms |
> | scan + per-node allocation | 47 ms | 84 ms |
> | **the scan is** | **66%** | **66%** |
>
> Two dumps of very different sizes agree to the percentage point. Carried
> through the measured shares: item B removes 15.1% of a derivation on Windows
> and 11.5% on Linux, so **268.8% → ≈228%** and **300.6% → ≈266%** of a
> compile. 021 priced it at 161–209% by assuming 90% of the read-back could go.
> **It is not close to the 77.1% bar**, and the compiler still serialises the
> whole dump either way.

### B. Stop reading the 90% that is not ours — the original statement

The read-back is our own code and ~700–900 ms of a derivation. 90% of the JSON
is declarations from outside the project, which the key does not cover. Stream
the dump and discard them on the way past, rather than building them and
throwing them away.

This cannot reach break-even on its own — the arithmetic floor above says so —
and it is worth doing because item A reduces the *number* of dumps while this
reduces the cost of the ones that remain, and because it is the only part of the
derivation this project owns outright.

Depends on: nothing.

### C. The precompiled header — **done, and it makes things worse**

> **It raises the ratio on a typical unit**, measured in
> [experiment 027](../experiments/027-precompiled-header/RESULT.md):
>
> | unit | compile | +PCH | extract | +PCH | ratio | +PCH |
> | --- | --- | --- | --- | --- | --- | --- |
> | `fs-poll.c` 8 KB | 84 ms | **47 ms** | 67 ms | 44 ms | 80% | **94%** |
> | `unix/core.c` 52 KB | 204 ms | 161 ms | 70 ms | 55 ms | 34% | 34% |
> | `unix/linux.c` 75 KB | 317 ms | 281 ms | 81 ms | 62 ms | 26% | **22%** |
>
> The PCH makes the compile 44% faster and the extraction only 34% faster on the
> median unit, so **the denominator shrank more than the numerator** and a unit
> that was straddling the 77.1% bar now fails it. 021 priced this item as
> reducing the loss; it is a third wrong prediction from that arithmetic, in a
> direction nobody had priced.
>
> **And the general form is the finding.** Every figure in Plans 4 and 5 is a
> ratio, and two plans have gone into shrinking the numerator. **The denominator
> is not fixed: anything that makes compiling cheaper makes this project's case
> worse**, with none of our numbers changing. It cuts the other way too — a tree
> whose compiles are expensive is where identity pays — so the claim available
> is "worth running where compiling is expensive", which is narrower than any
> plan has stated.

### C. The precompiled header — the original statement

[017](../experiments/017-parse-against-compile/RESULT.md) named it and nothing
has tested it. It should remove most of the parse, since 88–94% of a parse is
`windows.h`, and **it should not remove the serialisation**, because the AST
still contains the SDK's declarations and `-ast-dump=json` still writes them
out.

That is a specific prediction and the reason to run it: if a PCH removes more
than the parse, the model of where the cost sits is wrong and items A and B are
aimed at the wrong thing.

Depends on: nothing.

### D. Linux — **done, and the answer is no**

> **The FAIL is not a Windows artefact.** Measured in
> [experiment 022](../experiments/022-linux-derivation/RESULT.md) against glibc
> with an AOSP prebuilt clang 21.0.0 that was **already on this machine** — no
> install, nothing configured, the AOSP tree read for one binary and not
> modified.
>
> | | compile | ast-dump | AST | (ast+pre)/compile |
> | --- | --- | --- | --- | --- |
> | `fs-poll.c` 8 KB | 61 ms | 128 ms | 26.7 MB | **2.54x** |
> | `unix/core.c` 52 KB | 139 ms | 150 ms | 33.5 MB | **1.27x** |
> | `unix/linux.c` 75 KB | 230 ms | 179 ms | 48.2 MB | **0.90x** |
>
> The AST is three times smaller than on Windows and **the ratio does not
> improve**, because the compile shrank too — 61 ms against 580 ms on the same
> unit. Both are dominated by the system headers, so shrinking those shrinks
> both. Every row is above the 0.77 bar.
>
> **And the full decomposition was measured too, which needed no install
> either.** AOSP ships prebuilt cargo and rustc 1.88.0, and every crate the
> lockfile needs for x86_64-linux was already in the Windows cargo cache, so
> `librarian` builds there offline in 13 seconds. The four shares, against
> Windows:
>
> | | Linux | Windows |
> | --- | --- | --- |
> | parse | **9.2%** | 25.8% |
> | serialise | 51.8% | 25.7% |
> | read back | 33.8% | 44.5% |
> | walk | 5.2% | 4.1% |
> | derivation / compile | **300.6%** | 268.8% |
>
> **The JSON round trip is 86% of a derivation here against 70–80% on Windows** —
> *more* dominant, because the compile is nine times faster while the AST is
> only three times smaller.
>
> **And the plugin alone clears the bar**, against the straddling 76–80% on
> Windows. Gated over five whole repeats the figure is **49–62% of a compile,
> median 55%** — the 43% first quoted was the low end of a range — and it
> clears the 77.1% bar on **5 of 5**, worst case 62%. It no longer needs a
> precompiled header beside it to pay, though C and E together are better at
> 18%. Item A still removes 5%.
>
> Unit size also amortises the parse the way 017 hoped — parse/compile 0.72x to
> 0.21x — because glibc is a third of `windows.h`.
>
> **The GNU driver path ran on real code for the first time.** 019 split the
> dialect after finding two of three MSVC spellings failing silently; the GNU
> ones had only ever seen the Collection. All three units keyed and the warm
> path answered in 0.03% of a compile.
>
> libuv is **25.34%** of its own unit's AST here against 10.46% on Windows, and
> `math.h` is the largest single contributor. Still three quarters foreign.
>
> **A control changed which column to publish.** The ratio moves 10% between the
> `/mnt/c` mount and local disk, because the mount slows the compile more than
> the dump. A first pass compared one unit, read 2.18x against 2.23x, and
> concluded the mount did not matter.

### D. Linux — the original statement

**The largest open flank in Plan 4's verdict.** Every ratio in it is dominated
by `windows.h` being 90% of the AST of all 37 units. The same library against
glibc includes a handful of small POSIX headers, and `D/C` could already be
under 1 there — in which case the FAIL is a platform result and not a native-code
result, and this plan's framing changes.

One experiment: libuv at the same commit, the same 37-unit question asked of its
unix units, parse against compile and derivation against compile.

**Blocked on an environment decision, not on engineering.** It needs a Linux
toolchain reached without containers and without disturbing any existing build
environment, and choosing how is not mine to decide.

Depends on: an environment decision.

### E. A′ — **started, and the plugin is closed while the route is open**

> **The plugin cannot work with this toolchain**, measured in
> [experiment 026](../experiments/026-native-extractor/RESULT.md). AOSP's clang
> ships every header a plugin needs and accepts `-Xclang -load`, and a plugin
> built against it compiles, loads and then corrupts the heap:
> `nm -D` reports **0 exported clang symbols**, so the plugin's symbols resolve
> against its own second copy of LLVM. A successful build producing a broken
> plugin, failing as memory corruption rather than as anything naming the cause.
> That is this build, not Linux.
>
> **The constraint was never "a plugin".** 021 and 022 measured the cost as the
> JSON round trip, and the figure they gate is `(parse + walk) / compile` with a
> *separate* parse — which is what a standalone tool pays. `libclang.so` is
> already here and exports the C API: **17 KB, built with plain gcc, nothing
> installed, no ABI matching.**
>
> **It sees the same AST on the number that matters: 748 project declarations,
> exactly**, against the JSON pipeline's 748. Two entirely different mechanisms,
> one serialising 27 MB and parsing it in Rust, one walking cursors in C.
>
> | unit | size | ratio (median) | |
> | --- | --- | --- | --- |
> | `src/fs-poll.c` | 8 KB | **46–91% (70%)** | **straddles 77.1%** |
> | `src/unix/core.c` | 52 KB | 30–51% (33%) | clears |
> | `src/unix/linux.c` | 75 KB | 12–34% (22%) | clears |
>
> **022's 49–62% was wrong in both directions**, and the straddling case is the
> typical one: 016 measured libuv's median unit at 8.7 KB. So this route clears
> the bar comfortably on large units and **does not clearly clear it on a
> typical one.**
>
> **The one favourable unmeasured term is now measured, and it is small.**
> Mapping the 125 MB `libclang.so` costs **4 ms** per invocation — measured as
> the difference between an empty `main` linked against it and one not, since
> the linker maps it before `main`. That is 3–7 points of the median unit's
> compile, so 46–91% becomes roughly **39–88%**, which **still straddles** the
> bar. The 138 ms cold against 50 ms warm seen earlier was page cache, not
> mapping.
>
> **And the walk ports, use-set included.** Rendering a published surface from
> cursors rather than from AST JSON is a *second scheme*, not a port, because
> the cursor API exposes no arbitrary node fields. Run over 010's nine change
> patterns against what 010 measured in object bytes:
>
> | | whole surface | the use-set |
> | --- | --- | --- |
> | missed changes | **0** | **0** |
> | patterns over-reporting | 5 | **1** |
> | published rows at the base | 30 | **13** |
>
> **8 of 9 patterns exact, 0 missed, 1 wasted** — 11 units moved across 45
> decisions against 010's 10. The one extra is `name.c` on the struct
> reordering, pulled in by a word in a canonical type spelling, which is the
> over-approximation this scheme documents and the direction it may be wrong in.
> It does **not** establish parity with 010's 2-of-290, which is 290 decisions
> over two fixtures against this one's 45.
>
> **And pointed at libuv it found two defects the Collection could not.** The
> consistency gate failed at **70 of 679** names: redeclarations were not
> folded, so every unit produced both `struct uv_write_s;` and its definition.
> And an anonymous member's type spelling carried **a source path and line
> number** — a key that moves when a header is reordered, which is 017's fourth
> defect verbatim, and which patterns 01 and 02 passed exact while it was live.
> Both fixed: **679 names, 0 disagreements, 44 of 62 units keyed**, and the nine
> patterns unchanged.
>
> **`publish_names` is ported and the hole is closed**: declarations with no
> citable name go **29 → 0**, published names **679 → 963** as enums publish
> under each constant and anonymous tags under their typedef, the gate stays at
> **0** disagreements over 44 units, and the nine patterns are unchanged.
>
> Adding the rules exposed a defect in the port: it applied the naming
> requirement to the unit's **own** declarations, which `interface.rs` never
> does — own declarations go into one `own_stream` unnamed, because they are
> published to nobody. Five units refused over a bare `_Static_assert` in a
> `.c` file until that was fixed.
>
> **And the precision measures at parity.** Against object bytes over 010's own
> two fixtures and 290 decisions:
>
> | | moved | wasted | WRONG |
> | --- | --- | --- | --- |
> | the libclang scheme | **31** | **3** | **0** |
> | 010, the JSON scheme | 30 | 2 | 0 |
>
> One extra wasted rebuild of 290, zero missed. The **large fixture — 245 of the
> 290 — is exact on all five patterns**; the whole difference is `name.c` on the
> medium struct reordering, from a word in a canonical type spelling.
>
> Still open: no fingerprint and no catalogue. The key is hashed in the harness,
> so nothing in `src/` is touched and no decision is taken about whether this
> scheme ships beside the JSON one.
>
> Its first version rendered signatures only and missed four patterns, all from
> one cause: `interface.rs` renders a whole subtree and a signature is not one.
> `clang_Cursor_Evaluate` is what makes the macro case work.

### E. A′ — the original statement

The clang plugin, carried unchanged through Plans 3 and 4, with its value
restated. Plan 3 framed it as *one parse, two products* — worth about a second
parse. The real prize is larger: **it is the only route that stops the SDK's
declarations being serialised at all**, and that is 90% of the data and roughly
59% of a derivation.

It is last because A, B and C may make it unnecessary, and because its cost was
never the install. It is an ABI-coupled component in a build system whose whole
posture is to use the toolchain already on the machine.

Depends on: an environment decision, and on F showing A–C insufficient.

### F. Re-measure, over the same 99 commits

[020](../experiments/020-replay-measured/measure.py) re-run unchanged: same
range, same fixture, same alternation, same two correctness gates, wall and
processor time both. Changing the harness and the subject together would make
the comparison meaningless, so the harness does not change.

Depends on: A, B, C.

### G. Verdict — **done: a FAIL, and the question was the wrong shape**

> [VERDICT-5.md](VERDICT-5.md). No route this project can assume brings a
> derivation under a compile. Two of the four criteria fire: **break-even is not
> reached**, and **the only route that reaches the bar needs a toolchain we
> cannot assume**. Two do not: a header's surface *is* a property of the header,
> and nothing was traded away on precision — 026 measures **31/3/0** against
> 010's 30/2/0.
>
> **And the denominator is the finding.** A precompiled header made the median
> unit compile 44% faster and its extraction 34% faster, so the ratio went
> 80% → 94%. `C` is on the right-hand side of the inequality and this project
> does not control it. The claim the measurements support is narrower than any
> plan has stated: **content identity is worth running where compiling is
> expensive** — and libuv at `-O2` is close to the worst fixture available for
> proving it.
>
> Item F is **moot**: no route delivered a change worth re-measuring.

### G. Verdict — the original statement

Whether a derivation is cheaper than a compile, with the number, and whether
kill criterion 3 can be un-fired — which is a thing this project has never done
and which needs saying out loud rather than quietly reverting a status table.

Depends on: F.

## What 021 says about the rest of this plan, before any of it is run

[Experiment 021](../experiments/021-derivation-phases/RESULT.md) priced every
route named above from one decomposition, because the same four numbers answer
all of them.

| route | removes | of a compile | |
| --- | --- | --- | --- |
| **A** share the published surface | the walk | 257.9% | loss |
| **B** discard 90% of the JSON unread | 90% of the read-back | 161.1% | loss |
| **C** a precompiled header | 90% of the parse | 206.4% | loss |
| **E** the plugin — no JSON at all | serialise and read back | **80.2%** | on the bar |
| **C and E together** | 90% of the parse, serialise, read back | **17.8%** | **clears** |

**No single route clears `D < 0.77 C`.** The plugin alone measured 76.1%, 77.4%
and 80.2% across runs against a bar of 77.1% — it straddles it, which is not a
claim either way. Only the plugin **and** a precompiled header have room.

**Which inverts this plan's ordering.** A, B and C went first because they need
nothing this machine lacks; the measurement says they cannot reach the bar even
combined, and the item blocked on an environment decision is the necessary one.
The plan ordered its work by what was convenient to start rather than by where
the cost was.

What that implies for items B and C is **not** recorded here as settled, because
it is a change to an agreed plan rather than a measurement: B and C are still
written as stated above, now with a price attached.

## What would make this plan stop

Written before the work, in the manner of
[CONCEPT.md](CONCEPT.md#kill-criteria), so they cannot be renegotiated.

- **A header's published surface is not a property of the header.** If units
  disagree often enough that per-header extraction falls back to per-unit on the
  headers that matter, item A's saving is gone and so is the only unblocked route
  with enough in it. The honest form is a FAIL naming how often they disagree,
  against 019's 37-of-37.

  **Does not fire, and item A failed anyway.** The surface *is* a property of
  the header — 019 measured it across all 37 units. Item A fails because what
  sharing it removes is the walk, and the walk is 2–4% of a derivation
  ([021](../experiments/021-derivation-phases/RESULT.md)). A criterion written
  before the work caught the wrong failure, which is worth recording: the
  criteria are a floor, not a substitute for measuring the thing you are about
  to build on.
- **Break-even is not reached.** If after A, B and C a derivation still costs
  more than a compile on real units, then content identity on native code is
  **not worth running**, and the claim narrows to managed code with the number
  attached. Not a reframe: Plan 4's FAIL stands and this plan failed to move it.
- **The fix costs precision.** If any of this raises the avoided count, or
  produces a single missed change under 020's byte gate, it is a wrong answer
  wearing the clothes of an optimisation and it is reverted. Being cheaper is
  worth nothing here; 019's narrowing was accepted *because* precision did not
  move.
- **The only route left is a toolchain this project cannot assume.** If
  break-even needs a plugin coupled to an LLVM ABI, then the claim is narrower
  than "native" in a different way — it holds for trees whose toolchain is ours
  to pin, and that is a smaller promise than this project has been making.

## Exit condition

**020 re-run over its own 99 commits with `D < C` measured, or a FAIL saying
content identity is not worth running on native code.**

Plan 3's exit condition was half met and said so. Plan 4's was met. This one is
a single inequality, and there is no partial form of it.

## What this plan does not include

- **C++ on real history.** [015](../experiments/015-cpp/RESULT.md) measured a
  Collection and named template-heavy code as the unknown. Unchanged, and
  pointless to pursue while C's cost fails.
- **The cross-project native boundary.** libuv has no internal graph. It needs a
  native tree with real project edges, and naming one is a decision rather than
  a guess — the same shape of blocker that held item C through all of Plan 3.
- **The scheduler**, deferred a sixth time, now on the clearest grounds yet:
  scheduling work more cleverly cannot make a derivation cheaper than a compile.
- **A durable deferred worker.** Still outstanding from Plan 3, and 020 showed
  why it is not urgent: deferral did nothing across 99 commits, because a header
  change is exactly where the key is needed to decide.
- **The other seven languages**, unchanged from
  [LANGUAGES.md](LANGUAGES.md).
- **A shared or remote catalogue.** Single machine, as in Plans 3 and 4.
- **Energy.** Processor time is measured properly now, with a job object and a
  control that refuses a reading it cannot reproduce. It is still not joules,
  and a 4.89x on a laptop is the claim that wants them.
- **Proving contiguity** across 018's full 1,753 commits — roughly 7.5 hours,
  sampled at 20 points, and not what this plan is about.
