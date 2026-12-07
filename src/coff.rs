//! COFF objects and PE executables — the Windows half of the Linker.
//!
//! [`crate::elf`] owns the whole link on an ELF host, and
//! [`crate::linker::PROTOCOLS`] has named the remaining distance on that
//! protocol as "a writer for PE/COFF" ever since. This is that writer, and the
//! reader it needs.
//!
//! ## Measured against a real object first
//!
//! `clang -c -O2 -ffreestanding q.c -o q.obj` on this machine produces:
//!
//! ```text
//! machine=0x8664 sections=5 symtab@298 nsyms=14 optheader=0
//!   .text      rawsz=6  rawptr=220  nrel=0
//!   .data      rawsz=0
//!   .bss       rawsz=0
//!   .debug$S   rawsz=72
//!   /19        rawsz=0
//!   mainCRTStartup  value=0 section=1 type=32 class=2
//! ```
//!
//! Two things in that listing are the whole shape of the format. A section
//! name longer than eight bytes is stored as `/19` - a slash and a decimal
//! offset into the string table - which is why `.debug$S` fits and
//! `.llvm_addrsig` does not. And the symbol table is **not** an array of
//! symbols: an entry can be followed by auxiliary records that occupy a
//! symbol's worth of space each, so a reader that steps 18 bytes at a time
//! reads an auxiliary record as a symbol. The first version of the parser used
//! to write this comment did exactly that and reported a symbol called `!`
//! with a value of 1,188,355,586 - which is `.text`'s auxiliary record read as
//! a name and a value.
//!
//! ## Why the first executable needed no imports, and why the next one did
//!
//! A Windows process's entry point is called by the loader's thread thunk,
//! which treats the value the entry returns as the thread's exit status and
//! ends the process with it. So a freestanding program that returns 7 exits
//! with 7 and never mentions `ExitProcess`. That was the first milestone -
//! the same one [`crate::elf`] was held to, a freestanding object linked by
//! us exiting with a number nobody else could have produced - and it is
//! reached without an import directory.
//!
//! Nothing else is. A name like `WriteFile` is in no file on the link line:
//! it is in `kernel32.dll` at run time, and what says so is the import
//! library, whose whole content is **which DLL each name lives in**. So
//! [`imports`] reads one, [`link`] writes an `.idata` section, and a program
//! that calls into a DLL links here and runs. See [`Import`] for the member
//! format and [`build_idata`] for the one ordering rule it has.
//!
//! ## What this does NOT do
//!
//! No base relocations, so the image is fixed at its base rather than
//! relocatable - and `DllCharacteristics` is zero accordingly, because
//! claiming `DYNAMIC_BASE` without a `.reloc` section is how an image gets
//! loaded somewhere its own addresses do not point. No exception directory,
//! so no unwinding. No delay-loaded imports and no exports, so this writes
//! programs and not DLLs. Those are named in the register rather than left
//! to be found.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// x86-64.
pub const MACHINE_AMD64: u16 = 0x8664;

/// One section header, in bytes.
pub const SECTION_HEADER_SIZE: usize = 40;

/// One symbol table entry, in bytes. Auxiliary records are the same width.
pub const SYMBOL_SIZE: usize = 18;

/// Section flags this writer cares about.
pub mod flags {
    /// Holds code.
    pub const CODE: u32 = 0x0000_0020;
    /// Holds initialised data.
    pub const INITIALIZED_DATA: u32 = 0x0000_0040;
    /// Holds uninitialised data.
    pub const UNINITIALIZED_DATA: u32 = 0x0000_0080;
    /// Discard before the image is built.
    pub const REMOVE: u32 = 0x0000_0800;
    /// Executable at run time.
    pub const MEM_EXECUTE: u32 = 0x2000_0000;
    /// Readable at run time.
    pub const MEM_READ: u32 = 0x4000_0000;
    /// Writable at run time.
    pub const MEM_WRITE: u32 = 0x8000_0000;
}

/// The relocation types an x86-64 object actually carries.
pub mod reloc {
    /// A 64-bit virtual address.
    pub const ADDR64: u16 = 1;
    /// A 32-bit virtual address.
    pub const ADDR32: u16 = 2;
    /// A 32-bit address relative to the image base.
    pub const ADDR32NB: u16 = 3;
    /// Relative to the byte after the 32-bit field.
    pub const REL32: u16 = 4;
    /// Relative to one byte further on, and so forth to `REL32_5`. A call
    /// whose instruction has trailing bytes after the displacement uses these.
    pub const REL32_1: u16 = 5;
    /// See [`REL32_1`].
    pub const REL32_5: u16 = 9;
    /// A section index.
    pub const SECTION: u16 = 10;
    /// An offset within a section.
    pub const SECREL: u16 = 11;
}

/// One name a DLL exports, as a Windows import library records it.
///
/// ## Why this is read from the real library and not tabulated
///
/// A linker has to know which DLL a name comes from, and the only source for
/// that which cannot go stale is the import library the platform ships.
/// `kernel32.lib` from the Windows SDK on this machine is an `ar` archive of
/// **1401 members**: two symbol-index members, a long-name member, three
/// ordinary AMD64 objects, and **1396 short-import members**, one per
/// exported name. A short import is twenty bytes of header and then two
/// NUL-terminated strings, the symbol and the DLL:
///
/// ```text
/// 0000 ffff 0000 6486 e21e45ff 1a000000 0303 0400   GetStdHandle\0KERNEL32.dll\0
/// ^^^^ Sig1, zero: the machine field of something that is not an object
///      ^^^^ Sig2, 0xffff: what actually says "short import"
///                ^^^^ machine, 0x8664
///                               ^^^^^^^^ size of the two strings, 26
///                                        ^^^^ hint, 771
///                                             ^^^^ type 0 (code), name type 1
/// ```
///
/// The first reader written against these bytes tested the leading sixteen
/// bits for 0xffff and found **no short imports at all** - it reported 1397
/// members "of an unknown kind" and would have left every name in the library
/// unresolved. Sig1 is the zero; Sig2 is the marker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    /// The name an object refers to, without any `__imp_` prefix.
    pub symbol: String,
    /// The DLL that exports it, spelled the way the library spells it.
    pub dll: String,
    /// The export table's hint, or the ordinal when `by_ordinal`.
    pub hint: u16,
    /// Whether the loader is asked for it by ordinal rather than by name.
    pub by_ordinal: bool,
    /// Whether it is code. A variable has no thunk to call.
    pub is_code: bool,
}

/// Every import an import library records, in the order its members come.
///
/// Members that are not short imports are skipped rather than refused: a real
/// library holds its symbol index, its long names, and a few whole objects
/// beside the short imports, and none of those three say which DLL a name
/// lives in.
pub fn imports(name: &str, bytes: &[u8]) -> Result<Vec<Import>, String> {
    let mut out = Vec::new();
    for (member, body) in crate::elf::ar_members(name, bytes)? {
        if body.len() < 20 {
            continue;
        }
        if u16_at(&body, 0)? != 0 || u16_at(&body, 2)? != 0xffff {
            continue;
        }
        let machine = u16_at(&body, 6)?;
        if machine != MACHINE_AMD64 {
            return Err(format!(
                "{name}: the member `{member}` is an import for machine \
{machine:#06x}, and this writes x86-64 images only"
            ));
        }
        let size = u32_at(&body, 12)? as usize;
        let hint = u16_at(&body, 16)?;
        let flags = u16_at(&body, 18)?;
        let strings = body.get(20..20 + size).ok_or_else(|| {
            format!(
                "{name}: the member `{member}` says its names are {size} bytes and \
it holds {} after the header",
                body.len().saturating_sub(20)
            )
        })?;
        let mut parts = strings.split(|b| *b == 0);
        let symbol = String::from_utf8_lossy(parts.next().unwrap_or(&[])).to_string();
        let dll = String::from_utf8_lossy(parts.next().unwrap_or(&[])).to_string();
        if symbol.is_empty() || dll.is_empty() {
            return Err(format!(
                "{name}: the member `{member}` is a short import with no symbol or \
no DLL after its header"
            ));
        }
        out.push(Import {
            symbol,
            dll,
            hint,
            by_ordinal: (flags >> 2) & 7 == 0,
            is_code: flags & 3 == 0,
        });
    }
    Ok(out)
}

/// One section of an object.
#[derive(Clone, Debug)]
pub struct Section {
    /// The name, with a `/offset` form already resolved against the strings.
    pub name: String,
    /// Its bytes. Empty for an uninitialised section.
    pub data: Vec<u8>,
    /// How many bytes it occupies in memory, which can exceed `data`.
    pub size: u32,
    /// The characteristics word, as stored.
    pub flags: u32,
    /// Its relocations.
    pub relocs: Vec<Reloc>,
    /// Where this section was placed in the image, as an offset from the
    /// image base. Filled in during the link.
    pub placed_at: u32,
    /// Whether it went in the writable part of the image.
    pub in_data: bool,
}

impl Section {
    /// Whether the linker should place this section at all.
    ///
    /// A `.debug$S` or an LLVM address-significance table is real content that
    /// belongs in no image, and the format says so with a flag rather than by
    /// a name a reader has to recognise.
    pub fn placed(&self) -> bool {
        self.flags & flags::REMOVE == 0
            && (self.flags & (flags::CODE | flags::INITIALIZED_DATA | flags::UNINITIALIZED_DATA))
                != 0
    }
}

/// One relocation.
#[derive(Clone, Copy, Debug)]
pub struct Reloc {
    /// Where in the section's data the patch goes.
    pub at: u32,
    /// Which symbol it names.
    pub sym: u32,
    /// What kind of patch.
    pub kind: u16,
}

/// One symbol.
#[derive(Clone, Debug)]
pub struct Symbol {
    /// Its name, with the short and long forms already resolved.
    pub name: String,
    /// Its value - an offset into its section, for a defined symbol.
    pub value: u32,
    /// One-based section number, 0 for undefined, negative for absolute and
    /// debug.
    pub section: i16,
    /// Storage class. 2 is external, 3 is static.
    pub class: u8,
}

impl Symbol {
    /// Whether this symbol is defined by the object that carries it.
    pub fn defined(&self) -> bool {
        self.section > 0
    }
}

/// One COFF object, read.
#[derive(Clone, Debug)]
pub struct Object {
    /// Where it came from, for an error message.
    pub from: PathBuf,
    /// Its sections, in order, so a one-based section number indexes them.
    pub sections: Vec<Section>,
    /// Its symbols, with auxiliary records removed but the indices preserved.
    ///
    /// AN AUXILIARY RECORD STILL OCCUPIES AN INDEX. A relocation names a
    /// symbol by its position in the raw table, so dropping the auxiliary
    /// records and closing the gap would make every relocation after the first
    /// one point at the wrong symbol. They are kept as `None`.
    pub symbols: Vec<Option<Symbol>>,
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    if at + 2 > b.len() {
        return Err(format!("a 2-byte field at {at:#x} runs past {} bytes", b.len()));
    }
    Ok(u16::from_le_bytes([b[at], b[at + 1]]))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    if at + 4 > b.len() {
        return Err(format!("a 4-byte field at {at:#x} runs past {} bytes", b.len()));
    }
    Ok(u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]))
}

/// A name that is either eight bytes inline or a `/offset` into the strings.
fn name_at(raw: &[u8], strings: &[u8]) -> String {
    if raw.len() >= 8 && raw[0] == b'/' {
        let digits: String = raw[1..8]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .map(|c| *c as char)
            .collect();
        if let Ok(off) = digits.parse::<usize>() {
            if off < strings.len() {
                let end = strings[off..]
                    .iter()
                    .position(|&c| c == 0)
                    .map(|p| off + p)
                    .unwrap_or(strings.len());
                return String::from_utf8_lossy(&strings[off..end]).into_owned();
            }
        }
    }
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).into_owned()
}

/// Read one COFF object.
pub fn parse(from: &Path, b: &[u8]) -> Result<Object, String> {
    if b.len() < 20 {
        return Err(format!(
            "{}: {} bytes is shorter than a COFF file header",
            from.display(),
            b.len()
        ));
    }
    let machine = u16_at(b, 0)?;
    if machine != MACHINE_AMD64 {
        return Err(format!(
            "{}: machine {machine:#06x}, and this writer emits x86-64 \
({MACHINE_AMD64:#06x}) only",
            from.display()
        ));
    }
    let nsec = u16_at(b, 2)? as usize;
    let symptr = u32_at(b, 8)? as usize;
    let nsyms = u32_at(b, 12)? as usize;
    // The string table follows the symbol table and begins with its own
    // four-byte length, so a `/offset` is measured from the length itself.
    let strings_at = symptr + nsyms * SYMBOL_SIZE;
    let strings: &[u8] = if symptr != 0 && strings_at <= b.len() {
        &b[strings_at..]
    } else {
        &[]
    };

    let mut sections = Vec::with_capacity(nsec);
    for i in 0..nsec {
        let o = 20 + i * SECTION_HEADER_SIZE;
        if o + SECTION_HEADER_SIZE > b.len() {
            return Err(format!(
                "{}: section header {i} runs past the end of the file",
                from.display()
            ));
        }
        let name = name_at(&b[o..o + 8], strings);
        let vsize = u32_at(b, o + 8)?;
        let rawsize = u32_at(b, o + 16)?;
        let rawptr = u32_at(b, o + 20)? as usize;
        let relptr = u32_at(b, o + 24)? as usize;
        let nrel = u16_at(b, o + 32)? as usize;
        let sflags = u32_at(b, o + 36)?;

        let data = if rawptr == 0 || sflags & flags::UNINITIALIZED_DATA != 0 {
            Vec::new()
        } else {
            let end = rawptr + rawsize as usize;
            if end > b.len() {
                return Err(format!(
                    "{}: `{name}` says its {rawsize} bytes are at {rawptr:#x}, \
which runs past the end of {} bytes",
                    from.display(),
                    b.len()
                ));
            }
            b[rawptr..end].to_vec()
        };
        let mut relocs = Vec::with_capacity(nrel);
        for r in 0..nrel {
            let ro = relptr + r * 10;
            if ro + 10 > b.len() {
                return Err(format!(
                    "{}: relocation {r} of `{name}` runs past the end",
                    from.display()
                ));
            }
            relocs.push(Reloc {
                at: u32_at(b, ro)?,
                sym: u32_at(b, ro + 4)?,
                kind: u16_at(b, ro + 8)?,
            });
        }
        // A section's memory size is its virtual size when it has one, which
        // is how `.bss` says how much space it needs while carrying no bytes.
        let size = if vsize != 0 && sflags & flags::UNINITIALIZED_DATA != 0 {
            vsize
        } else {
            rawsize
        };
        sections.push(Section {
            name,
            data,
            size,
            flags: sflags,
            relocs,
            placed_at: 0,
            in_data: false,
        });
    }

    // THE SYMBOL TABLE IS NOT AN ARRAY OF SYMBOLS. Each entry says how many
    // auxiliary records follow it, and each of those takes an index of its
    // own. Stepping 18 bytes at a time reads them as symbols.
    let mut symbols: Vec<Option<Symbol>> = Vec::with_capacity(nsyms);
    let mut i = 0usize;
    while i < nsyms {
        let o = symptr + i * SYMBOL_SIZE;
        if o + SYMBOL_SIZE > b.len() {
            return Err(format!(
                "{}: symbol {i} runs past the end of the file",
                from.display()
            ));
        }
        let name = if b[o..o + 4] == [0, 0, 0, 0] {
            let off = u32_at(b, o + 4)? as usize;
            if off < strings.len() {
                let end = strings[off..]
                    .iter()
                    .position(|&c| c == 0)
                    .map(|p| off + p)
                    .unwrap_or(strings.len());
                String::from_utf8_lossy(&strings[off..end]).into_owned()
            } else {
                String::new()
            }
        } else {
            name_at(&b[o..o + 8], strings)
        };
        let value = u32_at(b, o + 8)?;
        let section = u16_at(b, o + 12)? as i16;
        let class = b[o + 16];
        let naux = b[o + 17] as usize;
        symbols.push(Some(Symbol {
            name,
            value,
            section,
            class,
        }));
        for _ in 0..naux {
            symbols.push(None);
        }
        i += 1 + naux;
    }
    Ok(Object {
        from: from.to_path_buf(),
        sections,
        symbols,
    })
}

/// Read a COFF object off disk.
pub fn read(path: &Path) -> Result<Object, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(path, &bytes)
}

/// Where the image is loaded. Fixed, because no base relocations are written.
pub const IMAGE_BASE: u64 = 0x1_4000_0000;

/// How far apart sections are in memory.
pub const SECTION_ALIGNMENT: u32 = 0x1000;

/// How far apart they are in the file.
pub const FILE_ALIGNMENT: u32 = 0x200;

/// The PE32+ optional header's length, including the sixteen data directories.
pub const OPTIONAL_HEADER_SIZE: u16 = 240;

fn align(v: u32, to: u32) -> u32 {
    (v + to - 1) / to * to
}

/// Link COFF objects into a PE executable.
///
/// `entry` names the symbol the loader should call. Its return value becomes
/// the process's exit status, which is what makes a freestanding program
/// checkable without an import directory at all - which is how far this got
/// first, and the register said so.
///
/// ## An input that is an archive is an import library
///
/// A name like `WriteFile` is not in any object: it is in a DLL, and what
/// says *which* DLL is the import library the platform ships. So an input
/// that is an `ar` archive is read by [`imports`] and contributes no code -
/// the same asymmetry [`crate::elf::link`] draws between an object and an
/// archive, for a different reason.
///
/// ## The three things an import costs the image
///
/// 1. An **`.idata` section**: one twenty-byte directory entry per DLL and a
///    zero entry to end them, a lookup table and an address table per DLL,
///    a hint-and-name blob per name, and the DLL names.
/// 2. **Data directory 1** pointing at that directory and **12** at the
///    address tables, which is how the loader finds them.
/// 3. A **thunk in `.text`** for every name an object calls directly rather
///    than through `__imp_`. `jmp qword [rip+disp]` is six bytes and the
///    displacement reaches the name's slot in the address table, which the
///    loader has overwritten with the real function by then. A compiler told
///    `__declspec(dllimport)` emits the indirection itself and needs no
///    thunk; one that was only given a prototype calls the name, and without
///    a thunk there is nothing for that call to reach.
pub fn link(objects: &[PathBuf], output: &Path, entry: &str) -> Result<(), String> {
    if objects.is_empty() {
        return Err("nothing to link: no objects were given".into());
    }
    let mut objs: Vec<Object> = Vec::new();
    let mut known: BTreeMap<String, Import> = BTreeMap::new();
    let mut libraries = 0usize;
    for p in objects {
        let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        if crate::elf::is_archive(&bytes) {
            libraries += 1;
            for i in imports(&p.display().to_string(), &bytes)? {
                // The first library to name a symbol owns it, so the order the
                // libraries are given in decides a tie rather than the order
                // their members happen to come in.
                known.entry(i.symbol.clone()).or_insert(i);
            }
            continue;
        }
        objs.push(parse(p, &bytes)?);
    }
    if objs.is_empty() {
        return Err(format!(
            "nothing to link: {libraries} input(s) were given and every one is \
an import library. A library says which DLL a name lives in; it is not code"
        ));
    }

    // ---- which names no object defines, which is what an import answers
    //
    // This is settled BEFORE anything is laid out, because a thunk is code
    // and code has to be placed with the rest of it.
    let mut defined: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for o in &objs {
        for s in o.symbols.iter().flatten() {
            if s.defined() && s.class == 2 {
                defined.insert(s.name.clone());
            }
        }
    }
    let mut wanted: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for o in &objs {
        for si in 0..o.sections.len() {
            if !o.sections[si].placed() {
                continue;
            }
            for r in &o.sections[si].relocs {
                if let Some(Some(s)) = o.symbols.get(r.sym as usize) {
                    if !s.defined() && !s.name.is_empty() && !defined.contains(&s.name) {
                        wanted.insert(s.name.clone());
                    }
                }
            }
        }
    }
    // A name wanted as `__imp_X` wants the address-table slot for `X`; a name
    // wanted as `X` wants a thunk that jumps through that slot.
    let mut by_dll: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
    let mut needs_thunk: Vec<String> = Vec::new();
    let mut unresolved: Vec<String> = Vec::new();
    for name in &wanted {
        let bare = name.strip_prefix("__imp_").unwrap_or(name);
        match known.get(bare) {
            Some(i) => {
                by_dll
                    .entry(i.dll.clone())
                    .or_default()
                    .insert(bare.to_string());
                if name == bare {
                    if !i.is_code {
                        return Err(format!(
                            "`{bare}` is imported from {} as data, and an object \
refers to it by its own name rather than through `__imp_{bare}`. A thunk can \
jump to a function; there is nothing to jump to for a variable",
                            i.dll
                        ));
                    }
                    needs_thunk.push(bare.to_string());
                }
            }
            None => unresolved.push(name.clone()),
        }
    }

    // ---- lay the placed sections out, code first then data
    let sections = if by_dll.is_empty() { 2 } else { 3 };
    let headers_size = align(
        (0x40 + 0x40 + 4 + 20 + OPTIONAL_HEADER_SIZE as usize
            + sections * SECTION_HEADER_SIZE) as u32,
        FILE_ALIGNMENT,
    );
    let text_rva = SECTION_ALIGNMENT;
    let mut text: Vec<u8> = Vec::new();
    let mut cursor = text_rva;
    for oi in 0..objs.len() {
        for si in 0..objs[oi].sections.len() {
            let s = &objs[oi].sections[si];
            if !s.placed() || s.flags & flags::CODE == 0 {
                continue;
            }
            let pad = align(cursor, 16) - cursor;
            text.extend(std::iter::repeat(0u8).take(pad as usize));
            cursor += pad;
            objs[oi].sections[si].placed_at = cursor;
            objs[oi].sections[si].in_data = false;
            let data = objs[oi].sections[si].data.clone();
            text.extend(&data);
            cursor += data.len() as u32;
        }
    }
    // The thunks go at the end of the code, each at an even address so a
    // disassembler lines them up, and each one's bytes are written once the
    // address table has somewhere to be.
    let mut thunk_at: BTreeMap<String, u32> = BTreeMap::new();
    for name in &needs_thunk {
        let pad = align(cursor, 8) - cursor;
        text.extend(std::iter::repeat(0u8).take(pad as usize));
        cursor += pad;
        thunk_at.insert(name.clone(), cursor);
        text.extend([0u8; THUNK_SIZE as usize]);
        cursor += THUNK_SIZE;
    }
    let text_size = cursor - text_rva;

    let data_rva = align(text_rva + text_size.max(1), SECTION_ALIGNMENT);
    let mut data: Vec<u8> = Vec::new();
    let mut dcursor = data_rva;
    for oi in 0..objs.len() {
        for si in 0..objs[oi].sections.len() {
            let s = &objs[oi].sections[si];
            if !s.placed() || s.flags & flags::CODE != 0 {
                continue;
            }
            let pad = align(dcursor, 16) - dcursor;
            data.extend(std::iter::repeat(0u8).take(pad as usize));
            dcursor += pad;
            objs[oi].sections[si].placed_at = dcursor;
            objs[oi].sections[si].in_data = true;
            let bytes = objs[oi].sections[si].data.clone();
            let size = objs[oi].sections[si].size;
            data.extend(&bytes);
            // An uninitialised section carries no bytes and still needs room.
            if size as usize > bytes.len() {
                data.extend(std::iter::repeat(0u8).take(size as usize - bytes.len()));
            }
            dcursor += size.max(bytes.len() as u32);
        }
    }
    let data_size = dcursor - data_rva;

    // ---- the import section
    let idata_rva = align(data_rva + data_size.max(1), SECTION_ALIGNMENT);
    let idata = build_idata(idata_rva, &by_dll, &known)?;

    // ---- resolve every defined symbol to an address in the image
    let mut addr: BTreeMap<String, u32> = BTreeMap::new();
    for o in &objs {
        for s in o.symbols.iter().flatten() {
            if !s.defined() {
                continue;
            }
            let idx = (s.section - 1) as usize;
            let Some(sec) = o.sections.get(idx) else {
                return Err(format!(
                    "{}: `{}` says it is in section {}, and there are {}",
                    o.from.display(),
                    s.name,
                    s.section,
                    o.sections.len()
                ));
            };
            if !sec.placed() {
                continue;
            }
            // A static symbol belongs to its own object; only external ones go
            // in the shared table, and the first definition wins so that a
            // later object cannot silently take over a name.
            if s.class == 2 && !addr.contains_key(&s.name) {
                addr.insert(s.name.clone(), sec.placed_at + s.value);
            }
        }
    }
    // An imported name resolves to its slot in the address table; the plain
    // name resolves to the thunk, if any object asked for one.
    for (name, slot) in &idata.slots {
        addr.insert(format!("__imp_{name}"), *slot);
    }
    for (name, at) in &thunk_at {
        let slot = *idata.slots.get(name).ok_or_else(|| {
            format!("`{name}` has a thunk and no slot in the address table")
        })?;
        // jmp qword [rip + disp32], the displacement being from the byte after
        // the instruction.
        let disp = slot as i64 - (*at as i64 + THUNK_SIZE as i64);
        let off = (*at - text_rva) as usize;
        text[off] = 0xff;
        text[off + 1] = 0x25;
        text[off + 2..off + 6]
            .copy_from_slice(&i32::try_from(disp).map_err(|_| {
                format!("`{name}`'s thunk is {disp} bytes from its slot, which does \
not fit the displacement")
            })?.to_le_bytes());
        addr.insert(name.clone(), *at);
    }
    if !unresolved.is_empty() {
        let mut names: Vec<&str> = unresolved.iter().map(|s| s.as_str()).collect();
        names.sort_unstable();
        return Err(format!(
            "{}: nothing defines `{}`{}",
            objs[0].from.display(),
            names[0],
            if libraries == 0 {
                format!(
                    ". {} name(s) are undefined and no import library was given, so \
a name that lives in a DLL cannot be found: pass the library that exports it",
                    names.len()
                )
            } else {
                format!(
                    ". {} name(s) are undefined and the {libraries} library(ies) \
given export none of them",
                    names.len()
                )
            }
        ));
    }

    // ---- apply the relocations
    for oi in 0..objs.len() {
        for si in 0..objs[oi].sections.len() {
            let (placed_at, in_data, relocs, placed) = {
                let s = &objs[oi].sections[si];
                (s.placed_at, s.in_data, s.relocs.clone(), s.placed())
            };
            if !placed {
                continue;
            }
            for r in &relocs {
                let sym = objs[oi]
                    .symbols
                    .get(r.sym as usize)
                    .and_then(|s| s.clone())
                    .ok_or_else(|| {
                        format!(
                            "{}: a relocation names symbol {}, and the table has \
{} entries. An auxiliary record occupies an index of its own, so a reader that \
drops them renumbers every symbol after the first",
                            objs[oi].from.display(),
                            r.sym,
                            objs[oi].symbols.len()
                        )
                    })?;
                let target: u32 = if sym.defined() {
                    let idx = (sym.section - 1) as usize;
                    let sec = &objs[oi].sections[idx];
                    if !sec.placed() {
                        continue;
                    }
                    sec.placed_at + sym.value
                } else {
                    *addr.get(&sym.name).ok_or_else(|| {
                        format!(
                            "{}: nothing defines `{}`",
                            objs[oi].from.display(),
                            sym.name
                        )
                    })?
                };
                let buf = if in_data { &mut data } else { &mut text };
                let base = if in_data { data_rva } else { text_rva };
                let at = (placed_at - base + r.at) as usize;
                if at + 4 > buf.len() {
                    return Err(format!(
                        "{}: a relocation would write at {at:#x}, past the {} \
bytes of its own segment",
                        objs[oi].from.display(),
                        buf.len()
                    ));
                }
                match r.kind {
                    reloc::ADDR64 => {
                        if at + 8 > buf.len() {
                            return Err(format!(
                                "{}: a 64-bit relocation runs past the segment",
                                objs[oi].from.display()
                            ));
                        }
                        let addend = u64::from_le_bytes(
                            buf[at..at + 8].try_into().expect("8 bytes"),
                        );
                        let v = IMAGE_BASE + u64::from(target) + addend;
                        buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
                    }
                    reloc::ADDR32NB => {
                        let addend =
                            u32::from_le_bytes(buf[at..at + 4].try_into().expect("4"));
                        buf[at..at + 4]
                            .copy_from_slice(&target.wrapping_add(addend).to_le_bytes());
                    }
                    k if (reloc::REL32..=reloc::REL32_5).contains(&k) => {
                        // RELATIVE TO THE BYTE AFTER THE FIELD, plus however
                        // many trailing bytes the instruction has: REL32 is
                        // zero further on, REL32_1 one, and so to REL32_5.
                        let trailing = (k - reloc::REL32) as u32;
                        let here = placed_at + r.at + 4 + trailing;
                        let addend =
                            i32::from_le_bytes(buf[at..at + 4].try_into().expect("4"));
                        let v = (target as i64 - here as i64 + addend as i64) as i32;
                        buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
                    }
                    other => {
                        return Err(format!(
                            "{}: relocation type {other} against `{}` is one this \
linker does not apply. It writes ADDR64, ADDR32NB and the REL32 family, which \
is what a freestanding object carries; anything else means the object needs \
part of the format this does not emit",
                            objs[oi].from.display(),
                            sym.name
                        ));
                    }
                }
            }
        }
    }

    let entry_rva = *addr.get(entry).ok_or_else(|| {
        let mut names: Vec<&str> = addr.keys().map(|s| s.as_str()).collect();
        names.sort_unstable();
        format!(
            "nothing defines the entry point `{entry}`. The objects define: {}",
            names.join(", ")
        )
    })?;

    // ---- the file
    let text_file_off = headers_size;
    let text_raw = align(text.len() as u32, FILE_ALIGNMENT);
    let data_file_off = text_file_off + text_raw;
    let data_raw = align(data.len() as u32, FILE_ALIGNMENT);
    let idata_file_off = data_file_off + data_raw;
    let idata_raw = align(idata.bytes.len() as u32, FILE_ALIGNMENT);
    let last_rva = if idata.bytes.is_empty() {
        data_rva + data_size.max(1)
    } else {
        idata_rva + idata.bytes.len() as u32
    };
    let image_size = align(last_rva, SECTION_ALIGNMENT);

    let mut out: Vec<u8> = Vec::new();
    // DOS header: the signature, and at 0x3c the offset of the PE header. The
    // sixty bytes between are a stub nothing runs on a 64-bit Windows.
    out.extend(b"MZ");
    out.extend(std::iter::repeat(0u8).take(0x3a));
    out.extend(0x80u32.to_le_bytes());
    while out.len() < 0x80 {
        out.push(0);
    }
    out.extend(b"PE\0\0");
    out.extend(MACHINE_AMD64.to_le_bytes());
    out.extend((sections as u16).to_le_bytes());
    out.extend(0u32.to_le_bytes()); // timestamp: zero, so the output is the
                                    // same bytes every time
    out.extend(0u32.to_le_bytes()); // no symbol table
    out.extend(0u32.to_le_bytes()); // no symbols
    out.extend(OPTIONAL_HEADER_SIZE.to_le_bytes());
    // EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE
    out.extend(0x0022u16.to_le_bytes());

    // ---- the optional header, PE32+
    out.extend(0x020bu16.to_le_bytes()); // magic: PE32+
    out.push(14); // linker version, major
    out.push(0);
    out.extend(text_size.to_le_bytes());
    out.extend((data_size + idata.bytes.len() as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes()); // uninitialised data, counted in `.data`
    out.extend(entry_rva.to_le_bytes());
    out.extend(text_rva.to_le_bytes());
    out.extend(IMAGE_BASE.to_le_bytes());
    out.extend(SECTION_ALIGNMENT.to_le_bytes());
    out.extend(FILE_ALIGNMENT.to_le_bytes());
    out.extend(6u16.to_le_bytes()); // OS version
    out.extend(0u16.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // image version
    out.extend(0u16.to_le_bytes());
    out.extend(6u16.to_le_bytes()); // subsystem version
    out.extend(0u16.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // Win32VersionValue
    out.extend(image_size.to_le_bytes());
    out.extend(headers_size.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // checksum: not required for an exe
    out.extend(3u16.to_le_bytes()); // subsystem: console
    out.extend(0u16.to_le_bytes()); // DLL characteristics
    out.extend(0x10_0000u64.to_le_bytes()); // stack reserve
    out.extend(0x1000u64.to_le_bytes()); // stack commit
    out.extend(0x10_0000u64.to_le_bytes()); // heap reserve
    out.extend(0x1000u64.to_le_bytes()); // heap commit
    out.extend(0u32.to_le_bytes()); // loader flags
    out.extend(16u32.to_le_bytes()); // data directories
    let mut dirs = [[0u32; 2]; 16];
    if !idata.bytes.is_empty() {
        // 1 is the import directory and 12 the import address tables. The
        // loader needs both: the first to know what to load, the second to
        // know which pages to make writable while it fills them in.
        dirs[1] = [idata_rva, idata.directory_size];
        dirs[12] = [idata.iat_rva, idata.iat_size];
    }
    for d in dirs {
        out.extend(d[0].to_le_bytes());
        out.extend(d[1].to_le_bytes());
    }

    // ---- section headers
    let mut header = |name: &str, vsize: u32, rva: u32, raw: u32, off: u32, ch: u32| {
        let mut n = [0u8; 8];
        for (i, b) in name.bytes().take(8).enumerate() {
            n[i] = b;
        }
        out.extend(n);
        out.extend(vsize.to_le_bytes());
        out.extend(rva.to_le_bytes());
        out.extend(raw.to_le_bytes());
        out.extend(off.to_le_bytes());
        out.extend(0u32.to_le_bytes()); // relocations
        out.extend(0u32.to_le_bytes()); // line numbers
        out.extend(0u16.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(ch.to_le_bytes());
    };
    header(
        ".text",
        text_size.max(1),
        text_rva,
        text_raw,
        text_file_off,
        flags::CODE | flags::MEM_EXECUTE | flags::MEM_READ,
    );
    header(
        ".data",
        data_size.max(1),
        data_rva,
        data_raw,
        data_file_off,
        flags::INITIALIZED_DATA | flags::MEM_READ | flags::MEM_WRITE,
    );
    if !idata.bytes.is_empty() {
        // WRITABLE, because the loader overwrites the address table in place
        // with the addresses it resolved. A read-only `.idata` is the shape
        // that looks right and faults as the process starts.
        header(
            ".idata",
            idata.bytes.len() as u32,
            idata_rva,
            idata_raw,
            idata_file_off,
            flags::INITIALIZED_DATA | flags::MEM_READ | flags::MEM_WRITE,
        );
    }

    while out.len() < headers_size as usize {
        out.push(0);
    }
    out.extend(&text);
    while out.len() < (text_file_off + text_raw) as usize {
        out.push(0);
    }
    out.extend(&data);
    while out.len() < (data_file_off + data_raw) as usize {
        out.push(0);
    }
    if !idata.bytes.is_empty() {
        out.extend(&idata.bytes);
        while out.len() < (idata_file_off + idata_raw) as usize {
            out.push(0);
        }
    }

    std::fs::write(output, &out).map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "linked {} object(s) into {} - {} bytes, entry `{entry}` at {:#x}, \
text {} bytes, data {} bytes, {} import(s) from {} DLL(s) in {} bytes, {} thunk(s)",
        objs.len(),
        output.display(),
        out.len(),
        IMAGE_BASE + u64::from(entry_rva),
        text_size,
        data_size,
        idata.slots.len(),
        by_dll.len(),
        idata.bytes.len(),
        thunk_at.len()
    );
    Ok(())
}

/// How many bytes one `jmp qword [rip+disp32]` takes.
const THUNK_SIZE: u32 = 6;

/// The import section, laid out.
struct Idata {
    /// Its bytes, to be placed at the RVA they were built for.
    bytes: Vec<u8>,
    /// Where each imported name's address-table slot is, as an RVA.
    slots: BTreeMap<String, u32>,
    /// The length of the directory table, for data directory 1.
    directory_size: u32,
    /// Where the address tables start and how long they are, for directory 12.
    iat_rva: u32,
    iat_size: u32,
}

/// Build `.idata` for a set of names, grouped by the DLL that exports them.
///
/// ## The one ordering rule the format has
///
/// The lookup table and the address table hold the SAME entries in the SAME
/// order, and the loader walks them in step: it reads a name out of the
/// lookup table and writes the function's address over the matching slot of
/// the address table. Two tables built from two different traversals of a
/// hash map are the bug that gives you a program which calls `WriteFile` and
/// reaches `GetStdHandle`. Both tables here are built from one sorted set.
fn build_idata(
    base: u32,
    by_dll: &BTreeMap<String, std::collections::BTreeSet<String>>,
    known: &BTreeMap<String, Import>,
) -> Result<Idata, String> {
    if by_dll.is_empty() {
        return Ok(Idata {
            bytes: Vec::new(),
            slots: BTreeMap::new(),
            directory_size: 0,
            iat_rva: 0,
            iat_size: 0,
        });
    }
    let dlls: Vec<&String> = by_dll.keys().collect();
    let directory_size = 20 * (dlls.len() as u32 + 1);

    // First pass: where everything goes, as an offset from `base`.
    let mut at = directory_size;
    let mut lookup_at: Vec<u32> = Vec::new();
    for d in &dlls {
        lookup_at.push(at);
        at += 8 * (by_dll[*d].len() as u32 + 1);
    }
    let iat_start = at;
    let mut iat_at: Vec<u32> = Vec::new();
    for d in &dlls {
        iat_at.push(at);
        at += 8 * (by_dll[*d].len() as u32 + 1);
    }
    let iat_size = at - iat_start;
    let mut hint_at: BTreeMap<(String, String), u32> = BTreeMap::new();
    for d in &dlls {
        for name in &by_dll[*d] {
            at = align(at, 2);
            hint_at.insert(((*d).clone(), name.clone()), at);
            at += 2 + name.len() as u32 + 1;
        }
    }
    let mut dll_at: Vec<u32> = Vec::new();
    for d in &dlls {
        at = align(at, 2);
        dll_at.push(at);
        at += d.len() as u32 + 1;
    }
    let total = at as usize;

    // Second pass: the bytes.
    let mut b = vec![0u8; total];
    let put32 = |b: &mut Vec<u8>, off: u32, v: u32| {
        let off = off as usize;
        b[off..off + 4].copy_from_slice(&v.to_le_bytes());
    };
    let put64 = |b: &mut Vec<u8>, off: u32, v: u64| {
        let off = off as usize;
        b[off..off + 8].copy_from_slice(&v.to_le_bytes());
    };
    let mut slots: BTreeMap<String, u32> = BTreeMap::new();
    for (di, d) in dlls.iter().enumerate() {
        let entry = 20 * di as u32;
        put32(&mut b, entry, base + lookup_at[di]);
        put32(&mut b, entry + 4, 0); // timestamp, which the loader rewrites
        put32(&mut b, entry + 8, 0); // forwarder chain
        put32(&mut b, entry + 12, base + dll_at[di]);
        put32(&mut b, entry + 16, base + iat_at[di]);
        for (ni, name) in by_dll[*d].iter().enumerate() {
            let i = known.get(name).ok_or_else(|| {
                format!("`{name}` is grouped under {d} and no library records it")
            })?;
            let cell: u64 = if i.by_ordinal {
                // The top bit says "this is an ordinal, not a name", and the
                // ordinal sits in the low sixteen.
                0x8000_0000_0000_0000 | u64::from(i.hint)
            } else {
                let h = base + hint_at[&((*d).clone(), name.clone())];
                b[(hint_at[&((*d).clone(), name.clone())]) as usize
                    ..(hint_at[&((*d).clone(), name.clone())]) as usize + 2]
                    .copy_from_slice(&i.hint.to_le_bytes());
                let noff = hint_at[&((*d).clone(), name.clone())] as usize + 2;
                b[noff..noff + name.len()].copy_from_slice(name.as_bytes());
                u64::from(h)
            };
            let off = 8 * ni as u32;
            put64(&mut b, lookup_at[di] + off, cell);
            put64(&mut b, iat_at[di] + off, cell);
            slots.insert(name.clone(), base + iat_at[di] + off);
        }
        let n = by_dll[*d].len();
        b[dll_at[di] as usize..dll_at[di] as usize + d.len()]
            .copy_from_slice(d.as_bytes());
        // The zero cell that ends each table is already zero, and it is only
        // worth saying so because the tables are sized to hold it.
        debug_assert_eq!(
            b[(lookup_at[di] + 8 * n as u32) as usize
                ..(lookup_at[di] + 8 * n as u32) as usize + 8],
            [0u8; 8]
        );
    }
    Ok(Idata {
        bytes: b,
        slots,
        directory_size,
        iat_rva: base + iat_start,
        iat_size,
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    /// A section name of eight characters or fewer is inline; a longer one is
    /// a slash and a decimal offset into the string table. `.debug$S` fits and
    /// `.llvm_addrsig` does not, which is why a real object has both forms.
    #[test]
    fn a_long_section_name_is_read_out_of_the_string_table() {
        let mut strings = vec![0u8; 4]; // the table's own length field
        let at = strings.len();
        strings.extend(b".llvm_addrsig\0");
        let short = name_at(b".text\0\0\0", &strings);
        assert_eq!(short, ".text");
        let long_ref = format!("/{at}");
        let mut raw = [0u8; 8];
        raw[..long_ref.len()].copy_from_slice(long_ref.as_bytes());
        assert_eq!(name_at(&raw, &strings), ".llvm_addrsig");
    }

    /// A section the format marks for removal is real content that belongs in
    /// no image, and it says so with a flag rather than by a name.
    #[test]
    fn a_section_marked_for_removal_is_not_placed() {
        let s = |flags| Section {
            name: "x".into(),
            data: Vec::new(),
            size: 0,
            flags,
            relocs: Vec::new(),
            placed_at: 0,
            in_data: false,
        };
        assert!(s(flags::CODE).placed());
        assert!(s(flags::INITIALIZED_DATA).placed());
        assert!(!s(flags::INITIALIZED_DATA | flags::REMOVE).placed());
        // The LLVM address-significance table, as a real object carries it.
        assert!(!s(0x0010_0800).placed());
    }

    #[test]
    fn a_machine_this_does_not_emit_is_refused_by_name() {
        let mut b = vec![0u8; 20];
        b[0..2].copy_from_slice(&0x014cu16.to_le_bytes()); // i386
        let e = parse(Path::new("x.obj"), &b).expect_err("not amd64");
        assert!(e.contains("x86-64"), "{e}");
        assert!(e.contains("0x014c"), "{e}");
    }

    #[test]
    fn something_too_short_to_be_a_header_is_refused() {
        let e = parse(Path::new("x.obj"), &[0u8; 4]).expect_err("too short");
        assert!(e.contains("shorter than a COFF file header"), "{e}");
    }

    #[test]
    fn linking_nothing_is_refused() {
        let e = link(&[], Path::new("a.exe"), "main").expect_err("nothing");
        assert!(e.contains("nothing to link"), "{e}");
    }

    /// The headers have to fit in the space reserved before the first section,
    /// and that space is a rounded-up figure rather than a measured one.
    #[test]
    fn the_reserved_header_space_holds_the_headers_it_has_to() {
        let actual = 0x40 + 0x40 + 4 + 20 + OPTIONAL_HEADER_SIZE as usize + 2 * SECTION_HEADER_SIZE;
        assert!(
            actual <= align(actual as u32, FILE_ALIGNMENT) as usize,
            "the rounding has to be up"
        );
        // 472 bytes of headers, which rounds to one 0x200 block.
        assert_eq!(actual, 472);
        assert_eq!(align(actual as u32, FILE_ALIGNMENT), 0x200);
        assert_eq!(OPTIONAL_HEADER_SIZE, 240, "PE32+ with sixteen directories");
        // AND WITH `.idata` THERE ARE THREE, which is 512 bytes - EXACTLY one
        // block, with nothing to spare. A fourth section would need two, and
        // the figure is computed from the count for that reason rather than
        // written down.
        let three = 0x40 + 0x40 + 4 + 20 + OPTIONAL_HEADER_SIZE as usize + 3 * SECTION_HEADER_SIZE;
        assert_eq!(three, 512);
        assert_eq!(align(three as u32, FILE_ALIGNMENT), 0x200);
        assert_eq!(
            align((three + SECTION_HEADER_SIZE) as u32, FILE_ALIGNMENT),
            0x400,
            "a fourth section does not fit the first block"
        );
    }

    /// A short-import member, as a Windows import library holds one.
    fn short_import(sym: &str, dll: &str, hint: u16, kind: u16, nametype: u16) -> Vec<u8> {
        let mut strings = Vec::new();
        strings.extend(sym.as_bytes());
        strings.push(0);
        strings.extend(dll.as_bytes());
        strings.push(0);
        let mut b = Vec::new();
        b.extend(0u16.to_le_bytes()); // Sig1: zero
        b.extend(0xffffu16.to_le_bytes()); // Sig2: the marker
        b.extend(0u16.to_le_bytes()); // version
        b.extend(MACHINE_AMD64.to_le_bytes());
        b.extend(0u32.to_le_bytes()); // timestamp
        b.extend((strings.len() as u32).to_le_bytes());
        b.extend(hint.to_le_bytes());
        b.extend((kind | (nametype << 2)).to_le_bytes());
        b.extend(strings);
        b
    }

    /// An `ar` archive of the given members, which is what a `.lib` is.
    fn archive(members: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut b = b"!<arch>\n".to_vec();
        for (name, body) in members {
            let mut hdr = vec![b' '; 60];
            let put = |h: &mut Vec<u8>, at: usize, s: &str| {
                h[at..at + s.len()].copy_from_slice(s.as_bytes());
            };
            put(&mut hdr, 0, name);
            put(&mut hdr, 16, "0");
            put(&mut hdr, 28, "0");
            put(&mut hdr, 34, "0");
            put(&mut hdr, 40, "0");
            put(&mut hdr, 48, &body.len().to_string());
            hdr[58] = b'`';
            hdr[59] = b'\n';
            b.extend(hdr);
            b.extend(body);
            if body.len() % 2 == 1 {
                b.push(b'\n');
            }
        }
        b
    }

    /// An object with one code section that calls one undefined name.
    ///
    /// `defines` is the name it defines at the start of that section, so a
    /// link has an entry point; `calls` is the one it does not.
    fn object_calling(defines: &str, calls: &str) -> Vec<u8> {
        let code: [u8; 7] = [0xe8, 0, 0, 0, 0, 0xc3, 0x90]; // call rel32; ret
        let mut strings: Vec<u8> = vec![0, 0, 0, 0];
        let call_off = strings.len();
        strings.extend(calls.as_bytes());
        strings.push(0);
        let len = strings.len() as u32;
        strings[0..4].copy_from_slice(&len.to_le_bytes());

        let header = 20usize;
        let sec = SECTION_HEADER_SIZE;
        let data_at = header + sec;
        let rel_at = data_at + code.len();
        let sym_at = rel_at + 10;

        let mut b = Vec::new();
        b.extend(MACHINE_AMD64.to_le_bytes());
        b.extend(1u16.to_le_bytes()); // one section
        b.extend(0u32.to_le_bytes()); // timestamp
        b.extend((sym_at as u32).to_le_bytes());
        b.extend(2u32.to_le_bytes()); // two symbols
        b.extend(0u16.to_le_bytes()); // no optional header
        b.extend(0u16.to_le_bytes()); // characteristics
        let mut name = [0u8; 8];
        name[..5].copy_from_slice(b".text");
        b.extend(name);
        b.extend(0u32.to_le_bytes()); // virtual size
        b.extend(0u32.to_le_bytes()); // virtual address
        b.extend((code.len() as u32).to_le_bytes());
        b.extend((data_at as u32).to_le_bytes());
        b.extend((rel_at as u32).to_le_bytes());
        b.extend(0u32.to_le_bytes()); // line numbers
        b.extend(1u16.to_le_bytes()); // one relocation
        b.extend(0u16.to_le_bytes());
        b.extend((flags::CODE | flags::MEM_EXECUTE | flags::MEM_READ).to_le_bytes());
        b.extend(code);
        // The relocation: the displacement of the call, naming symbol 1.
        b.extend(1u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend(reloc::REL32.to_le_bytes());
        // Symbol 0: what this object defines, at the top of `.text`.
        let mut n0 = [0u8; 8];
        n0[..defines.len().min(8)].copy_from_slice(&defines.as_bytes()[..defines.len().min(8)]);
        b.extend(n0);
        b.extend(0u32.to_le_bytes()); // value
        b.extend(1i16.to_le_bytes()); // section one
        b.extend(0x20u16.to_le_bytes()); // a function
        b.push(2); // external
        b.push(0); // no auxiliary records
        // Symbol 1: the name it calls and nothing defines, out of the strings.
        let mut n1 = [0u8; 8];
        let r = format!("/{call_off}");
        n1[..r.len()].copy_from_slice(r.as_bytes());
        b.extend(n1);
        b.extend(0u32.to_le_bytes());
        b.extend(0i16.to_le_bytes()); // undefined
        b.extend(0x20u16.to_le_bytes());
        b.push(2);
        b.push(0);
        b.extend(strings);
        b
    }

    /// THE BUG THIS TEST EXISTS FOR. The marker that says "this member is an
    /// import and not an object" is the SECOND sixteen-bit word, not the
    /// first: Sig1 is a machine field holding zero and Sig2 is `0xffff`. A
    /// reader that tested the first word found no imports at all in a library
    /// of 1,396 of them and would have left every name unresolved.
    #[test]
    fn the_marker_a_short_import_carries_is_the_second_word_and_not_the_first() {
        let lib = archive(&[(
            "KERNEL32.dll/",
            short_import("WriteFile", "KERNEL32.dll", 1632, 0, 1),
        )]);
        let got = imports("kernel32.lib", &lib).expect("a library");
        assert_eq!(
            got,
            vec![Import {
                symbol: "WriteFile".into(),
                dll: "KERNEL32.dll".into(),
                hint: 1632,
                by_ordinal: false,
                is_code: true,
            }]
        );
        // The same member with the words the other way round is NOT an
        // import, and is skipped rather than misread.
        let mut swapped = short_import("WriteFile", "KERNEL32.dll", 1632, 0, 1);
        swapped[0..2].copy_from_slice(&0xffffu16.to_le_bytes());
        swapped[2..4].copy_from_slice(&0u16.to_le_bytes());
        let none = imports("kernel32.lib", &archive(&[("KERNEL32.dll/", swapped)]))
            .expect("still readable");
        assert!(none.is_empty(), "{none:?}");
    }

    /// Two things a real library records that a table of names would lose: a
    /// name reached by ordinal with no name in the image at all, and a name
    /// that is a variable rather than a function.
    #[test]
    fn an_ordinal_import_and_a_data_import_are_both_read_as_what_they_are() {
        let lib = archive(&[
            ("ACLUI.dll/", short_import("EditSecurity", "ACLUI.dll", 2, 0, 0)),
            ("DNSAPI.dll/", short_import("DnsGlobals", "DNSAPI.dll", 131, 1, 1)),
        ]);
        let got = imports("x.lib", &lib).expect("a library");
        assert_eq!(got.len(), 2);
        assert!(got[0].by_ordinal && got[0].is_code, "{:?}", got[0]);
        assert_eq!(got[0].hint, 2);
        assert!(!got[1].by_ordinal && !got[1].is_code, "{:?}", got[1]);
        // A member too short to hold a header is skipped: a real library's
        // symbol index and long-name members are exactly that.
        let short = imports("x.lib", &archive(&[("/", vec![0u8; 4])])).expect("read");
        assert!(short.is_empty());
    }

    /// The lookup table and the address table hold the SAME cells in the SAME
    /// order, because the loader walks them in step. Two tables built from two
    /// traversals is the bug that calls one function and reaches another.
    #[test]
    fn the_lookup_table_and_the_address_table_are_built_from_one_order() {
        let mut known = BTreeMap::new();
        for (s, d, h) in [
            ("WriteFile", "KERNEL32.dll", 1632u16),
            ("GetStdHandle", "KERNEL32.dll", 771),
            ("CharUpperBuffA", "USER32.dll", 62),
        ] {
            known.insert(
                s.to_string(),
                Import {
                    symbol: s.into(),
                    dll: d.into(),
                    hint: h,
                    by_ordinal: false,
                    is_code: true,
                },
            );
        }
        let mut by_dll: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
        for (_, i) in known.iter() {
            by_dll.entry(i.dll.clone()).or_default().insert(i.symbol.clone());
        }
        let base = 0x3000u32;
        let idata = build_idata(base, &by_dll, &known).expect("a layout");
        // Two DLLs plus the zero entry that ends the directory.
        assert_eq!(idata.directory_size, 20 * 3);
        assert_eq!(idata.iat_size, 8 * (2 + 1) + 8 * (1 + 1));
        // The two tables of each DLL are the same bytes.
        for di in 0..2 {
            let dir = 20 * di;
            let ilt = u32::from_le_bytes(idata.bytes[dir..dir + 4].try_into().unwrap()) - base;
            let iat =
                u32::from_le_bytes(idata.bytes[dir + 16..dir + 20].try_into().unwrap()) - base;
            let n = if di == 0 { 2 } else { 1 };
            let span = 8 * (n + 1);
            assert_eq!(
                idata.bytes[ilt as usize..ilt as usize + span],
                idata.bytes[iat as usize..iat as usize + span],
                "DLL {di}'s two tables differ"
            );
            // And each ends in the zero cell the loader stops at.
            assert_eq!(
                idata.bytes[iat as usize + 8 * n..iat as usize + span],
                [0u8; 8]
            );
        }
        // Every name has a slot, and the hint is written in front of the name.
        assert_eq!(idata.slots.len(), 3);
        let slot = idata.slots["WriteFile"];
        let cell = u64::from_le_bytes(
            idata.bytes[(slot - base) as usize..(slot - base) as usize + 8]
                .try_into()
                .unwrap(),
        );
        let hint_at = (cell as u32 - base) as usize;
        assert_eq!(
            u16::from_le_bytes(idata.bytes[hint_at..hint_at + 2].try_into().unwrap()),
            1632
        );
        assert_eq!(&idata.bytes[hint_at + 2..hint_at + 11], b"WriteFile");
    }

    /// An ordinal cell is not a pointer: the top bit says so and the ordinal
    /// sits in the low sixteen. A linker that wrote it as an address would
    /// have the loader read a name out of whatever is at that RVA.
    #[test]
    fn an_ordinal_cell_has_the_top_bit_set_and_no_name_in_the_image() {
        let mut known = BTreeMap::new();
        known.insert(
            "EditSecurity".to_string(),
            Import {
                symbol: "EditSecurity".into(),
                dll: "ACLUI.dll".into(),
                hint: 2,
                by_ordinal: true,
                is_code: true,
            },
        );
        let mut by_dll: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
        by_dll
            .entry("ACLUI.dll".into())
            .or_default()
            .insert("EditSecurity".into());
        let idata = build_idata(0x3000, &by_dll, &known).expect("a layout");
        let slot = idata.slots["EditSecurity"] - 0x3000;
        let cell = u64::from_le_bytes(
            idata.bytes[slot as usize..slot as usize + 8].try_into().unwrap(),
        );
        assert_eq!(cell, 0x8000_0000_0000_0002);
        assert!(
            !idata.bytes.windows(12).any(|w| w == b"EditSecurity"),
            "an ordinal import puts no name in the image"
        );
    }

    /// The whole of it, in process: an object that calls a name no object
    /// defines, an import library that says which DLL it lives in, and a PE
    /// with a third section, two data directories and a six-byte thunk.
    #[test]
    fn an_object_that_calls_into_a_dll_gets_a_directory_and_a_thunk() {
        let dir = std::env::temp_dir().join(format!("librarian-coff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        let obj = dir.join("one.obj");
        let lib = dir.join("kernel32.lib");
        let exe = dir.join("one.exe");
        std::fs::write(&obj, object_calling("main", "WriteFile")).expect("the object");
        std::fs::write(
            &lib,
            archive(&[(
                "KERNEL32.dll/",
                short_import("WriteFile", "KERNEL32.dll", 1632, 0, 1),
            )]),
        )
        .expect("the library");

        // THE CONTROL: without the library the name is undefined, and the
        // message says what is missing rather than naming a symbol only.
        let e = link(&[obj.clone()], &exe, "main").expect_err("no library");
        assert!(e.contains("WriteFile"), "{e}");
        assert!(e.contains("no import library was given"), "{e}");

        link(&[obj.clone(), lib.clone()], &exe, "main").expect("the link");
        let pe = std::fs::read(&exe).expect("the image");
        // Three sections, the third being `.idata`.
        assert_eq!(u16::from_le_bytes([pe[0x86], pe[0x87]]), 3);
        // The DOS header is 0x80, the PE signature four bytes and the COFF
        // header twenty, so the optional header starts at 0x98 - and its
        // sixteen data directories begin 112 bytes into it.
        let opt = 0x98;
        let dirs = opt + 112;
        let d = |i: usize| {
            (
                u32::from_le_bytes(pe[dirs + 8 * i..dirs + 8 * i + 4].try_into().unwrap()),
                u32::from_le_bytes(pe[dirs + 8 * i + 4..dirs + 8 * i + 8].try_into().unwrap()),
            )
        };
        let (import_rva, import_len) = d(1);
        let (iat_rva, iat_len) = d(12);
        assert_eq!(import_len, 40, "one DLL and the zero entry");
        assert_eq!(iat_len, 16, "one name and the zero cell");
        assert!(import_rva > 0 && iat_rva > import_rva, "{import_rva} {iat_rva}");
        // The thunk: `jmp qword [rip+disp32]`, the displacement reaching the
        // slot from the byte after the instruction.
        let headers = u32::from_le_bytes(pe[opt + 60..opt + 64].try_into().unwrap()) as usize;
        let text_rva = u32::from_le_bytes(pe[opt + 20..opt + 24].try_into().unwrap());
        // The object's own seven bytes are first; the thunk is at the next
        // eight-byte boundary after them.
        let thunk_rva = (text_rva + 7 + 7) & !7;
        let at = headers + (thunk_rva - text_rva) as usize;
        assert_eq!(&pe[at..at + 2], &[0xff, 0x25], "a jmp through memory");
        let disp = i32::from_le_bytes(pe[at + 2..at + 6].try_into().unwrap());
        assert_eq!(
            (thunk_rva as i64 + 6 + disp as i64) as u32,
            iat_rva,
            "the thunk has to reach the address table"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A variable in a DLL has no thunk, because there is nothing to jump to.
    /// Said by name rather than by writing six bytes that jump to data.
    #[test]
    fn a_data_import_called_by_its_own_name_is_refused_by_name() {
        let dir = std::env::temp_dir().join(format!("librarian-coff-d-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        let obj = dir.join("d.obj");
        let lib = dir.join("dnsapi.lib");
        std::fs::write(&obj, object_calling("main", "DnsGlobals")).expect("the object");
        std::fs::write(
            &lib,
            archive(&[("DNSAPI.dll/", short_import("DnsGlobals", "DNSAPI.dll", 131, 1, 1))]),
        )
        .expect("the library");
        let e = link(&[obj, lib], &dir.join("d.exe"), "main").expect_err("data");
        assert!(e.contains("as data"), "{e}");
        assert!(e.contains("__imp_DnsGlobals"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A PE names the symbol the loader calls, and there is no default that
    /// can be right, so nothing is guessed.
    #[test]
    fn an_entry_point_is_read_out_of_the_objects_and_never_guessed() {
        let dir = std::env::temp_dir().join(format!("librarian-coff-e-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        let crt = dir.join("crt.obj");
        let plain = dir.join("plain.obj");
        std::fs::write(&crt, object_calling("mainCRTS", "WriteFile")).expect("obj");
        std::fs::write(&plain, object_calling("main", "WriteFile")).expect("obj");
        // Eight characters is all an inline name holds, so the test object's
        // `mainCRTStartup` is the truncation the format itself imposes; what
        // matters here is which of the two names is preferred and that a
        // third is refused.
        assert_eq!(
            crate::linker::pe_entry(&[plain.clone()]).expect("main"),
            "main"
        );
        let other = dir.join("other.obj");
        std::fs::write(&other, object_calling("start", "WriteFile")).expect("obj");
        let e = crate::linker::pe_entry(&[other]).expect_err("neither");
        assert!(e.contains("mainCRTStartup"), "{e}");
        assert!(e.contains("no default that can be right"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only a library on the line is not a link, and saying "nothing defines
    /// `main`" would point at the wrong thing.
    #[test]
    fn a_line_of_nothing_but_import_libraries_is_refused_as_such() {
        let dir = std::env::temp_dir().join(format!("librarian-coff-l-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        let lib = dir.join("kernel32.lib");
        std::fs::write(
            &lib,
            archive(&[(
                "KERNEL32.dll/",
                short_import("WriteFile", "KERNEL32.dll", 1632, 0, 1),
            )]),
        )
        .expect("the library");
        let e = link(&[lib], &dir.join("x.exe"), "main").expect_err("no code");
        assert!(e.contains("it is not code"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
