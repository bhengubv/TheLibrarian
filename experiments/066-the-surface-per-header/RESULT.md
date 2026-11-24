# Experiment 066 — a header's surface, derived once instead of once per dependent

Fixture: `https://github.com/libuv/libuv` at `33395d14`, the head of the range
[037](../037-the-replay-on-linux/RESULT.md) replayed — **35 library units**,
read from the project's own `compile_commands.json`
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158) and the `libclang.so` beside
it (125 MB), the same toolchain 037's figure was measured with
Method: `librarian unit --scheme declarations --derive libclang`, medians of 5,
Ubuntu 24.04 under WSL 2

## Why

037 measured where identity loses on C, and it is not the price per question.
[035](../035-where-the-time-is/RESULT.md) put libclang extraction at **58.5%**
of a compile, time-weighted, against a **74.8%** bar; 037 still measured the
route at **1.21x** the timestamp rule's wall time, with 237 of 362 rebuilds
avoided.

The gap is **how many questions get asked**. On the eleven commits that touch a
shared header the timestamp rule rebuilds 333 units and identity derives for
all 333 to avoid 249 compiles. On `a4d2bec8`, which touched `uv/errno.h`, that
is 34 full unit parses to answer one question about one header.

And the cheap-key direction is closed, measured: 037's published policy costs
2.3–11.5% of a compile and avoids **0 of 362** rebuilds, because the
fingerprint misses exactly when a header moved, which is exactly when the
timestamp rule rebuilds. [031](../031-clang-plugin/RESULT.md)'s plugin, at
8–13% of a compile, is in that same class.

So the untried lever is this project's own central claim applied to the
derivation itself: **a header's published surface is a property of the header.**
If that holds, a header is parsed once, on its own, and the answer serves every
dependent.

## The gate: it holds, and this is the first time the route has been asked

```
published consistently: every declaration hashed the same from all 41 units read
```

41 = the 35 units **and** 6 stubs, in one run, so the gate spans both: a stub
is a .c file whose only line includes one header. Every declaration hashed the
same whether it was reached through a unit or through a stub.

**This route had never been through that gate.** `interface::
published_consistently` has exactly one caller in the product — the `unit`
command — and that command derived through `interface::view`, the JSON route,
whichever route the caller asked for. So the route carrying the C row's figure
had never been asked whether what a header publishes is a property of the
header. `librarian unit --derive` is new, and the first thing it says is that
the answer is yes.

A separate run of the 35 units alone says the same thing without any stub:
`every declaration hashed the same from all 35 units read`.

## Six of ten headers can be derived on their own

The units read **10** project headers, not the 31 on disk. Asked one at a time:

| | header | standalone | |
| --- | --- | --- | --- |
| YES | `include/uv.h` | 704 published | |
| NO | `include/uv/threadpool.h` | | `field has incomplete type 'struct uv__queue'` |
| NO | `include/uv/unix.h` | | 3 errors, `field has incomplete type` |
| YES | `src/heap-inl.h` | 9 published | |
| NO | `src/idna.h` | | `unknown type name 'ssize_t'` |
| NO | `src/queue.h` | | 20 errors, `incomplete definition of type` |
| YES | `src/strscpy.h` | 705 published | |
| YES | `src/strtok.h` | 1 published | |
| YES | `src/unix/internal.h` | 951 published | |
| YES | `src/uv-common.h` | 811 published | |

`include/uv/threadpool.h` is written to be included **after** `uv.h`, which is
where `uv__queue` comes from. That is not a defect in the header and not one in
the product: a header that is only meaningful inside a context cannot be
derived out of that context, and refusing is the correct answer. An earlier
version of this harness stubbed all 31 headers on disk and was stopped by
`include/uv/aix.h` — a platform header declares nothing on a platform that is
not its own, and the product's refusal says why: *a key over nothing would
recognise everything.*

## And a header that cannot answer for itself is answered by one that can

A stub for H parses H **and everything H includes**, and every project
declaration in that translation unit is published under its own file. So the
coverage question is not "is H self-contained" but "is there a standalone parse
whose tree reaches H":

| stub | covers |
| --- | --- |
| `src/unix/internal.h` | **7**: uv.h, uv/threadpool.h, uv/unix.h, queue.h, strscpy.h, unix/internal.h, uv-common.h |
| `src/uv-common.h` | 6: uv.h, uv/threadpool.h, uv/unix.h, queue.h, strscpy.h, uv-common.h |
| `src/strscpy.h` | 4: uv.h, uv/threadpool.h, uv/unix.h, strscpy.h |
| `include/uv.h` | 3: uv.h, uv/threadpool.h, uv/unix.h |
| `src/heap-inl.h` | 1 |
| `src/strtok.h` | 1 |

**Three standalone parses — `unix/internal.h`, `heap-inl.h`, `strtok.h` — cover
9 of the 10 headers**, including three of the four that cannot be parsed alone.
`src/idna.h` is covered by **nothing**: it fails on its own over `ssize_t` and
no other standalone stub includes it, so its dependents still need a unit
parse. One of ten.

## What it costs

| | EXTRACT | WALK | COMPILE |
| --- | --- | --- | --- |
| `src/unix/internal.h` as a stub, covering 7 headers | **165.7 ms** | 50.1 ms | 132.8 ms |
| `src/uv-common.h` | 143.5 ms | 39.9 ms | 124.9 ms |
| `include/uv.h` | 149.0 ms | 47.4 ms | 145.0 ms |
| `src/heap-inl.h` | 13.2 ms | 4.6 ms | 50.6 ms |
| `src/strtok.h` | 5.0 ms | 0.3 ms | 27.1 ms |
| `src/unix/linux.c`, the largest unit | 287.0 ms | 108.9 ms | 745.5 ms |
| the 35 units, total | **7835.7 ms** | | |

**A header parsed alone is not much cheaper per question than a unit** — 165.7
against a unit mean of 223.9 ms — because the system headers dominate both. The
lever is not a cheaper question. It is **fewer questions**:

| the same information | derivations | cost |
| --- | --- | --- |
| every unit's view of every header it reads | 35 | **7835.7 ms** |
| three stubs, covering 9 of the 10 headers | 3 | **183.9 ms** |
| …plus `idna.c` for the header nothing covers | 4 | 329.6 ms |

**23.8x fewer**, for the same published surfaces, with the agreement gate
passing over both.

Warm recognition — the fingerprint index hitting — is **0.0–0.2 ms** on every
row, so the index costs nothing worth counting against either arm.

## And then the product grew the capability, which found a defect in itself

`librarian header-surface` derives a header's surface directly — no stub file —
and carries **the macro definitions as well as the declarations**, because
`src/interface.rs` already settles that declarations alone may never be what an
index consults: *a macro-only header changes … Covered, and this is the case
that rules out deriving the closure from `published`.*

One parse of `src/unix/internal.h` — **389.2 ms**, median of 5, and the spread
is wide, 244.4 to 1029.6 ms — reports a surface for **eleven** project
files, and all **four** that publish no declaration at all are answered:

| file | surface | declarations | definitions |
| --- | --- | --- | --- |
| `include/uv.h` | `281134a35003` | 682 | 25 |
| `include/uv/errno.h` | `5dac186475aa` | **0** | **87** |
| `include/uv/version.h` | `274264662238` | **0** | **7** |
| `include/uv/tree.h` | `574bc6b364b2` | **0** | 41 |
| `include/uv/linux.h` | `46d74afd6342` | **0** | 3 |
| `include/uv/threadpool.h` | `541bfac036f5` | 1 | 1 |
| `include/uv/unix.h` | `1eb02f0f9b88` | 21 | 64 |
| `src/queue.h` | `485ac7da8472` | 10 | 3 |
| `src/strscpy.h` | `b74b795af878` | 1 | 1 |
| `src/unix/internal.h` | `4e6f36ef4de9` | 140 | 20 |
| `src/uv-common.h` | `3d3d726e4574` | 96 | 32 |

`uv/version.h` and `uv/errno.h` are the two headers 037's commits 47, 49 and 72
touch, and the two this route could say nothing about. Asked on their own they
come back **identical** — `5dac186475aa` and `274264662238` — in **23.8 ms** and
**7.6 ms**, medians of 3.

**And the first run of it disagreed with itself.** `uv/errno.h` came back as
`7052ed8dcf20` through `src/unix/internal.h` and `418e8d05dec0` on its own,
both with 70 declarations. A surface that depends on who parsed it is not a
property of the header.

The rows said why, which is why they are printed. Three differed: `D EDOM`,
`D __linux__`, `D errno.h`. None of them is a declaration — with a
preprocessing record on, the tree also carries **uses** of macros and
`#include` lines, and the declaration walk was publishing them, renders and
extents and all.

**It was not one header.** That first run put **183 phantom declarations**
through five of the eleven files — `uv/errno.h` 70, `uv.h` 41, `uv/unix.h` 46,
`unix/internal.h` 14, `uv-common.h` 12 — and moved all five identities. The six
files with nothing to inflate, `version.h` and `tree.h` among them, reported the
same surface before and after, which is why they are the rows that did not move
in the table above. **Only one disagreement was visible**, and it was visible
only because `uv/errno.h` happened to be reachable two ways. The defect was in
the walk, not in that header.

Named and skipped, the header is **0 declarations and 87 definitions,
`5dac186475aa` through both parses** — and the experiment now holds the gate
that catches it without anybody looking:

```
CROSS-PARSE PASS - every header reached twice reported the same surface
```

12 pairs, every one AGREE: `include/uv.h` at `281134a35003` through four
different parses, `src/uv-common.h` at `3d3d726e4574` through two,
`src/strscpy.h` at `b74b795af878` through three.

## What this does not show

- **A replay, so no cost verdict.** `D < C(1 − R/S)` on real history is
  unmeasured for this scheme. The 74% figure this run prints is for a mixed
  set of 41 sources on one commit and is not 037's quantity.
- **A projection, deliberately.** Arithmetic on measured shares is **0 for 4**
  in this repository, with three of the four errors in this project's favour.
  What the lever does to a replay's total is for the replay to say.
- **Anything consulting it.** The derivation exists now - `librarian
  header-surface` - and NOTHING asks it for a key. A fingerprint that consulted
  a surface instead of header bytes would serve a stale object the first time a
  header changed in a way the surface does not carry, and a pragma that changes
  a layout without changing a rendering is such a case. `HEADER_RULES` names
  what is in. What would earn the index change is a gate over object bytes,
  which is 010's method.
- **That the macro half is complete.** It carries every `#define` the parse
  attributed to a project file, by name, with the tokens that define it. It has
  not been measured against object bytes on a commit that moves a macro, and
  until it has, "0 declarations and 87 definitions" is a count and not a
  guarantee.
- **That the macro-only commits are covered.** 037's eleven shared-header
  commits include three that touch `uv/version.h` and `uv/errno.h`, which
  publish **no declarations at all**. A header surface now carries their 7 and
  87 definitions and reports them identically from two parses, so the
  derivation has an answer where it had none. What is still unmeasured is
  whether that answer moves whenever the object moves. The **unit** key is
  unchanged and still keys declarations plus the expanded bodies in the unit's
  own stream, so nothing about those three commits has been replayed.
- **C++.** Nothing here was asked of a C++ tree, where
  [041](../041-a-cpp-tree-replayed/RESULT.md)'s units compile in 11 ms.
- **The PARSE and DUMP KB columns**, which read 0 on every row. They describe
  the JSON route's phases — a parse timed apart and an AST written out and read
  back — and this route has neither. Empty columns, not measurements.

## Three harness defects worth not repeating

- **A default that cannot work.** The first run defaulted to `cc`, which is
  `/usr/bin/cc` here, and looked for `/usr/lib/libclang.so`. There is none, so
  the route refused by name for all 504 sources and the run looked like it had
  happened. A missing libclang now stops the harness.
- **473 units where libuv has 35.** libuv configures each source twice, once
  for the shared object and once for the static archive, and the test suite and
  fuzzers add hundreds. The unit list is deduplicated and restricted to `src/`
  now, and it prints what it dropped — 35 duplicates and 403 outside `src/`.
- **A batch stopped by a correct refusal.** All ten stubs in one invocation
  meant one unparseable header took the run with it. Each header is asked in
  its own invocation now, which is what turned the obstacle into the table
  above.

## Run it

```bash
bash experiments/066-the-surface-per-header/run.sh
```

Inside WSL. It clones libuv locally, configures with cmake, writes its stubs in
one directory inside that clone, and writes everything else under
`/tmp/librarian-066`. It compiles no project and replays no history.
