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
//! ## One rule, and clang spells it three ways
//!
//! `isUsed` is the first and smallest case of something general: **a reading
//! unit can cause nodes to appear in a header's subtree.** C only ever does it
//! with flags. C++ does it structurally, and
//! [experiment 015](../experiments/015-cpp/RESULT.md) found all three by
//! running the gate rather than by reading clang's documentation:
//!
//! | What the reader causes | How clang marks it | Dropped by |
//! | --- | --- | --- |
//! | a flag on a declaration it used | `isUsed`, `isReferenced` | [`OMIT`] |
//! | a template instantiation | nothing — a child with template arguments | [`is_instantiation`] |
//! | a special member it needed | `isImplicit` | [`is_synthesised`] |
//!
//! Each is safe to drop for the same reason: what is dropped is derived from
//! what is kept. An instantiation is the pattern plus its arguments, and the
//! pattern is hashed. A synthesised copy constructor is a function of the
//! class's fields and bases, and those are hashed. Nothing the author wrote is
//! in any of the three.
//!
//! What is used is therefore over-approximated from names: every identifier
//! appearing anywhere in the unit's own declarations, closed transitively over
//! the declarations those name. Over-approximation costs a rebuild. The other
//! direction ships a wrong answer.
//!
//! ## What a declaration is called, which is not the same as its `name`
//!
//! A unit cites what it uses **by name**, so a declaration this walk cannot
//! name is a declaration nobody can cite. Clang's `name` field is not that
//! name, in two directions, and both were found by pointing the mechanism at
//! libuv in [experiment 017](../experiments/017-parse-against-compile/RESULT.md)
//! rather than by reading C:
//!
//! - **A tag can have no name of its own and still be nameable.**
//!   `typedef union { ... } uv_cond_t;` is the commonest struct idiom in C and
//!   produces an unnamed `RecordDecl` followed by the `TypedefDecl` that names
//!   it. Clang states the relation itself, as `ownedTagDecl`, so
//!   [`typedef_owners`] takes it from the compiler instead of pairing them by
//!   position. 26 of libuv's published declarations are this shape, and the
//!   walk refused the whole library over the first of them.
//! - **A name can be published and still be uncitable.** An enum is published
//!   under its tag, and *nothing refers to an enum by its tag*: a unit writes
//!   `UV_HANDLE_CLOSING`, and clang reports that reference as an
//!   `EnumConstantDecl` named `UV_HANDLE_CLOSING` whose type is plain `int`.
//!   The enum's own name appears nowhere in the reading unit. So the enum was
//!   published, nobody cited it, and **changing a constant's value moved no
//!   unit's key while the object bytes changed** — measured, not reasoned, on a
//!   two-file fixture. That is principle 7's silent failure, shipped, and it
//!   survived because every program in the Collection is enum-free.
//!
//! So a declaration is published under **every** name a unit could write to
//! reach it: its own, the typedef's if it has none, and each of its
//! enumerators'. [`publish_names`] is that list, and the refusal now fires only
//! when the list is empty.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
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
/// - **Work not yet done** — `needsImplicit` and `needsOverloadResolution` sit
///   inside a C++ class's `definitionData` and say whether *this* compilation
///   has got round to synthesising a special member. They flip the moment some
///   unit makes the compiler declare one, so they are the same per-unit fact in
///   a less obvious place: `Rect`'s `copyCtor.needsImplicit` was true in the
///   four units that take a `const Rect&` and absent in the one that
///   constructs one. Only `needsImplicit` was observed differing;
///   `needsOverloadResolution` is dropped on the identical argument rather than
///   waiting for a fixture that trips it.
///
/// This list is a list of the facts we have caught, which is why
/// [`published_consistently`] is a gate and not a comment. Every name here but
/// the first three was added because a measurement failed, and the next one
/// will be too.
const OMIT: [&str; 10] = [
    "id",
    "loc",
    "range",
    "previousDecl",
    "parentDeclContextId",
    "ownedTagDecl",
    "isUsed",
    "isReferenced",
    "needsImplicit",
    "needsOverloadResolution",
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

/// Close a unit's use-set over what the headers published.
///
/// DECLARED ONCE BECAUSE IT IS THE CORRECTNESS OF THE WHOLE SCHEME, and it was
/// written out twice - here and in `crate::libclang::view` - with a third
/// caller now wanting it: a key rebuilt from per-header surfaces instead of
/// from a parse of the unit. Three copies of a transitive closure is three
/// chances for one of them to stop closing.
///
/// A unit's own declarations name things; some of those names are published by
/// a project header; and a published declaration NAMES THINGS OF ITS OWN. A
/// unit that uses `uv_loop_t` depends on `struct uv_loop_s` whether or not it
/// ever writes that name, so the set is closed until it stops growing.
///
/// Over-approximated from names, deliberately. `interface.rs`'s own argument:
/// clang's `isUsed` bit is not this relation, because it is absent on types,
/// and over-approximation costs a rebuild where under-approximation ships a
/// wrong answer.
pub fn close_use_set(
    own_names: &BTreeSet<String>,
    published: &BTreeMap<String, Published>,
) -> BTreeSet<String> {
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
    used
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
    /// Every identifier this unit's OWN declarations name, before any filtering
    /// against what the headers published.
    ///
    /// Carried because it is what a key rebuilt from per-header surfaces needs
    /// and cannot derive: the use-set has to be closed again against the NEW
    /// surfaces, since a header can newly publish a name this unit was already
    /// writing. Keeping only the names that were published last time would miss
    /// exactly that, and miss it silently.
    pub own_names: BTreeSet<String>,
    /// Everything the project headers published, used or not.
    pub published: BTreeMap<String, Published>,
    /// Every project file this unit actually read, from the compiler's own
    /// dependency output, relative to the project root and sorted.
    ///
    /// Not derivable from `published`, and the difference is a missed change.
    /// A header that contains only macros publishes no declaration, so it never
    /// appears there — and `src/uv-common.h` changing a buffer size is a real
    /// libuv commit. The expansion lands in this unit's `own` stream, so the
    /// key moves; but a fingerprint that did not cover that header would hit,
    /// and the moved key would never be computed.
    pub reads: Vec<String>,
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
    // The dependency list rides along with the AST: one process, both answers.
    // Asked for in a scratch file named after this unit's own path, so two
    // units derived at once on different threads cannot overwrite each other's
    // closure — a race that would show up as a wrong fingerprint rather than
    // as an error.
    let depfile = std::env::temp_dir().join(format!(
        "librarian-dep-{}.d",
        hash_bytes(rel(source).as_bytes()).short()
    ));
    let dump = Command::new(&toolchain.cc)
        .args(&toolchain.flags)
        .args(toolchain.depfile_flags(&depfile))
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
    let project = resolve(project_root)?;
    let reads = read_closure(&depfile, &project)?;
    let _ = std::fs::remove_file(&depfile);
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

    let mut scope = Scope {
        root: project.clone(),
        source: resolve(source)?,
        source_name: source.to_path_buf(),
        published: BTreeMap::new(),
        own_stream: String::new(),
        own_names: BTreeSet::new(),
        current: None,
        resolved: BTreeMap::new(),
    };
    scope.walk(decls)?;
    let Scope {
        published,
        own_stream,
        own_names,
        ..
    } = scope;

    let used = close_use_set(&own_names, &published);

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
        own_names,
        reads,
        uses,
        published,
        identity: work.identity(),
        canonical: work.canonical(),
        dump_bytes,
        micros: start.elapsed().as_micros(),
        phases,
    })
}

/// Declaration kinds that are a *scope* rather than a declaration of
/// substance, and are therefore walked through rather than published.
///
/// C needed neither of these and the walk was one flat loop over the dump's
/// top level. C++ broke that immediately: every declaration a real C++ header
/// publishes sits inside a namespace, so a flat walk published `shape` — one
/// identity over the whole header — and every unit cited it. A comment added
/// anywhere in the namespace moved every unit, which is the precision of
/// hashing the whole file, reached by a more expensive route.
///
/// `extern "C" { }` is here for the same reason and is the commoner case in
/// practice: it is how a C header is made includable from C++, so a project
/// that has one at all has one around nearly every declaration.
///
/// A class is deliberately **not** in this list. Descending into it would
/// publish members separately, and a member is not separable: adding a private
/// field changes the object's layout and adding any virtual function changes
/// its vtable, so every member is part of what the class publishes. That is
/// the ceiling [VERDICT-2](../docs/VERDICT-2.md) predicted for C++ and it is a
/// property of the language rather than of this walk.
const TRANSPARENT: [&str; 2] = ["NamespaceDecl", "LinkageSpecDecl"];

/// Is this node a comment rather than a declaration?
///
/// **A comment is not a declaration, and C++ is where that stopped being
/// a pedantic distinction.** Clang writes a documentation comment into the
/// dump as a `FullComment` tree. Most of them hang off the declaration they
/// document; one that documents nothing a declaration follows - a file
/// header comment, a note before a closing brace - is a top-level node of
/// its own, and the walk met it as a declaration with no name and refused
/// the whole unit. [041](../experiments/041-a-cpp-tree-replayed/RESULT.md)
/// found this the hard way: `re2/re2.h` opens with a 60-line usage comment,
/// so **every one of 100 commits skipped** with
///
/// ```text
/// an unnamed FullComment in re2/re2.h publishes no name a unit could cite
/// ```
///
/// Skipping it is a precision gain in the safe direction rather than a
/// shortcut: a comment cannot change an object, so a comment that moves no
/// key can never be a missed change. It is matched by SHAPE rather than by
/// a table, because clang has a dozen comment kinds
/// (`ParagraphComment`, `BlockCommandComment`, `ParamCommandComment`, ...)
/// and a table of them would be a list of what has been seen so far.
///
/// This is a change to what the walk produces, so `EXTRACTION_RULES` moved
/// with it. An existing catalogue is invalidated, which is the correct
/// consequence: a different walk is a different answer to the same
/// question.
fn is_comment(kind: &str) -> bool {
    kind.ends_with("Comment")
}

/// The walk over one AST dump: which declarations belong to the unit, which to
/// a project header, and which to the toolchain.
///
/// A struct rather than locals because the walk had to become recursive, and
/// the file attribution is sequential state: clang writes `loc.file` only when
/// it changes, so a node without one is in the same file as the node *before
/// it in document order* — not the same file as its parent. Threading one
/// `current` through a pre-order walk is the only shape that keeps that true.
struct Scope {
    root: PathBuf,
    source: PathBuf,
    source_name: PathBuf,
    published: BTreeMap<String, Published>,
    own_stream: String,
    own_names: BTreeSet<String>,
    current: Option<String>,
    resolved: BTreeMap<String, Option<PathBuf>>,
}

impl Scope {
    fn walk(&mut self, decls: &[Value]) -> io::Result<()> {
        // Per list rather than per file, because a tag and the typedef that
        // names it are siblings — including inside an `extern "C" { }`, which
        // recurses with its own list and so gets its own map.
        let owners = typedef_owners(decls);
        for decl in decls {
            if let Some(file) = decl.get("loc").and_then(file_of) {
                self.current = Some(file.to_string());
            }
            let Some(file) = self.current.clone() else {
                continue; // compiler builtins, before any file is named
            };
            let full = match self.resolved.get(&file) {
                Some(p) => p.clone(),
                None => {
                    let p = resolve(Path::new(&file)).ok();
                    self.resolved.insert(file.clone(), p.clone());
                    p
                }
            };
            let Some(full) = full else { continue };

            // A scope is walked through wherever it sits — including in the
            // unit's own file, where a `.cpp` reopening `namespace shape` has
            // its contents attributed to the unit one declaration at a time
            // rather than as one lump.
            // A comment is not a declaration: not published, not hashed,
            // and not a refusal. See [`is_comment`].
            if is_comment(decl.str_at("kind").unwrap_or("")) {
                continue;
            }

            // NEITHER IS SOMETHING THE COMPILER WROTE, AND THIS RULE WAS
            // ALREADY HERE - it was just never asked at the top level.
            //
            // [`is_synthesised`] says it plainly: "applied at every depth
            // rather than only under a class, because the flag means the
            // same thing wherever it appears". It was applied at every
            // depth *inside* a rendered subtree and nowhere in this loop,
            // because C is where it was written and C puts no implicit
            // declaration at a file's top level.
            //
            // C++ does. `using re2::LazyRE2;` is an explicit `UsingDecl`
            // named `re2::LazyRE2` followed by one implicit
            // `UsingShadowDecl` per entity the name reaches, and a shadow
            // has no `name` of its own - only `"isImplicit": true` and a
            // `target`. So the walk met 22 of them in `re2/re2.h` and
            // refused every unit of re2
            // ([041](../experiments/041-a-cpp-tree-replayed/RESULT.md)).
            //
            // Dropping them is sound for the reason `is_synthesised`
            // already gives: a synthesised declaration is derived from the
            // author's own, which is in this dump and is hashed. The
            // `UsingDecl` beside the shadows is explicit and named, and
            // because published names are the bare ones, a change to what
            // the name reaches moves the row for that name anyway.
            //
            // Asked here as a RULE and not as a list of kinds, which is
            // the whole point of the flag.
            if is_synthesised(decl) {
                continue;
            }

            if TRANSPARENT.contains(&decl.str_at("kind").unwrap_or("")) {
                if let Some(inner) = decl.get("inner").and_then(|v| v.as_array()) {
                    self.walk(inner)?;
                }
                continue;
            }

            if full == self.source {
                self.own_stream.push_str(&canonical(decl)?);
                self.own_stream.push('\n');
                identifiers(decl, &mut self.own_names)?;
                continue;
            }
            if !full.starts_with(&self.root) {
                continue; // the toolchain's own headers, covered by declared environment
            }

            let names = publish_names(decl, &owners);
            if names.is_empty() {
                // A declaration no unit can name cannot be cited, so it cannot
                // be excluded from anybody's key either. Narrower than it was —
                // a typedef'd tag and an enum's constants are names now — and
                // still a refusal rather than a shrug, because what is left
                // genuinely publishes nothing to cite.
                return Err(io::Error::other(format!(
                    "an unnamed {} in {file} publishes no name a unit could cite, so {} \
                     cannot be keyed precisely",
                    decl.str_at("kind").unwrap_or("declaration"),
                    self.source_name.display()
                )));
            }
            let body = canonical(decl)?;
            let mut mentions = BTreeSet::new();
            identifiers(decl, &mut mentions)?;
            // A name can be declared more than once in a header. Fold the
            // redeclarations together rather than letting the last one win.
            //
            // In C++ this is what makes an overload set and a template's
            // specializations safe: `describe(int)` and `describe(const Rect&)`
            // fold into one published `describe`, so a change to either moves
            // every user of the name. Imprecise and in the safe direction —
            // overload resolution depends on the whole set, so a unit that
            // calls one overload really can be recompiled into calling another.
            //
            // The names are the *bare* ones, so `shape::Rect` and
            // `text::Rect` would fold too. Also conservative, and the reason
            // the use-set can keep matching on identifiers: a type reference
            // in the dump is a string, and the only thing in it to match on is
            // a word.
            //
            // One declaration, several names: the same body is folded under
            // each, so every name a reader could write reaches the same change.
            // `cond_t` gets the tag's body and then the typedef's; every
            // constant of a flag enum gets the whole enum. Imprecise in the
            // direction that costs a rebuild — touch one constant and every
            // constant moves — which is the trade [`identifiers`] already makes.
            for name in names {
                let entry = self
                    .published
                    .entry(name.clone())
                    .or_insert_with(|| Published {
                        name: name.clone(),
                        file: file.replace('\\', "/"),
                        identity: hash_bytes(b""),
                        mentions: BTreeSet::new(),
                    });
                entry.identity =
                    hash_bytes(format!("{}{}", entry.identity.full(), body).as_bytes());
                entry.mentions.extend(mentions.iter().cloned());
            }
        }
        Ok(())
    }
}

/// Every name a unit could write to reach this declaration.
///
/// Empty means uncitable, which is a refusal rather than a declaration quietly
/// left out of everybody's key. What reaches empty after this: a
/// `_Static_assert`, a stray `;`, file-scope asm — things that publish nothing
/// a reader names. A variable of anonymous struct type gets there too, but
/// [`check_spelling`] refuses it first, because its type is spelled with the
/// source position in it.
///
/// Sorted and deduplicated so the set is a property of the declaration and not
/// of the order the fields came out of the dump. Order between *different*
/// names does not affect any identity — each name's fold starts from the same
/// empty hash — so this is for the report and for the tests.
pub fn publish_names(decl: &Value, owners: &BTreeMap<String, String>) -> Vec<String> {
    let mut names = Vec::new();
    match decl.str_at("name") {
        Some(name) if !name.is_empty() => names.push(name.to_string()),
        // No name of its own: the typedef that owns the tag speaks for it.
        _ => {
            if let Some(name) = decl.str_at("id").and_then(|id| owners.get(id)) {
                names.push(name.clone());
            }
        }
    }
    // An enum is reached through its constants and essentially never through
    // its tag, so the constants are published names whether the enum has a tag
    // of its own or not. This is the half that was a wrong answer rather than a
    // refusal.
    if decl.str_at("kind") == Some("EnumDecl") {
        if let Some(inner) = decl.get("inner").and_then(|v| v.as_array()) {
            for child in inner {
                if child.str_at("kind") == Some("EnumConstantDecl") {
                    if let Some(name) = child.str_at("name") {
                        names.push(name.to_string());
                    }
                }
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Which unnamed tags a typedef in this list names, by the compiler's own say.
///
/// `typedef union { ... } uv_cond_t;` is two sibling declarations, and pairing
/// them by position would be a parser of our own — principle 4's mistake. Clang
/// writes the link as `ownedTagDecl` on the typedef's `ElaboratedType`, so the
/// link is taken from there.
///
/// **This reads an `id`, which is an address.** That is deliberate and it is
/// the one legitimate use for one: an address identifies a node *within a
/// single dump*, which is the only question asked here. Nothing from this map
/// reaches a hash — [`is_address`] still drops every id on the way to an
/// identity — and the map's values are source-level names.
///
/// Only tags with no name of their own are collected. `typedef struct pair
/// { ... } pair_t;` names its tag, so the tag publishes `pair` and the typedef
/// publishes `pair_t`, exactly as before this existed.
pub fn typedef_owners(decls: &[Value]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for decl in decls {
        if decl.str_at("kind") != Some("TypedefDecl") {
            continue;
        }
        let Some(name) = decl.str_at("name") else {
            continue;
        };
        let mut ids = Vec::new();
        owned_tags(decl, &mut ids);
        for id in ids {
            out.entry(id).or_insert_with(|| name.to_string());
        }
    }
    out
}

/// The ids of unnamed tags a subtree says it owns.
fn owned_tags(node: &Value, out: &mut Vec<String>) {
    match node {
        Value::Object(fields) => {
            for (key, value) in fields {
                if key == "ownedTagDecl" && value.str_at("name").unwrap_or("").is_empty() {
                    if let Some(id) = value.str_at("id") {
                        out.push(id.to_string());
                    }
                }
                owned_tags(value, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                owned_tags(item, out);
            }
        }
        _ => {}
    }
}

/// Where a unit's key came from.
#[derive(Clone, Debug)]
pub struct Keyed {
    pub identity: Identity,
    /// True when the key came from the fingerprint index and no compiler ran.
    pub remembered: bool,
    pub micros: u128,
    /// Absent on a remembered key: there was no AST to describe. Also absent
    /// on a key from our own compiler, which reports the surface as one digest
    /// rather than as a tree of declarations - so a caller that wants the
    /// closure asks `closure()` rather than reaching through here.
    pub view: Option<UnitView>,
    /// The project files this unit read, when they came from somewhere other
    /// than a `UnitView`. Set by the own-parse route.
    pub reads: Option<Vec<String>>,
}

impl Keyed {
    /// What this unit read, whichever route answered.
    ///
    /// The fingerprint for the next build is computed over exactly this list,
    /// so a route that cannot report it would file its key under a note the
    /// next build never asks for - correct, and dead.
    pub fn closure(&self) -> Option<&[String]> {
        match (&self.view, &self.reads) {
            (Some(v), _) => Some(&v.reads),
            (None, Some(r)) => Some(r),
            (None, None) => None,
        }
    }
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
    /// Every project header's path and contents, hashed together. The
    /// conservative form: any header change anywhere moves it.
    ///
    /// Still here, and still used, as the fallback for a unit whose closure has
    /// never been recorded. Being too broad costs a derivation; being too
    /// narrow serves a stale key.
    pub digest: Identity,
    pub count: usize,
    /// Every project header's path, and nothing about its contents. Part of
    /// every narrow fingerprint, so that a header appearing on disk is seen
    /// even by a unit none of whose own headers changed.
    pub names: Identity,
    by_path: BTreeMap<String, Identity>,
    /// The project root these paths are relative to, so that a file which was
    /// read and NOT collected can still be hashed. See `fingerprint`.
    root: PathBuf,
}

impl Headers {
    /// What one project header's bytes hash to now, by its path relative to the
    /// project root.
    pub fn content_of(&self, path: &str) -> Option<&Identity> {
        self.by_path.get(path)
    }
}

pub fn headers_of(project_root: &Path) -> io::Result<Headers> {
    let mut found = Vec::new();
    collect_headers(project_root, &mut found)?;
    // Sorted, so the order the filesystem hands them over cannot change the
    // answer. The same rule the identity stream follows.
    found.sort();
    let project = resolve(project_root)?;
    let mut stream = String::from("librarian-project-headers-v1\n");
    // Names and contents are kept apart. The narrow fingerprint hashes the
    // contents of the headers one unit reads, plus the digest of ALL the names
    // — because a header appearing on disk can shadow one a unit already reads
    // through `-I` order without any file that unit read changing its bytes.
    let mut names = String::from("librarian-project-header-names-v1\n");
    let mut by_path = BTreeMap::new();
    for header in &found {
        let content = hash_bytes(&std::fs::read(header)?);
        let path = within(&project, header);
        stream.push_str(&rel(header));
        stream.push('\t');
        stream.push_str(content.full());
        stream.push('\n');
        names.push_str(&path);
        names.push('\n');
        by_path.insert(path, content);
    }
    Ok(Headers {
        digest: hash_bytes(stream.as_bytes()),
        count: found.len(),
        names: hash_bytes(names.as_bytes()),
        by_path,
        root: project,
    })
}

/// A path relative to the project root, forward-slashed, so a key does not
/// depend on where the tree sits on disk.
fn within(project: &Path, file: &Path) -> String {
    let resolved = resolve(file).unwrap_or_else(|_| file.to_path_buf());
    match resolved.strip_prefix(project) {
        Ok(rest) => rel(rest),
        Err(_) => rel(&resolved),
    }
}

/// The project files one unit read, from a make-style depfile.
///
/// Only files inside the project. The toolchain's own headers are excluded for
/// the reason stated at the top of `units.rs`: the compiler and SDK versions in
/// declared environment stand for that tree, which is a bet, recorded as one.
///
/// A depfile that is missing or lists nothing is a refusal rather than an empty
/// closure. An empty closure is a fingerprint covering no headers, and a
/// fingerprint covering no headers recognises a unit whatever its headers say.
fn read_closure(depfile: &Path, project: &Path) -> io::Result<Vec<String>> {
    let text = std::fs::read_to_string(depfile).map_err(|e| {
        io::Error::other(format!(
            "the compiler wrote no dependency list to {}: {e}. Without it this \
             unit's closure is unknown, and unknown is never 'unchanged'",
            depfile.display()
        ))
    })?;
    let mut reads: Vec<String> = crate::units::dependencies(&text)
        .into_iter()
        .map(PathBuf::from)
        .filter_map(|p| resolve(&p).ok())
        .filter(|p| p.starts_with(project))
        .map(|p| within(project, &p))
        .collect();
    reads.sort();
    reads.dedup();
    if reads.is_empty() {
        return Err(io::Error::other(format!(
            "the dependency list at {} named no file inside {}, so this unit's \
             closure is unknown",
            depfile.display(),
            project.display()
        )));
    }
    Ok(reads)
}

/// The version of the rules in this module, as it appears in a fingerprint.
///
/// The index maps *bytes* to a key, and the key is only a function of those
/// bytes **for a given version of this walk**. Without this, changing the walk
/// serves keys the old walk computed as if they were current — which is
/// principle 7's silent failure arriving through the cache rather than through
/// the compiler.
///
/// Found by using the tool: the first C++ run after the namespace fix returned
/// the broken keys from the index and reported `FROM index`, with nothing to
/// say anything was wrong. It is in the fingerprint rather than only in the
/// identity because the identity is the thing the index is trying not to
/// compute.
///
/// **Bump it when the walk changes.** `the_rules_have_not_changed_silently`
/// fails when the tables move, which is the reminder; it cannot see a change
/// to the rendering code, so a change there is yours to notice.
///
/// v5 is the case that proves the sentence above is not a formality: publishing
/// a tag under its typedef and an enum under its constants changed what the
/// walk produces without touching either table, so the digest test stayed green
/// and the bump was a judgment rather than a failing test. The behaviour tests
/// named after [`publish_names`] are the durable guard; this constant is what
/// stops an existing catalogue answering for them.
/// v6 skips two kinds of top-level node that are not declarations an
/// author wrote, both of which C++ made unavoidable and C never produced:
/// a comment that documents nothing ([`is_comment`]) and anything the
/// compiler synthesised ([`is_synthesised`], which was already the rule
/// everywhere except in this loop). Each one on its own refused every unit
/// of re2.
const EXTRACTION_RULES: &str =
    "declarations-v6-typedef-tags-enum-constants-anonymous-positions-macro-locations-comments-and-implicit-skipped";

/// A cheap stand-in for "have the bytes this unit's key was computed from
/// moved?".
///
/// `closure` is the list of project files this unit read, as recorded by a
/// previous derivation. With it, the fingerprint covers **those** headers.
/// Without it — a unit never derived before — it falls back to the digest of
/// every header in the tree, because being too broad costs a derivation while
/// being too narrow serves a stale key.
///
/// ## Why the narrow form is safe, case by case
///
/// A change can only move this unit's key by changing bytes the compiler read,
/// and the compiler told us which files those were. So:
///
/// - **A header in the closure changes.** Its content hash moves. Covered.
/// - **A header in the closure is deleted.** It is written into the stream as
///   `absent`, which is a different stream from when it was present. Covered.
/// - **The unit's own source changes**, including a changed `#include`. Its own
///   bytes are in the stream. Covered.
/// - **A macro-only header changes** — `src/uv-common.h` adjusting a buffer
///   size, which is a real libuv commit. It is in the closure even though it
///   publishes no declaration, because the closure comes from the compiler's
///   dependency output and not from the declarations it found. Covered, and
///   this is the case that rules out deriving the closure from `published`.
/// - **A new header appears that shadows one this unit reads**, through `-I`
///   search order, with no file in the closure changing. Covered by
///   [`Headers::names`], which is a digest of every project header's *path*.
/// - **A header outside the project changes.** Not covered, unchanged from
///   before: the compiler and SDK versions in declared environment stand for
///   that tree. A bet, and recorded as one at the top of `units.rs`.
///
/// Experiment 019 measured what the broad form costs: 47% of a replay's wall
/// time went on four commits where a header nothing read had moved, one of them
/// spending 50.9 seconds to avoid nothing.
pub fn fingerprint(
    source: &Path,
    toolchain: &Toolchain,
    headers: &Headers,
    machine: &Option<Identity>,
    closure: Option<&[String]>,
) -> io::Result<Identity> {
    // v2 because the narrow form is a different question about the same bytes.
    // A v1 note says "these headers have not moved" about the whole tree; a v2
    // note says it about this unit's closure. Reading one as the other would
    // serve a key that was never computed from what it claims.
    let mut stream = String::from("librarian-unit-fingerprint-v2\n");
    stream.push_str("rules\t");
    stream.push_str(EXTRACTION_RULES);
    stream.push('\n');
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
    match closure {
        None => {
            // Nothing recorded for this unit, so we do not know what it reads
            // and cannot narrow anything. The whole tree it is.
            stream.push_str("headers\tall\t");
            stream.push_str(headers.digest.full());
            stream.push('\n');
        }
        Some(paths) => {
            // The names digest first, so a new header on disk moves the
            // fingerprint of every unit even when no file any of them read
            // changed. Then this unit's own closure, in order.
            stream.push_str("header.names\t");
            stream.push_str(headers.names.full());
            stream.push('\n');
            for path in paths {
                stream.push_str("header\t");
                stream.push_str(path);
                stream.push('\t');
                match headers.content_of(path) {
                    Some(id) => stream.push_str(id.full()),
                    // NOT COLLECTED IS NOT THE SAME AS NOT THERE, and writing
                    // one for the other is a missed change rather than a
                    // wasted rebuild.
                    //
                    // `collect_headers` goes by extension, and C++ spells a
                    // header several ways C never needed: `.tcc`, `.hxx`, and
                    // no extension at all. A closure path it did not collect
                    // was being written as `absent` - a constant - so every
                    // edit to such a file left the fingerprint where it was
                    // and the unit was recognised against it.
                    //
                    // So the disk is asked. A file that is there is hashed; one
                    // that is genuinely gone is `absent`, which is what that
                    // word was for.
                    None => match std::fs::read(headers.root.join(path)) {
                        Ok(bytes) => stream.push_str(hash_bytes(&bytes).full()),
                        Err(_) => stream.push_str("absent"),
                    },
                }
                stream.push('\n');
            }
        }
    }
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
            // The C++ spellings as well as C's. A header this misses is still
            // hashed by `fingerprint` when a unit reads it, so the list being
            // short costs breadth in the fallback digest rather than
            // soundness - but a project's own headers belong in the broad
            // digest and in `names`, which is what notices a new file.
            Some("h") | Some("hh") | Some("hpp") | Some("hxx") | Some("h++")
                | Some("inc") | Some("ipp") | Some("tcc") | Some("tpp")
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
        let print = fingerprint(source, toolchain, headers, &machine, None)?;
        if let Some(identity) = cat.noted(FINGERPRINTS, &print) {
            return Ok(Keyed {
                identity,
                remembered: true,
                micros: start.elapsed().as_micros(),
                view: None,
                reads: None,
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
            reads: None,
        });
    }
    let view = view(source, toolchain, project_root, machine)?;
    Ok(Keyed {
        identity: view.identity.clone(),
        remembered: false,
        micros: start.elapsed().as_micros(),
        view: Some(view),
        reads: None,
    })
}

/// The index `note`/`noted` kind: THE JSON ROUTE'S, taken from the route
/// rather than spelled here.
///
/// It was spelled here, as a bare string, and `src/native.rs` had a second
/// copy of the same string which every route noted into - so a key this
/// route computed answered an own-parse question. The route owns the mapping
/// now, in `Route::fingerprints`, and this is the JSON route asking for its
/// own.
const FINGERPRINTS: &str = crate::native::Route::AstJson.fingerprints();

/// THE CODE OUR OWN COMPILER IS MADE OF, EMBEDDED SO ITS KEY CAN NAME IT.
///
/// `Policy::Published` is the one path in this product where OUR compiler
/// emits the object AND the key. The key it was filed under carried `cc`,
/// `cc.version` and `cc.flags` - the EXTERNAL toolchain, which did not build
/// it - a hand-written `unit.rules` about the publish rules, a constant
/// `key.parser`, and the system include path. Nothing about this binary. So a
/// change to `src/cc/x86.rs` moved no key, `catalogue::restore` handed back
/// the bytes the previous code generator emitted, and nothing reported
/// anything: the missed change this project calls the only fatal direction,
/// reachable by fixing the packed-struct ABI in `cc::x86::classify`, which
/// changes objects and touches no publish rule.
///
/// The libclang route has always done this right - `key.parser` is
/// `clang_getClangVersion()`, "a different libclang is a different AST". This
/// is the same fact about the compiler in this binary, and it has to be
/// derived from something that MOVES when the compiler's behaviour moves.
/// The package version does not: a dirty tree rebuilt is the same version.
/// Its own source text does, so the text is embedded at compile time and
/// hashed at run time.
///
/// WHAT IT COVERS AND WHAT IT DOES NOT. It covers every file that decides
/// what our front end reads and what our back end writes. It does NOT cover
/// the rustc that built this, nor the optimisation level, so two builds of
/// identical source are one compiler here - which is the same assumption
/// `cc.version` makes about the external toolchain, and it is recorded rather
/// than hidden.
///
/// Per front end, because a change to the C++ parser is not a change to the C
/// compiler and must not move 3340 C units. The back end is shared, so it is
/// in both.
const BACK_END: &[&str] = &[
    include_str!("emitter.rs"),
    include_str!("x64.rs"),
    include_str!("elf.rs"),
    include_str!("coff.rs"),
    include_str!("ehframe.rs"),
    include_str!("linker.rs"),
];

const C_FRONT_END: &[&str] = &[
    include_str!("cc/mod.rs"),
    include_str!("cc/lex.rs"),
    include_str!("cc/pp.rs"),
    include_str!("cc/parse.rs"),
    include_str!("cc/ast.rs"),
    include_str!("cc/x86.rs"),
    include_str!("cc/publish.rs"),
    include_str!("cc/driver.rs"),
];

const CXX_FRONT_END: &[&str] = &[
    include_str!("cxx/mod.rs"),
    include_str!("cxx/parse.rs"),
    include_str!("cxx/ast.rs"),
    include_str!("cxx/ty.rs"),
    include_str!("cxx/exprs.rs"),
    include_str!("cxx/body.rs"),
    include_str!("cxx/lower.rs"),
    include_str!("cxx/mangle.rs"),
    include_str!("cxx/publish.rs"),
    include_str!("cxx/driver.rs"),
];

/// One digest over a list of sources. Each file is hashed by itself and the
/// digests are hashed in order, so nothing is copied and a file moving
/// between positions is a different list.
fn digest_of(parts: &[&str]) -> String {
    let mut stream = String::with_capacity(parts.len() * 72);
    for p in parts {
        stream.push_str(hash_bytes(p.as_bytes()).full());
        stream.push('\n');
    }
    hash_bytes(stream.as_bytes()).short().to_string()
}

/// This binary's compiler, as a short string for the key. Computed once per
/// front end per process: about a megabyte of hashing, which is why it is
/// behind a `OnceLock` and not recomputed per unit.
fn ours_code(cxx: bool) -> &'static str {
    static C: OnceLock<String> = OnceLock::new();
    static CPP: OnceLock<String> = OnceLock::new();
    let cell = if cxx { &CPP } else { &C };
    cell.get_or_init(|| {
        let front = if cxx { CXX_FRONT_END } else { C_FRONT_END };
        format!("front {} back {}", digest_of(front), digest_of(BACK_END))
    })
    .as_str()
}

/// The extraction rules of the own-parse route.
///
/// A different parser is a different answer to "what does this unit use", so
/// the two routes must not share a key space. A key computed by one and read by
/// the other would be a stale artifact served under a name nobody computed.
const OWN_PARSE_RULES: &str = "own-parse-v2-publish-rows-macros-tested-bodies";

/// WHICH OF OUR TWO FRONT ENDS READS THIS UNIT.
///
/// By the source's extension, which is what every driver on earth uses and
/// what the build file already relies on. A `.c` compiled as C++ is a
/// different compilation with different rules, so if that is ever wanted it
/// has to be asked for rather than inferred - and it would be a fact in the
/// key, not a quiet switch.
pub fn is_cxx(source: &Path) -> bool {
    matches!(
        source
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "cpp" | "cc" | "cxx" | "c++" | "cp" | "ii"
    )
}

/// WHAT OUR OWN COMPILER NEEDS, DECLARED.
///
/// Every field here changes the output, so every field is a fact in the key
/// rather than ambient state. The system include path has been that since
/// `src/cc/sysinclude.sh`; the assembler was not, and was silently whatever
/// `as` happened to mean on the machine - which is the same defect, in the one
/// place a build cannot run without.
#[derive(Clone, Debug, Default)]
pub struct Ours {
    /// Our compiler's system include path. A different `stddef.h` is a
    /// different compilation.
    pub sysinclude: Vec<PathBuf>,
    /// The assembler our compiler hands its assembly to. `None` leaves the
    /// driver's own default, which is `as`.
    pub assembler: Option<String>,
    /// Arguments that assembler needs, in order, before its input.
    pub assembler_flags: Vec<String>,
    // AND NOT THE LINKER, WHICH IS A DELIBERATE ASYMMETRY. `crate::linker`
    // declares a linker and its flags beside the assembler's, and the obvious
    // tidy-up is to carry them here too. It would be wrong: a fact belongs in
    // this key when it changes the RESULT, and the call this struct feeds ends
    // in `-c` or `-fsyntax-only` every time - see `own_parse` below, which
    // appends one or the other and no other mode exists. No link happens, so
    // which linker would have run cannot have changed the object, and putting
    // it in the key would split one cache entry into many that all hold the
    // same bytes. If something here ever links, this is the comment to delete.
}

impl Ours {
    /// THE SYSTEM INCLUDE PATH, ASKED OF THE TOOLCHAIN STANDING NEXT TO US.
    ///
    /// `--key-isystem` exists because this path is a fact in the key and a
    /// guessed `/usr/include` is a wrong fact in every key - `src/cc/sysinclude.sh`
    /// says that at length, and none of it has changed. What changed is the
    /// default route: G-24 wired own-parse, which needs this path, and a default
    /// that refuses every plain `build-c` until the caller runs a shell script
    /// and pastes its output back is a default in name only.
    ///
    /// So the path is MEASURED rather than guessed, by the one thing that knows
    /// it: `<cc> -E -Wp,-v -x c -`, the same question `src/cc/sysinclude.sh`
    /// asks, put to the toolchain named after `--` on this very command line.
    /// Asking the compiler that will do the work is not ambient state - it is
    /// the compiler's own answer about itself, and it goes into the key exactly
    /// as a declared one would.
    ///
    /// Reading stdin (`-`) rather than `/dev/null`, because this call may cross
    /// a Windows/distro boundary through a `.cmd` shim and a path there needs
    /// translating while a dash does not. Stdin is closed, so the compiler sees
    /// an empty translation unit.
    ///
    /// Returns an empty list when there is nothing to be had - an MSVC driver,
    /// a toolchain that is not there, output in a shape this does not know. The
    /// caller then refuses, with the message it always had.
    pub fn asked_of(cc: &str, cxx: bool) -> Vec<PathBuf> {
        let out = match std::process::Command::new(cc)
            .args(["-E", "-Wp,-v", "-x", if cxx { "c++" } else { "c" }, "-"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .output()
        {
            Ok(o) => o,
            Err(_) => return Vec::new(),
        };
        // The list is on stderr whether or not the compile succeeded, and this
        // one does succeed: an empty unit is a legal one.
        let text = String::from_utf8_lossy(&out.stderr);
        let mut dirs = Vec::new();
        let mut inside = false;
        let root = crate::elf::declared_root();
        for line in text.lines() {
            if line.contains("#include <...> search starts here") {
                inside = true;
                continue;
            }
            if line.contains("End of search list") {
                break;
            }
            if !inside {
                continue;
            }
            // Indented one space by gcc and clang both. A line that is not
            // indented is not a directory, and taking it would put a sentence
            // in the key.
            if !line.starts_with(' ') {
                continue;
            }
            // UNDER A DECLARED ROOT IF THIS HOST DOES NOT HAVE IT AS WRITTEN,
            // which is the one shape this question comes in here: the compiler
            // answering is gcc in the distro, naming `/usr/include`, and the
            // binary reading the answer is a Windows one that has no such
            // directory. `crate::elf::rooted` is the existing answer to exactly
            // that - as written always wins, so a host that really has the path
            // is untouched - and `LIBRARIAN_ROOT` is already set by
            // `tools/librarian-via-windows.sh` for the linker's sake.
            let raw = PathBuf::from(line.trim());
            let d = crate::elf::rooted(&raw, root.as_deref());
            // Only directories that are there. gcc names a few that are not
            // (a `-fixed` directory it did not install), and a path that
            // cannot be read changes no compilation.
            if d.is_dir() {
                dirs.push(d);
            }
        }
        dirs
    }
    /// The driver arguments these facts amount to.
    fn args(&self) -> Vec<String> {
        let mut out = Vec::new();
        for dir in &self.sysinclude {
            out.push("-isystem".into());
            out.push(dir.display().to_string());
        }
        if let Some(tool) = &self.assembler {
            out.push("--assembler".into());
            out.push(tool.clone());
        }
        for flag in &self.assembler_flags {
            out.push("--assembler-flag".into());
            out.push(flag.clone());
        }
        out
    }

    /// The same facts as one line, for the identity.
    fn rendered(&self) -> String {
        let mut s = self
            .sysinclude
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(":");
        if let Some(tool) = &self.assembler {
            s.push_str("	as=");
            s.push_str(tool);
        }
        for flag in &self.assembler_flags {
            s.push(' ');
            s.push_str(flag);
        }
        s
    }
}

/// What our own compiler said about one unit.
#[derive(Clone, Debug)]
pub struct OwnParse {
    pub identity: Identity,
    /// Every project file the preprocessor opened, relative to the project
    /// root, sorted. The same quantity `UnitView::reads` carries, from `-H`
    /// rather than from a depfile.
    pub reads: Vec<String>,
    /// How many published names this unit uses. Reporting only.
    pub used: usize,
    /// The whole call, and the walk inside it. The walk is what
    /// [032](../experiments/032-key-from-our-own-parse/RESULT.md) measured at
    /// 1.2-4.1% of a compile; `micros` is what the caller actually paid.
    pub micros: u128,
    pub walk_us: u128,
}

/// Flags that name an output or a dependency file. Dropped, because this call
/// supplies its own and a stale `-MF` path would have us writing into somebody
/// else's build directory.
fn names_an_output(flag: &str) -> bool {
    matches!(flag, "-o" | "-MF" | "-MT" | "-MQ")
}

/// A unit's key from **our own compiler's parse**, with the object produced in
/// the same pass when one is asked for.
///
/// This is [032](../experiments/032-key-from-our-own-parse/RESULT.md)'s route,
/// in process. [030](../experiments/030-publish-cost/RESULT.md) measured what a
/// separate tool costs — a second parse of the same source is 78-94% of a whole
/// compile — and the way out is not to parse twice. `librarian cc` is in this
/// binary, so this is a function call: one preprocessing run, one parse, and
/// both answers.
///
/// **The two situations this serves are not the same question, and the
/// difference decides whether identity pays.** With `object` set, the key is
/// the *marginal* cost of a walk over a tree the compile built anyway. With
/// `object` unset it is a parse whose only purpose is to answer "has this
/// changed", and our compiler's parse is nearly all of its compile — so that
/// call costs about what it was trying to avoid.
///
/// A flag our compiler does not understand is an **error**, never a dropped
/// flag: the key has to describe the compile that actually happened, and a
/// silently ignored `-D` would make it describe a different one. The caller's
/// recourse is to compile without identity, which is slow and cannot be wrong.
pub fn own_parse(
    source: &Path,
    toolchain: &Toolchain,
    project_root: &Path,
    machine: &Option<Identity>,
    ours: &Ours,
    object: Option<&Path>,
) -> io::Result<OwnParse> {
    let start = Instant::now();
    // What our own compiler needs, declared on the command line rather than
    // read from the environment: `src/cc/sysinclude.sh` says why, and it is
    // identity.rs's rule, that a toolchain fact which affects the result
    // belongs in the key.
    let mut args: Vec<String> = ours.args();
    let mut skip = false;
    for flag in &toolchain.flags {
        if skip {
            skip = false;
            continue;
        }
        if names_an_output(flag) {
            skip = true;
            continue;
        }
        if matches!(flag.as_str(), "-c" | "-MD" | "-MMD" | "-MP" | "-M" | "-MM") {
            continue;
        }
        if flag.starts_with("-o") && flag.len() > 2 {
            continue;
        }
        args.push(flag.clone());
    }
    args.push("--publish-key".into());
    match object {
        Some(o) => {
            args.push("-c".into());
            args.push("-o".into());
            args.push(o.display().to_string());
        }
        None => args.push("-fsyntax-only".into()),
    }
    args.push(source.display().to_string());

    // ONE CALL, EITHER FRONT END. Both return the same `Produced`, so the
    // whole of the rest of this function - the closure, the identity, the
    // facts that go into it - is written once and serves C and C++ alike.
    let cxx = is_cxx(source);
    let produced = if cxx {
        crate::cxx::driver::run_capturing(&args)
    } else {
        crate::cc::driver::run_capturing(&args)
    }
    .map_err(|e| {
        io::Error::other(format!(
            "our own compiler would not describe {}: {}",
            source.display(),
            e.lines().next().unwrap_or("no output")
        ))
    })?;
    let Some(key) = produced.key.as_deref() else {
        return Err(io::Error::other(
            "the compiler produced no key, which means --publish-key did not run",
        ));
    };
    let identity_of_surface = Identity::from_hex(key).ok_or_else(|| {
        io::Error::other(format!("the compiler's key is not a digest: {key}"))
    })?;

    let project = resolve(project_root)?;
    let mut reads: Vec<String> = produced
        .opened
        .iter()
        .filter(|p| resolve(p).map(|r| r.starts_with(&project)).unwrap_or(false))
        .map(|p| within(&project, p))
        .collect();
    reads.sort();
    reads.dedup();
    // An empty closure is a fingerprint covering no headers, and a fingerprint
    // covering no headers recognises a unit whatever its headers say. The
    // AST-JSON route refuses one for the same reason.
    if reads.is_empty() {
        return Err(io::Error::other(format!(
            "{} opened no file inside {}, so there is no closure to key it on",
            source.display(),
            project.display()
        )));
    }

    let mut work = Work::new(format!("{} -c {}", toolchain.cc, rel(source)));
    // THE SURFACE IS NOT THE UNIT, and conflating them is a missed change.
    //
    // `publish::compute_with` hashes the published declarations this unit USES
    // and the macros it expanded. It deliberately does not hash the unit's own
    // declarations — `used` skips every row with `is_unit` set — because its
    // question is "what surface does this unit depend on". That is the right
    // question for 032's gate, which mutates headers, and it is only half of a
    // unit's identity: edit a function body in the .c file and the surface it
    // uses has not moved at all.
    //
    // The first wiring of this route used the compiler's key as the whole
    // identity and 020's byte gate caught it immediately: **49 units were
    // served from the shelf whose objects would have differed**, on a range
    // where the commits edit .c files. The AST-JSON route never had this hole
    // because `UnitView::own` hashes the unit's own declarations separately.
    //
    // So the unit's own bytes go in. That is cruder than hashing its
    // declarations — a comment added to a .c file moves this key where the
    // AST-JSON route's would not — and it is sound, which comes first.
    work.input(rel(source), hash_bytes(&std::fs::read(source)?));
    work.input(
        format!("{} (own-parse surface)", rel(source)),
        identity_of_surface,
    );
    work.environment("unit.scheme", "own-parse");
    work.environment("unit.rules", OWN_PARSE_RULES);
    work.environment("cc", toolchain.cc.clone());
    work.environment("cc.version", toolchain.version());
    work.environment("cc.flags", toolchain.flags.join(" "));
    // Which parser answered, and under which system headers. Both change the
    // answer, so both are facts rather than ambient state.
    // WHICH FRONT END ANSWERED IS PART OF THE KEY. The two publish rows of
    // different shapes - a rendered type against a digest of tokens - so a
    // unit read by one must never be recognised from the other's answer.
    work.environment(
        "key.parser",
        if cxx {
            "librarian cxx, in process"
        } else {
            "librarian cc, in process"
        },
    );
    work.environment("key.sysinclude", ours.rendered());
    // AND WHICH COMPILER. Under `Policy::Published` the object beside this
    // key was emitted by THIS binary, not by `cc` above, so a fact about this
    // binary is the difference between a shelf and a lie. See `ours_code`.
    work.environment(
        "key.compiler",
        format!("librarian {} {}", env!("CARGO_PKG_VERSION"), ours_code(cxx)),
    );
    if let Some(m) = machine {
        work.machine(m.clone());
    }

    Ok(OwnParse {
        identity: work.identity(),
        reads,
        used: produced.used.len(),
        micros: start.elapsed().as_micros(),
        walk_us: produced.walk_us,
    })
}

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
            // A template declaration's children are not all the author's. See
            // [`is_instantiation`].
            let instantiating = fields
                .iter()
                .find(|(k, _)| k == "kind")
                .and_then(|(_, v)| v.as_str())
                .map(|k| k.ends_with("TemplateDecl"))
                .unwrap_or(false);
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
                match value {
                    Value::Array(items) => render_array(items, instantiating, out)?,
                    other => render(other, out)?,
                }
                out.push(' ');
            }
            out.push(')');
        }
        Value::Array(items) => render_array(items, false, out)?,
        Value::String(s) => {
            // Normalised before it is hashed, not after: this is the only place
            // a string becomes part of an identity.
            let s = normalise_spelling(s);
            check_spelling(&s)?;
            out.push('"');
            out.push_str(&s);
            out.push('"');
        }
        Value::Number(n) => out.push_str(n),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Null => out.push_str("null"),
    }
    Ok(())
}

/// Render a list of child nodes, dropping the ones a reader caused to exist.
///
/// `under_template` is true when the list belongs to a template declaration,
/// which is the only place clang records instantiations.
fn render_array(items: &[Value], under_template: bool, out: &mut String) -> io::Result<()> {
    out.push('[');
    for item in items {
        if is_synthesised(item) {
            continue;
        }
        if under_template && is_instantiation(item) {
            continue;
        }
        render(item, out)?;
        out.push(' ');
    }
    out.push(']');
    Ok(())
}

/// A declaration the compiler wrote, not the author.
///
/// The third shape of the same problem, and the one that fired after the other
/// two were fixed: `Rect`'s identity differed between the unit that constructs
/// one and the units that only take a reference, because constructing it made
/// clang **declare the copy and move constructors** and hang them off the
/// class. Four units saw nine children; the fifth saw eleven.
///
/// Dropping them is safe for the same reason dropping an instantiation is: a
/// synthesised member is derived from the class's own explicit contents. Add a
/// field and the FieldDecl moves. Declare a copy constructor yourself and it is
/// not implicit, so it is hashed. There is nothing in the synthesised member
/// that the author's declarations do not already say.
///
/// Applied at every depth rather than only under a class, because the flag
/// means the same thing wherever it appears, and an omission list scoped to the
/// kinds we happened to think of is the mistake [`is_address`] already records.
fn is_synthesised(node: &Value) -> bool {
    matches!(node.get("isImplicit"), Some(Value::Bool(true)))
}

/// A specialization hanging off a template declaration, which is there because
/// some unit asked for it.
///
/// `isUsed` was this problem in flag form and [`OMIT`] drops it. This is the
/// same problem in structural form, and it is the one C++ adds: clang appends
/// each instantiation to the template's own node, so `template <typename T> T
/// twice(T)` carries a child `twice(int)` in the unit that called it with an
/// `int` and no such child in the unit that never called it. Keeping those
/// children makes a header's published surface a fact about its readers, and
/// gate 1 in [experiment 015](../experiments/015-cpp/RESULT.md) is what caught
/// it — the mechanism refused to key C++ at all until this was fixed, which is
/// principle 7 behaving as advertised rather than a near miss.
///
/// **Dropping them loses nothing the author wrote.** A specialization the
/// author declared — explicit or partial — also appears as a *sibling* of the
/// template at namespace level, where it is published under the same name and
/// folded in. Only the ones nobody wrote appear solely as children. Measured
/// rather than assumed: the probe that established it dumped a header with one
/// of each from a unit that instantiates and a unit that does not.
///
/// An instantiation carries no `isImplicit` and no `templateSpecializationKind`
/// in this dump format, so the marker is structural: its own template
/// arguments, printed as a `TemplateArgument` child, or a kind that says
/// specialization outright.
fn is_instantiation(node: &Value) -> bool {
    if node
        .str_at("kind")
        .map(|k| k.ends_with("SpecializationDecl"))
        .unwrap_or(false)
    {
        return true;
    }
    node.get("inner")
        .and_then(|v| v.as_array())
        .map(|items| items.iter().any(|i| i.str_at("kind") == Some("TemplateArgument")))
        .unwrap_or(false)
}

/// A clang AST node identifier: a pointer, printed.
fn is_address(s: &str) -> bool {
    s.len() > 2
        && s.starts_with("0x")
        && s[2..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Strip the source position out of an anonymous type's spelling.
///
/// C11 lets a member have a type with no name — `struct { ... } unused_;` inside
/// `uv_cond_t` — and clang spells such a type with the position it was declared
/// at: `struct uv_cond_t::(unnamed at …\uv\win.h:251:3)`. That is a `loc` hiding
/// inside a string, and [`check_spelling`] used to refuse it outright, which
/// refused all 37 of libuv's units: there are 11,939 such spellings across them
/// in four forms, most of them Windows SDK types like `_OVERLAPPED`'s anonymous
/// union reaching in through a field.
///
/// **Removing the position loses nothing.** Where an anonymous type's contents
/// matter they are in the same subtree, hashed field by field — the spelling is
/// a label on top of structure that is already keyed. What the label still
/// carries after this is the enclosing type and the tag word, so
/// `uv_cond_t::(unnamed)` is still distinct from `uv_rwlock_t::(unnamed)`. So
/// this is the same treatment `loc` and `range` already get, arriving late
/// because the Collection has no anonymous members either.
///
/// The terminator is `:<line>:<col>)` rather than the first `)`, because the
/// path in between is a Windows path and contains `C:\Program Files (x86)\`.
/// Scanning to the first `)` truncated the rewrite and left half a path in the
/// identity — found by running it, not by reading it.
fn normalise_spelling(s: &str) -> String {
    const KINDS: [&str; 3] = ["unnamed", "anonymous", "lambda"];
    if !s.contains(" at ") {
        return s.to_string(); // the overwhelming majority: no scan at all
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    'scan: while i < bytes.len() {
        if bytes[i] == b'(' {
            for kind in KINDS {
                let opened = i + 1;
                if !s[opened..].starts_with(kind) {
                    continue;
                }
                // The kind, then any further words of it — "unnamed struct",
                // "unnamed union" — then " at ", then the position.
                let mut j = opened + kind.len();
                loop {
                    if s[j..].starts_with(" at ") {
                        if let Some(end) = position_ends(bytes, j + 4) {
                            out.push('(');
                            out.push_str(&s[opened..j]);
                            out.push(')');
                            i = end;
                            continue 'scan;
                        }
                        break;
                    }
                    match word_ends(bytes, j) {
                        Some(k) => j = k,
                        None => break,
                    }
                }
            }
        }
        let c = s[i..].chars().next().expect("i is a char boundary");
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// One index past the `)` that closes a `… at <file>:<line>:<col>)`.
fn position_ends(bytes: &[u8], from: usize) -> Option<usize> {
    (from..bytes.len()).find(|&p| bytes[p] == b')' && line_and_column_before(bytes, p))
        .map(|p| p + 1)
}

/// Whether `:<digits>:<digits>` sits immediately before `paren`.
fn line_and_column_before(bytes: &[u8], paren: usize) -> bool {
    let mut i = paren;
    for _ in 0..2 {
        let mut digits = 0;
        while i > 0 && bytes[i - 1].is_ascii_digit() {
            i -= 1;
            digits += 1;
        }
        if digits == 0 || i == 0 || bytes[i - 1] != b':' {
            return false;
        }
        i -= 1;
    }
    true
}

/// One index past ` <word>` at `at`, for the extra words in "unnamed struct".
fn word_ends(bytes: &[u8], at: usize) -> Option<usize> {
    if bytes.get(at) != Some(&b' ') {
        return None;
    }
    let mut i = at + 1;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    if i == at + 1 {
        None
    } else {
        Some(i)
    }
}

/// The net behind [`normalise_spelling`]: a position still in a type spelling.
///
/// Reached only when a spelling carries one of the markers in a shape the
/// normaliser does not recognise. That is a question we cannot answer, and the
/// answer to a question we cannot answer is never "unchanged".
///
/// `(lambda at` is on the list although nothing in C can produce one. It was
/// absent before, so a C++ lambda's position reached an identity unchallenged —
/// a hole found while closing this one, not a case anybody measured.
fn check_spelling(s: &str) -> io::Result<()> {
    if s.contains("(unnamed at")
        || s.contains("(anonymous at")
        || s.contains("(lambda at")
        || s.contains("(unnamed struct at")
        || s.contains("(unnamed union at")
    {
        return Err(io::Error::other(format!(
            "a type is spelled with its source position in it ({s}), in a shape the \
             normaliser does not recognise, so its identity would move when the file \
             above it changed"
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
                            // The same normalisation as the rendering, or the
                            // name set and the identity would disagree about
                            // what the same string says.
                            let s = normalise_spelling(s);
                            check_spelling(&s)?;
                            words(&s, out);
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
        Value::String(s) => check_spelling(&normalise_spelling(s))?,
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

/// Which file a declaration is in, when a macro has hidden the answer.
///
/// Clang writes `loc.file` only when the file changes, so the walk carries the
/// last one it saw. A declaration that came out of a macro breaks that: its
/// `loc` has no `file` at all, only `spellingLoc` and `expansionLoc`. Because
/// clang then never writes `file` again — from its point of view the file has
/// not changed — **every declaration after it inherits the wrong file for the
/// rest of the unit.**
///
/// That is what happened to `src/win/signal.c`, whose first declaration comes
/// from `RB_HEAD(...)`: all 1,187 of its own definitions were published as
/// `src/win/req-inl.h`'s surface, so `uv_signal_start` hashed one way in
/// signal.c and another way everywhere else. [`published_consistently`] caught
/// it with ten disagreeing names, which is the gate doing the one job it has.
///
/// `expansionLoc` first, because that is where the declaration lands in *this*
/// unit, which is the question. `spellingLoc` second, for the case that
/// actually occurs here: `uv_signal_tree_s` is a macro *argument*, so it is
/// spelled in signal.c and its expansion carries no file of its own.
fn file_of(loc: &Value) -> Option<&str> {
    loc.str_at("file")
        .or_else(|| loc.get("expansionLoc").and_then(|l| l.str_at("file")))
        .or_else(|| loc.get("spellingLoc").and_then(|l| l.str_at("file")))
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

    /// THE CLOSURE CLOSES, AND IT STOPS.
    ///
    /// Declared once now, because three callers want it: both routes' `view`
    /// and `libclang::rebuild_key`. A transitive closure that stops one step
    /// early is a false negative - a unit that depends on a changed
    /// declaration through another one and never hears about it - and a
    /// closure that does not terminate is a build that hangs. Both are checked
    /// here on a chain long enough that one step would not do.
    #[test]
    fn the_use_set_closes_through_a_chain_and_terminates_on_a_cycle() {
        let decl = |mentions: &[&str]| Published {
            name: String::new(),
            file: "include/uv.h".to_string(),
            identity: hash_bytes(b"x"),
            mentions: mentions.iter().map(|s| s.to_string()).collect(),
        };
        let mut published: BTreeMap<String, Published> = BTreeMap::new();
        // a -> b -> c -> d, and e nobody reaches.
        published.insert("a".into(), decl(&["b"]));
        published.insert("b".into(), decl(&["c"]));
        published.insert("c".into(), decl(&["d"]));
        published.insert("d".into(), decl(&[]));
        published.insert("e".into(), decl(&[]));
        // And a cycle, which a closure written as a single pass over a queue
        // it is also pushing to will loop on.
        published.insert("x".into(), decl(&["y"]));
        published.insert("y".into(), decl(&["x"]));

        let own: BTreeSet<String> = ["a", "x", "not_published"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let used = close_use_set(&own, &published);
        let got: Vec<&str> = used.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            got,
            vec!["a", "b", "c", "d", "x", "y"],
            "the closure did not reach the end of the chain, or pulled in what nothing names"
        );
    }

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
    fn a_member_the_compiler_synthesised_does_not_reach_a_classs_identity() {
        // The C++ defect that fired third, in the shape clang emits it:
        // constructing a Rect makes clang declare its copy and move
        // constructors and hang them off the class, so the unit that
        // constructs one saw two children the other units did not.
        let referenced = node(
            r#"{"kind":"CXXRecordDecl","name":"Rect","inner":[
                 {"kind":"FieldDecl","name":"w_"},
                 {"kind":"CXXMethodDecl","name":"area"}]}"#,
        );
        let constructed = node(
            r#"{"kind":"CXXRecordDecl","name":"Rect","inner":[
                 {"kind":"FieldDecl","name":"w_"},
                 {"kind":"CXXMethodDecl","name":"area"},
                 {"kind":"CXXConstructorDecl","name":"Rect","isImplicit":true,
                  "explicitlyDefaulted":"default"},
                 {"kind":"CXXConstructorDecl","name":"Rect","isImplicit":true,
                  "explicitlyDefaulted":"default"}]}"#,
        );
        assert_eq!(
            canonical(&referenced).unwrap(),
            canonical(&constructed).unwrap()
        );
    }

    #[test]
    fn whether_the_compiler_has_synthesised_a_member_yet_is_not_published() {
        // The fourth and last of C++'s reader-dependent facts, and the one
        // hidden inside a summary block rather than on a declaration.
        let not_yet = node(
            r#"{"kind":"CXXRecordDecl","name":"Rect",
                "definitionData":{"copyCtor":{"simple":true,"trivial":true,
                                              "needsImplicit":true},
                                  "isStandardLayout":true}}"#,
        );
        let already = node(
            r#"{"kind":"CXXRecordDecl","name":"Rect",
                "definitionData":{"copyCtor":{"simple":true,"trivial":true},
                                  "isStandardLayout":true}}"#,
        );
        assert_eq!(canonical(&not_yet).unwrap(), canonical(&already).unwrap());
        // What the block says about the class itself is kept: it is not a fact
        // about the reader.
        assert!(canonical(&not_yet).unwrap().contains("isStandardLayout"));
    }

    #[test]
    fn a_constructor_the_author_wrote_is_still_part_of_the_class() {
        // The other direction. Only the synthesised ones go.
        let without = node(
            r#"{"kind":"CXXRecordDecl","name":"Rect","inner":[
                 {"kind":"FieldDecl","name":"w_"}]}"#,
        );
        let with = node(
            r#"{"kind":"CXXRecordDecl","name":"Rect","inner":[
                 {"kind":"FieldDecl","name":"w_"},
                 {"kind":"CXXConstructorDecl","name":"Rect"}]}"#,
        );
        assert_ne!(canonical(&without).unwrap(), canonical(&with).unwrap());
    }

    #[test]
    fn a_private_field_still_moves_the_class() {
        // The row VERDICT-2 predicted. Dropping synthesised members must not
        // drop the thing that makes a private field visible: the field.
        let before = node(
            r#"{"kind":"CXXRecordDecl","name":"Rect","inner":[
                 {"kind":"FieldDecl","name":"w_"},{"kind":"FieldDecl","name":"h_"}]}"#,
        );
        let after = node(
            r#"{"kind":"CXXRecordDecl","name":"Rect","inner":[
                 {"kind":"FieldDecl","name":"w_"},{"kind":"FieldDecl","name":"h_"},
                 {"kind":"FieldDecl","name":"tag_"}]}"#,
        );
        assert_ne!(canonical(&before).unwrap(), canonical(&after).unwrap());
    }

    #[test]
    fn an_instantiation_nobody_wrote_does_not_reach_a_templates_identity() {
        // The C++ defect, in the shape clang actually emits it. `none` never
        // calls the template; `uses` calls it with an int, and clang appends
        // the instantiation to the template's own node. If that reached the
        // hash, the header's published surface would depend on who read it.
        let none = node(
            r#"{"kind":"FunctionTemplateDecl","name":"twice","inner":[
                 {"kind":"TemplateTypeParmDecl","name":"T"},
                 {"kind":"FunctionDecl","name":"twice","type":{"qualType":"T (T)"}}]}"#,
        );
        let uses = node(
            r#"{"kind":"FunctionTemplateDecl","name":"twice","inner":[
                 {"kind":"TemplateTypeParmDecl","name":"T"},
                 {"kind":"FunctionDecl","name":"twice","type":{"qualType":"T (T)"}},
                 {"kind":"FunctionDecl","name":"twice","mangledName":"??$twice@H@@YAHH@Z",
                  "type":{"qualType":"int (int)"},
                  "inner":[{"kind":"TemplateArgument"},{"kind":"ParmVarDecl","name":"v"}]}]}"#,
        );
        assert_eq!(canonical(&none).unwrap(), canonical(&uses).unwrap());
    }

    #[test]
    fn a_changed_template_body_still_moves_its_identity() {
        // The other direction, and the one that matters: dropping the
        // instantiations must not drop the pattern.
        let before = node(
            r#"{"kind":"FunctionTemplateDecl","name":"twice","inner":[
                 {"kind":"FunctionDecl","name":"twice","inner":[
                   {"kind":"BinaryOperator","opcode":"+"}]}]}"#,
        );
        let after = node(
            r#"{"kind":"FunctionTemplateDecl","name":"twice","inner":[
                 {"kind":"FunctionDecl","name":"twice","inner":[
                   {"kind":"BinaryOperator","opcode":"*"}]}]}"#,
        );
        assert_ne!(canonical(&before).unwrap(), canonical(&after).unwrap());
    }

    #[test]
    fn specializations_are_only_dropped_under_a_template() {
        // An ordinary declaration that happens to have a specialization-shaped
        // child keeps it. The rule is about a template's own children, because
        // that is the only place clang records instantiations.
        let n = node(
            r#"{"kind":"FunctionDecl","name":"f","inner":[
                 {"kind":"CXXRecordDecl","name":"Local",
                  "inner":[{"kind":"TemplateArgument"}]}]}"#,
        );
        assert!(canonical(&n).unwrap().contains("Local"));
    }

    #[test]
    fn what_an_instantiation_looks_like() {
        // An author's partial or explicit specialization is a sibling of the
        // template, so it is never offered to this function. Its kind is
        // matched anyway, because the primary template also lists it as a
        // child and that copy is redundant with the sibling.
        assert!(is_instantiation(&node(
            r#"{"kind":"ClassTemplateSpecializationDecl","name":"Box"}"#
        )));
        assert!(is_instantiation(&node(
            r#"{"kind":"FunctionDecl","name":"f","inner":[{"kind":"TemplateArgument"}]}"#
        )));
        assert!(!is_instantiation(&node(
            r#"{"kind":"FunctionDecl","name":"f","inner":[{"kind":"CompoundStmt"}]}"#
        )));
        assert!(!is_instantiation(&node(
            r#"{"kind":"TemplateTypeParmDecl","name":"T"}"#
        )));
    }

    #[test]
    fn a_scope_is_walked_through_and_not_published() {
        for kind in TRANSPARENT {
            assert!(
                kind.ends_with("Decl"),
                "a transparent scope is still a declaration node: {kind}"
            );
        }
        // A class is not transparent, and that is the C++ ceiling rather than
        // an oversight: adding a private field changes the object's layout.
        assert!(!TRANSPARENT.contains(&"CXXRecordDecl"));
        assert!(!TRANSPARENT.contains(&"RecordDecl"));
    }

    /// `typedef union { ... } cond_t;` as clang emits it, trimmed to the keys
    /// that matter. Two siblings: an unnamed tag, then the typedef that owns
    /// it. Taken from a dump rather than imagined.
    fn libuvs_idiom() -> Vec<Value> {
        vec![
            node(
                r#"{"id":"0xAAA","kind":"RecordDecl","tagUsed":"union",
                    "completeDefinition":true,"inner":[
                      {"id":"0xA1","kind":"FieldDecl","name":"handle",
                       "type":{"qualType":"void *"}},
                      {"id":"0xA2","kind":"FieldDecl","name":"waiters",
                       "type":{"qualType":"int"}}]}"#,
            ),
            node(
                r#"{"id":"0xBBB","kind":"TypedefDecl","name":"cond_t",
                    "type":{"desugaredQualType":"cond_t","qualType":"union cond_t"},
                    "inner":[{"id":"0xCCC","kind":"ElaboratedType",
                      "type":{"qualType":"union cond_t"},
                      "ownedTagDecl":{"id":"0xAAA","kind":"RecordDecl","name":""},
                      "inner":[{"id":"0xDDD","kind":"RecordType",
                        "type":{"qualType":"cond_t"},
                        "decl":{"id":"0xAAA","kind":"RecordDecl","name":""}}]}]}"#,
            ),
        ]
    }

    #[test]
    fn an_unnamed_tag_is_published_under_the_typedef_that_names_it() {
        // The declaration that made the mechanism refuse libuv outright. The
        // tag has no name of its own, so the only thing a unit can write is
        // `cond_t`, and that is what it must be published as.
        let decls = libuvs_idiom();
        let owners = typedef_owners(&decls);
        assert_eq!(publish_names(&decls[0], &owners), vec!["cond_t"]);
        assert_eq!(publish_names(&decls[1], &owners), vec!["cond_t"]);
    }

    #[test]
    fn the_typedef_link_comes_from_the_compiler_not_from_position() {
        // ownedTagDecl is clang's own statement of which tag the typedef names.
        // Pairing them by position would be a parser of our own.
        let owners = typedef_owners(&libuvs_idiom());
        assert_eq!(owners.get("0xAAA").map(String::as_str), Some("cond_t"));
        // A typedef of a *named* tag claims nothing: the tag speaks for itself.
        let named = vec![node(
            r#"{"id":"0xE","kind":"TypedefDecl","name":"pair_t",
                "type":{"qualType":"struct named_pair"},
                "inner":[{"kind":"ElaboratedType",
                  "ownedTagDecl":{"id":"0xF","kind":"RecordDecl","name":"named_pair"}}]}"#,
        )];
        assert!(typedef_owners(&named).is_empty());
    }

    #[test]
    fn a_tag_that_names_itself_is_unaffected() {
        // The shape every Collection program uses, and the reason none of this
        // was ever reached. It must still publish exactly one name.
        let decls = vec![node(
            r#"{"id":"0x1","kind":"RecordDecl","name":"rect","tagUsed":"struct",
                "inner":[{"kind":"FieldDecl","name":"w"}]}"#,
        )];
        let owners = typedef_owners(&decls);
        assert_eq!(publish_names(&decls[0], &owners), vec!["rect"]);
    }

    #[test]
    fn an_enums_constants_are_published_names() {
        // The half that was a wrong answer rather than a refusal. A unit writes
        // `A`, never `E`, so publishing only `E` meant nobody cited the enum
        // and a changed constant moved no key. Measured on a real fixture: the
        // key held at eb8d42ac67a5 across `A = 1` and `A = 7` while the object
        // bytes changed.
        let decls = vec![node(
            r#"{"id":"0x1","kind":"EnumDecl","name":"E","inner":[
                 {"id":"0x2","kind":"EnumConstantDecl","name":"A",
                  "type":{"qualType":"int"}},
                 {"id":"0x3","kind":"EnumConstantDecl","name":"B",
                  "type":{"qualType":"int"}}]}"#,
        )];
        let owners = typedef_owners(&decls);
        assert_eq!(publish_names(&decls[0], &owners), vec!["A", "B", "E"]);
    }

    #[test]
    fn a_constant_pool_enum_is_citable_without_any_tag_at_all() {
        // libuv's handle flags: `enum { UV_HANDLE_CLOSING = 1, ... }` with no
        // tag and no typedef. Nothing names the enum and every unit uses it.
        let decls = vec![node(
            r#"{"id":"0x1","kind":"EnumDecl","inner":[
                 {"id":"0x2","kind":"EnumConstantDecl","name":"UV_HANDLE_CLOSING"},
                 {"id":"0x3","kind":"EnumConstantDecl","name":"UV_HANDLE_CLOSED"}]}"#,
        )];
        let owners = typedef_owners(&decls);
        assert_eq!(
            publish_names(&decls[0], &owners),
            vec!["UV_HANDLE_CLOSED", "UV_HANDLE_CLOSING"]
        );
    }

    #[test]
    fn a_typedefd_enum_publishes_both_the_typedef_and_the_constants() {
        // `typedef enum { MODE_ONCE } uv_run_mode;` — 14 of libuv's
        // declarations. The typedef name is what appears in a function
        // signature; the constants are what appears in a call. Both are needed,
        // and publishing only the typedef would be the enum defect again.
        let decls = vec![
            node(
                r#"{"id":"0xAAA","kind":"EnumDecl","inner":[
                     {"id":"0x2","kind":"EnumConstantDecl","name":"MODE_ONCE"},
                     {"id":"0x3","kind":"EnumConstantDecl","name":"MODE_FOREVER"}]}"#,
            ),
            node(
                r#"{"id":"0xBBB","kind":"TypedefDecl","name":"uv_run_mode",
                    "inner":[{"kind":"ElaboratedType",
                      "ownedTagDecl":{"id":"0xAAA","kind":"EnumDecl","name":""}}]}"#,
            ),
        ];
        let owners = typedef_owners(&decls);
        assert_eq!(
            publish_names(&decls[0], &owners),
            vec!["MODE_FOREVER", "MODE_ONCE", "uv_run_mode"]
        );
    }

    #[test]
    fn a_declaration_with_nothing_to_cite_is_still_refused() {
        // The refusal is narrower, not gone. An unnamed record nobody names
        // publishes nothing a unit could write, and a key that silently leaves
        // it out is principle 7's failure.
        let decls = vec![node(
            r#"{"id":"0x1","kind":"RecordDecl","tagUsed":"struct",
                "inner":[{"kind":"FieldDecl","name":"x"}]}"#,
        )];
        assert!(publish_names(&decls[0], &typedef_owners(&decls)).is_empty());
        // And an enum with no constants names nothing either.
        let empty = vec![node(r#"{"id":"0x1","kind":"EnumDecl","inner":[]}"#)];
        assert!(publish_names(&empty[0], &typedef_owners(&empty)).is_empty());
    }

    #[test]
    fn every_name_an_enum_publishes_moves_together() {
        // The imprecision this buys, stated as a test so it is a decision
        // rather than a surprise: change one constant and every constant's
        // identity moves, because the published body is the whole enum.
        let before = node(
            r#"{"id":"0x1","kind":"EnumDecl","name":"E","inner":[
                 {"kind":"EnumConstantDecl","name":"A",
                  "inner":[{"kind":"ConstantExpr","value":"1"}]},
                 {"kind":"EnumConstantDecl","name":"B"}]}"#,
        );
        let after = node(
            r#"{"id":"0x1","kind":"EnumDecl","name":"E","inner":[
                 {"kind":"EnumConstantDecl","name":"A",
                  "inner":[{"kind":"ConstantExpr","value":"7"}]},
                 {"kind":"EnumConstantDecl","name":"B"}]}"#,
        );
        assert_ne!(canonical(&before).unwrap(), canonical(&after).unwrap());
        // B's published identity is that same body, so B moves too.
        assert_eq!(publish_names(&before, &BTreeMap::new()), vec!["A", "B", "E"]);
    }

    #[test]
    fn a_macro_cannot_hide_which_file_a_declaration_is_in() {
        // signal.c's shape, verbatim from the dump. A plain loc is taken as
        // before; a macro's loc is read through to whichever sub-location names
        // a file, or the rest of the unit is attributed to the last header.
        let plain = node(r#"{"offset":1,"file":"a.c","line":1,"col":1}"#);
        assert_eq!(file_of(&plain), Some("a.c"));

        let macro_arg = node(
            r#"{"spellingLoc":{"offset":1316,"file":"src/win/signal.c","line":30},
                "expansionLoc":{"offset":1308,"col":1,"isMacroArgExpansion":true}}"#,
        );
        assert_eq!(file_of(&macro_arg), Some("src/win/signal.c"));

        // A macro body in one file, invoked in another: the declaration lands
        // where it was invoked, so the expansion wins over the spelling.
        let from_body = node(
            r#"{"spellingLoc":{"file":"src/win/tree.h","line":9},
                "expansionLoc":{"file":"src/win/signal.c","line":30}}"#,
        );
        assert_eq!(file_of(&from_body), Some("src/win/signal.c"));

        // Nothing to go on: the caller keeps the file it was carrying, which is
        // clang's own rule for a loc that names none.
        assert_eq!(file_of(&node(r#"{"offset":9,"line":2}"#)), None);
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
    fn an_anonymous_types_position_is_stripped_rather_than_refused() {
        // This used to be a refusal, and the refusal refused all of libuv. The
        // position goes; the enclosing type and the tag word stay, so two
        // anonymous members of different types are still told apart.
        let anon = node(
            r#"{"kind":"FieldDecl","name":"unused_",
                "type":{"qualType":"struct uv_cond_t::(unnamed at C:\\x\\uv\\win.h:251:3)"}}"#,
        );
        let out = canonical(&anon).unwrap();
        assert!(out.contains("uv_cond_t::(unnamed)"), "{out}");
        assert!(!out.contains("251"), "{out}");
        assert!(!out.contains("win.h"), "{out}");
    }

    #[test]
    fn moving_an_anonymous_member_down_the_file_is_free() {
        // The thing the position cost: the same declaration at two offsets.
        let early = node(
            r#"{"kind":"FieldDecl","name":"u",
                "type":{"qualType":"union s::(unnamed at a.h:10:3)"}}"#,
        );
        let late = node(
            r#"{"kind":"FieldDecl","name":"u",
                "type":{"qualType":"union s::(unnamed at a.h:900:3)"}}"#,
        );
        assert_eq!(canonical(&early).unwrap(), canonical(&late).unwrap());
    }

    #[test]
    fn two_anonymous_members_of_different_types_are_still_distinct() {
        let a = node(r#"{"kind":"FieldDecl","type":{"qualType":"union a::(unnamed at x.h:1:1)"}}"#);
        let b = node(r#"{"kind":"FieldDecl","type":{"qualType":"union b::(unnamed at x.h:1:1)"}}"#);
        assert_ne!(canonical(&a).unwrap(), canonical(&b).unwrap());
    }

    #[test]
    fn a_path_with_brackets_in_it_does_not_truncate_the_rewrite() {
        // The defect this found when it was first written: scanning to the
        // first ')' stops inside "C:\Program Files (x86)\" and leaves half a
        // Windows path in the identity.
        let sdk = r"union _INPUT_RECORD::(unnamed at C:\Program Files (x86)\Windows Kits\10\wincontypes.h:60:5)";
        let out = normalise_spelling(sdk);
        assert_eq!(out, "union _INPUT_RECORD::(unnamed)", "{out}");
        assert!(check_spelling(&out).is_ok());
    }

    #[test]
    fn the_tag_word_survives_and_so_does_everything_else() {
        assert_eq!(
            normalise_spelling("union (unnamed union at C:\\k\\inaddr.h:32:5)"),
            "union (unnamed union)"
        );
        assert_eq!(
            normalise_spelling("struct _LARGE_INTEGER::(anonymous at C:\\k\\winnt.h:901:5)"),
            "struct _LARGE_INTEGER::(anonymous)"
        );
        // Anything without the shape is returned untouched, including the
        // ordinary spellings that are most of the dump.
        for plain in ["const struct rect *", "int (int)", "void *", "cond_t *"] {
            assert_eq!(normalise_spelling(plain), plain);
        }
        // " at " in a string that is not a position is left alone.
        assert_eq!(normalise_spelling("char[20] at rest"), "char[20] at rest");
    }

    #[test]
    fn a_position_the_normaliser_does_not_understand_is_still_refused() {
        // The net stays. A marker with no :line:col after it is a shape nobody
        // has measured, and the answer to a question we cannot answer is never
        // "unchanged".
        let odd = node(
            r#"{"kind":"VarDecl","name":"v",
                "type":{"qualType":"struct (unnamed at somewhere-unexpected)"}}"#,
        );
        let err = canonical(&odd).unwrap_err().to_string();
        assert!(err.contains("source position"), "{err}");
        // And a lambda, which was never on the list at all.
        assert!(check_spelling("(lambda at f.cpp:3:5)").is_err());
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
            fingerprint(&self.0.join("src/a.c"), tc, &headers, &None, None).unwrap()
        }

        /// The narrow form: `src/a.c` reads only `include/shape.h`.
        fn narrow(&self, tc: &Toolchain) -> Identity {
            let headers = headers_of(&self.0).unwrap();
            let closure = vec!["include/shape.h".to_string()];
            fingerprint(&self.0.join("src/a.c"), tc, &headers, &None, Some(&closure)).unwrap()
        }

        fn write(&self, rel: &str, body: &str) {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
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

    /// THE OWN-PARSE KEY MUST IDENTIFY THE COMPILER THAT MADE THE OBJECT.
    ///
    /// Under `--policy published` the object in the catalogue is emitted by
    /// OUR compiler - `native::decide` says so in as many words: "the object
    /// is produced by OUR compiler here, not by the toolchain named on the
    /// command line". The key it is filed under carries `cc`, `cc.version`
    /// and `cc.flags`, which describe the EXTERNAL toolchain that did not
    /// build it, plus `unit.rules` (a hand-written string about the publish
    /// rules), a constant `key.parser` and the system include path.
    ///
    /// So a change to `src/cc/x86.rs` moves no key, `catalogue::restore`
    /// hands back the bytes the previous code generator emitted, and nothing
    /// reports anything. That is the missed change this project calls the only
    /// fatal direction - and it is reachable by fixing the packed-struct ABI
    /// in `cc::x86::classify`, which changes objects and touches no publish
    /// rule.
    ///
    /// The libclang route already does this right: it records
    /// `key.parser = clang_getClangVersion()`, "a different libclang is a
    /// different AST". Ours records a constant.
    ///
    /// READ FROM THE SOURCE because `own_parse` hands back an identity and
    /// not the stream it was hashed from, and the mechanism is this tree's
    /// own: `native::tests` reads `measure.py` and four tests in
    /// `crate::harnesses` read `tools/all.sh` for invariants of exactly this
    /// shape.
    #[test]
    fn the_own_parse_key_names_the_compiler_that_emitted_the_object() {
        const SOURCE: &str = include_str!("interface.rs");
        let at = SOURCE
            .find("pub fn own_parse(")
            .expect("own_parse is in this file");
        let body = &SOURCE[at..];
        // BY LINES, NOT BY A SEARCH FOR A BRACE ON ITS OWN LINE: half the
        // files in this tree are CRLF, that pattern never matches in one, and
        // the slice then ran to the end of the file - where every word anybody
        // looks for is present somewhere. This test passed while asserting
        // nothing, which is the one outcome this suite may not produce.
        let body: String = body
            .lines()
            .take_while(|l| *l != "}")
            .collect::<Vec<&str>>()
            .join("\n");
        let body = body.as_str();
        assert!(
            body.contains("CARGO_PKG_VERSION"),
            "own_parse's key carries no fact about THIS binary, and under \
`--policy published` this binary is what emitted the object. Change the code \
generator, rebuild, and every object stored by that policy is still \
recognised"
        );
    }

    /// THE SAME DEFECT, ASKED OF THE VALUE RATHER THAN OF THE SOURCE.
    ///
    /// The test above reads this file's text, because `own_parse` returns an
    /// identity and not the stream it was hashed from. This one asks what
    /// that fact is computed OVER, which is the half that decides whether it
    /// works at all: a key carrying `CARGO_PKG_VERSION` and nothing else
    /// would satisfy the text above and would not move when a dirty tree is
    /// rebuilt, so the scenario the two of them exist for - change
    /// `cc::x86::classify`, rebuild, serve the object the old code generator
    /// emitted - would stand with a green suite over it.
    ///
    /// BORN GREEN, with the fix. It guards it; it did not find it.
    #[test]
    fn the_compiler_fact_is_computed_over_the_code_generator() {
        assert!(
            C_FRONT_END.iter().any(|s| s.contains("fn classify(")),
            "the ABI classifier's own text is not in the stream, so fixing \
the packed-struct class would move no key"
        );
        assert!(
            BACK_END.iter().all(|s| s.len() > 1_000),
            "a back-end source in the stream is empty, so the object writer \
is not covered"
        );
        assert_ne!(
            ours_code(false),
            ours_code(true),
            "a change to the C++ parser is not a change to the C compiler"
        );
        assert_eq!(
            ours_code(false),
            ours_code(false),
            "the fact has to be stable inside one process"
        );
        assert_ne!(
            digest_of(C_FRONT_END),
            digest_of(&C_FRONT_END[..1]),
            "the digest does not depend on the files in the list"
        );
    }

    #[test]
    fn the_rules_have_not_changed_silently() {
        // Not a snapshot for its own sake. The fingerprint index answers "what
        // key do these bytes have" without asking the compiler, and that answer
        // is only valid for one version of the walk. If this fails, the rules
        // moved and EXTRACTION_RULES has to move with them — otherwise every
        // catalogue in existence keeps serving keys the old rules computed.
        let mut stream = String::new();
        for k in OMIT {
            stream.push_str(k);
            stream.push('\n');
        }
        for k in TRANSPARENT {
            stream.push_str(k);
            stream.push('\n');
        }
        // Matched by shape rather than by a table, so the rule itself is
        // what goes in. Changing the suffix changes the digest.
        stream.push_str("skip kinds ending in Comment\n");
        stream.push_str("skip isImplicit at the top level\n");
        assert_eq!(
            hash_bytes(stream.as_bytes()).short(),
            "6285ee863299",
            "the omission or scope tables changed; bump EXTRACTION_RULES and this digest"
        );
    }

    // ---------------------------------------------- the narrow fingerprint
    //
    // Experiment 019 measured the broad form costing 47% of a replay's wall
    // time on commits that touched a header nothing read. These lock the
    // narrow form's safety cases, one test per case in `fingerprint`'s doc.

    #[test]
    fn a_header_this_unit_does_not_read_is_ignored() {
        // The whole point. `src/a.c` includes shape.h and nothing else, so a
        // change to an unrelated header must not cost it a derivation.
        let s = Scratch::new("narrow-unrelated");
        let tc = fake_cc();
        s.write("src/unix/internal.h", "int unrelated(void);\n");
        let before = s.narrow(&tc);
        s.write("src/unix/internal.h", "int unrelated(int);\n");
        assert_eq!(
            before,
            s.narrow(&tc),
            "a header outside this unit's closure moved its fingerprint"
        );
        // And the broad form is the behaviour being replaced: it does move.
        let broad_before = s.print(&tc);
        s.write("src/unix/internal.h", "int unrelated(long);\n");
        assert_ne!(broad_before, s.print(&tc));
    }

    #[test]
    fn a_header_this_unit_does_read_still_moves_it() {
        let s = Scratch::new("narrow-read");
        let tc = fake_cc();
        let before = s.narrow(&tc);
        s.write("include/shape.h", "int f(int);\n");
        assert_ne!(before, s.narrow(&tc));
    }

    #[test]
    fn deleting_a_header_this_unit_read_moves_it() {
        // `absent` is written into the stream rather than the line being
        // skipped. Skipping would make a deletion invisible, and a deletion is
        // exactly the change most likely to break a build.
        let s = Scratch::new("narrow-deleted");
        let tc = fake_cc();
        let before = s.narrow(&tc);
        std::fs::remove_file(s.0.join("include/shape.h")).unwrap();
        assert_ne!(before, s.narrow(&tc), "a deleted header went unnoticed");
    }

    #[test]
    fn a_new_header_appearing_moves_every_narrow_fingerprint() {
        // Through -I search order a new file can shadow one this unit already
        // reads, with no file in the closure changing its bytes. The digest of
        // all project header NAMES is what catches it.
        let s = Scratch::new("narrow-shadow");
        let tc = fake_cc();
        let before = s.narrow(&tc);
        s.write("src/shape.h", "int f(void);\n");
        assert_ne!(
            before,
            s.narrow(&tc),
            "a header that could shadow one this unit reads went unnoticed"
        );
    }

    #[test]
    fn the_narrow_and_broad_forms_never_collide() {
        // They are different questions about the same bytes. A note filed
        // under one must never be found by the other, or a key computed over
        // the whole tree would answer a question about one unit's closure.
        let s = Scratch::new("narrow-distinct");
        let tc = fake_cc();
        assert_ne!(s.print(&tc), s.narrow(&tc));
    }

    #[test]
    fn a_closure_naming_a_header_that_is_gone_is_not_the_same_as_no_closure() {
        let s = Scratch::new("narrow-vs-none");
        let tc = fake_cc();
        let headers = headers_of(&s.0).unwrap();
        let empty: Vec<String> = Vec::new();
        let covering_nothing =
            fingerprint(&s.0.join("src/a.c"), &tc, &headers, &None, Some(&empty)).unwrap();
        let covering_everything =
            fingerprint(&s.0.join("src/a.c"), &tc, &headers, &None, None).unwrap();
        assert_ne!(covering_nothing, covering_everything);
    }

    #[test]
    fn a_dependency_list_naming_nothing_in_the_project_is_refused() {
        // An empty closure is a fingerprint over no headers, which recognises
        // a unit whatever its headers say. Refusing is the only safe answer,
        // and it has to be checked because the compiler exits 0.
        let s = Scratch::new("closure-empty");
        let dep = s.0.join("u.d");
        std::fs::write(&dep, "u.o: C:/sdk/stdio.h\n").unwrap();
        let project = resolve(&s.0).unwrap();
        let err = read_closure(&dep, &project).unwrap_err();
        assert!(err.to_string().contains("no file inside"), "{err}");
    }

    #[test]
    fn a_missing_dependency_list_is_refused_rather_than_read_as_empty() {
        let s = Scratch::new("closure-missing");
        let project = resolve(&s.0).unwrap();
        let err = read_closure(&s.0.join("nothing.d"), &project).unwrap_err();
        assert!(err.to_string().contains("never 'unchanged'"), "{err}");
    }

    #[test]
    fn a_closure_holds_project_files_and_drops_the_toolchains() {
        let s = Scratch::new("closure-filter");
        let dep_path = s.0.join("u.d");
        let a = s.0.join("src/a.c").to_string_lossy().replace('\\', "/");
        let h = s.0.join("include/shape.h").to_string_lossy().replace('\\', "/");
        std::fs::write(
            &dep_path,
            format!("u.o: {a} {h} C:/Program\\ Files/sdk/stdio.h\n"),
        )
        .unwrap();
        let project = resolve(&s.0).unwrap();
        let reads = read_closure(&dep_path, &project).unwrap();
        assert_eq!(reads, vec!["include/shape.h", "src/a.c"]);
    }

    #[test]
    fn the_rules_version_is_part_of_the_fingerprint() {
        let s = Scratch::new("rules");
        let tc = fake_cc();
        let headers = headers_of(&s.0).unwrap();
        let real = fingerprint(&s.0.join("src/a.c"), &tc, &headers, &None, None).unwrap();
        // The same inputs under a different rule version must fingerprint
        // differently, or an old catalogue answers for a new mechanism.
        let other = hash_bytes(
            real.full()
                .replace(EXTRACTION_RULES, "something-else")
                .as_bytes(),
        );
        assert_ne!(real, other);
        assert!(!EXTRACTION_RULES.is_empty());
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
            fingerprint(&s.0.join("src/a.c"), &tc, &headers, &Some(hash_bytes(b"uncapped")), None)
                .unwrap();
        assert_ne!(unmeasured, measured);
    }

    #[test]
    fn a_missing_source_is_an_error_not_a_fingerprint() {
        let s = Scratch::new("missing");
        let tc = fake_cc();
        let headers = headers_of(&s.0).unwrap();
        assert!(fingerprint(&s.0.join("src/gone.c"), &tc, &headers, &None, None).is_err());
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
            own_names: BTreeSet::new(),
            uses: Vec::new(),
            reads: Vec::new(),
            published,
            identity: hash_bytes(b"key"),
            canonical: String::new(),
            dump_bytes: 0,
            micros: 0,
            phases: Phases::default(),
        }
    }
}
