# Plan 4 — the verdict

Plan 4 item E. [Plan 3's verdict](VERDICT-3.md) passed all three of its own
stopping criteria and left its exit condition half met, because no real C tree
had ever been replayed. Plan 4 was the other half, and it had one question:

> **Does any of this hold on code nobody wrote for us?**

**The mechanism does. The economics do not.**

## The answer, in one table

| | on the Collection | on libuv |
| --- | --- | --- |
| Wasted rebuilds | 2 of 290 decisions | **26 of 75 — 34.7%**, against the timestamp rule's 82.4% |
| Missed changes | 0 | **0 across 3588 objects compared byte for byte** |
| Commits where identity was worse than timestamps | — | **0 of 99** |
| A no-change build | **6.3x cheaper** | **wash** — 85 ms against 147 ms |
| Editing a shared header | **7–25% worse** | **4.56x worse** |
| A cold build, wall | at parity, +13% | at parity, **+6%** |
| A cold build, processor | 2.25x | **6.26x** |
| The whole range | — | **4.53x wall, 4.89x processor** |

The precision transferred and improved. **The cost did not transfer; it got
four times worse**, and the reason is the one thing the Collection could not
contain: real units include `windows.h`.

## Kill criterion 3 fires

[CONCEPT.md](CONCEPT.md#kill-criteria), written before any code:

> **The bookkeeping costs more than it saves.** Principle 9, failing.
>
> Any of these is a stop, reported as a FAIL with the measurement attached. Not
> a pivot, not a reframe.

**It fires, for C on real native history, on Windows.** Over 99 commits of
libuv, identity costs **4.53x the wall time and 4.89x the processor time** of
the rule it replaces
([020](../experiments/020-replay-measured/RESULT.md)). That is the FAIL, and
this section is it, stated before anything that might soften it.

It does **not** fire for C#, where consulting is 1313x cheaper than the work
([007](../experiments/007-variance/RESULT.md)) and 28% of dependent project
rebuilds are avoided over real history
([012](../experiments/012-real-history-with-dependents/RESULT.md)). The other
three criteria do not fire either, and one of them — interface extraction for
native code — is now stronger than when Plan 4 began: 3588 objects served from
the shelf over real history, every one byte-identical to a fresh compile.

So the shape of this project is unchanged from Plan 2's and has sharpened:
**the piece everyone said was impossible is the piece that works.** What fails
is the invoice.

## Why precision cannot rescue it

This is the part worth carrying forward, because the instinct on a 4.5x loss is
to make the recognition smarter, and that cannot work.

The cost is paid **per question asked**, not per answer that turns out wrong.
Writing `S` for the units the timestamp rule rebuilds, `R` for the units
identity rebuilds, `C` for a compile and `D` for a derivation, identity pays
`S·D + R·C` against the rule's `S·C`, so it wins only when

    D < C · (1 − R/S)

Even a perfect `R = 0` requires `D < C`: **a derivation must cost less than a
compile, or no degree of precision pays.** Measured over the eight
shared-header commits, `R/S` is 60/262 and `D` is **4.3 C**. The break-even
needs a derivation **5.6x cheaper than it is**.

`efec5297` states it with no arithmetic at all. 32 units stale, identity
recognised **all 32**, **no object moved** — it was exactly right about every
unit in the commit — and it paid **49.3 s against the timestamp rule's 17.1 s.**

## Where the cost actually is, measured rather than assumed

[017](../experiments/017-parse-against-compile/RESULT.md) found that parsing is
0.77–0.84 of a compile and does not fall with unit size, because 88–94% of a
parse is `windows.h`. That was taken as the whole story and it was half of one.

**A derivation is a parse plus writing the AST out as JSON**, and on a unit that
includes `windows.h` that JSON is **83 MB** on libuv's median unit and 126 MB on
its largest. `-ast-dump=json` costs **906 ms against a 593 ms compile**;
serialising the AST costs more than parsing it. Reading it back costs librarian
about as much again.

And then the measurement that says what to do about it:

| the AST of `src/win/stream.c` | |
| --- | --- |
| Top-level declarations | **11,025** |
| **The project's own** | **903 — 4.35 MB** |
| `winnt.h` alone | 2,331 — **6.97 MB** |
| The project's share of its own unit's AST | **10.46%** |

**Ninety percent of what every derivation serialises, pipes and parses back is
the Windows SDK — and the key already declines to cover it.** 019's sixth safety
case is explicit: a header outside the project changes, *not covered*, because
the compiler and SDK versions stand for that tree. So the pipeline moves 75 MB
per unit of declarations the design has already decided not to look at.

That is not a tuning problem. It is the whole 5.6x, sitting in plain view.

## What has to be restated from Plans 1 to 3

Plan 4 item E asks this explicitly. Six things, each corrected where a reader
meets it rather than only here.

| Published | Where | Restated |
| --- | --- | --- |
| "On a unit that compiles for a second, derivation is a fraction of it and **every losing row flips**" | [VERDICT-3](VERDICT-3.md#why-the-loss-is-where-it-is) | **Wrong, and backwards.** The losing row goes from +25% to +356%. Derivation does not shrink against a larger unit, because neither the parse nor the serialisation scales with the unit. |
| "editing a shared header is **7–25% worse**" | [CONCEPT](CONCEPT.md#where-they-stand-2026-10-31), VERDICT-3 | **4.56x worse** on real history. |
| "Total processor time on a cold build is **2.25x**" | CONCEPT, VERDICT-3, [014](../experiments/014-deferred-derivation/RESULT.md) | **6.26x** on a real cold build of 37 real units. |
| "serialising the AST was **11% of extraction**, not the bulk of it" | [011](../experiments/011-when-to-derive/RESULT.md) | True of a fixture whose ASTs are a few KB. On a real tree, handling the JSON is roughly **59% of a derivation**. The plugin was declined to avoid buying 11%; it is buying most of the cost. |
| "deriving a key costs **87%–116%** of a compile" | [010](../experiments/010-native-interface-extraction/RESULT.md) | An understatement on a real tree: one unit cold is **5.1–5.5x** a compile in processor time, over two runs. |
| "**67.4%** of libuv's history touches nothing a Windows build reads" — counted as identity's largest win | [016](../experiments/016-libuv-fan-in/RESULT.md) | The count stands; the win does not. **git rewrote 254 files across 99 checkouts of a ~483-file tree.** A checkout writes only what differs, so those commits are a wash, not a sweep. |

**Nothing in the precision figures is restated.** 010's 2-of-290, 015's 9-of-55,
008's eight-of-forty-five and 012's 28% are hash and byte comparisons, and 020
reproduced the first two exactly after all of this plan's changes.

**And one quantity still must not be compared with another.**
[012](../experiments/012-real-history-with-dependents/RESULT.md)'s 28% counts
avoided *dependent project* rebuilds across an 8-project graph. 020's 73.1%
counts avoided *translation unit* rebuilds inside one library. Different
quantities. The cross-project boundary for native code remains unmeasured,
because libuv has no internal graph to measure it with.

## The four criteria Plan 4 wrote for itself

[Written before the work](PLAN-4.md#what-would-make-this-plan-stop).

| | |
| --- | --- |
| **Real history avoids almost nothing** | **Does not fire.** 73.1% of unit rebuilds avoided over 99 commits, and identity wastes 34.7% of its rebuilds where the timestamp rule wastes 82.4% — measured against object bytes, not reasoned from sources. |
| **Parse still dominates at real unit sizes** | **Fires**, and 020 priced it. 0.77–0.84 on units up to 111 KB, and the derivation as a whole is 1.9x a compile in compiler time and 5.5x through the binary. |
| **No usable commit range exists** | **Does not fire.** 1,753 commits over 8.4 years under one declared toolchain, bounded by the arrival of libuv's CMake build rather than by the compiler ([018](../experiments/018-commit-range/RESULT.md)). |
| **Identity is worse than the timestamp rule on some commit** | **Does not fire.** 0 units over 99 commits, checked per unit. The stronger gate also holds: 3588 objects served from the shelf, all byte-identical. |

## The exit condition

> *A replay of real C history with a number in it, and the parse-to-compile
> ratio measured on units of ordinary size.*

**Met, both halves.** Plan 3's verdict was an honest *incomplete*; this one is
not. The replay ran over 99 commits with both rules executed and alternated, and
the ratio was measured on units from 1.5 KB to 109 KB across three whole runs.

A reader who wanted "is it proven on real code" now gets an answer, and the
answer is: **the recognition is, the price is not.**

## What this project has learned about itself, again

Plan 3's verdict named the pattern: *the mechanism has been right more often than
the measurement of it.* Plan 4 adds two entries and they are the same entry
twice.

**018** put libuv's buildable boundary at a commit that was exactly what the
plan predicted, and the number went unexamined because it confirmed an
expectation. It was a missing compiler flag in the harness. The lesson written
down was: *a result that confirms what you expected gets the same audit as one
that does not.*

**020** then reported the loss as 2.35x. 019's rule of staling every unit
whenever a build file moved had put **43% of the timestamp rule's entire wall
time** onto 8 commits, and on 6 of them the flags had not moved at all — ninja
would have rebuilt nothing either. The harness was charging the rule it is
measured against 58.9 s of wall and 204.3 s of processor time no build system
would spend. Identity ahead of timestamps on build-file commits is what the
thesis predicts, so nothing about it invited a look.

**It was found because 018 had written the lesson down one experiment earlier**,
and the question that found it is worth keeping as a habit: **which commits
carried that total?** Ask it of every favourable aggregate.

A third, caught by a control instead of by a result: the processor-time
measurement passed a 64-bit `HANDLE` to a Windows job object and ctypes
truncated it to 32 bits. It failed loudly. In a harness without a control it
reports a **processor time of zero**, because a per-process reading of work done
in children is zero — which is the exact figure this experiment existed to
produce.

## What Plan 4 did not answer

- **Linux.** Every ratio in this verdict is dominated by `windows.h` being 90%
  of the AST of all 37 units. Against glibc the same library includes a handful
  of small POSIX headers, and the 4.53x could be genuinely different. **This is
  a Windows result**, and it is the largest open question this verdict leaves.

  > **Answered, 2026-10-31: it is not a Windows result.**
  > [022](../experiments/022-linux-derivation/RESULT.md) measured the same
  > question against glibc with an AOSP prebuilt clang 21.0.0. The AST is about
  > three times smaller — 27–48 MB against 85–126 MB — and the ratio **does not
  > improve**, because the compile shrank too: 61 ms against 580 ms on the same
  > unit. A derivation in compiler time alone is **0.90x to 2.54x** a compile on
  > Linux against 1.41x to 2.06x on Windows, and every row is above the 0.77
  > bar. The FAIL generalises; what had to be restated was the caveat.
  >
  > **One thing does change, and it is the useful half.** The plugin route —
  > parse and walk, no JSON — clears the bar on Linux where
  > [021](../experiments/021-derivation-phases/RESULT.md) measured it straddling
  > at 0.76–0.80x on Windows. Gated over five whole repeats it is **0.49x to
  > 0.62x, median 0.55x**, clearing the 0.77 bar on 5 of 5. So the plugin is a
  > marginal call on Windows and a comfortable win on Linux, and the difference
  > is entirely the size of the system headers.
- **The whole range.** 100 of the 1,753 commits 018 established — 5.7%, about
  7.5 hours for all of them with the verification gate on. Contiguity across
  the 1,753 is sampled at 20 points and not proven.
- **A precompiled header**, which 017 named and nothing has tested. On this
  evidence it addresses the parse and **not** the serialisation, so it is the
  smaller half of the problem — worth measuring precisely because that is a
  prediction and predictions in this project have a poor record.
- **A′, the clang plugin**, still blocked on obtaining a clang with matching
  development headers without touching any existing build environment. Its value
  has changed: Plan 3 framed it as *one parse, two products*. The measurement
  above reframes it as **not moving 75 MB of somebody else's declarations
  through a JSON pipe 37 times a build**, which is a larger prize than sharing
  the parse.

  > **Started, 2026-11-01.** [026](../experiments/026-native-extractor/RESULT.md):
  > the plugin is **closed on the available toolchain** — AOSP's clang exports 0
  > symbols for plugins, so one built against it corrupts the heap. But the
  > route is open without it: a standalone tool on libclang's C API, 17 KB, no
  > install, agreeing with the JSON pipeline on **748 project declarations
  > exactly.** It clears the bar on large units (12–51%) and **straddles it on a
  > typical one (46–91%)**, so item E is begun and not won.
- **C++ on real history.** 015 measured a Collection and named template-heavy
  code as the unknown. Unchanged.
- **The cross-project native boundary.** libuv cannot reach it.
- **The scheduler**, deferred a fifth time, and for the first time on grounds
  that are about the thing itself: scheduling work more cleverly does not make a
  derivation cheaper than a compile.
- **Energy.** Processor time is now measured properly, for the first time, with
  a job object and a control. It is still not joules, and a 4.89x on a laptop is
  the claim that wants them.
- **One machine**, four physical cores, four jobs, and a noisy one.

## What the next plan is

For the first time this is not a choice between open questions. Everything in
this project now waits on one number: **a derivation has to get 5.6x cheaper**,
and 90% of what a derivation moves is an AST the key has already decided not to
read.

So the next plan is the one that stops serialising it, and it is written:
[Plan 5](PLAN-5.md). That is A′ by a new
route — not *share the parse*, which buys the smaller half, but *ask the
compiler for the project's 903 declarations instead of all 11,025*. The
precompiled header is the cheap control to run first, because it tests the half
that can be tested without an LLVM install, and because this verdict has just
predicted it will not be enough.

Until that number moves, the honest claim is narrower than "native": **content
identity is proven correct and precise on real C history, and it is not yet
worth running there.** Both halves of that sentence are measured, and the second
half is the one that gets the headline.
