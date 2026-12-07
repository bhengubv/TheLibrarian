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
    /// Arguments the linker needs before the objects, declared one at a time
    /// for the same reason the assembler's are.
    pub linker_flags: Vec<String>,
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
        // THE SAME SOURCE THE C DRIVER AND THE EMITTER READ. This was a
        // literal here after the other two were fixed, and the suite found it:
        // nine rows passed and C++ alone still said `could not run `as``.
        assembler: crate::linker::platform_assembler().0,
        assembler_flags: crate::linker::platform_assembler().1,
        linker: crate::linker::platform_cxx_linker().0,
        linker_flags: crate::linker::platform_cxx_linker().1,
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
            | "--linker" | "--linker-flag" => {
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
                    "--linker-flag" => o.linker_flags.push(v.clone()),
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
    // FLAGS BEFORE THE OBJECT, which is the order crate::linker::Job uses and
    // the order a linker needs: `--sysroot=` after the input is read as a
    // second input.
    let mut link_args = o.linker_flags.clone();
    link_args.extend([p(&obj), "-o".into(), p(&exe)]);
    run_tool(&o.linker, &link_args)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    // WHAT OUR OWN COMPILER EMITS, WITH NOTHING INSTALLED.
    //
    // `-S` stops before the assembler, so every test here runs the whole
    // front end - preprocessor, parser, lowering, code generator - and reads
    // the assembly, on any machine. The programs are deliberately written
    // against `extern "C"` declarations rather than system headers for the
    // same reason.
    //
    // Experiment 065 links these programs and RUNS them, which is the claim
    // that matters and needs WSL, clang and g++. These are the part of it
    // that can run in `cargo test`, and they exist because the exception
    // tables were written with no gate of their own: two of the defects 065
    // found - a missing call-site entry for the handler range, and a pointer
    // copied by address - are each one assertion below.

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!("librarian-test-cxx-{name}"));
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
        let cpp = work.0.join("t.cpp");
        let out = work.0.join("t.s");
        std::fs::write(&cpp, src).unwrap();
        let args = vec![
            "-S".to_string(),
            cpp.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
        ];
        run(&args).expect("our compiler should accept this");
        std::fs::read_to_string(&out).unwrap()
    }

    /// WHY a program was refused, not merely that it was.
    ///
    /// The driver prints each refusal and hands its caller a count, so the
    /// reasons are read here from the lowering itself - the same four steps
    /// `run_capturing` takes. A test that only checked for failure would pass
    /// on a refusal for the wrong reason, which is how a hole gets papered
    /// over by a typo.
    fn refusals(name: &str, text: &str) -> Vec<String> {
        let work = Scratch::new(name);
        let cpp = work.0.join("t.cpp");
        std::fs::write(&cpp, text).unwrap();

        let mut src = Sources::default();
        let mut pp = Pp::new_cxx();
        let toks = pp.run(&cpp, &mut src).expect("should preprocess");
        let primary = pp.primary.unwrap_or(crate::cc::lex::FileId(0));
        // A PARSE REFUSAL IS A REFUSAL, and this used to say `should parse`.
        // Four of this front end's fourteen named refusals come from the
        // parser - an explicit specialisation, a `using` in a class, a class
        // inside a function, a conversion operator - and a helper that panics
        // before reading the reason cannot test any of them.
        let unit = match crate::cxx::parse::parse(toks, &src, primary) {
            Ok(unit) => unit,
            Err(e) => return vec![e.message],
        };
        let mut low = crate::cxx::lower::Lower::new(&src);
        low.run(&unit).expect("should lower");

        // A REFUSAL COMES FROM ONE OF TWO PLACES. The lowering collects
        // several and carries on, so a work list is worth more than a stop;
        // the code generator refuses the first thing it cannot emit and
        // returns. Both are refusals and a test should not have to know
        // which layer caught what.
        let out = work.0.join("t.s");
        let args = vec![
            "-S".to_string(),
            cpp.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
        ];
        let driver = run(&args).expect_err("this must be refused, not compiled");
        assert!(!out.exists(), "refused and wrote assembly anyway");
        let mut all = low.errors.clone();
        all.push(driver);
        all
    }

    // ---------------------------------------------------- the declared gaps
    //
    // One case per entry in `crate::cxx::UNIMPLEMENTED`, and the register's own
    // test asserts that each entry names a function defined here. Before this
    // block, three of the fourteen refusals in this front end had a test and
    // they were all about exceptions; the other eleven were a message nobody
    // ran. Every trigger below was run against the built compiler first - six
    // of my first attempts refused for an unrelated reason, which is exactly
    // the way a case comes to test nothing.

    #[test]
    fn an_attribute_that_changes_a_type_is_refused() {
        refused_because(
            "gap-attr-type",
            "typedef int qi __attribute__((mode(QI)));\nint main() { return sizeof(qi); }\n",
            "changes the type and is not implemented",
        );
    }

    /// AGGREGATE INITIALISATION GOES AS FAR AS A SCALAR TAIL.
    ///
    /// `S s{3}` on `struct S { int a, b; }` sets `b` to zero, which is what
    /// C++ says and what the control does. A member the brace does not reach
    /// and that is a CLASS would have to be value-initialised - its default
    /// constructor called, or its own members zeroed when it has none - and
    /// that is not done, so it is refused with the member's name in the
    /// message rather than left holding whatever the frame had. G-49 is the
    /// row that records what reading an untouched slot looks like.
    #[test]
    fn a_short_brace_with_a_class_member_is_refused() {
        refused_because(
            "gap-short-brace",
            "struct Inner { int n; };
struct S { int a; Inner i; };
int main() { S s{3}; return s.a; }
",
            "to be value-initialised, which is not implemented for the",
        );
    }

    #[test]
    fn an_explicit_specialisation_is_refused() {
        refused_because(
            "gap-explicit-spec",
            "template<class T> T f(T x) { return x; }\ntemplate<> int f<int>(int x) { return x + 1; }\nint main() { return f<int>(1); }\n",
            "an explicit specialisation of a function is not implemented",
        );
    }

    #[test]
    fn a_using_declaration_in_a_class_is_refused() {
        refused_because(
            "gap-using-in-class",
            "struct A { int g() { return 1; } };\nstruct B : A { using A::g; };\nint main() { B b; return b.g(); }\n",
            "in a class is not implemented",
        );
    }

    #[test]
    fn a_class_inside_a_function_is_refused() {
        refused_because(
            "gap-class-in-fn",
            "int main() { struct S { int x; }; S s; s.x = 1; return s.x; }\n",
            "a class defined inside a function is not implemented",
        );
    }

    #[test]
    fn a_range_for_over_a_non_array_is_refused() {
        refused_because(
            "gap-range-for",
            "int main() { int n = 3; for (int x : n) { (void)x; } return 0; }\n",
            "only an array of known length",
        );
    }

    #[test]
    fn a_polymorphic_base_written_second_is_refused() {
        refused_because(
            "gap-poly-base-second",
            "struct P { int p; };\nstruct V { virtual int k() { return 1; } };\nstruct Bad : P, V { };\nint main() { Bad b; return b.k(); }\n",
            "has virtual functions and is not the first base, which is not implemented",
        );
    }

    #[test]
    fn an_override_in_two_bases_is_refused() {
        refused_because(
            "gap-two-base-override",
            "struct A { virtual int f() { return 1; } };\nstruct B { virtual int f() { return 2; } };\nstruct C : A, B { int f() { return 3; } };\nint main() { C c; return c.f(); }\n",
            "overrides a virtual function in more than one base, which is not implemented",
        );
    }

    #[test]
    fn a_capture_pack_is_refused() {
        refused_because(
            "gap-capture-pack",
            "int main() { int n = 1; auto f = [...n] { return 0; }; return f(); }\n",
            "a pack expansion in a lambda capture list is not implemented",
        );
    }

    #[test]
    fn an_init_capture_is_refused() {
        refused_because(
            "gap-init-capture",
            "int main() { int n = 1; auto f = [m = n] { return m; }; return f(); }\n",
            "an init-capture `[name = expr]` is not implemented",
        );
    }

    #[test]
    fn a_this_capture_is_refused() {
        refused_because(
            "gap-this-capture",
            "struct S { int n; int go() { auto f = [this] { return 1; }; return f(); } };\nint main() { S s; s.n = 1; return s.go(); }\n",
            "a capture of `this` is not implemented",
        );
    }

    #[test]
    fn a_lambda_naming_a_member_is_refused() {
        refused_because(
            "gap-lambda-member",
            "struct S { int n; int go() { auto f = [] { return n; }; return f(); } };\nint main() { S s; s.n = 1; return s.go(); }\n",
            "that is not implemented, for the reason a",
        );
    }

    #[test]
    fn an_array_captured_by_copy_is_refused() {
        refused_because(
            "gap-array-capture",
            "int main() { int a[3]; a[0] = 1; auto f = [a] { return a[0]; }; return f(); }\n",
            "by copy is not implemented: an array member",
        );
    }

    #[test]
    fn a_lambda_returning_a_lambda_is_refused() {
        refused_because(
            "gap-lambda-of-lambda",
            "int main() { auto f = [] { return [](int z) { return z; }; }; return f()(7); }\n",
            "a lambda that returns another lambda is not implemented",
        );
    }

    #[test]
    fn a_partial_specialisation_is_refused() {
        refused_because(
            "gap-partial-spec",
            "template<class T> struct S { int v; };\ntemplate<class T> struct S<T*> { int v; };\nint main() { S<int> s; s.v = 1; return s.v; }\n",
            "the primary template is not implemented",
        );
    }

    #[test]
    fn a_pointer_to_a_member_function_is_refused() {
        // Naming a non-static member bare INSIDE its own class is the value
        // form; called, it would be a call on `this`, which works.
        refused_because(
            "gap-ptr-to-member",
            "struct A { int g() { return 1; } int h() { return (int)(long)g; } };\nint main() { A a; return a.h(); }\n",
            "a pointer to a member function is not implemented",
        );
    }

    #[test]
    fn va_arg_is_refused() {
        refused_because(
            "gap-va-arg",
            "int sum(int n, ...) { __builtin_va_list ap; __builtin_va_start(ap, n); int s = __builtin_va_arg(ap); __builtin_va_end(ap); return s; }\nint main() { return sum(1, 5); }\n",
            "its second argument is a TYPE",
        );
    }

    #[test]
    fn a_placement_new_array_is_refused() {
        refused_because(
            "gap-placement-new-array",
            "struct A { int x; };\nint main() { static char buf[64]; A *p = new (buf) A[2]; (void)p; return 0; }\n",
            "a placement `new T[n]` is not implemented",
        );
    }

    #[test]
    fn a_new_array_with_a_constructor_is_refused() {
        refused_because(
            "gap-new-array-ctor",
            "struct A { A() { } int x; };\nint main() { A *p = new A[2]; (void)p; return 0; }\n",
            "where T has a constructor is not implemented",
        );
    }

    #[test]
    fn a_conversion_operator_is_refused_only_when_malformed() {
        // THE CASE THAT RECORDS A DEFECT RATHER THAN A FEATURE, and the
        // register says so in full. `struct A { operator int(); };` - the real
        // syntax, whose whole point is that it has no return type - is refused
        // by the member parser with `expected a type, found `operator``, which
        // blames a correct program. The message written for this feature is
        // only reached through `int operator int();`, which is not C++.
        //
        // So the assertion is deliberately about the malformed shape: it pins
        // the refusal that exists, and this comment and the register carry what
        // is wrong with it. A case asserting the well-formed shape would fail,
        // and a case that quietly asserted the wrong message would hide it.
        refused_because(
            "gap-conversion-operator",
            "struct A { int operator int(); };\nint main() { return 0; }\n",
            "a conversion operator is not implemented",
        );

        let all = refusals(
            "gap-conversion-operator-wellformed",
            "struct A { operator int(); };\nint main() { return 0; }\n",
        );
        assert!(
            all.iter().any(|e| e.contains("expected a type")),
            "a well-formed conversion operator is refused differently now, so the \
             defect recorded in `crate::cxx::UNIMPLEMENTED` has changed: {all:?}"
        );
        assert!(
            !all.iter().any(|e| e.contains("a conversion operator is not implemented")),
            "the well-formed shape now reaches its own refusal, which is the fix. \
             Move this entry to Trigger::Reachable and assert the real syntax: {all:?}"
        );
    }

    fn refused_because(name: &str, text: &str, want: &str) {
        let all = refusals(name, text);
        assert!(
            all.iter().any(|e| e.contains(want)),
            "refused, but not for `{want}`: {all:?}"
        );
    }

    const PUTS: &str = "extern \"C\" int puts(const char*);\n";

    /// The lines between two labels, which is how a table is read.
    fn between<'a>(text: &'a str, from: &str, to: &str) -> Vec<&'a str> {
        let mut out = Vec::new();
        let mut inside = false;
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with(from) && t.ends_with(':') {
                inside = true;
                continue;
            }
            if t.starts_with(to) && t.ends_with(':') {
                inside = false;
            }
            if inside {
                out.push(line);
            }
        }
        out
    }

    // ---------------------------------------------------------------- CFI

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
    fn every_function_describes_its_own_prologue_to_the_unwinder() {
        // NOT ONLY THE ONES THAT CATCH. The unwinder walks the stack by
        // reading these, so a function in the middle that knows nothing about
        // exceptions still has to describe its prologue or a throw below it
        // can never reach a handler above it.
        let text = asm("cfi-plain", "extern \"C\" int f(int x) { return x + 1; }\n");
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

    #[test]
    fn a_function_that_cannot_catch_carries_no_table() {
        let text = asm("cfi-notable", "extern \"C\" int f(int x) { return x + 1; }\n");
        assert!(!text.contains(".gcc_except_table"), "a table for nothing:\n{text}");
        assert!(!text.contains(".cfi_personality"), "a personality for nothing");
    }

    #[test]
    fn a_function_that_catches_names_a_personality_and_a_table() {
        let text = asm(
            "lsda-named",
            &format!(
                "{PUTS}int main() {{\n  try {{ throw 1; }} catch (int e) {{ puts(\"c\"); }}\n  return 0;\n}}\n"
            ),
        );
        assert!(
            text.contains("  .cfi_personality 0x9b, DW.ref.__gxx_personality_v0"),
            "{text}"
        );
        assert!(text.contains("  .cfi_lsda 0x1b, .LLSDA"), "{text}");
        assert!(text.contains(".gcc_except_table"), "{text}");
        // The typeinfo for a built-in lives in libstdc++, so it is reached
        // through an indirection cell this object defines.
        assert!(text.contains("DW.ref._ZTIi:"), "{text}");
        assert!(text.contains("  .quad _ZTIi"), "{text}");
    }

    // ------------------------------------------------------- the call sites

    #[test]
    fn the_handler_range_is_in_the_call_site_table_too() {
        // THE DEFECT THIS EXISTS FOR. The personality routine does not read
        // an address missing from this table as "nothing to do here" - it
        // reads it as the compiler having lost track, and calls `terminate`.
        // A re-throw runs inside a handler, which is exactly that position,
        // so `throw;` aborted the program rather than reaching the frame
        // above. One `try` therefore contributes TWO ranges: the body, with a
        // landing pad, and the handlers, with none.
        let text = asm(
            "lsda-ranges",
            &format!(
                "{PUTS}int main() {{\n  try {{ throw 1; }} catch (int e) {{ puts(\"c\"); }}\n  return 0;\n}}\n"
            ),
        );
        let rows: Vec<&str> = between(&text, ".LCSB", ".LCSE")
            .into_iter()
            .filter(|l| l.trim().starts_with(".uleb128"))
            .collect();
        // Four fields per range: start, length, pad, action.
        assert_eq!(rows.len(), 8, "one try is two ranges of four fields: {rows:?}");
        // The second range has no landing pad, which is written as zero, and
        // no action, so the unwinder passes through it.
        assert_eq!(rows[6].trim(), ".uleb128 0", "the handler range has a pad: {rows:?}");
        assert_eq!(rows[7].trim(), ".uleb128 0", "the handler range acts: {rows:?}");
    }

    // ------------------------------------------------------- the types table

    #[test]
    fn the_types_table_is_written_backwards() {
        // It is indexed from its END: index 1 is the entry immediately before
        // the base. So the handlers' typeinfos are emitted in reverse, and a
        // table written forwards would send every exception to the wrong
        // handler rather than failing to compile.
        let text = asm(
            "lsda-order",
            &format!(
                "{PUTS}int main() {{\n  try {{ throw 1; }}\n  catch (int e) {{ puts(\"i\"); }}\n  catch (double d) {{ puts(\"d\"); }}\n  return 0;\n}}\n"
            ),
        );
        let d = text.find("DW.ref._ZTId-.").expect("no double entry");
        let i = text.find("DW.ref._ZTIi-.").expect("no int entry");
        assert!(d < i, "the second handler's type must come first:\n{text}");
    }

    #[test]
    fn a_catch_all_is_a_null_entry() {
        let text = asm(
            "lsda-ellipsis",
            &format!(
                "{PUTS}int main() {{\n  try {{ throw 1; }} catch (...) {{ puts(\"any\"); }}\n  return 0;\n}}\n"
            ),
        );
        assert!(text.contains("  .long 0"), "no null types entry:\n{text}");
        assert!(!text.contains("DW.ref._ZTI"), "a catch-all names a type:\n{text}");
    }

    // ---------------------------------------------------------- the typeinfo

    #[test]
    fn a_class_thrown_here_has_its_typeinfo_defined_here() {
        // Every unit that needs one defines it, weakly and in a group of its
        // own. Were it emitted in one unit only, a `catch` in another would
        // compare against a different address and never match.
        let text = asm(
            "ti-class",
            &format!(
                "{PUTS}struct E {{ int code; }};\nint main() {{\n  try {{ E e; e.code = 1; throw e; }} catch (E x) {{ puts(\"e\"); }}\n  return 0;\n}}\n"
            ),
        );
        assert!(text.contains("_ZTI1E:"), "{text}");
        assert!(text.contains("_ZTS1E:"), "{text}");
        assert!(text.contains("  .asciz \"1E\""), "{text}");
        assert!(text.contains("_ZTVN10__cxxabiv117__class_type_infoE+16"), "{text}");
        assert!(text.contains("  .weak _ZTI1E"), "a strong definition collides: {text}");
    }

    #[test]
    fn a_base_class_is_named_inside_its_derived_typeinfo() {
        // What lets `catch (Base&)` match a thrown `Derived`.
        let text = asm(
            "ti-derived",
            &format!(
                "{PUTS}struct Base {{ int a; }};\nstruct Derived : Base {{ int b; }};\nint main() {{\n  try {{ Derived d; d.a = 1; d.b = 2; throw d; }} catch (const Base& b) {{ puts(\"b\"); }}\n  return 0;\n}}\n"
            ),
        );
        assert!(text.contains("_ZTVN10__cxxabiv120__si_class_type_infoE+16"), "{text}");
        assert!(text.contains("_ZTI7Derived:"), "{text}");
        assert!(text.contains("  .quad _ZTI4Base"), "the base is not named: {text}");
    }

    #[test]
    fn a_standard_library_class_is_left_to_the_standard_library() {
        // DELIBERATELY NOT DEFINED. libstdc++ exports these, and a second
        // weak definition here would be preferred at link time, so a `catch`
        // would compare against an address the thrower never used and never
        // match. A silently wrong program, where a missing definition is a
        // loud link error.
        let text = asm(
            "ti-std",
            &format!(
                "{PUTS}namespace std {{ struct logic_error {{ int n; }}; }}\nint main() {{\n  try {{ std::logic_error e; e.n = 1; throw e; }} catch (std::logic_error x) {{ puts(\"e\"); }}\n  return 0;\n}}\n"
            ),
        );
        // The LABEL, not the substring: a `DW.ref._ZTISt11logic_error:`
        // cell holds it, and that cell is exactly what we do want.
        assert!(
            !text.lines().any(|l| l.trim() == "_ZTISt11logic_error:"),
            "we defined a standard typeinfo"
        );
        // And by the name the ABI gives it: `::std::` is written `St`,
        // so `N3std11logic_errorE` would be a symbol nothing defines.
        assert!(!text.contains("N3std"), "std was not abbreviated");
        // It is still NAMED, through the indirection cell, so the link
        // resolves it against the library.
        assert!(text.contains("DW.ref._ZTISt11logic_error"), "{text}");
    }

    // ----------------------------------------------------------- the handler

    /// The first instruction after the runtime hands the handler its object.
    fn after_begin_catch(text: &str) -> String {
        let mut lines = text.lines();
        while let Some(l) = lines.next() {
            if l.trim() == "call __cxa_begin_catch@PLT" {
                return lines
                    .next()
                    .expect("a handler that does nothing with its object")
                    .trim()
                    .to_string();
            }
        }
        panic!("no handler at all:\n{text}");
    }

    #[test]
    fn a_pointer_is_caught_by_value_and_not_by_address() {
        // THE SECOND DEFECT THIS EXISTS FOR. `__cxa_begin_catch` returns the
        // "adjusted pointer", which for an exception of POINTER type is the
        // thrown pointer itself rather than the address of a slot holding it.
        // Copying eight bytes from that address read the first word of the
        // string and used it as a pointer, and `throw "text"` segfaulted.
        let text = asm(
            "catch-ptr",
            &format!(
                "{PUTS}int main() {{\n  try {{ throw \"text\"; }} catch (const char* s) {{ puts(s); }}\n  return 0;\n}}\n"
            ),
        );
        let first = after_begin_catch(&text);
        assert!(
            first.starts_with("mov %rax, -"),
            "a pointer handler must store the value it was given, not read through it: {first}"
        );
    }

    #[test]
    fn a_class_caught_by_value_is_copied_out_of_the_runtimes_buffer() {
        let text = asm(
            "catch-value",
            &format!(
                "{PUTS}struct E {{ int code; }};\nint main() {{\n  try {{ E e; e.code = 1; throw e; }} catch (E x) {{ puts(\"e\"); }}\n  return 0;\n}}\n"
            ),
        );
        assert_eq!(after_begin_catch(&text), "mov (%rax), %ecx");
    }

    #[test]
    fn a_reference_handler_keeps_the_address_rather_than_a_copy() {
        let text = asm(
            "catch-ref",
            &format!(
                "{PUTS}struct R {{ int n; }};\nint main() {{\n  try {{ R r; r.n = 1; throw r; }} catch (const R& x) {{ puts(\"r\"); }}\n  return 0;\n}}\n"
            ),
        );
        assert!(after_begin_catch(&text).starts_with("mov %rax, -"), "{text}");
    }

    #[test]
    fn a_handler_opens_and_closes_the_catch() {
        // `__cxa_end_catch` is what releases the exception. Without the pair
        // the program leaks every exception it handles.
        let text = asm(
            "catch-pair",
            &format!(
                "{PUTS}int main() {{\n  try {{ throw 1; }} catch (int e) {{ puts(\"c\"); }}\n  return 0;\n}}\n"
            ),
        );
        assert!(text.contains("call __cxa_begin_catch@PLT"), "{text}");
        assert!(text.contains("call __cxa_end_catch@PLT"), "{text}");
    }

    #[test]
    fn an_unclaimed_exception_goes_back_to_the_unwinder() {
        let text = asm(
            "resume",
            &format!(
                "{PUTS}int main() {{\n  try {{ throw 1; }} catch (int e) {{ puts(\"c\"); }}\n  return 0;\n}}\n"
            ),
        );
        assert!(text.contains("call _Unwind_Resume@PLT"), "{text}");
    }

    // ------------------------------------------------------------- the throw

    #[test]
    fn a_throw_asks_the_runtime_for_the_exception_and_never_returns() {
        let text = asm(
            "throw-calls",
            "extern \"C\" void f() { throw 1; }\n",
        );
        assert!(text.contains("call __cxa_allocate_exception@PLT"), "{text}");
        assert!(text.contains("call __cxa_throw@PLT"), "{text}");
        // Through the GOT, because a built-in's typeinfo is in libstdc++ and
        // its address is not known until load time.
        assert!(text.contains("mov _ZTIi@GOTPCREL(%rip), %rsi"), "{text}");
    }

    #[test]
    fn a_bare_throw_inside_a_handler_is_a_rethrow() {
        let text = asm(
            "rethrow",
            &format!(
                "{PUTS}void f() {{\n  try {{ throw 1; }} catch (int e) {{ puts(\"i\"); throw; }}\n}}\n"
            ),
        );
        assert!(text.contains("call __cxa_rethrow@PLT"), "{text}");
    }

    #[test]
    fn a_thrown_string_literal_decays_to_a_pointer() {
        // Its type is `const char[5]`, and the typeinfo of an array type is
        // not something any library defines. Taking the type before the
        // decay asked the linker for `_ZTIA5_Kc`.
        let text = asm("throw-literal", "extern \"C\" void f() { throw \"text\"; }\n");
        assert!(text.contains("_ZTIPKc@GOTPCREL"), "{text}");
        assert!(!text.contains("_ZTIA5_"), "an array typeinfo: {text}");
    }

    // ------------------------------------------------- the holes, by name

    #[test]
    fn a_throw_past_a_destructor_is_refused_rather_than_skipped() {
        // Unwinding past a local object has to run its destructor, which
        // needs a cleanup landing pad this compiler does not emit. Compiling
        // it anyway would produce a program that throws correctly and skips
        // the destructor, and nothing would say so at any point.
        refused_because(
            "hole-dtor",
            &format!(
                "{PUTS}struct Guard {{ ~Guard() {{ puts(\"g\"); }} }};\nvoid f() {{ Guard g; throw 1; }}\n"
            ),
            "cleanup landing pads are not emitted yet",
        );
    }

    #[test]
    fn a_try_body_that_owns_a_destructor_is_refused_too() {
        // The same hole from the other side: an exception reaching this
        // handler from a function called in the body would leave the object
        // the body declared undestroyed.
        refused_because(
            "hole-try-dtor",
            &format!(
                "{PUTS}struct Guard {{ ~Guard() {{ puts(\"g\"); }} }};\nextern \"C\" void g();\nvoid f() {{\n  try {{ Guard a; g(); }} catch (int e) {{ puts(\"c\"); }}\n}}\n"
            ),
            "cleanup landing pads are not emitted yet",
        );
    }

    #[test]
    fn a_try_inside_a_try_is_refused() {
        // The call-site table has to be sorted and non-overlapping, so a
        // nested region means splitting the enclosing one. A region the
        // unwinder reads past is a handler that silently never runs.
        refused_because(
            "hole-nested",
            &format!(
                "{PUTS}void f() {{\n  try {{\n    try {{ throw 1; }} catch (int e) {{ puts(\"i\"); }}\n  }} catch (int e) {{ puts(\"o\"); }}\n}}\n"
            ),
            "inside another",
        );
    }

    #[test]
    fn a_try_inside_a_handler_is_allowed() {
        // The outer region ends before the handlers begin, so this one does
        // not overlap and needs no splitting.
        let text = asm(
            "nested-in-handler",
            &format!(
                "{PUTS}void f() {{\n  try {{ throw 1; }}\n  catch (int e) {{\n    try {{ throw 2; }} catch (int i) {{ puts(\"i\"); }}\n  }}\n}}\n"
            ),
        );
        assert!(text.contains(".gcc_except_table"), "{text}");
    }
}
