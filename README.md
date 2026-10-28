# TheLibrarian

A compiler and build system that starts by asking the machine what it actually is,
and never does work twice for a thing that did not change.

## The problem

Three ceilings, found in the same month, none of them physical.

1. **1976.** Stuart Feldman's Make rebuilds anything whose input has a newer
   timestamp. Fifty years later the tools that run our builds still use that rule.
   Nobody checks whether the contents actually changed.
2. **Firmware.** Consumer graphics cards shipped for five years with
   professional-grade half-precision rates present in the silicon and switched off
   in firmware, to protect a price tier. The hardware was never the limit.
3. **Our own silicon.** Dedicated inference units sit idle on devices we ship,
   because the driver path was never wired, while the general-purpose cores do
   the work.

Each one held for years because nobody with a reason to look went and looked.

## What it is

TheLibrarian is named after the librarian of Alexandria and of Timbuktu: a
polyglot who holds many languages as a matter of course, recognises what is
already on the shelf by its substance rather than by the date on the envelope,
keeps a catalogue that persists and grows, answers a question instead of
processing a batch, records what is lost in every translation, and keeps the
marginalia attached to the work.

A translator only converts. A librarian *knows*.

## Modules

| Module | What it does |
| --- | --- |
| **Assessments** | Inventories every hardware resource on a device and determines which of its limits are physical and which are imposed. |
| **Benchmarking** | Before-and-after measurement, for both the hardware and the compiled output. Owns the determinism gate. |
| **Compilations** | The front ends and lowering paths for the language range. |
| **Catalogue** | The memory. Persistent, content-addressed, grows across runs. Never starts empty. |
| **Citations** | What one piece of work depends on, and what it reads of it: the interface a dependency publishes, never its artifacts. |
| **Collection** | Frozen, versioned test programs per language. The control. |
| **Marginalia** | Every measurement, bound to the exact machine state it was taken on. |

The Catalogue is the product. The others feed it.

## Language range

Ten, chosen for diversity of compilation model rather than popularity:

C, C++, C#, Rust, Kotlin, Python, Java, Swift, ArkTS, Go.

See [docs/LANGUAGES.md](docs/LANGUAGES.md). The design is proved against the two
furthest apart — C and ArkTS — on the principle that if the contract survives
both extremes, everything between them is free.

## Status

Documentation only. Nothing is implemented.

Private while the concept settles. MIT licensed, so it can be opened without
relicensing when it is ready.

## Documents

- [Concept](docs/CONCEPT.md) — the principles, and what does and does not exist today
- [Architecture](docs/ARCHITECTURE.md) — the modules and the contracts between them
- [Languages](docs/LANGUAGES.md) — the range, and why these ten
- [Assessments](docs/ASSESSMENTS.md) — honest limits versus imposed ones
- [Benchmarking](docs/BENCHMARKING.md) — the gates that keep the numbers honest
- [On-device compilation](docs/ON-DEVICE.md) — the manufacturing thesis
- [Plan 1](docs/PLAN.md) — the first work, as a dependency graph. Complete.
- [Plan 2](docs/PLAN-2.md) — the three untested kill criteria, native interface
  extraction first
- [Decisions](docs/DECISIONS.md) — what has been decided, and when
- [Open questions](docs/OPEN-QUESTIONS.md) — what has not

## Licence

MIT. See [LICENSE](LICENSE).
