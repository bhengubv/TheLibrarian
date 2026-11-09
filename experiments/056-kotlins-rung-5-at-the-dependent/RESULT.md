# 056 — Kotlin's rung 5, and the column that was never measured

> **Rung 5 is earned, and nothing was built to earn it.** The route 046 wrote
> was already right; what was wrong was the scoring. Against the dependent,
> `jvm-abi-gen` is **0 missed and 0 wasted of 5** and the text scanner is **1
> missed and 1 wasted**. That is not a tie, and the one the scanner misses is
> the half that cannot be traded away.
>
> 046 withheld the rung because the route moved on a variant called "a comment
> no interface should carry". **That name was an assertion.** A comment above a
> public `inline` function shifts its line numbers, the ABI keeps them, and —
> measured here — the dependent's own class file changes too: Kotlin writes a
> `SourceDebugExtension` recording which line of `lib.kt` the inlined body came
> from. `11#2,2:10` becomes `13#2,2:10`. Two bytes in the library's ABI, two
> bytes in the dependent.
>
> 051 and 052 had already established that soundness can only be checked at
> the dependent. The discipline was applied to the **missed** column in both
> and never to the **wasted** column, where a route gets punished for being
> right.

## The table, scored against the dependent

```
  variant what changed                       dependent  route      scanner
  ----    ------------                       ---------  -----      -------
  a0      baseline                           same       same       same
  a1      a comment ABOVE the inline fn      CHANGED    CHANGED    same
  a2      a comment at the END of the file   same       same       same
  a3      a PUBLIC non-inline body           same       same       CHANGED
  a4      a PRIVATE body                     same       same       same
  a5      the INLINE body's statement        CHANGED    CHANGED    CHANGED

  scored against the dependent, over 5 variants
  route      0 missed, 0 wasted
  scanner    1 missed, 1 wasted
```

The third column is the authority and it is not an opinion: the library is
compiled for real, the dependent is compiled against it, and its class file is
digested. If those bytes differ, a rebuild was owed — whatever any surface
says. The route and the scanner are then scored against what the dependent
did, rather than against what the variant was called.

**a2 is the row that makes the award precise rather than lucky.** The same
comment, at the end of the file, where it shifts nothing: the ABI holds, the
dependent holds. The route is not moving on comments, it is moving on line
numbers, and it moves on them only when they are the line numbers of a body
that travels.

**a1 is 046's "waste", and it is a change.** The scanner holds there, so for
the one case the route was being penalised for, the scanner **misses**. A
missed change leaves a dependent holding bytes a rebuild would not have
produced. A wasted rebuild is only money. They do not cancel.

## Why the comment reaches the dependent

```
the library's own ABI class file, a1 against a0
  a0     1128 bytes  e7b7b9e6e712
  a1     1128 bytes  898fa1be4f57
  bytes differing: 2
  -        line 11: 8
  -        line 12: 21
  +        line 13: 8
  +        line 14: 21
```

Exactly one `LineNumberTable` in the whole ABI class file, and it belongs to
`twice`. Non-inline bodies are stripped, so they have no lines to keep —
which is the plugin doing precisely what it is for.

```
the dependent, a1 against a0
  -  11#2,2:10
  +  13#2,2:10
```

That is the `SMAP` inside the dependent's `SourceDebugExtension`: *the two
lines starting at line 11 of file #2 (`lib.kt`) land at line 10 of mine.* Move
the inline function down two lines and the dependent records 13. A debugger
stepping into the inlined call reads this; with a stale copy it lands on the
wrong line of the wrong function.

**Both ends move for the same reason, and that is what makes the route right
rather than coincidentally right.**

## What the difference is, stated plainly

It is debug metadata. The dependent's **behaviour** is identical across a1:
the bytecode is the same instructions, and only the source mapping moved. A
project that defined its published surface as "everything except debug
information" would score a1 the other way, call the route's move waste, and
leave rung 5 unearned.

This project does not define it that way, and the reason is in principle 7:
identity is a claim that the artifact on the shelf **is** what a rebuild would
produce. It is not a claim that the program behaves the same. Two bytes of
SMAP is a difference between the shelf and a rebuild, so "recognised" would be
false. The route that says CHANGED is the one telling the truth.

That is the whole judgment in this experiment, and it is the user's to
overturn, not mine to hide.

## The two controls

**The ground truth is measuring the right thing.** Gradle compiles a dependent
against the ABI jar, not against the full classes. If those two disagreed, a
dependent compiled against full classes would be the wrong authority:

```
  a0   full 63ca99501353 abi 63ca99501353 agree
  a1   full fb5ad3edaadb abi fb5ad3edaadb agree
  a2   full 63ca99501353 abi 63ca99501353 agree
  a3   full 63ca99501353 abi 63ca99501353 agree
  a4   full 63ca99501353 abi 63ca99501353 agree
  a5   full dc5c21540a0e abi dc5c21540a0e agree
```

Six of six agree. The ABI carries inline bodies, so the inliner has what it
needs either way.

**A second dependent that never inlines anything.** It calls `add` and nothing
else, and it holds across all six variants:

```
  a0 .. a5   835b194c2dbc   same
```

So for *that* dependent the route's moves on a1 and a5 are both coarse, and so
are the scanner's on a3 and a5 — two each. **That is the unit grain, not the
route.** A surface is published per unit, and every route in this project
answers for the whole unit: a C translation unit, a Go package, a Rust crate.
The soundness question is "would **any** dependent's bytes differ", which is
why the inlining dependent is the authority. The non-inlining one is measured
and deliberately kept out of the tally, because folding it in would score
every route in the range worse by the same amount and decide nothing.

## 046's reading, and what it got right

Almost everything. The route is 046's, unchanged, and the mechanism was
identified there in one sentence: *"its waste is a COMMENT, because the ABI
keeps line numbers so a debugger can follow inlined code."* The line numbers
were correct, the debugger was correct, and the conclusion drawn from them was
that this is waste.

What was missing is one compile. **The harness had no dependent in it** — it
compared a route against a scanner, with the correct answer supplied by the
variant's name. For `v4 a new public declaration` a name is enough. For a
comment it is not, and 046's own Kotlin section is where the project first
wrote down that an `inline` function's body is part of its contract.

Nothing in the product changes. `src/declared.rs`'s `KOTLIN` is the same
route with the same rules string, and no digest in 046 moves: the control
re-ran 046's whole table first and reproduced `da093af7b67e`,
`4eccd9cbbb68`, `9d78e738c5bc` and the rest exactly.

## The same thing happens in Go, and it corrects 046's other column

Fixing 046's harness made it print rows nobody had read. Its Go arm still
passed ONE tool after `--`, so once
[052](../052-go-export-data/RESULT.md) replaced `go doc -all` with the
compiler's export data that arm **refused**, and the refusal sat in the tree.
With two tools passed, Go's export data moves on a comment, on a private body,
and on a public body — three rows where `go doc` held and 046 counted the holds
as wins.

Two of those are 052's finding and were already known correct: `Add` is small
enough to inline, so its body and `helper`'s travel into the dependent. The
comment is Kotlin's `a1` in another language, and it was open. `go-comment.sh`
closes it:

```
what the compiler produced for the DEPENDENT, a comment in the library
  - 0x0001 00001 (example.com/probe/pkg/lib.go:4) ADDQ BX, AX
  + 0x0001 00001 (example.com/probe/pkg/lib.go:6) ADDQ BX, AX
  - 0x0010  ... be/pkg.Add...."a      01 03
  + 0x0010  ... be/pkg.Add...."a      01 05
  - 0x0010  ... be/pkg.helper...      01 07
  + 0x0010  ... be/pkg.helper...      01 09
```

The instruction's line attribution moves from `lib.go:4` to `lib.go:6`, and so
do the line numbers inside the dependent's own **inline tree** — the table that
tells a debugger and a profiler which source line each inlined instruction came
from, for `pkg.Add` and for the private `pkg.helper` it calls. Go's route
moving on a comment is correct.

A Go archive could not have answered this, which is why the measurement reads
the compiler's `-S` listing instead: an archive carries a build id that hashes
its dependencies, so it differs whenever the library differs, for any reason at
all.

**So 046's Go column was wrong in both directions.** `go doc -all` missed
inlined bodies, which 051 and 052 measured and which cost it the route; and the
row 046 counted as its win over the scanner — a public function's body
rewritten — is a change that reaches a Go dependent, so the scanner was right
there and `go doc` was missing that too. Go's rung 5 is unaffected: it rests on
052, whose variants were scored at the dependent.

### 052 held on a comment, and both measurements are right

052's table says the export data **held** on `v1 a doc comment`, which read
against the row above looks like a contradiction in my own work. It is not,
and the difference is the whole rule:

- **052's v1 rewords** a one-line doc comment for another one-line doc
  comment. The line count does not change, nothing below it moves, and the
  export data holds. The dependent holds too, so `go doc -all` moving there —
  it prints doc comments — is genuine waste, and 052's score stands.
- **046's v1 and this experiment's a1 insert** a comment. Everything below
  shifts, and the shift is what travels.

So, stated once: **a comment's TEXT never reaches a dependent. A comment's
LINE COUNT does, when it sits above a body that travels.** Rewording is free;
inserting and deleting are not. `a2` is the Kotlin half of the same sentence —
the same comment at the end of the file, moving nothing.

### The class, stated once

[051](../051-the-inlining-class/RESULT.md) named the class as *a fact the
compiler copies across the unit boundary*. Two languages now say that the
fact includes **where the copied body was**:

| language | what the dependent records | measured |
| --- | --- | --- |
| Kotlin | `SourceDebugExtension`, an SMAP line mapping | **yes**, here |
| Go | the inline tree's line numbers, and line attribution | **yes**, here |
| Swift | a `.swiftinterface` is regenerated source and carries no original line numbers | **no** |
| Rust | the scanner carries a public item's whole extent, so it cannot miss one | n/a |

Swift is the one worth looking at: its interface carries `@inlinable` bodies
but not the lines they came from, so a comment edit is invisible to the route
and the dependent's debug mapping may well move. Unmeasured, and named.

## What this does not show

- **One file, one unit, one dependent shape.** The library is a single file
  and the unit is a source set of one. CircleAI's Kotlin source set is 322
  files, where the scanner answers per file and the route per unit, and
  nothing here measures what that difference does.
- **No cost measurement.** Nothing is priced. Rung 7 is 048's, separately: 1
  avoided of 49 on CircleAI's `kotlin/`, through this same ABI route, so that
  evidence is current and did not need re-running.
- **Five variants.** They reach a comment above and below, a public
  non-inline body, a private body and an inline body. They do not reach
  `sealed` classes, `@JvmInline` value classes, default arguments, `const
  val` (051's constant class — Kotlin was measured there and moved), internal
  visibility, or anything across a **module** boundary rather than a file one.
- **Two languages, not ten.** Kotlin and Go are measured at the dependent.
  Swift is named and unmeasured; C, C++, C#, Java, ArkTS and Python are not
  examined at all here, and Python cannot have the defect because nothing
  folds.
- **Go's row is read from the compiler's `-S` listing**, not from an
  artifact. The listing is what the compiler says it produced; the archive it
  wrote was not compared, because a Go archive's build id hashes its
  dependencies and would differ for any library change whatever.
- **The non-inlining dependent was measured, not modelled.** Two wasted
  rebuilds each is what this fixture gives; a unit with many inline functions
  and many narrow dependents would be worse for both routes.

## Run it

```bash
bash experiments/056-kotlins-rung-5-at-the-dependent/run.sh
```

Needs the built binary, Android Studio's bundled Kotlin compiler and JBR.
`WORK=<dir>` to run two at once; `KDIR`, `JAVA` and `JAVAP` point it at
another toolchain. It writes nothing outside `WORK`.

Go's row, which is the same question in another language:

```bash
bash experiments/056-kotlins-rung-5-at-the-dependent/go-comment.sh
```

The control, which must reproduce 046's published **Kotlin** digests before
this table is worth reading — its Go column moved, because 046's Go invocation
was stale and is fixed in the same commit:

```bash
bash experiments/046-kotlin-abi-and-rust-metadata/through-the-product.sh
```
