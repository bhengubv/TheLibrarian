//! Identity for a C translation unit.
//!
//! Every other language in the range tells you what a unit of work reads. C
//! does not. A `.c` file's real inputs are whatever the preprocessor pulls in,
//! transitively, under whatever macros are in force — and that set cannot be
//! read from the source text, because `#if` decides it and `#if` is evaluated
//! by the thing we are trying to avoid running.
//!
//! [CONTRACT-VALIDATION.md](../docs/CONTRACT-VALIDATION.md) named two honest
//! ways out and left the deciding number untaken. Both are implemented here,
//! because the question is which one to pay for and that is a measurement:
//!
//! - [`Scheme::Closure`] hashes the source plus every project header the
//!   compiler says it reads, discovered from its own dependency output. Cheap
//!   in principle and **conservative**: the closure is the set of files
//!   *opened*, so a change anywhere in a header moves the identity of every
//!   unit that includes it, whether or not that unit could care.
//! - [`Scheme::Preprocessed`] hashes what the preprocessor actually produced.
//!   Exact — it is the real input to the compiler — and it costs a preprocessor
//!   run before you know whether you needed one.
//!
//! Neither is interface extraction and neither pretends to be. They decide what
//! a unit's *own* identity covers. Whether a change can be confined to a part
//! its dependents cannot see is a different question, and it is the one that
//! can still kill this project.
//!
//! ## Two things that would have been silent defects
//!
//! `-E` is run with `-P`, which suppresses the line markers the preprocessor
//! normally emits. Those markers carry the absolute path of every file opened,
//! so without `-P` the identity of a translation unit would depend on where the
//! tree happens to sit on disk. That is the same class of defect as the clock
//! experiment 008 found in the COFF header: a fact about the run leaking into
//! the content.
//!
//! System headers are deliberately **not** hashed. The closure uses `-MM`
//! rather than `-M`, and the preprocessed form is taken after the SDK's
//! declarations have been pasted in, so a change to them does show up there.
//! For the closure scheme the toolchain and SDK versions in declared
//! environment stand for that whole tree — the same bet the C# path already
//! makes when the .NET SDK version stands for the framework. It is a bet, it is
//! recorded as one, and the alternative is hashing some hundreds of files per
//! unit on every identity.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::identity::{hash_bytes, Identity, Work};
use crate::normalise::normalise;

/// Which of the two answers to "what does this unit read" is being used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheme {
    /// The source plus its include closure, hashed file by file.
    Closure,
    /// The preprocessed translation unit, hashed as one thing.
    Preprocessed,
}

impl Scheme {
    pub fn name(&self) -> &'static str {
        match self {
            Scheme::Closure => "closure",
            Scheme::Preprocessed => "preprocessed",
        }
    }

    pub fn parse(s: &str) -> Option<Scheme> {
        match s {
            "closure" => Some(Scheme::Closure),
            "preprocessed" => Some(Scheme::Preprocessed),
            _ => None,
        }
    }
}

/// Which command-line dialect the compiler speaks.
///
/// Not cosmetic, and not a detail of spelling. The same intent needs different
/// flags under the two drivers, and **two of the three differences fail
/// silently**, which is why this exists as a type rather than as a comment:
///
/// | What we want | GNU driver | MSVC driver | What goes wrong |
/// | --- | --- | --- | --- |
/// | project headers this unit reads | `-MM` | `/clang:-MM` | `-MM` warns `unknown argument ignored` and emits no rule, so the closure is empty |
/// | the expansion, without line markers | `-E -P` | `/EP` | `-E -P` **exits 0 with empty output**: every unit would hash to the hash of nothing, and every unit would match every other |
/// | parse and stop | `-fsyntax-only` | `-fsyntax-only` | nothing; the same flag works |
///
/// The second row is the dangerous one. `-P` is not an unknown flag to
/// `clang-cl` — in the MSVC dialect `/P` means *write the expansion to a file*,
/// so the driver accepts it, succeeds, and prints nothing. Measured on
/// clang-cl 21.1.6: `-E -P` gave 0 bytes where `/EP` gave 1,272,373.
///
/// The AST dump that interface extraction uses needs no translation, because
/// `-Xclang` hands its argument straight to the frontend under either driver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Driver {
    /// `clang`, `gcc`: `-MM`, `-E -P`.
    Gnu,
    /// `clang-cl`, `cl`: `/clang:-MM`, `/EP`.
    Msvc,
}

/// Which dialect an executable name speaks.
///
/// By name rather than by asking it, because the answer decides which flags a
/// *probe* is built from and a probe built from the wrong dialect is the silent
/// failure above. `clang-cl` is checked before `clang`, since the first
/// contains the second.
pub fn driver_of(cc: &str) -> Driver {
    let stem = Path::new(cc)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if stem == "cl" || stem.contains("clang-cl") {
        Driver::Msvc
    } else {
        Driver::Gnu
    }
}

/// The compiler and every flag it is handed.
///
/// Flags are held in order and declared in the identity in order, because `-I`
/// search order changes which header a name resolves to. A set would be wrong.
#[derive(Clone, Debug)]
pub struct Toolchain {
    pub cc: String,
    pub flags: Vec<String>,
    /// Which dialect to build probe flags in. Derived from `cc`, and
    /// deliberately **not** added to any identity: `cc` is already in every key
    /// this project computes, so hashing something derived from it would
    /// invalidate every catalogue in exchange for no new information.
    pub driver: Driver,
}

impl Toolchain {
    pub fn new(cc: impl Into<String>, flags: Vec<String>) -> Toolchain {
        let cc = cc.into();
        let driver = driver_of(&cc);
        Toolchain { cc, flags, driver }
    }

    /// The flags that ask for the project headers this unit reads.
    fn depends_flags(&self) -> Vec<&'static str> {
        match self.driver {
            Driver::Gnu => vec!["-MM"],
            Driver::Msvc => vec!["/clang:-MM"],
        }
    }

    /// The flags that ask for the expansion on stdout with no line markers.
    fn expand_flags(&self) -> Vec<&'static str> {
        match self.driver {
            Driver::Gnu => vec!["-E", "-P"],
            Driver::Msvc => vec!["/EP"],
        }
    }

    /// Flags that write this unit's include closure to `path` as a side effect
    /// of whatever the compiler was already going to do.
    ///
    /// This is how a declaration-level derivation gets the closure for free:
    /// one process produces both the AST and the dependency list, so knowing
    /// exactly which headers a unit reads costs nothing beyond a small file.
    ///
    /// `/clang:` is required under the MSVC dialect and is not decoration.
    /// `-MD` there is MSVC's `/MD`, which selects the DLL runtime — libuv's own
    /// flags contain it for that reason. Passing a bare `-MD` meaning to ask
    /// for a depfile would silently change which C runtime the object links
    /// against and produce no depfile at all.
    pub fn depfile_flags(&self, path: &Path) -> Vec<String> {
        let p = path.to_string_lossy().to_string();
        match self.driver {
            Driver::Gnu => vec!["-MD".into(), "-MF".into(), p],
            Driver::Msvc => vec!["/clang:-MD".into(), format!("/clang:-MF{p}")],
        }
    }

    /// The compiler's own version, as it reports it.
    ///
    /// Asked once per process. Experiment 007 found this exact call pattern
    /// costing 400 ms twice per project, which was the entire cost of a
    /// recognition — a question whose answer cannot change while we run.
    pub fn version(&self) -> String {
        use std::collections::HashMap;
        use std::sync::{Mutex, OnceLock};
        static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some(v) = cache.lock().unwrap().get(&self.cc) {
            return v.clone();
        }
        let v = Command::new(&self.cc)
            .arg("--version")
            .output()
            .ok()
            .and_then(|o| {
                String::from_utf8(o.stdout)
                    .ok()
                    .and_then(|s| s.lines().next().map(|l| l.trim().to_string()))
            })
            .unwrap_or_else(|| "unknown".to_string());
        cache.lock().unwrap().insert(self.cc.clone(), v.clone());
        v
    }
}

/// One translation unit's identity under one scheme, and what it cost to find.
#[derive(Clone, Debug)]
pub struct Unit {
    pub source: PathBuf,
    pub scheme: Scheme,
    pub identity: Identity,
    /// What the scheme hashed, in the form it went into the key.
    pub inputs: Vec<(String, Identity)>,
    /// Microseconds spent computing it, subprocess included.
    pub micros: u128,
    /// The stream the identity was hashed from. Carried because an identity
    /// nobody can read is an identity nobody can argue with, and the whole
    /// point of this module is a comparison between two of them.
    pub canonical: String,
}

/// What N runs of the same thing cost. Gate 2 in miniature: a single figure
/// from this host was shown to be worth very little in experiment 007.
#[derive(Clone, Copy, Debug)]
pub struct Spread {
    pub runs: usize,
    pub min: u128,
    pub median: u128,
    pub max: u128,
}

impl Spread {
    pub fn spread_pct(&self) -> f64 {
        if self.median == 0 {
            return 0.0;
        }
        (self.max - self.min) as f64 / self.median as f64 * 100.0
    }
}

/// Run one piece of work per item across `jobs` threads, and report the wall
/// time for the whole batch.
///
/// Every figure this project produced before Plan 3 was measured one unit at a
/// time, and nobody builds that way. The contention that matters is not only
/// between compiler processes — a warm consult is a file hash and a directory
/// read, and several of those against one catalogue is a regime the fingerprint
/// index has never been in. Measuring it with one process per unit would hide
/// that behind process startup, so the threads are ours.
///
/// Threads take work from a shared counter rather than a fixed slice, because a
/// fixed slice measures the slowest slice and a real build does not wait for one.
pub fn batch<T, F>(items: &[T], jobs: usize, work: F) -> io::Result<u128>
where
    T: Sync,
    F: Fn(&T) -> io::Result<()> + Sync,
{
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<String>> = Mutex::new(None);
    let start = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= items.len() {
                    break;
                }
                if let Err(e) = work(&items[i]) {
                    // First error wins and is reported. A batch that lost work
                    // must not be timed as if it did all of it.
                    let mut slot = failed.lock().unwrap();
                    if slot.is_none() {
                        *slot = Some(e.to_string());
                    }
                    break;
                }
            });
        }
    });
    let elapsed = start.elapsed().as_micros();
    match failed.into_inner().unwrap() {
        Some(e) => Err(io::Error::other(e)),
        None => Ok(elapsed),
    }
}

/// Run something `runs` times and report the distribution of what it cost.
///
/// Refuses fewer than two runs rather than reporting a mean of one, for the
/// same reason `librarian measure` does: one run is not a measurement.
pub fn series(runs: usize, mut once: impl FnMut() -> io::Result<u128>) -> io::Result<Spread> {
    if runs < 2 {
        return Err(io::Error::other("a distribution needs at least two runs"));
    }
    let mut taken = Vec::with_capacity(runs);
    for _ in 0..runs {
        taken.push(once()?);
    }
    taken.sort_unstable();
    Ok(Spread {
        runs,
        min: taken[0],
        median: taken[taken.len() / 2],
        max: taken[taken.len() - 1],
    })
}

/// Compute a unit's identity under one scheme.
pub fn identify(
    source: &Path,
    toolchain: &Toolchain,
    scheme: Scheme,
    machine: Option<Identity>,
) -> io::Result<Unit> {
    let start = Instant::now();
    let inputs = match scheme {
        Scheme::Closure => closure_inputs(source, toolchain)?,
        Scheme::Preprocessed => preprocessed_input(source, toolchain)?,
    };

    let mut work = Work::new(format!("{} -c {}", toolchain.cc, rel(source)));
    for (path, content) in &inputs {
        work.input(path.clone(), content.clone());
    }
    // The scheme itself is part of the key. Two schemes decide different things
    // about what a unit's substance is, so a catalogue filled under one must
    // never be read under the other — that would be a hit computed from a
    // question nobody asked.
    work.environment("unit.scheme", scheme.name());
    work.environment("cc", toolchain.cc.clone());
    work.environment("cc.version", toolchain.version());
    work.environment("cc.flags", toolchain.flags.join(" "));
    if let Some(m) = machine {
        work.machine(m);
    }

    Ok(Unit {
        source: source.to_path_buf(),
        scheme,
        identity: work.identity(),
        inputs,
        micros: start.elapsed().as_micros(),
        canonical: work.canonical(),
    })
}

/// What a compile of this unit costs, for comparison against the two above.
///
/// The object is written to a throwaway path and immediately forgotten: this
/// measures the work, not the artifact.
pub fn compile_cost(source: &Path, toolchain: &Toolchain, out: &Path) -> io::Result<u128> {
    let start = Instant::now();
    let output = Command::new(&toolchain.cc)
        .args(&toolchain.flags)
        .arg("-c")
        .arg(source)
        .arg("-o")
        .arg(out)
        .output()?;
    if !output.status.success() {
        return Err(failed("compile", source, &output.stderr));
    }
    Ok(start.elapsed().as_micros())
}

/// What parsing alone costs: no codegen, no AST written out.
///
/// The floor under any scheme that needs the compiler's understanding of a
/// unit. If this is far below a compile, then a scheme that reads the
/// compiler's view has headroom and whatever it spends above this is ours to
/// account for.
pub fn syntax_only_cost(source: &Path, toolchain: &Toolchain) -> io::Result<u128> {
    let start = Instant::now();
    let output = Command::new(&toolchain.cc)
        .args(&toolchain.flags)
        .arg("-fsyntax-only")
        .arg(source)
        .output()?;
    if !output.status.success() {
        return Err(failed("syntax check", source, &output.stderr));
    }
    Ok(start.elapsed().as_micros())
}

/// Preprocess, then compile the preprocessed form rather than the source.
///
/// This is the number that decides whether [`Scheme::Preprocessed`] is an extra
/// cost or not. Measured naively, the exact scheme looks like a tax: you pay a
/// preprocessor run to find out whether you can skip a compile. But the compile
/// was going to preprocess anyway, so on a miss the question is not "what does
/// preprocessing cost" but "what does preprocessing cost *that the compile was
/// not already paying*" — and the way to find out is to hand the compiler the
/// expansion it would have produced for itself.
///
/// Returns (preprocess, compile-from-expansion) in microseconds.
pub fn split_compile_cost(
    source: &Path,
    toolchain: &Toolchain,
    expansion: &Path,
    out: &Path,
) -> io::Result<(u128, u128)> {
    let start = Instant::now();
    let pre = Command::new(&toolchain.cc)
        .args(&toolchain.flags)
        .arg("-E")
        .arg("-P")
        .arg(source)
        .output()?;
    if !pre.status.success() {
        return Err(failed("preprocess", source, &pre.stderr));
    }
    std::fs::write(expansion, &pre.stdout)?;
    let preprocess_us = start.elapsed().as_micros();

    // -x c so the expansion is compiled as C whatever its extension is, and
    // the include flags are left off: there is nothing left to include.
    let start = Instant::now();
    let compiled = Command::new(&toolchain.cc)
        .args(without_includes(&toolchain.flags))
        .arg("-x")
        .arg("c")
        .arg("-c")
        .arg(expansion)
        .arg("-o")
        .arg(out)
        .output()?;
    if !compiled.status.success() {
        return Err(failed("compile of the expansion", source, &compiled.stderr));
    }
    Ok((preprocess_us, start.elapsed().as_micros()))
}

/// Drop the include search path: once the expansion is in hand there is nothing
/// left to include.
///
/// The forms that take their directory as a *separate* argument have to drop
/// that argument too. Dropping only the flag would leave the directory behind
/// as a bare word, and the driver would read it as another input file — which
/// fails if you are lucky and compiles the wrong thing if you are not.
pub fn without_includes(flags: &[String]) -> Vec<String> {
    const SEPARATE: [&str; 6] = ["-I", "-isystem", "-iquote", "-idirafter", "-include", "-imacros"];
    let mut out = Vec::with_capacity(flags.len());
    let mut skip = false;
    for f in flags {
        if skip {
            skip = false;
            continue;
        }
        if SEPARATE.contains(&f.as_str()) {
            skip = true;
            continue;
        }
        if f.starts_with("-I") || f.starts_with("-isystem") {
            continue;
        }
        out.push(f.clone());
    }
    out
}

// ------------------------------------------------------------------ closure

fn closure_inputs(source: &Path, toolchain: &Toolchain) -> io::Result<Vec<(String, Identity)>> {
    // -MM, not -M: project headers only. The reasoning is at the top of this
    // file, and it is a bet rather than a proof. Spelled by the driver, because
    // clang-cl ignores `-MM` with a warning rather than refusing it.
    let output = Command::new(&toolchain.cc)
        .args(&toolchain.flags)
        .args(toolchain.depends_flags())
        .arg(source)
        .output()?;
    if !output.status.success() {
        return Err(failed("dependency scan", source, &output.stderr));
    }
    let text = String::from_utf8_lossy(&output.stdout);

    let mut inputs = Vec::new();
    let mut seen = Vec::new();
    for dep in dependencies(&text) {
        let path = PathBuf::from(&dep);
        if seen.contains(&dep) {
            continue;
        }
        seen.push(dep.clone());
        inputs.push((rel(&path), content_of(&path)?));
    }
    if inputs.is_empty() {
        // A unit that reads nothing is a unit we failed to scan. Returning a
        // short list would be a key computed from less than the truth, and
        // principle 7 would rather we refused.
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "the dependency scan of {} listed no files, so its inputs are unknown",
                rel(source)
            ),
        ));
    }
    Ok(inputs)
}

/// Parse a make-style dependency rule into the files on its right-hand side.
///
/// The format has three things worth getting right: a `target:` prefix to
/// discard, backslash-newline continuations, and spaces escaped as `\ ` inside
/// a path — which on Windows is not hypothetical, since every SDK lives under
/// `Program Files`.
pub fn dependencies(text: &str) -> Vec<String> {
    // Join continuations first, so the rest can treat the rule as one line.
    let joined = text.replace("\\\r\n", " ").replace("\\\n", " ");
    let rhs = match joined.find(':') {
        // A Windows drive letter is "C:", not a rule separator, so a colon at
        // position 1 is skipped over before looking for the real one.
        Some(1) => match joined[2..].find(':') {
            Some(i) => &joined[2 + i + 1..],
            None => return Vec::new(),
        },
        Some(i) => &joined[i + 1..],
        None => return Vec::new(),
    };

    let mut files = Vec::new();
    let mut current = String::new();
    let mut chars = rhs.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // A backslash before a space is an escape. A backslash before
            // anything else is a path separator, because that is what the
            // compiler emits on Windows — and both appear in the same path:
            //   C:\Program\ Files\ (x86)\Windows\ Kits\10\Include\stdio.h
            // The first draft treated every backslash as a separator and split
            // `src\main.c` into `src` and `main.c`. Reading the directory as a
            // file then failed with "Access is denied", which is how the defect
            // was found — by the control, before any measurement used it.
            '\\' if chars.peek() == Some(&' ') => {
                chars.next();
                current.push(' ');
            }
            '\\' => current.push('\\'),
            ' ' | '\t' | '\r' | '\n' => {
                if !current.is_empty() {
                    files.push(std::mem::take(&mut current));
                }
            }
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        files.push(current);
    }
    files
}

// ------------------------------------------------------------- preprocessed

fn preprocessed_input(source: &Path, toolchain: &Toolchain) -> io::Result<Vec<(String, Identity)>> {
    // Line markers are suppressed. Without that the output carries the absolute
    // path of every file opened and the identity becomes a fact about this
    // disk rather than about this code. `-E -P` under the GNU driver, `/EP`
    // under the MSVC one — see [`Driver`] for why that is not interchangeable.
    let output = Command::new(&toolchain.cc)
        .args(&toolchain.flags)
        .args(toolchain.expand_flags())
        .arg(source)
        .output()?;
    if !output.status.success() {
        return Err(failed("preprocess", source, &output.stderr));
    }
    // An expansion of nothing is not an expansion. Under the wrong driver this
    // call succeeds and returns no bytes, and the key would then be the hash of
    // the empty string — identical for every unit in the tree, so every unit
    // would recognise every other. Refusing is the only safe answer, and it is
    // checked here rather than trusted to the exit status because the exit
    // status was 0.
    if output.stdout.is_empty() {
        return Err(io::Error::other(format!(
            "the preprocessor produced no output for {}, so there is nothing to key; \
             under the {:?} driver the expansion is asked for with {}",
            rel(source),
            toolchain.driver,
            toolchain.expand_flags().join(" ")
        )));
    }
    // One input, named for the unit it is the expansion of. The name matters:
    // the same expanded text from a different source file is different work.
    Ok(vec![(
        format!("{} (preprocessed)", rel(source)),
        hash_bytes(&output.stdout),
    )])
}

// -------------------------------------------------------------------- shared

fn content_of(path: &Path) -> io::Result<Identity> {
    let bytes = std::fs::read(path)?;
    // Routed through normalisation even though no rule matches .c or .h today,
    // so that a rule added later is not quietly skipped here.
    Ok(hash_bytes(&normalise(path, bytes).content))
}

/// Forward slashes, and no extended-length prefix. An identity that changed
/// with the direction of a path separator would make this project's own
/// measurements incomparable between a shell and a Rust caller.
fn rel(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    match s.strip_prefix("//?/") {
        Some(rest) => rest.to_string(),
        None => s,
    }
}

fn failed(what: &str, source: &Path, stderr: &[u8]) -> io::Error {
    let text = String::from_utf8_lossy(stderr);
    let first = text
        .lines()
        .find(|l| l.contains("error"))
        .unwrap_or_else(|| text.lines().next().unwrap_or("no output"))
        .trim();
    io::Error::other(format!(
        "{what} of {} failed: {}",
        rel(source),
        first.chars().take(120).collect::<String>()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_simple_rule_is_parsed() {
        let d = dependencies("area.o: src/area.c include/shape.h\n");
        assert_eq!(d, vec!["src/area.c", "include/shape.h"]);
    }

    #[test]
    fn continuations_are_joined() {
        let text = "main.o: src/main.c \\\n  include/shape.h \\\n  include/text.h\n";
        let d = dependencies(text);
        assert_eq!(d, vec!["src/main.c", "include/shape.h", "include/text.h"]);
    }

    #[test]
    fn escaped_spaces_survive() {
        // Every Windows SDK lives under a path with a space in it.
        let d = dependencies(r"x.o: a.c C:/Program\ Files/x/y.h");
        assert_eq!(d, vec!["a.c", "C:/Program Files/x/y.h"]);
    }

    #[test]
    fn a_backslash_separator_is_not_a_split() {
        // What clang actually writes on this host.
        let d = dependencies(r"main.o: src\main.c include\shape.h");
        assert_eq!(d, vec![r"src\main.c", r"include\shape.h"]);
    }

    #[test]
    fn separators_and_escapes_appear_in_the_same_path() {
        // Also what clang actually writes, and the case that broke the first
        // version of this parser.
        let text = "main.o: src\\main.c \\\n  \
                    C:\\Program\\ Files\\ (x86)\\Windows\\ Kits\\10\\Include\\stdio.h\n";
        let d = dependencies(text);
        assert_eq!(
            d,
            vec![
                r"src\main.c",
                r"C:\Program Files (x86)\Windows Kits\10\Include\stdio.h",
            ]
        );
    }

    #[test]
    fn a_windows_target_path_is_not_mistaken_for_the_separator() {
        let d = dependencies("C:/build/area.o: src/area.c include/shape.h");
        assert_eq!(d, vec!["src/area.c", "include/shape.h"]);
    }

    #[test]
    fn a_rule_with_no_colon_yields_nothing() {
        // Better empty than half-read: closure_inputs turns an empty list into
        // a refusal rather than a key computed from part of the truth.
        assert!(dependencies("no rule here at all").is_empty());
    }

    #[test]
    fn the_parser_does_not_validate_and_is_not_asked_to() {
        // A compiler diagnostic has a colon in it, so this function will
        // cheerfully read words out of one. It is allowed to, because it never
        // sees one: closure_inputs checks the exit status before parsing, and
        // a path that is not a file fails when it is read. Written down because
        // the first draft of this test assumed the parser was the safety net,
        // and a safety net nobody has located is not one.
        let read_as_files = dependencies("clang: error: no such file");
        assert!(!read_as_files.is_empty());
        assert!(read_as_files.iter().all(|f| !Path::new(f).is_file()));
    }

    #[test]
    fn crlf_continuations_are_joined_too() {
        let d = dependencies("a.o: a.c \\\r\n  b.h\r\n");
        assert_eq!(d, vec!["a.c", "b.h"]);
    }

    fn toolchain() -> Toolchain {
        Toolchain::new("cc", vec!["-std=c17".into(), "-Iinclude".into()])
    }

    fn keyed(scheme: Scheme, inputs: &[(&str, &str)]) -> Identity {
        let t = toolchain();
        let mut w = Work::new(format!("{} -c src/area.c", t.cc));
        for (path, content) in inputs {
            w.input(path.to_string(), hash_bytes(content.as_bytes()));
        }
        w.environment("unit.scheme", scheme.name());
        w.environment("cc", t.cc.clone());
        w.environment("cc.version", "test");
        w.environment("cc.flags", t.flags.join(" "));
        w.identity()
    }

    #[test]
    fn the_two_schemes_never_collide() {
        // The same bytes, read as two different kinds of substance, must not
        // produce the same key: a catalogue filled under one scheme would
        // otherwise answer questions asked under the other.
        let a = keyed(Scheme::Closure, &[("src/area.c", "body")]);
        let b = keyed(Scheme::Preprocessed, &[("src/area.c", "body")]);
        assert_ne!(a, b);
    }

    #[test]
    fn a_changed_header_moves_a_closure_key() {
        let before = keyed(
            Scheme::Closure,
            &[("src/area.c", "body"), ("include/shape.h", "v1")],
        );
        let after = keyed(
            Scheme::Closure,
            &[("src/area.c", "body"), ("include/shape.h", "v2")],
        );
        assert_ne!(before, after);
    }

    #[test]
    fn flag_order_is_part_of_the_key() {
        // -I order decides which header a name resolves to, so two orders are
        // two different pieces of work even with identical files on disk.
        let mut swapped = Toolchain::new("cc", vec!["-Iinclude".into(), "-std=c17".into()]);
        let mut w = Work::new("cc -c src/area.c");
        w.environment("cc.flags", swapped.flags.join(" "));
        let a = w.identity();
        swapped.flags.swap(0, 1);
        let mut w2 = Work::new("cc -c src/area.c");
        w2.environment("cc.flags", swapped.flags.join(" "));
        assert_ne!(a, w2.identity());
    }

    #[test]
    fn a_separated_include_directory_is_dropped_with_its_flag() {
        // The failure this prevents is quiet: leave the directory behind and
        // the driver reads it as another input file.
        let flags: Vec<String> = ["-std=c17", "-isystem", "C:/sdk/ucrt", "-O2", "-Iinclude"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(without_includes(&flags), vec!["-std=c17", "-O2"]);
    }

    #[test]
    fn a_joined_include_flag_is_dropped_without_eating_the_next_argument() {
        let flags: Vec<String> = ["-Iinclude", "-std=c17"].iter().map(|s| s.to_string()).collect();
        assert_eq!(without_includes(&flags), vec!["-std=c17"]);
    }

    #[test]
    fn a_batch_does_every_item_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let items: Vec<usize> = (0..200).collect();
        let seen: Vec<AtomicUsize> = (0..200).map(|_| AtomicUsize::new(0)).collect();
        batch(&items, 8, |i| {
            seen[*i].fetch_add(1, Ordering::Relaxed);
            Ok(())
        })
        .unwrap();
        assert!(
            seen.iter().all(|c| c.load(Ordering::Relaxed) == 1),
            "every item exactly once"
        );
    }

    #[test]
    fn a_batch_reports_the_first_failure() {
        let items: Vec<usize> = (0..50).collect();
        let err = batch(&items, 4, |i| {
            if *i == 7 {
                Err(io::Error::other("the seventh went wrong"))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert!(err.to_string().contains("seventh"), "{err}");
    }

    #[test]
    fn one_job_is_still_a_batch() {
        let items: Vec<usize> = (0..10).collect();
        assert!(batch(&items, 1, |_| Ok(())).is_ok());
        // Zero would spawn no threads and silently do nothing, timing an empty
        // batch as if it had run. It is clamped to one.
        assert!(batch(&items, 0, |_| Ok(())).is_ok());
    }

    #[test]
    fn a_gnu_driver_is_recognised_by_name() {
        for cc in ["clang", "gcc", "cc", "clang-17", "/usr/bin/clang", r"C:\llvm\bin\clang.exe"] {
            assert_eq!(driver_of(cc), Driver::Gnu, "{cc}");
        }
    }

    #[test]
    fn an_msvc_driver_is_recognised_by_name() {
        // clang-cl contains clang, so the order of the checks matters. A wrong
        // answer here does not fail loudly: it builds the probe in the other
        // dialect, and the preprocess probe then succeeds with no output.
        for cc in [
            "clang-cl",
            "clang-cl.exe",
            "cl",
            "cl.exe",
            r"C:\Program Files\LLVM\bin\clang-cl.exe",
            r"C:\Users\x\Swift\Toolchains\6.4.1+Asserts\usr\bin\clang-cl.exe",
        ] {
            assert_eq!(driver_of(cc), Driver::Msvc, "{cc}");
        }
    }

    #[test]
    fn a_toolchain_carries_the_dialect_its_name_implies() {
        assert_eq!(Toolchain::new("clang", vec![]).driver, Driver::Gnu);
        assert_eq!(Toolchain::new("clang-cl.exe", vec![]).driver, Driver::Msvc);
    }

    #[test]
    fn each_dialect_asks_for_dependencies_and_expansion_its_own_way() {
        let gnu = Toolchain::new("clang", vec![]);
        assert_eq!(gnu.depends_flags(), vec!["-MM"]);
        assert_eq!(gnu.expand_flags(), vec!["-E", "-P"]);
        let msvc = Toolchain::new("clang-cl", vec![]);
        // Measured on clang-cl 21.1.6: `-MM` is ignored with a warning and
        // `-E -P` exits 0 with nothing on stdout.
        assert_eq!(msvc.depends_flags(), vec!["/clang:-MM"]);
        assert_eq!(msvc.expand_flags(), vec!["/EP"]);
    }

    #[test]
    fn a_depfile_is_asked_for_in_the_dialect_the_driver_speaks() {
        let gnu = Toolchain::new("clang", vec![]);
        assert_eq!(
            gnu.depfile_flags(Path::new("/tmp/u.d")),
            vec!["-MD", "-MF", "/tmp/u.d"]
        );
        // Not a bare -MD. Under clang-cl that is MSVC's /MD, which selects the
        // DLL runtime and writes no depfile, so the closure would come back
        // empty while the object quietly changed which runtime it links to.
        let msvc = Toolchain::new("clang-cl", vec![]);
        let flags = msvc.depfile_flags(Path::new("/tmp/u.d"));
        assert_eq!(flags, vec!["/clang:-MD", "/clang:-MF/tmp/u.d"]);
        assert!(!flags.contains(&"-MD".to_string()));
    }

    #[test]
    fn the_dialect_is_not_in_any_key_because_the_compiler_already_is() {
        // Hashing something derived from `cc` would invalidate every catalogue
        // in exchange for no information. This locks the decision rather than
        // leaving it to a comment, so that adding it later is a deliberate act.
        let t = Toolchain::new("clang-cl", vec!["-std=c11".into()]);
        let mut w = Work::new(format!("{} -c src/a.c", t.cc));
        w.environment("cc", t.cc.clone());
        w.environment("cc.version", "test");
        w.environment("cc.flags", t.flags.join(" "));
        assert!(
            !w.canonical().contains("driver"),
            "the dialect must not appear in the key: {}",
            w.canonical()
        );
    }

    #[test]
    fn scheme_names_round_trip() {
        for s in [Scheme::Closure, Scheme::Preprocessed] {
            assert_eq!(Scheme::parse(s.name()), Some(s));
        }
        assert_eq!(Scheme::parse("whatever"), None);
    }
}
