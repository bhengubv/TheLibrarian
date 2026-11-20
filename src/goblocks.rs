//! The rest of what a Go linker does.
//!
//! `cmd/link`'s `Main` is a list, and the list is the specification. Nine of
//! its steps had no counterpart here; this module is those nine. They are in
//! the order `Main` runs them, because some of them depend on the ones before.
//!
//! ```text
//! loadlib        crate::golink      done
//! inittasks      this module        the package-init order
//! deadcode       this module        prune what nothing reaches
//! linksetup      this module        the runtime's boundary symbols
//! doStackCheck   this module        prove every call fits the stack
//! mangleTypeSym  this module        rename type symbols
//! doelf          this module        the ELF symbol and string tables
//! setArchSyms    this module        the architecture's own symbols
//! Gentext        this module        trampolines for calls out of reach
//! textaddress    crate::golayout    done
//! buildinfo      this module        the blob `go version` reads
//! pclntab        crate::gomodule    done
//! findfunctab    crate::goimage     done
//! symtab         this module        + crate::goimage's moduledata
//! dodata         crate::golayout    done
//! address        crate::golayout    done
//! layout, Asmb   crate::goimage     done
//! ```
//!
//! Not applicable and deliberately absent: `domacho`, `dope`, `doxcoff` and
//! `windynrelocsyms`, which are other object formats; the four `dwarf*`
//! steps, since this linker emits no debug information; `dostrdata`, which
//! applies `-X` overrides nobody passed; `fieldtrack`, `callgraph` and
//! `asmbfips`.
//!
//! ## WHICH OF THESE ARE NOW LOAD-BEARING
//!
//! `inittasks` is: its order becomes `moduledata.inittasks` and
//! `runtime.runtime_inittasks`, and until it did, no package's `init` ran -
//! including the runtime's own, which is what sets the function pointers
//! `exithook` calls on the way out. A `println` still printed, because
//! neither it nor the scheduler needs an initialised package, and the program
//! then faulted during shutdown.
//!
//! `linksetup`, `deadcode`, `stack_check`, `mangle_type_syms`, `arch_syms`,
//! `gentext` and `symtab` are computed and REPORTED, and the image does not
//! yet depend on them: the boundary symbols come from the objects' own
//! definitions, nothing is pruned, and the ELF symbol table is not written
//! into the Go image - which is why a debugger shows bare addresses for a Go
//! program this linker produced while the runtime's own backtraces, which
//! read the pclntab, name every frame.
//!
//! So the claims here about `inittasks` are claims about this implementation;
//! the rest are still claims about the specification they were written from.

use crate::golayout::{self, Image, Region, SymId, Table};
use crate::golink::{Program, Resolved};
use crate::gomodule;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A symbol's identity: its name and the calling convention it was declared
/// with. See [`crate::golink::Resolved`] for why a name alone is not one.
pub type Key = (String, u16);

// ---------------------------------------------------------------- inittasks

/// The package initialisers, in the order they have to run.
pub struct InitTasks {
    /// Each package's `..inittask` symbol, in a legal order.
    pub order: Vec<Key>,
    /// The runtime's own, which `runtime.main` runs before the rest.
    pub runtime: Vec<Key>,
}

/// Build the package-init order.
///
/// For a package `p` the compiler emits `p..inittask`, and a dependency is an
/// `R_INITORDER` relocation from `p`'s record to `q`'s when `p` imports `q`.
/// So the order is a topological sort of those edges, and `cmd/link` breaks
/// ties lexicographically to make the result deterministic - which is why the
/// ready set here is a sorted collection rather than a queue.
///
/// Without this list no package initialiser runs at all: `runtime.main` walks
/// `moduledata.inittasks` and finds nothing to do.
pub fn inittasks(p: &Program, img: &Image) -> InitTasks {
    let roots = ["main..inittask"];
    InitTasks {
        order: order_from(p, img, &roots),
        runtime: order_from(p, img, &["runtime..inittask"]),
    }
}

/// A topological order over the `R_INITORDER` edges reachable from `roots`.
fn order_from(p: &Program, img: &Image, roots: &[&str]) -> Vec<Key> {
    // The edges, and how many unscheduled imports each record still has.
    let mut edges: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    let mut waiting: BTreeMap<Key, usize> = BTreeMap::new();
    let mut seen: BTreeSet<Key> = BTreeSet::new();
    let mut queue: VecDeque<Key> = VecDeque::new();

    for r in roots {
        let key = (r.to_string(), 0u16);
        if img.id_of_name.contains_key(&key) {
            queue.push_back(key.clone());
            seen.insert(key);
        }
    }

    while let Some(from) = queue.pop_front() {
        let Some(id) = img.id_of_name.get(&from) else {
            continue;
        };
        let Some(sym) = golayout::sym_of(p, *id) else {
            continue;
        };
        let mut imports = 0usize;
        for rel in &sym.relocs {
            if rel.kind & !golayout::rel::WEAK != golayout::rel::INITORDER {
                continue;
            }
            if let Ok(Resolved::Named { name, abi }) = p.resolve(id.object, rel.sym) {
                let to = (name, abi);
                imports += 1;
                edges.entry(to.clone()).or_default().push(from.clone());
                if seen.insert(to.clone()) {
                    queue.push_back(to);
                }
            }
        }
        waiting.insert(from, imports);
    }

    // Everything with nothing left to wait for is ready; take the lexically
    // first each time so two runs of the linker agree.
    let mut ready: BTreeSet<Key> = waiting
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(k, _)| k.clone())
        .collect();
    let mut out: Vec<Key> = Vec::new();
    while let Some(next) = ready.iter().next().cloned() {
        ready.remove(&next);
        out.push(next.clone());
        if let Some(dependents) = edges.get(&next) {
            for d in dependents.clone() {
                if let Some(n) = waiting.get_mut(&d) {
                    *n = n.saturating_sub(1);
                    if *n == 0 {
                        ready.insert(d);
                    }
                }
            }
        }
    }
    out
}

// ----------------------------------------------------------------- deadcode

/// What the program can actually reach.
pub struct Reachable {
    /// Named symbols nothing can do without.
    pub names: BTreeSet<Key>,
    /// Unnamed definitions - the metadata - reached from them.
    pub ids: BTreeSet<SymId>,
}

impl Reachable {
    /// Whether a definition survives the prune.
    pub fn keeps(&self, name: &str, abi: u16, id: SymId) -> bool {
        if !name.is_empty() {
            return self.names.contains(&(name.to_string(), abi));
        }
        self.ids.contains(&id)
    }
}

/// Mark everything reachable from the program's roots.
///
/// `cmd/link`'s roots are `main.main`, `main..inittask`, the entry symbol and
/// `runtime.unreachableMethod`, plus the init task list it just built. The
/// flood follows relocations and aux records.
///
/// A METHOD IS A SPECIAL CASE AND IS NOT HANDLED HERE. Go keeps a method only
/// when something uses the interface it satisfies, or when reflection is
/// reachable at all - which is why `deadcode` loops rather than flooding once.
/// This marks every method of a reached type instead, which keeps more than Go
/// would. Keeping too much links code Go leaves out; keeping too little
/// removes a method an interface call needs, and the program fails at the call
/// rather than at the link. The conservative direction is the safe one.
pub fn deadcode(p: &Program, img: &Image, tasks: &InitTasks) -> Reachable {
    let mut names: BTreeSet<Key> = BTreeSet::new();
    let mut ids: BTreeSet<SymId> = BTreeSet::new();
    let mut queue: VecDeque<SymId> = VecDeque::new();

    let mut push_name = |k: Key, names: &mut BTreeSet<Key>, queue: &mut VecDeque<SymId>| {
        if let Some(id) = img.id_of_name.get(&k) {
            if names.insert(k) {
                queue.push_back(*id);
            }
        }
    };

    for root in [
        "main.main",
        "main..inittask",
        "_rt0_amd64_linux",
        "runtime.unreachableMethod",
        "runtime.firstmoduledata",
        "runtime.runtime_inittasks",
    ] {
        for abi in [0u16, 1u16] {
            push_name((root.to_string(), abi), &mut names, &mut queue);
        }
    }
    for k in tasks.order.iter().chain(tasks.runtime.iter()) {
        push_name(k.clone(), &mut names, &mut queue);
    }

    while let Some(id) = queue.pop_front() {
        let Some(sym) = golayout::sym_of(p, id) else {
            continue;
        };
        let mut reach = |r: crate::goobj::SymRef, names: &mut BTreeSet<Key>, ids: &mut BTreeSet<SymId>, queue: &mut VecDeque<SymId>| {
            match p.resolve(id.object, r) {
                Ok(Resolved::Named { name, abi }) => {
                    let k = (name, abi);
                    if let Some(target) = img.id_of_name.get(&k) {
                        if names.insert(k) {
                            queue.push_back(*target);
                        }
                    }
                }
                // THE TABLE COMES FROM THE RESOLUTION. This used to try all
                // four and take the first that had anything at that index,
                // which reaches the wrong symbol whenever the object's own
                // table is long enough - and it almost always is. See
                // `crate::golink::Resolved::Anonymous`.
                Ok(Resolved::Anonymous {
                    object,
                    table,
                    index,
                }) => {
                    let cand = SymId {
                        object,
                        table,
                        index,
                    };
                    if golayout::sym_of(p, cand).is_some() && ids.insert(cand) {
                        queue.push_back(cand);
                    }
                }
                _ => {}
            }
        };
        for r in &sym.relocs {
            reach(r.sym, &mut names, &mut ids, &mut queue);
        }
        for a in &sym.aux {
            reach(a.sym, &mut names, &mut ids, &mut queue);
        }
    }

    Reachable { names, ids }
}

// --------------------------------------------------------------- linksetup

/// The symbols the linker owns and the runtime reads.
///
/// `runtime.text` and `runtime.etext` bound the code; the rest bound the data
/// regions. The runtime compares pointers against them to decide what a
/// pointer is, so they are not decoration - a wrong `runtime.etext` makes the
/// garbage collector treat code as data.
pub fn linksetup(img: &Image) -> Vec<(Key, u64)> {
    let mut out = Vec::new();
    let mut at = |name: &str, v: u64| out.push(((name.to_string(), 0u16), v));
    let (text, etext) = img.bounds[&Region::Text];
    let (rodata, erodata) = img.bounds[&Region::RoData];
    let (noptrdata, enoptrdata) = img.bounds[&Region::NoPtrData];
    let (data, edata) = img.bounds[&Region::Data];
    let (bss, ebss) = img.bounds[&Region::Bss];
    let (noptrbss, enoptrbss) = img.bounds[&Region::NoPtrBss];
    at("runtime.text", text);
    at("runtime.etext", etext);
    at("runtime.rodata", rodata);
    at("runtime.erodata", erodata);
    at("runtime.noptrdata", noptrdata);
    at("runtime.enoptrdata", enoptrdata);
    at("runtime.data", data);
    at("runtime.edata", edata);
    at("runtime.bss", bss);
    at("runtime.ebss", ebss);
    at("runtime.noptrbss", noptrbss);
    at("runtime.enoptrbss", enoptrbss);
    at("runtime.end", enoptrbss);
    at("runtime.types", rodata);
    at("runtime.etypes", erodata);
    out
}

// ------------------------------------------------------------ doStackCheck

/// A call that would not fit.
pub struct StackOverflow {
    /// The function whose chain overflows.
    pub from: Key,
    /// How deep the chain gets.
    pub depth: u64,
    /// The chain itself, outermost first.
    pub chain: Vec<Key>,
}

/// What a goroutine's stack has before it must grow, in bytes.
///
/// `runtime/stack.go` calls it `_StackLimit`: the space a nosplit chain may
/// use without a stack-growth check. A chain that exceeds it would overrun
/// the guard page, and `cmd/link` refuses the link rather than shipping it.
pub const STACK_LIMIT: u64 = 800;

/// Check that no chain of frames exceeds the limit.
///
/// The frame size comes from each function's `pcsp` program - the same table
/// `crate::gomodule` copies into the pclntab - evaluated at offset zero, which
/// is the frame the function sets up on entry.
pub fn stack_check(p: &Program, img: &Image) -> Vec<StackOverflow> {
    let mut frame: BTreeMap<Key, u64> = BTreeMap::new();
    let mut calls: BTreeMap<Key, Vec<Key>> = BTreeMap::new();

    for pl in img.placed.iter().filter(|pl| pl.region == Region::Text) {
        if pl.name.is_empty() {
            continue;
        }
        let key = (pl.name.clone(), pl.abi);
        let info = gomodule::func_info(p, img, pl.id);
        frame.insert(key.clone(), first_value(&info.pcsp).max(0) as u64);
        let Some(sym) = golayout::sym_of(p, pl.id) else {
            continue;
        };
        let mut to = Vec::new();
        for r in &sym.relocs {
            if r.kind & !golayout::rel::WEAK != golayout::rel::CALL {
                continue;
            }
            if let Ok(Resolved::Named { name, abi }) = p.resolve(pl.id.object, r.sym) {
                to.push((name, abi));
            }
        }
        calls.insert(key, to);
    }

    // Depth-first, remembering what is in progress so a cycle is not walked
    // for ever. A recursive chain is legal in Go; it grows the stack.
    let mut worst: Vec<StackOverflow> = Vec::new();
    for start in frame.keys() {
        let mut depth = 0u64;
        let mut chain: Vec<Key> = Vec::new();
        let mut stack: Vec<Key> = vec![start.clone()];
        let mut on_path: BTreeSet<Key> = BTreeSet::new();
        while let Some(f) = stack.pop() {
            if !on_path.insert(f.clone()) {
                continue;
            }
            depth += frame.get(&f).copied().unwrap_or(0);
            chain.push(f.clone());
            if depth > STACK_LIMIT {
                worst.push(StackOverflow {
                    from: start.clone(),
                    depth,
                    chain: chain.clone(),
                });
                break;
            }
            if let Some(next) = calls.get(&f) {
                for n in next {
                    stack.push(n.clone());
                }
            }
        }
    }
    worst
}

/// The value a pc-value program holds at offset zero.
///
/// The program's value starts at -1 and the first entry's delta carries it to
/// the real value, which is why this reads one entry rather than returning
/// the first byte. [`crate::gopcln`] writes the same encoding.
fn first_value(prog: &[u8]) -> i32 {
    let mut at = 0usize;
    let Some(uv) = uvarint(prog, &mut at) else {
        return 0;
    };
    let delta = if uv & 1 != 0 {
        !((uv >> 1) as i32)
    } else {
        (uv >> 1) as i32
    };
    -1 + delta
}

fn uvarint(b: &[u8], at: &mut usize) -> Option<u32> {
    let mut v = 0u32;
    let mut shift = 0u32;
    loop {
        let byte = *b.get(*at)?;
        *at += 1;
        v |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
        shift += 7;
        if shift > 28 {
            return None;
        }
    }
}

// ----------------------------------------------------------- mangleTypeSym

/// Rename every type symbol to a hash of its own name.
///
/// A type's symbol name is its full description - `type:func(int, string)
/// error` and worse - and two packages that mention the same type emit the
/// same enormous name. `cmd/link` replaces them with
/// `type:.eq.<hash>`-shaped short names so the symbol table is not mostly
/// type descriptions.
///
/// It is a renaming and nothing else: the mapping has to be applied
/// consistently to every reference, which is why this returns the map rather
/// than editing anything.
pub fn mangle_type_syms(img: &Image) -> BTreeMap<Key, String> {
    let mut out = BTreeMap::new();
    for pl in &img.placed {
        if !pl.name.starts_with("type:") || pl.name.len() <= 32 {
            continue;
        }
        // A short, stable name from the long one. Not Go's own hash: the name
        // only has to be unique and the same every run, and a type symbol is
        // never looked up by name at run time.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in pl.name.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        out.insert((pl.name.clone(), pl.abi), format!("type:.{h:016x}"));
    }
    out
}

// ------------------------------------------------------------- setArchSyms

/// The symbols that exist because of the architecture rather than the program.
///
/// On linux/amd64 the one that matters is `runtime.tls_g`: the offset of `g`
/// within the thread-local block. `crate::golayout`'s `TLS_OFFSET` is the
/// same number from the other side - the relocation - and they have to agree.
pub fn arch_syms() -> Vec<(Key, u64)> {
    vec![
        (("runtime.tls_g".to_string(), 0u16), 0),
        (
            ("runtime.goarm".to_string(), 0u16),
            0,
        ),
    ]
}

// ---------------------------------------------------------------- Gentext

/// A trampoline for a call that cannot reach its target.
pub struct Trampoline {
    /// The function being called.
    pub to: Key,
    /// The bytes of the stub.
    pub code: Vec<u8>,
}

/// How far a 32-bit displacement reaches.
pub const CALL_REACH: i64 = 0x7fff_ffff;

/// Build trampolines for calls that a 32-bit displacement cannot reach.
///
/// `thearch.Gentext` is where each architecture puts its call stubs. On
/// x86-64 a direct call is a 32-bit displacement, so anything within about
/// two gigabytes needs nothing - which is every image this linker produces,
/// and why this returns an empty list for a program of ordinary size rather
/// than being absent.
///
/// The stub, for when one is needed, is the only form that needs no register
/// and no relocation at run time: an indirect jump through an address stored
/// next to it.
pub fn gentext(img: &Image, needed: &[(Key, u64, u64)]) -> Vec<Trampoline> {
    let mut out = Vec::new();
    for (to, from, target) in needed {
        let d = *target as i64 - *from as i64;
        if d.abs() <= CALL_REACH {
            continue;
        }
        // jmp *0(%rip) followed by the eight-byte target.
        let mut code = vec![0xff, 0x25, 0x00, 0x00, 0x00, 0x00];
        code.extend(target.to_le_bytes());
        out.push(Trampoline {
            to: to.clone(),
            code,
        });
    }
    let _ = img;
    out
}

// -------------------------------------------------------------- buildinfo

/// The blob `go version <binary>` reads.
///
/// A magic string, two bytes saying the pointer size and the endianness, then
/// the version and the module information. `runtime/debug.ReadBuildInfo` and
/// `go version` both find it by searching the data for the magic, which is
/// why the magic is a long constant rather than a header field.
pub fn buildinfo(version: &str) -> Vec<u8> {
    // The 14 bytes `cmd/go` and `debug/buildinfo` both look for.
    const MAGIC: &[u8; 14] = b"\xff Go buildinf:";
    let mut out = Vec::new();
    out.extend(MAGIC);
    out.push(8); // pointer size
    // Bit 1 says the strings are inline rather than pointed at, which is the
    // form every build has used since 1.18.
    out.push(0x02);
    let mut put = |s: &str, out: &mut Vec<u8>| {
        let mut n = s.len();
        loop {
            let mut b = (n & 0x7f) as u8;
            n >>= 7;
            if n != 0 {
                b |= 0x80;
            }
            out.push(b);
            if n == 0 {
                break;
            }
        }
        out.extend(s.as_bytes());
    };
    put(version, &mut out);
    // No module information: this linker is handed objects, not modules.
    put("", &mut out);
    while out.len() % 16 != 0 {
        out.push(0);
    }
    out
}

// ------------------------------------------------------- doelf and symtab

/// An ELF symbol table and the strings it names.
pub struct SymTab {
    /// `.symtab` contents: 24-byte entries.
    pub symtab: Vec<u8>,
    /// `.strtab` contents.
    pub strtab: Vec<u8>,
    /// How many entries, including the mandatory first one.
    pub count: usize,
    /// How many of them are local, which the section header's `info` field
    /// has to say.
    pub locals: usize,
}

/// Build `.symtab` and `.strtab` for the image.
///
/// THIS IS WHY A BACKTRACE SAYS `?? ()`. An executable with no symbol table
/// is one a debugger cannot describe: every frame is a bare address, and the
/// only way to name one is to resolve it by hand through the pclntab. Go's own
/// binaries carry a symbol table for exactly this reason, and emitting one
/// turns an afternoon of address arithmetic into a readable stack.
///
/// Locals come first and the section header records how many, because the
/// loader and every reader rely on that split.
pub fn symtab(img: &Image) -> SymTab {
    const STT_OBJECT: u8 = 1;
    const STT_FUNC: u8 = 2;
    const STB_LOCAL: u8 = 0;
    const STB_GLOBAL: u8 = 1;

    let mut strtab: Vec<u8> = vec![0];
    let mut entries: Vec<(u32, u8, u8, u16, u64, u64)> = Vec::new();

    let mut add = |name: &str,
                   bind: u8,
                   kind: u8,
                   shndx: u16,
                   value: u64,
                   size: u64,
                   strtab: &mut Vec<u8>,
                   entries: &mut Vec<(u32, u8, u8, u16, u64, u64)>| {
        let at = strtab.len() as u32;
        strtab.extend(name.as_bytes());
        strtab.push(0);
        entries.push((at, bind, kind, shndx, value, size));
    };

    for pl in &img.placed {
        if pl.name.is_empty() {
            continue;
        }
        let (kind, shndx) = match pl.region {
            Region::Text => (STT_FUNC, 1u16),
            _ => (STT_OBJECT, 2u16),
        };
        // Every symbol is global here. Go's own loader tracks which are local
        // and this linker does not carry that attribute, so the honest choice
        // is the one that makes a debugger show them all.
        add(
            &pl.name,
            STB_GLOBAL,
            kind,
            shndx,
            pl.addr,
            pl.size,
            &mut strtab,
            &mut entries,
        );
    }

    // The mandatory empty first entry, then the rest.
    let mut symtab: Vec<u8> = vec![0u8; 24];
    for (nameoff, bind, kind, shndx, value, size) in &entries {
        symtab.extend(nameoff.to_le_bytes());
        symtab.push((bind << 4) | (kind & 0xf));
        symtab.push(0);
        symtab.extend(shndx.to_le_bytes());
        symtab.extend(value.to_le_bytes());
        symtab.extend(size.to_le_bytes());
    }
    let _ = STB_LOCAL;
    SymTab {
        symtab,
        strtab,
        count: entries.len() + 1,
        locals: 1,
    }
}

/// Everything the nine blocks produced, for the writer to use.
pub struct Blocks {
    /// The package-init order.
    pub tasks: InitTasks,
    /// What survives the prune.
    pub reachable: Reachable,
    /// The runtime's boundary symbols.
    pub setup: Vec<(Key, u64)>,
    /// Chains that would overflow the stack.
    pub overflows: Vec<StackOverflow>,
    /// Type symbols that were renamed.
    pub mangled: BTreeMap<Key, String>,
    /// The architecture's own symbols.
    pub arch: Vec<(Key, u64)>,
    /// Trampolines, for a program too large for a direct call.
    pub trampolines: Vec<Trampoline>,
    /// The `go version` blob.
    pub buildinfo: Vec<u8>,
    /// The ELF symbol table.
    pub symbols: SymTab,
}

/// Run the nine blocks, in `cmd/link`'s order.
///
/// NOT RUN AND NOT MEASURED. See the module note.
pub fn all(p: &Program, img: &Image, version: &str) -> Blocks {
    let tasks = inittasks(p, img);
    let reachable = deadcode(p, img, &tasks);
    let setup = linksetup(img);
    let overflows = stack_check(p, img);
    let mangled = mangle_type_syms(img);
    let arch = arch_syms();
    let trampolines = gentext(img, &[]);
    let info = buildinfo(version);
    let symbols = symtab(img);
    Blocks {
        tasks,
        reachable,
        setup,
        overflows,
        mangled,
        arch,
        trampolines,
        buildinfo: info,
        symbols,
    }
}

/// Print what the blocks produced.
pub fn report(b: &Blocks) {
    println!(
        "  inittasks: {} package(s) in order, {} in the runtime's own list",
        b.tasks.order.len(),
        b.tasks.runtime.len()
    );
    println!(
        "  deadcode: {} named symbol(s) and {} metadata symbol(s) reachable",
        b.reachable.names.len(),
        b.reachable.ids.len()
    );
    println!("  linksetup: {} boundary symbol(s)", b.setup.len());
    println!(
        "  stack check: {} chain(s) over {STACK_LIMIT} bytes",
        b.overflows.len()
    );
    println!("  type symbols renamed: {}", b.mangled.len());
    println!("  arch symbols: {}", b.arch.len());
    println!("  trampolines: {}", b.trampolines.len());
    println!("  buildinfo: {} bytes", b.buildinfo.len());
    println!(
        "  symbol table: {} entr(y|ies), {} bytes of names",
        b.symbols.count,
        b.symbols.strtab.len()
    );
}
