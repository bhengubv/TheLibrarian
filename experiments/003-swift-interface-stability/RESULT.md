# Experiment 003 — Swift module interface stability

> **Correction, 2026-10-28.** The `v4-newpublic` row below was a false PASS.
> That variant has never compiled — it calls a mutating method from a
> non-mutating one — and this harness checked only whether an interface file
> existed afterwards, not the compiler's exit status, so it read a stale
> artifact from the previous variant. The conclusion holds: v4 is the variant
> that propagates, and it does once the file is valid. But it was right by
> accident. See [experiment 005](../005-swift-determinism/RESULT.md).

Swift 6.4.1 on Windows, `x86_64-unknown-windows-msvc`, library evolution enabled,
language mode 5.

```
swiftc -emit-module -emit-module-interface -enable-library-evolution \
       -language-mode 5 -module-name Demo Demo.swift -o Demo.swiftmodule
```

| Change | Interface hash | Verdict |
| --- | --- | --- |
| baseline | `FDF4BFB12AB4` | — |
| comment added | `FDF4BFB12AB4` | same |
| method body changed | `FDF4BFB12AB4` | same |
| private member added | `FDF4BFB12AB4` | same |
| new public method | `EA5B3C68C266` | **changed** |

## What this shows

**The artifact is stable under every irrelevant change tested, and changes when
it should.** That was the assumption the whole Swift-first decision rested on,
and it was untested until now.

**It is text, not a binary.** The entire interface is 15 readable lines
([baseline.swiftinterface](baseline.swiftinterface)) — declarations only, with
every body stripped. This matters more than it looks: a text artifact can be
diffed, reasoned about and explained to a person. When something unexpectedly
propagates, you can see why, rather than having to disassemble two binaries to
find out what moved.

## Swift is more precise than C#

Side by side with [experiment 001](../001-interface-stability/RESULT.md):

| | C# reference assembly | Swift module interface |
| --- | --- | --- |
| Comment, formatting, body, private member | invisible | invisible |
| **Internal / non-public type** | **leaks — forces a rebuild** | not emitted |
| Form | binary | text |

C# keeps internal types in the artifact because the toolchain cannot rule out
that some other assembly has been granted access to them. Swift simply does not
emit what the module does not expose.

That is the difference between an artifact that is *safe* and one that is safe
*and precise*. Both fail in the correct direction under principle 7 — neither
under-reports a change — but C# over-reports, and every over-report is a rebuild
that nobody needed.

## The caveat, and it is the same one as last time

The interface carries its own provenance in the header:

```
// swift-compiler-version: Swift version 6.4.1 (swift-6.4.1-RELEASE)
```

Upgrade the compiler and every interface in the world changes, so every
dependent rebuilds. That is defensible — a new compiler genuinely may generate
different code — but it is the same shape as SourceLink stamping a commit hash
into a .NET assembly, which is what made [experiment 002](../002-replay-circleai-core/REPLAY.md)
report 0% before it was stripped.

Twice now, in two unrelated toolchains, metadata embedded in an interface
artifact has been the thing standing between us and a usable identity. That is
no longer a coincidence to note in passing. **Normalising provenance out of an
artifact before hashing it is a requirement of the design, not an
implementation detail**, and it belongs in the architecture.

## Toolchain notes

Recorded because they cost time and will cost it again.

- The Swift Windows toolchain needs the MSVC environment for its clang headers.
  Without it, `swiftc` fails building `_Builtin_intrinsics`.
- On this machine the Visual Studio **Community** install has an incomplete
  `VC\Auxiliary\Build` — `vcvars64.bat` is present but the `vcvarsall.bat` it
  calls is not. The **BuildTools** install at
  `C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools` has a complete
  set and is the one to use.
- `SDKROOT` is set by the installer as a *user* environment variable, so a shell
  that does not inherit user variables will not find the standard library.
- `-emit-module-interface` requires an explicit `-language-mode`.
