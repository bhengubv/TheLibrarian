# 051 — the class of defect this project had already met once

> **Two routes could miss a change, and the project had rejected this exact
> defect before.** `javap -public` was kept away from Kotlin in
> [046](../046-kotlin-abi-and-rust-metadata/RESULT.md) because an `inline`
> function's body is part of its contract. The same defect was sitting in
> **Java's** route by a second door — `javac` folds a `public static final`
> into every dependent and `javap -public` does not print the value — and in
> **Go's**, where export data carries inlinable function bodies and `go doc`
> has never printed a body. Java's is fixed here, in one flag. **Go's is not
> fixable in `go doc`**, and Go loses rung 5.

## The class

A fact the compiler copies **across** the unit boundary. If a provider's edit
changes what its dependent compiles to, then a scheme that leaves the
dependent alone has shipped a stale artifact, however reasonable the surface
looked. Two members:

- **an inlined body** — the one Kotlin was protected from.
- **a folded constant** — the one nobody had looked for.

041's lesson is why this is one experiment rather than three: *enumerate the
class of defect before re-running the measurement.* Two were found by accident
within an hour of each other, so the question became how many more there were.

## Part A — does the toolchain fold it?

[folding.sh](folding.sh). Each probe builds a provider and a dependent,
changes **only** the provider, and asks what happened to the dependent
**without recompiling it** — which is precisely what a scheme that found the
surface unmoved would do.

```
go - an exported function's BODY, through go doc -all
  the compiler inlined the call      yes
  the dependent's binary             2c3569432240 -> c7a034cb1e26
  what the program answers           7 -> -1
  the provider's SURFACE             2f914bb32a5c -> 2f914bb32a5c
  verdict                            UNSOUND - a missed change

java - a public static final's VALUE, through javap
  LIMIT changed                      1 -> 2
  the dependent's bytecode           iconst_1 -> iconst_1
  the dependent's class file         f632a8092d17 -> f632a8092d17
  the provider's SURFACE             24ff071aa2ac -> 6465fea530c3
  verdict                            sound - the value is folded AND the surface moves
```

**Go.** `Add` keeps its signature and its doc comment; only `x + y` becomes
`x - y`. The compiler reports `inlining call to a.Add`, the dependent's binary
changes, the program's answer goes from `7` to `-1`, and the published surface
does not move at all. A dependent citing that surface would not be rebuilt and
would keep an inlined copy of arithmetic that no longer exists.

**Java**, with the flag added in this experiment. The dependent is **not**
recompiled, so it still holds `iconst_1` after the provider says `2` — that is
the fold, demonstrated — and the surface now moves, so the dependent would be
rebuilt. Before the flag, the surface held at `7c815bded98d` across the same
change and the rebuild would not have happened.

## Part B — does the route notice?

[constants.sh](constants.sh), over a pair of files differing in **one
character**: a public compile-time constant with value 1, and value 2.

```
  language v5             v6             surface   the toolchain folds it verdict
  java     0e25fc813504   6eca16c595b8   MOVED     yes - 051A             sound
  swift    5bf9303fe8d7   5bf9303fe8d7   held      unmeasured             sound ONLY if nothing folds it
  arkts    1b1ee90af206   961e8a7d46ee   MOVED     yes - const enum       sound
  go       16c3cf5e46a5   cee72d587ba5   MOVED     yes - 051A             sound
  python   e363a94df1a9   e363a94df1a9   held      no - nothing compiles  sound - nothing folds it
  kotlin   c5fadebd9df9   087f7317502d   MOVED     yes - const val        sound
```

> **Re-measured on 2026-11-09, and two rows moved while no verdict did.**
> ArkTS read `dde3f5af1aaf`/`3f0c097735a4`; its route went to **v4** in
> [058](../058-two-histories-and-a-wall/RESULT.md) - the SDK's own options,
> and then a config file rather than flags, because three of those options
> have none - so this harness now declares the SDK's own tsconfig after
> `--base-config`. Go read
> `8895566db240`/`0aa1c17f3365`, which is `go doc -all` — the route
> [052](../052-go-export-data/RESULT.md) retired on this experiment's own
> evidence, so that row had been stale ever since. Java, Swift, Python and
> Kotlin reproduce exactly.
>
> **And this harness was refusing Go for a third reason, which is worth more
> than the digest.** It defaults `GO` to `go`, which is not on this machine's
> PATH, and it did not check — so the arm printed REFUSED, which reads as a
> finding and is not one. It also passed ONE tool after `--` where 052's route
> needs two, the same defect 056 found in 046. Both fixed, and the harness now
> exits rather than refuse quietly.

**A held surface is not automatically a defect, and that is the whole reason
the table has two columns.** Python folds nothing — a module is read at
import — so holding is correct there and the route is doing what the language
permits. Unsound is the **pair**: folded and unmoved.

**Go prints constant values.** `go doc -all` renders `const Limit = 1`, so the
constant half of the class never applied to it. Go's hole is the body half and
only the body half, which is a narrower and more awkward finding than "Go's
route is bad": it is correct about everything a reader of documentation would
expect it to be correct about, and documentation is what it is.

## Java's fix is one flag, and the rules string had to move with it

```rust
refine: Some(Refine::ClassesToStdout {
    flags: &["-public", "-constants"],
```

`javap -public` prints `public static final int LIMIT;`. With `-constants` it
prints `public static final int LIMIT = 1;`. The route's rules string went from
`java-public-signatures-v1-via-javap` to
`java-public-signatures-v2-via-javap-constants`, because a surface computed
without the flag is not comparable with one computed with it and a shelf that
mixed them would answer from the wrong entry.

**045 was re-run and Java's verdicts did not change**: same, same, same,
CHANGED — 0 wasted rebuilds of 4, exactly as before. So the fix buys soundness
without costing precision, and rung 5 survives it rather than being bought by
it. Every Java digest in that table moved.

**043 needed no re-run.** Its Java arm builds the same sources twice and
compares class file bytes, which measures `javac` reproducing rather than what
`javap` prints.

## Why nobody caught it: 045's five variants could not

| 045's variant | what it changes |
| --- | --- |
| v0-baseline | — |
| v1-comment | a comment |
| v2-body | a statement in a body |
| v3-private | a private declaration |
| v4-newpublic | a new public declaration |

**All five pass for a route that drops constant values.** None of them changes
the VALUE of anything; four change structure and one changes a body. A probe
set that only varies structure cannot find a defect about values, and 045
reported `0 wasted of 4` for Java in good faith while the route could miss a
change.

So the Collection gained a sixth and seventh member for the three languages
that have the variant scheme — `v5-constant` and `v6-constvalue`, differing in
one character — and Go, Python and Kotlin get theirs generated here, which is
046's pattern for languages the Collection has no variants for.

This is 032's lesson arriving a second time. There, five plausible mutations
found nothing and two written against the rules found sixteen missed changes.
Here, five plausible variants found nothing for three experiments running.

## What Go needs instead

`go doc` is documentation. It never had bodies to give and asking it for them
is the wrong question. The sound options, in the order they are worth trying:

1. **Go's own export data**, which is where the inlinable bodies actually live
   — `go list -export` hands over the compiled archive. That is the exact
   analogue of `jvm-abi-gen`, the tool that made Kotlin's route sound: the
   compiler's own answer about what crosses the boundary, rather than a
   document about what a human should know.
2. **The text scanner**, which carries a public declaration's whole extent,
   body included — ~~sound, and coarse~~.

> **This option was wrong and
> [052](../052-go-export-data/RESULT.md) caught it the same day.** The
> scanner decides by VISIBILITY, and inlining is transitive: a private helper
> reached through an exported inlinable function is inlined into the
> dependent as well, and the dependent's answer went from 7 to 34 while the
> scanner held at `de5cf8b9ae69`. It misses a change too. Option 1 was built
> instead, and on the five variants the export data is 0 missed and 0 wasted
> against the scanner's 1 missed — so Go is **6 of 7** with rung 5 earned
> again, not 5 of 7 with the scanner as its floor.

Nothing about rungs 1, 2, 3, 4 or 6 was ever affected: the unit is still the
directory, the imports still resolve, and `-trimpath` still makes the build
reproducible.

## What this does not show

- **Swift is unmeasured, and the table says so.** Its interface does not carry
  the value — it held at `5bf9303fe8d7` — so Swift is sound if and only if a
  `public static let` does not cross a module boundary without `@inlinable`.
  That is the expectation, and an expectation is not a measurement. Building a
  Swift dependent and reading its SIL is the work that would settle it.
- **C# was probed by hand, not here.** Its PUBLISHES moved
  `fc2b7dd7c83a` → `8853185ba116` on a `const` change, because assembly
  metadata carries constant values. It is not in the harness because it needs
  a `dotnet build` of two projects.
- **Rust, C and C++ were not probed** because their routes carry bodies
  already — Rust's scanner keeps a public item's whole extent, and C's
  declarations scheme works over preprocessed text where a macro or a
  header-defined constant is part of the content.
- **Only two members of the class were enumerated.** Inlined bodies and folded
  constants are the two this machine's toolchains volunteered. A third — say a
  default argument substituted at the call site, which is C++ behaviour and
  not Python's — would need its own probe, and
  [049](../049-a-python-history-replayed/RESULT.md) already notes that
  distinction without testing it.
- **No cost is measured anywhere in this experiment.** A missed change is not
  a cost question.

## Three defects in the harness, all mine

- **Go's `println` writes to stderr**, so the program's answer landed on the
  terminal instead of in the comparison and part A reported `inconclusive`
  while `7` and `-1` scrolled past above it. The verdict logic was right and
  was fed nothing.
- **`local a=$1 d="$a"` does not work.** `local` is a command, so bash expands
  every word before making a single assignment, and `$a` is still unset at
  that moment. With `set -u` that is an error on stderr and an empty path
  downstream — three of part B's six arms came back REFUSED.
- **A package directory's module root is its parent**, not
  `dirname "$src"/..`, which is one level too high. Go's arm came back REFUSED
  for that alone, which is the safe direction and also no answer at all.

All three failed loudly or in the safe direction, which is the only reason
they were cheap. 048's defect failed in the flattering direction and cost a
published 61%.

## Run it

```bash
bash experiments/051-the-inlining-class/folding.sh
bash experiments/051-the-inlining-class/constants.sh
```

`folding.sh` needs `go` on PATH and the JDK; `constants.sh` needs those plus
node, the OpenHarmony SDK and the Kotlin compiler, and skips what it cannot
find rather than claiming it passed.
