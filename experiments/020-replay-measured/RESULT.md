# Experiment 020 — the replay measured

Fixture: `https://github.com/libuv/libuv` at `33395d14`, **100 first-parent
commits**, 2026-07-09 to 2026-10-28
Toolchain: `clang-cl 21.1.6` · `cmake 4.3.1-msvc1` · `ninja 1.13.2` · MSVC
14.51.36231 · Windows SDK 10.0.26100.0 — the configuration
[018](../018-commit-range/RESULT.md) proved buildable
Units: 37 at HEAD, read from the project's own `compile_commands.json` at every
commit

[Plan 4](../../docs/PLAN-4.md) item D. [019](../019-libuv-replay/RESULT.md)
built the replay and **counted** what each rule would rebuild. It never ran the
other rule, it reported wall time only, and it could not say which commits
actually needed the work. This runs the timestamp rule, reports processor time
beside wall time, and compares object bytes across commits.

## Bad news first: identity avoids 73% of the rebuilds and costs 4.5x the wall time

| over 99 commits | timestamp rule | identity | what was needed |
| --- | --- | --- | --- |
| Unit rebuilds | 279 | **75** | **49** |
| Of those, wasted | 230 — **82.4%** | 26 — **34.7%** | — |
| Wall | **106.7 s** | **483.2 s** | — |
| Processor | **314.5 s** | **1537.0 s** | — |

**Identity is three times as precise and four and a half times as expensive.**
It avoids 204 of 279 rebuilds — better than 019's 60.4% over a longer range —
and pays **4.53x the wall time and 4.89x the processor time** to do it.

Plan 4's second kill criterion already fires on this case. This is the number it
fires with.

### Why precision cannot save it

A derivation costs more than the compile it is trying to avoid, so being right
is not enough. On a commit that moves a shared header, identity must derive a
key for every unit whose fingerprint misses — correctly misses — before it can
decline to compile any of them.

Write `S` for the units the timestamp rule rebuilds, `R` for the units identity
rebuilds, `C` for a compile and `D` for a derivation. Identity pays `S·D + R·C`
against the rule's `S·C`, so it wins only when

    D < C · (1 − R/S)

Over the eight shared-header commits `R/S` is 60/262, so a derivation has to
cost under **0.77 of a compile**. Measured below, it costs **4.3**. The
derivation must get **5.6x cheaper** before precision of any degree pays on this
case.

`efec5297` is the cleanest statement of it. 32 units stale, identity recognised
**all 32**, **no object moved** — identity was exactly right about every unit —
and it paid **49.3 s against the rule's 17.1 s**. There is no amount of being
right that fixes that, because the cost is paid per *question asked*, not per
answer that turns out to be wrong.

## What a derivation actually pays for, and 017 measured the wrong step

| | median unit `src/win/stream.c` (8 KB) | largest `src/win/fs.c` (109 KB) |
| --- | --- | --- |
| compile `-c` | 593 ms | 968 ms |
| parse `-fsyntax-only` | 453 ms | 484 ms |
| preprocess `/EP` | 234 ms | 250 ms |
| **AST as JSON** `-ast-dump=json` | **906 ms — 83 MB** | **1031 ms — 126 MB** |
| parse / compile | 0.76x | 0.50x |
| **(ast + /EP) / compile** | **1.92x** | **1.32x** |

**A derivation is not a parse. It is a parse plus writing the AST out as JSON**,
and on a unit that includes `windows.h` that JSON is 83–126 MB — the size of the
Windows SDK's declarations, not of the unit. Serialising it costs more than
parsing it: 906 ms against 453 ms.

[017](../017-parse-against-compile/RESULT.md) measured `-fsyntax-only` against
`-c` and published 0.77–0.84. That ratio reproduces here on the median unit
(0.76) and it is **not the cost of a derivation**. It is the cost of the cheaper
half of one.

Through the binary that actually does it, on one unit with a fresh catalogue:

| processor time | run 1 | run 2 |
| --- | --- | --- |
| compile `src/fs-poll.c` | 406 ms | 500 ms |
| `librarian build-c` on the same unit, cold | **2234 ms — 5.50x** | **2531 ms — 5.06x** |
| the same unit, warm | 78 ms — 0.19x | 78 ms — 0.16x |

**5.06x and 5.50x**, so the figure carried forward is **5.1–5.5x** and not
either sample on its own. Two runs are not a distribution either, and the spread
is 8% on a single-shot measurement of one unit; what the pair supports is the
order of magnitude, which is all the argument needs.

About 1830–2030 ms of that is the derivation. The compiler probes account for about 1200 ms
of it; the remaining ~630 ms is librarian **reading back** the 85 MB of JSON the
compiler just wrote. That matches the whole-build figure: the cold build of all
37 units is **6.26x** the rule's processor time, at **1.06x** its wall time.

[010](../010-native-interface-extraction/RESULT.md) published 87%–116% for a
derivation and that is sound for what it measured — a Collection whose units are
five lines and whose AST is a few KB. The declarations of `windows.h` are not in
it. **Both published ratios are understatements on a real tree, and this is the
restatement.**

## Which commits moved object bytes — 016's open question

Only **24 of 99 commits** made anything stale, and **49 objects moved in total**
across the whole range.

| commit | shared header touched | stale | identity rebuilt | **objects moved** | Make wall | ours wall |
| --- | --- | --- | --- | --- | --- | --- |
| `6ea389cf` | `uv.h`, `uv/win.h`, `uv-common.h` | 35 | 23 | **16** | 15.1 s | 52.2 s |
| `efec5297` | `src/uv-common.h` | 32 | **0** | **0** | 17.1 s | 49.3 s |
| `840404ce` | `include/uv/version.h` | 35 | **1** | **1** | 9.5 s | 56.1 s |
| `9be264a4` | `include/uv/version.h` | 35 | **1** | **1** | 13.5 s | 59.1 s |
| `a4d2bec8` | `include/uv/errno.h` | 35 | **0** | **0** | 9.3 s | 74.8 s |
| `954c1d18` | `src/win/winapi.h` | 26 | **2** | **2** | 8.1 s | 41.2 s |
| `d6d3959f` | `src/uv-common.h` | 32 | 18 | **1** | 10.8 s | 53.5 s |
| `9bfe869b` | `src/queue.h` | 32 | 15 | **14** | 10.8 s | 43.0 s |

**[008](../008-c-determinism/RESULT.md) generalises.** Two of the eight
shared-header commits moved **no object at all**: the timestamp rule rebuilt 67
units for nothing and identity derived 67 keys to find that out. On
`version.h` — a version bump, read by 35 units — exactly **one** object moved,
and identity found that one.

**And one row is identity's whole case.** `7a02ab5f` is
`Revert "win: don't fail fs event watch on locked files"`. Its tree is identical
to the commit before the one it reverts, so the object **moved** relative to the
previous commit and identity **recognised the reverted content from the
catalogue** and served the right bytes without compiling: **0.2 s against the
rule's 0.9 s**, verified byte-identical. A timestamp cannot see a revert; this is
the one commit in 99 where identity both changed the output and avoided the work.

`d6d3959f` is the worst precision row: 32 stale, identity rebuilt **18**, and
**one** object moved. 17 of identity's 26 wasted rebuilds over the whole range
are on that single commit.

## 016's 67.4% is a wash, not a win — and that was measured, not reasoned

[016](../016-libuv-fan-in/RESULT.md) states that 67.4% of libuv's history
touches nothing a Windows build reads, and that this is a win **only if the
replay checks out each commit**, "a checkout moves every file's modification
time, so Make rebuilds all 37 units and identity rebuilds none". The condition
was stated and never checked.

**Measured from the filesystem after every checkout: git rewrote 254 files
across 99 checkouts of a ~483-file tree** — about 2.6 per commit, against 256
named by the diff. The two missing are deletions, which remove a file rather
than touch it; the tracked count falls to match.

`git checkout` writes only what differs. So on the 75 commits of this range
where nothing is stale:

| | wall | processor |
| --- | --- | --- |
| ninja, deciding there is nothing to do (measured floor, 85 ms × 75) | **6.4 s** | **4.7 s** |
| identity, asking (147 ms each) | **11.0 s** | **30.5 s** |

**Identity loses 4.6 s of wall time and 25.8 s of processor time over those 75
commits.** It is a small, near-constant loss — not the large win the biggest
number in 016 was counted as. 016's framing holds for a *fresh* CI checkout,
which writes the whole tree; it does not hold for a checkout between adjacent
commits, and that is what a replay, a branch switch and an incremental CI job
all do.

## A bias in this harness, worth 43% of the baseline, in our own favour

The first full run reported the loss as **2.35x**. It is 4.53x.

019 treated any commit touching `CMakeLists.txt` or `cmake/` as making every
unit stale, because the flags *may* have moved. "May have" was doing the work.
Measured: **8 of 99 commits were classified that way and they carried 43% of the
timestamp rule's entire wall time** — 77.0 s of 180.7 s — and on **6 of the 8
the flags had not moved at all.** Identity rebuilt nothing on those six, no
object changed, and ninja would have rebuilt nothing either, because it rebuilds
a target when its command line changes and those command lines were identical.

So the harness was charging the rule it is measured against **58.9 s of wall
time and 204.3 s of processor time that no build system would spend**, in the
direction that makes this project look better.

The flags are now compared between commits and everything goes stale only when
they really moved. A unit the previous commit did not have is stale regardless,
because it has no object.

**This is the pattern 018 recorded and it recurred immediately**: the first
number looked like the expected answer — identity ahead of the timestamp rule on
build-file commits is exactly what the thesis predicts — so nothing about it
invited a second look. It was found by asking which commits carried the
baseline's cost, which is a question worth asking of any favourable total.

Two smaller ones, both caught by controls before they reached a number:

- **A 64-bit `HANDLE` passed as a 32-bit int.** The processor-time measurement
  uses a Windows job object; left to ctypes' defaults the handle was truncated.
  It failed loudly here, but the same defect in a less careful harness reports a
  plausible **processor time of zero**, because a per-process reading of work
  done in children is zero. The control catches it: N children each burning T
  seconds must account for about N·T, and processor time must come apart from
  wall time. Measured 4.22 s against 1.53 s on a workload that is 4.0 s by
  construction.
- **A ratio against nothing.** The shakedown printed `23004x OURS IS DEARER`
  for 552 ms against 0 ms. True, and it tells a reader nothing. A ratio is now
  printed only when the denominator clears one second; otherwise the summary
  says so and gives the absolute figures.

## The two correctness gates still pass, on four times the range

| | |
| --- | --- |
| Identity worse than the timestamp rule, on any commit | **0 units** — checked per unit, `REBUILT ⊆ STALE` |
| Objects served from the shelf, compiled anyway, byte-identical | **3588** |

The subset check catches identity being *worse*. Only the second catches it
being *wrong*, which is the failure that ships silently — and it is only
runnable because [008](../008-c-determinism/RESULT.md) established
byte-identical C output from identical input.

**Deferring did nothing over this range.** 37.0 s of bookkeeping followed the
cold build and **0 s** followed all 99 commits after it. That is
[014](../014-deferred-derivation/RESULT.md)'s own finding arriving on a real
tree: a header change is exactly where the derivation cannot be deferred,
because the key is needed to decide whether to compile. Deferral helps the first
build and nothing else here.

## How the two arms are kept honest

- **The timestamp rule is run, not modelled.** Its stale set is compiled with
  the project's flags at the same `--jobs 4`, and archived with `llvm-lib` when
  any object moved.
- **The arms alternate.** Whichever runs first reads the sources cold and warms
  the cache for the other. Baseline went first on **49 of 99** commits. 014
  measured its baseline outside the alternation and the correction cost it 11
  points.
- **`-mno-incremental-linker-compatible`** is appended to the project's flags
  for both arms on every commit — the one departure from "the flags come from
  the project", because without it clang writes the wall clock into the COFF
  header and there is no such thing as "the object this input produces". The run
  aborts on a determinism control if two compiles a second apart disagree,
  naming offset 4 if that is where they differ.
- **A unit with no closure on record is stale.** Unknown is never "unchanged".
- **`--no-renames` on the diff**, so a file moved out of a directory does not
  leave it looking untouched — the defect
  [012](../012-real-history-with-dependents/RESULT.md) fixed on the managed
  path.
- **Only the static target**, because cmake emits the same 37 units twice.

## What this does not show

- **The whole range.** 100 commits of the 1,753
  [018](../018-commit-range/RESULT.md) established — **5.7%**. At this run's
  ~25 minutes per 100 commits with the verification gate on, all 1,753 is
  roughly 7.5 hours, and it is not run.
- **A distribution.** One run per arm, alternated within it. Identity's wall
  total moved 425 s → 483 s between the two runs of this experiment, **14%**,
  which is inside [013](../013-concurrency/RESULT.md)'s 50% guard and is why the
  per-commit rows carry no claim. The 4.53x is far outside anything that
  explains.
- **Linux.** The derivation cost here is dominated by `windows.h` appearing in
  the AST of all 37 units. The same library against glibc would serialise a
  handful of small POSIX headers, and every ratio in this document could be
  different. This is a Windows result.
- **A precompiled header, or the plugin.** Both are named by
  [017](../017-parse-against-compile/RESULT.md) and neither is tested. The
  break-even figure above — a derivation 5.6x cheaper — is what either would
  have to deliver.
- **A cross-project boundary.** libuv is one library. These are avoided
  *translation unit* rebuilds; [012](../012-real-history-with-dependents/RESULT.md)'s
  28% is avoided *dependent project* rebuilds. **Different quantities, not
  comparable.**
- **The tests.** `BUILD_TESTING=OFF` throughout. Both gates compare bytes, not
  behaviour.
- **One machine**, four physical cores, four jobs, and a noisy one.

## Run it

```bash
COMMITS=100 VERIFY_OBJECTS=1 python experiments/020-replay-measured/measure.py
```

Two of the figures above are single-unit measurements the replay cannot take, so
they have their own script rather than living in a shell history:

```bash
python experiments/020-replay-measured/probes.py
```

`cold` is one unit's derivation through the binary against one compile of it —
one unit and not 37, because 37 at `--jobs 4` hides the per-unit cost behind the
scheduler. `ast` attributes a unit's AST to the source files its declarations
came from, which is what says a precompiled header addresses the smaller half.
Pass either name to run one.

`VERIFY_OBJECTS` defaults to **on** here, unlike 019: this range is four times
longer, and leaving it off would extend a precision claim onto commits the gate
never saw. With it off the summary says in as many words that the missed-change
question was not checked.

Needs `cmake`, `ninja`, `clang-cl` with `llvm-lib`, an MSVC toolset with
headers, a Windows SDK, a libuv checkout, and `target/release/librarian.exe`.
Override `LIBUV`, `HEAD_REV`, `COMMITS`, `JOBS`, `BUILDTOOLS`, `MSVC`, `WINSDK`,
`SDKVER`, `LLVM`, `CMAKE`, `NINJA` or `LIBRARIAN`. It clones the fixture into a
scratch directory and checks out commits **there**; it writes nothing to either
tree.
