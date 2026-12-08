# Gaps

What stops this being a better compiler. One list, so that no gap gets sorted
into "not ours" quietly.

Every line is marked **measured** (a command was run on this machine and the
output is quoted) or **read** (the tree or a verdict says so in its own words).
There used to be a third mark, **unmeasured** — nobody has asked — and a test
in `src/gaps.rs` now refuses it: every row here is asked by a command on every
run, so nobody-has-asked cannot be true of any of them. **All sixty-one are
measured as of 2026-12-06**, where two were read. G-54 stopped being read when
its probe began BUILDING AND RUNNING libuv's own suite instead of asking the
suite register whether such a suite was listed; G-43 stopped being read the
same day, when its probe stopped asking `librarian stages` whether anything
named a Mach-O and began compiling an object and reading the header bytes.
Both of those were the same mistake - a question about a table standing in for
a question about the work - and it is the one this page keeps a section for.

**AND EVERY LINE IS A QUESTION A COMMAND PUTS.** This page was prose, and prose
about a gap goes stale in both directions — a gap that was fixed merely looks
pessimistic, while a gap that came back is not on the page at all. So each gap
has an id, `src/gaps.rs` is the register, `tools/gaps.sh` asks every row of it,
and six tests in that file hold the three copies to each other: a gap here
with no probe fails a test, a probe with no gap fails a test, a row this page
does not cite fails a test, and a row marked unmeasured fails a test.

```
librarian gaps          the register: what, how we know, and what asks
bash tools/gaps.sh      the answers. Red by the number still open
ONLY=G-13 bash tools/gaps.sh    one gap
```

The suite is **red by the number of open gaps**, from its first run, the same
way `calculator` was red by ten and `emitter` by seven. There is no third
colour in this project and `src/harnesses.rs` says at length what the third
colour cost. A green run means this page is empty.

## Where it stands, 2026-12-06

**66 gaps. 52 closed.** Fifty-five of them were here when this page was asked a
different question — whether the *tests* had missed anything. They had, in five
ways; fixing them changed twelve probes, corrected fifteen marks and added six
rows. Each new row and each tightened criterion was run on 2026-11-29 before it
was written down. **The suite has now been run end to end against the
sixty-five-row register**, last on 2026-12-07 with nothing else on the machine:
`tools/gaps.sh` reads **52 closed, 14 open**, and `cargo test` reads 1073 passed
of 1105. **G-65 is the newest row and it went in at 2026-12-07 with the question
it was split out of G-01 to G-07 to keep** - those seven demanded a runnable
artifact from a file that is a library six times in seven, which is a criterion
a right answer cannot satisfy; they ask `librarian read` now and nothing was
loosened to let them. **The split closed nothing: all seven ran OPEN the same
day with the refusals they already had**, and the count moved from 12 open to 13
because G-65 itself is open at 0 of 7. **Three other rows were added on
2026-12-07 and none of them was open before, because none of them was a row** -
G-62, G-63 and G-64 came out of
a bug in somebody else's tree, `ggml`, whose GPU path got about twenty-five
times slower while no command here would have printed a different number for
it. A register complete over what this compiler DOES and silent about the thing
that cost 25x is this page's own worst case: a gap that was never written down
cannot come back, because it was never here. All three were measured on the day
they were written and all three are OPEN. **Both numbers moved at 17:30 and neither moved for the reason it
looks like**: G-17 closed on a criterion that was REPLACED that evening, G-16
opened because its own baseline got better, and the midday figures of 49 and
1055 were read off a compiler built at midday - see the stale-binary note
below, which is the most important thing on this page today. `src/cc/check.sh` reads **450 of 450** and `src/cc/sweep.sh` reads 62
asked, 0 failed - **and both now run twice**, plain and `OPT=-O2`, which is
what G-16's peephole pass had to pass before it was wired: the same 450 and
the same 62 at both levels. **AND THE SUITE REGISTER NOW CARRIES A RED
ROW, WHICH IS THE POINT OF HAVING IT**: `check-aarch64` was added on
2026-12-06 and run through `tools/all.sh` rather than by hand, because a
suite declared and never run by its own runner is the exact defect the
register exists to catch - it reads **436 of 436 questions asked, 21
failed**, so that row's run was `0 green, 1 red` - an `ONLY=check-aarch64`
run, which is the one measurement quoted here and not a whole-tree verdict. A
green total over a red part would have been the more comfortable number and
the less true one.
**One finding from that run had nothing to do with aarch64 and was fixed the
same day rather than written down as a row.** `tools/all-work/.lock` was dated
**26 November**: `tools/all.sh` took its lock with one line - `$$` under
`noclobber`, removed from an EXIT trap - and a trap does not run when the shell
is killed outright. One killed run left the number `72` on disk, and from that
day until **2026-12-07** every `bash tools/all.sh` in the default work
directory refused in one line and exited 1. **Ten days in which the runner
this register exists to drive could not be started**, and no suite anywhere
asked whether it could; the aarch64 measurement only measured anything because
it had been pointed at `tools/all-work-a64` for an unrelated reason.

**The defect was not the leftover file, it was that a bare process id cannot be
checked** - there is no way to ask whether `72` is the shell that took the lock,
a different shell given the number afterwards, or nothing at all. `tools/lock.sh`
now writes an **owner** (process id, environment, boot time, and the process's
own start time) and clears a lock only on one of **three proofs**: this machine
booted after the lock was written; nothing has that process id; or something has
it and its start time is not the one recorded, which is the reused-number case a
bare pid cannot tell from a live owner. **It is conservative in one direction on
purpose.** Refusing a run that could have gone ahead costs a line of output and
a `WORK=<dir>`; clearing a live run's lock costs two runs writing over one work
directory, which is a failure nobody would read as one. So a lock from the
**other side of the WSL boundary** - or any lock in the old bare-number form -
is never judged here at all: the distro and the host number their processes
separately and the distro reboots when it goes idle while the Windows session
does not, so neither the process id nor the boot time is ours to reason about.
Those refuse, and the refusal now names the holder, its age, and the one command
that clears it instead of the dead end it used to print.

**And it is a row in the register rather than a fix on trust.** `lock-check` is
**14 cases**, declared first because nothing else runs when the lock is wrong,
and **half of them are about NOT clearing** - a version that cleared every lock
it saw would pass a gate that only asked whether dead locks clear. Both
directions were proved by **control before the row was declared**: the
environment gate removed, and the boot proof removed, each control turning red
on exactly the cases about the thing it broke and green everywhere else. The
row was **run through the runner that declares it** and not only by hand,
which is the lesson `check-aarch64` had just paid for: `ONLY=lock-check bash
tools/all.sh` reads `lock-check ok 14 14` and `1 green, 0 red, 0 unasked; 14 of
14 questions asked`. And with the dead file removed, `tools/all.sh` starts in
the default work directory again, exits 0 and leaves no lock behind; a dead
**owner** lock of the kind the fix writes clears itself with a line naming the
proof. The declaration **overstates what the gate needs** and the row says so - it wants a
POSIX shell with `/proc` and no toolchain at all, while `PosixToolchain` is what
sends a row into the distro on this host and also demands an assembler and a
control compiler, so on a machine with a POSIX shell and no `cc` this row is
unasked when it could have run. **The cargo failures were ENUMERATED on
2026-12-06 rather than estimated**, and the estimate written here the same
morning was wrong in both halves - it said 25 `missing::` of 30, and 12 of
those open. **The enumeration moved again on 2026-12-06 and its SHAPE changed with
it**: of the 27 failures, **21 are `missing::` rows** and **6 are
`emitter::` tests** that want a `cc` on PATH and have nothing to do with the
register. Of the 21, **eight are open rows** - G-01 to G-07 and G-34 - and
the other **thirteen are rows the shell suite has CLOSED beside the
toolchain** (G-12, G-15, G-23, G-24, G-27, G-28, G-35, G-49, G-50, G-51,
G-52, G-56, G-57), which cannot pass in process on this host. G-08, G-16,
G-33 and G-43 left that list by closing. **G-34 and G-13 are open rows whose
in-process tests PASS**, because what cargo can ask about each is narrower than
what the row claims: G-13's test asks for the unnamed template parameter, which
reads now, while the row asks for five libstdc++ headers, which stop three files
deeper on a conversion operator. **Enumerated again on 2026-12-07, after G-01
to G-07 were split onto `librarian read` and G-65 went in: 31 failures of
1,095, of which 25 are `missing::` rows and the same 6 are `emitter::` tests
that want a `cc` on PATH.** Of the 25, **twelve are open rows** — G-01 to
G-07, G-34, and G-62 to G-65 — and the other **thirteen are rows the shell
suite has CLOSED beside the toolchain** (G-12, G-15, G-23, G-24, G-27, G-28,
G-35, G-49, G-50, G-51, G-52, G-56, G-57). **The failure count went up by one,
and that one is G-65's own test:** the split added four tests — three in
`src/reading.rs`, which pass, and G-65's, which does not — and closed nothing.
That is what making a criterion answerable looks like, as against work
landing. **What those thirteen are waiting on changed on
2026-12-05 and their error messages with it:** it used to be that there is no
`as` on the Windows PATH, and the assembler is ours now, so what they are
waiting on is the LINK - an ELF link needs the platform's own startup files
and on this host they are across the WSL boundary. Eleven tests said G-40 in
their failure message; a test that names a closed row sends the next reader to
the wrong place, so all of them say the linker now. **And two failures that
were not rows at all are fixed:** `tools/outside.sh` printed its gate line
with `echo` instead of `crate::harnesses::TALLY`'s format, so the register
called that suite silent while the runner read it perfectly; and a G-17 test
named %rax as the register `&a`'s address lands in, which G-34's own work
below changed to %rdi - the test now asks for the frame slot it is about. No
row is open in the suite
while its `missing::` test passes, which is the direction that would hide
something.
**AND ON 2026-12-06 THE SUITE SPENT FIVE HOURS MEASURING A COMPILER THAT NO
LONGER EXISTED.** `tools/gaps.sh`, `tools/chk.sh` and `tools/swp.sh` all reach
this compiler through `tools/librarian-via-windows.sh`, which runs
`target/release/librarian.exe`. `cargo build --release` run INSIDE the distro
writes an ELF at `target/release/librarian` and leaves the `.exe` beside it
untouched - so a regression script that rebuilt "the Windows binary" from in
there rebuilt nothing of the kind. Four green `450 of 450` tallies and a
`49 closed, 12 open` were facts about a build from midday, and every G-34 step
of the afternoon was reported as verified on that evidence. **The shim now
REFUSES a `WIN_BIN` older than any `.rs` or `Cargo.toml`**: it prints both
timestamps, names the one command that fixes it, and exits 126 rather than
warning - a suite that warns still prints a tally, and the tally is what gets
quoted. The first honest run found **one real miscompile** that four green runs
had hidden, and then 450 of 450 at both levels with 62 of 62 on both sweeps.
A stale measurement that looks like a result is worse than no measurement,
because it gets repeated.

Running this suite from Windows through WSL shims while anything else is
compiling costs a case or two to interop, so a clean run needs a quiet
machine.

### What the tests were missing

| | what nothing was asking |
| --- | --- |
| the C control | `cxx_agrees` had run C++ and C# past the real toolchain and found five wrong answers. C — the front end furthest along, with 32 constructs compiling — had never been run past it at all: every C probe judged our answer against `librarian 7`, which is our own expectation written down twice. Twenty constructs went through the new `c_agrees`, nineteen agreed, and one did not: **G-56** |
| criteria a wrong answer satisfies | **G-13** closed on *parsing*, which is the mistake G-12's own probe had already paid for. **G-29** closed on `%xmm`, where scalar doubles live, so it would have gone green the day floats landed with nothing vectorised. **G-36** counted section names, **G-38** counted symbols, **G-45** read a version number, **G-16** accepted any difference, **G-17** and **G-34** never ran what they built, and **G-25**, **G-26** and **G-55** closed on any output that did not say `usage`. All eleven are tighter, and every verdict held. **TWO MORE JOINED THEM ON 2026-12-06 and this is the pattern that keeps recurring**: **G-54** closed on whether the SUITE REGISTER listed an outside suite, which is a question about a table, and now builds and runs libuv's 545 cases through both compilers; **G-43** closed on whether `librarian stages` printed the word Mach-O, and now compiles an object and reads the magic, the cputype and the filetype out of its header, and checks that the same source built for Linux is an ELF - because an object that is ELF both times satisfies every other check. **AND A THIRD, WHICH IS THE CLEAREST ON THIS PAGE**: **G-33** asked `cc -S --target=aarch64-linux-gnu` to stop refusing - assembly TEXT, never assembled and never run - which a code generator wrong in every single instruction would have turned green. It now compiles, assembles, links, RUNS and compares the exit status with the cross compiler's for the same source |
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

**Five of those 26 were not refusals** (a sixth, in C, came a day later —
G-56), and **all six are closed as of 2026-12-04**. Everything else here is
something this compiler will not do; these were six things it *did*, wrongly,
without a word:

| | what it did | what it took |
| --- | --- | --- |
| G-49 | a C++ default member initialiser ignored, so `struct B { int a = 3; }` printed whatever was in the stack slot | keeping the initialiser, which was parsed and dropped — and then generating a constructor for a class that needed one for no other reason |
| G-50 | C++ destructors run in declaration order instead of reverse | one line removed, twice: two callers reversed a list that `run_dtors` already reverses |
| G-51 | a C++ reference member never bound | the fix that was already in the file for the local version of the same mistake, applied to members |
| G-52 | a C++ global object's constructor never run | emitting `.init_array`, which this compiler had never done, and a synthesised `_GLOBAL__sub_I_…` per unit |
| G-53 | two C# programs compiled and then threw at run time | three faults in a row for the struct, each hidden behind the one in front; and `BExpr::Seq`, the statements-then-a-value shape a collection initialiser needs |
| G-56 | the C comma operator did not yield a variable read | one call added: the only operand in the front end that did not go through `rvalue` |

They were found by running every construct through the real toolchain as the
control and comparing the two answers, rather than against what anybody
expected. Principle 7 is about recognition, and this is the same asymmetry one
layer down: a refusal costs an author a workaround, and a wrong answer ships.
**Not one of the six was hard to fix** — two were a line, one was a call, one
was a fix already written down elsewhere in the same tree — and every one of
them had been shipping a wrong answer. That is the whole argument for the
differential method in one table.
Of the roughly ninety constructs asked, **C agreed with the control on all 19
of its comparisons** and C++ disagreed on four of fifteen.

**No C comparison was left behind as a probe**, though, and that is what the
audit of the next day found: `cxx_agrees` was in the suite and there was no
`c_agrees`, so every C row went on judging our answer against `librarian 7`.
When the helper was written on 2026-11-29, twenty constructs ran through both
compilers and one disagreed — **G-56**.

The other 21 new rows are the chain's own missing pieces: one target
architecture (closed 2026-12-06), no debug information, no warnings, one
diagnostic per compile, no assembler of ours (closed 2026-12-05), nothing
dynamic, no Mach-O (closed 2026-12-06), no import directory on PE
(closed 2026-12-05), four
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
**G-13** (the cause was one production, not libstdc++ — and on 2026-12-06 that
production was fixed, together with the two behind it, which moved the refusal
three files and showed that the row's real cost is a C++ front end rather than
a named production), **G-24** (the cheap
route exists and is not the wired one) and **G-27** (closed). **G-08** was
added by those probes.

[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) is the research list — what we do not yet
know. This is the engineering list — what we know and have not built.

**And on 2026-12-08 the question under all seven of them got a name.** Nothing
in this tree could be asked what a LANGUAGE consists of. `read` and `emit` ask
about a file, so the only way to learn what the seven small front ends accept
was to run one and see where it stopped - measuring the instrument by the
weather. `src/dictionary.rs` is the vocabulary of all ten, thin and complete
rather than deep and partial: a feature, a smallest whole file that uses it,
and a mark that **`cargo test` produces by running that file through the front
end** instead of anybody writing it down, so the record cannot drift from the
compiler. `librarian dictionary` reads **54 of 124 entries** - the C family 35
of 36, and the seven small front ends 19 of 88. Writing it found two
restrictions no row had, both of them rules the language does not have: Go
refuses a function with no result (G-03's old refusal) and reads only `print`
and never `println`, and Java refuses a class with no access modifier. **It
closed nothing either.** A mark of `read` means the file was lexed, parsed and
lowered - not that the feature works, which is `crate::missing`'s question and
`emit`'s.

## 1. Seven of the ten front ends cannot read their own language

**Measured, 2026-11-28.** `librarian emit <language> <real file>` against a real
file of each language from this disk, median-sized, from
[reference-apps](../docs/LANGUAGES.md) and the sibling repositories:

| Gap | Language | Real file | What it said | And on 2026-12-03 |
| --- | --- | --- | --- | --- |
| G-12 | C | libuv `src/unix/*.c` | **closed 2026-11-28: all 33 units gcc compiles here, we compile** | unchanged |
| G-13 | C++ | tinyxml2 `tinyxml2.cpp` | **compiles to assembly**; libstdc++'s `<string>` does not — `template<typename>` | the unnamed parameter reads, and two more fixes after it; libstdc++ now stops **three files deeper**, at `postypes.h:113` on a conversion operator, which is refused on purpose |
| G-14 | C# | aether-protocol `CallControlsTests.cs` | **closed 2026-12-04: all 142 lines read** - 2 types, 24 methods, 12 fields declared. It used to read 37 and stop at line 38: `expected a name, found keyword "event"`. What it refuses now is `CancellationToken is not a type this compiler knows`, which is G-11 | unchanged |
| G-01 | Rust | craft-libs `geometry.rs` | `` `#` is not a character this reads `` | **reads every byte** as of 2026-12-06 and stops in the PARSER: `` `Rect` is not a type this reads ``. `i32`, `f64` and `String` are; a user-defined name needs a type system that records a declaration |
| G-02 | Swift | xtool `AnisetteDataProvider.swift` | `` `:` is not a character this reads `` | **the lexer refuses nothing in the file** as of 2026-12-06 and the parser answers: `` expected `print`, found `import` ``. Still on top of G-10 — `import`, `class` and `func` are declarations this subset has nowhere to put |
| G-03 | Go | the Go toolchain's `fiat/p256.go` | `` `:` is not a character this reads `` | ASKABLE since G-08 closed, and now in the PARSER: `` `func` wants a name, found `(` ``. **The file moved on 2026-12-07** when `testdata` left the candidate walk — it was `shell.go` and `` `func usage` declares no result ``, which is G-65's Go answer now. A **method**, `func (e *P256Element) Add`, is the commonest declaration in real Go and the subset has no form for it at all |
| G-04 | Java | AOSP Dialer's `VoicemailQueryHandler.java` | `` `@` is not a character this reads `` | ASKABLE since G-08 closed, and now in the PARSER: `` `markAllNewVoicemailsAsOld`'s parameter wants a name, found `@` ``. The annotation reader is reached on a real file; an annotation **on a parameter** is not read |
| G-05 | Kotlin | kotlin-stdlib `Charsets.kt` | `` `:` is not a character this reads `` | ASKABLE since the stdlib **sources artefact was fetched** on 2026-12-06 — G-08 — and now in the PARSER: `` `Charset` is not a type this reads ``. Same shape as the Rust row |
| G-06 | Python | AnyPS5 `stubgen.py` | `` `\u` is not an escape this reads `` | **reads every byte** as of 2026-12-06 — one escape reader now serves all ten languages — and stops in the PARSER: `` `raw` of `def strip_nid_token` has no `: int`, `: float` or `: str` ``. Python makes the annotation optional, so this needs **inference** and not a reader |
| G-07 | ArkTS | Huawei's `@ohos.arkui.advanced.ExceptionPrompt.d.ets` | `` `:` is not a character this reads `` | ASKABLE since G-08 closed, and now in the PARSER: `` expected `print`, found `export` ``. Two halves: a parser that reads no declaration form, and a corpus holding **nothing but** declarations |

**2026-12-07: these seven rows were measured on a criterion a right answer
cannot satisfy, and the criterion was split in two.** The probe ran `librarian
emit <language> <file>` and required an exit of 0, and an exit of 0 from `emit`
means a **runnable artifact** — which needs a program: an entry point, with at
least one statement in it. **Six of the seven files above are library or
declaration modules.** `geometry.rs` is `pub enum` and `impl` over
`use egui::Rect`; `AnisetteDataProvider.swift` is a `public protocol` and two
extensions; `VoicemailQueryHandler.java` is a class of callbacks;
`Charsets.kt` is an `object` of `@JvmField` constants; `ExceptionPrompt.d.ets`
is `export declare` and no code at all. None of them declares an entry point
and none of them ever will — that is what a library is — while the rows' own
sentences said **READS EVERY BYTE OF A REAL FILE**. That is the mirror of the
criterion-a-wrong-answer-satisfies defect the 2026-11-29 audit took out of
eleven probes, and it is the reason `librarian read` exists:

- **`librarian read <language> <file>`** — every token of the file consumed by
  a reader that understood it, every declaration parsed **and lowered**, and
  nothing required of the whole. This is what G-01 to G-07 ask now.
- **`librarian emit <language> <file> -o <artifact>`** — that, and then a
  program out of it. **Unchanged, both refusals included:** no entry point, and
  an entry point with nothing in it. The artifact question over a real program
  is **G-65**, which is where it went.

**Nothing was loosened to split them.** The zero-statement refusal is the one
that stops a gate over a program's output from passing on an empty file, and it
sits exactly where it sat, in each front end's `compile`. **And the split
closed nothing:** all seven rows ran OPEN the day it went in, with the same
refusals they had the day before, because not one of these files ever reached
the entry-point gate. `src/reading.rs` carries the whole of it.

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
continuation and stops on `\u` in a string literal. Four of them — Go, Java,
Kotlin and ArkTS — had no tree in the corpus to be asked about at all, which
was G-08 and not a statement about those front ends; **on 2026-12-06 three of
the four got one** - the Go toolchain's own `src`, AOSP's Dialer, and Huawei's
ArkTS declarations, each read where it already sits - and **Kotlin still has
none**. Swift is the one that still
stops on its own sigil, for a reason that is not the lexer's: `@` goes on a
declaration.

The refused character is the symptom. Behind it:

1. **G-09. CLOSED 2026-12-06. The lexer refused punctuation that is on
   nearly every real line — all seven read their own now.**
   `#` is Rust's attribute sigil, `@` is Swift's and Java's annotation sigil,
   `:` is Go's `:=` and Kotlin's and ArkTS's type annotation, `\` is Python's
   continuation. Each front end declares only the punctuation its own subset
   uses, which is correct — and the subsets were missing the one character
   their own language writes everywhere. Nine of the ten now compile **and
   run** their own sigil program for `librarian 7`: Rust's `#[allow(unused)]`,
   Java's `@SuppressWarnings`, Go's `n := 3 + 4`, Kotlin's `val n: Int`,
   ArkTS's `let n: number`, Python's trailing backslash, and C's `#define`,
   C++'s `[[maybe_unused]]` and C#'s `[System.Obsolete]`, which already did.
   **Swift was the one left and no character would have fixed it**: its `@`
   sits on a declaration, so this row waited on G-10 — and **closed with
   it on 2026-12-06**, when `@discardableResult` got a `func` to sit in front
   of. Nine of the ten became ten of the ten.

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
2. **G-10. CLOSED 2026-12-06. No declarations — there are now.** It was one
   `main` and nothing else: no second function, no class, struct or enum, no
   imports, no modules, no visibility. Adding the
   characters above moved the error from line 1 to line 8, which is now
   measured rather than predicted: `>` for Rust, `\u` for Python. **Measured**
   — and the probes turned up that it was narrower still: **there was no local
   initialised from a literal.** `let mut n = 0` was `expected String, found 0`;
   `let n = 0;` in ArkTS was `expected print, found let`; `int n = 0;` in Java
   was `expected System, found int`. **That half closed with G-61 on
   2026-12-02**, and six of the seven now take a type annotation on such a
   local as well. The declarations proper were what was left — and **G-02 sat
   on top of this row**, because Swift's attribute sigil had nothing to attach
   to until there was a declaration to put it on.

   **CLOSED 2026-12-06: all seven declare a second function, call it from the
   entry point, and compile, link or load and RUN for `librarian 7`.** Four
   machines and two intermediate forms: `rust`, `swift` and `go` through the
   register form to x64 assembly and a real linker; `java` and `kotlin`
   through the stack form to a class file the JVM's verifier accepts; `python`
   to CPython 3.12 bytecode; `arkts` to Ark bytecode the real runtime
   executes. **The form grew four operations and not one.** Two calls, because
   a callee of this unit can be CHECKED — the name exists, the arity matches
   — where an external one is the linker's business; and two returns, because
   what `main` hands the operating system keeps eight bits and what a caller
   reads is a whole value, so one operation would make a function returning
   256 hand its caller a zero.

   **Four defects came out of writing it, and every one of them was a wrong
   program rather than a refusal.** All three register-form front ends had
   hardcoded v0 for a `printf` format string, and a function's first parameter
   IS v0 — so a one-parameter function would have overwritten the format
   with its own argument. Signatures have to be collected in a pre-pass over
   TOKENS, because none of these languages constrains declaration order and
   every probe declares the helper above `main`. Swift's argument labels are
   part of the signature — `seven(n: 3)` and not `seven(3)` — so a
   positional reader would have accepted a program `swiftc` refuses. And an
   **Ark method's arguments live ABOVE its frame**, so the frame cannot be
   measured by what the body touched when a parameter's register is placed
   against that measurement: `twice(3)` printed `NaN` until the argument
   registers stopped counting toward it. The Ark opcodes it needed were found
   by sweeping all 256 single-byte values past `ark_disasm` — `definefunc`
   being one of the **thirty-seven the disassembler aborts on**, which is what
   identified it: those three (0x33, 0x34, 0x35) crash because each carries a
   16-bit id that resolves through the region index, and the swept file's
   index held strings. Confirmed both ways afterwards — the disassembler
   names `definefunc 0x0, seven:(any,any,any), 0x0`, and the program prints 7.

   **What is still absent is named rather than counted.** No class, struct or
   enum, no imports or modules, no visibility (read and ignored where the
   language requires it). A non-entry JVM method that **reads standard input**
   is refused by name, because the one `Scanner` lives in `main`'s frame and a
   second would find the buffer empty; what it would take is a static field
   and a `<clinit>`. Swift's implicit single-expression return and Kotlin's
   `= expr` body are refused by name rather than read. Python's `->` is
   optional, as it is in Python, so an unannotated `def` cannot be called
   above itself — and the refusal says so. ArkTS's `number` is read as this
   form's double, which is what the word means on a machine with one numeric
   type.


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
   that list only G-21 was still a row about a subject some of its programs did
   not reach — **G-19 closed on 2026-12-05**, which took the last of them, Go
   reads `var d float64` as well as `:=`, and **G-21 closed the same day**, so
   all four of those rows are shut.
   Each of those rows compiles both baselines and names the cause in its own
   answer — `[the lexer, G-09]`, `[a local bound to a literal, G-10]`, or
   nothing, meaning the construct itself. **G-46** — what an Ark record can
   hold — used to be unreachable through our own front end for the same reason:
   a field is written `v: number` and `:` was not a character the ArkTS lexer
   read. It is now, and **that row closed on 2026-12-06**: a class with a
   field runs on the Ark host, with a constructor identical to the one the
   shipping compiler writes.
3. **G-11. The array half closed, measured 2026-12-06.** All seven bind an
   array of two numbers, index it by a constant, and compile, link or load and
   **run** for `librarian 7`. **Both intermediate forms grew three operations,
   and they are not the same three.** In the register form the storage *is* a
   run of frame slots and the array's value is its **address**:
   `Array { dst, base, len }` takes the address of the run, and `Index` and
   `SetIndex` reach element *k* at `-8 * k` from it. In the stack form the
   array is a **named local**: `NewArray { len }`, then
   `IndexOf { name, at }` and `SetIndexOf { name, at }` — because an element
   is a value on the stack, and the array it goes into has to be *named*
   rather than held.

   **The index is a constant, which is the narrowing this leaves.** A computed
   index needs a bounds check, and a bounds check needs something to raise:
   the register form has no panic and the Ark form has no `undefined` worth
   emitting. So `Func::check` keeps the length of every run and **proves** each
   index instead, and an index past the end is a refusal where it is written —
   stricter than ArkTS, which hands back `undefined` and carries on, and the
   same answer Rust, Go, Java and Kotlin give for a literal whose length they
   know.

   **Seven languages and five different literals**, which was most of the
   work: Rust `[3, 4]`, Swift `[3, 4]`, Go `[]int{3, 4}` — brackets for the
   *type* and braces for the elements, the only one where those are two pairs
   — Java `int[] xs = {3, 4}`, Kotlin `intArrayOf(3, 4)`, a **call**, the one
   language here where making an array and reading one share no syntax, Python
   `[3, 4]`, ArkTS `[3, 4]`. The lexers of Swift, Go, Kotlin and ArkTS had
   never read `[` at all, so the row measured as closed four times over before
   any of the rest of it ran.

   **What is still absent is named.** An array of numbers and no other element
   type, so no array of strings and no nesting; a fixed length, so no `len`,
   `length`, `size`, `count` or `push`; no slice, no iteration over one, no
   printing a whole array, and no `new int[n]` or `IntArray(n)` — a length
   decided at run time is a different form. A whole array handed to anything
   is refused **by name**, in each language's own words, rather than read as
   its address.

   **And the row's other two words are not answered here.** This entry also
   said *no structs, no generics*, and neither is an array: a struct is a
   layout with named fields of different types and a generic is a type with a
   parameter, and this form has one element type and no type parameters at
   all. Neither is left without a question — a struct in the small front ends
   is what **G-46** asked for, an Ark record with one field - CLOSED on
   2026-12-06, with a class declaration and a field read in ArkTS - and both
   are what
   **G-01** asks for on a real Rust tree, where `geometry.rs` stops on `Rect`
   not being a type this reads and on `>` as the generic bracket. The array is
   measured here; those two rows carry the rest, red, where a run will see
   them.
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

**G-08. CLOSED, measured 2026-12-06. All ten languages have a real tree
written by somebody else** — up from five earlier the same day, and from nine
an hour before that. `repos/reference` holds
a real tree for C (libuv), C++ (AnyPS5, re2), Rust (craft-libs,
craft-launcher), Swift (xtool) and Python (AnyPS5). **Three more were answered
by trees already on this disk**, and the thing that changed to let them be is
what the corpus IS: a **list of roots read where they already sit** rather than
a directory that files are copied into. `reference` is a read-only tree, and
copying 8,000 files in to answer a question about one of them is a cost with
nothing on the other side.

| language | root | files | whose code |
| --- | --- | --- | --- |
| Go | `toolchains/go/src` | 8,088 `.go` | the Go team's |
| Java | `CircleOS_packages_apps_Dialer` | 1,168 `.java` | *Copyright The Android Open Source Project* |
| ArkTS | `toolchains/arkts` | 128 `.d.ets` | Huawei's SDK — **declarations only** |
| C# | `.nuget/packages/scriban/7.2.4/src` | 170 `.cs`, 2,170-byte median | scriban, Alexandre Mutel, BSD-2-Clause |
| Kotlin | `toolchains/kotlin/stdlib-2.2.21-sources` | 374 `.kt`, 2,902-byte median | JetBrains, Apache-2.0 |

**Kotlin was the tenth and it was the one that had to be FETCHED**, which is
worth separating from the other nine. Every search of this disk found Kotlin
only as compiled `.class` and `.jar` files — a toolchain ships its standard
library built, not as source — so there was no root to point at and no honest
way to count the language as covered. `kotlin-stdlib-2.2.21-sources.jar` is
the published sources artefact of the compiler already installed here, which
makes it the same library this project would be compiling against: 713 KiB,
one download, and the version matches the toolchain rather than being the
newest thing available.

The ArkTS answer is weaker than the other two and the row says so rather than
counting it as equal: 128 declaration files are a real grammar written by
somebody else, and they are not a program.

**What was looked at and REJECTED belongs here too, because the rejections are
the measurement.** This project's own 4,110 Java files under `CircleOS/modules`
are *ours* and prove nothing about reading other people's code. Gradle's 403
Kotlin files are the only `.kt` anywhere on this disk and every one is a
**generated** `kotlin-dsl` accessor. Visual Studio's 1,433 `.cs` are 1,303 item
templates holding `$safeitemname$` where the engine substitutes, and the 130
that are real have a **144-byte median**.

So **Kotlin is the only language left without a tree and this row stays open**
— one of ten, named, not rounded away. C# was answered at 17:00 by scriban in
the NuGet cache, a real third-party lexer, parser and runtime; a package cache
is a peculiar place to keep a corpus and it is the honest one, since the tree is
on this disk, was not fetched for this, and is read where it sits. Kotlin was
searched for and is not there: no kotlin directory under `toolchains`, no `.kt`
beneath it, no kotlin sources jar in the Gradle cache. **Closing it needs a tree
FETCHED, which is a decision about this disk rather than a fix.** The three that gained one, G-03, G-04 and G-07, each
said in so many words that this was what they were waiting for, and can be
asked for the first time. A question that cannot be asked is the shape of every
false green this project has had.

**C#, C and C++ are a different case and should not be counted with the seven.**
Those three have real compilers in this tree (`crate::cs`, `crate::cc`,
`crate::cxx`) that read real source and stop on a named construct rather than a
character.

### The eleventh language, added 2026-12-07

**These two rows are here because of a failure in somebody else's tree, and
that is the honest reason.** A bug in `ggml` made its GPU path about
twenty-five times slower, and no command in this project would have printed a
different number for it. Nothing was an open row going unfixed: the register
had **no row about an accelerator at all**, which is the failure this page's
own last section calls worse than a stale one — a gap that is not on the page
cannot come back, because it was never here.

- **G-63. No accelerator dialect is read, and the refusal is not the half that
  matters.** **Measured 2026-12-07:** a `.cu` holding `__global__` and an
  `add<<<16, 256>>>` launch is refused as malformed C — `expected ;, found
  void`, with the caret under `__global__` — naming neither CUDA nor the
  launch, and a `.cl` holding `__kernel` and `__global` goes the same way. A
  reader learns nothing from either. **And the silent half is worse.**
  `build-c` routes by **extension**, and its own rule is that `.cpp`, `.cc`,
  `.cxx`, `.c++`, `.cp` and `.ii` are C++ and everything else is C — so every
  `.cu`, `.cl`, `.metal`, `.comp` and `.hip` in a tree is handed to the C front
  end. A host pass defines the qualifiers away, which is what a real build
  does, and then there is nothing left to refuse: a `.cu` whose `__global__` is
  defined empty **compiled**, `librarian cc -S` emitting 2,023 bytes of x86-64
  with the kernel as an ordinary host function and saying nothing about the
  extension at all. Ten front ends and not one of them is CUDA, OpenCL, Metal,
  HIP, SYCL or a compute shader, which is where the work this project measures
  on a device is written.

- **G-64. The corpus does hold accelerator source, and not one line of it is
  read.** **This row said the opposite when it was written, and the
  measurement was mine rather than the corpus's.** It claimed a search found
  no `.cu`, `.cuh`, `.cl`, `.metal`, `.comp` or `.hip` anywhere; the row's own
  probe found **eight GLSL compute shaders the first time it ran** —
  `CmaskClear`, `ColorTransfer`, `MeshArguments`, `SampleCounter`,
  `SampleDumps` and `TextureDetile` under
  `reference/AnyPS5/core/libs/prx/libSceAgcDriver/Graphics/shaders`, and
  `SampleArray` and `SampleLod` under its `tests/shaders`. **The cause is
  nameable and it is a depth:** the helper the first search used,
  `has_a_file_with`, stops at **depth 3** on purpose, because the corpus is
  somebody else's whole source tree and G-08 does not need a deep walk — and
  the shaders are at **depth 7**. The probe searches to 8. So the row now asks
  the question that was actually asked for: whether a real accelerator file
  out of somebody else's tree is **read** here. **Measured 2026-12-07: all
  eight are refused on line 1 with `unknown directive #version`**, which is
  the C preprocessor complaining about a token it does not know — a worse
  answer than a refusal, because it says the file is bad C when the file is
  not C at all. GLSL is what they are: `#version 450`,
  `layout(local_size_x = 8)`, `readonly buffer`, `uniform uimage2D`,
  `uint[](...)`. `.comp` is not in `build-c`'s C++ list — `.cpp`, `.cc`,
  `.cxx`, `.c++`, `.cp` and `.ii` — so it is routed to the C front end by the
  rule that everything else is C, exactly as a `.cu` is. **This is the
  real-tree half of G-63 and not a copy of it:** G-63 asks whether a dialect
  is named, on files written here to ask it; this one asks it of the corpus,
  which is where this project's front ends are supposed to be measured.
  Closing it is a front end, not a decision about this disk.

- **G-65. Nothing in this tree turns somebody else's whole program into
  something that runs. Measured 2026-12-07: 0 of 7.** This row was **split out
  of G-01 to G-07** the same day, and it is where the artifact question went
  when those seven moved to `librarian read`. The seven failures are not one
  kind:

  | Language | The program | What it said |
  | --- | --- | --- |
  | Rust | craft-launcher `xtask/src/main.rs` (4 of 52 `.rs` carry `fn main(`) | `` a character literal is opened and never closed `` — a **lexer** refusal, lower than anything G-01 still reports |
  | Swift | xtool `Sources/xtool/XTool.swift` (9 of 156) | `` expected `print`, found `import` `` — the sentence G-02 carries, because a Swift program's top level begins with declarations too |
  | Go | `cmd/test2json/main.go` (171 of 6,595) | `` `func usage` declares no result, and found `{` `` — the refusal **G-03 itself carried** until `testdata` left the candidate walk and its median moved |
  | Python | AnyPS5 `tools/stubgen.py` | `` `raw` of `def strip_nid_token` has no `: int`, `: float` or `: str` `` — **the same file G-06 is measured over**, because a Python module runs the moment it is imported |
  | Java | — | no `.java` in AOSP's Dialer carries a `static void main`: an Android application is started through **components** |
  | Kotlin | — | no `.kt` in the Kotlin standard library carries a `fun main`: a standard library is the thing a program is **written against** |
  | ArkTS | — | no `.ets` in Huawei's SDK carries an `@Entry`: that tree is **declarations**, which is G-07's second half |

  **The three with no program are half of this row rather than an excuse for
  it.** A test set with no runnable program of a language in it cannot answer
  this however good the compiler gets — G-08's lesson one level up. **It is one
  row and not seven deliberately,** which is the opposite of the choice G-01 to
  G-07 made: those are seven different parsers, and this is one question about
  the end of the chain. It names every language that failed and which half
  failed, so it cannot go green on six of seven.

### G-66. The ten front ends read 54 of the 3,077 productions their own grammars define

**Measured 2026-12-08** by `librarian dictionary --verify`.

| language | productions read | of | grammar |
|---|---|---|---|
| c | 11 | 126 | ISO/IEC 9899 N1570, Annex A |
| c++ | 12 | 410 | the C++ working draft's grammar summary |
| c# | 12 | 435 | ECMA-334's grammar annex |
| rust | 2 | 351 | the Rust Reference's grammar summary |
| swift | 3 | 399 | The Swift Programming Language, reference manual |
| go | 4 | 166 | the Go specification, out of the toolchain |
| java | 2 | 249 | JLS SE 21, chapter 19 |
| kotlin | 3 | 468 | the Kotlin specification's ANTLR grammar |
| python | 2 | 192 | CPython's own PEG grammar |
| arkts | 3 | 281 | tree-sitter-arkts over its JavaScript base - community, see below |

**The denominator is not ours, and that is the whole of the row.**
`src/grammars.rs` is generated by `tools/grammars.py` from the published
document for each language, so every fraction above can be checked against a
standard instead of trusted. The first dictionary, written the same morning,
counted its own 124 hand-picked entries and reported `rust 2 of 12` - which
reads as a sixth of Rust and was a number somebody thought of. Two of those
samples were also wrong about the **language** rather than about this
compiler: Go's was written with `println`, which every real Go program uses,
and Java's with a package-private class. That is what working from memory
looks like when it fails.

**It is a FLOOR.** 3,023 productions have no sample, and a production nobody
has asked about counts as unread - there is no third colour here and
`src/harnesses.rs` says why at length. The floor is nearly the truth for the
seven small front ends, which stop early enough that few samples reach
anything, and it badly understates C, C++ and C#: `crate::cc` reads most of C
and the evidence for that is the 450 cases of `src/cc/check.sh` against the
control, not this column. So the row closes only when every production of all
ten has a sample that reads.

**ArkTS is a community grammar and says so.** Huawei publishes none, so the
281 come from `harmony-contrib/tree-sitter-arkts` - `common/define-grammar.js`
over the `tree-sitter-javascript` 0.23.1 base it extends, pinned at the
version that grammar's own `package.json` asks for. **The first attempt used
the TypeScript specification instead**, archived at 1.8, which has no
decorators and defers modules to ECMAScript, so `@Entry`, `@State` and an ES
`import` named no production at all and 134 was a floor under a floor. The
real grammar has `decorator`, `struct_declaration` and `import_statement`, and
all three name one now. It was found because the row said out loud that there
was none.

**And a mark of read is not a working feature.** Reading is lexing, parsing
and lowering. Reading a `trait` declaration is not implementing traits;
`crate::missing` asks the soundness half and `tools/gaps.sh` runs the program.

## 2. The three real compilers, and what stops each

- **G-12. C: CLOSED, measured 2026-11-28.** This line said five units were
  ours to fix: `CPU_SETSIZE`, `IOV_MAX` and `CLONE_VM` not declared, a struct
  member lookup (`uv_loop_s.poll_fds`), and an incomplete `struct mmsghdr`.
  Asked as a command — `librarian cc -S` against `cc -S`, both sides emitting
  assembly, over all 50 of libuv's unix units — gcc compiles **33** on this
  host and **we compile all 33**, those five among them. The other 17 want
  headers for aix, darwin, the BSDs, haiku, os390, qnx or hurd, and **gcc
  refuses them too**. `fs.c` is 37,000 tokens and ~400 headers and comes out as
  19,036 lines of assembly.

  The row stays in the register and is asked every run. A closed gap deleted
  the moment it goes green is a regression nobody will see.

  **And the first version of this probe closed it for the wrong reason**, which
  is worth recording: it ran `-fsyntax-only` on both sides, and parsing a unit
  is not generating code for it. It would have closed on the easier question
  whether or not the real one was passing.
- **G-30. C: four constructs, named. CLOSED, measured 2026-12-05.** All four
  compile and *run*, and the claim has a gate of its own: **twenty new cases in
  `src/cc/check.sh`**, each one compiled and run against gcc 13.3 and compared,
  with the suite at **421 of 421**.

  **A bit-field is read and written.** The lowering is in the parser, not in
  codegen: a read becomes a shift and a mask over the storage unit, a write
  becomes a read-modify-write of it, and `x86.rs` learned nothing new. The
  write used to be refused by name — and **the read was the worse half**, never
  refused at all: `v.a` loaded the whole storage unit and returned whatever the
  neighbouring fields held. The refusal on the write made that safe to ignore
  for as long as nobody read one. Taking a bit-field's *address* is still
  refused, by name, because C forbids it and so does the control.

  **`_Generic` is a real primary expression.** It selects on compatibility
  after lvalue conversion (so an array never matches an array association, and
  a `const int` lvalue matches `int`), evaluates **nothing** but the branch it
  picks — `_Generic(i++, …)` increments nothing, measured against the control —
  and refuses two matching associations rather than taking the first, because
  which one it took would otherwise depend on the order they were written in.

  **`_Alignas` reaches the frame slot, the `.align` directive and the record
  layout**, as a **floor and never a ceiling**: `_Alignas(1) double` cannot
  make a double byte-aligned. It is *refused by name above 16 bytes on a
  local*, because %rbp is 16-aligned and no more — the call pushed eight bytes
  onto a 16-aligned stack and the prologue pushed eight more — so a slot at a
  multiple of 32 would be 32-aligned half the time, which works in testing and
  faults in the field. Accepting it and laying it out at its natural alignment
  was never an option: a program writes `_Alignas` because it is about to hand
  the address to something that requires it.

  **`_Complex` is one record of two parts**, and that is the representation
  rather than a stand-in for it: the x86-64 psABI classifies a complex number
  *exactly* as a struct of two of its part type, which is what glibc's `creal`
  and `cimag` are compiled against. So size, alignment, passing, returning,
  assignment and member access came free, and the work was the arithmetic —
  every operator lowered onto the parts, each operand **bound first** so that
  `f() * z` calls `f` once, `__real__` and `__imag__` as lvalues, real→complex
  conversion carrying the zero imaginary part C requires, and imaginary
  constants in the lexer, since `<complex.h>`'s `I` expands to
  `(__extension__ 1.0iF)` and nothing could be compiled without them.
  **Division is the call gcc itself emits**, to libgcc's `__divdc3` and
  `__divsc3`: the schoolbook formula overflows for operands whose squares do
  not fit even when the answer does, so emitting it would have matched the
  control only in the middle of the range. Ordering is refused by name, because
  a complex number has none. Measured against the control, every line
  identical: `mul -5 10`, `div 2.2 -0.4`, `sizeof` 16 and 8, `cabs` 2.2361.

  The row's own measurement was the header it died in — `bits/cmathcalls.h`
  line 55, 55 lines into a file a program cannot avoid — and it reads through
  now. The other 32 constructs were right all along, including VLAs, varargs
  with `va_arg`, inline assembly, `setjmp`/`longjmp`, `long double`,
  struct-by-value, designated initialisers, `_Thread_local`, `_Static_assert`,
  function pointers and file I/O through the real `stdio`.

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
- **G-31. C++: four everyday constructs refused — CLOSED, measured
  2026-12-05.** All four compile and run.

  **`nullptr` works, and the fix was its type.** It was lowered as a `void *`
  zero, and a `void *` does **not** implicitly convert to another pointer in
  C++ — that is the difference from C, and the reason `(int *)malloc(...)`
  carries a cast in C++ code — so `int *p = nullptr;` was refused as
  `cannot convert void* to int*`. It is `std::nullptr_t` now: a type of its
  own, converting to any pointer and to `bool` and to nothing else. Typing it
  `int` instead would have compiled that line and broken two others —
  `int n = nullptr;` would have been accepted, which C++ forbids, and an
  overload set of `f(int)` and `f(char *)` would have picked the `int` where
  every other compiler picks the pointer. Measured against g++: the typed
  pointers, the overload, the truth value, and the refusal of
  `int n = nullptr;` at the same line and column with the same words —
  `cannot convert std::nullptr_t to int`.

  **Aggregate initialisation works.** `S s{3, 4}` on a class with no
  constructor assigns its members in declaration order. An aggregate *has* no
  constructor, which is what makes the brace mean that, so the old message —
  `no constructor of S takes 2 argument(s)` — blamed the program for the one
  thing it did not do. A short brace value-initialises the rest (`U u{7}` gives
  `0` and `0`, like the control) and `S e{}` zeroes everything; five shapes
  measured identical to g++, `= {5, 2}` among them. Two limits said out loud:
  it goes as far as a **scalar tail**, so a member the brace does not reach and
  that is a class is refused by name, declared in `cxx::mod`'s register with a
  case proving a program still reaches it; and C++14 also requires an aggregate
  to have no private or protected data member, which `cxx::ty::MemberVar` does
  not record, so that condition is **not checked** — the effect is that a class
  with a private member is brace-initialised here where the control refuses it,
  which is the direction that costs a workaround rather than a wrong answer.

  **A lambda works, and the fix was to stop treating it as a new kind of
  thing.** A lambda *is* a class — that is the standard's own definition: a
  unique type whose data members are the captures and whose `operator()` is
  the body, `const` unless `mutable` is written. So the whole of it is a
  closure `Class` and one `Func`, built out of parts this compiler already
  had; nothing in the back end changed. It is desugared in **lowering** and
  not in the parser, because the three things a lambda needs are three things
  only the symbol table knows: the closure's **name**, which has to be stable
  across translation units (`__lambda_{enclosing function's mangled symbol}_{n}`,
  so two units reading one `inline` function agree and two functions never
  collide), **what `[=]` and `[&]` actually capture**, which is every local
  name the body mentions and no other, and the **deduced return type**, which
  is the type of the first `return` in a body that has not been bound yet.
  That last one is a two-pass bind: the body is bound speculatively with every
  piece of per-function state saved and the error list truncated afterwards, a
  lambda met during the speculative pass gets no body so nothing dead is
  emitted, and the real bind happens later in the ordinary order. A
  by-reference capture is an `Ty::Ref` member, which this compiler already
  stores as a pointer and reads through, so `[&]` needed no new storage class.
  Eleven shapes measured identical to g++: `[]`, `[=]`, `[&]`, `[x]`, `[&x]`,
  `mutable`, a written `-> R`, a deduced `R`, a lambda called immediately, a
  lambda through a template parameter, a lambda by const reference, a lambda in
  a loop, and a lambda in a struct. A **capture-less** lambda also converts to
  a plain function pointer, by emitting the `_FUN` static the Itanium ABI names
  for exactly that and taking its address. Two refusals are left and both are
  declared with a case that proves a program reaches them: a **capture pack**
  (`[args...]`) and an **init-capture** (`[n = expr]`).

  **Multiple inheritance works, with the pointer adjustment, the secondary
  vtables and the thunks.** Each base gets its own subobject at its own offset,
  and every conversion to a base — written as a cast or implied by an
  assignment, an argument or a reference — adjusts the pointer and preserves
  null (`p ? (T *)((char *)p + off) : 0`, both directions, so a downcast
  subtracts). A class with more than one polymorphic base gets **one vtable
  group per base after the first**, each with its own negative offset-to-top,
  and an override reached through a secondary base goes through a
  `_ZThn<d>_<symbol>` thunk that takes `d` bytes off `this` before tail-calling
  the real body. `delete` through a secondary base now goes through the
  **deleting-destructor slot** (`vslot + 1`) rather than freeing the pointer it
  happens to hold — the old path aborted at run time with glibc's
  `free(): invalid pointer`, which is the loudest kind of wrong answer and was
  only found because the control was run beside it. Layout matches g++ on all
  fourteen shapes measured, including the two it would otherwise have got
  wrong: **tail-padding reuse** (a base subobject is allocated at the base's
  *dsize* when the base is not a C++03 POD for the purpose of layout) and the
  **empty base optimisation**. Both come from one mechanism, gcc's own: an "as
  base" record with the same fields and size = dsize, so the ordinary layout
  rules give the right offsets *and* a byte copy of a base subobject copies the
  right number of bytes. The blanket refusal is gone; one narrow one is left,
  **a polymorphic base written second** when the first base is not polymorphic,
  because that would move the vptr off offset 0.

  **Three defects were found on the way, and each was a wrong answer and not a
  refusal.** `int p = 10, q = 20;` declared **neither** name: a declaration
  statement with several declarators was lowered as a `Block`, and a block is a
  scope, so both locals died at the semicolon — destructors were the worse half
  of that. A `virtual` function on a class whose only base was non-polymorphic
  got **no vptr field**, so the first virtual call read a function pointer out
  of the base's first data member and segfaulted; the vptr condition said "has
  no base" where it had to say "has no polymorphic base". And `sizeof` differed
  from g++ on four of the fourteen layout shapes before the as-base record went
  in. All three are single-inheritance bugs that predate this row; none would
  have been visible without running the control.

  What does work, compiled and run: classes with methods, constructors and
  destructors, single inheritance, `virtual` through two levels, overloads,
  references, default arguments, namespaces, `new`/`delete`, function *and*
  class templates with two instantiations, member templates, `auto`,
  range-`for`, `constexpr`, operator overloading, `enum class`, `static`
  members, `static_cast` chains and `try`/`catch` with a throw.
- **G-14. C#: `event` — CLOSED, measured 2026-12-04.** Both forms C# writes an
  event in are read. **Was:** 37 lines of real C# read, then `expected a name,
  found keyword "event"`. (Before that it was recorded as stopping on top-level
  statements, which had since been passed.) **What it took: no new member
  shape**, because neither form of an event is a new kind of thing.
  `event Action Done;` is a **field** of the delegate type — not an
  approximation of one, but exactly what the C# compiler itself generates as
  the backing field — so the parser returns a field, and `event Action A, B;`
  falls through to the same flattening `int a, b;` already used.
  `event Action Done { add { … } remove { … } }` is a **pair of methods**,
  `add_Done` and `remove_Done`, each taking one parameter of the delegate type
  called `value` — those are the names the runtime looks for, and `value` is
  the name the accessor body refers to, so lowering it that way is what makes
  the body mean what it says. `event` is read between the modifiers and the
  type rather than inside `modifiers`, because it changes what the declaration
  *is* and not how it is reached. **Still open inside the row:** the field form
  gets no `add_`/`remove_` pair synthesised round it, so a subscriber outside
  the declaring class has no method to call; inside it, the field is an
  ordinary delegate field and behaves like one. **And the real file this row
  was measured on now reads whole:** `CallControlsTests.cs`, 142 lines of
  somebody else's C#, parses to 2 types, 24 methods and 12 fields, and the one
  thing it refuses is `CancellationToken is not a type this compiler knows` -
  which is G-11's row, not this one.
- **G-32. C#: five constructs refused — CLOSED, measured 2026-12-05.** All
  five emit and run on the real .NET runtime.

  **An interface call, and interfaces were not what was in the way.** A
  class's base list was parsed and then **dropped** — `TypeDecl.bases` had no
  reader at all — so every declared type extended `System.Object` whatever it
  was written to extend, and the error the row recorded (`cannot convert #1 to
  #0`) was the only visible end of it. Recording the list closed four things
  in one change: the conversion `I i = new C();` needs, the **InterfaceImpl**
  row the runtime checks at type load, member lookup through a base chain, and
  the `virtual newslot final` an implementing method has to carry — the
  runtime matches an interface slot against nothing less, so a class could
  have the row, have a method of exactly the right name and signature, and
  still fail to load. The split between base class and interface happens in
  the **binder** and could not happen anywhere else: C# writes one
  comma-separated list and marks neither, and which is which depends on what
  the names resolve to. A second base class is refused by name.

  **A field of a generic class**, where the assignment path went straight to
  `set_V`, found no setter, and reported a missing one for something that
  never had one. A field is not a property; `b.V = 7` is a store.

  **An array initialiser** in a declaration — `int[] xs = { 3, 4 };` — which
  is the one place C# allows a brace list without `new int[]` in front of it,
  and it is legal only because the declared type says what the elements are.
  So it is read exactly there, which is why the old message (`` `{` cannot
  start an expression ``) was true everywhere else. `var xs = { 3, 4 };` is
  refused by name, because a brace list has no type of its own for `var` to
  infer.

  **LINQ, as the extension methods it actually is.** `xs.Sum()` is not a
  member of `xs`: it is `Enumerable.Sum(xs)`, a static method of another type
  brought into scope by a `using`, called with the receiver in front. So this
  needed no new call shape, no new instruction and nothing in the emitter —
  twenty-six methods, the `Func<T,bool>` predicate forms (`Where`, `Any`,
  `All`, `Count`, `First`) included, measured over an array and over a
  `List<int>`. Three things had to be right and each is a wrong answer
  otherwise: a method's signature is written in the **definition's** terms
  (`!!0`, not `int32`) or the MethodSpec names a method the platform has and
  the runtime says `MissingMethodException`; an array satisfies
  `IEnumerable<T>` by the runtime's own doing and not by any metadata, so that
  has to be known separately from a declared base list; and a lambda argument
  gets its delegate type from the extension method's parameter, which means
  the probe that works out what a call wants has to know about extension
  methods too. A missing `using System.Linq;` is **named** now rather than
  reported as a member the array does not have. A **selector** — `Select`,
  `OrderBy`, `GroupBy`, `Sum(x => …)` — is refused by name, because its result
  type is a second type parameter that only the lambda's own body decides, and
  a guess would compile: `Func<int, object>` accepts any body.

  **And `async`, where the state machine already worked and the entry point
  did not.** `async Task Main` is not an entry point the CLI accepts — the
  rule is void, int or uint — so the image loaded and died at startup with
  `MethodAccessException`, a message about the rule and not about the method.
  csc does not relax the rule either: it writes a **second** method, which is
  the real entry point, and that one calls the async `Main` and blocks on its
  awaiter. So does this. The awaiter itself is now worked out **from the
  awaited type** instead of being assumed to be `TaskAwaiter` for anything
  that is not a `Task<T>`: that is true of a `Task` and of nothing else, and
  `await Task.Yield()` is the counter-example, its awaiter being a struct
  nested inside `YieldAwaitable` — which also needed a TypeRef scoped to its
  enclosing TypeRef rather than to the assembly. `Task.Yield`,
  `Task.CompletedTask` and `Task.FromResult` are all reachable now, the middle
  one because a static property is read and never called, so nothing in the
  call path had ever seen it.

  **Four wrong answers fell out on the way, and every one of them compiled and
  ran before.** `int p = 3, q = 4;` declared **neither** name, because a
  declaration with several declarators was lowered as a block and a block is a
  scope — the same defect the C++ front end had, found the same day. An
  inherited field was invisible by its own bare name inside a derived method.
  `override` was parsed and dropped, so an override took a **new** vtable slot
  instead of the base's, and `B b = new D(); b.V()` ran B's body and printed
  the older answer. And the dropped base list was the fourth. None of them was
  a refusal; all four are the kind that ships.
- **G-15. `emit` passes an include path. CLOSED, measured 2026-12-04.**
  `emit c` over a file whose first line is `#include <stdio.h>` now compiles
  and runs, printing `librarian 7`, with the eight include-path entries this
  host has. Through that entry point every real C and C++ file used to die on
  its first include — `emit:1:2: stdio.h: no such file on the include path` —
  which is why all ten calculators declare `printf` themselves.
  **The fix is forwarding, not discovery, and that was the decision.** `emit`
  now collects `-isystem`, `-include`, `-I` and `-D` off its own command line
  and hands them to the driver it already drives. The other route — having
  `emit` go looking for `/usr/include` itself — would have been fewer
  characters and is against this tree's own rule: a toolchain path that
  changes the result is a **declared fact** on the command line, never ambient
  state, which is `crate::identity`'s whole argument and the reason
  `src/cc/sysinclude.sh` exists as a separate thing that asks the real
  compiler. A compiler that finds its own headers cannot say what it read.
- **G-58. Surviving a deep file. CLOSED, measured 2026-12-04.** 1,000 levels of
  nesting are read, and past that the answer is a refusal that names the file,
  the line and the limit — on all three front ends that read real source.
  It took two things, and a limit alone would have been the wrong one.
  **Measured** on Windows' one-megabyte main thread: 160 levels survived and 180
  did not, so a level of this recursion costs something near six kilobytes of
  frame — and a ceiling low enough for one megabyte would be about 150, which
  is a compiler that refuses what every other compiler takes. So the work now
  runs on a thread with 64 MiB of its own (`crate::STACK`) and the ceiling is
  set inside that with a factor of ten to spare. The guard itself is two
  counters at the two places the recursion turns: a parenthesis goes
  expression→unary→primary→expression and a block goes
  statement→compound→item→statement, so two guards cover both directions of
  nesting rather than forty.
  **And the other two parsers had the same defect ten times further out.** C++
  and C# took 2,000 levels on the new stack and died silently at 20,000, with no
  message at all — so the ceiling is in all three, and the probe asks all three.
  What it replaced: `thread 'main' has overflowed its stack`, the Rust runtime's
  line, with no file, no line and nothing an author could act on. The control
  still reads further than we do — 1,600 — but a stated limit and a crash are
  not the same kind of thing.

## 3. The code the compiler generates

- **G-33. Two targets. CLOSED, measured 2026-12-06.** `src/cc/a64.rs` is a
  second code generator over the **identical tree out of the identical
  parser** - nothing in the front end knows there are two - and the row is
  closed on programs that **RUN** rather than on assembly that was emitted.
  `ARCH=aarch64 bash src/cc/check.sh` builds each case with `cc -S
  --target=aarch64-linux-gnu`, hands the assembly to the cross toolchain, runs
  it under `qemu-aarch64` and compares with `aarch64-linux-gnu-gcc` building
  and running the same source: **415 of 436 agree**.

  **The row was open for a reason worth keeping.** Until this day there was no
  `aarch64-linux-gnu-as`, no cross `gcc`, no `objdump` for the architecture and
  no `qemu` on this machine - so a backend written here could not have been
  assembled, run or compared, and this row's own probe asked only for assembly
  **text**, which a generator wrong in every instruction would have satisfied.
  The toolchain went in first, the **control** was proved end to end second -
  the cross `gcc` emitting `mov w0, 7` for `3 + 4`, assembled, linked static,
  run under `qemu`, its exit status read back - and only then was a line of the
  backend written. The probe asks the same way now: it compiles, assembles,
  links, runs and compares one program with a call, an array, a loop, a
  remainder, a comparison and a switch in it.

  **What it covers:** integer and pointer C, both binary floating-point types,
  and **records by value**. Literals of every width, locals, parameters and
  globals, the full arithmetic, bitwise and comparison set, signed and unsigned
  division and remainder, casts between every width and between integer and
  floating, address-of and dereference, array indexing and structure members,
  assignment and compound assignment, increment and decrement, `&&`, `||` and
  the conditional, every loop form, `if`, `switch`, `break`, `continue`, `goto`
  and labels, atomics as a **load-exclusive / store-exclusive loop** because
  base ARMv8 has no single instruction for one, arguments in **both register
  files counted separately** as AAPCS64 counts them - which is where that stops
  being bookkeeping, since `f(long x 8, double d)` has nine parameters and
  every one of them is in a register - and arguments and parameters past the
  eighth of their own file on the stack.

  **And a record by value is not the other backend's rule with different
  register names**, which is why it is a type of its own here. System V
  classifies an aggregate eightbyte by eightbyte and will split one across both
  register files; AAPCS64 asks three questions in order, and a record goes
  wholly into one file or wholly behind a pointer. Is it a **homogeneous
  floating aggregate** - one to four members, every leaf the same floating type
  - then one vector register each. Else is it **sixteen bytes or fewer** - then
  that many general registers, eight bytes of the object apiece. Else the
  **caller makes a private copy and passes its address**, and a return value
  that size is written through a pointer the caller leaves in `x8`.

  **The classification was measured against the cross compiler before it was
  written**, over fourteen shapes, and `target/g40/abi64.sh` is the question:
  two doubles arrive in `d0` and `d1`; four floats in `s0` to `s3`; an array of
  two doubles in `d0` and `d1` as well; two longs in `x0` and `x1`; three longs
  as a **pointer** in `x0`; five floats the same way, because twenty bytes is
  neither homogeneous enough nor small enough; an `int` beside a `float` in
  `x0` alone, because they are not the same type; three `char`s in `x0`;
  bit-fields in `x0`, because a bit-field's type is its storage unit; and a
  **union of two doubles in `d0` as ONE member**, which is the case that
  decided how the count is computed. **The count comes from the SIZE and not
  from counting the leaves**: that union has two members and is eight bytes, so
  it is an aggregate of one, and counting leaves would have said two and put
  the second half of the object in `d1`. The same arithmetic rejects an
  aggregate with a **hole** in it without needing a padding rule of its own.

  **Four decisions in the record work worth reading.** A record over sixteen
  bytes is copied **into the callee's frame** rather than read through the
  pointer it arrived in: that costs a copy and buys the whole of the rest of
  the file, because every reader there works on a local that is simply at an
  offset from `x29`, and an indirect local would need every one of them to know
  which kind it was looking at - and the copy is sound because the ABI says the
  caller's copy is private. The caller cuts **one** block for the overflow
  arguments and every private copy together, because the copies have to
  outlive the call and two allocations is one more thing to get wrong. `x8` is
  loaded **last**, after every argument, because it is not an argument register
  and so has no ordering constraint with them - and a function that returns a
  big record **saves it to a frame slot in its prologue**, because `x8` is
  caller-saved and a call on the way to the `return` destroys it. And a partial
  eightbyte is read and written **at its own width**: eight bytes of a
  twelve-byte struct is a read four bytes past the object, which faults only
  when the object ends a page, and that is the worst frequency a bug can have.

  **Twenty-five shapes were run against the control before the suite was spent
  on them** - `target/g40/recsmoke.sh`, each compared by **exit status**, so
  that a wrong register, a wrong offset and a wrong copy all show up as a
  number - and all twenty-five agreed on the first build, including a memory
  return with a call between the entry and the return, a discarded memory
  return, a three-byte struct, a struct argument after five scalars, and a
  round trip.

  **Three decisions from the integer work, still true.** The frame pointer is
  set up **even in a leaf**, because the expression stack moves `sp` and a
  local addressed off `sp` would change offset in the middle of an expression.
  The expression stack moves **sixteen bytes at a time**, because AAPCS64 wants
  `sp` sixteen-aligned at every instruction that uses it and a violation shows
  up as a fault in the **callee**. And `.align` means a **power of two** here
  and a byte count on x86-64, so copying the other backend's line would have
  over-aligned every object by a factor of its own alignment - which assembles,
  runs, and is visible only in the section's size.

**What is left, as counts and by name**, because a row that closes is not a
  row that is finished: **21 of the 436 fail**, and this suite is **RED** in
  `tools/all.sh` because of them. **Ten are variadic functions**, every one
  stopping at `va_start`, which needs the AAPCS64 **register save area** - the
  eight general and eight vector argument registers written to the top of the
  frame on entry - and a `va_list` of **five fields** rather than the single
  pointer System V gets away with. **Seven are variable-length arrays**,
  refused by the name of the array, because `sp` would have to move inside the
  frame and the whole of this backend addresses locals at a fixed offset from
  `x29` on the assumption that it does not. **Four are inline assembly**, and
  that one is not work pending: the template holds instructions written for the
  other architecture and cannot be translated at all, so a refusal is the end
  of it and not a gap.

  **Three of the 21 are negative cases counted VAGUE rather than wrong**, which
  is worth reading as a shape and not a tally: the suite wants the refusal to
  name a detail **inside** a feature - a jump past a variable-length array, an
  unknown constraint letter, a floating operand in an `asm` - and what it gets
  names the whole feature instead, because the coarser refusal fires first.
  That is a message that could be better, not an answer that is wrong. **And
  nothing here is silently wrong**: all 21 stop with a message naming the
  construct and the reason, which is the only honest thing a code generator can
  print for a shape nobody has measured it on. **Records by value, floating
  arguments past the eighth, and `_Alignas` on a local are not in this list** -
  they were, and they are not now.
- **G-16. CLOSED, measured 2026-12-06.** `-O2` emits **25** lines where no
  flag emits **26**, and all **450** of `src/cc/check.sh`'s cases compile,
  **run** and agree with the control compiler **at both levels** — which is
  the question that matters about an optimiser, not the line count. The sweep
  over libuv reads 62 asked, 0 failed at both levels too. It used to be that
  `-O0`, `-O1`, `-O2`, `-O3`, `-Os` and `-Ofast` all produced assembly
  byte-identical to no flag at all, and the driver's own comment said why:
  every `-O`, `-W`, `-f`, `-g`, `-m` and `-std=` was accepted and ignored, "so
  the driver can stand in for cc in an existing command line". `-O` is now a
  field in `Options` beside `-g`, which is the other flag here that changes
  what is emitted.

  **What it is is a peephole pass**, `src/cc/peephole.rs`, and that module says
  at the top of the file what it is *not*: there is still no optimiser over an
  intermediate form, because this emitter builds a `String` and leaves no
  instruction list to walk — so the pass **reads the lines back**. That is a
  real limitation and it is stated rather than hidden; every rule is refused
  the moment it cannot see what it needs, and a line the module does not
  recognise is a line it leaves alone. The alternative was a second
  intermediate form between the parser and the emitter, which is a bigger
  change than this row asks for — and a peephole pass is not a stand-in for
  one: `gcc` has one too, after everything else, because some shapes are only
  visible once the instructions exist.

  **Six rules, each of which only ever shortens.** A push straight into an
  adjacent pop becomes a move — the commonest shape here after `mov`, because
  a call pops its last pushed argument immediately. An address computed and
  read one instruction later becomes one load: `lea -16(%rbp), %rax` then
  `mov (%rax), %rax` is `mov -16(%rbp), %rax`, which is *every* read of a
  local this compiler did not promote. The stack round trip round a binary
  operation goes two ways — where the pop is into `%rdi` and the next
  instruction operates on it, five instructions become two and the operation
  **names the source itself**; otherwise the pushed value is materialised at
  the pop instead of carried there through memory. A constant goes straight to
  its destination rather than through `%rax`. A value stored into a frame slot
  and read straight back out of it keeps the store and drops the load, because
  the register it would load into already holds what was stored. And a jump to
  the label below it goes.

  **The sixth rule found a defect in the compiler rather than in itself**, and
  that is the only reason this row's number moved. Written as stated above it
  is wrong for a `volatile` local, where the reload *is* the meaning of the
  qualifier - so the first version of it was refused for any function holding
  one. Asking which functions those were showed that `src/cc/parse.rs` had
  been **discarding `volatile` entirely** for as long as its dropped-qualifier
  list had existed: the word reached no part of the back end, so `promote` had
  been keeping volatile locals in registers all along, with or without `-O`.
  The qualifier is a field on a local now, it keeps such a local in its frame
  slot and off both the promoter and the vectoriser, and the peephole is told
  the names of the functions to leave alone. **The row could have been closed
  by rewriting the question instead**, and that is what makes the distinction
  worth writing down here.

  **What stops each one is the whole of the work.** A source register must be
  untouched in between, which `touched` over-reports on purpose — the
  direction of that error is the point. A frame slot needs nothing in between
  that writes **memory**, since a store through a pointer could be to that
  slot and nothing here can follow one. `%rsp` is not `%rbp`, because the push
  this rule removes *moves* the stack pointer, so `8(%rsp)` means two
  different addresses either side of it. A slot may be read narrower than it
  was loaded and not wider, because the upper bytes of a narrow load are
  zeroes the load wrote and not the slot's own next bytes. `%rax` has to be
  dead where the deleted `mov` was. A `.cfi` directive in between stops
  everything, because one of those describes the stack depth the rule is
  changing. And a label **ends a run**: every label inside a function here
  begins with `.L`, so the first version of the module read `.Lret.f:` as a
  directive and reasoned across a join — which is why `jmp .Lret.f` survived
  its own rule until a test asked.

  **Two defects it found elsewhere.** The rule order is not arbitrary: the
  reload rule run first takes the `mov %r12d, %eax` that the stack rule needs
  in order to see which register the pushed value came from, so it removed one
  line and blocked four. And folding a constant into the operation that reads
  it produced `imul $4, %eax`, which `src/asm.rs` refused — **97 of the 423
  cases** at `-O2`, every one of them that cause and nothing else — so the
  assembler learned the form: `0x6b` with a signed byte, `0x69` with a signed
  double word, three operands with two of them the same, and **byte-identical
  with `as`** over ten spellings including `%ax`, `%r13` and a negative
  immediate.

  **On a real translation unit it is worth 5.7%:** libuv's `fs.c` goes from
  19,036 lines to **17,945**. That does not close G-34 and is not meant to —
  3,570 of the lines that are left are a push and a pop whose partner is far
  away, and getting rid of those is a change to the emitter rather than a pass
  after it.
- **G-34. We emit more instructions than the control, and a quarter fewer
  than we did. Measured 2026-12-06.** libuv's `fs.c` is **13,879** lines of
  assembly here against the control compiler's **7,894** with no optimisation
  flag — **1.7x**, down from 19,036 and 2.4x the same morning — and
  **13,263** against its **6,130** at `-O2`, **2.1x** down from 2.9x. Counting
  **instructions** rather than lines, which is the honest number because the
  directives are CFI and debug information and not code: **9,933** against
  **3,837**, **2.6x** down from 3.8x. And **`as` assembles it**, which the
  probe requires: a line count on its own would have closed this row for
  assembly the assembler refuses, which is a shorter file and not a better
  compiler.

  **Five changes, and every one of them is a shape the emitter was writing
  and did not need.**

  **A place the machine can name is one instruction.** `p->flags` was the
  address of `p`, then the field's offset added, then a load through the
  result; `movl 104(%r12), %eax` is the whole of it. The same applies to a
  local in a frame slot and to `*p` for a pointer `promote` put in a
  register, and a field is a constant away from its object so a place plus a
  field is still a place. `add` went from **1,165 to 318**.

  **A condition branches instead of being computed.** `if (a < b)` used to
  emit the comparison, `setl %al`, `movzbl %al, %eax`, `cmp $0, %eax` and
  then the branch — five instructions where two will do, and the two in
  the middle existed only because the value was being made for nobody. `&&`
  and `||` were worse: they ran the whole short-circuit path, materialised a
  1, jumped over, materialised a 0, landed on a label, and then tested the
  number they had just made. Asked for a **branch** instead, the same
  expression is two comparisons and two jumps. `setcc` went from **337 to
  13** against the control's 6.

  **An assignment to a slot keeps no address.** It used to take the
  destination's address, push it, evaluate the right-hand side, pop the
  address into `%rdi` and store through it: 630 of those round trips in this
  one unit.

  **A constant or a register operand is named, not pushed.** Every binary
  operation was four instructions before the operation itself. And **for a
  commutative operation either side will do**, which is where the win
  actually was: every array index is emitted as `base + i * width` with the
  base — a pointer parameter, which `promote` keeps in a register — on
  the **left**, so the foldable side was always the wrong one. Swapping is
  sound because a direct operand has no code and no effect, so there is no
  evaluation to reorder; a side with a call in it is never one. A field in
  memory can be an operand too, under the one extra condition that the other
  side provably cannot change what is at that address.

  **And `%al` is set only for a callee that might be variadic.** It used to
  be set before every call: **354** instructions in this unit against the
  control's 5, each one writing a register nothing goes on to read. The rule
  is the ABI's and it is exact rather than a guess — `%al` is part of the
  variadic convention, so a callee whose prototype is *known* and fixed never
  looks at it. `FuncTy::has_proto` is the other half of the condition and not
  an extra: `int f();` is a function with an unspecified parameter list, and a
  call to one may reach a variadic definition. 354 became **2**.

  **All 423 cases of `src/cc/check.sh` compile, run and agree with the control
  at both levels** after every one of those, which is the only reason any of
  it is in the tree.

  **What is left is the expression stack, and it is the whole of the
  remaining distance.** 1,159 pushes and 1,155 pops against the control's 134
  and 239, and 4,088 `mov` against 1,405. Every intermediate value still goes
  to memory, because this emitter has no register allocator for expressions
  — only G-17's one register per local for the whole of a function. The
  row stays open because the probe asks for **parity** and 1.7x is not parity.
- **G-35. Gate 3's second axis had no gate — CLOSED, measured 2026-12-06.**
  The benchmarking gate says measure the cost of compiling *and* the speed of
  the result; the second half was "satisfied by construction" while nothing
  here generated code, and this tree generates code now. **Our output is no
  slower than the control compiler's at the same level on either shape, and on
  one of them it is faster.** Three runs, quiet machine, best of three each:
  the arithmetic loop takes **366–370 ms** against the control's
  **441–454 ms**, which is **0.81–0.84x**; the call-and-memory loop
  takes **59–77 ms** against **60–77 ms**, which is parity. It was
  **1.0–2.1x** and **1.2–1.7x** earlier the same day.
  **This row closed on G-34's work and on nothing of its own**, which is worth
  saying plainly rather than claiming a separate piece of engineering: the five
  shapes the emitter stopped writing — a place the machine can name, a
  condition that branches instead of being computed, an assignment that keeps
  no address, a named operand instead of a push and a pop, and `%al` set only
  for a callee that might be variadic — took a quarter off the line count
  and the same quarter off the clock. The two axes of G-34 and G-35 turn out to
  be one axis as long as every intermediate value is a memory round trip.
  **The distance to the control's `-O2` is not closed, and this row does not
  ask for it:** **1.45–1.59x** on the arithmetic loop and
  **6.6–8.6x** on the call-and-memory one. The second number is large for
  a reason that is one missing optimisation and not a mystery — at `-O2`
  the control *inlines* the four-line function that loop calls 16 million
  times, and this compiler inlines nothing at all.
  **Both programs agree on the answer on every run**, which is the half of
  this measurement that matters more than the times: a faster program that
  prints a different number is not a faster program. And it is **not the
  assembler** that was ever slow here — the same assembly assembled by us
  and by the control runs the same — so this was the code the generator
  chose, and it is the generator that changed.
  The spread across runs is the machine's, not the compiler's, which is why the
  probe carries a 10% margin: the bare comparison said `1009 ms against 1075`
  in one run and `1166 against 807` in the next, and a gate whose verdict flips
  manufactures both a false pass and a false failure.
- **G-17. No register allocator — CLOSED, measured 2026-12-06.**
  `cc::x86::promote` gives a scalar local one of the five callee-saved
  registers — `%rbx`, `%r12`, `%r13`, `%r14`, `%r15` — for the whole of a
  function. **Measured:** a two-argument function names the frame **not once**,
  where it named it five times before (the control names it four times at
  `-O0` and none at `-O2`). The probe also **runs** the function, because "no
  frame slot" alone would close this row for an allocator that produced wrong
  code — and §4 is five rows of exactly that failure elsewhere. All **423**
  cases of `src/cc/check.sh` compile, run and agree with the real compiler, and
  all **317** byte-comparison cases stay byte-identical to the platform
  assembler's output.
  **Callee-saved is the design and not a convenience.** The ABI promises those
  five survive a call, so a register held for a whole function needs no
  liveness analysis and no interference graph; the cost is one push and one
  pop, paid once.
  **The soundness rule is one sentence: a register has no address.** Every
  access to a local goes through `addr()`, which produces an address, so a
  local is promotable only when every one of its nodes has one of exactly three
  parents — `Load(Local)`, the left of `Assign(Local, _)`, the place of
  `PostIncDec(Local, _)` — the three for which `expr()` has a register path.
  `addr()` **returns an error** if it is ever handed a promoted local, which is
  the backstop that keeps the analysis and the emitter from drifting apart
  quietly, and the matches carry no wildcard, so a new `ExprKind` breaks the
  build rather than being promotable by default. Two things refuse a whole
  function: **inline assembly anywhere**, because a clobber list can name
  `r12`, and a `try` or `throw` anywhere, because a landing pad is entered from
  the unwinder.
  **Five defects, four of them found by running programs rather than by reading
  the output.** A stack-passed parameter was read at `16 + 8*idx` from `%rbp` —
  but pushing *k* registers before `push %rbp` moves `%rbp` 8*k* lower, so
  every stack argument, every variadic spill and every `DW_OP_fbreg` offset was
  wrong by exactly that much; `Fn::cfa` is that distance now, and everything
  above `%rbp` is measured from it. An **odd** number of saves left `%rbp` only
  8-byte aligned, and a variadic function's `movaps` into the register save
  area **faulted** — the fix is `sub $8, %rsp` *before* the pushes, which pads
  the frame pointer and not merely the stack pointer. Then the pad was never
  dropped, and `ret` took it as the return address: nearly every program
  segfaulted. The CFI was incomplete *between* the pushes, where an unwinder
  may be asked from any instruction. And a promoted local was still described
  to DWARF by a frame offset where it has to be `DW_OP_reg0 + n`, which is
  G-36's side of this row.
  **What is still true** is the expression stack: every intermediate value
  still goes to memory, and that is most of what G-34 counts. The line count
  came down from 19,798 to 19,036 and the arithmetic benchmark from 2.2x to
  1.8x the control's `-O2`.
- **G-36. No debug information — CLOSED, measured 2026-12-05, re-measured
  2026-12-06.** `cc -c -g`
  writes 315 bytes of `.debug_info`, sixteen line-table entries, and
  `.debug_abbrev`, `.debug_line` and `.debug_str` beside them — and **gdb uses
  them**: it stops at `dbg.c:15`, prints `p` as `{x = 3, y = 4}`, `xs` as
  `{1, 2, 3, 4}` and an enumeration as `green` rather than `1`, and a division
  by zero in our output names `crash.c:4`, which is the divide.
  **315 bytes and not 320, because of G-17:** a local in a callee-saved
  register is described by one byte, `DW_OP_reg0 + n`, where a frame slot needs
  a two-byte `DW_OP_fbreg` expression — and a promoted local described by a
  frame offset would have had a debugger print whatever else that part of the
  frame held, so the location had to follow the allocator.
  **This row went red on the way, and that is worth keeping.** The re-measure
  read `gdb did not read the struct; gdb did not read the array` while every
  location in `.debug_info` was correct. The assembler was **dropping every
  `.cfi_` directive**, so no `.eh_frame` existed at all, and gdb was falling
  back to the frame-pointer heuristic — CFA = `%rbp+16` — which had been true
  of every prologue this compiler had ever written until G-17 pushed saved
  registers in front of `%rbp`. `info frame` gave
  `saved rip = 0x400c000000000000`, which is `3.5` as a double: a local, read
  as a return address. The fix is in G-40, where it belongs; the lesson is that
  this row had been passing on a **guess a debugger makes** rather than on
  anything we wrote.
  **The work is split between two programs, and that is the design rather than
  a shortcut.** `.debug_line` is built by the **assembler** from `.file` and
  `.loc` directives, because a `.loc` names a line at a point in the
  instruction stream and only the assembler knows the byte offset that point
  lands at once instruction lengths are settled — a compiler writing the line
  program itself would be writing addresses nobody has chosen yet. The DIE
  tree is written here, because nothing in an assembler knows a C program's
  types. **Version 4 and not 5**, which gcc 13 writes: version 5 moved file
  names into a `.debug_line_str` section and `.file 0 "dir" "name"` is
  understood by some assemblers, by others only behind a flag, and by older
  ones not at all — and a unit whose `.debug_info` says 5 while its
  assembler-built `.debug_line` came out as 4 is not a mismatch a reader can be
  relied on to forgive.
  **Every type this compiler has is described,** which is what makes the row
  closed rather than narrowed: base types with their own encodings, so a `char`
  prints as a character and a `_Bool` as `true`; pointers; arrays; structs with
  members at their offsets; unions; enumerations with their enumerators;
  function types; and incomplete records as declarations. The tree is **built
  and then emitted** rather than printed as it is walked, because `DW_AT_type`
  is a four-byte offset of another DIE from the start of the unit: printing
  would mean knowing, as the first DIE goes out, where the twentieth will land.
  **Four things that would each have been a wrong answer.** A subrange's
  `DW_AT_upper_bound` is the **last valid index**, so an array of ten is nine —
  the count would have had every array printed one element long, with a
  neighbour's bytes as the last. A signed LEB's length is what the encoder's
  own loop writes and not bits over seven, which gets `-1` and `64` wrong and
  moves every DIE after them. The first DIE is at **eleven**, the DWARF 4
  header's size, and a reference computed from zero lands inside the header.
  And `.Letext0` has to be written back in `.text`, because the string pool had
  left the output in `.rodata` and a code range measured between two sections
  is an assembler error — which would have failed every program with a string
  in it.
  **The row's own probe was also lying.** `readelf -S` numbers a section
  `[ 6]` with a space inside the brackets and `[11]` without one, so the column
  a name lands in depends on its index — and the test for `.debug_info`'s size
  read `$2`, which is true only for a two-digit index. It answered `no
  .debug_info bytes` about an object that had 111 of them. A false FAIL, the
  same lie as a false PASS, and the second one this register has found in two
  days.
  `-g` is also the first flag out of the driver's **accepted-and-ignored**
  list, so it is declared: a field on `Options`, carried onto a per-unit
  compile, `-g0` to turn it off, and deliberately **not** a fact in the
  published surface — the surface is this unit's declarations, and a dependent
  must not rebuild because this unit was compiled with debug information.
  **What the row leaves behind:** a bit-field member is left out rather than
  described without `DW_AT_bit_size`, which would show its neighbours' bits as
  part of its own value; a variable-length array's name is left out, because
  its slot holds a pointer and describing it as the array would have a debugger
  read the pointer's own eight bytes as the first elements; the C++ front end
  records no declaration site for a local, so a C++ unit's DIEs describe its
  functions and not their variables, and its `break` and `continue` carry no
  line; a bare `return;` has no line either, for the same reason — no
  expression to take one from; there is no `DW_AT_ranges`, so a unit with a
  `comdat` function in a section of its own carries no range at all rather than
  a wrong one; nothing is written for a global, a typedef or a `const`; and
  `DW_AT_comp_dir` is this host's own directory, which a compiler running on
  Windows and emitting objects for Linux cannot know the target's name for.
  **The class files were taken out of this row on 2026-12-05 too**: since G-45
  closed they carry a `LineNumberTable` and a crash in our Java output says
  `T.java:5`. No class file carries a `LocalVariableTable`, so a Java debugger
  still sees slot numbers where it wants names, and that is named in G-45.
- **G-37. No warnings — CLOSED, measured 2026-12-04.** It gives both warnings
  the control gives, at the same lines and columns and in the same order, and
  it still does not give the two the control declines to give. **Was:** `-Wall
  -Wextra` over an unused local and an assignment inside an `if` produced
  nothing, and every `-W` fell into the driver's accepted-and-ignored branch.
  **What it took:** a `-Wall | -Wextra | -W` arm that sets a flag (`-w` clears
  it), and a `parse_warned` that hands the warnings back *alongside* the result
  rather than inside it — so a file with an error gets its warnings reported
  too, which is what the control does. `Local` grew a `used` flag, set at the
  one place a name resolves to a local: every read **and** every assignment's
  left side, deliberately both, because the control does not warn about a local
  only ever assigned to and warning there would be a warning the control does
  not give. The parser keeps the declaration locations of the locals an *author*
  wrote, so nothing has to filter out a parameter or one of this compiler's own
  temporaries by the spelling of its name. **The exactness was the work.**
  Measured first: gcc 13.3 warns about `if (x = 2)` and says nothing at all
  about `if (x += 2)` or `if ((x = 2))`. The AST cannot tell those three apart —
  `+=` desugars to the same `Assign` node and parentheses leave no node behind —
  so the fact is recorded as the `=` is read and cleared by `primary` when it
  reads a parenthesised expression, which is exactly the author writing the
  parentheses the warning asks for. All four truth-value contexts (`if`,
  `while`, `do`-`while`, a `for`'s middle clause) go through one `condition`, so
  they cannot drift apart. Honouring these flags is **not** the silent
  honouring that branch warns about: a warning goes to stderr and the object
  file is byte for byte the one the same command without them produces, so
  nothing here became a fact in the identity. Three real files compiled with
  `-Wall -Wextra` give nought warnings from both compilers, which is the check
  against the opposite mistake. **Still open inside the row:** every other `-W`
  is accepted and ignored by name, and deliberately so — a compiler that took
  `-Wshadow` and then said nothing about a shadowed name would be claiming to
  have looked.
- **G-38. Hardening and sanitizers are accepted and ignored. CLOSED, measured
  2026-12-06.** Both flags now do what they say, and a sanitizer that is not
  implemented is **refused** rather than swallowed. The program the row is
  measured with writes nine bytes into an eight-byte buffer, which is a
  stack-buffer-overflow the control reports at run time, so a silent run was
  ours and not the program being safe.

  **`-fstack-protector`, `-all` and `-strong`: one guard word at the top of
  the frame.** It is read from `%fs:40`, which is where glibc keeps the
  per-thread guard and where gcc reads it from too — and that matters for
  more than agreement, because a guard in a global would be the same value in
  every thread and readable by anything that can read memory, when the whole
  point of it is that the program cannot say what it is. It is checked at the
  single return label every `return` in the function jumps to, so one copy
  covers every path out including the one that runs off the end, and a
  mismatch calls libc's own **`__stack_chk_fail`**. `nm` finds that symbol in
  our object where it finds it in the control's, and the overflow ends in
  `*** stack smashing detected ***: terminated` exactly as the control's build
  does. The guard is the **first** slot in the frame, at `-8(%rbp)`: every
  other slot is laid out below it, so an overflow walking up out of any local
  reaches the guard before it reaches the saved registers and the return
  address.

  **`-fsanitize=address`: sixteen bytes of red zone above every array.**
  Filled with 0xf1 — AddressSanitizer's own stack red-zone byte, so anyone
  reading a core dump finds the pattern they already know — on the way in,
  and compared piece for piece on the way out. The frame grows **downward**,
  so a write past the end of an array goes **up**: the zone is allocated
  *before* its array and therefore sits above it. The report goes to file
  descriptor 2 with `write` and then calls `abort`, and not through stdio,
  because `abort` is not required to flush a buffered stream and a message
  handed to `puts` can be lost exactly when it matters. The overflow now
  prints `ERROR: AddressSanitizer: stack-buffer-overflow (librarian red zone,
  checked on return)`.

  **Three things this is not, and all three are in the message or the code.**
  It is **not AddressSanitizer**: there is no shadow memory, no instrumented
  allocator and no poisoning of freed storage, so a heap overflow, a
  use-after-free, an overflow of a global and any **read** past an array are
  all invisible. The check is at the **return** and not at the store, so the
  report names no address — printing one would be printing the red zone's
  own address as though it were the program's mistake. And the three
  spellings of the stack protector are **one strength** here, which is the
  strongest of the three and never weaker than what was asked. Only a struct
  is left out on purpose: writing past one of its members lands in the next
  member, which is a question about the member rather than about the frame.

  **And every other sanitizer is refused by name.** This row was never only
  about two flags — it was about a command line asking to be protected and
  being answered yes. A swallowed `-fsanitize=undefined` is the same lie the
  swallowed `-fsanitize=address` was, so the ones that are not implemented now
  stop the build and say what is: *`-fsanitize=undefined` is not implemented:
  `-fsanitize=address` is, as a red zone above every array in a frame checked
  when the function returns, and nothing else here sanitizes anything*.
  `-fno-sanitize=` is still accepted, because not sanitizing is what this
  compiler does.

  **It needed the assembler too.** `%fs:40` has no base register, and a
  segment override with an absolute displacement was not a form this tree
  could assemble at all: prefix `0x64` **in front of the REX byte**, mod=00
  with rm=100 to say there is a SIB, and a SIB with base=101 and index=100 to
  say no base, no index, four bytes of displacement. Every one of those three
  fields means something else in any other combination, so the bytes are
  asserted rather than described — and six spellings, loads, a store, `xor`
  and `cmp`, 53 bytes in all, come out **byte-identical with `as`**.

  **The cargo test beside the probe was itself a false FAIL waiting to
  happen.** It looked for the strings `asan` and `__sanitizer` in our
  assembly, which are the names of *clang's runtime library*: a criterion
  that would have gone on failing a correct implementation which does not call
  that library. It now asks what a check **is** — whether a value is
  compared and a failure stops the program — and also asks that **no**
  hardening appear with no flag asking for it, since a compiler that hardened
  every program would satisfy the first question while the flags still did
  nothing.
- **G-39. Every error in one compile. CLOSED, measured 2026-12-04.** A file
  with three independent undeclared names now reports all three, and the count
  **matches gcc on both files it was asked about**: three of three on that one,
  and two of four on a file with a malformed struct in it — where gcc also
  reports two, and names the same two places.
  What it took is a resynchronisation point and a cap. The parser keeps the
  error, skips to where a statement or declaration can begin again — a
  semicolon at the brace depth it started at, or the enclosing brace, which is
  left for the loop that owns it — and reads on. Capped at **20**, because
  past the first error every message is read in a state the program did not
  intend, and the twentieth is likelier an artefact of the first than a defect
  of its own; gcc's own default is a hundred. The same place twice counts once,
  which is what stops a loop that cannot leave a position printing until the
  cap. The probe also asks that a file with nothing wrong in it still compiles,
  because the cheapest way to report many errors is to invent them.
  **Still open inside it:** the C++ and C# front ends stop at the first error.
  This is the C driver — the one with 394 cases over it.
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
  signed offset and needed no new instruction. The class file **was at version
  49** when this row closed, where the old inference verifier works a loop's
  frames out by iterating instead of wanting a StackMapTable at every branch
  target; **since G-45 closed on 2026-12-05 it is version 52**, the frame at
  the top of the round is written, and the verifier checks it instead of
  inferring it - so this row's loop is now verified rather than guessed at.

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
- **G-19. No floating point. CLOSED 2026-12-05.** All ten languages add two
  halves of seven as doubles and all ten were **run**. `Kind::Float` joined
  `Int` and `Str` in the stack form; `RegOp::Float`, `AddF`, `SubF`, `MulF`,
  `DivF`, `IntToFloat` and `FloatToInt` joined the register one; the three
  bytecode machines and the x86-64 encoder each write their own spelling.
  **The arithmetic was the easy half.** What took the work is that the ten
  disagree about floating point more than about anything else on this page, and
  a front end that followed one language's rule would compile the other nine's
  programs into wrong answers that all look like answers. Java widens an `int`
  in an expression **and** in a declaration; Kotlin widens in an expression and
  refuses to in a declaration, and has no cast syntax at all, only `.toInt()`
  and `.toDouble()`; Python's `/` is **true** division and returns a float for
  two ints where Java's and Go's floor; Rust, Swift and Go promote **nothing**,
  so `d + 3` does not compile in any of the three; and ArkTS has **one** number
  type and it is a double, so `let a: number = 3.5` is correct there and this
  reader refused it in its own words until today.
  **Four wrong answers were found by running.** A `Double` in a StackMapTable
  frame is **one** verification_type_info entry and **two** local slots, so a
  frame that counted entries put every later local in the wrong place and the
  verifier threw. CPython's marshal `TYPE_FLOAT` is a **decimal string** and
  `TYPE_BINARY_FLOAT` the eight bytes, so the obvious tag wrote a `.pyc` that
  imported and held a different number. `cvtsd2si` **rounds** and `cvttsd2siq`
  truncates, which is 4 against 3 for 3.9 and the only correct one for every
  language here. And Ark's `fldai` is 0x63 — `ldai` is 0x62 and the
  disassembler's own mnemonic table puts them adjacent — which was a justified
  guess until the real VM ran the program and printed the right number.
  **What the row leaves behind:** printing a double from a **native** binary is
  refused by name in the Rust, Swift and Go front ends. All three format a
  double by **shortest round trip**, the fewest digits that read back as the
  same bits, and no `printf` conversion does that — `%g` rounds to six
  significant digits and `%.17g` pads 7.0 out to `7.0000000000000000`. The JVM,
  CPython and Ark front ends print the double itself because each of those
  runtimes carries that algorithm; a native binary would need it compiled in,
  and `RegOp::Call` would need the SSE half of the System V convention as well,
  since it passes every argument in a general-purpose register and zeroes
  `%al`. Also left: a `scanf` read into a double, `%` on doubles (which is
  `fmod` and a call), and the single-precision `float` of all ten — this is
  `double` only.
- **G-20. Branch range. CLOSED on two machines of three, measured
  2026-12-04.** A branch with an arm past the short jump now encodes on the
  JVM and on CPython, and both were **run** — the class on a real JVM, the
  module on the real interpreter.
  **The JVM has `goto_w` and no wide conditional at all** — there is no
  `ifeq_w` in the instruction set and there never was — so a far `ifeq`
  becomes `ifne +8; goto_w far`: the test inverted and the wide jump stepped
  over. **CPython has `EXTENDED_ARG`**, and three of them in front of a jump
  give it a four-byte argument; `EXTENDED_ARG 0` means nothing, which is what
  makes a fixed reservation legal rather than a trick.
  Both encoders try the narrow form first and write the body again in the wide
  one only when a real offset did not fit. A per-branch choice would change
  instruction **sizes** and so move every offset after it — the relaxation
  problem an assembler iterates to a fixed point on — and two passes with no
  fixed point is the trade, at the cost of a few bytes a branch in a method
  that has one long arm.
  **Still open on Ark, and it is the machine rather than the encoder.** All 256
  single-byte opcodes were swept against `ark_disasm` and none of them reads as
  a five-byte `jmp`; that disassembler's own mnemonic table carries `jmp`,
  `jeqz` and `jnez` with no width-suffixed form beside them. So Ark's jumps are
  imm8 and imm16 only and ±32 KiB is the machine's limit. The route is a
  **trampoline chain**, not a wider opcode — and there is no `es2abc` on this
  machine to produce the control a guessed opcode would have to be checked
  against, which is the rule `crate::arkbc` was written under.
  **And a second limit this row never named.** In a long program Ark runs out
  of **inline-cache slots** before the branch range matters: one byte, 256
  sites, `more than 256 inline-cache sites, which needs the wide form of these
  instructions`. That is a separate wide form and a separate row's worth of
  work. Ark's answer is therefore a refusal by name, which is what the probe
  asks of it — a wrapped two-byte offset would land in the middle of an
  instruction.
- **G-21. Nothing raises — CLOSED, measured 2026-12-05.** Something raises and
  something catches it, on all three virtual machines. A Java and a Kotlin
  program divide by zero inside a `try` and catch `ArithmeticException`, a
  Python one catches `ZeroDivisionError`, an ArkTS one throws
  `new Error("x")` and catches it — and **all four run**, on a real JVM, on
  CPython 3.12 and on the Ark virtual machine, each printing `librarian 7` out
  of its handler.
  **None of the three machines has an instruction that opens a `try`**, and
  that is the fact the whole row is shaped by: the guarded range, the handler's
  address and the stack depth to unwind to live in a TABLE beside the code —
  the JVM's `exception_table`, CPython's `co_exceptiontable` (`SETUP_FINALLY`
  was removed in 3.11), Ark's try blocks in the code item. So a front end that
  parsed `try` and dropped it would compile, run, and print the wrong answer
  with the handler sitting there as unreachable code. The stack form carries a
  structured `Op::Try` and an `Op::Throw` for the same reason `Op::If` and
  `Op::While` are structured, one step sharper: a range is two offsets, and
  only the encoder knows them.
  **What is caught is a KIND and not a class name**, because the three machines
  share no exception hierarchy. A division by zero is
  `java.lang.ArithmeticException` on the JVM, `ZeroDivisionError` in CPython,
  and **nothing at all** on Ark — which runs JavaScript's arithmetic, where
  `7 / 0` is `Infinity` — so `crate::arkbc` refuses that kind **by name**
  rather than writing a handler the runtime can never enter, and the ArkTS
  program is the one that throws. The second kind is the catch-all, which all
  three have. And `except Exception:` is **accepted in Python and refused on
  the JVM**, both of which are right: Python's `Exception` sits above
  everything an ordinary program raises, Java's is a *sibling* of `Error`, so
  writing it as the catch-all there would produce a class handling strictly
  more than the Java source does. A form carrying the class name would have
  had one encoder wrong whichever way it was written.
  **The control is what this row turns on.** The same bodies with the handler
  taken off have to FAIL, and they do. Without it, a compiler whose `/` quietly
  did not fault would compute 7, print it, and satisfy every question about a
  handler without ever entering one.
  **Four wrong answers found by running.** Ark's `newobjrange` is **0x08**, and
  the first attempt used 0x09 — *and the program printed the right answer*,
  because 0x09 is `newlexenv` and takes one operand, so the count and the
  register were eaten as `ldtrue` and `ldnull` and what the body threw was
  `null`, which a `catch (e)` catches. `ark_disasm` read the bytes back, and a
  sweep of all 256 single-byte opcodes found the one that reads as
  `newobjrange 0x1, 0x2, v1`. A **JVM refused a method ending in `throw`** with
  `Expecting a stack map frame`: the encoder owes the container a `return` for
  a method that falls off its end, and nothing falls into an instruction after
  an unconditional raise — javac leaves it out and so does this. The frame at a
  handler has **exactly one** entry on its stack, the exception, because the
  machine clears the operand stack before entering — which is also why a `try`
  is refused where the stack is not empty, so no `try` inside an expression.
  And CPython's exception-table varint is six-bit chunks, most significant
  first, 0x40 on every byte but the last and 0x80 on an entry's first byte
  only — settled against a control with **forty statements** in it, because
  every value in a short program's table fits in one chunk and a one-chunk
  encoding cannot be told from four other schemes.
  **What the row leaves behind:** the exception *object* is dropped rather than
  bound, so `catch (e)` parses in all four front ends and the name goes nowhere
  — this form has three kinds and none is a reference, and a local holding an
  exception would be typed as a number on the JVM, where storing a reference
  into an integer slot is a class the verifier refuses to load; `finally` is
  refused by name in all four, because it runs on the path that raised *and*
  the path that did not, which is a third list of operations; a second `catch`
  clause is refused, being a second table entry tried in order; Kotlin's `try`
  as an **expression** is refused, its value being the last expression of
  whichever block ran, which is a third stack rule; and `except ... as e` is
  refused for the same reason the binding is dropped.
  **The native side already unwinds, and this row never covered it.** Our C++
  compiles `try`/`throw`/`catch` into real Itanium ABI exception handling —
  `.cfi_personality`, `__cxa_throw`, a `.gcc_except_table` with a call-site
  table and landing pads — and a thrown `int` caught in `main` prints the right
  answer; C# has had `try`, `catch` and `finally` in its own binder throughout.
  So the row's old wording, "the forms have no exception", was about the stack
  form and its four languages, which is what closed.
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
- **G-29. No vectorisation decisions — CLOSED, measured 2026-12-06.**
  The loop every vectoriser is measured on emits a **packed operation**, and
  the program it is in **runs nine times faster** than the same source at
  `-O0` and **level with the control compiler's `-O2`**. `for (int i = 0; i <
  n; i++) a[i] += b[i]` over a million ints, 300 times: **ours at `-O0` 626
  ms, ours at `-O2` 69 ms, the control's `-O0` 771 ms, its `-O2` 71 ms** —
  and all four print the same number. **A 9.1x gain cannot come from anywhere
  but the packed loop executing**, which is the measurement this row needed and
  the one that counting instructions in the output cannot give: a vector
  instruction that is emitted and then jumped over is a vector instruction
  nothing ran.
  **Was:** 100 lines of scalar assembly with not one SSE register in it,
  following from having no cost model and no floating point.

  **What it is is a vector loop in front of the scalar one.**
  `crate::cc::vector` decides and `cc::x86::vector_prologue` emits, and **the
  scalar loop is left exactly as it was.** The vector block runs four or two
  elements at a time while a whole vector still fits before the bound, and
  leaves the counter where it stopped — so the untouched scalar loop
  finishes the remainder. Three things follow, and all three are the reason it
  is built this way: **there is no epilogue to get wrong** (a trip count that
  is not a multiple of the lane count needs no special case, because the code
  that handles the odd tail is the code that handled the whole loop
  yesterday); **giving up is free** (every test the recogniser cannot satisfy
  jumps past the block to the program that was already correct); and **the 447
  cases of `check.sh` are still testing the scalar path** at `-O0`, so a defect
  in the vector path shows up as the two levels disagreeing rather than as both
  being wrong.

  **The aliasing question is settled at run time because it cannot be settled
  anywhere else.** `const int *b` is a promise about what this function writes
  and says nothing about whether `b` aliases `a`, and four lanes at a time is
  the scalar answer only when no lane's store is read by a later lane's load.
  Both spans start at the same element and have the same length, so they are
  **disjoint exactly when the distance between the two base pointers is at
  least the span in bytes** — one subtract, one absolute value and one
  unsigned compare, outside the loop. Two cases need no check at all: a source
  that is the **same local** as the destination, where the spans are identical
  rather than overlapping and every lane reads only the element it writes
  (which is what `+=` does, and checking it would mean `+=` never vectorised);
  and **two different local arrays**, which are two different objects that
  nothing can make overlap.

  **What it covers:** four and eight-byte elements; `+` `-` `&` `|` `^` on
  integers and `+` `-` `*` `/` on floats and doubles; a plain copy; a constant
  operand broadcast from `.rodata`; a pointer base or a local array base; a
  bound that is a local or a constant; and a counter that need not start at
  zero.
  **What it refuses, each for a reason and not an oversight:** one and
  two-byte elements, because C promotes them to `int` and truncates on the
  store — `paddb` computes exactly that for the five integer operations,
  but proving it from the cast chain is a different argument and **an argument
  I have not made is not an argument**; integer multiply and divide, which have
  no packed form before SSE4.1 and none at all respectively; reductions, which
  accumulate across lanes; a variable-length array, whose local holds a pointer
  rather than the elements; and any loop with a second statement, a non-unit
  stride, or a counter whose address the function takes.

  **Twenty-three cases in `src/cc/check.sh` hold it, and all 447 pass at both
  levels.** That shape is the test and not an accident: the vectoriser fires
  only at `-O2`, so the same programs compile scalar at `-O0` and vectorised at
  `-O2` and **both are compared against the same control answer**. Three of
  them hand it spans that overlap forwards, backwards and exactly; twenty of
  the twenty-three emit a packed operation and **three must not**. Separately,
  one program over `n` from -2 to 20, seven overlap offsets and twelve
  operation kinds gives **one identical hash from all four of** ours `-O0`,
  ours `-O2`, the control `-O0` and the control `-O2`.

  **The assembler had none of this.** Three `movdqu` forms and nineteen packed
  operations went into `crate::asm`, and **every byte of all twenty-two came
  out of GNU as on this host** rather than out of a manual or out of my
  arithmetic: they were written into one `.s`, assembled by the control,
  disassembled, and the bytes copied into the test.

  **And it cost G-16 its criterion, which is worth recording rather than
  quietly fixing.** That row asserted `-O2` emitted *fewer lines* than no flag
  over this very loop — right while the only thing `-O2` turned on was a
  peephole pass, which can only shorten. The vectoriser made the same unit
  **114 lines against 83**, and more text with a nine-times-faster program is
  not a regression. Failing there would have been a **false FAIL**, and the
  only ways to keep the old assertion were to refuse the vectoriser or to rig
  the unit so it no longer vectorised. So G-16 now asks the two questions it
  actually is, each on a unit that can answer it, and **both are stricter than
  the line count was**: on a reduction, which `cc::vector` refuses, `-O2` must
  still shorten the text; on this loop, it must emit a packed operation where
  no flag emits none.


## 3b. The assembler, the linker and the host

`librarian stages` reads the chain from the processor backwards: the last step
that is ours is a linker for five of the ten languages and a container for the
other five. These are the rows where that step is not ours, or not finished.

- **G-40. The assembler is ours — CLOSED, measured 2026-12-05, re-measured
  2026-12-06.** `crate::asm`
  reads the assembly **both** of this tree's code generators write —
  `crate::cc::x86` for C, `crate::x64` for every other language that reaches
  machine code through `crate::emitter` — encodes it, and `crate::asm::object`
  writes a relocatable ELF object. `crate::linker::assemble` spawns nothing
  and **has no fallback**: `--assembler` may name a path with nothing at it,
  an object still comes out, the program links, and it runs. **Was:** `-c`
  spawned `as`, and on Windows — the host this tree is developed and built on
  — there is no `as` at all, so `-c` was `could not run as: program not
  found` and every suite needing an object ran in a distro.
  **The scope was measured before a line was written.** The 317 single-line
  cases in `src/cc/check.sh` compile to 26,026 lines of assembly holding **73
  distinct mnemonics in 125 distinct (mnemonic, operand-shape) pairs**, six of
  which are four fifths of every line: `push r64` 2871 times, `pop r64` 2818,
  `lea mem,r64` 2218, `mov imm,r64` 1412, `mov r64,r64` 1238, `movl mem,r32`
  600. Anything outside that set is **refused by name** — an assembler that
  quietly dropped a line it did not understand would write an object missing
  an instruction, and a program that runs.
  **The control is the platform's own assembler over our own text,** compared
  byte for byte across all 317 cases, in `.text` **and** in `.eh_frame`:
  **317 of 317 byte-identical in both, none differing, none refused.** The probe carries eight of those shapes and
  not all 317 — arithmetic, branches, floats, structs, widths, atomics, a
  function long enough to need a four-byte jump, and a program that prints —
  because a probe runs on every suite run and 317 compiles do not; the 317 are
  the harness this row was built against. Getting there took eleven rounds and
  found **thirteen defects, and no test of the object's shape would have found
  one of them.** **Three were found by running the program and not by the bytes
  at all.** `.bss` was left out of every object — asking whether a section's
  bytes are empty leaves out the one section that has none by definition — so
  a `static int m[4096]` had no storage, its symbol fell into `.text`, and a
  benchmark **segfaulted with a `.text` byte-identical to the control's**. And
  `.loc` was refused: our own `-g` writes `.debug_line` **empty** with a label
  at offset zero and leaves the line program to the assembler, exactly as gcc
  and clang do, so dropping it as a comment took a closed row — G-36 went from
  `gdb` stopping at `dbg.c:15` to `cc -c -g refused the program`. The
  assembler builds the DWARF line program itself now, version 3, one row per
  `.loc`. **The seven the bytes found:** `movq %xmm0, %rax` encoded as `mov %rax, %rax` — the `q` read as a
  width suffix — so the value never left the vector register and the program
  returned whatever was in `%rax`. A call to a **global** symbol in the same
  section had its displacement written in, which is an object the linker
  cannot interpose. `lock` was written before the operand-size prefix where
  the control writes it after: `f0 66` locks correctly and is not the
  control's bytes. Branch relaxation started from the **long** form and
  shrank, which settles at a layout three bytes too big at *every* jump rather
  than the shortest one — so it starts short and grows, and growth is one-way,
  which is why the loop ends. A pc-relative reference to a local label was
  left as a relocation where the control resolves it. `rep; nop` was read as
  two instructions. `shr %rdx` by one was encoded with an immediate rather
  than as `d1 /5`. And the *other* generator cost one more: `crate::x64`
  writes `leaq`, `pushq`, `salq` and `idivq` where `crate::cc::x86` writes
  them bare, and a suffix that is not stripped is simply not the name the
  encoder matches on — which is why both generators are measured and not one.
  **Four more came out on 2026-12-06, and every one of them was uncovered by
  G-17 changing the prologue — which is the argument for a register the whole
  tree is asked against rather than a suite per component.**
  `.note.GNU-stack` was **dropped**, because it is a `.note` and the assembler
  dropped every `.note`: that section carries no bytes and its *presence* is
  the message, so without it GNU ld warns `missing .note.GNU-stack section
  implies executable stack` and gives the program an **executable stack**. A
  security property, lost to a section with nothing in it.
  **A relocation suffix was kept as part of the symbol name.** `puts—PLT`
  became a `PLT32` against a symbol literally called `puts—PLT`, and
  `environ—GOTPCREL` a plain `PC32` against `environ—GOTPCREL` — which linked
  only because GNU ld strips the suffix back off as a courtesy, and failed with
  `relocation against 'environ—GOTPCREL' in read-only section '.text'` the
  moment the symbol was read from a register-promoted frame. A suffix is a
  **request for a different relocation**, not characters in a name: `—PLT` is
  `R_X86_64_PLT32` and `—GOTPCREL` is `R_X86_64_GOTPCREL`, both against the
  bare name, and anything else is refused by name.
  **A widening from a register was never encoded.** `movsbl %bl, %eax` and
  `movzwl %bx, %eax` had no encoding at all, because until a local lived in a
  register every widening had a *memory* source — and `movzwl %bx, %eax` is
  `0f b7 c3` with **no `0x66` prefix**, which the control settled: the prefix
  would make it a 16-bit operation and the opcode already says word-to-dword.
  **And the largest: `.eh_frame` was never written.** Every `.cfi_*` directive
  `cc::x86::function` emits on purpose was read and **dropped**, so an unwinder
  had nothing to walk and gdb had been guessing the frame layout for the whole
  life of this compiler — G-36 says what that cost the day the guess stopped
  being true. It is built now, from the directives, exactly as `.debug_line` is
  built from `.loc`: a `zR` CIE where no function has a personality and a
  `zPLR` CIE where one does, one FDE per function, and the frame program from
  the directives themselves. **The padding rule is the part no reading of the
  format gives you:** each record pads to 4, the **section** pads to 8, and the
  final record's length **counts that section padding**. Padding every record
  to 8 left 229 of 317 cases differing; two control samples looked
  contradictory — a 44-byte FDE beside a 28-byte one written as 32 — until that
  rule separated them, and then both were byte-identical and so were all 317.
  **A frame is relocated against the section and not the name:** the control
  writes `.text 0x31`, because a pc-relative reference to a global name means
  "wherever this name turns out to live", which for an unwind record is wrong
  even when it resolves.
  **What is still not here:** no COMDAT and no section groups — a C++ inline
  function is refused by name at its `.section` line rather than written into a
  group the linker would deduplicate; x86-64 only, and ELF
  only — a PE object of our own needs a code generator that emits the Windows
  ABI and a COFF object *writer* beside the COFF reader, which is G-33's and
  G-43's side of the same question.
- **G-57. More than one translation unit — CLOSED, measured 2026-12-04.** Both
  routes build and **run** a program made of two units, one calling the other:
  `cc m.c a.c -o p` and `cc -c` each then `cc m.o a.o -o p`. **Was:** two
  sources on one command line were `more than one input file`, and so were two
  **objects** handed to the same command — so neither route a Makefile uses
  existed, and every program this compiler could build was one file long. The
  394 programs in `src/cc/check.sh` are each a single unit, which is why
  nothing had noticed. **What it took:** the argument loop takes as many inputs
  as the command line names, and records *as it reads them* which arguments
  were inputs and which were `-o` and `-c` — so a per-unit compile hands the
  rest of the flags on exactly, rather than recovering them afterwards by
  comparing strings, where an `-I` whose value happened to equal a source's
  name would have been dropped silently. A command line with more than one
  input is then a **caller** of the one-unit path rather than a branch inside
  it: `multi` compiles each source by calling the driver again with one source,
  and links the list. Both routes therefore end in the same call to the same
  linker with the same objects, which is what makes the first one correct. The
  order of the list is the command-line order, an object written between two
  sources included, because that order decides which definition of a
  duplicated symbol the linker takes. `-o` with several inputs and `-c`, `-S`
  or `-E` is refused in nearly the control's own words: one name cannot hold
  two results. The per-unit compiles run **in this process**, so the memory
  figure is printed once at the end rather than once a unit, where it would be
  the same growing peak printed twice. **This moved G-41 too**, which had said a
  `.so` named as an input was `more than one input file`: see there.
- **G-41. `-shared`, `-l` and `-pie`. CLOSED, measured 2026-12-06.** All three
  are done by **our** linker — and the first thing measuring them properly
  found was that the earlier reading of this row had been taken off gcc.
  `crate::linker::linker_for` hands an ELF link to `OwnLinker` only `if
  cfg!(target_os = "linux")`, and every ELF link this suite had ever made came
  out of the **Windows** binary. So when G-57 narrowed this row on 2026-12-04
  with a library named as a path that linked and ran, the thing that linked it
  was the toolchain. A native build answers for itself:
  `CARGO_TARGET_DIR=$HOME/lib-target cargo build --release` inside WSL writes a
  working Linux binary in 31 seconds, and `tools/native.sh` **finds** one and
  deliberately refuses to build one, so the suite never grows a compiler as a
  side effect of being run.

  `-shared` writes an `ET_DYN` with `.hash`, `.dynsym`, `.dynstr`, `.dynamic`,
  a `PT_DYNAMIC` and section headers, publishing three functions under a
  `SONAME`. gcc links a program against ours, the loader loads it, and the
  answer is the control's answer from the same source. The file is **not**
  marked executable, because a shared object is mapped and not run — the
  control's is `0644` — and a library holding an absolute address is refused by
  name rather than written and left to fail at load time.

  `-l<name>` is resolved on the **toolchain's own search path**, read out of
  `cc -print-search-dirs` (seventeen directories, and the `=` that opens the
  list is part of the format), archive before shared because the link is
  static, in the order the command line gave. `-lm` links and runs; our own
  `libsev41.a` found through `-L.` links and runs; `-lnosuchlibraryanywhere` is
  refused in gcc's own words.

  `-pie` writes an `ET_DYN` with `DT_FLAGS_1` carrying `DF_1_PIE`, and turns
  1,127 absolute addresses into **1,189 `R_X86_64_RELATIVE` relocations we
  computed ourselves**. The control's static-pie carries 1,094 — the
  cross-check that the list is the program's own addresses and not a gesture.
  And the probe does not stop at a successful link, because a link is not the
  claim: the program is **run twice** and must report a different address for
  its own code each time, against a `-no-pie` control from the same source that
  must report the same address twice. It does — `0x797f57646700`,
  `0x76f2a007e700`, `0x7c857aa99700`, against a control fixed at `0x404720`.

  **Four defects the control found that a successful link would have hidden.**
  `crtbeginT.o` carries a 32-bit absolute reference to `__TMC_END__` that no
  loader can fix; asking `cc -static-pie -###` which files *it* uses —
  `rcrt1.o crti.o crtbeginS.o crtendS.o crtn.o` — was the difference between a
  refusal and a program. Nothing relaxed GOTPCRELX, so `_start`'s `call
  *__libc_start_main@GOTPCREL(%rip)` went through a GOT slot nothing had
  relocated yet and the program died at `rip 0x6bb0`; `ld` rewrites `ff 15` to
  `67 e8` — an `addr32 call`, the prefix padding five bytes into six — and `48
  8b 3d` to `48 8d 3d`, a `lea`, and the displacement arithmetic is untouched
  because the instruction's **end** has not moved. `_GLOBAL_OFFSET_TABLE_[0]`
  must hold the **link-time** address of `_DYNAMIC` and carry no relocation,
  because glibc's `elf_machine_dynamic()` is `return
  _GLOBAL_OFFSET_TABLE_[0];` and `_dl_relocate_static_pie` adds the load
  address to whatever is in it; ours was absent from the symbol table and
  resolving to zero, so glibc read the ELF header's first eight bytes as
  `_DYNAMIC` and tripped `ELFW(R_TYPE) (reloc->r_info) == R_X86_64_RELATIVE` at
  `dl-machine.h:503`. And the two `PT_LOAD`s **overlapped**: appending the
  dynamic tables grew the executable segment past the address the writable one
  had already been given, so the loader mapped `.data` over `.rela.dyn`. The
  tables now go in the writable segment, the only one that can still grow, and
  a non-overlap check refuses the image rather than shipping one that maps over
  itself.

  **One false measurement, caught by a control, and worth the same space as the
  bugs.** The report line read `0 absolute address(es) written` — because a
  patch script asserted partway through and therefore wrote **nothing**,
  leaving the counters unwired. A program holding `static int *p = &seven;`,
  whose object `readelf -r` shows carrying an `R_X86_64_64`, is what exposed
  it; the same link then reported 1,140. Measure before fixing cuts both ways:
  measure the measurement too.

  **What is still not here.** No `DT_NEEDED` and no PLT, so our `-pie` is a
  *static* pie and our shared object publishes without importing, and a shared
  object handed in as an **input** is still refused in its own words rather
  than linked. Dynamic linking of a program against a library is the next row,
  not this one.
- **G-42. The PE import directory. CLOSED, measured 2026-12-05.** A PE this
  linker writes has an **import directory**, and a program that calls into a
  DLL links here and **runs on Windows**. Both calling shapes, because they
  need different things: a compiler given `__declspec(dllimport)` emits the
  indirection itself and refers to `__imp_WriteFile`, which resolves to the
  name's slot in the address table; one given only a prototype calls
  `WriteFile`, and that call reaches a six-byte `jmp qword [rip+disp32]` thunk
  this writes into `.text`. Both print `librarian 7` out of `kernel32.dll`.
  Two objects against `kernel32` and `user32` together print; `AclUI.Lib`
  records `EditSecurity` **by ordinal**, so the cell carries the top bit and
  the image holds no name at all, and the program exits 7; `DnsGlobals` is
  **data** in `dnsapi.dll` and is read through `__imp_`, while the same name
  called by itself is refused by name rather than given a thunk that jumps to
  a variable — which is more than `lld-link` manages, since it answers that
  object with `undefined symbol: DnsGlobals` and leaves you to work out why.
  `crate::linker::PeLinker` is what `cc::driver` calls for a COFF object now,
  so `link.exe` and `lld-link` are not called for one at all — **and whether a
  PE link is in play is read from the objects rather than from the host**,
  which took two runs of this suite to get right.
  Forking on the **host** alone opened seven closed rows: the Windows binary of
  this compiler cross-compiles through a distro's assembler for every suite
  that needs an object, so it handed **ELF** objects to the PE writer, and
  G-15, G-18, G-19, G-22, G-30, G-56 and G-57 all answered `machine 0x457f,
  and this writer emits x86-64 (0x8664) only` — `0x457f` being the first two
  bytes of an ELF magic read as a COFF machine field.
  Forking on the **format** alone opened one: `_Complex:
  /lib/x86_64-linux-gnu/libm.so.6: The system cannot find the path specified`.
  `OwnLinker` asks the C driver where the platform's startup objects and
  libraries are and then **opens them itself**, and from a Windows process
  those paths are on the far side of the boundary — `libm.a` on Ubuntu is a
  linker script naming `libm.so.6`, and no path translation reaches inside
  one. So an ELF link from a Windows process still goes to the toolchain,
  exactly as it did before any of this.
  An archive answers nothing either way, since an ELF `.a` and a Windows
  `.lib` share the same eight bytes of magic: archives are skipped and the
  object beside them decides.
  **Which DLL a name lives in is read from the platform's own library**, not
  tabulated: `kernel32.lib` is an `ar` archive of **1401 members**, 1396 of
  them short imports of twenty bytes and two strings. A table of names in our
  source would be a second copy of somebody else's export list, wrong the day
  a name moved.
  **Three wrong answers found by running it.** The marker of a short-import
  member is the **second** sixteen-bit word and not the first — `Sig1` is a
  machine field holding zero and `Sig2` is `0xffff` — and the reader that
  tested the first found *no imports at all* in a library of 1,396 of them,
  reporting 1,397 members "of an unknown kind". A section's extent is the
  **larger** of its virtual and raw sizes, and the probe's own reader, taking
  the first section that merely starts below an address, read `.text` as a
  directory entry and died on a 20-byte read at offset 8704 of a 2048-byte
  file. And `.idata` has to be **writable**, because the loader overwrites the
  address table in place with what it resolved; a read-only `.idata` is the
  shape that looks right and faults as the process starts.
  **The control is the row.** The same objects linked without the library have
  to FAIL, or a linker that resolved every undefined name to zero would
  produce an image, and an image nobody runs looks like a pass. The
  freestanding milestone still holds beside it: an object with no imports
  still links to a two-section image that exits 7.
  **What is left is the ABI of the code generator, not the link and no longer
  the assembler.** `crate::cc::x86` emits GNU assembly for the SysV ABI and
  `crate::asm` assembles exactly that, so every object it writes is ELF; clang
  refuses `.type f, @function` and `.section .note.GNU-stack` by name for a
  Windows target. A PE object of our own needs a code generator that emits the
  Windows ABI and a COFF object writer, which is G-33's side of the question
  and not this row's. No base relocations, so
  the image is fixed at its base and `DllCharacteristics` is zero to say so;
  no exception directory, so no unwinding; no delay-load and no exports, so
  programs and not DLLs.
- **G-43. Mach-O. CLOSED, measured 2026-12-06.** `cc -c
  --target=x86_64-apple-darwin` writes a Mach-O object, `src/macho.rs` is the
  writer, and **a reader written independently of it walks the load commands
  back** and finds the sections, the symbols and the relocations the assembler
  put there. `crate::linker` has a **third** protocol now — `mach` — beside
  the system linker's ELF/PE and Go's own.

  **What is ours and what is not, because the row is only worth closing if it
  says so.** The object is ours, written from `crate::asm`'s own assembled
  output: segment and section commands, `LC_SYMTAB`, `LC_DYSYMTAB` with the
  local, external and undefined symbols in the three contiguous runs the
  format requires, `MH_SUBSECTIONS_VIA_SYMBOLS`, a leading underscore on every
  name, and ELF relocation kinds translated one at a time — a kind with no
  Mach-O equivalent is **refused by its ELF number** rather than guessed at.
  The **link is not ours**: `MachLinker` builds an `ld -arch x86_64
  -platform_version macos` command line, which needs a Mac, and the protocol
  register says `Partly` for exactly that reason. Nothing on this host can run
  the result, so what is tested here is the object's own bytes, which is why
  the reader exists.

  **A PC-relative addend moves by the width of the field**, and that one fact
  is the whole difference between the two formats' relocations: ELF stores the
  addend as the displacement from the END of the field and Mach-O from its
  start, so `-4` in the ELF fixup is `0` in the bytes. It has a test of its
  own, because getting it wrong produces an object that reads back correctly
  and links to code that jumps four bytes short.

  **`aarch64-apple-darwin` is refused by name**, now that both halves of it
  exist separately: there is an AArch64 code generator (G-33) and a Mach-O
  writer, and they do not fit, because this writer puts `cputype` x86-64 in
  the header. An Apple Silicon object would be an AArch64 body in a box
  claiming to be Intel.
- **G-44. Dependency output. CLOSED, measured 2026-12-04.** `-M`, `-MM`, `-MD`,
  `-MMD`, `-MF` and `-MT` all answer, and `make` parses the rule and finds the
  same prerequisites in it that it finds in gcc's. The facts were always there
  — the preprocessor has kept the opened list since the closure scheme needed
  it — so what this took was the format: a target, line continuations, an
  escaped space, and the one thing that made the first version worse than no
  rule at all, the host's own separator. A path joined with a backslash is not a
  path to `make`, because a backslash is `make`'s escape: `usr/include` and
  `stdio.h` came out joined by one and `make` read the prerequisite under a name
  no file carries, which no tool reports. **Still open inside it:** an absolute
  system header on this host is a Windows path, and a drive letter's colon reads
  to `make` as a second rule separator — so `-M` and `-MD`, the two forms that
  list system headers, write a rule a `make` in the distro refuses. That is the
  host and not the format. `-MMD`, which is what a build uses, leaves them out
  and is clean.

## 3c. The four containers

Five languages end at a container rather than a linker, and each container is
written here to the depth one program needs.

- **G-45. CLOSED, measured 2026-12-05. Version 52, and both attributes.**
  `javap -v` on what we emit reports `major version: 52`, the class **runs on a
  real JVM**, a branching method carries a `StackMapTable`, and a program that
  divides by zero crashes with `T.java:5` - which is line 5 and is the divide.
  **The version is the row, not a number in a header.** From 50 the verifier
  type-checks against the frames instead of inferring them, so a frame that is
  written is a frame that is checked; 52 rather than exactly 50 is deliberate,
  because at 50 a JVM falls back to the inference verifier and a *wrong* map
  loads anyway - the row would have closed on nothing.
  **The frames are recorded by the encoder as it writes bytes**, which is what
  javac does and what a disassembler cannot: every arm of `crate::jvm`'s `emit`
  knows what it pops and pushes, so the state is kept beside the bytes instead
  of recovered by a second abstract interpretation. `full_frame` only, tag 255 -
  the six compressed shapes each encode a different delta against a different
  part of the frame before, so one mistake writes a table that **loads** and
  describes the wrong state. A local one path assigned and another did not is
  `top` where they meet, which is the verifier's own rule.
  **The line table was the harder half, not the easier one.** The attribute is
  four bytes an entry; the *source lines did not exist*. `crate::tokens` handed
  back a `Vec<Token>` with no positions in it at all, so any table written from
  the encoder would have been invented - and an invented line number sends a
  reader to the wrong statement with a real one's authority, which is worse
  than no table. What went in is `lex_located`, which returns the lines
  **beside** the tokens rather than inside them (a line is not part of what a
  token *is*, and a field inside would be one every parser in this tree ignores
  in every arm), and `Op::Line`, a marker a front end puts in front of a
  statement's operations. It pushes nothing and pops nothing, so it can sit
  between any two operations without changing the frame the container is asked
  for; the Ark encoder and the CPython one drop it, which is correct rather
  than a gap - Ark's record holds no debug information at all, and CPython's
  `co_linetable` is a varint delta stream rather than a table of offsets.
  **Four wrong answers were found on the way.** A marker emitted *after* a
  statement's bytes attributes every statement to the one before it - off by
  exactly one, and plausible in a stack trace. A marker in front of a statement
  that emits nothing, which a `Scanner` declaration does, attributes the *next*
  statement's bytes to the declaration's line. Two statements with no bytes
  between them give one offset two lines and the JVM picks whichever it likes.
  And **the row's own cargo test asked for a `StackMapTable` on the
  straight-line demo**, which no correct compiler writes: JVMS 4.7.4 says the
  attribute may be absent where no instruction is reachable two ways, and javac
  leaves it out of that method too. That was a false FAIL - the same lie as a
  false PASS, and paid by whoever tried the row next - so each attribute is now
  asked of the program it is about.
  **Still not written, named rather than left out:** no `LocalVariableTable`,
  so a debugger sees slot numbers and not names; no generics, annotations,
  inner classes or module system. javac on this host writes **65**.
- **G-46. An Ark record holds a field. CLOSED, measured 2026-12-06.** A class
  with one field, an object of it and the field read back compile and **RUN on
  the Ark host for `librarian 7`** — the same standard the JVM and CPython rows
  are held to, and the reason this row did not close on a file that merely
  disassembles. The stack form grew **three operations** —
  `DefineClass { name, fields }`, `NewObjectInto { class, local }`,
  `LoadFieldOf { object, field }` — with a `Lit` beside them for a field's
  constant value, and the Ark encoder writes the class with
  `defineclasswithbuffer` over a literal array plus **a constructor nothing in
  the source wrote**: the method that stores each field's constant into `this`.
  That constructor is **`es2abc`'s own, instruction for instruction** —
  `ldai 0x7; stobjbyname 0x0, "v", a2; lda a2; return` — compared as text out
  of two `ark_disasm` listings of the same five lines.
  **The container was wrong in two places and neither had ever been
  exercised,** because nothing here had written a literal array before: a
  literal array's count is **twice** the number of literals (measured —
  `es2abc` wrote 6 for three integers and 2 for one) where this wrote the
  number itself, and `literalarray_idx_off` is **absent**, with no second index
  written, because the array is reached through the method-string-literal
  region index.
  **And there are two unpacked SDKs on this machine, which is here because it
  cost a wrong turn inside this row:** the Linux SDK at
  `/opt/ohos-sdk/unpacked` writes and reads bytecode version **24.0.0.0** —
  what `crate::abc` measured, and what the Ark host is linked against — while
  the Windows SDK under `C:/Development/toolchains/arkts` is **older**, writing
  13.0.1.0 and refusing ours outright (*Maximum supported abc file version on
  the current system image is 13.0.1.0*). A reader reached in that order calls
  a correct file broken, so both tools are now found through one helper that
  tries the matching SDK first — and **G-21 reaches the reader the same way and
  says so when there is none**, rather than skipping the Ark try block in
  silence while its message claims three tables read back.
  **Still absent, named rather than left out:** a field takes a literal and
  nothing else, because an expression initialiser needs a constructor body with
  `this` in it and the stack form has no operation that carries `this`; no
  method, no constructor of its own, no `extends`, no field without an
  initialiser, no class inside a function, no class declared twice; `new R()`
  takes no arguments; a field is read with `r.v` and written nowhere, and a
  whole object handed to anything is refused by name.
- **G-47. A `.pyc` can be asked for another version. CLOSED, measured
  2026-12-06.** `emit python --python 3.10` writes a file **CPython 3.10.11
  runs**, and that is the measurement: nine programmes — integer and float
  arithmetic, a `def`, a `while`, an `if`, comparisons, a list with a subscript
  assigned, and a body whose jumps reach past 255 instructions — each print on
  3.10 exactly what the interpreter prints for the source, and all ten still
  print the same on 3.12.3. The version decides **three things that have to
  agree**: the code-object layout (3.8-to-3.10 field order, `nlocals` and
  `varnames` where 3.11 has `localsplusnames` and `localspluskinds`, no
  `qualname` and no exception table), the magic number, and the opcodes. 3.10
  has **no** `RESUME`, `CALL`, `BINARY_OP`, `RETURN_CONST`, `JUMP_BACKWARD` or
  `PUSH_NULL`; it has one opcode per binary operator, a conditional jump
  carrying a **position** where 3.12's carries a distance, `CALL_FUNCTION` with
  no NULL beneath the callable, and a `MAKE_FUNCTION` that pops a qualified
  name off the stack.
  **That last one is why this row needed an interpreter and not a checklist.**
  With 3.11's shape under a 3.10 magic, CPython 3.10.11 **segfaulted** — no
  message — on a file whose magic, layout and opcodes all checked out. So the
  probe finds a real 3.10 on the machine (a Linux `python3.10`, or a Windows
  install, which WSL can run) and refuses to close the row without one, and the
  `cargo` test runs the file too wherever it finds one.
  **What it refuses, by name and with the reason:** a `try`, because 3.10 keeps
  handlers on a block stack and `SETUP_FINALLY` is not written here — and
  `crate::pyc::fits` refuses the same body from the container's side, so both
  halves say no; and every version there is no interpreter here to run — 3.8
  and 3.9, which share 3.10's layout and **not its magic**, and 3.11 and 3.13,
  which share 3.12's layout and **not its opcodes**. A near miss in either
  direction is a file that is accepted and broken, which is the failure this
  register exists to catch. Byte-identical output is deliberately not the bar,
  for a reason that is a finding rather than a shortfall: CPython writes a
  back-reference wherever an object's refcount is above one, which depends on
  interning inside a running interpreter.
- **G-48. A Go object: CLOSED, measured 2026-12-06.** `emit go` to a `.a` writes
  the `ar` archive a Go build eats — `__.PKGDEF` and `_go_.o`, the format
  `cmd/internal/goobj` reads — and **`go tool link -importcfg` links it against
  the real Go runtime for a binary that runs and prints `librarian 7`**:
  measured on linux/amd64 by the suite and on windows/amd64 by hand, with the
  go1.27.3 toolchain on this machine. `crate::gowrite` writes the object (the
  header line, the 96-byte header and its nineteen block offsets, the string
  table, seventeen symbols with their flags, relocations and aux records, and
  the archive around them) and `crate::gox64` compiles our own register form to
  amd64 under Go's ABI, which differs from `crate::x64` in three ways that
  matter: a stack check against `0x10(R14)` with a `runtime.morestack_noctxt`
  tail, arguments in registers, and no `printf` — printing is
  `runtime.printlock`, `printstring` with a pointer and a length, `printint`,
  `printunlock`.

  **Every byte of metadata is computed here, not copied:** the FuncInfo, the
  unsafe-point and stack-map tables, the frame's pointer bitmap, a DWARF
  function DIE with an `R_DWTXTADDR_U1` relocation, a DWARF line program, and
  the four pc-value tables through a new `crate::gopcln::program` — which
  **reproduces the control's bytes exactly**: `go tool compile`'s pcsp for the
  same function is `02071007202f1f010f0900` and ours is the same eleven bytes.

  **Four things the control settled, each of them a refusal from the real
  linker first.** The header line is compared *as text* and must carry the whole
  flag string, `GOAMD64=v1
  X:regabiwrappers,regabiargs,dwarf5,jsonv2,greenteagc,randomizedheapbase64,sizespecializedmalloc`,
  or `linked object header mismatch`. Its first words name the *target's*
  operating system, which is why `--go-os` exists and why the probe asks
  `go env GOOS` rather than guessing — on this machine the Windows toolchain's
  line and the distro's differ in that one word and nothing else. A metadata
  symbol must carry an **empty name**, as Go's own objects do, or the linker
  demands a Go type for `main..funcinfo` and then panics in `generatePctab`.
  And **a text symbol must carry DWARF or `cmd/link` panics** — `trying to get
  oreader for invalid sym 0` in `writedebugaddr` — which is not optional:
  `go tool compile -dwarf=false` emits those symbols anyway.

  **What is still absent is named.** The register form's whole instruction set
  is not here, and each missing one is refused by name with its own reason:
  reading input because Go's runtime has no `scanf`, `StrToInt` because that is
  `strconv`, floats because printing one is `runtime.printfloat` and a shortest
  round trip, string equality because that is two string headers, arrays and
  indexing because the frame's pointer bitmap would have to describe the run, a
  call to our own function because that is a second text symbol with its own
  frame, stack check, pointer map and line table, and a return with a value
  because Go's `main` returns nothing. The register form carries no line
  numbers, so every instruction is attributed to line 1 of the named file,
  which `go tool objdump` resolves. **cgo is still untried.** And the older
  route is still there and still as this row first described it: `emit go` to an
  executable goes through `crate::x64` and carries no DWARF, no ELF section
  headers and no Go type for a writable symbol, so `crate::gogcprog` cannot
  describe those pointers — the archive is the route into a Go build, and the
  archive is what is measured.

## 4. Correctness that is not clean yet

**Six of these seven rows are programs this compiler accepts and gets wrong.**
Found by running each construct through the real toolchain as the control and
comparing the two answers: our output against the control's on the same source,
never against an expectation of mine. Five were found in C++ and C# on
2026-11-28; the sixth is C, and it was found the moment the same method was
pointed at C for the first time, a day later.

- **G-49. A C++ default member initialiser was ignored: CLOSED, measured
  2026-12-04.** `struct B { int a = 3; };` prints 3 where it printed whatever
  was in the stack slot — `32764` on the run that closed it, `740348502` on an
  earlier one. Six shapes had been asked and every one was silent: in a base
  class alone, in a derived class alone, in both, with an explicit constructor
  present, and with a virtual destructor present. A constructor initialiser
  list worked, which is what made it quiet: the C++ written before 2011 was
  right and the C++ everybody writes now was wrong.

  **What it took, and it was two absences rather than one.** The `= 3` was
  parsed and then dropped — the lowered member carried no field for it — so
  the first half was keeping it. The second half is that
  `struct B { int a = 3; };` declares no constructor and needed none by every
  reason the generator knew: no base, no vtable, no member that is itself a
  class. There was nowhere for `= 3` to run even once the field held it. A
  member with an initialiser is now a reason to generate one on its own. The
  initialiser becomes the same `(name, args)` pair a written initialiser list
  produces, so `int a = 3;`, `int a{3};` and `T a(x, y);` are one case built by
  code that was already there — and a constructor that *names* the member still
  wins, which is the language's rule and falls out of appending rather than
  overriding.
- **G-50. C++ destructors ran in declaration order: CLOSED, measured
  2026-12-04.** Two objects in one scope print `~2 ~1`, which is g++'s answer,
  the order the language guarantees and the order every RAII idiom depends on.

  **One line removed, twice.** `run_dtors` reverses the list it is given, and
  the `return` path and the `break`/`continue` path each reversed it *again*
  before handing it over — two reversals, cancelling, giving declaration order.
  Nothing refused it because both orders are well-formed code. The invariant is
  now written on `run_dtors` itself: it takes a scope in declaration order and
  reverses it, and a flattened list of open scopes reversed once is still right
  for nested scopes.
- **G-51. A C++ reference member was never bound: CLOSED, measured
  2026-12-04.** `struct S { int &r; S(int &x) : r(x) {} };` prints 7 through
  `s.r`, where it read uninitialised memory — `-2084639172` on one run,
  `175340508` on another.

  **The fix already existed in the file, for the local version of the same
  mistake.** `local_place` dereferences a reference's slot and its comment says
  in as many words that storing *through* one had once written sixteen bytes
  into a caller's stack frame, 681 bytes above, corrupting an object three
  frames up. `field_place` did not dereference, so two things were wrong at
  once: `: r(x)` stored the address through an uninitialised pointer instead of
  into the slot, and every read of `s.r` gave the low half of an address. Both
  halves had to move together, because a member and a local differ in where the
  storage is and in nothing else. A reference cannot be rebound, so the
  constructor was the only place the binding could ever have happened.
- **G-52. A C++ global object's constructor never ran: CLOSED, measured
  2026-12-04.** A file-scope `S g;` whose constructor sets a field to 7 prints
  7, where it printed `0`. (In C, `__attribute__((constructor))` *did* run —
  the C path was never the one with this defect.)

  **This compiler had never emitted an `.init_array` entry**, while
  `crate::elf` had been gathering them out of other people's objects all along.
  So the C tree gained a list of symbols to call before `main`, `cc::x86` emits
  them as pointers in `.section .init_array,"aw",@init_array`, and the C++
  lowering synthesises one function per translation unit — `_GLOBAL__sub_I_…`,
  the ABI's own spelling, so an `nm` listing reads the way a person expects —
  that constructs each object in declaration order.

  **And the refusal that was supposed to cover this missed it.** There was a
  refusal, written for the case that *has* an initialiser — `S g(3);` — so
  `S g;` fell straight through it and was left as zeroes with nothing said. A
  file-scope object lives in `.bss`, so zero is a value the program can use,
  which is why it ran.

  **Still missing, by name:** nothing runs these objects' *destructors*. That
  needs `.fini_array` or a `__cxa_atexit` registration. Construction had to
  come first, because an object that was never built cannot be destroyed.
- **G-53. Two C# programs compiled and threw: CLOSED, measured 2026-12-04.**
  Both print the answer on the real .NET runtime, where one threw
  `ArgumentOutOfRangeException` and the other `NullReferenceException`.

  **The struct was three faults in a row, each hidden behind the one in
  front.** `stfld` takes an object reference or a managed pointer and *not* a
  value type instance — unlike `ldfld`, which is why reading `p.A` worked and
  writing it did not — so the store goes through `receiver`, which already
  existed for exactly this. Then every `struct` declared in this module was
  written as `CLASS` in every signature, because the check that says a value
  type must be spelled `VALUETYPE` was applied to types from other assemblies
  and never to our own. Then the TypeDef still extended `System.Object`, which
  the runtime reports as *value type mismatch* — a struct extends
  `System.ValueType`, sealed, and that is what makes it one. Each fix turned
  the exception into the next one, which is what three faults in a row look
  like from outside: `NullReferenceException`, then
  `AccessViolationException`, then `TypeLoadException`, then the answer.

  **The collection initialiser was one fault.** The parser read `{ 3, 4 }` and
  the binder dropped it, because there was no way to say
  `t = new List<int>(); t.Add(3); t.Add(4); t` — statements and then a value —
  where the grammar has an expression. `BExpr::Seq` is that shape, and it
  carries *statements* rather than expressions, which is the difference between
  a program and an `InvalidProgramException`: whether an expression leaves a
  value on the CIL stack is not its type's business, since an assignment's type
  is what was assigned and it pushes nothing. The object form,
  `new P { A = 3 }`, is the same lowering told apart by the item being an
  assignment.

  **Found and not fixed, by name:** an enum here is a class with static literal
  fields. A CLR enum extends `System.Enum` and carries an instance field called
  `value__`; this compiler emits neither, so writing `VALUETYPE` in an enum's
  signature would break it rather than fix it. That is its own piece of work.
- **G-56. The C comma operator did not yield a variable: CLOSED, measured
  2026-12-04.** Found on 2026-11-29, in the first twenty C programs ever run
  past the control compiler. `int i = 7; int j = (5, i);` prints 7 where it
  printed a stack slot nobody wrote — `624517932` on the run that found it. It
  was the **read** and not the operator: `(3, 7)` was right, `(i, 5)` was
  right, a comma in a `for` header was right, and a post-increment in an
  initialiser was right. Nineteen of the twenty constructs agreed — struct copy
  and return-by-value, padding, unsigned wraparound, sign extension, negative
  division and modulo, shifts, switch fallthrough, static locals, function
  pointers, recursion, unions, multidimensional arrays, pointer difference,
  global initialisers and enums among them.

  **One call added.** The comma's right operand was the only operand in this
  front end that did not go through `rvalue`, which is what wraps a place in a
  load: 45 other sites called it and `expression` did not. So the value of
  `(5, i)` was the *address* of `i`, truncated to an int and stored. C11
  6.5.17p2 says the result is the right operand's value and that a comma
  expression is never an lvalue, so the load belongs exactly there, where the
  place is still in hand. An integer literal is not a place and needs no load,
  which is why `(3, 7)` and `(i, 5)` were right; a comma in a `for` header has
  its value discarded, which is why that was right too. Only a read on the
  right was wrong, and 394 programs and a real libuv compile never wrote one.

  **And the row now has a question this host can ask.** The comparison against
  gcc is the right question and Windows has no gcc, so it failed as `UNASKED`
  here while the defect was visible in the assembly for nothing: `cc -S` is the
  whole pipeline except the assembler. A wrong answer that can be asked for
  free should not wait for a distro.
- **G-23. The own-parse key does not cover a `static inline` body. CLOSED,
  measured 2026-12-05 — and there was never a defect here.** The row was open
  on a grep.

  **The control, four builds on one unit** that includes a one-line
  `static inline` header, reading `build-c --per-unit`'s own per-unit verdict
  each time: cold → `compiled`, nothing touched → `recognised`, only the
  `static inline` **body** changed → `compiled`, nothing touched → `recognised`.
  All four right. The compiler's half was already known right — `cc --publish`
  writes `PUB helper static int() {c1341af4…}` before the edit and `{e9ef51c0…}`
  after, because `publish::render_row` carries a digest of the body — and the
  catalogue lookup follows it, which is the half this page accused.

  **What reported otherwise was the probe.** It grepped the build's output for
  `RECOGNISED`, which is a **column header** in the policy table and is printed
  whatever happened. A false FAIL is the same lie as a false PASS: this one
  invented a stale-artifact bug in the exact place 020's byte gate says to look,
  and it stood on this page for two days as the narrowing above. The probe now
  reads the `unit` lines and asserts all four verdicts in order.

  **020's byte gate caught 49 units served stale, then 4 more after the first
  fix**, and that was real. It is what made this worth re-asking rather than
  trusting. Principle 7 — a recognition that is wrong is worse than one that is
  missing — is why this row sat in this section and why it was checked with a
  control rather than a single build.

## 5. The gap between a compiler and a better compiler

These are the project's own principles, not compiler features.

- **G-24. Principle 9: the cheap route is now the wired one. CLOSED, measured
  2026-12-05.** `build-c` derives with **own-parse** by default. The probe reads
  that off the `route` line of a build given no `--derive` flag — not off a help
  string, which is how it used to ask and which belongs to the `gate` command,
  where `ast-json` is right because a gate needs the published surface libclang
  renders.

  **The rate.** Over libuv's `fs.c` with a cold catalogue, the own-parse
  derivation's bookkeeping is **7.0% to 9.8%** of the compile it followed,
  against VERDICT-6's **74.8%** bar — the rate above which no hit rate can pay.
  The 387% figure on this page belonged to the route that used to be the
  default, and that route needs a clang this host has not got.

  **What had kept it behind a flag is the same thing G-23 measured gone**: a
  `static inline` body in a header was said not to be in the published key, so
  an edit to one would move every includer's object and no includer's key. Four
  builds in a row say otherwise.

  **And wiring it took one more fix, or it would have been a default in name.**
  Own-parse needs the system include path, so every plain `build-c` refused
  until the caller ran `src/cc/sysinclude.sh` by hand and pasted the output back
  as `--key-isystem` flags. `interface::Ours::asked_of` now puts that script's
  own question — `cc -E -Wp,-v -x c -` — to **the toolchain named after `--` on
  that very command line**. That is not ambient state and not a guess: it is the
  compiler's own answer about itself, and it goes into the key exactly as a
  declared one would. Each directory is resolved under `LIBRARIAN_ROOT` first,
  so a Windows binary can use a distro compiler's reply (`/usr/include` →
  `//wsl.localhost/Ubuntu-24.04/usr/include`), the same mechanism the linker
  already uses for paths inside linker scripts. The path is **printed on every
  build that discovers it**, because a key fact nobody is shown is ambient state
  wearing a declaration's clothes. No answer still refuses, naming both ways
  out.

  **What stays true and thinner.** Both of 020's gates pass over **8 commits**
  of libuv — 233 units served from the shelf, all byte-identical, nothing
  rebuilt that the timestamp rule would have skipped — and that is 8 commits,
  not the 100 the ast-json route is measured over. A unit our compiler cannot
  describe is keyed by the ast-json route instead and reported as `fellback`;
  libuv needs that for **3 of its 35**. Every build on this route says both of
  those out loud. The replay works and costs 6.15x the wall time to avoid 71.3%
  of the rebuilds.
- **G-25. A cost model. CLOSED, measured 2026-12-04.** `librarian cost
  <unit>...` predicts what a unit will cost on this machine before it is
  compiled, and `--verify` compiles the rest and prints the error on each
  prediction — which is the correction principle 2 asks for, performed rather
  than promised. **Measured**, predicting two units it had not calibrated on:
  **-4% and -7%**.
  **The rate is measured, not written down**, because a constant somebody typed
  is a guess wearing a number. The smallest and largest units given are
  compiled for real and `us = fixed + per_kib × kib` solved from those two
  points.
  **Two points and not one, and that is the difference between a model and a
  ratio.** Calibrating on this tree's 521-byte calculator alone gives 27,980 µs
  per kibibyte — and a 30 KiB unit does not take 820 ms. One point cannot tell
  a fixed cost from a per-byte one, so it charges the whole fixed cost to the
  bytes and predicts nonsense for anything larger than what it calibrated on.
  **Predicted from preprocessed bytes**, not source bytes: a 200-line file that
  includes `<stdio.h>` is 30,000 lines by the time the parser sees it, and a
  parser's work is in what it parses. The preprocessor run is the cheap half,
  which is what makes a prediction worth having.
  **And one discarded compile before anything is timed — the measurement that
  made this a model.** With the first timed compile also being the process's
  first, `fixed` came out at **11,428 µs** and the two predictions were
  **+155% and +39%** out. A process's first compile pays one-off costs nothing
  after it pays — page faults on code that has not run, allocator arenas that
  do not exist yet — and charging those to `fixed` makes every later unit look
  dearer than it is. With the warm-up, `fixed` is **1,200 µs** and the errors
  are -4% and -7%.
  **And two defects found when this row's own probe was audited on 2026-12-04,
  both of them in what is here rather than things missing from it.** One:
  `separated=true` was printed whatever the fitted intercept was, and two units
  differing in *file count* as well as size — 521 bytes over 1 file against
  11,074 over 41 — fit a line whose intercept is **-1,301 µs**. A compile
  cannot cost less than nothing before it has read a byte, so that is not a
  fixed cost but the per-byte term absorbing forty files' worth of opening; the
  line is still used inside the range it was fitted over, and the *claim* to
  have separated the two costs is not. Two: `cost a.c -isystem /usr/include`
  read the **path** as a third unit, because it does not begin with a dash, and
  the run then died with `stdio.h: no such file on the include path` — the
  include path had been handed over and then taken apart. The probe had been
  passing on one unit and any exit status of zero, which is how this row closed
  on a run whose own output said `separated=false`. It brings its own three
  units now, of three sizes and no includes, and asks for the model's error on
  the one it did not calibrate on.
- **G-26. Principle 5, a plan over the work. CLOSED, measured 2026-12-04.**
  `librarian schedule --jobs auto` answers `jobs=4 physical=4
  l3_kib_per_job=3072` on this machine and exits zero.
  **The engine was already here**, and had been since 040: `crate::schedule`
  decides from physical cores rather than logical ones, because an SMT sibling
  shares a cache rather than adding one, and `cc-batch --jobs auto` has used it
  all along. What did not exist was a way to **ask** — and a decision no
  command reports is a decision nobody can check.
  **Two things the first version of this got wrong, both found by running it.**
  It defaulted `--units` to 1 and so answered `jobs=1` on a four-core machine:
  a true answer to a question nobody asked, dressed as the machine's capacity.
  Zero now means not said, and the plan is not clamped. And it printed a
  per-job memory figure taken from this process's own peak, which read
  **530,264 KiB** — because the process had just measured memory copy
  bandwidth, so the high-water mark was the **assessment's** and not a
  compiler's. A peak only grows and cannot be taken back, so this reports no
  footprint of its own and points at `librarian cc`, which reports a compile's:
  **5,864 KiB**.
- **G-59. What a compile costs in memory. CLOSED, measured 2026-12-04.** An
  ordinary compile reports its own peak resident set: `librarian cc -S` over
  this tree's calculator reads `memory peak_kib=5864`.
  **On by default**, which is a decision against gcc's habit — gcc has
  `-fmem-report` and keeps it off — on the grounds that a figure nobody is
  looking at is a figure nobody notices growing. `--no-memory-report` turns it
  off for a harness that diffs this compiler's output line for line.
  **The peak and not the current size**, because what has to fit when four
  compilers run at once is the high-water mark, and a figure read at the end of
  a run is the smallest number the run ever had that was still true:
  everything the parser allocated has been dropped by then.
  Both hosts keep the mark themselves, so nothing here samples or polls. Linux
  publishes `VmHWM` in `/proc/self/status`, which is the same measurement
  `/usr/bin/time -v` reports as "Maximum resident set size" — so our figure
  and the control's are one measurement rather than two being compared. Windows
  keeps `PeakWorkingSetSize`, read here through the `K32`-prefixed alias that
  lives in `kernel32`, so the binary needs no second import library. The
  control peaks at **41,236 to 41,408 KiB** on libuv's `fs.c` over three runs.
  **And what this found on the way.** A peak only grows, so a process that
  measures the machine before it compiles anything reports the assessment's
  peak — 530,264 KiB against a compile's 5,864 — which is why `librarian
  schedule` and `librarian cost` report no footprint of their own.
- **G-27. Principle 8, degrade never fail closed: CLOSED, measured
  2026-11-28.** `librarian build-c` under a published policy, with a cold
  catalogue, an unmeasured machine and `http_proxy` pointed at a closed port,
  **completed and produced its object**. What the probe asks is one unit
  through the one route that spawns no compiler but ours; a build of a whole
  tree with a dead network is a larger question and this is not it. The row
  stays in the register and is asked every run.
- **G-28. No persistent compiler state across a build. CLOSED, measured
  2026-12-06.** `--share-headers` with a `--rows` directory now writes
  `headers.shelf` beside the published rows when a batch ends and reads it
  when the next one starts, so the shelf outlives the process that filled it.
  A unit that is `#include <stdio.h>` opens **40 header files in the first
  process and none in the second** — 58 ms against 5 ms, 2 entries, 2544
  tokens. Listed in [CONCEPT.md](CONCEPT.md) under "does not exist"; it now
  does.

  **A digest, not a timestamp.** Every entry records a SHA-256 of each file it
  opened, and the load checks them: a changed header drops its entry and that
  unit is preprocessed again. `src/identity.rs` already holds the rule that a
  clock is not an identity, and a cache that trusts mtime is the same mistake
  in a different place. `shelf::VERSION` sits in the first bytes after the
  magic, so a shelf written by an older format is reported and discarded
  rather than misread — the failure of a cache format must be loud, because a
  silently misread one answers with a different program.

  **Two numbers worth stating plainly.** The floor for a file-backed shelf is
  **256 tokens** where the in-memory one is 4096. The 4096 buys back memory an
  entry holds for the rest of a run; a file holds it only while it is written
  and read, and the re-parse it saves is the whole of the next process's work
  on that header rather than a second visit inside one. Under the 4096 floor
  this unit shelved nothing at all and the row could not close, which is how
  the two costs were found to be different costs. And **an entry carries the
  source text of every file under it** — a token's location means nothing
  without the text it came from — which is why 2544 tokens are 246 KB on disk.
  That is the price of keeping diagnostics right across the boundary, and it
  has not been measured against a format that stores each file's text once
  instead of once per entry.
- **G-54. Somebody else's test suite. CLOSED, measured 2026-12-06.**
  libuv's **own** test suite is built and run by this compiler, and it agrees
  with the control **case for case**: 226 of 226 source files compiled by both,
  **490 of 545 cases passed by both, and not one case differing**. The suite is
  36 library sources and 190 test sources out of the reference corpus, with a
  TAP plan and a runner other people wrote — so nothing is downloaded and the
  version is the one the corpus pins. The file lists are read out of libuv's
  own `CMakeLists.txt` rather than guessed, and the library is built as an
  **archive**, the way their build builds it.

  **The control runs first and its own number is not zero.** 55 of the 545
  cases fail on this machine for *both* compilers — a pipe bind over DrvFs, udp
  binds, `/proc` readings. A gate demanding zero would be a gate nothing can
  pass and would say nothing about us, so the two questions are: every file the
  control compiled, we compile; every case the control passed, we pass.

  **Three defects it found**, every one of them a program this tree could have
  written on any day since the C front end existed, and none of which occurred
  to anybody here.

  *A tentative definition after an `extern` declaration emitted nothing.* C11
  6.9.2 makes a file-scope declaration with no storage class and no initialiser
  a definition, and only `extern` on **that** declaration stops it — so `extern
  char ep[4096];` in a header and `char ep[sizeof(ep)];` in the `.c` file,
  which is how `test/runner.c` defines `executable_path`, compiled without a
  word and produced `U ep` where gcc gives `B ep` of `0x1000`. All 545 cases
  failed at the link on `2 symbol(s) nothing defines`. It was not about arrays
  and not about `sizeof`: `extern int a; int a;` went the same way, and the
  same file *without* the `extern` line was always right — which is why 447
  programs that declare each global once never saw it.

  *Every symbol we wrote was `NOTYPE size=0`* where gcc writes `OBJECT` or
  `FUNC` with the real size — measured over eight globals, seven to seven —
  because `cc::x86` wrote `.type` for functions only and never `.size`, and the
  assembler had `.size` on its read-and-dropped list. Both are carried now, a
  function's length as `.-NAME` because no generator can know it before the
  code is encoded.

  *A non-ASCII byte in a string literal was written twice.* The lexer pushed
  each source byte as a Unicode scalar and the `String` holding the token
  encoded it as UTF-8 again, so `c3 9f` came out `c3 83 c2 9f`.
  `idna_toascii` asked for a domain encoded and got 19 bytes where 17 is right;
  `wtf8` measured 34 UTF-16 units for a buffer of 32. Fixing it moved a second
  answer — a non-ASCII **character** constant — so that is packed from the
  source bytes now, as the control packs it.

  **And one thing it found that was not ours, which is the whole argument for a
  control.** Two cases timed out for us and passed for the control, and ours
  was not spinning: sampled in `D` state in `p9_client_rpc`, doing far more
  I/O, and finishing *correctly* in 31 seconds. The cause is in libuv and is
  deliberate — `uv__preadv_or_pwritev` looks `pwritev64` up with
  `dlsym(RTLD_DEFAULT, ...)` and falls back to one `pwrite` **per buffer** when
  it is not found, which in a statically linked program it never is, so 54,321
  buffers become 54,321 writes over 9P instead of 54. Relinking the
  **control's** own objects `-static` settled it: **31.21 s for the control
  against 31.32 s for ours**, where the dynamic control takes 0.072 s.
  `uv__fs_buf_offset` and `uv__getiovmax` had both already agreed byte for
  byte. The suite links the control `-static` now, because `crate::elf` links
  static glibc and two binaries that differ in that are not the same program.

  **Four mistakes in the procedure itself**, each of which compiled and would
  have been read as a result about the compiler: a hand-written list of the
  sources a Linux build leaves out that kept `posix-poll.c`, the backend for
  platforms *without* epoll; an anchor that read the **benchmark** list and left
  the link short of `run_benchmark_sizes`; one flat object list instead of an
  archive, which gave `multiple definition of uv__utf8_decode1` where libuv's
  own build simply leaves the member unused; and the system include path left
  off the command line, which answered 4 of 226 with `errno.h: no such file on
  the include path` — gcc finds its own headers whether or not you tell it
  where they are, so only our side could show that one.
- **G-55. A query about one position. CLOSED, measured 2026-12-04.**
  `librarian query <file> --at line:col` answers about one position — which
  top-level declaration covers it, that declaration's own key, whether it is
  published, and what it mentions — and exits zero.
  [ARCHITECTURE.md](ARCHITECTURE.md) says the query path is primary and the
  batch path a caller of it, because an editor's language server is a query
  interface over a program; every command here took a file list and answered
  about the whole of it. `crate::surface` already computed all four of those
  facts per declaration. What did not exist was a way to ask about one — which
  is the difference between a compiler an editor can ask and a compiler a
  Makefile can run, since a tool that can only answer about everything has to
  do everything before it answers.
  **The extent is between neighbours, and the answer says so.** A surface row
  carries the line a declaration starts on and no end, because nothing until
  now needed one, so a declaration's extent runs to the line before the next
  and the last one to the end of the file. That is exact for a file whose top
  level is a list of declarations, and wrong in one direction only: a position
  in blank space or a comment after a declaration is attributed to it. Printing
  the extent is what lets a reader see the assumption instead of being handed a
  name with no span.
  **A column is reported and not used.** Nothing in a surface is finer than a
  line, so a column that changed the answer would be a precision this cannot
  back. A zero line or column is refused rather than clamped — a caller that
  computed one has an off-by-one, and a clamped answer would hide it.
- **G-60. Nothing had asked whether this compiler is deterministic: CLOSED,
  asked for the first time 2026-11-29.** Two runs over one unit produce
  byte-identical assembly and byte-identical objects. This is a gap in the test
  set rather than in the compiler — the same shape as G-08 and G-54 — and the
  kind that is only ever found by asking, which is why it is on this page
  closed rather than absent. One unit through one route is not a whole tree, so
  the row stays in the register and is asked every run.

- **G-62. Every cost figure here is about the BUILD, and none about what the
  built code does when it runs.** **Measured 2026-12-07**, and this is the row
  the `ggml` regression actually names. Two revisions of one source, **one
  constant apart**, giving the **identical answer** — the shape of every
  performance regression that gets through a review. Compiled by our own code
  generator and run on this machine, the first takes **11 ms** and the second
  **414 to 448 ms**, about **38x**. Every figure this project computes about
  the two is the same or within 1.2%: **161 preprocessed bytes against 163**,
  **72 lines of assembly against 72** — byte-identical once the constants are
  normalised, because the regression is in a number and not in the shape — and
  `librarian cost` reports **924 us against 898 us**, so the one figure that
  moved went **2.8% the wrong way**.

  **That is not a defect in the cost model.** `crate::cost` predicts **compile**
  microseconds from preprocessed bytes and says so in its own first line; G-34
  counts the lines we emit and G-35 times two loops of our own against `gcc`.
  All three are about our output on a CPU, and none of them reads a third
  party's hot path. The gap is that nothing here predicts or measures the other
  thing at all.

  **And the ceiling is already here, which is what makes this a gap rather than
  a wish.** `librarian assess` measures this machine's Iris Xe at **1.41
  TFLOP/s** FMA, **1.01 TFLOP/s** half, **4.75 TOP/s** int8 and **45.1 GB/s**
  read, sustained at **94%**, with the CPU beside it. What is missing is the
  **achieved** side — what a built program reaches against a ceiling this
  project already knows — and a 25x regression is exactly an achieved rate
  falling to four percent of it.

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

**Two of these rows are witnessed by our own declarations rather than by a
run**, and they say so: G-43 asks `librarian stages` what `crate::linker`
declares, because this host has no Apple target at all to put the question to,
and G-54 asks our own suite register whether anybody else's tests are in it.
Those two are the only rows still marked **read** — G-42 was the third until
2026-12-05, when a PE with an import directory was linked here and run.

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
