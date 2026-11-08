# 049 — a Python history replayed, and 048's finding tested rather than argued

> **85%.** 2599 of 3043 module-modification events across 1685 commits of
> yt-dlp's core published the same surface they had before, so a dependent
> citing them had nothing to redo. It is the highest figure in this repository
> — above libuv's 73% — and the first one that **tests**
> [048](../048-the-replay-generalised/RESULT.md)'s claim instead of restating
> it. 048 said its three near-zeros were the fixtures and not the routes. A
> maintenance history in a fourth language says 85% through a fourth route.
> That is the claim surviving a test it could have failed.
>
> **Corrected on 2026-11-09: 2595 of 3039, still 85%.**
> [055](../055-a-go-history-replayed/RESULT.md)'s audit found a defect in
> this harness - `git log -1 <sha> -- <pathspec>` walks to an ANCESTOR when
> the commit's own diff has no added-or-modified file - and two commits of
> yt-dlp's core are pure deletions. They produced four events against file
> lists they never changed, and the surface held because nothing in those
> modules had moved. Four avoided rebuilds that do not exist, and one
> refusal that does not either. The figure is unchanged to the integer; the
> defect is fixed in run.sh, and it inflated the answer, which is the third
> time in this project that a defect failed in the flattering direction.

## What it says

```
  commits touching the scope             1685
  modules first seen (added)               76
  module-modification events             3043
  refused (unparsable at that commit)      82      81 after the correction
  its surface moved - propagates          444
  surface held - AVOIDED                 2599    2595 after the correction
  of the rebuilds timestamps would do     85%     85%
  wall                                  1840s
```

The five corrected events are `9d83ad93` (`YoutubeDL.py`, `__init__.py` and
`utils.py` avoided, `__main__.py` refused) and `ab96d1ad`
(`postprocessor/ffmpeg.py` avoided). Both commits are `[cleanup]` deletions
that added and modified nothing, so under the fixed walk neither produces an
event at all. 055 has the mechanism.

The fixture is `bhengubv/yt-dlp`, synced to upstream the day of the run, scoped
to `yt_dlp/` **without** `extractor/`: 72 modules of core, 1043 site extractors
left out. That exclusion is the one judgment in the experiment and it cuts
against the figure — an extractor is one class added in bulk, which 048 showed
is exactly the additive shape identity cannot help with. Including them would
have been choosing the fixture to flatter the answer.

## The shape had to change, and that is the contribution

047 and 048 replay ONE unit over a history. For Swift's module and Rust's crate
that is right. For a language whose unit is the **file** it is not, and 048's
own reading of its near-zeros was that three commits, 36 and 49 are too small a
denominator to mean anything.

So 049 counts **module-modification events** — every (module, commit) pair
where that module's bytes changed. 1685 commits over 72 modules produce 3043 of
them, which is two orders of magnitude more evidence than 047 had, and it is
the same question libuv's replay asked of 37 translation units.

Three rules, two carried over and one new:

- the original is never checked out — 002's rule.
- the unit's sources are discovered per commit, never assumed.
- **nothing is checked out at all.** A commit's version of a module is read
  straight out of the object store with `git show`. A checkout of this tree
  moves 24,000 files to look at the three that changed, and 048 measured that
  `git checkout` dominated its clock — "nearly all of it," on a 6654-file
  repository. 1685 commits in 31 minutes is what removing it buys.

Only modules whose bytes changed are re-surfaced. That is not the identity rule
being assumed into the answer: a surface is a function of the bytes, so a
module whose bytes held cannot have moved, and the three-way comparison is
untouched.

## Why the figure was not believed on sight

048's defect "failed in the flattering direction" — a broken extraction
returned a constant, every change read as AVOIDED, and the result was a
plausible 61% that nothing in the run complained about. 85% is the same shape
of answer. So it was audited four ways before being written down.

**A control first, on one subdirectory.** `yt_dlp/utils` alone: 154 commits,
179 events, **67% avoided**. Two of its AVOIDED events were read as diffs
rather than counted — `46f1370e` renames `__str__` to `__repr__` and adds a
module-level `__name__` assignment, both dunder names and neither published;
`08916a49` rewrites three docstrings and replaces a public method's body,
leaving the signature alone. Correct in both cases, and the digests visibly
move and hold rather than sitting on a constant.

**The gap probe, 15 mutations.** [probes.sh](probes.sh) states beforehand what
each mutation must do to the surface. 032's lesson governs the list: five
plausible mutations found nothing there and two written against the rules found
sixteen, so the last four here aim at the route's own documented exclusions.

| must MOVE | must HOLD |
| --- | --- |
| a public method renamed | a public method's BODY rewritten |
| its parameter renamed | a comment added |
| it gains a parameter | a docstring reworded |
| it is made private | a private method renamed |
| it gains a decorator | **a default VALUE changed** |
| a new public method appears | **a class attribute's VALUE changed** |
| a class gains a base | |
| **a class attribute appears** | |
| **a return annotation appears** | |

**15 of 15 agreed.** A refusal counts as satisfying a must-move, because the
unit is then reported changed, which is the safe direction; it does not satisfy
a must-hold.

**The largest avoided changes, read individually.** Joining every event to its
diff size says the AVOIDED events average 13.5 changed lines and the
propagating ones 49.6 — the right way round, but the three biggest AVOIDED
events changed **1615, 1614 and 1614** lines of `yt_dlp/utils.py`, which
demanded an explanation. All three are the same thing: a module-level list of
Chrome version strings being rewritten, then reverted, then reverted again. The
route publishes `name std_headers` and not its value. That is the documented
exclusion, tested by the probe above, and **this is where the top of the 85%
comes from.**

**Every event where a declaration line changed.** 574 events have an added or
removed `def`/`class` line in their diff, and the replay called **124 of them
AVOIDED** — which would be the one failure this project cannot have if those
declarations were published. Four were read in full and all four are functions
nested inside a function body: `download_fragment` and `append_fragment` inside
a method of `hls.py`, `ensure_dir_exists` inside one of `YoutubeDL.py`,
`is_webp` inside one of `embedthumbnail.py`, and `parse_retries` at line 184 of
`__init__.py`, inside `_real_main` at line 52. None is a class member, and a
class member would have moved the surface, because the route walks class
bodies — which is what the "a new public method appears" probe checks.

## The refusals are the route failing closed

82 events refused, and every one is a package `__init__.py`. They publish by
star-import:

```python
from .traversal import *
from ._utils import *
```

Python's `ast` sees the import and not what it brings in, so `py-surface`
prints nothing, and the product rejects that rather than accepting it:
**"python succeeded and printed nothing. An empty interface is not an
interface."** An empty surface would claim the module publishes nothing and
therefore never changes — a module that re-exports the whole of `utils` would
become invisible to every dependent. Refusing costs that module a rebuild on
every commit, which is principle 7 doing its job: when certainty is
unavailable the answer is "changed".

It is a real gap in Python's route, not a defect in the measurement, and the
direction it fails in is the only acceptable one.

## Where this sits against the rest

| tree | its history | avoided |
| --- | --- | --- |
| **yt-dlp core, Python (049)** | **a 5-year maintenance history** | **85%** |
| libuv, C ([020](../020-replay-measured/RESULT.md), [037](../037-the-replay-on-linux/RESULT.md)) | a 15-year-old library | 73%, 71.3% |
| re2, C++ ([041](../041-a-cpp-tree-replayed/RESULT.md)) | a mature library | 37.1% |
| CircleAI C# ([012](../012-real-history-with-dependents/RESULT.md)) | the mature original | 28% |
| CircleAI Kotlin ([048](../048-the-replay-generalised/RESULT.md)) | a port | 2% |
| CircleAI Rust (048) | a port | 0% |
| aether-media Swift ([047](../047-a-swift-module-replayed/RESULT.md)) | first implementation, then renames | 0% |

048 argued the near-zeros were the commits rather than the languages, from a
pair inside one repository: 28% for its mature C# against 2% for its recent
Kotlin port. That argument was open to the objection that it had been
constructed after the fact. 049 is the prediction it implies, run in a language
that had never been replayed, against a tree chosen for its history before any
figure was computed. It came back at the top of the range.

## What this does not show

- **No cost.** Nothing here derives a dependent, so what an avoided rebuild
  would have been worth is unmeasured. `D < C(1 − R/S)` is untouched. The
  avoided events are counted, not priced, and 020's lesson was that a count is
  not a cost.
- **Python has no compile**, so "a rebuild avoided" means a dependent's
  derivation avoided — a test run, a type check, a bundling step — and not a
  compiler invocation. The figure is a property of the identity scheme, not a
  saving anybody has felt yet.
- **The value exclusion is sound for Python and would not be for C++.** A
  Python default argument is evaluated in the callee, so a caller cannot have
  baked it in; a C++ default argument is substituted at the call site. The
  probe that holds here must fail there, and the same goes for a module-level
  constant a compiled language would fold into its dependents. Three of the
  largest avoided events in this run rest on that distinction.
- **The surface is a parse, not a compiler's answer.** Python publishes no
  interface, so this route reads the language's own `ast` and prints what it
  finds. Anything replaced at runtime is outside it, and that is the floor the
  language sets rather than a choice of this project's.
- **One scope in one tree.** 72 modules of one project. The extractors were
  excluded for a stated reason, and a run that includes them would answer a
  different and much more additive question.
- **81 refusals is 2.7% of the events**, all of one shape. A tree that uses
  star-import re-exports more heavily would refuse more, and the figure would
  fall rather than the claim weakening.

## Run it

```bash
FIXTURE=/path/to/yt-dlp bash experiments/049-a-python-history-replayed/run.sh
```

`SCOPE` and `EXCLUDE` point it elsewhere in the tree, `WORK` to run two at
once, and `LANG_` is the parameter 024's rule reserves for the next language.
The control was `SCOPE=yt_dlp/utils`, which takes two minutes and is the right
first move on any new fixture.

```bash
FIXTURE=/path/to/yt-dlp bash experiments/049-a-python-history-replayed/probes.sh
```

The gap probe is seconds, and it is the one of the two that can find a missed
change.
