# Gaps

What stops this being a better compiler. One list, so that no gap gets sorted
into "not ours" quietly.

Every line is marked **measured** (a command was run on this machine and the
output is quoted) or **read** (the tree or a verdict says so in its own words).
There used to be a third mark, **unmeasured** — nobody has asked — and a test
in `src/gaps.rs` now refuses it: every row here is asked by a command on every
run, so nobody-has-asked cannot be true of any of them. Three rows are read;
the rest are measured.

**AND EVERY LINE IS A QUESTION A COMMAND PUTS.** This page was prose, and prose
about a gap goes stale in both directions — a gap that was fixed merely looks
pessimistic, while a gap that came back is not on the page at all. So each gap
has an id, `src/gaps.rs` is the register, `tools/gaps.sh` asks every row of it,
and three tests in that file hold the three copies to each other: a gap here
with no probe fails a test, and a probe with no gap fails a test.

```
librarian gaps          the register: what, how we know, and what asks
bash tools/gaps.sh      the answers. Red by the number still open
ONLY=G-13 bash tools/gaps.sh    one gap
```

The suite is **red by the number of open gaps**, from its first run, the same
way `calculator` was red by ten and `emitter` by seven. There is no third
colour in this project and `src/harnesses.rs` says at length what the third
colour cost. A green run means this page is empty.

## Where it stands, 2026-11-29

**61 gaps. 6 closed.** Fifty-five of them were here when this page was asked a
different question — whether the *tests* had missed anything. They had, in five
ways; fixing them changed twelve probes, corrected fifteen marks and added six
rows. Each new row and each tightened criterion was run on 2026-11-29 before it
was written down. The suite has **not** yet been run end to end against the
sixty-one-row register, because that needs a rebuild.

### What the tests were missing

| | what nothing was asking |
| --- | --- |
| the C control | `cxx_agrees` had run C++ and C# past the real toolchain and found five wrong answers. C — the front end furthest along, with 32 constructs compiling — had never been run past it at all: every C probe judged our answer against `librarian 7`, which is our own expectation written down twice. Twenty constructs went through the new `c_agrees`, nineteen agreed, and one did not: **G-56** |
| criteria a wrong answer satisfies | **G-13** closed on *parsing*, which is the mistake G-12's own probe had already paid for. **G-29** closed on `%xmm`, where scalar doubles live, so it would have gone green the day floats landed with nothing vectorised. **G-36** counted section names, **G-38** counted symbols, **G-45** read a version number, **G-16** accepted any difference, **G-17** and **G-34** never ran what they built, and **G-25**, **G-26** and **G-55** closed on any output that did not say `usage`. All eleven are tighter, and every verdict held |
| whose cause it is | four rows were reporting another row's refusal under their own id. Two baselines per language answer that now, measured rather than asserted: the plain program compiles in all ten languages, and a local bound to a literal in seven of them |
| fifteen stale marks | thirteen rows said **read** and two said **unmeasured** while their probes had been running a command and printing its answer all along. The suite read that column off the register and never printed it, so nothing compared the two. It prints it now, and a test refuses `unmeasured` in a register every row of which is asked every run |
| five absent subjects | more than one translation unit (**G-57**), surviving a deep expression (**G-58**), what a compile costs in memory (**G-59**), whether this compiler is deterministic (**G-60** — closed on the day it was first asked, which is the point of asking), and the assignment statement this page had been claiming the front ends have (**G-61**) |

**The two new defects.** `-fsanitize=address` is worse than this page said: it is
accepted, the program **links**, and nine bytes written into an eight-byte
buffer run silently where the control reports a stack-buffer-overflow — so what
comes out claims to be sanitized and is not. And **180 nested parentheses end
the process with `STATUS_STACK_OVERFLOW`**, where the control compiles 1,600 of
them; 200 nested blocks do the same, so it is the recursive descent and not one
production. What it prints as it dies is `thread 'main' has overflowed its
stack` — the Rust runtime's line, with no file, no line and nothing an author
can act on.

**And one claim on this page turned out never to have been asked.** It said
these front ends have "no statements beyond print, assign and branch". Put as a
command, `n = 3 + 4` as a statement of its own was refused by **six of the ten**
— G-61, which was then closed on 2026-12-02 and is the only row on this page
that has been both found and fixed since the page was written.

**And two things turned out better than the page said.** tinyxml2.cpp does not
merely parse — it **compiles to assembly**, 3029 lines of somebody else's C++.
And this compiler is **deterministic**: two runs over one unit produce
byte-identical assembly and byte-identical objects.

### The sweep of 2026-11-28

The list was 29 until this page was asked for *every* gap that stops this being
a better compiler, and the sweep that followed — stage by stage down the chain
`librarian stages` prints, and construct by construct through the three front
ends that read real source — added **26 rows**. Each of the 26 was run before it
was written down.

**Five of those 26 are not refusals** (a sixth, in C, came a day later — G-56).
Everything else here is something this compiler will not do; these are five
things it *does*, wrongly, without a word:

| | what it does |
| --- | --- |
| G-49 | a C++ default member initialiser is ignored, so `struct B { int a = 3; }` prints whatever was in the stack slot |
| G-50 | C++ destructors run in declaration order instead of reverse |
| G-51 | a C++ reference member is never bound |
| G-52 | a C++ global object's constructor never runs |
| G-53 | two C# programs compile and then throw at run time |

They were found by running every construct through the real toolchain as the
control and comparing the two answers, rather than against what anybody
expected. Principle 7 is about recognition, and this is the same asymmetry one
layer down: a refusal costs an author a workaround, and a wrong answer ships.
Of the roughly ninety constructs asked, **C agreed with the control on all 19
of its comparisons** and C++ disagreed on four of fifteen.

**No C comparison was left behind as a probe**, though, and that is what the
audit of the next day found: `cxx_agrees` was in the suite and there was no
`c_agrees`, so every C row went on judging our answer against `librarian 7`.
When the helper was written on 2026-11-29, twenty constructs ran through both
compilers and one disagreed — **G-56**.

The other 21 new rows are the chain's own missing pieces: one target
architecture, no debug information, no warnings, one diagnostic per compile, no
assembler of ours, nothing dynamic, no Mach-O, no import directory on PE, four
containers each missing parts of its format, nobody else's test suite ever run
against us, and no query interface although the architecture says the query
path is the primary one.

**And three things turned out better than the page said.** Our C front end
compiles and runs 32 of 36 constructs asked of it, VLAs, varargs, inline
assembly, `setjmp` and `long double` among them. A compile is *faster* than the
control's — 0.95s against 1.8s for `-S` over libuv's `fs.c` — so compile speed
is not on this page. And the code we emit, 2.5x the control's instruction
count, runs at 1.3–1.7x its time at the same optimisation level rather than at
the order of magnitude that count suggests.

The earlier sweep of this same day moved four lines that had been written down
as facts from measurements made with the wrong flags: **G-12** (C, closed),
**G-13** (the cause is one production, not libstdc++), **G-24** (the cheap
route exists and is not the wired one) and **G-27** (closed). **G-08** was
added by those probes.

[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) is the research list — what we do not yet
know. This is the engineering list — what we know and have not built.

## 1. Seven of the ten front ends cannot read their own language

**Measured, 2026-11-28.** `librarian emit <language> <real file>` against a real
file of each language from this disk, median-sized, from
[reference-apps](../docs/LANGUAGES.md) and the sibling repositories:

| Gap | Language | Real file | What it said | And on 2026-12-03 |
| --- | --- | --- | --- | --- |
| G-12 | C | libuv `src/unix/*.c` | **closed 2026-11-28: all 33 units gcc compiles here, we compile** | unchanged |
| G-13 | C++ | tinyxml2 `tinyxml2.cpp` | **compiles to assembly**; libstdc++'s `<string>` does not — `template<typename>` | unchanged |
| G-14 | C# | aether-protocol `CallControlsTests.cs` | reads 37 lines, stops at line 38: `expected a name, found keyword "event"` | unchanged |
| G-01 | Rust | craft-libs `geometry.rs` | `` `#` is not a character this reads `` | `` `>` is not a character this reads `` — the sigil is read, the generic bracket is not |
| G-02 | Swift | xtool `AnisetteDataProvider.swift` | `` `:` is not a character this reads `` | `@` is still refused, and it is the one of the seven that is: the attribute sits on a declaration (G-10) |
| G-03 | Go | aether-protocol `pov_token.go` | `` `:` is not a character this reads `` | `:=` is read; **no real Go tree in the corpus**, so the row cannot be asked (G-08) |
| G-04 | Java | CircleOS `AudioPlaybackProgressBar.java` | `` `@` is not a character this reads `` | `@SuppressWarnings` is read; **no real Java tree** (G-08) |
| G-05 | Kotlin | `SpeechSelector.kt` | `` `:` is not a character this reads `` | `: Int` is read and checked; **no real Kotlin tree** (G-08) |
| G-06 | Python | AnyPS5 `stubgen.py` | `` `\u` is not an escape this reads `` | the continuation is read; the same file now stops on `` `\u` ``, which is the escape and not the splice |
| G-07 | ArkTS | `index.ets` | `` `:` is not a character this reads `` | `: number` is read and checked; **no real ArkTS tree** (G-08) |

**The file column moves and the refusal column moves with it**, because the
probe takes the median-sized file of that language in the corpus rather than a
file named here — so the Swift row read `App.swift` and `@` on one run and
`AnisetteDataProvider.swift` and `:` on the next. The names above are what the
run of 2026-11-28 read.

**What changed on 2026-12-03 is that line 1 is no longer as far as six of the
seven get, and not one of these rows closed.** That is the honest shape of it:
each row asks for a real file read **whole**, the sigil was only the first
thing in the way, and clearing it moves the refusal rather than removing it.
Rust gets past `#[allow(...)]` and stops on `>`; Python gets past the
continuation and stops on `\u` in a string literal. Four of them —  Go, Java,
Kotlin and ArkTS — have no tree in the corpus to be asked about at all, which
is G-08 and not a statement about those front ends. Swift is the one that still
stops on its own sigil, for a reason that is not the lexer's: `@` goes on a
declaration.

The refused character is the symptom. Behind it:

1. **G-09. The lexer refuses punctuation that is on nearly every real line —
   six of seven fixed, measured 2026-12-03, and the row is open on one.**
   `#` is Rust's attribute sigil, `@` is Swift's and Java's annotation sigil,
   `:` is Go's `:=` and Kotlin's and ArkTS's type annotation, `\` is Python's
   continuation. Each front end declares only the punctuation its own subset
   uses, which is correct — and the subsets were missing the one character
   their own language writes everywhere. Nine of the ten now compile **and
   run** their own sigil program for `librarian 7`: Rust's `#[allow(unused)]`,
   Java's `@SuppressWarnings`, Go's `n := 3 + 4`, Kotlin's `val n: Int`,
   ArkTS's `let n: number`, Python's trailing backslash, and C's `#define`,
   C++'s `[[maybe_unused]]` and C#'s `[System.Obsolete]`, which already did.
   **Swift is the one left and no character would fix it**: its `@` sits on a
   declaration, so this row waits on G-10.

   **Two of the five are a split and not an acceptance.** A Rust attribute
   that is read is read because reading it as nothing is true: `allow`, `deny`,
   `warn`, `forbid` and `expect` change which diagnostics a compiler emits, and
   this one emits none (G-37). Every other attribute is refused **by name**,
   because every other attribute changes the program — `cfg` deletes the item,
   `derive` writes an impl the file does not contain, `no_mangle` renames the
   symbol, `inline` asks for an optimiser (G-16). Java draws the same line by
   **retention**: `@SuppressWarnings` is `RetentionPolicy.SOURCE` and never
   reaches the class file, while `@Deprecated` and every framework's annotation
   are read at run time and we write none at all (G-45) — and `@Override` is a
   check with no supertype here to check against. The type annotations are
   **checked against the initialiser** rather than believed, because
   `val n: String = 4` does not compile in Kotlin either.
2. **G-10. No declarations.** One `main` and nothing else: no second function,
   no class, struct or enum, no imports, no modules, no visibility. Adding the
   characters above moved the error from line 1 to line 8, which is now
   measured rather than predicted: `>` for Rust, `\u` for Python. **Measured**
   — and the probes turned up that it was narrower still: **there was no local
   initialised from a literal.** `let mut n = 0` was `expected String, found 0`;
   `let n = 0;` in ArkTS was `expected print, found let`; `int n = 0;` in Java
   was `expected System, found int`. **That half closed with G-61 on
   2026-12-02**, and six of the seven now take a type annotation on such a
   local as well. What is left is the declarations proper — and **G-02 sits on
   top of this row**, because Swift's attribute sigil has nothing to attach to
   until there is a declaration to put it on.

   **Measured again on 2026-11-29, and the blanket version of that claim was
   wrong.** The plain program — the calculator shape — compiles and runs in
   **all ten** languages, and a local bound to a literal compiles in **seven**:
   it was refused only by Rust (``this `let` wants a name, found `7` ``), Go
   (`` `var n` wants `int` or `string`, found `=` ``) and ArkTS
   (`` expected `print`, found `let` ``). So the page used to say that the
   probes for G-18, G-19, G-21 and G-22 all stop before reaching their own
   subject, and that was true for three languages of seven and not for the
   rest. **Since G-61 closed on 2026-12-02 it was true for one**, Go, whose
   form is `n := 0` — and **since 2026-12-03 it is true for none**: Go reads
   `:=`, so a local bound to a literal compiles in **all ten**. The rows above
   it moved up with it, which is in each of their lines below — and **G-18, the
   first of those four, closed on 2026-12-02 and G-22 on 2026-12-03**, so of
   that list only G-19 and G-21 are still rows about a subject some of their
   programs do not reach.
   Each of those rows compiles both baselines and names the cause in its own
   answer — `[the lexer, G-09]`, `[a local bound to a literal, G-10]`, or
   nothing, meaning the construct itself. **G-46** — what an Ark record can
   hold — used to be unreachable through our own front end for the same reason:
   a field is written `v: number` and `:` was not a character the ArkTS lexer
   read. It is now, so that row's refusal is about records rather than about a
   colon, and what it says next has to be measured rather than carried over.
3. **G-11. No type system.** Two types, `Int` and `Str`. No arrays, no structs,
   no generics, no nullability beyond Kotlin's and Swift's unwrap syntax being
   recognised and ignored. **Read.**
4. **G-61. CLOSED, measured 2026-12-02.** All ten front ends take
   `n = 3 + 4` as a statement of its own, and the seven that refused it two
   days earlier now compile **and run** the program for `librarian 7`. It had
   been refused by six of the ten: Go and Java reached it and refused it
   (`` expected `print`, found `n` ``, `` expected `System`, found `n` ``);
   Rust, Swift and Kotlin refused the **mutable binding** it needs before
   getting that far; ArkTS refused the binding outright. This entry used to
   claim they all had assignment — "no statements beyond print, assign and
   branch" — and nothing had ever put that sentence to a command.

   **What closing it took, because the shortcut here is instructive.** An
   assignment writes storage that already exists. A front end over the
   register form could instead point the name at the expression's own
   register and emit nothing at all: that passes in straight-line code, and
   `RegisterProgram::check` refuses it by name the moment the assignment is
   inside a branch — *written only on a path a jump can skip* — because on
   the other path the name holds whatever the frame did. So the form gained
   `RegOp::Move`, the variable's register never changes, and `src/missing`'s
   G-61 test asks for that operation rather than for the program compiling.
   Rust, Swift, Kotlin and ArkTS gained the mutable keyword they had never
   read — `let mut`, `var`, `var`, `let` — and **assigning to the immutable
   one is refused by name** in each, which is what those four languages do:
   `` `n` is a `let` constant and cannot be assigned to ``. The row stays on
   this page and is asked every run, by the same rule G-12, G-27 and G-60 are:
   a closed row deleted the day it goes green is a regression nobody will
   see.
5. **No loops at all** — G-18 in §3, because the gap was in the lowered forms
   as much as in the front ends. **Closed 2026-12-02**, the day after the
   assignment underneath it, and §3 says what it took.

**G-08. And the test set does not cover the claim.** **Measured** — the corpus
at `repos/reference` holds a real tree for five of the ten languages (C in
libuv, C++ in AnyPS5 and re2, Rust in craft-libs and craft-launcher, Swift in
xtool, Python in AnyPS5) and none at all for **C#, Java, Kotlin, Go and ArkTS**.
Five of the ten can therefore only be asked about code written here, however
good the front end gets — and a question that cannot be asked is the shape of
every false green this project has had. The table above reaches those five
through the sibling repositories, which are not a declared corpus and move.

**C#, C and C++ are a different case and should not be counted with the seven.**
Those three have real compilers in this tree (`crate::cs`, `crate::cc`,
`crate::cxx`) that read real source and stop on a named construct rather than a
character.

## 2. The three real compilers, and what stops each

- **G-12. C: CLOSED, measured 2026-11-28.** This line said five units were
  ours to fix: `CPU_SETSIZE`, `IOV_MAX` and `CLONE_VM` not declared, a struct
  member lookup (`uv_loop_s.poll_fds`), and an incomplete `struct mmsghdr`.
  Asked as a command — `librarian cc -S` against `cc -S`, both sides emitting
  assembly, over all 50 of libuv's unix units — gcc compiles **33** on this
  host and **we compile all 33**, those five among them. The other 17 want
  headers for aix, darwin, the BSDs, haiku, os390, qnx or hurd, and **gcc
  refuses them too**. `fs.c` is 37,000 tokens and ~400 headers and comes out as
  19,798 lines of assembly.

  The row stays in the register and is asked every run. A closed gap deleted
  the moment it goes green is a regression nobody will see.

  **And the first version of this probe closed it for the wrong reason**, which
  is worth recording: it ran `-fsyntax-only` on both sides, and parsing a unit
  is not generating code for it. It would have closed on the easier question
  whether or not the real one was passing.
- **G-30. C: four constructs, named.** **Measured 2026-11-28** by compiling and
  *running* 36 constructs with the toolchain's own include path. Four do not
  work: assigning to or taking the address of a **bit-field** (`not
  implemented`, by name), **`_Generic`** (`` `int` cannot start an
  expression ``), **`_Alignas`** (`` expected `;`, found `int` ``) and
  **`_Complex`**, which dies inside glibc's own `bits/cmathcalls.h`. The other
  32 compiled and printed the right answer, including VLAs, varargs with
  `va_arg`, inline assembly, `setjmp`/`longjmp`, `long double`,
  struct-by-value, designated initialisers, `_Thread_local`, `_Static_assert`,
  bit-field *reads*, function pointers and file I/O through the real `stdio`.
- **G-13. C++: an unnamed template parameter.** **Measured 2026-11-28, and the
  line this replaces was wrong in both halves.** It said any real file stops on
  its first standard include and quoted a `<cctype>` error. Asked as a command:
  `<cctype>` and `<limits>` **read right through**, and tinyxml2.cpp — 3029
  lines of somebody else's C++ — **compiles to assembly** once the project's own
  include root is passed. That last word is stronger than it was: this probe ran
  `-fsyntax-only` until 2026-11-29, which is exactly the easier question G-12's
  first probe was caught asking, and it would have closed this row on the day
  libstdc++ merely *parsed*. What does not read is a template parameter with no
  name:

  ```
  <string>                   bits/memoryfwd.h:64:20: expected a name, found `>`
                             template<typename>
  <vector> <map> <algorithm> bits/cpp_type_traits.h:76:16  template<bool>
  <memory>                   bits/memoryfwd.h:64:20
  ```

  One production, and it is in front of everything in libstdc++ that matters.
  re2's files are a separate question and not ours: they stop on
  `absl/base/macros.h: no such file`, a dependency nobody vendored here.
- **G-31. C++: four everyday constructs refused.** **Measured.** A **lambda**
  (`` `[` cannot start an expression ``), **`nullptr`** assigned to a typed
  pointer (`cannot convert void* to int*`), **multiple inheritance** (`not
  implemented`, by name) and **brace initialisation of an aggregate** (`no
  constructor of S takes 2 argument(s)`). What does work, compiled and run:
  classes with methods, constructors and destructors, single inheritance,
  `virtual` through two levels, overloads, references, default arguments,
  namespaces, `new`/`delete`, function *and* class templates with two
  instantiations, member templates, `auto`, range-`for`, `constexpr`, operator
  overloading, `enum class`, `static` members, `static_cast` chains and
  `try`/`catch` with a throw.
- **G-14. C#: `event`.** **Measured.** 37 lines of real C# read, then
  `expected a name, found keyword "event"`. (Previously recorded as stopping on
  top-level statements, which has since been passed.)
- **G-32. C#: five constructs refused.** **Measured** by emitting and running
  on the real .NET runtime: an **interface** call (`cannot convert #1 to #0`),
  a field of a **generic** class (`#0<int>.V cannot be assigned: no setter`),
  an **array initialiser** `{ 3, 4 }`, **LINQ** and **`async`**. Methods,
  properties, instance fields, lambdas, `switch`, `for`, `try`/`catch` and
  string interpolation all ran.
- **G-15. `emit` passes no include path.** **Measured 2026-11-28:**
  `emit:1:2: stdio.h: no such file on the include path`. Through that entry
  point every real C and C++ file dies on its first `#include`. `librarian cc`
  takes `-I` and `-isystem` and works. A wiring gap in one command, not a
  compiler gap — but it is the command the ten-language gate calls, and it is
  why all ten calculators declare `printf` themselves.
- **G-58. A deep expression kills the process instead of refusing the file.**
  **Measured 2026-11-29.** 160 nested parentheses compile; **180 end the process
  with `STATUS_STACK_OVERFLOW`**, saying `thread 'main' has overflowed its
  stack` and nothing else — no file, no line, nothing an author can act on —
  and 200 nested *blocks* do the same, so it is the recursive descent itself and
  not one production.
  The control compiles 1,600 of them. Every other malformed input asked about
  answers properly: a truncated file is `end of file cannot start an
  expression`, an unterminated string and an unterminated comment are named by
  line and column, and 512 random bytes are `stream did not contain valid
  UTF-8`. A crash is the one answer a compiler may not give, because there is
  nothing in it for the author to act on; the row closes on a compile *or* a
  message.

## 3. The code the compiler generates

- **G-33. One target.** **Measured:** `--target=aarch64-linux-gnu` is
  `this compiler emits x86-64 System V only, and aarch64-linux-gnu is not it`.
  Refusing by name is the right behaviour — emitting x86 for a command line
  that asked for aarch64 is an object that links and crashes — and it is still
  a gap, because **aarch64 is the architecture of every device this project is
  being built for**, and one target is also why one encoder serves Rust, Swift
  and Go.
- **G-16. No optimiser.** **Measured.** `-O0`, `-O1`, `-O2`, `-O3`, `-Os` and
  `-Ofast` all produce assembly byte-identical to no flag at all. The driver's
  own comment says why: every `-O`, `-W`, `-f`, `-g`, `-m` and `-std=` is
  accepted and ignored, "so the driver can stand in for cc in an existing
  command line", and each one that would change the output has to become a fact
  in the identity before it is honoured. The probe now wants `-O2` to produce a
  **shorter** file rather than merely a different one: `-O2 changed the output`
  would have closed this row for an optimiser that made the code worse.
- **G-34. We emit two and a half times the instructions.** **Measured:** libuv's
  `fs.c` is **19,798** lines of assembly here against the control compiler's
  **7,894** with no optimisation flag and **6,130** at `-O2`. And **`as`
  assembles it**, which the probe now requires: a line count on its own would
  have closed this row for assembly the assembler refuses, which is a shorter
  file and not a better compiler.
- **G-35. Gate 3's second axis had no gate.** The benchmarking gate says
  measure the cost of compiling *and* the speed of the result; the second half
  was "satisfied by construction" while nothing here generated code, and this
  tree generates code now. **Measured, two shapes, three runs:** an arithmetic
  loop runs at **1.3–2.1x** the control compiler's time at the same level and
  2.8–3.7x its `-O2`; a call-and-memory loop at **1.4–1.7x** the same level and
  **11–15.2x** its `-O2`. The spread across runs is the machine's, not the
  compiler's, which is why the probe carries a 10% margin: the bare comparison
  said `1009 ms against 1075` in one run and `1166 against 807` in the next,
  and a gate whose verdict flips manufactures both a false pass and a false
  failure.
- **G-17. No register allocator on the Rust/Swift/Go path.** **Measured** —
  five frame references for a two-argument function, and
  [src/x64.rs](../src/x64.rs) says so in its own header too: every virtual
  register gets eight bytes in the frame and the machine registers are scratch.
  "Correct, and slower than it needs to be." G-34's line count is what that
  costs on the C path. The probe also **runs** the same function now, because
  "no frame slot" alone would close this row for an allocator that produced
  wrong code — and §4 is five rows of exactly that failure elsewhere.
- **G-36. No debug information.** **Measured:** `-g` is accepted and the object
  has **zero bytes of `.debug_info`** in **zero** debug sections, where the
  control compiler's has nine. The bytes are what the probe reads now: a count
  of section names closes on an empty section, which is a header with no line
  table in it and nothing a debugger can use. The class
  files we write carry no LineNumberTable either, so a crash in our output has
  no line where javac's has `T.java:2`. Nothing we produce can be stepped
  through in a debugger.
- **G-37. No warnings.** **Measured:** `-Wall -Wextra` over an unused local and
  an assignment inside an `if` produces nothing where the control compiler
  gives two warnings.
- **G-38. Hardening and sanitizers are accepted and ignored — and it is worse
  than that.** **Measured 2026-11-29 with a program that really breaks the
  rule:** nine bytes written into an eight-byte buffer. `-fsanitize=address` is
  accepted, the program **links**, and the overflow **runs silently**, where the
  control compiler's build of the same source reports a stack-buffer-overflow.
  `-fstack-protector-all` puts no `__stack_chk` symbol in the object where the
  control puts one. The old probe compiled a program that wrote `b[0]` of eight
  bytes — nothing to catch — and then counted symbols, so it was measuring the
  flag and not the protection. A command line asking to be protected is
  answered yes, given nothing, and handed a binary that claims to be
  sanitized: the shape of defect principle 7 is about, one layer past a
  refusal.
- **G-39. One diagnostic per compile.** **Measured:** a file with three
  independent undeclared names reports one of them and stops, so an author
  fixes errors one compile at a time. The one it reports carries the source
  line and a caret, which is more than many compilers give.
- **G-18. No loops: CLOSED, measured 2026-12-02.** All ten languages compile
  **and run** a loop — `while (n == 0) { n = 3 + 4; }` in each one's own
  spelling, Go's `for` and ArkTS's `===` included — and print `librarian 7`.
  The row stays on this page and is asked every run, by the same rule G-12,
  G-27, G-60 and G-61 are.

  **What it took, in the order the work had to happen.** The stack form gained
  `Op::While`, and the thing to know about it is that it **holds its
  condition** as well as its body: a condition computed once outside the loop
  is a test of the value the variable had *before* it, which the body cannot
  change, so every such program spins while looking right on the page. The
  register form gained **no operation at all** — it has had labels and jumps
  since it was written — and what changed is `RegisterProgram::check`, which
  refused a backwards jump *by name*. It no longer does, and the forward
  reasoning it already had survives intact: a backwards jump cannot step over
  a write, which would need `k < j < t <= k`; all it can do is run a stretch
  **again**, and running an instruction twice cannot unwrite a register. That
  argument holds only for a loop entered at its top, so the check now
  **refuses** a jump that lands inside a loop past its top rather than
  assuming no front end writes one. The three bytecode encoders each needed
  their own way back: CPython has a separate opcode carrying a **positive**
  distance (`JUMP_BACKWARD`, 140, read out of 3.12.3 beside a disassembly of
  the interpreter's own loop, which it writes with the condition twice to save
  a jump — this encoder writes it once), while the JVM and Ark both take a
  signed offset and needed no new instruction. The class file **stays at
  version 49**, where the old inference verifier works a loop's frames out by
  iterating instead of wanting the StackMapTable at every branch target that
  G-45 records as missing.

  **The history, because the rungs are the point.** On 2026-11-29 Java and
  Python reached the loop keyword and refused it, Swift and Kotlin stopped at
  the mutable binding a counter needs, and Rust, Go and ArkTS stopped lower
  still, at a local bound to a literal — and all seven were also missing the
  assignment a loop body needs, which was G-61. With G-61 closed, six of the
  seven reached the loop keyword itself and refused that, Go alone still
  carrying `[a local bound to a literal, G-10]`. G-61 had to close first for
  the reason the program shows: **a loop body assigns to the variable its
  condition reads**, so there was no loop to have until there was an
  assignment. (Our C compiler is a different path and loops there compiled and
  ran all along — see G-30.)
- **G-19. No floating point.** **Measured** the same way. The two lowered forms
  carry `Int` and `Str`; nothing in the range can compile an expression over
  doubles. (Again: the C path does, including `long double`.) **Re-measured
  2026-12-02, and this row moved up a rung with G-61 as the loop did:** six of
  the seven now name the **decimal point itself** — `` expected `;`, found `.`
  ``, `` expected `print`, found `.`` — where they used to stop at the binding
  in front of it. Go is the exception and names its type list, `` `var d` wants
  `int` or `string`, found `float64` ``, which is still the rung below.
- **G-20. Branch range.** **Measured for CPython, 2026-11-28:** a branch with
  200 statements in one arm is `a jump further than 255 instructions, which
  needs EXTENDED_ARG and this encoder does not write one`. **This page named
  the wrong cause for the other two machines until 2026-11-29**: it said they
  stop at `int n = 0;`, which is G-10. They did not — Java took the declaration
  and stopped at the **assignment** in the branch arm, which was G-61, and
  ArkTS stopped at the binding.

  **Re-measured 2026-12-02, with G-61 closed, and the Ark limit is now a
  measurement rather than a blocked arm.** Java's long branch COMPILES: the
  arm is within the signed two-byte offset the JVM has, so that machine's own
  limit is still read rather than measured. ArkTS reaches a different limit
  altogether and names it — at 5,000 statements, `more than 256 inline-cache
  sites, which needs the wide form of these instructions`, which nothing had
  ever seen because the arm had never got that far. What is read rather than measured for those two
  machines: JVM offsets are a signed two bytes with no `goto_w`, Ark the same
  with no four-byte form, CPython's jump argument is one byte with no
  `EXTENDED_ARG`. Each is refused by name rather than truncated, so a long
  method is a refusal and not a wrong answer — and it is still a refusal.
- **G-21. Nothing raises.** **Measured.** The forms have no exception, no try,
  no unwind. A zero divisor is caught by the *programs* comparing before they
  divide; the machine itself faults, and on the JVM `idiv` throws past us.
  **Re-measured 2026-12-02:** three of the four virtual-machine languages now
  reach the `try` keyword itself and refuse that — `` expected `System`, found
  `try` ``, `` expected `print`, found `try` `` — where Java's answer used to
  carry `[an assignment, G-61]`. Kotlin's carried `[the lexer, G-09]`, and
  correctly: its `catch (e: Exception)` needs a `:`. **Re-measured 2026-12-03,
  after the Kotlin lexer gained `:`: all four now name the keyword** —
  `` expected `println`, found `try` `` — so this row is about raising rather
  than about a colon, which is what the ladder was for.
- **G-22. Only six arithmetic operations and two comparisons: CLOSED,
  measured 2026-12-03.** All ten languages compile **and run** a program built
  from the everyday operators — `<`, `&&`, `&`, `|`, `<<` and `!=` — and print
  `librarian 7`. The row stays on this page and is asked every run, by the same
  rule G-12, G-27, G-60, G-61 and G-18 are. **`||` is still not read**, by
  name, in all seven of the front ends written here.

  **Four new operations per lowered form and no more.** `LtInt`, `AndInt`,
  `OrInt`, `ShlInt` on the stack side; `Lt`, `And`, `Or`, `Shl` on the
  register side. **`!=` is not a fifth**: a comparison leaves 1 or 0, so
  `x == 0` over its result is exactly its opposite, and both forms lower `!=`
  that way. The alternative was four more opcode numbers to be verified
  against four machines, for an operation that is already expressible.

  **The two forms part company on `&&`, and that is the finding.**
  Short-circuiting is control flow, not arithmetic — `n != 0 && 7 / n == 1` is
  correct Java and a division by zero in a compiler that evaluates both sides.
  So the stack form gained `Op::AndAlso { rhs }`, structured like `If` and
  `While`, holding the right side as its own list of operations; and the
  register form gained **nothing**, because it already has jumps. The three
  front ends that use it write the destination to 0, jump out on a false left
  side, jump out on a false right side, and write 1 on the fall-through — the
  zero going in **before** the first jump, because `RegisterProgram::check`
  refuses a register written only on a path a jump can skip. Two tests in
  `crate::lowering` assert the same program with and without that leading
  write, so the guard is shown refusing as well as accepting.

  **No two of the seven precedence ladders are the same.** Java's `&` is
  looser than `==`; Rust's and ArkTS's are tighter. Go has five binary levels
  and puts `|` with `+` and `&` and `<<` with `*`. Swift puts `<<` **above**
  multiplication, in its own `BitwiseShiftPrecedence` group. Kotlin has no
  bitwise operators at all: `and`, `or` and `shl` are infix **functions** that
  bind tighter than a comparison. Python's `and` sits below the comparisons
  and above nothing else in this set. And Rust's `if` is an **expression**, so
  closing this row there meant reading `let n = if c { a } else { b }` —
  which emits one dead store, a zero before the branch, because both arms
  write on paths a jump can skip and loosening that guard is the more
  expensive of the two.

  **A chain is refused by name in all seven**, each citing its own language's
  rule: Python chains (`a < b < c` means `a < b and b < c`), JavaScript and
  ArkTS read left to right and coerce, Rust and Swift are non-associative,
  and Java and Go reject `bool < int`. Refusing with the language's own reason
  is the difference between a limit and a bug.

  **And the four Ark opcodes were read back off `ark_disasm`, not inferred
  from the run.** `3 | 4` and `3 ^ 4` are both 7, so a program that prints
  `librarian 7` cannot tell `or2` from `xor2`. The disassembler answered
  `less`, `shl2`, `and2` and `or2`. CPython's three came out of
  `dis._nb_ops` in the target 3.12.3 for the same reason — there is no formula
  to guess them with, since `==` is 40 where arithmetic on `cmp_op` would give
  32 — and a control a wrong answer cannot satisfy,
  `(6 | 3) + (6 & 3) - 2 + ((1 << 3) - 8)`, was run in all seven to separate
  `|` from `^`, `&` from `^` and `<<` from `>>`.

  **One thing this front end does that Java does not**, set down rather than
  left to be found: `3 & 1 == 1` is accepted here and refused by javac. The
  precedence is read correctly — the equality is emitted first — but `int &
  boolean` is a type rule, and neither lowered form has a boolean to refuse it
  with. A truth value **is** an integer in both of them, which `Op::EqStr`
  says in as many words. That belongs to G-11, which is the row about the type
  system.
- **G-29. No vectorisation decisions.** **Measured:** 100 lines of scalar
  assembly for the loop every vectoriser is measured on, with not one SSE
  register in it. Follows from having no cost model and no floating point. The
  probe looks for a **packed operation** now — `%xmm` was in that pattern, and
  scalar doubles live in `%xmm`, so the day G-19 closes this row would have gone
  green with nothing vectorised at all.

## 3b. The assembler, the linker and the host

`librarian stages` reads the chain from the processor backwards: the last step
that is ours is a linker for five of the ten languages and a container for the
other five. These are the rows where that step is not ours, or not finished.

- **G-40. The assembler is not ours.** **Measured.** `-c` spawns `as`, which is
  a declared decision — emitting assembly is where a compiler's own work ends —
  and it is still a dependency: pointed at a path with nothing at it, `-c`
  produces no object. On **Windows, the host this tree is developed and built
  on, there is no `as` at all**: `librarian cc -S` writes 39 lines of assembly
  and `-c` is `could not run as: program not found`. That is why every suite
  needing an object runs in a distro, and why `tools/librarian-via-windows.sh`
  exists.
- **G-57. No program can be built from more than one translation unit.**
  **Measured 2026-11-29.** Two sources on one command line are `more than one
  input file`, and so are two **objects** handed to the same command — so
  neither route a Makefile uses exists, and every program this compiler can
  build is one file long. The 394 programs in `src/cc/check.sh` are each a
  single unit, which is why nothing had noticed. This is the same refusal G-41
  reports for a `.so` named as an input: one driver decision, three
  consequences.
- **G-41. Nothing dynamic, and no library by name.** **Measured:** `-shared`,
  `-pie` and `-lm` are all `unknown option`, and a `.so` named as an input is
  `more than one input file`. So no shared object can be produced, nothing can
  be built as a position-independent executable on purpose, and every library
  has to arrive as a path. What `crate::elf` links is static glibc, which is
  what the 394 programs in `src/cc/check.sh` are.
- **G-42. PE has no import directory.** **Read** — `crate::linker::PROTOCOLS`
  and `librarian stages` both say it: a freestanding object linked by us
  produces a PE that runs and exits with 7, but with no import directory
  nothing can call into a DLL, so nothing using the C library links on Windows
  and `cc::driver` hands that link to `link.exe`. Our own register names this as
  the whole remaining distance on the system protocol.
- **G-43. No Mach-O.** **Read** — nothing in the chain writes one, and the two
  protocols are the system linker's ELF/PE and Go's own. Of the five languages
  that reach machine code, none can be built for an Apple platform, and
  **Swift is one of the five**.
- **G-44. No dependency output.** **Measured:** `-MM` and `-MD` are unknown
  options, so this compiler cannot be dropped into a Make or Ninja build that
  asks it what a unit reads — although `-H` answers the same question in another
  format, and that list is what a unit's identity is built from.

## 3c. The four containers

Five languages end at a container rather than a linker, and each container is
written here to the depth one program needs.

- **G-45. The class file is pinned at version 49.** **Measured:** `javap -v` on
  what we emit reports `major version: 49` and one attribute beside `Code` —
  `SourceFile`, and the class **runs on a real JVM**, which the probe now
  requires: a version number read out of a container says nothing about whether
  a verifier will load it. javac on this host writes **65** with a
  LineNumberTable. The
  pin is not a choice about compatibility: a missing `StackMapTable` is fatal
  from 50 onwards, where the verifier demands frames instead of inferring them,
  so **one unwritten attribute is holding the class-file version**. Generics,
  annotations, inner classes and the module system are not written either.
- **G-46. An Ark record holds methods and nothing else.** **Measured** — the
  command runs and the answer is a refusal, which is the honest mark for it:
  no fields, literal arrays, annotations, debug information or line number
  programs, and a code item carries no try blocks. The probe could not reach
  this through our own front end — a field is `v: number` and `:` was not a
  character the ArkTS lexer read — so it compiles the plain ArkTS program too
  and **prints the attribution** rather than leaving it in a sentence here for
  a reader to find. **Re-measured 2026-12-03, after the ArkTS lexer gained
  `:`: the attribution is gone and the refusal is about records** —
  `` a record with a field: expected `print`, found `class` `` — so what stands
  between this row and an answer is a class declaration, which is G-10.
- **G-47. The `.pyc` covers one range of layouts.** **Measured** — the probe
  asks for another version and is refused; the layout detail is read from the
  tree. The 3.11 to 3.13 code-object layout and marshal 4 only; 3.8 to 3.10
  order `qualname`, `localsplusnames`, `localspluskinds` and `exceptiontable`
  differently and are refused by name rather than written wrongly. Nothing on
  the command line can ask for a version other than the host's. Byte-identical
  output is deliberately not the bar, for a reason that is a finding rather
  than a shortfall: CPython writes a back-reference wherever an object's
  refcount is above one, which depends on interning inside a running
  interpreter.
- **G-48. Nothing here writes a Go object.** **Measured:** `emit go` produces
  an ELF executable, not the `ar` archive holding `__.PKGDEF` and `_go_.o` that
  `go tool compile` writes and that a `go build` eats — so what we compile
  cannot enter a Go build, and the objects our own Go linker is given still
  come from Go's compiler. **Read**, from the same register: cgo is untried, the
  image carries no DWARF and no ELF section headers so a debugger sees bare
  addresses, and **5,562 symbols in the writable region carry no Go type**, so
  `crate::gogcprog` cannot describe their pointers and the collector will treat
  those words as scalars — a liveness bug under memory pressure rather than at
  start-up.

## 4. Correctness that is not clean yet

**Six of these seven rows are programs this compiler accepts and gets wrong.**
Found by running each construct through the real toolchain as the control and
comparing the two answers: our output against the control's on the same source,
never against an expectation of mine. Five were found in C++ and C# on
2026-11-28; the sixth is C, and it was found the moment the same method was
pointed at C for the first time, a day later.

- **G-49. A C++ default member initialiser is ignored.** **Measured.**
  `struct B { int a = 3; int b = 4; };` compiles, runs, and prints whatever was
  in the stack slot — `-1672729371` on one run, `32765` on another — where g++
  prints 7. Six shapes were asked and every one is silent: in a base class
  alone, in a derived class alone, in both, with an explicit constructor
  present, and with a virtual destructor present. A constructor initialiser
  list works, which is what makes this quiet: the C++ that was written before
  2011 is right and the C++ everybody writes now is wrong.
- **G-50. C++ destructors run in declaration order.** **Measured.** Two objects
  in one scope print `~1 ~2` here and `~2 ~1` under g++, which is the order the
  language guarantees and the order every RAII idiom depends on.
- **G-51. A C++ reference member is never bound.** **Measured.**
  `struct S { int &r; S(int &x) : r(x) {} };` compiles and then reads
  uninitialised memory through `s.r`: `-2084639172` where g++ says 7.
- **G-52. A C++ global object's constructor never runs.** **Measured.** A
  file-scope `S g;` whose constructor sets a field to 7 leaves it `0`, so
  nothing in `.init_array` is being called. (In C, `__attribute__((constructor))`
  *does* run — the C path is not the one with this defect.)
- **G-53. Two C# programs compile and throw.** **Measured** on the real .NET
  runtime: a `List<int> { 3, 4 }` initialiser throws
  `ArgumentOutOfRangeException`, and a plain `struct` value throws
  `NullReferenceException`. The compiler said yes and the runtime could not run
  what it was given.
- **G-56. The C comma operator does not yield a variable.** **Measured
  2026-11-29**, in the first twenty C programs ever run past the control
  compiler. `int i = 7; int j = (5, i);` compiles, runs and prints a stack slot
  nobody wrote — `624517932` on the run that found it — where the control prints
  7. It is the **read** and not the operator: `(3, 7)` is right, `(i, 5)` is
  right, a comma in a `for` header is right, and a post-increment in an
  initialiser is right. Nineteen of the twenty constructs agreed, struct copy
  and return-by-value, padding, unsigned wraparound, sign extension, negative
  division and modulo, shifts, switch fallthrough, static locals, function
  pointers, recursion, unions, multidimensional arrays, pointer difference,
  global initialisers and enums among them.
- **G-23. The own-parse key does not cover a `static inline` body.** **Measured**
  — the probe builds a unit twice with only the body changed and the unit is
  recognised anyway. [VERDICT-6](VERDICT-6.md) and
  [src/surface.rs](../src/surface.rs) name it too. The route is in `src/` behind a warning: the published key covers the
  surface a unit *uses* and not the unit's own code, and a `static inline`
  function in a header carries its body into every includer. 020's byte gate
  caught 49 units served stale, then 4 more after the first fix. Principle 7
  says a recognition that is wrong is worse than one that is missing, and that
  asymmetry is why the five rows above are in this section rather than under
  "the code we generate".

## 5. The gap between a compiler and a better compiler

These are the project's own principles, not compiler features.

- **G-24. Principle 9: the cheap route is not the wired one.** **Measured
  2026-11-28, and this is a sharper statement than the line it replaces.** The
  387% figure is read from [VERDICT-6](VERDICT-6.md) and belongs to the
  derivation `librarian build` uses by default. Asked as a command, over
  libuv's `fs.c` with a cold catalogue: **the own-parse derivation's
  bookkeeping is 6.1% to 9.8% of the compile it followed** over five runs —
  comfortably under the **74.8%** bar, which is the rate above which no hit
  rate can pay. And `build-c` **still derives with `ast-json` by default**, a
  route that needs a clang this host has not got. So the gap is not that no
  route clears the bar: it is that the one that does is not what the product
  reaches for. The replay works and costs 6.15x the wall time to avoid 71.3% of
  the rebuilds.
- **G-25. Principles 1 and 2 are not wired.** **Measured** — the machine is
  measured by `librarian assess` and then the binary is asked what a unit will
  cost on it, and there is no such command. There is no cost model, so there is
  nothing for a measured machine to correct. A compiler is a target description
  plus a cost model, and this one has neither.
- **G-26. Principle 5, scheduling by real cost.** **Measured** — the binary is
  asked for a plan over the work it is about to do and has no such command. No
  scheduler exists; physical cores against sibling threads, and an action's
  memory footprint, are not represented anywhere.
- **G-59. Nothing measures what a compile costs in memory.** **Measured
  2026-11-29.** One layer down from G-25: the machine's memory is measured and
  no command reports the peak of a **compile**, so there is no figure to
  schedule against, to compare between routes, or to notice growing. The
  control peaks at **41,236 to 41,408 KiB** on libuv's `fs.c` over three runs —
  quoted as a range because a single figure from one run is the mistake G-35
  paid for. Principle 2 is a cost
  model; a cost model with no memory term cannot answer the only question that
  decides how many units may run at once.
- **G-27. Principle 8, degrade never fail closed: CLOSED, measured
  2026-11-28.** `librarian build-c` under a published policy, with a cold
  catalogue, an unmeasured machine and `http_proxy` pointed at a closed port,
  **completed and produced its object**. What the probe asks is one unit
  through the one route that spawns no compiler but ours; a build of a whole
  tree with a dead network is a larger question and this is not it. The row
  stays in the register and is asked every run.
- **G-28. No persistent compiler state across a build.** **Measured** — the
  same unit is compiled by two `cc-batch` processes sharing one row directory
  and the second one parses it again. Listed in [CONCEPT.md](CONCEPT.md) under
  "does not exist", and still does not. `--share-headers` replays what this
  compiler preprocessed for the next unit in the same run; a second run starts
  from nothing.
- **G-54. Nobody else's tests have ever been run against this compiler.**
  **Read** — all 17 suites in the register are ours, and the 394 programs
  `src/cc/check.sh` compiles and runs are 394 programs we wrote. No published
  conformance suite, none of gcc's torture tests, and no random program
  generator has been pointed at any of the three real front ends. Every wrong
  answer in §4 was found by a sweep somebody had to think of, which is exactly
  the kind of coverage an outside suite does not depend on.
- **G-55. No query interface.** **Measured** — the binary is asked for the
  editor-facing query the architecture describes and has no such command.
  [ARCHITECTURE.md](ARCHITECTURE.md) says the query path is primary and the
  batch path a caller of it, because an editor's language server is a query
  interface over a program and that is the shape the concept already implies.
  Every command here takes a file list and answers about the whole of it;
  nothing answers a question about one position in one file.
- **G-60. Nothing had asked whether this compiler is deterministic: CLOSED,
  asked for the first time 2026-11-29.** Two runs over one unit produce
  byte-identical assembly and byte-identical objects. This is a gap in the test
  set rather than in the compiler — the same shape as G-08 and G-54 — and the
  kind that is only ever found by asking, which is why it is on this page
  closed rather than absent. One unit through one route is not a whole tree, so
  the row stays in the register and is asked every run.

## How this list is kept

A gap leaves this page when a command on this machine shows it closed, and the
command goes in the line that replaces it. A gap is never removed for being out
of scope: if it is somebody else's to fix, that is what the line says.

The command is `tools/gaps.sh`, and it is part of `tools/all.sh` like every
other suite. What it asks of each gap is narrower than the gap itself — a probe
shows the gap is still there, not that the feature behind it is finished — so
the day one closes, its real gate belongs in the suite that owns that claim:
`tools/calculator.sh` for a program a person runs, `src/cc/check.sh` for C.
`librarian gaps` prints what each probe asks beside what each gap says, so the
difference is readable without opening the script.

**The ids are append-only, so this page is not in id order.** An id is cited
here, by the suite's own function names and by `ONLY=`, so renumbering would
turn every sentence written about G-13 somewhere else into a sentence about
something different. The register counts in order and the page groups by
subject, and those two orders stopped being the same the day the sweep added 26
rows.

**Three of these rows are witnessed by our own declarations rather than by a
run**, and they say so: G-42 and G-43 ask `librarian stages` what
`crate::linker` declares, because neither question can be put to a command on
this host — this host cannot produce the object a PE link would take (G-40) and
has no Apple target at all — and G-54 asks our own suite register whether
anybody else's tests are in it. Those three are the only rows still marked
**read**.

**And a probe can be wrong in two directions, so the suite is audited too.**
On 2026-11-29 this page was asked whether the *tests* had missed anything, and
they had: eleven probes were closing on something narrower than the row they
belonged to, four were reporting another row's cause under their own id, the
`mark` column was read off the register and never printed so fifteen stale
marks had nothing looking at them, and the differential method that found five
wrong answers in C++ and C# had never been pointed at C. A probe that asks
something narrower than its gap is the design — `librarian gaps` prints both
sentences so the difference is readable — but *narrow enough that a wrong
answer satisfies it* is a false green waiting for a date, and eleven of them
were waiting. What the suite cannot audit about itself is still true and still
on this page: G-54. Every question here is one we thought of.

**And every row of this page is now a failing `cargo test` as well**, which is
the other direction entirely. Until 2026-12-01 the only suite that asked these
questions was `tools/gaps.sh`: a shell script, needing a POSIX toolchain, run
by hand. `cargo test` — the suite everybody actually runs — read **858 passed**
over a compiler that prints the wrong number for a C comma operator, cannot
build a program from two files, and six of whose ten front ends refuse an
assignment statement. It was green because every test in this tree had been
written *beside* the code it covers, after that code worked: the suite's reach
was the implementation's reach, so it had no way to go red for something nobody
had built. That is not what a test is for.

`src/missing/` is one test per row of the register, each asking for the thing
the compiler cannot do and each failing by name until it can — **57 red of 62**
today. The five that are not are the join holding the two lists together,
**G-60**, the row that was closed on the day it was written, and **G-61**,
**G-18** and **G-22**, the rows that went green BECAUSE THE WORK WAS DONE:
all three were red on 2026-12-01, the front ends gained an assignment
statement, then a loop on 2026-12-02, then the everyday operators on
2026-12-03, and the tests they had been failing are now the tests that hold
them closed. That is what the number is for. A row added to the register
with no test there fails the join, so the next gap anybody finds arrives as a
failing test rather than as a sentence on a page.

The whole suite now reads **952 asked, 890 passed, 62 failed**. Eleven more
cases than before the loop: five in `crate::lowering` about the loop itself — a
loop that goes round passes the register form's check, a body that reads what
it writes later is still refused, a register written only inside a loop is
still refused after it, a jump into the middle of a loop is refused, and the
stack form's loop is measured through its condition and its body — and six more
on 2026-12-03, one per place the sigil work landed; and twelve more with the
everyday operators, seven of them one per front end because no two of the
seven precedence ladders agree, and five in `crate::lowering` about the four
new operations and the short circuit that only one of the two forms carries as
an operation at all. **And the count of failures
is 57 gaps plus five that are not gaps at all:** the register-side rows of
`crate::emitter` assemble what they emit, and Windows has no `as`, so they fail
with *could not run `as`* here and pass in the distro. The backwards-jump
refusal this suite used to assert is gone with the limit it described, and so is
the one saying `@` was not a character Java read — a suite that keeps asserting
a lifted limit is asserting that finished work is absent.

**The sigil work moved no count on 2026-12-03, and that is the honest
result.** Six front ends gained the character their own language writes
everywhere, and six tests went green for a day — because they were asking the
sigil where their rows ask for a real file read whole. They ask both now, in
that order, so they are red again and they name the rung they cleared. Cargo
could reach exactly as far as the shell suite here: the corpus is a directory
on this machine and reading a file needs no toolchain. There was no reason to
ask less, and asking less read as finished work.

**The operators, the same day, moved it by one** — G-22, from 58 red to 57 —
and the difference between the two is the difference between clearing a rung
and closing a row. Nothing about the sigil was ever G-18's or G-22's subject;
it was in the way of reading a file, which is G-01 through G-07's subject, and
those rows ask for the whole file. The operators ARE what G-22 is about, so
the twelve cases written for them are the cases that hold it closed.

Thirteen of those rows are comparisons against gcc, g++ or a real assembler and
Windows has none, so they fail saying `UNASKED`, naming the tool and pointing
at `tools/gaps.sh`, which asks them beside the toolchain in the distro. Not
skipped and not passed: a silently skipped question reads as a pass, which is
the argument `crate::harnesses` makes about whole suites, one test at a time.

**Writing them found three of my own defects before they found any of the
compiler's**, which is worth recording because all three are the failure this
page is about, pointing the other way: a test that fails for the wrong reason
tells you nothing while wearing a row's name. G-39's first version called three
undeclared functions and our C front end compiled that file without a word, so
the test reported "0 of the three errors named" about a run that had no errors
in it at all. G-47's invented a flag name, and `emit` took the flag for the
output path, so the failure quoted a file error about a path. G-53's ran an
emitted .NET assembly with no `runtimeconfig.json` beside it — the host's file,
not the compiler's — and both programs came back `the library 'hostpolicy.dll'
required to...`. With that file written, they come back
`System.ArgumentOutOfRangeException` and `System.NullReferenceException`, which
is this page's own measurement reproduced on the Windows host.

**One answer does not match this page and is left as a question rather than an
edit.** G-30 says four C constructs are refused; asked through
`cc -fsyntax-only` from cargo, three refuse — the bit-field, `_Alignas` and
`_Complex` — and `_Generic(n, int: 0, default: 1)` compiles. The suite's probe
runs its own four programs and compiles **and runs** each one, which is a wider
question than a syntax check, so the two are not the same measurement and
neither is wrong yet. It belongs to whoever closes G-30.
