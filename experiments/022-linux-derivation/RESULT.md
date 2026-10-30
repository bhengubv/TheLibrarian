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

## But the plugin route is clearly better here, and that is the useful half

The plugin removes the serialisation and our read-back, leaving the parse and
the walk. The parse against a compile:

| | 8 KB unit | mid | largest |
| --- | --- | --- | --- |
| **Linux** parse/compile | **0.72x** | 0.32x | **0.21x** |
| **Windows** parse/compile | 0.76x | — | 0.50x |

**On Linux all three units clear the 0.77 bar; on Windows
[021](../021-derivation-phases/RESULT.md) measured the plugin route straddling
it at 76–80%.** So the plugin is a marginal call on Windows and a comfortable
win on Linux, and the difference is entirely how big the system headers are.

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

- **Our own side is not measured here.** `librarian` is a Windows binary and
  was not run. 021's decomposition includes **reading the JSON back** (44.5% of
  a derivation) and **the walk** (4.1%); this measures the compiler's side only.
  The read-back scales with the size of the dump, so a 3x smaller AST shrinks
  it — and the compile shrank 9x, which is the whole point of the result above.
  A full Linux decomposition needs `librarian` built for Linux, which needs Rust
  in that environment, which is another install and another decision.
- **A different clang build.** Android's `+pgo +bolt +lto +mlgo` 21.0.0 against
  the Windows side's Swift-toolchain 21.1.6 `+Asserts`. An assertions build is
  slower and a BOLT-optimised build is faster, so the absolute times are not
  comparable across platforms at all. **Only the within-platform ratios are**,
  and that is all this result compares.
- **WSL 2, not bare metal.** A virtual machine with its own scheduler.
- **Different units.** libuv's unix files, not its win files. `fs-poll.c` is the
  one unit common to both, and it is the row the comparison rests on.
- **Three units, no replay.** No precision figures, no commits, no catalogue.
  Nothing here is a cost verdict over history the way
  [020](../020-replay-measured/RESULT.md) is.

## Run it

```bash
bash experiments/022-linux-derivation/phases.sh
```

Inside WSL, or on any Linux with a clang. Override `CC`, `LIBUV`, `OUT` or
`RUNS`. It installs nothing, reads one binary from the AOSP prebuilts and libuv
read-only, and writes only under `/tmp`.

The attribution refuses rather than trusts: clang delta-encodes source
locations, so the declaration list is walked in order with the current file
carried forward, and if the per-file counts do not sum to the top-level count
the script exits. Getting that wrong attributes every declaration to the first
file and yields a precise-looking number that means nothing.
