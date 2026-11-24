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
    /// Compute the key and hand it back, writing no file.
    ///
    /// `--publish` exists for a person reading the surface, and writes it. A
    /// caller inside this crate wants the key itself, and a file round trip to
    /// get it would be the kind of avoidable I/O 030 measured the cost of.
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
fn our_target(t: &str) -> bool {
    matches!(
        t,
        "x86_64-unknown-linux-gnu"
            | "x86_64-pc-linux-gnu"
            | "x86_64-linux-gnu"
            | "x86_64-unknown-linux"
            | "x86_64-linux"
    )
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
        publish: None,
        publish_whole: false,
        publish_timing: false,
        publish_key: false,
        stage_timing: false,
    };
    let mut i = 0;
    let mut input: Option<PathBuf> = None;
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
            if !our_target(t) {
                return Err(format!(
                    "this compiler emits x86-64 System V only, and {t} is not it"
                ));
            }
            i += 1;
            continue;
        }
        match a {
            "-target" | "--target" => {
                let Some(t) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                if !our_target(t) {
                    return Err(format!(
                        "this compiler emits x86-64 System V only, and {t} is not it"
                    ));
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
            "-E" => o.preprocess_only = true,
            "-fsyntax-only" => o.syntax_only = true,
            "-S" => o.asm_only = true,
            "-c" => o.compile_only = true,
            "-H" => o.list_headers = true,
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
            "-I" | "-D" | "-U" | "-o" | "-isystem" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                match a {
                    "-I" => o.includes.push(PathBuf::from(v)),
                    "-D" => o.defines.push(v.clone()),
                    "-U" => o.undefines.push(v.clone()),
                    "-isystem" => o.system_includes.push(PathBuf::from(v)),
                    _ => o.output = Some(PathBuf::from(v)),
                }
                i += 2;
                continue;
            }
            // Accepted and ignored for now, so the driver can stand in for cc
            // in an existing command line and fail on the source rather than on
            // a flag. Each one that actually changes the output must become a
            // fact in the identity before it is honoured, never silently.
            _ if a.starts_with("-O")
                || a.starts_with("-W")
                || a.starts_with("-std=")
                || a.starts_with("-f")
                || a.starts_with("-g")
                || a.starts_with("-m") => {}
            _ if a.starts_with('-') => return Err(format!("unknown option {a}")),
            _ => {
                if input.is_some() {
                    return Err("more than one input file".to_string());
                }
                input = Some(PathBuf::from(a));
            }
        }
        i += 1;
    }
    let Some(input) = input else {
        return Err("no input file".to_string());
    };
    o.input = input;
    Ok(o)
}

pub fn run(args: &[String]) -> Result<(), String> {
    run_capturing(args).map(|_| ())
}

/// The same run, handing back what it produced besides the object.
pub fn run_capturing(args: &[String]) -> Result<Produced, String> {
    let o = parse_args(args)?;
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
    let (unit, types) =
        super::parse::parse(toks, &src, primary).map_err(|e| diag(&src, &e))?;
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
        return Ok(produced);
    }

    let t_gen = std::time::Instant::now();
    // THE EMITTER LAYER, which is where this step is declared to live.
    // Same call `super::x86::generate` was, through the module that owns
    // the stage - see crate::emitter for why there are two classes there
    // and not one per target.
    let asm = crate::emitter::MachineCode
        .generate(&unit, &types, &src)
        .map_err(|e| super::x86::diag(&src, &e))?;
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
        return Ok(produced);
    }

    // The assembler and the linker stay separate programs, as they are for gcc
    // and for clang's own driver. Emitting assembly is where a compiler's own
    // work ends - and 030's finding was about a second PARSE of the same
    // source, which `as` does not do.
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
    crate::linker::assemble(&o.assembler, &o.assembler_flags, &tmp_s, &obj)?;
    let _ = std::fs::remove_file(&tmp_s);

    if o.compile_only {
        return Ok(produced);
    }

    let exe = o.output.clone().unwrap_or_else(|| PathBuf::from("a.out"));
    // OURS WHERE OURS CAN DO IT.
    //
    // `crate::elf` writes ELF, so on an ELF host the whole link is ours and
    // `crate::linker::OwnLinker` is the default. On Windows the output would
    // have to be PE/COFF, which this tree cannot write yet, so the platform's
    // linker is still called there and `crate::linker::PROTOCOLS` says so.
    // `--linker ld` does not choose between the two; it names the program, and
    // on an ELF host the program is this one.
    let job = crate::linker::Job {
        objects: vec![obj.clone()],
        output: exe,
        tool: o.linker.clone(),
        flags: o.linker_flags.clone(),
    };
    if cfg!(target_os = "linux") {
        crate::linker::OwnLinker.link(&job)?;
    } else {
        crate::linker::SystemLinker.link(&job)?;
    }
    let _ = std::fs::remove_file(&obj);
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

    #[test]
    fn a_c_function_describes_its_prologue_so_an_exception_can_pass_through_it() {
        let text = asm("cfi", "int add(int a, int b) { return a + b; }\n");
        for want in [
            "  .cfi_startproc",
            "  .cfi_def_cfa_offset 16",
            "  .cfi_offset %rbp, -16",
            "  .cfi_def_cfa_register %rbp",
            "  .cfi_endproc",
        ] {
            assert!(text.contains(want), "no `{want}`:\n{text}");
        }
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
        // Silently accepting `--target=aarch64-...` and emitting x86 is an
        // object that links and crashes.
        let work = Scratch::new("target");
        let c = work.0.join("t.c");
        std::fs::write(&c, "int f(void) { return 0; }\n").unwrap();
        let out = work.0.join("t.s");
        let ok = vec![
            "-S".to_string(),
            "--target=x86_64-unknown-linux-gnu".to_string(),
            c.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
        ];
        run(&ok).expect("the one target we emit");
        let bad = vec![
            "-S".to_string(),
            "--target=aarch64-unknown-linux-gnu".to_string(),
            c.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
        ];
        let e = run(&bad).expect_err("another target must be refused");
        assert!(e.contains("aarch64"), "the refusal must name it: {e}");
    }
}
