# Languages

Ten, as a test range. Chosen for diversity of compilation model rather than
popularity, because the range exists to stress the contract.

## The range

| Language | Model | Unit of compilation | Notes |
| --- | --- | --- | --- |
| **C** | Ahead-of-time native | Translation unit | Textual inclusion, preprocessor, no module system. The hardest case for interface extraction. |
| **C++** | Ahead-of-time native | Translation unit | As C, plus template instantiation in headers. Modules exist but adoption is thin. Measured in [015](../experiments/015-cpp/RESULT.md): templates turned out to be exact, and the cost is a class being published whole and an overload set folding under its name. |
| **Rust** | Ahead-of-time native | Crate | Already has its own query-driven incremental engine — worth learning from, not copying. |
| **Swift** | Ahead-of-time native | Module | Module-based rather than textual; has a whole-module optimisation mode that changes the unit. |
| **Go** | Ahead-of-time native | Package | Self-hosted toolchain, and its build cache is already keyed on content rather than time. **The control.** |
| **C#** | Managed | Assembly | Source to intermediate language, then just-in-time at runtime, with an ahead-of-time option. |
| **Java** | Managed | Class | Separate compilation per class, bytecode, just-in-time at runtime. |
| **Kotlin** | Managed, multi-target | File set | Same bytecode as Java, but also native and script targets from one source. |
| **Python** | Interpreted | Module | Bytecode cache per module, no link step at all. Tests whether the contract survives having no link stage. |
| **ArkTS** | Managed, bytecode + AOT | Module | OpenHarmony's application language: extended TypeScript, compiled to bytecode with an ahead-of-time path. |

## Why these, and not the obvious ten

Look at what a popularity-chosen list actually covers. C and C++ are nearly the
same model. Java and Kotlin share a runtime and a bytecode. Swift and Rust share
a backend. Ten slots can easily buy five distinct models.

The slots are therefore spent on model diversity:

- **Textual inclusion with no module system** — C, C++
- **Module-based native** — Rust, Swift, Go
- **Managed with a separate runtime compilation stage** — C#, Java, Kotlin
- **No link step** — Python
- **Script-derived with both bytecode and AOT paths** — ArkTS

## Order: richest first, extremes as validators

**Swift is studied first**, because it is the most descriptive language in the
range for the question that matters to us — what can dependents see, and when
does a change actually matter.

Swift already ships a *module interface*: a generated artifact containing exactly
a module's public surface, with the implementation stripped out. That is the
thing we would otherwise have to invent for native code, existing and working
today. We get to study a correct answer before trying to reconstruct one where it
is absent.

**Rust is studied second**, having solved the same problem differently: explicit
visibility, a real module graph, no preprocessor, and change tracking at item
granularity rather than file granularity.

**C and ArkTS then validate the contract before it is locked.** They remain the
two furthest apart in the range:

- C: textual inclusion, a preprocessor, no module system, separate compilation,
  native output, no runtime.
- ArkTS: typed script, module-based, bytecode, a managed runtime, dynamic
  features, both interpreted and ahead-of-time paths.

If the contract survives both, everything between them is free.

### Why this order and not the other one

The earlier plan brought C and ArkTS up together, to stop any single easy
language shaping the system. The instinct was right and the starting point was
wrong: beginning at C defines the contract against the *poorest* informant, and
whatever survives is shaped by what C cannot say. That is the C-shaped failure
reached from a different direction.

Defining against the richest informant first means the contract is complete, and
every poorer language becomes a question of how much can be recovered. The
extremes keep their job — they just validate rather than shape.

This is still not "start with one language". It is one language to find the
answer, immediately followed by the two most hostile cases to find out whether
the answer is real.

### Recovering what a language does not state

Every language has a unit, a boundary and a notion of what is visible. Some
simply refuse to write them down. Where those properties must be recovered from
behaviour rather than read from the source, principle 7 applies: **when certain
knowledge is not available, the answer is "changed".**

Poorer languages therefore get a more conservative answer, not a worse one —
fewer things recognised, nothing wrongly recognised.

Python is the honest floor. Anything can be replaced at runtime, so what
dependents can see is not fully answerable even in principle. That is a property
of the language, recorded as a measured limit. C is expected to land closer to
Python than to Swift, which is the uncomfortable part: the language everything
else is built on is one of the two that tells us least.

## On the tenth slot

**ArkTS** is OpenHarmony's application language today. Huawei is also pushing
**Cangjie** for the newer HarmonyOS line, so ArkTS is the right choice now and
Cangjie is the one that will matter in a couple of years. Worth tracking, not
worth a slot yet.

**Go** takes the last slot as the control, not for popularity. Its toolchain
already recognises work by content rather than by timestamp, and its compiler is
self-hosted rather than built on a shared backend. That makes it a known-good
upper bound: if TheLibrarian cannot match Go on Go's own terms, we learn it early
and cheaply, against a target that has already solved the problem.

## Onboarding contract

A language is added by supplying exactly three things — identity, interface
extraction, lowering — as described in [ARCHITECTURE.md](ARCHITECTURE.md).
Nothing else. If a language cannot be expressed that way without widening the
contract, the contract is wrong and gets fixed rather than special-cased.
