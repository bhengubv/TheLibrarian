# 039 — Sharing the headers across the units of one build

**A build of libuv runs 2.5 to 3.1 times faster, with every object
byte-identical and every key unchanged.** The lever is not the one
[038](../038-wiring-the-own-parse-key/RESULT.md) named: a path-to-tokens cache
is worth at most 27% and this is worth 86%, because **lexing is a quarter of a
compile and conditionals and macro expansion are nearly three fifths of it**.

And the measurement that mattered most was not of the cache at all. 038's
figures and this harness's first run disagreed by a factor of eight on the same
unit, and the whole difference was **which filesystem the tree was on**: 893 ms
on the Windows mount against 100 ms on the local disk, with four fifths of it in
`is_file` calls searching the include path.

| | |
| --- | --- |
| a build of libuv's 44 units, one process, shelf off | **5911, 5813, 6434 ms** |
| the same build, shelf on | **1886, 2287, 2161 ms** |
| | **3.13x, 2.54x, 2.98x** |
| objects byte-identical either way | **44 of 44** |
| keys identical either way | **44 of 44** |
| published rows identical either way | **44 of 44** |
| 032's eight mutations, snapshots taken with the shelf on | **0 missed changes** (5 of the 8 mutated snapshots; 3 mutations break a unit on purpose and fell back to one process per unit) |

## What this measures and why it was measured first

038 ended with a lever and a bound: *81-105% of every derivation is work every
other unit in the same build has already done*, and *lexing is context-free, so
a cache from path to token stream is sound where a cache of expanded output
would not be*.

**That argument is about soundness and says nothing about size.** If lexing were
a tenth of preprocessing, a perfect token cache would remove a tenth of a tenth
of a build and the 81-105% would sit where it was. Building it and measuring
afterwards is how [017](../017-parse-against-compile/RESULT.md) and
[032](../032-key-from-our-own-parse/RESULT.md) both came to publish a real
figure for work that was not the work they meant. So the preprocessor was made
to count its own time first - `--stage-timing`, counters in `pp.rs`, not a
profiler and not a difference of two wall times.

### Where a compile's time actually goes

44 units of libuv, release build, the tree on the local disk, the minimum of
three runs per unit:

| stage | ms | share of a compile |
| --- | --- | --- |
| read: open and read the bytes | 85 | 1.5% |
| intern: keep the text for diagnostics | 11 | 0.2% |
| **lex: bytes to preprocessing tokens** | **1517** | **26.1%** |
| find: search the include path | 104 | 1.8% |
| **expand: conditionals and macros** | **3388** | **58.4%** |
| *(preprocessing, all five)* | *5128* | *88.3%* |
| parse: tokens to a tree | 653 | 11.2% |
| codegen: a tree to assembly | 24 | 0.4% |
| **a whole compile** | **5804** | **100%** |

### How much of it repeats

| | files | KB |
| --- | --- | --- |
| opened, summed over every unit | 18,251 | 127,291 |
| distinct across the whole build | 321 | 1,922 |
| of those, opened by more than one unit | 244 | 1,224 |

**98.5% of the bytes this build reads are bytes another unit has already read.**
321 distinct files, opened 18,251 times.

### So the two caches are worth very different amounts

| cache | what it removes | bound |
| --- | --- | --- |
| path to tokens — 038's lever | read, intern, lex | **27.4%** |
| an include's whole expansion, keyed on macro state | all of preprocessing | **86.6%** |

Both are upper bounds: they assume a hit costs nothing, and a hit costs at least
a copy of the tokens. The second one was built. **It removed 61%, 66% and 68% on
the three rounds, against a bound of 86.6%**, and the gap is the copy: a replay
clones the tokens it serves.

## What makes it sound

A file's preprocessed output is a function of its bytes and of the state it was
entered with. The bytes are the cache key's path. The state is:

- **Every macro the file consulted** — and *consulted* includes a name that
  turned out **not** to be a macro, because an identifier that expands to
  itself here expands to something else in a unit that defined it. Recorded as
  the name and its signature-or-absence, on first consultation, and **not**
  recorded for anything the include defined itself: a file that defines `X` and
  then uses it does not depend on `X`'s value at entry.
- **Which files `#pragma once` had already seen.** In both directions. A header
  the subtree *skipped* must have been seen before a replay, or the replay is
  missing its tokens; a header the subtree *read* must **not** have been seen,
  or a fresh run would have skipped it and the replay includes it twice.
- **Where the file was found on the include path**, because `#include_next` from
  inside it searches from after that point.

An include guard needs no special case: it is a macro test, so it is in the
dependency set already. Every nested include's dependencies travel up to its
includer — `Frame::absorb` — or a file that includes another would be recorded
as depending on nothing the inner one depended on, and would then be replayed
somewhere the inner one's conditions do not hold.

### What it assumes, stated rather than hoped

Within one build the include path does not change underneath us: a
`__has_include` answered yes stays yes, and a header's bytes stay put. A build
that rewrote its own headers while running would need each include hashed as
well, which is a read and a hash per include and would spend much of what this
saves. **`#warning` inside a replayed include does not print a second time**,
because a replay does not re-run directives. That is a diagnostic, not a result.

## The gates

| | |
| --- | --- |
| unit tests | **221 pass**, including three for the shelf |
| objects, shelf off vs on | **44 of 44 byte-identical** |
| keys, shelf off vs on | **44 of 44 identical** |
| published surfaces, shelf off vs on | **44 of 44 identical** |
| 032's mutations, every snapshot taken with the shelf on | **8 of 8, 0 missed** |

The three unit tests are the ones a cache of preprocessed output has to pass:

- **a replay is refused when a macro the include tested has moved** — a header
  with `#ifdef FLAVOUR`, read by one unit that does not define it and one that
  does. The second unit must compile the other branch, and the shelf reports
  zero hits. This is the failure that would look perfectly healthy.
- **a replay of a matching state produces the same tokens** — cold and warm
  output compared directly.
- **a macro the include expanded is still in the key after a replay** — a replay
  that forgot to report what it expanded would leave those macros out of the
  published key, and a change to one of them would then move no key at all.

[032](../032-key-from-our-own-parse/RESULT.md)'s harness takes every snapshot in
one process with the shelf on when `SHARE=1`, so the mutation gate covers the
shelf and not only its own arm. Three of the eight mutations break a unit on
purpose; the batch stops at the first unit it cannot compile, so those three
snapshots fall back to one process per unit and say so. **M7 (a macro's body)
and M8 (an inline function's body) — the two mutations a cache of preprocessed
output is most likely to miss — were both taken with the shelf on.**

## The control nobody asked for, which corrected everything else

The first run of this harness compiled libuv where it lives, on `/mnt/c`. The
second compiled a copy on `/tmp`:

| | the same unit, `idna.c` |
| --- | --- |
| on the Windows mount (9p) | **893 ms** |
| on the local disk | **100 ms** |

Same binary, same flags, same bytes. And the breakdown says where it went: on
the mount, **searching the include path is 79.7% of a compile** — one `is_file`
per directory per `#include`, about 390 includes against a dozen directories,
every one a round trip to another operating system. On the local disk it is
1.8%.

Two things follow. **Every figure this project has published about preprocessing
was measured on a local copy or on Windows itself, and this harness nearly
published a 9p mount as a property of a compiler.** And the include search had
been inside a bucket labelled *conditionals and macro expansion* until this run
split it out — a measurement attributing a thousand stat calls to the macro
expander, which is 017's defect in a fourth costume.

## What the shelf holds, and why 13 entries do all the work

```
shelf   hits=74  misses=2061  entries=13  kept=13  refused=0  tokens_held=334828
```

2061 probes, 74 hits. That looks poor and is not: the thirteen entries are the
thirteen *big* includes, and a hit on one of them replays its whole subtree.
Nothing below 4096 output tokens is shelved, because the thousands of tiny
headers in a glibc tree are most of the files and little of the time, and
caching every one would hold the include tree in memory once per level.

## What this does not show, and the trap it walks into

- **It is our compiler's shelf and nobody else's.** A build driven by clang
  cannot use it. Every ratio this project publishes against a *clang* compile is
  untouched by this.
- **It does not change D/C for the own-parse route.** A derivation is `pp +
  parse`, a compile is `pp + parse + codegen`, and codegen is **0.4%** of a
  compile here. The shelf makes both sides cheaper by about the same factor, so
  a parse is still ~99% of a compile and
  [038](../038-wiring-the-own-parse-key/RESULT.md)'s conclusion stands: a
  derivation whose only purpose is to decide costs what it was trying to avoid.
- **And it makes the marginal walk look worse, which is
  [027](../027-precompiled-header/RESULT.md)'s denominator trap for the fifth
  time.** The walk over the parse tree is unaffected by the shelf; the compile
  it is divided by just got three times cheaper. 032's 2.3-11.5% of a release
  compile becomes roughly **7-35%** of a compile with the shelf on. Anything
  that makes compiling cheaper makes identity's case worse, and this is the
  largest single thing this repository has done to make compiling cheaper.
- **No replay, no history, no cost ratio.** This is one tree at one commit. What
  it does to a replay is item 5's question, and the shelf is now available to it
  through `build-c --share-headers`.
- **44 units in one process.** A build spread over four processes would have
  four shelves and a quarter of the sharing; a shared shelf between processes is
  not built and would need the entries on disk, which is a different experiment.
- **A replayed entry carries the path spellings of the unit that recorded it.**
  The cache key is the canonicalised path, but the list of files opened is
  replayed as it was first written down. Two units reaching the same file by
  different spellings of the same directory would get the first unit's spelling
  in their closure. Both arms of this build use one set of `-I` directories so
  it cannot arise here; in a build where it could, the effect is a fingerprint
  that misses rather than a key that is wrong.
- **It is off by default.** `--share-headers` on `cc-batch` and on `build-c`.
  The gate passes, and turning on a cache of preprocessed output by default is
  a decision to take deliberately rather than as part of the experiment that
  measured it.

## How to run it

```
bash experiments/039-sharing-the-headers/run.sh
```

Builds the binary offline for Linux, copies libuv to `/tmp`, measures the
stages, runs both arms alternating, runs the gate, and prints the tables above.
`REPS=1` for a quick pass, `REUSE_BIN=1` to iterate on the harness itself.

The mutation gate under the shelf:

```
SHARE=1 ROUNDS=1 bash experiments/032-key-from-our-own-parse/run.sh
```
