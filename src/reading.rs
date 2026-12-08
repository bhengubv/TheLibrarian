//! WAS EVERY DECLARATION IN THIS FILE READ? - which is not the question
//! `emit` asks, and was not asked by anything in this tree until 2026-12-07.
//!
//! `librarian emit <lang> <file>` compiles a file to a runnable artifact, and
//! a runnable artifact needs a PROGRAM: an entry point with something in it.
//! G-01 to G-07 of [`crate::gaps`] are measured over a median-sized file out
//! of somebody else's tree, and SIX OF THE SEVEN SUCH FILES ARE LIBRARY OR
//! DECLARATION MODULES - `geometry.rs` is `pub enum` and `impl`,
//! `AnisetteDataProvider.swift` is a `protocol` and two extensions,
//! `VoicemailQueryHandler.java` is a class of callbacks, `Charsets.kt` is an
//! `object` of constants, `ExceptionPrompt.d.ets` is `export declare` and
//! nothing else. Not one of them declares an entry point, and not one of them
//! ever will: that is what a library is. So those rows asked for an artifact
//! a CORRECT answer cannot produce, while their own sentences said `READS
//! EVERY BYTE OF A REAL FILE`.
//!
//! So the question is split, and this module is the half that was missing:
//!
//! - **`librarian read <lang> <file>`** - every token of the file consumed by
//!   a reader that understood it, every declaration parsed and LOWERED, and
//!   nothing required of the whole. This is what G-01 to G-07 are measured on
//!   now.
//! - **`librarian emit <lang> <file> -o <art>`** - that, and then a program
//!   out of it. Unchanged, including both of the refusals that make it a
//!   program: no entry point, and an entry point with no statements in it.
//!   G-65 is measured on this over a real file that IS a program.
//!
//! **NO GATE WAS WEAKENED TO DO IT.** The zero-statement refusal is the one
//! that stops a gate over a program's OUTPUT from passing on an empty file,
//! and it sits exactly where it sat, in each front end's `compile`. What
//! changed is that there is now a way to ask the smaller question without
//! lying to the larger one.
//!
//! READING IS NOT A LOOSER COMPILE. Lowering happens here: a file that reads
//! has been through the lexer, the parser and the form the back ends eat. What
//! is NOT asked is soundness - a register read before it was written, a stack
//! that does not balance - because those are properties of a program's
//! execution and this question is about a file's text. `crate::missing` asks
//! the soundness half over every program it compiles.

/// What a file turned out to hold.
#[derive(Debug)]
pub struct Read {
    /// How many functions the file declares, the entry point not counted.
    pub functions: usize,
    /// The entry point's statement count, or `None` where the file declares
    /// no entry point at all.
    ///
    /// NOT AN ERROR, which is the whole of the split: a library module has
    /// none and is not thereby unread.
    pub entry: Option<usize>,
}

/// Read a file of one of the seven front ends this tree has written.
///
/// The three REAL front ends - C, C++ and C# - are not here, and they are not
/// here because they already have this command: `cc -fsyntax-only`,
/// `cxx -fsyntax-only` and `cs --parse-only` each read a file and require no
/// program of it, which is the same question under the name that front end
/// has always used for it. A second spelling would be two commands that have
/// to agree.
pub fn read(language: &str, src: &str) -> Result<Read, String> {
    fn reg(r: crate::lowering::RegisterReading) -> Read {
        Read {
            functions: r.functions.len(),
            entry: r.entry.map(|(_, statements)| statements),
        }
    }
    fn stack(r: crate::lowering::StackReading) -> Read {
        Read {
            functions: r.functions.len(),
            entry: r.entry.map(|(_, statements)| statements),
        }
    }
    match language {
        "rust" => crate::rustfe::read(src).map(reg),
        "swift" => crate::swift::read(src).map(reg),
        "go" => crate::go::read(src).map(reg),
        "java" => crate::java::read(src).map(stack),
        // THE CLASS NAME MATTERS TO THE CONTAINER AND NOT TO THE READING.
        // Kotlin derives the entry point's class from the FILE - `main.kt`
        // becomes `MainKt` - so `compile` takes it from the caller; nothing
        // about reading the file depends on it, and handing in the real stem
        // would make a file that reads here fail to read under another name.
        "kotlin" => crate::kotlin::read(src, "T").map(stack),
        "python" => crate::python::read(src).map(stack),
        "arkts" => crate::arkts::read(src).map(stack),
        "c" => Err(THREE.replace("{c}", "cc -fsyntax-only").replace("{l}", "C")),
        "c++" => Err(THREE.replace("{c}", "cxx -fsyntax-only").replace("{l}", "C++")),
        "c#" => Err(THREE.replace("{c}", "cs --parse-only").replace("{l}", "C#")),
        other => Err(format!(
            "`{other}` is not one of the ten this compiler covers. The seven \
this command reads are: rust, swift, go, java, kotlin, python, arkts"
        )),
    }
}

const THREE: &str = "{l} has had this command since before this one existed: \
`librarian {c}` reads a file and requires no program of it. Two spellings of \
one question are two things that have to agree";

/// The command: read the file, say what was in it, and fail if any of it was
/// refused.
pub fn read_cmd(language: &str, path: &std::path::Path) -> Result<(), String> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let r = read(language, &src)?;
    println!(
        "read {} whole - {} bytes, {} function(s), {}",
        path.display(),
        src.len(),
        r.functions,
        match r.entry {
            // THE STATEMENT COUNT IS PRINTED BECAUSE `emit` TURNS ON IT. A
            // file with an entry point holding nothing is read here and
            // refused there, and a reader of this line should be able to see
            // which of the two is about to happen.
            Some(0) => "an entry point with no statements in it".to_string(),
            Some(n) => format!("an entry point of {n} statement(s)"),
            None => "no entry point, which is what a library module has".to_string(),
        }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    /// A LIBRARY MODULE IS READ, AND IS NOT A PROGRAM. The two halves of the
    /// split, over one file: this is what G-01 asks for and what `emit`
    /// cannot be asked for.
    #[test]
    fn a_rust_file_with_no_main_is_read_and_is_not_a_program() {
        let src = "fn seven() -> i32 {\n    return 3 + 4;\n}\n";
        let r = super::read("rust", src).expect("a file with one function in it");
        assert_eq!(r.functions, 1, "the function was not read");
        assert!(r.entry.is_none(), "there is no `fn main` in it");
        let e = crate::rustfe::compile(src).expect_err("not a program");
        assert!(
            e.contains("declares no `fn main`"),
            "the program gate is what must refuse it, in its own words: {e}"
        );
    }

    /// AND THE ZERO-STATEMENT REFUSAL IS STILL THERE, which is the safeguard
    /// the split must not have moved: a gate over what a program printed
    /// would pass on this file.
    #[test]
    fn an_empty_entry_point_is_read_and_is_still_refused_as_a_program() {
        let src = "fn main() {\n}\n";
        let r = super::read("rust", src).expect("an empty main is still read");
        assert_eq!(r.entry, Some(0), "the entry point holds no statements");
        let e = crate::rustfe::compile(src).expect_err("not a program worth emitting");
        assert!(
            e.contains("gate over its output would pass on an empty file"),
            "the safeguard has to refuse in its own words: {e}"
        );
    }

    /// THE SEVEN, AND ONLY THE SEVEN. The three real front ends are refused
    /// by name AND the refusal names the command that already asks this of
    /// them, because a refusal with no next step reads as a gap.
    #[test]
    fn the_three_real_front_ends_are_sent_to_the_command_they_already_have() {
        for (lang, cmd) in [("c", "cc -fsyntax-only"), ("c++", "cxx -fsyntax-only"), ("c#", "cs --parse-only")] {
            let e = super::read(lang, "int main(void) { return 0; }").expect_err(lang);
            assert!(e.contains(cmd), "{lang} is not sent to `{cmd}`: {e}");
        }
        let e = super::read("fortran", "").expect_err("not one of the ten");
        assert!(e.contains("not one of the ten"), "{e}");
    }
}
