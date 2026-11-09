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
//!
//!   Where the boundary is in the TREE rather than in the build, this now keys
//!   the unit as well: a Go package is a directory, a Rust crate is its root,
//!   a Kotlin source set is `src/<name>/kotlin`. A unit's surface is a digest
//!   over its members' published surfaces, so an edit private to one file does
//!   not move the package it is in. Swift's and C#'s units are facts about the
//!   build, not the tree, and their own routes key them.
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
    "node_modules", "target", "build", "_build", "out", "dist", "bin", "obj",
    "vendor",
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

/// The rules that derived a unit's digest, in the digest. Separate from
/// [`Language::rules`], which is the per-file walk: this is the layer above it
/// and can change without the walk changing.
const UNIT_RULES: &str =
    "unit-v2-members-own-bytes-cited-unit-surfaces-and-inline-reachable-bodies";

/// One unit of compilation, assembled out of the files in it.
///
/// Rung 4 of the ladder, and the reason it is a rung: a key over the wrong
/// unit is a key over nothing. A Go package, a Rust crate and a Kotlin source
/// set are each larger than a file, so a per-file figure for those is a figure
/// about something the compiler never produces. This is the file layer's
/// answer to that, and it needs no compiler to compute — the boundaries are in
/// the tree.
struct Unit {
    /// Language and address, for the maps. Never printed.
    id: String,
    /// What to call it on screen: the directory, crate root or source set.
    address: String,
    language: Language,
    /// Relative paths of its members, sorted.
    members: Vec<String>,
    /// The ids of the units this one cites, itself excluded.
    cites: Vec<String>,
    /// Every member described, every import found.
    sound: bool,
    /// Private declarations whose BODIES dependents compile against anyway,
    /// because they are reachable from a published declaration whose body
    /// travels: a Rust `#[inline]` or generic function.
    ///
    /// `(member, name, digest)`, sorted. Empty for every language except
    /// Rust, and empty for a Rust crate that publishes no such function.
    ///
    /// This is 053's defect closed. The walk runs over the whole UNIT rather
    /// than per file, because the private helper is usually in another module
    /// of the same crate — and a crate's members are exactly the scope in
    /// which a private name can be resolved at all, which is why the rule
    /// needs no conservative fallback: a mention that matches no member row
    /// belongs to another crate, to std, or to a local, and the first of
    /// those is covered by that crate's own surface.
    exposed: Vec<(String, String, String)>,
}

/// A unit's address is only unique within its language: a directory can hold
/// both a Go package and a Rust crate root.
fn unit_id(language: Language, address: &str) -> String {
    format!("{}\u{1f}{}", language.name(), address)
}

impl Unit {
    /// What dependents can see: a digest over the members' published surfaces.
    ///
    /// A member's private body is not in it, which is the entire point of the
    /// unit being the unit rather than the file.
    fn published(&self, published: &BTreeMap<String, Identity>) -> Identity {
        let mut w = crate::identity::Work::new("unit-surface");
        w.environment("language", self.language.name());
        w.environment("unit", self.language.unit());
        w.environment("rules", UNIT_RULES);
        for m in &self.members {
            if let Some(p) = published.get(m) {
                w.input(m, p.clone());
            }
        }
        // Labelled apart from the members' published surfaces, because they
        // are a different claim: not "this is what the member publishes" but
        // "this is a private body a dependent compiles against". Reading the
        // stream back, the distinction is the whole explanation for why a
        // private edit propagated.
        for (member, name, digest) in &self.exposed {
            w.environment(&format!("inline-reachable\t{member}\t{name}"), digest);
        }
        w.identity()
    }

    /// Whether the grouping did anything, i.e. whether this unit is larger
    /// than the file.
    ///
    /// Derived rather than listed against a set of languages, so that
    /// [`Index::unit_address`] stays the one place deciding what a unit is.
    fn is_grouped(&self) -> bool {
        self.members.len() > 1 || self.members.first().is_some_and(|m| *m != self.address)
    }

    /// Whether this unit has to be compiled again: every member's own bytes,
    /// and the published surface of every unit it cites.
    ///
    /// The member paths carry the address, so a renamed package is a different
    /// unit without the address having to be hashed separately.
    fn key(
        &self,
        own: &BTreeMap<String, Identity>,
        unit_published: &BTreeMap<String, Identity>,
    ) -> Identity {
        let mut w = crate::identity::Work::new("unit");
        w.environment("language", self.language.name());
        w.environment("rules", UNIT_RULES);
        for m in &self.members {
            if let Some(o) = own.get(m) {
                w.input(m, o.clone());
            }
        }
        for dep in &self.cites {
            if let Some(p) = unit_published.get(dep) {
                w.cites(dep, p.clone());
            }
        }
        w.identity()
    }
}

/// Group the scanned files into the units their languages actually compile.
fn units(scanned: &[Scanned], index: &Index) -> Vec<Unit> {
    let of: BTreeMap<&str, String> = scanned
        .iter()
        .map(|s| (s.rel.as_str(), unit_id(s.language, &index.unit_address(s))))
        .collect();

    let mut grouped: BTreeMap<String, Unit> = BTreeMap::new();
    for s in scanned {
        let id = of[s.rel.as_str()].clone();
        let address = index.unit_address(s);
        let u = grouped.entry(id.clone()).or_insert_with(|| Unit {
            id,
            address,
            language: s.language,
            members: Vec::new(),
            cites: Vec::new(),
            sound: true,
            exposed: Vec::new(),
        });
        u.members.push(s.rel.clone());
        u.sound &= s.sound();
        for c in &s.cites {
            if let Some(dep) = of.get(c.as_str()) {
                u.cites.push(dep.clone());
            }
        }
    }
    let by_rel: BTreeMap<&str, &Scanned> =
        scanned.iter().map(|s| (s.rel.as_str(), s)).collect();

    for u in grouped.values_mut() {
        u.members.sort();
        u.exposed = inline_reachable(u, &by_rel);
        u.cites.sort();
        u.cites.dedup();
        // A unit does not cite itself. Every member of a package cites its
        // siblings, and keeping those would put the unit's own bytes into its
        // key twice and call the second copy a dependency.
        u.cites.retain(|c| *c != u.id);
    }
    grouped.into_values().collect()
}

/// The private declarations a dependent of this unit compiles against.
///
/// **Why this exists.** A surface computed from visibility is unsound in a
/// language that copies bodies across the unit boundary.
/// [053](../experiments/053-rust-and-visibility/RESULT.md) measured it: a
/// private `helper`, reached from a public generic and a public `#[inline]`
/// function, went from `n * 1` to `n * 10`; the dependent's answers went from
/// `4 5` to `31 41`, its binary moved, and the scanner held at
/// `d192badc9690`. 048's recorded plan — keep public bodies only for generics
/// and `#[inline]` — would not have fixed it, because the exposure is
/// transitive THROUGH those functions rather than inside them.
///
/// **Why it is a walk and not a flag.** The reachable set has to close:
/// a generic calls a private helper, which calls another private helper, and
/// all of them are compiled into the dependent.
///
/// **Why it runs over the unit.** The helper is usually in another module of
/// the same crate, so a per-file walk would miss it — and the crate is
/// exactly the scope in which a private name can be resolved, so no
/// conservative fallback is needed: a mention matching no member row belongs
/// to another crate, to the standard library, or to a local, and the first of
/// those is already covered by that crate's own published surface.
///
/// **What it over-approximates, in the safe direction.** Mentions are every
/// identifier in a declaration's extent, so a local variable sharing a name
/// with a private function pulls that function in; and two private items with
/// the same name in different modules are both pulled in. Both widen what the
/// surface carries, which costs a rebuild and cannot miss a change.
fn inline_reachable(
    unit: &Unit,
    by_rel: &BTreeMap<&str, &Scanned>,
) -> Vec<(String, String, String)> {
    if !unit.language.inlines_across_units() {
        return Vec::new();
    }

    // Every row in the unit, by name. A name can answer to more than one row.
    let mut rows_by_name: BTreeMap<&str, Vec<(&str, &crate::surface::Row)>> = BTreeMap::new();
    for m in &unit.members {
        let Some(s) = by_rel.get(m.as_str()) else {
            continue;
        };
        for r in &s.surface.rows {
            rows_by_name.entry(r.name.as_str()).or_default().push((m.as_str(), r));
        }
    }

    // Seed: what the published body-travelling declarations mention.
    let mut queue: Vec<&str> = Vec::new();
    for m in &unit.members {
        let Some(s) = by_rel.get(m.as_str()) else {
            continue;
        };
        for r in &s.surface.rows {
            if r.published && r.exposes_body {
                for word in &r.mentions {
                    queue.push(word.as_str());
                }
            }
        }
    }

    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut out: BTreeMap<(String, String), String> = BTreeMap::new();
    while let Some(word) = queue.pop() {
        if !seen.insert(word) {
            continue;
        }
        let Some(hits) = rows_by_name.get(word) else {
            continue;
        };
        for (member, row) in hits {
            // A published row is already in the member's published surface.
            // Only the private ones are missing from it, and they are what
            // this function is for.
            if !row.published {
                out.insert(
                    ((*member).to_string(), row.name.clone()),
                    row.digest.full().to_string(),
                );
            }
            // Either way the walk continues through it: a published generic
            // can reach a private helper through another published function.
            for next in &row.mentions {
                queue.push(next.as_str());
            }
        }
    }

    out.into_iter().map(|((m, n), d)| (m, n, d)).collect()
}

/// The directory a file is in, or `.` for one at the root of the tree.
fn dir_of(rel: &str) -> String {
    rel.rsplit_once('/')
        .map(|(d, _)| d.to_string())
        .unwrap_or_else(|| ".".to_string())
}

/// The Gradle source set a Kotlin file belongs to: the path through
/// `src/<name>/kotlin`, or `src/<name>/java`, which is where an Android
/// module's Kotlin usually lives.
///
/// Everything below that is the package directory, and a Kotlin package is not
/// a compilation boundary — the source set is. This is read off the path
/// rather than asked of Gradle, because the convention IS the layout: Gradle
/// would answer the same question after a configuration phase.
fn source_set(rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    for (i, p) in parts.iter().enumerate() {
        if *p == "src" && i + 2 < parts.len() && matches!(parts[i + 2], "kotlin" | "java") {
            return Some(parts[..i + 3].join("/"));
        }
    }
    None
}

/// The record of one scan, as text.
///
/// Text for the reason manifests are: this is read exactly when something has
/// been reported unchanged that should not have been.
/// Bumped to v2 when the unit layer arrived. A v1 record holds no unit rows,
/// and reading one would report every unit as new — which is a wrong
/// comparison rather than a missing one, so the whole record is refused and
/// the next scan says there is nothing to compare.
const RECORD_SCHEME: &str = "librarian-scan-v2";

struct Record {
    published: BTreeMap<String, Identity>,
    keys: BTreeMap<String, Identity>,
    unit_published: BTreeMap<String, Identity>,
    unit_keys: BTreeMap<String, Identity>,
}

impl Record {
    fn render(&self) -> String {
        let mut s = String::from(RECORD_SCHEME);
        s.push('\n');
        for (label, rows) in [
            ("published", &self.published),
            ("key", &self.keys),
            ("unitpub", &self.unit_published),
            ("unitkey", &self.unit_keys),
        ] {
            for (name, id) in rows.iter() {
                s.push_str(label);
                s.push('\t');
                s.push_str(name);
                s.push('\t');
                s.push_str(id.full());
                s.push('\n');
            }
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
        let mut unit_published = BTreeMap::new();
        let mut unit_keys = BTreeMap::new();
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
                "unitpub" => unit_published.insert(rel.to_string(), id),
                "unitkey" => unit_keys.insert(rel.to_string(), id),
                // A label this reader does not know means a newer writer wrote
                // it. Refusing the whole record is a miss; guessing would make
                // the comparison wrong.
                _ => return None,
            };
        }
        Some(Record {
            published,
            keys,
            unit_published,
            unit_keys,
        })
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let mut root: Option<PathBuf> = None;
    let mut catalogue: Option<PathBuf> = None;
    let mut only: Option<Language> = None;
    let mut per_file = false;
    let mut per_unit = false;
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
            "--per-unit" => {
                per_unit = true;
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

    // The layer above the file. Same order of work: every unit's published
    // surface before any unit's key, because a key cites them.
    let grouped = units(&scanned, &index);
    let own: BTreeMap<String, Identity> = scanned
        .iter()
        .map(|s| (s.rel.clone(), s.surface.own.clone()))
        .collect();
    let unit_published: BTreeMap<String, Identity> = grouped
        .iter()
        .map(|u| (u.id.clone(), u.published(&published)))
        .collect();
    let unit_keys: BTreeMap<String, Identity> = grouped
        .iter()
        .map(|u| (u.id.clone(), u.key(&own, &unit_published)))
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
    report_units(&grouped, &unit_published, &unit_keys, before.as_ref(), per_unit);

    let record = Record {
        published: published.clone(),
        keys: keys.clone(),
        unit_published: unit_published.clone(),
        unit_keys: unit_keys.clone(),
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
    /// Whole relative paths, and whole paths without their extension, each to
    /// the file it is. For resolving an include against the directory of the
    /// file that included it, where only an EXACT match is sound: a suffix
    /// match on a miss would silently answer with a directory.
    by_exact: BTreeMap<String, Vec<String>>,
    /// Directories holding a `lib.rs` or a `main.rs`, longest first. What
    /// Rust's `crate::` is relative to.
    crate_roots: Vec<String>,
    /// What language each file is, so an import only ever resolves against
    /// files of its own.
    ///
    /// Without this, a tree holding nine languages answers `from .contracts
    /// import X` with a `contracts.ts`, and reports an ambiguity that cannot
    /// exist: a Python import cannot mean a TypeScript file. It cost 345 of
    /// CircleAI's Kotlin files and 104 of its Python ones, and only on the
    /// whole-tree scan - scanning one language at a time hid it, because then
    /// the index held nothing else to collide with.
    lang_of: BTreeMap<String, Language>,
}

/// Whether a file of one language can answer an import written in another.
///
/// Only the C family, where a `.c` and a `.cc` both include the same `.h` and
/// the extension does not say which language wrote it.
fn same_family(a: Language, b: Language) -> bool {
    a == b
        || matches!(
            (a, b),
            (Language::C, Language::Cpp) | (Language::Cpp, Language::C)
        )
}

impl Index {
    fn of(scanned: &[Scanned]) -> Index {
        let mut by_suffix: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut by_dir: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut by_exact: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut lang_of: BTreeMap<String, Language> = BTreeMap::new();
        for s in scanned {
            lang_of.insert(s.rel.clone(), s.language);
            let stem = s
                .rel
                .rsplit_once('.')
                .map(|(a, _)| a.to_string())
                .unwrap_or_else(|| s.rel.clone());
            // A TypeScript DECLARATION file answers an import of the module
            // it declares: `import x from './_re2'` is `_re2.d.ts`, and
            // stripping one extension leaves `_re2.d`, which no import ever
            // spells. re2's `app/app.ts` imports its own `app/_re2.d.ts`,
            // the file is in the tree, and the scan reported the import
            // unresolved and the file unsound. `.d` is not an extension and
            // the pair `.d.ts` is one name - TypeScript's own convention for
            // the declarations beside a compiled module.
            let decl_stem = stem
                .strip_suffix(".d")
                .filter(|_| s.language == Language::ArkTs)
                .map(|s| s.to_string());
            // Every suffix of the stem AND of the full path, because which
            // of the two an import names depends on the language. A C include
            // names `uv-common.h` with its extension; a Java import names
            // `com.example.Thing` without one. Indexing only the stem made
            // `#include "uv-common.h"` match both `uv-common.c` and
            // `uv-common.h`, and 104 of libuv's 372 files were reported as
            // having an unresolved import on nothing but that.
            for spelling in [Some(stem.as_str()), Some(s.rel.as_str()), decl_stem.as_deref()]
                .into_iter()
                .flatten()
            {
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
            for spelling in [Some(s.rel.as_str()), Some(stem.as_str()), decl_stem.as_deref()]
                .into_iter()
                .flatten()
            {
                by_exact
                    .entry(spelling.to_ascii_lowercase())
                    .or_default()
                    .push(s.rel.clone());
            }
        }
        let mut crate_roots: Vec<String> = scanned
            .iter()
            .filter(|s| s.rel.ends_with("/lib.rs") || s.rel.ends_with("/main.rs"))
            .filter_map(|s| s.rel.rsplit_once('/').map(|(d, _)| d.to_string()))
            .collect();
        crate_roots.sort();
        crate_roots.dedup();
        // Longest first, so a nested crate wins over the one containing it.
        crate_roots.sort_by(|a, b| b.len().cmp(&a.len()));
        Index {
            by_suffix,
            by_dir,
            by_exact,
            crate_roots,
            lang_of,
        }
    }

    /// Only the hits a file of this language could actually have meant.
    fn of_family(&self, hits: &[String], want: Language) -> Vec<String> {
        hits.iter()
            .filter(|h| {
                self.lang_of
                    .get(*h)
                    .is_some_and(|l| same_family(*l, want))
            })
            .cloned()
            .collect()
    }

    /// The address of the unit of compilation a file belongs to.
    ///
    /// For the four languages whose unit IS the file, the file. For the three
    /// where it is larger and the boundary is in the tree:
    ///
    /// - **Go** — a package is a directory.
    /// - **Rust** — a crate is its root, the directory holding `lib.rs` or
    ///   `main.rs`; `crate_roots` already finds them, longest first, so a
    ///   nested crate wins over the one containing it.
    /// - **Kotlin** — a source set is `<module>/src/<name>/kotlin`.
    ///
    /// A Rust or Kotlin file outside those boundaries is **its own unit**, and
    /// that is Cargo's rule rather than a fallback: every file in `tests/` or
    /// `examples/` is compiled as a separate crate. Grouping CircleAI's 300-odd
    /// `rust/tests/*.rs` into one unit was not a crude answer, it was a wrong
    /// one, and it took a scan of a real tree to see it. Kotlin's strays are
    /// `.gradle.kts` build scripts, which belong to no source set and are each
    /// compiled on their own.
    ///
    /// The directory is deliberately NOT the fallback. For Go it is the right
    /// answer; for these two it would assert a boundary the language does not
    /// have.
    ///
    /// Swift, C# and ArkTS stay at the file deliberately, and it is not an
    /// omission. Their unit is larger too, and for all three the DECLARED
    /// route already keys it: `librarian build <csproj>` keys an assembly and
    /// `librarian interface` keys a module. A Swift module boundary is not in
    /// the tree at all — it is a fact about the build — so inventing one here
    /// would be a guess wearing a unit's name.
    fn unit_address(&self, s: &Scanned) -> String {
        match s.language {
            Language::Go => dir_of(&s.rel),
            Language::Rust => self
                .crate_root_of(&s.rel)
                .map(|r| r.to_string())
                .unwrap_or_else(|| s.rel.clone()),
            Language::Kotlin => source_set(&s.rel).unwrap_or_else(|| s.rel.clone()),
            _ => s.rel.clone(),
        }
    }

    /// The crate root a file belongs to, if any.
    fn crate_root_of(&self, rel: &str) -> Option<&str> {
        self.crate_roots
            .iter()
            .find(|root| rel.starts_with(*root) && rel.as_bytes().get(root.len()) == Some(&b'/'))
            .map(|r| r.as_str())
    }

    /// What one import name points at, trying the most specific reading first.
    ///
    /// An import is matched against suffixes of itself, longest first, so
    /// `github.com/bhengubv/aether/transport` finds the directory `transport`
    /// after the module prefix fails. A file match of more than one is an
    /// ambiguity, reported as such and resolved by citing every candidate; a
    /// directory match of more than one is a package, which is several files
    /// by definition.
    fn lookup(&self, name: &str, want: Language) -> Hit {
        let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return Hit::Missing;
        }
        // Longest sub-path first, so the most specific reading wins - and both
        // ends have to be tried. A module prefix falls away from the FRONT
        // (`github.com/example/app/transport`); an imported item name falls
        // away from the BACK (`crate::units::Toolchain` names the module
        // `units` and a type inside it). Trying only the front left every such
        // Rust import unresolved.
        for len in (1..=parts.len()).rev() {
            for start in 0..=(parts.len() - len) {
                let probe = parts[start..start + len].join("/").to_ascii_lowercase();
                // A FILE match on the last component alone, when the import
                // named several, is a guess rather than a resolution.
                // `import kotlinx.serialization.json.Json` is somebody else's
                // library, and matching it to a `Json.kt` in the tree cost 83
                // Kotlin files and 13 C# ones. A DIRECTORY match is exempt,
                // because a package is addressed by its tail: Go's
                // `github.com/example/app/transport` legitimately resolves to
                // the directory `transport`.
                let too_loose = len == 1 && parts.len() >= 2;
                if let Some(hits) = self.by_suffix.get(&probe).filter(|_| !too_loose) {
                    let hits = self.of_family(hits, want);
                    match hits.len() {
                        0 => {}
                        1 => return Hit::Files(hits),
                        _ => return Hit::Ambiguous(hits),
                    }
                }
                if let Some(hits) = self.by_dir.get(&probe) {
                    let hits = self.of_family(hits, want);
                    if !hits.is_empty() {
                        return Hit::Files(hits);
                    }
                }
            }
        }
        Hit::Missing
    }

    /// The file an import names relative to the directory it was written in,
    /// and nothing else.
    ///
    /// Exact on purpose. A near miss falling through to a suffix match would
    /// answer `src/internal.h` with the directory `src`, and cite every file
    /// in it.
    fn beside(&self, dir: &str, name: &str, want: Language) -> Option<Vec<String>> {
        // Trailing components fall away, because the tail of an import is
        // usually the ITEM rather than the path: `crate::selector::ChatCapability`
        // names the module `selector` and a type inside it, and probing only
        // the whole thing missed, fell through to a name lookup, and reported
        // an ambiguity the language had already resolved.
        let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
        for len in (1..=parts.len()).rev() {
            let joined = join(dir, &parts[..len].join("/"));
            // The spelling as written, and then without its extension.
            // TypeScript and ArkTS import `./contracts.js` and mean
            // `contracts.ts`, because the path is the one the OUTPUT will
            // have. 48 of CircleAI's ArkTS files asked for a .js that is not
            // in any tree.
            let bare = joined
                .rsplit_once('.')
                .filter(|(_, ext)| ext.len() <= 4 && ext.chars().all(|c| c.is_ascii_alphanumeric()))
                .map(|(head, _)| head.to_string());
            for probe in [Some(joined), bare].into_iter().flatten() {
                let key = probe.to_ascii_lowercase();
                if let Some(hits) = self.by_exact.get(&key) {
                    let hits = self.of_family(hits, want);
                    if hits.len() == 1 {
                        return Some(hits);
                    }
                }
                // A module can be a DIRECTORY with no file of its own name:
                // `crate::hosting` is `hosting/` and there is no hosting.rs
                // beside it. Citing every file in the directory is broader
                // than the one the item is declared in, which costs rebuilds
                // and cannot miss a change.
                if let Some(hits) = self.by_dir.get(&key) {
                    let hits = self.of_family(hits, want);
                    if !hits.is_empty() {
                        return Some(hits);
                    }
                }
            }
        }
        None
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
            // C's own rule, which every C compiler implements: a quoted
            // include is searched for in the directory of the including file
            // first. That is not a guess about the build, it is the language -
            // and it answers 78 of libuv's 87 holes, because `#include
            // "internal.h"` written in src/unix/ means src/unix/internal.h
            // and cannot mean src/win/internal.h. The same probe resolves any
            // import spelled with a leading ./ or ../ in any language.
            let quoted_local =
                target.quoted && matches!(s.language, Language::C | Language::Cpp);
            // Rust's `crate::` is anchored at the crate root, not at the
            // file. `crate::selector` means the root's selector module and
            // cannot mean networking/selector.rs, so resolving it by name
            // produced an ambiguity where the language had already been
            // precise.
            if target.root_anchored {
                if let Some(root) = self.crate_root_of(&s.rel) {
                    if let Some(hits) = self.beside(root, &target.name, s.language) {
                        for h in hits {
                            if h != s.rel {
                                cites.insert(h);
                            }
                        }
                        continue;
                    }
                }
            }
            // `use super::X` from inference/chat_generator.rs means the
            // module file inference.rs - which is neither beside the file nor
            // at the crate root, so neither of the other two probes can see
            // it.
            if target.parent_anchored {
                let dir = s.rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                if let Some((parent, own)) = dir.rsplit_once('/') {
                    if let Some(hits) = self.beside(parent, own, s.language) {
                        for h in hits {
                            if h != s.rel {
                                cites.insert(h);
                            }
                        }
                        continue;
                    }
                }
            }
            if target.relative || quoted_local {
                let dir = s.rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                if let Some(hits) = self.beside(dir, &target.name, s.language) {
                    for h in hits {
                        if h != s.rel {
                            cites.insert(h);
                        }
                    }
                    continue;
                }
            }
            let looks_local =
                target.relative || quoted_local || target.root_anchored || target.parent_anchored;
            match self.lookup(&target.name, s.language) {
                Hit::Files(hits) => {
                    for h in hits {
                        if h != s.rel {
                            cites.insert(h);
                        }
                    }
                }
                Hit::Ambiguous(hits) => {
                    // Two files answer the same name and the source does not
                    // say which: `#include "internal.h"` matches
                    // src/unix/internal.h and src/win/internal.h, and the
                    // include path the BUILD passes decides. Only the build
                    // knows what a unit reads.
                    //
                    // So cite BOTH, which is the rule this resolver already
                    // applies to a module that is a directory and to a Go
                    // package: broader than what the file reads, costs
                    // rebuilds, cannot miss a change. Principle 7.
                    //
                    // Refusing instead was strictly worse, not merely
                    // different. An unresolved import makes the file unsound,
                    // and an unsound file is rebuilt every time AND loses
                    // every claim about its dependents. Over-citing loses the
                    // first of those and keeps the second. Both answers waste
                    // a rebuild of this file; only one of them still answers
                    // the question about everything downstream of it.
                    for h in hits {
                        if h != s.rel {
                            cites.insert(h);
                        }
                    }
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
    /// Spelled relative to the file that wrote it: `./x`, `../x`, or Python's
    /// leading dots.
    relative: bool,
    /// Spelled relative to the root of its own crate: Rust's `crate::`.
    /// `crate::selector` is the crate root's selector module and cannot mean
    /// `networking/selector.rs`, however many files share the name.
    root_anchored: bool,
    /// Spelled relative to the PARENT module: Rust's `super::`. The parent of
    /// `inference/chat_generator.rs` is the module file `inference.rs`, which
    /// is neither in its own directory nor at the crate root.
    parent_anchored: bool,
}

/// What one import line names, normalised to a path-ish string.
fn import_target(line: &str, language: Language) -> Option<Target> {
    let line = line.trim().trim_end_matches(';');
    // `# include "x.h"` is the same directive as `#include "x.h"`, and the
    // import line is recorded verbatim, so the space is still here.
    let line = surface::close_up_directive(line);
    let line: &str = &line;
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
            root_anchored: false,
parent_anchored: false,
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
                    root_anchored: false,
parent_anchored: false,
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

    // Python's relative imports. `from .contracts import X` is a sibling
    // module and `from ..core import Y` is one package up - the dots ARE the
    // path, and reading them as part of a dotted name turned them into
    // `/contracts`, which then matched 39 different files called contracts.py
    // and disqualified 141 files on one spelling.
    if language == Language::Python && name.starts_with('.') {
        let dots = name.chars().take_while(|c| *c == '.').count();
        let rest = name.trim_start_matches('.').replace('.', "/");
        if rest.is_empty() {
            // `from . import x` names the package this file is already in.
            return None;
        }
        let mut path = String::new();
        for _ in 1..dots {
            path.push_str("../");
        }
        path.push_str(&rest);
        return Some(Target {
            name: path,
            quoted: false,
            relative: true,
            root_anchored: false,
parent_anchored: false,
        });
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
    let root_anchored = dotted == "crate" || dotted.starts_with("crate/");
    let parent_anchored = dotted == "super" || dotted.starts_with("super/");
    let trimmed = ["crate/", "self/", "super/"]
        .iter()
        .find_map(|p| dotted.strip_prefix(p))
        .map(|r| r.to_string())
        .unwrap_or(dotted);

    Some(Target {
        name: trimmed,
        quoted: false,
        relative: in_project && !root_anchored && !parent_anchored,
        root_anchored,
        parent_anchored,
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
        // Not clipped. A tool whose output cannot be fed back into the
        // tool is a tool you have to transcribe by hand.
        println!("\n{:<70} {:<8} {:<14} {:<14} {}", "file", "lang", "own", "surface", "state");
        for s in scanned {
            println!(
                "{:<70} {:<8} {:<14} {:<14} {}",
                s.rel,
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

#[derive(Default)]
struct UnitTally {
    unit: &'static str,
    units: usize,
    members: usize,
    sound: usize,
    largest: usize,
}

/// The unit layer, printed only where the grouping did something.
///
/// For C, C++, Java and Python the unit is the file and this would print the
/// table above it again. For Swift, C# and ArkTS the unit is larger but its
/// boundary is not in the tree, and their declared routes key it already.
fn report_units(
    units: &[Unit],
    unit_published: &BTreeMap<String, Identity>,
    unit_keys: &BTreeMap<String, Identity>,
    before: Option<&Record>,
    per_unit: bool,
) {
    let grouped: Vec<&Unit> = units.iter().filter(|u| u.is_grouped()).collect();
    if grouped.is_empty() {
        return;
    }

    let mut per: BTreeMap<&str, UnitTally> = BTreeMap::new();
    for u in &grouped {
        let e = per.entry(u.language.name()).or_default();
        e.unit = u.language.unit();
        e.units += 1;
        e.members += u.members.len();
        e.sound += usize::from(u.sound);
        e.largest = e.largest.max(u.members.len());
    }

    println!("\nthe unit of compilation, where it is larger than a file\n");
    println!(
        "{:<10} {:<12} {:>6} {:>8} {:>7} {:>8}",
        "language", "unit", "units", "files", "sound", "largest"
    );
    for (name, t) in &per {
        println!(
            "{:<10} {:<12} {:>6} {:>8} {:>7} {:>8}",
            name, t.unit, t.units, t.members, t.sound, t.largest
        );
    }

    // What the reachability rule actually reached. Printed rather than left
    // implicit, because it is the difference between a surface computed from
    // visibility and one that is sound — and because a figure of zero on a
    // crate full of generics would mean the walk is not working.
    let exposed: usize = grouped.iter().map(|u| u.exposed.len()).sum();
    if exposed > 0 {
        let crates = grouped.iter().filter(|u| !u.exposed.is_empty()).count();
        println!(
            "\n{exposed} private declarations are reachable from a published \
             body that travels, in {crates} of {} units. Their bodies are in \
             the published surface: a dependent compiles against them.",
            grouped.len()
        );
    }

    if let Some(prev) = before.filter(|p| !p.unit_keys.is_empty()) {
        let (mut same_key, mut same_surface, mut moved, mut new) = (0, 0, 0, 0);
        for u in &grouped {
            match prev.unit_published.get(&u.id) {
                None => new += 1,
                Some(was) if Some(was) == unit_published.get(&u.id) => same_surface += 1,
                Some(_) => moved += 1,
            }
            let held = prev.unit_keys.get(&u.id);
            if held.is_some() && held == unit_keys.get(&u.id) {
                same_key += 1;
            }
        }
        println!("\nagainst the last scan, by unit");
        println!("  same key          {same_key:>6}  nothing this unit reads has moved");
        println!("  same surface      {same_surface:>6}  dependents of these need no rebuild");
        println!("  moved surface     {moved:>6}  these reach their dependents");
        println!("  new               {new:>6}");
    }

    if per_unit {
        // Not clipped, and the address last, so the two digests line up in a
        // column a replay can read. A tool whose output cannot be fed back
        // into the tool is a tool you transcribe by hand.
        println!("\n{:<10} {:<14} {:<14} {:<6} {}", "language", "surface", "key", "files", "unit");
        let mut rows: Vec<&&Unit> = grouped.iter().collect();
        rows.sort_by(|a, b| (a.language.name(), &a.address).cmp(&(b.language.name(), &b.address)));
        for u in rows {
            println!(
                "{:<10} {:<14} {:<14} {:<6} {}",
                u.language.name(),
                unit_published
                    .get(&u.id)
                    .map(|i| i.short().to_string())
                    .unwrap_or_else(|| "-".into()),
                unit_keys
                    .get(&u.id)
                    .map(|i| i.short().to_string())
                    .unwrap_or_else(|| "-".into()),
                u.members.len(),
                u.address
            );
        }
    }

    println!(
        "\nA unit's surface is a digest over its members' published surfaces, so an\n\
         edit private to one file in a package does not move the package. The\n\
         boundaries are read off the tree - a Go package is a directory, a Rust\n\
         crate is its root, a Kotlin source set is src/<name>/kotlin - so no\n\
         compiler was run to find them."
    );
}

/// Join an include against the directory it was written in, collapsing `.`
/// and `..` the way a filesystem would. `../uv-common.h` from `src/unix/core.c`
/// is `src/uv-common.h`.
fn join(dir: &str, name: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in dir.split('/').chain(name.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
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
    fn a_declaration_file_answers_an_import_of_the_module_it_declares() {
        // `./_re2` is `_re2.d.ts`, and stripping one extension leaves
        // `_re2.d`, which no import ever spells. re2's own `app/app.ts`
        // imports `./_re2`, the declaration file is right beside it, and the
        // scan called the import unresolved and the file unsound.
        let t = Tree::new("declaration-file");
        t.file("app/app.ts", "import {Info} from './_re2';\nexport const x = 1;\n");
        t.file("app/_re2.d.ts", "export interface Info { n: number }\n");
        let scanned = scan(&t.0);
        let app = scanned.iter().find(|s| s.rel.ends_with("app.ts")).unwrap();
        assert_eq!(
            app.cites,
            vec!["app/_re2.d.ts".to_string()],
            "{:?}",
            app.unresolved
        );
        assert!(app.unresolved.is_empty(), "{:?}", app.unresolved);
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
    fn an_ambiguous_name_cites_every_candidate_rather_than_guessing_one() {
        // Citing one would be a guess. Citing both is broader than what the
        // file reads, which costs a rebuild and cannot miss a change - the
        // same answer this resolver already gives for a Go package and for a
        // module that is a directory.
        let t = Tree::new("ambiguous");
        t.file("one/util.py", "def helper():\n    return 1\n");
        t.file("two/util.py", "def helper():\n    return 2\n");
        t.file("app.py", "import util\n\ndef go():\n    return util\n");
        let scanned = scan(&t.0);
        let app = scanned.iter().find(|s| s.rel == "app.py").unwrap();
        assert_eq!(
            app.cites,
            vec!["one/util.py".to_string(), "two/util.py".to_string()],
            "both candidates are cited: {:?}",
            app.unresolved
        );
        assert!(app.unresolved.is_empty());
        assert!(app.sound(), "over-citing keeps the file sound");
    }

    #[test]
    fn an_ambiguous_import_still_propagates_from_either_candidate() {
        // The reason over-citing is sound: a change to EITHER file the name
        // could have meant reaches the dependent. The one it does not read
        // costs a rebuild; the one it does read is never missed.
        let t = Tree::new("ambiguous-propagate");
        t.file("one/util.py", "def helper():\n    return 1\n");
        t.file("two/util.py", "def helper():\n    return 2\n");
        t.file("app.py", "import util\n\ndef go():\n    return util\n");

        let key_of = |t: &Tree| {
            let s = scan(&t.0);
            let published: BTreeMap<String, Identity> = s
                .iter()
                .map(|f| (f.rel.clone(), f.surface.published()))
                .collect();
            s.iter().find(|f| f.rel == "app.py").unwrap().key(&published)
        };
        let before = key_of(&t);

        t.file("two/util.py", "def helper(extra):\n    return 2\n");
        assert_ne!(
            before,
            key_of(&t),
            "a public change in either candidate must reach the dependent"
        );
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
        let mut unit_published = BTreeMap::new();
        unit_published.insert(unit_id(Language::Rust, "src"), hash_bytes(b"three"));
        let mut unit_keys = BTreeMap::new();
        unit_keys.insert(unit_id(Language::Rust, "src"), hash_bytes(b"four"));
        let r = Record {
            published,
            keys,
            unit_published,
            unit_keys,
        };
        let back = Record::parse(&r.render()).unwrap();
        assert_eq!(back.published.len(), 1);
        assert_eq!(back.keys.len(), 1);
        // The unit id holds a unit separator, not a tab, so it survives a
        // tab-delimited record.
        assert_eq!(back.unit_published.len(), 1);
        assert_eq!(back.unit_keys.len(), 1);
    }

    /// Group a scanned tree the way `run` does.
    fn grouped(root: &Path) -> Vec<Unit> {
        let scanned = scan(root);
        let index = Index::of(&scanned);
        let mut u = units(&scanned, &index);
        u.retain(|u| u.is_grouped());
        u
    }

    #[test]
    fn a_go_package_is_one_unit_and_not_three_files() {
        let t = Tree::new("unit-go");
        t.file("go.mod", "module github.com/example/app\n");
        t.file("transport/conn.go", "package transport\n\nfunc Dial() error {\n\treturn nil\n}\n");
        t.file("transport/frame.go", "package transport\n\nfunc Encode() []byte {\n\treturn nil\n}\n");
        t.file("transport/wire.go", "package transport\n\nfunc Flush() {}\n");
        let units = grouped(&t.0);
        assert_eq!(units.len(), 1, "{:?}", units.iter().map(|u| &u.address).collect::<Vec<_>>());
        assert_eq!(units[0].address, "transport");
        assert_eq!(units[0].members.len(), 3);
        assert_eq!(units[0].language.unit(), "package");
    }

    #[test]
    fn a_rust_crate_is_one_unit_however_many_modules_it_has() {
        let t = Tree::new("unit-rust");
        t.file("engine/src/lib.rs", "pub mod net;\npub fn go() {}\n");
        t.file("engine/src/net.rs", "pub fn open() {}\n");
        t.file("tool/src/main.rs", "fn main() {}\n");
        let mut units = grouped(&t.0);
        units.sort_by(|a, b| a.address.cmp(&b.address));
        assert_eq!(units.len(), 2, "two crate roots, two crates");
        assert_eq!(units[0].address, "engine/src");
        assert_eq!(units[0].members.len(), 2);
        assert_eq!(units[1].address, "tool/src");
    }

    #[test]
    fn a_rust_integration_test_is_its_own_crate() {
        // Cargo's rule, and the one a directory fallback got wrong: every file
        // in tests/ is compiled as a separate crate. Grouping them would key
        // 300 independent crates as one.
        let t = Tree::new("unit-rust-tests");
        t.file("engine/src/lib.rs", "pub fn go() {}\n");
        t.file("engine/tests/a_test.rs", "#[test]\nfn a() {}\n");
        t.file("engine/tests/b_test.rs", "#[test]\nfn b() {}\n");
        let scanned = scan(&t.0);
        let index = Index::of(&scanned);
        let all = units(&scanned, &index);
        let addresses: Vec<&str> = all.iter().map(|u| u.address.as_str()).collect();
        assert!(
            addresses.contains(&"engine/tests/a_test.rs")
                && addresses.contains(&"engine/tests/b_test.rs"),
            "each integration test is its own crate: {addresses:?}"
        );
        assert!(
            !addresses.contains(&"engine/tests"),
            "the directory is not a crate: {addresses:?}"
        );
    }

    #[test]
    fn a_kotlin_build_script_is_not_part_of_a_source_set() {
        // A .gradle.kts belongs to no source set and is compiled on its own.
        // The directory it sits in is not a Kotlin compilation boundary.
        let t = Tree::new("unit-kotlin-script");
        t.file("app/src/main/kotlin/com/example/A.kt", "package com.example\n\nfun a() {}\n");
        t.file("app/build.gradle.kts", "plugins {\n    kotlin(\"jvm\")\n}\n");
        let scanned = scan(&t.0);
        let index = Index::of(&scanned);
        let all = units(&scanned, &index);
        let addresses: Vec<&str> = all.iter().map(|u| u.address.as_str()).collect();
        assert!(addresses.contains(&"app/src/main/kotlin"), "{addresses:?}");
        assert!(
            addresses.contains(&"app/build.gradle.kts") || !addresses.contains(&"app"),
            "the script's directory must not become a source set: {addresses:?}"
        );
    }

    #[test]
    fn a_kotlin_source_set_is_the_unit_and_a_package_is_not() {
        // The Gradle convention IS the layout: <module>/src/<name>/kotlin. The
        // package directories below it are not compilation boundaries.
        let t = Tree::new("unit-kotlin");
        t.file("app/src/main/kotlin/com/example/A.kt", "package com.example\n\nfun a() {}\n");
        t.file("app/src/main/kotlin/com/example/deep/B.kt", "package com.example.deep\n\nfun b() {}\n");
        t.file("app/src/test/kotlin/com/example/T.kt", "package com.example\n\nfun t() {}\n");
        let mut units = grouped(&t.0);
        units.sort_by(|a, b| a.address.cmp(&b.address));
        assert_eq!(units.len(), 2, "main and test are two source sets");
        assert_eq!(units[0].address, "app/src/main/kotlin");
        assert_eq!(units[0].members.len(), 2, "the package below it is not a boundary");
        assert_eq!(units[1].address, "app/src/test/kotlin");
    }

    #[test]
    fn an_edit_private_to_one_file_does_not_move_its_package() {
        // Rung 4's point, with no compiler in it. The file moves; the unit
        // does not, because the unit's surface is over what its members
        // publish.
        let t = Tree::new("unit-propagate");
        t.file("go.mod", "module github.com/example/app\n");
        t.file(
            "transport/conn.go",
            "package transport\n\nfunc Dial() error {\n\treturn helper()\n}\n\nfunc helper() error {\n\treturn nil\n}\n",
        );
        t.file("transport/frame.go", "package transport\n\nfunc Encode() []byte {\n\treturn nil\n}\n");

        let surface_of = |t: &Tree| {
            let scanned = scan(&t.0);
            let index = Index::of(&scanned);
            let published: BTreeMap<String, Identity> = scanned
                .iter()
                .map(|s| (s.rel.clone(), s.surface.published()))
                .collect();
            let u = units(&scanned, &index);
            let one = u.iter().find(|u| u.address == "transport").unwrap();
            one.published(&published)
        };
        let before = surface_of(&t);

        // An unexported body. Go states visibility in the identifier.
        t.file(
            "transport/conn.go",
            "package transport\n\nfunc Dial() error {\n\treturn helper()\n}\n\nfunc helper() error {\n\treturn errNope\n}\n",
        );
        assert_eq!(before, surface_of(&t), "a private edit must not move the package");

        // An exported signature must.
        t.file(
            "transport/conn.go",
            "package transport\n\nfunc Dial(addr string) error {\n\treturn helper()\n}\n\nfunc helper() error {\n\treturn nil\n}\n",
        );
        assert_ne!(before, surface_of(&t), "an exported change must move the package");
    }

    #[test]
    fn a_unit_does_not_cite_itself() {
        // Every file in a package cites its siblings. Keeping those would put
        // the unit's own bytes in its key twice and call the second copy a
        // dependency.
        let t = Tree::new("unit-self");
        t.file("go.mod", "module github.com/example/app\n");
        t.file(
            "transport/conn.go",
            "package transport\n\nimport \"github.com/example/app/transport\"\n\nfunc Dial() error {\n\treturn nil\n}\n",
        );
        t.file("transport/frame.go", "package transport\n\nfunc Encode() []byte {\n\treturn nil\n}\n");
        let units = grouped(&t.0);
        assert_eq!(units.len(), 1);
        assert!(units[0].cites.is_empty(), "{:?}", units[0].cites);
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
