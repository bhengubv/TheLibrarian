# 043 — gate 1, for the six languages that did not have it

**Gate 1 now passes for ten of ten.** It passed for four this morning.

| language | arm | result | note |
| --- | --- | --- | --- |
| java | as it ships | **PASS** | javac 25.0.3, nothing turned off |
| java | `-g:none` | **PASS** | and it did not need it |
| kotlin | as it ships | **PASS** | kotlinc 2.3.10, nothing turned off |
| rust | as it ships | **FAIL** | **16 bytes**, first at 140157 |
| rust | `-C link-arg=/DEBUG:NONE` | **PASS** | |
| python | as it ships | **FAIL** | **4 bytes**, first at offset **10** |
| python | hash-based `.pyc` | **PASS** | `CHECKED_HASH` |
| go | as it ships | **FAIL** | **164,806 bytes**, first at 3977 |
| go | `-trimpath` | **PASS** | |
| arkts | as it ships | **PASS** | OpenHarmony 5.1.0.107, API 18 — its own compiler |

Already gated and not re-measured here: C# ([001](../001-interface-stability/RESULT.md)),
Swift ([005](../005-swift-determinism/RESULT.md)),
C ([008](../008-c-determinism/RESULT.md)),
C++ ([015](../015-cpp/RESULT.md)).

## Python's default is this project's whole argument, in four bytes

The four bytes that differ sit at **offset 10 of the `.pyc` header**, and they
are the source file's **modification time**.

Python caches compiled bytecode and decides whether the cache is stale by
comparing a clock reading — Feldman's 1976 rule, alive inside a language
released in 1991 and still the default in 3.14. The two runs compiled
**identical content** and produced different bytes, because the harness gave
the source a different mtime each time and nothing else.

PEP 552 added the alternative in 2017: `CHECKED_HASH`, which records a hash of
the source instead of its timestamp. Switch to it and the output is
byte-identical. **The fix for Python's determinism is content identity**, which
is the thing this project is for, already shipped, off by default, in the
standard library.

## Go: the least reproducible by default and the easiest to fix

164,806 bytes move between two builds of the same six lines — the whole build
directory path is written through the binary. One flag, `-trimpath`, and it is
exact. That is not an accident: reproducibility is a stated goal of the Go
toolchain, so the switch exists and is documented. **The language that needed
the most turning off is the one whose maintainers had already thought about
it.**

## Rust: 008's defect in a different costume

16 bytes, and they are the `RSDS` signature in the PE debug directory — a
per-link GUID naming the `.pdb`. The same class as the wall clock
[008](../008-c-determinism/RESULT.md) found in every COFF header: a fact about
the *run* written into the content.

Worth recording precisely, because the obvious flag does not work:

| | |
| --- | --- |
| `-C strip=debuginfo` | **still 16 bytes** — it strips symbols, not the debug directory |
| `-C link-arg=/DEBUG:NONE` | **PASS** |

## Java, Kotlin and ArkTS reproduce with nothing turned off

The only three in the range. All three target a bytecode or a text output with
no place to put a clock and no absolute paths unless asked, and `javac` needed
`-g:none` no more than it needed anything else — the arm is kept because a flag
that turns out to be unnecessary is a result too.

ArkTS was two of these until the re-run: the arm passed with stock TypeScript
standing in, and it passes with the OpenHarmony compiler too. A stand-in that
turns out to have been right is still a stand-in — the only way to know was to
run the real one.

## Two defects in this harness, both mine

**The outputs were named differently.** The first version compiled Rust and
Swift to `o1.exe` and `o2.exe` in one directory. On Windows the linker writes
the debug file's *name* into the binary, so the two differed because their
outputs were named differently — not because the compiler is non-deterministic.
Same name, two directories, and the comparison means something. *A control that
fails because the control is wrong says nothing about what it was meant to
check.*

**Python's failing arm passed.** Compiled straight out of the Collection, the
timestamp arm reported PASS — because nothing touches the source between two
runs, so its mtime is the same and the hazard never arises. The gate was
passing without ever reaching its own case, which is
[015](../015-cpp/RESULT.md)'s defect exactly. The arm now copies the source and
gives it a different mtime per run with identical content, which is the
scenario the whole project is about.

## Why one harness

024's rule. [005](../005-swift-determinism/RESULT.md),
[008](../008-c-determinism/RESULT.md), [015](../015-cpp/RESULT.md) and
[023](../023-linux-determinism/RESULT.md) each wrote their own, and four
harnesses for one question is how two of them came to measure slightly
different things. Here the language is a parameter: a build command, a
Collection fixture, two directories, one byte comparison.

It holds the run lock [BENCHMARKING.md](../../docs/BENCHMARKING.md) requires,
and it reports the **arm that fails** as well as the one that passes, because
the flag a language needs is part of its onboarding rather than a footnote to
the experiment that found it.

## The Collection

> **Go's fixture changed on 2026-11-14 and this arm was re-run.** It declared
> `add`, `helper` and `table`, all lowercase, so it exported nothing - the one
> property the shape below calls for. `tools/ten.sh` found it: a unit that
> publishes nothing has a constant surface, so a surface gate over it cannot
> answer. `Add` and `Table` are exported now. The determinism verdict is
> unchanged, flag and all: `go1.27.3` as it ships FAILS, 164811 bytes differ,
> and PASSES under `-trimpath`. See
> [the Collection's own record](../../collection/README-determinism.md#changes).

Six new fixtures in [`collection/`](../../collection/README-determinism.md),
one program in six languages: a public function calling a private one, a map
literal, and a second file. Small, and deliberately not trivial — 015's gate
passed for weeks without reaching its case because `-O2` inlined a one-line
template and emitted nothing. A map exercises hash ordering; two files exercise
emission and link order; the private function is the thing a dependent cannot
see.

## Run it

```bash
bash experiments/043-determinism-six-languages/run.sh
```

Go's arm runs inside WSL, where the toolchain is, through
[`go-arm.sh`](go-arm.sh) — a script file rather than an inline command, because
`wsl.exe` drops shell variables and an empty one makes a comparison succeed for
the wrong reason. `WORK=<dir>` to run two at once.

## What this does not show

- **ArkTS's fixture does not use ArkTS's own syntax.** The compiler is real
  now — the OpenHarmony SDK is on the disk, and this arm runs the patched
  TypeScript inside its `ets-loader`, which reads the `.ets` the Collection
  holds. But `lib.ets` and `app.ets` are a function, a constant and an import:
  no `struct`, no state decorators, no UI. The compiler accepts all three; this
  arm does not exercise them.
- **A gate is not a replay.** This says the toolchains are reproducible enough
  to key on. It says nothing about whether identity pays for any of these six —
  that is rung 7, and only C, C++ and C# have it.
- **The fixtures are six lines each.** They reach hash ordering and multi-file
  emission; they do not reach generics, reflection, incremental compilation, or
  parallel builds. A language that fails on a larger input fails, and this will
  not have caught it.
- **Nothing was measured twice on two machines.** One machine, one morning.
  [025](../025-machine-resolution/RESULT.md) is about timings rather than bytes,
  so it does not apply — but a reproducibility claim that has only been made on
  one host is still a claim about that host.
