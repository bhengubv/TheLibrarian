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

use super::lex::{Kind, Sources, Token};
use super::pp::Pp;

pub struct Options {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    /// Preprocess only.
    pub preprocess_only: bool,
    pub includes: Vec<PathBuf>,
    pub system_includes: Vec<PathBuf>,
    pub defines: Vec<String>,
    pub undefines: Vec<String>,
    /// Print the files opened, like `cc -H`, because that list is what a unit's
    /// identity is built from.
    pub list_headers: bool,
}

pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        input: PathBuf::new(),
        output: None,
        preprocess_only: false,
        includes: Vec::new(),
        system_includes: Vec::new(),
        defines: Vec::new(),
        undefines: Vec::new(),
        list_headers: false,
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
        match a {
            "-E" => o.preprocess_only = true,
            "-H" => o.list_headers = true,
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
    let o = parse_args(args)?;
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
    let toks = pp.run(&o.input, &mut src).map_err(|e| diag(&src, &e))?;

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
        return Ok(());
    }

    Err(format!(
        "only -E is implemented so far: {} preprocessed to {} tokens from {} file(s)",
        o.input.display(),
        toks.len(),
        pp.opened.len()
    ))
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
