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

## Porting the walk: the scheme sees every distinction 010 measured

The extractor above only counts. Porting `interface.rs`'s walk onto it is not a
port at all: that walk renders a canonical string from **arbitrary fields of
clang's AST JSON**, with an `OMIT` list of ten keys each added because a
measurement failed. libclang exposes **cursors** - kind, spelling, type,
children - not arbitrary node fields. A byte-identical rendering is impossible,
so this is a **second extraction scheme** whose keys differ, and a second scheme
is worth nothing until it is shown to move on exactly the changes that matter.

`publish.c` renders a published surface from cursors; `patterns.sh` runs it over
010's nine change patterns and compares against what 010 measured **in object
bytes**:

| pattern | moved, libclang | 010 says | |
| --- | --- | --- | --- |
| 01 header comment | none | none | **exact** |
| 02 header reorder | none | none | **exact** |
| 03 header new decl | all 5 | none | wasted |
| 04 inline same result | all 5 | scale | wasted |
| 05 inline new result | all 5 | scale | wasted |
| 06 decl changed | all 5 | perim main | wasted |
| 07 struct layout | all 5 | area perim main | wasted |
| 08 macro value | area scale | area scale | **exact** |
| 09 c body | area | area | **exact** |

**0 missed changes, 5 patterns over-reporting** — and the over-reporting was
the spike's omission rather than the scheme's. That table compares each unit's
**whole published surface**, so any change to any published declaration moves
every unit. The evidence was which rows came out exact: 08 and 09 are precisely
the patterns whose change lands in a unit's **own** declarations.

### With the transitive use-set: 8 of 9 exact

The use-set is now implemented. It is seeded from the identifiers in the unit's
own declarations and **closed transitively**, because a cited declaration may
name another and a change to that one reaches this unit through the first.
Leaving the closure out would be a false negative, which is the failure that
ships.

| pattern | moved, libclang | 010 says | |
| --- | --- | --- | --- |
| 01 header comment | none | none | **exact** |
| 02 header reorder | none | none | **exact** |
| 03 header new decl | none | none | **exact** |
| 04 inline same result | scale | scale | **exact** |
| 05 inline new result | scale | scale | **exact** |
| 06 decl changed | perim main | perim main | **exact** |
| 07 struct layout | area perim **name** main | area perim main | wasted: name |
| 08 macro value | area scale | area scale | **exact** |
| 09 c body | area | area | **exact** |

| | whole surface | the use-set |
| --- | --- | --- |
| missed changes | **0** | **0** |
| patterns over-reporting | 5 | **1** |
| published rows at the base | 30 | **13** |

**8 of 9 exact, 0 missed, 1 wasted.** In 010's own units that is 11 units moved
across 45 decisions against 010's 10 — one extra wasted rebuild, on the struct
reordering, where `name.c` is pulled in by a word in a canonical type spelling.
That is the over-approximation this scheme documents and the direction it is
allowed to be wrong in.

Published rows falling from 30 to 13 is the use-set doing its job: each unit now
cites what it names rather than everything the headers publish.

**What this does not establish is that the scheme matches 010.** 010's figure is
2 wasted of 290 over two fixtures; this is one fixture of 45 decisions. The
comparison above is like-for-like on the nine patterns and nothing more.

### The first version missed four patterns, and one cause explains all four

It rendered signatures only - kind, canonical type, fields, parameters,
underlying type - and missed **04, 05, 08 and 09**: an inline body changing, an
inline body changing its result, a macro's value changing, and a `.c` file's own
body changing.

One cause. `interface.rs` renders a declaration's **entire subtree**, and a
signature is not a subtree. An inline function in a header publishes its body,
because the body is inlined into every caller; a macro is not a declaration at
all, but its value lands in the expanded body of whoever uses it.

The fix that makes 08 work is `clang_Cursor_Evaluate`: the literal in the
expanded body evaluates to the new value, where the source token would still
spell the macro's name. Tokenising the extent would have missed it.

### Two things the cursor API gives for free

**Half of `OMIT` cannot leak in.** Five of its ten keys - `isUsed`,
`isReferenced`, `needsImplicit`, `needsOverloadResolution` and the ids - exist
to strip per-unit contamination that made a header's published surface depend on
which `.c` file read it. **The cursor API does not expose those flags at all**,
and a cursor carries no addresses. The class of defect that
`published_consistently` was written to catch is absent by construction rather
than by a list of things we thought of.

**And position appeared not to leak** - a conclusion that was wrong, and is
corrected in the libuv section below: patterns 01 and 02 passed while an
anonymous member's type spelling carried its own path and line number. What
follows was the reasoning at the time, and it was the real risk in rendering
whole
subtrees: patterns 01 and 02 - a comment added, a header reordered - come out
**exact**, so nothing in the rendering depends on where a declaration sits.

## On a real tree: two defects the Collection could not see

Eight of nine patterns exact is not enough, and this project knows exactly why.
010 concluded "interface extraction works for C" with 2 wasted of 290 and
**zero** missed changes; pointed at libuv it hit **four defects, two of them
silent wrong answers**. The Collection has **0 anonymous declarations**, so
nothing in it could have caught them. A second scheme validated only there has
the first one's blind spot.

`libuv.sh` points it at libuv's unix units and asks the three questions a real
tree can answer. It found two defects in one run.

### 1. Redeclarations were not folded — 70 names of 679 "disagreed"

The consistency gate — `published_consistently`, the gate that caught two of
010's four — failed at **70 of 679 published names rendering more than one
way.** Diagnosed rather than guessed:

```
  uv_write_s rendering 1: (StructDecl uv_write_s (FieldDecl data:void *) ...)
  uv_write_s rendering 2: (StructDecl uv_write_s)
  rendering 1: 43 units      rendering 2: 43 units
  rows per unit for this name: 2
```

**Every unit produced both.** Not a disagreement between units — a forward
declaration `struct uv_write_s;` and its later full definition, two
declarations of one name, which libuv's headers are full of and the Collection
has none of.

`interface.rs` says it plainly: *"A name can be declared more than once in a
header. Fold the redeclarations together rather than letting the last one
win."* The scheme emitted a row per cursor. Folding in document order is what
makes a surface a property of the header.

### 2. Anonymous type spellings carried a source path and line number

The same rendering held this:

```
  (UnionDecl union (anonymous at /tmp/librarian-026c/libuv/include/uv.h:1523:3))
```

**A path and a line number inside a key.** It would depend on where the tree
sits on disk, and it would **move when a header is reordered** — the precise
opposite of what this project keys on, and 017's fourth defect verbatim:
`unused_` inside `uv_cond_t` spelled
`struct uv_cond_t::(unnamed at …win.h:251:3)`. 017 fixed it by stripping the
position and keeping the tag word and enclosing type; the same treatment here.

**Patterns 01 and 02 — a comment added, a header reordered — passed exact with
this defect live**, because the medium fixture has no anonymous members. That is
the whole argument for a real tree in one sentence.

### After both fixes

| | |
| --- | --- |
| units keyed | **44 of 62** |
| would not parse | 18 — other platforms' units, needing flags only libuv's build has |
| distinct published names | **679** |
| names rendering more than one way | **0** |
| the nine patterns, re-run | unchanged: 8 of 9 exact, 0 missed |

The gate passes, and the patterns did not regress — which had to be checked,
because both fixes changed the rendering.

### `publish_names` ported, and the hole closed

| | before | after |
| --- | --- | --- |
| declarations with no citable name | **29** | **0** |
| distinct published names | 679 | **963** |
| names rendering more than one way | 0 | **0** |
| units keyed | 44 of 62 | **44 of 62** |
| the nine patterns | 8 of 9 exact | **unchanged** |

The four rules, as `interface.rs` has them:

- a declaration's **own** name;
- for a tag with no name of its own, **the typedef that owns it** — taken from
  `clang_getTypeDeclaration` on the typedef's underlying type, which is the
  compiler stating the relation. Pairing them by position would be a parser of
  our own, which is principle 4's mistake;
- for an enum, **every enumerator**, because nothing refers to an enum by its
  tag: a unit writes `UV_HANDLE_CLOSING` and the enum's own name appears nowhere
  in it. 017 found that as a shipped silent failure;
- empty means **refuse**, not "quietly excluded".

Published names rising 679 → 963 is those rules working: enums now publish under
each constant, and anonymous tags under the typedef that names them.

### The port defect libuv found, and it was mine

Adding the rules made **5 units refuse** with
`an unnamed StaticAssert publishes no name a unit could cite`. The chain, traced
rather than guessed: `src/uv-common.h` includes `<assert.h>`, glibc defines
`static_assert`, so libuv's

```c
#if defined(static_assert) && !defined(__TINYC__)
#define STATIC_ASSERT(expr) static_assert(expr, #expr)
#else
#define STATIC_ASSERT(expr) void uv__static_assertNN(int ...)   /* NAMED */
#endif
```

takes the C11 branch and `STATIC_ASSERT(sizeof(uv_barrier_t) == ...)` in
`src/thread-common.c:31` becomes a bare, unnamed `_Static_assert`.

**`interface.rs` never refuses that, and the reason is the defect:**

```rust
if full == self.source {
    self.own_stream.push_str(&canonical(decl)?);   // no name required
    continue;
}
```

**The unit's own declarations never go through `publish_names`.** A declaration
in the `.c` file is published to nobody — it is hashed wholesale into the unit's
own identity — so there is nothing for a dependent to cite and nothing to be
excluded from. Only **header** declarations have to be nameable. This port
applied the requirement to everything.

Worth recording about the original scheme too: because it never asks,
**a `_Static_assert` in a `.c` file is never refused by it** — and all of
libuv's are in `.c` files. One in a *header* would be, and that path remains
unexercised on the construction `publish_names`' own documentation names first.

### Precision against object bytes: parity within one rebuild of 290

Every comparison above was against 010's **published table** - a comparison with
a conclusion rather than with the ground truth under it. 010's figure is
measured by compiling every unit and comparing **object bytes**, because a
rebuild is needed exactly when the object comes out different, and that is a
fact about the compiler rather than about anyone's reasoning.

`precision.sh` measures the same way, over the same two fixtures and the same
patterns - 9 x 5 + 5 x 49 = **290 decisions**, 010's 290 exactly:

| | moved | wasted | WRONG |
| --- | --- | --- | --- |
| **026d, libclang** | **31** | **3** | **0** |
| 010, the JSON scheme | 30 | 2 | 0 |

**Parity within one wasted rebuild of 290, and zero missed changes.**

And the split matters more than the total. The **large fixture - 245 of the 290
decisions - is exact on all five patterns**: truth and moved identical, 0
wasted. The whole difference is **one unit, `name.c`, on the medium struct
reordering**, where a word in a canonical type spelling pulls it into the
use-set. That is the over-approximation this scheme documents, and the direction
it is allowed to be wrong in.

It runs its own determinism control first, because object bytes are ground truth
only if the same input gives the same object -
[023](../023-linux-determinism/RESULT.md) established that on this platform and
this re-checks it in the same run rather than citing it.

**Nothing in `src/` is touched.** The key here is a hash of the rendering,
computed in the harness, so the number can exist without deciding whether this
scheme ships beside the JSON one or replaces it - which is an architecture
decision with a catalogue-invalidation cost attached.

### What this leaves open

`interface.rs` **refuses** a declaration it cannot name, because one nobody can
cite is one nobody can be excluded from — a silent wrong answer waiting. This
scheme **counts** them: 29 across the units that keyed, against the 26 the JSON
walk found on libuv's Windows units.

Counting was deliberate for a spike and is not acceptable in a scheme. The fix
is not to refuse, which is where the JSON walk started before it refused the
whole library: it is `publish_names` — publishing each declaration under **every
name a unit could write to reach it**, its own, the typedef's if it has none,
and each of its enumerators'. Those are the four rules 010 and 017 found defects
in, and **none of them is ported.** That is the next piece, and until it is done
those 29 declarations are excluded from every key silently.

## What this does not show

- **A key.** `publish.c` emits a rendering, not an identity: nothing is hashed,
  no fingerprint is computed, no catalogue is touched. 010's 2-wasted-of-290 is
  measured over two fixtures and 290 decisions; this is 45 decisions on one.
- **The 49-unit fixture**, which is where 010's figure mostly comes from.
- **A key.** Still nothing hashed. The scheme produces renderings and a
  use-set; an identity, a fingerprint and a catalogue are all untouched.
- **Precision on libuv.** The consistency gate is a correctness check, not a
  precision measurement: nothing here compares object bytes on this tree the
  way 010 does on the Collection.
- **libuv's Windows units.** These are its unix units; the 37 a Windows build
  compiles are a different list, and the four defects 017 found were found
  there.
- **The anonymous-declaration rules.** 010 and 017 found four defects in
  `publish_names` - a typedef'd tag, an enum reached by its constants - and this
  fixture has **0** anonymous declarations, so none of those rules is exercised
  here. libuv had 26 declarations of that shape and refused the whole library
  over the first one.
- **The 49-unit fixture, C++, or real history.**
- **A plugin.** Strictly cheaper than this, because it shares the compile's
  parse. Still blocked, now on a narrower thing than before: an LLVM built with
  `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS`, which on Linux is an ordinary cmake build
  of hours and tens of GB rather than the ABI dead end it was on Windows.
- **In-process amortisation — now measured, and it is small.** Each invocation
  maps a 125 MB `libclang.so`. Measured as the difference between an empty
  `main` linked against libclang and one not — because the linker maps it
  *before* `main`, so no timer inside the process can see it — that costs
  **4 ms**, over 40 alternating runs each.

  Against the median unit's 61–120 ms compile that is **3 to 7 percentage
  points**, so the 46–91% band (median 70%) becomes roughly **39–88% (median
  66%)**. **It still straddles the 77.1% bar.** The amortisation is real and it
  does not change the verdict on a typical unit; the parse and the walk it
  leaves behind are the bulk of the figure.

  **And it corrects an inference made above.** The 138 ms cold against 50 ms
  warm was read as the cost of mapping the library. It is not — mapping costs
  4 ms, and that gap was the page cache warming pages already mapped. Two
  effects, and only the smaller one is what a batch removes.

  What it is still **not**: a measurement of a batch. Nothing runs many units in
  one process; this is the size of the term a batch would remove.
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
