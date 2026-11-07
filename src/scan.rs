//! Point it at a tree. In any of the ten languages.
//!
//! This is the handle. Every other command in this binary needs a toolchain
//! declared after `--`, a cmake build directory, or a `.csproj`, and nine of
//! them need C. A stranger with a Kotlin project could not run this program at
//! all, which made a perfectly tested recognition engine worth exactly nothing
//! to them — a spanner split lengthwise turns no bolt.
//!
//! So: `librarian scan <dir>`. No toolchain, no build, nothing compiled. It
//! reads the tree, asks [`crate::surface`] what each file publishes, keys each
//! file on its own bytes plus the published surface of the in-project files it
//! imports, and writes down what it found. Run it again after an edit and it
//! says which files publish the same surface as before — which is the same
//! sentence the whole project is about, arrived at without a compiler:
//!
//! > these files changed, and their dependents do not need rebuilding.
//!
//! ## What it is honest about, in the output rather than in a footnote
//!
//! - **A refused file is rebuilt.** The scanner refuses any file holding a
//!   top-level shape it has not been shown, and the count is printed per
//!   language. A route that refuses most of a tree is not a route yet, and the
//!   number says so without anybody having to go and measure it.
//! - **An unresolved import is a hole in the propagation half.** If a file
//!   imports something in-project that this scanner could not find on disk, a
//!   change there will not reach it. Those files are counted in their own
//!   column and are **excluded** from any claim that their dependents are safe.
//! - **The file is not always the unit.** For C and Java it is. A Rust crate, a
//!   Go package, a C# assembly and a Swift module are all larger than a file,
//!   so a per-file figure for those is a figure about files and is labelled
//!   that way. See [`crate::surface::Language::file_is_the_unit`].
//! - **Nothing here is a cost measurement.** It reports what would not need
//!   rebuilding, never what that saved, because this command compiles nothing
//!   and so cannot know what a compile would have cost. The project has one
//!   kill criterion about exactly that, and borrowing a number from a different
//!   experiment to answer it would be the false PASS this repository has a rule
//!   against.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use crate::identity::{hash_bytes, Identity};
use crate::surface::{self, Language, Surface};

/// Directories a source tree keeps its outputs, dependencies and history in.
///
/// Scanning these is not merely slow: a vendored copy of another project would
/// be reported as this tree's own surface, and a build directory holds
/// generated sources whose "surface" changes every build.
const SKIP_DIRS: &[&str] = &[
    ".git", ".hg", ".svn", ".idea", ".vs", ".vscode", ".gradle", ".dart_tool",
    "node_modules", "target", "build", "out", "dist", "bin", "obj", "vendor",
    "third_party", "3rdparty", "__pycache__", ".venv", "venv", ".tox", ".mypy_cache",
    ".pytest_cache", "Pods", "DerivedData", ".cargo", ".next", ".nuxt", "coverage",
];

/// What one file in the tree came to.
struct Scanned {
    rel: String,
    language: Language,
    surface: Surface,
    /// In-project files this one imports, by relative path.
    cites: Vec<String>,
    /// Imports that named something this scanner could not find in the tree and
    /// could not confidently call external.
    unresolved: Vec<String>,
}

impl Scanned {
    /// Whether a claim about this file's dependents can be trusted.
    ///
    /// Both halves are needed. A refusal means we cannot describe what it
    /// publishes; an unresolved in-project import means a change could reach it
    /// without our noticing.
    fn sound(&self) -> bool {
        self.surface.keyable() && self.unresolved.is_empty()
    }

    /// The file's own identity: its bytes, its path, and what it cites.
    fn key(&self, published: &BTreeMap<String, Identity>) -> Identity {
        let mut w = crate::identity::Work::new("surface");
        w.input(&self.rel, self.surface.own.clone());
        for dep in &self.cites {
            if let Some(p) = published.get(dep) {
                w.cites(dep, p.clone());
            }
        }
        w.environment("language", self.language.name());
        w.environment("rules", self.language.rules());
        // Deliberately no machine Description. A published surface is a
        // property of the source text, so a key over it that moved with the
        // machine would miss on every file for no reason. The compile this
        // would eventually key does need one, and that is where it belongs.
        w.identity()
    }
}

/// The record of one scan, as text.
///
/// Text for the reason manifests are: this is read exactly when something has
/// been reported unchanged that should not have been.
const RECORD_SCHEME: &str = "librarian-scan-v1";

struct Record {
    published: BTreeMap<String, Identity>,
    keys: BTreeMap<String, Identity>,
}

impl Record {
    fn render(&self) -> String {
        let mut s = String::from(RECORD_SCHEME);
        s.push('\n');
        for (rel, id) in &self.published {
            s.push_str("published\t");
            s.push_str(rel);
            s.push('\t');
            s.push_str(id.full());
            s.push('\n');
        }
        for (rel, id) in &self.keys {
            s.push_str("key\t");
            s.push_str(rel);
            s.push('\t');
            s.push_str(id.full());
            s.push('\n');
        }
        s
    }

    fn parse(text: &str) -> Option<Record> {
        let mut lines = text.lines();
        if lines.next()? != RECORD_SCHEME {
            return None;
        }
        let mut published = BTreeMap::new();
        let mut keys = BTreeMap::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let (label, rest) = line.split_once('\t')?;
            let (rel, hex) = rest.split_once('\t')?;
            let id = Identity::from_hex(hex)?;
            match label {
                "published" => published.insert(rel.to_string(), id),
                "key" => keys.insert(rel.to_string(), id),
                // A label this reader does not know means a newer writer wrote
                // it. Refusing the whole record is a miss; guessing would make
                // the comparison wrong.
                _ => return None,
            };
        }
        Some(Record { published, keys })
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let mut root: Option<PathBuf> = None;
    let mut catalogue: Option<PathBuf> = None;
    let mut only: Option<Language> = None;
    let mut per_file = false;
    let mut show_refusals = 10usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--catalogue" => {
                catalogue = Some(PathBuf::from(
                    args.get(i + 1).ok_or("--catalogue needs a value")?,
                ));
                i += 2;
            }
            "--language" => {
                let want = args.get(i + 1).ok_or("--language needs a value")?;
                only = Some(
                    surface::ALL
                        .iter()
                        .copied()
                        .find(|l| l.name() == want.to_ascii_lowercase())
                        .ok_or_else(|| {
                            format!(
                                "unknown language {want:?}. The range is: {}",
                                surface::ALL
                                    .iter()
                                    .map(|l| l.name())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        })?,
                );
                i += 2;
            }
            "--per-file" => {
                per_file = true;
                i += 1;
            }
            "--refusals" => {
                show_refusals = args
                    .get(i + 1)
                    .ok_or("--refusals needs a number")?
                    .parse()
                    .map_err(|_| "--refusals needs a number")?;
                i += 2;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown argument: {other}"))
            }
            other => {
                if root.is_some() {
                    return Err("scan takes one directory".to_string());
                }
                root = Some(PathBuf::from(other));
                i += 1;
            }
        }
    }
    let root = root.ok_or("scan needs a directory")?;
    let root = root
        .canonicalize()
        .map_err(|e| format!("cannot read {}: {e}", root.display()))?;

    let files = walk(&root).map_err(|e| format!("cannot walk {}: {e}", root.display()))?;
    let files: Vec<(PathBuf, Language)> = files
        .into_iter()
        .filter(|(_, l)| only.is_none_or(|want| *l == want))
        .collect();
    if files.is_empty() {
        println!("scan     {}", root.display());
        println!("nothing in the range found. Ten languages: {}",
            surface::ALL.iter().map(|l| l.name()).collect::<Vec<_>>().join(", "));
        return Ok(());
    }

    // Read every file first, so imports can be resolved against the whole tree
    // rather than against whatever has been seen so far.
    let mut scanned: Vec<Scanned> = Vec::with_capacity(files.len());
    let mut unreadable: Vec<(String, String)> = Vec::new();
    for (path, language) in &files {
        let rel = relative(&root, path);
        match surface::read(path) {
            Ok(s) => scanned.push(Scanned {
                rel,
                language: *language,
                surface: s,
                cites: Vec::new(),
                unresolved: Vec::new(),
            }),
            Err(e) => unreadable.push((rel, e.to_string())),
        }
    }

    let index = Index::of(&scanned);
    for s in &mut scanned {
        let (cites, unresolved) = index.resolve(s);
        s.cites = cites;
        s.unresolved = unresolved;
    }

    // Published surfaces first: a key cites them, so they all have to exist
    // before any key is computed. One pass, no ordering question, because a
    // published surface depends on the file alone.
    let published: BTreeMap<String, Identity> = scanned
        .iter()
        .map(|s| (s.rel.clone(), s.surface.published()))
        .collect();
    let keys: BTreeMap<String, Identity> = scanned
        .iter()
        .map(|s| (s.rel.clone(), s.key(&published)))
        .collect();

    let catalogue = catalogue.unwrap_or_else(crate::build::default_catalogue);
    let record_path = record_path(&catalogue, &root, only);
    let before = std::fs::read_to_string(&record_path)
        .ok()
        .and_then(|t| Record::parse(&t));

    report(
        &root,
        &scanned,
        &unreadable,
        &published,
        &keys,
        before.as_ref(),
        per_file,
        show_refusals,
    );

    let record = Record {
        published: published.clone(),
        keys: keys.clone(),
    };
    if let Some(parent) = record_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(&record_path, record.render()) {
        Ok(()) => println!("\nrecorded {}", record_path.display()),
        // Principle 8: not being able to write the record costs the comparison
        // next time and nothing else. It is not a reason to fail a scan.
        Err(e) => println!("\nnot recorded: {e}"),
    }
    Ok(())
}

/// `librarian surface <file>...` — one file, every row, for when a refusal or a
/// recognition needs explaining.
pub fn surface_cmd(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err("surface needs at least one file".to_string());
    }
    for arg in args {
        let path = Path::new(arg);
        let s = surface::read(path).map_err(|e| e.to_string())?;
        println!("file     {}", path.display());
        println!("language {} (unit of compilation: {})", s.language.name(), s.language.unit());
        if !s.language.file_is_the_unit() {
            println!(
                "         the unit here is larger than a file, so this is a \
                 file's surface and not the unit's"
            );
        }
        println!("rules    {}", s.language.rules());
        println!("own      {}  the file's own bytes", s.own.short());
        println!("surface  {}  what dependents can see", s.published().short());
        println!("lines    {}", s.lines);
        if !s.imports.is_empty() {
            println!("\nimports");
            for imp in &s.imports {
                println!("  {imp}");
            }
        }
        println!("\n{:<10} {:<28} {:<14} {}", "published", "name", "digest", "kind");
        for row in &s.rows {
            println!(
                "{:<10} {:<28} {:<14} {}",
                if row.published { "yes" } else { "no" },
                clip(&row.name, 28),
                row.digest.short(),
                row.kind
            );
        }
        if s.rows.is_empty() {
            println!("  (none)");
        }
        if s.refusals.is_empty() {
            println!("\nkeyable  yes");
        } else {
            println!("\nkeyable  NO - this file is rebuilt every time");
            for r in &s.refusals {
                println!("  line {:<6} {}\n    {}", r.line, r.why, r.text);
            }
        }
        println!();
    }
    Ok(())
}

/// `librarian languages` — how far each of the ten has actually got.
///
/// The one number at the bottom is the point of it. "Ten languages have a
/// route" and "ten languages are done" are different sentences, and a count of
/// rungs is the difference, stated in a way nobody has to take on trust.
pub fn languages_cmd(_args: &[String]) -> Result<(), String> {
    println!("librarian languages - how far each route has got\n");
    println!(
        "{:<9} {:<9} {:>8}  {:<16} {}",
        "language", "1234567", "reached", "unit", "evidence"
    );

    let mut rows: Vec<(Language, surface::Ladder)> =
        surface::ALL.iter().map(|l| (*l, l.ladder())).collect();
    // Furthest first, so the state of the project reads off the top of the
    // table rather than having to be assembled from it.
    rows.sort_by(|a, b| b.1.reached().cmp(&a.1.reached()).then(a.0.name().cmp(b.0.name())));

    let mut reached = 0usize;
    for (l, ladder) in &rows {
        reached += ladder.reached();
        println!(
            "{:<9} {:<9} {:>3} of 7  {:<16} {}",
            l.name(),
            ladder.marks(),
            ladder.reached(),
            l.unit(),
            ladder.real_code.unwrap_or("-")
        );
    }
    let total = surface::ALL.len() * surface::RUNGS.len();
    println!(
        "\n{reached} of {total} rungs. The outline is complete; the polish is not."
    );

    println!("\nthe rungs, in the order they have to be climbed");
    for (n, rung) in surface::RUNGS.iter().enumerate() {
        println!("  {}  {rung}", n + 1);
    }

    println!("\nwhat each one is missing");
    for (l, ladder) in &rows {
        println!("  {:<9} {}", l.name(), wrap(ladder.missing, 66, 12));
    }

    println!(
        "\nRung 3 is measured by `scan` on a real tree and moves when the tree does.\n\
         Rungs 5 to 7 name the experiment that established them. Nothing here is a\n\
         judgement about how finished something feels."
    );
    Ok(())
}

/// Wrap a sentence to `width`, indenting continuations by `indent`.
fn wrap(s: &str, width: usize, indent: usize) -> String {
    let mut out = String::new();
    let mut col = 0usize;
    for word in s.split_whitespace() {
        if col > 0 && col + 1 + word.len() > width {
            out.push('\n');
            out.push_str(&" ".repeat(indent));
            col = 0;
        } else if col > 0 {
            out.push(' ');
            col += 1;
        }
        out.push_str(word);
        col += word.len();
    }
    out
}

/// An index of the tree, for turning an import into a file.
struct Index {
    /// Every relative path, by a normalised suffix of itself without the
    /// extension. `src/net/http.go` is reachable as `src/net/http`,
    /// `net/http` and `http`.
    by_suffix: BTreeMap<String, Vec<String>>,
    /// Every directory, by a suffix of itself, to the files in it. A Go
    /// package and a Java package are directories, not files.
    by_dir: BTreeMap<String, Vec<String>>,
}

impl Index {
    fn of(scanned: &[Scanned]) -> Index {
        let mut by_suffix: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut by_dir: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for s in scanned {
            let stem = s
                .rel
                .rsplit_once('.')
                .map(|(a, _)| a.to_string())
                .unwrap_or_else(|| s.rel.clone());
            // Every suffix of the stem AND of the full path, because which
            // of the two an import names depends on the language. A C include
            // names `uv-common.h` with its extension; a Java import names
            // `com.example.Thing` without one. Indexing only the stem made
            // `#include "uv-common.h"` match both `uv-common.c` and
            // `uv-common.h`, and 104 of libuv's 372 files were reported as
            // having an unresolved import on nothing but that.
            for spelling in [stem.as_str(), s.rel.as_str()] {
                let parts: Vec<&str> = spelling.split('/').collect();
                for start in 0..parts.len() {
                    let suffix = parts[start..].join("/").to_ascii_lowercase();
                    let at = by_suffix.entry(suffix).or_default();
                    if !at.contains(&s.rel) {
                        at.push(s.rel.clone());
                    }
                }
            }
            // A Java or Kotlin file is named by its class, a C header by its
            // path; both are already covered. A Python package is its
            // directory, reachable through its `__init__`.
            if stem.ends_with("/__init__") {
                let pkg = stem.trim_end_matches("/__init__").to_ascii_lowercase();
                by_suffix.entry(pkg).or_default().push(s.rel.clone());
            }
            // And the directory, because in Go the unit of import is a
            // PACKAGE, which is a directory of files and not a file. An
            // index that only knew files could not resolve a single
            // in-project Go import, and would then have called every one of
            // them somebody else's library — which is the quiet direction:
            // a change in your own package reaching nothing.
            if let Some((dir, _)) = s.rel.rsplit_once('/') {
                let parts: Vec<&str> = dir.split('/').collect();
                for start in 0..parts.len() {
                    let suffix = parts[start..].join("/").to_ascii_lowercase();
                    if suffix.is_empty() {
                        continue;
                    }
                    let at = by_dir.entry(suffix).or_default();
                    if !at.contains(&s.rel) {
                        at.push(s.rel.clone());
                    }
                }
            }
        }
        Index { by_suffix, by_dir }
    }

    /// What one import name points at, trying the most specific reading first.
    ///
    /// An import is matched against suffixes of itself, longest first, so
    /// `github.com/bhengubv/aether/transport` finds the directory `transport`
    /// after the module prefix fails. A file match of more than one is an
    /// ambiguity and refuses to guess; a directory match of more than one is a
    /// package, which is several files by definition.
    fn lookup(&self, name: &str) -> Hit {
        let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
        for start in 0..parts.len() {
            let probe = parts[start..].join("/").to_ascii_lowercase();
            if let Some(hits) = self.by_suffix.get(&probe) {
                return if hits.len() == 1 {
                    Hit::Files(hits.clone())
                } else {
                    Hit::Ambiguous(hits.clone())
                };
            }
            if let Some(hits) = self.by_dir.get(&probe) {
                return Hit::Files(hits.clone());
            }
        }
        Hit::Missing
    }

    /// Turn one file's import lines into in-project paths.
    ///
    /// Conservative in the direction that costs rebuilds: an import naming
    /// something not in the tree is only called external when it looks
    /// external — an angle-bracketed C include, a dotted name with no match.
    /// Anything that looks in-project and was not found is **unresolved**, and
    /// an unresolved import disqualifies every claim about that file.
    fn resolve(&self, s: &Scanned) -> (Vec<String>, Vec<String>) {
        let mut cites = BTreeSet::new();
        let mut unresolved = Vec::new();
        for line in &s.surface.imports {
            let Some(target) = import_target(line, s.language) else {
                continue;
            };
            // What "definitely in-project" means is the language's business,
            // not a quote mark's. In C, `#include "x.h"` says local by the
            // language's own rules. In Go, `import "fmt"` is quoted and is the
            // standard library, so treating a quote as local would have marked
            // every Go dependency unresolved and disqualified every file.
            // Go's own rule, the one the go command itself uses: an import
            // path whose first element holds no dot is reserved for the
            // standard library. Without it, `import "sync"` was matched
            // against two files in the tree that happen to be called sync.go
            // and reported as an ambiguity — 57 of aether-protocol's 230 files
            // disqualified by the standard library.
            if s.language == Language::Go
                && !target.relative
                && !target
                    .name
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .contains('.')
            {
                continue;
            }
            let looks_local = target.relative
                || (target.quoted && matches!(s.language, Language::C | Language::Cpp));
            match self.lookup(&target.name) {
                Hit::Files(hits) => {
                    for h in hits {
                        if h != s.rel {
                            cites.insert(h);
                        }
                    }
                }
                Hit::Ambiguous(hits) => {
                    // Two files answer the same name. Citing one would be a
                    // guess, and citing both would key this file on something
                    // it does not read.
                    //
                    // This is the biggest remaining hole and it is not a bug:
                    // `#include "internal.h"` matches src/unix/internal.h and
                    // src/win/internal.h, and which one a unit gets is decided
                    // by the include path the BUILD passes, not by the source.
                    // Only the build knows what a unit reads.
                    let mut named: Vec<String> = hits;
                    named.sort();
                    unresolved.push(format!(
                        "{} matches {} files in the tree: {}",
                        target.name,
                        named.len(),
                        named.join(", ")
                    ));
                }
                Hit::Missing if looks_local => unresolved.push(format!(
                    "{} looks in-project and is not in the tree",
                    target.name
                )),
                Hit::Missing => {}
            }
        }
        (cites.into_iter().collect(), unresolved)
    }
}

/// What an import name was found to be.
enum Hit {
    /// One file, or every file of a package.
    Files(Vec<String>),
    /// Several files answer the same name and nothing in the source says which.
    Ambiguous(Vec<String>),
    Missing,
}

struct Target {
    name: String,
    quoted: bool,
    relative: bool,
}

/// What one import line names, normalised to a path-ish string.
fn import_target(line: &str, language: Language) -> Option<Target> {
    let line = line.trim().trim_end_matches(';');
    // Angle brackets are the toolchain's own headers, by definition.
    if let Some(rest) = line.strip_prefix("#include") {
        let rest = rest.trim();
        if rest.starts_with('<') {
            return None;
        }
        let name = rest.trim_matches('"').trim();
        // Keep the extension. In C it is part of the name: `uv-common.h` and
        // `uv-common.c` are two different files and the include names one.
        return Some(Target {
            name: name.replace('\\', "/").trim_start_matches("./").to_string(),
            quoted: true,
            relative: name.starts_with('.'),
        });
    }
    // A quoted module path: JavaScript, TypeScript, ArkTS, Swift's @_exported.
    if let Some(open) = line.find(['"', '\'']) {
        let quote = line.as_bytes()[open] as char;
        let rest = &line[open + 1..];
        if let Some(close) = rest.find(quote) {
            let name = &rest[..close];
            if !name.is_empty() {
                return Some(Target {
                    name: strip_ext(name.trim_start_matches("./").trim_start_matches('/')),
                    quoted: true,
                    relative: name.starts_with('.'),
                });
            }
        }
    }
    // A bare dotted or path-ish name: Java, Kotlin, Python, Rust, Go, C#.
    let mut words = line.split_whitespace();
    let keyword = words.next()?;
    let first = words.next()?;
    let name = match (language, keyword) {
        // `from pathlib import Path` names pathlib.
        (Language::Python, "from") => first,
        (Language::Python, "import") => first,
        // `package` states where a file lives rather than what it reads, and
        // citing your own package would make every file in it cite itself.
        (_, "package") => return None,
        _ => first,
    };
    let name = name
        .trim_end_matches(';')
        .trim_end_matches("::*")
        .trim_end_matches(".*")
        .trim_end_matches('*')
        .trim_end_matches('.');
    if name.is_empty() || name == "static" {
        return None;
    }
    let dotted = name.replace("::", "/").replace('.', "/");

    // `use crate::identity::{hash_bytes, Identity};` names one module and
    // several items in it. Everything from the brace onwards is what was
    // imported, not where from, and keeping it meant no Rust import resolved
    // to anything at all.
    let dotted = dotted
        .split('{')
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();
    if dotted.is_empty() {
        return None;
    }

    // `crate`, `self` and `super` say in the language's own words that this is
    // in-project. If one of those does not resolve, it is a hole in the
    // citations rather than somebody else's library, and it has to be counted
    // as one.
    let in_project = ["crate", "self", "super"]
        .iter()
        .any(|p| dotted == *p || dotted.starts_with(&format!("{p}/")));
    let trimmed = ["crate/", "self/", "super/"]
        .iter()
        .find_map(|p| dotted.strip_prefix(p))
        .map(|r| r.to_string())
        .unwrap_or(dotted);

    Some(Target {
        name: trimmed,
        quoted: false,
        relative: in_project,
    })
}

fn strip_ext(name: &str) -> String {
    let name = name.replace('\\', "/");
    match name.rsplit_once('.') {
        // Only strip something that looks like a source extension, so a dotted
        // module name does not lose its last component.
        Some((head, ext)) if ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()) => {
            if Language::of_path(Path::new(&name)).is_some() {
                head.to_string()
            } else {
                name.clone()
            }
        }
        _ => name.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
fn report(
    root: &Path,
    scanned: &[Scanned],
    unreadable: &[(String, String)],
    published: &BTreeMap<String, Identity>,
    keys: &BTreeMap<String, Identity>,
    before: Option<&Record>,
    per_file: bool,
    show_refusals: usize,
) {
    println!("scan     {}", root.display());
    println!("files    {} in the range", scanned.len());
    println!();

    let mut per_language: BTreeMap<&str, [usize; 7]> = BTreeMap::new();
    for s in scanned {
        let e = per_language.entry(s.language.name()).or_default();
        e[0] += 1;
        if s.surface.keyable() {
            e[1] += 1;
        } else {
            e[2] += 1;
        }
        if !s.unresolved.is_empty() {
            e[3] += 1;
        }
        e[4] += s.surface.rows.iter().filter(|r| r.published).count();
        e[5] += s.surface.folded_lines;
        e[6] += s.surface.lines;
    }

    // `folded` is the column that says how far along a language's route is.
    // A line in the remainder is a line this scanner could not name, so it
    // moves the whole file's surface whenever it changes. Sound, and worth
    // little: a language at 90% folded is a language that will report almost
    // every edit as public.
    println!(
        "{:<10} {:>6} {:>7} {:>8} {:>11} {:>10} {:>8}",
        "language", "files", "keyed", "refused", "unresolved", "published", "folded"
    );
    let mut totals = [0usize; 7];
    for (name, counts) in &per_language {
        println!(
            "{:<10} {:>6} {:>7} {:>8} {:>11} {:>10} {:>7.1}%",
            name,
            counts[0],
            counts[1],
            counts[2],
            counts[3],
            counts[4],
            percent(counts[5], counts[6])
        );
        for (t, c) in totals.iter_mut().zip(counts.iter()) {
            *t += c;
        }
    }
    println!(
        "{:<10} {:>6} {:>7} {:>8} {:>11} {:>10} {:>7.1}%",
        "total",
        totals[0],
        totals[1],
        totals[2],
        totals[3],
        totals[4],
        percent(totals[5], totals[6])
    );

    let sound = scanned.iter().filter(|s| s.sound()).count();
    println!(
        "\n{sound} of {} files can be described soundly: keyed, with every \
         in-project import found.",
        scanned.len()
    );
    let partial = scanned.len() - sound;
    if partial > 0 {
        println!(
            "The other {partial} are rebuilt whatever happens, which is the \
             conservative answer and not a result."
        );
    }

    // The comparison. The only thing here that is a statement about work.
    match before {
        None => {
            println!(
                "\nNo earlier scan of this tree, so nothing to compare. Run it \
                 again after an edit and this is where the answer appears."
            );
        }
        Some(prev) => {
            let mut same_surface = 0usize;
            let mut moved_surface = 0usize;
            let mut same_key = 0usize;
            let mut new = 0usize;
            for s in scanned {
                let Some(was) = prev.published.get(&s.rel) else {
                    new += 1;
                    continue;
                };
                let now = &published[&s.rel];
                if was == now {
                    same_surface += 1;
                } else {
                    moved_surface += 1;
                }
                if prev.keys.get(&s.rel) == keys.get(&s.rel) {
                    same_key += 1;
                }
            }
            let gone: Vec<&String> = prev
                .published
                .keys()
                .filter(|k| !published.contains_key(*k))
                .collect();

            println!("\nagainst the last scan of this tree");
            println!("  same key          {same_key:>6}  nothing this file reads has moved");
            println!("  same surface      {same_surface:>6}  dependents of these need no rebuild");
            println!("  moved surface     {moved_surface:>6}  these reach their dependents");
            println!("  new               {new:>6}");
            println!("  gone              {:>6}", gone.len());

            let unsound_moved = scanned
                .iter()
                .filter(|s| !s.sound())
                .filter(|s| prev.published.get(&s.rel).is_some())
                .count();
            if unsound_moved > 0 {
                println!(
                    "  of which {unsound_moved} cannot be trusted either way, and are \
                     counted above only for arithmetic"
                );
            }
        }
    }

    if show_refusals > 0 {
        let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
        for s in scanned {
            for r in &s.surface.refusals {
                *reasons.entry(r.why.as_str()).or_default() += 1;
            }
        }
        if !reasons.is_empty() {
            let mut rows: Vec<(&&str, &usize)> = reasons.iter().collect();
            rows.sort_by(|a, b| b.1.cmp(a.1));
            println!("\nwhy files were refused, commonest first");
            for (why, count) in rows.into_iter().take(show_refusals) {
                println!("  {count:>6}  {why}");
            }
            // One example, because a count cannot be acted on and a line can.
            if let Some((rel, r)) = scanned
                .iter()
                .find_map(|s| s.surface.refusals.first().map(|r| (&s.rel, r)))
            {
                println!("\nthe first one, to look at");
                println!("  {rel}:{}", r.line);
                println!("  {}", r.text);
            }
        }
    }

    if !unreadable.is_empty() {
        println!("\n{} files could not be read at all", unreadable.len());
        for (rel, why) in unreadable.iter().take(5) {
            println!("  {rel}: {why}");
        }
    }

    if per_file {
        println!("\n{:<58} {:<8} {:<14} {:<14} {}", "file", "lang", "own", "surface", "state");
        for s in scanned {
            println!(
                "{:<58} {:<8} {:<14} {:<14} {}",
                clip(&s.rel, 58),
                s.language.name(),
                s.surface.own.short(),
                published[&s.rel].short(),
                if !s.surface.keyable() {
                    "refused"
                } else if !s.unresolved.is_empty() {
                    "partial"
                } else {
                    "keyed"
                }
            );
            // The reason, under the file. A count of partial files cannot be
            // acted on; the import that did not resolve can.
            for u in &s.unresolved {
                println!("{:>58}   unresolved: {u}", "");
            }
            if let Some(r) = s.surface.refusals.first() {
                println!("{:>58}   line {}: {}", "", r.line, r.why);
            }
        }
    }
}

fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        return 0.0;
    }
    part as f64 * 100.0 / whole as f64
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let tail: String = s.chars().skip(s.chars().count() - (n - 3)).collect();
    format!("...{tail}")
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// One record per tree, named by the tree's path.
///
/// The path and not its contents: the question this answers is "what did this
/// directory look like last time", so the address has to stay put while the
/// contents move.
fn record_path(catalogue: &Path, root: &Path, only: Option<Language>) -> PathBuf {
    // The language filter is part of the address. A `--language rust` scan
    // that overwrote the whole tree's record would make the next full scan
    // report every other language as new, and that is a wrong comparison
    // rather than a missing one.
    let mut name = root.to_string_lossy().to_lowercase();
    if let Some(l) = only {
        name.push('\u{1f}');
        name.push_str(l.name());
    }
    let id = hash_bytes(name.as_bytes());
    catalogue.join("scans").join(format!("{}.scan", &id.full()[..16]))
}

fn walk(root: &Path) -> io::Result<Vec<(PathBuf, Language)>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            // An unreadable directory is skipped rather than fatal: a tree with
            // one locked folder in it is still worth scanning.
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_symlink() {
                // A symlink out of the tree would put another project's files
                // into this tree's surface, and one back into it would loop.
                continue;
            }
            if kind.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if let Some(l) = Language::of_path(&path) {
                out.push((path, l));
            }
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let p = std::env::temp_dir().join(format!("librarian-scan-{name}"));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Tree(p)
        }
        fn file(&self, rel: &str, body: &str) {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scan(root: &Path) -> Vec<Scanned> {
        let files = walk(root).unwrap();
        let mut scanned: Vec<Scanned> = files
            .iter()
            .map(|(p, l)| Scanned {
                rel: relative(root, p),
                language: *l,
                surface: surface::read(p).unwrap(),
                cites: Vec::new(),
                unresolved: Vec::new(),
            })
            .collect();
        let index = Index::of(&scanned);
        for s in &mut scanned {
            let (c, u) = index.resolve(s);
            s.cites = c;
            s.unresolved = u;
        }
        scanned
    }

    #[test]
    fn output_directories_are_not_part_of_a_tree() {
        let t = Tree::new("skips");
        t.file("src/lib.rs", "pub fn a() {}\n");
        t.file("target/debug/build.rs", "pub fn generated() {}\n");
        t.file("node_modules/dep/index.ts", "export const x = 1;\n");
        let found = walk(&t.0).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn an_import_resolves_to_a_file_in_the_tree() {
        let t = Tree::new("resolve");
        t.file("app/main.py", "from app.util import helper\n\ndef go():\n    return helper()\n");
        t.file("app/util.py", "def helper():\n    return 1\n");
        let scanned = scan(&t.0);
        let main = scanned.iter().find(|s| s.rel.ends_with("main.py")).unwrap();
        assert_eq!(main.cites, vec!["app/util.py".to_string()], "{:?}", main.unresolved);
        assert!(main.unresolved.is_empty());
    }

    #[test]
    fn a_library_nobody_shipped_with_the_tree_is_external_not_unresolved() {
        let t = Tree::new("external");
        t.file("app/main.py", "import os\nimport numpy\n\ndef go():\n    return os\n");
        let scanned = scan(&t.0);
        let main = &scanned[0];
        assert!(main.cites.is_empty());
        assert!(
            main.unresolved.is_empty(),
            "a dotted name with no match in the tree is someone else's library: {:?}",
            main.unresolved
        );
    }

    #[test]
    fn a_relative_include_that_is_not_there_is_unresolved_not_external() {
        // The dangerous direction. A file that reads something in-project we
        // could not find is a file a change can reach without our noticing, so
        // it must be excluded from every claim rather than quietly called
        // external.
        let t = Tree::new("missing-local");
        t.file("src/a.c", "#include \"gone.h\"\nint go(void) { return 0; }\n");
        let scanned = scan(&t.0);
        assert_eq!(scanned[0].unresolved.len(), 1, "{:?}", scanned[0].unresolved);
        assert!(!scanned[0].sound(), "a file with a hole in its citations is not sound");
    }

    #[test]
    fn an_ambiguous_name_is_unresolved_rather_than_a_guess() {
        let t = Tree::new("ambiguous");
        t.file("one/util.py", "def helper():\n    return 1\n");
        t.file("two/util.py", "def helper():\n    return 2\n");
        t.file("app.py", "import util\n\ndef go():\n    return util\n");
        let scanned = scan(&t.0);
        let app = scanned.iter().find(|s| s.rel == "app.py").unwrap();
        assert!(app.cites.is_empty(), "citing one of two would be a guess");
        assert_eq!(app.unresolved.len(), 1, "{:?}", app.unresolved);
    }

    #[test]
    fn a_dependencys_private_edit_leaves_its_dependent_keyed_the_same() {
        // The whole claim, in one test, with no compiler anywhere in it.
        let t = Tree::new("propagate");
        t.file("app/util.py", "def helper():\n    return 1\n\ndef _inner():\n    return 2\n");
        t.file("app/main.py", "from app.util import helper\n\ndef go():\n    return helper()\n");

        let first = scan(&t.0);
        let pub_first: BTreeMap<String, Identity> =
            first.iter().map(|s| (s.rel.clone(), s.surface.published())).collect();
        let key_first = first
            .iter()
            .find(|s| s.rel.ends_with("main.py"))
            .unwrap()
            .key(&pub_first);

        // Edit only what dependents cannot see.
        t.file("app/util.py", "def helper():\n    return 1\n\ndef _inner():\n    return 99\n");
        let second = scan(&t.0);
        let pub_second: BTreeMap<String, Identity> =
            second.iter().map(|s| (s.rel.clone(), s.surface.published())).collect();
        let key_second = second
            .iter()
            .find(|s| s.rel.ends_with("main.py"))
            .unwrap()
            .key(&pub_second);

        assert_eq!(
            key_first, key_second,
            "a private edit in a dependency must not move its dependent's key"
        );
    }

    #[test]
    fn a_dependencys_public_edit_does_reach_its_dependent() {
        // Principle 7, the half that must never fail.
        let t = Tree::new("propagate-public");
        t.file("app/util.py", "def helper():\n    return 1\n");
        t.file("app/main.py", "from app.util import helper\n\ndef go():\n    return helper()\n");

        let first = scan(&t.0);
        let pub_first: BTreeMap<String, Identity> =
            first.iter().map(|s| (s.rel.clone(), s.surface.published())).collect();
        let key_first = first
            .iter()
            .find(|s| s.rel.ends_with("main.py"))
            .unwrap()
            .key(&pub_first);

        t.file("app/util.py", "def helper(extra):\n    return 1\n");
        let second = scan(&t.0);
        let pub_second: BTreeMap<String, Identity> =
            second.iter().map(|s| (s.rel.clone(), s.surface.published())).collect();
        let key_second = second
            .iter()
            .find(|s| s.rel.ends_with("main.py"))
            .unwrap()
            .key(&pub_second);

        assert_ne!(
            key_first, key_second,
            "a dependency's changed public surface must reach its dependents"
        );
    }

    #[test]
    fn a_record_round_trips() {
        let mut published = BTreeMap::new();
        published.insert("a.rs".to_string(), hash_bytes(b"one"));
        let mut keys = BTreeMap::new();
        keys.insert("a.rs".to_string(), hash_bytes(b"two"));
        let r = Record { published, keys };
        let back = Record::parse(&r.render()).unwrap();
        assert_eq!(back.published.len(), 1);
        assert_eq!(back.keys.len(), 1);
    }

    #[test]
    fn a_record_this_reader_does_not_understand_is_a_miss() {
        assert!(Record::parse("librarian-scan-v99\n").is_none());
        assert!(Record::parse(&format!("{RECORD_SCHEME}\nnewlabel\ta.rs\tx\n")).is_none());
    }

    #[test]
    fn an_angle_bracketed_include_is_never_in_project() {
        assert!(import_target("#include <stdio.h>", Language::C).is_none());
        let t = import_target("#include \"uv.h\"", Language::C).unwrap();
        // With the extension. `uv-common.h` and `uv-common.c` are two files
        // and the include names one of them; stripping it made the name match
        // both and reported 104 of libuv's files as unresolvable.
        assert_eq!(t.name, "uv.h");
        assert!(t.quoted);
    }

    #[test]
    fn a_go_package_is_a_directory_of_files_not_a_file() {
        // Go's unit of import is a package, which is a directory. An index
        // that only knew files could not resolve a single in-project Go
        // import — and would then have called every one of them somebody
        // else's library, which is the direction that loses changes.
        let t = Tree::new("go-package");
        t.file("go.mod", "module github.com/example/app\n");
        t.file(
            "transport/conn.go",
            "package transport\n\nfunc Dial() error {\n\treturn nil\n}\n",
        );
        t.file(
            "transport/frame.go",
            "package transport\n\nfunc Encode() []byte {\n\treturn nil\n}\n",
        );
        t.file(
            "main.go",
            "package main\n\nimport (\n\t\"fmt\"\n\n\t\"github.com/example/app/transport\"\n)\n\nfunc main() {\n\tfmt.Println(transport.Dial())\n}\n",
        );
        let scanned = scan(&t.0);
        let main = scanned.iter().find(|s| s.rel == "main.go").unwrap();
        assert!(
            main.surface.keyable(),
            "a grouped import block must not refuse the file: {:?}",
            main.surface.refusals
        );
        assert_eq!(
            main.cites,
            vec![
                "transport/conn.go".to_string(),
                "transport/frame.go".to_string()
            ],
            "every file of the package is cited: {:?}",
            main.unresolved
        );
        assert!(main.unresolved.is_empty(), "{:?}", main.unresolved);
    }

    #[test]
    fn the_go_standard_library_is_not_a_file_in_the_tree() {
        // `import "sync"` is the standard library even in a tree that happens
        // to hold a sync.go. Go's own rule decides it: no dot in the first
        // path element means stdlib.
        let t = Tree::new("go-stdlib");
        t.file("go.mod", "module github.com/example/app\n");
        t.file("internal/sync.go", "package internal\n\nfunc Wait() {}\n");
        t.file("other/sync.go", "package other\n\nfunc Wait() {}\n");
        t.file(
            "main.go",
            "package main\n\nimport (\n\t\"sync\"\n)\n\nfunc main() {\n\tvar m sync.Mutex\n\t_ = m\n}\n",
        );
        let scanned = scan(&t.0);
        let main = scanned.iter().find(|s| s.rel == "main.go").unwrap();
        assert!(main.cites.is_empty(), "{:?}", main.cites);
        assert!(
            main.unresolved.is_empty(),
            "the standard library is not an unresolved in-project import: {:?}",
            main.unresolved
        );
        assert!(main.sound());
    }

    #[test]
    fn a_go_dependencys_unexported_edit_does_not_reach_its_dependent() {
        // Go states visibility in the identifier itself — the only language in
        // the range that does — so this is the one place the scheme can be
        // exact without knowing anything about types.
        let t = Tree::new("go-propagate");
        t.file("go.mod", "module github.com/example/app\n");
        t.file(
            "transport/conn.go",
            "package transport\n\nfunc Dial() error {\n\treturn helper()\n}\n\nfunc helper() error {\n\treturn nil\n}\n",
        );
        t.file(
            "main.go",
            "package main\n\nimport (\n\t\"github.com/example/app/transport\"\n)\n\nfunc main() {\n\t_ = transport.Dial()\n}\n",
        );

        let key_of = |t: &Tree| {
            let s = scan(&t.0);
            let published: BTreeMap<String, Identity> =
                s.iter().map(|f| (f.rel.clone(), f.surface.published())).collect();
            s.iter()
                .find(|f| f.rel == "main.go")
                .unwrap()
                .key(&published)
        };
        let before = key_of(&t);

        // An unexported function's body. Nothing a dependent can see.
        t.file(
            "transport/conn.go",
            "package transport\n\nfunc Dial() error {\n\treturn helper()\n}\n\nfunc helper() error {\n\treturn errors.New(\"x\")\n}\n",
        );
        assert_eq!(before, key_of(&t), "an unexported body must not propagate");

        // An exported signature. It must.
        t.file(
            "transport/conn.go",
            "package transport\n\nfunc Dial(addr string) error {\n\treturn helper()\n}\n\nfunc helper() error {\n\treturn nil\n}\n",
        );
        assert_ne!(before, key_of(&t), "an exported signature must propagate");
    }

    #[test]
    fn a_package_statement_is_not_a_dependency() {
        // It says where a file lives. Citing it would make every file in a
        // package cite itself and call that a dependency.
        assert!(import_target("package com.example.app", Language::Java).is_none());
        assert!(import_target("package main", Language::Go).is_none());
    }
}
