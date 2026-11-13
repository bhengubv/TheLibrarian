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
    pub linker: String,
    pub includes: Vec<PathBuf>,
    pub system_includes: Vec<PathBuf>,
    pub defines: Vec<String>,
    /// Print what the front end found, which is how a person sees whether a
    /// program was understood before any of it is emitted.
    pub verbose: bool,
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
        linker: "c++".into(),
        includes: Vec::new(),
        system_includes: Vec::new(),
        defines: Vec::new(),
        verbose: false,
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
        match a {
            "-E" => o.preprocess_only = true,
            "-fsyntax-only" => o.syntax_only = true,
            "-S" => o.asm_only = true,
            "-c" => o.compile_only = true,
            "-v" | "--verbose" => o.verbose = true,
            "-I" | "-D" | "-o" | "-isystem" | "--assembler" | "--linker" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(format!("{a} needs a value"));
                };
                match a {
                    "-I" => o.includes.push(PathBuf::from(v)),
                    "-D" => o.defines.push(v.clone()),
                    "-isystem" => o.system_includes.push(PathBuf::from(v)),
                    "--assembler" => o.assembler = v.clone(),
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
    let o = parse_args(args)?;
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
    if !o.input.is_file() {
        return Err(format!("{}: not a file", o.input.display()));
    }
    let toks = pp.run(&o.input, &mut src).map_err(|e| diag(&src, &e))?;
    if o.preprocess_only {
        let text: Vec<String> = toks.iter().map(|t| t.text.clone()).collect();
        println!("{}", text.join(" "));
        return Ok(());
    }
    let primary = pp.primary.unwrap_or(crate::cc::lex::FileId(0));
    let ntoks = toks.len();
    let unit = super::parse::parse(toks, &src, primary).map_err(|e| diag(&src, &e))?;

    let mut low = super::lower::Lower::new(&src);
    low.run(&unit).map_err(|e| diag(&src, &e))?;

    println!("sources     1");
    println!(
        "declared    {} class(es), {} function(s), {} enum(s)",
        low.classes.list.len(),
        low.funcs.len(),
        low.classes.enums.len()
    );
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
    println!("emitted     {} function(s)", low.unit.functions.len());

    if o.syntax_only {
        println!("{}: {} tokens, no output asked for", o.input.display(), ntoks);
        return Ok(());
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
        println!("wrote       {}", path.display());
        return Ok(());
    }

    let tmp_s = std::env::temp_dir().join(format!("librarian-cxx-{stem}-{}.s", std::process::id()));
    std::fs::write(&tmp_s, &asm).map_err(|e| format!("{}: {e}", tmp_s.display()))?;
    let obj = if o.compile_only {
        o.output.clone().unwrap_or_else(|| PathBuf::from(format!("{stem}.o")))
    } else {
        std::env::temp_dir().join(format!("librarian-cxx-{stem}-{}.o", std::process::id()))
    };
    run_tool(&o.assembler, &["-c".into(), p(&tmp_s), "-o".into(), p(&obj)])?;
    let _ = std::fs::remove_file(&tmp_s);
    if o.compile_only {
        println!("wrote       {}", obj.display());
        return Ok(());
    }
    let exe = o.output.clone().unwrap_or_else(|| PathBuf::from("a.out"));
    run_tool(&o.linker, &[p(&obj), "-o".into(), p(&exe)])?;
    let _ = std::fs::remove_file(&obj);
    println!("wrote       {}", exe.display());
    Ok(())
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
