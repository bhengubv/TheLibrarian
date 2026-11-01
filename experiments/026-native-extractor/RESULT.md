# Experiment 026 — Plan 5 item E, by the route that is actually open

Fixture: `https://github.com/libuv/libuv` at `33395d14`, three unix units
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158) and its `libclang.so`, Ubuntu
24.04.4 under WSL 2
15 rounds per unit, extract and compile adjacent

[Plan 5](../../docs/PLAN-5.md) item E. The plugin has been the named fallback
through Plans 3, 4 and 5, blocked each time on obtaining a clang with matching
development headers without disturbing anything. On Linux that turned out to
need no install at all — AOSP's prebuilt clang ships 683 clang headers, 2000
LLVM headers, `FrontendPluginRegistry.h`, `libclang-cpp.so` and `libLLVM-21.so`,
accepts `-Xclang -load`, and has assertions off so a normally-built plugin
matches by default.

## Bad news first: the plugin route is closed on this toolchain

A plugin built against it compiles cleanly to a 29 KB shared object, loads, and
then:

```
  error: unable to find plugin 'librarian-count'
  double free or corruption (!prev)
  malloc_consolidate(): unaligned fastbin chunk detected
```

**`nm -D` on `clang-21` says why: 0 exported clang symbols, 0
`FrontendPluginRegistry`.** It was not built with
`LLVM_EXPORT_SYMBOLS_FOR_PLUGINS`, so a plugin's undefined symbols have nothing
to resolve against in the host. Linking the plugin against `libclang-cpp.so`
instead — which is what the build needed to succeed — gives the process a
**second copy of LLVM**: the plugin registers into its own registry, which is
exactly why clang cannot find it, and two sets of LLVM globals corrupt the heap.

**A successful build that produces a broken plugin**, and the failure arrives as
memory corruption rather than as anything naming the cause. That is a property
of this build, not of Linux — LLVM supports plugins on unix and darwin.

## But the constraint was never "a plugin"

[021](../021-derivation-phases/RESULT.md) and
[022](../022-linux-derivation/RESULT.md) measured that **70–86% of a derivation
is writing an AST out as JSON and reading it back**, and the figure they gate —
49–62% of a compile — is `(parse + walk) / compile` where the parse is a
**separate** one. A standalone tool that parses the unit itself and walks the
AST in process pays exactly that. It needs no symbol export, no plugin, and no
install: `libclang.so` is already here and exports the C API, which links with
plain `gcc` and needs no ABI matching at all.

**17 KB, built with gcc, nothing installed.**

A plugin would still be strictly better — it shares the compile's parse instead
of paying its own — so this is the route the measurement already models rather
than the best one available in principle.

## It sees the same AST, on the number that matters

| | JSON pipeline ([022](../022-linux-derivation/RESULT.md)) | this extractor |
| --- | --- | --- |
| top-level declarations | 3790 | 3542 |
| **the project's own** | **748** | **748** |

**The project count agrees exactly, through two entirely different
mechanisms** — one serialising 27 MB of JSON and parsing it back in Rust, one
walking cursors in process in C. That is the number a key is made of.

The totals need not agree and do not: libclang's cursor visitor and
`-ast-dump=json` do not enumerate implicit and builtin declarations
identically. A result that needed the totals to match would be measuring the
enumeration rather than the content.

## What it costs: clears on real units, straddles on the typical one

| unit | size | ratio, min–max (median) | |
| --- | --- | --- | --- |
| `src/fs-poll.c` | 8 KB | **46%–91% (median 70%)** | **straddles** |
| `src/unix/core.c` | 52 KB | 30%–51% (median 33%) | clears |
| `src/unix/linux.c` | 75 KB | 12%–34% (median 22%) | clears |

The bar from [Plan 4's verdict](../../docs/VERDICT-4.md) is **77.1%**.

**022's prediction of 49–62% was wrong in both directions** — far too
pessimistic on the large units and too optimistic on the small one. The model
was `(-fsyntax-only + walk) / compile`; the real tool pays libclang's parse,
which retains a full AST where `-fsyntax-only` need not, plus process start and
the loading of a 125 MB shared object.

**And the straddling case is the typical one.**
[016](../016-libuv-fan-in/RESULT.md) measured libuv's median unit at **8.7 KB**
and its largest at 111 KB. `fs-poll.c` at 8 KB *is* the median unit. So the
honest summary is that this route **clears the bar comfortably on large units
and does not clearly clear it on a typical one.**

The ratios are measured with extract and compile **adjacent in each round**, so
numerator and denominator share machine state — 022's stability run measured a
ratio varying by 23% where its own denominator varied by 111%, because the drift
partly cancels.

## The resource directory, and a refusal that earned its keep

The first run of the extractor failed with `fatal error: 'stddef.h' file not
found`. The clang **driver** supplies `-resource-dir` implicitly; libclang does
not, so a tool must pass it.

What matters is how it surfaced. The extractor refuses to report counts from a
parse that produced errors:

```
  first error: fatal error: 'stddef.h' file not found
  1 error(s) parsing .../fs-poll.c; refusing to report counts
```

Without that check it would have reported a smaller, entirely plausible
declaration count from a half-parsed unit — and 748 would have been some other
number that nobody could have known was wrong.
[003](../003-swift-interface-stability/RESULT.md) reported a PASS for an input
that never compiled, by looking for an output file instead of checking a status.
This is that lesson as machinery.

## What this does not show

- **Any extraction.** The tool counts declarations and attributes them to
  files. It does not hash a published surface, close a use-set, or produce a
  key. It is the control that says the route exists, not an implementation of
  `interface.rs` on it.
- **A plugin.** Strictly cheaper than this, because it shares the compile's
  parse. Still blocked, now on a narrower thing than before: an LLVM built with
  `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS`, which on Linux is an ordinary cmake build
  of hours and tens of GB rather than the ABI dead end it was on Windows.
- **In-process amortisation, which cuts the other way and is not measured.**
  Each invocation here loads a 125 MB `libclang.so`; the first call on a cold
  cache took 138 ms where a warm one takes 50. A build linking libclang into
  one process would pay that once for all 37 units instead of 37 times. That
  would lower the figures above and **nothing here measures by how much** — it
  is stated because leaving it out would overstate the cost, and quantified
  nowhere because guessing in our own favour is how five figures went wrong
  earlier in this sequence.
- **A quiet machine**, WSL 2 scheduling, or a floor for the extractor itself —
  only the ratio's spread over 15 rounds.
- **C++**, templates, or anything but these three C units.

## Run it

```bash
bash experiments/026-native-extractor/run.sh
```

Inside WSL, or on any Linux with a clang whose `libclang.so` and `clang-c`
headers are present, plus `gcc`. Override `P`, `SRC`, `OUT` or `N`. It holds a
run lock, installs nothing, reads the toolchain and libuv read-only, and writes
only under `/tmp`.
