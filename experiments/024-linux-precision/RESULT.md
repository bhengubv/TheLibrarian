# Experiment 024 — is interface extraction as precise against glibc?

Fixture: the C Collection — `medium` (5 units, two headers) and `large`
(49 units, one shared header), with 010's nine and five change patterns
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158), target
`x86_64-unknown-linux-gnu`, `-std=c17 -O2` and **no determinism flag**
Harness: [010](../010-native-interface-extraction/RESULT.md), parameterised —
the same change patterns, the same object-byte ground truth, the same three
schemes

Every precision figure this project has published is a Windows measurement. 010
put declaration-level identity at 2 wasted rebuilds across 290 decisions against
160 for hashing the whole preprocessed input, and [015](../015-cpp/RESULT.md)
did the same for C++. Both ran against the Windows SDK.

## The answer: identical, to the unit

| over 290 decisions | Linux | Windows ([010](../010-native-interface-extraction/RESULT.md)) |
| --- | --- | --- |
| units the compiler moved | **28** | 28 |
| closure — moved / wasted / wrong | 286 / 258 / **0** | 286 / 258 / 0 |
| preprocessed — moved / wasted / wrong | 188 / 160 / **0** | 188 / 160 / 0 |
| **declarations** — moved / wasted / wrong | **30 / 2 / 0** | 30 / 2 / 0 |

And the medium fixture alone, 45 decisions: 8 units moved, closure 41/33/0,
preprocessed 33/25/0, declarations 10/2/0 — also identical.

**So the precision of declaration-level identity is a property of the mechanism
and not of the platform**, and the ground truth agrees too: the same 28 of 290
units genuinely needed rebuilding against glibc as against the Windows SDK,
measured by comparing object bytes rather than by reasoning about sources.

**This was only runnable because of 023.** 010 decides whether a rebuild was
*needed* by comparing object bytes, so it requires that the same input produce
the same object. [023](../023-linux-determinism/RESULT.md) established that on
this platform, with no flag. Without it there would be nothing to compare and
this experiment could not exist.

## The caveat is bigger than the result, and it is the same caveat 010 already carries

**The Collection barely touches the system headers.** Every `#include` in the C
Collection is one of its own, except `<stdio.h>` in `medium/src/main.c` and in
the generated units of `large`. So swapping the Windows SDK for glibc swaps
`stdio.h` and nothing else of consequence, and the fixtures' own headers
dominate every key.

Exact cross-platform identity is therefore close to what should be expected, and
it is **not** evidence that the mechanism is platform-independent on code that
leans on the system headers. [020](../020-replay-measured/RESULT.md) measured
the project's own declarations at 10.46% of a libuv unit's AST on Windows and
[022](../022-linux-derivation/RESULT.md) at 25.34% on Linux — that is where a
platform difference would show, and this fixture has no equivalent of it.

This is 010's own restatement arriving for the fourth time: **a Collection
exercises its author's imagination.** Pointed at libuv it hit four defects, two
of them silent wrong answers. The strong form of this question is libuv's 37
units replayed on Linux, which is 019 and 020 territory and is not done.

## Why this is a wrapper and not a copy

010's harness is 372 lines of change patterns, object-byte comparison and three
schemes. Copying it to change a target triple would leave two harnesses drifting
apart, and the first figure that disagreed would be impossible to attribute —
platform, or divergence?

So 010 is **parameterised** instead, in three places, with its Windows defaults
untouched: `LIBRARIAN`, `CLANG`/`CFLAGS_OVERRIDE`, and `PYTHON`. This experiment
supplies the Linux toolchain and nothing else. Any difference in the numbers is
then a property of the platform.

**And the Windows arm was re-run afterwards** rather than assumed intact, because
a parameterisation that quietly changes the default is how a published figure
moves without anybody noticing.

## The Windows control, and a race that looked like my own bug

The Windows arm was re-run after parameterising, and it **failed** with
`syntax error near unexpected token ')'` from an arithmetic expression two
hundred lines away from anything that had been changed.

The obvious conclusion was that the parameterisation had broken it. It had not.
Both versions were run side by side — HEAD's copy placed in the same directory
so its relative paths resolved identically — and **both completed cleanly and
produced identical output.** `bash -n` parsed both without complaint.

The cause was two concurrent runs of 010 sharing one `$WORK`. This experiment
clears that directory and then measures inside it, so the second run's
`rm -rf` deleted the first's tree mid-flight; the key lookups came back empty,
and an array subscript became the empty string inside `$(( ))`. Nothing in the
error message points at a collision, and the run printed two thirds of a
plausible table before it died.

**018 recorded this exact defect — "my probe raced itself" — and 019 and 020
were given run locks because of it. 010 was not, and the lesson had to be
learned twice.** It has one now: a lock file in `$WORK`, checked before the
directory is cleared, removed on exit, and the run aborts with a message naming
the collision. Verified both ways — the Windows arm completes to its published
figures, and a second run against a locked `$WORK` exits 1.

**The figure that matters here is that the control was worth running.** Had the
Linux numbers been published on the strength of "the defaults are untouched, so
the Windows arm must be fine", this race would have stayed in the harness, and
the next person to run two experiments at once would have met it.

## Two further harness lessons, both of which cost a run

**`python` is not `python3`, in both directions.** 010 generates its large
fixture with `python`, which is correct on Windows — there `python3` is a Store
alias stub that does nothing. On Ubuntu 24.04 `python` does not exist at all.
The call is now `"${PYTHON:-python}"`, defaulted rather than detected, so the
Windows arm runs the command it always did.

**A WSL run's stderr can arrive before its stdout, so reading the tail of a log
hides the failure.** The generator error was on **lines 1 and 2** of an 87-line
log, above all the output that preceded it in time: stderr is unbuffered while
stdout through a pipe is block-buffered. `tail` and a `sed` range from the end
both showed a run that simply stopped, with no error anywhere. The actual
message — `python: command not found` and `ABORTED: the generator failed` — was
at the top. Worth keeping, because the instinct on a truncated log is to look at
the end of it.

## What this does not show

- **Not a real tree.** The Collection, with `<stdio.h>` as its only system
  dependency. See the caveat above; it is the whole shape of this result.
- **Not C++.** [015](../015-cpp/RESULT.md)'s 9-of-55 is still a Windows
  measurement, and its fixture is five units.
- **Not cost.** This is precision only. The cost question on Linux is
  [022](../022-linux-derivation/RESULT.md), and it is a FAIL on everything but
  the plugin route.
- **One compiler.** AOSP's `+pgo +bolt +lto +mlgo` clang 21.0.0 against the
  Windows side's Swift-toolchain 21.1.6. Precision is a hash comparison and
  should not care, and the identical figures are consistent with that, but two
  compilers is not a range.
- **One machine**, WSL 2, not bare metal.

## Run it

```bash
bash experiments/024-linux-precision/run.sh
```

Inside WSL, or on any Linux with a clang, a cargo and a python3. It builds
`librarian` for Linux offline from the Windows cargo cache — `/tmp` does not
survive between `wsl.exe` invocations, so it rebuilds rather than assuming —
then runs 010 with the Linux toolchain. Override `CC`, `AOSP_RUST`, `REPO`,
`WIN_CARGO` or `BUILD`. It installs nothing, reads two binaries from the AOSP
prebuilts, and writes only under `/tmp`.

To run 010 against some other toolchain:

```bash
LIBRARIAN=... CLANG=... CFLAGS_OVERRIDE="--target=... -std=c17 -O2" PYTHON=python3 \
  bash experiments/010-native-interface-extraction/run.sh
```
