# Experiment 037 — the replay, on the platform where the denominator is reachable

Fixture: `https://github.com/libuv/libuv` at `33395d14`, **100 first-parent
commits**, 2026-07-09 to 2026-10-28 — the same range
[020](../020-replay-measured/RESULT.md) replayed on Windows
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158), `cmake 3.28.3`, `ninja
1.11.1`, `ar`, Ubuntu 24.04 under WSL 2
Units: 35 at HEAD, read from the project's own `compile_commands.json` at every
commit
Harness: **020's `measure.py`, parameterised by `PLATFORM`** — same arms, same
alternation, same object-byte ground truth, same two correctness gates

[Plan 6](../../docs/PLAN-6.md) items **C**, **D** and **E**.

## Item C, decided, and not the way the plan expected

Plan 6 named `AnyPS5` as the only C++ candidate on this machine. It is not a
candidate at all:

- **It has one commit.** A replay needs history. No cost, no cleverness and no
  amount of wanting makes a single commit replayable.
- Eight of its `3rdparty` submodules are empty in this checkout, so cmake
  configures **69 of its 1254 units**
  ([035](../035-where-the-time-is/RESULT.md)).
- And 035 measured it the **worse** fixture on the figure that decides this:
  time-weighted ratio **68.3%** against libuv's **58.5%**, front-end share
  **60.2%** against **48.9%**, and smaller units — 5.5 KB median against
  6.8 KB.

So the fixture stays libuv and **what changes is the platform.** Plan 6 says
Plan 4's choice of libuv "is now known to have been close to the worst case
available". 035 and [036](../036-windows-denominator/RESULT.md) say the worst
case was the operating system: the same tree's median unit costs 81–93% of a
compile to parse on Windows and 74–77% on Linux, and 020 — the replay this
project quotes everywhere — **ran on Windows.**

## The answer: identity is as precise as ever and it costs MORE, not less

| over 99 commits | timestamp rule | identity | what was needed |
| --- | --- | --- | --- |
| Unit rebuilds | 362 | **104** | **37** |
| Of those, wasted | 325 — **89.8%** | 67 — **64.4%** | — |
| Wall | **19.5 s** | **120.2 s** | — |
| Processor | **61.3 s** | **449.1 s** | — |

**71.3% of rebuilds avoided, at 6.15x the wall time and 7.33x the processor
time.** On Windows the same range, the same harness and the same mechanism gave
73.1% avoided at **4.53x** and **4.89x**.

**Both correctness gates pass, again, on a second platform.** Identity rebuilt
a subset of the timestamp rule's set on every commit compared, and all **3361**
units served from the shelf compiled to byte-identical objects when compiled
anyway. No change was missed. The rebuild counts are within a unit or two of
020's across the two platforms, which is [024](../024-linux-precision/RESULT.md)
arriving for the second time: **precision is a property of the mechanism, not
of the platform.**

### Why it got worse on the faster platform, which is 027's trap for the third time

| | Windows ([020](../020-replay-measured/RESULT.md)) | Linux (here) |
| --- | --- | --- |
| the timestamp rule's whole 99 commits | 106.7 s | **19.5 s** |
| median unit, compile | 593 ms | **61 ms** |
| median unit, AST as JSON | 906 ms, 83 MB | **201 ms, 26 MB** |
| **derivation ÷ compile, median unit** | **1.92x** | **3.87x** |
| derivation ÷ compile, largest unit | 1.32x | **1.05x** |
| the bar, `1 − R/S` | 77.1% | **74.8%** |

The compile got **ten times cheaper** and the JSON round trip only three times
cheaper, so the ratio got **twice as bad**. This is exactly
[027](../027-precompiled-header/RESULT.md)'s finding in a third costume:
**anything that makes compiling cheaper makes identity's case worse**, and
moving to the platform where compiling is cheap is the largest such thing
available.

The bar moved against us slightly too: identity's rebuilds over the timestamp
rule's, on the commits where that is decided, is **84/333 = 0.252** here
against Windows' 60/262 = 0.229, so a derivation has to cost under **74.8%** of
a compile rather than 77.1%. It costs **387%** on the median unit. **It must
get 5.2x cheaper**, where 020 said 5.6x.

## Item D, which 016 could not answer

| the 11 commits that touch a shared header | |
| --- | --- |
| units the timestamp rule rebuilds | **333** |
| units identity rebuilds | **84** |
| objects that actually moved | **18** |
| the timestamp rule's waste | **315 of 333 — 94.6%** |
| identity's waste | 66 of 84 — 78.6% |
| commits where **no object moved at all** | **4 of 11** |

| # | commit | stale | ours | moved | header |
| --- | --- | --- | --- | --- | --- |
| 7 | `6ea389cf` | 34 | 22 | 2 | `uv.h`, `uv/unix.h`, `uv-common.h` |
| 25 | `efec5297` | 31 | **0** | **0** | `uv-common.h` |
| 32 | `162e4c01` | 26 | 2 | 2 | `unix/internal.h` |
| 42 | `e15526ad` | 26 | **0** | **0** | `unix/internal.h` |
| 47 | `840404ce` | 34 | 1 | 1 | `uv/version.h` |
| 49 | `9be264a4` | 34 | 1 | 1 | `uv/version.h` |
| 72 | `a4d2bec8` | 34 | 29 | 1 | `uv/errno.h` |
| 85 | `d6d3959f` | 31 | 17 | **0** | `uv-common.h` |
| 89 | `418f0720` | 26 | 1 | 1 | `unix/internal.h` |
| 94 | `9bfe869b` | 31 | 11 | 10 | `queue.h` |
| 95 | `19bbf90e` | 26 | **0** | **0** | `unix/internal.h` |

**Nineteen rebuilds in twenty that a shared-header commit triggers are
unnecessary**, measured by comparing object bytes rather than by reasoning
about the source — and on **four of these eleven commits nothing in the build
changed at all**, so both rules did their work for nothing. 016 counted these
commits and said it could not tell a comment edit from a real change. This is
that distinction, measured.

Three rows are worth naming individually:

- **`efec5297`, `e15526ad` and `19bbf90e`**: identity recognised **every**
  stale unit, no object moved, and it was right about all of them — and it
  still paid 6.6 to 8.0 s against the rule's 1.0 to 1.2. Being entirely
  correct does not help, because the cost is per *question asked*.
- **`a4d2bec8`** touched `uv/errno.h` and identity rebuilt **29 of 34** while
  one object moved. That is the case where whole-file identity has nothing to
  offer: the header's text really did change for every unit that reads it.
- **`d6d3959f`** rebuilt 17 units and moved **no** object, which is the
  expensive half of 008's comment-in-a-header finding on real history.

## The quiet commits, and the floor that makes them a comparison

**60 of 99 commits leave nothing stale.** Identity asks anyway, at **10 ms a
commit** — 583 ms over the range. `ninja`, deciding the same thing, costs
**5 ms wall and 1 ms processor** here, against 85 ms on Windows, so over 60
commits it pays 273 ms. **Identity loses these commits too, by 310 ms.**

On Windows this comparison was 147 ms against 85 — a loss by a factor of 1.7.
On Linux it is 10 ms against 5, a loss by a factor of **2.1**. The absolute
amounts are tiny and the direction is the same on both platforms: 016's "67.4%
of history is free" is a wash, because **a checkout between adjacent commits
does not move every modification time** — git rewrote **254 files across 99
checkouts** of a 483-file tree, against 256 the diffs name.

## What this changes

- **Plan 6's question is answered, and it is not the tree.** There is a real
  tree, on a real platform, where a derivation *can* cost less than the compile
  it avoids — 035 measured 73.1% of an optimised build's time sitting in such
  units. What fails is the **route that is wired into the product**: the JSON
  round trip, at 387% of a compile on the median unit.
- **Two routes that clear this bar are already measured and are not in `src/`.**
  [035](../035-where-the-time-is/RESULT.md) put libclang extraction at
  **58.5%** time-weighted on this tree, under the 74.8% bar; and
  [032](../032-key-from-our-own-parse/RESULT.md) put the key from our own
  compiler's parse at **1.2–4.1%** of a compile. The second clears by a factor
  of eighteen.
- **So the remaining work is an architecture decision, not a measurement.**
  That is a different place to be than Plan 5's verdict, which had no route at
  all.

## What this does not show

- **It does not measure either cheap route.** `librarian build-c` derives keys
  the way the product does today, which is the JSON scheme. Nothing here is
  evidence about what the replay would cost with 032's compiler behind it, and
  the only honest way to get that figure is to wire it in and run this again.
- **Two runs of this same replay gave 6.15x and 5.81x.** The counts were
  identical both times — they are deterministic — but the wall ratio moved 6%,
  so the cost figure is "about six times", not 6.15.
- **No C++.** Item C excluded the only candidate on this machine for having no
  history, so the C++ replay this project has wanted since
  [015](../015-cpp/RESULT.md) is still unrun and now needs a tree that is not
  here.
- **One optimisation level**, cmake's `Release`, which is `-O3` for libuv.
  035 measured the debug build failing by a wide margin and this replay did not
  run it.
- **No link time beyond the archive**, and the archive is 181 ms over 99
  commits — not a term in this.
- **`-jobs 4` on a four-core machine**, serial between arms, alternating per
  commit, on a machine [025](../025-machine-resolution/RESULT.md) measured at
  21–129% spread for one unchanging build.
- **Item D's 11 of 99 is not 016's 35–46%.** 016 counted commits touching any
  header more than one *Windows* unit reads, over 5719 commits; this counts
  commits touching a header more than one *Linux* unit reads, over 99, from the
  closures the compiler produced at each commit. The two numbers answer
  different questions and only this one is tied to object bytes.

## Two defects, one in the port and one older

**The archiver was named without a path.** `-DCMAKE_AR=ar` is written into the
ninja file as given and ninja runs from the build directory, so it became
`/tmp/librarian-020/ar`, the archive step failed, and **ninja's no-op floor was
never measured** — the one figure that makes the 60 quiet commits a comparison
rather than a column. It failed *quietly*, because the harness is allowed to
report "the floor is not measured" and carry on. Fixed by resolving the tool to
an absolute path, and the whole replay was re-run rather than borrowing a floor
from a different run, which is the defect
[DECISIONS.md](../../docs/DECISIONS.md) records three times over: a baseline
measured in its own block inherits a different machine from the thing it is
compared with.

**`shared_flags` only knew the `clang-cl` spellings.** It strips the per-unit
parts of a cmake command — the output path and the dependency file — and it
recognised `/Fo`, `/Fd` and `/Fs`, which are one token each. A plain driver is
given `-o <path>` and `-MD -MT <t> -MF <f>`, two tokens each, so on Linux the
object path would have been part of what the harness calls *shared* flags and
every compile would have carried a second `-o`. Caught by reading the function
against cmake's actual output before the first run rather than by a failure.

## Run it

```bash
bash experiments/037-the-replay-on-linux/run.sh
```

Inside WSL, or on any Linux with the AOSP clang and rust prebuilts, `cmake`,
`ninja`, `ar` and `python3`. Override `CC_DRIVER`, `LIBUV`, `COMMITS`, `JOBS`
or `VERIFY_OBJECTS`. It builds `librarian` for Linux offline from the crates
already in the Windows cargo cache — 10 seconds — clones libuv into `/tmp`,
and writes nothing to either tree.

**It is a wrapper, not a copy.** 020's harness is parameterised by `PLATFORM`
and its Windows defaults are untouched; this script supplies the Linux
toolchain and nothing else. The Windows arm was **re-run afterwards** rather
than assumed intact, and it reproduces 020's no-op floor at **84 ms against
85**, with the AST JSON at exactly the published **83 MB and 126 MB** — an
artefact size cannot drift with the machine, which is what makes it the better
check of the two.
