# Languages

Ten, as a test range. Chosen for diversity of compilation model rather than
popularity, because the range exists to stress the contract.

## The range

| Language | Model | Unit of compilation | Notes |
| --- | --- | --- | --- |
| **C** | Ahead-of-time native | Translation unit | Textual inclusion, preprocessor, no module system. The hardest case for interface extraction. |
| **C++** | Ahead-of-time native | Translation unit | As C, plus template instantiation in headers. Modules exist but adoption is thin. |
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

## The extremes strategy

The design is proved against **C and ArkTS**, the two furthest apart in the
range, and they are brought up together rather than in sequence.

- C: textual inclusion, a preprocessor, no module system, separate compilation,
  native output, no runtime.
- ArkTS: typed script, module-based, bytecode, a managed runtime, dynamic
  features, both interpreted and ahead-of-time paths.

If the contract survives both simultaneously, everything between them is free.
Start with the comfortable middle and the extremes break the design in week four,
when it is expensive to change.

This is deliberately not "start with one language." A design built around a
single first case becomes the shape of the whole system, and every language after
it arrives as a special case bolted on. Four days of success buys a trap. The
resistance of working against two extremes from the start is the price of
something that generalises.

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
