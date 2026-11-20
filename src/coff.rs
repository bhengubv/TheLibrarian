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
//! ## Why this executable needs no imports
//!
//! A Windows process's entry point is called by the loader's thread thunk,
//! which treats the value the entry returns as the thread's exit status and
//! ends the process with it. So a freestanding program that returns 7 exits
//! with 7 and never mentions `ExitProcess`. That is the same first milestone
//! [`crate::elf`] was held to - a freestanding object, linked by us, exiting
//! with a number nobody else could have produced - and it is reached without
//! an import directory, which is a whole section of the format this does not
//! write yet.
//!
//! ## What this does NOT do
//!
//! No import directory, so nothing that calls into a DLL - which is to say
//! nothing that uses the C library. No base relocations, so the image is
//! fixed at its base rather than relocatable. No exception directory, so no
//! unwinding. Those are named in the register rather than left to be found.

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
/// checkable without an import directory.
pub fn link(objects: &[PathBuf], output: &Path, entry: &str) -> Result<(), String> {
    if objects.is_empty() {
        return Err("nothing to link: no objects were given".into());
    }
    let mut objs: Vec<Object> = Vec::new();
    for p in objects {
        objs.push(read(p)?);
    }

    // ---- lay the placed sections out, code first then data
    let headers_size = align(
        (0x40 + 0x40 + 4 + 20 + OPTIONAL_HEADER_SIZE as usize + 2 * SECTION_HEADER_SIZE) as u32,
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
    let image_size = align(data_rva + data_size.max(1), SECTION_ALIGNMENT);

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
    out.extend(2u16.to_le_bytes()); // two sections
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
    out.extend(data_size.to_le_bytes());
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
    for _ in 0..16 {
        out.extend(0u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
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

    std::fs::write(output, &out).map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "linked {} object(s) into {} - {} bytes, entry `{entry}` at {:#x}, \
text {} bytes, data {} bytes",
        objs.len(),
        output.display(),
        out.len(),
        IMAGE_BASE + u64::from(entry_rva),
        text_size,
        data_size
    );
    Ok(())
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
    }
}
