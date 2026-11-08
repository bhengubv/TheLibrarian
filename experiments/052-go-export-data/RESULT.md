# 052 — Go's surface, from the compiler instead of from a document

> **Rung 5 back for Go, and the fallback was unsound too.**
> [051](../051-the-inlining-class/RESULT.md) took the rung away because
> `go doc -all` can miss a change, and named the text scanner as Go's floor
> until something better existed. **That was wrong, and this experiment is
> where it was caught**: inlining is TRANSITIVE, so a private helper reached
> through an exported inlinable function is inlined into the dependent as
> well, and the scanner — which decides by visibility — holds while the
> dependent's answer changes from 7 to 34. Go's export data is not the better
> of three artifacts. It is the only sound one.

## The three routes on the same five variants

```
  variant                        export         go doc         scanner
  v0 baseline                    2f9eefbe90fa   0c534eb6793e   de5cf8b9ae69
  v1 a doc comment reworded      2f9eefbe90fa   874106c77bba   de5cf8b9ae69
  v2 a PRIVATE body changed      f296dfaa8e27   0c534eb6793e   de5cf8b9ae69
  v3 the EXPORTED body changed   9c67ba459f14   0c534eb6793e   fc4567aa82e7
  v4 a new exported function     5dda6a08764a   1116d7a5bc96   ba1a24525650
```

| against the baseline | export | `go doc` | scanner |
| --- | --- | --- | --- |
| v1 a doc comment | **held** | MOVED — waste | held |
| v2 a private body, inlined | **MOVED** | held — **MISSED** | held — **MISSED** |
| v3 the exported body | **MOVED** | held — **MISSED** | MOVED |
| v4 a new exported function | **MOVED** | MOVED | MOVED |

**Export data: 0 missed, 0 wasted. `go doc -all`: 2 missed, 1 wasted. The
scanner: 1 missed, 0 wasted.**

That settles rung 5 on both of its halves at once — sound where the other two
are not, and no more over-reporting than the scanner it is measured against.
It is the first route in the range to clear the rung without a trade.

## v2 is the whole experiment

When this was first measured in a scratch directory, the export data's move on
v2 was written down as **over-reporting** — a private body changed, nothing a
dependent can see, so the route looked like it was costing a rebuild the
scanner would have saved. On that reading the export data was sound and
*worse*, and Go had no route that could earn rung 5.

Then the dependent was asked:

```
  the exported body: helper(x) + y   answer 7     binary 84168921e9b4
      inlining call to a.Add
      inlining call to a.helper
  the exported body: helper(x) - y   answer -1    binary 7f6095667dbe
  the PRIVATE body: return n         answer 7     binary 84168921e9b4
  the PRIVATE body: return n * 10    answer 34    binary 146ba57da427
```

`inlining call to a.helper` — the compiler inlines the **private** function
into `main`, transitively, through the exported `Add` that it also inlines.
The dependent's binary and its answer are a function of a private body. So the
move on v2 is not waste; it is the one route getting it right, and the two
cheap routes are both missing a change there.

**A published surface cannot be computed from visibility in this language.**
That is the sentence this experiment exists for, and it is more general than
Go: any scheme that asks "is this declaration public?" instead of "does the
compiler copy this across the boundary?" is unsound wherever inlining is
transitive. Kotlin escapes it only because the language forbids a public
`inline` function from touching private members. Rust does not escape it, and
048's recorded plan for Rust's rung 5 — drop public bodies except generics and
`#[inline]` — is still a visibility rule.

## It is precise, not merely conservative

The obvious worry about keying the export data is that it would move on every
private edit, since the archive holds bodies. It does not, and the reason is
that the compiler only puts a body there if it could actually copy it across
the boundary.

A private function pushed **over the inliner's budget** — forty statements —
with one of them changed:

```
  k=1  inlined:                              surface ef48b3d0b1b2
  k=2  inlined:                              surface ef48b3d0b1b2
```

Nothing was inlined, and the surface **held**. So the route tracks the
inliner's own decision rather than approximating it, which it can do because
it IS the inliner's output. Four cases, all correct:

| the edit | the surface |
| --- | --- |
| a doc comment | holds |
| a private body, **inlinable** | moves — the dependent can see it |
| a private body, **over budget** | **holds** — the dependent cannot |
| an exported body, inlinable | moves |

No visibility rule can draw that third line, and neither can a scanner, a
signature printer, or anything else that reads the source instead of asking
the compiler.

## Five missed changes on a real history

The control from 049's Go arm — 22 commits of `pocketbase`'s `tools/cron` —
was run through both routes and compared event by event:

```
  commit    go doc       export data
  40d2849a  AVOIDED      propagates   <-- go doc MISSED a dependent-visible change
  4fba93e8  AVOIDED      propagates   <-- go doc MISSED a dependent-visible change
  97dd7754  AVOIDED      propagates   <-- go doc MISSED a dependent-visible change
  98ba0039  AVOIDED      propagates   <-- go doc MISSED a dependent-visible change
  f1618ee5  AVOIDED      propagates   <-- go doc MISSED a dependent-visible change
  bb18799a  AVOIDED      AVOIDED
  fef6e584  AVOIDED      AVOIDED
  (seven more, propagates in both)
```

**5 of 14 events.** The export data moved where `go doc` held, and the export
data moving means the bytes a dependent compiles against changed — so each of
those five is a rebuild that would not have happened. That is a miss rate of
**36% on twenty-two commits of a real repository**, not a synthetic probe, and
it is the same defect 051 demonstrated once by hand.

The two both call AVOIDED are the genuine ones, and one of them is the
comment reindent 049's Python audit also looked at.

```
  through go doc -all        7 avoided of 14 - 50%
  through the export data    2 avoided of 14 - 14%
```

**Soundness cost 36 points here, and every one of them was a change a
dependent could see.** A figure that goes down when a defect is fixed is the
figure that was wrong before. 048's lesson was a defect that failed in the
flattering direction; this is the same shape, one layer up — not arithmetic
that flattered a route, but a route that flattered itself.

## What the route is

```rust
emit_flags: &["list", "-export", "-trimpath", "-f", "{{.Export}}"],
refine: Some(Refine::ArchiveMemberFromPath {
    flags: &["x"], member: "__.PKGDEF", ext: "pkgdef",
}),
artifact: Artifact::PerModule("pkgdef"),
```

`go list -export` builds what it must and prints the path of the archive its
cache already holds. `go tool pack x` takes `__.PKGDEF` out of it. The archive
is **copied in first**, because a build-cache entry belongs to the toolchain
and the refiner extracts into its working directory.

This needed a new `Refine` kind. Java's refiner reads the compiler's output
directory and prints a new thing; Go's first stage writes nothing of its own
and hands over a filename. Both are second tools that have to be declared
after a second `--`, because a refiner is a fact in the key like the compiler
is: `-- go -- go tool pack`.

## The provenance, lifted rather than dropped

```
  lifted  go.object-header = windows amd64 go1.27.3 GOAMD64=v1 X:regabiwrappers,...
  lifted  go.build-id = -79SG5kyrb9rWx-RIQja/POAnJicQDomi-JtqvmOi
```

Three facts about the run are in that artifact and two of them come out:

- **the object header** — the compiler, its target and its experiments. The
  project's rule is that the compiler is a fact in the KEY and not in the
  surface, so a toolchain upgrade rebuilds and does not propagate.
- **the build id** — a hash over the build's inputs, which include the things
  being lifted. Left in, the surface becomes a function of its own
  provenance.
- **the source path is NOT lifted**, because `-trimpath` has already reduced
  it to `probe/a/a.go`. Which files a package is made of is part of what the
  package is. Without that flag the artifact carries the absolute path and
  every copy of a package is a different surface — 044's defect arriving in a
  third artifact, after Swift's header and `py-surface`'s printed filename.

Lifting works on **bytes**, not text: everything after those two lines is the
compiler's binary encoding, and `String::from_utf8` would have refused the
whole artifact.

## Gate 1

```
gate 1 - the same bytes twice
  PASS  2f9eefbe90fa twice
```

`-trimpath` is the condition 043 had already named for Go, so nothing new is
turned off.

## A number that was a lie, in passing

The product printed `declares 0 public names` for this artifact, because
`declaration_names` reads lines of text and the export data is binary after
its header. `declared.rs` has a comment two hundred lines up saying that
reading names out of class bytes "produces a number, and a number nobody can
act on is worse than no number" — and then printed one anyway, for Kotlin's
class tree as well as Go's.

It now says so instead:

```
declares    not counted — this artifact is not text, so a count would be
            a number nobody can act on
```

The first attempt at that fix inferred it from `declarations == 0`, which is
wrong in the other direction: a text artifact that declares nothing
recognisable is a different fact from one that cannot be read at all. The flag
is carried through `Published` rather than guessed from the count.

## What this does not show

- **No replay.** Go is 6 of 7, not 7. What is above is a 22-commit CONTROL
  on one package, which is what 047's three-commit fixture was, and 048's
  whole finding was that a denominator that small says nothing about a
  history. The full run is 1236 commits and 2062 package events of
  `pocketbase`, and it costs more than it would have: `go list -export`
  compiles the package where `go doc` only typechecked it.
- **No cost measurement at all.** The emit was 155 ms for a two-function
  package, which says nothing about a real one. `D < C(1 − R/S)` is untouched
  for Go, and Go is the language where it matters most, because its own build
  cache is already content-addressed — the comparison is against something
  that works rather than against timestamps.
- **The compiler-upgrade claim is an argument, not a measurement.** A second
  Go toolchain is not on this machine, so "an upgrade moves the key and not
  the surface" rests on the two lifted lines above. 044 measured the
  equivalent for Swift by editing the header; that is the test to run here
  when a second toolchain exists.
- **One package, five variants, two probes.** The variant set is deliberately
  the one that caught the defect — an exported inlinable function and a
  private helper with a block body, so that a scanner folding bodies cannot
  see inside by accident, which is the accident 046 hit with Kotlin's
  expression bodies. A larger tree would price the route; it would not change
  the soundness answer.
- **Rust was re-examined in
  [053](../053-rust-and-visibility/RESULT.md)** and has the same defect: its
  scanner held at `d192badc9690` while a dependent's answers moved from
  `4 5` to `31 41`. It cannot have Go's fix, because `.rmeta` moves when a
  comment is reworded, so its provenance is not liftable the way the export
  data's two header lines are.

## Run it

```bash
bash experiments/052-go-export-data/run.sh
```

Needs `go` on PATH. About ten seconds.
