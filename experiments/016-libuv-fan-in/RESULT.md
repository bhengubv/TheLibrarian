# Experiment 016 — how often a real tree edits a shared header

Fixture: `https://github.com/libuv/libuv` at `33395d14`, 5719 commits with
merges excluded
Toolchain: `clang 21.1.6` | Target: `x86_64-pc-windows-msvc`
**Nothing was compiled and nothing was linked.** Every figure here comes from
`clang -MM` and `git log`.

[Plan 3's verdict](../../docs/VERDICT-3.md) named one question as the deciding
one and said it had never been asked: **how often is a shared header actually
edited?** Identity loses 7% to 25% on a shared-header edit and wins 4.4x to 6.3x
on everything else, so the frequency decides whether the loss matters.

## The answer, and it is the bad one

**35% to 46% of the commits a Windows build cares about touch a shared header.**

| Window | Relevant commits | Shared header | Units only | Private header |
| --- | --- | --- | --- | --- |
| all history | 1865 | **859 (46.1%)** | 1002 (53.7%) | 4 (0.2%) |
| last 1000 | 321 | 147 (45.8%) | 171 (53.3%) | 3 (0.9%) |
| last 500 | 173 | 72 (41.6%) | 99 (57.2%) | 2 (1.2%) |
| last 200 | 60 | **21 (35.0%)** | 39 (65.0%) | 0 (0.0%) |

The loss case is not a corner. It is roughly every other commit that touches the
Windows build at all, and the hope that it was rare is dead. The trend over
recent history is downward — 35% in the last 200 commits against 46% over all of
it — and 60 commits is too few to call that a trend rather than noise.

## What cuts the other way, and the condition attached to it

> **The condition does not hold. Restated 2026-10-31.** The 67.4% below is
> correct and the win drawn from it is not.
> [020](../020-replay-measured/RESULT.md) measured the filesystem after each of
> 99 checkouts: **git rewrote 254 files in a ~483-file tree**, about 2.6 a
> commit, because `git checkout` writes only what differs. So on a commit that
> touches nothing a Windows build reads, ninja decides there is nothing to do in
> a measured **85 ms** and identity asks for **147 ms** — a small constant loss
> over those commits rather than the largest win in this file. The framing holds
> for a *fresh* CI checkout, which writes the whole tree; it does not hold for a
> checkout between adjacent commits, which is what a replay, a branch switch and
> an incremental CI job all do.

**67.4% of libuv's history — 3854 of 5719 commits — touches nothing a Windows
build reads**, because libuv carries every platform's implementation in one tree
and most commits are somebody else's platform.

That is a win over the timestamp rule **only if the replay checks out each
commit**, which is what CI does and what a developer switching branches does: a
checkout moves every file's modification time, so Make rebuilds all 37 units and
identity rebuilds none. If instead the tree is edited in place, neither
mechanism does anything on those commits and the 67.4% is a tie rather than a
win. The condition is stated because the number is worthless without it.

## The fixture, measured rather than assumed

**37 translation units**, taken from the project's own `CMakeLists.txt` WIN32
branch — 12 common plus 25 Windows. A glob of `src/` gives 87 and would key
units a Windows build never compiles.

**19 project headers reached. 17 are shared, 2 are private.**

| Header | Units that read it | Commits that edit it |
| --- | --- | --- |
| `include/uv.h` | 35 of 37 | **495** |
| `src/win/internal.h` | 26 | 131 |
| `src/uv-common.h` | 32 | 107 |
| `include/uv/version.h` | 35 of 37 | 96 |
| `src/win/winapi.h` | 26 | 77 |
| `include/uv/win.h` | 35 of 37 | 31 |
| `src/win/req-inl.h` | 14 | 21 |
| `src/win/handle-inl.h` | 16 | 20 |

`include/uv.h` is the whole problem in one line: read by 35 of 37 units and
edited in 495 commits. `include/uv/version.h` is the same shape with a sharper
point — it is read by all 35 and it is what a release bumps, so **every libuv
release invalidates every unit's fingerprint**, and the only thing that changed
was three integers.

Only one unit, `src/win/snprintf.c`, reads no project header at all.

## Units of ordinary size, at last

```
  total      748663 bytes over 37 units
  median       8723  src/win/stream.c
  largest    111647  src/win/fs.c
  smallest     1487  src/strscpy.c
```

Every cost figure this project has published was measured on units of about
**200 bytes**, where `-fsyntax-only` is 83% of a full compile and deriving a key
therefore costs about as much as compiling. `src/win/fs.c` is 550 times that
size. Whether compiling dominates parsing at this size is the single number most
likely to change a published conclusion, and **this experiment does not measure
it** — it compiles nothing.

## A measurement defect, caught before publishing for once

The first version resolved each unit's headers by scanning `#include "..."`
lines, and reported **51.5%**.

That is wrong, because `uv.h` selects its platform header with `#if`. A textual
scan counts `include/uv/darwin.h`, `src/unix/internal.h` and
`src/unix/os390-syscalls.h` among the shared headers of a *Windows* build, so
every unix-only commit that touches one was counted against it. Asking the
preprocessor instead cuts the reached header set from 30 to 19 and the answer
from 51.5% to **46.1%**.

The script asks `clang -MM` and says so in its own header comment, because the
cheaper method is wrong in the direction that flatters nobody and the difference
is 5 points on the only number the experiment exists to produce.

## What this does not show

- **Nothing was compiled.** No object bytes, no parse-to-compile ratio, no
  derivation cost, no link. Every number here is a file list.
- **"Touches a shared header" is not "loses 25%".** It means every reader's
  fingerprint misses and its key is re-derived. Whether that ends as a 7% loss
  (the header moved no objects), a 25% loss (it moved some), or a win (it moved
  most) depends on object bytes, which are not measured here.
  [008](../008-c-determinism/RESULT.md) showed a comment in a shared header
  moves nothing at all, so some share of these 859 commits cost identity almost
  exactly the derivation and nothing else.
- **No claim that any of these commits build.** Not one was configured,
  compiled or linked under the declared toolchain. Establishing a range that
  does is Plan 4's own item, and it can fail.
- **One project, one platform, one header hierarchy.** libuv's `uv.h` is a
  public API header read by nearly every unit, which is close to the worst
  possible shape for an over-broad fingerprint. A tree whose headers are mostly
  internal and narrow would give a different number, and this is one data point
  rather than a rate for C.
- **Commits, not edits.** A squashed pull request is one commit here. What a
  person does between two builds is a different and smaller thing, and probably
  touches headers at a different rate.
- **Merges excluded**, which drops 101 commits and is why the total is 5719
  rather than 5820.

## Run it

```bash
python experiments/016-libuv-fan-in/fan-in.py
```

Needs `clang`, an MSVC toolset with headers, a Windows SDK, and a libuv checkout.
Override `LIBUV`, `CLANG`, `VCTOOLS`, `WINSDK` or `SDKVER` to point it
elsewhere. It writes nothing — not to the repository and not to the fixture.
