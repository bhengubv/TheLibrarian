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
        says: "the Rust front end READS EVERY BYTE OF A REAL FILE as of 2026-12-06 and stops in its \
PARSER, which is the first time this row has been about the parser at all. craft-libs \
geometry.rs, 5,400 bytes, stopped on # on line 1 until 2026-12-03, then on >, the \
generic bracket; today it stops on: Rect is not a type this reads. What went in was a \
per-language dialect for the shared lexer - Rust full punctuation set, its escape set, \
and a character literal that is a character rather than a string - so the lexer no \
longer refuses anything in the file. What is left is not another character: the front \
end reads i32, f64 and String and refuses every other type BY NAME, and reading a \
user-defined one means a type system that records a struct declaration and checks a \
use of it. That is the row now, and it is larger than what has been closed. MEASURED \
AGAIN ON 2026-12-07 AGAINST A CRITERION A RIGHT ANSWER CAN SATISFY, which this one was \
not. The probe ran emit and required an exit of 0, and an exit of 0 from emit means a \
RUNNABLE ARTIFACT - which needs a program: an entry point, with at least one statement \
in it. geometry.rs is a LIBRARY MODULE - use egui::Rect, four payload enums, their \
impl blocks and pub(super) methods - and it declares no fn main, so no parser however \
good could have closed this row. The row asks librarian read now: every token of the \
file consumed by a reader that understood it, every declaration parsed AND LOWERED, \
and nothing required of the whole. NOTHING WAS LOOSENED TO DO IT - both program gates \
stand untouched in compile, emit still goes through them, and the artifact question is \
G-65. AND THE SPLIT CLOSED NOTHING: the refusal on the day it went in is the refusal \
from the day before, because this file never reached the entry-point gate to begin \
with. It still stops on: Rect is not a type this reads.",
        probe: "librarian read rust over a median-sized .rs from the reference corpus: every token \
consumed by a reader that understood it and every declaration lowered. NOT emit, which \
requires a program of a file that is a library - see G-65",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-02",
        section: "the front ends",
        says: "the Swift front end reaches its PARSER on a real file as of 2026-12-06, where it used \
to stop on @ in the lexer. xtool AnisetteDataProvider.swift now stops on: expected \
print, found import. The dialect that let it through is the one the other six got the \
same day, with one decision of its own recorded in it: Swift has NO character literal, \
so a single quote is not a quote at all there and the lexer refuses it as punctuation, \
where Go and Rust read it as a character and Python and ArkTS as a string. The row \
sits on top of G-10 as it always did - this subset Swift program is top-level \
statements, and import, class and func are declarations it has nowhere to put. \
MEASURED AGAIN ON 2026-12-07 AGAINST A CRITERION A RIGHT ANSWER CAN SATISFY, which \
this one was not. The probe ran emit and required an exit of 0, and an exit of 0 from \
emit means a RUNNABLE ARTIFACT - which needs a program: an entry point, with at least \
one statement in it. AnisetteDataProvider.swift is a public protocol, a Hashable \
struct, two extensions and a DependencyKey, with not one top-level statement in it. A \
Swift file CAN be its own entry point - that is what main.swift is - so this is the \
one of the seven where the gate was reachable in principle and the file still has \
nothing to run. The row asks librarian read now: every token of the file consumed by a \
reader that understood it, every declaration parsed AND LOWERED, and nothing required \
of the whole. NOTHING WAS LOOSENED TO DO IT - both program gates stand untouched in \
compile, emit still goes through them, and the artifact question is G-65. AND THE \
SPLIT CLOSED NOTHING: the refusal on the day it went in is the refusal from the day \
before, because this file never reached the entry-point gate to begin with. It still \
stops on: expected print, found import.",
        probe: "librarian read swift over a median-sized .swift from the reference corpus: every token \
consumed by a reader that understood it and every declaration lowered. NOT emit, which \
requires a program of a file that declares only types - see G-65",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-03",
        section: "the front ends",
        says: "the Go front end reaches its PARSER on a real file as of 2026-12-06, AND THE ROW CAN \
BE ASKED AT LAST. It said for three days that it could not be - there was no real Go \
tree in the corpus, which was G-08 - and G-08 closed the same day: the Go teams own \
source under toolchains/go/src is 8,088 files, read where it already sits. The median \
one, cmd/go/internal/modfetch/codehost/shell.go, now stops on: func usage declares no \
result, and found {. A function that hands nothing back is the commonest shape in real \
Go and this subset has no form for it, which is what the row is now about rather than \
:=. MEASURED AGAIN ON 2026-12-07 AGAINST A CRITERION A RIGHT ANSWER CAN SATISFY, which \
this one was not. The probe ran emit and required an exit of 0, and an exit of 0 from \
emit means a RUNNABLE ARTIFACT - which needs a program: an entry point, with at least \
one statement in it. shell.go is the one of the seven median files that HAS a func \
main, so the artifact gate was not what stood in its way - the Go runtime is, which \
src/go.rs says in its own words at the top: a moduledata, goroutine stacks and an ABI \
a C-linked object does not provide. The row is split with the other six all the same, \
because the question it asks in its own sentence is whether the file is READ. The row \
asks librarian read now: every token of the file consumed by a reader that understood \
it, every declaration parsed AND LOWERED, and nothing required of the whole. NOTHING \
WAS LOOSENED TO DO IT - both program gates stand untouched in compile, emit still goes \
through them, and the artifact question is G-65. AND THE SPLIT CLOSED NOTHING: the \
refusal on the day it went in is the refusal from the day before, because this file \
never reached the entry-point gate to begin with. AND THIS ROWS FILE MOVED THE SAME \
DAY, which is worth the line because the refusal moved with it. testdata went on the \
list of directories the candidate walk leaves out, beside test and doc, the first time \
the new rows probe ran: the median Go file carrying a func main( was a six-line \
deadcode fixture written to be fed to a linker test, and a figure taken off one of \
those is a claim about reading real code measured on something nobody wrote to be \
read. Taking 1,493 of 8,088 files out moved the median from \
cmd/go/internal/modfetch/codehost/shell.go to \
crypto/internal/fips140/nistec/fiat/p256.go, 3,711 bytes, which stops on: func wants a \
name, found ( - a METHOD, func (e *P256Element) Add, which is the commonest \
declaration in real Go and a shape this subset has no form for at all. The shell.go \
refusal this row used to carry is now G-65s Go answer, over cmd/test2json/main.go.",
        probe: "librarian read go over a median-sized .go from the reference corpus: every token \
consumed by a reader that understood it and every declaration lowered. The artifact \
this file could in principle produce is G-65, where the Go runtime is what is in the \
way",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-04",
        section: "the front ends",
        says: "the Java front end reaches its PARSER on a real file as of 2026-12-06, AND THE ROW CAN \
BE ASKED AT LAST - the corpus blocker it cited, G-08, closed the same day, and the \
tree it is asked over is the Android Open Source Projects own Dialer, 1,168 files. The \
median one, VoicemailQueryHandler.java, now stops on: markAllNewVoicemailsAsOlds \
parameter wants a name, found @. So the annotation reader this row went in for is \
reached on a real file and the refusal has moved one level up: an annotation ON A \
PARAMETER, which is a position the subset does not read at all, rather than on the \
type or the method where it does. MEASURED AGAIN ON 2026-12-07 AGAINST A CRITERION A \
RIGHT ANSWER CAN SATISFY, which this one was not. The probe ran emit and required an \
exit of 0, and an exit of 0 from emit means a RUNNABLE ARTIFACT - which needs a \
program: an entry point, with at least one statement in it. VoicemailQueryHandler.java \
is a class of callbacks - it extends AsyncQueryHandler, declares a constructor and \
four methods and no main - so the gate demanded a program of a file that is not one. \
The row asks librarian read now: every token of the file consumed by a reader that \
understood it, every declaration parsed AND LOWERED, and nothing required of the \
whole. NOTHING WAS LOOSENED TO DO IT - both program gates stand untouched in compile, \
emit still goes through them, and the artifact question is G-65. AND THE SPLIT CLOSED \
NOTHING: the refusal on the day it went in is the refusal from the day before, because \
this file never reached the entry-point gate to begin with. It still stops on: \
markAllNewVoicemailsAsOlds parameter wants a name, found @, which is an annotation ON \
A PARAMETER.",
        probe: "librarian read java over a median-sized .java from the reference corpus: every token \
consumed by a reader that understood it and every member lowered. NOT emit, which \
requires a static void main this class does not declare - see G-65",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-05",
        section: "the front ends",
        says: "the Kotlin front end reaches its PARSER on a real file as of 2026-12-06, AND THE ROW \
CAN BE ASKED AT LAST. It said there was no real Kotlin tree anywhere on this disk, \
which was true and was G-08: a toolchain ships its standard library COMPILED, so every \
search found .class and .jar files and no source. The sources artefact of the \
installed compiler was fetched - kotlin-stdlib 2.2.21, 374 .kt files, 713 KiB, the \
version matched to the toolchain rather than the newest - and the median file, \
Charsets.kt, now stops on: Charset is not a type this reads. Same shape as the Rust \
row: the annotation reader works and a user-defined type name does not. MEASURED AGAIN \
ON 2026-12-07 AGAINST A CRITERION A RIGHT ANSWER CAN SATISFY, which this one was not. \
The probe ran emit and required an exit of 0, and an exit of 0 from emit means a \
RUNNABLE ARTIFACT - which needs a program: an entry point, with at least one statement \
in it. Charsets.kt is an object of @JvmField constants with custom getters, and the \
Kotlin standard library has no fun main anywhere in it: a standard library is the \
thing a program is written against. The row asks librarian read now: every token of \
the file consumed by a reader that understood it, every declaration parsed AND \
LOWERED, and nothing required of the whole. NOTHING WAS LOOSENED TO DO IT - both \
program gates stand untouched in compile, emit still goes through them, and the \
artifact question is G-65. AND THE SPLIT CLOSED NOTHING: the refusal on the day it \
went in is the refusal from the day before, because this file never reached the \
entry-point gate to begin with. It still stops on: Charset is not a type this reads.",
        probe: "librarian read kotlin over a median-sized .kt from the reference corpus: every token \
consumed by a reader that understood it and every top-level declaration lowered. NOT \
emit, which requires a fun main no standard library declares - see G-65",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-06",
        section: "the front ends",
        says: "the Python front end READS EVERY BYTE OF A REAL FILE as of 2026-12-06 and stops in its \
PARSER. AnyPS5 stubgen.py, 7,246 bytes, stopped on the trailing backslash until \
2026-12-03 and then on a unicode escape inside a string literal; the dialect work the \
same day gave the shared lexer one escape reader for every language - n t r 0 a b f v \
e, x with two hex digits, u with four or in braces, U with eight, a surrogate pair \
joined into one character, and a backslash before a newline as a continuation - so the \
lexer refuses nothing in the file now. It stops on: raw of def strip_nid_token has no \
: int, : float or : str. Python makes an annotation OPTIONAL and this subset requires \
one, so what the row needs is inference rather than a reader. MEASURED AGAIN ON \
2026-12-07 AGAINST A CRITERION A RIGHT ANSWER CAN SATISFY, which this one was not. The \
probe ran emit and required an exit of 0, and an exit of 0 from emit means a RUNNABLE \
ARTIFACT - which needs a program: an entry point, with at least one statement in it. \
stubgen.py is the ONE median file of the seven that is a program by its own languages \
rule - nine defs, a main and if __name__ at the foot of it - so this row was the only \
one the old criterion could ever have closed. It is split with the other six because \
the question has to be the same question for all seven or the seven answers cannot be \
read against each other. The row asks librarian read now: every token of the file \
consumed by a reader that understood it, every declaration parsed AND LOWERED, and \
nothing required of the whole. NOTHING WAS LOOSENED TO DO IT - both program gates \
stand untouched in compile, emit still goes through them, and the artifact question is \
G-65. AND THE SPLIT CLOSED NOTHING: the refusal on the day it went in is the refusal \
from the day before, because this file never reached the entry-point gate to begin \
with. It still stops on: raw of def strip_nid_token has no : int, : float or : str.",
        probe: "librarian read python over a median-sized .py from the reference corpus: every token \
consumed by a reader that understood it and every def lowered. The artifact this file \
could produce is G-65, which asks for it by name",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-07",
        section: "the front ends",
        says: "the ArkTS front end reaches its PARSER on a real file as of 2026-12-06, AND THE ROW \
CAN BE ASKED - the corpus blocker it cited, G-08, closed the same day. What it is \
asked over is still weaker than the other nine and the row says so rather than \
counting it as equal: Huaweis SDK under toolchains/arkts is 128 .d.ets files and they \
are DECLARATIONS, a real grammar written by somebody else with no code in it. The \
median one, ohos.arkui.advanced.ExceptionPrompt.d.ets, stops on: expected print, found \
export. So the row has two halves now - a parser that reads no declaration form, and a \
corpus that holds nothing else - and the second half needs an ArkTS SOURCE tree, which \
is a decision about this disk and not a change to this compiler. MEASURED AGAIN ON \
2026-12-07 AGAINST A CRITERION A RIGHT ANSWER CAN SATISFY, which this one was not. The \
probe ran emit and required an exit of 0, and an exit of 0 from emit means a RUNNABLE \
ARTIFACT - which needs a program: an entry point, with at least one statement in it. \
ExceptionPrompt.d.ets is DECLARATIONS AND NOTHING ELSE - export declare enum, an \
interface of optional members, a @Component struct whose build() has no body - so the \
old criterion asked a file with no code in it for something that runs. That is the \
sharpest case of the defect and it is this rows second half, which has always said the \
ArkTS corpus holds no source tree. The row asks librarian read now: every token of the \
file consumed by a reader that understood it, every declaration parsed AND LOWERED, \
and nothing required of the whole. NOTHING WAS LOOSENED TO DO IT - both program gates \
stand untouched in compile, emit still goes through them, and the artifact question is \
G-65. AND THE SPLIT CLOSED NOTHING: the refusal on the day it went in is the refusal \
from the day before, because this file never reached the entry-point gate to begin \
with. It still stops on: expected print, found export.",
        probe: "librarian read arkts over a median-sized .ets from the reference corpus: every token \
consumed by a reader that understood it and every declaration lowered. NOT emit, which \
requires code a .d.ets file does not contain - see G-65",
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
        says: "CLOSED 2026-12-06. All ten languages have a real tree written by somebody else, up \
from five that morning and nine an hour before the close. The last one was Kotlin and \
it was the only one that had to be FETCHED: every search of this disk found it \
compiled, because a toolchain ships its standard library built rather than as source. \
The sources artefact of the compiler already installed here answered it - \
kotlin-stdlib 2.2.21, 374 .kt files, 2,902-byte median, 713 KiB, one download, the \
version matched to the toolchain rather than the newest thing published. The three \
before it were answered by trees ALREADY ON THIS DISK and what made that possible is \
what the corpus is: a list of roots read where they sit, not a directory files are \
copied into. The ArkTS root is declarations only and the register says so, in G-07, \
rather than counting it as equal",
        probe: "a median-sized real file is looked for per language, in the corpus first and \
then in the roots `outside_roots` names - and the probe prints WHERE each one outside the \
corpus came from, because a root that moved or a tree that turns out to be ours would \
otherwise close this row quietly",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-09",
        section: "the front ends",
        says: "CLOSED, measured 2026-12-06: ALL SEVEN read their own language's everyday sigil \
and run for `librarian 7`, where on 2026-11-29 none of them did. Rust's `#[allow(...)]`, Java's \
`@SuppressWarnings`, Go's `:=`, Kotlin's `: Int`, ArkTS's `: number` and Python's trailing \
backslash closed on 2026-12-03, and C's `#define`, C++'s `[[maybe_unused]]` and C#'s \
`[System.Obsolete]` already had. SWIFT WAS NEVER A CHARACTER. `@` lexes the moment the subset's \
punctuation carries it; what the row needed was something for the attribute to SIT ON - \
`@discardableResult` in front of a `func` - so it waited on G-10 and the two closed together. \
THE ONE ATTRIBUTE THAT IS READ IS READ BECAUSE READING IT AS NOTHING IS TRUE: it changes a \
diagnostic and this compiler emits none (G-37). Every other `@` is refused by name, which is the \
same line Rust's attributes and Java's retention already draw",
        probe: "one program per language whose only novelty is that sigil, run for its answer",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-10",
        section: "the front ends",
        says: "CLOSED, measured 2026-12-06: ALL SEVEN declare a second function, call it from \
the entry point, and compile, link or load and RUN for `librarian 7`. Four machines and two \
intermediate forms: rust, swift and go through the register form to x64 assembly and a real \
linker; java and kotlin through the stack form to a class file the JVM's verifier accepts; python \
to CPython 3.12 bytecode; arkts to Ark bytecode the real runtime executes. WHAT THE FORM GREW IS \
FOUR OPERATIONS AND NOT ONE. Two calls, because a callee of this unit can be CHECKED - the name \
exists, the arity matches - where an external one is the linker's business; and two returns, \
because what `main` hands the operating system keeps eight bits and what a caller reads is a \
whole value, so one operation would make a function returning 256 hand its caller a zero. FOUR \
DEFECTS CAME OUT OF WRITING IT, every one of them a wrong program rather than a refusal. All \
three register-form front ends had hardcoded v0 for a `printf` format string, and a function's \
first parameter IS v0 - so a one-parameter function would have overwritten the format with its \
argument. Signatures have to be collected in a pre-pass over TOKENS, because none of these \
languages constrains declaration order and every probe declares the helper above `main`. Swift's \
argument labels are part of the signature - `seven(n: 3)` and not `seven(3)` - so a positional \
reader would have accepted a program `swiftc` refuses. And an Ark method's arguments live ABOVE \
its frame, so the frame cannot be measured by what the body touched when a parameter's register \
is placed against that measurement: `twice(3)` printed NaN until the argument registers stopped \
counting, and the Ark opcodes it needed were found by sweeping all 256 single-byte values past \
`ark_disasm` - `definefunc` being one of the thirty-seven the disassembler ABORTS on, which is \
what identified it. WHAT IS STILL ABSENT IS NAMED: no class, struct or enum, no imports or \
modules, no visibility (read and ignored where the language requires it); a non-entry JVM method \
that READS standard input is refused by name, because the one Scanner lives in `main`'s frame and \
a second would find the buffer empty; Swift's implicit single-expression return and Kotlin's \
`= expr` body are refused by name rather than read; Python's `->` is optional as it is in Python, \
so an unannotated `def` cannot be called above itself; and ArkTS's `number` is read as this \
form's double, which is what the word means on a machine with one numeric type. The row used to \
carry a second clause - no local initialised from a literal either - and THAT HALF CLOSED WITH \
G-61 on 2026-12-02",
        probe: "one program per language with a second function of its own, called from main",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-11",
        section: "the front ends",
        says: "CLOSED, measured 2026-12-06: ALL SEVEN bind an array of two numbers, index it by a constant, and compile, link or load and RUN for `librarian 7`. BOTH INTERMEDIATE FORMS GREW THREE OPERATIONS, and they are not the same three. In the register form the storage IS a run of frame slots and the array's value is its ADDRESS: `Array { dst, base, len }` takes the address of the run, `Index` and `SetIndex` reach element k at -8*k from it. In the stack form the array is a NAMED LOCAL: `NewArray { len }`, then `IndexOf { name, at }` and `SetIndexOf { name, at }`, because an element is a value on the stack and the array it goes into has to be named rather than held. THE INDEX IS A CONSTANT, WHICH IS THE NARROWING THIS ROW LEAVES. A computed index needs a bounds check, and a bounds check needs something to raise: the register form has no panic, the Ark form has no `undefined` worth emitting, so `Func::check` keeps the length of every run and PROVES each index instead - an index past the end is a refusal where it is written, which is stricter than ArkTS (it hands back `undefined`) and the same answer Rust, Go and the two JVM languages give for a literal whose length they know. SEVEN LANGUAGES AND FIVE DIFFERENT LITERALS, which is most of what the front-end work was: Rust `[3, 4]`, Swift `[3, 4]`, Go `[]int{3, 4}` (brackets for the TYPE and braces for the elements, the only one where those are two pairs), Java `int[] xs = {3, 4}`, Kotlin `intArrayOf(3, 4)` (a CALL - the one language here where making an array and reading one share no syntax), Python `[3, 4]`, ArkTS `[3, 4]`. The lexers of swift, go, kotlin and arkts had never read `[` at all, which is what the row measured as closed four times over before any of this. WHAT IS STILL ABSENT IS NAMED: an array of numbers and no other element type, so no array of strings and no nesting; a fixed length, so no `len`, `length`, `size`, `count` or `push`; no slice, no iteration over one, no printing a whole array, and no `new int[n]` or `IntArray(n)` - a length decided at run time is a different form. A whole array handed to anything is refused BY NAME in each language's own words rather than read as its address. AND THE ROW'S OTHER TWO WORDS ARE NOT ANSWERED HERE. This sentence also said `no structs or generics`, and neither is an array: a struct is a layout with named fields of different types and a generic is a type with a parameter, and this form has one element type and no type parameters at all. NEITHER IS LEFT WITHOUT A QUESTION. A struct in the small front ends is what G-46 asks for - an Ark record with one field, where the refusal is now a class declaration - and both are what G-01 asks for on a real Rust tree, where `geometry.rs` stops on `Rect` not being a type this reads and on `>` as the generic bracket. So the array is measured here and those two rows carry the rest, red, where a run will see them",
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
        says: "the C++ front end READS AN UNNAMED TEMPLATE PARAMETER as of 2026-12-06 and \
libstdc++ still stops, THREE FILES DEEPER. `<string>`, `<vector>`, `<map>`, `<memory>` and \
`<algorithm>` all used to stop on the first declaration they reach - \
`bits/memoryfwd.h:64:20: expected a name, found >`, which is `template<typename>`: legal, \
what the library writes constantly, and a name the parser demanded. THREE FIXES, each one \
the next thing in the way. The unnamed parameter, whose name is EMPTY rather than \
invented - substitution is by name, so an empty one can never match anything on the page, \
where `__T0` would put a name in scope a header could also write. Then \
`template<> class allocator<void>;` at memoryfwd.h:67, a specialisation DECLARED with no \
body, which was reported as a specialisation of a FUNCTION because the parser wanted a \
`{` before it would believe a class was there. Then `typedef basic_string<char> string;` \
at stringfwd.h:77, which failed as \"a typedef needs a name\" about a line that has one: a \
forward-declared class TEMPLATE was never registered as a template, so its `<` read as a \
less-than and ate the name. WHAT STOPS IT NOW IS `bits/postypes.h:113`, \
`operator streamoff() const`, and that one is refused ON PURPOSE rather than missing: a \
conversion read and dropped changes which overload wins, everywhere and silently. Taking \
it honestly means recording the member and refusing where a conversion would be CHOSEN, \
which is the pattern this parser already uses for a partial specialisation and for an \
alias template. tinyxml2.cpp - 3,029 lines of somebody else's C++ - still compiles to \
assembly throughout, which is the half of this row that was already passing. AND THE ROW \
IS NOT CLOSABLE BY A CHAIN OF SMALL FIXES, worth saying plainly now that three of them \
moved it three files: those five headers are the core of libstdc++ as GCC 13 ships it, \
which is SFINAE, variadic templates, constexpr, noexcept specifications and concepts. \
What closes it is a C++ front end that implements those, not the next named production",
        probe: "`cxx -S` over a median-sized real .cpp from the corpus AND over a file including \
the five standard headers real C++ reaches for, both with the C++ include path. -S AND NOT \
-fsyntax-only, which is the lesson G-12 paid for and this row was still getting wrong until \
2026-11-29: it would have closed on the day libstdc++ PARSED",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-14",
        section: "the three real compilers",
        says: "CLOSED, measured 2026-12-04: both forms C# writes an event in are read. Was: \
`expected a name, found keyword \"event\"` 37 lines into a real file. What it took: NO NEW \
MEMBER SHAPE, because neither form of an event is a new kind of thing. `event Action Done;` is \
a FIELD of the delegate type - not an approximation of one, but what the C# compiler itself \
generates as the backing field - so it returns a field and `event Action A, B;` falls through \
to the same flattening `int a, b;` uses. `event Action Done { add { .. } remove { .. } }` is a \
PAIR OF METHODS, `add_Done` and `remove_Done`, each taking one parameter of the delegate type \
called `value` - those are the names the runtime looks for and `value` is the name the accessor \
body refers to, so lowering it this way is what makes the body mean what it says. `event` is \
read between the modifiers and the type rather than in `modifiers`, because it changes what \
the declaration IS and not how it is reached. STILL OPEN inside the row: the field form gets \
no `add_`/`remove_` pair synthesised round it, so a subscriber outside the declaring class has \
no method to call; inside it the field is an ordinary delegate field. AND THE REAL FILE THIS \
ROW WAS MEASURED ON NOW READS WHOLE: aether-protocol`s CallControlsTests.cs, 142 lines, parses \
to 2 types, 24 methods and 12 fields, and the one thing it refuses is `CancellationToken is not \
a type this compiler knows` - which is G-11`s row and not this one",
        probe: "`cs --parse-only` over BOTH forms - a field event, an event with add and \
remove accessors, and two events in one declaration",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-15",
        section: "the three real compilers",
        says: "CLOSED, measured 2026-12-04: `emit c` over a file whose first line is \
`#include <stdio.h>` compiles and runs, printing `librarian 7`, against the eight include-path \
entries this host has. THE FIX IS FORWARDING AND NOT DISCOVERY, and that was the decision: \
`emit` collects `-isystem`, `-include`, `-I` and `-D` off its own command line and hands them \
to the driver it already drives. Having `emit` go looking for /usr/include itself would have \
been fewer characters and is against this tree's own rule - a toolchain path that changes the \
result is a DECLARED FACT on the command line, never ambient state, which is `crate::identity`'s \
whole argument and the reason `src/cc/sysinclude.sh` exists as a separate thing that asks the \
real compiler. A compiler that finds its own headers cannot say what it read",
        probe: "`emit c` over a program that includes <stdio.h> and calls printf, given this \
host's real include path",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §3 the code we emit
    Gap {
        id: "G-16",
        section: "the code the compiler generates",
        says: "CLOSED, and on 2026-12-06 it closed for the second time BY FIXING A DEFECT RATHER THAN \
BY MOVING THE QUESTION, which is the part worth keeping. -O2 emits 25 lines where no \
flag emits 26, and all 450 of src/cc/check.sh compile, RUN and agree with the control \
at both levels, with the libuv sweep reading 62 asked and 0 failed at both too. The \
pass is a peephole over the emitted text, six rules, each of which only ever shortens. \
The sixth was a value stored into a frame slot and read straight back, and written as \
stated it is WRONG for a volatile local, where the reload is the whole meaning of the \
qualifier - so asking which functions held one found that src/cc/parse.rs had been \
DISCARDING volatile entirely for as long as its dropped-qualifier list existed. The \
word reached no part of the back end, so promote had been keeping volatile locals in \
registers with or without -O. It is a field on a local now, it keeps such a local in \
its frame slot and off both the promoter and the vectoriser, and the peephole is \
handed the names of the functions to leave alone",
        probe: "`cc -S` and `cc -S -O2` over the same unit, compared byte for byte - and the shorter one has to be `-O2`, because `-O2 changed the output` closed this row on any difference at all, a worse one included. `OPT=-O2 bash src/cc/check.sh` and `OPT=-O2 bash src/cc/sweep.sh` are the other half: 423 of 423 and 62 asked, 0 failed, at both levels",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-17",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-06, AND ITS CRITERION CHANGED THAT EVENING - the row now \
asks to be NO WORSE THAN THE CONTROL on the same function rather than to name the frame \
not once, and the change is recorded here because it un-asks part of what closed it. \
`cc::x86::promote` gives a local one of the five callee-saved registers for the whole \
function. Until that evening this row demanded ZERO frame references for \
`int f(int a, int b) { return a * b + a; }`, and G-34 then taught `promote` to count a \
local's uses before spending a register - which put this function back to five. Measured \
on this host, all three programs for it: promoting both locals is 0 frame references and \
12 instructions; as it stands it is 5 and 10; gcc 13.3 at -O0 is 5 and 12. SO THE OLD \
QUESTION ASKED FOR A PROGRAM TWO INSTRUCTIONS LONGER THAN THE ONE WE EMIT, and for a \
shape the control does not produce either: x86 operates on memory, and a slot named as an \
operand is the machine being used rather than traffic to remove. An absolute number is \
somebody's opinion and can be satisfied by a worse program, which is what happened; a \
comparison against `cc` on both counts cannot be. G-16 lost its line-count criterion to \
the vectoriser the same day and that is the precedent this follows. The probe now reports \
5 frame references against the control 5 and 10 instructions against 12. The 423 cases of `check.sh` compile and RUN against the real compiler and all 423 \
agree. IT PROMOTES RATHER THAN COLOURS: no interference graph and no liveness, because a \
callee-saved register held for a whole function needs neither - the ABI promises it survives \
every call. What makes that sound is one local rule. Every access to a local goes through \
`addr`, which produces an ADDRESS, and a register has none; there are exactly three parents \
that consume a local without needing one - `Load(Local)`, the left of `Assign(Local, _)` and \
the place of `PostIncDec(Local, _)` - so a local is promotable when every one of its nodes has \
one of those three, and `addr` RETURNS AN ERROR if it is ever handed a promoted local, which is \
the backstop that stops the analysis and the emitter drifting apart in silence. Refused \
wholesale: a function holding inline assembly, because a clobber list can name `r12`; one \
holding a `try` or a `throw`, because a landing pad is entered from the unwinder. FIVE DEFECTS, \
and four of them were found by RUNNING programs rather than by reading bytes: a stack-passed \
parameter is at the CFA distance plus its index and not a constant 16, which fifteen cases \
caught by reading the word next to the one they wanted; %rbp has to stay 16-byte ALIGNED, so an \
odd number of saves is padded BEFORE them and not by eight more bytes of frame - `va_mixed` \
segfaulted in `movaps`; that pad has to come OFF again, or `ret` takes it for the return \
address, which is 120 of the 423 cases; and the frame information this compiler describes was \
never written by our own assembler at all - see G-40, where that is recorded, because it is an \
assembler defect and not this row's. WHAT IS STILL TRUE: the EXPRESSION stack is unchanged. \
Intermediate values still go through `push %rax` and `pop %rdi`, which is G-34's line count \
and G-35's speed, and this row moved both without closing either - 19,798 lines of assembly \
for libuv's fs.c became 19,036, and bench1 went from 2.2x the control's -O2 to 1.8x on a quiet machine",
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
was at version 49 when this row closed, where the old inference verifier works a loop's \
frames out by iterating rather than wanting a StackMapTable at every branch target; since \
G-45 closed on 2026-12-05 it is version 52 and the frame at the top of the round is written \
and CHECKED, so this row's loop is now verified rather than inferred. G-61 \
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
        says: "CLOSED, measured 2026-12-05: all ten languages add two halves of seven as \
doubles, and all ten were RUN. `Kind::Float` joined `Int` and `Str` in the stack form and \
`RegOp::Float`, `AddF`, `SubF`, `MulF`, `DivF`, `IntToFloat` and `FloatToInt` joined the \
register one, and the three bytecode machines plus the x86-64 encoder each write their own \
spelling of them. THE ARITHMETIC WAS THE EASY HALF. What took the work is that THE TEN \
DISAGREE ABOUT FLOATING POINT MORE THAN ABOUT ANYTHING ELSE IN THIS REGISTER, and a front end \
that followed one language's rule would compile the other nine's programs to wrong answers that \
all look like answers: Java widens an `int` in an expression AND in a declaration, Kotlin \
widens in an expression and REFUSES to in a declaration and has no cast syntax at all - only \
`.toInt()` and `.toDouble()`; Python's `/` is TRUE division and returns a float for two ints, \
where Java's and Go's floor; Rust, Swift and Go promote NOTHING, so `d + 3` does not compile in \
any of the three and Swift will not even widen the way Java does; ArkTS has ONE number type and \
it is a double, so `let a: number = 3.5` is correct there and this reader refused it in its own \
words until today. FOUR WRONG ANSWERS FOUND BY RUNNING: a `Double` in a StackMapTable frame is \
ONE verification_type_info entry and TWO local slots, so a frame that counted entries put every \
later local in the wrong place and the verifier threw; CPython's marshal `TYPE_FLOAT` is a \
DECIMAL STRING and `TYPE_BINARY_FLOAT` the eight bytes, so the obvious tag wrote a .pyc that \
imported and held a different number; `cvtsd2si` ROUNDS and `cvttsd2siq` truncates, which is \
the difference between 3 and 4 for 3.9 and the only correct one for every language here; and \
Ark's `fldai` is 0x63 - `ldai` is 0x62 and the disassembler's mnemonic table puts them adjacent \
- which was a justified guess until the real VM ran the program and printed the right number. \
WHAT IS STILL MISSING: printing a double from a NATIVE binary, which is refused by name in the \
Rust, Swift and Go front ends. All three format a double by SHORTEST ROUND TRIP - the fewest \
digits that read back as the same bits - and no printf conversion does that: `%g` rounds to six \
significant digits and `%.17g` pads 7.0 out to `7.0000000000000000`. The JVM, CPython and Ark \
front ends print the double itself because each of those runtimes carries that algorithm; a \
native binary would need it compiled in, and `RegOp::Call` would need the SSE half of the \
System V convention as well - it passes every argument in a general-purpose register and zeroes \
`%al`. Also missing: a `scanf` read into a double, since the register form carries a read for an \
integer and a read for a word and no third one; `%` on doubles, which is `fmod` and a call; and \
the single-precision `float` of every one of the ten - this is `double` only",
        probe: "one program per language that adds two halves of seven as doubles and converts \
the sum back to an integer to print it, each written in its own language - `as i32`, `Int(...)`, \
`int(...)`, `(int)`, `.toInt()`, `int()` - run for its answer, with the plain program of that \
language compiled too so a refusal can be told from the language failing underneath",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-20",
        section: "the code the compiler generates",
        says: "CLOSED on two machines of three, measured 2026-12-04: a branch past the short \
jump now encodes on the JVM and on CPython, and both were RUN. The JVM has `goto_w` and no wide \
conditional at all - there is no `ifeq_w` and never was - so a far `ifeq` becomes `ifne +8; \
goto_w far`, the test inverted and the wide jump stepped over. CPython has `EXTENDED_ARG`, and \
three of them in front of a jump give it a four-byte argument; `EXTENDED_ARG 0` means nothing, \
which is what makes a fixed reservation legal. Both encoders try the narrow form first and \
write the body again in the wide one only when a real offset did not fit, because a per-branch \
choice changes instruction SIZES and so moves every offset after it - the relaxation problem an \
assembler iterates to a fixed point on. Two passes and no fixed point is the trade. STILL OPEN \
ON ARK, AND IT IS THE MACHINE RATHER THAN THE ENCODER: all 256 single-byte opcodes were swept \
against `ark_disasm` and none reads as a five-byte `jmp`, and that disassembler's own mnemonic \
table carries `jmp`, `jeqz` and `jnez` with no width-suffixed form beside them - so the jumps \
are imm8 and imm16 only and +-32 KiB is the machine's limit. The route is a trampoline chain, \
not a wider opcode, and there is no `es2abc` on this machine to produce the control a guessed \
opcode would have to be checked against. AND A SECOND LIMIT THIS ROW NEVER NAMED: in a long \
program Ark runs out of INLINE-CACHE SLOTS first - one byte, 256 sites - which is a separate \
wide form and a separate row's worth of work",
        probe: "a branch with an arm past each machine's own limit: run for its answer on the \
JVM and on CPython, and refused by name on Ark",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-21",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-05: something raises and something catches it, on all \
three virtual machines. A Java and a Kotlin program divide by zero inside a `try` and catch \
`ArithmeticException`, a Python one catches `ZeroDivisionError`, an ArkTS one throws \
`new Error(\"x\")` and catches it - and all four RUN, on a real JVM, on CPython 3.12 and on the \
Ark virtual machine, each printing `librarian 7` out of its handler. THE FORM CARRIES A \
STRUCTURED `Op::Try` AND AN `Op::Throw`, which is the same decision `Op::If` and `Op::While` \
record and for a sharper reason: all three machines express a handler as a RANGE beside the \
code - the JVM's `exception_table`, CPython's `co_exceptiontable`, Ark's try blocks in the code \
item - and a range is two offsets only the encoder knows. NONE OF THE THREE HAS AN INSTRUCTION \
THAT OPENS A TRY, which is the fact that shapes the whole row: CPython's `SETUP_FINALLY` was \
removed in 3.11, so on every one of the three a `try` with no table entry is a handler that can \
never be entered, and a front end that parsed `try` and dropped it would compile, run and print \
the wrong answer. WHAT IS CAUGHT IS A KIND AND NOT A CLASS NAME, because the three machines \
share no exception hierarchy: a division by zero is `java.lang.ArithmeticException` on the JVM, \
`ZeroDivisionError` in CPython, and NOTHING AT ALL on Ark, which runs JavaScript's arithmetic \
where `7 / 0` is `Infinity` - so `crate::arkbc` refuses that kind by name rather than writing a \
handler the runtime can never reach, and the ArkTS program is the one that throws. The second \
kind is the catch-all, which all three have. `catch (Exception e)` IS ACCEPTED IN PYTHON AND \
REFUSED ON THE JVM, and both answers are right: Python's `Exception` sits above everything an \
ordinary program raises, Java's is a SIBLING of `Error`, so writing it as the catch-all there \
would produce a class handling strictly more than the Java source does. A form carrying the \
class name would have had one encoder wrong whichever way it was written. THE CONTROL IS WHAT \
THE ROW TURNS ON: the same bodies with the handler taken off have to FAIL, and they do. Without \
that, a compiler whose `/` quietly did not fault would compute 7, print it, and pass every \
question about a handler without entering one. FOUR THINGS FOUND BY RUNNING. Ark's \
`newobjrange` is 0x08 and the first attempt used 0x09 - THE PROGRAM PRINTED THE RIGHT ANSWER, \
because 0x09 is `newlexenv` and takes one operand, so the count and the register were eaten as \
`ldtrue` and `ldnull` and what the body threw was `null`, which a `catch (e)` catches; \
`ark_disasm` read the bytes back and a sweep of all 256 single-byte opcodes found the one that \
reads as `newobjrange 0x1, 0x2, v1`. A JVM REFUSED A METHOD ENDING IN `throw` with `Expecting a \
stack map frame`, because the encoder owed the container a `return` for a method that falls off \
its end and nothing falls into an instruction after an unconditional raise - javac leaves it \
out and so does this. The frame at a handler has EXACTLY ONE entry on its stack, the exception, \
because the machine clears the operand stack before entering - which is also why a `try` is \
refused where the stack is not empty, so no `try` inside an expression. And CPython's exception \
table varint is six-bit chunks, most significant first, with 0x40 on every byte but the last \
and 0x80 on an entry's first byte only - settled against a control with FORTY statements in it, \
because every value in a short program's table fits in one chunk and a one-chunk encoding \
cannot tell that scheme from four others. WHAT IS STILL MISSING: the exception OBJECT is \
dropped rather than bound, so `catch (e)` parses in all four front ends and the name goes \
nowhere - this form has three kinds and none of them is a reference, and a local holding an \
exception would be typed as a number on the JVM, where storing a reference into an integer slot \
is a class the verifier refuses to load; `finally` is refused by name in all four, because it \
runs on the path that raised AND the path that did not, which is a third list of operations; a \
second `catch` clause is refused, being a second table entry tried in order; Kotlin's `try` as \
an EXPRESSION is refused, its value being the last expression of whichever block ran, which is \
a third stack rule; and `except ... as e` is refused for the same reason the binding is dropped. \
THE NATIVE SIDE ALREADY UNWINDS and this row never covered it: our C++ compiles \
`try`/`throw`/`catch` into real Itanium ABI exception handling - `.cfi_personality`, \
`__cxa_throw`, a `.gcc_except_table` with a call-site table and landing pads - and a thrown \
`int` caught in `main` prints the right answer. C# has had `try`, `catch` and `finally` in its \
own binder throughout. So the row was about the stack form and its four languages",
        probe: "a program per virtual-machine language that raises inside a try and catches it, \
RUN on its own runtime - and the same body with the handler taken off, which has to fail - with \
each container's own reader asked whether the table is there: javap for the exception table and \
the handler's frame, CPython's own dis for co_exceptiontable, ark_disasm for the try block and \
the newobjrange that builds the Error",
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
        says: "CLOSED, measured 2026-12-05: there was never a defect here, and the row was \
open on a grep. A four-build control on one unit including a one-line `static inline` header \
- cold, unchanged, body changed, unchanged again - gives `build-c --per-unit`'s own per-unit \
verdict as compiled, recognised, COMPILED, recognised. The surface moves with the body \
(`PUB helper static int() {c1341af4...}` becomes `{e9ef51c0...}`, because `publish::render_row` \
carries a digest of the body) and the catalogue lookup follows it. What reported otherwise was \
the probe: it grepped the build's output for `RECOGNISED`, which is a COLUMN HEADER in the \
policy table and is printed whatever happened. A false FAIL is the same lie as a false PASS, \
and this one invented a stale-artifact bug in the one place 020's byte gate says to look. The \
probe now reads the `unit` lines and asserts all four verdicts in order",
        probe: "one unit built four times - cold, unchanged, a static inline BODY changed, 
unchanged again - and the per-unit verdict each build printed for it",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §5 the principles
    Gap {
        id: "G-24",
        section: "the gap between a compiler and a better compiler",
        says: "CLOSED, measured 2026-12-05: `build-c` derives with own-parse by default, and \
the probe reads that off a build given no `--derive` flag rather than off a help string. The \
cheap route is 7.0% to 10.4% of the compile it follows, against VERDICT-6's 74.8% bar - \
the top of that range is the 2026-12-06 re-measurement, 9.0% on a quiet machine and 10.1% and \
10.4% on busier ones. WHAT MOVED IS THE DENOMINATOR AND NOT THE DERIVATION: G-17 made the \
compile this share is measured against cheaper, and the same work is a larger share of a \
smaller whole. Deriving is parsing and not encoding, so nothing the register allocator did \
touched the derivation's own cost - the number rising is the compiler getting faster. What had \
kept it behind a flag was a missed change - a `static inline` body in a header was said not to \
be in the published key - and that is the same thing G-23 measured gone. Wiring it needed one \
more fix to be a default rather than a default in name: own-parse needs the system include \
path, so every plain `build-c` refused until the caller ran `src/cc/sysinclude.sh` by hand. \
`interface::Ours::asked_of` now puts that script's own question - `cc -E -Wp,-v -x c -` - to \
the toolchain named after `--`, resolves each answer under `LIBRARIAN_ROOT` so a Windows \
binary can use a distro compiler's reply, and PRINTS the path it got, because it is a fact in \
the key. Nothing is guessed: no answer still refuses, naming both ways out. What stays true is \
the thinner evidence - 8 commits of libuv, not 100, and 3 of 35 units keyed by the other route \
and reported `fellback`. Every build on this route says so",
        probe: "the bookkeeping `build-c` leaves after one libuv unit, against the compile it \
followed and against VERDICT-6's 74.8% bar - and the `route` line of a second build given no \
--derive flag, which is the only place the default can be read",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-25",
        section: "the gap between a compiler and a better compiler",
        says: "CLOSED, measured 2026-12-04: `librarian cost <unit>...` predicts what a unit \
will cost on this machine before it is compiled, and `--verify` compiles the rest and prints \
the error on each prediction - which is the correction principle 2 asks for, performed rather \
than promised. MEASURED, predicting two units it had not calibrated on: -4% and -7%. THE RATE \
IS MEASURED AND NOT WRITTEN DOWN, because a constant somebody typed is a guess wearing a \
number: the smallest and largest units given are compiled for real and `us = fixed + \
per_kib * kib` is solved from those two points. TWO POINTS AND NOT ONE, and that is the whole \
difference between a model and a ratio: calibrating on this tree's 521-byte calculator alone \
gives 27,980 us per kibibyte, because one point cannot tell a fixed cost from a per-byte one \
and charges the whole of the fixed cost to the bytes. PREDICTED FROM PREPROCESSED BYTES, \
because a 200-line file that includes <stdio.h> is 30,000 lines by the time the parser sees \
it. AND ONE DISCARDED COMPILE BEFORE ANYTHING IS TIMED, which is the measurement that made \
this a model: with the first timed compile also being the process's first, `fixed` came out at \
11,428 us and the two predictions were +155% and +39% out. A process's first compile pays \
one-off costs nothing after it pays, and charging those to `fixed` makes every later unit look \
dearer than it is. With the warm-up, `fixed` is 1,200 us and the errors are -4% and -7%. AND TWO THINGS FOUND \
WHEN THIS ROW'S OWN PROBE WAS AUDITED ON 2026-12-04, both of them defects in what is here \
rather than things missing from it. One: `separated=true` was printed whatever the fitted \
intercept was, and two units differing in FILE COUNT as well as size - 521 bytes over 1 file \
against 11,074 over 41 - fit a line whose intercept is -1,301 us. A compile cannot cost less \
than nothing before reading a byte, so that is not a fixed cost but the per-byte term \
absorbing forty files' worth of opening; the line is still used inside the range it was \
fitted over, and the CLAIM to have separated the two costs is not. Two: `cost a.c -isystem \
/usr/include` read the PATH as a third unit, because it does not begin with a dash, and the \
run then died with `stdio.h: no such file on the include path` - the include path had been \
handed over and then taken apart. The probe had been passing on one unit and any exit status \
of zero, which is how a row closed on a run whose own output said `separated=false`",
        probe: "the machine is measured, then the binary is asked what a unit will cost on it \
- and the command has to EXIT ZERO, not merely exist",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-26",
        section: "the gap between a compiler and a better compiler",
        says: "CLOSED, measured 2026-12-04: `librarian schedule --jobs auto` answers \
`jobs=4 physical=4 l3_kib_per_job=3072` on this machine and exits zero. The ENGINE was \
already here and had been since 040 - `crate::schedule` decides from physical cores rather \
than logical ones, because an SMT sibling shares a cache rather than adding one, and \
`cc-batch --jobs auto` has used it all along. What did not exist was a way to ASK, and a \
decision no command reports is a decision nobody can check. The first version of this \
defaulted `--units` to 1 and so answered `jobs=1` on a four-core machine: a true answer to a \
question nobody asked, dressed as the machine's capacity. Zero now means not said, and the \
plan is not clamped. AND IT REPORTS NO FOOTPRINT OF ITS OWN: the first version printed a \
per-job figure from this process's peak, which read 530,264 KiB because the process had just \
measured memory copy bandwidth - so the figure was the assessment's and not a compiler's, and \
a peak cannot be taken back. It points at `librarian cc`, which reports a compile's own",
        probe: "the binary is asked for a plan over the work it is about to do, and the \
command has to exit zero",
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
        says: "CLOSED, measured 2026-12-06: the shelf outlives the process. `--share-headers` \
with a `--rows` directory writes `headers.shelf` beside the published rows at the end of a \
batch and reads it at the start of the next one, so what one process preprocessed the next one \
does not open. A unit that is `#include <stdio.h>` opens 40 header files in the first process \
and NONE in the second: 58 ms against 5 ms, 2 entries, 2544 tokens. What keeps it honest is a \
SHA-256 of every file an entry opened, not a timestamp, checked on load: a changed header drops \
its entry and that unit is preprocessed again. `shelf::VERSION` is in the first bytes after the \
magic, so a shelf written by an older format is reported and discarded rather than misread. Two \
numbers are worth stating plainly. The floor for a file-backed shelf is 256 tokens where the \
in-memory one is 4096, because the memory an entry costs is paid only while it is written and \
read, and the re-parse it saves is the whole of the next process's work on that header - with \
the 4096 floor this unit shelved nothing at all and the row could not close. And an entry \
carries the SOURCE TEXT of every file under it, because a token's location is only meaningful \
next to the text it came from, which is why 2544 tokens are 246 KB on disk; that is the price \
of keeping diagnostics right across the boundary and it has not been measured against a format \
that stores text once per file instead of once per entry",
        probe: "the same unit compiled by two `cc-batch` processes sharing one row directory, \
counting the HEADER OPENS each one reports: the first must open some and the second none. A \
word like `reused` in the output is checked too but is not the measurement",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-29",
        section: "the gap between a compiler and a better compiler",
        says: "CLOSED, measured 2026-12-06: the loop every vectoriser is measured on emits a PACKED \
OPERATION, and the program it is in runs NINE TIMES FASTER than the same source at -O0 and \
level with the control compiler's -O2. `for (int i = 0; i < n; i++) a[i] += b[i]` over a \
million ints, 300 times: ours at -O0 takes 626 ms, ours at -O2 takes 69 ms, the control's \
-O0 771 ms and its -O2 71 ms, and all four print the same number. A 9.1x gain cannot come \
from anywhere but the packed loop executing, which is the measurement this row needed and \
that counting instructions in the output cannot give. WHAT IT IS IS A VECTOR LOOP IN FRONT \
OF THE SCALAR ONE, `crate::cc::vector` deciding and `cc::x86::vector_prologue` emitting, and \
the scalar loop is left exactly as it was: the vector block runs four or two elements at a \
time while a whole vector fits before the bound and leaves the counter where it stopped, so \
the untouched scalar loop finishes the remainder. There is no epilogue to get wrong, a trip \
count that is not a multiple of the lane count needs no special case, and every test the \
recogniser cannot satisfy jumps past the block to the program that was already correct. THE \
ALIASING QUESTION IS SETTLED AT RUN TIME BECAUSE IT CANNOT BE SETTLED ANYWHERE ELSE: `const \
int *b` promises what this function writes and says nothing about whether `b` aliases `a`, \
and four lanes at a time is the scalar answer only when no lane's store is read by a later \
lane's load. Both spans start at the same element and have the same length, so they are \
disjoint exactly when the distance between the bases is at least the span in bytes - one \
subtract, one absolute value and one unsigned compare, outside the loop. A source that is \
the SAME local as the destination needs no check, because then the spans are identical \
rather than overlapping and every lane reads only the element it writes, which is what `+=` \
does; two different LOCAL ARRAYS need no check either, because they are two different \
objects. WHAT IT COVERS: four and eight-byte elements, `+` `-` `&` `|` `^` on integers and \
`+` `-` `*` `/` on floats and doubles, a plain copy, a constant operand broadcast from \
`.rodata`, a pointer base or a local array base, a bound that is a local or a constant, and \
a counter that need not start at zero. WHAT IT REFUSES, each for a reason and not an \
oversight: one and two-byte elements, because C promotes them to `int` and truncates on the \
store and the argument about the cast chain is one I have not made; integer multiply and \
divide, which have no packed form before SSE4.1 and none at all; reductions, which \
accumulate across lanes; a variable-length array, whose local holds a pointer rather than \
the elements; and any loop with a second statement, a non-unit stride, or a counter whose \
address the function takes. TWENTY-THREE CASES IN `src/cc/check.sh` HOLD IT, all 447 of \
which pass at BOTH levels - which is the shape of this test and not an accident: the \
vectoriser fires only at -O2, so the same programmes compile scalar at -O0 and vectorised at \
-O2 and both are compared against the SAME control answer, and three of the cases hand it \
spans that overlap forwards, backwards and exactly. Twenty of the twenty-three emit a packed \
operation and three must not. THE ASSEMBLER HAD NONE OF THIS: three `movdqu` forms and \
nineteen packed operations went into `crate::asm`, and every byte of all twenty-two was \
taken from GNU as on this host rather than from a manual",
        probe: "`cc -S -O2` over the loop, open until a PACKED operation appears in it - `padd`, `addpd`, \
`movdqu` and the rest by name, and not `%xmm`, which scalar double arithmetic uses too and \
which would have gone green the day G-19 landed with nothing vectorised at all",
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
        says: "CLOSED, measured 2026-12-05: all four compile and RUN, and twenty new cases \
in `src/cc/check.sh` hold each of them to gcc 13.3's own answer - 421 of 421 pass. A BIT-FIELD \
is now read and written rather than refused, lowered in the parser into a shift and a mask over \
its storage unit and a read-modify-write of it, so codegen learned nothing new; the READ was \
the worse half and was never refused at all - it loaded the whole unit and returned whatever \
the neighbours held. Taking its ADDRESS is still refused, by name, because C forbids it. \
`_Generic` is a real primary expression, selecting on compatibility after lvalue conversion, \
evaluating nothing but the branch it picks, and refusing two matching associations. `_Alignas` \
reaches the frame slot, the `.align` directive and the record layout - a floor and never a \
ceiling - and is refused by name above 16 bytes on a local, because %rbp is 16-aligned and \
giving more would mean realigning the stack pointer. `_Complex` is ONE RECORD OF TWO PARTS, \
which is not a stand-in for the ABI but the ABI itself - the psABI classifies a complex number \
exactly as a struct of two of its part - so size, passing, returning and member access came \
free and the work was the arithmetic: every operator lowered onto the parts, with each operand \
bound first so `f() * z` calls `f` once, division emitted as the call to libgcc's `__divdc3` \
that gcc itself emits rather than the schoolbook formula that overflows, ordering refused \
because it has none, and imaginary constants (`1.0iF`, which is what `<complex.h>`'s `I` \
expands to) read in the lexer. The row's own measurement was the header it died in: \
`bits/cmathcalls.h` line 55 now reads",
        probe: "one program per construct, compiled and RUN for `librarian 7`",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-31",
        section: "the three real compilers",
        says: "CLOSED, measured 2026-12-05: all four compile and RUN, and the two that were left were the two that were real work. A LAMBDA IS A CLASS, which is not a shortcut - it is what the standard says one is: `[x](int a) { return x + a; }` means a unique type with a member `x` and an `operator()(int) const`, and every piece of that was already here, classes and const member functions and reference members that hold a pointer and read through it. So there was no closure machinery to invent; the work was to BUILD the class. Three things only lowering could do, and they are why the parser hands the syntax over whole: the closure's NAME, built from the enclosing function's mangled symbol and a counter, so two units reading one inline function agree and two different functions never collide; what `[=]` and `[&]` CAPTURE, which is whatever the body names and the enclosing function owns and needs the symbol table; and the RETURN TYPE where no `-> R` is written, which comes from binding the body once speculatively and taking the type of the first `return`, then throwing that pass away. Eleven shapes measured against g++ in one program - by value, by reference, `[=]`, `[&]`, `mutable`, a trailing return type, `void`, a nested lambda, one through a template parameter, one taken by `const F&`, and `sizeof` of the closure itself at 1 for a capture-less one and 4 for one holding an `int` - all identical. A capture-less lambda also converts to a plain function pointer, which is the commonest thing anybody does with one: it reaches a C callback. MULTIPLE INHERITANCE is implemented, vtables and all. Each base gets its own subobject in the order written; every conversion to a non-primary base adjusts the pointer and leaves a null pointer null, in the written form as well as the implicit one, which used to disagree - `B *p = &c;` was right and `B *p = (B *)&c;` was four bytes early; each polymorphic base after the first gets its own vtable group with the ABI's negative offset-to-top, and an override reached through such a base goes through a `_ZThn<d>_` thunk that moves `this` back to the top of the object. `delete` through a second base goes through the ABI's DELETING destructor slot, and it had to: the old path ran the destructor and then freed THE POINTER IT HELD, which for a second base is an address partway into the object, and glibc aborted with `free(): invalid pointer`. Two refusals are left and each names the one thing to change: a polymorphic base written after a non-polymorphic one, where the ABI reorders and this compiler lays bases out as written, and one function overriding virtual functions in two different bases, which needs two slots where a function records one. FOUND ON THE WAY, three defects that had nothing to do with either feature and were all silent. A declaration with MORE THAN ONE DECLARATOR - `int p = 10, q = 20;` - was lowered as a BLOCK, and a block is a scope, so both names died at the semicolon and a use two lines down said `p` has not been declared while the one-declarator form worked; destructors were the worse half, running at that semicolon for objects the function went on to use. A class with a virtual function over a PLAIN base was given no vtable pointer field, because the test asked whether there was a base rather than whether a base had a pointer to share - so the table's address was written over the base's first member and the first virtual call jumped through an integer. And every class whose base had tail padding was LARGER than every other compiler makes it: the ABI lets a derived class put its own members in a non-POD base's padding and gives an empty base no storage at all, and `sizeof` over fourteen shapes - POD, empty base, virtual, private member, user constructor, two bases - now matches g++ exactly, where four of them did not",
        probe: "one program per construct, compiled and RUN for `librarian 7`",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-32",
        section: "the three real compilers",
        says: "CLOSED, measured 2026-12-05: all five emit and RUN on the real .NET runtime. An INTERFACE \
CALL, and the thing in the way was not interfaces: a class's base list was parsed and \
DROPPED, so every declared type extended `System.Object` whatever it was written to extend. \
Recording it closed four things at once - the conversion `I i = new C();` needs, the \
InterfaceImpl row the runtime checks at type load, member lookup through a base chain, and \
the `virtual newslot final` an implementing method must carry or the slot stays empty. A \
FIELD OF A GENERIC CLASS, where `b.V = 7` went straight to `set_V`, found none, and reported \
a missing setter for something that never had one: a field is not a property. An ARRAY \
INITIALISER, which is legal in a declaration and nowhere else, because only the declared \
type says what the elements are - so it is read there and `var xs = { 3, 4 }` is refused by \
name. LINQ, as the extension methods it actually is: `xs.Sum()` is `Enumerable.Sum(xs)`, a \
static call with the receiver in front, so no new call shape and no new instruction - \
twenty-six methods including the `Func<T,bool>` predicate forms, measured on an array and on \
a List, with a missing `using System.Linq;` named and a SELECTOR refused by name. And ASYNC, \
where the state machine already worked and the entry point did not: `async Task Main` is not \
an entry point the CLI accepts, so a second method is generated that calls it and blocks on \
its awaiter, and the awaiter is now worked out from the awaited type rather than assumed to \
be `TaskAwaiter` - which is what `await Task.Yield()` needs, its awaiter being a nested \
struct. FOUR WRONG ANSWERS fell out on the way, every one of them compiling and running \
before: `int p = 3, q = 4;` declared NEITHER name, because a declaration with several \
declarators was lowered as a block and a block is a scope; an inherited field was invisible \
by its own name inside a derived method; `override` was parsed and dropped, so it took a new \
vtable slot and `B b = new D(); b.V()` ran B's body and printed the older answer; and the \
dropped base list was the fourth",
        probe: "one program per construct, emitted and RUN on the real .NET runtime",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §3 the code we emit
    Gap {
        id: "G-33",
        section: "the code the compiler generates",
        says: "CLOSED 2026-12-06. TWO TARGETS WHERE THERE WAS ONE: src/cc/a64.rs is a second code \
generator over the identical tree out of the identical parser, and nothing in the \
front end knows there are two. The row is closed on programs that RUN rather than on \
assembly that was emitted - ARCH=aarch64 bash src/cc/check.sh builds each case with cc \
-S --target=aarch64-linux-gnu, hands the assembly to the cross toolchain, runs it \
under qemu-aarch64, and compares with aarch64-linux-gnu-gcc building and running the \
same source: 415 of 436 agree. THE ROW WAS OPEN FOR A REASON WORTH KEEPING: until this \
day there was no aarch64-linux-gnu-as, no cross gcc, no objdump for the architecture \
and no qemu on this machine, so a backend written here could not have been assembled, \
run or compared - and this rows own probe asked only for assembly TEXT, which a \
generator wrong in every instruction would have satisfied. The toolchain went in \
first, the CONTROL was proved end to end second - the cross gcc emitting mov w0, 7 for \
3 + 4, assembled, linked static, run under qemu, exit status read back - and only then \
was a line of the backend written. The probe asks the same way now: it compiles, \
assembles, links, runs and compares one program with a call, an array, a loop, a \
remainder, a comparison and a switch in it. WHAT IT COVERS: integer and pointer C, \
both binary floating-point types, and RECORDS BY VALUE. Literals of every width, \
locals, parameters and globals, the full arithmetic, bitwise and comparison set, \
signed and unsigned division and remainder, casts between every width and between \
integer and floating, address-of and dereference, array indexing and structure \
members, assignment and compound assignment, increment and decrement, the \
short-circuit operators and the conditional, every loop form, if, switch, break, \
continue, goto and labels, atomics as a load-exclusive and store-exclusive loop \
because base ARMv8 has no single instruction for one, arguments in BOTH REGISTER FILES \
COUNTED SEPARATELY as AAPCS64 counts them - which is where that stops being \
bookkeeping, since f(long x8, double d) has nine parameters and every one of them is \
in a register - and arguments and parameters past the eighth of their file on the \
stack. AND RECORDS BY VALUE ARE NOT THE OTHER BACKENDS RULE WITH DIFFERENT REGISTER \
NAMES, which is why they are a type of their own here. System V classifies an \
aggregate eightbyte by eightbyte and will split one across both register files; \
AAPCS64 asks three questions in order and a record goes wholly into one file or wholly \
behind a pointer. Is it a HOMOGENEOUS FLOATING AGGREGATE - one to four members, every \
leaf the same floating type - then one vector register each. Else is it sixteen bytes \
or fewer, then that many general registers, eight bytes of the object apiece. Else the \
CALLER makes a private copy and passes its ADDRESS, and a return value that size is \
written through a pointer the caller leaves in x8. THE CLASSIFICATION WAS MEASURED \
AGAINST THE CROSS COMPILER BEFORE IT WAS WRITTEN, over fourteen shapes, and \
target/g40/abi64.sh is the question: two doubles arrive in d0 and d1, four floats in \
s0 to s3, an array of two doubles in d0 and d1 as well, two longs in x0 and x1, three \
longs as a pointer in x0, five floats the same way because twenty bytes is neither \
homogeneous enough nor small enough, an int beside a float in x0 alone because they \
are not the same type, three chars in x0, bit-fields in x0 because a bit-fields type \
is its storage unit, and a union of two doubles in d0 as ONE member - which is the \
case that decided how the count is computed. THE COUNT COMES FROM THE SIZE AND NOT \
FROM COUNTING THE LEAVES. A union of two doubles has two members and is eight bytes, \
so it is an aggregate of one; counting leaves would have said two and put the second \
half of the object in d1. The same arithmetic rejects an aggregate with a HOLE in it \
without needing a padding rule of its own. FOUR MORE DECISIONS IN IT WORTH READING. A \
record over sixteen bytes is copied INTO the callees frame rather than read through \
the pointer it arrived in: that costs a copy and buys the whole of the rest of the \
file, because every reader there works on a local that is simply at an offset from x29 \
and an indirect local would need every one of them to know which kind it was looking \
at. The copy is sound because the ABI says the callers copy is private. The caller \
cuts ONE block for the overflow arguments and every private copy together, because the \
copies have to outlive the call and two allocations is one more thing to get wrong. x8 \
is loaded LAST, after every argument, because it is not an argument register and so \
has no ordering constraint with them - and a function that returns a big record saves \
it to a frame slot in its prologue, because x8 is caller-saved and a call on the way \
to the return destroys it. And a partial eightbyte is read and written at its own \
width: eight bytes of a twelve-byte struct is a read four bytes past the object, which \
is a fault only when the object ends a page, and that is the worst frequency a bug can \
have. TWENTY-FIVE SHAPES WERE RUN AGAINST THE CONTROL BEFORE THE SUITE WAS SPENT ON \
THEM - target/g40/recsmoke.sh, each one compared by EXIT STATUS so that a wrong \
register, a wrong offset and a wrong copy all show up as a number - and all \
twenty-five agreed on the first build, including a memory return with a call between \
the entry and the return, a discarded memory return, a three-byte struct, a struct \
argument after five scalars, and a round trip. THREE MORE DECISIONS, from the integer \
work and still true. The frame pointer is set up even in a leaf, because the \
expression stack moves sp and a local addressed off sp would change offset in the \
middle of an expression. The expression stack moves sixteen bytes at a time, because \
AAPCS64 wants sp sixteen-aligned at every instruction that uses it and a violation \
shows up as a fault in the CALLEE. And .align means a POWER OF TWO here and a byte \
count on x86-64, so copying the other backends line would have over-aligned every \
object by a factor of its own alignment - which assembles, runs, and is visible only \
in the sections size. WHAT IS LEFT, AS COUNTS AND BY NAME, because a row that closes \
is not a row that is finished: twenty-one of the four hundred and thirty-six fail and \
this suite is RED in tools/all.sh because of them. TEN ARE VARIADIC FUNCTIONS, every \
one stopping at va_start, which needs the AAPCS64 register save area - the eight \
general and eight vector argument registers written to the top of the frame on entry - \
and a va_list of five fields rather than the single pointer System V gets away with. \
SEVEN ARE VARIABLE-LENGTH ARRAYS, refused by the name of the array, because sp would \
have to move inside the frame and the whole of this backend addresses locals at a \
fixed offset from x29 on the assumption that it does not. FOUR ARE INLINE ASSEMBLY, \
and that one is not work pending: the template holds instructions written for the \
other architecture and cannot be translated at all, so a refusal is the end of it and \
not a gap. THREE OF THE TWENTY-ONE ARE NEGATIVE CASES COUNTED VAGUE RATHER THAN WRONG, \
which is worth reading as a shape and not a tally: the suite wants the refusal to name \
a detail INSIDE a feature - a jump past a variable-length array, an unknown constraint \
letter, a floating operand in an asm - and what it gets names the whole feature \
instead, because the coarser refusal fires first. That is a message that could be \
better and not an answer that is wrong. AND NOTHING HERE IS SILENTLY WRONG: all \
twenty-one stop with a message naming the construct and the reason, which is the only \
honest thing a code generator can print for a shape nobody has measured it on. Records \
by value, floating arguments past the eighth, and _Alignas on a local are NOT in this \
list - they were, and they are not now.",
        probe: "a program with a call, an array, a loop, a remainder, a comparison and a switch in it, compiled for aarch64, assembled and linked by the cross toolchain, RUN under qemu, and its exit status compared with the cross gcc's for the same source",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-34",
        section: "the code the compiler generates",
        says: "the code we emit is still larger than the control compiler's for the same unit, \
and on 2026-12-06 it came down from 2.4x to 1.18x. libuv's `fs.c` with no optimisation flag was \
19,036 lines of assembly that morning, 13,983 after the first round, and is **9,329 against \
gcc's 7,894** now; counting INSTRUCTIONS rather than lines, which is the number that matters \
because the directives are CFI and debug and not code, 10,549 down to **7,414 against 6,175**. \
The first round's five: a place the machine can NAME is one instruction, so `p->flags` stopped \
being an address plus an offset plus a load (`add` went from 1,165 to 318); a condition BRANCHES \
instead of being computed (`setcc` 337 to 13); an assignment to a slot needs no address kept \
across the right-hand side; a constant or register operand is named rather than pushed, and for \
a commutative operation either side will do; and `%al` is set only for a callee that MIGHT be \
variadic, which the prototype answers exactly - 354 instructions became 2. The second round's \
seven: a `jmp` to the next instruction and a label nothing names are pruned after the unit is \
written; a string constant is emitted only if something names it; a cast of a literal is folded \
(462 of this unit's 488 sign-extensions were `(long) <literal>`); an argument whose value is ONE \
instruction goes straight into its register, and the first-popped one is moved where its push \
was; the three-instruction epilogue is `leave`; a negated literal is folded; and a field offset \
folds into the load, so `p->f` is `104(%r12)`. THE PROMOTER WAS ALSO CHOOSING BADLY, not merely \
too often: it took the first five eligible locals in DECLARATION ORDER, so 301 registers across \
the unit bought only 336 folded `mov`s, 1.1 each, while an index used fifty times sat in a \
frame slot. It counts accesses now, and the threshold was MEASURED over six values rather than \
argued: 9,745 lines at 2, 9,463 at 4, 9,360 at 6, **9,309 at 8**, 9,352 at 12 and 10,665 at 20 - \
and that climb at 20, where almost nothing is promoted, is the measurement that says promotion \
pays for itself. THREE IDEAS MEASURED NEAR ZERO AND ONE OF THEM WAS WRONG, recorded because all \
three were expected to be the win. Evaluating the left side first with the right going straight \
into `%r11` saved 0. A frame slot named as an operand ACROSS A CALL, sound because nothing holds \
an unaddressed local's address, beat the control on the shape it targets - `n + g(x)` is 10 \
instructions against gcc's 13 - and changed `fs.c` by NOTHING, because what is left there is \
`->field` reads across calls, and a field is what it excludes: a callee can write one and no \
walk here says otherwise. That is real alias analysis and it is the honest wall. AND THE THIRD \
WAS A MISCOMPILE: parking a pending right-hand side in `%r11` before the left side ran, guarded \
by `no_effects` on the grounds that the predicate excludes everything that writes `%r11`. IT \
DOES NOT - a wide bit-field read loads a mask too big for an immediate into `%r11` and has no \
side effects - so `bitfield_wide`, a 40-bit field, returned the MASK instead of the value. It \
bought 17 instructions and it is gone. \"Has no side effects\" is not \"does not touch this \
register\". WHAT IS LEFT IS CHARACTERISED: our `mov` is 336 BELOW the control's, and gcc \
carries 88 `endbr64`, 89 `test`, 27 `nop`, 18 `xor`, 20 `salq` and 9 `jns` we never emit - so \
`cmp` looks +304 and is mostly gcc spelling the same zero-test as `test`, and a per-mnemonic \
reading is an artefact. The excess is push and pop, +738, and the EXPRESSION stack is not the \
part of it that it looks: gcc at -O0 keeps an intermediate in a frame slot with two `mov`s \
where we push and pop, two instructions either way, which is exactly why our `mov` count is \
the lower one. AND THE VERIFICATION OF THIS ROW WAS ITSELF WRONG UNTIL 17:00. Every step above \
was reported as checked against 450 `check.sh` cases at both levels; `tools/chk.sh` points at \
`target/release/librarian.exe`, and `cargo build --release` run inside the distro writes an ELF \
beside it and leaves the `.exe` alone - so those runs asked a compiler built at midday. \
`tools/librarian-via-windows.sh` now REFUSES a binary older than its source. Re-asked against \
a current one: 450 of 450 at both levels and 62 of 62 on both sweeps, with the one real \
miscompile above found that way. The row stays open because the probe asks for parity and \
1.18x is not parity",
        probe: "`cc -S` and `cc -S` from the control over one real unit, lines compared - and \
our assembly handed to `as`, because a line count alone would close this row for assembly the \
assembler refuses, which is a shorter file and not a better compiler",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-35",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-06 over three runs on a quiet machine: our output \
is NO SLOWER than the control compiler's at the same level on either shape, and on one of \
them it is faster. The arithmetic loop runs in 366 to 370 ms against the control's 441 to \
454 ms - 0.81 to 0.84x - and the call-and-memory loop in 59 to 77 ms against 60 to 77 ms, \
which is parity. It was 1.0 to 2.1x and 1.2 to 1.7x on 2026-12-06 before G-34's five \
changes, so what closed this row is the SAME WORK that made the code smaller: a place the \
machine can name, a condition that branches instead of being computed, an assignment that \
keeps no address, a named operand rather than a push and a pop, and `%al` set only for a \
callee that might be variadic. THE DISTANCE TO THE CONTROL'S -O2 IS NOT CLOSED AND THIS ROW \
DOES NOT ASK FOR IT: 1.45 to 1.59x on the arithmetic loop and 6.6 to 8.6x on the \
call-and-memory one, because at -O2 the control inlines the little function the second loop \
calls 16 million times and we do not inline anything at all. Both programs agree on the \
answer on every run, which is the half of this measurement that matters more than the \
times. AND IT IS NOT THE ASSEMBLER that was ever slow here - the same assembly assembled by \
us and by the control runs the same - so this was the CODE THE GENERATOR CHOSE, and it is \
the generator that changed",
        probe: "two programs compiled by both and RUN, best of three each, open while ours \
is more than 10% slower at the same level - a margin, because the bare comparison flipped \
between runs",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-36",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-05, re-measured 2026-12-06 once the assembler wrote the frame information: `cc -c -g` writes 315 bytes of `.debug_info`, \
sixteen line-table entries and `.debug_abbrev`, `.debug_line` and `.debug_str` beside them, \
and GDB USES THEM - it stops at `dbg.c:15`, prints `p` as `{x = 3, y = 4}`, `xs` as \
`{1, 2, 3, 4}` and an enumeration as `green` rather than 1, and a division by zero in our \
output names `crash.c:4`, which is the divide. 315 BYTES AND NOT 320 BECAUSE OF G-17: a local \
in a callee-saved register is described by one byte, `DW_OP_reg0 + n`, where a frame slot needs \
a two-byte `DW_OP_fbreg` expression - and a promoted local described by a frame offset would \
have had a debugger print whatever else that part of the frame held, so the location had to \
follow the allocator. THIS ROW WENT RED ON THE WAY AND THAT IS WORTH KEEPING: the re-measure \
read `gdb did not read the struct; gdb did not read the array` while every location in \
`.debug_info` was correct. The assembler was DROPPING every `.cfi_` directive, so no \
`.eh_frame` existed, and gdb was falling back to the frame-pointer heuristic - CFA = %rbp+16 - \
which had been true of every prologue this compiler had ever written until G-17 pushed saved \
registers in front of %rbp. `info frame` gave `saved rip = 0x400c000000000000`, which is 3.5 \
as a double: a local, read as a return address. The fix is in G-40, where it belongs, and the \
lesson is that this row had been passing on a GUESS a debugger makes rather than on what we \
wrote. THE WORK IS SPLIT BETWEEN TWO PROGRAMS AND \
THAT IS THE DESIGN RATHER THAN A SHORTCUT: `.debug_line` is built by the ASSEMBLER from \
`.file` and `.loc` directives, because a `.loc` names a line at a point in the instruction \
stream and only the assembler knows the byte offset that point lands at once instruction \
lengths are settled - a compiler writing the line program itself would be writing addresses \
nobody has chosen yet - while `.debug_info` is written here, because nothing in an assembler \
knows a C program's types. VERSION 4 AND NOT 5, which gcc 13 writes: version 5 moved file \
names into a `.debug_line_str` section and `.file 0 \"dir\" \"name\"` is understood by some \
assemblers, by others only behind a flag, and by older ones not at all - and a unit whose \
`.debug_info` says 5 and whose assembler-built `.debug_line` came out as 4 is not a mismatch \
a reader can be relied on to forgive. EVERY TYPE THIS COMPILER HAS IS DESCRIBED, which is \
what makes the row closed rather than narrowed: base types with their own encodings so a \
`char` prints as a character and a `_Bool` as `true`, pointers, arrays, structs with members \
at their offsets, unions, enumerations with their enumerators, function types, and incomplete \
records as declarations. THE TREE IS BUILT AND THEN EMITTED rather than printed as it is \
walked, because `DW_AT_type` is a four-byte offset of another DIE from the start of the unit: \
printing would mean knowing, as the first DIE goes out, where the twentieth will land. FOUR \
THINGS THAT WOULD HAVE BEEN WRONG ANSWERS: a subrange's `DW_AT_upper_bound` is the LAST VALID \
INDEX, so an array of ten is nine and the count would have had every array printed one element \
long with a neighbour's bytes as the last; a signed LEB's length is what the encoder's own \
loop writes and not bits over seven, which gets -1 and 64 wrong and moves every DIE after \
them; the first DIE is at ELEVEN, the DWARF 4 header's size, and a reference computed from \
zero lands inside the header; and `.Letext0` has to be written back in `.text`, because the \
string pool had left the output in `.rodata` and a code range measured between two sections \
is an assembler error - which would have failed every program with a string in it. THE ROW'S \
OWN PROBE WAS ALSO LYING: `readelf -S` numbers a section `[ 6]` with a space and `[11]` \
without one, so the field a name lands in depends on its index, and the test for \
`.debug_info`'s size read `$2` - true only for a two-digit index. It answered `no \
.debug_info bytes` about an object that had 111 of them. A false FAIL, the same lie as a \
false PASS. `-g` IS ALSO THE FIRST FLAG OUT OF THE 'accepted and ignored' LIST, so it is \
declared: a field on `Options`, carried onto a per-unit compile, `-g0` to turn it off, and \
deliberately NOT a fact in the published surface, because the surface is this unit's \
declarations and a dependent must not rebuild because this unit was compiled with debug \
information. WHAT IS STILL MISSING: a bit-field member is left out rather than described \
with `DW_AT_bit_size`, since a member described without it shows its neighbours' bits as part \
of its own value; a variable-length array's name is left out, because its slot holds a \
pointer and describing it as the array would have a debugger read the pointer's own eight \
bytes as the first elements; the C++ front end records no declaration site for a local, so a \
C++ unit's DIEs describe its functions and not their variables, and its `break` and \
`continue` carry no line; a bare `return;` has no line either, for the same reason - no \
expression to take one from; there is no `DW_AT_ranges`, so a unit with a `comdat` function \
in a section of its own carries no range at all rather than a wrong one; nothing is written \
for a global, a typedef or a `const`; and `DW_AT_comp_dir` is this host's own directory, \
which a compiler running on Windows and emitting objects for Linux cannot know the target's \
name for - gdb finds the source when it is run from the right place and needs \
`set substitute-path` otherwise",
        probe: "`cc -c -g` over a program with a struct, an array, a pointer, an \
enumeration and a called function in it: the BYTES of the object's `.debug_info` read \
rather than its sections counted, because a count closes on an empty section; the line \
table's entries counted, because that half is the assembler's and no `.loc` directives \
means none; and then GDB PUT ON THE LINKED PROGRAM, asked to stop on a line, to print the \
struct, the array and the enumeration, and to name the line of a division by zero",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-37",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-04: the two warnings the control gives are now given, \
at the same lines and columns and in the same order, and the two it DECLINES to give are still \
not given. Was: `-Wall -Wextra` over code the control warns about twice produced nothing, and \
every `-W` fell into the driver's accepted-and-ignored branch. What it took: a `-Wall | \
-Wextra | -W` arm that sets a flag (`-w` clears it) and a `parse_warned` that hands the warnings \
back ALONGSIDE the result, so a file with an error gets its warnings reported too, which is what \
the control does. `Local` grew a `used` flag set at the ONE place a name resolves to a local, \
which is every read and every assignment's left side both - the control does not warn about a \
local only ever assigned to, so warning there would have been a warning it does not give. The \
parser keeps the declaration locations of the locals an AUTHOR wrote, so nothing filters out a \
parameter or a compiler temporary by the spelling of its name. THE EXACTNESS WAS THE WORK: \
measured first, the control warns about `if (x = 2)` and says nothing about `if (x += 2)` nor \
`if ((x = 2))`, and the AST cannot tell the three apart - `+=` desugars to the same node and \
parentheses leave no node at all - so the fact is recorded as the `=` is read and CLEARED by \
`primary` when it reads a parenthesised expression, which is the author writing the parentheses \
the warning asks for. All four truth-value contexts (`if`, `while`, `do`-`while`, a `for`'s \
middle clause) go through one `condition` so they cannot drift apart. Honouring these flags is \
not the silent honouring that branch warns about: a warning goes to stderr and the object is \
byte for byte the one the same command without them produces, so nothing here became a fact in \
the identity. STILL OPEN inside the row: every other `-W` is accepted and ignored by name, and \
deliberately so - a compiler that took `-Wshadow` and then said nothing about a shadowed name \
would be claiming to have looked",
        probe: "`cc -Wall -Wextra -fsyntax-only` over an unused local and an assignment in an \
`if` against the control's own messages, AND over a compound assignment and a parenthesised \
one where the control gives nothing, AND the same file with no `-W` asked for at all",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-38",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-06: both flags do what they say, and a sanitizer that \
is not implemented is now REFUSED rather than swallowed. `-fstack-protector`, `-all` and \
`-strong` put one guard word at the top of the frame, read from `%fs:40` where glibc keeps the \
per-thread guard, check it at the single return label every `return` jumps to, and call libc's \
own `__stack_chk_fail` on a mismatch: `nm` finds `__stack_chk_fail` in our object where it \
finds it in the control's, and the nine-into-eight overflow ends in `*** stack smashing \
detected ***: terminated` as the control's does. `-fsanitize=address` puts SIXTEEN BYTES OF RED \
ZONE above every array in the frame, filled with 0xf1 on the way in and checked on the way out, \
and the report goes to file descriptor 2 with `write` and then `abort` - not through stdio, \
because `abort` is not required to flush a buffered stream and a message lost is a message lost \
exactly when it matters. The overflow now prints `ERROR: AddressSanitizer: \
stack-buffer-overflow (librarian red zone, checked on return)` where it ran silently. Three \
things this is NOT, all three in the message or in the code: it is not AddressSanitizer, since \
there is no shadow memory, no instrumented allocator and no poisoning, so a heap overflow, a \
use-after-free, an overflow of a global and any READ past an array are all invisible; the \
report comes when the function returns rather than at the store, so it names no address; and \
the three spellings of the stack protector are one strength here, which is the strongest of the \
three and never weaker than what was asked. Every other `-fsanitize=` is refused BY NAME with \
what is implemented in the message, because an accepted `-fsanitize=undefined` is the same lie \
this row was opened for. It needed the assembler too: `%fs:40` has no base register, and a \
segment override with an absolute displacement - prefix 0x64, mod=00 rm=100, SIB base=101 \
index=100, four bytes of displacement - was not a form this tree could assemble; six spellings \
now come out byte-identical with `as`",
        probe: "a program that really overflows its buffer, compiled with each flag and RUN, \
against the control compiler on the same source - the old probe compiled a program with nothing \
to catch and counted symbols. The cargo test beside it asks what a CHECK is rather than who \
wrote it: it used to look for the strings `asan` and `__sanitizer`, which are clang's runtime \
library, and would have gone on failing a correct implementation that does not call it - a \
false FAIL and the same lie as a false pass. It also asks that no hardening appear with no flag \
asking for it",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-39",
        section: "the code the compiler generates",
        says: "CLOSED, measured 2026-12-04: every error the file has, not the first one, and \
the count MATCHES GCC on both files it was asked about - three of three on three undeclared \
names, and two of four on a file with a malformed struct in it, where gcc also reports two and \
names the same two places. What it took was a resynchronisation point and a cap: the parser \
keeps the error, skips to where a statement or declaration can begin again - a semicolon at the \
brace depth it started at, or the enclosing brace, left for the loop that owns it - and reads \
on. Capped at 20, because past the first every message is read in a state the program did not \
intend, and the twentieth is likelier an artefact of the first than a defect of its own. The \
same place twice counts once, which is what stops a loop that cannot leave a position printing \
until the cap. NOT DONE: the C++ and C# front ends still stop at the first error; this is the C \
driver, which is the one with 394 cases over it",
        probe: "`cc -fsyntax-only` over a file with three unrelated errors, messages counted - \
and compared against what gcc reports for the same file, because a count with no control is \
an opinion",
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
        says: "CLOSED, measured 2026-12-05: THE ASSEMBLER IS OURS. crate::asm reads the \
assembly BOTH of this tree's code generators write - crate::cc::x86 for C and crate::x64 \
for every other language that reaches machine code through crate::emitter - encodes it, \
and crate::asm::object writes a relocatable ELF object. crate::linker::assemble spawns \
NOTHING and has no fallback: `--assembler` may name a path with nothing at it and an \
object still comes out, the program links, and it runs. THE SCOPE WAS MEASURED BEFORE A \
LINE WAS WRITTEN rather than guessed at: the 317 single-line cases in src/cc/check.sh \
compile to 26,026 lines of assembly holding 73 distinct mnemonics in 125 distinct \
mnemonic-and-operand-shape pairs, six of which are four fifths of every line - `push \
r64` 2871 times, `pop r64` 2818, `lea mem,r64` 2218, `mov imm,r64` 1412, `mov r64,r64` \
1238, `movl mem,r32` 600. Anything outside that set is refused BY NAME, because an \
assembler that quietly dropped a line it did not understand would write an object \
missing an instruction and a program that runs. THE CONTROL IS THE PLATFORM'S OWN \
ASSEMBLER OVER OUR OWN TEXT, compared byte for byte in .text across all 317 cases: 317 \
of 317 are byte-identical, none differ and none are refused. THE PROBE CARRIES EIGHT OF \
THOSE SHAPES and not all 317 - arithmetic, branches, floats, structs, widths, atomics, a \
function long enough to need a four-byte jump, and a program that prints - because a probe \
runs on every suite run and 317 compiles do not; the 317 are the harness this row was \
built against. GETTING THERE TOOK NINE \
ROUNDS AND FOUND NINE DEFECTS, and no test of the object's SHAPE would have found one of \
them. TWO WERE FOUND BY RUNNING THE PROGRAM AND NOT BY THE BYTES AT ALL. `.bss` was left \
out of every object, because asking whether a section's bytes are empty leaves out the one \
section that has none by definition - so a `static int m[4096]` had no storage, its symbol \
fell into `.text`, and a benchmark SEGFAULTED with a `.text` byte-identical to the \
control's. And `.loc` was refused: our own `-g` writes `.debug_line` EMPTY with a label at \
offset zero and leaves the line program to the assembler, exactly as gcc and clang do, so \
dropping it as a comment took a closed row - G-36 went from `gdb` stopping at `dbg.c:15` \
to `cc -c -g refused the program`. This builds the DWARF line program itself now, version \
3, one row per `.loc`. THE SEVEN THE BYTES FOUND: `movq %xmm0, %rax` encoded as `mov %rax, %rax` - the `q` read as a width suffix \
- so the value never left the vector register and the program returned whatever was in \
%rax. A call to a GLOBAL symbol in the same section had its displacement written in, \
which is an object the linker cannot interpose. `lock` was written before the \
operand-size prefix where the control writes it after: `f0 66` locks correctly and is \
not the control's bytes. Branch relaxation started from the LONG form and shrank, which \
settles at a layout three bytes too big at EVERY jump rather than the shortest one, so \
it now starts short and grows - growth is one-way, which is why the loop ends. A \
pc-relative reference to a local label was left as a relocation where the control \
resolves it. `rep; nop` was read as two instructions. And `shr %rdx` by one was encoded \
with an immediate rather than as `d1 /5`. The other generator cost one more again: \
crate::x64 writes `leaq`, `pushq`, `salq` and `idivq` where crate::cc::x86 writes them \
bare, and a suffix that is not stripped is simply not the name this matches on - which \
is why both generators are measured and not one. AND FOUR MORE THAT G-17 EXPOSED, every \
one of them in this assembler rather than in that row. `.note.GNU-stack` was read and \
DROPPED because it carries no bytes, and its ABSENCE is what makes GNU ld give a program \
an executable stack - four `check.sh` cases failed on the warning, so a dropped empty \
section turned out to be a security property. `@PLT` and `@GOTPCREL` were kept as \
CHARACTERS OF THE SYMBOL, which puts a name no object defines into the table: `@PLT` had \
worked only because GNU ld strips it back off as a courtesy, and `@GOTPCREL` failed \
outright. A widening with a REGISTER source is a different encoding from one with a \
memory source, and nothing here had ever emitted one until locals lived in registers. AND \
`.eh_frame` WAS NOT WRITTEN AT ALL: the `.cfi_` directives were read and dropped, which \
made every one of them in `cc::x86::function`'s careful output a comment, and gdb coped \
by assuming the CFA is `%rbp + 16` - true of every prologue this compiler had ever \
written, so nothing noticed until G-17 saved a register before `push %rbp` and gdb read a \
`double` as the return address and printed a struct out of the wrong slots. It is built \
from the directives now, both CIE shapes, and the control reads 317 of 317 \
byte-identical in `.eh_frame` as well as in `.text`. Its last constant is one no reading \
of the format would have given: each record is padded to four and the SECTION to eight, \
with the final record's length counting that padding - two samples of the control looked \
like they contradicted each other until that was clear, and padding every record to eight \
left 229 of the 317 differing. WHAT IS NOT HERE: no COMDAT and no section groups, so a \
C++ inline function or template instantiation - which every unit that uses one must emit \
for the linker to keep a single copy - is refused by name at its `.section` line; x86-64 \
only, and ELF only - a PE object of our own needs a code generator that emits the Windows \
ABI and a COFF object writer beside the COFF reader, which is G-33's and G-43's side of \
the same question",
        probe: "`cc -c --assembler <a path with nothing at it>`, the program it builds and \
runs, and our bytes against the platform's own assembler over our own assembly, case by \
case - in `.text` AND in `.eh_frame`, because a comparison that looked only at the \
code did not notice that the frame information was absent, and did not",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-41",
        section: "the assembler, the linker and the host",
        says: "CLOSED, measured 2026-12-06: `-shared`, `-l<name>` and `-pie` are all three done \
by OUR linker, and the first thing measuring them properly found was that the earlier reading of \
this row had been taken off gcc. `crate::linker::linker_for` hands an ELF link to `OwnLinker` \
only `if cfg!(target_os = \"linux\")`, and every ELF link this suite had ever made came out of \
the WINDOWS binary - so when G-57 narrowed this row on 2026-12-04 with a library named as a path \
that linked and ran, the thing that linked it was the toolchain. A native build answers for \
itself: `CARGO_TARGET_DIR=$HOME/lib-target cargo build --release` inside WSL writes a working \
Linux binary in 31 seconds, and `tools/native.sh` FINDS one and deliberately refuses to build \
one, so the suite never grows a compiler as a side effect of being run. `-shared` writes ET_DYN \
with `.hash`, `.dynsym`, `.dynstr`, `.dynamic`, a PT_DYNAMIC and section headers, publishing \
three functions under a SONAME; gcc links a program against ours and the loader loads it, and \
the answer is the control's answer from the same source. The image is NOT marked executable, \
because a shared object is mapped and not run - the control's is 0644 - and a library holding an \
absolute address is refused by name rather than written and left to fail at load. `-l<name>` is \
resolved on the TOOLCHAIN'S OWN SEARCH PATH, read from `cc -print-search-dirs` (seventeen \
directories, and the `=` that opens the list is part of the format), archive before shared \
because the link is static, in the order the command line gave: `-lm` links and runs, our own \
`libsev41.a` found through `-L.` links and runs, and `-lnosuchlibraryanywhere` is refused in \
gcc's own words. `-pie` writes ET_DYN with DT_FLAGS_1 carrying DF_1_PIE, and turns 1,127 \
absolute addresses into 1,189 R_X86_64_RELATIVE relocations we computed ourselves; the control's \
static-pie carries 1,094, which is the cross-check that the list is the program's own addresses \
and not a gesture. FOUR DEFECTS THE CONTROL FOUND THAT A LINK ALONE WOULD HAVE HIDDEN. \
`crtbeginT.o` carries a 32-bit absolute reference to `__TMC_END__` that no loader can fix, and \
asking `cc -static-pie -###` which files IT uses - `rcrt1.o crti.o crtbeginS.o crtendS.o crtn.o` \
- was the difference between a refusal and a program. Nothing relaxed GOTPCRELX, so `_start`'s \
`call *__libc_start_main@GOTPCREL(%rip)` went through a GOT slot nothing had relocated yet and \
the program died at `rip 0x6bb0`; `ld` rewrites `ff 15` to `67 e8` - an addr32 call, the prefix \
padding five bytes into six - and `48 8b 3d` to `48 8d 3d`, a `lea`, and the displacement \
arithmetic is untouched because the instruction's END has not moved. `_GLOBAL_OFFSET_TABLE_[0]` \
must hold the LINK-TIME address of `_DYNAMIC` and carry no relocation, because glibc's \
`elf_machine_dynamic()` is `return _GLOBAL_OFFSET_TABLE_[0];` and `_dl_relocate_static_pie` adds \
the load address to whatever is in it; ours was absent from the symbol table and resolving to \
zero, so glibc read the ELF header's first eight bytes as `_DYNAMIC` and tripped `ELFW(R_TYPE) \
(reloc->r_info) == R_X86_64_RELATIVE` at `dl-machine.h:503`. And the two PT_LOADs OVERLAPPED: \
appending the dynamic tables grew the executable segment past the address the writable one had \
already been given, so the loader mapped `.data` over `.rela.dyn` - the tables now go in the \
writable segment, the only one that can still grow, and a non-overlap check refuses the image \
rather than shipping one that maps over itself. ONE FALSE MEASUREMENT, CAUGHT BY A CONTROL AND \
WORTH THE SAME SPACE AS THE BUGS: the report line read `0 absolute address(es) written` because \
a patch script asserted partway through and therefore wrote NOTHING, leaving the counters \
unwired. A program holding `static int *p = &seven;`, whose object `readelf -r` shows carrying \
an `R_X86_64_64`, is what exposed it; the same link then reported 1,140. Measure before fixing \
cuts both ways - measure the measurement too. WHAT IS STILL NOT HERE: no DT_NEEDED and no PLT, \
so our `-pie` is a STATIC pie and our shared object publishes without importing, and a shared \
object handed in as an INPUT is still refused in its own words rather than linked. AND A \
STATIC LINK COSTS MORE THAN A DYNAMIC ONE, which G-54 measured on 2026-12-06: a statically \
linked program gets nothing back from `dlsym(RTLD_DEFAULT, name)`, and real libraries use \
exactly that to pick a faster path at run time. libuv looks `pwritev64` up that way and \
falls back to one `pwrite` per buffer when it is not found, so two of its cases take 31 \
seconds instead of 0.07 - for the CONTROL as well, once the control is linked `-static`. \
The program is right either way, and 500 times slower, which is an argument for the next \
row rather than a defect in this one. Dynamic linking of a program against a library is \
that row",
        probe: "the three flags over a NATIVE build of this compiler, so our linker and not the \
toolchain answers: `-shared` linked against by gcc and loaded; an unrelocatable library refused \
by name; `-lm`, our own archive through `-L`, and a name nothing provides; and `-pie` RUN TWICE \
for two different addresses, against a `-no-pie` control from the same source that does not move \
- a link is not the claim",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-42",
        section: "the assembler, the linker and the host",
        says: "CLOSED, measured 2026-12-05: a PE this linker writes has an IMPORT DIRECTORY, \
and a program that calls into a DLL links here and RUNS on Windows. Both calling shapes: \
`__declspec(dllimport)` refers to `__imp_WriteFile` and reaches the address table directly, \
a bare prototype calls `WriteFile` and reaches a six-byte `jmp qword [rip+disp32]` thunk this \
writes into `.text`, and both print `librarian 7` out of kernel32.dll. Two objects against \
kernel32 and user32 together print; `AclUI.Lib` records `EditSecurity` BY ORDINAL and the \
cell carries the top bit and no name in the image, and the program exits 7; `DnsGlobals` is \
DATA in dnsapi.dll and is read through `__imp_`, while the same name called directly is \
refused by name rather than given a thunk that jumps to a variable - which is more than \
`lld-link` says, since it answers that object with `undefined symbol: DnsGlobals`. \
`crate::linker::PeLinker` is what `cc::driver` calls for a COFF object now, so link.exe \
and lld-link are not - AND WHETHER A PE LINK IS IN PLAY IS READ FROM THE OBJECTS, not from \
the host, which cost two runs of this suite to get right. Forking on the host alone opened \
SEVEN closed rows: the Windows binary of this compiler cross-compiles through a distro's \
assembler, so it handed ELF objects to the PE writer and seven rows answered `machine \
0x457f, and this writer emits x86-64 (0x8664) only` - 0x457f being the first two bytes of \
an ELF magic read as a machine field. Forking on the format alone opened one: `_Complex: \
/lib/x86_64-linux-gnu/libm.so.6: The system cannot find the path specified`, because \
`OwnLinker` opens the platform's own startup files itself and from a Windows process those \
are across the boundary - libm.a on Ubuntu is a linker script naming libm.so.6, and no \
path translation reaches inside one. So an ELF link from a Windows process still goes to \
the toolchain. WHICH DLL A NAME LIVES IN IS READ FROM THE \
PLATFORM'S OWN LIBRARY and not \
tabulated: `kernel32.lib` is an `ar` archive of 1401 members, 1396 of them short imports of \
twenty bytes and two strings. THREE THINGS FOUND BY RUNNING IT. The marker of a short import \
is the SECOND sixteen-bit word and not the first - Sig1 is a machine field holding zero - \
and a reader that tested the first found no imports at all in a library of 1,396 of them. \
A section's extent is the LARGER of its virtual and raw sizes, and a reader taking the first \
section that merely starts below an address read `.text` as a directory. And `.idata` has to \
be WRITABLE, because the loader overwrites the address table in place. THE CONTROL IS THE \
ROW: the same objects linked without the library must FAIL, or a linker resolving undefined \
names to zero would produce an image nobody ran. WHAT IS LEFT, AND IT IS NOT THE LINK: \
`crate::cc::x86` emits GNU assembly for the SysV ABI, and clang refuses `.type f, \
@function` and `.section .note.GNU-stack` for a Windows target - so the objects this linker \
is handed on Windows are still compiled by somebody else. No base relocations, so the image \
is fixed at its base; no exception directory, so no unwinding; no delay-load and no exports, \
so programs and not DLLs",
        probe: "two shapes of a kernel32 program are compiled, linked by us against the real \
import library and RUN; the same objects without the library must fail; two DLLs on one line \
print; the driver's own link step does it too; the freestanding image still exits 7; and the \
directory is read back out of the bytes",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-43",
        section: "the assembler, the linker and the host",
        says: "CLOSED 2026-12-06. cc -c --target=x86_64-apple-darwin writes a Mach-O object, \
src/macho.rs is the writer, and A READER WRITTEN INDEPENDENTLY OF IT walks the load \
commands back and finds the sections, the symbols and the relocations the assembler \
put there. crate::linker has a third protocol now, mach, beside the system linkers ELF \
and PE and Gos own. What is ours: the object, out of crate::asm own assembled output - \
segment and section commands, LC_SYMTAB, LC_DYSYMTAB with the local, external and \
undefined symbols in the three contiguous runs the format requires, \
MH_SUBSECTIONS_VIA_SYMBOLS, a leading underscore on every name, and ELF relocation \
kinds translated one at a time, with a kind that has no Mach-O equivalent REFUSED BY \
ITS ELF NUMBER rather than guessed. What is NOT ours: the link. MachLinker builds an \
ld -arch x86_64 -platform_version macos command line and that needs a Mac, so the \
protocol register says Partly and nothing on this host can run the result - which is \
why the reader exists and why the probe reads the header bytes rather than asking a \
table. One fact carries the whole difference between the formats: a PC-relative addend \
moves by the width of the field, so -4 in the ELF fixup is 0 in the Mach-O bytes, and \
it has a test of its own because getting it wrong gives an object that reads back \
correctly and links to code that jumps four bytes short. aarch64-apple-darwin is \
refused BY NAME, now that both halves exist apart: there is an AArch64 generator and a \
Mach-O writer and they do not fit, because this writer puts cputype x86-64 in the \
header",
        probe: "`cc -c --target=x86_64-apple-darwin` writes an object, and the magic, the cputype and the filetype are read out of its header - with the same source built for Linux having to come out an ELF",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-44",
        section: "the assembler, the linker and the host",
        says: "CLOSED, measured 2026-12-04: `-M`, `-MM`, `-MD`, `-MMD`, `-MF` and `-MT` all \
answer, and make parses the rule and finds the same prerequisites in it that it finds in \
gcc's. The facts were already there - the preprocessor has kept the opened list since the \
closure scheme needed it - so what this took was the FORMAT: a target, line continuations, an \
escaped space, and the one thing that made the first version worse than no rule at all, the \
host's own separator. A path joined with a backslash is not a path to make, because a \
backslash is make's escape: `usr/include` and `stdio.h` came out joined by one and make read \
the prerequisite under a name no file carries, which no tool reports. NOT FIXED, and it is the \
host rather than the format: an absolute system header on this machine is a Windows path, and \
a drive letter's colon reads to make as a second rule separator, so `-M` and `-MD` - the two \
forms that list system headers - write a rule a make in the distro refuses. `-MMD`, which is \
what a build uses, leaves them out and is clean",
        probe: "`cc -MMD`, then make asked what prerequisites it found, against gcc's answer to \
the same question - and the version of this probe that compared nothing against nothing \
reported CLOSED",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §3c the containers
    Gap {
        id: "G-45",
        section: "the four containers",
        says: "CLOSED, measured 2026-12-05: the class file is version 52, it loads, and both attributes are \
written. The version is the point of the row rather than a number in a header - from 50 the \
verifier TYPE-CHECKS against a StackMapTable instead of inferring, so a frame that is written \
is a frame that is checked. 52 was chosen over 50 on purpose: at exactly 50 a JVM falls back to \
the inference verifier, and a wrong map would load, which would have closed this row on \
nothing. The frames are recorded BY THE ENCODER as it writes bytes, which is what javac does \
and not what a disassembler can do - every arm of crate::jvm's emit knows what it pops and \
pushes, so the state is kept beside the bytes rather than recovered by a second abstract \
interpretation. full_frame only, tag 255: the six compressed shapes each encode a different \
delta against a different part of the frame before, so one mistake writes a table that LOADS \
and describes the wrong state. A local one path assigned and another did not is top where they \
meet, which is the verifier's own rule. THE LINE TABLE WAS THE HARDER HALF AND NOT THE EASIER \
ONE: the attribute is four bytes an entry, and the SOURCE LINES did not exist - crate::tokens \
produced a Vec<Token> with no positions in it at all, so a table written from the encoder would \
have been invented, and an invented line number sends a reader to the wrong statement with a \
real one's authority. What went in is lex_located, which hands the lines back BESIDE the tokens \
rather than inside them - a line is not part of what a token is, and a field inside would be \
one every parser in this tree ignores in every arm - and Op::Line, a marker a front end puts in \
front of a statement's operations. The marker pushes nothing and pops nothing, so it can go \
between any two operations without changing the frame the container is asked for; the Ark \
encoder and the CPython one drop it, which is correct rather than a gap, because Ark's record \
holds no debug information and CPython's co_linetable is a varint delta stream rather than a \
table of offsets. FOUR WRONG ANSWERS WERE FOUND ON THE WAY. A marker emitted AFTER the \
statement's bytes attributes every statement to the one before it - off by exactly one, and \
plausible in a stack trace. A marker in front of a statement that emits nothing, which a \
Scanner declaration does, attributes the NEXT statement's bytes to the declaration's line. Two \
statements with no bytes between them give one offset two lines and the JVM picks whichever it \
likes. And the row's own cargo test asked for a StackMapTable on the STRAIGHT-LINE demo, which \
no correct compiler writes: JVMS 4.7.4 says the attribute may be absent when no instruction is \
reachable two ways, and javac leaves it out of that method too, so the test was a false FAIL - \
the same lie as a false PASS and paid by whoever tried the row next. What is still not written \
is named rather than left out: no LocalVariableTable, so a debugger sees slot numbers and not \
names; no generics, annotations, inner classes or module system. javac on this host writes 65",
        probe: "`emit java` three times - a straight-line program, one that branches, and one that divides by \
zero - then `javap -v` for the version and the attribute names, the first two RUN on a real \
JVM, and the third's STACK TRACE read for the line. Each attribute is asked of the program it \
is about: the frames of the branching one, because a straight-line method has no instruction \
two paths reach and must not carry a table. And the line is asked of the trace rather than of \
javap, which is the only question that matters - the attribute exists so a crash names the \
statement, and `T.java:5` is the divide and nothing else is",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-46",
        section: "the four containers",
        says: "CLOSED, measured 2026-12-06: an Ark record holds a field, and the Ark virtual \
machine is the judge of it. `class R { v: number = 7 }`, an object of it and `r.v` read back \
compile and RUN on the Ark host for `librarian 7`, the same standard the JVM and CPython rows \
are held to. The stack form grew THREE operations - `DefineClass { name, fields }`, \
`NewObjectInto { class, local }` and `LoadFieldOf { object, field }` - with a `Lit` beside them \
for a field's constant; `crate::arkbc` writes the class with `defineclasswithbuffer` over a \
literal array, and A CONSTRUCTOR NOTHING IN THE SOURCE WROTE, the method that stores each \
field's constant into `this`. THAT CONSTRUCTOR IS `es2abc`'s OWN, INSTRUCTION FOR INSTRUCTION: \
`ldai 0x7; stobjbyname 0x0, \"v\", a2; lda a2; return`, compared as text out of two \
`ark_disasm` listings of the same five lines. THE CONTAINER WAS WRONG IN TWO PLACES AND NEITHER \
HAD EVER BEEN EXERCISED, because nothing here had written a literal array before: the count is \
TWICE the number of literals - measured, es2abc wrote 6 for three integers and 2 for one - \
where this wrote the number itself, and `literalarray_idx_off` is ABSENT with no second index \
written, because the array is reached through the method-string-literal region index. AND THERE \
ARE TWO UNPACKED SDKs ON THIS MACHINE, which is recorded here because it cost a wrong turn \
inside this row: the Linux SDK at `/opt/ohos-sdk/unpacked` writes and reads bytecode version \
24.0.0.0, which is what `crate::abc` measured and what the Ark host is linked against, while \
the Windows SDK under `C:/Development/toolchains/arkts` is OLDER - its `es2abc` writes 13.0.1.0 \
and its `ark_disasm` refuses ours outright, `Maximum supported abc file version on the current \
system image is 13.0.1.0`. A reader reached in that order calls a correct file broken, so \
`tools/gaps.sh` now looks for both tools through one helper that tries the matching SDK first, \
and G-21 reaches the reader the same way and SAYS SO when there is none rather than skipping \
the Ark table in silence. WHAT IS STILL ABSENT IS NAMED: a field takes a literal and nothing \
else, because an expression initialiser needs a constructor body with `this` in it and the \
stack form has no operation that carries `this`; no method, no constructor of its own, no \
`extends`, no field without an initialiser, no class declared inside a function, no class \
declared twice; `new R()` takes no arguments; a field is read with `r.v` and written nowhere, \
and a whole object handed to anything is refused by name",
        probe: "`class R { v: number = 7 }`, `const r = new R()` and `print(\"librarian \" + \
r.v)` through `emit arkts`, RUN on the Ark host, then `ark_disasm` over our file and over \
`es2abc`'s for the same five lines: it prints `librarian 7`, the container reads back, the \
constructor is the control's instruction for instruction, and `func_main_0` defines the class, \
constructs it and reads the field out of the control's literal array",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-47",
        section: "the four containers",
        says: "CLOSED, measured 2026-12-06: `emit python --python 3.10` writes a `.pyc` that \
CPython 3.10.11 runs, and nine programmes - integer and float arithmetic, a `def`, a `while`, \
an `if`, comparisons, a list with a subscript assigned, and a body whose jumps are past 255 \
instructions - each print on 3.10 what the interpreter prints for the source. The version \
decides three things together: the code-object layout (3.8-to-3.10 order, `nlocals` and \
`varnames` where 3.11 has `localsplusnames` and `localspluskinds`, no `qualname` and no \
exception table), the magic number, and the opcodes. 3.10 has NO `RESUME`, `CALL`, \
`BINARY_OP`, `RETURN_CONST`, `JUMP_BACKWARD` or `PUSH_NULL`; it has one opcode per binary \
operator, a conditional jump that carries a POSITION where 3.12's carries a distance, \
`CALL_FUNCTION` with no NULL beneath the callable, and a `MAKE_FUNCTION` that pops a \
qualified name. That last one is the difference that does not complain: with 3.11's shape \
under a 3.10 magic, 3.10.11 segfaulted on a file every structural check passed. WHAT IT \
REFUSES, by name and with the reason: a `try`, because 3.10 keeps handlers on a block stack \
and `SETUP_FINALLY` is not written here - and `crate::pyc::fits` refuses the same body from \
the container's side; and every version there is no interpreter here to run - 3.8 and 3.9, \
which share 3.10's layout and NOT its magic, and 3.11 and 3.13, which share 3.12's layout \
and NOT its opcodes. 3.12 is still what nothing-asked writes, and the 3.12 route is \
unchanged: all ten programmes print the same on 3.12.3 as before",
        probe: "`emit python --python 3.10` over a programme with a `def` in it, run on a real \
CPython 3.10 found on this machine - the magic number first, then the interpreter, against \
what it prints for the source. No 3.10 to run it leaves the row open",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-48",
        section: "the four containers",
        says: "CLOSED, measured 2026-12-06: GO'S OWN LINKER EATS WHAT WE WRITE. `emit go` to a \
`.a` writes a Go object archive - `__.PKGDEF` and `_go_.o`, the format `cmd/internal/goobj` \
reads - and `go tool link -importcfg` links it against the real Go runtime for a binary that \
runs and prints `librarian 7`: measured on linux/amd64 by the suite and on windows/amd64 by \
hand, with the go1.27.3 toolchain. TWO MODULES ARE NEW. `crate::gowrite` writes the object: the \
header line, the 96-byte header with its 19 block offsets, the string table, 17 symbols with \
their flags, sizes, alignments, relocations and aux records, and the `ar` archive around them. \
`crate::gox64` compiles our own register form to amd64 under Go's ABI, which differs from \
`crate::x64` in three ways that matter - a stack check against `0x10(R14)` with a \
`runtime.morestack_noctxt` tail, arguments in registers, and NO `printf`, so printing is \
`runtime.printlock`, `printstring` with a pointer and a length, `printint`, `printunlock`. \
EVERY BYTE OF METADATA IS COMPUTED HERE, not copied: the FuncInfo, the unsafe-point and \
stack-map tables, the frame's pointer bitmap, a DWARF function DIE with a `R_DWTXTADDR_U1` \
relocation and a DWARF line program, and the four pc-value tables through a new \
`crate::gopcln::program` - which REPRODUCES THE CONTROL'S BYTES EXACTLY, `go tool compile`'s \
pcsp for the same function being `02071007202f1f010f0900` and ours the same eleven bytes. FOUR \
THINGS THE CONTROL SETTLED, each of them a refusal from the real linker first: the header line \
is compared AS TEXT and must carry the whole flag string, `GOAMD64=v1 \
X:regabiwrappers,regabiargs,dwarf5,jsonv2,greenteagc,randomizedheapbase64,sizespecializedmalloc`, \
or `linked object header mismatch`; its first words name the TARGET's operating system, which \
is why `--go-os` exists and why the probe asks `go env GOOS` rather than guessing; a metadata \
symbol must carry an EMPTY NAME as Go's own objects do, or the linker wants a Go type for \
`main..funcinfo` and then panics in `generatePctab`; and A TEXT SYMBOL MUST CARRY DWARF OR \
`cmd/link` PANICS, `trying to get oreader for invalid sym 0` in `writedebugaddr` - not optional, \
since `go tool compile -dwarf=false` emits those symbols anyway. WHAT IS STILL ABSENT IS NAMED. \
The register form's whole instruction set is not here: reading input is refused because Go's \
runtime has no `scanf`, `StrToInt` because that is `strconv`, floats because printing one is \
`runtime.printfloat` and a shortest round trip, string equality because that is two string \
headers, arrays and indexing because the frame's pointer bitmap would have to describe the run, \
a call to our own function because that is a second text symbol with its own frame, stack \
check, pointer map and line table, and a return with a value because Go's `main` returns \
nothing - each refused BY NAME with its own reason, none silently miscompiled. The register \
form carries no line numbers, so every instruction is attributed to line 1 of the named file, \
which `go tool objdump` resolves. cgo is STILL UNTRIED. And the older route is still there and \
still as this row first described it: `emit go` to an executable goes through `crate::x64` and \
carries no DWARF, no section headers and no Go type for a writable symbol - the archive is the \
route into a Go build, and that route is the one measured",
        probe: "`print(\"librarian \", 3+4, \"\n\")` through `emit go` to a `.a`, then the real \
toolchain asked three questions it cannot be fooled on: the archive holds `__.PKGDEF` and \
`_go_.o`, `go tool link` with an importcfg from `go list -export -deps` links it against the \
Go runtime, the binary runs and prints the answer, and `go tool objdump` reads our line table \
back as `g.go`",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §4 correctness
    //
    // FIVE ROWS THAT WERE NOT REFUSALS, AND ALL FIVE ARE CLOSED.
    //
    // Everything else on this page is something this compiler will not do.
    // These were things it DID, wrongly, without a word - found by running
    // every construct past the real toolchain as the control and comparing
    // the two answers rather than comparing ours against my own expectation.
    //
    // ALL FIVE CLOSED ON 2026-12-04, with G-56 in C, and what they cost is
    // worth reading together because it says something about this class of
    // defect. G-50 was one line removed, twice. G-56 was one call added.
    // G-51 was a fix that already existed in the file for the local version
    // of the same mistake, with its reasoning written out. G-49 and G-52 were
    // real absences - an initialiser thrown away, and a section this compiler
    // had never emitted. Not one of the five was hard; every one of them had
    // been shipping a wrong answer, which is the asymmetry principle 7 names:
    // a refusal costs a workaround and a wrong answer costs trust.
    //
    // THE ROWS STAY AND ARE ASKED EVERY RUN, by the same rule G-12, G-18,
    // G-22, G-27, G-60 and G-61 are: the comparison that found them is the
    // comparison that holds them closed.
    Gap {
        id: "G-49",
        section: "correctness that is not clean yet",
        says: "CLOSED, measured 2026-12-04: a C++ default member initialiser is honoured. \
`struct B { int a = 3; };` prints 3, where it printed whatever was in the stack slot - 32764 on \
the run that closed this row, 740348502 on an earlier one. WHAT IT TOOK: the `= 3` was parsed \
and then DROPPED, because the lowered member carried no initialiser field at all - so the first \
half was keeping it, and the second half was noticing that `struct B { int a = 3; };` declares \
no constructor and needed none by every reason the generator knew: no base, no vtable, no \
member that is itself a class. There was nowhere for `= 3` to run even once the field held it. \
A member with an initialiser is now a reason to generate one on its own. The initialiser is \
turned into the same `(name, args)` pair a written initialiser list produces, so `int a = 3;`, \
`int a{3};` and `T a(x, y);` are one case and the member is built by the code that was already \
there - and a constructor that NAMES the member still wins, which is the language's rule and \
falls out of appending rather than overriding",
        probe: "a struct with an initialised member, compiled and RUN against g++'s answer. \
Still asked every run, by the same rule G-12, G-18, G-22, G-27, G-60 and G-61 are",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-50",
        section: "correctness that is not clean yet",
        says: "CLOSED, measured 2026-12-04: C++ destructors run in reverse declaration order. \
Two objects in one scope print `~2 ~1`, which is g++'s answer and the order the language \
guarantees. WHAT IT TOOK: ONE LINE REMOVED, TWICE. `run_dtors` reverses the list it is given, \
and the `return` path and the `break`/`continue` path each reversed it again before handing it \
over - two reversals, cancelling, giving declaration order. Nothing refused it because both \
orders are well-formed code. The invariant is now written on `run_dtors` itself: it is given a \
scope in DECLARATION order and reverses it, and a flattened list of open scopes reversed once \
is still right for nested scopes",
        probe: "two scoped objects whose destructors print, the order compared with g++'s",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-51",
        section: "correctness that is not clean yet",
        says: "CLOSED, measured 2026-12-04: a C++ reference member is bound and read. \
`struct S { int &r; S(int &x) : r(x) {} };` prints 7 through `s.r`. WHAT IT TOOK: the identical \
mistake a reference LOCAL had already been fixed for, one level up, with the fix's own reasoning \
sitting in the file - `local_place` dereferences a reference's slot and says in as many words \
that storing through it once wrote sixteen bytes into a caller's stack frame. `field_place` did \
not dereference, so two things were wrong at once: `: r(x)` stored the address THROUGH an \
uninitialised pointer instead of into the slot, and every read of `s.r` gave the low half of an \
address. Both halves had to move together, because a member and a local differ in where the \
storage is and in nothing else. A reference cannot be rebound, so the constructor was the only \
place the binding could ever have happened",
        probe: "a struct with a reference member, compiled and RUN against g++'s answer",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-52",
        section: "correctness that is not clean yet",
        says: "CLOSED, measured 2026-12-04: a namespace-scope object's constructor runs before \
`main`. A file-scope `S g;` whose constructor sets a field to 7 prints 7, where it printed 0. \
WHAT IT TOOK: THIS COMPILER HAD NEVER EMITTED AN `.init_array` ENTRY, while `crate::elf` had \
been gathering them from other people's objects all along. So the C tree gained a list of \
symbols to call before `main`, `crate::cc::x86` emits them as pointers in a \
`.section .init_array,\"aw\",@init_array`, and the C++ lowering synthesises one function per \
translation unit - `_GLOBAL__sub_I_<name>`, the ABI's own spelling, so an `nm` listing reads \
the way a person expects - that constructs each object in declaration order. AND THE REFUSAL \
THAT WAS SUPPOSED TO COVER THIS MISSED IT: it was written for the case that HAS an initialiser, \
`S g(3);`, so `S g;` fell straight through it and was left as zeroes with nothing said - a \
file-scope object lives in `.bss`, so zero is a value the program can use. STILL MISSING, by \
name: nothing runs these objects' DESTRUCTORS, which needs `.fini_array` or a `__cxa_atexit` \
registration. Construction had to come first, because an object that was never built cannot be \
destroyed",
        probe: "a global object with a constructor, compiled and RUN against g++'s answer",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-53",
        section: "correctness that is not clean yet",
        says: "CLOSED, measured 2026-12-04: both programs run and print the answer on the real \
.NET runtime. WHAT IT TOOK, and the two halves had nothing to do with each other. THE STRUCT \
was three faults in a row, each hidden behind the one in front: `stfld` takes an object \
reference or a managed pointer and NOT a value type instance - unlike `ldfld`, which is why \
reading `p.A` worked and writing it did not - so the store now goes through `receiver`, which \
already existed for exactly this; then every `struct` DECLARED IN THIS MODULE was written as \
`CLASS` in every signature, because the check that says a value type must be spelled \
`VALUETYPE` was applied to types from other assemblies and never to our own; then the TypeDef \
still extended `System.Object`, which the runtime reports as `value type mismatch` - a struct \
extends `System.ValueType`, sealed, and that is what MAKES it one. Each fix turned the \
exception into the next one, which is what three faults in a row look like from outside. THE \
COLLECTION INITIALISER was one fault: the parser read `{ 3, 4 }` and the binder dropped it, \
because there was no way to say `t = new List<int>(); t.Add(3); t.Add(4); t` - statements and \
then a value - where the grammar has an expression. `BExpr::Seq` is that shape, carrying \
STATEMENTS and not expressions, which is the difference between a program and an \
`InvalidProgramException`: whether an expression leaves a value on the CIL stack is not its \
type's business, since an assignment's type is what was assigned and it pushes nothing. The \
object form, `new P { A = 3 }`, is the same lowering told apart by the item being an \
assignment. FOUND AND NOT FIXED, by name: an enum here is a class with static literal fields. \
A CLR enum extends `System.Enum` and carries an instance field called `value__`, and this \
compiler emits neither, so writing `VALUETYPE` in an enum's signature would break it rather \
than fix it. That is its own piece of work and it is not this row's",
        probe: "both programs emitted and RUN on the real .NET runtime",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- §5 the principles
    Gap {
        id: "G-54",
        section: "the gap between a compiler and a better compiler",
        says: "CLOSED, measured 2026-12-06: libuv's OWN test suite is built and run by this \
compiler, and it agrees with the control case for case - 226 of 226 source files compiled by \
both, 490 of 545 cases passed by both, and NOT ONE CASE DIFFERING. The suite is 36 library \
sources and 190 test sources out of the reference corpus, with a TAP plan and a runner other \
people wrote, so nothing is downloaded and the version is the one the corpus pins; the file \
lists are read out of libuv's own CMakeLists rather than guessed, and the library is built as an \
ARCHIVE the way their build builds it. THE CONTROL RUNS FIRST AND ITS OWN NUMBER IS NOT ZERO: 55 \
of its 545 cases fail on this machine for both compilers - a pipe bind over DrvFs, udp binds, \
/proc readings - so a gate demanding zero would be a gate nothing passes and would say nothing \
about us. THREE DEFECTS IT FOUND, every one of them a program this tree could have written on \
any day since the C front end existed, and none of which occurred to anybody here. A TENTATIVE \
DEFINITION AFTER AN `extern` DECLARATION emitted nothing: C11 6.9.2 makes a file-scope \
declaration with no storage class and no initialiser a definition, and only `extern` on THAT \
declaration stops it - so `extern char ep[4096];` in a header and `char ep[sizeof(ep)];` in the \
.c file, which is how `test/runner.c` defines `executable_path`, compiled without a word and \
produced `U ep` where gcc gives `B ep` of 0x1000. All 545 cases failed at the link on `2 \
symbol(s) nothing defines`. It was not about arrays or about `sizeof`: `extern int a; int a;` \
went the same way, and the same file without the `extern` line was always right, which is why \
447 programs that declare each global once never saw it. EVERY SYMBOL WE WROTE WAS `NOTYPE \
size=0` where gcc writes `OBJECT` or `FUNC` with the real size - measured over eight globals, \
seven to seven - because `cc::x86` wrote `.type` for functions only and never `.size`, and the \
assembler had `.size` on its read-and-dropped list. Both are carried now, a function's length as \
`.-NAME` because no generator can know it before the code is encoded. AND A NON-ASCII BYTE IN A \
STRING LITERAL WAS WRITTEN TWICE: the lexer pushed each source byte as a Unicode scalar and the \
`String` holding the token encoded it as UTF-8 again, so `c3 9f` came out `c3 83 c2 9f`. \
`idna_toascii` asked for a domain encoded and got 19 bytes where 17 is right; `wtf8` measured 34 \
UTF-16 units for a buffer of 32. Fixing it moved a second answer - a non-ASCII CHARACTER \
constant - so that is packed from the source bytes now, as the control packs it. AND ONE THING \
IT FOUND THAT WAS NOT OURS, which is the whole argument for a control. Two cases timed out for \
us and passed for the control, and ours was not spinning: sampled in `D` state in \
`p9_client_rpc`, doing far more I/O, and finishing correctly in 31 seconds. The cause is in \
libuv and is deliberate - `uv__preadv_or_pwritev` looks `pwritev64` up with `dlsym(RTLD_DEFAULT, \
...)` and falls back to one `pwrite` PER BUFFER when it is not found, which in a statically \
linked program it never is, so 54,321 buffers become 54,321 writes over 9P instead of 54. \
Relinking the CONTROL's own objects `-static` settled it: 31.21 seconds for the control against \
31.32 for ours, where the dynamic control takes 0.072. `uv__fs_buf_offset` and `uv__getiovmax` \
had both already agreed byte for byte. The suite links the control `-static` now, because \
`crate::elf` links static glibc and two binaries that differ in that are not the same program. \
FOUR MISTAKES IN THE PROCEDURE ITSELF, each of which compiled and would have been read as a \
compiler result: a hand-written list of the sources a Linux build leaves out that kept \
`posix-poll.c`, which is the backend for platforms without epoll; an anchor that read the \
BENCHMARK list and left the link short of `run_benchmark_sizes`; one flat object list instead of \
an archive, which gave `multiple definition of uv__utf8_decode1` where libuv's own build simply \
leaves the member unused; and the system include path left off the command line, which answered \
4 of 226 with `errno.h: no such file on the include path` - gcc finds its own headers whether or \
not you tell it where they are, so only our side could show that one",
        probe: "libuv's own suite is BUILT AND RUN, by the control and by us, in one run on one \
machine, and the two results are compared - every file the control compiled we compile, every \
case it passed we pass. The probe runs it rather than asking the register for a row that \
mentions an outside suite, which is what the old one did: a register entry is a claim that a \
suite is run and not the suite running. It is the slowest probe in the file by a wide margin - \
452 compiles and two runs of a 545-case suite - and whether that suite is GREEN is its own row \
in the suite register, because a row that asks something other than what it says is the defect \
this register exists to prevent",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-55",
        section: "the gap between a compiler and a better compiler",
        says: "CLOSED, measured 2026-12-04: `librarian query <file> --at line:col` answers \
about one position - which top-level declaration covers it, that declaration's own key, \
whether it is published, and what it mentions - and exits zero. `crate::surface` already \
computed every one of those per declaration; what did not exist was a way to ask about one, \
which is the difference between a compiler an editor can ask and a compiler a Makefile can \
run. THE EXTENT IS BETWEEN NEIGHBOURS AND SAYS SO: a surface row carries the line a \
declaration starts on and no end, because nothing until now needed one, so a declaration runs \
to the line before the next and the answer prints that extent rather than giving a name with \
no span. It is wrong in one direction only - a position in blank space after a declaration is \
attributed to it. A COLUMN IS REPORTED AND NOT USED, because nothing in a surface is finer \
than a line and a column that changed the answer would be a precision this cannot back. A \
zero is refused rather than clamped: a caller that computed one has an off-by-one, and a \
clamped answer would hide it",
        probe: "the binary is asked for the editor-facing query the architecture describes, \
and the command has to exit zero",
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
        says: "CLOSED, measured 2026-12-04: the C comma operator yields its right operand. \
`int i = 7; int j = (5, i);` prints 7, the control's answer, where it printed a stack slot \
nobody wrote - 624517932 on the run that found it. WHAT IT TOOK: ONE CALL ADDED. The comma's \
right operand was the only operand in this front end that did not go through `rvalue`, which \
is what wraps a place in a load - 45 other sites called it and `expression` did not. So the \
value of `(5, i)` was the ADDRESS of `i`, truncated to an int and stored. C11 6.5.17p2 says \
the result is the right operand's VALUE and that a comma expression is never an lvalue, so \
the load belongs exactly there, where the place is still in hand. WHY NOTHING HAD NOTICED: an \
integer literal is not a place and needs no load, so `(3, 7)` and `(i, 5)` were right; a comma \
in a `for` header has its value discarded, so that was right too. Only a READ on the right \
was wrong, and 394 programs and a real libuv compile never wrote one. AND THE ROW NOW HAS A \
QUESTION THIS HOST CAN ASK: the comparison against gcc is the right question and Windows has \
no gcc, so it failed as UNASKED here while the defect was visible in the assembly for nothing \
- `cc -S` is the whole pipeline except the assembler. A wrong answer that can be asked for \
free should not wait for a distro",
        probe: "the program run through both compilers and the two answers compared - and, on \
a host with no control compiler, `cc -S` asked whether the comma's right operand is loaded \
at all, which is the same code generation one step short of running it",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-57",
        section: "the assembler, the linker and the host",
        says: "CLOSED, measured 2026-12-04: both routes build and RUN a program from two units, \
one calling the other. Was: two sources on one command line were refused as `more than one \
input file` and so were two objects, so neither route a Makefile uses existed and every program \
this compiler could build was one file long. What it took: the argument loop takes as many \
inputs as the command line names and records, AS IT READS THEM, which arguments were inputs and \
which were `-o` and `-c` - so a per-unit compile hands on the flags exactly, rather than \
recovering them afterwards by comparing strings, where an `-I` whose value happened to equal a \
source name would have been dropped silently. A command line with more than one input is then a \
CALLER of the one-unit path and not a branch inside it: `multi` compiles each source by calling \
the driver again with one source, and links the list. The two routes end in the same call to \
the same linker with the same objects, which is what makes the first one correct. THE ORDER OF \
THE LIST IS THE COMMAND LINE ORDER, including an object written between two sources, because \
that order decides which definition of a duplicated symbol a linker takes. `-o` with several \
inputs and `-c`, `-S` or `-E` is refused in nearly the control`s own words: one name cannot \
hold two results. The per-unit compiles run IN THIS PROCESS, so the memory figure is printed \
once at the end rather than once a unit, where it would be the same growing peak twice",
        probe: "two units, one calling the other, by BOTH routes and both programs RUN - two \
sources together, then an object each and the two objects linked - and `-c` over two sources \
writing two objects, and one `-o` over two being refused",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-58",
        section: "the three real compilers",
        says: "CLOSED, measured 2026-12-04: 1,000 levels of nesting read, and past that a \
refusal that names the file, the line and the limit - on all three front ends that read real \
source. It took two things, and a limit alone would have been the wrong one. MEASURED on \
Windows' one-megabyte main thread: 160 levels survived and 180 did not, so a level of this \
recursion costs near six kilobytes of frame, and a ceiling low enough for one megabyte would \
be about 150 - a compiler that refuses what every other compiler takes. So `crate::STACK` \
gives the work 64 MiB of its own and the ceiling is set inside that with a factor of ten to \
spare. The guard is two counters, at the two places the recursion turns: a parenthesis goes \
expression-unary-primary-expression and a block goes statement-compound-item-statement, so two \
guards cover both directions rather than forty. AND THE OTHER TWO PARSERS HAD THE SAME DEFECT \
TEN TIMES FURTHER OUT: C++ and C# took 2,000 levels on the new stack and died silently at \
20,000, which is why the ceiling is in all three and the probe asks all three",
        probe: "400 nested parentheses and 400 nested blocks, open on a signal, a silence or a \
hang - AND 5,000 levels, which must come back refused by name on c, c++ and c#, because a \
compiler that refuses everything deep has not closed this row either",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-59",
        section: "the gap between a compiler and a better compiler",
        says: "CLOSED, measured 2026-12-04: an ordinary compile reports its own peak resident \
set, and `librarian cc -S` over this tree's calculator reads `memory peak_kib=5864`. ON BY \
DEFAULT, which is a decision against gcc's habit - gcc has `-fmem-report` and keeps it off - on \
the grounds that a figure nobody is looking at is a figure nobody notices growing; \
`--no-memory-report` turns it off for a harness that diffs output line for line. THE PEAK AND \
NOT THE CURRENT SIZE, because what has to fit when four compilers run at once is the \
high-water mark, and a figure read at the end of a run is the smallest number the run ever had \
that was still true. Both hosts keep the mark themselves - Linux publishes VmHWM in \
/proc/self/status, which is the same measurement /usr/bin/time -v reports as maximum resident \
set size, and Windows keeps PeakWorkingSetSize, read here through the K32-prefixed alias that \
lives in kernel32 so the binary needs no second import library. AND WHAT THIS FOUND: a peak \
only grows, so a process that measures the machine before it compiles anything reports the \
ASSESSMENT's peak - 530,264 KiB against a compile's 5,864 - which is why `librarian schedule` \
and `librarian cost` report no footprint of their own and point here instead",
        probe: "a real unit compiled, our output searched for a memory figure, and the \
control's peak resident set measured beside it",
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
    // ------------------------------------------------- §5 and §1 again, 2026-12-07
    //
    // THREE ROWS ADDED BECAUSE OF A FAILURE IN SOMEBODY ELSES TREE. A bug in
    // ggml made its GPU path about twenty-five times slower, and no command in
    // this project would have printed a different number for it. That is not
    // an open row going unfixed - it is a question that was never in the
    // register, which the page calls the worse of the two. The three below are
    // the question split into the parts that can each be asked on this
    // machine: is there a figure that moves, is the dialect even read, and is
    // there any real source to ask about.
    Gap {
        id: "G-62",
        section: "the gap between a compiler and a better compiler",
        says: "every cost figure this project prints is about the BUILD and none about what the built \
code does when it runs. MEASURED 2026-12-07, and the row exists because of somebody \
elses tree: a bug in ggml made its GPU path about twenty-five times slower and nothing \
here would have printed a different number for it. Two revisions of one source, ONE \
CONSTANT APART, giving the identical answer: compiled by our own code generator and \
run on this machine, the first takes 11 ms and the second 414 to 448 ms, about 38x. \
librarian cost - the only cost command this project has - reports 161 bytes and 924 us \
for the fast revision and 163 bytes and 898 us for the slow one, so the one figure \
that moved went 2.8 percent the WRONG WAY. That is not a defect in the cost model: it \
predicts COMPILE microseconds from preprocessed bytes and says so in its own first \
line. The gap is that nothing predicts or measures the other thing at all. AND THE \
CEILING IS ALREADY HERE, WHICH IS WHAT MAKES THIS A GAP RATHER THAN A WISH: librarian \
assess measures this machines Iris Xe at 1.41 TFLOP/s FMA, 1.01 TFLOP/s half, 4.75 \
TOP/s int8 and 45.1 GB/s read, sustained at 94 percent, and the CPU beside it. What is \
missing is the ACHIEVED side - what a built program reaches against a ceiling this \
project already knows - and a 25x regression is exactly an achieved rate falling to \
four percent of it. G-34 counts the lines we emit and G-35 times two loops of our own \
against gcc, so both are about our output on a CPU and neither reads a third partys \
hot path",
        probe: "two revisions of one source whose answers are identical and whose runtimes differ by \
more than ten times, both built by this compiler and run; the probe asks whether ANY \
figure this tree prints about the two moves with the slowdown, and refuses to answer \
at all when the regression is not reproducible on the machine it is standing on",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-63",
        section: "the front ends",
        says: "no accelerator dialect is read, and the half that matters is not the refusal. MEASURED \
2026-12-07: a .cu holding __global__ and an add<<<16, 256>>> launch is refused as \
malformed C - expected ;, found void, with the caret under __global__ - naming neither \
CUDA nor the launch, and a .cl holding __kernel and __global goes the same way. A \
reader learns nothing from either. AND THE SILENT HALF IS WORSE: build-c routes by \
EXTENSION and its own rule is that .cpp, .cc, .cxx, .c++, .cp and .ii are C++ and \
everything else is C, so every .cu, .cl, .metal, .comp and .hip in a tree is handed to \
the C front end - and a host pass defines the qualifiers away, which is what a real \
build does. So a .cu whose __global__ is defined empty COMPILES: librarian cc -S \
emitted 2,023 bytes of x86-64 with the kernel as an ordinary host function and said \
nothing about the extension at all. Ten front ends and not one of them is CUDA, \
OpenCL, Metal, HIP, SYCL or a compute shader, which is where the work this project \
measures on a device is written",
        probe: "a .cu with a kernel and a launch, and a .cl with a kernel, each handed to cc: both \
must be refused BY NAME, naming the dialect, and a .cu whose qualifiers are defined \
away must not compile to host assembly",
        mark: Mark::Measured,
    },
    Gap {
        id: "G-64",
        section: "the front ends",
        says: "the corpus DOES hold accelerator source and not one line of it is read. MEASURED \
2026-12-07, and the measurement that put this row here was WRONG: it said the corpus \
held no .cu, .cuh, .cl, .metal, .comp or .hip at all, and the row's own probe found \
eight compute shaders the first time it ran - CmaskClear, ColorTransfer, \
MeshArguments, SampleCounter, SampleDumps and TextureDetile under \
reference/AnyPS5/core/libs/prx/libSceAgcDriver/Graphics/shaders, SampleArray and \
SampleLod under its tests/shaders. The search was mine and it was wrong, so the row \
now asks the question that was actually asked for: whether a real accelerator file out \
of somebody else's tree is read here. ALL EIGHT ARE REFUSED ON LINE 1 WITH `unknown \
directive #version`, which is the C preprocessor complaining about a token it does not \
know - a worse answer than a refusal, because it says the file is bad C when the file \
is not C at all. GLSL is what they are: `#version 450`, `layout(local_size_x = 8)`, \
`readonly buffer`, `uniform uimage2D`, `uint[](...)`. `.comp` is not in build-c's C++ \
list - .cpp, .cc, .cxx, .c++, .cp and .ii - so it is routed to the C front end by the \
rule that everything else is C, exactly as a .cu is. THIS IS THE REAL-TREE HALF OF THE \
ROW ABOVE and not a copy of it: G-63 asks whether a dialect is named, on files written \
here to ask it; this one asks it of the corpus, which is where this project's front \
ends are supposed to be measured. Nothing in the ten languages reads a shader, so \
closing this is a front end and not a decision about this disk",
        probe: "every .cu, .cuh, .cl, .metal, .comp and .hip in the reference corpus is handed to \
`librarian cc -S`; the row closes only when each one is either READ - a clean exit and \
assembly on disk - or refused by a message that names what it is, GLSL, SPIR-V, a \
compute shader, CUDA, OpenCL, Metal or HIP. A refusal that calls it bad C counts for \
neither. The probe refuses to answer, rather than closing, when the corpus holds no \
such file",
        mark: Mark::Measured,
    },
    // ------------------------------------------------- the artifact, over a real
    // program
    //
    // SPLIT OUT OF G-01 TO G-07 ON 2026-12-07, and the whole of why is in
    // `crate::reading`: those seven rows asked for a runnable artifact out of
    // a file that is a library six times in seven, which is a criterion a
    // CORRECT answer fails. They ask `librarian read` now and this row keeps
    // what they were carrying badly.
    Gap {
        id: "G-65",
        section: "the front ends",
        says: "MEASURED 2026-12-07, the day it was split out of G-01 to G-07: 0 OF 7, and the seven \
failures are not one kind. FOUR LANGUAGES HAVE A REAL PROGRAM IN THE CORPUS AND ALL \
FOUR ARE REFUSED. Rust: craft-launcher xtask/src/main.rs, 4 of 52 .rs files carry an \
fn main(, and it stops on a character literal is opened and never closed - a LEXER \
refusal, which is lower than anything G-01 is still reporting, so the Rust half of \
this row sits under its own front ends parser. Swift: xtool Sources/xtool/XTool.swift, \
9 of 156, expected print, found import - the same sentence G-02 carries, because a \
Swift programs top level begins with declarations whatever else it holds. Go: \
cmd/test2json/main.go, 171 of 6,595, func usage declares no result, and found { - the \
refusal G-03 itself carried until testdata left the candidate walk and its median \
moved. Python: AnyPS5 tools/stubgen.py, which is THE SAME FILE G-06 is measured over, \
because a Python module runs the moment it is imported - for that one language the two \
questions coincide, and the row says so rather than reporting a second answer as a \
second measurement. THE OTHER THREE HAVE NO PROGRAM TO BE ASKED ABOUT AT ALL, and that \
is half of this row rather than an excuse for it: no .java in AOSPs Dialer carries a \
static void main, because an Android application is started through components and not \
through a main; no .kt in the Kotlin standard library carries a fun main, because a \
standard library is the thing a program is written against; and no .ets in Huaweis SDK \
carries an @Entry, because that tree is declarations, which is G-07s second half. A \
test set with no runnable program of a language in it cannot answer this however good \
the compiler gets, which is G-08s lesson one level up. IT IS ONE ROW AND NOT SEVEN \
deliberately, which is the opposite of the choice G-01 to G-07 made: those are seven \
different parsers and this is one question about the end of the chain. It names every \
language that failed and which half failed, so it cannot go green on six of seven",
        probe: "per language, the median-sized corpus file that carries the languages OWN entry point \
- fn main for Rust and Kotlin, func main for Go, static void main for Java, @main for \
Swift, @Entry for ArkTS, and if __name__ for Python, which runs a module the moment it \
is imported - handed to emit, with the artifact required to exist and not merely be \
reported. The row closes only when all seven produce one, and names for each of the \
others whether the corpus held no such file or the compiler refused the one it held",
        mark: Mark::Measured,
    },
    // ------------------------------------- the question under all seven
    //
    // ONE ROW AND NOT TEN, which is the opposite of what G-01 to G-07 got
    // and for the opposite reason: those are seven different refusals on
    // seven real files, and a single row would have gone green the day six
    // of them were fixed. This is ONE question asked identically of all
    // ten - how much of your own grammar do you read - and its answer is
    // one fraction per language that the probe prints every run.
    Gap {
        id: "G-66",
        section: "the front ends",
        says: "the ten front ends read 54 of the 3,077 productions their own published grammars \
define, and 3,023 of those productions have no sample, so the figure is a FLOOR. \
MEASURED ON 2026-12-08 by librarian dictionary --verify, which runs all 124 samples \
through their front end and counts the productions a passing sample reaches: c 11 of \
126, c++ 12 of 410, c# 12 of 435, rust 2 of 351, swift 3 of 399, go 4 of 166, java 2 \
of 249, kotlin 3 of 468, python 2 of 192, arkts 3 of 281. THE DENOMINATOR IS NOT OURS, \
which is the whole point of the row: src/grammars.rs is generated by tools/grammars.py \
from N1570 Annex A, the C++ working draft grammar summary, ECMA-334 annex, the Rust \
Reference, the Swift book reference manual, the Go specification out of the toolchain, \
JLS chapter 19, the Kotlin specification ANTLR grammar and CPython python.gram, so \
every one of these fractions can be checked against a standard. WHY THE ROW EXISTS. \
This question had no answer in the tree at all: read and emit ask about a FILE, so the \
only way to learn what a front end accepts was to run it and see where it stopped - \
measuring the instrument by the weather. The first dictionary, written the same \
morning, counted its own 124 entries and reported rust 2 of 12, which reads as a sixth \
of Rust and was a denominator somebody thought of; two of its samples were also wrong \
about the LANGUAGE rather than about this compiler, which is what working from memory \
looks like when it fails. AND THE FLOOR IS TIGHT IN ONE DIRECTION AND LOOSE IN THE \
OTHER. For the seven small front ends it is nearly the truth, because they stop early \
enough that few samples reach anything. For C, C++ and C# it badly understates them: \
crate::cc reads most of C and the evidence is the 450 cases of src/cc/check.sh against \
the control, not this column. A production nobody has asked about counts as unread \
because this tree has no third colour, so the row closes only when every production of \
all ten has a sample that reads. ARKTS IS A COMMUNITY GRAMMAR AND SAYS SO: Huawei \
publishes none, so the 281 come from harmony-contrib/tree-sitter-arkts over the \
tree-sitter-javascript 0.23.1 base it extends. THE FIRST ATTEMPT USED THE TYPESCRIPT \
SPECIFICATION INSTEAD, archived at 1.8, which has no decorators and defers modules to \
ECMAScript - so @Entry, @State and an ES import named no production at all and 134 was \
a floor under a floor. The grammar was found because the row said out loud that there \
was none",
        probe: "librarian dictionary --verify: all 124 samples run through their front end, the \
productions of the ten published grammars that a passing sample reaches counted, and \
every stored mark compared with what just happened. RED unless all 3,077 are read. The \
marks are re-run rather than read, so this suite and cargo cannot give two answers",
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
/// `Mark::Read` stays legitimate and is not asserted about: ONE row is
/// witnessed by what this binary itself declares - G-43 - and no command on
/// this host can ask it any other way. It was three, then two: G-42 became a
/// measurement on 2026-12-05 and G-54 on 2026-12-06, when libuv's own test
/// suite was built and run by this compiler instead of the register being
/// asked whether such a thing existed. That is said out loud in that row and
/// in the suite.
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
