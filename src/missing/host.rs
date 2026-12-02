//! §3b: the assembler, the linker and the host.
//!
//! The chain from the processor backwards. Two of these read what this binary
//! declares about itself - which is how the register marks them, `read` and
//! not `measured`, because no command on this host can ask them any other
//! way.

use super::*;
use crate::linker::Done;

/// THE ASSEMBLER IS NOT OURS: `-c` spawns `as`, and on Windows - the host this
/// tree is developed and built on - there is none, so our compiler stops at
/// assembly text and every suite that needs an object runs in a distro.
#[test]
fn g_40_an_object_is_produced_without_somebody_elses_assembler() {
    let d = scratch("g40");
    let c = put(&d, "one.c", "int f(int a) { return a + 1; }\n");
    let o = d.join("one.o");
    let args: Vec<String> = vec![
        "-c".into(),
        "-o".into(),
        o.display().to_string(),
        "--assembler".into(),
        d.join("nothing-at-this-path").display().to_string(),
        c,
    ];
    let r = crate::cc::driver::run(&args);
    let wrote = o.exists();
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        r.is_ok() && wrote,
        "G-40: with no external assembler there is no object - {}. crate::coff and \
crate::elf write containers here, and the step from our assembly text to their bytes is the \
one nobody has written",
        first_line(&r.err().unwrap_or_else(|| "it reported success and wrote nothing".into()))
    );
}

/// NOTHING DYNAMIC AND NO LIBRARY BY NAME, so no shared object can be
/// produced and every library has to be named as a path.
#[test]
fn g_41_the_four_link_flags_are_accepted() {
    let d = scratch("g41");
    let c = put(&d, "one.c", "int main(void) { return 0; }\n");
    let mut refused = Vec::new();
    for flag in ["-shared", "-pie", "-lm", "libm.so"] {
        let out = d.join("out");
        let args: Vec<String> = vec![
            flag.to_string(),
            "-o".into(),
            out.display().to_string(),
            c.clone(),
        ];
        if let Err(e) = crate::cc::driver::run(&args) {
            // The assembler is G-40's row, not this one.
            if e.contains("could not run") {
                continue;
            }
            refused.push(format!("{flag}: {}", first_line(&e)));
        }
    }
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        refused.is_empty(),
        "G-41: {} of the four: {}",
        refused.len(),
        refused.join("; ")
    );
}

/// THE PE WE WRITE HAS NO IMPORT DIRECTORY, so nothing that calls into a DLL
/// links on Windows and `cc::driver` hands the link to the platform's linker
/// there. Our own register says so, which is what this reads.
#[test]
fn g_42_the_system_protocol_no_longer_names_an_import_directory_as_missing() {
    let still: Vec<&str> = crate::linker::PROTOCOLS
        .iter()
        .filter(|p| match &p.done {
            Done::Partly(what) | Done::No(what) => what.contains("import directory"),
            Done::Ours => false,
        })
        .map(|p| p.name)
        .collect();
    assert!(
        still.is_empty(),
        "G-42: the `{}` protocol still names an import directory among what is missing, so \
nothing calling into a DLL links on Windows",
        still.join(" ")
    );
}

/// NO MACH-O: nothing in this tree writes one, so of the five languages that
/// reach machine code none can be built for an Apple platform - and Swift is
/// one of the five.
#[test]
fn g_43_a_protocol_ends_in_a_mach_o() {
    let found = crate::linker::PROTOCOLS.iter().any(|p| {
        let text = match &p.done {
            Done::Partly(w) | Done::No(w) => w,
            Done::Ours => "",
        };
        p.tool.to_lowercase().contains("mach-o")
            || p.name.to_lowercase().contains("mach")
            || (text.to_lowercase().contains("mach-o") && !text.contains("nothing here writes"))
    });
    assert!(
        found,
        "G-43: no protocol in the chain ends in a Mach-O, so none of the five languages that \
reach machine code can be built for an Apple platform - and Swift is one of the five"
    );
}

/// NO DEPENDENCY OUTPUT, so this compiler cannot be dropped into a Make or
/// Ninja build that asks it what a unit reads - although `-H` answers the same
/// question in another format.
#[test]
fn g_44_the_compiler_can_be_asked_what_a_unit_reads_in_makes_format() {
    let d = scratch("g44");
    let c = put(&d, "one.c", "int main(void) { return 0; }\n");
    let r = crate::cc::driver::run(&["-MM".to_string(), c]);
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        r.is_ok(),
        "G-44: {} - and -MD is the same answer",
        first_line(&r.unwrap_err())
    );
}

/// NO PROGRAM FROM MORE THAN ONE TRANSLATION UNIT, so neither route a
/// Makefile uses exists and every program this compiler can build is one file
/// long. The second route - an object each, then the two objects linked -
/// needs the assembler G-40 is about, so cargo asks the first.
#[test]
fn g_57_a_program_is_built_from_two_translation_units() {
    let d = scratch("g57");
    let a = put(&d, "a.c", "int helper(void) { return 3 + 4; }\n");
    let b = put(
        &d,
        "b.c",
        "int helper(void);\nint main(void) { return helper() == 7 ? 0 : 1; }\n",
    );
    let out = d.join("program");
    let args: Vec<String> = vec!["-o".into(), out.display().to_string(), a, b];
    let r = crate::cc::driver::run(&args);
    let _ = std::fs::remove_dir_all(&d);
    let e = match r {
        Ok(()) => return,
        Err(e) => e,
    };
    assert!(
        !e.contains("could not run"),
        "G-57 UNASKED here: the two sources were accepted and the run reached the assembler, \
which is G-40 on this host: {}",
        first_line(&e)
    );
    panic!(
        "G-57: {} - and two objects handed to one command are refused the same way, so \
neither route a Makefile uses exists",
        first_line(&e)
    );
}
