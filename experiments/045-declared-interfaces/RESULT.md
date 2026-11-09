# 045 — the declared interface, against the scanner it is meant to beat

> **Re-run, 2026-11-08.** ArkTS's rows were measured through stock TypeScript
> standing in for it, because the OpenHarmony SDK download looked as though it
> had failed. It had not: 4.0 GB of it was on the disk the whole time. Every
> ArkTS row below is now its own compiler — the patched TypeScript 4.9.5 inside
> the SDK's `ets-loader`, 5.1.0.107, API 18 — and the digests changed while
> **every verdict stayed the same**. The stand-in was telling the truth. That
> was not knowable until the real one ran.
>
> **Re-run again, and this time a verdict here was wrong.**
> [051](../051-the-inlining-class/RESULT.md) found that **this experiment's
> five variants cannot see a defect about VALUES.** They change a comment, a
> body, a private declaration and a new public declaration - all structure.
> So `0 wasted of 4` for Java below was reported in good faith for a route
> that could MISS A CHANGE: `javac` folds a `public static final` into every
> dependent, and `javap -public` printed the name without the value. The
> route now passes `-constants`, every Java digest in the tables below has
> moved, and the verdicts came back identical - same, same, same, CHANGED.
> The figure was right; the probe set was not. The Collection gained
> `v5-constant` and `v6-constvalue` for that reason.

**Rung 5 for ArkTS, and the first measurement of what a declared interface buys
over the text scanner.** [044](../044-swift-interface-in-the-product/RESULT.md)
put Swift's `.swiftinterface` into the product; this generalises the route to
every language whose toolchain publishes one, adds ArkTS through its `.d.ts`,
and puts the scanner's answer in the same table.

## swift

| variant | interface | | scanner | |
| --- | --- | --- | --- | --- |
| v0-baseline | `6f51ea955c7c` | baseline | `e5b4dd9ced7e` | baseline |
| v1-comment | `6f51ea955c7c` | same | `e5b4dd9ced7e` | same |
| v2-body | `6f51ea955c7c` | same | `78ee51812112` | **CHANGED** |
| v3-private | `6f51ea955c7c` | same | `0c17f484324f` | **CHANGED** |
| v4-newpublic | `79e305cc0bff` | **CHANGED** | `39272b884f19` | **CHANGED** |

## arkts

| variant | interface | | scanner | |
| --- | --- | --- | --- | --- |
| v0-baseline | `401c5820105c` | baseline | `455bc6570362` | baseline |
| v1-comment | `401c5820105c` | same | `455bc6570362` | same |
| v2-body | `401c5820105c` | same | `13c5c4617f87` | **CHANGED** |
| v3-private | `03cf8ac64d64` | **CHANGED** | `f9441a59459f` | **CHANGED** |
| v4-newpublic | `10ef52f55972` | **CHANGED** | `07060a04979c` | **CHANGED** |

> **Re-measured on 2026-11-09, and the interface column moved.** It read
> `aa8c14b71f5e`, `1e494af4e4c6`, `c965378a54b1`.
> [058](../058-two-histories-and-a-wall/RESULT.md) took ArkTS's route from v2
> to **v4** in one day, for two reasons: v2's `--target ES2022 --module ESNext
> --strict` are not the options the OpenHarmony SDK's own
> `ets-loader/tsconfig.json` sets, and passing options as FLAGS cannot carry
> `compilerOptions.ets` at all, which is how the patched compiler learns ArkUI
> has a declarative grammar. The route now reads a config the caller declares,
> and **this harness declares the SDK's own, unmodified** — which is why the
> invocation below grew a `--base-config`. The rules string is the first thing
> in the surface stream, so every digest moves whether or not the bytes do.
> **The verdict column did not move**, which is what this experiment is about:
> v1 same, v2 same, v3 CHANGED, v4 CHANGED, and the private member is still
> carried.

## java

| variant | interface | | scanner | |
| --- | --- | --- | --- | --- |
| v0-baseline | `b04b6a46e97b` | baseline | `9f49e42879e4` | baseline |
| v1-comment | `b04b6a46e97b` | same | `9f49e42879e4` | same |
| v2-body | `b04b6a46e97b` | same | `30312d0e3cde` | **CHANGED** |
| v3-private | `b04b6a46e97b` | same | `1828f6934335` | **CHANGED** |
| v4-newpublic | `de105b8b3d5b` | **CHANGED** | `f0ff36c42d21` | **CHANGED** |

> **Also re-measured, and these had been stale for longer.** The column read
> `aefe78532e9d` and `69ab367f7bb4`, published before
> [051](../051-the-inlining-class/RESULT.md) added `-constants` to the Java
> route and took its rules string to
> `java-public-signatures-v2-via-javap-constants`. Nobody re-ran this table,
> so it has been quoting pre-051 digests.
>
> **It is not the JDK.** The JBR on this machine is now javap 25.0.3 where
> `docs/TOOLCHAINS.md` records OpenJDK 21.0.12, which would have been the
> comfortable explanation. Running both over the same `Catalogue.class` prints
> byte-identical signatures, so the toolchain is ruled out by measurement
> rather than assumed away. Swift's column reproduces exactly, because Swift
> 6.4.1 and its rules string are both unchanged.

Four decisions per language — three changes that a dependent cannot see, and
one it can:

| | wasted rebuilds, interface | wasted, scanner |
| --- | --- | --- |
| **swift** | **0 of 4** | 2 of 4 |
| **java** | **0 of 4** | 2 of 4 |
| **arkts** | **1 of 4** | 2 of 4 |

```
asking twice about an unchanged unit:
  swift    RECOGNISED
  arkts    RECOGNISED
  java     RECOGNISED
```

**That is rung 5 earned rather than asserted.** "A route better than the
scanner" is a claim, and this is the number behind it. Both routes are safe —
neither under-reports the one change that matters — and the declared interface
over-reports less.

## The one over-report, and it is the language's rule

ArkTS's `v3-private` moves the surface, and Swift's does not. The reason is in
the artifact:

```typescript
export declare class Catalogue {
    private entries;          // ← the name is here, the type elided
    constructor();
    get count(): number;
    …
}
```

The compiler emits private members because **a private member decides whether
two classes are assignable**. A dependent that assigns a structurally identical
object to a `Catalogue` is affected by `entries` existing, so the compiler
cannot leave it out. Dropping it in normalisation would be unsound, not merely
cruder — so it stays, and the over-report is measured instead of wished away.

ArkTS's own compiler leaks it exactly as the stand-in did, which is the useful
part of re-running: the ceiling is the language's rule and not an artefact of
the wrong compiler.

This is now the third toolchain with the same shape of ceiling:

| | what leaks | why |
| --- | --- | --- |
| **C#** reference assembly | internal types | `InternalsVisibleTo` cannot be ruled out |
| **C++** ([015](../015-cpp/RESULT.md)) | a class, whole | `private` controls lookup, not layout |
| **ArkTS** `.d.ets` | private member names | private members decide assignability |
| **Swift** module interface | nothing | it simply does not emit what is not exposed |

Swift is the only one of the four that is both safe and exact, which is what
made it the language this project studied first.

## Java needs two tools, and that is a second kind of route

`javac` writes class files, which hold the bodies — hashing those would move
the surface on every body change. `javap -public` prints the signatures and
nothing else, which is the same artifact Swift and TypeScript write directly,
one tool later.

So the route grew a second stage, and the second tool is **declared** rather
than found next to `javac` on disk:

```
librarian interface Catalogue.java --language java --module-name Demo \
    -- javac -- javap
```

A second `--`. The refiner is a fact in the key exactly as the compiler is, and
a `java` route with only one tool declared refuses and says which flag it
wants.

One flag does two jobs. `-g:none` is what
[043](../043-determinism-six-languages/RESULT.md) already established for
Java's determinism gate, and it also drops the `SourceFile` attribute — so
`javap` does not print `Compiled from "Catalogue.java"` and there is no
provenance to lift at all. Java is the only one of the three whose artifact
carries none.

**Java is also the only language in the range whose unit is a file.** A class
is a file, so the scanner and the route describe the same thing. Everywhere
else the scanner keys a file while the language builds a module, a crate, a
package, an assembly or a source set, and a per-file figure is a figure about
something the compiler does not produce.

## One route, not one module per language

024's rule, applied to `src/` rather than to a harness. `src/swift.rs` is gone;
[`src/declared.rs`](../../src/declared.rs) holds the mechanism and a `Route`
per language — the flags, where the artifact lands, and what the language calls
its unit:

| | Swift | ArkTS | Java |
| --- | --- | --- | --- |
| artifact | one `.swiftinterface` per module | one `.d.ets` **per source** | one `.japi` per module |
| stages | one | one | **two** — `javac`, then `javap` |
| provenance to lift | **three** header lines | none | none |
| unit | module | module | **class, which is a file** |

`Artifact::PerModule` against `Artifact::PerSource`, and one stage against two,
are the only structural differences. The surface for a per-source artifact is a
digest over the sorted set.

The command changed with it: `librarian swift-module` is now
`librarian interface --language swift|arkts`. 044's harness was updated to
match.

## Three defects in this harness, all mine

**The `.bin/tsc` shim is not an executable.** It is a shell script, so a process
cannot exec it, and all five ArkTS rows came back
`%1 is not a valid Win32 application (os error 193)`. The compiler is
`node …/typescript/lib/tsc.js`.

**`tsc` refuses `.ets`.** `error TS6054: File … has an unsupported extension`.
The Collection keeps ArkTS's own extension, so the harness copied each variant
twice — the scanner read the `.ets`, the stand-in compiler was handed a `.ts`.
Both copies are gone as of the re-run: ArkTS's own compiler reads `.ets` and
emits `.d.ets`, so the scanner and the compiler read the same file. The route
now asks for `d.ets`, which means a stand-in cannot satisfy it by accident —
the extension is the fact in the key, rather than a warning in a comment.

**I reported a download as failed without looking at the folder.** The SDK
fetch printed 5.6% and exited 0, and I wrote "no ArkTS toolchain exists on this
machine" into the route, the ladder, two RESULTs and the README. It had
finished: 4.0 GB in `C:/Development/toolchains/arkts/sdk`. `du -sh` on the
target folder would have answered it, and a stand-in was carried for a day
instead.

**A patch script with a backslash in it, twice.** Heredocs in this environment
eat backslashes, which is written down in this project's own notes and was
ignored twice in one hour. Both attempts produced a Python `SyntaxError` and
cost a run each.

**The name reader took the return type.** `public java.lang.String describe();`
was read as declaring `java`, because the fallback for a line with no keyword
took the first word that was not a modifier. Java and `javap` put the type in
front of the name, so the rule is the LAST identifier before the bracket —
which is exactly what the C scanner already needed, for the same reason, and
was not reused.

## Run it

```bash
bash experiments/045-declared-interfaces/run.sh
```

The Swift arm needs the MSVC environment, loaded by 044's
[`with-msvc.cmd`](../044-swift-interface-in-the-product/with-msvc.cmd).
`WORK=<dir>` to run two at once.

## What this does not show

- **ArkTS's fixture is not ArkTS-shaped.** The compiler is now ArkTS's own,
  but the five variants are a plain class: no `struct`, no state decorators, no
  UI. The SDK's compiler parses all three — a probe with `@Component struct`
  and `@State` got past the syntax and failed only on declarations this fixture
  does not import — so what a `struct` does to a `.d.ets` surface is a real and
  unanswered question, and the one a UI-heavy OpenHarmony tree would turn on.
- **No replay.** Rung 7 is untouched for both. Nothing here says what a real
  Swift or ArkTS history would avoid, or what it would cost.
- **Java's fixture has no package and one class.** `javap` is handed the class
  names found in the output directory, so a real tree with nested classes,
  anonymous classes and a package hierarchy would exercise far more of that
  step than this does.
- **Five variants, one class.** They reach a comment, a body, a private member
  and a new public method. They do not reach generics, a doc comment — which a
  `.d.ts` **does** carry and a `.swiftinterface` does not, so the two would
  diverge there — protocol conformances, `@inlinable`, or cross-module imports.
- **The scanner column is one file's surface, not a unit's.** The scanner keys
  files; both declared routes key modules. The comparison is fair on this
  fixture because the fixture is one file, and it would not be on a real tree.
