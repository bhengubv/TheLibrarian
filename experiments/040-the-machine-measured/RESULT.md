# 040 — The machine, measured

**A stat costs 1 microsecond on this machine's local disk and 391 on the mount
the checkout lives on. A 64 KB read costs 4 against 1937.** Same machine, same
process, two directories — and until this experiment the module whose job is to
describe the machine said nothing about either.

| | local disk (`/tmp`) | the checkout, on a 9p mount | ratio |
| --- | --- | --- | --- |
| median stat (present and absent) | **1 µs** | **391 µs** | **391x** |
| median 64 KB read | **4 µs** | **1937 µs** | **484x** |
| classified | unrestricted | **IMPOSED** | — |
| the python control, stat | 1.7 µs | **395.2 µs** | 232x |
| the python control, 64 KB read | 8.7 µs | **1949.4 µs** | 224x |

Two instruments, a different clock and a different syscall path each:
**they agree within 1% on the mount.** On the local disk they differ by about
2x on the read, which is the honest reading of a four-microsecond measurement —
python's `open` and `read` cost more than the thing being timed. The finding is
in the machine, not in our timing code.

## What was missing

`assessments.rs` has listed this machine's resources since Plan 1 and asked each
one the module's single question — **is this limit physical, or imposed?** It had
never *measured* anything. Core counts, installed memory, a governor's name, a
frequency ceiling, and `accelerator.* = unmeasured`: every row was a fact read
out of a file.

[039](../039-sharing-the-headers/RESULT.md) is why that is not enough. The same
unit of libuv, the same binary, the same flags:

| | `idna.c`, preprocess and parse |
| --- | --- |
| the tree on the Windows mount (9p) | **893 ms** |
| the tree on the local disk | **100 ms** |

Four fifths of that difference was `is_file` calls searching the include path —
one per include directory per `#include`, about 390 includes against a dozen
directories, each a round trip to another operating system. **A machine
description reporting eight cores and 24 GB would have described those two
situations identically while one of them built nine times slower**, and this
project came within one control of publishing a filesystem as a property of a
compiler.

The 391 µs above is where those 893 ms come from, measured directly rather than
inferred from a compile.

## What it measures now

Three things it never did, all in process and none through a shell —
`physical_cores` launching PowerShell per probe cost four seconds a run once
already:

- **The cache hierarchy**, from sysfs, with what shares it. Principle 5's other
  half: `--jobs 8` on eight cores sharing one L3 is a different machine from
  eight with one each, and compilation is memory bound.
- **Memory copy bandwidth**, a timed copy through a 64 MB buffer, best of three
  after faulting both buffers in.
- **What a stat and a 64 KB read cost in a named directory** — `--path`,
  repeatable, defaulting to the working directory and the temporary directory.
  Both answers are timed, present and absent, because an include search spends
  most of its stats being told no.

What this machine actually is, as it now reports itself:

```
cache.l1.data         48K shared by cpu 0-1    physical
cache.l1.instruction  32K shared by cpu 0-1    physical
cache.l2.unified      1280K shared by cpu 0-1  physical
cache.l3.unified      12288K shared by cpu 0-7 physical
cpu.logical           8                        physical
cpu.physical          4                        physical
cpu.smt               on                       physical
memory.copy_mb_s      25248                    physical   (reported, not in the identity)
memory.total_mb       24033                    physical
cpu.governor          ?                        unmeasured  no cpufreq governor exposed
cpu.max_freq_khz      ?                        unmeasured  cpufreq not exposed
accelerator.gpu       ?                        unmeasured  no enumeration implemented
accelerator.inference ?                        unmeasured  the known gap
```

Four rows are `unmeasured` and say why. Under WSL 2 there is no `cpufreq`
directory at all, so the frequency ceiling and the governor — the module's two
original examples of an imposed limit — **cannot be read on this machine**, and
that is stated rather than filled in with a guess.

## The classification, which is the point of the module

A translation layer between two operating systems is not thermals and not
binning. The hardware underneath answers a stat in **one** microsecond and
something in the way charges **391**, so by this module's own definition it is
an **imposed** limit — and the cheapest of all to lift, because lifting it means
moving the tree, which is what 039 did for a 9x saving before any cache was
written.

| median stat | class | limit |
| --- | --- | --- |
| under 20 µs | `local` | unrestricted |
| 20–150 µs | `slow` | physical, cause not established |
| over 150 µs | `translated` | **IMPOSED**, and moving the work lifts it |

`imposed  1 — proposed for lifting, not lifted`. The module still lifts nothing.

## The decision this forced: a cost reading is not part of an identity

The first version put each reading into the Description's canonical form as a
coarse bucket, reasoning that a bucket is stable where a reading is not.

**It is not stable either.** Under the load of the rest of the test suite a
bandwidth reading crossed a bucket edge and the machine identity moved. In a real
catalogue that means every unit misses because the machine got busy. The
stability test caught it, which is exactly what that test is for.

The right rule is the deeper one: **an identity is over what can change an
output, not over what can change a cost.** 039 compiled the same tree on both
filesystems and got **byte-identical objects** nine times apart in wall time. So
a filesystem's speed must not move a key, and neither must a bandwidth. Readings
are reported and belong to a scheduler; the identity gets facts, and the
canonical form now says `librarian-description-v2` so a catalogue recorded under
v1 does not quietly answer a v2 question.

The identity this machine hashes to is **14 rows, all facts**:
`738940de1726`.

## The gates

| | |
| --- | --- |
| two assessments of one machine write the same description | **PASS** |
| the filesystem the work happens on is in the report | **PASS** — four rows, two per path |
| a reading moves no identity | **tested** |
| twice the bandwidth is still the same machine | **tested** — and it is, because the objects are the same |
| a translated filesystem is classified imposed | **tested**, and found on this machine |
| the module still lifts nothing | **tested** |

## What this does not show

- **Still no accelerator enumeration.** `accelerator.gpu` and
  `accelerator.inference` remain `unmeasured`. That is the honest answer and the
  known gap; nothing here closes it.
- **Nothing is lifted.** The module measures, classifies and proposes. The one
  imposed limit it finds here is lifted by moving the tree, and a human decides
  that.
- **One machine, and two filesystems on it.** The thresholds are stated as
  absolute microseconds, which is a judgement about filesystems in general made
  from one example of each kind. A network filesystem, a FUSE mount or an
  encrypted volume would each land somewhere this experiment has not looked.
- **The local figures are at the instrument's resolution.** 1 µs for a stat and
  4 µs for a 64 KB read are a cached dentry and a page-cache hit; the two
  instruments differ by 2x there and agree within 1% where the numbers are
  large. Nothing in this experiment needs the small numbers to be precise.
- **No scheduler reads any of this yet.** The readings exist for something that
  decides how many compilers to run and where to put the work. That consumer is
  not written, and until it is, these rows inform a person rather than a build.

## Run it

```bash
bash experiments/040-the-machine-measured/run.sh
```

On an idle machine, which the script cannot enforce and the reader should.
`MOUNT=<dir>` to point the second arm somewhere else, `REUSE_BIN=1` to iterate
on the harness.
