//! Linking Go — resolution across the packages a program pulls in.
//!
//! [`crate::goobj`] reads one object. [`crate::gopcln`] builds the table the
//! runtime reads at start-up. This is the piece between them: the whole
//! program's symbols, resolved.
//!
//! ## What a hello-world actually is
//!
//! Measured on this machine rather than estimated: **31 packages**, 16 MB of
//! archives, **163,042 relocations**, and 1,482 functions in the binary `go
//! build` produces. The relocation count is the misleading number. By type:
//!
//! ```text
//! R_DWARFSECREF, R_DWTXTADDR_*   112,671   debug information, not emitted
//! R_ADDR, R_CALL, R_PCREL,
//! R_ADDROFF, R_METHODOFF,
//! R_TLS_LE                        46,573   write bytes
//! R_USETYPE, R_USEIFACE,
//! R_CALLIND, R_INITORDER           7,708   markers; write nothing
//! ```
//!
//! So **six** relocation types have to be applied. The rest are either debug
//! information a linker that emits none can drop, or markers that exist to
//! keep a symbol alive through dead-code elimination and patch no bytes.
//!
//! ## Why resolution is the hard part and not the relocations
//!
//! A Go relocation names its target by a `(package, index)` pair, and the
//! package half is usually not a package. Where the 163,042 targets point:
//!
//! ```text
//! this object's own definitions   82,410
//! no-package definitions/refs     64,481
//! content-hashed definitions      12,142
//! runtime builtins                 3,024
//! an imported package                471
//! ```
//!
//! Only those last 471 carry a `RefName` entry that says what they are
//! called. Everything else is an index into one of four other tables, and
//! three of those tables are in the object while the fourth -
//! [`crate::gobuiltins`] - is a fixed list the compiler and linker both
//! carry and neither writes down. Resolution is therefore five different
//! lookups wearing one shape, which is why it is a module rather than a
//! function.

use crate::gobuiltins;
use crate::goobj::{self, pkg, Object, Sym, SymRef};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One program's objects, with everything needed to resolve a reference.
pub struct Program {
    /// Every object, in the order the archives were given.
    pub objects: Vec<Object>,
    /// Import path to the object that defines that package.
    pub by_path: BTreeMap<String, usize>,
    /// Which object each archive came from, for an error message.
    pub from: Vec<PathBuf>,
}

/// What a reference resolved to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// A symbol with a name and the calling convention that name was
    /// declared with.
    ///
    /// A NAME IS NOT AN IDENTITY IN GO. With register ABI wrappers turned on
    /// - and this toolchain reports `regabiwrappers` in every object's
    /// preamble - one function can be two symbols: `runtime.rt0_go` is 378
    /// bytes of assembly at ABI0 and a 24-byte wrapper at ABIInternal. Keyed
    /// on the name alone, the first one seen wins and the program jumps into
    /// a wrapper that tail-calls the body it just replaced.
    Named { name: String, abi: u16 },
    /// A definition Go did not name - the per-function metadata, which is
    /// real content reached only through the object that holds it.
    ///
    /// WHICH OF THE FOUR TABLES IS PART OF THE ANSWER. This used to carry an
    /// object and an index and nothing else, and every caller then guessed:
    /// it tried the object's own definitions, then the short-hashed, then the
    /// hashed, then the no-package ones, and took the first table that had
    /// anything at that index. The own table nearly always does.
    ///
    /// A pc-value program is content-addressed - that is the whole point of
    /// hashing it - so a function's stack-pointer table lives in the hashed
    /// table at index n, and what came back was the object's own definition
    /// number n: unrelated bytes, read as a pc-value program. The runtime got
    /// as far as starting the scheduler and the collector, then threw
    /// "invalid runtime symbol table" out of `pcvalue`, having walked a table
    /// whose program counter never advanced.
    ///
    /// `resolve` knew the table all along; it discarded it one line before
    /// returning.
    Anonymous {
        object: usize,
        table: crate::golayout::Table,
        index: u32,
    },
    /// Nothing: the nil symbol reference, which Go writes where there is no
    /// target at all.
    Nothing,
}

/// Why a reference could not be resolved.
#[derive(Clone, Debug)]
pub struct Unresolved {
    /// Which object made the reference.
    pub object: usize,
    /// The reference itself.
    pub sym: SymRef,
    /// What stopped it, in words.
    pub why: String,
}

impl Program {
    /// Load every package's archive, reading the Go object inside each.
    ///
    /// Each pair is an import path and the archive holding that package,
    /// which is what `importcfg.link` carries. AN ARCHIVE DOES NOT SAY WHAT
    /// PACKAGE IT IS: the first version of this read the second line of the
    /// text preamble, which is `main` when `go tool compile` is run by hand
    /// and `build id "..."` for anything out of the build cache. So every
    /// imported-package reference failed to resolve - all 471 - and the error
    /// blamed two packages that were never missing. Go's own linker is handed
    /// the same mapping, for the same reason.
    pub fn load(packages: &[(String, PathBuf)]) -> Result<Program, String> {
        let mut objects = Vec::new();
        let mut from = Vec::new();
        let mut by_path = BTreeMap::new();
        for (path, a) in packages {
            let bytes = std::fs::read(a).map_err(|e| format!("{}: {e}", a.display()))?;
            let members: Vec<(String, Vec<u8>)> = if crate::elf::is_archive(&bytes) {
                crate::elf::ar_members(&a.display().to_string(), &bytes)?
            } else {
                vec![(a.display().to_string(), bytes)]
            };
            for (name, mb) in members {
                if !goobj::is_go_object(&mb) {
                    continue;
                }
                // THE EXPORT DATA IS IN THE SAME FORMAT AS THE CODE, and is
                // not code. `ar` stores a short member name with a trailing
                // slash, so comparing against `__.PKGDEF` matched nothing and
                // every package's published surface was loaded as a second
                // object: 60 objects out of 31 archives, carrying references
                // to packages the code never mentions.
                if name.trim_end_matches('/') == "__.PKGDEF" {
                    continue;
                }
                let o = goobj::parse(&format!("{}({name})", a.display()), &mb)?;
                by_path.entry(path.clone()).or_insert(objects.len());
                objects.push(o);
                from.push(a.clone());
            }
        }
        if objects.is_empty() {
            return Err(
                "no Go objects: every archive given held no `_go_.o`, which is \
the member `go tool compile` writes the object into"
                    .into(),
            );
        }
        Ok(Program {
            objects,
            by_path,
            from,
        })
    }

    /// What one reference, made by object `oi`, points at.
    ///
    /// FIVE TABLES, ONE SHAPE. The package half of a reference is a table
    /// selector for every value but an ordinary package index, and the
    /// selectors sit at the TOP of the range counting down - so a reader that
    /// treats a large number as an index reads the wrong table rather than
    /// failing.
    pub fn resolve(&self, oi: usize, r: SymRef) -> Result<Resolved, Unresolved> {
        let fail = |why: String| Unresolved {
            object: oi,
            sym: r,
            why,
        };
        let o = &self.objects[oi];
        if r.is_nil() {
            return Ok(Resolved::Nothing);
        }
        let named = |s: &Sym, table: crate::golayout::Table, index: u32| {
            if s.name.is_empty() {
                Resolved::Anonymous {
                    object: oi,
                    table,
                    index,
                }
            } else {
                Resolved::Named {
                    name: s.name.clone(),
                    abi: s.abi,
                }
            }
        };
        match r.pkg {
            pkg::SELF => o
                .symbols
                .get(r.sym as usize)
                .map(|s| named(s, crate::golayout::Table::Own, r.sym))
                .ok_or_else(|| {
                    fail(format!(
                        "index {} into this object's own {} definitions",
                        r.sym,
                        o.symbols.len()
                    ))
                }),
            pkg::HASHED64 => o
                .hashed64defs
                .get(r.sym as usize)
                .map(|s| named(s, crate::golayout::Table::Hashed64, r.sym))
                .ok_or_else(|| {
                    fail(format!(
                        "index {} into {} short-hashed definitions",
                        r.sym,
                        o.hashed64defs.len()
                    ))
                }),
            pkg::HASHED => o
                .hasheddefs
                .get(r.sym as usize)
                .map(|s| named(s, crate::golayout::Table::Hashed, r.sym))
                .ok_or_else(|| {
                    fail(format!(
                        "index {} into {} hashed definitions",
                        r.sym,
                        o.hasheddefs.len()
                    ))
                }),
            // THE INDEX COUNTS THROUGH THE DEFINITIONS AND THEN THE
            // REFERENCES, as though the two tables were one. Only the
            // references have their names in the RefName block.
            pkg::NONE => match o.nonpkg_name(r.sym) {
                Some((name, abi)) => Ok(Resolved::Named { name, abi }),
                None => {
                    let total = o.nonpkgdefs.len() + o.nonpkgrefs.len();
                    if (r.sym as usize) < total {
                        Ok(Resolved::Anonymous {
                            object: oi,
                            table: crate::golayout::Table::NonPkg,
                            index: r.sym,
                        })
                    } else {
                        Err(fail(format!(
                            "index {} into {} no-package definitions and {} \
references, which together are {total}",
                            r.sym,
                            o.nonpkgdefs.len(),
                            o.nonpkgrefs.len()
                        )))
                    }
                }
            },
            // A FIXED LIST NEITHER SIDE WRITES DOWN. See `crate::gobuiltins`.
            pkg::BUILTIN => gobuiltins::at(r.sym)
                .map(|b| Resolved::Named {
                    name: b.name.to_string(),
                    abi: u16::from(b.abi),
                })
                .ok_or_else(|| {
                    fail(format!(
                        "builtin {} and the table generated from this \
toolchain has {}. A newer Go adds to the end of that list, so this means the \
table needs regenerating rather than patching",
                        r.sym,
                        gobuiltins::BUILTINS.len()
                    ))
                }),
            // An ordinary package index. One-based: index 1 is the first entry
            // of the object's own package table.
            other => {
                let Some(path) = o.packages.get(other as usize) else {
                    return Err(fail(format!(
                        "package index {other} and this object names {} \
packages",
                        o.packages.len()
                    )));
                };
                let Some(&target) = self.by_path.get(path) else {
                    return Err(fail(format!(
                        "package `{path}`, whose object was not among the \
archives given"
                    )));
                };
                self.objects[target]
                    .symbols
                    .get(r.sym as usize)
                    .map(|s| {
                        if s.name.is_empty() {
                            // An imported package's references index that
                            // package's OWN definitions.
                            Resolved::Anonymous {
                                object: target,
                                table: crate::golayout::Table::Own,
                                index: r.sym,
                            }
                        } else {
                            Resolved::Named {
                                name: s.name.clone(),
                                abi: s.abi,
                            }
                        }
                    })
                    .ok_or_else(|| {
                        fail(format!(
                            "index {} into `{path}`'s {} definitions",
                            r.sym,
                            self.objects[target].symbols.len()
                        ))
                    })
            }
        }
    }

    /// Resolve every relocation in the program and report what did not.
    pub fn resolve_all(&self) -> (usize, Vec<Unresolved>) {
        let mut done = 0usize;
        let mut bad = Vec::new();
        for (oi, o) in self.objects.iter().enumerate() {
            for s in o
                .symbols
                .iter()
                .chain(o.hashed64defs.iter())
                .chain(o.hasheddefs.iter())
                .chain(o.nonpkgdefs.iter())
            {
                for r in &s.relocs {
                    match self.resolve(oi, r.sym) {
                        Ok(_) => done += 1,
                        Err(u) => bad.push(u),
                    }
                }
                for a in &s.aux {
                    match self.resolve(oi, a.sym) {
                        Ok(_) => done += 1,
                        Err(u) => bad.push(u),
                    }
                }
            }
        }
        (done, bad)
    }

    /// Every named definition in the program, and how many objects define it.
    ///
    /// A name defined twice is a real condition in Go - a content-hashed
    /// symbol is deliberately the same in every object that needs it - so
    /// this counts rather than refusing.
    pub fn definitions(&self) -> BTreeMap<String, usize> {
        let mut out: BTreeMap<String, usize> = BTreeMap::new();
        for o in &self.objects {
            for s in o
                .symbols
                .iter()
                .chain(o.hashed64defs.iter())
                .chain(o.hasheddefs.iter())
                .chain(o.nonpkgdefs.iter())
            {
                if !s.name.is_empty() {
                    *out.entry(s.name.clone()).or_insert(0) += 1;
                }
            }
        }
        out
    }

    /// Every function in the program: a text symbol with a name.
    pub fn functions(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for o in &self.objects {
            for s in o.symbols.iter().chain(o.nonpkgdefs.iter()) {
                // Kind 1 is STEXT. Kind 2 is the FIPS variant, which this
                // toolchain does not emit but which is still text.
                if (s.kind == 1 || s.kind == 2) && !s.name.is_empty() {
                    out.push(s.name.clone());
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// Read `importcfg.link`: the mapping Go's own linker is handed.
///
/// Lines of `packagefile <import path>=<archive>`, and others this ignores.
/// `go build -work -x` leaves the file in its work directory, and it is the
/// authoritative list: `go list -deps` named a different set, and neither the
/// archives nor the objects carry the mapping at all.
/// AND THE ARCHIVES IT NAMES ARE PATHS ON THE MACHINE THAT BUILT THEM, which
/// is not always the machine linking. MEASURED: the file `go build -work`
/// leaves on this host names `/tmp/go-build.../_pkg_.a` and nine packages
/// under `~/.cache/go-build`, and our linker running on Windows reported
/// `The system cannot find the path specified` on the first of them. The
/// command line can be translated by the caller; the inside of this file
/// cannot, because nothing knows these names until it is read here. So the
/// same declared root [`crate::elf`] resolves a linker script's inputs
/// against resolves these, and for the same reason.
pub fn importcfg(path: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    importcfg_rooted(path, crate::elf::declared_root().as_deref())
}

/// [`importcfg`] with the root stated instead of declared, so that a test can
/// build the situation rather than describe it.
fn importcfg_rooted(path: &Path, root: Option<&Path>) -> Result<Vec<(String, PathBuf)>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("packagefile ") else {
            continue;
        };
        let Some((pkg, file)) = rest.split_once('=') else {
            return Err(format!(
                "{}: a packagefile line names a package with no archive after \
the equals sign",
                path.display()
            ));
        };
        out.push((
            pkg.trim().to_string(),
            crate::elf::rooted(Path::new(file.trim()), root),
        ));
    }
    if out.is_empty() {
        return Err(format!(
            "{}: no `packagefile` lines, so it is not an importcfg",
            path.display()
        ));
    }
    Ok(out)
}

/// Load the archives and report what resolved.
///
/// Reached from `librarian golink <archive>...`. It resolves and reports
/// rather than linking: the layout, the relocations and the moduledata are
/// the pieces after this one, and `crate::linker::PROTOCOLS` says so.
pub fn report_cmd(packages: &[(String, PathBuf)]) -> Result<(), String> {
    run(packages, None)
}

/// Link these packages into `out`.
///
/// The same work as [`report_cmd`] with the destination stated rather than
/// read out of the environment, which is what [`crate::linker::GoLinker`]
/// needs: a linker whose output path comes from an environment variable is a
/// linker nobody else can call.
pub fn link_to(packages: &[(String, PathBuf)], out: &Path) -> Result<(), String> {
    run(packages, Some(out))
}

fn run(packages: &[(String, PathBuf)], out: Option<&Path>) -> Result<(), String> {
    let p = Program::load(packages)?;
    println!(
        "{} object(s) from {} package(s), {} of them named",
        p.objects.len(),
        packages.len(),
        p.by_path.len()
    );
    let defs = p.definitions();
    let funcs = p.functions();
    println!(
        "  {} distinct named definition(s), {} of them functions",
        defs.len(),
        funcs.len()
    );
    let (done, bad) = p.resolve_all();
    println!("  {done} reference(s) resolved, {} unresolved", bad.len());
    if bad.is_empty() {
        let mut img = crate::golayout::report(&p)?;
        // THE OTHER NINE BLOCKS cmd/link runs. Written from its source and
        // not yet verified; see crate::goblocks.
        let blocks = crate::goblocks::all(&p, &img, "go1.27.3");
        crate::goblocks::report(&blocks);
        let t = crate::gomodule::report(&p, &img)?;
        link_image(&p, &mut img, &t, &blocks, out)?;
    }
    // The first few failures with their reasons, because a count cannot say
    // which table a reader got wrong.
    for u in bad.iter().take(8) {
        println!(
            "    {} wanted {} in {}: {}",
            p.from[u.object].display(),
            u.sym.sym,
            u.sym.table(),
            u.why
        );
    }
    if bad.len() > 8 {
        println!("    ... and {} more", bad.len() - 8);
    }
    Ok(())
}

/// Place the pclntab and the find table, fill the moduledata, write the file.
///
/// The pclntab and the find-function table are not in any object: the linker
/// makes them, so they are appended to the read-only region and the
/// moduledata is pointed at them. That is why this happens after the layout
/// rather than inside it.
fn link_image(
    p: &Program,
    img: &mut crate::golayout::Image,
    t: &crate::gomodule::Pclntab,
    blocks: &crate::goblocks::Blocks,
    out: Option<&Path>,
) -> Result<(), String> {
    use crate::golayout::Region;

    let entries: Vec<u64> = {
        let mut v: Vec<u64> = img
            .placed
            .iter()
            .filter(|pl| pl.region == Region::Text && !pl.name.is_empty())
            .map(|pl| pl.addr)
            .collect();
        v.sort_unstable();
        v
    };
    let (text, etext) = img.bounds[&Region::Text];
    let find = crate::goimage::findfunctab(text, etext, &entries)?;

    // A REGION OF THEIR OWN, PAST THE END OF THE PROGRAM. Appending them to
    // the read-only region would run over everything laid out after it.
    let (_, last_end) = img.bounds[&Region::NoPtrBss];
    let tables_at = (last_end + 0xfff) & !0xfffu64;
    let mut buf: Vec<u8> = Vec::new();
    let pclntab_at = tables_at;
    buf.extend(&t.bytes);
    while buf.len() % 8 != 0 {
        buf.push(0);
    }
    let findfunctab_at = tables_at + buf.len() as u64;
    buf.extend(&find);
    while buf.len() % 8 != 0 {
        buf.push(0);
    }
    let modulename_at = tables_at + buf.len() as u64;
    let name = b"main";
    buf.extend(name);

    // THE TWO GC PROGRAMS, which no object carries and the runtime reads
    // before anything else. See crate::gogcprog.
    while buf.len() % 8 != 0 {
        buf.push(0);
    }
    let gcdata_at = tables_at + buf.len() as u64;
    let gcdata = crate::gogcprog::build(p, img, Region::Data)?;
    buf.extend(&gcdata.bytes);
    while buf.len() % 8 != 0 {
        buf.push(0);
    }
    let gcbss_at = tables_at + buf.len() as u64;
    let gcbss = crate::gogcprog::build(p, img, Region::Bss)?;
    buf.extend(&gcbss.bytes);
    for (what, b) in [("gcdata", &gcdata), ("gcbss", &gcbss)] {
        let bits = crate::gogcprog::bits_of(&b.bytes)?;
        println!(
            "  {what}: {} bytes describing {bits} word(s) from {} typed symbol(s)",
            b.bytes.len(),
            b.typed
        );
        if !b.untyped.is_empty() {
            // A symbol in a scanned region with no Go type is a word the
            // collector will treat as a scalar. Go's own linker makes this an
            // error; it is named here rather than counted.
            println!(
                "    {} symbol(s) in this region carry no Go type, so their pointers are not described:",
                b.untyped.len()
            );
            for n in b.untyped.iter().take(6) {
                println!("      {n}");
            }
            if b.untyped.len() > 6 {
                println!("      ... and {} more", b.untyped.len() - 6);
            }
        }
    }

    // THE TWO INIT TASK LISTS. An `..inittask` symbol of eight bytes or less
    // has nothing to run - `cmd/link` leaves those out of the schedule and
    // says so - but it is still part of the ORDERING, which is why the filter
    // is here and not in the sort.
    let schedule = |order: &[crate::goblocks::Key]| -> Vec<u64> {
        order
            .iter()
            .filter_map(|k| {
                let pl = img
                    .placed
                    .iter()
                    .find(|pl| pl.name == k.0 && pl.abi == k.1)?;
                if pl.size <= 8 {
                    return None;
                }
                Some(pl.addr)
            })
            .collect()
    };
    let main_tasks = schedule(&blocks.tasks.order);
    let runtime_tasks = schedule(&blocks.tasks.runtime);
    while buf.len() % 8 != 0 {
        buf.push(0);
    }
    let inittasks_at = tables_at + buf.len() as u64;
    for a in &main_tasks {
        buf.extend(a.to_le_bytes());
    }
    let runtime_inittasks_at = tables_at + buf.len() as u64;
    for a in &runtime_tasks {
        buf.extend(a.to_le_bytes());
    }
    println!(
        "  inittasks placed: {} for the program and {} for the runtime, of \
{} and {} package(s) in the order",
        main_tasks.len(),
        runtime_tasks.len(),
        blocks.tasks.order.len(),
        blocks.tasks.runtime.len()
    );

    let tables_end = tables_at + buf.len() as u64;
    img.bytes.insert(Region::LinkerTables, buf);
    img.bounds
        .insert(Region::LinkerTables, (tables_at, tables_end));

    crate::goimage::fill(
        img,
        t,
        &crate::goimage::Extras {
            pclntab_at,
            findfunctab_at,
            modulename_at,
            modulename_len: name.len() as u64,
            gcdata_at,
            gcbss_at,
            inittasks_at,
            inittasks_len: main_tasks.len() as u64,
            runtime_inittasks_at,
            runtime_inittasks_len: runtime_tasks.len() as u64,
        },
    )?;
    println!(
        "  moduledata filled: pclntab at {pclntab_at:#x}, findfunctab at \
{findfunctab_at:#x} ({} bytes)",
        find.len()
    );

    let entry = *img
        .by_name
        .get(&("_rt0_amd64_linux".to_string(), 0))
        .ok_or_else(|| {
            "nothing defines `_rt0_amd64_linux`, which is where a Go program \
on this platform starts".to_string()
        })?;
    let out = match out {
        Some(p) => p.to_path_buf(),
        None => std::path::PathBuf::from(
            std::env::var("LIBRARIAN_GO_OUT").unwrap_or_else(|_| "go.out".into()),
        ),
    };
    let n = crate::goimage::emit(img, entry, &out)?;
    println!(
        "  wrote {} - {n} bytes, entry `_rt0_amd64_linux` at {entry:#x}",
        out.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The selectors count DOWN from the top of the range, so each one has to
    /// be compared by value. A reader that sorts by magnitude reads the wrong
    /// table and finds a plausible symbol there.
    #[test]
    fn each_table_selector_is_a_distinct_value_at_the_top_of_the_range() {
        let all = [
            pkg::NONE,
            pkg::HASHED64,
            pkg::HASHED,
            pkg::BUILTIN,
            pkg::SELF,
        ];
        let mut sorted = all.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len(), "two selectors share a value");
        // And every one of them is larger than any package index a real
        // object carries, which is what makes the scheme work at all.
        for s in all {
            assert!(s > 1_000_000, "{s} could be mistaken for a package index");
        }
    }

    /// THE ARCHIVES AN IMPORTCFG NAMES BELONG TO THE MACHINE THAT BUILT THEM.
    ///
    /// Which is this distro, while the linker reading them is a Windows
    /// program - tools/layer.sh's go row, where the link stopped on
    /// `/tmp/go-build.../_pkg_.a: The system cannot find the path specified`.
    /// Built rather than described: a cfg naming a path this host does not
    /// have, and that same file present under a root.
    #[test]
    fn an_archive_the_importcfg_names_is_resolved_under_the_declared_root() {
        let dir = std::env::temp_dir().join("librarian-golink-root-test");
        let under = dir.join("librarian-not-a-real-prefix");
        std::fs::create_dir_all(&under).expect("the root");
        std::fs::write(under.join("_pkg_.a"), b"!<arch>\n").expect("the archive");
        let cfg = dir.join("importcfg.link");
        std::fs::write(
            &cfg,
            b"packagefile main=/librarian-not-a-real-prefix/_pkg_.a\n",
        )
        .expect("the cfg");

        let as_written = importcfg_rooted(&cfg, None).expect("one package");
        assert_eq!(
            as_written[0].1,
            PathBuf::from("/librarian-not-a-real-prefix/_pkg_.a"),
            "with no root the path is the one the file gives"
        );

        let rooted = importcfg_rooted(&cfg, Some(&dir)).expect("one package");
        assert_eq!(rooted[0].1, under.join("_pkg_.a"));
    }

    /// A builtin reference resolves out of the generated table and not out of
    /// the object, because the object does not carry the name.
    #[test]
    fn a_builtin_reference_resolves_out_of_the_generated_table() {
        assert_eq!(
            gobuiltins::at(0).map(|b| b.name),
            Some("runtime.newobject")
        );
        assert!(gobuiltins::at(u32::MAX).is_none());
    }
}
