//! A Mach-O object writer, so that one protocol in the chain ends at Apple.
//!
//! G-43 OF THE GAP REGISTER IS WHAT THIS IS FOR, and the row said the plain
//! thing: no protocol in the chain ended in a Mach-O, so no Apple target
//! existed. The row also said what would NOT close it - the probe greps the
//! `stages` output for the word, so a protocol declared and empty would turn
//! it green while nothing had been built. This is the other way round: the
//! bytes first, and the protocol entry says exactly what the bytes are.
//!
//! ## What it writes, and from what
//!
//! [`crate::asm::assemble`] already produces an [`crate::asm::Assembled`] -
//! the laid-out section bytes, the symbols with their sections and offsets,
//! and the fixups in ELF's relocation numbering. [`crate::asm::object`] turns
//! that into an ELF object. THIS TURNS THE SAME THING INTO A MACH-O, which is
//! the whole reason it is a hundred-odd lines of container and not a second
//! assembler: the x86-64 instruction bytes are the same bytes on Darwin as on
//! Linux, and what differs is the box they travel in.
//!
//! An `MH_OBJECT` for `x86_64`: one `LC_SEGMENT_64` holding the sections, an
//! `LC_SYMTAB`, and an `LC_DYSYMTAB` saying where the three runs of symbols
//! are. That is what `clang -c` writes on a Mac and what `ld64` reads.
//!
//! ## The four places it is NOT a rename of the ELF writer
//!
//! A LEADING UNDERSCORE. Darwin's C symbol for `main` is `_main`. A Mach-O
//! whose symbols are spelled the way ELF spells them links against nothing.
//!
//! A SECTION IS A SEGMENT AND A NAME. `.text` is `__TEXT,__text`; `.rodata`
//! is `__TEXT,__const` and NOT `__DATA`, because it is read-only and the
//! segment is what carries the permission. A writer that put it in `__DATA`
//! would produce a program whose constants are writable.
//!
//! THE ADDEND LIVES IN THE INSTRUCTION. ELF keeps it in the relocation
//! (`.rela`); Mach-O keeps it in the four or eight bytes being relocated. So
//! every fixup's addend is written INTO the section bytes here, and nothing
//! in the relocation record carries it.
//!
//! AND PC-RELATIVE MEANS A DIFFERENT PLACE. ELF's `R_X86_64_PC32` is
//! relative to the FIELD; Mach-O's `X86_64_RELOC_SIGNED` is relative to the
//! END OF THE INSTRUCTION, which for a four-byte field is four bytes later.
//! The compiler writes `-4` as the ELF addend for exactly that distance, so
//! the stored value is the addend PLUS FOUR - and a writer that copied the
//! addend across would put every call and every global reference four bytes
//! off, which is the kind of wrong that links and crashes.
//!
//! ## What it does not do, by name
//!
//! NO EXECUTABLE AND NO DYLIB. This writes `MH_OBJECT` only. A Mach-O
//! executable needs `LC_MAIN`, `LC_LOAD_DYLINKER`, `LC_DYLD_INFO_ONLY` with
//! its own binding opcodes and a code signature that `dyld` on an Apple
//! Silicon machine will not run without - and none of that can be TESTED from
//! here, because there is no Mac on this bench. An object can be: it is
//! structural, and [`tests`] reads every one back.
//!
//! NO `arm64`. The cputype is `x86_64` because that is the instruction set
//! [`crate::cc::x86`] emits. An `arm64` Mach-O needs the code generator G-33
//! is about; when that exists this file takes a cputype argument and nothing
//! else here changes.
//!
//! NO DWARF. The debug sections are carried across - `__DWARF,__debug_info`
//! and the rest - because they are bytes and the container is the same shape.
//! What is NOT done is Apple's `.dSYM` bundle, which is a separate file a
//! linker builds afterwards.

use crate::asm::{Assembled, Sec};

/// `MH_MAGIC_64`.
const MAGIC: u32 = 0xFEED_FACF;
/// `CPU_TYPE_X86_64`: `CPU_TYPE_I386` with the 64-bit ABI bit.
const CPU_TYPE_X86_64: u32 = 7 | 0x0100_0000;
/// `CPU_SUBTYPE_X86_64_ALL`.
const CPU_SUBTYPE_ALL: u32 = 3;
/// `MH_OBJECT`.
const MH_OBJECT: u32 = 1;
/// `LC_SYMTAB`.
const LC_SYMTAB: u32 = 0x2;
/// `LC_DYSYMTAB`.
const LC_DYSYMTAB: u32 = 0xB;
/// `LC_SEGMENT_64`.
const LC_SEGMENT_64: u32 = 0x19;
/// `MH_SUBSECTIONS_VIA_SYMBOLS`: each symbol begins a subsection the linker
/// may drop on its own. Set because this compiler emits one function per
/// symbol with nothing falling through between them, which is the condition
/// the flag asserts - and without it `ld64 -dead_strip` keeps everything.
const MH_SUBSECTIONS_VIA_SYMBOLS: u32 = 0x2000;

/// `S_REGULAR`.
const S_REGULAR: u32 = 0x0;
/// `S_ZEROFILL`: the section has a size and no bytes in the file.
const S_ZEROFILL: u32 = 0x1;
/// `S_ATTR_PURE_INSTRUCTIONS | S_ATTR_SOME_INSTRUCTIONS`.
const CODE_ATTRS: u32 = 0x8000_0000 | 0x0000_0400;
/// `S_ATTR_DEBUG`.
const S_ATTR_DEBUG: u32 = 0x0200_0000;

/// `N_UNDF`, `N_SECT`, `N_TYPE` and `N_EXT` out of `<nlist.h>`.
const N_UNDF: u8 = 0x0;
const N_SECT: u8 = 0xE;
const N_EXT: u8 = 0x1;

/// Mach-O's `x86_64` relocation types.
const X86_64_RELOC_UNSIGNED: u8 = 0;
const X86_64_RELOC_SIGNED: u8 = 1;
const X86_64_RELOC_BRANCH: u8 = 2;
const X86_64_RELOC_GOT_LOAD: u8 = 3;

/// Which segment and section a [`Sec`] is, as Darwin spells it.
///
/// NOT DERIVED FROM THE ELF NAME. `.rodata` is `__TEXT,__const` and
/// `.gcc_except_table` is `__TEXT,__gcc_except_tab` - neither is the ELF name
/// with the punctuation changed, and a table that guessed would put
/// read-only data in a writable segment.
fn placed(s: Sec) -> (&'static str, &'static str, u32, u32) {
    // (segment, section, alignment as a power of two, flags)
    match s {
        Sec::Text => ("__TEXT", "__text", 4, S_REGULAR | CODE_ATTRS),
        Sec::Rodata => ("__TEXT", "__const", 4, S_REGULAR),
        Sec::Data => ("__DATA", "__data", 3, S_REGULAR),
        Sec::Bss => ("__DATA", "__bss", 3, S_ZEROFILL),
        Sec::DebugInfo => ("__DWARF", "__debug_info", 0, S_ATTR_DEBUG),
        Sec::DebugAbbrev => ("__DWARF", "__debug_abbrev", 0, S_ATTR_DEBUG),
        Sec::DebugLine => ("__DWARF", "__debug_line", 0, S_ATTR_DEBUG),
        Sec::DebugStr => ("__DWARF", "__debug_str", 0, S_ATTR_DEBUG),
        Sec::EhFrame => ("__TEXT", "__eh_frame", 3, S_REGULAR),
        Sec::GccExceptTable => ("__TEXT", "__gcc_except_tab", 2, S_REGULAR),
    }
}

/// The symbol name Darwin uses for a C name.
///
/// ONE UNDERSCORE, ALWAYS, and this is the whole of Darwin's name mangling
/// for C. It is applied to EVERY symbol including the undefined ones, because
/// the object has to ask the linker for `_printf` and not for `printf`.
fn darwin(name: &str) -> String {
    format!("_{name}")
}

/// Mach-O's relocation for an ELF one, with the constant that has to be
/// written into the field.
///
/// `None` for a relocation this does not translate, which is a REFUSAL and
/// not a skip: a dropped relocation is an object that links and reads the
/// wrong address, so [`object`] returns an error naming the number.
fn translate(kind: u32) -> Option<(u8, bool, u8)> {
    // (type, pc-relative, length as a power of two)
    match kind {
        // R_X86_64_64
        1 => Some((X86_64_RELOC_UNSIGNED, false, 3)),
        // R_X86_64_PC32
        2 => Some((X86_64_RELOC_SIGNED, true, 2)),
        // R_X86_64_PLT32: a call to a function that may be elsewhere. Mach-O
        // spells that BRANCH and has no separate PLT notion in an object.
        4 => Some((X86_64_RELOC_BRANCH, true, 2)),
        // R_X86_64_GOTPCREL
        9 => Some((X86_64_RELOC_GOT_LOAD, true, 2)),
        // R_X86_64_32 and R_X86_64_32S
        10 | 11 => Some((X86_64_RELOC_UNSIGNED, false, 2)),
        _ => None,
    }
}

/// One section, laid out.
struct Placed {
    sec: Sec,
    seg: &'static str,
    name: &'static str,
    align: u32,
    flags: u32,
    size: u64,
    /// Where its bytes start in the file; zero for `__bss`, which has none.
    offset: u64,
    /// Its address in the one segment, which an object numbers from zero.
    addr: u64,
    /// Where its relocations start in the file, and how many.
    reloff: u32,
    nreloc: u32,
}

/// Write an `MH_OBJECT` for `x86_64` from an assembled unit.
pub fn object(a: &Assembled) -> Result<Vec<u8>, String> {
    // SECTION BYTES FIRST, BECAUSE THE FIXUPS ARE WRITTEN INTO THEM. Mach-O
    // keeps no addend in the relocation record, so each one has to go into
    // the field - and that means a mutable copy of every section before any
    // offset is decided.
    let mut bytes: Vec<(Sec, Vec<u8>)> = Vec::new();
    for s in Sec::all() {
        let b = match s {
            Sec::Text => a.text.clone(),
            Sec::Rodata => a.rodata.clone(),
            Sec::Data => a.data.clone(),
            Sec::Bss => Vec::new(),
            Sec::DebugInfo => a.debug_info.clone(),
            Sec::DebugAbbrev => a.debug_abbrev.clone(),
            Sec::DebugLine => a.debug_line.clone(),
            Sec::DebugStr => a.debug_str.clone(),
            Sec::EhFrame => a.eh_frame.clone(),
            Sec::GccExceptTable => a.gcc_except_table.clone(),
        };
        bytes.push((s, b));
    }

    // WHICH SECTIONS EXIST AT ALL. An empty one is left out rather than
    // written with a zero size: `ld64` takes either, and an object listing
    // ten sections of which seven are empty is harder to read than the thing
    // `clang -c` writes.
    let present: Vec<Sec> = Sec::all()
        .into_iter()
        .filter(|s| {
            if *s == Sec::Bss {
                a.bss > 0
            } else {
                !bytes
                    .iter()
                    .find(|(k, _)| k == s)
                    .map(|(_, b)| b.is_empty())
                    .unwrap_or(true)
            }
        })
        .collect();

    // THE SYMBOL TABLE'S ORDER IS NOT OURS TO CHOOSE. `LC_DYSYMTAB` describes
    // the table as three RUNS - local, defined-external, undefined - so the
    // table has to be sorted that way before anything can index into it, and
    // the relocations index into it.
    let mut locals: Vec<&crate::asm::Sym> = Vec::new();
    let mut exts: Vec<&crate::asm::Sym> = Vec::new();
    let mut undefs: Vec<&crate::asm::Sym> = Vec::new();
    for s in &a.symbols {
        match (s.section, s.global) {
            (None, _) => undefs.push(s),
            (Some(_), true) => exts.push(s),
            (Some(_), false) => locals.push(s),
        }
    }
    let order: Vec<&crate::asm::Sym> = locals
        .iter()
        .chain(exts.iter())
        .chain(undefs.iter())
        .copied()
        .collect();
    let index: std::collections::HashMap<&str, u32> = order
        .iter()
        .enumerate()
        .map(|(i, s)| (s.name.as_str(), i as u32))
        .collect();

    // THE FIXUPS, TRANSLATED, AND THEIR ADDENDS WRITTEN INTO THE FIELDS.
    let mut relocs: std::collections::BTreeMap<Sec, Vec<[u8; 8]>> =
        std::collections::BTreeMap::new();
    for f in &a.fixups {
        let Some((ty, pcrel, len)) = translate(f.kind) else {
            return Err(format!(
                "relocation {} - ELF's numbering - has no Mach-O equivalent \
in this writer, and `{}` would be relocated to the wrong address if it were \
left out",
                f.kind, f.sym
            ));
        };
        let Some(symnum) = index.get(f.sym.as_str()).copied() else {
            return Err(format!(
                "`{}` is relocated against and is in no symbol table, so \
nothing in the object says what it is",
                f.sym
            ));
        };
        // THE STORED VALUE. Mach-O has no addend field, so it goes in the
        // bytes - and for a pc-relative one it is the ELF addend PLUS the
        // width of the field, because the two formats measure from different
        // ends of it. See the module header.
        let stored = if pcrel {
            f.addend + (1i64 << len)
        } else {
            f.addend
        };
        let Some((_, b)) = bytes.iter_mut().find(|(k, _)| *k == f.section) else {
            return Err(format!("a fixup names section {:?}, which is not written", f.section));
        };
        let width = 1usize << len;
        if f.at + width > b.len() {
            return Err(format!(
                "a fixup for `{}` sits at {} in {:?}, which holds {} bytes",
                f.sym,
                f.at,
                f.section,
                b.len()
            ));
        }
        let v = stored.to_le_bytes();
        b[f.at..f.at + width].copy_from_slice(&v[..width]);

        // `relocation_info`: the address, then a packed word.
        let packed: u32 = (symnum & 0x00FF_FFFF)
            | ((pcrel as u32) << 24)
            | ((len as u32) << 25)
            // r_extern: the symbol number is an index into the symbol table
            // rather than a section number. It always is here, because this
            // relocates against names and never against a section.
            | (1 << 27)
            | ((ty as u32) << 28);
        let mut rec = [0u8; 8];
        rec[..4].copy_from_slice(&(f.at as u32).to_le_bytes());
        rec[4..].copy_from_slice(&packed.to_le_bytes());
        relocs.entry(f.section).or_default().push(rec);
    }

    // THE LAYOUT. One `LC_SEGMENT_64` with `present.len()` sections, then
    // `LC_SYMTAB`, then `LC_DYSYMTAB`; then the section bytes, then the
    // relocations, then the symbol table, then the strings.
    const HEADER: u64 = 32;
    const SEGMENT_CMD: u64 = 72;
    const SECTION_64: u64 = 80;
    const SYMTAB_CMD: u64 = 24;
    const DYSYMTAB_CMD: u64 = 80;
    let sizeofcmds =
        SEGMENT_CMD + SECTION_64 * present.len() as u64 + SYMTAB_CMD + DYSYMTAB_CMD;
    let mut at = HEADER + sizeofcmds;

    let mut placed_all: Vec<Placed> = Vec::new();
    let mut addr = 0u64;
    for s in &present {
        let (seg, name, align, flags) = placed(*s);
        let size = if *s == Sec::Bss {
            a.bss
        } else {
            bytes.iter().find(|(k, _)| k == s).map(|(_, b)| b.len() as u64).unwrap_or(0)
        };
        let step = 1u64 << align;
        addr = (addr + step - 1) / step * step;
        let offset = if *s == Sec::Bss {
            0
        } else {
            at = (at + step - 1) / step * step;
            let o = at;
            at += size;
            o
        };
        placed_all.push(Placed {
            sec: *s,
            seg,
            name,
            align,
            flags,
            size,
            offset,
            addr,
            reloff: 0,
            nreloc: 0,
        });
        addr += size;
    }
    // THE RELOCATIONS, after every section's bytes, four-byte aligned.
    at = (at + 3) / 4 * 4;
    for p in placed_all.iter_mut() {
        let n = relocs.get(&p.sec).map(|v| v.len()).unwrap_or(0);
        if n == 0 {
            continue;
        }
        p.reloff = at as u32;
        p.nreloc = n as u32;
        at += (n * 8) as u64;
    }
    let symoff = {
        at = (at + 7) / 8 * 8;
        at
    };
    at += (order.len() * 16) as u64;
    let stroff = at;

    // THE STRING TABLE. Index zero is an empty string by convention, and a
    // symbol with `n_strx == 0` has no name.
    let mut strings: Vec<u8> = vec![0];
    let mut strx: Vec<u32> = Vec::with_capacity(order.len());
    for s in &order {
        strx.push(strings.len() as u32);
        strings.extend_from_slice(darwin(&s.name).as_bytes());
        strings.push(0);
    }
    let strsize = strings.len() as u64;

    // ---- and now the bytes ----
    let mut out: Vec<u8> = Vec::with_capacity((stroff + strsize) as usize);
    let mut w32 = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_le_bytes());
    w32(&mut out, MAGIC);
    w32(&mut out, CPU_TYPE_X86_64);
    w32(&mut out, CPU_SUBTYPE_ALL);
    w32(&mut out, MH_OBJECT);
    w32(&mut out, 3);
    w32(&mut out, sizeofcmds as u32);
    w32(&mut out, MH_SUBSECTIONS_VIA_SYMBOLS);
    w32(&mut out, 0);

    // LC_SEGMENT_64. An object's one segment has no name - `clang` writes
    // sixteen zero bytes there - and its address and file offset cover every
    // section in it.
    let vmsize = placed_all.last().map(|p| p.addr + p.size).unwrap_or(0);
    let fileoff = placed_all
        .iter()
        .find(|p| p.sec != Sec::Bss)
        .map(|p| p.offset)
        .unwrap_or(HEADER + sizeofcmds);
    let filesize = placed_all
        .iter()
        .filter(|p| p.sec != Sec::Bss)
        .map(|p| p.offset + p.size)
        .max()
        .unwrap_or(fileoff)
        - fileoff;
    w32(&mut out, LC_SEGMENT_64);
    w32(&mut out, SEGMENT_CMD as u32 + SECTION_64 as u32 * present.len() as u32);
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&vmsize.to_le_bytes());
    out.extend_from_slice(&fileoff.to_le_bytes());
    out.extend_from_slice(&filesize.to_le_bytes());
    // maxprot and initprot: read, write and execute. An object is not mapped,
    // and `clang` writes 7 for both.
    w32(&mut out, 7);
    w32(&mut out, 7);
    w32(&mut out, present.len() as u32);
    w32(&mut out, 0);

    for p in &placed_all {
        let mut name16 = [0u8; 16];
        name16[..p.name.len()].copy_from_slice(p.name.as_bytes());
        let mut seg16 = [0u8; 16];
        seg16[..p.seg.len()].copy_from_slice(p.seg.as_bytes());
        out.extend_from_slice(&name16);
        out.extend_from_slice(&seg16);
        out.extend_from_slice(&p.addr.to_le_bytes());
        out.extend_from_slice(&p.size.to_le_bytes());
        w32(&mut out, p.offset as u32);
        w32(&mut out, p.align);
        w32(&mut out, p.reloff);
        w32(&mut out, p.nreloc);
        w32(&mut out, p.flags);
        w32(&mut out, 0);
        w32(&mut out, 0);
        w32(&mut out, 0);
    }

    w32(&mut out, LC_SYMTAB);
    w32(&mut out, SYMTAB_CMD as u32);
    w32(&mut out, symoff as u32);
    w32(&mut out, order.len() as u32);
    w32(&mut out, stroff as u32);
    w32(&mut out, strsize as u32);

    w32(&mut out, LC_DYSYMTAB);
    w32(&mut out, DYSYMTAB_CMD as u32);
    w32(&mut out, 0);
    w32(&mut out, locals.len() as u32);
    w32(&mut out, locals.len() as u32);
    w32(&mut out, exts.len() as u32);
    w32(&mut out, (locals.len() + exts.len()) as u32);
    w32(&mut out, undefs.len() as u32);
    // No table of contents, no module table, no referenced-symbol table, no
    // indirect symbols, and no external or local relocations outside the
    // sections: all eight are a dylib's, and this writes an object.
    for _ in 0..12 {
        w32(&mut out, 0);
    }

    for p in &placed_all {
        if p.sec == Sec::Bss {
            continue;
        }
        while out.len() < p.offset as usize {
            out.push(0);
        }
        let b = bytes.iter().find(|(k, _)| *k == p.sec).map(|(_, b)| b).expect("laid out");
        out.extend_from_slice(b);
    }
    for p in &placed_all {
        if p.nreloc == 0 {
            continue;
        }
        while out.len() < p.reloff as usize {
            out.push(0);
        }
        for r in relocs.get(&p.sec).expect("counted") {
            out.extend_from_slice(r);
        }
    }
    while out.len() < symoff as usize {
        out.push(0);
    }
    for (i, s) in order.iter().enumerate() {
        w32(&mut out, strx[i]);
        let (n_type, n_sect, n_value) = match s.section {
            None => (N_UNDF | N_EXT, 0u8, 0u64),
            Some(sec) => {
                let (n, base) = placed_all
                    .iter()
                    .enumerate()
                    .find(|(_, p)| p.sec == sec)
                    .map(|(n, p)| (n as u8 + 1, p.addr))
                    .ok_or_else(|| {
                        format!(
                            "`{}` is defined in {:?}, which the object does not write",
                            s.name, sec
                        )
                    })?;
                let t = N_SECT | if s.global { N_EXT } else { 0 };
                (t, n, base + s.offset)
            }
        };
        out.push(n_type);
        out.push(n_sect);
        // `n_desc`. Zero: no weak definition, no reference flags, and no
        // `N_NO_DEAD_STRIP` - the subsections flag in the header is what says
        // a function may be dropped, and saying it twice differently would
        // be two answers to one question.
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&n_value.to_le_bytes());
    }
    while out.len() < stroff as usize {
        out.push(0);
    }
    out.extend_from_slice(&strings);
    Ok(out)
}

/// What [`read`] found, for a test or a reader that wants to check an object.
#[derive(Debug, PartialEq)]
pub struct Read {
    pub cputype: u32,
    pub filetype: u32,
    /// Segment, section, address, size and the bytes.
    pub sections: Vec<(String, String, u64, u64, Vec<u8>)>,
    /// Name, whether external, the one-based section number and the value.
    pub symbols: Vec<(String, bool, u8, u64)>,
    /// Section index, offset, symbol number, pc-relative, length, type.
    pub relocations: Vec<(usize, u32, u32, bool, u8, u8)>,
}

/// Read a Mach-O object back.
///
/// IT EXISTS FOR THE TESTS AND SAYS SO. There is no Mac on this bench, so
/// `otool -l` cannot be the thing that says the writer above is right - and a
/// writer checked only by itself is checked by nothing. This reader is
/// written from `<mach-o/loader.h>` and `<mach-o/nlist.h>` INDEPENDENTLY of
/// the writer: it walks the load commands rather than assuming their order,
/// it finds the symbol table from `LC_SYMTAB` rather than from a constant,
/// and it refuses a field it cannot make sense of. That is weaker evidence
/// than a Mac and much stronger than none.
pub fn read(b: &[u8]) -> Result<Read, String> {
    let u32_at = |o: usize| -> Result<u32, String> {
        b.get(o..o + 4)
            .map(|s| u32::from_le_bytes(s.try_into().expect("four")))
            .ok_or_else(|| format!("the file ends before offset {o}"))
    };
    let u64_at = |o: usize| -> Result<u64, String> {
        b.get(o..o + 8)
            .map(|s| u64::from_le_bytes(s.try_into().expect("eight")))
            .ok_or_else(|| format!("the file ends before offset {o}"))
    };
    let cstr = |o: usize, n: usize| -> String {
        let s = b.get(o..o + n).unwrap_or(&[]);
        let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
        String::from_utf8_lossy(&s[..end]).into_owned()
    };
    if u32_at(0)? != MAGIC {
        return Err("not a 64-bit little-endian Mach-O".into());
    }
    let cputype = u32_at(4)?;
    let filetype = u32_at(12)?;
    let ncmds = u32_at(16)?;
    let mut at = 32usize;
    let mut sections: Vec<(String, String, u64, u64, Vec<u8>)> = Vec::new();
    let mut relocations: Vec<(usize, u32, u32, bool, u8, u8)> = Vec::new();
    let mut symbols: Vec<(String, bool, u8, u64)> = Vec::new();
    for _ in 0..ncmds {
        let cmd = u32_at(at)?;
        let size = u32_at(at + 4)? as usize;
        if size < 8 {
            return Err(format!("a load command at {at} says it is {size} bytes"));
        }
        if cmd == LC_SEGMENT_64 {
            let nsects = u32_at(at + 64)? as usize;
            for i in 0..nsects {
                let s = at + 72 + i * 80;
                let name = cstr(s, 16);
                let seg = cstr(s + 16, 16);
                let addr = u64_at(s + 32)?;
                let sz = u64_at(s + 40)?;
                let off = u32_at(s + 48)? as usize;
                let reloff = u32_at(s + 56)? as usize;
                let nreloc = u32_at(s + 60)? as usize;
                let flags = u32_at(s + 64)?;
                let body = if flags & 0xFF == S_ZEROFILL {
                    Vec::new()
                } else {
                    b.get(off..off + sz as usize)
                        .ok_or_else(|| format!("{seg},{name} runs past the end of the file"))?
                        .to_vec()
                };
                let here = sections.len();
                sections.push((seg, name, addr, sz, body));
                for r in 0..nreloc {
                    let o = reloff + r * 8;
                    let address = u32_at(o)?;
                    let packed = u32_at(o + 4)?;
                    relocations.push((
                        here,
                        address,
                        packed & 0x00FF_FFFF,
                        (packed >> 24) & 1 == 1,
                        ((packed >> 25) & 3) as u8,
                        ((packed >> 28) & 0xF) as u8,
                    ));
                }
            }
        } else if cmd == LC_SYMTAB {
            let symoff = u32_at(at + 8)? as usize;
            let nsyms = u32_at(at + 12)? as usize;
            let stroff = u32_at(at + 16)? as usize;
            let strsize = u32_at(at + 20)? as usize;
            for i in 0..nsyms {
                let s = symoff + i * 16;
                let strx = u32_at(s)? as usize;
                if strx >= strsize {
                    return Err(format!("symbol {i} names a string past the table"));
                }
                let n_type = *b.get(s + 4).ok_or("a symbol runs past the end")?;
                let n_sect = *b.get(s + 5).ok_or("a symbol runs past the end")?;
                symbols.push((
                    cstr(stroff + strx, strsize - strx),
                    n_type & N_EXT == N_EXT,
                    n_sect,
                    u64_at(s + 8)?,
                ));
            }
        }
        at += size;
    }
    Ok(Read { cputype, filetype, sections, symbols, relocations })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asm;

    /// THE WHOLE POINT OF THE FILE, AS ONE TEST: a C program through this
    /// compiler's own assembler and out the other side as a Mach-O that reads
    /// back with the segments, the section names, the underscored symbols and
    /// the relocations Darwin uses.
    #[test]
    fn a_program_becomes_a_macho_object_that_reads_back() {
        let a = asm::assemble(
            "  .text\n  .globl main\n  .type main, @function\nmain:\n  \
push %rbp\n  mov %rsp, %rbp\n  lea msg(%rip), %rdi\n  call puts\n  \
mov $0, %eax\n  leave\n  ret\n  .size main, .-main\n  .section .rodata\nmsg:\n  \
.asciz \"hi\"\n",
        )
        .expect("our own assembler takes our own syntax");
        let o = object(&a).expect("a Mach-O object");
        let r = read(&o).expect("and it reads back");

        assert_eq!(r.cputype, CPU_TYPE_X86_64, "x86_64, which is what we emit");
        assert_eq!(r.filetype, MH_OBJECT, "an object and not an executable");

        // THE SECTION NAMES ARE DARWIN'S AND NOT ELF'S WITH THE DOT REMOVED.
        let names: Vec<(String, String)> =
            r.sections.iter().map(|(g, n, ..)| (g.clone(), n.clone())).collect();
        assert!(
            names.contains(&("__TEXT".into(), "__text".into())),
            "no __TEXT,__text: {names:?}"
        );
        assert!(
            names.contains(&("__TEXT".into(), "__const".into())),
            "read-only data belongs in __TEXT,__const and not in __DATA: {names:?}"
        );

        // THE UNDERSCORE. `main` is `_main` on Darwin, and an object without
        // it links against nothing.
        let syms: Vec<&str> = r.symbols.iter().map(|(n, ..)| n.as_str()).collect();
        assert!(syms.contains(&"_main"), "no _main: {syms:?}");
        assert!(syms.contains(&"_puts"), "no _puts: {syms:?}");
        assert!(!syms.contains(&"main"), "an unmangled name got through: {syms:?}");

        // `_puts` IS UNDEFINED AND EXTERNAL, `_main` IS DEFINED AND EXTERNAL.
        let puts = r.symbols.iter().find(|(n, ..)| n == "_puts").expect("there");
        assert_eq!(puts.2, 0, "an undefined symbol is in no section: {puts:?}");
        assert!(puts.1, "and it is external, or the linker is never asked: {puts:?}");
        let main = r.symbols.iter().find(|(n, ..)| n == "_main").expect("there");
        assert_eq!(main.2, 1, "_main is in the first section: {main:?}");
        assert!(main.1);

        // THE CALL IS A BRANCH AND THE STRING IS A SIGNED PC-RELATIVE LOAD,
        // which is the pair of types `clang -c` writes for this program.
        let types: Vec<u8> = r.relocations.iter().map(|t| t.5).collect();
        assert!(
            types.contains(&X86_64_RELOC_BRANCH),
            "the call to puts is not a BRANCH: {:?}",
            r.relocations
        );
        assert!(
            types.contains(&X86_64_RELOC_SIGNED),
            "the reference to msg is not a SIGNED: {:?}",
            r.relocations
        );
        for t in &r.relocations {
            assert!(t.3, "every relocation here is pc-relative: {t:?}");
            assert_eq!(t.4, 2, "and four bytes wide: {t:?}");
            assert!(
                (t.2 as usize) < r.symbols.len(),
                "a relocation indexes past the symbol table: {t:?}"
            );
        }
    }

    /// THE ADDEND IS FOUR MORE THAN ELF'S, AND THIS IS THE TEST THAT SAYS SO.
    ///
    /// The two formats measure a pc-relative displacement from different ends
    /// of the field, so a writer that copied the ELF addend across would be
    /// four bytes out on every call and every global - an object that links
    /// and jumps into the middle of the wrong instruction. Nothing else here
    /// would catch it.
    #[test]
    fn a_pc_relative_addend_moves_by_the_width_of_the_field() {
        let a = asm::assemble(
            "  .text\n  .globl f\nf:\n  call g\n  ret\n",
        )
        .expect("assembles");
        let elf_addend = a
            .fixups
            .iter()
            .find(|f| f.sym == "g")
            .map(|f| f.addend)
            .expect("a fixup for g");
        assert_eq!(elf_addend, -4, "the assembler's own addend for a call");
        let o = object(&a).expect("an object");
        let r = read(&o).expect("reads back");
        let (_, _, _, _, text) = r
            .sections
            .iter()
            .find(|(g, n, ..)| g == "__TEXT" && n == "__text")
            .expect("__TEXT,__text");
        // `call rel32` is five bytes: the opcode and four of displacement.
        let stored = i32::from_le_bytes(text[1..5].try_into().expect("four"));
        assert_eq!(
            stored, 0,
            "Mach-O measures from the end of the instruction, so an ELF \
addend of -4 is stored as 0; {stored} says the two were confused"
        );
    }

    /// A RELOCATION THIS WRITER CANNOT TRANSLATE IS A REFUSAL.
    ///
    /// The alternative is to drop it, and a dropped relocation is an object
    /// that links and reads the wrong address - which is the one failure a
    /// writer must never have, because nothing downstream can see it.
    #[test]
    fn a_relocation_with_no_mach_o_equivalent_is_refused_by_number() {
        let mut a = asm::Assembled { text: vec![0; 8], ..Default::default() };
        a.symbols.push(asm::Sym {
            name: "x".into(),
            section: None,
            offset: 0,
            global: true,
            function: false,
            object: false,
            size: 0,
        });
        a.fixups.push(asm::Fixup {
            section: Sec::Text,
            at: 0,
            sym: "x".into(),
            // R_X86_64_TLSGD, which is a thread-local model Mach-O spells
            // another way entirely.
            kind: 19,
            addend: 0,
        });
        let e = object(&a).expect_err("no equivalent");
        assert!(e.contains("19"), "the refusal must name the number: {e}");
        assert!(e.contains("wrong address"), "and say what dropping it would cost: {e}");
    }

    /// `__bss` CARRIES A SIZE AND NO BYTES, and the file must not grow by it.
    #[test]
    fn zero_filled_data_takes_no_room_in_the_file() {
        let a = asm::Assembled { text: vec![0x90; 16], bss: 4096, ..Default::default() };
        let o = object(&a).expect("an object");
        assert!(
            o.len() < 2048,
            "4 KiB of .bss put {} bytes in the file, so it was written out",
            o.len()
        );
        let r = read(&o).expect("reads back");
        let bss = r
            .sections
            .iter()
            .find(|(g, n, ..)| g == "__DATA" && n == "__bss")
            .expect("__DATA,__bss");
        assert_eq!(bss.3, 4096, "the size is still there: {bss:?}");
        assert!(bss.4.is_empty(), "and no bytes came with it: {bss:?}");
    }
}
