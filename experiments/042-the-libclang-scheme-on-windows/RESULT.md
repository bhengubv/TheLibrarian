# 042 — The libclang scheme on Windows, and in `src/`

**It needed no download. This machine already had a complete libclang; what it
was missing was four headers, 27 KB, and two POSIX functions in our own
code.** Plan 6 costed item 9 as the LLVM 23.1.5 win64 installer at 610 MB.

| | |
| --- | --- |
| `libclang.dll` in the Swift toolchain this project already uses | **95,936,000 bytes**, clang 21.1.6 |
| `libclang.lib`, the import library | present |
| `clang-c` headers shipped | **9 of 13** |
| missing, and all four included by `Index.h` | `ExternC.h`, `CXDiagnostic.h`, `CXFile.h`, `CXSourceLocation.h` — **27 KB** |
| download required | **none** |

The rule this is an instance of: **look on the disk before costing a
download.** The 610 MB came from reasoning about what a complete toolchain
contains, having searched for neither the DLL nor the headers.

## What the port actually cost

Three changes to `publish.c`, and one of them was a defect rather than a
portability wrinkle.

| | |
| --- | --- |
| `strdup` | POSIX. MSVC's ucrt spells the same function `_strdup` and deprecates the POSIX name. A macro. |
| `open_memstream` | POSIX, with **no Windows equivalent at all** — no `fmemopen`, no `funopen`, no way to hand stdio a buffer. It was used for one thing, a `FILE*` the renderer writes a declaration into, so it was replaced by the buffer it was standing in for. Both platforms now append to the same growable buffer rather than one of them going through a file. |
| `clang_Cursor_Evaluate` | **Aborts on a string literal that is not one byte per character.** |

### The one that mattered

```
Assertion failed: (isUnevaluated() || getCharByteWidth() == 1) &&
  "This function is used in places that assume strings use char",
  clang/AST/Expr.h, line 1900
```

`windows.h` is full of `L"..."` literals. POSIX headers have none, which is
why two platforms and nineteen experiments never reached it.

**Where the abort is was measured, not assumed.** The first fix guarded
`clang_EvalResult_getAsStr`, which is the function the assertion text is
about. It aborted again. A four-line reproducer —

```c
const unsigned short *w = (const unsigned short *)L"ab";
```

— and a probe printing before and after every call put it in
`clang_Cursor_Evaluate` itself, on the implicit cast around the literal:

```
cursor CStyleCastExpr
  calling clang_Cursor_Evaluate
  Evaluate returned 0000000000000000
cursor UnexposedExpr
  calling clang_Cursor_Evaluate
Assertion failed: ...
```

So the guard has to come **before** the Evaluate call, which means asking
whether an expression *contains* a wide literal rather than whether it *is*
one — a bounded walk of one expression, which is cheap because expressions in
declarations are small.

**A release libclang would not have aborted, and that is worse.** It does not
assert; it reads a UTF-16 buffer as bytes. A key would have been built out of
it, on Windows only, and nothing would have said so. The asserts-enabled
toolchain turned a silent wrong answer into a crash, which is the direction
this project needs its failures to go.

Where the literal cannot be evaluated it is rendered from its own tokens. A
token's spelling is text and not a position, so it is safe in a key. Inside a
macro expansion the extent spells the macro's **name** rather than its value,
so a wide string macro reaches a unit the way every macro already does — through
the mentions set and the macro's own published row.

## The Windows arm

```
clang version 21.1.6
clang-c in the toolchain: 9 headers
missing: ExternC.h, CXDiagnostic.h, CXFile.h, CXSourceLocation.h
built publish.exe  175,616 bytes
built extract.exe  151,040 bytes

librarian-extract: 20635 top-level declarations, 702 inside libuv,
                   0 with no file, 1546 ms in process

src\uv-common.c    rows=459   bytes=1,517,926   identical=True
src\win\fs.c       rows=435   bytes=2,028,851   identical=True
```

And the product, which is what item 13 was about:

```
librarian build-c --derive libclang
route     libclang
POLICY    UNITS  RECOGNISED  COMPILED  DERIVED      WALL    DEFERRED     TOTAL
deferred      1           0         1        0  1574.8 ms  1803.2 ms  3378.1 ms
```

That is `src/libclang.rs` loading `libclang.dll` at run time, parsing a libuv
unit, walking the AST where it is, and keying the unit — 1803 ms of
bookkeeping off the critical path, on a unit whose compile is 1575 ms.

## The route in `src/`, and why it ships beside rather than instead

`--derive libclang` is a third route next to `ast-json` and `own-parse`. Plan 6
and [VERDICT-5](../../docs/VERDICT-5.md) deferred this with a reason that no
longer holds:

> It bumps `EXTRACTION_RULES` and invalidates every catalogue entry, which is
> an architecture decision and not a measurement.

That was true when there was one global `EXTRACTION_RULES`. The own-parse route
then established the pattern that settles it: **a route is part of the key.**

| | |
| --- | --- |
| `unit.scheme` | `libclang` |
| `unit.rules` | `libclang-v1-cursor-subtree-typedef-tags-enum-constants` |
| fingerprint index kind | `unit-fingerprints-libclang` |

The rules string keeps the keys apart. The index kind keeps the index apart,
and that second one is not decoration: a note says "the bytes this key came
from have not moved" and says nothing about which route computed the key, so one
shared index would serve a JSON-derived key to answer a libclang question.

It does not replace the JSON route, for two reasons that are properties of the
route and not of its precision — 026 measured the two at parity, 31 of 34
patterns against 30, same 0 missed:

- **It needs a shared library the JSON route does not.** 96 MB on Windows,
  125 MB on Linux. The JSON route needs a clang driver, which a C build has by
  definition.
- **It is the only `unsafe` code in this program.** A dynamically loaded C API
  cannot be anything else. It is confined to one module, with 44 entry points
  bound by name and a safe surface above them.

Loaded rather than linked, deliberately. Linking would make libclang a
build-time requirement of a program that works without it, and the error on a
machine without one would be a link failure rather than a sentence naming what
was tried. `LIBRARIAN_LIBCLANG` names it where the loader cannot find it, which
is this machine's case exactly — its libclang lives inside a Swift toolchain.

## The Linux arm, which is the regression gate

Three changes to the renderer, and a renderer that emits one byte differently
is a different key. So 026's own gates re-run, from 026's own scripts, over
026's own fixtures — and the comparison is against what 026 published.

| | after the port | 026 published |
| --- | --- | --- |
| decisions over both Collection sizes | **290** | 290 |
| patterns caught | **31** | 31 |
| wasted rebuilds | **3** | 3 |
| **missed changes** | **0** | 0 |
| libuv's published names, consistent across all 44 keyed units | **963 of 963** | PASS |
| declarations with no citable name | **0** | 0 |
| builds with plain `gcc`, no install | **36,256 bytes** | 17 KB claim, same shape |

And one control that did not exist before, because the growable buffer is new
code on this platform too: **two extractions of `src/uv-common.c` are
byte-identical** — 443 rows, 1,462,818 bytes.

The guard never fires here. POSIX headers have no wide literals, so Linux
proves the change is **inert where it is not needed** and the Windows arm
proves it is sufficient where it is. That is the whole reason both arms exist.

One mistake worth recording, because it wasted a run: the first version of the
Linux control invented its own flag list and the extractor refused the unit on
`unknown type name 'pthread_rwlock_t'` — libuv needs `-D_GNU_SOURCE`. **A
control that fails because the control is wrong says nothing about what it was
meant to check.** It now uses 026's flags verbatim.

## What this does not show

- **Precision, on Windows.** The patterns that decide whether a scheme catches
  a change are 026d's, they are bash, and they run in the Linux arm over the
  same source file. This arm is about the platform.
- **A cost comparison.** 1803 ms against a 1575 ms compile is one unit on one
  platform with `windows.h` in it. 026's amortisation measurements are not
  re-run here and the figure above is not a ratio anybody should quote.
- **A plugin.** Still closed on these toolchains: AOSP's clang exports no clang
  symbols, so an out-of-tree plugin cannot resolve against the host. This route
  pays its own parse, which is the cost 021 and 022 already model.
- **Anything about the four headers' provenance.** They are LLVM's own public
  headers from a clang of the same major version, read off this machine. A
  toolchain that shipped all thirteen would need none of this.

## Run it

```bash
bash experiments/042-the-libclang-scheme-on-windows/run.sh
```

```bash
powershell -ExecutionPolicy Bypass -File experiments/042-the-libclang-scheme-on-windows/windows.ps1
```

The Linux arm is the regression gate and should be run first: it re-runs 026's
own precision and consistency gates over the ported extractor, because a
renderer that emits one byte differently is a different key.
