# Experiment 018 — how far back does a real C tree build under one toolchain?

Fixture: `https://github.com/libuv/libuv` at `33395d14`, 5313 first-parent
commits, 2011-03-23 to 2026-10-28
Toolchain: `clang 21.1.6` (clang-cl, MSVC frontend variant) · `cmake 4.3.1-msvc1`
· `ninja 1.13.2` · MSVC 14.51.36231 · Windows SDK 10.0.26100.0
Targets: `uv` shared and `uv_a` static — 37 units each at HEAD, 74
`compile_commands.json` entries

[Plan 4](../../docs/PLAN-4.md) item B, which the plan calls **a gate, and it may
fail**: items C and D replay real C history, a replay needs a contiguous range
of commits that build, and nothing in [016](../016-libuv-fan-in/RESULT.md) or
[017](../017-parse-against-compile/RESULT.md) built anything at all.

## The answer: the gate does not fail, and it is not the toolchain that stops it

| | |
| --- | --- |
| Furthest commit that builds | **offset 1752 — `7e6681f7`, 2018-06-14** |
| Nearest commit that fails | offset 1753 — `3045fe12`, 2018-06-14 |
| Why it fails | `The source directory does not appear to contain CMakeLists.txt` |
| What `7e6681f7` is | **`build: add a cmake build file`** — the commit that introduced CMake to libuv |
| Range available | **1,753 commits · 2018-06-14 to 2026-10-28 · 8.4 years · 33% of libuv's history** |

**Today's toolchain configures and builds libuv across the entire history of
libuv's CMake build.** The boundary is not `_WIN32_WINNT`, not C11, not a 2024
SDK against 2018 source, and not a compiler that has moved on — it is the fact
that before 2018-06-14 there was no CMake build to run. The plan expected the
toolchain to give out "some distance back" and it does not give out at all.

That matters beyond this fixture, because the thing being tested is a
configuration **nobody builds**: a 2026 clang against 2018 source, with no
historical pinning. Plan 4's rule 1 forbade pinning per commit on the grounds
that it would measure something nobody runs. The cost of obeying that rule turns
out to be zero here.

### Kill criterion: *no usable commit range exists* — **does not fire**

> If a real C tree cannot be built across a sequence of commits under one
> declared toolchain, then this project cannot measure real native history
> without pinning historical toolchains per commit.

1,753 commits are available and the replay in items C and D needs far fewer —
[012](../012-real-history-with-dependents/RESULT.md)'s managed-path replay was
30. The range is reported here as **found**, per the plan's rule 2, and the
surplus is real rather than convenient.

## What was actually built, and what is therefore not yet claimed

**20 commits were built. All 20 passed.** They are spread across the range by an
exponential probe and two bracket searches:

| offset | commit | date | result | seconds | units |
| --- | --- | --- | --- | --- | --- |
| 0 | `33395d14` | 2026-10-28 | PASS | 24–46 | 37 |
| 1 | `9d8bbff7` | 2026-10-28 | PASS | 31 | 37 |
| 10 | `4cf8d9bf` | 2026-10-17 | PASS | 31 | 37 |
| 50 | `abe835d4` | 2026-09-25 | PASS | 32 | 37 |
| 100 | `4b9d359b` | 2026-07-08 | PASS | 39 | 37 |
| 250 | `12fbd344` | 2025-08-24 | PASS | 46 | 37 |
| 500 | `f55628ee` | 2024-03-22 | PASS | 34 | 37 |
| 1000 | `a98839d7` | 2021-05-28 | PASS | 28 | 35 |
| 1250 | `7d988e07` | 2020-03-15 | PASS | 20 | 35 |
| 1375 | `e56e42e9` | 2019-10-16 | PASS | 16 | 35 |
| 1390 | `f261d04d` | 2019-10-08 | PASS | 16 | 35 |
| 1394 | `645be48a` | 2019-10-04 | PASS | 16 | 35 |
| 1396 | `edbf2934` | 2019-10-04 | PASS | 16 | 35 |
| 1397 | `ae12376d` | 2019-09-26 | PASS | 19 | 35 |
| 1450 | `0a6771ce` | 2019-08-09 | PASS | 19 | 34 |
| 1500 | `9a417319` | 2019-06-07 | PASS | 19 | 34 |
| 1600 | `176db217` | 2019-01-16 | PASS | 18 | 34 |
| 1700 | `c0c672e1` | 2018-09-03 | PASS | 19 | 33 |
| 1750 | `e179bd1b` | 2018-06-14 | PASS | 18 | 33 |
| 1751 | `1a0f6195` | 2018-06-14 | PASS | 18 | 33 |
| 1752 | `7e6681f7` | 2018-06-14 | PASS | 19 | 33 |

**Contiguity is not proven and this document does not claim it.** A contiguous
range requires every commit in it to build, and 20 samples of 1,753 are 1.1%.
What is measured is the *boundary* — where the toolchain stops being able to
configure the project at all — and a sample that found no failure anywhere above
it.

The walk that would prove it is **1,753 commits at 16 to 46 seconds each,
roughly 11 hours** on this machine, serial. It is not run here.

**A bisect would not do instead, and the harness says so in its own docstring.**
Bisection assumes the property is monotone — that once it builds it builds all
the way back — and it is not: a single bad commit inside the passing region ends
a contiguous range while everything older still builds. The two bracket searches
in the table above are labelled in the code as probes that assume monotonicity
"here and only here", and they size the walk rather than replace it.

**The unit count moves across the range**: 37 units at HEAD, 35 by 2021, 34 by
2019, 33 at the 2018 boundary. Item D must take the unit list from each
commit's own `compile_commands.json` rather than from HEAD's, or it will compare
a 33-unit build against a 37-unit expectation.

## Two defects in this harness, and the second one nearly got published

### It raced itself, and produced a PASS and a FAIL for the same commit

The first run was launched with a trailing `&` inside a tool call that also had
its own backgrounding. The tool reported success when the `echo` finished; the
real job was detached and **kept running**. A second run was then started
against the same clone and the same build directory.

Two processes checked out different commits in one working tree and built into
one directory. The symptoms were `Device or resource busy` on the build
directory, `Unable to create '.git/index.lock'` on the checkout — and a CSV with
**two rows for offset 500, one FAIL and one PASS**. Offsets 10 and 50, four
weeks from a HEAD that builds, were recorded as `FAIL configure`.

None of that run was a measurement. Three guards were added:

- **A lock file.** A second instance refuses to start.
- **The checkout is verified.** `git checkout` can fail — a stale `index.lock`
  is enough — and the build that follows then measures the *previous* commit's
  tree and files it under this commit's sha. The walk now reads `HEAD` back and
  aborts if it is not what it asked for.
- **The build directory is new, not cleaned.** Removing it can fail on Windows
  while anything holds a handle, and a partial removal leaves another commit's
  cmake cache behind. Each visit gets its own directory.

### It reported libuv's boundary at a commit that was its own missing flag

With the race fixed, the probe gave a clean, coherent, **wrong** answer:
everything back to offset 1000 passed, offset 1500 failed, and a bracket search
pinned the boundary at

```
  furthest offset known to build: 1396 (edbf2934, 2019-10-04)
  nearest offset known to fail:   1397 (ae12376d, 2019-09-26)
```

`edbf2934` is the commit **`project(libuv LANGUAGES C)`**. Before it, libuv's
CMakeLists said a bare `project(libuv)`, which enables C *and* C++. The harness
declared `CMAKE_C_COMPILER=clang-cl` and nothing for C++, so cmake auto-detected
`clang++` — the **GNU** frontend variant — alongside clang-cl's **MSVC** variant,
and cmake 4 refuses the mix:

```
  The current configuration uses the Clang compiler tool with mixed frontend
  variants, both the GNU and in MSVC CL like variants.  This is not supported.
```

**The boundary landed exactly on the commit that made the harness's omission
stop mattering.** A one-line fix — declare `CMAKE_CXX_COMPILER` as the same
clang-cl, one value for every commit including HEAD, so rule 1 still holds —
moved the boundary 356 commits further back, from 2019-10-04 to the arrival of
CMake itself.

That is the fourth time in this project a harness has produced a plausible,
internally consistent number that was about the harness. 017's floor probe
reported 174% of a quantity it cannot exceed, which is impossible on its face
and therefore caught. **This one was not impossible on its face** — "a 2026
clang stops working on 2019 source" is exactly what Plan 4 predicted would
happen, and it would have been published as a finding that confirmed the plan's
own expectation. It was caught only because the number fell on a suspiciously
round landmark and the landmark was checked.

The lesson is narrower than "measure, do not reason", which this project already
has. It is: **a result that confirms what you expected gets the same audit as
one that does not.** The expected answer is the dangerous one, because nothing
about it prompts a second look.

## What this does not show

- **Contiguity, as stated above.** The boundary is measured; the 1,753 commits
  between it and HEAD are sampled at 20 points.
- **That the builds are correct.** This is a gate: configure exits 0 and ninja
  exits 0. Nothing was run, nothing was tested, and no object bytes were
  compared. `BUILD_TESTING=OFF` throughout, so libuv's own test suite never
  built.
- **Anything about identity or the catalogue.** No key was derived here. This
  establishes the range that items C and D will replay and nothing else.
- **That the range is the same on another platform.** The boundary is the
  arrival of `CMakeLists.txt`, which is platform-independent, but every build in
  it is Windows and the 33-to-37 unit counts are the Windows unit set.
- **One machine, four physical cores, serial throughout.** Timings are recorded
  because the walk's cost is budgeted from them; they carry no claim and two
  measurements of HEAD in this document differ by 22 seconds.

## Run it

```bash
python experiments/018-commit-range/range.py probe
```

`probe` samples offsets to size the walk, `boundary` narrows a bracket, and
`walk` is the contiguous run that proves the range — one commit at a time,
stopping at the first failure, budgeted by `MAX_COMMITS`.

Needs `cmake`, `ninja`, `clang-cl` with `lld-link` and `llvm-lib`, an MSVC
toolset with headers, a Windows SDK, and a libuv checkout. Override `LIBUV`,
`HEAD_REV`, `BUILDTOOLS`, `MSVC`, `WINSDK`, `SDKVER`, `LLVM`, `CMAKE`, `NINJA`,
`MAX_COMMITS`, `PROBE` or `BRACKET`. It clones the fixture into a scratch
directory and checks out commits **there**; it writes nothing to either tree.
