# 041 — A C++ tree with real history, replayed

**The first two runs of this experiment skipped all 100 commits, for two
different reasons, and those are the results worth having.**

```
run 1, all 100:  an unnamed FullComment      in re2/re2.h
run 2, all 100:  an unnamed UsingShadowDecl  in re2/re2.h
```

Every replay this project has published ran on libuv, which is C. Pointed at
C++ with real history, the shipped derivation route **could not key a single
unit of it** — and neither cause was a change, a cost or a precision problem.
Both were *shapes* the walk had never been shown.

**The third thing that went wrong was the method, and it is the one worth
keeping.** Run 2 cost a full replay to discover one node kind, because the
walk refuses on the first unnameable declaration and a replay only ever shows
the first. So before run 3, [`shapes.py`](shapes.py) did what the walk does —
descend the transparent scopes, apply the same skip rules, ask each top-level
node for a citable name — over all 23 units at once, and printed every kind
that had none. That is how a third run was the last one rather than the third
of five.

| | |
| --- | --- |
| before the two rules | `UsingShadowDecl`, **22 occurrences**, all in `re2/re2.h` |
| after them | **none — every unit would key** |

## What was wrong, the first time

`interface.rs` walks the top level of clang's AST dump and treats each node as
a declaration. Clang writes a documentation comment into the dump as a
`FullComment` tree. Most of them hang off the declaration they document; **one
that documents nothing is a top-level node of its own** — and `re2/re2.h` opens
with a 60-line usage comment.

The walk met it, asked `publish_names` what a unit could cite it by, got
nothing, and refused the unit. Correctly, by its own rule: a declaration no
unit can name cannot be cited, so it cannot be excluded from anybody's key
either, and that is a silent wrong answer waiting. The rule was right and the
input was not a declaration.

**A comment is not a declaration.** Skipping it is a precision gain in the safe
direction rather than a shortcut: a comment cannot change an object, so a
comment that moves no key can never be a missed change. It is matched by shape
— any kind ending in `Comment` — rather than by a table, because clang has a
dozen comment kinds and a table of them would be a list of the ones seen so
far.

**Why libuv never found it.** C headers in libuv carry plenty of comments, and
every one of them is attached to something. One unattached file-header comment
in one C++ header is all it took, and this project had never pointed the route
at a second real tree. 010's nine change patterns could not have found it
either: it is not a change, it is a shape.

Neither of the other two routes has it. Our own compiler's preprocessor
discards comments before anything sees them, and libclang's cursor API does not
expose comments as children at all — it offers
`clang_Cursor_getRawCommentText` on the declaration instead. **The defect
belongs to the JSON dump's shape, not to the scheme.**

## What was wrong the second time, and it was already written down

Run 2 got one commit further in spirit and no further in fact:

```
an unnamed UsingShadowDecl in re2/re2.h publishes no name a unit could cite
```

`using re2::LazyRE2;` is **two** declarations in clang's AST: an explicit
`UsingDecl` named `re2::LazyRE2`, and one `UsingShadowDecl` for each entity
that name reaches. The shadow carries no `name` at all:

```json
{ "kind": "UsingShadowDecl",
  "isImplicit": true,
  "target": { "kind": "CXXRecordDecl", "name": "LazyRE2" } }
```

`"isImplicit": true`. **The rule for that was already in the file**, and had
been since C++ first broke the walk in 015:

> `is_synthesised` — a declaration the compiler wrote, not the author. […]
> Applied at every depth rather than only under a class, because the flag means
> the same thing wherever it appears, and an omission list scoped to the kinds
> we happened to think of is the mistake `is_address` already records.

It was applied at every depth *inside* a rendered subtree, and nowhere in the
walk's own top-level loop — because C, where it was written, puts no implicit
declaration at a file's top level. **C++ does.** So the rule the file states and
the rule the file applies had come apart, and only a second language could show
it.

Dropping the shadows is sound for the reason `is_synthesised` already gives: a
synthesised declaration is derived from the author's own, which is in the dump
and is hashed. The `UsingDecl` beside them is explicit and named, and because
published names are the **bare** ones, a change to what the name reaches moves
the row for that name anyway.

## What the two rules cost

The walk changed twice, so `EXTRACTION_RULES` moved with it, once:

| | |
| --- | --- |
| before | `declarations-v5-typedef-tags-enum-constants-anonymous-positions-macro-locations` |
| after | `declarations-v6-…-comments-and-implicit-skipped` |

An existing catalogue is invalidated, which is the correct consequence: a
different walk is a different answer to the same question. The digest test that
exists to force exactly this decision caught both changes and would not let
either through quietly.

Both rules are matched by **shape rather than by a table** — a kind ending in
`Comment`, a node flagged `isImplicit` — because clang has a dozen comment
kinds and C++ has more implicit declarations than anybody has listed, and a
table of the ones seen so far is how this gap was created in the first place.

## The measurement, on the third run

Both gates pass and **C++ is worse than C, not better.**

| | |
| --- | --- |
| commits compared | **99** of 100 |
| unit rebuilds, the timestamp rule | **245** |
| unit rebuilds, identity | **154** |
| objects that actually moved | **79** |
| avoided | **91 — 37.1%** of the timestamp rule |
| the timestamp rule's waste | 166 of 245, **67.8%** |
| identity's waste | 75 of 154, **48.7%** |
| **wall** | 79,162 ms against **576,720 ms — 7.29x dearer** |
| **processor** | 246,508 ms against **2,177,074 ms — 8.83x dearer** |
| bookkeeping after the last object, never added in | 39,989 ms |
| subset gate | **PASS** on every commit compared |
| byte gate | **PASS — all 2037 units** served from the shelf compiled to byte-identical objects |

Plan 6 went looking for a bigger denominator and C++ was the candidate: a C++
unit parses far more header than a C unit, so a derivation that must parse pays
more — and the compile it avoids should cost more too. **The second half did not
happen.**

| | re2, this tree | libuv on Linux ([037](../037-the-replay-on-linux/RESULT.md)) |
| --- | --- | --- |
| median unit | `unicode_casefold.cc`, 13 KB | — |
| its compile | **11 ms** | — |
| its parse | 9 ms — **0.85x** of the compile | — |
| a whole derivation | `-E -P` 8 ms + AST dump 17 ms (**2 MB** of JSON) = **2.27x** | **3.87x** |
| largest unit | `unicode_groups.cc`, 123 KB, compile **33 ms** | — |
| its derivation | 111 ms, **23 MB** of JSON — **3.65x** | — |
| wall ratio over the replay | **7.29x** | 6.15x |
| avoided | **37.1%** | 71.3% |

**A derivation here is relatively cheaper than on libuv — 227% of a compile
against 387% — and the replay is dearer anyway.** Two reasons, and both are
about the tree rather than the language:

- **re2's compiles are small.** 11 ms at the median, 33 ms at the largest,
  against the 529 ms a unit that [035](../035-where-the-time-is/RESULT.md)
  measured on a real C++ tree. 23 units, none of them template-heavy. **This is
  027's trap for the sixth time**: anything that makes compiling cheaper makes
  identity's case worse, and here the tree arrived that way.
- **re2's history is mostly one-file commits.** 50 of 99 commits have nothing
  stale at all and 1-unit commits dominate the rest, so there are few dependents
  to avoid. The timestamp rule rebuilds 245 units where libuv's 100 commits
  rebuild 362, and identity has correspondingly less to win.

The bar is `D < C(1 - R/S)`, and at **227%** of a compile this fails it by three
times — on the fixture where the plan expected the denominator to be found.

### Where identity loses, in detail

| | |
| --- | --- |
| commits touching a shared header | **24 of 99** |
| of those, stale units | 192, of which identity rebuilt 102 and **36 objects actually moved** |
| of those, commits where **no object moved at all** | **13** — the derivation bought nothing, and the timestamp rule's rebuild bought nothing either |
| commits with nothing stale | **50 of 99** |
| what identity pays on them | 483 ms wall over 50 commits, 10 ms each |
| what ninja pays to decide the same thing | 160 ms wall |
| so on half the history identity | **loses, by 323 ms over the range** |

And the framing [016](../016-libuv-fan-in/RESULT.md) rested on fails here the
same way it failed on libuv: **git rewrote 180 files over 99 checkouts** in a
tree of about 146 files, against 188 the diffs name. A checkout between adjacent
commits does not move every modification time, so the "commits that touch
nothing" are close to a wash rather than the large win 016 counted on.

## The fixture, and why it is pinned to 2023

re2 is the C++ tree with real history: 1165 first-parent commits since 2010,
cmake, 23 library units, and no dependency on anything outside itself — up to
2023-05-17. On that day `49d776b` put `absl/` includes into `re2/` and
`util/`, and `552c2b8` added `find_package(absl REQUIRED)` two days later.
From there on, building re2 means building Abseil first.

So the window **ends at `b76a3ea`**, the last commit whose library needs
nothing but a C++ compiler, and runs back 100 first-parent commits to
2021-05-21. Two years of real history, 23 C++ units, **zero extra downloads**.

The alternative was a second tree: clone Abseil, build it, and make every arm
depend on it. Refused for two reasons, and the second is the one that matters.
A 70 MB download and an Abseil build per arm is a cost; **putting a second
project's headers into every number is a different measurement.**

A control proved the fixture before the harness existed: at `b76a3ea` cmake
configures with the AOSP clang as the C++ compiler, ninja builds all 23 units
and archives `libre2.a` in **3.65 s**, `-MM` prints a real rule, and
`-Xclang -ast-dump=json` prints a real translation unit.

## Why this is a wrapper and not a copy

024's rule, which 037 applied to the platform: 020's `measure.py` is the
harness, and what changes is a parameter. 037 supplied a toolchain; 041
supplies a **fixture** — the tree, the revision, the cmake target, the switch
that turns re2's tests off, and the language the driver is asked about. Both
correctness gates, the alternation, the object-byte ground truth, the no-op
floor and every printed line are the same code, so any figure that differs is a
property of the tree rather than of two harnesses drifting apart.

Six things were hard-coded to libuv and are now parameters: `FIXTURE`, `TREE`,
`TARGET` (with the cmake target directory and the archive names derived from
it), `EXTRA_CMAKE`, and `LANG_`. **Every default is libuv's**, so a run that
names no fixture reproduces 037's figure in 037's scratch directory from the
same code.

## Run it

```bash
bash experiments/041-a-cpp-tree-replayed/run.sh
```

Before changing the walk and re-running it, survey the shapes rather than
rediscovering them one run at a time:

```bash
python3 experiments/041-a-cpp-tree-replayed/shapes.py /tmp/re2-shapes
```

`DERIVE=own-parse` for 032's route — our C front end is not complete enough for
re2, so expect it to fall back and say so. `REV=<sha>` to move the window,
which the script refuses if the revision already includes `absl/`.

## What this does not show

- **That C++ cannot clear the bar.** It shows that *this* C++ tree does not,
  and why: 11 ms compiles. 035 measured a C++ tree at 529 ms a unit, and a
  derivation at 227% of an 11 ms compile is 25 ms — the question is what 227%
  of a 529 ms compile buys, and this fixture cannot answer it. **The fixture
  was chosen for history, not for dearness**, because a replay needs commits
  and 035's tree has one.
- **Anything about the own-parse or libclang routes on C++.** Only `ast-json`
  ran. Our own C front end cannot build re2 at all, and the libclang route is
  one experiment old.
- **A template-heavy case.** re2 is ordinary C++ with classes and no
  metaprogramming, which [034](../034-cpp-front-end/RESULT.md) measured as the
  *favourable* side of the C++ front-end split. The unfavourable side —
  instantiation with nothing to emit, where a parse is 99.6% of the compile —
  is not in this tree.
- **The two defects as a precision claim.** Skipping comments and implicit
  declarations stopped the walk refusing; it was never measured against a C++
  change-pattern table the way 010 measured C. The byte gate over 2037 units is
  what stands behind it, and that is a different and weaker statement than
  "nine patterns, all caught".
