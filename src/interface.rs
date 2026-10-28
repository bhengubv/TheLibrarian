//! Interface extraction for native code.
//!
//! The thing the concept says does not exist, and the criterion that can still
//! kill this project. C has no module system and emits no artifact stating a
//! translation unit's public surface: a header is pasted in as text, and the
//! language offers nothing to compare.
//!
//! [Experiment 009](../experiments/009-translation-unit-identity/RESULT.md)
//! closed the cheaper directions. Hashing the exact preprocessed text of a unit
//! — the best available answer to *what does this unit read* — still rebuilds
//! all 49 units of a 49-unit program when a declaration nobody calls is added
//! to the shared header, because the new line genuinely is in every unit's
//! text. No refinement of *reads* crosses that. Only *uses* does.
//!
//! So this module asks a different question, per declaration:
//!
//! 1. **What does this header publish?** Each declaration gets its own identity,
//!    over its own subtree of the compiler's AST, with locations and ids removed
//!    so that moving a declaration does not change it.
//! 2. **Which of those does this unit use?** The unit's key cites only those,
//!    so a change to a declaration it never refers to does not reach it.
//!
//! That is `ijar` for native code, and it is principle 4: the compiler's own
//! view of the translation unit rather than a parser of our own, because a
//! second parser is a second opinion and the compiler's is the one that counts.
//!
//! ## Why clang's own "used" bit is not the answer
//!
//! A clang AST marks a function declaration `isUsed` in the unit that calls it.
//! That looks exactly like the relation this module needs, and taking it would
//! have been a silent disaster: the bit is set for functions and variables that
//! are *called or read*, and **not** for types. `area.c` depends on the layout
//! of `struct rect` and the `rect` declaration carries no `isUsed` at all, so a
//! field reordering would have moved no key and a stale object would have come
//! off the shelf. Principle 7's silent failure, handed to us by the compiler.
//!
//! The bit is worse than unhelpful, because it is also *contamination*: it
//! appears on `doubled` only in the dump of the one unit that calls it. A
//! declaration's published identity must be a property of the header, not of
//! whoever happened to read it, so [`OMIT`] drops every per-unit flag — and
//! [`published_consistently`] exists to check that the dropping worked.
//!
//! What is used is therefore over-approximated from names: every identifier
//! appearing anywhere in the unit's own declarations, closed transitively over
//! the declarations those name. Over-approximation costs a rebuild. The other
//! direction ships a wrong answer.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::identity::{hash_bytes, Identity, Work};
use crate::catalogue::Catalogue;
use crate::json::{self, Value};
use crate::units::Toolchain;

/// Keys dropped before a subtree is hashed.
///
/// Two kinds, and the distinction is the whole correctness argument:
///
/// - **Position** — `id` is a pointer and differs between runs of the same
///   input; `loc` and `range` are file offsets, so keeping them would make
///   reordering a header change every declaration in it. `previousDecl`,
///   `parentDeclContextId` and `ownedTagDecl` are ids in disguise.
/// - **Per-unit usage** — `isUsed` and `isReferenced` describe the unit being
///   compiled, not the declaration. Keeping them would make a header's
///   published surface depend on which `.c` file we read it from.
const OMIT: [&str; 8] = [
    "id",
    "loc",
    "range",
    "previousDecl",
    "parentDeclContextId",
    "ownedTagDecl",
    "isUsed",
    "isReferenced",
];

/// One declaration a project header publishes.
#[derive(Clone, Debug)]
pub struct Published {
    pub name: String,
    pub file: String,
    pub identity: Identity,
    /// Identifiers named anywhere inside it, for closing the use-set
    /// transitively. A declaration that mentions a type depends on that type.
    pub mentions: BTreeSet<String>,
}

/// Where extraction's time goes.
///
/// Experiment 010 reported extraction at 90% of a compile and named two causes
/// without separating them: a compiler process per question, and an AST
/// serialised as JSON. Those call for different fixes, so they are measured
/// apart. Guessing which one dominates is how experiment 007's 100x defect
/// survived as long as it did.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Phases {
    /// The compiler process: parsing the unit and writing its AST out.
    pub dump: u128,
    /// Reading that JSON back.
    pub parse: u128,
    /// Walking it, hashing declarations, closing the use-set.
    pub walk: u128,
}

impl Phases {
    /// What is ours rather than the compiler's. There is deliberately no
    /// `total()`: `UnitView::micros` is the measured whole, and two numbers
    /// that have to agree are a bug waiting to happen.
    pub fn ours(&self) -> u128 {
        self.parse + self.walk
    }
}

/// What the compiler sees when it reads one translation unit.
#[derive(Clone, Debug)]
pub struct UnitView {
    pub source: PathBuf,
    /// The unit's own declarations, hashed together. This is where a macro
    /// change lands: the expansion is already done, so `SCALE` becoming 3 is a
    /// different literal in this unit's own AST and nowhere else.
    pub own: Identity,
    /// Project declarations this unit uses, by name, each keyed on what the
    /// header published. Sorted.
    pub uses: Vec<(String, Identity)>,
    /// Everything the project headers published, used or not.
    pub published: BTreeMap<String, Published>,
    pub identity: Identity,
    pub canonical: String,
    /// Bytes of JSON the compiler produced to answer this. Part of the cost
    /// story, and the reason this is not the shipping design.
    pub dump_bytes: usize,
    pub micros: u128,
    pub phases: Phases,
}

/// Extract one unit's view: what it publishes and what it uses.
///
/// `project_root` separates the code being built from the toolchain's own
/// headers. Declarations from outside it are not hashed — the toolchain and SDK
/// versions in declared environment stand for that tree, which is the same bet
/// the C# path makes with the .NET SDK version.
pub fn view(
    source: &Path,
    toolchain: &Toolchain,
    project_root: &Path,
    machine: Option<Identity>,
) -> io::Result<UnitView> {
    let start = Instant::now();
    let mut phases = Phases::default();
    let dump = Command::new(&toolchain.cc)
        .args(&toolchain.flags)
        .arg("-Xclang")
        .arg("-ast-dump=json")
        .arg("-fsyntax-only")
        .arg(source)
        .output()?;
    if !dump.status.success() {
        let text = String::from_utf8_lossy(&dump.stderr);
        let first = text.lines().next().unwrap_or("no output").trim();
        return Err(io::Error::other(format!(
            "the compiler would not describe {}: {}",
            source.display(),
            first.chars().take(120).collect::<String>()
        )));
    }
    phases.dump = start.elapsed().as_micros();
    let dump_bytes = dump.stdout.len();
    let parse_start = Instant::now();
    let text = String::from_utf8(dump.stdout)
        .map_err(|_| io::Error::other("the AST dump was not UTF-8"))?;
    let root = json::parse(&text).map_err(|e| {
        // A dump we cannot read is a question we cannot answer, and the answer
        // to a question we cannot answer is never "unchanged".
        io::Error::other(format!("could not read the AST dump: {e}"))
    })?;

    phases.parse = parse_start.elapsed().as_micros();
    let walk_start = Instant::now();

    let decls = root
        .get("inner")
        .and_then(|v| v.as_array())
        .ok_or_else(|| io::Error::other("the AST dump has no declarations"))?;

    let root_canonical = resolve(project_root)?;
    let source_canonical = resolve(source)?;

    let mut published: BTreeMap<String, Published> = BTreeMap::new();
    let mut own_stream = String::new();
    let mut own_names: BTreeSet<String> = BTreeSet::new();
    // clang writes loc.file only when it changes, so a node without one is in
    // the same file as the node before it. Forgetting this attributes a whole
    // header to whatever was declared before it.
    let mut current: Option<String> = None;
    let mut resolved: BTreeMap<String, Option<PathBuf>> = BTreeMap::new();

    for decl in decls {
        if let Some(file) = decl.get("loc").and_then(|l| l.str_at("file")) {
            current = Some(file.to_string());
        }
        let Some(file) = current.as_deref() else {
            continue; // compiler builtins, before any file is named
        };
        let full = match resolved.get(file) {
            Some(p) => p.clone(),
            None => {
                let p = resolve(Path::new(file)).ok();
                resolved.insert(file.to_string(), p.clone());
                p
            }
        };
        let Some(full) = full else { continue };

        if full == source_canonical {
            own_stream.push_str(&canonical(decl)?);
            own_stream.push('\n');
            identifiers(decl, &mut own_names)?;
            continue;
        }
        if !full.starts_with(&root_canonical) {
            continue; // the toolchain's own headers, covered by declared environment
        }

        let Some(name) = decl.str_at("name") else {
            // An unnamed declaration in a project header cannot be cited, so it
            // cannot be excluded from anybody's key either.
            return Err(io::Error::other(format!(
                "an unnamed {} in {file} cannot be published, so {} cannot be keyed precisely",
                decl.str_at("kind").unwrap_or("declaration"),
                source.display()
            )));
        };
        let body = canonical(decl)?;
        let mut mentions = BTreeSet::new();
        identifiers(decl, &mut mentions)?;
        // A name can be declared more than once in a header. Fold the
        // redeclarations together rather than letting the last one win.
        let entry = published.entry(name.to_string()).or_insert_with(|| Published {
            name: name.to_string(),
            file: file.replace('\\', "/"),
            identity: hash_bytes(b""),
            mentions: BTreeSet::new(),
        });
        entry.identity = hash_bytes(format!("{}{}", entry.identity.full(), body).as_bytes());
        entry.mentions.extend(mentions);
    }

    // Close the use-set: a declaration this unit uses may itself name another,
    // and a change to that one reaches this unit through the first. Missing
    // this would be a false negative, which is the failure that matters.
    let mut used: BTreeSet<String> = own_names
        .iter()
        .filter(|n| published.contains_key(*n))
        .cloned()
        .collect();
    loop {
        let mut added = false;
        for name in used.clone() {
            if let Some(p) = published.get(&name) {
                for m in &p.mentions {
                    if published.contains_key(m) && used.insert(m.clone()) {
                        added = true;
                    }
                }
            }
        }
        if !added {
            break;
        }
    }

    let own = hash_bytes(own_stream.as_bytes());
    let uses: Vec<(String, Identity)> = used
        .iter()
        .map(|n| (n.clone(), published[n].identity.clone()))
        .collect();

    let mut work = Work::new(format!("{} -c {}", toolchain.cc, rel(source)));
    work.input(format!("{} (declarations)", rel(source)), own.clone());
    for (name, identity) in &uses {
        work.cites(name.clone(), identity.clone());
    }
    work.environment("unit.scheme", "declarations");
    work.environment("cc", toolchain.cc.clone());
    work.environment("cc.version", toolchain.version());
    work.environment("cc.flags", toolchain.flags.join(" "));
    if let Some(m) = machine {
        work.machine(m);
    }

    phases.walk = walk_start.elapsed().as_micros();

    Ok(UnitView {
        source: source.to_path_buf(),
        own,
        uses,
        published,
        identity: work.identity(),
        canonical: work.canonical(),
        dump_bytes,
        micros: start.elapsed().as_micros(),
        phases,
    })
}

/// Where a unit's key came from.
#[derive(Clone, Debug)]
pub struct Keyed {
    pub identity: Identity,
    /// True when the key came from the fingerprint index and no compiler ran.
    pub remembered: bool,
    pub micros: u128,
    /// Absent on a remembered key: there was no AST to describe.
    pub view: Option<UnitView>,
}

/// A cheap fingerprint of everything the key is derived from.
///
/// [`view`] costs a compiler process, and
/// [experiment 010](../experiments/010-native-interface-extraction/RESULT.md)
/// measured that at 90% of a compile — so no hit rate paid. The decomposition
/// said why, and it was not what the plan expected: parsing alone is 84% of a
/// compile on these units, serialising the AST is 10% of extraction, and most
/// of the parse is starting the process. There is no implementation trick that
/// makes asking the compiler cheap.
///
/// So stop asking it. The key is a deterministic function of the bytes it was
/// derived from, which [gate 0](../experiments/010-native-interface-extraction/RESULT.md)
/// checks on every run, so a hash of exactly those bytes determines it. Same
/// fingerprint, same key, no compiler.
///
/// **Deliberately over-broad.** Every project header is included, not only the
/// ones this unit includes, because finding out which ones it includes costs a
/// compiler process and that is the cost being avoided. The consequence is
/// honest and should be stated rather than discovered: editing any project
/// header invalidates every unit's fingerprint, so the first build after a
/// header change pays full extraction for every unit. That is the case where
/// the saving is in the rebuilds avoided rather than in the asking.
/// Every project header, hashed once.
///
/// Shared by every unit in a build, so computing it per unit would make the
/// cheap path O(units × headers) — the wrong shape for a tree with thousands of
/// headers, even though it is invisible on a tree with two.
#[derive(Clone, Debug)]
pub struct Headers {
    pub digest: Identity,
    pub count: usize,
}

pub fn headers_of(project_root: &Path) -> io::Result<Headers> {
    let mut found = Vec::new();
    collect_headers(project_root, &mut found)?;
    // Sorted, so the order the filesystem hands them over cannot change the
    // answer. The same rule the identity stream follows.
    found.sort();
    let mut stream = String::from("librarian-project-headers-v1\n");
    for header in &found {
        stream.push_str(&rel(header));
        stream.push('\t');
        stream.push_str(hash_bytes(&std::fs::read(header)?).full());
        stream.push('\n');
    }
    Ok(Headers {
        digest: hash_bytes(stream.as_bytes()),
        count: found.len(),
    })
}

pub fn fingerprint(
    source: &Path,
    toolchain: &Toolchain,
    headers: &Headers,
    machine: &Option<Identity>,
) -> io::Result<Identity> {
    let mut stream = String::from("librarian-unit-fingerprint-v1\n");
    stream.push_str("cc\t");
    stream.push_str(&toolchain.cc);
    stream.push('\n');
    stream.push_str("cc.version\t");
    stream.push_str(&toolchain.version());
    stream.push('\n');
    stream.push_str("cc.flags\t");
    stream.push_str(&toolchain.flags.join(" "));
    stream.push('\n');
    stream.push_str("machine\t");
    stream.push_str(match machine {
        Some(m) => m.full(),
        None => "unmeasured",
    });
    stream.push('\n');
    stream.push_str("source\t");
    stream.push_str(&rel(source));
    stream.push('\t');
    stream.push_str(hash_bytes(&std::fs::read(source)?).full());
    stream.push('\n');
    stream.push_str("headers\t");
    stream.push_str(headers.digest.full());
    stream.push('\n');
    Ok(hash_bytes(stream.as_bytes()))
}

fn collect_headers(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_headers(&path, out)?;
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("h") | Some("hh") | Some("hpp") | Some("inc")
        ) {
            out.push(path);
        }
    }
    Ok(())
}

/// A unit's key, from the fingerprint index when the bytes have not moved and
/// from the compiler when they have.
pub fn key(
    source: &Path,
    toolchain: &Toolchain,
    project_root: &Path,
    headers: &Headers,
    machine: Option<Identity>,
    catalogue: Option<&Catalogue>,
) -> io::Result<Keyed> {
    let start = Instant::now();
    if let Some(cat) = catalogue {
        let print = fingerprint(source, toolchain, headers, &machine)?;
        if let Some(identity) = cat.noted(FINGERPRINTS, &print) {
            return Ok(Keyed {
                identity,
                remembered: true,
                micros: start.elapsed().as_micros(),
                view: None,
            });
        }
        let view = view(source, toolchain, project_root, machine)?;
        // Written after the derivation, so an interrupted run leaves no note
        // pointing at a key nobody computed.
        cat.note(FINGERPRINTS, &print, &view.identity)?;
        return Ok(Keyed {
            identity: view.identity.clone(),
            remembered: false,
            micros: start.elapsed().as_micros(),
            view: Some(view),
        });
    }
    let view = view(source, toolchain, project_root, machine)?;
    Ok(Keyed {
        identity: view.identity.clone(),
        remembered: false,
        micros: start.elapsed().as_micros(),
        view: Some(view),
    })
}

/// The index `note`/`noted` kind. Named so a future second index cannot
/// collide with it by accident.
const FINGERPRINTS: &str = "unit-fingerprints";

/// Check that a declaration's published identity is a property of the header
/// and not of whoever read it.
///
/// This is the gate the whole mechanism rests on. If `rect` hashes differently
/// depending on which `.c` file the compiler was asked about, then "what this
/// header publishes" is not a thing and nothing above it means anything.
///
/// Returns the names that disagreed, with the identities seen.
pub fn published_consistently(views: &[UnitView]) -> Vec<(String, Vec<String>)> {
    let mut seen: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for v in views {
        for (name, p) in &v.published {
            seen.entry(name.clone())
                .or_default()
                .insert(p.identity.short().to_string());
        }
    }
    seen.into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|(name, ids)| (name, ids.into_iter().collect()))
        .collect()
}

/// A deterministic rendering of a subtree, with position and per-unit usage
/// removed. See [`OMIT`] for why each omission is there.
pub fn canonical(node: &Value) -> io::Result<String> {
    let mut out = String::new();
    render(node, &mut out)?;
    Ok(out)
}

fn render(node: &Value, out: &mut String) -> io::Result<()> {
    match node {
        Value::Object(fields) => {
            out.push('(');
            for (key, value) in fields {
                if OMIT.contains(&key.as_str()) {
                    continue;
                }
                // The net under the list above. A clang AST spells pointers as
                // "0x7ff...", and they differ between two runs of the same
                // input, so any key holding one is an identifier of a memory
                // location rather than content.
                //
                // Named keys were not enough. `referencedMemberDecl` holds one
                // and is not on the list, so the two units in the Collection
                // that reach a struct field through `->` had keys that changed
                // on every run - which the pattern table showed as those two
                // units moving for a change to a comment. An omission list is
                // a list of the addresses we thought of.
                if value.as_str().map(is_address).unwrap_or(false) {
                    continue;
                }
                if key == "referencedDecl" {
                    // The target by name, never by id: the id is an address.
                    out.push_str("ref=");
                    out.push_str(value.str_at("name").unwrap_or("?"));
                    out.push(' ');
                    continue;
                }
                out.push_str(key);
                out.push('=');
                render(value, out)?;
                out.push(' ');
            }
            out.push(')');
        }
        Value::Array(items) => {
            out.push('[');
            for item in items {
                render(item, out)?;
                out.push(' ');
            }
            out.push(']');
        }
        Value::String(s) => {
            check_spelling(s)?;
            out.push('"');
            out.push_str(s);
            out.push('"');
        }
        Value::Number(n) => out.push_str(n),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Null => out.push_str("null"),
    }
    Ok(())
}

/// A clang AST node identifier: a pointer, printed.
fn is_address(s: &str) -> bool {
    s.len() > 2
        && s.starts_with("0x")
        && s[2..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Some type spellings carry a source position inside them, which would put
/// back exactly what dropping `loc` took out.
fn check_spelling(s: &str) -> io::Result<()> {
    if s.contains("(unnamed at") || s.contains("(anonymous at") {
        return Err(io::Error::other(format!(
            "a type is spelled with its source position in it ({s}), so its identity \
             would move when the file above it changed"
        )));
    }
    Ok(())
}

/// Every identifier named anywhere in a subtree.
///
/// Deliberately generous. A type reference in a clang AST is a string —
/// `"const struct rect *"` — with no link to the declaration, so names are all
/// there is to go on. Splitting the string and keeping every word can only add
/// declarations to a unit's key, which costs a rebuild. Missing one serves a
/// stale artifact.
pub fn identifiers(node: &Value, out: &mut BTreeSet<String>) -> io::Result<()> {
    match node {
        Value::Object(fields) => {
            for (key, value) in fields {
                match key.as_str() {
                    "name" => {
                        if let Some(s) = value.as_str() {
                            out.insert(s.to_string());
                        }
                    }
                    "qualType" | "desugaredQualType" => {
                        if let Some(s) = value.as_str() {
                            check_spelling(s)?;
                            words(s, out);
                        }
                    }
                    _ => {}
                }
                // Everything is walked except loc and range, which hold file
                // names and offsets rather than identifiers. `referencedDecl`
                // in particular must be walked: its `name` is the whole point.
                if !matches!(key.as_str(), "loc" | "range") {
                    identifiers(value, out)?;
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                identifiers(item, out)?;
            }
        }
        Value::String(s) => check_spelling(s)?,
        _ => {}
    }
    Ok(())
}

fn words(text: &str, out: &mut BTreeSet<String>) {
    let mut current = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            current.push(c);
        } else if !current.is_empty() {
            out.insert(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.insert(current);
    }
}

/// Paths come out of the dump as the compiler was given them — relative for
/// project headers, absolute for the toolchain's — so they are resolved before
/// being compared against the project root.
fn resolve(path: &Path) -> io::Result<PathBuf> {
    path.canonicalize()
}

fn rel(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(text: &str) -> Value {
        json::parse(text).expect("test fixture should parse")
    }

    #[test]
    fn positions_are_dropped_so_moving_a_declaration_is_free() {
        let early = node(
            r#"{"kind":"FunctionDecl","loc":{"offset":10,"line":2,"col":5},
                "range":{"begin":{"offset":10},"end":{"offset":40}},
                "name":"f","type":{"qualType":"int (int)"}}"#,
        );
        let late = node(
            r#"{"kind":"FunctionDecl","loc":{"offset":900,"line":40,"col":5},
                "range":{"begin":{"offset":900},"end":{"offset":930}},
                "name":"f","type":{"qualType":"int (int)"}}"#,
        );
        assert_eq!(canonical(&early).unwrap(), canonical(&late).unwrap());
    }

    #[test]
    fn an_address_never_reaches_the_hash() {
        let a = node(r#"{"id":"0xaaa","kind":"FunctionDecl","name":"f"}"#);
        let b = node(r#"{"id":"0xbbb","kind":"FunctionDecl","name":"f"}"#);
        assert_eq!(canonical(&a).unwrap(), canonical(&b).unwrap());
        assert!(!canonical(&a).unwrap().contains("0xaaa"));
    }

    #[test]
    fn the_per_unit_used_flag_is_dropped() {
        // clang marks a header's static inline as isUsed in the dump of the one
        // unit that calls it. Keeping it would make the header's published
        // surface depend on who read it.
        let plain = node(r#"{"kind":"FunctionDecl","name":"doubled","inline":true}"#);
        let used = node(
            r#"{"kind":"FunctionDecl","name":"doubled","isUsed":true,"inline":true}"#,
        );
        assert_eq!(canonical(&plain).unwrap(), canonical(&used).unwrap());
    }

    #[test]
    fn an_address_under_a_key_we_never_thought_of_is_still_dropped() {
        // referencedMemberDecl is the one that got through. The test is written
        // against a made-up key, because the point is that the rule does not
        // depend on having listed the right names.
        let a = node(r#"{"kind":"MemberExpr","name":"w","someFutureDeclRef":"0x1f3a2b0"}"#);
        let b = node(r#"{"kind":"MemberExpr","name":"w","someFutureDeclRef":"0x7ffdead"}"#);
        assert_eq!(canonical(&a).unwrap(), canonical(&b).unwrap());
        assert!(!canonical(&a).unwrap().contains("0x"));
    }

    #[test]
    fn a_member_access_is_stable_between_runs() {
        // `r->w` in two runs of the same input, which is what broke.
        let run1 = node(
            r#"{"kind":"MemberExpr","name":"w","isArrow":true,
                "referencedMemberDecl":"0x21da1c0c418"}"#,
        );
        let run2 = node(
            r#"{"kind":"MemberExpr","name":"w","isArrow":true,
                "referencedMemberDecl":"0x255000c0418"}"#,
        );
        assert_eq!(canonical(&run1).unwrap(), canonical(&run2).unwrap());
        assert!(canonical(&run1).unwrap().contains("isArrow"));
        assert!(canonical(&run1).unwrap().contains("\"w\""));
    }

    #[test]
    fn what_an_address_looks_like() {
        assert!(is_address("0x1f3a2b0"));
        assert!(is_address("0xABC"));
        assert!(!is_address("0x"));
        assert!(!is_address("rect"));
        assert!(!is_address("0xzz"));
        // A hex-looking name is not an address unless it is spelled like one.
        assert!(!is_address("deadbeef"));
    }

    #[test]
    fn a_real_change_still_changes_the_rendering() {
        let before = node(r#"{"kind":"FunctionDecl","name":"f","type":{"qualType":"int (int)"}}"#);
        let after = node(r#"{"kind":"FunctionDecl","name":"f","type":{"qualType":"long (int)"}}"#);
        assert_ne!(canonical(&before).unwrap(), canonical(&after).unwrap());
    }

    #[test]
    fn a_reordered_struct_is_a_different_declaration() {
        let wh = node(
            r#"{"kind":"RecordDecl","name":"rect","inner":[
                 {"kind":"FieldDecl","name":"w"},{"kind":"FieldDecl","name":"h"}]}"#,
        );
        let hw = node(
            r#"{"kind":"RecordDecl","name":"rect","inner":[
                 {"kind":"FieldDecl","name":"h"},{"kind":"FieldDecl","name":"w"}]}"#,
        );
        assert_ne!(
            canonical(&wh).unwrap(),
            canonical(&hw).unwrap(),
            "field order is layout, and layout reaches every unit that reads a field"
        );
    }

    #[test]
    fn a_reference_is_rendered_by_name_not_by_address() {
        let a = node(r#"{"kind":"DeclRefExpr","referencedDecl":{"id":"0x1","name":"doubled"}}"#);
        let b = node(r#"{"kind":"DeclRefExpr","referencedDecl":{"id":"0x9","name":"doubled"}}"#);
        assert_eq!(canonical(&a).unwrap(), canonical(&b).unwrap());
        assert!(canonical(&a).unwrap().contains("ref=doubled"));
    }

    #[test]
    fn a_type_spelled_with_its_position_is_refused() {
        let anon = node(
            r#"{"kind":"VarDecl","name":"v",
                "type":{"qualType":"struct (unnamed at shape.h:12:1)"}}"#,
        );
        let err = canonical(&anon).unwrap_err().to_string();
        assert!(err.contains("source position"), "{err}");
    }

    #[test]
    fn identifiers_come_from_names_and_from_type_spellings() {
        let n = node(
            r#"{"kind":"FunctionDecl","name":"rect_area",
                "type":{"qualType":"int (const struct rect *)"},
                "inner":[{"kind":"ParmVarDecl","name":"r",
                          "type":{"qualType":"const struct rect *"}}]}"#,
        );
        let mut found = BTreeSet::new();
        identifiers(&n, &mut found).unwrap();
        for want in ["rect_area", "rect", "r", "int", "const", "struct"] {
            assert!(found.contains(want), "missing {want} in {found:?}");
        }
    }

    #[test]
    fn identifiers_reach_a_referenced_declarations_name() {
        let n = node(
            r#"{"kind":"CallExpr","inner":[
                 {"kind":"DeclRefExpr","referencedDecl":{"id":"0x1","name":"doubled"}}]}"#,
        );
        let mut found = BTreeSet::new();
        identifiers(&n, &mut found).unwrap();
        assert!(found.contains("doubled"), "{found:?}");
    }

    #[test]
    fn words_splits_a_type_spelling() {
        let mut out = BTreeSet::new();
        words("const struct rect *[4]", &mut out);
        assert!(out.contains("const") && out.contains("struct") && out.contains("rect"));
        assert!(out.contains("4"));
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("librarian-interface-{name}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("include")).unwrap();
            std::fs::create_dir_all(dir.join("src")).unwrap();
            std::fs::write(dir.join("include/shape.h"), "int f(void);\n").unwrap();
            std::fs::write(dir.join("src/a.c"), "#include \"shape.h\"\nint f(void){return 1;}\n")
                .unwrap();
            Scratch(dir)
        }
        fn print(&self, tc: &Toolchain) -> Identity {
            let headers = headers_of(&self.0).unwrap();
            fingerprint(&self.0.join("src/a.c"), tc, &headers, &None).unwrap()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fake_cc() -> Toolchain {
        // A compiler that is not there. `version()` reports "unknown" rather
        // than failing, so the fingerprint is computable without one — which is
        // the whole point of the fingerprint.
        Toolchain::new("no-such-compiler", vec!["-std=c17".into()])
    }

    #[test]
    fn the_same_bytes_fingerprint_the_same() {
        let s = Scratch::new("same");
        let tc = fake_cc();
        assert_eq!(s.print(&tc), s.print(&tc));
    }

    #[test]
    fn changing_the_unit_changes_the_fingerprint() {
        let s = Scratch::new("unit");
        let tc = fake_cc();
        let before = s.print(&tc);
        std::fs::write(s.0.join("src/a.c"), "#include \"shape.h\"\nint f(void){return 2;}\n")
            .unwrap();
        assert_ne!(before, s.print(&tc));
    }

    #[test]
    fn changing_any_project_header_changes_the_fingerprint() {
        // Over-broad on purpose: this header is not even included by the unit.
        // Narrowing it would cost a compiler process, which is the cost being
        // avoided, so the first build after any header edit pays full price.
        let s = Scratch::new("header");
        let tc = fake_cc();
        let before = s.print(&tc);
        std::fs::write(s.0.join("include/other.h"), "/* new */\n").unwrap();
        assert_ne!(before, s.print(&tc));
    }

    #[test]
    fn changing_the_flags_changes_the_fingerprint() {
        let s = Scratch::new("flags");
        let before = s.print(&fake_cc());
        let other = Toolchain::new("no-such-compiler", vec!["-std=c11".into()]);
        assert_ne!(before, s.print(&other));
    }

    #[test]
    fn the_machine_is_part_of_the_fingerprint() {
        let s = Scratch::new("machine");
        let tc = fake_cc();
        let unmeasured = s.print(&tc);
        let headers = headers_of(&s.0).unwrap();
        let measured =
            fingerprint(&s.0.join("src/a.c"), &tc, &headers, &Some(hash_bytes(b"uncapped")))
                .unwrap();
        assert_ne!(unmeasured, measured);
    }

    #[test]
    fn a_missing_source_is_an_error_not_a_fingerprint() {
        let s = Scratch::new("missing");
        let tc = fake_cc();
        let headers = headers_of(&s.0).unwrap();
        assert!(fingerprint(&s.0.join("src/gone.c"), &tc, &headers, &None).is_err());
    }

    #[test]
    fn header_collection_finds_headers_at_any_depth() {
        let s = Scratch::new("depth");
        std::fs::create_dir_all(s.0.join("include/deep/deeper")).unwrap();
        std::fs::write(s.0.join("include/deep/deeper/x.h"), "int g(void);\n").unwrap();
        std::fs::write(s.0.join("include/not-a-header.txt"), "ignored\n").unwrap();
        let mut found = Vec::new();
        collect_headers(&s.0, &mut found).unwrap();
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert!(names.contains(&"shape.h".to_string()));
        assert!(names.contains(&"x.h".to_string()));
        assert!(!names.iter().any(|n| n.ends_with(".txt")));
    }

    #[test]
    fn published_consistency_notices_a_disagreement() {
        // Hand-built, because the point is to prove the gate fires.
        let mut a = BTreeMap::new();
        a.insert(
            "rect".to_string(),
            Published {
                name: "rect".into(),
                file: "include/shape.h".into(),
                identity: hash_bytes(b"one"),
                mentions: BTreeSet::new(),
            },
        );
        let mut b = BTreeMap::new();
        b.insert(
            "rect".to_string(),
            Published {
                name: "rect".into(),
                file: "include/shape.h".into(),
                identity: hash_bytes(b"two"),
                mentions: BTreeSet::new(),
            },
        );
        let views = [stub(a), stub(b)];
        let bad = published_consistently(&views);
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].0, "rect");
        assert_eq!(bad[0].1.len(), 2);
    }

    #[test]
    fn published_consistency_is_quiet_when_they_agree() {
        let mut m = BTreeMap::new();
        m.insert(
            "rect".to_string(),
            Published {
                name: "rect".into(),
                file: "include/shape.h".into(),
                identity: hash_bytes(b"same"),
                mentions: BTreeSet::new(),
            },
        );
        let views = [stub(m.clone()), stub(m)];
        assert!(published_consistently(&views).is_empty());
    }

    fn stub(published: BTreeMap<String, Published>) -> UnitView {
        UnitView {
            source: PathBuf::from("src/x.c"),
            own: hash_bytes(b"own"),
            uses: Vec::new(),
            published,
            identity: hash_bytes(b"key"),
            canonical: String::new(),
            dump_bytes: 0,
            micros: 0,
            phases: Phases::default(),
        }
    }
}
