# Experiment 017 — parse against compile, on units of ordinary size

Fixture: `https://github.com/libuv/libuv` at `33395d14`, 37 Windows units,
1487 to 111647 bytes
Control: the `large` Collection, 49 units of about 200 bytes each
Toolchain: `clang 21.1.6` | Target: `x86_64-pc-windows-msvc`
Three whole runs, five runs per arm per unit, arms alternating.

[Plan 4](../../docs/PLAN-4.md) item A. Every loss this project has published is
set by one ratio: `-fsyntax-only` is **83% of a full compile** on the Collection
([011](../011-when-to-derive/RESULT.md)), so deriving a key costs about what
compiling costs and 49 derivations can never beat 49 compiles. That 0.83 is 0.83
*by construction* — the Collection's units are five lines, so there is nothing
to generate code for. The hope was that real units would amortise the parse.

> **The caveat this experiment named was right, measured 2026-10-31.** Its
> largest stated caveat was that this may be a Windows result because the floor
> is `windows.h`. [022](../022-linux-derivation/RESULT.md) measured the same
> library against glibc: **parse/compile falls from 0.72x on an 8 KB unit to
> 0.21x on a 75 KB one**, where on Windows it falls only from 0.76x to 0.50x. So
> **unit size does amortise the parse** when the system headers are a third of
> the size. The reason this experiment gives generalises better than its
> conclusion does: the parse is dominated by the system headers, so whether size
> helps depends on how big those are. The ratio below stands for Windows.
>
> **This measures the cheaper half of a derivation. Restated 2026-10-31.**
> `-fsyntax-only` against `-c` is the ratio this experiment set out to find and
> the figures below stand. But a derivation is a parse **plus writing the AST out
> as JSON**, and this experiment never measured that step.
> [020](../020-replay-measured/RESULT.md) did: `-ast-dump=json` is **906 ms
> against a 593 ms compile** on libuv's median unit, and emits **83 MB** — 126 MB
> on the largest — because the AST holds `windows.h`'s declarations. So the cost
> a derivation actually pays is **1.92x a compile** in compiler time alone and
> **5.1–5.5x** through the binary over two runs, not the 0.77–0.84 below. **The conclusion is
> unchanged and stronger**: unit size does not amortise the parse, and it does
> not amortise the serialisation either, because neither scales with the unit.

## The answer: it does not fall

| Fixture | Run 1 | Run 2 | Run 3 |
| --- | --- | --- | --- |
| Control — 200-byte units, `-O2` | 0.80 | 0.83 | 0.81 |
| **libuv, `-O2`, release** | **0.77** | **0.77** | **0.84** |
| libuv, `-O0`, debug | 0.92 | 0.91 | 0.90 |

**A 75-fold range of unit size and the ratio does not move.** libuv's units run
from 1.5 KB to 111 KB against the Collection's 200 bytes, and parsing is about
four fifths of a compile in both. The control reproduces 011's 0.83 on all three
runs, so the instrument is measuring the same quantity on the same input.

So **0.83 was never an artefact of a toy fixture.** Taken with
[016](../016-libuv-fan-in/RESULT.md)'s finding that 35% to 46% of relevant
commits touch a shared header, the loss Plan 3 measured is structural.

## Why, measured rather than asserted

```
  clang starting and exiting, empty unit        70 ms
  parsing uv.h and nothing else, -O2           434 ms   (375-1529)
  a median unit's whole parse, -O2             495 ms
  so the system headers are                     88% of a unit's parse

  parsing uv.h and nothing else, -O0           399 ms   (373-686)
  a median unit's whole parse, -O0             424 ms
  so the system headers are                     94% of a unit's parse
```

Every one of the 37 units includes `uv.h`, which includes `uv/win.h`, which
includes `windows.h`. **Between 88% and 94% of what the compiler does when it
"parses a unit" is parsing the Windows SDK**, which is the same work whether the
unit is 1.5 KB or 111 KB. The unit's own code is roughly 50 ms of a 470 ms
parse.

That is the whole mechanism. Unit size cannot amortise a cost that does not
scale with unit size.

## A defect in this harness, of the kind this project keeps finding

**The first version measured the floor in its own block at the end of the run,
and reported `-O0`'s floor as 174% of a whole unit's parse.**

That is impossible. Parsing `uv.h` alone cannot cost more than parsing a unit
that includes `uv.h` *and* its own code. The same probe reported 96% at `-O2`,
which is plausible, and which would have been published.

The cause is the one [DECISIONS.md](../../docs/DECISIONS.md) already records
twice: **a baseline measured in its own block inherits a different machine from
the thing it is compared with.** The fix in 014 was applied between two policies
and missed between a policy and its baseline; here the fix was applied between
the two arms and missed for the floor probe, which is also a baseline. Third
time, third disguise.

The floor is now a third arm inside the same rotation, measured 185 times across
the whole run instead of 5 times at the end, and the script **refuses to print a
share above 100%** rather than reporting it. With that fixed the two opt levels
agree — 434 ms and 399 ms for work that `-O` should barely affect — where before
they disagreed by a factor of two.

## What is not reportable, and why it is printed anyway

**Per-unit rows carry no claim.** The worst point varied by **344% of its own
median** over five runs; 013's guard is 50%. The rows are printed because the
totals are sums over them and a reader should see what they are summing, but no
sentence in this document rests on an individual unit.

**The size-bucket trend does not reproduce.** Sorting the 37 units by size and
taking the ratio of the largest nine gives 0.94, 0.59 and 0.65 across the three
runs. Two of three suggest the largest units do better; one says they do not,
and a figure that moves by half between runs of the same code is not a finding.

Even taken at its best, 0.59 is not enough. Deriving a key is parsing plus our
own walk plus reading the AST back — [015](../015-cpp/RESULT.md) measured the
whole thing at 121–122% of a compile. For 37 derivations to beat 37 compiles the
derivation has to cost *less* than a compile, and a parse that is 59% of a
compile before any of our own work is added does not get there.

## What this does not show

- **This may be a Windows result rather than a C result.** The floor is
  `windows.h`, and it is enormous. The same library built against glibc includes
  a handful of small POSIX headers instead, so the floor could be a fraction of
  this and the ratio could genuinely fall with unit size there. **Nothing here
  licenses a claim about C on Linux**, and that is the single largest gap in
  this experiment.
- **Precompiled headers are untested and are the obvious next route.** If the
  floor were paid once per build rather than once per unit, compiling would
  become dominated by codegen and the ratio would fall — for both arms, but not
  equally, because derivation has nothing to generate. Real Windows builds use
  PCH routinely. This experiment says why that is the thing to try; it does not
  try it.
- **Nothing was keyed.** This measures `clang -fsyntax-only` against `clang -c`.
  It does not measure derivation at all, and the ratio above is a property of
  the compiler rather than of this project's mechanism.

  > **Correction, same day.** This bullet originally said the mechanism
  > "currently refuses to key libuv at all", over `typedef union { ... }
  > uv_cond_t;`. That was true when it was written and it is no longer: the
  > refusal was fixed, and fixing it found **three more defects, two of them
  > wrong answers rather than refusals** — an enum published under a name no
  > unit writes, so a changed constant moved no key while the object bytes
  > moved; and a macro-located declaration that made the walk attribute 1,187
  > of `signal.c`'s definitions to a header. All 37 units now key and the
  > consistency gate passes across them. See
  > [DECISIONS](../../docs/DECISIONS.md) for the four and what they cost.
  >
  > Nothing above this bullet changes — none of it came from the mechanism.
- **One machine, four physical cores, and a noisy one.** Serial throughout.
- **No link.** Compiles only, as in every experiment before it.

## Run it

```bash
RUNS=5 python experiments/017-parse-against-compile/ratio.py
```

Needs `clang`, an MSVC toolset with headers, a Windows SDK, and a libuv
checkout. Override `LIBUV`, `CLANG`, `VCTOOLS`, `WINSDK`, `SDKVER` or `RUNS`.
It generates the `large` Collection into a scratch directory and verifies it
against `MANIFEST.sha256` before timing anything, then **aborts if the control
does not reproduce 011's ratio**. It writes nothing to either tree.
