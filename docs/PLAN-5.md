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

```
  A. One extraction per header ──┐
     not per reading unit        │
                                 │
  B. Stop reading the 90% ───────┼──▶ F. Re-measure ──▶ G. Verdict
     that is not ours            │      over 020's
                                 │      own 99 commits
  C. The precompiled header ─────┘
     (the cheap control)

  D. Linux        ──┐ both blocked on an environment decision,
  E. A', the plugin ┘ both named rather than quietly excluded
```

A, B and C need nothing this machine does not have. D and E need a decision that
is not mine to make, and Plan 3's verdict was criticised in its own text for
letting such items go unrecorded, so they are items here and not omissions.

## The work

### A. One extraction per header, not per reading unit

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

### B. Stop reading the 90% that is not ours

The read-back is our own code and ~700–900 ms of a derivation. 90% of the JSON
is declarations from outside the project, which the key does not cover. Stream
the dump and discard them on the way past, rather than building them and
throwing them away.

This cannot reach break-even on its own — the arithmetic floor above says so —
and it is worth doing because item A reduces the *number* of dumps while this
reduces the cost of the ones that remain, and because it is the only part of the
derivation this project owns outright.

Depends on: nothing.

### C. The precompiled header — the cheap control

[017](../experiments/017-parse-against-compile/RESULT.md) named it and nothing
has tested it. It should remove most of the parse, since 88–94% of a parse is
`windows.h`, and **it should not remove the serialisation**, because the AST
still contains the SDK's declarations and `-ast-dump=json` still writes them
out.

That is a specific prediction and the reason to run it: if a PCH removes more
than the parse, the model of where the cost sits is wrong and items A and B are
aimed at the wrong thing.

Depends on: nothing.

### D. Linux — is the cost problem a Windows problem?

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

### E. A′ — ask the compiler for 903 declarations instead of 11,025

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

### G. Verdict

Whether a derivation is cheaper than a compile, with the number, and whether
kill criterion 3 can be un-fired — which is a thing this project has never done
and which needs saying out loud rather than quietly reverting a status table.

Depends on: F.

## What would make this plan stop

Written before the work, in the manner of
[CONCEPT.md](CONCEPT.md#kill-criteria), so they cannot be renegotiated.

- **A header's published surface is not a property of the header.** If units
  disagree often enough that per-header extraction falls back to per-unit on the
  headers that matter, item A's saving is gone and so is the only unblocked route
  with enough in it. The honest form is a FAIL naming how often they disagree,
  against 019's 37-of-37.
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
