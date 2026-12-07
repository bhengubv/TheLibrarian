//! Emitter — the layer that produces what [`crate::linker`] and
//! [`crate::packager`] eat.
//!
//! Continuing the chain backwards from the processor. The linker eats objects;
//! the packager eats encoded methods. Both come from one kind of step: turn
//! our last internal form into **the target's instruction encoding**. That is
//! where the two branches converge, which is why this is one module and not
//! two.
//!
//! ## Two classes, one per consumer
//!
//! | class | hands on to | languages |
//! | --- | --- | --- |
//! | [`MachineCode`] | the Linker | C, C++, Rust, Swift, Go |
//! | [`VmBytecode`] | the Packager | C#, Java, Kotlin, ArkTS, Python |
//!
//! **GROUPED BY WHAT THE STEP HANDS ON, which is the axis the other two
//! modules use and the axis the first draft of this one got wrong.** That
//! draft had seven rows: one for x86, one for LLVM IR, one for Go's SSA, and
//! one each for CIL, JVM bytecode, Ark bytecode and `.pyc`. Every one of those
//! is a real distinction and none of them is a class here, for the same reason
//! Rust and Swift do not get their own linker:
//!
//! - **Whether machine code comes from our own x86 or from LLVM is a choice
//!   inside the first class.** Emitting LLVM IR hands the whole back end -
//!   register allocation, scheduling, object writing - to somebody else, and
//!   buys Rust and Swift at once. That is a serious decision and it is not a
//!   second kind of step.
//! - **CIL against JVM bytecode against Ark bytecode is the CONTAINER's
//!   distinction**, and `crate::packager` already carries it. Repeating it
//!   here would be two registers that can disagree.
//!
//! ## Where the assembler sits, since it is between the two layers
//!
//! `MachineCode` produces assembly TEXT. Turning that into an object is `as`,
//! an external platform tool, and it lives in [`crate::linker::assemble`]
//! beside `ld` - the two are declared by the caller, spawned the same way, and
//! their errors want the same reporting. The boundary is therefore: this
//! module produces the encoding, and the module below spawns the platform
//! tools that consume it.
//!
//! ## What is real here
//!
//! Both classes started with one implementation each and no module declaring
//! the layer: `cc::x86` emitting System V assembly for C and C++, and
//! `cs::cil` encoding CIL method bodies for C#, with the assembler step
//! sitting in the gap between them. Both classes are now written for all five
//! of their languages - `crate::x64` beside `cc::x86`, and `crate::jvm`,
//! `crate::arkbc` and `crate::pycode` beside `cs::cil` - and every one of the
//! ten has a front end in this tree feeding them.
//!
//! `MachineCode` is not a path beside the old one: `cc::driver` called
//! `x86::generate` directly and now calls it here. `VmBytecode` re-exports the
//! CIL encoder rather than wrapping it, for the reason given at that
//! re-export.

/// The encoding this class produces, and who consumes it.
pub trait Emits {
    /// The class, for a report and for the register.
    fn encoding(&self) -> &'static str;
    /// Which of the two final steps takes its output.
    fn hands_on_to(&self) -> &'static str;
    /// Whether this tree emits it today.
    fn emits_today(&self) -> bool;
}

/// Instructions for the processor, handed on to a linker.
///
/// Today this is our own x86-64 System V assembly, for all five: `cc::x86`
/// walks C's and C++'s resolved tree, and `crate::x64` reads the register form
/// that Rust, Swift and Go lower into. Whether to keep our own back end or
/// hand it to LLVM is still the choice inside this class, and it is now a
/// choice about cost rather than about reach.
pub struct MachineCode;

impl Emits for MachineCode {
    fn encoding(&self) -> &'static str {
        "machine instructions"
    }
    fn hands_on_to(&self) -> &'static str {
        "the Linker, as an object"
    }
    fn emits_today(&self) -> bool {
        true
    }
}

impl MachineCode {
    /// One translation unit's assembly text.
    ///
    /// Delegates to `cc::x86`, which is the implementation of this class.
    /// Takes C's own form rather than a universal one, for the reason
    /// `crate::packager` gives about module forms: MIR, SIL, SSA and a bound
    /// tree share no structure, and inventing something they all lower into
    /// would mean every language paying for a conversion only this file reads.
    pub fn generate(
        &self,
        unit: &crate::cc::ast::Unit,
        types: &crate::cc::ast::Types,
        src: &crate::cc::lex::Sources,
    ) -> Result<String, crate::cc::x86::Error> {
        self.generate_with(unit, types, src, false)
    }

    /// The same, told whether `-g` was given.
    ///
    /// THE LAYER CARRIES THE FLAG RATHER THAN READING IT. Debug information
    /// is a property of the compile, so the driver that parsed the command
    /// line hands it down; this class has no command line and must not guess
    /// from an environment variable, which is the ambient state G-24 was
    /// about.
    pub fn generate_with(
        &self,
        unit: &crate::cc::ast::Unit,
        types: &crate::cc::ast::Types,
        src: &crate::cc::lex::Sources,
        debug: bool,
    ) -> Result<String, crate::cc::x86::Error> {
        crate::cc::x86::generate_hardened(unit, types, src, debug, Default::default())
    }

    /// The same again, told which hardening flags were given - G-38.
    ///
    /// THE LAYER CARRIES THIS ONE TOO, for the reason it carries `-g`:
    /// `-fstack-protector-all` and `-fsanitize=address` change the code this
    /// class emits, the driver is the only thing with a command line to read
    /// them from, and a class that guessed from the environment would be the
    /// ambient state G-24 is about.
    pub fn generate_hardened(
        &self,
        unit: &crate::cc::ast::Unit,
        types: &crate::cc::ast::Types,
        src: &crate::cc::lex::Sources,
        debug: bool,
        harden: crate::cc::x86::Harden,
    ) -> Result<String, crate::cc::x86::Error> {
        crate::cc::x86::generate_hardened(unit, types, src, debug, harden)
    }

    /// The same again, told what `-O` asked for - G-29.
    ///
    /// THE LAYER CARRIES THIS ONE TOO, for the reason it carries `-g` and the
    /// hardening flags. The level reaches the generator rather than only the
    /// peephole pass because vectorising a loop is a decision about the tree
    /// and its types - which pointer came from which local - and the pass that
    /// reads the finished assembly cannot see any of that.
    pub fn generate_optimised(
        &self,
        unit: &crate::cc::ast::Unit,
        types: &crate::cc::ast::Types,
        src: &crate::cc::lex::Sources,
        debug: bool,
        harden: crate::cc::x86::Harden,
        opt: u8,
    ) -> Result<String, crate::cc::x86::Error> {
        crate::cc::x86::generate_optimised(unit, types, src, debug, harden, opt)
    }
}

/// Instructions for a virtual machine, handed on to a packager.
///
/// Today this is CIL for C#, JVM bytecode for Java and Kotlin, Ark bytecode
/// for ArkTS and CPython bytecode for Python - four encodings and one step.
/// Which container each ends up in is `crate::packager`'s distinction rather
/// than this one's.
pub struct VmBytecode;

impl Emits for VmBytecode {
    fn encoding(&self) -> &'static str {
        "virtual machine instructions"
    }
    fn hands_on_to(&self) -> &'static str {
        "the Packager, as encoded methods"
    }
    fn emits_today(&self) -> bool {
        true
    }
}

/// The CIL encoder, which is [`VmBytecode`]'s implementation today.
///
/// RE-EXPORTED RATHER THAN WRAPPED. `cs::cil::Emitter` is driven method by
/// method with the binder's own context either side of it, so there is no one
/// call to put a wrapper around - and a wrapper that existed only to be named
/// here would be a second name for the same thing and a place for the two to
/// drift. This module is the declared HOME of the stage; the code stays where
/// it works.
pub use crate::cs::cil::Emitter as CilEncoder;

/// One encoding, declared, with the languages that arrive at it.
pub struct Encoding {
    /// What [`Emits::encoding`] returns.
    /// THE ROW'S OWN SHORT NAME, STATED RATHER THAN INFERRED.
    ///
    /// `stages` used to derive this by searching `hands_on_to` for the word
    /// "machine", and the stack row's hand-off reads "the Emitter's
    /// virtual-machine class" - which contains it. So the stack row printed
    /// `register`, and had done since the module was written. A label worked
    /// out from a sentence is wrong the first time somebody edits the
    /// sentence.
    pub tag: &'static str,
    pub name: &'static str,
    /// Which final step consumes it.
    pub hands_on_to: &'static str,
    /// Languages whose build passes through it, as this tree understands them.
    /// Not a claim that this tree emits for all of them.
    pub languages: &'static [&'static str],
    /// What implements it here, or what would have to.
    pub implementation: &'static str,
    /// Whether this tree emits it today.
    /// Whether this tree produces this today, anywhere.
    pub implemented: bool,
    /// WHICH LANGUAGES OF `languages` THIS IS ACTUALLY WRITTEN FOR.
    ///
    /// The row's `languages` is the scope of the hand-off - who shares this
    /// step - and it was being read as a claim about what is done. It is not
    /// the same list, and until this field existed nothing could tell them
    /// apart: one boolean turned ten languages' worth of scope into the word
    /// "ours" on screen for three languages' worth of code.
    pub ours_for: &'static [&'static str],
    /// How much of the step is ours, with the gap named. Same three-way answer
    /// `crate::linker::PROTOCOLS` carries, for the same reason.
    pub done: crate::linker::Done,
    /// The decision inside this class that is not a class of its own.
    pub inside_choice: &'static str,
}

/// THE TWO ENCODINGS, DECLARED, SO THAT THE MAP IS IN THE CODE.
///
/// Same reason as [`crate::linker::PROTOCOLS`] and
/// [`crate::packager::CONTAINERS`]: the chain backwards from the processor is
/// a real piece of design, and a map nobody can check cannot be wrong in a way
/// anything notices. `librarian stages` prints all three registers together.
pub const ENCODINGS: &[Encoding] = &[
    Encoding {
        tag: "machine",
        name: "machine instructions",
        hands_on_to: "the Linker, as an object",
        languages: &["c", "c++", "rust", "swift", "go"],
        ours_for: &["c", "c++", "rust", "swift", "go"],
        done: crate::linker::Done::Ours,
        implementation: "two encoders for one target. cc::x86 walks a \
C-shaped resolved tree and emits as it goes, which is why the key for a unit \
comes out of the same parse as the object - src/cc/check.sh compiles and RUNS \
394 programs through it. crate::x64 reads \
crate::lowering::RegisterProgram instead, which is the shape this row has \
described since the chain was written down and nothing produced; \
tools/emitter.sh assembles and links its output and the machine runs it. ONE \
ENCODER SERVES RUST, SWIFT AND GO because there is one target, the same way \
one serves Java and Kotlin on the row below - and all three are now COMPILED \
here before they reach it: crate::rustfe, crate::swift and crate::go each read \
their own language and each decides something the others do not, which is what \
makes them three questions rather than one encoder run three times",
        implemented: true,
        inside_choice: "OUR OWN BACK END OR LLVM'S. Emitting LLVM IR instead \
would hand register allocation, scheduling and object writing to somebody else \
and buy Rust and Swift at once; emitting our own keeps the whole back end and \
the whole cost. A serious decision, and not a second kind of step - which is \
why it is recorded here rather than made into a class",
    },
    Encoding {
        tag: "vm",
        name: "virtual machine instructions",
        hands_on_to: "the Packager, as encoded methods",
        languages: &["c#", "java", "kotlin", "arkts", "python"],
        ours_for: &["c#", "java", "kotlin", "arkts", "python"],
        done: crate::linker::Done::Ours,
        implementation: "four encodings and three new encoders beside \
cs::cil: crate::jvm for Java and Kotlin, crate::arkbc for ArkTS, \
crate::pycode for Python. Each reads crate::lowering::StackProgram and \
produces that machine's instructions, and tools/emitter.sh runs the result on \
the real runtime - the JVM, the Ark virtual machine and CPython each execute \
a program whose answer they compute. AND ALL FOUR ARE NOW LOWERED HERE: \
crate::java, crate::kotlin, crate::arkts and crate::python each read their own \
language into crate::lowering::StackProgram, so the gate no longer supplies \
the program the way tools/layer.sh supplies objects. ArkTS and Python are the \
pair that proves the rows are about languages: `+` coerces a number in one and \
is refused in the other, on the same characters",
        implemented: true,
        inside_choice: "WHICH VIRTUAL MACHINE. CIL, JVM bytecode, Ark bytecode \
and CPython bytecode are four encodings and one step; which container each \
ends up in is crate::packager's register, and repeating it here would be two \
registers that can disagree",
    },
];

/// Every class, in the order [`ENCODINGS`] declares them.
pub fn all() -> Vec<Box<dyn Emits>> {
    vec![Box::new(MachineCode), Box::new(VmBytecode)]
}

// ----------------------------------------------------------- `librarian emit`

/// THE PROGRAM EVERY ROW OF THE GATE COMPILES.
///
/// One expectation for all ten: the program prints `librarian 7` on standard
/// output. `3 + 4` rather than `7` so the row cannot pass by printing a
/// constant somebody typed into a container - the arithmetic has to survive
/// the emitter.
pub const EXPECTED: &str = "librarian 7";

/// The C program, for the row that has a C front end.
/// NO HEADER, AND THAT IS NOT LAZINESS. This compiler has no built-in
/// system include path on purpose - `cc::driver` says a path that changes
/// the result is a declared fact and not ambient state - so `#include
/// <stdio.h>` makes the row fail on where the host keeps its headers,
/// which is a question about the preprocessor's search path rather than
/// about the emitter. A declaration is legal C and keeps the row about
/// its own layer.
const C_SOURCE: &str = concat!(
    "int printf(const char *, ...);\n",
    "int main(void){printf(\"librarian %d\\n\", 3+4);return 0;}\n"
);

/// The C++ program.
///
/// A CONSTRUCTOR AND A MEMBER INITIALISER, so the row is about C++ rather
/// than about C with another extension. The first version was the C program
/// with `extern "C"` on the declaration, which asked whether the C++ front
/// end can compile C - and a row that cannot be told from the one above it
/// is not a test for its language.
///
/// `extern "C"` on `printf` stays, because without it the call is mangled
/// and the linker goes looking for a `printf` nobody defines.
const CXX_SOURCE: &str = concat!(
    "extern \"C\" int printf(const char *, ...);\n",
    "struct Sum { int v; Sum(int a, int b) : v(a + b) {} };\n",
    "int main(){Sum s(3, 4);printf(\"librarian %d\\n\", s.v);return 0;}\n"
);

/// The C# program, for the row that has a C# front end.
const CS_SOURCE: &str =
    "using System; class P { static void Main() { Console.WriteLine(\"librarian \" + (3+4)); } }\n";

/// Encode a register-form program, assemble it, and link it.
///
/// The two steps after this layer are the platform's assembler and our own
/// linker - the same pair `cc::driver` takes after `cc::x86`, which is what
/// makes this the emitter's row rather than the linker's.
fn emit_machine_code(
    program: &crate::lowering::RegisterProgram,
    out: &std::path::Path,
) -> Result<(), String> {
    use crate::linker::Linker as _;

    let asm = crate::x64::encode(program)?;
    // A NAME PER CALL, NOT PER PROCESS. `cargo test` runs its tests in
    // parallel THREADS of one process, so a temporary named only after the
    // process id is the same path for every language at once: three tests
    // wrote one `.s` and deleted each other's. The counter makes the name
    // unique within the process and the id unique between them.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nth = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stem = format!("librarian-emit-{}-{nth}", std::process::id());
    let s = std::env::temp_dir().join(format!("{stem}.s"));
    let o = std::env::temp_dir().join(format!("{stem}.o"));
    std::fs::write(&s, &asm).map_err(|e| format!("{}: {e}", s.display()))?;
    // DECLARED RATHER THAN ASSUMED, which is what `cc::driver` next door has
    // always done with the same two programs.
    let (as_tool, as_flags) = crate::linker::platform_assembler();
    // ELF, because this path is the ASSESSMENT harness and the host it runs
    // on is Linux or Windows. A Mach-O here would be an object nothing on
    // this bench can link - see G-43 and `cc::driver::our_target`.
    let assembled =
        crate::linker::assemble(&as_tool, &as_flags, &s, &o, crate::asm::Format::Elf);
    let _ = std::fs::remove_file(&s);
    assembled?;

    // AND THE LINKER'S FLAGS, which `Job` has always honoured - it puts them
    // before the objects - and which this passed as empty. On a host whose
    // linker is a cross compiler, `--target=` and `--sysroot=` go here or the
    // link cannot be made at all.
    let (cc_tool, cc_flags) = crate::linker::platform_linker();
    let job = crate::linker::Job {
        objects: vec![o.clone()],
        output: out.to_path_buf(),
        tool: cc_tool,
        flags: cc_flags,
        pie: false,
        shared: false,
    };
    // OURS WHERE OURS CAN DO IT, the same split `cc::driver` makes.
    let linked = if cfg!(target_os = "linux") {
        crate::linker::OwnLinker.link(&job)
    } else {
        crate::linker::SystemLinker.link(&job)
    };
    let _ = std::fs::remove_file(&o);
    linked
}

/// Why a row cannot identify its language.
///
/// NOT "there is no emitter". There is one, it works, and its own tests say
/// so. What is missing is anything that makes the row a question about THIS
/// language rather than about an encoder it shares with the row beside it -
/// which is a lowering, and a binder and a parser behind that.
///
/// The distinction decides where the work goes. A missing encoder is closed
/// by writing an encoder; this is closed by writing a front end, and
/// reporting the first when it is the second sends somebody to do work that
/// is already done.
fn not_this_language(language: &str, artifact: &str, shared_with: &str) -> String {
    format!(
        "nothing here produces a {language} program. This row would encode \
{artifact}, and {shared_with}. So it would run the same encoder on the same \
program as the row beside it, and the gate would count one question as two. \
What closes it is a lowering from {language} into the form the encoder \
reads, and a binder and a parser behind that - the layer below this one. The \
encoder is not the gap: it is written and tested, and tools/layer.sh links \
and runs what it produces"
    )
}

/// Compile a demo program through the front end that exists, into `out`.
fn through(
    source: &str,
    ext: &str,
    out: &std::path::Path,
    run: fn(&[String]) -> Result<(), String>,
    extra: &[&str],
) -> Result<(), String> {
    let src = std::env::temp_dir().join(format!(
        "librarian-emit-{}.{ext}",
        std::process::id()
    ));
    std::fs::write(&src, source).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut args: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
    args.push(src.display().to_string());
    args.push("-o".into());
    args.push(out.display().to_string());
    let r = run(&args);
    let _ = std::fs::remove_file(&src);
    r
}

/// `librarian emit <language> -o <out>` - the Emitter layer's own command.
///
/// Reached from `tools/emitter.sh`. Every row of that gate goes through here,
/// so the table shows which languages have an emitter and which refuse, in
/// one shape rather than ten.
///
/// WHERE A FRONT END EXISTS, THIS USES IT. The gate's input is otherwise a
/// lowered form built by the caller - the layer above this one is stubbed, the
/// same way `tools/layer.sh` stubs the layer above the linker by taking
/// objects from `gcc`, `rustc`, `swiftc` and `go tool compile`. But a row
/// should use the strongest input available to it, and for C, C++ and C# that
/// is the real front end in this tree.
/// AND IT TAKES A REAL SOURCE FILE NOW. `source` is the text of a file the
/// caller named; `None` keeps the snippet beside each front end, which is what
/// `tools/emitter.sh` asks for.
///
/// WHY THAT MATTERED. Every front end here already had `compile(text)`, and
/// seven of the ten languages could only ever be handed a constant written
/// beside the encoder - Rust's is `println!("librarian {}", 3 + 4)`. So the
/// gate could be ten green rows while nothing in the tree had read a line of
/// anybody's Rust, Swift, Go, Java, Kotlin, Python or ArkTS. Ten rows about
/// ten snippets is not ten languages, and the only way to find out what these
/// front ends do not cover is to give them somebody's real program.
pub fn emit_cmd(
    language: &str,
    out: &std::path::Path,
    source: Option<&str>,
) -> Result<(), String> {
    emit_cmd_with(language, out, source, &[])
}

/// The same, with flags to hand the front end.
///
/// THE INCLUDE PATH IS THE WHOLE REASON THIS EXISTS, and it is G-15. `emit`
/// used to call the C-family drivers with the source and `-o` and nothing
/// else, so every flag a caller gave it was dropped - and the first thing a
/// real C or C++ file needs is somewhere to find `<stdio.h>`. Through this
/// entry point, the one the ten-language gate calls, every real file died on
/// line 1 with `stdio.h: no such file on the include path`, while
/// `librarian cc` with the same flags compiled it.
///
/// IT IS FORWARDED AND NOT GUESSED. `src/cc/sysinclude.sh` says why at
/// length: a distribution puts the multiarch headers in one place and gcc's
/// own `stddef.h` inside the gcc installation, which moves with every
/// release, so the list is read from the toolchain standing next to us and
/// handed over as declared facts on a command line. Never from the
/// environment - `crate::identity`'s rule is that a toolchain path which
/// affects the result is a fact in the key rather than ambient state, and a
/// compiler that went looking for `/usr/include` by itself would be reading
/// ambient state and keying nothing.
/// The word after `name` in a flag list, for the two-word flags.
fn flag_after<'a>(extra: &'a [&'a str], name: &str) -> Option<&'a str> {
    extra
        .iter()
        .position(|f| *f == name)
        .and_then(|i| extra.get(i + 1))
        .copied()
}

pub fn emit_cmd_with(
    language: &str,
    out: &std::path::Path,
    source: Option<&str>,
    flags: &[String],
) -> Result<(), String> {
    let extra: Vec<&str> = flags.iter().map(String::as_str).collect();
    match language {
        "c" => through(source.unwrap_or(C_SOURCE), "c", out, crate::cc::driver::run, &extra),
        "c++" | "cpp" | "cxx" => through(
            source.unwrap_or(CXX_SOURCE),
            "cpp",
            out,
            crate::cxx::driver::run,
            &extra,
        ),
        "c#" | "cs" => {
            through(source.unwrap_or(CS_SOURCE), "cs", out, crate::cs::driver::run, &extra)
        }
        // A ROW HAS TO TELL ITS LANGUAGE FROM THE ONE BESIDE IT.
        //
        // These three passed, through `crate::x64`, on a program this tree
        // builds. The encoder is real and what it produces runs - but all
        // three rows ran the SAME program through the SAME encoder, so the
        // table showed three green rows and one question, and the gate
        // counted them as three. A total silent about its own subject is the
        // thing this project has a rule against.
        // GO HAS A FRONT END NOW. Its `+` refuses to mix a string and a
        // number where Java's joins them, on the same characters - which is
        // what makes this a question about Go.
        "go" => {
            let text = source.unwrap_or(crate::go::DEMO);
            let program = crate::go::compile(text)?;
            // A `.a` IS AN ARCHIVE AND NOT AN EXECUTABLE - G-48. `go tool
            // compile -o x.a` writes Go's own object format inside an `ar`
            // archive, and the extension is how that is asked for here too:
            // the same program, through the same front end, to the container
            // a `go build` reads rather than to a binary of its own.
            if out.extension().is_some_and(|e| e == "a") {
                // THE TOOLCHAIN'S OWN HEADER STRING, which `cmd/link`
                // compares as text. See crate::gowrite::HEADER.
                // THE TARGET'S OPERATING SYSTEM IS A FLAG, not the host's
                // and not the environment's. This binary runs on Windows and
                // the suite that links what it writes runs in the distro, so
                // the one word the two linkers disagree about has to be
                // sayable: `--go-os linux`. `--go-header` replaces the whole
                // line, which is what another toolchain version needs.
                let header = match flag_after(&extra, "--go-header") {
                    Some(h) => h.to_string(),
                    None => crate::gowrite::header(
                        flag_after(&extra, "--go-os").unwrap_or(crate::gowrite::host_os()),
                    ),
                };
                // The file the line table names. The front end requires
                // `package main`, so the package is not a question.
                let file = flag_after(&extra, "--go-file")
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        format!(
                            "{}.go",
                            out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
                        )
                    });
                let (bytes, symbols) =
                    crate::gowrite::archive_for(&program, "main", &file, &header)?;
                std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
                println!(
                    "wrote {} - {} bytes, a Go archive whose `_go_.o` defines {} symbol(s), {} operation(s) from {} line(s) of Go",
                    out.display(),
                    bytes.len(),
                    symbols,
                    program.ops.len(),
                    text.lines().count()
                );
                return Ok(());
            }
            emit_machine_code(&program, out)?;
            println!(
                "wrote {} - {} operation(s) from {} line(s) of Go",
                out.display(),
                program.ops.len(),
                text.lines().count()
            );
            Ok(())
        }
        // AND SO DO RUST AND SWIFT. Four front ends reach this one encoder
        // now, and each decides something the others do not: Go refuses to
        // mix operand types, Rust matches a format against its arguments,
        // Swift puts the separator its own `print` documents between them.
        // One encoder, four questions.
        "rust" => {
            let text = source.unwrap_or(crate::rustfe::DEMO);
            let program = crate::rustfe::compile(text)?;
            emit_machine_code(&program, out)?;
            println!(
                "wrote {} - {} operation(s) from {} line(s) of Rust",
                out.display(),
                program.ops.len(),
                text.lines().count()
            );
            Ok(())
        }
        "swift" => {
            let text = source.unwrap_or(crate::swift::DEMO);
            let program = crate::swift::compile(text)?;
            emit_machine_code(&program, out)?;
            println!(
                "wrote {} - {} operation(s) from {} line(s) of Swift",
                out.display(),
                program.ops.len(),
                text.lines().count()
            );
            Ok(())
        }
        // JAVA HAS A FRONT END NOW, so its row is about Java: the program
        // is parsed and bound here, and what reaches `crate::jvm` is what
        // that produced. Kotlin still shares the encoder and has nothing to
        // feed it, so it still refuses.
        "java" => {
            let name = out
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .ok_or("the output needs a name: a JVM class has to match its file")?;
            let own = crate::java::demo(&name);
            let text = source.unwrap_or(&own);
            let program = crate::java::compile(text)?;
            let (class, pool) = crate::jvm::encode(&program)?;
            let bytes = class.write_with(pool);
            std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
            println!(
                "wrote {} - {} bytes, {} operation(s) from {} line(s) of Java",
                out.display(),
                bytes.len(),
                program.ops.len(),
                text.lines().count()
            );
            Ok(())
        }
        // AND KOTLIN HAS ONE TOO. The two rows share an encoder and read
        // different languages, which is what the real toolchain does - and
        // the only thing that makes them two rows rather than one.
        "kotlin" => {
            let name = out
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .ok_or("the output needs a name: a JVM class has to match its file")?;
            let text = source.unwrap_or(crate::kotlin::DEMO);
            let program = crate::kotlin::compile(text, &name)?;
            let (class, pool) = crate::jvm::encode(&program)?;
            let bytes = class.write_with(pool);
            std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
            println!(
                "wrote {} - {} bytes, {} operation(s) from {} line(s) of Kotlin",
                out.display(),
                bytes.len(),
                program.ops.len(),
                text.lines().count()
            );
            Ok(())
        }
        "python" => {
            let name = out
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "m".into());
            let _ = &name;
            let text = source.unwrap_or(crate::python::DEMO);
            let program = crate::python::compile(text)?;
            // G-47: WHICH INTERPRETER THIS FILE IS FOR, asked for by name and
            // 3.12 when nothing asks. The version decides three things at
            // once - the opcodes, the code-object layout and the magic - and
            // they have to agree: a 3.10 magic over a 3.11-shaped code object
            // is loaded by the interpreter and then crashes it.
            let mut py = crate::pycode::Py::V312;
            let mut it = extra.iter();
            while let Some(a) = it.next() {
                if *a == "--python" {
                    let v = it.next().ok_or(
                        "`--python` needs a version after it, such as \
`--python 3.10`",
                    )?;
                    py = crate::pycode::Py::from_name(v)?;
                }
            }
            let code = crate::pycode::encode_for(&program, py)?;
            // THE OTHER HALF OF THE SAME QUESTION, asked from the container's
            // side: the encoder refuses what it cannot write for a version,
            // and this refuses a code object whose FIELDS the layout has
            // nowhere to put. Both, because the two are written by different
            // code and a file that passes one and not the other is the
            // accepted-and-broken failure this register is about.
            crate::pyc::fits(&code, py.layout())?;
            // THE SOURCE THIS CLAIMS TO BE THE COMPILATION OF. A hash-based
            // `.pyc` keys on it, and a file naming a source it is not the
            // compilation of makes the one field nothing can check by
            // reading into a lie.
            let bytes = crate::pyc::write(
                py.magic(),
                crate::pyc::Invalidation::Hash {
                    check_source: false,
                },
                // THE SOURCE THIS IS THE COMPILATION OF, now that there
                // is one. It used to be a line of Python written beside the
                // encoder to stand in for the program nobody could read.
                text.as_bytes(),
                &code,
                py.layout(),
            );
            std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
            println!(
                "wrote {} - {} bytes, {} operation(s) from Python for CPython {}, stack \
{} deep",
                out.display(),
                bytes.len(),
                program.ops.len(),
                py.named(),
                code.stacksize
            );
            Ok(())
        }
        "arkts" => {
            let name = out
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "m".into());
            let _ = &name;
            let text = source.unwrap_or(crate::arkts::DEMO);
            let program = crate::arkts::compile(text)?;
            let file = crate::arkbc::file(&program)?;
            let bytes = file.write()?;
            std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
            println!(
                "wrote {} - {} bytes, {} operation(s) from ArkTS, {} \
method(s), {} entr(y/ies) in the region index",
                out.display(),
                bytes.len(),
                program.ops.len(),
                file.records.iter().map(|r| r.methods.len()).sum::<usize>(),
                file.region.len()
            );
            Ok(())
        }
        other => Err(format!(
            "`{other}` is not one of the ten this chain covers. They are: {}",
            ENCODINGS
                .iter()
                .flat_map(|e| e.languages.iter().copied())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ----------------------------------------------- one test per language
    //
    // TEN TESTS THAT GO GREEN WHEN THE WORK IS DONE, AND NOT BEFORE.
    //
    // What stood here was a test asserting that five languages REFUSE, and
    // it passed. That is a suite reporting success for a gap: `cargo test`
    // read 721 passed, 0 failed while half the layer did not exist, because
    // nothing in it asked the question the gate asks. A total that is green
    // by omission is the thing this project has a rule against, and the rule
    // does not stop applying to the suite that enforces it.
    //
    // So there is one test per language, each asking whether this tree can
    // produce a program in that language and encode it. Five pass. Five fail
    // by name, and they are a work list rather than a report.
    //
    // THESE SPAWN A TOOLCHAIN for C and C++ - `as` and the platform's crt
    // files - which `crate::harnesses` warns about: a test that needs a tool
    // is unasked on a machine without one, and an unasked question is lost
    // rather than passed. That is the lesser of the two here. A suite that
    // cannot be asked on some machines is worse than one that is green while
    // the work is undone only if the second is never noticed, and it was.
    fn emits(language: &str) -> Result<(), String> {
        // THE OUTPUT'S NAME BECOMES THE PROGRAM'S NAME for the languages
        // whose container demands it - a JVM class has to match its file -
        // so the path has to be a valid identifier. The first version of
        // this used `librarian-emit-java-1234`, and the Java front end
        // refused the hyphen, correctly, in a test that was supposed to be
        // asking something else.
        // AND `c` AND `c++` MUST NOT REDUCE TO THE SAME NAME. Filtering
        // the punctuation out of the language made both of them `c`, so the
        // two tests shared one path and whichever finished first deleted the
        // other's output - which surfaced as "c++ reported success and wrote
        // nothing" about a compiler that had just written it.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nth = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let safe: String = language.chars().filter(|c| c.is_alphanumeric()).collect();
        let out = std::env::temp_dir().join(format!(
            "L{safe}{}x{nth}",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&out);
        let r = emit_cmd(language, &out, None);
        let wrote = out.exists();
        let _ = std::fs::remove_file(&out);
        r?;
        if !wrote {
            return Err(format!("{language} reported success and wrote nothing"));
        }
        Ok(())
    }

    #[test]
    fn c_is_emitted() {
        emits("c").expect("C");
    }

    #[test]
    fn cxx_is_emitted() {
        emits("c++").expect("C++");
    }

    #[test]
    fn rust_is_emitted() {
        emits("rust").expect("Rust");
    }

    #[test]
    fn swift_is_emitted() {
        emits("swift").expect("Swift");
    }

    #[test]
    fn go_is_emitted() {
        emits("go").expect("Go");
    }

    #[test]
    fn csharp_is_emitted() {
        emits("c#").expect("C#");
    }

    #[test]
    fn java_is_emitted() {
        emits("java").expect("Java");
    }

    #[test]
    fn kotlin_is_emitted() {
        emits("kotlin").expect("Kotlin");
    }

    #[test]
    fn arkts_is_emitted() {
        emits("arkts").expect("ArkTS");
    }

    #[test]
    fn python_is_emitted() {
        emits("python").expect("Python");
    }

    /// A language outside the ten is still refused by name, which is a
    /// different question from the ten above and the one thing that stayed.
    #[test]
    fn a_language_outside_the_ten_is_refused_by_name() {
        let out = std::env::temp_dir().join("librarian-emit-eleventh.out");
        let e = emit_cmd("fortran", &out, None).expect_err("not one of the ten");
        assert!(e.contains("not one of the ten"), "{e}");
    }

    #[test]
    fn every_encoding_is_declared_and_every_declared_one_has_a_class() {
        let classes = all();
        assert_eq!(
            classes.len(),
            ENCODINGS.len(),
            "an encoding is declared with no class, or a class with no entry"
        );
        for (c, d) in classes.iter().zip(ENCODINGS) {
            assert_eq!(c.encoding(), d.name, "the register and the class disagree");
            assert_eq!(c.hands_on_to(), d.hands_on_to, "{}", d.name);
            assert_eq!(c.emits_today(), d.implemented, "{}", d.name);
            assert!(!d.implementation.is_empty(), "{} names nothing", d.name);
            assert!(
                !d.inside_choice.is_empty(),
                "{} does not say what decision is inside it rather than beside \
it, which is the distinction this module's first draft got wrong",
                d.name
            );
        }
    }

    /// The gate checks arithmetic, not a constant.
    ///
    /// Every demo program computes `3 + 4` rather than printing `7`, so a row
    /// cannot pass on a container holding a number somebody typed in - which
    /// is exactly what the four bytecode writers hold today.
    #[test]
    fn every_demo_program_computes_its_answer_rather_than_stating_it() {
        for src in [C_SOURCE, CXX_SOURCE, CS_SOURCE] {
            assert!(
                !src.contains("librarian 7"),
                "the expected output is written into the source: {src}"
            );
            // BOTH OPERANDS, AND NOT THE ANSWER. The C++ program adds them
            // in a constructor rather than in the call, so looking for the
            // literal `3+4` would pass the C and C# rows and fail a program
            // that is MORE of a test than they are.
            assert!(src.contains('3') && src.contains('4'), "{src}");
            assert!(!src.contains('7'), "the answer is in the source: {src}");
        }
        // AND THE C++ ONE IS C++. A row that compiles C through the C++
        // front end asks whether that front end can compile C, which the row
        // above it already answers.
        assert!(
            CXX_SOURCE.contains("struct Sum") && CXX_SOURCE.contains(": v(a + b)"),
            "the C++ demo has no C++ in it: {CXX_SOURCE}"
        );
        assert_eq!(EXPECTED, "librarian 7");
    }

    #[test]
    fn there_are_two_classes_and_not_one_per_target() {
        // THE SHAPE THIS MODULE'S FIRST DRAFT GOT WRONG, ASSERTED SO IT STAYS
        // RIGHT.
        //
        // That draft had seven rows - x86, LLVM IR, Go SSA, CIL, JVM, Ark and
        // .pyc - which is a row per target rather than a class per consumer.
        // The other two modules in this chain group by what the step hands on:
        // five languages reach two linkers, five reach four containers. Seven
        // emitters for ten languages is not that axis, and a module that
        // enumerates targets grows a row every time a language is added while
        // the number of KINDS of step stays at two.
        assert_eq!(
            ENCODINGS.len(),
            2,
            "two classes, one per consumer: {:?}",
            ENCODINGS.iter().map(|e| e.name).collect::<Vec<_>>()
        );
        let consumers: Vec<&str> = ENCODINGS.iter().map(|e| e.hands_on_to).collect();
        assert!(
            consumers.iter().any(|c| c.contains("Linker")),
            "one class must hand on to the Linker: {consumers:?}"
        );
        assert!(
            consumers.iter().any(|c| c.contains("Packager")),
            "one class must hand on to the Packager: {consumers:?}"
        );
    }

    #[test]
    fn the_ten_languages_pass_through_exactly_one_encoding() {
        // Every language is emitted for exactly once. A language in both would
        // be a map contradicting itself; a language in neither would be one
        // whose encoding nobody has thought about.
        let mut seen: Vec<&str> = Vec::new();
        for e in ENCODINGS {
            seen.extend(e.languages);
        }
        seen.sort_unstable();
        let before = seen.len();
        seen.dedup();
        assert_eq!(before, seen.len(), "a language is in two encodings: {seen:?}");
        assert_eq!(seen.len(), 10, "all ten are emitted for: {seen:?}");

        // AND THE SPLIT MATCHES THE LAYER BELOW. The five that reach machine
        // code are the five that end at a linker, and the five that stop at
        // bytecode are the five that end at a container. If these two ever
        // disagree, one of the three registers is wrong and this is where it
        // shows.
        let mut linked: Vec<&str> = Vec::new();
        for p in crate::linker::PROTOCOLS {
            linked.extend(p.languages);
        }
        linked.sort_unstable();
        let mut machine: Vec<&str> = ENCODINGS
            .iter()
            .find(|e| e.hands_on_to.contains("Linker"))
            .expect("one class hands on to the Linker")
            .languages
            .to_vec();
        machine.sort_unstable();
        assert_eq!(
            machine, linked,
            "the languages emitting machine code are not the languages that end \
at a linker"
        );

        let mut packed: Vec<&str> = Vec::new();
        for c in crate::packager::CONTAINERS {
            packed.extend(c.languages);
        }
        packed.sort_unstable();
        let mut vm: Vec<&str> = ENCODINGS
            .iter()
            .find(|e| e.hands_on_to.contains("Packager"))
            .expect("one class hands on to the Packager")
            .languages
            .to_vec();
        vm.sort_unstable();
        assert_eq!(
            vm, packed,
            "the languages emitting VM bytecode are not the languages that end \
at a container"
        );
    }
}
