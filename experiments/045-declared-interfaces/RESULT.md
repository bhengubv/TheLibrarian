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

Four decisions per language — three changes that a dependent cannot see, and
one it can:

| | wasted rebuilds, interface | wasted, scanner |
| --- | --- | --- |
| **swift** | **0 of 4** | 2 of 4 |
| **arkts** | **1 of 4** | 2 of 4 |

```
asking twice about an unchanged unit:
  swift    RECOGNISED
  arkts    RECOGNISED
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

## One route, not one module per language

024's rule, applied to `src/` rather than to a harness. `src/swift.rs` is gone;
[`src/declared.rs`](../../src/declared.rs) holds the mechanism and a `Route`
per language — the flags, where the artifact lands, and what the language calls
its unit:

| | Swift | ArkTS |
| --- | --- | --- |
| artifact | one `.swiftinterface` per module | one `.d.ts` **per source** |
| provenance to lift | **three** header lines | none |
| unit | module | module |

`Artifact::PerModule` against `Artifact::PerSource` is the only structural
difference, and the surface for the second is a digest over the sorted set.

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
- **Five variants, one class.** They reach a comment, a body, a private member
  and a new public method. They do not reach generics, a doc comment — which a
  `.d.ts` **does** carry and a `.swiftinterface` does not, so the two would
  diverge there — protocol conformances, `@inlinable`, or cross-module imports.
- **The scanner column is one file's surface, not a unit's.** The scanner keys
  files; both declared routes key modules. The comparison is fair on this
  fixture because the fixture is one file, and it would not be on a real tree.
