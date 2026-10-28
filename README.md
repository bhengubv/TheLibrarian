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
| **Collection** | Frozen, versioned test programs per language, with the change patterns that language's cost actually hides behind. The control. |
| **Marginalia** | Every measurement, bound to the exact machine state it was taken on. |
| **Units** | What one translation unit reads, in a language that will not tell you. Keyed on the preprocessed form, because the cheaper-looking alternative is not cheaper. |

The Catalogue is the product. The others feed it.

## Language range

Ten, chosen for diversity of compilation model rather than popularity:

C, C++, C#, Rust, Kotlin, Python, Java, Swift, ArkTS, Go.

See [docs/LANGUAGES.md](docs/LANGUAGES.md). The design is proved against the two
furthest apart — C and ArkTS — on the principle that if the contract survives
both extremes, everything between them is free.

## Status

It runs. `librarian build` recognises work it has seen before and hands back the
byte-identical artifact; `librarian measure` returns PASS or FAIL on whether the
shelf costs less than the work it replaces.

What is established, with the measurement attached:

| | |
| --- | --- |
| Determinism gate | **Passing for C#, Swift and C.** Each needed a different piece of embedded provenance turned off; C's holds without debug information. |
| Recognition | **4.2 ms** against a 5.5 s compile on a one-project tree — 1313x cheaper, and a build that recognises nothing pays 0.2% for the bookkeeping. |
| Propagation | **Six of nine** change patterns rebuilt a library and left its dependent on the shelf, with no disagreement against the control. |
| C's headers | **Eight of forty-five** unit rebuilds across nine change patterns are genuinely needed — measured by comparing object bytes, not by reasoning about the source. A comment in a shared header rebuilds 49 units and changes none of them. |

What is **not** established is the one that decides the project: nothing yet
extracts an interface from native code, so nothing reads the ground truth above.
That is [Plan 2](docs/PLAN-2.md) item F, and the
[kill criteria](docs/CONCEPT.md#kill-criteria) were written before any code so
that it could not be renegotiated afterwards.

It is also now known to be unavoidable rather than merely next. The best
available answer to "what does a C translation unit read" — hashing its exact
preprocessed text — still rebuilds all 49 units of a 49-unit program when a
declaration nobody calls is added to the shared header, because every unit's
text genuinely contains the new line. No refinement of *reads* crosses that;
only *uses* does.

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
- [Toolchains](docs/TOOLCHAINS.md) — where all ten live on this machine
- [Decisions](docs/DECISIONS.md) — what has been decided, and when
- [Open questions](docs/OPEN-QUESTIONS.md) — what has not

## Experiments

Every number in this repository comes from one of these, and each one says what
it does not show.

| | |
| --- | --- |
| [001](experiments/001-interface-stability/RESULT.md) | Which changes leave a C# interface byte-identical |
| [002](experiments/002-replay-circleai-core/RESULT.md) | 30 real commits replayed: 16 of 29 left it identical |
| [003](experiments/003-swift-interface-stability/RESULT.md) | The same for Swift — and a **false PASS**, corrected by 005 |
| [004](experiments/004-recognition/RESULT.md) | The catalogue recognising work end to end |
| [005](experiments/005-swift-determinism/RESULT.md) | Swift's determinism gate, and what 003 got wrong |
| [006](experiments/006-propagation/RESULT.md) | Does a rebuild stop at the interface boundary? Six of nine |
| [007](experiments/007-variance/RESULT.md) | Gate 2, principle 9, and a 100x defect in our own code |
| [008](experiments/008-c-determinism/RESULT.md) | C's determinism gate, and what a header change really costs |
| [009](experiments/009-translation-unit-identity/RESULT.md) | Two answers to what a C unit reads; neither reaches the case that costs |

## Licence

MIT. See [LICENSE](LICENSE).
