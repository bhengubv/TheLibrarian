# Experiment 019 — real C history, replayed over a graph of translation units

Fixture: `https://github.com/libuv/libuv` at `33395d14`, 25 first-parent
commits, 2026-10-05 to 2026-10-28
Toolchain: `clang-cl 21.1.6` · `cmake 4.3.1-msvc1` · `ninja 1.13.2` · MSVC
14.51.36231 · Windows SDK 10.0.26100.0 — the configuration
[018](../018-commit-range/RESULT.md) proved buildable
Units: 37, read from the project's own `compile_commands.json` at every commit

[Plan 4](../../docs/PLAN-4.md) item C. `librarian replay --graph` is .NET-shaped:
it walks `ProjectReference` edges and shells `dotnet build`. For C there are no
project edges — the graph is translation units, the edges are each unit's
include closure, and the stale set is per unit rather than per project.

## Bad news first: 47% of the wall time bought nothing

| | |
| --- | --- |
| Commits where **nothing** was stale | **20 of 24** |
| Of those, costing more than a second anyway | **4**, at 34 to 51 seconds each |
| Wall time those four consumed | **163 s of 344 s — 47% of the run** |
| What they avoided | **nothing. There was nothing to avoid** |

`headers_of` hashes **every header under the project root** into one digest, and
that digest is part of every unit's fingerprint. libuv's root contains
`src/unix/`, `test/` and `docs/` as well as the 19 headers a Windows build
reads. So a commit touching `test/test-list.h` or `src/unix/internal.h` moves
the digest, every one of the 37 fingerprints misses, and `librarian build-c`
spends 37 compiler processes deriving declaration-level keys to conclude that
nothing changed.

`418f0720` is the worst of them: *"unix: remove O_CLOEXEC fallback code"*, five
files, not one of which a Windows build compiles or includes. **50.9 seconds,
zero units stale, zero avoided.**

This is not the cold-build cost Plan 3 priced and deferred. It is a *warm*
build paying full derivation on a commit that touched nothing it reads, and it
is caused by the breadth of the fingerprint rather than by the cost of a single
derivation. 010 and 015 could not see it: the Collection's headers are all read
by all of its units, so there is no such thing there as a header change that
cannot matter.

## The answer to the question item C asks

The machinery works and all three of the plan's requirements hold.

| | |
| --- | --- |
| Commits compared | 24 (the first of the range has no predecessor and is excluded) |
| Unit rebuilds the timestamp rule would perform | **91** |
| Unit rebuilds identity performed | **36** |
| **Avoided** | **55 — 60.4%** |
| Identity worse than the timestamp rule, on any commit | **0 units** |
| Objects served from the shelf, verified byte-identical | **852** |
| Link | **40 ms per commit, 0.3% of the wall time** |

### Where the 55 came from

Only **4 of 24 commits** made anything stale at all, which is
[016](../016-libuv-fan-in/RESULT.md)'s 67.4% appearing in a live replay rather
than in a file count.

| commit | what it touched | stale | rebuilt | avoided |
| --- | --- | --- | --- | --- |
| `954c1d18` | `src/win/fs-event.c`, `src/win/winapi.c`, **`winapi.h`** | 26 | **2** | **24** |
| `ec192883` | `src/idna.c` | 1 | 1 | 0 |
| `d6d3959f` | `src/win/fs-event.c`, **`src/uv-common.h`** | 32 | **18** | **14** |
| `9bfe869b` | `src/threadpool.c`, `src/timer.c`, **`src/queue.h`** | 32 | **15** | **17** |

Three of the four are shared-header edits — the case
[016](../016-libuv-fan-in/RESULT.md) priced at 35–46% of relevant commits and
the case Plan 3 measured identity *losing* on cost. On precision it wins
clearly: `winapi.h` went stale in 26 units and mattered to 2.

`ec192883` is the control. It touches exactly one unit's source and no header,
so the timestamp rule and identity must agree exactly, and the stale set must be
exactly `{src/idna.c}`. Both were predicted by hand from the commit's file list
before the run and both came out. A stale computation that had silently
collapsed to zero would have reported a *flattering* 100% avoided on every
commit, so this is the check that makes the 60.4% worth reading.

## The two correctness gates, and why one of them is new

**Identity is never worse than the timestamp rule.** Checked per unit, not per
count: `REBUILT ⊆ STALE`. A count cannot see identity rebuilding something the
timestamp rule would have left alone, because the totals can match while the
sets differ. 0 units on 24 commits.

**No change was missed.** This is the gate that matters and this project had
never run it on a real tree. The subset check above catches identity being
*worse*; it cannot catch identity being *wrong*. A unit left on the shelf whose
object would have come out different is a silent failure that ships.

So every unit identity declined to rebuild was compiled anyway, and the bytes
compared: **852 objects, all identical.** It is only possible to run this check
because [008](../008-c-determinism/RESULT.md) established byte-identical output
for C from identical input — without that there is nothing to compare.

## What STALE means here, and the three ways it could have flattered us

A replay checks out each commit, which is what CI does and what switching
branches does. `git checkout` rewrites only files that differ, so a unit is
stale when its dependency closure contains a file the commit touched. The
closure comes from the compiler's own `-MM`, not from reading `#include` lines,
because `#if` decides what is included and `#if` is evaluated by the thing we
are trying to avoid running.

- **A unit with no closure on record is stale.** Unknown is never "unchanged".
- **A commit that changes the build files makes every unit stale under both
  rules**, because the flags themselves may have moved, and the unit list is
  re-read from cmake whenever `CMakeLists.txt` or `cmake/` is touched.
- **`--no-renames` on the diff.** With rename detection on, a moved file is
  reported once at its destination, so a file moved *out* of a directory leaves
  it looking untouched. The timestamp rule sees a deletion and an addition, so
  we must too. The same defect was found and fixed on the managed path in
  [012](../012-real-history-with-dependents/RESULT.md).

Only the **static** target is replayed. cmake emits the same 37 units twice, once
per library target, with identical flags; counting both would double every
figure and halve nothing.

## Two defects in this harness, one of which invented 852 failures

### The missing determinism flag

The first full run reported **852 missed changes**, including 37 on commits
where nothing had changed at all. A result that says the mechanism is silently
wrong on a no-op commit is not a result, it is a broken instrument.

libuv's own cmake flags do not include `-mno-incremental-linker-compatible`, and
without it clang writes the wall clock into the COFF header. Measured: two
compiles of `src/inet.c` one second apart differ in **one byte, at offset 4**,
which is `TimeDateStamp`. With the flag they are byte-identical.

`docs/TOOLCHAINS.md` records this and [008](../008-c-determinism/RESULT.md)
established it. It was in the project's own notes and the harness did not use
it.

The flag is now appended to the flags cmake reports, for both arms and every
commit, and that is the one place this experiment departs from "the flags come
from the project". It changes no code generation — only whether a clock is
written into a header — and without it there is no such thing as "the object
this input produces", so there is nothing for content identity to be the
identity *of*.

**The real fix is not the flag, it is the control.** The run now compiles one
unit twice, a second apart, and **aborts** if the bytes differ, naming offset 4
if that is where they differ. 017 refuses to publish a ratio when its control
does not reproduce 011's; this refuses to publish a verification when the thing
being verified is not verifiable.

### A shakedown that exercised nothing

The first smoke run was three commits, and all three were docs and test edits.
It passed, reported `STALE 0` throughout, and tested none of the mechanism.
"Run a control before iterating" is not satisfied by a run that happens to
succeed — the three-commit range had to be replaced by one chosen to contain a
shared-header edit, which is how `954c1d18`, `d6d3959f` and `9bfe869b` came to
be in it.

## The clang-cl dialect, and a live defect in shipped code

`compile_commands.json` from a cmake build is MSVC-dialect, and `units.rs` was
written for the GNU driver. Measured on clang-cl 21.1.6:

| What we want | GNU | MSVC | What went wrong |
| --- | --- | --- | --- |
| project headers a unit reads | `-MM` | `/clang:-MM` | `-MM` is ignored with a warning and emits no rule: the closure comes back **empty**, so every unit looks untouched by every header change |
| the expansion, no line markers | `-E -P` | `/EP` | `-E -P` **exits 0 with 0 bytes**, where `/EP` gives 1,272,373 |
| parse and stop | `-fsyntax-only` | same | nothing |
| the AST, as JSON | `-Xclang -ast-dump=json` | same | nothing |

The second row is the dangerous one and it was live in `Scheme::Preprocessed`.
`-P` is not an unknown flag to clang-cl: in the MSVC dialect `/P` means *write
the expansion to a file*, so the driver accepts it, succeeds, and prints
nothing. A key hashed from that output is the hash of the empty string —
**identical for every unit in the tree**, so every unit would recognise every
other.

`Toolchain` now carries the dialect, inferred from the executable name with
`clang-cl` checked before `clang`, and `Scheme::Preprocessed` refuses an empty
expansion rather than hashing it. The dialect is deliberately **not** in any
key: it is derived from the compiler, which is already in every key, so hashing
it would invalidate every catalogue in exchange for no information.

## What this does not show

- **The cost comparison.** This establishes the machinery and the two
  correctness gates. Whether identity is *worth running* over this history —
  wall time and total processor time against a baseline that compiles
  everything — is item D, and nothing here is a cost verdict. The 47% figure
  above is a share of this run's own wall time, not a comparison with anything.
- **A cross-project boundary.** libuv is one library. The 60.4% is avoided
  *translation unit* rebuilds inside it, and
  [012](../012-real-history-with-dependents/RESULT.md)'s 28% is avoided
  *dependent project* rebuilds across a graph. **They are different quantities
  and must not be compared.**
- **A representative range.** 24 commits over three weeks, chosen to end at
  `33395d14` and long enough to contain shared-header edits. 018 established
  1,753 commits are available; this used 25 of them, and 4 of those exercised
  the mechanism at all.
- **The tests.** `BUILD_TESTING=OFF` throughout, so libuv's own suite never
  built and nothing was run. Both gates compare bytes, not behaviour.
- **One machine, four physical cores, four jobs, and a noisy one.** Two
  measurements of the same no-op commit in this document differ by 100 ms.

## Run it

```bash
COMMITS=25 VERIFY_OBJECTS=1 python experiments/019-libuv-replay/replay.py
```

`VERIFY_OBJECTS=1` compiles every recognised unit anyway and compares the bytes.
It is off by default because it does exactly the work identity avoided, so it
roughly doubles the run; with it off the summary says in as many words that the
missed-change question was **not checked**, rather than letting the subset gate
be read as a correctness result.

Needs `cmake`, `ninja`, `clang-cl` with `llvm-lib`, an MSVC toolset with
headers, a Windows SDK, a libuv checkout, and `target/release/librarian.exe`.
Override `LIBUV`, `HEAD_REV`, `COMMITS`, `BUILDTOOLS`, `MSVC`, `WINSDK`,
`SDKVER`, `LLVM`, `CMAKE`, `NINJA` or `LIBRARIAN`. It clones the fixture into a
scratch directory and checks out commits **there**; it writes nothing to either
tree.
