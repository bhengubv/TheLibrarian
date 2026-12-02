//! A TEST FOR EVERY GAP, WRITTEN TO FAIL.
//!
//! WHY THIS EXISTS. `cargo test` read 858 passed over a compiler that prints
//! `-132655796` where the answer is `7`, that cannot build a program from two
//! files, and six of whose ten front ends refuse an assignment statement.
//! Green, every run, while the work was undone - because every test in this
//! tree was written BESIDE the code it covers, after that code worked. A
//! suite like that can only ever confirm what exists. Its reach is the
//! implementation's reach, so it has no way to be red for a thing nobody has
//! built.
//!
//! [`crate::gaps`] is the list of those things, and `tools/gaps.sh` asks every
//! row of it - but that is a shell script, it needs a POSIX toolchain, and it
//! lives outside `cargo test`. So the one suite everybody actually runs was
//! the one suite that could not fail for missing work.
//!
//! THIS MODULE IS THE OTHER DIRECTION. One test per gap, each asking for the
//! thing the compiler cannot do, each failing by name until it can. The
//! failures are the work list. A test here goes green the day the gap closes,
//! and [`the_register_and_this_module_are_the_same_list`] makes a new row in
//! the register fail until it has one.
//!
//! WHAT A FAILURE HERE MEANS, in three kinds, which the message always says:
//!
//! - `G-NN:` and a quoted refusal - the compiler was asked and cannot do it.
//!   That is the work.
//! - `G-NN UNASKED` - this host has no control compiler, no assembler, no
//!   corpus or no built binary, so the question could not be put at all. NOT
//!   a pass: `crate::harnesses` has the argument at length, and this project
//!   has twice shipped a green suite that was green because nobody asked. On
//!   Windows, where this tree is developed, the rows needing gcc, g++ or an
//!   assembler get this, and `tools/gaps.sh` is where they are asked properly
//!   - beside the toolchain, in the distro.
//! - A green test - the gap is closed, and it stays asked so that the day it
//!   comes back it comes back here. G-60 is the one that was green on the day
//!   it was written.
//!
//! AND THE QUESTIONS ARE NARROWER THAN THE ROWS, deliberately and in the same
//! way `tools/gaps.sh`'s probes are: a row says "no type system" and the test
//! indexes an array of two numbers. The narrow question is the one a compiler
//! either passes or does not. Where cargo cannot reach as far as the shell
//! suite - it cannot run a linked program on a host with no assembler - the
//! test asks the furthest honest question and says in its message what it did
//! not ask.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

mod codegen;
mod containers;
mod frontends;
mod host;
mod principles;

/// The ten, in the order the register's §1 names them.
pub(crate) const TEN: [&str; 10] =
    ["c", "c++", "c#", "rust", "swift", "go", "java", "kotlin", "arkts", "python"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// A directory of its own per question, because two of these tests hand the
/// compiler two files at once and all of them run at the same time as each
/// other.
fn scratch(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("librarian-missing-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch directory");
    d
}

fn put(dir: &Path, name: &str, text: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, text).expect("the source is written");
    p.display().to_string()
}

/// THE FRONT DOOR EVERY FRONT-END QUESTION GOES THROUGH.
///
/// In process, with no toolchain: the seven whose front ends hand back a
/// program return it, and C, C++ and C# are asked for a syntax check through
/// the same driver `librarian cc` is. Nothing here spawns `as`, so a refusal
/// is the front end's own and never the host's.
pub(crate) fn front_end(language: &str, src: &str) -> Result<(), String> {
    match language {
        "rust" => crate::rustfe::compile(src).and_then(sound_registers),
        "swift" => crate::swift::compile(src).and_then(sound_registers),
        "go" => crate::go::compile(src).and_then(sound_registers),
        "java" => crate::java::compile(src).and_then(sound_stack),
        "kotlin" => crate::kotlin::compile(src, "T").and_then(sound_stack),
        "arkts" => crate::arkts::compile(src).and_then(sound_stack),
        "python" => crate::python::compile(src).and_then(sound_stack),
        "c" => syntax_only("c", src),
        "c++" => syntax_only("cpp", src),
        "c#" => syntax_only("cs", src),
        other => panic!("{other} is not one of the ten"),
    }
}

/// AND A PROGRAM THAT COMPILED IS NOT YET A PROGRAM THAT IS RIGHT.
///
/// `compile` returning `Ok` says the front end READ the source. Both lowered
/// forms carry their own soundness question and can answer it here, with no
/// toolchain: the register form refuses a register read before anything wrote
/// it or written only on a path a jump can skip, and the stack form refuses a
/// program whose stack does not balance or whose locals hold two types. A
/// front-end test that stopped at `Ok` would be the criterion-a-wrong-answer-
/// satisfies defect the 2026-11-29 audit took out of eleven probes, so it is
/// not the criterion here either.
///
/// What is still NOT asked by cargo on this host is whether the program PRINTS
/// the right answer, because that needs an assembler, a JVM, an Ark host or
/// CPython. `tools/gaps.sh` runs every one of these programs and requires
/// `librarian 7`; that is the question it asks beside the toolchain and this
/// one cannot.
fn sound_registers(p: crate::lowering::RegisterProgram) -> Result<(), String> {
    p.check()
}

fn sound_stack(p: crate::lowering::StackProgram) -> Result<(), String> {
    p.depth()?;
    p.locals()?;
    Ok(())
}

fn syntax_only(ext: &str, src: &str) -> Result<(), String> {
    let d = scratch("syn");
    let p = put(&d, &format!("one.{ext}"), src);
    let arg = |s: &str| s.to_string();
    let r = match ext {
        "c" => crate::cc::driver::run(&[arg("-fsyntax-only"), arg(&p)]),
        "cpp" => crate::cxx::driver::run(&[arg("-fsyntax-only"), arg(&p)]),
        _ => crate::cs::driver::run(&[arg("--parse-only"), arg(&p)]),
    };
    let _ = std::fs::remove_dir_all(&d);
    r
}

/// Every language that refused, with what it said. The shape of nine of the
/// front-end tests: the question is put to all ten and the answer names the
/// ones that could not take it, because "a front end refuses this" with no
/// name is a row that goes green when one of ten is fixed.
pub(crate) fn refusals(programs: &[(&str, &str)]) -> Vec<String> {
    let mut out = Vec::new();
    for (language, src) in programs {
        if let Err(e) = front_end(language, src) {
            out.push(format!("{language}: {}", first_line(&e)));
        }
    }
    out
}

/// THE FIRST LINE OF AN ERROR, WITH OUR OWN TEMPORARY PATH TAKEN OFF THE
/// FRONT. Every program here is written to a scratch directory and the
/// compiler names the file it was given, so the path was longer than the room
/// a message has: G-13, G-14, G-15, G-30 and G-31 all answered with a path and
/// no cause the first time these tests ran. `tools/gaps.sh` has the same
/// helper for the same reason.
pub(crate) fn first_line(e: &str) -> String {
    let mut line = e.lines().next().unwrap_or("");
    // A Windows drive letter is a colon that is not a separator.
    let after_drive = if line.len() > 2 && line.as_bytes()[1] == b':' { &line[2..] } else { line };
    let head = after_drive.split(':').next().unwrap_or(after_drive);
    if let Some(at) = head.rfind(['\\', '/']) {
        let cut = line.len() - after_drive.len() + at + 1;
        line = &line[cut..];
    }
    line.chars().take(96).collect()
}

/// Our own C compiler to assembly TEXT, which needs no assembler and so can
/// be asked on this host. `flags` go in front of `-S`.
pub(crate) fn assembly(src: &str, flags: &[&str]) -> Result<String, String> {
    let d = scratch("asm");
    let c = put(&d, "one.c", src);
    let s = d.join("one.s");
    let mut args: Vec<String> = flags.iter().map(|f| f.to_string()).collect();
    args.push("-S".into());
    args.push("-o".into());
    args.push(s.display().to_string());
    args.push(c);
    let r = crate::cc::driver::run(&args)
        .and_then(|()| std::fs::read_to_string(&s).map_err(|e| e.to_string()));
    let _ = std::fs::remove_dir_all(&d);
    r
}

/// THE BINARY, FOR THE QUESTIONS A SEPARATE PROCESS IS THE ONLY WAY TO ASK.
///
/// Two of them: whether a command exists at all and what it exits with, and
/// whether a deep expression kills the process - which in process would take
/// the test runner down with it and report nothing.
///
/// `CARGO_BIN_EXE_` is only set for integration tests, so the binary is
/// looked for where cargo puts it. Absent, the question is UNASKED rather
/// than passed.
pub(crate) fn our_binary() -> Result<PathBuf, String> {
    for p in [
        "target/release/librarian.exe",
        "target/release/librarian",
        "target/debug/librarian.exe",
        "target/debug/librarian",
    ] {
        let c = root().join(p);
        if c.exists() {
            return Ok(c);
        }
    }
    Err("UNASKED: there is no librarian binary under target/, so a question that \
needs a separate process cannot be put. `cargo build --release` first"
        .into())
}

/// Status and output of one run of ourselves.
pub(crate) fn ours(args: &[&str]) -> Result<(i32, String), String> {
    let bin = our_binary()?;
    let out = Command::new(&bin)
        .args(args)
        .output()
        .map_err(|e| format!("UNASKED: {} would not run: {e}", bin.display()))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.code().unwrap_or(-1), text))
}

/// A CONTROL COMPILER, OR THE REASON THERE IS NONE.
///
/// Thirteen rows are comparisons - our answer against the real toolchain's -
/// and that is the method that found every one of the six wrong answers in
/// the register. On Windows there is no gcc, no dotnet and no java on the
/// path: `tools/gaps.sh` asks these inside the distro and cargo cannot follow
/// it there. The Err is the message those tests fail with.
pub(crate) fn control(gap: &str, tool: &str) -> Result<(), String> {
    match Command::new(tool).arg("--version").output() {
        Ok(o) if o.status.success() => Ok(()),
        _ => Err(format!(
            "{gap} UNASKED on this host: the question is OUR answer against `{tool}`'s, and \
there is no {tool} here. This is the comparison that found G-49 to G-53 and G-56, so it is \
not a question to drop: tools/gaps.sh asks it beside the toolchain, in the distro"
        )),
    }
}

/// The reference corpus, or the reason it cannot be read. Somebody else's
/// code is the only honest input for the rows about real files, and it is not
/// in this repository.
pub(crate) fn corpus(gap: &str) -> Result<PathBuf, String> {
    let d = Path::new("C:/Development/repos/reference");
    if d.is_dir() {
        return Ok(d.to_path_buf());
    }
    let d = Path::new("/mnt/c/Development/repos/reference");
    if d.is_dir() {
        return Ok(d.to_path_buf());
    }
    Err(format!(
        "{gap} UNASKED: the reference corpus is not on this machine, and a front end asked \
only about code written here is the false green G-08 is a row about"
    ))
}

/// THE REGISTER AND THIS MODULE ARE THE SAME LIST.
///
/// The same join `crate::gaps` already makes between the register, the page
/// and the shell suite, now including this one. A row added to the register
/// with no test here fails, by id - so the next gap anybody finds arrives as
/// a failing test rather than as a sentence.
#[test]
fn the_register_and_this_module_are_the_same_list() {
    let dir = root().join("src/missing");
    let mut text = String::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("src/missing is a directory")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    for f in &files {
        text.push_str(&std::fs::read_to_string(f).expect("a test file"));
    }

    for g in crate::gaps::GAPS {
        let fname = format!("fn {}_", g.id.replace('-', "_").to_lowercase());
        assert!(
            text.contains(&fname),
            "{} is a gap in the register and src/missing has no `{fname}...` test, so cargo \
cannot fail for it and the only suite that asks is the shell one",
            g.id
        );
    }

    // The other direction, built from pieces so the test does not match its
    // own text - the mistake `crate::gaps` records having made three times.
    let needle = format!("fn {}_", 'g');
    for (at, _) in text.match_indices(&needle) {
        let rest = &text[at + needle.len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.len() != 2 || !rest[digits.len()..].starts_with('_') {
            continue;
        }
        let id = format!("G-{digits}");
        assert!(
            crate::gaps::GAPS.iter().any(|g| g.id == id),
            "src/missing has a test for {id} and the register has no such gap"
        );
    }
}
