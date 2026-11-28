# Gaps

What stops this being a better compiler. One list, so that no gap gets sorted
into "not ours" quietly.

Every line is marked **measured** (a command was run on this machine and the
output is quoted), **read** (the tree or a verdict says so in its own words) or
**unmeasured** (nobody has asked).

[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) is the research list — what we do not yet
know. This is the engineering list — what we know and have not built.

## 1. Seven of the ten front ends cannot read their own language

**Measured, 2026-11-28.** `librarian emit <language> <real file>` against a real
file of each language from this disk, median-sized, from
[reference-apps](../docs/LANGUAGES.md) and the sibling repositories:

| Language | Real file | What it said |
| --- | --- | --- |
| C | libuv `src/unix/*.c` | **29 of 50 compiled to assembly** |
| C++ | tinyxml2 `tinyxml2.cpp` | stops in libstdc++'s own `cctype`, line 62 |
| C# | aether-protocol `CallControlsTests.cs` | reads 37 lines, stops at line 38: `expected a name, found keyword "event"` |
| Rust | craft-libs `lib.rs` | `` `#` is not a character this reads `` |
| Swift | xtool `App.swift` | `` `@` is not a character this reads `` |
| Go | aether-protocol `pov_token.go` | `` `:` is not a character this reads `` |
| Java | CircleOS `AudioPlaybackProgressBar.java` | `` `@` is not a character this reads `` |
| Kotlin | `SpeechSelector.kt` | `` `:` is not a character this reads `` |
| Python | LLMToDB `test_compare_answers.py` | `` `\` is not a character this reads `` |
| ArkTS | `index.ets` | `` `:` is not a character this reads `` |

The refused character is the symptom. Behind it:

1. **The lexer refuses punctuation that is on nearly every real line.** `#` is
   Rust's attribute sigil, `@` is Swift's and Java's annotation sigil, `:` is
   Go's `:=` and Kotlin's and ArkTS's type annotation, `\` is Python's
   continuation. Each front end declares only the punctuation its own subset
   uses, which is correct — and the subsets are tiny.
2. **No declarations.** One `main` and nothing else: no second function, no
   class, struct or enum, no imports, no modules, no visibility. Adding the
   characters above moves the error from line 1 to line 8.
3. **No type system.** Two types, `Int` and `Str`. No arrays, no structs, no
   generics, no nullability beyond Kotlin's and Swift's unwrap syntax being
   recognised and ignored.
4. **No statements beyond print, assign and branch.** No loops at all — see §3.

**C#, C and C++ are a different case and should not be counted with the seven.**
Those three have real compilers in this tree (`crate::cs`, `crate::cc`,
`crate::cxx`) that read real source and stop on a named construct rather than a
character.

## 2. The three real compilers, and what stops each

- **C: five declarations.** **Measured.** With the system headers declared, 29
  of libuv's 50 unix units compile to assembly — 37,000 tokens and ~400 headers
  each, 19,798 lines of assembly out of `fs.c`. 16 of the remaining 21 want
  headers for other operating systems (aix, darwin, bsd, haiku) and are correct
  to fail here. Five are gaps: `CPU_SETSIZE`, `IOV_MAX` and `CLONE_VM` not
  declared, a struct member lookup (`uv_loop_s.poll_fds`), and an incomplete
  `struct mmsghdr`.
- **C++: libstdc++'s own headers.** **Measured.** Any real file stops on its
  first standard include; `/usr/include/c++/13/cctype:62:11: expected ';', found
  'std'`. One parser gap, hit immediately.
- **C#: `event`.** **Measured.** 37 lines of real C# read, then
  `expected a name, found keyword "event"`. (Previously recorded as stopping on
  top-level statements, which has since been passed.)
- **`emit` passes no include path.** **Measured.** Through that entry point
  every real C and C++ file dies on its first `#include`. `librarian cc` takes
  `-I` and `-isystem` and works. A wiring gap in one command, not a compiler
  gap — but it is the command the ten-language gate calls.

## 3. The code the compiler generates

- **No optimiser.** **Measured.** `librarian cc -S -O2` and `librarian cc -S`
  produce byte-identical assembly. The flag is accepted and ignored.
- **No register allocator on the Rust/Swift/Go path.** **Read** —
  [src/x64.rs](../src/x64.rs) says so in its own header: every virtual register
  gets eight bytes in the frame and the machine registers are scratch.
  "Correct, and slower than it needs to be."
- **No loops.** **Read.** Both lowered forms carry forward branches only;
  `RegisterProgram::check` refuses a backwards jump by name, because "written
  before read" over a loop is a question this check does not answer. No front
  end has loop syntax either.
- **No floating point.** **Read.** The two lowered forms carry `Int` and `Str`.
  Nothing in the range can compile an expression over doubles.
- **Branch range.** **Read.** JVM offsets are a signed two bytes with no
  `goto_w`, Ark the same with no four-byte form, CPython's jump argument is one
  byte with no `EXTENDED_ARG`. Each is refused by name rather than truncated, so
  a long method is a refusal and not a wrong answer — and it is still a
  refusal.
- **Nothing raises.** **Read.** The forms have no exception, no try, no unwind.
  A zero divisor is caught by the *programs* comparing before they divide; the
  machine itself faults, and on the JVM `idiv` throws past us.
- **Six arithmetic operations and two comparisons.** `+ - * / %`, string
  concatenation, equality on numbers and on text. No ordering comparison, no
  bitwise operation, no shift, no logical and/or.

## 4. Correctness that is not clean yet

- **The own-parse key does not cover a `static inline` body.** **Read** —
  [VERDICT-6](VERDICT-6.md) and [src/surface.rs](../src/surface.rs) both name
  it. The route is in `src/` behind a warning: the published key covers the
  surface a unit *uses* and not the unit's own code, and a `static inline`
  function in a header carries its body into every includer. 020's byte gate
  caught 49 units served stale, then 4 more after the first fix. Principle 7
  says a recognition that is wrong is worse than one that is missing, so this is
  the most serious entry on this page.

## 5. The gap between a compiler and a better compiler

These are the project's own principles, not compiler features.

- **Principle 9 fails, measured.** The derivation wired into `librarian build`
  costs **387% of a compile** against a **74.8%** bar — loses by 5.2x. Two
  routes were measured that clear the bar and neither is in `src/`
  ([VERDICT-6](VERDICT-6.md)). The replay works and costs 6.15x the wall time
  to avoid 71.3% of the rebuilds.
- **Principles 1 and 2 are not wired.** **Read.** The machine Description is
  measured by `librarian assess`, and nothing shows a compiler consuming it:
  there is no cost model, so there is nothing for a measured machine to correct.
  A compiler is a target description plus a cost model, and this one has
  neither.
- **Principle 5, scheduling by real cost.** **Unmeasured.** No scheduler exists;
  physical cores against sibling threads, and an action's memory footprint, are
  not represented anywhere.
- **Principle 8, degrade never fail closed.** **Unmeasured.** No experiment has
  run with a cold catalogue, no network and an unaudited machine to see whether
  the build still completes.
- **No persistent compiler state across a build.** **Read** — listed in
  [CONCEPT.md](CONCEPT.md) under "does not exist", and still does not.
- **No vectorisation decisions.** Follows from having no cost model and no
  floating point.

## How this list is kept

A gap leaves this page when a command on this machine shows it closed, and the
command goes in the line that replaces it. A gap is never removed for being out
of scope: if it is somebody else's to fix, that is what the line says.
