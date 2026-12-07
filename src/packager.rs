//! Packager — the last step we own for a language that stops at bytecode.
//!
//! Four of the ten do not reach machine code at build time. They stop at a
//! bytecode container, and a runtime does the last mile: C# and Java and
//! Kotlin by a just-in-time compiler, ArkTS by ArkCompiler, Python by an
//! interpreter loop that never produces machine code at all.
//!
//! Working the chain backwards from the processor, this is the bytecode
//! branch's [`crate::linker`]: the final artifact that is ours to write.
//!
//! ## Four containers, and Java and Kotlin share one
//!
//! | container | runtime does the last mile | languages |
//! | --- | --- | --- |
//! | CIL in a PE assembly | RyuJIT | C# |
//! | JVM class file | HotSpot C1/C2 | Java, **Kotlin** |
//! | Ark bytecode | ArkCompiler JIT or AOT | ArkTS |
//! | `.pyc` | nothing - CPython's loop reads it as DATA | Python |
//!
//! **Kotlin sharing Java's container is not a tidy coincidence.** kotlinc stops
//! at the same `.class` files `javac` produces, and past that point the JVM
//! cannot tell which language wrote them, so one JIT serves both. It is also
//! why Kotlin's declared route can read those class files with `jvm-abi-gen`,
//! and why [046](../experiments/046-kotlin-abi-and-rust-metadata/RESULT.md) had
//! to keep `inline` function bodies in the published surface: the JVM inlines
//! across the unit boundary whichever compiler emitted the bytecode.
//!
//! **Python is in this module and not in one of its own.** The step we would
//! own is identical in shape - write bytecode into a container - and that the
//! `.pyc` is then interpreted rather than compiled further is a fact about the
//! runtime, not about anything we build. What makes it the odd one is in the
//! table above and nowhere else.
//!
//! ## There is no universal module form here, deliberately
//!
//! The obvious shape for this file is one trait with a `pack(module)` method
//! and a `Module` type every language lowers into. That type would be a lie:
//! CIL's metadata tables, a JVM constant pool and Ark's bytecode share no
//! structure, and inventing one would mean every language paying for a
//! conversion into a form only this file reads.
//!
//! So the trait declares the CONTAINER - what it is, who runs it, whether we
//! can write it - and the one class that can write its container takes its own
//! language's form as its own argument. [`CilAssembly`] is that one, and it is
//! not a new path beside the old one: `crate::cs` already produces a PE image
//! with CIL in it, and this is where that step is now declared to live.

use std::path::Path;

/// One bytecode container: the last artifact we write for a language that
/// stops short of machine code.
pub trait Packager {
    /// The container, as a person would name it.
    fn container(&self) -> &'static str;
    /// What a file of it is called.
    fn extension(&self) -> &'static str;
    /// Who turns it into instructions, and when.
    fn runtime(&self) -> &'static str;
    /// Whether this tree can write one today.
    fn writes_today(&self) -> bool;

    /// Put a finished container on disk.
    ///
    /// The one genuinely shared action, and the reason it is on the trait
    /// rather than in each class: the bytes differ completely and writing
    /// them does not.
    fn emit(&self, bytes: &[u8], to: &Path) -> Result<(), String> {
        if bytes.is_empty() {
            return Err(format!(
                "refusing to write an empty {}: a container with no bytes in it \
is a file that loads and does nothing, which is harder to diagnose than a \
missing one",
                self.container()
            ));
        }
        std::fs::write(to, bytes).map_err(|e| format!("{}: {e}", to.display()))
    }
}

/// CIL in a PE assembly, which `crate::cs` writes today.
pub struct CilAssembly;

impl Packager for CilAssembly {
    fn container(&self) -> &'static str {
        "CIL in a PE assembly"
    }
    fn extension(&self) -> &'static str {
        ".dll or .exe"
    }
    fn runtime(&self) -> &'static str {
        "RyuJIT, at run time"
    }
    fn writes_today(&self) -> bool {
        true
    }
}

impl CilAssembly {
    /// The container's bytes, from the metadata tables and bodies
    /// `crate::cs::bind` produced.
    ///
    /// Takes C#'s own form rather than a universal one, for the reason in this
    /// module's header. The ordering constraint is the format's rather than a
    /// choice: TypeDef rows point into contiguous runs of FieldDef and
    /// MethodDef rows, so every type's members have to be emitted together and
    /// in declaration order - which is why the tables are laid out before any
    /// body is written and the bodies matched to their rows afterwards.
    pub fn pack(&self, a: &mut crate::cs::meta::Assembly) -> Vec<u8> {
        crate::cs::meta::write(a)
    }
}

/// A JVM class file. [`crate::classfile`] writes it, and [`crate::java`] and
/// [`crate::kotlin`] compile into it through [`crate::jvm`].
pub struct JvmClass;

impl Packager for JvmClass {
    fn container(&self) -> &'static str {
        "a JVM class file"
    }
    fn extension(&self) -> &'static str {
        ".class"
    }
    fn runtime(&self) -> &'static str {
        "HotSpot's C1 and C2, at run time"
    }
    /// Yes - [`crate::classfile`] writes one, and `javap -v -p` reads it back.
    fn writes_today(&self) -> bool {
        true
    }
}

/// Ark bytecode. [`crate::abc`] writes it, and [`crate::arkts`] compiles into
/// it through [`crate::arkbc`].
pub struct ArkAbc;

impl Packager for ArkAbc {
    fn container(&self) -> &'static str {
        "Ark bytecode"
    }
    fn extension(&self) -> &'static str {
        ".abc"
    }
    fn runtime(&self) -> &'static str {
        "ArkCompiler, jitting or ahead of time"
    }
    /// Yes - [`crate::abc`] writes one and `ark_disasm` reads it back.
    fn writes_today(&self) -> bool {
        true
    }
}

/// A `.pyc`. [`crate::pyc`] writes it, and [`crate::python`] compiles into it
/// through [`crate::pycode`].
pub struct Pyc;

impl Packager for Pyc {
    fn container(&self) -> &'static str {
        "CPython bytecode"
    }
    fn extension(&self) -> &'static str {
        ".pyc"
    }
    fn runtime(&self) -> &'static str {
        "none - CPython's own eval loop reads it as data and no machine code is \
ever produced from it"
    }
    /// Yes - [`crate::pyc`] writes one and CPython imports and runs it.
    fn writes_today(&self) -> bool {
        true
    }
}

/// One container, declared, with the languages that stop at it.
pub struct Container {
    pub container: &'static str,
    pub extension: &'static str,
    pub runtime: &'static str,
    /// Languages whose build ends here.
    pub languages: &'static [&'static str],
    /// Whether this tree writes one today.
    pub implemented: bool,
    /// HOW MUCH OF THE STEP IS OURS, which is a different question from
    /// whether anything works, and the register was silent on it.
    ///
    /// THE STEP IS WRITING THE CONTAINER, and nothing else. Three of these
    /// rows used to name a missing front end here, which is four layers
    /// below: a container row reporting another layer's gap made `partly`
    /// unreadable, because a reader could not tell whether this step was
    /// unfinished or the one feeding it was. All ten languages have a front
    /// end now, so what is left to say is the only thing this layer can be
    /// short of - the parts of the format its writer does not write, which
    /// each writer declares in its own header.
    pub done: crate::linker::Done,
    /// What a reader needs to know that the row above does not say.
    pub note: &'static str,
}

/// THE FOUR CONTAINERS, DECLARED, SO THAT THE MAP IS IN THE CODE.
///
/// Same reason as [`crate::linker::PROTOCOLS`] and [`crate::harnesses`]: the
/// backward chain from the processor is a real piece of design, and until it
/// was written down it lived in a conversation. A map nobody can check cannot
/// be wrong in a way anything notices.
pub const CONTAINERS: &[Container] = &[
    Container {
        container: "CIL in a PE assembly",
        extension: ".dll or .exe",
        runtime: "RyuJIT, at run time",
        languages: &["c#"],
        implemented: true,
        done: crate::linker::Done::Ours,
        note: "the one we write end to end. `librarian cs` lays out the \
metadata tables and emits the bodies into them, and the front end feeding it \
is in this tree",
    },
    Container {
        container: "a JVM class file",
        extension: ".class",
        runtime: "HotSpot's C1 and C2, at run time",
        languages: &["java", "kotlin"],
        implemented: true,
        done: crate::linker::Done::Partly(
            "PARTS OF THE FORMAT. crate::java and crate::kotlin compile \
into this container through crate::jvm and the JVM runs what comes out; what \
crate::classfile writes is the pool entries a method body needs, fields, \
methods, Code, SourceFile, StackMapTable and LineNumberTable. Generics, \
annotations, inner classes, LocalVariableTable and the module system are not \
written. The version written is 52, and it was 49 until G-45 closed on \
2026-12-05 FOR ONE REASON: a missing StackMapTable is fatal from 50 onwards, \
where the verifier demands frames instead of inferring them, so one unwritten \
attribute was pinning the class-file version this tree could emit",
        ),
        note: "TWO LANGUAGES, ONE CONTAINER. kotlinc stops at the same files \
javac produces and the JVM cannot tell them apart, which is why one JIT serves \
both - and why Kotlin's published surface has to carry `inline` bodies, since \
the JVM inlines across the unit boundary either way",
    },
    Container {
        container: "Ark bytecode",
        extension: ".abc",
        runtime: "ArkCompiler, jitting or ahead of time",
        languages: &["arkts"],
        implemented: true,
        done: crate::linker::Done::Partly(
            "PARTS OF THE FORMAT. crate::arkts compiles into this \
container through crate::arkbc, and the Ark virtual machine runs what comes \
out, resolving both string operands through the method-string-literal region \
index at run time rather than on paper. A record \
here holds methods and nothing else: fields, literal arrays, annotations, \
debug information and line number programs are not written, and a code item \
carries instructions with no try blocks. Every number in the writer was read \
out of a file es2abc produced on this machine, because the published \
description covers bytecode 12.0.6.0 and the SDK here writes 24.0.0.0",
        ),
        note: "two steps further back than the others: the patched TypeScript \
emits JS, and es2abc turns that into the container",
    },
    Container {
        container: "CPython bytecode",
        extension: ".pyc",
        runtime: "none - CPython's own eval loop reads it as data and no \
machine code is ever produced from it",
        languages: &["python"],
        implemented: true,
        done: crate::linker::Done::Partly(
            "THE LAYOUTS IT IS WRITTEN FOR. crate::python compiles into \
this container through crate::pycode, and CPython imports the sourceless \
result and runs it, with a source hash byte-identical to CPython's own \
SipHash-1-3. The code object layout written is 3.11 to 3.13, which carry \
qualname, localsplusnames, localspluskinds and exceptiontable; 3.8 to 3.10 \
order those differently and are refused by name rather than written wrongly. \
Marshal version 4 only. Byte-identical output is NOT the bar and that is a \
finding, not a shortfall: CPython writes a back-reference wherever an \
object's refcount is above one, which depends on interning inside a running \
interpreter, so this writer emits every object in full - a few bytes longer, \
and it loads identically",
        ),
        note: "THE ONLY ROW WHERE NOTHING EVER BECOMES MACHINE CODE. The \
machine code is the interpreter, already compiled, and the container is its \
input. CPython also already invalidates one of these by hashing the source \
since 2017, which is the only incumbent in the range doing content identity \
by default",
    },
];

/// Every class, in the order [`CONTAINERS`] declares them.
pub fn all() -> Vec<Box<dyn Packager>> {
    vec![
        Box::new(CilAssembly),
        Box::new(JvmClass),
        Box::new(ArkAbc),
        Box::new(Pyc),
    ]
}

/// `librarian stages` - the chain from the processor backwards, for all ten.
///
/// WHY THIS COMMAND EXISTS. The two registers in this module and in
/// [`crate::linker`] are a map of where every language's build ends, and a map
/// nobody is shown is not a map. It is also the answer to the question that
/// produced them: working backwards from the processor, what is the last step
/// that is OURS, and how many distinct ones are there? Five languages end at a
/// linker and there are two of those; five end at a container and there are
/// four of those.
/// Print the "ours for" line and the gap, for a row in the lower chain.
///
/// ONE HELPER AND NOT FIVE COPIES. The five loops below each printed the tag
/// from `implemented`, and fixing them one at a time is how four of them get
/// fixed. The tag itself comes from `done` at every call site now.
fn ours_line(ours_for: &[&str], languages: &[&str], done: &crate::linker::Done) {
    println!(
        "  {:<14} ours for {} - {} of {}",
        "",
        if ours_for.is_empty() {
            "nothing yet".to_string()
        } else {
            ours_for.join(", ")
        },
        ours_for.len(),
        languages.len()
    );
    if let Some(m) = done.missing() {
        for line in wrap(m, 60) {
            println!("  {:<14} {line}", "");
        }
    }
}

pub fn stages_cmd() -> Result<(), String> {
    println!("The chain from the processor backwards. Every language's build");
    println!("ends at one of these, and this is the last step that is ours.\n");

    println!("MACHINE CODE AT BUILD TIME - ends at a linker");
    for p in crate::linker::PROTOCOLS {
        println!(
            "\n  {:<8} {:<5} {}",
            p.name,
            p.done.label(),
            p.languages.join(", ")
        );
        println!("  {:<14} {}", "", p.tool);
        if let Some(m) = p.done.missing() {
            for line in wrap(m, 60) {
                println!("  {:<14} {line}", "");
            }
        }
        for line in wrap(p.moves_when, 60) {
            println!("  {:<14} {line}", "");
        }
    }

    println!("\nBYTECODE AT BUILD TIME - ends at a container, and something");
    println!("else does the last mile");
    for c in CONTAINERS {
        // THE TAG COMES FROM `done`, NOT FROM `implemented`.
        //
        // It used to come from `implemented`, and the moment two rows became
        // half ours that printed the word "ours" beside a `.class` and a
        // `.pyc` whose register entries said, in the same struct, that no
        // front end in this tree feeds either of them. A screen that says
        // "ours" where the data says "partly" is the false PASS this project
        // has a rule against, and it was on screen for one run.
        println!(
            "\n  {:<8} {:<5} {}",
            c.extension,
            c.done.label(),
            c.languages.join(", ")
        );
        println!("  {:<14} {}", "", c.container);
        println!("  {:<14} last mile: {}", "", c.runtime);
        for line in wrap(c.note, 60) {
            println!("  {:<14} {line}", "");
        }
        if let Some(m) = c.done.missing() {
            for line in wrap(m, 60) {
                println!("  {:<14} {line}", "");
            }
        }
    }

    println!("\nONE LAYER FURTHER BACK - the encoding both of those eat");
    for e in crate::emitter::ENCODINGS {
        println!(
            "\n  {:<8} {:<5} {}",
            e.tag,
            e.done.label(),
            e.languages.join(", ")
        );
        println!("  {:<14} hands on to {}", "", e.hands_on_to);
        ours_line(e.ours_for, e.languages, &e.done);
        for line in wrap(e.implementation, 60) {
            println!("  {:<14} {line}", "");
        }
        for line in wrap(e.inside_choice, 60) {
            println!("  {:<14} {line}", "");
        }
    }

    println!("\nAND THE LAYER BELOW THAT - the shape the emitter wants");
    for s in crate::lowering::SHAPES {
        println!(
            "\n  {:<8} {:<5} {}",
            s.tag,
            s.done.label(),
            s.languages.join(", ")
        );
        println!("  {:<14} {}", "", s.produces);
        ours_line(s.ours_for, s.languages, &s.done);
        for line in wrap(s.implementation, 60) {
            println!("  {:<14} {line}", "");
        }
        for line in wrap(s.fused_into, 60) {
            println!("  {:<14} {line}", "");
        }
    }

    println!("\nAND BELOW THAT - what it means rather than what it says");
    for s in crate::binder::STAGES {
        println!(
            "\n  {:<8} {:<5} {}",
            "binder",
            s.done.label(),
            s.languages.join(", ")
        );
        ours_line(s.ours_for, s.languages, &s.done);
        println!("  {:<14} {}", "", s.produces);
        println!("  {:<14} hands on to {}", "", s.hands_on_to);
        for line in wrap(s.decides, 60) {
            println!("  {:<14} {line}", "");
        }
        for line in wrap(s.implementation, 60) {
            println!("  {:<14} {line}", "");
        }
        for line in wrap(s.publishes, 60) {
            println!("  {:<14} {line}", "");
        }
    }

    println!("\nAND BELOW THAT - what the program says");
    for s in crate::parser::STAGES {
        println!(
            "\n  {:<8} {:<5} {}",
            "parser",
            s.done.label(),
            s.languages.join(", ")
        );
        ours_line(s.ours_for, s.languages, &s.done);
        println!("  {:<14} {}", "", s.produces);
        println!("  {:<14} hands on to {}", "", s.hands_on_to);
        for line in wrap(s.implementation, 60) {
            println!("  {:<14} {line}", "");
        }
        if !s.fused_with_the_binder.is_empty() {
            println!(
                "  {:<14} fused with the binder for {}",
                "",
                s.fused_with_the_binder.join(", ")
            );
            for line in wrap(s.why_fused, 60) {
                println!("  {:<14} {line}", "");
            }
        }
    }

    println!("\nAND THE BOTTOM - characters");
    for s in crate::lexer::STAGES {
        println!(
            "\n  {:<8} {:<5} {}",
            "lexer",
            s.done.label(),
            s.languages.join(", ")
        );
        println!("  {:<14} {}", "", s.produces);
        ours_line(s.ours_for, s.languages, &s.done);
        println!("  {:<14} hands on to {}", "", s.hands_on_to);
        for line in wrap(s.implementation, 60) {
            println!("  {:<14} {line}", "");
        }
        for line in wrap(s.varies_but_not_the_handoff, 60) {
            println!("  {:<14} {line}", "");
        }
    }
    let pp = &crate::lexer::PREPROCESSOR;
    println!(
        "\n  {:<8} {:<5} {}",
        "pp",
        pp.done.label(),
        pp.languages.join(", ")
    );
    println!(
        "  {:<14} the only stage in this chain some languages have and others do not",
        ""
    );
    ours_line(pp.ours_for, pp.languages, &pp.done);
    for line in wrap(pp.implementation, 60) {
        println!("  {:<14} {line}", "");
    }
    for line in wrap(pp.why_not_a_class, 60) {
        println!("  {:<14} {line}", "");
    }

    let linked: usize = crate::linker::PROTOCOLS.iter().map(|p| p.languages.len()).sum();
    let packed: usize = CONTAINERS.iter().map(|c| c.languages.len()).sum();
    let ours = crate::linker::PROTOCOLS.iter().filter(|p| p.implemented).count()
        + CONTAINERS.iter().filter(|c| c.implemented).count();
    println!(
        "\n{linked} languages end at one of {} linkers, {packed} at one of {} containers.",
        crate::linker::PROTOCOLS.len(),
        CONTAINERS.len()
    );
    println!(
        "{ours} of those {} final steps are written here.",
        crate::linker::PROTOCOLS.len() + CONTAINERS.len()
    );
    println!(
        "The rest are declared and refuse by name, because a stage with no \
caller\nis code nobody runs and a stage nobody declared is a gap nobody sees."
    );
    Ok(())
}

/// Break a note into lines, at word boundaries. Same rule as
/// `crate::assessments::wrap`: nothing truncated, because the ends of these
/// sentences are where the reasoning is.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_container_is_declared_and_every_declared_one_has_a_class() {
        let classes = all();
        assert_eq!(
            classes.len(),
            CONTAINERS.len(),
            "a container is declared with no class or a class with no entry"
        );
        for (c, d) in classes.iter().zip(CONTAINERS) {
            assert_eq!(c.container(), d.container, "the register and the class disagree");
            assert_eq!(c.extension(), d.extension, "{}", d.container);
            assert_eq!(c.runtime(), d.runtime, "{}", d.container);
            assert_eq!(
                c.writes_today(),
                d.implemented,
                "{} says one thing in the register and another in the class, \
which is how a stage nobody wrote comes to look written",
                d.container
            );
            assert!(!d.note.is_empty(), "{} has nothing to add", d.container);
        }
        // FIVE LANGUAGES, FOUR CONTAINERS, and the gap between those two
        // numbers is the whole finding of this module: Java and Kotlin stop at
        // the same `.class` files, so one container serves two languages and
        // one JIT serves both.
        //
        // The first version asserted four languages, which was the bytecode
        // branch BEFORE Python was folded in here - Python had been a third
        // branch of its own on the grounds that nothing ever jits a `.pyc`.
        // That is true and it is a fact about the runtime: the step we would
        // own is the same shape, so it belongs in this module and the count
        // moved with it.
        let langs: usize = CONTAINERS.iter().map(|c| c.languages.len()).sum();
        assert_eq!(langs, 5, "five languages stop at a container");
        assert_eq!(
            CONTAINERS.len(),
            4,
            "four containers for those five: three would mean somebody merged \
two formats that are not the same one"
        );
    }

    #[test]
    fn the_ten_languages_are_accounted_for_exactly_once() {
        // THE WHOLE POINT OF BOTH REGISTERS. Five reach machine code and four
        // stop at bytecode, which is nine - and Rust is the tenth, in the
        // machine-code branch. A language in neither register is a language
        // whose final step nobody has thought about; a language in both is a
        // map that contradicts itself.
        // A LANGUAGE MAY HAVE MORE THAN ONE PROTOCOL AND THAT IS NOT A
        // CONTRADICTION, which this test said it was until 2026-12-06. It
        // counted every (protocol, language) pair and asserted ten, so the
        // day `crate::linker` grew a THIRD protocol - Mach-O, for G-43 - the
        // count went to twelve and the message read "a language is in two
        // branches", which is not what had happened: C and C++ are in one
        // branch, reached two ways. One object format per platform is the
        // ordinary shape of a compiler and the register is right to say it.
        //
        // What must still hold is the thing the test is for: the two
        // BRANCHES - machine code and a container - must not overlap, and
        // between them they must name all ten. So each branch is reduced to
        // a set first, and the sets are compared.
        let mut machine: Vec<&str> = Vec::new();
        for p in crate::linker::PROTOCOLS {
            machine.extend(p.languages);
        }
        machine.sort_unstable();
        machine.dedup();
        let mut container: Vec<&str> = Vec::new();
        for c in CONTAINERS {
            container.extend(c.languages);
        }
        container.sort_unstable();
        container.dedup();
        for l in &container {
            assert!(
                !machine.contains(l),
                "`{l}` both reaches machine code and stops at a container, so the two registers contradict each other"
            );
        }
        let mut seen: Vec<&str> = machine.clone();
        seen.extend(&container);
        seen.sort_unstable();
        // TEN, NOT NINE. The first version of this asserted nine because its
        // author forgot that C++ is NAMED beside C on the system protocol
        // rather than left implicit in it. The register says what it says and
        // the test now counts it.
        assert_eq!(
            seen.len(),
            10,
            "every one of the ten has a final step declared: {seen:?}"
        );
    }

    #[test]
    fn an_empty_container_is_refused_rather_than_written() {
        // A file that loads and does nothing is harder to diagnose than a file
        // that is not there, and an empty container is the shape a half-built
        // packager produces.
        let to = std::env::temp_dir().join("librarian-packager-empty.bin");
        let _ = std::fs::remove_file(&to);
        let err = CilAssembly.emit(&[], &to).expect_err("empty is refused");
        assert!(err.contains("empty"), "{err}");
        assert!(!to.exists(), "nothing should have been written");
    }

    #[test]
    fn the_container_nothing_ever_jits_says_so_in_words() {
        // Python's row is the one a reader will get wrong, so it is asserted
        // rather than left to the comment: there is no JIT behind a `.pyc`,
        // and a runtime field reading like the others would say there was.
        assert!(
            Pyc.runtime().contains("no machine code is ever produced"),
            "{}",
            Pyc.runtime()
        );
        for p in [
            Box::new(CilAssembly) as Box<dyn Packager>,
            Box::new(JvmClass),
            Box::new(ArkAbc),
        ] {
            assert!(
                p.runtime().contains("run time") || p.runtime().contains("ahead of time"),
                "{} should name when the last mile happens: {}",
                p.container(),
                p.runtime()
            );
        }
    }
    /// THE PRINTED TAG MUST COME FROM `done`.
    ///
    /// It came from `implemented` once, and the first row that was half ours
    /// printed "ours" beside an entry that said in the same breath that no
    /// front end feeds it. A register that reads honestly and prints
    /// dishonestly is worse than one that is simply wrong, because the wrong
    /// one can be checked.
    #[test]
    fn a_container_prints_the_tag_its_done_field_says() {
        for c in CONTAINERS {
            match c.done {
                crate::linker::Done::Ours => {
                    assert_eq!(c.done.label(), "ours", "{}", c.extension);
                    assert!(c.implemented, "{} is ours but not implemented", c.extension);
                }
                crate::linker::Done::Partly(_) => {
                    assert_eq!(
                        c.done.label(),
                        "partly",
                        "{} is partly ours and must not print as ours",
                        c.extension
                    );
                    assert!(
                        c.implemented,
                        "{} is partly ours, so something in this tree writes it",
                        c.extension
                    );
                }
                crate::linker::Done::No(_) => {
                    assert_eq!(c.done.label(), "-", "{}", c.extension);
                    assert!(
                        !c.implemented,
                        "{} writes nothing, so it cannot be implemented",
                        c.extension
                    );
                }
            }
            if let Some(m) = c.done.missing() {
                assert!(
                    m.len() > 30,
                    "{} names its gap in {} characters, which cannot say what is \
missing",
                    c.extension,
                    m.len()
                );
            }
        }
    }
    /// A CONTAINER'S GAP MUST BE THE CONTAINER'S OWN, AND THREE OF THESE
    /// ROWS NAMED SOMEBODY ELSE'S.
    ///
    /// `.class`, `.abc` and `.pyc` each carried `Partly("a front end...")`.
    /// A front end was never this layer's step. This layer writes a
    /// container, and for all three of them it writes the whole container
    /// that the real runtime then runs - so the gap named here was a gap in
    /// the lexer, the parser, the binder and the lowering, four layers
    /// further down.
    ///
    /// That gap is also closed:
    /// `every_language_has_a_front_end_and_no_layer_claims_more_than_the_one_below`
    /// holds all five lower rows at ten of ten, and `librarian emit` reaches
    /// a front end for every one of the ten. So the three rows were naming a
    /// gap in another layer that no longer exists, which is two wrongs: a
    /// reader of `librarian stages` saw `partly` on a step that is whole, and
    /// saw it blamed on a layer that is whole too.
    ///
    /// What is genuinely partial here is the FORMAT. Each writer declares in
    /// its own header which parts of its container it does not write, and
    /// that - not a front end - is what each row has to say. This test pins
    /// each row to its own writer's bound, so a row cannot drift back to
    /// describing another layer.
    #[test]
    fn a_container_names_a_gap_in_its_own_format_and_not_in_another_layer() {
        // Each row, and a phrase from the bound its own writer declares.
        let own = [
            // `.class` SAID `stack map` UNTIL 2026-12-05, when G-45 closed and
            // the table became something this writes. The row's bound moved
            // to the attribute a debugger wants and still does not get: a
            // `LocalVariableTable` names the slots, and without one a stepping
            // debugger shows numbers. Leaving the old phrase here would have
            // held the row to a bound it had grown out of.
            (".class", "LocalVariableTable"),
            (".abc", "literal array"),
            (".pyc", "3.11"),
        ];
        for c in CONTAINERS {
            let Some(m) = c.done.missing() else { continue };

            // NOT ANOTHER LAYER'S STEP. The lower chain has its own rows and
            // its own register; a container row borrowing their gap is how
            // `stages` printed `partly` on a step nothing is missing from.
            assert!(
                !m.contains("front end"),
                "{} blames a front end, which is four layers below this step and is written for all ten: {m}",
                c.extension
            );
            assert!(
                !m.contains("only caller is a test"),
                "{} says its writer has no caller but `librarian emit` is one: {m}",
                c.extension
            );

            // AND IT MUST NAME A PART OF ITS OWN FORMAT.
            let want = own
                .iter()
                .find(|(ext, _)| *ext == c.extension)
                .map(|(_, w)| *w)
                .unwrap_or_else(|| panic!("{} has a gap and no declared bound in this test, so nothing checks that the gap is its own", c.extension));
            assert!(
                m.contains(want),
                "{} does not name `{want}`, the bound its own writer declares: {m}",
                c.extension
            );
        }
    }

    /// EVERY ROW IN THE LOWER CHAIN, HELD TO THE SAME STANDARD AS THE
    /// CONTAINERS.
    ///
    /// These five layers printed the word "ours" beside ten languages each.
    /// Three of the ten have a front end in this tree; the other seven have no
    /// lexer, no parser and no binder here at all. The row's `languages` is
    /// the SCOPE of the hand-off - who shares the step - and one boolean was
    /// turning that into a claim about what is written.
    ///
    /// So `ours_for` says which of them it is written for, `done` says how much
    /// of the step is ours, and this test holds the three to each other: a row
    /// may only claim the whole step when it is written for every language it
    /// covers, and anything short of that has to name the gap.
    #[test]
    fn no_row_in_the_lower_chain_claims_more_than_it_is_written_for() {
        type Row = (&'static str, &'static [&'static str], &'static [&'static str], crate::linker::Done, bool);
        let mut rows: Vec<Row> = Vec::new();
        for e in crate::emitter::ENCODINGS {
            rows.push(("emitter", e.ours_for, e.languages, e.done, e.implemented));
        }
        for s in crate::lowering::SHAPES {
            rows.push(("lowering", s.ours_for, s.languages, s.done, s.implemented));
        }
        for s in crate::binder::STAGES {
            rows.push(("binder", s.ours_for, s.languages, s.done, s.implemented));
        }
        for s in crate::parser::STAGES {
            rows.push(("parser", s.ours_for, s.languages, s.done, s.implemented));
        }
        for s in crate::lexer::STAGES {
            rows.push(("lexer", s.ours_for, s.languages, s.done, s.implemented));
        }
        let pp = &crate::lexer::PREPROCESSOR;
        rows.push(("preprocessor", pp.ours_for, pp.languages, pp.done, pp.implemented));

        assert!(rows.len() >= 7, "the lower chain has more rows than {}", rows.len());
        for (layer, ours_for, languages, done, implemented) in rows {
            // A language it is written for must be one the row covers.
            for l in ours_for {
                assert!(
                    languages.contains(l),
                    "{layer} says it is written for {l}, which is not a language \
this row covers"
                );
            }
            // THE CLAIM AND THE COVERAGE, HELD TOGETHER.
            match done {
                crate::linker::Done::Ours => {
                    assert_eq!(
                        ours_for.len(),
                        languages.len(),
                        "{layer} claims the whole step and is written for {} of \
{} languages",
                        ours_for.len(),
                        languages.len()
                    );
                    assert!(
                        done.missing().is_none(),
                        "{layer} claims the whole step and still names a gap"
                    );
                }
                _ => {
                    assert!(
                        ours_for.len() < languages.len(),
                        "{layer} is written for every language it covers and \
still does not claim the step"
                    );
                    assert!(
                        done.missing().map(|m| m.len() > 30).unwrap_or(false),
                        "{layer} does not say what is missing, so `partly` and \
`-` read the same to anybody looking at the table"
                    );
                }
            }
            // And the printed tag comes from `done`, which is the defect this
            // whole field exists to close: the table said "ours" where the
            // data said three of ten.
            assert_eq!(
                done.label(),
                match done {
                    crate::linker::Done::Ours => "ours",
                    crate::linker::Done::Partly(_) => "partly",
                    crate::linker::Done::No(_) => "-",
                },
                "{layer} prints a tag its own `done` does not say"
            );
            assert_eq!(
                implemented,
                !ours_for.is_empty(),
                "{layer} says implemented={implemented} and is written for {} \
languages",
                ours_for.len()
            );
        }
    }

    /// EVERY ONE OF THE TEN HAS A FRONT END IN THIS TREE.
    ///
    /// This test was called `only_the_c_family_and_c_sharp_have_a_front_end`
    /// and listed seven languages that had none. Both halves of that
    /// sentence are now false, and a test pinned to a gap that has been
    /// closed is the test keeping a stale claim alive.
    ///
    /// What it holds now is the thing that could still go wrong: a layer
    /// claiming a language the layer below it does not have. The chain is
    /// only as whole as its shortest row.
    #[test]
    fn every_language_has_a_front_end_and_no_layer_claims_more_than_the_one_below() {
        let ten = [
            "c", "c++", "c#", "java", "kotlin", "go", "rust", "swift",
            "arkts", "python",
        ];
        let mut sorted = ten.to_vec();
        sorted.sort_unstable();

        let whole = |mut got: Vec<&str>, layer: &str| {
            got.sort_unstable();
            assert_eq!(got, sorted, "{layer} is not written for all ten");
        };
        for s in crate::lexer::STAGES {
            whole(s.ours_for.to_vec(), "the lexer");
        }
        for s in crate::parser::STAGES {
            whole(s.ours_for.to_vec(), "the parser");
        }
        for s in crate::binder::STAGES {
            whole(s.ours_for.to_vec(), "the binder");
        }

        // Lowering and the emitter split their ten across two rows each, so
        // the union is what has to come to ten.
        let mut lowered: Vec<&str> = Vec::new();
        for s in crate::lowering::SHAPES {
            lowered.extend(s.ours_for);
        }
        whole(lowered, "lowering");

        let mut emits: Vec<&str> = Vec::new();
        for e in crate::emitter::ENCODINGS {
            emits.extend(e.ours_for);
        }
        whole(emits, "the emitter");

        // AND THE PREPROCESSOR IS NOT A GAP. Only C and C++ have one, and
        // the other eight have none to write - which is why its row covers
        // two languages rather than ten.
        let pp = &crate::lexer::PREPROCESSOR;
        assert_eq!(pp.languages.len(), 2);
        assert_eq!(pp.ours_for, pp.languages);
    }
    /// THE ROWS' SHORT NAMES, PINNED.
    ///
    /// `stages` worked these out by searching the hand-off text for a word,
    /// and "the Emitter's virtual-machine class" contains "machine" - so the
    /// STACK row printed `register`, and had done since the module was
    /// written. Nothing noticed because the register and the class agreed with
    /// each other; it was the printed table that was wrong, and only reading
    /// the output found it.
    #[test]
    fn each_row_prints_its_own_name_and_no_two_share_one() {
        let shapes: Vec<&str> = crate::lowering::SHAPES.iter().map(|s| s.tag).collect();
        assert_eq!(shapes, vec!["register", "stack"]);
        let encodings: Vec<&str> =
            crate::emitter::ENCODINGS.iter().map(|e| e.tag).collect();
        assert_eq!(encodings, vec!["machine", "vm"]);
        // And the stack row's hand-off still contains the word that caused it,
        // so this test is checking the live hazard rather than a tidied one.
        let stack = crate::lowering::SHAPES
            .iter()
            .find(|s| s.tag == "stack")
            .expect("a stack row");
        assert!(
            stack.hands_on_to.contains("machine"),
            "if this stops being true the trap is gone, but the fix should \
stay: a label is stated, not searched for"
        );
        for rows in [shapes, encodings] {
            let mut sorted = rows.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), rows.len(), "two rows share a name");
        }
    }
}
