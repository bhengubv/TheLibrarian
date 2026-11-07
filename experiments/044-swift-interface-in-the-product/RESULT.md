# 044 — Swift's own interface, consumed by the product

**Rung 5 for Swift.** The artifact this project had to invent for C is handed
over by the Swift compiler for nothing, and until now nothing in `src/` read it.

| variant | surface | verdict | note |
| --- | --- | --- | --- |
| v0-baseline | `25e2fb928327` | baseline | 4 public names |
| v1-comment | `25e2fb928327` | same | 4 public names |
| v2-body | `25e2fb928327` | same | 4 public names |
| v3-private | `25e2fb928327` | same | 4 public names |
| v4-newpublic | `91dac38da0f5` | **CHANGED** | **5** public names |

```
asking twice about an unchanged module: RECOGNISED — no compiler run
```

That is [003](../003-swift-interface-stability/RESULT.md)'s table, reproduced by
`librarian swift-module` rather than by a shell script — and with three things
003 could not say.

## The route

`swiftc -emit-module -emit-module-interface -enable-library-evolution
-language-mode 5` writes a `.swiftinterface`: the module's public surface, in
text, every body stripped. The route runs it, lifts the provenance out of the
header, and hashes what is left.

> **Generalised, 2026-11-07.** `src/swift.rs` has been folded into
> [`src/declared.rs`](../../src/declared.rs), which holds one `Route` per
> language whose toolchain publishes an interface — 024's rule, applied to
> `src/` rather than to a harness. The command is now
> `librarian interface --language swift` rather than `librarian swift-module`,
> and this harness was updated with it. Nothing in the result below changed:
> [045](../045-declared-interfaces/RESULT.md) re-ran these five variants
> through the generalised route and reproduced the table, then added ArkTS and
> the scanner's answer beside it.

Its unit is a **module**, which is Swift's own unit of compilation — not a file.
That matters for the ladder: the scanner in [`src/surface.rs`](../../src/surface.rs)
keys files, and a file is a part of a Swift module rather than a substitute for
one.

**The cheap question is asked first.** A module whose sources have not moved
cannot have a different surface, so the fingerprint answers and the compiler is
never run. That is [011](../011-when-to-derive/RESULT.md)'s mechanism with a
`swiftc` invocation as the thing avoided instead of a `clang` one.

## Three things 003 could not say

### The header has four lines, not three, and the fourth carries the version

003 quoted a three-line header and `normalise.rs` was written against it. Swift
6.4.1 emits four:

```
// swift-interface-format-version: 1.0
// swift-compiler-version: Swift version 6.4.1 (swift-6.4.1-RELEASE)
// swift-module-flags: -target x86_64-unknown-windows-msvc … -language-mode 5
// swift-module-flags-ignorable:  -formal-cxx-interoperability-mode=off -interface-compiler-version 6.4.1
```

`-interface-compiler-version 6.4.1`, in a line nothing was lifting. **The
compiler's version was getting back into the content through a second door**,
so a compiler upgrade would still have moved every module's surface and nothing
would ever have been recognised — which is precisely what
[002](../002-replay-circleai-core/REPLAY.md) measured as 0% on the .NET side
before SourceLink was stripped out.

Three lines are lifted now. `// swift-module-flags:` is deliberately **not**:
it holds the target and `-enable-library-evolution`, which change what the
module *is* rather than recording the run that produced it.

Found by emitting a real interface rather than by reading the one quoted in the
earlier result. The test in `normalise.rs` now uses the four-line header for
that reason.

### The exit status decides

003's harness looked for an interface file after the compile and did not ask
whether the compiler had succeeded — so `v4-newpublic`, which at the time did
not compile, read a **stale artifact from the previous variant** and was
recorded as a PASS. Its own correction notes this.

Here a non-zero exit is a refusal carrying the compiler's first error line, and
a success that emits no interface is also a refusal. A module whose surface
cannot be produced is one that cannot be described, and principle 7 does not
care that guessing would have been cheaper. `v4-newpublic` compiles now, so the
row is a real CHANGED rather than a right-by-accident one.

### The declaration count moves with the digest

4 public names against 5. The digest is over the text, so a change the name
reader misses still moves the key — but a count that moves alongside the hash
is a second, independent reason to believe the row.

## Swift is still more precise than C#

003's comparison, now with both routes inside the product:

| | C# reference assembly | Swift module interface |
| --- | --- | --- |
| comment, formatting, body, private member | invisible | invisible |
| **internal / non-public type** | **leaks — forces a rebuild** | not emitted |
| form | binary | text |
| provenance to lift | a commit hash, at the build invocation | three header lines |

Both fail in the safe direction. C# over-reports, and an over-report is a
rebuild nobody needed.

## Rung 4's wording was wrong, and the correction is mine

The ladder scored rung 4 — *the unit* — against the scanner, while scoring
rungs 5 and 7 against the best route available. Under that reading C# was
marked as having the wrong unit while `librarian build <csproj>` had been keying
**assemblies** since the first week.

Rung 4 now reads *the best route's unit is the language's unit*, consistently
with the other two. It moves C# from 6 of 7 to **7 of 7** and Swift, with this
experiment, from 4 to **6 of 7**.

| | |
| --- | --- |
| before | 47 of 70 |
| after | **50 of 70** |

The correction understated two languages rather than flattering them, which is
the direction that makes it safe to apply to my own work.

## Two defects in this harness, both mine

**Git Bash rewrites `/c`.** `cmd.exe /c …` became `cmd.exe C:\…`, so cmd printed
its banner and exited without running anything — and arrived as **five
refusals**, which looked like a finding about Swift. `MSYS_NO_PATHCONV=1` fixes
it. The same cause had already made a `kotlinc -version` probe print nothing
earlier the same day, and it was not recognised the second time.

**The compiler was not declared.** The first working invocation left out
`-- swiftc`, and the product refused it with *"declare the compiler after `--`.
Nothing is read out of the environment, so the toolchain is a fact in the key"*.
The refusal was correct and is recorded here as a result: the rule held against
its own author.

## Run it

```bash
bash experiments/044-swift-interface-in-the-product/run.sh
```

Needs the MSVC environment, which [`with-msvc.cmd`](with-msvc.cmd) loads — 003's
toolchain notes as a script rather than as prose somebody has to remember.
`VCVARS=<path>` to point it elsewhere; on this machine the Visual Studio
Community install has an incomplete `VC\Auxiliary\Build` and the BuildTools one
does not.

## What this does not show

- **No replay.** Rung 7 is untouched for Swift: nothing here says how much a
  real Swift history would avoid, or what it would cost. That is the rung C,
  C++ and C# have and the other seven do not.
- **One module, four public names.** The Collection's Swift fixture is small.
  It reaches a comment, a body, a private member and a new public method; it
  does not reach generics, protocol conformances, `@inlinable` — which puts
  bodies *into* the interface deliberately — or cross-module imports.
  `@inlinable` is the case most likely to break the assumption, and it is not
  in the fixture.
- **The surface is what the toolchain chooses to emit.** This route is only as
  precise as `-enable-library-evolution` makes it. Without that flag Swift emits
  no interface at all, so the route has a hard dependency on a library-evolution
  build, which is not how every Swift project is built.
- **One platform.** Windows, under MSVC. The interface is text and ought to be
  platform-independent apart from `-target` in the flags line, but that is an
  expectation and not a measurement.
