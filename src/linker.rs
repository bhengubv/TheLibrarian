//! Linker — the last step we own before the processor.
//!
//! Five of the ten languages reach machine code at build time, and every one
//! of them ends here: C, C++, Rust, Swift and Go. Working the chain backwards
//! from the processor, the linker is the first thing that is ours to own.
//!
//! ## Two protocols, not five
//!
//! C, C++, Rust and Swift all hand off to the PLATFORM's linker. Rust and
//! Swift do not ship one; they invoke the C toolchain's driver, which calls
//! `ld`, `lld` or `mold` on Linux and `link.exe` or `lld-link` on Windows. Go
//! does not: it has its own `cmd/link` and never touches the system one, and
//! its archives hold Go object files rather than ELF, so the system linker
//! could not read them anyway.
//!
//! **THE MEMBERSHIP IS NOT FIXED BY LANGUAGE, which is why the split is by
//! protocol and the classes are not named after languages.** cgo moves Go into
//! the first class, because an external link is exactly what cgo needs. Rust
//! and Swift can be pointed straight at `lld` and skip the C driver. A pair of
//! classes called `Native` and `Go` would be wrong the first time either of
//! those happened.
//!
//! ## What is real here and what is declared
//!
//! [`OwnLinker`] does the whole step itself through [`crate::elf`], and it is
//! what `cc::driver` uses on an ELF host. `src/cc/check.sh` links and RUNS 394
//! programs against static glibc through it: 394 passed, 0 failed. The
//! platform is asked only where its own startup objects and C library live,
//! which is a path and not a link.
//!
//! [`SystemLinker`] builds a command line for the platform's linker, and is
//! what runs on Windows, where the output would have to be PE/COFF and this
//! tree cannot write that yet. It is kept because it is the live path on that
//! host, not as a fallback on this one.
//!
//! [`GoLinker`] does the whole step itself through [`crate::golink`]. It
//! reads Go's own object format out of the archives, resolves across all five
//! of its symbol tables, lays the program out by symbol kind, applies Go's
//! relocations, builds `runtime.pclntab`, the find-function table, the two
//! garbage-collection programs and the package-init lists, fills the
//! moduledata and writes the executable. `tools/layer.sh` links a Go program
//! that way and RUNS it. It refuses one thing by name: a link with no
//! `--importcfg`, because an archive does not say which package it is.

use std::path::{Path, PathBuf};

/// What one link does. Everything the tool needs is declared by the caller and
/// nothing is read out of the environment, which is this project's rule
/// everywhere a toolchain is involved: the tool is a fact in the key rather
/// than ambient state.
pub struct Job {
    /// The objects, in the order the caller wants them seen. Order matters to
    /// a linker and sorting them here would be a quiet change to the output.
    pub objects: Vec<PathBuf>,
    /// Where the result goes.
    pub output: PathBuf,
    /// The linker program, declared.
    pub tool: String,
    /// Arguments the linker needs before the objects.
    pub flags: Vec<String>,
}

/// The last build-time step for a language that reaches machine code.
pub trait Linker {
    /// Which protocol this is, for a report and for the register.
    fn protocol(&self) -> &'static str;

    /// THE COMMAND LINE THIS PROTOCOL BUILDS, WITHOUT RUNNING IT.
    ///
    /// Separate from [`Linker::link`] so that there is something here a test
    /// can check. The first version of this module had neither: `link`
    /// spawned a process, so the only testable surface was a register whose
    /// entries a test compared against the classes' own strings - a test that
    /// a string equals the same string somewhere else, which passes whether
    /// or not anything works. The argument ORDER is the part that goes wrong
    /// in a linker invocation, and it is exactly what this exposes.
    fn command(&self, job: &Job) -> Result<Vec<String>, String>;

    /// Build the command line and run it.
    fn link(&self, job: &Job) -> Result<(), String> {
        let argv = self.command(job)?;
        let (tool, args) = argv.split_first().expect("a command has a program");
        run(tool, args)
    }
}

/// The platform's own linker, reached through whatever the caller declared.
///
/// Used today by `cc::driver` for C and C++. The same protocol serves Rust and
/// Swift, which is not a claim about this tree building them - it is the
/// reason our own C objects can be linked beside gcc's at all, which
/// [033](../experiments/033-libuv-built-and-tested/RESULT.md) measured at
/// library scale: an archive of gcc's 35 objects with exactly one of ours
/// swapped in, 35 times, with libuv's own suite run against each.
pub struct SystemLinker;

impl Linker for SystemLinker {
    fn protocol(&self) -> &'static str {
        "system"
    }

    fn command(&self, job: &Job) -> Result<Vec<String>, String> {
        if job.objects.is_empty() {
            return Err("nothing to link: no objects were given".into());
        }
        // FLAGS, THEN OBJECTS, THEN THE OUTPUT. The order is the protocol:
        // this linker resolves symbols left to right, so an object placed
        // after the library that needs it fails to resolve - which is the
        // commonest way a correct set of inputs produces a broken link.
        let mut argv = vec![job.tool.clone()];
        argv.extend(job.flags.clone());
        argv.extend(job.objects.iter().map(|o| o.display().to_string()));
        argv.push("-o".into());
        argv.push(job.output.display().to_string());
        Ok(argv)
    }
}

/// The linker in this tree, doing the whole step itself.
///
/// [`SystemLinker`] hands the objects to `ld` through the C driver.
/// `OwnLinker` hands them to [`crate::elf`], which reads them, resolves the
/// symbols, pulls the archive members it needs to a fixpoint, applies the
/// relocations, builds the global offset table, lays out the thread-local
/// template, writes the ifunc table glibc's startup applies, and emits the
/// executable. No other linker is involved.
///
/// ## Asking the toolchain where its files are is not delegating the link
///
/// A C program does not begin at `main`. It begins in `crt1.o`, which the
/// platform ships, and it needs `crti.o`/`crtn.o` for `_init`, gcc's
/// `crtbeginT.o`/`crtend.o` for the static constructor lists, `libc.a` and
/// `libgcc.a`. Those files are the platform's, not ours, and no linker
/// invents them - `ld` is handed them by the compiler driver, from the same
/// `-print-file-name` query used here. What that query returns is a PATH. The
/// reading, resolving, relocating and writing is all ours, which is the part
/// that was previously somebody else's.
///
/// `libm.a` on a GNU system is a linker script rather than an archive, and
/// [`crate::elf`] expands those, so it is listed here like any other input.
pub struct OwnLinker;

/// Where the platform keeps one of its startup objects or libraries.
///
/// `cc -print-file-name=X` prints X back unchanged when it does not know it,
/// which would be passed on as a relative path and fail to open with a
/// confusing message. Caught here instead, naming the file and the tool.
fn platform_file(cc: &str, name: &str) -> Result<PathBuf, String> {
    let out = std::process::Command::new(cc)
        .arg(format!("-print-file-name={name}"))
        .output()
        .map_err(|e| format!("{cc}: {e}"))?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() || path == name {
        return Err(format!(
            "{cc} does not know where `{name}` is, so a C program cannot be started: it is the platform's own startup object or library, not ours to supply"
        ));
    }
    Ok(PathBuf::from(path))
}

impl Linker for OwnLinker {
    fn protocol(&self) -> &'static str {
        "system"
    }

    /// The inputs, in the order a static link needs them.
    ///
    /// The order is the protocol here exactly as it is for [`SystemLinker`]:
    /// the startup objects first, the program's own objects next, the
    /// libraries after the code that needs them, and the terminators last.
    /// `crtend.o`/`crtn.o` close the lists `crtbeginT.o`/`crti.o` open, so
    /// they cannot float.
    fn command(&self, job: &Job) -> Result<Vec<String>, String> {
        if job.objects.is_empty() {
            return Err("nothing to link: no objects were given".into());
        }
        let cc = &job.tool;
        let mut argv = vec!["crate::elf".to_string()];
        for f in ["crt1.o", "crti.o", "crtbeginT.o"] {
            argv.push(platform_file(cc, f)?.display().to_string());
        }
        argv.extend(job.objects.iter().map(|o| o.display().to_string()));
        for f in ["libc.a", "libm.a", "libgcc.a", "libgcc_eh.a"] {
            argv.push(platform_file(cc, f)?.display().to_string());
        }
        for f in ["crtend.o", "crtn.o"] {
            argv.push(platform_file(cc, f)?.display().to_string());
        }
        argv.push("-o".into());
        argv.push(job.output.display().to_string());
        Ok(argv)
    }

    fn link(&self, job: &Job) -> Result<(), String> {
        let argv = self.command(job)?;
        // The first entry names this linker and the last two are the output,
        // so the inputs are what lies between.
        let inputs: Vec<PathBuf> = argv[1..argv.len() - 2].iter().map(PathBuf::from).collect();
        crate::elf::link(&inputs, &job.output, false)
    }
}

/// Go's own linker, which is a different protocol and not a different flavour
/// of the same one.
///
/// Go's objects are not ELF, so the system linker cannot read them whatever
/// flags it is given. `go tool link` is the program, and its argument order is
/// its own: the output first and exactly one entry archive last, where the
/// system linker takes a list.
///
/// DOES THE STEP, AND THE BAR IT HAD TO CLEAR WAS SET BY [`OwnLinker`].
///
/// An earlier version built a `go tool link` command line and called that
/// owning the step, on the grounds that [`SystemLinker`] invokes the
/// platform's linker too. That reasoning did not hold once there was a linker
/// in this tree that reads objects, resolves symbols, applies relocations and
/// writes an executable - so "owning the step" had a standard, and invoking
/// somebody else's linker was not it. This clears that bar: nothing in the Go
/// path shells out, and `go tool link` is never called.
///
/// What a Go executable needs beyond the sum of its objects, all of it built
/// here: `runtime.pclntab` with the function index, the names, the file
/// tables and every function's pc-value programs; the find-function table;
/// `runtime.gcdata` and `runtime.gcbss`, the two garbage-collection programs
/// the collector reads before `main`; the package-init schedule, in dependency
/// order; and the 568-byte moduledata that points at all of it.
///
/// THE ONE THING IT REFUSES, AND WHY. An `importcfg` maps an import path to
/// the archive holding that package, and nothing else does: an archive does
/// not say what package it is - the second line of its text preamble says
/// `main` when `go tool compile` is run by hand, and a build id for anything
/// out of the build cache. Go's own linker is handed the same mapping for the
/// same reason.
pub struct GoLinker;

impl Linker for GoLinker {
    fn protocol(&self) -> &'static str {
        "go"
    }

    fn command(&self, job: &Job) -> Result<Vec<String>, String> {
        let cfg = importcfg_of(job)?;
        Ok(vec![
            "crate::golink".to_string(),
            cfg.display().to_string(),
            "-o".to_string(),
            job.output.display().to_string(),
        ])
    }

    fn link(&self, job: &Job) -> Result<(), String> {
        let cfg = importcfg_of(job)?;
        let packages = crate::golink::importcfg(&cfg)?;
        crate::golink::link_to(&packages, &job.output)
    }
}

/// The `importcfg` a Go link needs, out of the job's flags.
///
/// Refused by name when it is absent, because the alternative is guessing an
/// import path from an archive's filename and linking a program whose
/// cross-package references all resolve to the wrong package.
fn importcfg_of(job: &Job) -> Result<PathBuf, String> {
    let mut it = job.flags.iter();
    while let Some(f) = it.next() {
        if f == "--importcfg" {
            return it
                .next()
                .map(PathBuf::from)
                .ok_or_else(|| "--importcfg needs a path".to_string());
        }
        if let Some(rest) = f.strip_prefix("--importcfg=") {
            return Ok(PathBuf::from(rest));
        }
    }
    Err(format!(
        "linking Go needs an `--importcfg`, and {} object(s) were given \
without one. It maps an import path to the archive holding that package, and \
nothing else carries that mapping: an archive does not say what package it \
is. `go build -work` leaves the file in its work directory, and Go's own \
linker is handed the same one",
        job.objects.len()
    ))
}

/// Run a tool and report what it SAID rather than only that it failed.
///
/// A linker error nobody can see is a compiler that does not work for a reason
/// nobody can find. Moved here from `cc::driver` with the sentence that was
/// written above it there.
fn run(tool: &str, args: &[String]) -> Result<(), String> {
    let out = std::process::Command::new(tool)
        .args(args)
        .output()
        .map_err(|e| format!("could not run `{tool}`: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let mut msg = format!("`{tool}` failed");
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !stderr.trim().is_empty() {
        msg.push_str(":\n");
        for line in stderr.lines().take(20) {
            msg.push_str("  ");
            msg.push_str(line);
            msg.push('\n');
        }
    }
    Err(msg)
}

/// THE PLATFORM TOOLS THIS TREE SPAWNS, NAMED IN ONE PLACE.
///
/// `cc::driver` declared them - `--assembler`, `--assembler-flag`,
/// `--linker`, with a doc saying in as many words that
/// `clang --target=x86_64-unknown-linux-gnu` is an assembler on a machine
/// without `as`. `crate::emitter::emit_machine_code` ASSUMED them, passing the
/// literals "as" and "cc". So the five machine-code cases of the cargo suite
/// could not be pointed at anything, on a host where neither program exists.
///
/// MEASURED ON THE HOST THAT HAS NEITHER. The assembly this tree emits is
/// System V and ELF - `.type main, @function`, `.note.GNU-stack`, AT&T
/// operands - and two clangs already installed on that machine assemble it
/// into a 824-byte ELF object, exit 0, with `--target=x86_64-unknown-linux-gnu`
/// and nothing downloaded. LINKING then wanted the other half of a toolchain:
/// `ld.lld` named `Scrt1.o`, `crti.o`, `crtbeginS.o`, `crtendS.o`, `crtn.o`,
/// `-lgcc`, `-lgcc_s` and `-lc`, and the sysroot carried include trees only.
/// `make_sysroot` in tools/all.sh carries them now - 47MB to 54MB - and the
/// same clang links our object into a 5,720-byte ELF which RUNS and returns 7
/// from `int main(void){return 7;}`. The assembler and the linker stay two
/// separate choices, because a host can have one and not the other, and this
/// host was exactly that host for a day.
///
/// AND BOTH TAKE FLAGS, WHICH IS WHAT MADE THAT SYSROOT REACHABLE AT ALL. The
/// assembler had `AS_FLAGS_ENV` from the start. The linker had no such thing,
/// so there was nowhere to put the `--target=` and `--sysroot=` that a link on
/// this host needs, and the only route left was a generated wrapper carrying
/// absolute paths - which is what tools/librarian-via-windows.sh does, for the
/// reason it states plainly: a file like that cannot be committed. Two
/// programs spawned the same way, one of which could be configured, for no
/// cause anybody could name.
///
/// A NAME, NOT A PATH, AND NOT A SWITCH. This is deliberately not a flag that
/// turns the step off: a host with no assembler must still FAIL the five cases
/// rather than skip them, which is what `tools/all.sh` arranges by reaching
/// the cargo row before it consults the row's needs.
pub const AS_ENV: &str = "LIBRARIAN_AS";
/// Arguments the assembler needs before its input, space separated.
pub const AS_FLAGS_ENV: &str = "LIBRARIAN_AS_FLAGS";
/// The program that links an object into a program.
pub const CC_ENV: &str = "LIBRARIAN_CC";
/// Arguments the linker needs before the objects.
pub const CC_FLAGS_ENV: &str = "LIBRARIAN_CC_FLAGS";
/// What a POSIX host calls its assembler.
pub const DEFAULT_AS: &str = "as";
/// What a POSIX host calls the driver that links.
pub const DEFAULT_CC: &str = "cc";
/// The driver that links a C++ program.
///
/// A THIRD NAME AND NOT A SECOND, because C++ links against its own runtime:
/// `cxx::driver` has always used `c++` where `cc::driver` uses `cc`, and
/// collapsing the two would link a C++ program without libstdc++. This was
/// found by running the suite with the other two pointed at a reachable tool
/// and watching C++ alone still report `could not run \`as\`` - the literal,
/// because that driver had its own.
pub const CXX_ENV: &str = "LIBRARIAN_CXX";
/// What a POSIX host calls the driver that links C++.
pub const DEFAULT_CXX: &str = "c++";
/// Arguments the C++ linker needs before the objects.
///
/// SEPARATE FROM `CC_FLAGS_ENV` FOR THE REASON THE NAMES ARE SEPARATE. The
/// two drivers reach different programs, so one shared setting would be
/// correct only for as long as both happened to want the same arguments, and
/// would be a second thing stated in one place for two readers.
pub const CXX_FLAGS_ENV: &str = "LIBRARIAN_CXX_FLAGS";

/// A configured name or the default, with an empty setting treated as unset.
///
/// PURE, so the policy is testable without touching the environment - which
/// `cargo test` could not do safely anyway, because its cases run in parallel
/// threads of one process and an environment variable belongs to all of them.
pub fn tool_from(configured: Option<&str>, default: &str) -> String {
    match configured.map(str::trim) {
        Some(v) if !v.is_empty() => v.to_string(),
        _ => default.to_string(),
    }
}

/// Flags from one space-separated setting, or none.
pub fn flags_from(configured: Option<&str>) -> Vec<String> {
    configured
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// The assembler to spawn, and the arguments it needs first.
pub fn platform_assembler() -> (String, Vec<String>) {
    (
        tool_from(std::env::var(AS_ENV).ok().as_deref(), DEFAULT_AS),
        flags_from(std::env::var(AS_FLAGS_ENV).ok().as_deref()),
    )
}

/// The linker to spawn, and the arguments it needs before the objects.
pub fn platform_linker() -> (String, Vec<String>) {
    (
        tool_from(std::env::var(CC_ENV).ok().as_deref(), DEFAULT_CC),
        flags_from(std::env::var(CC_FLAGS_ENV).ok().as_deref()),
    )
}

/// The C++ linker to spawn, and the arguments it needs before the objects.
pub fn platform_cxx_linker() -> (String, Vec<String>) {
    (
        tool_from(std::env::var(CXX_ENV).ok().as_deref(), DEFAULT_CXX),
        flags_from(std::env::var(CXX_FLAGS_ENV).ok().as_deref()),
    )
}

/// Assemble one `.s` into one `.o` with the declared assembler.
///
/// Not a linker, and here anyway: it is the step immediately before the link
/// and it has the same shape - a declared external tool, its arguments, and an
/// error worth printing. `cc::driver` had its own copy of `run` for this and
/// for the link; one copy is better than two that drift.
///
/// THIS DOC WAS ATTACHED TO THE WRONG ITEM FOR ONE COMMIT. The block of
/// declarations above was inserted between it and this function, so rustdoc
/// read it as the documentation of `AS_ENV` and `assemble` had none. Nothing
/// failed and nothing warned, which is the part worth writing down: a doc
/// comment is bound to an item BY POSITION, and inserting anything between
/// the two silently rehomes it.
pub fn assemble(tool: &str, flags: &[String], asm: &Path, obj: &Path) -> Result<(), String> {
    let mut args = flags.to_vec();
    args.extend([
        "-c".into(),
        asm.display().to_string(),
        "-o".into(),
        obj.display().to_string(),
    ]);
    run(tool, &args)
}

/// WHETHER THE STEP WORKS AND WHETHER WE DO IT ARE TWO QUESTIONS, AND ONE
/// BOOLEAN WAS ANSWERING BOTH.
///
/// `implemented: true` on the system protocol was true - programs link - and
/// it was printed as "ours" by `librarian stages`, which was not. The step
/// worked because `ld` did it. Those are the two things this project must
/// never let one field blur, so there are two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Done {
    /// This tree does the whole step itself.
    Ours,
    /// This tree does it for some inputs and somebody else's tool still does
    /// the rest. The string names exactly what is missing, because a
    /// half-owned step reported as owned is the shape of every false green
    /// here.
    Partly(&'static str),
    /// Not written. The string names what would have to be.
    No(&'static str),
}

impl Done {
    /// What `librarian stages` prints in the second column.
    pub fn label(&self) -> &'static str {
        match self {
            Done::Ours => "ours",
            Done::Partly(_) => "partly",
            Done::No(_) => "-",
        }
    }

    /// What is missing, or nothing.
    pub fn missing(&self) -> Option<&'static str> {
        match self {
            Done::Ours => None,
            Done::Partly(w) | Done::No(w) => Some(w),
        }
    }
}

/// One linker protocol, and which languages arrive on it.
pub struct Protocol {
    /// What [`Linker::protocol`] returns.
    pub name: &'static str,
    /// The program, or family of them.
    pub tool: &'static str,
    /// Languages that reach machine code through it, as this tree understands
    /// them. Not a claim that this tree builds them.
    pub languages: &'static [&'static str],
    /// Whether the step works at all through this protocol.
    pub implemented: bool,
    /// And whether WE do it, which is the different question.
    pub done: Done,
    /// What moves a language between protocols, because the membership above
    /// is a default and not a property.
    pub moves_when: &'static str,
}

/// THE TWO PROTOCOLS, DECLARED, SO THAT THE MAP IS IN THE CODE.
///
/// This register exists for the same reason `crate::harnesses` does: a map
/// kept in somebody's head cannot be wrong in a way anything notices. The
/// backward chain from the processor is a real piece of design - it is what
/// says there are two linkers and not five - and until this file it lived in a
/// conversation.
pub const PROTOCOLS: &[Protocol] = &[
    Protocol {
        name: "system",
        tool: "ld, lld or mold on Linux; link.exe or lld-link on Windows",
        languages: &["c", "c++", "rust", "swift"],
        implemented: true,
        done: Done::Partly(
            "an import directory, base relocations and an exception \
directory on PE, and a Swift toolchain to test against. On ELF the step is \
ours end to end for C, C++ AND RUST: src/cc/check.sh links and RUNS 394 \
programs against static glibc through crate::linker::OwnLinker, and rustc \
hands this linker its own link line - three objects, nineteen rlibs and static \
glibc - for a program using the standard library that then prints and exits 0, \
the same as rustc's own link. Rust needed the local-dynamic and \
general-dynamic thread-local models relaxed to initial-exec, which a static \
link can do because there is only one module. Swift emits ELF objects and \
links the same way: swiftc compiles to an ELF object, this linker is handed \
that object with the static standard library - swiftCore, Concurrency, \
StringProcessing, RegexParser, dispatch, BlocksRuntime and libstdc++, 1,008 \
objects once the archives are walked - and the program prints and exits 0. \
That needed COMDAT groups, section-boundary symbols for Swift's metadata \
sections, an unwind header the C++ runtime finds through PT_GNU_EH_FRAME, and \
weak-symbol resolution that does not let a later weak definition overwrite an \
earlier one. On Windows crate::coff reads COFF objects and writes a PE that \
RUNS - a freestanding object linked by us exits with 7 - but with no import \
directory nothing can call into a DLL, so nothing using the C library links \
there and cc::driver still calls link.exe on that host",
        ),
        moves_when: "cgo arrives: an external link is what cgo needs, so a Go \
build with cgo in it comes here",
    },
    Protocol {
        name: "go",
        tool: "ours, end to end. crate::golink and the six modules around it \
read Go's own object format, lay the program out and write the executable; \
`go tool link` is never called",
        languages: &["go"],
        implemented: true,
        done: Done::Partly(
            "a front end that writes GO OBJECTS, cgo, debug information, \
and pointer maps for the symbols that carry no Go type. THE STEP ITSELF IS \
OURS AND THE PROGRAM RUNS: tools/layer.sh links a Go program through \
crate::golink and runs it, and what that needed beyond the objects was the \
pclntab, the find-function table, the two garbage-collection programs, the \
package-init schedule and a 568-byte moduledata, all built here. What is not \
done, and WHICH FRONT END IS MEANT: crate::go does compile Go, through \
crate::x64 to machine code that links by the system protocol above. What this \
protocol eats is Go's own object format, and nothing here writes one, so the \
objects it is given still come from `go tool compile`. cgo would move the link \
to the system protocol and is untried. No DWARF and no ELF section headers in the \
image, so a debugger sees bare addresses where the runtime's own backtraces \
read perfectly. And 5,562 symbols in the writable region carry no Go type, so \
crate::gogcprog cannot describe their pointers - the collector will treat \
those words as scalars, which is a liveness bug under memory pressure rather \
than at start-up, and it is the next thing to close",
        ),
        moves_when: "a Rust or Swift build is pointed straight at lld rather \
than through the C driver, which takes it off the driver and not off this \
protocol - the protocol is the same one either way",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protocol_is_declared_and_every_declared_one_has_a_class() {
        // The register and the code, held together. A protocol with no class
        // is a map of something that does not exist, and a class with no entry
        // is a stage `librarian stages` does not print.
        let classes: Vec<&'static str> =
            vec![SystemLinker.protocol(), GoLinker.protocol()];
        for p in PROTOCOLS {
            assert!(
                classes.contains(&p.name),
                "{} is declared and no class answers to it",
                p.name
            );
            assert!(!p.tool.is_empty(), "{} names no tool", p.name);
            assert!(!p.languages.is_empty(), "{} serves no language", p.name);
            // WORKS AND OURS ARE TWO QUESTIONS. A protocol that claims the
            // whole step is ours must name no missing piece, and one that
            // admits a missing piece must say what it is - which is the
            // difference one boolean was blurring when `stages` printed
            // "ours" for a step `ld` was doing.
            match p.done {
                Done::Ours => assert!(
                    p.done.missing().is_none(),
                    "{} claims the step entirely and still names something missing",
                    p.name
                ),
                _ => assert!(
                    p.done.missing().map(|m| m.len() > 30).unwrap_or(false),
                    "{} does not say what is missing, so `partly` and `-` read \
as the same thing to a reader",
                    p.name
                ),
            }
            assert!(
                !p.moves_when.is_empty(),
                "{} does not say what moves a language onto or off it, and the \
membership is a default rather than a property",
                p.name
            );
        }
        for c in &classes {
            assert!(
                PROTOCOLS.iter().any(|p| &p.name == c),
                "the class {c} is not in PROTOCOLS, so nothing prints it"
            );
        }
        // FIVE LANGUAGES REACH MACHINE CODE AT BUILD TIME, and the split is
        // four and one. If a sixth appears here, the chain backwards from the
        // processor has changed and this number is where that is noticed.
        let all: usize = PROTOCOLS.iter().map(|p| p.languages.len()).sum();
        assert_eq!(all, 5, "the machine-code branch is five languages");
    }

    /// THE ONE THING THE GO LINKER REFUSES, AND IT IS NOT THE LINK.
    ///
    /// This test used to assert that linking Go was "not implemented" and
    /// that the refusal named the pclntab and the moduledata as the gap. Both
    /// sentences were true when they were written and both are now false: the
    /// pclntab, the moduledata, the garbage-collection programs and the
    /// init schedule are all built here and the program runs.
    ///
    /// The test that used to live here warned about exactly this - "a test
    /// can pin a refusal to a reason that has already been dealt with, and
    /// then it is the test keeping the stale sentence alive" - so this is
    /// that warning being acted on rather than quoted.
    ///
    /// What remains refusable is a link with no `importcfg`. An archive does
    /// not say what package it is, so without the mapping every
    /// cross-package reference would resolve into the wrong package, and
    /// guessing from a filename would produce a program that links and is
    /// wrong.
    #[test]
    fn linking_go_without_the_package_mapping_is_refused_by_name() {
        let job = Job {
            objects: vec![PathBuf::from("a.o")],
            output: PathBuf::from("a.out"),
            tool: "ld".into(),
            flags: Vec::new(),
        };
        let err = GoLinker
            .link(&job)
            .expect_err("no importcfg, so which package is which is unknown");
        assert!(err.contains("importcfg"), "{err}");
        assert!(
            err.contains("does not say what package it is"),
            "the refusal must say WHY the mapping cannot be derived: {err}"
        );

        // And with one, the command line names our own linker rather than
        // `go tool link` - which is the thing this class exists not to do.
        let job = Job {
            objects: vec![PathBuf::from("a.o")],
            output: PathBuf::from("a.out"),
            tool: "ld".into(),
            flags: vec!["--importcfg".into(), "icfg.link".into()],
        };
        let argv = GoLinker.command(&job).expect("a command line");
        assert_eq!(argv[0], "crate::golink", "{argv:?}");
        assert!(
            !argv.iter().any(|a| a.contains("go tool")),
            "the Go step is ours and must not shell out: {argv:?}"
        );

        // The register says this protocol is PARTLY ours: the step is done
        // and a front end writing GO OBJECTS, cgo and debug information are
        // not. What must never happen is the register claiming the whole step
        // while something in it is still somebody else's.
        //
        // AND THE WORD "front end" HAS TO STAY QUALIFIED HERE. crate::go
        // compiles Go now, to machine code through crate::x64, which links by
        // the system protocol. This protocol eats Go's own object format and
        // nothing in this tree writes one - so the gap is real and naming it
        // "a front end" alone now reads as a gap that has been closed.
        let go = PROTOCOLS
            .iter()
            .find(|p| p.name == "go")
            .expect("the go protocol is declared");
        assert!(
            !matches!(go.done, Done::Ours),
            "nothing here writes a Go object, so the step is not whole"
        );
        let missing = go.done.missing().expect("a named gap");
        assert!(
            missing.contains("GO OBJECTS"),
            "the front-end gap here is a writer of Go's own object format, and \
an unqualified `front end` now reads as the gap crate::go closed: {missing}"
        );
        assert!(
            missing.contains("crate::go does compile Go"),
            "the gap must say what DOES exist, or a reader checks crate::go and \
concludes the register is simply out of date: {missing}"
        );
    }

    /// THE TWO PATHS THAT SPAWN AN ASSEMBLER MUST NAME IT THE SAME WAY, AND
    /// ONE OF THEM USED A LITERAL.
    ///
    /// `cc::driver` took `--assembler` and `--linker` and documented the case
    /// they exist for. `crate::emitter::emit_machine_code` passed "as" and
    /// "cc" as literals, so the five machine-code cases of the cargo suite
    /// could not be pointed anywhere - on a host with neither program they
    /// could only fail, and the only thing a reader could do about it was
    /// read a commit message.
    ///
    /// This is the fifth thing in this chain that was stated in two places
    /// and drifted, after the timed window, the warm-up, the repetition count
    /// and the thread count.
    #[test]
    fn the_emitter_and_the_c_driver_name_the_same_platform_tools() {
        // THE POLICY, PURE. An environment variable belongs to the whole
        // process and `cargo test` runs its cases in parallel threads of one,
        // so a test that SET one would race every other case. The pure
        // functions are what the policy lives in for that reason.
        assert_eq!(tool_from(None, DEFAULT_AS), "as");
        assert_eq!(tool_from(Some("clang"), DEFAULT_AS), "clang");
        // An empty or blank setting is unset, not a tool called "".
        assert_eq!(tool_from(Some(""), DEFAULT_AS), "as");
        assert_eq!(tool_from(Some("   "), DEFAULT_AS), "as");
        // A path with spaces around it is still that path.
        assert_eq!(tool_from(Some(" as.cmd "), DEFAULT_AS), "as.cmd");

        assert!(flags_from(None).is_empty());
        assert_eq!(
            flags_from(Some("--target=x86_64-unknown-linux-gnu -g")),
            vec!["--target=x86_64-unknown-linux-gnu", "-g"]
        );
        // Blank is no flags rather than one empty flag, which an assembler
        // would reject as a file it cannot find.
        assert!(flags_from(Some("  ")).is_empty());

        // AND THE C DRIVER'S DEFAULTS COME FROM HERE RATHER THAN FROM A
        // LITERAL, which is the drift this test exists to stop.
        let (tool, flags) = platform_assembler();

        let o = crate::cc::driver::parse_args(&["t.c".to_string()])
            .expect("one input file is a complete command line");
        assert_eq!(o.assembler, tool, "the C driver and the emitter disagree");
        assert_eq!(o.assembler_flags, flags);
        assert_eq!(o.linker, platform_linker().0);
        // AND THE LINKER'S FLAGS, which did not exist until the sysroot grew
        // the libraries that need `--sysroot=` to be reachable. A linker that
        // can be named but not configured is one wrapper script away from
        // working, and a wrapper is the thing that cannot be committed.
        assert_eq!(o.linker_flags, platform_linker().1);

        // AND THE C++ DRIVER, which is the one that was missed. Both drivers
        // spawn the same assembler and DIFFERENT linkers, because C++ links
        // against its own runtime - so this asserts the sameness and the
        // difference, or a later tidy-up collapses the two and links a C++
        // program without libstdc++.
        let x = crate::cxx::driver::parse_args(&["t.cpp".to_string()])
            .expect("one input file is a complete command line");
        assert_eq!(x.assembler, tool, "the C++ driver and the emitter disagree");
        assert_eq!(x.assembler_flags, flags);
        assert_eq!(x.linker, platform_cxx_linker().0);
        assert_eq!(x.linker_flags, platform_cxx_linker().1);
        assert_ne!(
            platform_cxx_linker().0,
            platform_linker().0,
            "C++ links against its own runtime and must not share the C linker"
        );
    }

    #[test]
    fn linking_nothing_is_refused_rather_than_asked_of_the_tool() {
        // An empty object list reaches `ld` as `ld -o a.out`, which fails with
        // the linker's own message about no input - a confusing way to learn
        // that the caller had nothing to link.
        let job = Job {
            objects: Vec::new(),
            output: PathBuf::from("a.out"),
            tool: "definitely-not-a-linker".into(),
            flags: Vec::new(),
        };
        let err = SystemLinker.link(&job).expect_err("nothing to link");
        assert!(err.contains("nothing to link"), "{err}");
    }
}
