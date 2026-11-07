# 045 — the declared interface, against the scanner it is meant to beat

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
| v0-baseline | `1e9946d37a23` | baseline | `455bc6570362` | baseline |
| v1-comment | `1e9946d37a23` | same | `455bc6570362` | same |
| v2-body | `1e9946d37a23` | same | `13c5c4617f87` | **CHANGED** |
| v3-private | `77a2a2ef7bed` | **CHANGED** | `f9441a59459f` | **CHANGED** |
| v4-newpublic | `428688541526` | **CHANGED** | `07060a04979c` | **CHANGED** |

## java

| variant | interface | | scanner | |
| --- | --- | --- | --- | --- |
| v0-baseline | `aefe78532e9d` | baseline | `9f49e42879e4` | baseline |
| v1-comment | `aefe78532e9d` | same | `9f49e42879e4` | same |
| v2-body | `aefe78532e9d` | same | `30312d0e3cde` | **CHANGED** |
| v3-private | `aefe78532e9d` | same | `1828f6934335` | **CHANGED** |
| v4-newpublic | `69ab367f7bb4` | **CHANGED** | `f0ff36c42d21` | **CHANGED** |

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

TypeScript emits private members because **a private member decides whether two
classes are assignable**. A dependent that assigns a structurally identical
object to a `Catalogue` is affected by `entries` existing, so the compiler
cannot leave it out. Dropping it in normalisation would be unsound, not merely
cruder — so it stays, and the over-report is measured instead of wished away.

This is now the third toolchain with the same shape of ceiling:

| | what leaks | why |
| --- | --- | --- |
| **C#** reference assembly | internal types | `InternalsVisibleTo` cannot be ruled out |
| **C++** ([015](../015-cpp/RESULT.md)) | a class, whole | `private` controls lookup, not layout |
| **ArkTS** `.d.ts` | private member names | private members decide assignability |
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
| artifact | one `.swiftinterface` per module | one `.d.ts` **per source** | one `.japi` per module |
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
The Collection keeps ArkTS's own extension, so the harness now copies the
variant twice — the scanner reads the `.ets`, the stand-in compiler is handed a
`.ts`. A small fact about the stand-in rather than about ArkTS.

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

- **ArkTS was not measured. TypeScript was.** No ArkTS toolchain is installed;
  the real one is a **3.4 GB** OpenHarmony SDK which reached 5.6% and stopped.
  ArkTS adds its own declarations — `struct`, state decorators — that `tsc`
  does not understand, so a real ArkTS surface could differ. Both of ArkTS's
  recently earned rungs rest on a stand-in and the ladder says so.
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
