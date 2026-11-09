# 046 — the last two routes: one found, one rejected

> **Corrected on 2026-11-09: Kotlin's rung 5 is earned, and this experiment's
> route is why.** Everything below about `jvm-abi-gen` stands; what was wrong
> is the scoring in the last table. The variant called "a comment no interface
> should carry" IS carried: a comment above a public `inline` function shifts
> its line numbers, and the dependent's own `SourceDebugExtension` records
> which line of `lib.kt` the inlined body came from, so the dependent's class
> file changes too.
> [056](../056-kotlins-rung-5-at-the-dependent/RESULT.md) measured it by
> compiling a dependent, which this harness never did. Against the dependent
> the route is **0 missed and 0 wasted of 5** and the scanner is **1 missed
> and 1 wasted**. Every KOTLIN digest below reproduces exactly; only the
> verdict on `v1` moves.
>
> **The Go column moved, and not because Go changed.** This harness passed one
> tool after `--`, so once [052](../052-go-export-data/RESULT.md) replaced
> `go doc -all` with the compiler's export data, its Go arm refused — and the
> refusal sat here unread. Fixed in the same commit as 056. Through the real
> route Go moves on `v1`, on `v2` and on the public-body row, and 056 measured
> the comment reaching a Go dependent too: the inline tree's line numbers for
> `pkg.Add` and `pkg.helper` move with it. So the row this experiment counted
> as `go doc`'s win over the scanner was a change `go doc` MISSED. Go's rung 5
> is unaffected, because it rests on 052's variants, scored at the dependent.

**Kotlin and Rust were the only two languages left with no route better than
the text scanner.** Kotlin now has one. Rust does not, and the reason is worth
more than the route would have been.

Both were measured the same way, with the same four questions, before a line of
either route was written. The fourth question is the one that decides it in
both languages, and it is not the obvious one.

## Kotlin: its own ABI generator, and the route `javap` could not give it

```
  same bytes, twice            1aeaa6c8a267 / 1aeaa6c8a267
  determinism                 PASS

  variant                      surface        verdict
  v1-private-body              1aeaa6c8a267   same
  v2-public                    8af5b8f866e1   CHANGED
  v3-inline-body               2ddd0ec78c20   CHANGED
```

| question | wanted | got |
| --- | --- | --- |
| the same bytes twice | same | **same** |
| a private body rewritten | same | **same** |
| a public signature changed | CHANGED | **CHANGED** |
| an `inline` body rewritten | CHANGED | **CHANGED** |

**The route this replaces was unsound, and I proposed it.** Kotlin compiles to
JVM class files, so the obvious move was [045](../045-declared-interfaces/RESULT.md)'s
Java route unchanged — `javac` becomes `kotlinc`, `javap -public` prints the
signatures. It was listed as the cheapest item left on the whole ladder.

It is wrong, and wrong in the direction that loses changes. Kotlin's surface is
not only its Java-visible signatures: an `inline` function's **body** is part
of its contract, because every caller inlines it. `javap -public` prints no
bodies. So rewriting an inline function would have left the surface unmoved and
the dependents unrebuilt — a missed change, which is the one failure this
project cannot have. `v3-inline-body` is in the harness for exactly that, and
it is the row that would have caught it.

`jvm-abi-gen.jar` ships inside the Kotlin distribution and is the plugin Gradle
itself uses for ABI-based incremental compilation. It strips non-inline bodies
and **keeps inline ones**, which is precisely the distinction that matters.
ABI class files came out at 383 and 631 bytes against the full compiler's 746
and 1141.

### Two dead ends on the way, both of which looked like results

**`-Xmetadata-only` is gone.** kotlinc 2.3.10 warns `flag is not supported by
this version of the compiler` and then compiles normally. The warning is easy
to read past; the `.class` files it emitted are not.

**`-Xmetadata-klib` is accepted and does nothing here.** No warning, exit 0,
and it wrote ordinary JVM class files with bodies in them. It needs the
metadata compiler, and this distribution ships no `kotlinc-metadata` script —
`bin/` holds `kotlinc`, `kotlinc-js` and `kotlinc-jvm` and nothing else. **An
exit code of 0 said nothing. Looking at the bytes said everything**, and this
is the same lesson as 003's false PASS in a new costume: the question is never
"did it succeed", it is "what did it produce".

### The batch wrapper cannot pass a plugin option

```
'C:\Program' is not recognized as an internal or external command
```

That is not a path problem. `kotlinc.bat` re-splits any argument holding
whitespace, `=`, `;` or `,` — the compiler's own help says so at the bottom —
and `-P plugin:org.jetbrains.kotlin.jvm.abi:outputDir=<dir>` holds two of them.
The route goes through the compiler's Java entry point instead:

```
-- java -cp .../kotlin-compiler.jar \
     org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
     -kotlin-home .../kotlinc -Xplugin=.../jvm-abi-gen.jar
```

The plugin jar is part of the toolchain, so it is declared after `--` with the
compiler and lands in the key — the same arrangement as `node tsc.js` and
`javap`.

## Rust: `--emit=metadata` is safe, deterministic, and cruder than the scanner

```
  same bytes, twice            9343767a19a7 / 9343767a19a7
  determinism                 PASS

  variant                      surface        verdict
  v1-private-body              a70636758928   CHANGED
  v2-public                    31fae1ccf405   CHANGED
  v3-inline-body               97f8eb6f8276   CHANGED
  v4-generic-body              2f59628e31b6   CHANGED
```

| question | wanted | got |
| --- | --- | --- |
| the same bytes twice | same | **same** |
| a private body rewritten | same | **CHANGED** |
| a public signature changed | CHANGED | CHANGED |
| an `#[inline]` body rewritten | CHANGED | CHANGED |
| a generic body rewritten | CHANGED | CHANGED |

Four of four CHANGED. It never misses a change, so it is sound — and it says
"changed" to everything, so it is **worth nothing**. A route that answers
CHANGED unconditionally is the timestamp rule with extra steps.

**Rung 5 says "a route better than the scanner", and this one is worse.** The
text scanner keys a Rust file on its published declarations with the bodies
folded into a remainder, so a private function's body does not move its
published surface. `.rmeta` does. On the one decision the whole project exists
to get right — a private edit must not reach dependents — the scanner is
right and the compiler's own artifact is wrong.

### Why, and why normalisation cannot rescue it

`v1-private-body.rmeta` is **2583 bytes, exactly as the baseline is**, with
different content. Nothing was added; something was recomputed. A `.rmeta`
carries the crate's own stable hash, which is taken over the whole crate
including its private items, because that is what the file is FOR: it
identifies a crate to the compiler that links against it. It is a crate
identity, not a crate surface, and those are different things that happen to
live in the same file.

[044](../044-swift-interface-in-the-product/RESULT.md)'s answer to a moving
artifact was to lift the provenance out before hashing, and that worked because
a `.swiftinterface` is text with the compiler's version on a named line. A
`.rmeta` is an unstable binary format with no published layout. There is
nothing to lift and no safe way to find it.

## What is left for Rust

Nothing on this machine. `rustc 1.99.1` is the only toolchain installed, it is
stable, and `rustdoc --help` offers `--output-format [html]` — the JSON output
that WOULD be a real surface is nightly-gated. Reaching it means installing a
nightly toolchain, which is a download rather than a measurement, and it is not
mine to start.

So Rust stays at **5 of 7**: it has the crate as its unit now, and no route
better than the scanner. That is a true reading rather than a gap I papered
over with a route that would have reported everything as changed.

## Through the product, against the scanner

Driving a compiler by hand proves a tool exists. Rung 5 asks something else:
**is the route better than the text scanner already in the tree.** So the same
three routes were run again through `librarian interface`, with
`librarian surface` in the next column.

```
go
  variant          interface      verdict   scanner        verdict
  v0               ad4f3022b13e   same      af10f8240c29   same
  v1               ad4f3022b13e   same      af10f8240c29   same
  v2               ad4f3022b13e   same      af10f8240c29   same
  v3               ad4f3022b13e   same      af10f8240c29   same
  v4               4d7760a746da   CHANGED   a11abf440923   CHANGED

python
  v0               ddb0a7d67830   same      c93c4f49c558   same
  v1               ddb0a7d67830   same      c93c4f49c558   same
  v2               ddb0a7d67830   same      c93c4f49c558   same
  v3               ddb0a7d67830   same      c93c4f49c558   same
  v4               8d502b137ff6   CHANGED   9ab055e2e700   CHANGED

kotlin
  v0               da093af7b67e   same      556091c75a48   same
  v1               4eccd9cbbb68   CHANGED   556091c75a48   same
  v2               da093af7b67e   same      556091c75a48   same
  v3               da093af7b67e   same      556091c75a48   same
  v4               9d78e738c5bc   CHANGED   86f5e4bed2d7   CHANGED
  v5               34fe4d17fb0c   CHANGED   29f80c9359dc   CHANGED
```

`v1` a comment, `v2` a private body, `v3` a new private declaration, `v4` a new
public one, `v5` an inline body. Only `v4` — and for Kotlin `v5` — is a change
a dependent can see.

### The row that settles it, and none of v0..v5 reached it

Every variant above leaves the scanner looking as good as the route or better.
That is because none of them touches the case the comparison turns on: **a
public function whose body changes and whose signature does not.** A caller
cannot see inside it, so "same" is the only answer worth having.

```
a PUBLIC function's body rewritten, signature untouched
  language   interface      scanner        iface     scanner
  go         ad4f3022b13e   152561bbf5ab   same      CHANGED
  python     ddb0a7d67830   c16bcde0cc8e   same      CHANGED
  kotlin     354cb649f1b1   e841826f66ea   same      CHANGED
```

All three routes hold. The scanner moves on all three, because its published
surface carries a public declaration's whole extent — body included. That is
sound and it is crude, and it is the thing asking the toolchain buys.

| | wasted rebuilds, route | wasted, scanner |
| --- | --- | --- |
| **go** | **0 of 4** | 1 of 4 |
| **python** | **0 of 4** | 1 of 4 |
| **kotlin** | ~~1 of 5~~ **0 of 5** | 1 of 5, and **1 missed** |

The `go` row is `go doc -all`, the route 052 retired. Read today it is **0
wasted and 2 missed**: the public-body row above is a change a Go dependent
sees, because `Add` is small enough to inline.

```
asking twice about an unchanged unit:
  go       RECOGNISED
  python   RECOGNISED
  kotlin   RECOGNISED
```

**So rung 5 is earned for Go and Python, and — as this read it — NOT for
Kotlin.** Kotlin's route is sound: `v6`/`v7` below prove it sees an inline body
change. It appeared to waste one rebuild of five, exactly as the scanner does.
Its apparent waste is a **comment**, because the ABI keeps line numbers so a
debugger can follow inlined code; the scanner's is a public body. A tie is not
better, and the rung says better.

**That reading was wrong, and the mechanism named in the sentence above is the
reason.** The line numbers the ABI keeps are the line numbers a dependent
records in its own `SourceDebugExtension`, so the comment reaches the
dependent and `v1` is a change rather than waste.
[056](../056-kotlins-rung-5-at-the-dependent/RESULT.md) compiled the dependent
and scored both routes against it: the route is 0 missed and 0 wasted of 5,
the scanner is 1 missed and 1 wasted, and Kotlin is 7 of 7. The defect was in
this harness, which has no dependent in it — the correct answer for each
variant was supplied by the variant's NAME. For `v4 a new public declaration`
a name is enough. For a comment it is not.

### The two Kotlin controls

```
an inline function with a BLOCK body, one statement changed
  v6               5bafd740e48f   4e67a0332618
  v7               1ed2c0907b51   40cd2a390ecb
  verdict          CHANGED        CHANGED

a PRIVATE function with a block body, one statement changed
  v8               354cb649f1b1   25b82b3feec5
  v9               354cb649f1b1   25b82b3feec5
  verdict          same           same
```

`v5` moved both, but only because an expression-bodied function keeps its body
on the declaration line — an accident of formatting. `v6`/`v7` use a block
body and still move both, which is the honest version of that row. `v8`/`v9`
are the control: a private block body moves neither, so the scanner is not
simply hashing every line.

## Three defects in this harness, all mine

**A package source is a DIRECTORY, and hashing one is a refusal.** Go's unit is
a package, so its source argument is a directory — and `fingerprint` and `key`
both read the source's bytes. Reading a directory on Windows is
`Access is denied (os error 5)`, which arrived as five identical refusals that
read like the route being broken. `source_files` now expands a directory into
the files in it, one level deep, because a subdirectory is a different package.

**`py-surface.py` printed the file's path.** One line, `# <path>`, at the top
of every artifact — so the same module at two paths had two surfaces, and all
four invisible variants came back CHANGED. That is exactly the provenance
[044](../044-swift-interface-in-the-product/RESULT.md) lifted out of Swift's
interface header, reappearing in a file written by hand with the lesson already
in the repository. The path is not printed now.

**A heredoc ate the backslashes in a patch script, for the fourth time in this
repository.** Written down in 045's defects, and done again.

## Run them

```bash
bash experiments/046-kotlin-abi-and-rust-metadata/kotlin-abi.sh
```

```bash
bash experiments/046-kotlin-abi-and-rust-metadata/rust-metadata.sh
```

`WORK=<dir>` to run two at once. The Rust harness compiles every variant from
the **same source path to the same output name**, which is
[043](../043-determinism-six-languages/RESULT.md)'s control discipline: rustc
writes both into what it produces, so a harness that varied either would
report differences that are about the harness.

## What this does not show

- **The fixtures are one file each and live in the harness, not the
  Collection.** They are probes about a TOOL rather than variants of a
  program, and the Collection is frozen. They reach a private body, a public
  signature, an `inline` body and a generic body; they do not reach traits,
  `const fn`, macros, sealed classes, or anything across a module boundary.
- **No cost number for any of them.** Everything here measures what moves,
  not what moving saved. Rung 7 is untouched for Kotlin, Go and Python as for
  everything except C, C++ and C#.
- **Go's doc-comment case was never exercised.** `go doc -all` prints doc
  comments, so editing the comment above an exported function should move the
  surface. `v1` put a free-floating comment after the package clause, which
  go doc does not print — so the route's one known over-report is still
  unmeasured, and its 0-of-4 is 0 of the four that were tried.
- **One file per unit.** Go's fixture is a package of one file and Kotlin's a
  source set of one. The units on CircleAI run to 338 and 322 files, where the
  scanner answers per file and the route answers per unit, and nothing here
  measures what that difference does.
- **`.rmeta` was tested with no optimisation flags.** `-C opt-level`, LTO
  settings and `-C metadata` all plausibly change what lands in it. None of
  that rescues the private-body row, which is a crate hash and not an
  optimisation artefact, but the claim measured is the default profile's.
