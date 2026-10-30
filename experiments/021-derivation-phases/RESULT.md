# Experiment 021 — where a derivation's time goes, and what each route can remove

Fixture: `https://github.com/libuv/libuv` at `33395d14`, three units spanning the
size range — `src/win/stream.c` (8 KB), `src/fs-poll.c` (8 KB), `src/win/fs.c`
(109 KB)
Toolchain: `clang-cl 21.1.6` · MSVC 14.51.36231 · Windows SDK 10.0.26100.0
Four whole runs, 2–3 runs per point, medians reported

[Plan 5](../../docs/PLAN-5.md) item A. The plan proposed extracting a header's
published surface **once** rather than once per reading unit, on the arithmetic
that when `src/uv-common.h` moves, 32 units read it and this project runs 32 AST
dumps to extract one header's surface 32 times.

## Bad news first: item A removes 2–4% of a derivation, and the plan is wrong

**Reading the code says what per-header extraction can actually share.** A
unit's identity is composed of two things, and `interface::view` produces both
from one AST dump:

- its **own** declarations, hashed — which is where a macro change lands, and
  which comes from that unit's own file;
- the set of published names it **uses**, closed transitively — which is a
  property of what that unit's text names.

Neither is shareable between units. What *is* shareable is the `published` map
— every project header's surface — and that is produced by the **walk**, over a
dump that has already been written by the compiler and read back by us.

So item A's ceiling is the walk's share of a derivation. Measured:

| | ms | of a derivation | of a compile |
| --- | --- | --- | --- |
| parse — what the compiler must do anyway | 1221.9 | **25.8%** | 69.3% |
| serialise the AST as JSON | 1216.1 | 25.7% | 68.9% |
| read that JSON back, our own code | 2110.8 | 44.5% | 119.7% |
| **walk it — what item A shares** | **192.3** | **4.1%** | 10.9% |
| the whole derivation | 4741.1 | 100% | **268.8%** |
| a compile | 1763.9 | | |

Across four runs the walk is **2.2% to 4.1%**. Item A cannot deliver 5.6x by
removing 4%, and no arrangement of it changes that, because the two expensive
parts are per unit by construction.

**The plan asserted a saving without measuring the share it came out of.** The
32-dumps-for-one-header arithmetic is correct and it is not the cost: each of
those 32 dumps is needed for its own unit's declarations regardless of the
header. Plan 5 named four ways item A could fail and this was not one of them —
its first criterion was that a header's surface might not be a property of the
header, which 019 had already measured and which is **true**. The premise held
and the conclusion did not follow from it.

## What the cost actually is: a JSON round trip, 70–80% of a derivation

| | run 1 | run 2 | run 3 | run 4 |
| --- | --- | --- | --- | --- |
| derivation / compile | 445% | 294% | 303% | 269% |
| parse | 18.2% | 22.5% | — | 25.8% |
| **serialise + read back** | **79.6%** | **74.1%** | — | **70.2%** |
| walk | 2.2% | 3.4% | 3.5% | 4.1% |

**Writing an AST out as JSON and reading it back is 70% to 80% of a
derivation.** The parse — the thing 017 measured and the thing a precompiled
header addresses — is 18% to 26%.

The split *between* writing and reading is not reliable and this result does not
claim it: serialising is a residual, `extract − parse − read − walk`, because no
flag separates producing an AST from writing it out. The two halves trade places
between runs (48.6/31.0 in run 1, 25.7/44.5 in run 4) while **their sum stays
inside ten points**. The sum is the finding.

## What each route can remove, and only one combination has room

The bar is Plan 4's: identity wins when `D < C(1 − R/S)`, and over libuv's eight
shared-header commits `R/S` is 60/262, so **`D < 0.77 C`**.

| route | removes | cost | of a compile | |
| --- | --- | --- | --- | --- |
| **A** share the published surface | the walk | 4548.8 ms | 257.9% | loss |
| **B** discard 90% of the JSON unread | 90% of the read-back | 2841.4 ms | 161.1% | loss |
| **C** a precompiled header | 90% of the parse | 3641.4 ms | 206.4% | loss |
| **E** the plugin — no JSON at all | serialise **and** read back | 1414.2 ms | **80.2%** | on the bar |
| **C and E together** | 90% of the parse, serialise, read back | 314.5 ms | **17.8%** | **clears** |

**No single route clears the bar.** Across the four runs the plugin alone lands
at **76.1%, 77.4% and 80.2%** against a bar of 77.1% — it straddles it, and on a
machine whose runs of this experiment disagree by a third that is not a claim
either way. A precompiled header alone is 206–243%, because it removes the
smallest of the three large shares.

**The plugin plus a precompiled header is 17–18% of a compile**, and that is the
only route measured here with room in it.

## Which inverts Plan 5's ordering, and that is the uncomfortable part

Plan 5 put items A, B and C first **because they need nothing this machine does
not have**, and put the plugin last because it is blocked on an environment
decision. The measurement says the three unblocked items cannot reach the bar
even combined, and the blocked one is necessary.

So the plan ordered its work by what was convenient to start rather than by
where the cost was, and it could have known: `Phases` has measured this split
since experiment 010, and `librarian unit --cost --scheme declarations` prints
it. **The number that killed item A was available before item A was written.**

## What this does not show

- **The plugin's cost is modelled, not measured.** `P + W` assumes an in-process
  AST walk pays the parse and the walk and nothing between them. No plugin
  exists; writing one is Plan 5 item E and it is blocked on obtaining a clang
  with matching development headers. The figure is arithmetic on measured
  shares, and the real thing will have costs this arithmetic does not know
  about.
- **The precompiled header's effect is modelled too**, as removing 90% of the
  parse, from [017](../017-parse-against-compile/RESULT.md)'s measured 88–94%.
  Nothing here built one.
- **One platform.** The whole reason the round trip dominates is that the AST
  carries `windows.h` — [020](../020-replay-measured/RESULT.md) measured the
  project's own declarations at 10.46% of it. Against glibc the dump would be a
  fraction of the size and every share in this document would move.
- **Absolute multiples are noisy.** 269% to 445% across four runs, which brackets
  020's whole-replay 4.53x without confirming it. The **shares** are what this
  experiment supports; the multiples are what 020 measured properly, over 99
  commits with both rules alternated.
- **Three units.** Enough for a size range, not a distribution.
- **One machine**, four physical cores, and a loaded one.

## Run it

```bash
python experiments/021-derivation-phases/phases.py
```

It shells `librarian unit --cost --scheme declarations`, which has reported this
split since 010, and does the route arithmetic on it. Two refusals rather than
trust: the decomposition must reconcile — `parse + serialise + read + walk` must
equal the measured extract, or the residual is absorbing something and the run
aborts — and the per-unit row count must match the units asked for, so a change
to the tool's table format fails loudly instead of being parsed into a number.

The verdict sentence is **computed**, not written. An earlier version asserted
the plugin was "necessary and not sufficient" from a previous run's figures
while the table above it printed `CLEARS THE BAR`: two conclusions in one
report, which is the defect this project keeps finding in its own harnesses.

Override `LIBUV`, `RUNS`, `LIBRARIAN`, `LLVM`, `BUILDTOOLS`, `MSVC`, `WINSDK` or
`SDKVER`. Needs a libuv checkout — experiment 020 leaves one in its scratch
directory — and `target/release/librarian.exe`. It writes nothing to either tree.
