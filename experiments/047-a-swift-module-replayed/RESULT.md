# 047 — a Swift module replayed over its own history, and it avoided nothing

**Rung 7 for Swift, and the number is 0.** Ten commits, three that touched the
module's bytes, three that moved its published surface, nothing avoided.

```
commit     subject          files  bytes          surface        verdict
5196384e   feat: initial im 3      b20bcecef7a0   9380f5be4e4a   first
749e842d   test(swift,kotli 3      b20bcecef7a0   9380f5be4e4a   module untouched
b3d2ee64   fix(swift): reso 3      b20bcecef7a0   9380f5be4e4a   module untouched
b0e45f21   fix(swift): use  3      b20bcecef7a0   9380f5be4e4a   module untouched
8e3927c8   feat: canonical  3      3f985a9fb891   573e863e0606   propagates
36659e68   docs(i18n): add  3      3f985a9fb891   573e863e0606   module untouched
baa12be0   Full multi-langu 3      d611ae677715   6954b5f31372   propagates
887fa9f4   rebrand: AetherM 3      36b55eb1d324   9b2427b38def   propagates
6a43c66d   rename: media na 3      36b55eb1d324   9b2427b38def   module untouched
f2dd0bfa   release(aetherme 3      36b55eb1d324   9b2427b38def   module untouched

  commits touching swift/            10
  replayed (an interface emitted)    10
  refused (would not compile)         0
  the module's bytes changed          3
  its surface moved - propagates      3
  surface held - AVOIDED              0
```

## The zero is about the fixture, and that is the finding

Three changes touched the module. One introduced a canonical wire format; two
were renames — `AetherMesh` to `AetherNet`, then `AetherNet.Media.*` to
`AetherMedia.*`. **All three rename or add public API.** Identity reported
every one as propagating, which is correct, and there was nothing left to
avoid.

That is what a three-file module looks like. Almost everything in it is
public, so almost every edit is a surface change, and a scheme that skips
private edits has nothing to skip. The 321-file module this project would
rather have measured is full of private helpers; this one has three types and
an aggregator.

**So the honest reading is not "identity is worthless for Swift". It is "this
fixture is too small to show what identity buys", and the two sentences are
easy to confuse.** 041 made the same distinction for C++ against a 23-unit
tree; here there is no larger tree to fall back on.

The six `module untouched` rows are worth a second look, because they are the
other half of the same point: commits that changed `swift/` without changing
the module — tests, README translations in ten languages, a release bump.
Those are rebuilds a build system watching the DIRECTORY would do and a build
system watching the module's files would not, and identity is not what saves
them.

## Why this fixture and not a better one

Three Swift packages on this machine have real history. Two cannot be used,
and the reasons are worth recording because they will come up again:

| | history | why not |
| --- | --- | --- |
| `CircleAI/swift` | 75 commits, 321 files | imports **CryptoKit** (15 files) and **Network** — Apple-only. It does not compile on Windows, so there is no interface to key |
| `aether-protocol/swift` | 81 commits, 180 files | every target depends on **swift-crypto** from GitHub. Fetching it is a download rather than a measurement |
| `aether-media/swift` | 10 commits, 3 files | Foundation only, no external packages, compiles here |

A control proved the third before this script existed: `librarian interface`
emitted **108 public names** in **17.3 seconds**, so ten commits is three
minutes rather than an afternoon.

`reference/xtool` was the fixture this project had noted for Swift's replay. It
is a **snapshot — one commit** — with a dependency graph that needs network
fetches. The note was written without checking either.

## What the harness does, and the two rules it keeps

**It never checks out the original.** The fixture is cloned and every
`git checkout` happens in the clone. Experiment 002 set that rule: a replay
that moves the user's working tree is a replay that can lose their work.

**It discovers the module per commit rather than assuming it.** A directory
under `Sources/` holding a `main.swift` is an executable target and publishes
nothing a dependent imports; everything else is the library. That matters here
because this history renames the module twice, and a harness with the path
hard-coded would have reported the rename as the module vanishing.

The module NAME follows the directory, so a rename moves the surface — which
is correct. A renamed module is a different module to everyone importing it.

## Run it

```bash
bash experiments/047-a-swift-module-replayed/run.sh
```

`FIXTURE=<repo> SUBDIR=<dir>` to point it at another package, `WORK=<dir>` to
run two at once. The Swift arm needs the MSVC environment, loaded by 044's
[`with-msvc.cmd`](../044-swift-interface-in-the-product/with-msvc.cmd).

## What this does not show

- **No cost.** Nothing here compiles a dependent, so what an avoided rebuild
  would have been worth is unmeasured — and with 0 avoided there is nothing to
  price. The governing inequality `D < C(1 − R/S)` is untouched for Swift.
- **Ten commits, three files.** The thinnest replay in this repository by an
  order of magnitude. 041 ran 100 commits over 23 units; 012 ran real CircleAI
  history over an assembly of 1764 files.
- **One module, no dependents.** The replay asks whether the surface moved. It
  does not build anything that imports the module, so the propagation is
  inferred from the digest rather than observed in a second compile.
- **Swift 6.4.1 compiling code written for tools 5.9.** Every commit compiled,
  which was not a given, but the toolchain is newer than the history and a
  surface emitted by a newer compiler is not the surface the author saw.
- **The two better fixtures are reachable.** `aether-protocol` needs
  swift-crypto fetched; `CircleAI/swift` needs a machine with CryptoKit. Both
  would answer the question this one could not.
