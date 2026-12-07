//! `librarian cc` - the compiler driver.
//!
//! It exists this early, with only two stages behind it, on purpose. A
//! preprocessor validated by its own unit tests is a preprocessor validated
//! against its author's imagination, and this repository has written that
//! sentence about a Collection four times
//! ([010](../../experiments/010-native-interface-extraction/RESULT.md) says it
//! five). Being able to point the thing at `uv.h` is worth more than another
//! twenty tests.
//!
//! `-E` is therefore the first mode, and it is the one that finds out whether
//! any of this can read real code.

use std::path::PathBuf;

// The last two steps before the processor live in `crate::linker`, which
// is shared by every language that reaches machine code at build time.
// Imported as `_` because only the trait method is wanted here.
use crate::linker::Linker as _;

use super::lex::{Kind, Sources, Token};
use super::pp::Pp;

pub struct Options {
    pub input: PathBuf,
    /// THE OTHER INPUTS, when a command line names more than one.
    ///
    /// G-57: two sources on one command line were refused as `more than one
    /// input file` and so were two objects, so neither route a Makefile uses
    /// existed and every program this compiler could build was one file long.
    /// `input` stays the FIRST one, so every one-unit path through this driver
    /// is unchanged and reads the field it always read.
    ///
    /// Objects and archives named on the command line are in here too: a
    /// command line is a list of things to turn into one program, and which of
    /// them need compiling first is decided by `multi`, not here.
    pub extra: Vec<PathBuf>,
    /// Every argument that is not an input, not `-o` with its value and not
    /// `-c`.
    ///
    /// G-57: a per-unit compile is this driver called again with the same flags
    /// and one source, so the flags have to be handed on. They are recorded
    /// HERE, as the loop decides what each argument is, rather than recovered
    /// afterwards by comparing strings - `-I` whose value happened to equal a
    /// source's name would have been dropped by a comparison, and silently.
    pub carried: Vec<String>,
    pub output: Option<PathBuf>,
    /// Preprocess only.
    pub preprocess_only: bool,
    /// Parse and type-check only, emitting nothing.
    pub syntax_only: bool,
    /// Emit assembly and stop.
    pub asm_only: bool,
    /// Assemble to an object and stop.
    pub compile_only: bool,
    /// The assembler and the linker, declared rather than assumed, so that
    /// which ones were used is a fact that can go into an identity.
    pub assembler: String,
    /// Arguments the assembler needs before its input, declared one at a time
    /// so a program path containing a space stays one word.
    ///
    /// `clang --target=x86_64-unknown-linux-gnu` is an assembler on a machine
    /// with no `as`, and it is one argument away from being unusable here.
    pub assembler_flags: Vec<String>,
    pub linker: String,
    /// Arguments the linker needs before the objects, declared one at a time
    /// for the same reason the assembler's are.
    ///
    /// `clang --target=x86_64-unknown-linux-gnu --sysroot=<dir>` is a linker
    /// on a machine with no `cc`, and without this it was a name with nowhere
    /// to put either argument.
    pub linker_flags: Vec<String>,
    pub includes: Vec<PathBuf>,
    pub system_includes: Vec<PathBuf>,
    pub defines: Vec<String>,
    pub undefines: Vec<String>,
    /// Print the files opened, like `cc -H`, because that list is what a unit's
    /// identity is built from.
    pub list_headers: bool,
    /// DEPENDENCY OUTPUT: the same list `-H` prints, as a make rule.
    ///
    /// This compiler already knew every file a unit reads - `-H` has printed
    /// them all along, and the published key is BUILT from that list, which is
    /// the whole reason this compiler exists. What it could not do was say so
    /// in the one format a build system reads, so it could not be dropped into
    /// a Make or Ninja build at all. That was G-44, and it was a formatter
    /// rather than a missing capability.
    ///
    /// `None` means no rule. `Some(false)` is `-M`/`-MM`, which write the rule
    /// INSTEAD of compiling; `Some(true)` is `-MD`/`-MMD`, which write it
    /// beside the object and compile as usual.
    pub dep_rule: Option<bool>,
    /// Whether system headers go in the rule: `-M` and `-MD` include them,
    /// `-MM` and `-MMD` leave them out.
    ///
    /// A build does not want them: `/usr/include/stdio.h` changing means the
    /// libc was upgraded, and a Makefile that depended on it would rebuild
    /// the world. gcc draws the line at "found in a system directory", which
    /// is the line drawn here, from the directories this compile was GIVEN -
    /// not from a guess about which paths look systemish.
    pub dep_system: bool,
    /// Where the rule goes, from `-MF`. With a rule that replaces the compile
    /// and no `-MF`, it goes to stdout, like gcc.
    pub dep_file: Option<PathBuf>,
    /// The target named on the left of the rule, from `-MT`. The default is
    /// the object this compile would produce.
    pub dep_target: Option<String>,
    /// WHICH OBJECT CONTAINER `-c` WRITES, from `--target`. ELF unless a
    /// Darwin triple said otherwise - see [`our_target`] and G-43.
    pub format: crate::asm::Format,
    /// WHICH CODE GENERATOR RUNS, from `--target` - see [`Arch`] and G-33.
    pub arch: Arch,
    /// Write the published surface and the key here, from the SAME parse that
    /// produces the object. This is the flag the compiler exists for.
    pub publish: Option<PathBuf>,
    /// Emit every published row, not only the used ones. For diagnosis.
    pub publish_whole: bool,
    /// Print how long deriving the key took, to stderr. Reporting only.
    pub publish_timing: bool,
    /// Print where this compile's time went - read, intern, lex, the rest of
    /// preprocessing, the parse, the walk, codegen - to stderr, as one line of
    /// `key=value`. Reporting only, and the numbers come from counters the
    /// preprocessor keeps in itself rather than from a profiler, so they can be
    /// read on a machine with no profiler on it.
    pub stage_timing: bool,
    /// WHETHER TO REPORT WHAT THIS COMPILE COST IN MEMORY.
    ///
    /// G-59: the machine's memory is measured and nothing said what a compile
    /// does with it, so there was no figure to schedule against, to compare
    /// two derivation routes by, or to notice growing. `crate::memory` says
    /// how each host is asked.
    ///
    /// ON BY DEFAULT, and that was a decision against gcc's habit. gcc has
    /// `-fmem-report` and keeps it off; G-59 asks for the figure in an
    /// ORDINARY compile, on the grounds that a figure nobody is looking at is
    /// a figure nobody notices growing. `--no-memory-report` turns it off for
    /// a harness that diffs this compiler's output line for line.
    ///
    /// It goes to STDOUT rather than stderr, where a compile prints nothing on
    /// success, because stderr is what the suites in this tree read when they
    /// want to know why something failed.
    pub memory_report: bool,
    /// WHETHER TO SAY WHAT THE FILE DOES THAT IS LEGAL AND PROBABLY NOT MEANT.
    ///
    /// G-37: `-Wall -Wextra` over a declared-and-never-used local and an
    /// assignment in an `if` condition produced nothing, where the control
    /// gives a warning for each.
    ///
    /// OFF by default and asked for by `-Wall`, `-Wextra` or `-W`, which is
    /// what the control does. Honouring these is NOT the silent honouring the
    /// branch below warns about: a warning goes to stderr and the object file
    /// is byte for byte the one the same command without them produces, so
    /// nothing here becomes a fact in the identity. If a `-W` flag ever
    /// changes what is EMITTED it has to be declared first.
    pub warn: bool,
    /// WHETHER THE OUTPUT IS POSITION-INDEPENDENT, from `-pie` - G-41.
    pub pie: bool,
    /// WHETHER THE OUTPUT IS A SHARED OBJECT, from `-shared` - G-41.
    ///
    /// It reaches the linker rather than the compiler, because this code
    /// generator already emits position-independent code: every reference to
    /// its own data is `lea sym(%rip)`. What changes is the link - no startup
    /// objects, no C library, an image laid out from zero, and a dynamic
    /// symbol table so that something can be linked against the result.
    pub shared: bool,
    /// WHERE `-l<name>` LOOKS FIRST, from `-L` - G-41.
    ///
    /// The command line's directories come before the toolchain's, which is
    /// what lets a build link its own `libfoo.a` rather than an older one
    /// installed on the machine.
    pub lib_dirs: Vec<PathBuf>,
    /// WHETHER TO WRITE DEBUG INFORMATION, from `-g`.
    ///
    /// G-36: `-g` was in the list of flags accepted and ignored, so an object
    /// this compiler produced carried no `.debug_info` at all - no line for a
    /// crash, no name for a local, no type for anything. `crate::cc::dwarf`
    /// is what it now reaches.
    ///
    /// DECLARED RATHER THAN SILENT, which is what the branch that used to
    /// swallow it asks for: this is the first flag in that list to change
    /// what is EMITTED, so it is a field here, it is carried onto a per-unit
    /// compile with the rest, and `-g0` turns it off the way gcc's does. It
    /// is NOT a fact in the published surface, and that is deliberate rather
    /// than an omission: the surface is this unit's declarations, which `-g`
    /// does not touch, so a dependent must not rebuild because this unit was
    /// compiled with debug information. What must not be shared is the
    /// OBJECT, and the object's identity is the build's own - see
    /// `declared::route`, whose `emit-flags` carries the command line.
    pub debug: bool,
    /// HOW HARD `-O` ASKED, which is the second flag in this compiler to
    /// change what is emitted and so the second to be a field here rather
    /// than a branch that swallows it. Zero is `-O0` and the default; `-O`,
    /// `-O1`, `-O2`, `-O3`, `-Os` and `-Ofast` all come out above zero and
    /// this compiler does the SAME THING for every one of them, which is said
    /// out loud rather than implied by accepting six spellings.
    ///
    /// WHAT IT TURNS ON IS `crate::cc::peephole`, and nothing else. G-16 of
    /// the gap register is the row that found `-O2` accepted and ignored, and
    /// a peephole pass is what closed it - not a substitute for an optimiser
    /// over an intermediate form, which this compiler has not got; see that
    /// module, which says so.
    ///
    /// IT IS NOT A FACT IN THE PUBLISHED SURFACE, for the reason `-g` is not:
    /// the surface is this unit's declarations and `-O` does not touch them,
    /// so a dependent must not rebuild because this unit was optimised. The
    /// OBJECT's identity carries the command line - see `declared::route`.
    pub opt: u8,
    /// Compute the key and hand it back, writing no file.
    ///
    /// `--publish` exists for a person reading the surface, and writes it. A
    /// caller inside this crate wants the key itself, and a file round trip to
    /// get it would be the kind of avoidable I/O 030 measured the cost of.
    /// WHICH HARDENING WAS ASKED FOR - G-38. `-fstack-protector`,
    /// `-fstack-protector-all` and `-fstack-protector-strong` all set the
    /// guard, because this compiler has one strength of guard and claiming
    /// three would be claiming two it does not have;  `-fsanitize=address`
    /// sets the red zones. Every other `-f` and every other `-fsanitize=`
    /// is still swallowed, which is a gap of its own and is named in G-38.
    pub harden: crate::cc::x86::Harden,
    pub publish_key: bool,
}

/// What a run produced besides its object, for a caller inside this crate.
///
/// This is the whole reason `librarian cc` lives in the same binary as the
/// build: `native::build` calls `run_capturing` in process, so one parse yields
/// the object, the key and the file list with no second process and no file
/// round trip.
#[derive(Default, Clone, Debug)]
pub struct Produced {
    /// The key, when `--publish` or `--publish-key` asked for it.
    pub key: Option<String>,
    /// The published names this unit uses.
    pub used: Vec<String>,
    /// Every file the preprocessor opened, in the order it opened them. The
    /// caller decides which of them are inside its project.
    pub opened: Vec<PathBuf>,
    /// How long the walk took, in microseconds. Reporting only, and zero when
    /// no key was asked for.
    pub walk_us: u128,
}

/// THE ONE TARGET THIS COMPILER EMITS.
///
/// `cc::x86` is x86-64 System V and nothing else. A command line naming that
/// target is agreeing with us, so it is accepted; one naming any other is
/// asking for a compiler this is not, and is refused BY NAME rather than
/// ignored. Ignoring it would emit System V code and let the caller believe it
/// had asked for something else.
/// WHICH INSTRUCTION SET A TARGET ASKS FOR.
///
/// TWO, AS OF 2026-12-06, where there was one: `crate::cc::x86` and
/// `crate::cc::a64`, over the identical tree out of the identical parser.
/// That is G-33, and the row stayed open for a long time for a reason worth
/// keeping here rather than only in the register: until the cross toolchain
/// was installed there was nothing on this machine to CHECK an AArch64
/// backend against, and this row's probe asks only for assembly text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arch {
    /// x86-64 System V, which is what this compiler emitted alone until now.
    X86_64,
    /// AArch64, which is the architecture of every device this project is
    /// being built for.
    Aarch64,
}

impl Arch {
    /// Its name in a message, spelled the way a target triple spells it.
    pub fn name(self) -> &'static str {
        match self {
            Arch::X86_64 => "x86-64",
            Arch::Aarch64 => "AArch64",
        }
    }
}

fn our_target(t: &str) -> Option<(Arch, crate::asm::Format)> {
    match t {
        "x86_64-unknown-linux-gnu"
        | "x86_64-pc-linux-gnu"
        | "x86_64-linux-gnu"
        | "x86_64-unknown-linux"
        | "x86_64-linux" => Some((Arch::X86_64, crate::asm::Format::Elf)),
        // DARWIN, AS OF 2026-12-06 - G-43. The code generator is unchanged:
        // these targets get the SAME x86-64 System V instructions, and what
        // changes is the object `crate::macho` writes around them. The ABIs
        // agree on everything this compiler emits - the same six integer
        // argument registers, the same eight floating-point ones, the same
        // red zone and the same sixteen-byte alignment at a call.
        //
        // WHERE THEY DO NOT AGREE, AND WHY IT IS NOT REACHED HERE: Darwin's
        // `long double` is 80-bit as Linux's is but its `long` on arm64
        // differs, which is another target; and thread-local storage goes
        // through a function call rather than `%fs`, which this compiler does
        // not emit at all. A `__thread` variable aimed at Darwin therefore
        // comes out as Linux TLS, and that is the one thing in this list
        // worth watching.
        "x86_64-apple-darwin"
        | "x86_64-apple-darwin19"
        | "x86_64-apple-darwin20"
        | "x86_64-apple-macos"
        | "x86_64-apple-macosx"
        | "x86_64-apple-macosx10.15" => Some((Arch::X86_64, crate::asm::Format::MachO)),
        // AARCH64 - G-33, as of 2026-12-06, and the ELF side only.
        //
        // `aarch64-apple-darwin` IS NOT HERE AND IS REFUSED BY NAME, which is
        // the honest half of the pair: the code generator exists for the
        // architecture and `crate::macho` writes `cputype` x86_64 only, so an
        // Apple Silicon object would be an AArch64 body in a box that says
        // Intel - something the linker would take and the processor would
        // not. Closing that is one constant and a test, and it is not done
        // until it has been measured.
        "aarch64-linux-gnu"
        | "aarch64-unknown-linux-gnu"
        | "aarch64-unknown-linux"
        | "aarch64-linux" => Some((Arch::Aarch64, crate::asm::Format::Elf)),
        _ => None,
    }
}

pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        input: PathBuf::new(),
        output: None,
        preprocess_only: false,
        syntax_only: false,
        asm_only: false,
        compile_only: false,
        // THE SAME SOURCE THE EMITTER READS. These were literals here and
        // literals there, which is how one path could be pointed at a tool and
        // the other could not. `--assembler` and `--linker` below still win,
        // because a flag the caller typed beats a default either way.
        assembler: crate::linker::platform_assembler().0,
        assembler_flags: crate::linker::platform_assembler().1,
        linker: crate::linker::platform_linker().0,
        linker_flags: crate::linker::platform_linker().1,
        includes: Vec::new(),
        system_includes: Vec::new(),
        defines: Vec::new(),
        undefines: Vec::new(),
        list_headers: false,
        dep_rule: None,
        dep_system: false,
        dep_file: None,
        dep_target: None,
        format: crate::asm::Format::Elf,
        arch: Arch::X86_64,
        publish: None,
        debug: false,
        opt: 0,
        harden: Default::default(),
        publish_whole: false,
        publish_timing: false,
        publish_key: false,
        stage_timing: false,
        memory_report: true,
        warn: false,
        pie: false,
        shared: false,
        lib_dirs: Vec::new(),
        extra: Vec::new(),
        carried: Vec::new(),
    };
    let mut i = 0;
    // G-57. Every input in the order the command line gave them, and the
    // indices of the arguments this loop consumed as an input, as `-o` with its
    // value, or as `-c` - which is what a per-unit compile has to leave out
    // when it hands the rest of the flags on.
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut input_at: Vec<usize> = Vec::new();
    let mut dropped: Vec<usize> = Vec::new();
    // Every `-l<name>` and the argument it came from, resolved below.
    let mut wanted_libs: Vec<(usize, bool, String)> = Vec::new();
    // The argument index each input came from, so the list can be put back
    // into command-line order after `-l` is resolved. `input_at` answers a
    // different question - which arguments this loop consumed - and a `-l`
    // written as two words consumes two.
    let mut input_order: Vec<usize> = Vec::new();
    while i < args.len() {
        let a = args[i].as_str();
        // Both spellings of every flag, because `-I dir` and `-Idir` are both
        // universal and a driver that takes only one of them cannot be dropped
        // into an existing build.
        let mut take = |inline: &str| -> Option<String> {
            if let Some(rest) = a.strip_prefix(inline) {
                if !rest.is_empty() {
                    return Some(rest.to_string());
                }
            }
            None
        };
        if let Some(v) = take("-I") {
            o.includes.push(PathBuf::from(v));
            i += 1;
            continue;
        }
        // `-L` AND `-l` - G-41. Both spellings of each, like every other flag
        // here. A `-l` is recorded with the index of the argument it came
        // from and resolved after the loop, because `-L` may be written after
        // it on a real command line and the search path has to be complete
        // before anything is looked for.
        if let Some(v) = take("-L") {
            o.lib_dirs.push(PathBuf::from(v));
            i += 1;
            continue;
        }
        if let Some(v) = take("-l") {
            wanted_libs.push((i, false, v));
            i += 1;
            continue;
        }
        if let Some(v) = take("-D") {
            o.defines.push(v);
            i += 1;
            continue;
        }
        if let Some(v) = take("-U") {
            o.undefines.push(v);
            i += 1;
            continue;
        }
        if let Some(t) = a.strip_prefix("--target=").or_else(|| a.strip_prefix("-target=")) {
            match our_target(t) {
                Some((a, f)) => {
                    o.arch = a;
                    o.format = f;
                }
                None => {
                    return Err(format!(
                        "this compiler has two code generators - x86-64 System V and \
AArch64 - and {t} is neither. The targets it takes are \
x86_64-*-linux-gnu, x86_64-apple-darwin* and aarch64-*-linux-gnu; \
aarch64-apple-darwin is refused on purpose, because the AArch64 \
generator and the Mach-O writer do not fit each other"
                    ))
                }
            }
            i += 1;
            continue;
        }
        match a {
            "-target" | "--target" => {
                let Some(t) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                match our_target(t) {
                    Some((a, f)) => {
                        o.arch = a;
                        o.format = f;
                    }
                    None => {
                        return Err(format!(
                            "this compiler has two code generators - x86-64 System V and \
AArch64 - and {t} is neither. The targets it takes are \
x86_64-*-linux-gnu, x86_64-apple-darwin* and aarch64-*-linux-gnu; \
aarch64-apple-darwin is refused on purpose, because the AArch64 \
generator and the Mach-O writer do not fit each other"
                        ))
                    }
                }
                i += 2;
                continue;
            }
            "--publish" => {
                let Some(v) = args.get(i + 1) else {
                    return Err("--publish needs a value".to_string());
                };
                o.publish = Some(PathBuf::from(v));
                i += 2;
                continue;
            }
            "--publish-key" => o.publish_key = true,
            "--publish-whole" => o.publish_whole = true,
            "--publish-timing" => o.publish_timing = true,
            "--stage-timing" => o.stage_timing = true,
            // G-59. gcc's own name for the neighbouring report is taken
            // too, so a Makefile that already asks gcc for this gets an
            // answer rather than an unknown option.
            "--memory-report" | "-fmem-report" => o.memory_report = true,
            "--no-memory-report" | "-fno-mem-report" => o.memory_report = false,
            // G-37. Named one by one rather than by prefix, so that every
            // other `-W` keeps falling into the accepted-and-ignored branch
            // below: a compiler that took `-Wshadow` and then said nothing
            // about a shadowed name would be claiming to have looked.
            "-Wall" | "-Wextra" | "-W" => o.warn = true,
            "-w" => o.warn = false,
            // `-shared` - G-41. HONOURED, and it changes what is on the
            // link line as well as what comes out: see
            // `crate::linker::OwnLinker::command`. `-fPIC` keeps falling
            // into the `-f` sweep below on purpose, because this code
            // generator reaches its own data with `lea sym(%rip)` whether it
            // is asked to or not - position-independent is what it emits.
            "-shared" => o.shared = true,
            // `-pie` - G-41. HONOURED. `-no-pie` is the off switch and gcc's
            // own spelling of it; a build that turns it off is asking for the
            // fixed-address image this linker wrote before `-pie` existed.
            "-pie" => o.pie = true,
            "-no-pie" | "-nopie" => o.pie = false,
            "-E" => o.preprocess_only = true,
            "-fsyntax-only" => o.syntax_only = true,
            "-S" => o.asm_only = true,
            "-c" => {
                o.compile_only = true;
                dropped.push(i);
            }
            "-H" => o.list_headers = true,
            // THE DEPENDENCY FLAGS, in the spellings a build system uses.
            // `-M` and `-MM` replace the compile; `-MD` and `-MMD` happen
            // beside it. The two in the middle of each pair differ only in
            // whether system headers are listed. See `Options::dep_rule`.
            "-M" => {
                o.dep_rule = Some(false);
                o.dep_system = true;
            }
            "-MM" => o.dep_rule = Some(false),
            "-MD" => {
                o.dep_rule = Some(true);
                o.dep_system = true;
            }
            "-MMD" => o.dep_rule = Some(true),
            "-MF" | "-MT" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                if a == "-MF" {
                    o.dep_file = Some(PathBuf::from(v));
                } else {
                    o.dep_target = Some(v.clone());
                }
                i += 2;
                continue;
            }
            "--assembler" | "--assembler-flag" | "--linker" | "--linker-flag" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                match a {
                    "--assembler" => o.assembler = v.clone(),
                    "--assembler-flag" => o.assembler_flags.push(v.clone()),
                    "--linker-flag" => o.linker_flags.push(v.clone()),
                    _ => o.linker = v.clone(),
                }
                i += 2;
                continue;
            }
            "-L" | "-l" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                if a == "-L" {
                    o.lib_dirs.push(PathBuf::from(v));
                } else {
                    wanted_libs.push((i, true, v.clone()));
                }
                i += 2;
                continue;
            }
            "-I" | "-D" | "-U" | "-o" | "-isystem" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                match a {
                    "-I" => o.includes.push(PathBuf::from(v)),
                    "-D" => o.defines.push(v.clone()),
                    "-U" => o.undefines.push(v.clone()),
                    "-isystem" => o.system_includes.push(PathBuf::from(v)),
                    _ => {
                        o.output = Some(PathBuf::from(v));
                        dropped.push(i);
                        dropped.push(i + 1);
                    }
                }
                i += 2;
                continue;
            }
            // Accepted and ignored for now, so the driver can stand in for cc
            // in an existing command line and fail on the source rather than on
            // a flag. Each one that actually changes the output must become a
            // fact in the identity before it is honoured, never silently.
            // `-g` AND ITS FAMILY, WHICH ARE HONOURED. `-g` on its own,
            // `-g1`/`-g2`/`-g3` for how much, and `-ggdb`/`-gdwarf-N` for
            // which flavour: this writes one thing whatever the level asks
            // for, which is said out loud rather than implied by accepting
            // the flag. `-g0` is the off switch and gcc's own spelling of it.
            "-g0" => o.debug = false,
            _ if a == "-g" || a.starts_with("-g") && !a.starts_with("-gnu") => {
                o.debug = true;
                o.carried.push(a.to_string());
            }
            // `-O` AND ITS FAMILY, WHICH ARE HONOURED NOW. `-O0` is off and
            // gcc's own spelling of off; every other level is on, and this
            // compiler has one level of on.
            "-O0" => o.opt = 0,
            _ if a == "-O" || a.starts_with("-O") => {
                o.opt = 1;
                o.carried.push(a.to_string());
            }
            // THE HARDENING FLAGS, WHICH ARE HONOURED NOW - G-38. They used
            // to fall into the `-f` sweep below, so a command line asking to
            // be protected was answered yes and given nothing, and the
            // program that came out claimed to be sanitized. These three
            // spellings of the guard are one guard here, and
            // `-fsanitize=address` is the stack half of what it names - see
            // `crate::cc::x86::Harden` for what is and is not in it.
            "-fstack-protector" | "-fstack-protector-all" | "-fstack-protector-strong" => {
                o.harden.guard = true;
                o.carried.push(a.to_string());
            }
            "-fno-stack-protector" => o.harden.guard = false,
            "-fsanitize=address" => {
                o.harden.redzones = true;
                o.carried.push(a.to_string());
            }
            "-fno-sanitize=address" => o.harden.redzones = false,
            // AND EVERY OTHER SANITIZER IS REFUSED BY NAME - G-38. This row
            // was not only about two flags: it was about a command line
            // asking to be protected and being answered yes. A
            // `-fsanitize=undefined` this tree swallows is the same lie as
            // the `-fsanitize=address` that used to be swallowed, so the one
            // that is not implemented says so and the build stops, which is
            // the only answer that cannot be mistaken for protection.
            // `-fno-sanitize=` is let through, because not sanitizing is
            // what this compiler does.
            _ if a.starts_with("-fsanitize") && !a.starts_with("-fno-sanitize") => {
                return Err(format!(
                    "{a} is not implemented: `-fsanitize=address` is, as a red zone above \
every array in a frame checked when the function returns, and nothing else here \
sanitizes anything - so this flag is refused rather than accepted and ignored"
                ))
            }
            _ if a.starts_with("-W")
                || a.starts_with("-std=")
                || a.starts_with("-f")
                || a.starts_with("-m") => {}
            _ if a.starts_with('-') => return Err(format!("unknown option {a}")),
            // G-57: AS MANY AS THE COMMAND LINE NAMES. Sources, objects and
            // archives all land here in the order they were written, because
            // the order of objects is the order a linker resolves them in and
            // changing it changes which definition wins.
            _ => {
                inputs.push(PathBuf::from(a));
                input_at.push(i);
                input_order.push(i);
            }
        }
        i += 1;
    }
    // ---- `-l<name>` AGAINST THE SEARCH PATH - G-41.
    //
    // THE ARCHIVE BEFORE THE SHARED LIBRARY, and that is not a divergence
    // from the control: this link is static, and gcc given `-static` searches
    // for `lib<name>.a` for exactly the same reason. Resolving `-lm` to
    // `libm.so` and then handing a shared object to a static linker would be
    // a refusal where there is a correct answer sitting in the same
    // directory.
    //
    // THE RESOLVED PATH BECOMES AN INPUT AT THE POSITION THE FLAG HELD, so
    // link order is the command line's order - which decides which
    // definition wins when two libraries have one. A library appended at the
    // end instead would resolve differently and silently.
    if !wanted_libs.is_empty() {
        let mut dirs = o.lib_dirs.clone();
        dirs.extend(crate::linker::library_dirs(&o.linker));
        if dirs.is_empty() {
            return Err(format!(
                "-l{} was asked for and there is nowhere to look: no -L was given and `{} -print-search-dirs` named no directory that exists",
                wanted_libs[0].2, o.linker
            ));
        }
        for (at, two_words, name) in &wanted_libs {
            let mut found: Option<PathBuf> = None;
            let mut only_shared: Option<PathBuf> = None;
            for d in &dirs {
                let archive = d.join(format!("lib{name}.a"));
                if archive.is_file() {
                    found = Some(archive);
                    break;
                }
                let so = d.join(format!("lib{name}.so"));
                if so.is_file() && only_shared.is_none() {
                    only_shared = Some(so);
                }
            }
            let Some(path) = found.or(only_shared) else {
                return Err(format!(
                    "cannot find -l{name}: no `lib{name}.a` and no `lib{name}.so` in any of the {} directories searched, the last of them `{}`",
                    dirs.len(),
                    dirs.last().map(|d| d.display().to_string()).unwrap_or_default()
                ));
            };
            inputs.push(path);
            input_order.push(*at);
            input_at.push(*at);
            if *two_words {
                input_at.push(at + 1);
            }
        }
        // AND BACK INTO THE ORDER THE COMMAND LINE WROTE THEM. A library
        // appended after every source would resolve differently from one
        // written in the middle, and the difference is which definition wins.
        let mut together: Vec<(usize, PathBuf)> =
            input_order.iter().copied().zip(inputs.iter().cloned()).collect();
        together.sort_by_key(|(at, _)| *at);
        inputs = together.into_iter().map(|(_, p)| p).collect();
    }
    if inputs.is_empty() {
        return Err("no input file".to_string());
    }
    o.carried = args
        .iter()
        .enumerate()
        .filter(|(n, _)| !input_at.contains(n) && !dropped.contains(n))
        .map(|(_, s)| s.clone())
        .collect();
    o.extra = inputs.split_off(1);
    o.input = inputs.remove(0);
    Ok(o)
}

/// The make rule a build system reads: the target, then every file the unit
/// opened.
///
/// G-44 was this function not existing. The list is exactly what `-H` prints
/// and exactly what the published key is derived from, so the facts were
/// there and the format was not - and a compiler that cannot say what a unit
/// reads cannot be put in a Makefile, whatever else it can do.
///
/// THE LINE CONTINUATIONS AND THE TWO-SPACE INDENT ARE NOT DECORATION. Make
/// reads a backslash-newline as one logical line, and that is how every
/// compiler in the world writes these, so a `.d` file that does not follow it
/// is a file `include` silently mis-reads rather than rejects.
///
/// A SPACE IN A PATH IS ESCAPED, because Make splits prerequisites on
/// whitespace. gcc does the same, and a path with a space in it is the normal
/// case on the host this tree is developed on.
fn dep_rule(o: &Options, opened: &[PathBuf]) -> String {
    // A BACKSLASH AND A NEWLINE, SPELLED WITHOUT WRITING EITHER. Three
    // languages' escape rules meet in this function - Rust's, Make's, and
    // the shell's in whatever wrote the file - and the one character that
    // means something different in all three is the backslash. Naming it by
    // its code point costs one line and takes the ambiguity out.
    let back = char::from_u32(0x5c).expect("U+005C REVERSE SOLIDUS");
    let nl = char::from_u32(0x0a).expect("U+000A LINE FEED");
    let target = match &o.dep_target {
        Some(t) => t.clone(),
        None => dep_object(o),
    };
    let mut files: Vec<String> = Vec::new();
    for p in opened {
        if !o.dep_system && in_system_dir(o, p) {
            continue;
        }
        // Make splits prerequisites on whitespace, so a space in a path is
        // escaped. gcc does the same, and a path with a space in it is the
        // ordinary case on the host this tree is developed on.
        // FORWARD SLASHES, WHATEVER THE HOST SPELLS THEM AS. A path with a
        // backslash in it is not a path to Make at all - the backslash is
        // Make's own line-continuation and escape character - so a rule
        // carrying one is a file `include` mis-reads. On this host the two
        // separators were MIXED in one path,
        // `usr/include{back}stdio.h`, because the include directory
        // arrives with slashes and `Path::join` adds the native one.
        //
        // Every tool that reads these accepts forward slashes, including on
        // Windows, so there is nothing lost by always writing them.
        let s = p
            .display()
            .to_string()
            .replace(back, "/")
            .replace(' ', &format!("{back} "));
        if !files.contains(&s) {
            files.push(s);
        }
    }
    let mut out = format!("{target}:");
    for (n, f) in files.iter().enumerate() {
        if n == 0 {
            out.push(' ');
            out.push_str(f);
        } else {
            // Make reads a backslash-newline as one logical line, and this
            // is how every compiler writes these - so a `.d` file that does
            // not follow it is one `include` mis-reads rather than rejects.
            out.push_str(&format!(" {back}{nl}  "));
            out.push_str(f);
        }
    }
    out.push(nl);
    out
}

/// Whether a file came out of one of the directories this compile was given
/// as system directories.
///
/// ASKED OF THE FLAGS AND NOT OF THE PATH. A rule like "it starts with
/// /usr" would be a guess, and it would be wrong on the host this tree is
/// developed on, where the whole system include path is under /mnt or inside
/// a distro. `-isystem` is a declared fact, which is `crate::identity`'s
/// rule, and this reads the facts.
fn in_system_dir(o: &Options, p: &std::path::Path) -> bool {
    o.system_includes.iter().any(|d| p.starts_with(d))
}

/// The object this compile would write, which is the rule's default target.
fn dep_object(o: &Options) -> String {
    if let Some(out) = &o.output {
        if o.compile_only {
            return out.display().to_string();
        }
    }
    let stem = o
        .input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "a".into());
    format!("{stem}.o")
}

/// Where `-MD` puts the rule when no `-MF` says: beside the object, with
/// `.d` for an extension.
fn dep_default(o: &Options) -> PathBuf {
    let base = match (&o.output, o.compile_only) {
        (Some(out), true) => out.clone(),
        _ => PathBuf::from(dep_object(o)),
    };
    base.with_extension("d")
}

/// Whether a command line named this input as something already compiled.
///
/// G-57: BY EXTENSION, which is what every driver in the world does and the
/// only thing available before a file is opened. An object this compiler did
/// not write is still an object, so nothing here reads the file's magic - the
/// linker does that, and its complaint is clearer than a guess here would be.
fn already_compiled(p: &std::path::Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()),
        Some("o" | "obj" | "a" | "lib" | "so")
    )
}

/// A command line naming more than one input.
///
/// G-57: two sources together were refused as `more than one input file` and so
/// were two objects, so neither of the two routes a Makefile uses existed and
/// every program this compiler could build was one file long.
///
/// # Both routes, and they are the same route
///
/// `cc a.c b.c -o p` and `cc -c a.c; cc -c b.c; cc a.o b.o -o p` end in the
/// same call to the same linker with the same two objects. That is not a
/// coincidence to be arranged - it is what makes the first route correct, so
/// this function compiles each source to an object and then links the list.
///
/// **THE ORDER OF THE LIST IS THE ORDER THE COMMAND LINE GAVE IT.** An object
/// written between two sources keeps its place, because the order objects are
/// handed to a linker is the order it resolves names in, and changing it
/// changes which definition of a duplicated symbol wins. So the inputs are
/// walked once, in order, rather than sorted into sources and objects and
/// rejoined.
///
/// # What is refused, and why that matches the control
///
/// `-o` with more than one source and any of `-c`, `-S`, `-E` or
/// `-fsyntax-only` is refused, because one name cannot hold two results - the
/// control compiler refuses exactly this and says so. Without `-o` each unit
/// writes its own `<stem>.o`, which is the whole point of `-c`.
///
/// The per-unit compiles are told `--no-memory-report` and the figure is
/// printed once at the end. These run IN THIS PROCESS, so a peak read after
/// the first unit and again after the second would be the same growing number
/// printed twice; one line at the end is the peak of the whole job, which is
/// the only honest reading of it.
fn multi(o: &Options) -> Result<Produced, String> {
    let sources = std::iter::once(&o.input)
        .chain(o.extra.iter())
        .filter(|p| !already_compiled(p))
        .count();
    let stops_early = o.preprocess_only || o.syntax_only || o.asm_only;
    if sources > 1 && o.output.is_some() && (stops_early || o.compile_only) {
        return Err(
            "one -o cannot hold the results of more than one input: the control \
compiler refuses -o with -c, -S or -E and several files for the same reason"
                .to_string(),
        );
    }
    // AND THE SAME ARGUMENT FOR THE DEPENDENCY FILE, which is the one that
    // would otherwise go wrong QUIETLY: `-MF one.d` over two sources would have
    // each unit write `one.d` in turn, so the file left on disk names the last
    // unit's prerequisites and claims to be the rule for whatever reads it.
    // `-MT` is the same mistake - one target name for two rules.
    if sources > 1 && (o.dep_file.is_some() || o.dep_target.is_some()) {
        return Err(
            "one -MF or -MT cannot hold the rule for more than one input: the \
second unit would overwrite the first's and the file left behind would claim to \
be a rule it is not"
                .to_string(),
        );
    }

    if stops_early || o.compile_only {
        // EACH UNIT IN TURN, which is what the control does. An object named on
        // a command line that is not going to link is not an input to anything
        // here, so it is passed over rather than compiled or complained about.
        let mut last = Produced::default();
        for p in std::iter::once(&o.input).chain(o.extra.iter()) {
            if already_compiled(p) {
                continue;
            }
            last = run_capturing(&unit_args(o, p, None))?;
        }
        if o.memory_report {
            println!("{}", crate::memory::line());
        }
        return Ok(last);
    }

    let mut objects: Vec<PathBuf> = Vec::new();
    let mut temps: Vec<PathBuf> = Vec::new();
    for p in std::iter::once(&o.input).chain(o.extra.iter()) {
        if already_compiled(p) {
            objects.push(p.clone());
            continue;
        }
        let stem = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "a".into());
        // Numbered as well as named, because two directories may hold a `util.c`
        // each and one temporary name for both would have the second overwrite
        // the first's object before the link ever saw it.
        let obj = std::env::temp_dir().join(format!(
            "librarian-{stem}-{}-{}.o",
            std::process::id(),
            objects.len()
        ));
        let r = run_capturing(&unit_args(o, p, Some(&obj)));
        if let Err(e) = r {
            for t in &temps {
                let _ = std::fs::remove_file(t);
            }
            return Err(e);
        }
        objects.push(obj.clone());
        temps.push(obj);
    }

    let exe = o.output.clone().unwrap_or_else(|| PathBuf::from("a.out"));
    let job = crate::linker::Job {
        objects,
        output: exe,
        tool: o.linker.clone(),
        flags: o.linker_flags.clone(),
        pie: o.pie,
        shared: o.shared,
    };
    // THE FORMAT DECIDES WHETHER PE IS IN PLAY, AND THE HOST DECIDES THE REST.
    // `crate::coff` writes PE and `crate::elf` writes ELF, so a COFF object is
    // linked here; an ELF object is linked here too on an ELF host, and goes
    // to the toolchain from a Windows process, because `OwnLinker` opens the
    // platform's own startup files itself and those are on the far side of
    // the boundary there. `crate::linker::linker_for` carries the whole of
    // that, at the cost each half of it was found for.
    let linked = crate::linker::linker_for(&job.objects).link(&job);
    // THE TEMPORARIES GO WHETHER THE LINK WORKED OR NOT. A failed link that
    // left objects in the temporary directory would fill it up over a build.
    for t in &temps {
        let _ = std::fs::remove_file(t);
    }
    linked?;
    if o.memory_report {
        println!("{}", crate::memory::line());
    }
    Ok(Produced::default())
}

/// The command line for ONE unit of a multi-unit job.
///
/// The flags this driver was given, minus the inputs and minus `-o` and `-c`,
/// which `Options::carried` recorded as the arguments were read. `-c` is put
/// back here because a unit of a link is compiled and not linked, and the
/// memory report is turned off here because `multi` prints it once at the end.
fn unit_args(o: &Options, source: &std::path::Path, obj: Option<&std::path::Path>) -> Vec<String> {
    let mut args = o.carried.clone();
    args.push("--no-memory-report".to_string());
    if let Some(obj) = obj {
        args.push("-c".to_string());
        args.push("-o".to_string());
        args.push(obj.display().to_string());
    } else if o.compile_only {
        args.push("-c".to_string());
    }
    args.push(source.display().to_string());
    args
}

pub fn run(args: &[String]) -> Result<(), String> {
    run_capturing(args).map(|_| ())
}

/// The same run, handing back what it produced besides the object.
pub fn run_capturing(args: &[String]) -> Result<Produced, String> {
    let o = parse_args(args)?;
    // G-57: MORE THAN ONE INPUT IS ITS OWN SHAPE OF WORK, and it is a caller
    // of this function rather than a branch inside it. Everything below here
    // reads `o.input` and is about ONE unit; `multi` compiles each unit by
    // calling back in with one source and the flags it was given, so there is
    // one path through the compiler and not two that have to agree.
    if !o.extra.is_empty() {
        return multi(&o);
    }
    let mut produced = Produced::default();
    let mut src = Sources::default();
    let mut pp = Pp::new();
    for d in &o.includes {
        pp.add_quote_dir(d.clone());
        // A `-I` directory is searched for `<angled>` names too, which is what
        // every real driver does and what every real build relies on.
        pp.add_system_dir(d.clone());
    }
    for d in &o.system_includes {
        pp.add_system_dir(d.clone());
    }
    for d in &o.defines {
        pp.define_from_arg(d, &mut src).map_err(|e| diag(&src, &e))?;
    }
    for u in &o.undefines {
        pp.undefine(u);
    }

    if !o.input.is_file() {
        return Err(format!("{}: not a file", o.input.display()));
    }
    if o.stage_timing {
        super::pp::stats::reset();
    }
    let t_pp = std::time::Instant::now();
    let toks = pp.run(&o.input, &mut src).map_err(|e| diag(&src, &e))?;
    let pp_us = t_pp.elapsed().as_micros();

    produced.opened = pp.opened.clone();
    if o.list_headers {
        for p in &pp.opened {
            println!("{}", p.display());
        }
    }

    // THE RULE, FROM THE LIST THE PREPROCESSOR JUST OPENED. Written here
    // rather than later because `-M` and `-MM` answer instead of compiling,
    // and because this is the point at which the list is complete and nothing
    // after it can add to it.
    if let Some(alongside) = o.dep_rule {
        let rule = dep_rule(&o, &pp.opened);
        let dest = match (&o.dep_file, alongside) {
            (Some(p), _) => Some(p.clone()),
            // `-MD` with no `-MF` writes beside the output, as gcc does: the
            // object's name with `.d` in place of its extension.
            (None, true) => Some(dep_default(&o)),
            (None, false) => None,
        };
        match dest {
            Some(p) => {
                std::fs::write(&p, rule).map_err(|e| format!("{}: {e}", p.display()))?
            }
            None => print!("{rule}"),
        }
        if !alongside {
            return Ok(produced);
        }
    }

    if o.preprocess_only {
        let text = render(&toks, &src);
        match &o.output {
            Some(p) => std::fs::write(p, text).map_err(|e| format!("{}: {e}", p.display()))?,
            None => print!("{text}"),
        }
        return Ok(produced);
    }

    let ntoks = toks.len();
    let primary = pp.primary.unwrap_or(super::lex::FileId(0));
    let t_parse = std::time::Instant::now();
    // G-39: EVERY ERROR THE FILE HAS, NOT THE FIRST ONE. `parse_all` resumes
    // at the next statement or declaration after each one, so an author fixes
    // several things in one pass rather than one compile at a time. They are
    // rendered in the order the file has them and joined the way a compiler
    // joins them - one diagnostic per block, blank line between - because the
    // caller of this function reports a single string.
    // G-37: THE WARNINGS ARE PRINTED WHETHER THE PARSE SUCCEEDED OR NOT, and
    // before the errors are turned into a message, because that is what the
    // control does - a file with one error and one unused local gets told about
    // both. They go to stderr, where the control puts them, and each is
    // rendered by the same `diag` that renders an error so the caret lands in
    // the same place.
    let (parsed, warnings) = super::parse::parse_warned(toks, &src, primary, o.warn);
    for w in &warnings {
        eprintln!("warning: {}", diag(&src, w));
    }
    let (unit, types) = parsed.map_err(|es| {
        es.iter().map(|e| diag(&src, e)).collect::<Vec<_>>().join("
error: ")
    })?;
    let parse_us = t_parse.elapsed().as_micros();
    if o.stage_timing {
        let s = super::pp::stats::snapshot();
        eprintln!(
            "stage {} pp_us={} read_us={} intern_us={} lex_us={} find_us={} finds={} \
expand_us={} parse_us={} files={} kb={} tokens={} cache_hits={} cache_us={}",
            o.input.display(),
            pp_us,
            s.read_ns / 1000,
            s.intern_ns / 1000,
            s.lex_ns / 1000,
            s.find_ns / 1000,
            s.finds,
            // What is left of preprocessing once the steps that are I/O or
            // lexing are taken out: conditionals and macro expansion.
            pp_us.saturating_sub(
                ((s.read_ns + s.intern_ns + s.lex_ns + s.find_ns) / 1000) as u128
            ),
            parse_us,
            s.files,
            s.bytes / 1024,
            s.tokens,
            s.hits,
            s.hit_ns / 1000,
        );
    }

    // THE KEY, FROM THE PARSE THAT JUST HAPPENED. No second parse, no plugin,
    // no separate process reading the same source again - the reason this
    // compiler is in this repository at all.
    if o.publish.is_some() || o.publish_key {
        // THE CLOCK, FOR REPORTING ONLY, and only when asked.
        //
        // `D` is the cost this whole experiment is about, and measuring it as
        // the difference between two whole-compile wall times stopped working
        // the moment it got small: seven alternating rounds on a loaded machine
        // produced `0.6%`, `0.9%` and `-0.9%` for three units, and a negative
        // cost is a measurement reporting its own noise. Timing the step
        // directly resolves microseconds instead of differencing seconds.
        //
        // Nothing decides anything from this. Principle 3 is about the clock
        // never answering "is this work needed"; saying how long something took
        // is what `build.rs` already does.
        let started = std::time::Instant::now();
        let p = if o.publish_whole {
            super::publish::compute_whole(&unit, &types, &pp.used_macros, &pp.tested_macros)
        } else {
            super::publish::compute_with(&unit, &types, &pp.used_macros, &pp.tested_macros)
        };
        let text = super::publish::render(&p);
        let derived = started.elapsed();
        if let Some(path) = &o.publish {
            std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        produced.key = Some(p.key.clone());
        produced.used = p.used.clone();
        produced.walk_us = derived.as_micros();
        if o.publish_timing {
            eprintln!(
                "publish: {} us, {} rows, {} used, {} macros",
                derived.as_micros(),
                p.rows.len(),
                p.used.len(),
                p.macros.len()
            );
        }
    }

    if o.syntax_only {
        println!(
            "{}: {} tokens from {} file(s) -> {} function(s), {} global(s), \
{} string(s), {} type(s)",
            o.input.display(),
            ntoks,
            pp.opened.len(),
            unit.functions.len(),
            unit.globals.len(),
            unit.strings.len(),
            types.records.len() + types.enums.len()
        );
        if o.memory_report {
            println!("{}", crate::memory::line());
        }
        return Ok(produced);
    }

    let t_gen = std::time::Instant::now();
    // THE EMITTER LAYER, which is where this step is declared to live.
    // Same call `super::x86::generate` was, through the module that owns
    // the stage - see crate::emitter for why there are two classes there
    // and not one per target.
    let asm = match o.arch {
        Arch::X86_64 => crate::emitter::MachineCode
            .generate_optimised(&unit, &types, &src, o.debug, o.harden, o.opt)
            .map_err(|e| super::x86::diag(&src, &e))?,
        // THE OTHER BACKEND - G-33. It does not go through
        // `crate::emitter::MachineCode`, and that is deliberate rather than
        // an omission: that class exists to say which STAGE this step is, and
        // its one method carries `-g`, the hardening flags and the
        // optimisation level, none of which this backend implements. Passing
        // them and ignoring them is how a flag comes to change nothing, which
        // is the fault G-16 is about - so the three are refused by name just
        // below instead.
        Arch::Aarch64 => {
            if o.debug {
                return Err(format!(
                    "`-g` with {} asks for DWARF, and the line table and the frame information this compiler writes are the x86-64 backend's - emitting nothing while accepting the flag would give a debugger a program it cannot step",
                    o.arch.name()
                ));
            }
            if o.opt > 0 {
                return Err(format!(
                    "`-O` with {} asks for an optimiser, and both of the ones here are the x86-64 backend's: the vectoriser reads x86 types and widths and the peephole pass reads x86 TEXT. Accepting the flag and changing nothing is worse than refusing it - a build that passes -O2 believes it got an optimiser",
                    o.arch.name()
                ));
            }
            if o.harden != super::x86::Harden::default() {
                return Err(format!(
                    "a hardening flag with {} would have to be implemented in this backend rather than inherited: a stack protector is a canary this generator does not write",
                    o.arch.name()
                ));
            }
            super::a64::generate(&unit, &types, &src).map_err(|e| super::x86::diag(&src, &e))?
        }
    };
    // AND THEN THE PEEPHOLE PASS, IF `-O` ASKED FOR ONE. It reads the text
    // back rather than an instruction list, because this emitter builds a
    // `String` - which `crate::cc::peephole` says out loud at the top of the
    // file along with what that costs.
    let asm = if o.opt > 0 && o.arch == Arch::X86_64 {
        // THE FUNCTIONS WITH A `volatile` LOCAL IN THEM, by name, because the
        // peephole reads TEXT and `-4(%rbp)` says nothing about the object it
        // addresses. One rule - store-to-load forwarding through a frame slot
        // - is sound for an ordinary local and WRONG for a volatile one,
        // where the reload is the whole point of writing the qualifier. So
        // the rule is told which functions to keep away from, and it keeps
        // away from one it cannot place at all.
        let volatile_fns: std::collections::BTreeSet<String> = unit
            .functions
            .iter()
            .filter(|f| f.locals.iter().any(|l| l.is_volatile))
            .map(|f| f.name.clone())
            .collect();
        super::peephole::shorten(&asm, &volatile_fns)
    } else {
        asm
    };
    if o.stage_timing {
        eprintln!("stage {} codegen_us={}", o.input.display(), t_gen.elapsed().as_micros());
    }

    let stem = o
        .input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "a".into());

    if o.asm_only {
        let path = o.output.clone().unwrap_or_else(|| PathBuf::from(format!("{stem}.s")));
        std::fs::write(&path, &asm).map_err(|e| format!("{}: {e}", path.display()))?;
        // G-59: THE PEAK IS REPORTED AT EVERY EXIT A COMPILE HAS, and this is
        // one of them. Reported from here rather than from `main` because the
        // high-water mark of a process that went on to assemble and link is
        // not the high-water mark of the compile.
        if o.memory_report {
            println!("{}", crate::memory::line());
        }
        return Ok(produced);
    }

    // The assembler used to be a separate program, as it is for gcc and for
    // clang's own driver. IT IS NOT ONE ANY MORE: `crate::linker::assemble`
    // calls `crate::asm`, which encodes the text this compiler just wrote
    // and puts a relocatable ELF object on disk. The text still goes through
    // a file rather than straight from memory, because the file is what the
    // control assembler is handed when the two are compared byte for byte,
    // and a path that only exists in one of the two routes is a path that
    // nothing measures.
    // AN OBJECT NEEDS AN ASSEMBLER FOR THE ARCHITECTURE, and `crate::asm`
    // encodes x86-64. NO FALLBACK, for the reason `crate::linker::assemble`
    // gives: handing the text to somebody else's `as` would make this step
    // look ours while another program did the part that is hard. So `-S`
    // works for AArch64 and `-c` says what is missing - which is exactly
    // where x86-64 stood before `crate::asm` existed, and `src/cc/check64.sh`
    // assembles our text with the cross assembler and runs it under qemu.
    if o.arch != Arch::X86_64 {
        return Err(format!(
            "`-c` for {} needs an assembler for it, and crate::asm encodes x86-64 - so this compiler writes the assembly and does not yet write the object. Use `-S` and assemble it with aarch64-linux-gnu-as",
            o.arch.name()
        ));
    }
    let tmp_s = std::env::temp_dir().join(format!("librarian-{stem}-{}.s", std::process::id()));
    std::fs::write(&tmp_s, &asm).map_err(|e| format!("{}: {e}", tmp_s.display()))?;

    let obj = if o.compile_only {
        o.output.clone().unwrap_or_else(|| PathBuf::from(format!("{stem}.o")))
    } else {
        std::env::temp_dir().join(format!("librarian-{stem}-{}.o", std::process::id()))
    };
    // THE ASSEMBLER AND THE LINKER LIVE IN `crate::linker` NOW, and this is
    // the same two calls it used to make inline. Working the chain backwards
    // from the processor, these are the last two steps before it and they are
    // shared by every language that reaches machine code at build time - so
    // they belong in one module rather than in the C driver, where Go's own
    // protocol could never be declared beside them.
    crate::linker::assemble(&o.assembler, &o.assembler_flags, &tmp_s, &obj, o.format)?;
    let _ = std::fs::remove_file(&tmp_s);

    if o.compile_only {
        if o.memory_report {
            println!("{}", crate::memory::line());
        }
        return Ok(produced);
    }

    let exe = o.output.clone().unwrap_or_else(|| PathBuf::from("a.out"));
    // OURS ON EITHER FORMAT, AND THE FORMAT IS WHAT CHOOSES.
    //
    // `crate::elf` writes ELF and `crate::coff` writes PE, so the link is
    // ours either way and neither branch shells out. `--linker ld` does not
    // choose between them; it names a program, and neither of these is one.
    // `crate::linker::linker_for` reads the objects' first bytes, because THE
    // FORMAT IS WHAT SAYS WHETHER PE IS IN PLAY: the Windows binary of this
    // compiler cross-compiles through a distro's assembler, so what it is
    // handed there is ELF, and an ELF link from a Windows process still goes
    // to the toolchain that can see the platform's startup files.
    //
    // WHAT THE PE BRANCH STILL CANNOT BE GIVEN is an object this compiler
    // made: `crate::cc::x86` emits GNU assembly for the SysV ABI, and
    // `crate::asm` - which assembles it on this host as of 2026-12-05 -
    // writes it out as ELF, because that is the format the assembly is
    // written for. So the objects the PE branch links are still compiled
    // elsewhere, and the link of them is ours. What is left for a PE object
    // of our own is a code generator that emits the Windows ABI and an
    // object writer for COFF, which is a different row to this one.
    let job = crate::linker::Job {
        objects: vec![obj.clone()],
        output: exe,
        tool: o.linker.clone(),
        flags: o.linker_flags.clone(),
        pie: o.pie,
        shared: o.shared,
    };
    crate::linker::linker_for(&job.objects).link(&job)?;
    let _ = std::fs::remove_file(&obj);
    if o.memory_report {
        println!("{}", crate::memory::line());
    }
    Ok(produced)
}

/// Re-emit tokens as text. Line breaks follow the ORIGINAL line of each token
/// rather than being inserted every so often, so the output can be read beside
/// the source and diffed against another preprocessor's.
fn render(toks: &[Token], src: &Sources) -> String {
    let mut out = String::new();
    let mut last_line = 0u32;
    let mut last_file = None;
    for t in toks {
        if t.kind == Kind::Eof {
            continue;
        }
        let same_file = last_file == Some(t.loc.file);
        if !same_file || t.loc.line != last_line {
            if !out.is_empty() {
                out.push('\n');
            }
            last_file = Some(t.loc.file);
            last_line = t.loc.line;
        } else if t.space_before {
            out.push(' ');
        }
        out.push_str(&t.text);
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// A diagnostic with the source line under it. A compiler that says only
/// "error" at a path and a number makes the author go and look; this does the
/// looking.
fn diag(src: &Sources, e: &super::pp::Error) -> String {
    if src.is_empty() || e.loc.line == 0 {
        return e.message.clone();
    }
    let line = src.line_text(e.loc);
    let caret = " ".repeat(e.loc.col.saturating_sub(1) as usize);
    format!(
        "{}: {}\n  {}\n  {}^",
        src.where_is(e.loc),
        e.message,
        line.replace('\t', " "),
        caret
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // THE C PATH, END TO END, WITH NOTHING INSTALLED.
    //
    // `-S` stops before the assembler. These exist because the C path is the
    // one every replay in this repository rests on, and it had no test of its
    // own at any level: `cc/parse.rs` and `cc/x86.rs` are 7,000 lines between
    // them and the only gates over either were shell harnesses needing WSL,
    // clang and a libuv checkout.
    //
    // The CFI directives are here rather than only beside the C++ exception
    // tests for a reason worth keeping: a C function is where an exception
    // thrown by C++ code UNWINDS THROUGH, and a frame the unwinder cannot
    // describe stops the walk. So C pays three directives for a feature C
    // does not have, and if they were ever removed as dead weight, the
    // failure would appear in a C++ program three frames away.

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!("librarian-test-cc-{name}"));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Scratch(p)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn asm(name: &str, src: &str) -> String {
        let work = Scratch::new(name);
        let c = work.0.join("t.c");
        let out = work.0.join("t.s");
        std::fs::write(&c, src).unwrap();
        let args = vec![
            "-S".to_string(),
            c.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
        ];
        run(&args).expect("our compiler should accept this");
        std::fs::read_to_string(&out).unwrap()
    }

    /// WHERE %rbp IS SAVED, WHICH IS NOT A CONSTANT ANY MORE.
    ///
    /// This used to look for `.cfi_offset %rbp, -16`, which was right while
    /// the prologue was `push %rbp` and nothing else. `cc::x86::promote` -
    /// G-17 - pushes the callee-saved registers it gives locals BEFORE that,
    /// so %rbp lands a word further from the CFA for each one. The number has
    /// to be READ rather than asserted, and what is asserted is the thing an
    /// unwinder actually needs: that the saved %rbp is where the LAST
    /// `.cfi_def_cfa_offset` of the prologue says the stack pointer had
    /// reached, so following the frame pointer and following the offsets give
    /// the same answer. That is a stronger claim than the constant was.
    fn rbp_is_saved_consistently(text: &str) {
        let last = text
            .lines()
            .map(str::trim)
            .take_while(|l| !l.starts_with(".cfi_def_cfa_register"))
            .filter_map(|l| l.strip_prefix(".cfi_def_cfa_offset "))
            .filter_map(|n| n.trim().parse::<i64>().ok())
            .last()
            .unwrap_or_else(|| panic!("no `.cfi_def_cfa_offset` in the prologue:\n{text}"));
        let want = format!("  .cfi_offset %rbp, -{last}");
        assert!(
            text.contains(&want),
            "the last CFA offset of the prologue is {last}, so the saved %rbp has to be \
at -{last}, and `{want}` is not there:\n{text}"
        );
    }

    #[test]
    fn a_c_function_describes_its_prologue_so_an_exception_can_pass_through_it() {
        let text = asm("cfi", "int add(int a, int b) { return a + b; }\n");
        for want in [
            "  .cfi_startproc",
            "  .cfi_def_cfa_offset 16",
            "  .cfi_def_cfa_register %rbp",
            "  .cfi_endproc",
        ] {
            assert!(text.contains(want), "no `{want}`:\n{text}");
        }
        rbp_is_saved_consistently(&text);
    }

    // ------------------------------------------- G-17: locals in registers

    /// WHAT `promote` DOES, AND THE ONE THING THAT STOPS IT.
    ///
    /// Two scalars whose addresses are never taken live in `%rbx` and `%r12`
    /// and the function names the frame not once. The same function with `&a`
    /// in it keeps BOTH in the frame - `a` because it has an address now, and
    /// `b` only incidentally, which is not what is asserted here.
    #[test]
    fn a_local_whose_address_is_never_taken_lives_in_a_register() {
        // A PROGRAM WHERE A REGISTER PAYS FOR ITSELF, and it used to be
        // `int f(int a, int b) { return a * b + a; }` - changed 2026-12-06
        // when `promote` started counting uses (see [`USES_MIN`]). That
        // function uses `a` twice and `b` once, and holding both in
        // callee-saved registers costs a push, a pop and a `.cfi_offset` each
        // plus a pad: twelve instructions where the frame costs ten, and gcc
        // at the same level writes twelve as well. So the old program asked
        // this test to prefer the longer of two programs.
        //
        // WHAT THE ROW IS ABOUT IS STILL WHAT IS ASKED: a scalar whose
        // address is never taken, used enough to pay for the register, lives
        // in one and touches the frame not at all.
        let text = asm(
            "promote",
            "int f(void) { int i = 0; int j = 0; i = i + 1; i = i + 2; \
i = i + 3; i = i + 4; j = j + i; j = j + i; j = j + i; j = j + i; \
return i + j; }\n",
        );
        assert!(
            !text.contains("(%rbp)"),
            "two scalars, no address taken, thirteen uses and nine, and still a frame slot \
each:\n{text}"
        );
        assert!(text.contains("%ebx") && text.contains("%r12d"), "{text}");
    }

    /// AND TAKING AN ADDRESS PUTS IT BACK IN THE FRAME. `&a` has to produce a
    /// real address, and a register has none - so this is the test that the
    /// promoter looks at what the program does rather than at the type.
    #[test]
    fn a_local_whose_address_is_taken_keeps_its_frame_slot() {
        let text = asm(
            "promote-addr",
            "int g(int *p); int f(int a) { return g(&a); }\n",
        );
        // WHICH REGISTER RECEIVES THE ADDRESS IS NOT THE QUESTION, and this
        // used to name %rax. G-34 then taught `call` to put a simple
        // argument straight into the register the ABI wants, so `&a` became
        // `lea -4(%rbp), %rdi` and this went red over an improvement. The
        // frame slot is what it is about, so the frame slot is what it asks
        // for.
        assert!(
            text.contains("lea -4(%rbp), ") || text.contains("lea -8(%rbp), "),
            "`&a` needs an address and a register has none:\n{text}"
        );
    }

    /// AN ODD NUMBER OF SAVES IS PADDED, AND THE PAD COMES BACK OFF.
    ///
    /// %rbp has to stay 16-byte aligned: every slot in the frame is laid out
    /// on that, `_Alignas(16)` is honoured on the strength of it, and a
    /// variadic function's `movaps` FAULTS without it. So an odd number of
    /// pushed registers is preceded by `sub $8, %rsp` - and the epilogue has
    /// to add it back, or `ret` takes the pad for the return address. A
    /// hundred and twenty cases of `check.sh` segfaulted on the missing half
    /// of that pair.
    #[test]
    fn an_odd_number_of_promoted_locals_is_padded_at_both_ends() {
        // ONE PROMOTED LOCAL IS AN ODD NUMBER OF SAVES, which is all this
        // test needs: %rsp arrives eight past a 16-byte boundary, `push %rbp`
        // squares it, and every further push unsquares it again. The program
        // was three locals used two or three times each until 2026-12-06,
        // when `promote` started counting uses and promoted none of them - so
        // the pad this test is about stopped being emitted and the test went
        // red over better code. One local used ten times earns one register,
        // and one is odd.
        let text = asm(
            "promote-odd",
            "int f(void) { int i = 0; i = i + 1; i = i + 2; i = i + 3; \
i = i + 4; return i + i; }\n",
        );
        let n = text.matches("push %r").count() + text.matches("push %rbx").count();
        assert_eq!(
            text.matches("sub $8, %rsp").count(),
            1,
            "one register and %rbp is an odd number of pushes, so %rbp needs eight bytes \
of pad under it ({n} pushes):\n{text}"
        );
        assert_eq!(
            text.matches("add $8, %rsp").count(),
            1,
            "the pad was never taken off, so `ret` reads it as the return address:\n{text}"
        );
    }

    /// INLINE ASSEMBLY STOPS PROMOTION FOR THE WHOLE FUNCTION. A clobber list
    /// can name `r12`, and a local held there would be destroyed by a
    /// statement that said so - which is a hazard tied to no particular name,
    /// so it cannot be answered by marking one local.
    #[test]
    fn a_function_with_inline_assembly_promotes_nothing() {
        let text = asm(
            "promote-asm",
            "int f(int a, int b) { __asm__ volatile (\"nop\" ::: \"r12\"); return a + b; }\n",
        );
        assert!(
            text.contains("(%rbp)"),
            "a clobber list can name one of the five, so a function with any `asm` in it \
keeps its locals in the frame:\n{text}"
        );
        assert!(!text.contains("push %r12"), "{text}");
    }

    /// A PARAMETER THAT ARRIVED ON THE STACK MOVES WITH %rbp.
    ///
    /// It lives in the CALLER's frame, just past the return address, and the
    /// saved registers push %rbp further below it - so its offset is the CFA
    /// distance plus its index, not a constant 16. Fifteen cases of
    /// `check.sh` read the word next to the one they wanted and returned a
    /// plausible wrong number.
    #[test]
    fn a_stack_parameter_is_found_past_the_saved_registers() {
        let text = asm(
            "promote-stack-arg",
            "int f(int a, int b, int c, int d, int e, int g, int h) { return h; }\n",
        );
        // Seven integer parameters: six arrive in registers and `h` on the
        // stack. Six promoted plus %rbp is seven pushes, so one is padded
        // away - five registers is the ceiling, so five pushes, %rbp, and no
        // pad; the CFA is then 16 + 40 = 56 above %rbp.
        let saves = text.matches("push %rbx").count()
            + ["%r12", "%r13", "%r14", "%r15"]
                .iter()
                .map(|r| text.matches(&format!("push {r}")).count())
                .sum::<usize>();
        let pad = if saves % 2 == 1 { 8 } else { 0 };
        let want = format!("{}(%rbp)", 16 + pad + 8 * saves);
        assert!(
            text.contains(&want),
            "with {saves} registers saved the stack parameter is at `{want}`, not at a \
constant 16:\n{text}"
        );
    }

    #[test]
    fn c_pays_for_no_exception_machinery_it_does_not_use() {
        // Three directives, and nothing else. A personality routine or an
        // exception table in a C object would be bytes for a feature the
        // language has not got.
        let text = asm("cfi-only", "int add(int a, int b) { return a + b; }\n");
        assert!(!text.contains(".cfi_personality"), "{text}");
        assert!(!text.contains(".cfi_lsda"), "{text}");
        assert!(!text.contains(".gcc_except_table"), "{text}");
    }

    #[test]
    fn a_static_function_is_not_global_and_a_plain_one_is() {
        let text = asm("linkage", "static int hidden(void) { return 1; }\nint seen(void) { return hidden(); }\n");
        assert!(text.contains("  .globl seen"), "{text}");
        assert!(!text.contains("  .globl hidden"), "a static function escaped:\n{text}");
    }

    #[test]
    fn the_stack_is_announced_as_non_executable() {
        // Its absence is a warning the linker prints while producing an
        // object with weaker memory protection than everything else in the
        // link asked for - which is a warning nobody reads and a real loss.
        let text = asm("gnustack", "int f(void) { return 0; }\n");
        assert!(text.contains(".note.GNU-stack"), "{text}");
    }

    #[test]
    fn a_comment_on_an_include_line_is_not_part_of_the_header_name() {
        // The same defect `cc::pp` tests directly, asked through the driver,
        // because this is the path every real build takes and the error a
        // person sees comes from here.
        let work = Scratch::new("include-comment");
        let c = work.0.join("t.c");
        std::fs::write(&c, "#include <nowhere/x.h>   // for operators >>, <<\nint f(void) { return 0; }\n")
            .unwrap();
        let args = vec!["-S".to_string(), c.display().to_string()];
        let e = run(&args).expect_err("a missing header is an error");
        // The diagnostic quotes the source line under it, comment and all,
        // so what is checked is the NAME it looked for: with the defect it
        // read `nowhere/x.h>   // for operators >`.
        assert!(e.contains("nowhere/x.h: no such file"), "{e}");
        assert!(!e.contains(">: no such file"), "the comment reached the name: {e}");
    }

    #[test]
    fn a_header_the_unit_opens_is_reported_as_opened() {
        // What the join rests on: the file list comes from the parse that
        // compiles, so the fingerprint covers what was really read.
        let work = Scratch::new("opened");
        let h = work.0.join("own.h");
        let c = work.0.join("t.c");
        std::fs::write(&h, "int shared(void);\n").unwrap();
        std::fs::write(&c, "#include \"own.h\"\nint f(void) { return shared(); }\n").unwrap();
        let out = work.0.join("t.s");
        let args = vec![
            "-S".to_string(),
            c.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
        ];
        let produced = run_capturing(&args).expect("should compile");
        assert!(
            produced.opened.iter().any(|p| p.ends_with("own.h")),
            "the header it read is not in the list: {:?}",
            produced.opened
        );
    }

    /// TWO OPERANDS MUST NOT BE GIVEN THE SAME REGISTER.
    ///
    /// `x86::asm` builds its pool as `POOL` and then `free.push("%rax")`, and
    /// `free.pop()` takes from the END - so the first `r` operand gets %rax.
    /// The comment above it says the opposite: "%rax is last so that a
    /// statement which also wants it by name (`a`) is more likely to get it".
    /// Then the specific-register arm sets its register and calls
    /// `free.retain(|x| *x != r)` without ever asking whether it was still
    /// free.
    ///
    /// `src/cc/check.sh`'s `asm_specific_register` case is this exact shape
    /// and it PASSES, because %0 and the `a` operand both render as %eax and
    /// the instruction becomes `movl %eax, %eax` - a self-move, with x already
    /// in %rax. The case passes while the assignment is wrong, which is why
    /// this test reads the register rather than the exit status.
    #[test]
    fn two_assembly_operands_are_never_given_the_same_register() {
        let text = asm(
            "asm-collision",
            "int main(void) { int x = 5; int y; \
__asm__ (\"movl %%eax, %0\" : \"=r\"(y) : \"a\"(x)); return y; }\n",
        );
        let line = text
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("movl %eax,"))
            .unwrap_or("")
            .to_string();
        assert_ne!(
            line, "movl %eax, %eax",
            "the output operand and the `a` input were both given %rax, so the \
template substituted the same register twice:\n{text}"
        );
    }

    /// And the general case, where the collision is not a self-move: an `r`
    /// output, an `r` input, and an `a` input whose register the template
    /// names itself.
    ///
    /// THE FIRST VERSION OF THIS TEST COULD NOT HAVE GONE GREEN, AND THAT IS
    /// RECORDED HERE RATHER THAN QUIETLY REPLACED. It collected every
    /// register named by every `movl` in the whole function and asserted that
    /// none appeared twice - but the prologue of any function with three
    /// locals moves them through %eax several times, so the list was six long
    /// with %eax in it three times whatever the allocator did. It was red
    /// before the fix for a reason that had nothing to do with the fix, and
    /// red after it for the same reason. A test that cannot go green says no
    /// more than one that cannot go red; this is the question it was reaching
    /// for.
    ///
    /// The template is emitted as ONE line with its operands substituted, so
    /// that line is the whole evidence - and the fix is visible in it:
    ///
    /// ```text
    /// before   movl %r11d, %eax; addl %eax, %eax
    /// after    movl %r10d, %r11d; addl %eax, %r11d
    /// ```
    ///
    /// The `a` operand puts `a` in %rax and the template reads %eax for
    /// itself, so neither register operand may be handed %rax - and before
    /// the fix the output operand was, because %rax was pushed onto the end
    /// of the pool and `free.pop()` takes from the end.
    #[test]
    fn a_named_register_is_not_handed_out_to_an_r_operand_as_well() {
        let text = asm(
            "asm-three",
            "int main(void) { int a = 2; int b = 3; int r; \
__asm__ (\"movl %1, %0; addl %%eax, %0\" : \"=r\"(r) : \"r\"(b), \"a\"(a)); \
return r; }\n",
        );
        // The template's own line, and nothing the surrounding code emits.
        let line = match text.lines().map(str::trim).find(|l| l.contains("addl %eax,")) {
            Some(l) => l.to_string(),
            None => panic!("the template was not emitted at all:\n{text}"),
        };
        // `movl %1, %0` - the two register operands, in that order.
        let first = line.split(';').next().unwrap_or("").trim().to_string();
        let ops: Vec<String> = first
            .strip_prefix("movl ")
            .unwrap_or("")
            .split(',')
            .map(|p| p.trim().to_string())
            .collect();
        assert_eq!(
            ops.len(),
            2,
            "the template's first instruction is not two operands:\n  {line}"
        );
        for (which, r) in [("%1", &ops[0]), ("%0", &ops[1])] {
            assert!(
                !matches!(r.as_str(), "%rax" | "%eax" | "%ax" | "%al" | "%ah"),
                "operand {which} was given {r}, which the `a` operand already \
holds and the template names for itself:\n  {line}"
            );
        }
        assert_ne!(
            ops[0], ops[1],
            "the two register operands share one register:\n  {line}"
        );
    }

    #[test]
    fn our_target_is_accepted_by_name_and_any_other_is_refused() {
        // A target we do not emit for has to be refused rather than ignored.
        // An object that links and crashes is the failure this guards.
        //
        // AND THE LIST GREW ON 2026-12-06, which is why this test reads the
        // way it does. It used to assert that `--target=aarch64-...` was
        // REFUSED, and that was the correct test for a compiler with one code
        // generator. G-33 gave it a second one, so the assertion had to move
        // rather than be deleted: aarch64 is accepted now, a target neither
        // generator covers is still refused by name, and ACCEPTED HAS TO MEAN
        // MORE THAN "did not error" - each route is checked for a register
        // only its own architecture has, because a driver that took the flag
        // and ran the other generator is the exact object that links and
        // crashes.
        let work = Scratch::new("target");
        let c = work.0.join("t.c");
        std::fs::write(&c, "int f(int a) { return a + 1; }\n").unwrap();
        let out = work.0.join("t.s");
        let ask = |t: &str| {
            vec![
                "-S".to_string(),
                format!("--target={t}"),
                c.display().to_string(),
                "-o".to_string(),
                out.display().to_string(),
            ]
        };
        run(&ask("x86_64-unknown-linux-gnu")).expect("the x86-64 target");
        let x86 = std::fs::read_to_string(&out).unwrap();
        assert!(
            x86.contains("%rbp"),
            "the x86-64 route emitted no x86 register:\n{x86}"
        );
        run(&ask("aarch64-unknown-linux-gnu")).expect("the AArch64 target");
        let a64 = std::fs::read_to_string(&out).unwrap();
        assert!(
            a64.contains("x29"),
            "the AArch64 route emitted no AArch64 register:\n{a64}"
        );
        // A THIRD ARCHITECTURE, which neither generator writes. The refusal
        // has to name it rather than say "unsupported target".
        let e = run(&ask("riscv64-unknown-linux-gnu"))
            .expect_err("an architecture with no generator must be refused");
        assert!(e.contains("riscv64"), "the refusal must name it: {e}");
        // AND APPLE SILICON, which is the one that would be easy to accept by
        // accident: both halves exist here - an AArch64 generator and a
        // Mach-O writer - and neither fits the other, because `crate::macho`
        // writes `cputype` x86-64 only.
        let e = run(&ask("aarch64-apple-darwin"))
            .expect_err("an AArch64 Mach-O target must be refused");
        assert!(
            e.contains("aarch64-apple-darwin"),
            "the refusal must name it: {e}"
        );
    }
}
