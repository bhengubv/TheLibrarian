# Plan 6 — is there a real tree where identity pays?

[Plan 5's verdict](VERDICT-5.md) is a FAIL with the question reframed: no route
this project can assume brings a derivation under a compile, and the reason is
not only that deriving is dear. `C` is on the right-hand side of the inequality
and this project does not control it.

[029](../experiments/029-the-denominator/RESULT.md) then measured the claim that
fell out of that, rather than inferring it: extraction is flat to **1.2x** across
`-O0` to `-O2 -flto` while a compile moves **4.1x**, so the ratio really does
move with the denominator. And it added the condition that makes this plan
necessary:

> Content identity is worth running where compiling is expensive — and what
> makes a compile expensive is **optimisation and unit size**, not debug
> information.

Two plans went into shrinking the numerator. This one asks whether the
denominator is ever large enough in code anybody actually writes.

## The one question this plan has to answer

**Is there a real tree where `D < C(1 − R/S)` holds?**

And the shape of that inequality says why nothing else is left. `R/S` is
identity's rebuilds over the timestamp rule's: 60/262 on libuv, so the bar is
0.77 of a compile. **Perfect recognition — `R = 0`, every unit correctly left on
the shelf — moves the bar to exactly `1.0 C` and no further.** Precision is
exhausted as a lever, and 020 already measures recognition at 73.1% avoided with
nothing missed. The only free variable is `C`.

## The route this plan does not take, because it is already measured

The obvious move after 029 is to find a tree with bigger units. It is not
available:

| | units | median | mean | p90 | max |
| --- | --- | --- | --- | --- | --- |
| `https://github.com/libuv/libuv` | 87 | **7.6 KB** | 16.4 KB | — | 109 KB |
| `AnyPS5` — C++, cmake, 1254 units, 15 MB | 1254 | **6.3 KB** | 12.2 KB | 25.4 KB | 287 KB |

**A tree fourteen times larger has smaller units.** Unit size looks like a
property of how people write code rather than of project size, and 029 needs
75 KB to clear comfortably while both trees sit near 7 KB. So "choose a larger
tree" is answered before the plan starts, which is the only reason this plan is
not that.

## What is left, and it is a mistake in how every figure was summarised

Every figure in Plans 4 and 5 is quoted on a **median unit**. The median unit is
not where a build's time is. Large units cost superlinearly and there are few of
them, so a minority of files may carry a majority of the wall time — and those
are exactly 029's clearing rows.

**That is a prediction and it is written here to be wrong.** 021's route
arithmetic is 0 for 4 with three errors in this project's favour, and this one
points the same way all three of those did. The one piece of evidence for it is
029's flatness: extraction went 72 → 85 ms from an 8 KB unit to a 75 KB one,
1.2x, while the compile went 96 → 395 ms. If extraction is near-flat in unit
size then the time-weighted figure must beat the file-weighted one. Two units is
not a distribution, which is item A.

## The graph

```
  A. Where a build's compile ──┐
     time actually sits        │
     time-weighted, not        ├──▶ C. Choose the ──▶ E. The replay ──▶ G. Verdict
     file-weighted             │       fixture          020's harness
                               │       a decision       unchanged
  B. Does C++ pay the        ──┘
     denominator in the
     front end?                    D. Which shared-header commits
                                      move object bytes - comes free
                                      with E's harness

  F. 029 on Windows - the platform gap in a load-bearing finding
```

A, B and F need nothing this machine does not have. C is a decision and is an
item rather than an omission, which is the correction Plan 3's verdict made
against itself and Plan 5 kept.

## The work

### A. Where a build's compile time actually sits

Compile every unit of a tree once, record the time, and report the distribution
**weighted by time rather than by file**. Then ask what share of a build's wall
time sits in units above the size where 029 clears.

Against libuv, which is the control with a known answer, and against one
candidate C++ tree. No replay, no identity, no catalogue — one pass of the
compiler and a sort.

What has to hold, and each is a way this fails:

- **Extraction stays flat in unit size across the whole distribution**, not just
  the two units 029 measured. If extraction grows with unit size — and a large
  unit has more declarations, so the walk and the use-set both grow — the
  favourable half of this cancels and the median was the right summary after all.
- **The large units are not pathological.** A 287 KB generated file carrying a
  tenth of a build's time is a fact about that tree, not about C++.

Depends on: nothing.

### B. Does C++ pay the denominator in the front end?

[015](../experiments/015-cpp/RESULT.md) named template-heavy code as C++'s
unknown and every plan since has assumed it is the fixture this project wants,
because C++ compiles are dear. **029 says why that may be exactly wrong.**

The flatness 029 measured is flatness against **codegen**, which `-fsyntax-only`
skips. Template instantiation is **front-end** work, which a parse pays in full.
So on template-heavy code both sides of the ratio may rise together, and C++
would be libuv's trap in a second form: dear compiles whose dearness extraction
also pays for.

One measurement, and it is cheap: `-fsyntax-only` against `-c` across a template
density gradient, from a plain unit to a header of expression templates.

**If the ratio is flat across that gradient, C++ is not the fixture** and this
plan's answer is that the denominator is unreachable in real code — which is a
FAIL, and a more useful one than another route priced by arithmetic.

Depends on: nothing.

### C. Choose the fixture

A decision, taken on A and B rather than on which tree is nearest. It needs:
real git history, a build under a toolchain already on this machine, shared
headers with genuine fan-in, and a denominator A and B say is large.

`AnyPS5` is the only C++ candidate currently on this machine with real history
and a cmake build — 1254 units, and its unit sizes above say it is not
automatically the answer. Naming the fixture is recorded as a decision because
Plan 4 chose libuv as one and that choice is now known to have been close to the
worst case available.

Depends on: A, B.

### D. Which shared-header commits move object bytes

The open half of [016](../experiments/016-libuv-fan-in/RESULT.md). It measured
that 35–46% of relevant commits touch a shared header and could not tell a
comment edit from a real change — and a comment in a shared header moves nothing
([008](../experiments/008-c-determinism/RESULT.md)).

It comes free with item E: 020's harness already compares object bytes on every
unit it serves from the shelf, so the classification is a report over data the
replay produces anyway.

Depends on: E's harness, not E's result.

### E. The replay

[020's harness](../experiments/020-replay-measured/measure.py) pointed at the
chosen fixture: both rules run and alternated per commit, wall and processor
time, objects hashed to find what moved, the checkout framing measured from the
filesystem, and both correctness gates — `REBUILT ⊆ STALE` per unit, and every
recognised unit compiled anyway and compared byte for byte.

**The harness does not change.** Changing the harness and the subject together
would make the comparison with libuv meaningless, and 020's own 43% bias was
found by auditing a harness rather than a result.

Depends on: C.

### F. 029 on Windows

029 measured seven optimisation levels on Linux only, and its conclusion is now
load-bearing in README, CONCEPT and two verdicts. The Windows figures are
untouched, and Windows is where `windows.h` is 88–94% of a parse — so the
flatness that holds against glibc is the thing most likely to differ.

Depends on: nothing. It is last because it refines a finding rather than
deciding this plan.

### G. Verdict

Whether a real tree exists where identity pays, with the number — or a FAIL
saying the denominator is not reachable in code anybody writes, which bounds the
claim to a size it has never been bounded to before.

Depends on: E.

## What would make this plan stop

Written before the work, in the manner of
[CONCEPT.md](CONCEPT.md#kill-criteria), so they cannot be renegotiated.

- **The denominator rises in the front end.** If a dearer compile is dearer for
  reasons extraction also pays — template instantiation being the specific
  case — then the ratio is flat wherever compiling is expensive, and 029's
  condition has no instance. This is the FAIL that ends the native cost pursuit,
  and item B is deliberately placed where it can fire early and cheaply.
- **Time-weighting does not move the figure.** If the share of a build's time in
  units large enough to clear is small, then the median unit was the right
  summary all along and Plans 4 and 5 were not quoting the wrong statistic. The
  honest form is a FAIL naming the share.
- **The winning tree is one nobody builds.** If the only fixture that clears is
  generated code, a single pathological unit, or a configuration chosen to
  flatter the result, that is a FAIL wearing a win's clothes. The fixture is
  named in item C before the replay runs, for this reason.
- **Precision regresses on the new tree.** 020's two gates re-run unchanged. A
  single missed change under the byte gate ends it, and being cheaper on a new
  fixture is worth nothing without them — libuv found four defects that nine
  change patterns could not, and a second real tree is the only thing that can
  do that again.

## Exit condition

**A real tree replayed with `D < C(1 − R/S)` measured and both byte gates
passing — or a FAIL saying the denominator is not reachable in real code.**

Plan 5's exit condition was a single inequality and so is this one. The
difference is which side of it this plan is allowed to touch: Plan 5 tried to
move `D` and could not, so Plan 6 may only go looking for `C`. If it does not
find one, there is nothing left to try and the claim stops at managed code with
the number attached.

## What this plan does not include

- **Any further route to a cheaper derivation.** Plan 5 measured five and the
  only one that reaches the bar needs an LLVM built with
  `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS`. That remains an environment decision and is
  not an item here, because this plan is about the other side of the inequality.
- **Whether the libclang scheme ships beside the JSON one or replaces it.** It
  bumps `EXTRACTION_RULES` and invalidates every catalogue entry, which is an
  architecture decision and not a measurement. Unchanged from
  [VERDICT-5](VERDICT-5.md).
- **Putting the libclang extractor in `src/`.** Nothing from
  [026](../experiments/026-native-extractor/RESULT.md) is in the product and no
  key is computed with it. It stays a harness until the decision above is taken.
- **Splitting a C++ class's layout from its members' bodies**, which would make
  4 of 015's 9 wasted rebuilds exact. Unbuilt design work rather than an unknown,
  and precision is not what fails.
- **The cross-project native boundary.** Still needs a native tree with real
  project edges, unchanged from Plan 5.
- **The scheduler**, deferred a seventh time. Scheduling cannot change a ratio.
- **The other seven languages**, and **a shared or remote catalogue**, unchanged.
- **Energy.** Processor time is measured with a job object and a control that
  refuses a reading it cannot reproduce. It is still not joules.
