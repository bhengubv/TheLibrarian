# Experiment 027 — the precompiled header, and the denominator problem

Fixture: `https://github.com/libuv/libuv` at `33395d14`, three unix units
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158), Ubuntu 24.04.4 under WSL 2
Best of 9 per point, compile and extraction alternating within each round

[Plan 5](../../docs/PLAN-5.md) item C.
[017](../017-parse-against-compile/RESULT.md) named the precompiled header as
the obvious untested route and did not test it.
[021](../021-derivation-phases/RESULT.md) priced it by arithmetic at 206–276% of
a compile — a loss — because it removes the **parse**, the smallest of the three
large shares. [022](../022-linux-derivation/RESULT.md) went further: on Linux
the parse is 9.2% of a derivation, so a PCH is "even less use here than there".

**That arithmetic has been wrong twice in this sequence.** 021 predicted the
plugin route at 49–62% of a compile; measured with a real tool it is
[46–91%](../026-native-extractor/RESULT.md) — wrong in both directions. 025
swept parallelism sequentially, produced a clean trend, and withdrew the
hypothesis when alternation inverted the ordering. A prediction from that source
is a reason to measure.

## The answer: a PCH makes the typical unit worse, not better

| unit | compile | +PCH | extract | +PCH | ratio | +PCH |
| --- | --- | --- | --- | --- | --- | --- |
| `src/fs-poll.c` 8 KB | 84 ms | **47 ms** | 67 ms | 44 ms | 80% | **94%** |
| `src/unix/core.c` 52 KB | 204 ms | 161 ms | 70 ms | 55 ms | 34% | 34% |
| `src/unix/linux.c` 75 KB | 317 ms | 281 ms | 81 ms | 62 ms | 26% | **22%** |

The bar from [Plan 4's verdict](../../docs/VERDICT-4.md) is **77.1%**.

**On the median unit the ratio goes from 80% to 94%.** The PCH makes the compile
44% faster and the extraction only 34% faster, so the **denominator shrank more
than the numerator**. A unit that was straddling the bar now fails it.

On the largest unit it helps a little — 26% to 22% — because there the header is
a smaller share of the compile and a larger share of the extraction. The
mid-sized unit is a wash.

So 021's prediction was wrong a third time, and in the direction nobody priced:
not "the PCH helps less than hoped" but **"the PCH hurts"**.

## The finding that outlives the PCH: identity competes with the denominator

This is the general form, and it is uncomfortable.

Every figure in Plans 4 and 5 is a **ratio** — what deciding costs against what
compiling costs. The project has spent two plans trying to shrink the numerator:
narrow the fingerprint, share the parse, drop the JSON, batch the process. **The
denominator is not fixed, and everything that makes a compiler faster makes this
project's case worse.**

A precompiled header is the clearest case because it is deliberate, but it is not
special. Anything that shrinks the cost of compiling a unit — a faster front
end, cached header parsing, a module map, better hardware on the compile path —
raises every ratio in this repository without any of our numbers changing.

That cuts the other way too, and the honest version says so: **a project whose
compiles are slow is where identity pays.** 020 measured 4.53x on libuv at `-O2`
over 99 commits; a tree of heavy templates, or one compiling with optimisation
and LTO, has a larger denominator and is a better case. The claim this project
can make is not "identity is worth running" but "identity is worth running where
compiling is expensive", and **that is a narrower claim than any plan has
stated.**

## The control that nearly did not exist

A PCH that is silently ignored makes every figure identical and reads as "a PCH
changes nothing" — a null result that is really a broken instrument.

The first control compiled the prefix **header** itself with `-include-pch`,
which conflicts: the PCH injects the declarations the header then re-declares,
and clang refuses for a reason that has nothing to do with whether the PCH
works. It reported the PCH unusable and aborted the run.

The control that works is a `.c` file naming `uv_loop_t`, including **nothing**,
compiled with **no `-I` at all**:

```c
uv_loop_t *librarian_probe(void) { return 0; }
```

It can only resolve that type from the PCH. It compiles, so the PCH is live.

## What this does not show

- **A PCH in libuv's own build.** This is `-include-pch` on the command line,
  not a change to its `CMakeLists.txt`. A real integration would also pay the
  PCH's own build — 2.4 MB, once per configuration — which is not counted here
  and does not change the ratio.
- **The Windows side**, where 022 measured the parse at 25.8% of a derivation
  rather than 9.2%. The PCH removes more there, and the direction of the effect
  on the *ratio* is therefore unmeasured on that platform.
- **Any precision figure.** A PCH changes what a unit is parsed *from*, not what
  a header publishes, so it cannot move a key. Nothing here re-measures
  026's 31/3/0.
- **A floor.** Best-of-9 per point, alternating, on a machine 025 measured at
  21–129% spread for a single build. The three ratios are stable enough to
  order, and the 80%→94% move is larger than the spread of either column, but
  this is not a distribution.
- **Three units on one platform.**

## Run it

```bash
bash experiments/027-precompiled-header/run.sh
```

Inside WSL, or on any Linux with a clang whose `libclang.so` and `clang-c`
headers are present, plus `gcc`. Override `P`, `SRC`, `EXTRACT_SRC`, `OUT` or
`N`. It holds a run lock, installs nothing, reads the toolchain and libuv
read-only, and writes only under `/tmp`.
