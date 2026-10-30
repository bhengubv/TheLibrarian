# Experiment 023 — the determinism gate for C on Linux

Fixture: `https://github.com/libuv/libuv` at `33395d14`, three unix units —
`src/fs-poll.c`, `src/unix/core.c`, `src/unix/linux.c`
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158), target
`x86_64-unknown-linux-gnu`, Ubuntu 24.04.4 under WSL 2
Flags: `-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -DNDEBUG` — **and no
determinism flag**

[Experiment 022](../022-linux-derivation/RESULT.md) measured what a derivation
costs against glibc and said plainly what it could not claim: nothing there
compares two compiles of one input, so it supported a cost claim on Linux and
not a recognition one. Identity has nothing to key on until the same input is
shown to give the same object.

## The gate: PASS, and no flag was needed

| | |
| --- | --- |
| `src/fs-poll.c` | 5160 bytes, **identical** |
| `src/unix/core.c` | 28120 bytes, **identical** |
| `src/unix/linux.c` | 38840 bytes, **identical** |

Two compiles each, more than a second apart, from two different working
directories.

**On Windows this needed a flag.**
[008](../008-c-determinism/RESULT.md) found clang writing the wall clock into
the COFF header's `TimeDateStamp`, and `-mno-incremental-linker-compatible`
writing zero instead; without it two compiles of one unit differ in exactly one
field. ELF has no such field and the flag is not passed here, so the
configuration this project keys on is **the project's own flags, unmodified** —
which is one fewer departure from "the flags come from the project" than the
Windows path has.

So 022's figures can carry a recognition claim and not only a cost one: on this
platform there is such a thing as *the object this input produces*.

## The positive control, which is the only reason that PASS means anything

A gate that can only say PASS is not a gate. This project has produced two false
passes of exactly that shape: [003](../003-swift-interface-stability/RESULT.md)
reported a PASS for an input that never compiled, and 008's own first probe
reported two objects identical because both compiles landed inside the same
second.

So before anything is reported about libuv, the harness is shown catching
nondeterminism it knows is there:

```c
/* __TIME__ expands to the time of compilation, to the second. */
const char *built_at = __TIME__;
```

```
  === arm 0: positive control - can this gate detect a clock at all? ===
    PASS: the gate caught it.
      1 byte(s) differ, first at offset 72 of 1144
      offset falls in section: .rodata.str1.1
```

**If that arm comes out identical the run stops and reports nothing else.** One
byte, because 1.2 seconds apart changes one digit of the seconds — which is also
a demonstration of how small a real nondeterminism can be, and why a gate that
compares file sizes or spot-checks a header would miss it.

And the separation is **asserted, not hoped for**: every pair is timed and the
run aborts if the two compiles were less than a second apart. That is 008's
correction written into the machinery rather than into a comment.

## Debug information leaks the working directory, as it does on Windows

```
  differs WITH -g, from two different directories: src/fs-poll.c
    2 byte(s) differ, first at offset 10640 of 35568
    offset falls in section: .debug_str
    object compiled in /tmp/librarian-023-det/a embeds: /tmp/librarian-023-det/a
    object compiled in /tmp/librarian-023-det/b embeds: /tmp/librarian-023-det/b
```

008 found the same thing on Windows — the object embedding its own absolute path
and the whole command line — which is why `shared_flags` in 019 and 020 drops
`/Fd` and why every cost experiment here compiles without debug information.

**This is not a gate failure.** Arm 1 is the configuration this project keys on,
and `-g` is absent from it. It is recorded because a build that does want debug
information needs `-ffile-prefix-map` to normalise the path before any of this
applies to it, and because the figure is worth stating precisely: the two
directories differ by **one character by construction**, so 2 differing bytes is
the smallest signal this test could produce rather than a measure of how much of
the path is in there.

Following 008's standard, the string is **shown** rather than the byte count
reported. `.debug_str` is a NUL-separated table, so the bytes are split on NUL
before matching; grepping the raw object runs past the terminator and prints
several entries joined together, which reads as a longer path than is really
there. That is how the first version of this output read
`/tmp/librarian-023-det/azero_statbufst_devunsigned`.

## What this does not show

- **One compiler, one platform, one libc.** An AOSP prebuilt clang 21.0.0,
  `+pgo +bolt +lto +mlgo`, against glibc on Ubuntu 24.04 under WSL 2. Not gcc,
  not musl, not a vanilla LLVM release, not bare metal.
- **Three units at one commit.** 008 pairs its gate with a full change-pattern
  table — which units a header edit genuinely affects, measured by comparing
  object bytes. **None of that is replicated here.** This answers only "is the
  output reproducible", which is the question that was blocking 022's claim.
- **No precision figures, and no catalogue.** 010's 2-of-290 and 015's 9-of-55
  are Windows measurements. `librarian` now builds on Linux
  ([022](../022-linux-derivation/RESULT.md)), so running the Collection through
  it there is possible and is not done here.
- **Nothing about linking or archiving.** Objects only.
- **`-g` was tested on one unit**, not three, and only for the working-directory
  question. Whether anything else in debug information is nondeterministic on
  this platform is untested.

## Run it

```bash
bash experiments/023-linux-determinism/run.sh
```

Inside WSL, or on any Linux with a clang. Override `CC`, `READELF`, `SRC` or
`WORK`. It installs nothing, reads two binaries from the AOSP prebuilts and
libuv read-only, and writes only under `/tmp`.

Three refusals rather than trust, each from a failure this project has already
had:

- **The positive control runs first** and the run stops if it passes, because a
  gate that cannot detect a known clock cannot detect an unknown one.
- **Every pair's separation is asserted** to exceed one second, because 008's
  first probe compiled twice inside one second and reported identical.
- **Every exit status is checked** and a missing object is a failure, because
  003 looked for an output file instead and reported a PASS for an input that
  never compiled.
