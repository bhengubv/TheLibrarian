//! `librarian cxx` - the C++ compiler driver.
//!
//! The same shape as `librarian cc`: preprocess, parse, lower, generate, and
//! leave the assembler and the linker to the programs that do those jobs.
//! The one difference that matters is the LINKER: a C++ program needs
//! libstdc++ for `operator new`, `operator delete` and the pure-virtual
//! handler, so the default is `c++` rather than `cc`.

use std::path::PathBuf;

use crate::cc::lex::Sources;
use crate::cc::pp::Pp;

pub struct Options {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub preprocess_only: bool,
    pub syntax_only: bool,
    pub asm_only: bool,
    pub compile_only: bool,
    pub assembler: String,
    /// Arguments the assembler needs before its input, declared one at a time
    /// so a program path containing a space stays one word.
    ///
    /// `clang --target=x86_64-unknown-linux-gnu` is an assembler on a machine
    /// with no `as`, and it is one argument away from being unusable here.
    pub assembler_flags: Vec<String>,
    pub linker: String,
    pub includes: Vec<PathBuf>,
    pub system_includes: Vec<PathBuf>,
    pub defines: Vec<String>,
    pub undefines: Vec<String>,
    /// Print what the front end found, which is how a person sees whether a
    /// program was understood before any of it is emitted.
    pub verbose: bool,
    /// Print every file opened, as `cc -H` does. That list is what a unit's
    /// identity is built from.
    pub list_headers: bool,
    /// Write the published surface and the key here, from the SAME parse that
    /// produces the object.
    pub publish: Option<PathBuf>,
    /// Emit every published row, not only the used ones. For diagnosis.
    pub publish_whole: bool,
    /// Compute the key and hand it back, writing no file. What a caller inside
    /// this crate wants: a file round trip to fetch a digest is the avoidable
    /// I/O experiment 030 measured the cost of.
    pub publish_key: bool,
}

/// What a run produced besides its object.
///
/// The C driver's type, not one of our own: `interface::own_parse` has to
/// accept either compiler's answer, and two structurally identical types would
/// mean a conversion whose only job is to exist.
pub use crate::cc::driver::Produced;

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
        assembler: "as".into(),
        assembler_flags: Vec::new(),
        linker: "c++".into(),
        includes: Vec::new(),
        system_includes: Vec::new(),
        defines: Vec::new(),
        undefines: Vec::new(),
        verbose: false,
        list_headers: false,
        publish: None,
        publish_whole: false,
        publish_key: false,
    };
    let mut input: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if let Some(rest) = a.strip_prefix("-I") {
            if !rest.is_empty() {
                o.includes.push(PathBuf::from(rest));
                i += 1;
                continue;
            }
        }
        if let Some(rest) = a.strip_prefix("-D") {
            if !rest.is_empty() {
                o.defines.push(rest.to_string());
                i += 1;
                continue;
            }
        }
        if let Some(rest) = a.strip_prefix("-U") {
            if !rest.is_empty() {
                o.undefines.push(rest.to_string());
                i += 1;
                continue;
            }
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
            "-H" => o.list_headers = true,
            "-E" => o.preprocess_only = true,
            "-fsyntax-only" => o.syntax_only = true,
            "-S" => o.asm_only = true,
            "-c" => o.compile_only = true,
            "-v" | "--verbose" => o.verbose = true,
            "-I" | "-D" | "-U" | "-o" | "-isystem" | "--assembler" | "--assembler-flag"
            | "--linker" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                match a {
                    "-I" => o.includes.push(PathBuf::from(v)),
                    "-D" => o.defines.push(v.clone()),
                    "-U" => o.undefines.push(v.clone()),
                    "-isystem" => o.system_includes.push(PathBuf::from(v)),
                    "--assembler" => o.assembler = v.clone(),
                    "--assembler-flag" => o.assembler_flags.push(v.clone()),
                    "--linker" => o.linker = v.clone(),
                    _ => o.output = Some(PathBuf::from(v)),
                }
                i += 2;
                continue;
            }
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
        return Err("no source files".to_string());
    };
    o.input = input;
    Ok(o)
}

pub fn run(args: &[String]) -> Result<(), String> {
    run_capturing(args).map(|_| ())
}

/// The same run, handing back what it produced besides the object: the key,
/// the names it used, and every file it opened.
///
/// This is what makes a C++ unit joinable to the build. `native::build` calls
/// it in process, so ONE parse yields the object, the key and the file list -
/// no second process, no file round trip, and no second reading of the same
/// source.
pub fn run_capturing(args: &[String]) -> Result<Produced, String> {
    let o = parse_args(args)?;
    let mut produced = Produced::default();
    // A caller after the key wants the key, not a progress report on stdout.
    let chatty = !o.publish_key;
    let mut src = Sources::default();
    let mut pp = Pp::new_cxx();
    for d in &o.includes {
        pp.add_quote_dir(d.clone());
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
    let toks = pp.run(&o.input, &mut src).map_err(|e| diag(&src, &e))?;
    produced.opened = pp.opened.clone();
    if o.list_headers {
        for p in &pp.opened {
            println!("{}", p.display());
        }
    }
    if o.preprocess_only {
        let text: Vec<String> = toks.iter().map(|t| t.text.clone()).collect();
        println!("{}", text.join(" "));
        return Ok(produced);
    }
    let primary = pp.primary.unwrap_or(crate::cc::lex::FileId(0));
    let ntoks = toks.len();
    let unit = super::parse::parse(toks, &src, primary).map_err(|e| diag(&src, &e))?;

    let mut low = super::lower::Lower::new(&src);
    low.run(&unit).map_err(|e| diag(&src, &e))?;

    if chatty {
        println!("sources     1");
        println!(
            "declared    {} class(es), {} function(s), {} enum(s)",
            low.classes.list.len(),
            low.funcs.len(),
            low.classes.enums.len()
        );
    }
    if o.verbose {
        for c in &low.classes.list {
            let cty = c.record.map(|r| low.types.size_of(r)).unwrap_or(0);
            println!(
                "  class     {} ({} bytes, {} field(s), {} vtable slot(s))",
                c.qualified(),
                cty,
                c.fields.len(),
                c.vslots.len()
            );
        }
        for f in &low.funcs {
            if f.body.is_some() {
                println!("  defined   {}  ->  {}", f.qualified(), f.symbol);
            }
        }
    }
    if !low.errors.is_empty() {
        // Every refusal, not the first: a work list is worth more than a stop.
        for e in &low.errors {
            eprintln!("error: {e}");
        }
        return Err(format!(
            "{} thing{} this compiler does not handle",
            low.errors.len(),
            if low.errors.len() == 1 { "" } else { "s" }
        ));
    }
    if chatty {
        println!("emitted     {} function(s)", low.unit.functions.len());
    }

    // THE KEY, FROM THE PARSE THAT JUST HAPPENED.
    //
    // After lowering, not before: lowering resolves a call to a mangled symbol
    // and records the mention, and that is a dependence on a declaration which
    // appears in none of this unit's own tokens.
    if o.publish.is_some() || o.publish_key {
        let started = std::time::Instant::now();
        super::publish::attach(&unit, &mut low.unit);
        let p = if o.publish_whole {
            crate::cc::publish::compute_whole(
                &low.unit,
                &low.types,
                &pp.used_macros,
                &pp.tested_macros,
            )
        } else {
            crate::cc::publish::compute_with(
                &low.unit,
                &low.types,
                &pp.used_macros,
                &pp.tested_macros,
            )
        };
        if let Some(path) = &o.publish {
            let text = crate::cc::publish::render(&p);
            std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        produced.key = Some(p.key.clone());
        produced.used = p.used.clone();
        produced.walk_us = started.elapsed().as_micros();
    }

    if o.syntax_only {
        if chatty {
            println!("{}: {} tokens, no output asked for", o.input.display(), ntoks);
        }
        return Ok(produced);
    }

    let asm = crate::cc::x86::generate(&low.unit, &low.types, &src)
        .map_err(|e| crate::cc::x86::diag(&src, &e))?;

    let stem = o
        .input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "a".into());

    if o.asm_only {
        let path = o.output.clone().unwrap_or_else(|| PathBuf::from(format!("{stem}.s")));
        std::fs::write(&path, &asm).map_err(|e| format!("{}: {e}", path.display()))?;
        if chatty {
            println!("wrote       {}", path.display());
        }
        return Ok(produced);
    }

    let tmp_s = std::env::temp_dir().join(format!("librarian-cxx-{stem}-{}.s", std::process::id()));
    std::fs::write(&tmp_s, &asm).map_err(|e| format!("{}: {e}", tmp_s.display()))?;
    let obj = if o.compile_only {
        o.output.clone().unwrap_or_else(|| PathBuf::from(format!("{stem}.o")))
    } else {
        std::env::temp_dir().join(format!("librarian-cxx-{stem}-{}.o", std::process::id()))
    };
    let mut as_args = o.assembler_flags.clone();
    as_args.extend(["-c".into(), p(&tmp_s), "-o".into(), p(&obj)]);
    run_tool(&o.assembler, &as_args)?;
    let _ = std::fs::remove_file(&tmp_s);
    if o.compile_only {
        if chatty {
            println!("wrote       {}", obj.display());
        }
        return Ok(produced);
    }
    let exe = o.output.clone().unwrap_or_else(|| PathBuf::from("a.out"));
    run_tool(&o.linker, &[p(&obj), "-o".into(), p(&exe)])?;
    let _ = std::fs::remove_file(&obj);
    if chatty {
        println!("wrote       {}", exe.display());
    }
    Ok(produced)
}

fn p(path: &std::path::Path) -> String {
    path.display().to_string()
}

fn run_tool(tool: &str, args: &[String]) -> Result<(), String> {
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

fn diag(src: &Sources, e: &crate::cc::pp::Error) -> String {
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
