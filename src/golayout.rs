//! Laying a Go program out and patching it — the step between resolution and
//! a moduledata.
//!
//! [`crate::golink`] resolves every reference: 215,880 of them across the 31
//! packages a hello-world pulls in, through five different symbol tables.
//! This takes those symbols, gives each an address, and applies the six
//! relocation types that write bytes.
//!
//! ## Sections, by Go's own symbol kinds
//!
//! Go does not carry section names in its objects. A symbol's KIND is what
//! decides where it goes, and the runtime's moduledata then needs the
//! boundaries between those regions - `text`/`etext`, `data`/`edata` and the
//! rest - because the garbage collector asks which region a pointer is in.
//! So the grouping is not a convenience here; it is an interface.
//!
//! ## What a symbol id has to be
//!
//! Not a name. Most of a Go object's definitions have no name at all: the
//! per-function metadata, the pc-value tables, the garbage-collection maps.
//! They are reached only as `(object, table, index)`, and they have to be
//! placed in the image because the runtime follows funcdata offsets to them.
//! A layout keyed on names would silently drop them and the first stack scan
//! would read nothing.

use crate::goobj::{self, Sym};
use crate::golink::{Program, Resolved};
use std::collections::BTreeMap;

/// Which of an object's four definition tables a symbol is in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Table {
    /// The package's own definitions.
    Own,
    /// Content-addressed, short hash.
    Hashed64,
    /// Content-addressed, truncated SHA-256.
    Hashed,
    /// Belonging to no package.
    NonPkg,
}

/// One definition, wherever it lives.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct SymId {
    /// Which object defines it.
    pub object: usize,
    /// Which of that object's tables.
    pub table: Table,
    /// Its position in that table.
    pub index: u32,
}

/// The regions a Go image is divided into, in the order they are laid out.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Region {
    /// Executable code.
    Text,
    /// Read-only data, which includes every type descriptor.
    RoData,
    /// Writable data with no pointers in it.
    NoPtrData,
    /// Writable data that may contain pointers.
    Data,
    /// Zeroed, may contain pointers.
    Bss,
    /// Zeroed, no pointers.
    NoPtrBss,
    /// THE TABLES THE LINKER ITSELF MAKES: the pclntab, the find-function
    /// table, the module name.
    ///
    /// They are in no object, so they have no symbol kind and cannot be
    /// placed with everything else. They get a region past the end of the
    /// program because the first attempt appended them to the read-only
    /// region AFTER every address had been assigned - two and a half
    /// megabytes of pclntab written straight over the data, the bss and
    /// everything the moduledata pointed at. The image was consistent with
    /// itself and wrong about where everything was.
    LinkerTables,
}

/// Where a Go symbol kind belongs, or `None` for one that is not in the image.
///
/// The DWARF kinds and the coverage counters are real content that this
/// linker does not emit, and a kind it does not know is refused rather than
/// guessed at - a symbol placed in the wrong region is a pointer the garbage
/// collector either scans when it must not or skips when it must.
pub fn region_of(kind: u8) -> Option<Region> {
    match kind {
        // STEXT, STEXTFIPS
        1 | 2 => Some(Region::Text),
        // SRODATA, SRODATAFIPS
        3 | 4 => Some(Region::RoData),
        // SNOPTRDATA, SNOPTRDATAFIPS
        5 | 6 => Some(Region::NoPtrData),
        // SDATA, SDATAFIPS
        7 | 8 => Some(Region::Data),
        // SBSS
        9 => Some(Region::Bss),
        // SNOPTRBSS
        10 => Some(Region::NoPtrBss),
        // STLSBSS is thread-local and is not part of any of these regions;
        // Go's own linker handles it separately and a hello-world has none.
        _ => None,
    }
}

/// Symbols the linker itself writes, and the region each has to end up in.
///
/// The runtime declares them as ordinary zeroed globals because that is what
/// they are to a compiler. Each one has to end up where bytes are kept, and
/// which region decides whether the collector scans it.
///
/// `runtime.lastmoduledatap` is a pointer to the last moduledata, and in a
/// program with one module that is the first one. `cmd/link` writes it in
/// `symtab.go` and deliberately puts it in NO-POINTER data, so the collector
/// does not follow it. Left at zero, `runtime.main` reads it as nil, walks
/// one module past the end of the list and dereferences nothing - which
/// arrives as a fault inside `runtime.main` at proc.go:269 with no hint that
/// a linker-written pointer is missing.
/// `runtime.runtime_inittasks` is a slice header the runtime declares and
/// the linker overwrites with the runtime package's own init list; `cmd/link`
/// moves it to no-pointer data for the same reason.
pub const LINKER_FILLS: &[(&str, Region)] = &[
    ("runtime.firstmoduledata", Region::Data),
    ("runtime.lastmoduledatap", Region::NoPtrData),
    ("runtime.runtime_inittasks", Region::NoPtrData),
];

/// One placed symbol.
#[derive(Clone, Debug)]
pub struct Placed {
    /// Its id.
    pub id: SymId,
    /// Its name, empty for the metadata symbols.
    pub name: String,
    /// Which calling convention it was declared with. Part of its identity.
    pub abi: u16,
    /// Its Go kind.
    pub kind: u8,
    /// Which region it went in.
    pub region: Region,
    /// Its address in the image.
    pub addr: u64,
    /// How many bytes it occupies.
    pub size: u64,
}

/// A laid-out program.
pub struct Image {
    /// Every placed symbol, in address order within each region.
    pub placed: Vec<Placed>,
    /// Address of every placed symbol, by id.
    pub addr: BTreeMap<SymId, u64>,
    /// Address of every placed NAMED symbol, keyed by its name AND its
    /// calling convention.
    ///
    /// A name alone is not an identity: see [`crate::golink::Resolved`].
    pub by_name: BTreeMap<(String, u16), u64>,
    /// Which id a name resolved to, so a relocation can reach the data.
    pub id_of_name: BTreeMap<(String, u16), SymId>,
    /// The bytes of each region that carries any.
    pub bytes: BTreeMap<Region, Vec<u8>>,
    /// Where each region starts and ends.
    pub bounds: BTreeMap<Region, (u64, u64)>,
}

/// Where the runtime keeps `g` relative to the thread pointer.
///
/// `cmd/link/internal/ld/sym.go` sets `Tlsoffset = -1 * PtrSize` for linux,
/// and `data.go` resolves `R_TLS_LE` as `Tlsoffset + addend`. It is one
/// pointer below the thread pointer, not zero, and not a per-symbol value.
pub const TLS_OFFSET: i64 = -8;

/// Where the image is loaded. Go's own default for a non-PIE binary.
pub const IMAGE_BASE: u64 = 0x40_0000;

/// How far apart regions sit.
pub const REGION_ALIGN: u64 = 0x1000;

fn align_up(v: u64, to: u64) -> u64 {
    if to <= 1 {
        v
    } else {
        (v + to - 1) / to * to
    }
}

/// Every definition in an object, with its table and index.
fn definitions(o: &goobj::Object) -> Vec<(Table, u32, &Sym)> {
    let mut out = Vec::new();
    for (i, s) in o.symbols.iter().enumerate() {
        out.push((Table::Own, i as u32, s));
    }
    for (i, s) in o.hashed64defs.iter().enumerate() {
        out.push((Table::Hashed64, i as u32, s));
    }
    for (i, s) in o.hasheddefs.iter().enumerate() {
        out.push((Table::Hashed, i as u32, s));
    }
    for (i, s) in o.nonpkgdefs.iter().enumerate() {
        out.push((Table::NonPkg, i as u32, s));
    }
    out
}

/// Fetch a symbol by id.
pub fn sym_of<'a>(p: &'a Program, id: SymId) -> Option<&'a Sym> {
    let o = p.objects.get(id.object)?;
    let i = id.index as usize;
    match id.table {
        Table::Own => o.symbols.get(i),
        Table::Hashed64 => o.hashed64defs.get(i),
        Table::Hashed => o.hasheddefs.get(i),
        Table::NonPkg => o.nonpkgdefs.get(i),
    }
}

/// Lay the program out: group by region, assign addresses, copy the bytes.
///
/// A NAME DEFINED TWICE IS NORMAL HERE. Content-addressed symbols are
/// deliberately identical in every object that needs one, so the first
/// definition wins and the rest are dropped - and dropping them is only safe
/// because the name is a hash of the contents.
pub fn plan(p: &Program) -> Result<Image, String> {
    let mut chosen: Vec<(Region, SymId, String, u16, u8, u64, u64)> = Vec::new();
    let mut seen: BTreeMap<(String, u16), SymId> = BTreeMap::new();

    for (oi, o) in p.objects.iter().enumerate() {
        for (table, index, s) in definitions(o) {
            let Some(mut region) = region_of(s.kind) else {
                continue;
            };
            // A SYMBOL THE LINKER FILLS IN CANNOT BE ZEROED.
            //
            // `runtime.firstmoduledata` is declared `SBSS` by the runtime,
            // because as far as the compiler is concerned it is a zeroed
            // global. The linker is what writes it, so it has to be in a
            // region that carries bytes in the file - and Go's own linker
            // moves it for the same reason: `nm` on a real binary reports it
            // as `D`, not `B`. Leaving it in bss produced exactly the error
            // this comment is about, "the region holding the moduledata
            // carries no bytes", which was the layout telling the truth.
            if let Some((_, r)) = LINKER_FILLS.iter().find(|(n, _)| *n == s.name) {
                region = *r;
            }
            let id = SymId {
                object: oi,
                table,
                index,
            };
            if !s.name.is_empty() {
                let key = (s.name.clone(), s.abi);
                if seen.contains_key(&key) {
                    continue;
                }
                seen.insert(key, id);
            }
            let size = s.size as u64;
            let align = if s.align == 0 { 1 } else { s.align as u64 };
            chosen.push((region, id, s.name.clone(), s.abi, s.kind, size, align));
        }
    }

    // Deterministic order inside a region: by id, so two runs of the linker
    // on the same inputs produce the same image. Go's own linker orders by
    // package and then by definition, which is the same property by a
    // different route.
    chosen.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));

    let regions = [
        Region::Text,
        Region::RoData,
        Region::NoPtrData,
        Region::Data,
        Region::Bss,
        Region::NoPtrBss,
    ];
    // `LinkerTables` is not in this list: nothing in an object belongs to it,
    // and its bounds are set once the tables exist.
    let mut addr: BTreeMap<SymId, u64> = BTreeMap::new();
    let mut by_name: BTreeMap<(String, u16), u64> = BTreeMap::new();
    let mut bytes: BTreeMap<Region, Vec<u8>> = BTreeMap::new();
    let mut bounds: BTreeMap<Region, (u64, u64)> = BTreeMap::new();
    let mut placed: Vec<Placed> = Vec::new();

    let mut cursor = IMAGE_BASE + REGION_ALIGN;
    for region in regions {
        let start = align_up(cursor, REGION_ALIGN);
        let mut at = start;
        // A zeroed region carries no bytes in the file, only a length.
        let carries_bytes = !matches!(region, Region::Bss | Region::NoPtrBss);
        let mut buf: Vec<u8> = Vec::new();
        for (r, id, name, abi, kind, size, align) in chosen.iter() {
            if *r != region {
                continue;
            }
            let a = align_up(at, *align);
            if carries_bytes {
                buf.extend(std::iter::repeat(0u8).take((a - at) as usize));
                let s = sym_of(p, *id).ok_or_else(|| {
                    format!("a symbol was chosen and then could not be read back: {id:?}")
                })?;
                buf.extend(&s.data);
                // A symbol's size can exceed the bytes it carries, which is
                // how Go says "this much space, this much of it initialised".
                if *size as usize > s.data.len() {
                    buf.extend(std::iter::repeat(0u8).take(*size as usize - s.data.len()));
                }
            }
            at = a + *size;
            addr.insert(*id, a);
            if !name.is_empty() {
                by_name.insert((name.clone(), *abi), a);
            }
            placed.push(Placed {
                id: *id,
                name: name.clone(),
                abi: *abi,
                kind: *kind,
                region,
                addr: a,
                size: *size,
            });
        }
        if carries_bytes {
            bytes.insert(region, buf);
        }
        bounds.insert(region, (start, at));
        cursor = at;
    }

    Ok(Image {
        placed,
        addr,
        by_name,
        id_of_name: seen,
        bytes,
        bounds,
    })
}

/// Go's relocation types that write bytes, plus the markers that do not.
pub mod rel {
    /// An absolute address.
    pub const ADDR: u16 = 1;
    /// A 32-bit offset from the start of the section the target is in.
    pub const ADDROFF: u16 = 5;
    /// A call, as a displacement from the end of the field.
    pub const CALL: u16 = 7;
    /// An indirect call. A marker: the target is in a register.
    pub const CALLIND: u16 = 10;
    /// A displacement from the end of the field.
    pub const PCREL: u16 = 14;
    /// A thread-local offset, local-exec.
    pub const TLS_LE: u16 = 15;
    /// Keeps a type alive through dead-code elimination. Writes nothing.
    pub const USETYPE: u16 = 22;
    /// Keeps an interface alive. Writes nothing.
    pub const USEIFACE: u16 = 23;
    /// Keeps an interface method alive. Writes nothing.
    pub const USEIFACEMETHOD: u16 = 24;
    /// A 32-bit offset to a method, from the start of the type section.
    pub const METHODOFF: u16 = 26;
    /// Debug information this linker does not emit.
    pub const DWARFSECREF: u16 = 31;
    /// Package initialisation order. A marker.
    pub const INITORDER: u16 = 102;
    /// Debug text addresses, three widths. Not emitted.
    pub const DWTXTADDR_U1: u16 = 103;
    /// See [`DWTXTADDR_U1`].
    pub const DWTXTADDR_U2: u16 = 104;
    /// See [`DWTXTADDR_U1`].
    pub const DWTXTADDR_U4: u16 = 106;
    /// Set on a relocation whose target may be absent.
    ///
    /// Go stores it as `-1 << 15`, so it is the SIGN BIT of a signed 16-bit
    /// type. Read as unsigned it is 0x8000, and a reader that compares the
    /// whole value against a type number never matches: the weak form of
    /// `R_ADDROFF` arrives as 32773, not 5.
    pub const WEAK: u16 = 0x8000;
}

/// How a relocation came out.
pub struct Applied {
    /// How many wrote bytes.
    pub written: usize,
    /// How many were thread-local offsets.
    ///
    /// Counted on its own because they are the one kind with no target to
    /// resolve, and a kind that writes nothing silently is the kind that
    /// cost an evening here. See [`apply`].
    pub tls: usize,
    /// How many were markers and correctly wrote nothing.
    pub markers: usize,
    /// How many were debug information and were skipped.
    pub debug: usize,
    /// Relocations whose type this does not handle, counted by type.
    pub unknown: BTreeMap<u16, usize>,
    /// Targets that resolved to no address, by name.
    pub unplaced: Vec<String>,
}

/// Apply every relocation into the image.
pub fn apply(p: &Program, img: &mut Image) -> Result<Applied, String> {
    let mut out = Applied {
        written: 0,
        tls: 0,
        markers: 0,
        debug: 0,
        unknown: BTreeMap::new(),
        unplaced: Vec::new(),
    };
    // The regions' starts, needed by the offset-style relocations.
    let rodata_start = img.bounds[&Region::RoData].0;

    // Work on a copy of the placement list so the image can be written while
    // it is read.
    let work: Vec<(SymId, Region, u64)> = img
        .placed
        .iter()
        .map(|pl| (pl.id, pl.region, pl.addr))
        .collect();

    for (id, region, sym_addr) in work {
        let Some(s) = sym_of(p, id) else { continue };
        if s.relocs.is_empty() {
            continue;
        }
        let relocs = s.relocs.clone();
        for r in &relocs {
            let kind = r.kind & !rel::WEAK;
            match kind {
                rel::DWARFSECREF | rel::DWTXTADDR_U1 | rel::DWTXTADDR_U2 | rel::DWTXTADDR_U4 => {
                    out.debug += 1;
                    continue;
                }
                rel::USETYPE | rel::USEIFACE | rel::USEIFACEMETHOD | rel::CALLIND
                | rel::INITORDER => {
                    out.markers += 1;
                    continue;
                }
                rel::ADDR | rel::ADDROFF | rel::CALL | rel::PCREL | rel::TLS_LE
                | rel::METHODOFF => {}
                other => {
                    *out.unknown.entry(other).or_insert(0) += 1;
                    continue;
                }
            }

            // A THREAD-LOCAL OFFSET HAS NO TARGET, SO IT CANNOT WAIT FOR ONE.
            //
            // Every other kind here points at a symbol. This one is a fixed
            // number - where the runtime keeps `g` relative to the thread
            // pointer - and in a Go object its reference field is empty. So
            // the lookup below resolved it to nothing and the `continue` that
            // forgives a weak relocation threw it away, leaving the zero the
            // object shipped.
            //
            // What that cost: `runtime.rt0_go` sets the thread pointer, writes
            // 0x123 through `g` and reads the same word back by its absolute
            // address. With the offset left at zero the write landed one word
            // past `g`, the read-back did not match, and the function called
            // `runtime.abort` - four bytes of `int3` and a jump to itself -
            // before anything had printed. A five-megabyte image, every count
            // in the link report correct, and the program stopped on the
            // runtime's own check that the thread pointer works.
            //
            // The check was right and specific. Nothing about it pointed here.
            if kind == rel::TLS_LE {
                let base = img.bounds[&region].0;
                let Some(buf) = img.bytes.get_mut(&region) else {
                    continue;
                };
                let at = (sym_addr - base + r.off as u64) as usize;
                // `cmd/link` resolves this as `Tlsoffset + addend`, and
                // `sym.go` sets `Tlsoffset = -1 * PtrSize` on linux: -8.
                let v = (TLS_OFFSET + r.add) as i32;
                put(buf, at, r.size, &v.to_le_bytes())?;
                out.tls += 1;
                out.written += 1;
                continue;
            }

            // Where the target is.
            let target: Option<u64> = match p.resolve(id.object, r.sym) {
                Ok(Resolved::Named { name, abi }) => img
                    .by_name
                    .get(&(name.clone(), abi))
                    .copied()
                    .or_else(|| {
                        out.unplaced.push(format!("{name} (abi {abi})"));
                        None
                    }),
                // THE TABLE COMES FROM THE RESOLUTION. It used to be
                // guessed at here, first table with anything at that index
                // winning; see `crate::golink::Resolved::Anonymous`.
                Ok(Resolved::Anonymous {
                    object,
                    table,
                    index,
                }) => img
                    .addr
                    .get(&SymId {
                        object,
                        table,
                        index,
                    })
                    .copied(),
                Ok(Resolved::Nothing) => None,
                Err(u) => {
                    return Err(format!(
                        "a relocation in a placed symbol did not resolve: {}",
                        u.why
                    ))
                }
            };
            let Some(target) = target else {
                // A weak relocation is allowed to have no target; anything
                // else is counted and reported rather than written as zero.
                continue;
            };

            let Some(buf) = img.bytes.get_mut(&region) else {
                continue;
            };
            let base = img.bounds[&region].0;
            let at = (sym_addr - base + r.off as u64) as usize;
            let addend = r.add;
            match kind {
                rel::ADDR => {
                    let v = (target as i64 + addend) as u64;
                    put(buf, at, r.size, &v.to_le_bytes())?;
                }
                rel::CALL | rel::PCREL => {
                    let here = sym_addr + r.off as u64 + r.size as u64;
                    let d = target as i64 + addend - here as i64;
                    let d32 = i32::try_from(d).map_err(|_| {
                        format!("a displacement of {d} does not fit in 32 bits")
                    })?;
                    put(buf, at, r.size, &d32.to_le_bytes())?;
                }
                rel::ADDROFF | rel::METHODOFF => {
                    // An offset from the start of the read-only region, which
                    // is where every type descriptor and method lives.
                    let v = (target as i64 + addend - rodata_start as i64) as i32;
                    put(buf, at, r.size, &v.to_le_bytes())?;
                }
                // TLS_LE never reaches here: it is written above, where it
                // does not have to resolve a target it does not have.
                _ => unreachable!("the match above let only these through"),
            }
            out.written += 1;
        }
    }
    Ok(out)
}

/// Write `bytes[..size]` at `at`, refusing a write that runs past the region.
fn put(buf: &mut [u8], at: usize, size: u8, bytes: &[u8]) -> Result<(), String> {
    let n = size as usize;
    if n == 0 || n > bytes.len() {
        return Err(format!(
            "a relocation of {n} bytes cannot be written from a {}-byte value",
            bytes.len()
        ));
    }
    let len = buf.len();
    let s = buf.get_mut(at..at + n).ok_or_else(|| {
        format!("a {n}-byte relocation at {at:#x} runs past the {len} bytes of its region")
    })?;
    s.copy_from_slice(&bytes[..n]);
    Ok(())
}

/// Lay a program out, patch it, and report.
pub fn report(p: &Program) -> Result<Image, String> {
    let mut img = plan(p)?;
    println!("  laid out {} symbol(s):", img.placed.len());
    for (region, (start, end)) in &img.bounds {
        let n = img.placed.iter().filter(|pl| pl.region == *region).count();
        println!(
            "    {:<10} {:#x}..{:#x}  {:>8} bytes  {:>6} symbol(s)",
            format!("{region:?}"),
            start,
            end,
            end - start,
            n
        );
    }
    // A SYMBOL'S PLACEMENT, ON REQUEST. A wrong address is invisible in a
    // total: the entry point jumped into the read-only region and every count
    // in this report was correct.
    if let Ok(list) = std::env::var("LIBRARIAN_GO_SHOW") {
        for want in list.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            let hits: Vec<&Placed> = img.placed.iter().filter(|pl| pl.name == want).collect();
            if hits.is_empty() {
                println!("    {want}: not placed");
            }
            for pl in hits {
                println!(
                    "    {:<24} {:#x} size {:<6} kind {:<3} {:?} object {}",
                    pl.name, pl.addr, pl.size, pl.kind, pl.region, pl.id.object
                );
                if let Some(sym) = sym_of(p, pl.id) {
                    for r in &sym.relocs {
                        let what = match p.resolve(pl.id.object, r.sym) {
                            Ok(Resolved::Named { name, abi }) => {
                                let a = img.by_name.get(&(name.clone(), abi)).copied();
                                format!("{name} abi {abi} at {a:#x?}")
                            }
                            Ok(Resolved::Anonymous { object, table, index }) => {
                                format!("anonymous {object}/{index}")
                            }
                            Ok(Resolved::Nothing) => "nothing".to_string(),
                            Err(u) => format!("unresolved: {}", u.why),
                        };
                        println!(
                            "      reloc at +{:#x} size {} type {} addend {} -> {what}",
                            r.off, r.size, r.kind, r.add
                        );
                    }
                }
            }
        }
    }
    // WHAT IS LAID OUT AROUND AN ADDRESS, in address order.
    //
    // Execution fell THROUGH into a function rather than calling it, and
    // nothing in a per-symbol query shows that: the question is which symbol
    // ran off its end, which is the one before it in the layout.
    if let Ok(at) = std::env::var("LIBRARIAN_GO_NEAR") {
        let want = u64::from_str_radix(at.trim_start_matches("0x"), 16).unwrap_or(0);
        let mut text: Vec<&Placed> = img
            .placed
            .iter()
            .filter(|pl| pl.region == Region::Text)
            .collect();
        text.sort_by_key(|pl| pl.addr);
        let at = text.partition_point(|pl| pl.addr < want);
        let lo = at.saturating_sub(4);
        let hi = (at + 3).min(text.len());
        println!("    symbols around {want:#x}:");
        for pl in &text[lo..hi] {
            let end = pl.addr + pl.size;
            let gap = if end < want { "" } else { "  <-- here" };
            let name = if pl.name.is_empty() {
                "(unnamed)"
            } else {
                pl.name.as_str()
            };
            println!(
                "      {:#x}..{:#x} abi {} size {:<6} {name}{gap}",
                pl.addr, end, pl.abi, pl.size
            );
        }
    }

    // A HOLE IN THE TEXT IS ZERO BYTES, AND ZERO BYTES EXECUTE.
    //
    // `00 00` decodes as `add %al,(%rax)`, so a code symbol whose declared
    // size exceeds the bytes we have does not fail to link - it runs, reads
    // address zero and dies somewhere unrelated. The program's own entry
    // point was five such bytes, and `indexbody` had a hole in the middle of
    // it. So the gap between a text symbol's size and its data is counted,
    // and a count above zero is a defect rather than a statistic.
    let mut holes: Vec<(&str, u64, usize)> = Vec::new();
    for pl in img.placed.iter() {
        if pl.region != Region::Text {
            continue;
        }
        if let Some(sym) = sym_of(p, pl.id) {
            if (sym.data.len() as u64) < pl.size {
                holes.push((pl.name.as_str(), pl.size, sym.data.len()));
            }
        }
    }
    if holes.is_empty() {
        println!("  no holes: every code symbol carries as many bytes as it claims");
    } else {
        println!(
            "  {} code symbol(s) claim more bytes than they carry, which would \
run as zeros:",
            holes.len()
        );
        for (n, size, have) in holes.iter().take(8) {
            let n = if n.is_empty() { "(unnamed)" } else { n };
            println!("    {n:<40} size {size} data {have}");
        }
        if holes.len() > 8 {
            println!("    ... and {} more", holes.len() - 8);
        }
    }
    let a = apply(p, &mut img)?;
    println!(
        "  relocations: {} written, {} markers, {} debug skipped",
        a.written, a.markers, a.debug
    );
    println!(
        "    of those, {} thread-local offset(s) at {TLS_OFFSET} from the thread pointer",
        a.tls
    );
    if !a.unknown.is_empty() {
        println!("  types not handled:");
        for (k, n) in &a.unknown {
            println!("    type {k}: {n}");
        }
    }
    if !a.unplaced.is_empty() {
        let mut names = a.unplaced.clone();
        names.sort_unstable();
        names.dedup();
        println!(
            "  {} target(s) resolved to a name with no address, {} distinct",
            a.unplaced.len(),
            names.len()
        );
        for n in names.iter().take(6) {
            println!("    {n}");
        }
    }
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind this linker places, and the ones it deliberately does not.
    #[test]
    fn a_symbol_kind_decides_its_region() {
        assert_eq!(region_of(1), Some(Region::Text));
        assert_eq!(region_of(3), Some(Region::RoData));
        assert_eq!(region_of(5), Some(Region::NoPtrData));
        assert_eq!(region_of(7), Some(Region::Data));
        assert_eq!(region_of(9), Some(Region::Bss));
        assert_eq!(region_of(10), Some(Region::NoPtrBss));
        // Thread-local, DWARF and coverage are not in any of them.
        assert_eq!(region_of(11), None);
        for k in 12..=25 {
            assert_eq!(region_of(k), None, "kind {k} is not in the image");
        }
    }

    /// The weak flag is the sign bit of a signed 16-bit type, so the weak
    /// form of a type arrives as a large number rather than as the type.
    #[test]
    fn the_weak_flag_is_masked_off_before_the_type_is_read() {
        let weak_addroff = rel::WEAK | rel::ADDROFF;
        assert_eq!(weak_addroff, 32773, "what a real object carries");
        assert_eq!(weak_addroff & !rel::WEAK, rel::ADDROFF);
        assert_eq!(rel::WEAK, 0x8000);
    }

    /// The regions are laid out in a fixed order, because the moduledata
    /// carries the boundary between each pair and the runtime compares a
    /// pointer against them.
    #[test]
    fn the_regions_are_ordered() {
        assert!(Region::Text < Region::RoData);
        assert!(Region::RoData < Region::NoPtrData);
        assert!(Region::NoPtrData < Region::Data);
        assert!(Region::Data < Region::Bss);
        assert!(Region::Bss < Region::NoPtrBss);
        assert!(
            Region::NoPtrBss < Region::LinkerTables,
            "the linker's own tables go past the end of the program"
        );
    }

    #[test]
    fn a_relocation_past_its_region_is_refused() {
        let mut buf = vec![0u8; 4];
        assert!(put(&mut buf, 0, 4, &[1, 2, 3, 4]).is_ok());
        let e = put(&mut buf, 2, 4, &[1, 2, 3, 4]).expect_err("past the end");
        assert!(e.contains("runs past"), "{e}");
        let e = put(&mut buf, 0, 8, &[1, 2, 3, 4]).expect_err("too wide");
        assert!(e.contains("cannot be written"), "{e}");
    }

    #[test]
    fn alignment_rounds_up_and_leaves_an_aligned_value_alone() {
        assert_eq!(align_up(0, 8), 0);
        assert_eq!(align_up(1, 8), 8);
        assert_eq!(align_up(8, 8), 8);
        assert_eq!(align_up(9, 16), 16);
        assert_eq!(align_up(5, 1), 5);
        assert_eq!(align_up(5, 0), 5);
    }
}
