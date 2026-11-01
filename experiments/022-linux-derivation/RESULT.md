# Experiment 022 — is the cost problem a Windows problem?

Fixture: `https://github.com/libuv/libuv` at `33395d14`, three unix units —
`src/fs-poll.c` (8 KB), `src/unix/core.c` (52 KB), `src/unix/linux.c` (75 KB)
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158, `+pgo +bolt +lto +mlgo`),
target `x86_64-unknown-linux-gnu`, Ubuntu 24.04.4 under WSL 2
3 runs per point, fastest reported

[Plan 5](../../docs/PLAN-5.md) item D, and the largest open flank
[Plan 4's verdict](../../docs/VERDICT-4.md) left: *"This is a Windows result,
and it is the largest open question this verdict leaves."* Every ratio in it is
dominated by `windows.h` — [020](../020-replay-measured/RESULT.md) measured this
project's own declarations at **10.46%** of a unit's AST, and
[021](../021-derivation-phases/RESULT.md) measured the JSON round trip at
**70–80%** of a derivation. Against glibc the AST should be a fraction of the
size, and if the ratio fell with it then Plan 4's FAIL would be a platform
result rather than a native-code one.

**It needed no install.** An AOSP prebuilt clang 21.0.0 was already on this
machine, against the Windows side's 21.1.6 — a near match, and far closer than
Ubuntu 24.04's apt clang, which is 18. Nothing was installed, nothing
configured, and the AOSP tree was read for one binary and not modified.

## The answer: no. The FAIL is not a Windows artefact

A derivation in compiler time alone — writing the AST out, plus the preprocessed
form the unit key needs — against a compile of the same unit. The bar from Plan
4's verdict is **0.77**.

| | compile | parse | preproc | ast-dump | AST | **(ast+pre)/compile** |
| --- | --- | --- | --- | --- | --- | --- |
| **Linux** `fs-poll.c` 8 KB | 61 ms | 44 ms | 27 ms | 128 ms | 26.7 MB | **2.54x** |
| **Linux** `unix/core.c` 52 KB | 139 ms | 44 ms | 27 ms | 150 ms | 33.5 MB | **1.27x** |
| **Linux** `unix/linux.c` 75 KB | 230 ms | 49 ms | 29 ms | 179 ms | 48.2 MB | **0.90x** |
| **Windows** `fs-poll.c` 8 KB | 580 ms | 373 ms | 213 ms | 981 ms | 85 MB | **2.06x** |
| **Windows** `win/fs.c` 109 KB | 1035 ms | 414 ms | 234 ms | 1228 ms | 126 MB | **1.41x** |

**Every row is above the bar, on both platforms.** The AST against glibc is
about three times smaller — 27–48 MB against 85–126 MB — and the ratio does not
improve, because **the compile shrank too**: 61 ms on Linux against 580 ms on
Windows for the same unit. Both the derivation and the compile are dominated by
reading and processing the system headers, so making those smaller shrinks
both.

So Plan 4's FAIL generalises. **The claim that has to be restated is the caveat,
not the result.**

## The full decomposition, ours included — and the plugin clears the bar here

`librarian` was a Windows binary, so the figures above are the compiler's side
only. It is not any more: **AOSP ships prebuilt cargo and rustc 1.88.0**, and
every crate the lockfile needs for x86_64-linux was already in the Windows cargo
cache, so it builds here offline in under 13 seconds with **nothing installed
and nothing downloaded**. (`libc 0.2.191` is in the lockfile and not the cache,
because `cpufeatures` only wants it for aarch64-linux and android. An x86_64
build never asks.)

So the same four shares 021 measured on Windows, measured here:

| | ms | of a derivation | of a compile | Windows, for comparison |
| --- | --- | --- | --- | --- |
| parse `P` | 167.1 | **9.2%** | 27.7% | 25.8% |
| serialise `S` | 941.2 | 51.8% | 155.8% | 25.7% |
| read back `R` | 614.5 | 33.8% | 101.7% | 44.5% |
| walk `W` | 93.6 | 5.2% | 15.5% | 4.1% |
| derivation `D` | 1816.4 | 100% | **300.6%** | 268.8% |
| compile `C` | 604.3 | | | |

**The JSON round trip is 86% of a derivation here, against 70-80% on Windows** —
*more* dominant, not less, because the compile is nine times faster while the
AST is only three times smaller. And **the parse is 9.2%**, against 25.8% on
Windows, so a precompiled header is even less use here than there.

The routes, computed by the harness rather than by hand:

| route | removes | cost | of a compile | |
| --- | --- | --- | --- | --- |
| **A** share the published surface | the walk | 1722.8 ms | 285.1% | loss |
| **B** discard 90% of the JSON unread | 90% of the read-back | 1263.3 ms | 209.1% | loss |
| **C** a precompiled header | 90% of the parse | 1666.0 ms | 275.7% | loss |
| **E** the plugin — no JSON at all | `S` and `R` | **260.7 ms** | **43.1%** | **clears** |
| **C and E together** | 90% of the parse, `S`, `R` | **110.3 ms** | **18.3%** | **clears** |

**The plugin alone clears the bar on Linux**, where
[021](../021-derivation-phases/RESULT.md) measured it straddling at 76-80% on
Windows. The figure is a **range, not a sample** - see the gating below - and it
is **49% to 62% of a compile, median 55%**, clearing the 77.1% bar on all five
repeats. So the plugin is a marginal call on Windows and a comfortable win on
Linux, and **the difference is entirely how big the system headers are.** It no
longer needs a precompiled header beside it to pay; C and E together are better
still, at 18%.

### The figure gated, and why 43.1% was the wrong number to quote

That 43.1% was one sample of an ungated quantity, and this project kept citing
it as the reason to build a clang plugin. `stability.sh` repeats the whole
decomposition five times:

| | |
| --- | --- |
| plugin share, min / median / max | **49.1% / 55.2% / 62.0%** |
| its own spread | 23.4% of the median |
| the compile floor it is divided by | **110.8%** - min 221, max 550 ms, worst pair 2.49x |
| derivation / compile | 253% to 384%, where 300.6% was quoted |
| the JSON round trip | 79% to 86%, where 86% was quoted |
| against Plan 4's 77.1% bar | **clears on 5 of 5 repeats**, worst case 62.0% |

**So the published 43.1% was the low end and the conclusion survives anyway.**
The number to carry is 49-62%; the claim that the plugin route clears the bar on
Linux holds on every repeat with 15 points to spare at its worst.

**And the interesting part is why the ratio is so much steadier than its
denominator.** The compile alone varies by 110.8% here; the ratio `(P+W)/C`
varies by 23.4%. Numerator and denominator are measured in the same run under
the same machine state, so the drift that dominates either one **partly
cancels** in the quotient.

That is not a lucky accident, it is the reason this experiment was built to
report ratios within a run rather than absolute times across runs - and it is
the same property that makes [020](../020-replay-measured/RESULT.md)'s 4.53x, a
ratio of two totals summed over 99 commits each, the best-conditioned figure in
this repository. A design choice made for tidiness turns out to be the one that
survives a noisy machine.

**And the GNU driver path works on real code for the first time.** 019 split the
dialect because clang-cl needed `/clang:-MM`, `/EP` and `/clang:-MD`, and found
two of three MSVC spellings failing silently. The GNU spellings - `-MM`,
`-E -P`, `-MD -MF` - had only ever run against the Collection. Here they keyed
all three units and the warm path answered in **0.03% of a compile**, 14784x
cheaper than deriving.

## The parse amortises with unit size here, which 017 hoped and could not show

| | 8 KB unit | mid | largest |
| --- | --- | --- | --- |
| **Linux** parse/compile | **0.72x** | 0.32x | **0.21x** |
| **Windows** parse/compile | 0.76x | — | 0.50x |

**And unit size amortises the parse on Linux the way 017 hoped it would.**
0.72x → 0.21x as units grow from 8 KB to 75 KB, against Windows' 0.76x → 0.50x.
[017](../017-parse-against-compile/RESULT.md) concluded that unit size does not
amortise the parse, and that conclusion was measured on the platform where
`windows.h` makes the header cost too large to amortise. On a platform whose
libc headers are a third of the size, it does. **017 was right about what it
measured and its reason generalises better than its conclusion:** the parse is
dominated by the system headers, so whether size helps depends on how big those
are.

## Whose declarations are in the AST

| | the project's share of its own unit's AST |
| --- | --- |
| Windows ([020](../020-replay-measured/RESULT.md)) | **10.46%** — `winnt.h` alone 6.97 MB |
| **Linux, same unit** | **25.34%** — `math.h` alone 4.67 MB |

748 of 3790 top-level declarations are libuv's. Still three quarters foreign,
and still the bulk of what a derivation serialises and reads back for a key that
does not cover it — but two and a half times better than Windows.

`math.h` being the single largest contributor, at 1515 declarations, is worth
noting for anyone who assumes the cost is one monstrous header: it is not, it is
the ordinary libc surface.

## The control that changed which column is primary

Reading the units over `/mnt/c` is a 9p mount. Measured both ways:

| `fs-poll.c` | compile | ast-dump | preproc | ratio |
| --- | --- | --- | --- | --- |
| over `/mnt/c` | 117 ms | 191 ms | 79 ms | 2.31x |
| local disk | 61 ms | 128 ms | 27 ms | **2.54x** |

**The ratio moves by 10%, so it is not mount-independent.** The mount slows the
compile more than it slows the dump, which flatters the ratio — so the local
figures are the honest ones and this result quotes them. A first pass at this
control compared a single unit and read 2.18x against 2.23x, concluded the mount
did not matter, and was wrong by exactly the amount that decides which column to
publish.

## What this does not show

- **Determinism was not established here, and now is.** This result compares
  no two compiles of one input, so on its own it supported a cost claim and not
  a recognition one. [023](../023-linux-determinism/RESULT.md) ran the gate:
  **PASS on all three units, with no determinism flag**, where Windows needs
  `-mno-incremental-linker-compatible` to stop clang writing a clock into the
  COFF header. So these figures do carry a recognition claim — there is such a
  thing as *the object this input produces* on this platform.
- **No replay, no precision figures.** Three units at one commit, no object
  bytes compared. Nothing here is a cost verdict over history the way
  [020](../020-replay-measured/RESULT.md) is.
- **The route costs for C and E are still arithmetic on measured shares.** No
  plugin exists and nothing built a precompiled header; what is measured is the
  decomposition they would act on.
- **Only one half of the ratio is bounded.** `stability.sh` measures the floor
  of the *compile* and the spread of the *quotient*. It does not measure the AST
  dump's own floor, so the cancellation argued above is inferred from the
  quotient being steadier than the denominator rather than measured on both
  halves.
- **A different clang build.** Android's `+pgo +bolt +lto +mlgo` 21.0.0 against
  the Windows side's Swift-toolchain 21.1.6 `+Asserts`. An assertions build is
  slower and a BOLT-optimised build is faster, so the absolute times are not
  comparable across platforms at all. **Only the within-platform ratios are**,
  and that is all this result compares.
- **WSL 2, not bare metal.** A virtual machine with its own scheduler.
- **Different units.** libuv's unix files, not its win files. `fs-poll.c` is the
  one unit common to both, and it is the row the comparison rests on.
- **Three units.** Enough for a size range, not a distribution. The absolute
  figures move between runs - `unix/linux.c`'s compile read 280.8 ms in one run
  and 443.7 ms in another - so the **shares** are what this supports.

## Two things about running it, both of which cost a run

**`/tmp` does not survive between `wsl.exe` invocations.** The distro shuts down
and comes back empty, so `decompose.sh` rebuilds the binary and re-stages the
units every time. That is why it is written to do both rather than assume them,
and it is how a silent rebuild hid an earlier failure for two runs.

**A CRLF shell script fails in a way that never mentions line endings, and the
obvious cause is the wrong one.** `decompose.sh` was rewritten through Python's
text mode, which turns every newline into CRLF on Windows; bash then reported
`set: -: invalid option` and a missing command whose name was a carriage
return.

The reflex was that `.gitattributes` must be missing a rule. It was not —
this repository has carried `* text=auto eol=lf` and an explicit
`*.sh text eol=lf` from the start. **Git normalises on checkout and on commit;
it does not police a write to a file already in the working tree.** So no
attribute could have prevented this, and the fix is to write shell scripts as
bytes rather than through a text-mode writer. Recorded because the wrong
diagnosis was acted on first, and acting on it meant overwriting a 33-line
`.gitattributes` with a 6-line one.

## Run it

```bash
bash experiments/022-linux-derivation/phases.sh      # the compiler's side
bash experiments/022-linux-derivation/decompose.sh   # the whole derivation
```

Inside WSL, or on any Linux with a clang. `decompose.sh` also needs a cargo -
it uses the AOSP prebuilt - and builds `librarian` offline from the Windows
cargo cache. Override `CC`, `AOSP_RUST`, `LIBUV`, `REPO`, `OUT` or `RUNS`. They
install nothing, read two binaries from the AOSP prebuilts and libuv read-only,
and write only under `/tmp`.

Both refuse rather than trust, and both refusals fired on their own author:

- **The attribution.** clang delta-encodes source locations, so the declaration
  list is walked in order with the current file carried forward, and the script
  exits if the per-file counts do not sum to the top-level count. Getting that
  wrong attributes every declaration to the first file and yields a
  precise-looking number that means nothing.
- **The decomposition.** `P + S + R + W` must equal the measured derivation,
  because `S` is a residual. It caught **two** field-index bugs in the route
  arithmetic in succession - first reading the warm column as the read-back,
  then reading the literal `ms` as the parse, which awk coerces to zero. Either
  would have published a route table that looked entirely reasonable.
