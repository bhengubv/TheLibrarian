# Experiment 030 — the derivation, not the parse

Fixture: `https://github.com/libuv/libuv` at `33395d14`
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158), Ubuntu 24.04.4 under WSL 2
Best of 7 per point, compile / parse / derivation alternating within each round,
timed on `CLOCK_MONOTONIC` with the child's exit status checked

## Bad news first: 026's 39–88% was the wrong binary, and the route is dead

[026](../026-native-extractor/RESULT.md) reports the libclang route at **39–88%
of a compile** and [Plan 5's verdict](../../docs/VERDICT-5.md) carries that
figure. 026's own `run.sh` says what it measured, in its closing lines:

> *"What is NOT shown: ... any extraction — the tool counts declarations and
> attributes them to files, **it does not hash a published surface**"*

That is `extract.c`: parse, walk the top level, count. A **derivation** has to
produce a key, which is `publish.c` — 703 lines that render each declaration's
whole subtree, scrub source positions out of anonymous type spellings, fold
redeclarations, apply `publish_names`' four rules and close the use-set
transitively. **It had never been measured against a compile**, and it was about
to be the basis for re-running 020's 99-commit replay.

| | compile | parse | **derivation** | parse % | **derivation %** | |
| --- | --- | --- | --- | --- | --- | --- |
| **`-O0`** | | | | | | |
| `fs-poll.c` 8 KB | 88 ms | 96 ms | 176 ms | **109%** | **200%** | FAILS |
| `unix/core.c` 52 KB | 101 ms | 88 ms | 222 ms | 87% | **220%** | FAILS |
| `unix/linux.c` 75 KB | 123 ms | 92 ms | 244 ms | 75% | **198%** | FAILS |
| **`-O2`** | | | | | | |
| `fs-poll.c` 8 KB | 115 ms | 87 ms | 171 ms | 76% | **149%** | FAILS |
| `unix/core.c` 52 KB | 290 ms | 92 ms | 210 ms | 32% | 72% | clears |
| `unix/linux.c` 75 KB | 408 ms | 98 ms | 219 ms | 24% | 54% | clears |

The bar is **77.1%**. The derivation is **149% of a compile on a unit of
libuv's median size** at `-O2` and **198–220% at `-O0`**, where
[029](../029-the-denominator/RESULT.md) established a developer spends the day.

It is still a real improvement on the JSON scheme's **253–384%** on this
platform — roughly **1.7x to 2x cheaper on the median unit** — but *not* the 6x
that break-even needs, and **not 6x as the 39–88% figure implied.**

## The one number that closes the route

**At `-O0`, libclang's parse alone costs 109% of the whole compile** — 96 ms
against 88 ms, with nothing extracted.

A derivation cannot be cheaper than its own parse. So on a median unit at the
commonest optimisation level, **no improvement to this project's code can bring
a standalone tool under the bar**, because the floor is already above a compile.
At `-O2` the floor is 76%, which is the bar itself — leaving room for nothing
else to happen at all.

That is not a statement about `publish.c` being slow. It is the structural cost
of **parsing the unit a second time**, which is the one thing a standalone tool
cannot avoid and the one thing a compiler plugin removes.

## And half of what is left is our own containers

`publish − extract` isolates what this project's scheme adds, and no profiler is
needed to read it:

| unit | level | parse | our code | derivation | our share |
| --- | --- | --- | --- | --- | --- |
| `fs-poll.c` | `-O0` | 96 ms | 80 ms | 176 ms | **45%** |
| `unix/core.c` | `-O0` | 88 ms | 134 ms | 222 ms | **60%** |
| `unix/linux.c` | `-O0` | 92 ms | 152 ms | 244 ms | **62%** |
| `fs-poll.c` | `-O2` | 87 ms | 84 ms | 171 ms | **49%** |
| `unix/core.c` | `-O2` | 92 ms | 118 ms | 210 ms | **56%** |
| `unix/linux.c` | `-O2` | 98 ms | 121 ms | 219 ms | **55%** |

`publish.c` says why, at line 77: *"Linear, because the fixture this is
validated on has 30 published rows and correctness comes before the data
structure... on a tree of thousands it would want a hash."* `shas` is a linear
scan, `sadd` calls it per word, `top` finds a declaration by scanning every
declaration already pushed, and `use_set` nests linear scans inside a fixpoint
loop. libuv publishes **748**.

**The prediction written into the harness before the run held**: the gap is our
own containers, not libclang.

## So the containers were fixed, and measured as a control in one run

An open-addressed index now sits beside the insertion-ordered array — the order
is not an implementation detail, because the order declarations are first
created in is the order rows are emitted. Same for the declaration table, keyed
on `(name, is_unit)`.

**Gated on byte-identical output first**, over a real tree rather than over the
nine change patterns the medium Collection has already been shown not to
exercise: **44 units keyed, 18 refused, 6704 rows, `diff -r` clean.**

A first attempt compared two separate runs of the harness and the machine was
**twice as slow** in the second — 88 ms to 182 ms compiling the same unit. That
is a comparison of machine states with the change buried in it, so both binaries
were measured **alternating within one round** against the same compile, which
is 022's reason for preferring ratios measured together.

| | compile | parse | before | after | |
| --- | --- | --- | --- | --- | --- |
| `fs-poll.c` 8 KB `-O0` | 94 ms | 88 ms | 177 ms / 188% | 116 ms / **123%** | FAILS |
| `unix/core.c` 52 KB `-O0` | 127 ms | 105 ms | 256 ms / 202% | 136 ms / **107%** | FAILS |
| `unix/linux.c` 75 KB `-O0` | 142 ms | 110 ms | 245 ms / 173% | 158 ms / **111%** | FAILS |
| `fs-poll.c` 8 KB `-O2` | 121 ms | 94 ms | 171 ms / 141% | 115 ms / **95%** | FAILS |
| `unix/core.c` 52 KB `-O2` | 315 ms | 108 ms | 250 ms / 79% | 139 ms / **44%** | clears |
| `unix/linux.c` 75 KB `-O2` | 505 ms | 119 ms | 252 ms / 50% | 162 ms / **32%** | clears |

**1.5–1.9x cheaper, same bytes.** And it changes no verdict for the standalone
route: the median unit is **95% at `-O2` and 123% at `-O0`**, both above the bar,
because the parse floor underneath is 78% and 94% of a compile on that unit.

## And it is what makes the plugin worth building

A plugin shares the compile's parse instead of paying a second one, so what it
pays is this file's own work — `publish − extract`:

| | compile | our work | of a compile | |
| --- | --- | --- | --- | --- |
| `fs-poll.c` `-O0` | 94 ms | 28 ms | **30%** | clears |
| `unix/core.c` `-O0` | 127 ms | 31 ms | **24%** | clears |
| `unix/linux.c` `-O0` | 142 ms | 48 ms | **34%** | clears |
| `fs-poll.c` `-O2` | 121 ms | 21 ms | **17%** | clears |
| `unix/core.c` `-O2` | 315 ms | 31 ms | **10%** | clears |
| `unix/linux.c` `-O2` | 505 ms | 43 ms | **9%** | clears |

**Six of six clear, with margin.** And the control says the container work was
the precondition: *before* the index, the same arithmetic gives 89 ms against a
94 ms compile on the median unit at `-O0` — **95%, a FAIL.** A plugin built
against the old containers would not have reached the bar either, and that would
have been discovered after the LLVM build rather than before it.

**This is still arithmetic on measured shares, and that is 0 for 4 in this
repository.** It is a bound to be tested by building the thing.

## The instrument was wrong first, and it printed a false PASS

The first run of this experiment reported:

```
fs-poll.c  8KB  109 ms  74 ms  -1976 ms  68%  -1813%  clears
```

**A negative duration, reported as clearing the bar.** Three defects, all in
code written for this experiment:

- **`date +%s%N` reads `CLOCK_REALTIME`, which steps.** WSL 2 resyncs its clock
  after the host sleeps, and a backward step of about two seconds landed inside
  the loop. `best` is the minimum of N, so the poisoned sample won.
- **The shell idiom threw the child's exit status away**
  (`t0=$(date ...); "$@" >/dev/null 2>&1; t1=$(date ...)`), so a command that
  failed instantly measured as a fast one. That is
  [003](../003-swift-interface-stability/RESULT.md)'s defect — a PASS reported
  for an input that never compiled — for the **sixth** time.
- **`rows-all` was appended rather than truncated**, so the summary table
  silently mixed a one-round probe with a seven-round run.

Fixed in [`timeit.c`](timeit.c): `CLOCK_MONOTONIC`, which cannot step backwards,
with the child's status checked and `-1` printed rather than a time if it did not
exit 0. The harness now **refuses the whole run** on any non-positive sample
rather than taking the minimum of what is left.

**Every other harness in this repository still times with `date +%s%N`**, 029
among them, so the committed figures rest on an instrument with this
vulnerability. None of them printed a negative, and 029's trends are monotone
and internally consistent, so there is no evidence any published number is
contaminated — but that is an absence of evidence and not a gate. The same audit
the run locks got is warranted, and `timeit.c` is written to be shared rather
than copied.

## What this does not show

- **A plugin.** It shares the compile's parse instead of paying a second one,
  which is precisely the cost this experiment isolates, and it needs an LLVM
  built with `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS`.
- **Windows**, where `windows.h` is 88–94% of a parse
  ([017](../017-parse-against-compile/RESULT.md)) and the only `libclang.dll` on
  this machine is an **`+Asserts`** build, which is slower than a release one
  for reasons that have nothing to do with this project.
- **A replay.** No avoided-rebuild figure, so this is not a cost verdict the way
  [020](../020-replay-measured/RESULT.md) is.
- **A plugin's real cost.** `publish − extract` is what a plugin would pay only
  if loading into the compiler's own parse costs nothing, and 026 measured
  4 ms just for mapping `libclang.so`. The bound is the reason to build it, not
  a substitute for building it.
- **A floor.** Best of 7, alternating, on a machine
  [025](../025-machine-resolution/RESULT.md) measured at 21–129% spread for one
  build. The `-O2` large-unit rows are far outside that; **the median unit's
  149% against a 77.1% bar is too, which is why it is reported as a FAIL rather
  than as a straddle.**

## Run it

```bash
bash experiments/030-publish-cost/run.sh
```

Inside WSL, or on any Linux with a clang whose `libclang.so` and `clang-c`
headers are present, plus `gcc`. Override `P`, `SRC`, `E26`, `OUT` or `N`. It
holds a run lock, installs nothing, reads the toolchain and libuv read-only, and
writes only under `/tmp`.
