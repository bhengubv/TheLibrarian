//! THE GAPS, DECLARED, SO THAT "WHAT IS STILL MISSING" HAS AN ANSWER A
//! COMMAND CAN CHANGE.
//!
//! WHY THIS EXISTS. [`docs/GAPS.md`](../docs/GAPS.md) was written as prose:
//! twenty-nine things this compiler cannot do, each marked measured, read or
//! unmeasured, and it ends with a rule - "a gap leaves this page when a
//! command on this machine shows it closed". There was no such command. A
//! page of prose about gaps goes stale in BOTH directions, and the second one
//! is the dangerous one: a gap that was fixed merely looks pessimistic, while
//! a gap that came back is not on the page at all.
//!
//! So the gaps are a table, every row of it is a question `tools/gaps.sh`
//! puts to this binary, and three tests below hold the three copies to each
//! other: the register, the page a person reads, and the suite that asks.
//! A gap on the page with no probe fails a test here. A probe with no gap
//! fails a test here. A gap nobody can ask about cannot be counted as
//! answered.
//!
//! AND OPEN IS A FAILED QUESTION. [`crate::harnesses`] says at length why
//! there is no third colour in this project: three rows there once carried a
//! "report" verdict - counts and causes, nothing exiting non-zero - and that
//! is how two real failures stayed out of the count. The gaps suite is
//! therefore RED by the number of open gaps from its first run, which is the
//! state of the work rather than a defect in the suite. A green run of it
//! means this page is empty.
//!
//! WHAT A ROW IS NOT. It is not a plan, an estimate or a priority. Which gap
//! to close next is not this file's business and the order here is the order
//! of the page: the front ends, the three real compilers, the code we emit,
//! the one correctness gap, and the project's own principles.

#[cfg(test)]
use std::path::{Path, PathBuf};

/// How we know. The page carries the same three words on every line, and they
/// are not decoration: a gap somebody reasoned about and a gap a command
/// printed are different kinds of claim, and this project has been wrong
/// about its own state in exactly that gap before.
pub enum Mark {
    /// A command was run on this machine and its output is quoted.
    Measured,
    /// The tree or a verdict says so in its own words.
    Read,
    /// Nobody has asked yet.
    Unmeasured,
}

impl Mark {
    pub fn word(&self) -> &'static str {
        match self {
            Mark::Measured => "measured",
            Mark::Read => "read",
            Mark::Unmeasured => "unmeasured",
        }
    }
}

/// One thing this compiler cannot do, and the question that decides whether
/// it still cannot.
pub struct Gap {
    /// `G-01`. What `tools/gaps.sh` names its probe after, what the page
    /// cites, and what `ONLY=` selects.
    pub id: &'static str,
    /// Which part of the page it is under.
    pub section: &'static str,
    /// The gap, in one sentence.
    pub says: &'static str,
    /// What the probe actually runs, in one sentence. Separate from `says`
    /// because a probe always asks something NARROWER than the gap, and a
    /// reader has to be able to see the difference without opening the
    /// script.
    pub probe: &'static str,
    /// How we know the gap is there.
    pub mark: Mark,
}

pub const GAPS: &[Gap] = &[
    // ------------------------------------------------- §1 the front ends
    //
    // SEVEN LANGUAGES, ONE ROW EACH, because "seven front ends cannot read
    // their own language" is seven different refusals and a single row would
    // go green on the day six of them were fixed. The file is a median-sized
    // one from the reference corpus, so the question is neither a stub nor
    // the largest thing in the tree.
    Gap {
        id: "G-01",
        section: "the front ends",
        says: "the Rust front end READS ITS ATTRIBUTE SIGIL as of 2026-12-03 and still cannot \
read a real file. It used to stop on `#` on line 1; a median-sized .rs from the corpus - \
craft-libs' geometry.rs, 5,400 bytes - now stops on `>`, the generic bracket. What went in is a \
SPLIT rather than an attribute reader: the lint family `allow`, `deny`, `warn`, `forbid`, \
`expect` is read, because all it changes is which diagnostics a compiler emits and this one \
emits none (G-37), and every other attribute is refused BY NAME because it changes the program - \
`cfg` deletes the item, `derive` writes an impl the file does not contain, `no_mangle` renames \
the symbol, `inline` asks for an optimiser (G-16)",
        probe: "`emit rust` over a median-sized .rs from the reference corpus",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-02",
        section: "the front ends",
        says: "the Swift front end stops on `@`, the attribute sigil, and after 2026-12-03 it is \
the one of the seven still stopping on its own. Swift's `@` goes on a DECLARATION - \
`@discardableResult` on a func, `@main` on a type - and this subset's Swift program is \
top-level statements with nothing for one to attach to, so this row sits on top of G-10 rather \
than beside the other six. Declaring the character and refusing the attribute would move the \
refusal and close nothing",
        probe: "`emit swift` over a median-sized .swift from the reference corpus",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-03",
        section: "the front ends",
        says: "the Go front end READS `:=` as of 2026-12-03 - a short variable declaration, \
declared and written in one statement with the type inferred from the expression, and storage of \
its own so a later assignment can write it. A second `:=` on the same name is refused BY NAME, \
which is what Go does: `no new variables on left side of :=`. The row stays open and CANNOT BE \
ASKED on this corpus - there is no real Go tree in it at all, which is G-08",
        probe: "`emit go` over a median-sized .go from the reference corpus",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-04",
        section: "the front ends",
        says: "the Java front end READS `@` as of 2026-12-03, on the type and on the method, and \
the line it draws is RETENTION: `@SuppressWarnings` is read because it is RetentionPolicy.SOURCE \
- it asks for fewer diagnostics and this compiler emits none (G-37) - and every other annotation \
is refused BY NAME, because the rest are in the class file and read at run time while nothing \
here writes an annotation at all (G-45), and `@Override` is a check with no supertype in this \
subset to check against. The row stays open and CANNOT BE ASKED on this corpus - there is no \
real Java tree in it, which is G-08",
        probe: "`emit java` over a median-sized .java from the reference corpus",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-05",
        section: "the front ends",
        says: "the Kotlin front end READS `: Int` and `: String` as of 2026-12-03, and the \
annotation is CHECKED against the initialiser rather than believed - `val n: String = 4` does \
not compile in Kotlin, and a front end that recorded the annotation and ignored the expression \
would print a number through a String slot. It stays optional here because Kotlin infers a \
local's type and a program may leave it out. The row stays open and CANNOT BE ASKED on this \
corpus - there is no real Kotlin tree in it, which is G-08",
        probe: "`emit kotlin` over a median-sized .kt from the reference corpus",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-06",
        section: "the front ends",
        says: "the Python front end READS A TRAILING BACKSLASH as a line continuation as of \
2026-12-03 and still cannot read a real file. A median-sized .py from the corpus - stubgen.py, \
7,246 bytes - now stops on `\\u`, a unicode escape inside a string literal, where it used to \
stop on the continuation. The splice is in the shared lexer and keyed on the layout, so it is \
read for Python and refused for the other six: a line break carries nothing where a statement \
ends at `;` or `}`, and `rustc` and `javac` both refuse a backslash there",
        probe: "`emit python` over a median-sized .py from the reference corpus",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-07",
        section: "the front ends",
        says: "the ArkTS front end READS `: number` and `: string` as of 2026-12-03, checked \
against the initialiser the same way Kotlin's is. It matters more in this language than in \
Kotlin: ArkTS took TypeScript's dynamic typing out and requires an annotation where TypeScript \
infers, so this is not optional style but how a declaration is written - and `number` is only \
half honoured, because ArkTS's is a double and ours is an integer, which is G-19. The row stays \
open and CANNOT BE ASKED on this corpus - there is no real ArkTS tree in it, which is G-08",
        probe: "`emit arkts` over a median-sized .ets from the reference corpus",
        mark: Mark::Measured,
    },
    // AND THE TEST SET ITSELF IS A GAP, which only became visible when the
    // seven rows above were written as commands. Five of the ten languages
    // have no real tree in the corpus at all, so five of those rows cannot
    // be asked of real code however good the front end gets - and a row that
    // cannot be asked is the shape of every false green this project has had.
    Gap {
        id: "G-08",
        section: "the front ends",
        says: "the reference corpus holds a real tree for five of the ten languages and none for \
C#, Java, Kotlin, Go or ArkTS, so five of the ten can only be asked about code written here",
        probe: "a median-sized real file is looked for per language under the corpus",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-09",
        section: "the front ends",
        says: "SIX OF THE SEVEN read their own language's everyday sigil as of 2026-12-03, where \
on 2026-11-29 none of them did, and the row is open on one: Swift. Rust's `#[allow(...)]`, \
Java's `@SuppressWarnings`, Go's `:=`, Kotlin's `: Int`, ArkTS's `: number` and Python's \
trailing backslash all compile and run for `librarian 7`, and so do C's `#define`, C++'s \
`[[maybe_unused]]` and C#'s `[System.Obsolete]`. Swift's `@` is the one left and it is not a \
lexer question: the attribute sits on a declaration this subset has not got, so this row waits \
on G-10 and not on a character",
        probe: "one program per language whose only novelty is that sigil, run for its answer",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-10",
        section: "the front ends",
        says: "no declarations: one `main` and nothing else - no second function, no class, \
struct or enum, no imports, no modules, no visibility. The row used to carry a second clause - \
no local initialised from a literal either, `let mut n = 0` being `expected String, found 0` and \
`let n = 0;` in ArkTS `expected print, found let` - and THAT HALF CLOSED WITH G-61 on 2026-12-02: \
all ten take a literal-initialised local now, and six of the seven take a type annotation on it \
as well. What is left is the declarations proper, and G-02 sits on top of this row because \
Swift's attribute sigil has no declaration to attach to until it does",
        probe: "one program per language with a second function of its own, called from main",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-11",
        section: "the front ends",
        says: "no type system: two types, `Int` and `Str`, with no arrays, structs or generics",
        probe: "one program per language that indexes an array of two numbers",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §2 the three compilers
    // CLOSED, AND STILL ASKED. This row named five units: CPU_SETSIZE,
    // IOV_MAX and CLONE_VM undeclared, a struct member lookup
    // (`uv_loop_s.poll_fds`) and an incomplete `struct mmsghdr`. MEASURED on
    // 2026-11-28, both sides emitting assembly: of libuv's 50 unix units gcc
    // compiles 33 on this host and we compile all 33, those five among them.
    // The other 17 want headers for aix, darwin, the BSDs, haiku, os390, qnx
    // or hurd, and gcc refuses them too.
    //
    // AND THE FIRST VERSION OF THE PROBE CLOSED IT FOR THE WRONG REASON,
    // which is worth more than the fix: it ran `-fsyntax-only` both sides,
    // and parsing a unit is not generating code for it. The page says "29 of
    // 50 compiled TO ASSEMBLY", so the probe emits assembly. It closed either
    // way; it would have closed on the easier question even if it should not
    // have.
    //
    // THE ROW STAYS. A closed gap deleted the moment it goes green is a
    // regression nobody will see, and the page's own rule is that the command
    // which showed a gap closed goes in the line that replaces it. So the
    // line is the measurement, the question is put every run, and the day it
    // goes red again it goes red here.
    Gap {
        id: "G-12",
        section: "the three real compilers",
        says: "CLOSED, measured 2026-11-28: of libuv's 50 unix units gcc compiles 33 on this \
host and our C compiler compiles all 33, including the five this line used to name - \
CPU_SETSIZE, IOV_MAX, CLONE_VM, a struct member lookup and an incomplete `struct mmsghdr`. \
The other 17 are written for other operating systems and gcc refuses them too",
        probe: "`cc -S` over every src/unix unit the control compiler also compiles",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-13",
        section: "the three real compilers",
        // AND THE CAUSE IS ONE PRODUCTION, MEASURED 2026-11-28: an UNNAMED
        // template parameter. `<cctype>` and `<limits>` read right through,
        // and tinyxml2.cpp - 3029 lines of somebody else's C++ - COMPILES TO
        // ASSEMBLY with the project's own include root passed, which is more
        // than the page claimed: it said "reads whole", because the probe
        // only syntax-checked until 2026-11-29. It includes `<new>` and
        // `<stdint.h>` AND NOTHING ELSE, so it is not an answer about
        // libstdc++, which is why the probe asks both halves and closes on
        // both. The page's old line quoted a cctype error and said any real
        // file stops on its first standard include; both halves of that were
        // wrong.
        says: "the C++ front end refuses an unnamed template parameter, so libstdc++'s \
`<string>`, `<vector>`, `<map>`, `<memory>` and `<algorithm>` all stop inside `bits/`: \
`template<typename>` is `bits/memoryfwd.h:64:20: expected a name, found >`",
        probe: "`cxx -S` over a median-sized real .cpp from the corpus AND over a file including \
the five standard headers real C++ reaches for, both with the C++ include path. -S AND NOT \
-fsyntax-only, which is the lesson G-12 paid for and this row was still getting wrong until \
2026-11-29: it would have closed on the day libstdc++ PARSED",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-14",
        section: "the three real compilers",
        says: "the C# front end stops at an `event` declaration",
        probe: "`cs --parse-only` over a class with one event",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-15",
        section: "the three real compilers",
        says: "`emit` passes no include path, so through that entry point - the one the \
ten-language gate calls - every real C and C++ file dies on its first #include",
        probe: "`emit c` over a program that includes <stdio.h> and calls printf",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §3 the code we emit
    Gap {
        id: "G-16",
        section: "the code the compiler generates",
        says: "there is no optimiser: -O2 is accepted and ignored",
        probe: "`cc -S` and `cc -S -O2` over the same unit, compared byte for byte",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-17",
        section: "the code the compiler generates",
        says: "no register allocator: every virtual register gets eight bytes in the frame and \
the machine registers are scratch - five frame references for a two-argument function",
        probe: "`cc -S` over a two-argument function, counting its frame references, AND the same \
function called from a main and run, because a count alone would close this row for an allocator \
that produced wrong code",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-18",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-02: all ten languages compile AND RUN a loop - \
`while (n == 0) { n = 3 + 4; }` in each one's own spelling, Go's `for` and ArkTS's `===` \
included - and print `librarian 7`. What it took, in the order the work had to happen. The stack \
form gained `Op::While`, which HOLDS ITS CONDITION as well as its body: a condition computed once \
outside the loop is a test of the value the variable had before it, and every such program spins \
on a machine while looking right on the page. The register form gained no operation - it has had \
labels and jumps all along - and what changed is `RegisterProgram::check`, which refused a \
backwards jump BY NAME. It no longer does, and the forward reasoning it already had survives \
intact: a backwards jump cannot step over a write, which would need `k < j < t <= k`; it can only \
run a stretch AGAIN, and running an instruction twice cannot unwrite a register. That argument \
holds only for a loop entered at its top, so the check now REFUSES a jump landing inside a loop \
past its top rather than assuming no front end writes one. The three bytecode encoders each \
needed their own way back: CPython has a separate opcode carrying a POSITIVE distance \
(`JUMP_BACKWARD`, 140, read out of 3.12.3 beside a disassembly of the interpreter's own loop), \
while the JVM and Ark both take a signed offset and needed no new instruction. The class file \
stays at version 49, where the old inference verifier works a loop's frames out by iterating \
rather than wanting the StackMapTable at every branch target that G-45 records as missing. G-61 \
sat underneath this row and had to close first, for the reason this program shows: a loop body \
assigns to the variable its condition reads",
        probe: "one program per language whose loop runs until a variable changes, each compiled \
AND RUN for `librarian 7`, with the plain program of that language compiled too so the answer \
names whose cause a refusal is",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-19",
        section: "the code the compiler generates",
        says: "no floating point: the two lowered forms carry `Int` and `Str`",
        probe: "one program per language that adds two halves of seven as doubles, with the plain \
program of that language compiled too",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-20",
        section: "the code the compiler generates",
        says: "a branch whose arms are longer than the short jump each machine encodes is \
refused by name rather than encoded: the JVM and Ark have no wide form here and CPython has \
no EXTENDED_ARG",
        probe: "a branch with an arm past each machine's own limit, run for its answer",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-21",
        section: "the code the compiler generates",
        says: "nothing raises: the forms have no exception, no try and no unwind, and on the \
JVM `idiv` throws past us",
        probe: "a program per virtual-machine language that divides by zero inside a try, with the \
plain program of that language compiled too",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-22",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-03: all ten languages compile AND RUN a program \
built from the everyday operators - `<`, `&&`, `&`, `|`, `<<` and `!=` - and print \
`librarian 7`. What it took. Both lowered forms gained FOUR operations each and no more: \
`LtInt`, `AndInt`, `OrInt`, `ShlInt` on the stack side and `Lt`, `And`, `Or`, `Shl` on the \
register side. `!=` is not a fifth: a comparison leaves 1 or 0 and `x == 0` over that is \
exactly its opposite, so the inequality is the equality plus a zero test - two instructions \
that were already encoded, against four more opcode numbers to confirm against four machines. \
THE LOGICAL AND IS WHERE THE TWO SHAPES PART, and it is the clearest case the split has \
produced: `a && b` does not evaluate `b` when `a` is false, which is control flow, so the \
stack form gained `Op::AndAlso` holding its right side - structured, like `Op::If` and \
`Op::While` - and the register form gained NOTHING, because its control flow is labels and \
jumps and the three front ends on that side write them. What those three had to get right is \
that the destination is written BEFORE the first jump, or `check` refuses it as written only \
on a path a jump can skip - correctly, since the short-circuiting path writes nothing else. \
EVERY FRONT END NEEDED A PRECEDENCE LADDER AND NO TWO LADDERS ARE THE SAME. Go has five \
binary levels where Java has ten and puts `|` with `+` and `&` with `*`, so `3 | 4 + 1` is 8 \
there and 7 in Java. Swift puts `<<` ABOVE `*`, alone among the ten. Kotlin has no bitwise \
operators at all - `and`, `or` and `shl` are infix FUNCTIONS, binding tighter than a \
comparison, where Java's `&` binds looser than `==`. Rust needed `if` AS AN EXPRESSION, which \
is why that row's program has no ternary operator in it: the language has none because this \
is it. A chain of comparisons is REFUSED BY NAME in all seven, each citing its own language: \
Python chains them and means `a < b and b < c`, JavaScript reads them left to right and \
coerces, and Rust, Swift, Go, Java and Kotlin refuse them outright. The row used to read: six \
arithmetic operations and two comparisons, no ordering comparison, no bitwise operation, no \
shift and no logical and. `||` is still not read, by name rather than by silence, and the \
four Ark opcodes were confirmed off `ark_disasm` rather than by the run, because `3 | 4` and \
`3 ^ 4` are both 7 and a run cannot tell an `or` from an `xor`",
        probe: "one program per language, all TEN, reaching seven through `<`, `&&`, `&`, \
`|`, `<<` and `!=`, each compiled AND RUN for `librarian 7`, with the plain program of that \
language compiled too so the answer names whose cause a refusal is. It writes `!= 0` where \
`== 1` would have done, because the inequality is lowered as the equality with a zero test \
over it and a program that never writes one would not ask whether that is right; and it asks \
the C family although the work was in the other seven, because the row claims ten and a probe \
over seven cannot say so",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §4 correctness
    Gap {
        id: "G-23",
        section: "correctness that is not clean yet",
        says: "the own-parse key covers the surface a unit USES and not the unit's own code, so \
a `static inline` body in a header carries into every includer without moving any key - \
020's byte gate caught 53 units served stale",
        probe: "a unit built twice with only a static inline BODY changed between the builds",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §5 the principles
    Gap {
        id: "G-24",
        section: "the gap between a compiler and a better compiler",
        says: "principle 9: the cheap route is not the wired one. Measured 2026-11-28 over \
libuv's fs.c with a cold catalogue, the own-parse derivation's bookkeeping is 6.1% to 9.8% of \
the compile it followed - under VERDICT-6's 74.8% bar - and `build-c` still derives with \
`ast-json` by default, a route needing a clang this host has not got. The 387% on the page \
belonged to that default route",
        probe: "the bookkeeping `build-c` leaves after one libuv unit, against the compile it \nfollowed and against VERDICT-6's 74.8% bar - and whether the cheap route is the wired one",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-25",
        section: "the gap between a compiler and a better compiler",
        says: "principles 1 and 2 are not wired: the machine Description is measured and \
nothing consumes it, so there is no cost model for a measured machine to correct",
        probe: "the machine is measured, then the binary is asked what a unit will cost on it - and \
the command has to EXIT ZERO, not merely exist",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-26",
        section: "the gap between a compiler and a better compiler",
        says: "principle 5 has never been asked: no scheduler exists, and physical cores \
against sibling threads and an action's memory footprint are represented nowhere",
        probe: "the binary is asked for a plan over the work it is about to do, and the command has \
to exit zero",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-27",
        section: "the gap between a compiler and a better compiler",
        says: "principle 8: CLOSED for one unit through one route, measured 2026-11-28. \
`build-c` with a cold catalogue, an unmeasured machine and a proxy pointed at a closed port \
completed and produced its object. A whole tree with a dead network is a larger question and \
this is not it, so the row stays and is asked every run",
        probe: "`build-c` with a cold catalogue, an unmeasured machine and no reachable network",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-28",
        section: "the gap between a compiler and a better compiler",
        says: "no compiler state outlives a process: `--share-headers` replays what this \
compiler preprocessed for the next unit in the SAME run, and a second run starts from nothing",
        probe: "the same unit compiled by two `cc-batch` processes sharing one row directory",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-29",
        section: "the gap between a compiler and a better compiler",
        says: "no vectorisation decisions, which follows from having no cost model and no \
floating point: 100 lines of scalar assembly for the loop every vectoriser is measured on, with \
not one SSE register in it",
        probe: "`cc -S -O2` over the loop every vectoriser is measured on, looking for a PACKED \
operation - `%xmm` was in that pattern, and scalar doubles live in %xmm, so the day G-19 closes \
this row would have gone green with nothing vectorised",
        mark: Mark::Measured,
    },
    // ================================================= THE SWEEP OF 2026-11-28
    //
    // The twenty-nine rows above were the list this page had when it was asked
    // for EVERY gap that stops this being a better compiler. They are not the
    // whole list, and the rows below are what a sweep of the chain found -
    // language by language, stage by stage, and in each case by running the
    // command rather than by reading the module.
    //
    // THE IDS ARE APPENDED RATHER THAN RENUMBERED. An id is cited by the page,
    // by the suite's function names and by `ONLY=`, so renumbering would make
    // every sentence written about G-13 somewhere else a sentence about
    // something different. The page therefore groups by section and the
    // register counts in order, and the two orders are not the same.
    //
    // AND THE SWEEP FOUND THE WORST KIND OF GAP THERE IS: five rows below are
    // constructs this compiler ACCEPTS AND GETS WRONG - a program that
    // compiles, runs and prints the wrong number. Principle 7 is about
    // recognition, and these are the same failure one layer down: a refusal
    // costs an author a workaround, and a wrong answer ships. They are the
    // reason the correctness section is no longer one row long.

    // ------------------------------------------------- §2 the three compilers
    Gap {
        id: "G-30",
        section: "the three real compilers",
        says: "four C constructs are refused by our C front end: assigning to or taking the \
address of a bit-field (`not implemented` by name), `_Generic`, `_Alignas`, and `_Complex`, \
which dies inside glibc's own `bits/cmathcalls.h`. Measured against 32 constructs that do \
compile and run, VLAs, varargs, inline assembly, `setjmp`, `long double` and struct-by-value \
among them",
        probe: "one program per construct, compiled and RUN for `librarian 7`",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-31",
        section: "the three real compilers",
        says: "four everyday C++ constructs are refused: a lambda (`` `[` cannot start an \
expression ``), `nullptr` assigned to a typed pointer, multiple inheritance (`not \
implemented` by name) and brace initialisation of an aggregate",
        probe: "one program per construct, compiled and RUN for `librarian 7`",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-32",
        section: "the three real compilers",
        says: "five everyday C# constructs are refused: an interface call, a field of a generic \
class, an array initialiser `{ 3, 4 }`, LINQ and `async`",
        probe: "one program per construct, emitted and RUN on the real .NET runtime",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §3 the code we emit
    Gap {
        id: "G-33",
        section: "the code the compiler generates",
        says: "one target: x86-64 System V, and every other is refused BY NAME - which is the \
right refusal and still a gap, because aarch64 is the architecture of every device this \
project is being built for",
        probe: "`cc -S --target=aarch64-linux-gnu` over a program the compiler otherwise accepts",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-34",
        section: "the code the compiler generates",
        says: "the code we emit is about two and a half times the control compiler's for the \
same unit: libuv's `fs.c` is 19,798 lines of assembly here against gcc's 7,894 with no \
optimisation flag and 6,130 at -O2",
        probe: "`cc -S` and `cc -S` from the control over one real unit, lines compared - and our \
assembly handed to `as`, because a line count alone would close this row for assembly the \
assembler refuses, which is a shorter file and not a better compiler",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-35",
        section: "the code the compiler generates",
        says: "gate 3's second axis had no gate now that this tree generates code: no suite \
times what we produce. Measured here over two shapes and three runs: an arithmetic loop runs \
at 1.3 to 2.1x the control compiler's time at the same level and 2.8 to 3.7x its -O2, and a \
call-and-memory loop at 1.4 to 1.7x the same level and 11 to 15.2x its -O2",
        probe: "two programs compiled by both and RUN, best of three each, open while ours is \
more than 10% slower at the same level - a margin, because the bare comparison flipped between \
runs",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-36",
        section: "the code the compiler generates",
        says: "no debug information: `-g` is accepted and the object carries zero debug \
sections, and the class files we write carry no LineNumberTable either - so a crash in our \
output has no line where javac's has `T.java:2`",
        probe: "`cc -c -g`, then the BYTES of the object's `.debug_info` read rather than its \
sections counted, because a count closes on an empty section - a header with no line table in it",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-37",
        section: "the code the compiler generates",
        says: "no warnings at all: `-Wall -Wextra` over code the control compiler gives two \
warnings for produces none, and the driver's own comment says every `-W` is accepted and \
ignored",
        probe: "`cc -Wall -Wextra -fsyntax-only` over an unused local and an assignment in an \
`if`, against the control compiler's count",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-38",
        section: "the code the compiler generates",
        says: "hardening and sanitizers are accepted and ignored, and MEASURED PROPERLY ON \
2026-11-29 it is worse than that: `-fsanitize=address` is accepted, the program LINKS, and nine \
bytes written into an eight-byte buffer run silently where the control reports a \
stack-buffer-overflow. `-fstack-protector-all` puts no guard symbol in the object where the \
control puts one. A command line asking to be protected is answered yes and given nothing, and \
the program that comes out claims to be sanitized",
        probe: "a program that really overflows its buffer, compiled with each flag and RUN, \
against the control compiler on the same source - the old probe compiled a program with nothing \
to catch and counted symbols",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-39",
        section: "the code the compiler generates",
        says: "one diagnostic per run: three independent errors in one file produce one message \
and the compiler stops, so an author fixes errors one compile at a time",
        probe: "`cc -fsyntax-only` over a file with three unrelated errors, messages counted",
        mark: Mark::Measured,
    },
    // ------------------------------------------- §3b the assembler, the linker
    //
    // THE CHAIN FROM THE PROCESSOR BACKWARDS, which is how `librarian stages`
    // reads it: the last step that is ours is a linker for five languages and
    // a container for the other five, and these are the rows where that step
    // is not ours or not finished.
    Gap {
        id: "G-40",
        section: "the assembler, the linker and the host",
        says: "the assembler is not ours: `-c` spawns `as`, and on Windows - the host this tree \
is developed and built on - there is none, so our compiler stops at assembly text there, \
saying it could not run `as` because the program was not found, and every suite that needs an \
object runs in a distro",
        probe: "`cc -c --assembler <a path with nothing at it>`, which says who does the work",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-41",
        section: "the assembler, the linker and the host",
        says: "nothing dynamic and no library by name: `-shared`, `-pie`, `-lm` and a `.so` on \
the command line are all refused, so no shared object can be produced and every library has \
to be named as a path",
        probe: "`cc` with each of the four, over a program it otherwise links",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-42",
        section: "the assembler, the linker and the host",
        says: "the PE we can write has no import directory, so nothing that calls into a DLL \
links on Windows and `cc::driver` hands the link to the platform's linker there - which is \
the whole remaining distance on the system protocol and our own register says so",
        probe: "`stages` is asked whether the system protocol still names an import directory \
as missing",
        mark: Mark::Read,
    },
    Gap {
        id: "G-43",
        section: "the assembler, the linker and the host",
        says: "no Mach-O: nothing in this tree writes one, so of the five languages that reach \
machine code none can be built for an Apple platform - and Swift is one of the five",
        probe: "`stages` is asked for a protocol that ends in a Mach-O",
        mark: Mark::Read,
    },
    Gap {
        id: "G-44",
        section: "the assembler, the linker and the host",
        says: "no dependency output: `-MM` and `-MD` are unknown options, so this compiler \
cannot be dropped into a Make or Ninja build that asks it what a unit reads - although `-H` \
answers the same question in another format",
        probe: "`cc -MM` over a program with an include in it",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §3c the containers
    Gap {
        id: "G-45",
        section: "the four containers",
        says: "the class file is pinned at major version 49 because a StackMapTable is not \
written and the verifier demands one from 50 onwards, and the only attribute beside Code is \
SourceFile: no LineNumberTable, no generics, no annotations, no inner classes, no module \
system. javac on this host writes 65",
        probe: "`emit java`, then `javap -v` for the version and the attribute names, AND the \
class run on a real JVM - a version read out of a container says nothing about whether a verifier \
will load it",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-46",
        section: "the four containers",
        says: "an Ark record holds methods and nothing else: no fields, literal arrays, \
annotations, debug information or line number programs, and a code item carries no try blocks",
        probe: "`emit arkts` over a record with one field - and the front end refuses before the \
container is reached, with the cause named in the answer rather than left in this sentence. It \
used to be G-09 standing in front of this row, because a field is written `v: number` and the \
ArkTS lexer did not read `:`; measured again on 2026-12-03 the colon is read and the refusal is \
`expected print, found class`, so what stands in front of this row now is a class declaration, \
which is G-10",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-47",
        section: "the four containers",
        says: "the `.pyc` covers the 3.11 to 3.13 code-object layout and marshal 4 only: 3.8 to \
3.10 order the fields differently and are refused by name, and nothing on the command line \
can ask for a version other than the host's",
        probe: "`emit python` asked for another version, which is not a flag it has",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-48",
        section: "the four containers",
        says: "nothing here writes a Go object: `emit go` goes through crate::x64 to an \
executable, so what we compile cannot enter a `go build`, which eats Go's own object format. \
cgo is untried, the image we link carries no DWARF and no section headers, and 5,562 writable \
symbols carry no Go type, so the collector cannot describe their pointers",
        probe: "`emit go`, then the artifact asked whether it is the archive `go tool compile` \
would have written",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §4 correctness
    //
    // FIVE ROWS THAT ARE NOT REFUSALS. Everything else on this page is
    // something this compiler will not do. These are things it DOES, wrongly,
    // without a word - found by running every construct past the real
    // toolchain as the control and comparing the two answers rather than
    // comparing ours against my own expectation.
    Gap {
        id: "G-49",
        section: "correctness that is not clean yet",
        says: "ACCEPTED AND WRONG: a C++ default member initialiser is ignored. `struct B { int \
a = 3; };` compiles, runs, and prints whatever was in the stack slot - 32765 on one run, \
740348502 on another, where g++ prints 3. Six shapes of it were measured and every one is \
silent",
        probe: "a struct with an initialised member, compiled and RUN against g++'s answer",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-50",
        section: "correctness that is not clean yet",
        says: "ACCEPTED AND WRONG: C++ destructors run in declaration order instead of reverse. \
Two objects in one scope print `~1 ~2` here and `~2 ~1` under g++, which is the order the \
language guarantees",
        probe: "two scoped objects whose destructors print, the order compared with g++'s",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-51",
        section: "correctness that is not clean yet",
        says: "ACCEPTED AND WRONG: a C++ reference member is never bound. `struct S { int &r; \
S(int &x) : r(x) {} };` compiles and reads uninitialised memory through `s.r`",
        probe: "a struct with a reference member, compiled and RUN against g++'s answer",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-52",
        section: "correctness that is not clean yet",
        says: "ACCEPTED AND WRONG: a C++ global object's constructor never runs. A file-scope \
`S g;` whose constructor sets a field to 7 leaves it 0, so nothing in `.init_array` is being \
called",
        probe: "a global object with a constructor, compiled and RUN against g++'s answer",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-53",
        section: "correctness that is not clean yet",
        says: "ACCEPTED AND WRONG, in C#: a `List<int> { 3, 4 }` initialiser compiles and throws \
ArgumentOutOfRangeException at run time, and a plain `struct` value compiles and throws \
NullReferenceException - two programs the compiler said yes to and the runtime could not run",
        probe: "both programs emitted and RUN on the real .NET runtime",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §5 the principles
    Gap {
        id: "G-54",
        section: "the gap between a compiler and a better compiler",
        says: "no suite from outside this tree has ever been run against this compiler: every \
question in the register is ours, and nobody has pointed gcc's torture tests, a published \
conformance suite or a random program generator at it, so `394 programs compile and run` is \
394 programs we wrote",
        probe: "the suite register is asked for a row that runs somebody else's test suite",
        mark: Mark::Read,
    },
    Gap {
        id: "G-55",
        section: "the gap between a compiler and a better compiler",
        says: "no query interface, although the architecture says the query path is primary and \
the batch path a caller of it: every command here takes a file list and answers about the \
whole of it, and nothing answers a question about one position in one file",
        probe: "the binary is asked for the editor-facing query the architecture describes, and \
the command has to exit zero",
        mark: Mark::Measured,
    },
    // ================================================= THE AUDIT OF 2026-11-29
    //
    // The fifty-five rows above were this page when it was asked whether the
    // TESTS had missed anything, and they had. Five rows were closing on a
    // criterion a wrong answer satisfies, four were reporting another row's
    // cause under their own id, fifteen marks were stale in the safe
    // direction, and the differential method that found G-49 to G-53 had
    // never been pointed at C. Those are fixed in the probes above and in the
    // marks; the five rows below are what the missing questions ANSWERED.
    //
    // ONE IS A DEFECT NOBODY HAD SEEN, found in the first twenty C programs
    // ever run past the control compiler. Four are subjects no row covered:
    // more than one translation unit, surviving a deep expression, what a
    // compile costs in memory, and whether this compiler is deterministic.
    // The last of those is CLOSED on the day it was written, which is the
    // point of asking: a gap in the test set is only ever found by asking.
    Gap {
        id: "G-56",
        section: "correctness that is not clean yet",
        says: "ACCEPTED AND WRONG, in C: the comma operator does not yield its right operand when \
that operand is a variable read. `int i = 7; int j = (5, i);` compiles, runs and prints a stack \
slot nobody wrote - 624517932 on the run that found it - where the control prints 7. `(3, 7)` is \
right, `(i, 5)` is right and a comma in a `for` header is right, so it is the read and not the \
operator",
        probe: "the program run through both compilers and the two answers compared",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-57",
        section: "the assembler, the linker and the host",
        says: "no program can be built from more than one translation unit: two sources on one \
command line are refused as `more than one input file`, and so are two objects handed to the \
same command - so neither route a Makefile uses exists, and every program this compiler can \
build is one file long",
        probe: "two units, one calling the other, by both routes: two sources together, then an \
object each and the two objects linked",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-58",
        section: "the three real compilers",
        says: "a deep expression kills the process instead of refusing the file: 160 nested \
parentheses compile, 180 end it with STATUS_STACK_OVERFLOW on Windows - `thread 'main' has \
overflowed its stack` and nothing else, no file, no line, nothing an author can act on - and 200 \
nested blocks do the same, so it is the recursive descent itself and not one production. The \
control compiles 1,600 of them. Every other malformed input asked about answers properly: a \
truncated file, an unterminated string, an unterminated comment and 512 random bytes all come \
back with a named cause",
        probe: "400 nested parentheses and 400 nested blocks, open on a signal, a silence or a \
hang - a clean refusal is a compiler doing its job and closes this row",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-59",
        section: "the gap between a compiler and a better compiler",
        says: "principles 1 and 2 again, one layer down from G-25: nothing measures what this \
compiler's own work costs in MEMORY. The machine's memory is measured and no command reports \
the peak of a compile, so there is no figure to schedule against, to compare between routes, or \
to notice growing. The control peaks at 41,236 to 41,408 KiB on libuv's fs.c over three runs, \
quoted as a range because one figure from one run is the mistake G-35 paid for",
        probe: "a real unit compiled, our output searched for a memory figure, and the control's \
peak resident set measured beside it",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-60",
        section: "the gap between a compiler and a better compiler",
        says: "CLOSED, asked for the first time on 2026-11-29: nothing in this project had ever \
asked whether this compiler is DETERMINISTIC - a gap in the test set of the same shape as G-08 \
and G-54 rather than a gap in the compiler. Two runs over one unit produce byte-identical \
assembly and byte-identical objects. One unit through one route is not a whole tree, so the row \
stays and is asked every run",
        probe: "the same unit compiled twice, the assembly compared byte for byte and the objects \
compared byte for byte",
        mark: Mark::Measured,
    },
    // AND ONE MORE THE AUDIT TURNED UP ON ITS WAY OUT. Fixing the rows that
    // reported somebody else's cause meant putting a baseline program to all
    // ten front ends, and the answers contradicted a sentence this page had
    // been carrying for as long as it had existed: "no statements beyond
    // print, assign and branch". Assign is not there either.
    Gap {
        id: "G-61",
        section: "the front ends",
        says: "CLOSED, measured 2026-12-02: all ten front ends take `n = 3 + 4` as a statement \
of its own, and the seven that refused it on 2026-11-29 compile AND RUN the program for \
`librarian 7`. What it took, which is why this row keeps its length: an assignment WRITES STORAGE \
THAT ALREADY EXISTS, so the register form gained `RegOp::Move` rather than letting a front end \
point the name at the expression's own register - that shortcut emits nothing, works in \
straight-line code, and is refused by `RegisterProgram::check` as written only on a path a jump \
can skip the moment the assignment sits inside a branch. Rust, Swift, Kotlin and ArkTS gained the \
mutable keyword they had never read - `let mut`, `var`, `var`, `let` - and assigning to the \
immutable one is refused BY NAME in each, which is what those four languages themselves do. The \
row used to read: refused by six of the ten, Go and Java reaching it and refusing it, Rust, Swift \
and Kotlin refusing the mutable binding before reaching it, ArkTS refusing the binding outright. \
It is underneath G-18, which closed the same day on the strength of it: a loop body assigns to \
the variable its condition reads, so there was no loop to have until there was an assignment",
        probe: "one program per language that binds a name, assigns to it, and prints it, each \
compiled AND RUN for `librarian 7` - and in cargo, src/missing asks for the Move and for two \
stores to one slot, because a front end that rebound the name would satisfy every other \
criterion",
        mark: Mark::Measured,
    },
];

pub fn gaps_cmd(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--tsv") {
        // id, section, the gap, how we know. Read by tools/gaps.sh, which is
        // why this register is the only list of gaps in the repository.
        for g in GAPS {
            println!("{}\t{}\t{}\t{}", g.id, g.section, g.says, g.mark.word());
        }
        return Ok(());
    }

    println!("librarian gaps - what this compiler cannot do, and the question that decides it\n");
    let mut section = "";
    for g in GAPS {
        if g.section != section {
            section = g.section;
            println!("{section}");
        }
        println!("  {:<6} {:<11} {}", g.id, g.mark.word(), g.says);
        println!("  {:<6} {:<11} asked by: {}", "", "", g.probe);
    }
    println!("\n{} gaps. tools/gaps.sh asks every one of them and is red by the", GAPS.len());
    println!("number still open; docs/GAPS.md is the same list for a reader.");
    println!("A gap leaves the list when a command on this machine shows it closed.\n");
    Ok(())
}

#[cfg(test)]
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

#[cfg(test)]
fn read(path: &str) -> String {
    std::fs::read_to_string(repo_root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Every id a `G-NN`, each one once, and in order. The id is what the page
/// cites and what the suite names its probe after, so a duplicate is two gaps
/// sharing one probe and a hole in the numbering is a gap somebody deleted
/// without saying so.
#[test]
fn the_ids_are_well_formed_and_in_order() {
    for (i, g) in GAPS.iter().enumerate() {
        assert_eq!(
            g.id,
            format!("G-{:02}", i + 1),
            "the register is numbered in order and {} is at position {}",
            g.id,
            i + 1
        );
        assert!(!g.says.is_empty(), "{} says nothing", g.id);
        assert!(!g.probe.is_empty(), "{} names no probe", g.id);
        assert!(!g.section.is_empty(), "{} is in no section", g.id);
    }
}

/// THE PAGE AND THE REGISTER ARE THE SAME LIST, BOTH WAYS.
///
/// This is the test the whole file is for. docs/GAPS.md is what a person
/// reads and this table is what a command reads, and a gap that is on one and
/// not the other is exactly the defect the page's own last section forbids:
/// "A gap is never removed for being out of scope."
#[test]
fn every_gap_is_on_the_page_and_every_gap_on_the_page_is_here() {
    let page = read("docs/GAPS.md");
    for g in GAPS {
        assert!(
            page.contains(g.id),
            "{} is in the register and docs/GAPS.md never cites it, so a reader of the page \
cannot tell which command asks about it",
            g.id
        );
    }
    // The other direction. Built from pieces rather than written out, because
    // a test that searches a file for a literal it also contains itself
    // passes on its own text - which has happened in this tree three times.
    let tag = format!("{}-", 'G');
    for (at, _) in page.match_indices(&tag) {
        let rest = &page[at + tag.len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.len() != 2 {
            continue;
        }
        let id = format!("{tag}{digits}");
        assert!(
            GAPS.iter().any(|g| g.id == id),
            "docs/GAPS.md cites {id} and src/gaps.rs has no such gap, so nothing asks about it"
        );
    }
}

/// AND THE SUITE ASKS EVERY ONE OF THEM.
///
/// `tools/gaps.sh` calls `probe_G_01` for `G-01`. A gap with no probe is
/// reported by the suite and NOT counted as asked, so the runner's count
/// check already fails the run - but it fails it with "asked a different
/// number", which is a sentence about arithmetic. This fails with the id.
#[test]
fn every_gap_has_a_probe_in_the_suite_and_every_probe_has_a_gap() {
    let suite = read("tools/gaps.sh");
    for g in GAPS {
        let fname = format!("probe_{}", g.id.replace('-', "_"));
        assert!(
            suite.contains(&format!("{fname}()")),
            "{} is in the register and tools/gaps.sh defines no {fname}, so the gap is on the \
page and nothing asks whether it is still there",
            g.id
        );
    }
    let needle = format!("probe_{}_", 'G');
    for (at, _) in suite.match_indices(&needle) {
        let rest = &suite[at + needle.len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.len() != 2 || !rest[digits.len()..].starts_with("()") {
            continue;
        }
        let id = format!("G-{digits}");
        assert!(
            GAPS.iter().any(|g| g.id == id),
            "tools/gaps.sh defines a probe for {id} and src/gaps.rs has no such gap"
        );
    }
}

/// The suite keeps no list of its own, for the reason tools/all.sh keeps no
/// list of suites: a second copy drifts from the first, and the drift reads
/// as a pass.
#[test]
fn the_suite_takes_the_list_from_this_register() {
    let suite = read("tools/gaps.sh");
    assert!(
        suite.contains("gaps --tsv"),
        "tools/gaps.sh does not ask `librarian gaps --tsv` for the list of gaps"
    );
}

/// AND NOBODY-HAS-ASKED IS NOT AN ANSWER THIS REGISTER CAN HOLD.
///
/// [`Mark::Unmeasured`] means nobody has asked yet, and the test above says
/// every row has a probe that `tools/gaps.sh` runs on every run - so the two
/// cannot both be true of the same row. An audit on 2026-11-29 found two rows
/// marked unmeasured and thirteen marked read whose probes had been running a
/// command and printing its answer for as long as they had existed. The
/// register was understating its own evidence, in the one column this project
/// built to tell a measurement from a reasoned claim, and nothing noticed
/// because nothing compared the two. This is the comparison.
///
/// `Mark::Read` stays legitimate and is not asserted about: three rows are
/// witnessed by what this binary itself declares - G-42, G-43 and G-54 - and
/// no command on this host can ask them any other way. That is said out loud
/// in each of those rows and in the suite.
#[test]
fn nothing_in_this_register_is_unasked() {
    for g in GAPS {
        assert!(
            !matches!(g.mark, Mark::Unmeasured),
            "{} is marked unmeasured and the suite asks it every run: either the mark is stale, \
or the probe is not asking what the row is about",
            g.id
        );
    }
}

/// And the suite is declared beside every other suite, with the number of
/// questions it asks. One row, one number, and the number is this table's
/// length - so adding a gap without a probe fails the test above, and adding
/// both without declaring it fails here.
#[test]
fn the_register_of_suites_declares_one_question_per_gap() {
    let row = crate::harnesses::HARNESSES
        .iter()
        .find(|h| h.name == "gaps")
        .expect("there is a `gaps` row in src/harnesses.rs");
    assert_eq!(
        row.cases,
        GAPS.len(),
        "the gaps suite asks one question per gap, and the two numbers disagree"
    );
}
