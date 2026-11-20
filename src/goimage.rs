//! The moduledata, the find-function table, and the executable.
//!
//! The last step. [`crate::golink`] resolves, [`crate::golayout`] places and
//! patches, [`crate::gomodule`] builds the pclntab, and this fills in the
//! struct the runtime reads before anything else runs and writes the file.
//!
//! ## The struct's size is a check, not a guess
//!
//! `runtime.firstmoduledata` is a symbol the runtime DEFINES, zeroed, and the
//! linker fills in. So its size is stated by the objects, and the field
//! offsets computed here can be checked against it: the real binary says
//! **568 bytes** and the layout below comes to 568. A field width wrong
//! anywhere would move everything after it, and the runtime would read a
//! length as a pointer.
//!
//! ## The find-function table
//!
//! `runtime.findfunc` turns a program counter into a function, and it does
//! not binary-search: it indexes a table of buckets, one per 4096 bytes of
//! text, each holding a starting function index and sixteen one-byte
//! sub-bucket deltas covering 256 bytes apiece. The deltas are bytes, which
//! is why `minfunc` is 16 - no 4096-byte span can hold more than 256
//! functions if every function is at least 16 bytes.

use crate::golayout::{Image, Region};
use crate::gomodule::Pclntab;
use std::path::Path;

/// The smallest a function can be, which is what makes a sub-bucket delta fit
/// in a byte.
pub const MIN_FUNC: u64 = 16;

/// How much text one bucket covers.
pub const PC_BUCKET_SIZE: u64 = 256 * MIN_FUNC;

/// How many sub-buckets a bucket has.
pub const N_SUB: usize = 16;

/// `runtime.firstmoduledata`'s size, as the objects state it.
pub const MODULEDATA_SIZE: usize = 568;

/// Field offsets in `moduledata`. A slice is a pointer, a length and a
/// capacity; a string is a pointer and a length; a bitvector is a length and
/// a pointer.
pub mod md {
    /// `pcHeader *pcHeader`
    pub const PC_HEADER: usize = 0;
    /// `funcnametab []byte`
    pub const FUNCNAMETAB: usize = 8;
    /// `cutab []uint32`
    pub const CUTAB: usize = 32;
    /// `filetab []byte`
    pub const FILETAB: usize = 56;
    /// `pctab []byte`
    pub const PCTAB: usize = 80;
    /// `pclntable []byte`
    pub const PCLNTABLE: usize = 104;
    /// `ftab []functab`
    pub const FTAB: usize = 128;
    /// `findfunctab uintptr`
    pub const FINDFUNCTAB: usize = 152;
    /// `minpc uintptr`
    pub const MINPC: usize = 160;
    /// `maxpc uintptr`
    pub const MAXPC: usize = 168;
    /// `text uintptr`
    pub const TEXT: usize = 176;
    /// `etext uintptr`
    pub const ETEXT: usize = 184;
    /// `noptrdata uintptr`
    pub const NOPTRDATA: usize = 192;
    /// `enoptrdata uintptr`
    pub const ENOPTRDATA: usize = 200;
    /// `data uintptr`
    pub const DATA: usize = 208;
    /// `edata uintptr`
    pub const EDATA: usize = 216;
    /// `bss uintptr`
    pub const BSS: usize = 224;
    /// `ebss uintptr`
    pub const EBSS: usize = 232;
    /// `noptrbss uintptr`
    pub const NOPTRBSS: usize = 240;
    /// `enoptrbss uintptr`
    pub const ENOPTRBSS: usize = 248;
    /// `covctrs uintptr`
    pub const COVCTRS: usize = 256;
    /// `ecovctrs uintptr`
    pub const ECOVCTRS: usize = 264;
    /// `end uintptr`
    pub const END: usize = 272;
    /// `gcdata uintptr`
    pub const GCDATA: usize = 280;
    /// `gcbss uintptr`
    pub const GCBSS: usize = 288;
    /// `types uintptr`
    pub const TYPES: usize = 296;
    /// `typedesclen uintptr`
    pub const TYPEDESCLEN: usize = 304;
    /// `etypes uintptr`
    pub const ETYPES: usize = 312;
    /// `itaboffset uintptr`
    pub const ITABOFFSET: usize = 320;
    /// `itabsize uintptr`
    pub const ITABSIZE: usize = 328;
    /// `rodata uintptr`
    pub const RODATA: usize = 336;
    /// `gofunc uintptr`
    pub const GOFUNC: usize = 344;
    /// `epclntab uintptr`
    pub const EPCLNTAB: usize = 352;
    /// `textsectmap []textsect`
    pub const TEXTSECTMAP: usize = 360;
    /// `ptab []ptabEntry`
    pub const PTAB: usize = 384;
    /// `pluginpath string`
    pub const PLUGINPATH: usize = 408;
    /// `pkghashes []modulehash`
    pub const PKGHASHES: usize = 424;
    /// `inittasks []*initTask`
    ///
    /// THE LIST OF PACKAGE INITIALISERS, WHICH THE LINKER BUILDS. Left at
    /// zero, `runtime.main` finds nothing to run: no package's `init`
    /// function and no global-variable initialiser executes, including the
    /// runtime's own. The program still starts, and `println(7)` still
    /// prints, because neither needs an initialised package - and then the
    /// first thing that does read an initialised global reads a zero and dies
    /// a long way from here.
    pub const INITTASKS: usize = 448;
    /// `modulename string`
    pub const MODULENAME: usize = 472;
    /// `hasmain uint8`
    pub const HASMAIN: usize = 512;
}

/// Build the find-function table for a text range and a list of entries.
///
/// `entries` are function entry addresses in increasing order.
pub fn findfunctab(text: u64, etext: u64, entries: &[u64]) -> Result<Vec<u8>, String> {
    if entries.is_empty() {
        return Err("no functions, so there is nothing to find".into());
    }
    let span = etext.saturating_sub(text);
    let nbucket = ((span + PC_BUCKET_SIZE - 1) / PC_BUCKET_SIZE).max(1) as usize;
    let sub_size = PC_BUCKET_SIZE / N_SUB as u64;
    let mut out: Vec<u8> = Vec::with_capacity(nbucket * (4 + N_SUB));

    // For each sub-bucket, the index of the last function starting at or
    // before it. `findfunc` adds the bucket's base index to the sub-bucket's
    // delta and then walks forward, so an index that is too low still finds
    // the function and one that is too high never does.
    let mut idx = 0usize;
    for b in 0..nbucket {
        let bucket_pc = text + b as u64 * PC_BUCKET_SIZE;
        while idx + 1 < entries.len() && entries[idx + 1] <= bucket_pc {
            idx += 1;
        }
        let base = idx;
        out.extend((base as u32).to_le_bytes());
        let mut sub = base;
        for j in 0..N_SUB {
            let sub_pc = bucket_pc + j as u64 * sub_size;
            while sub + 1 < entries.len() && entries[sub + 1] <= sub_pc {
                sub += 1;
            }
            let delta = sub - base;
            // THE DELTA IS ONE BYTE. It cannot overflow while every function
            // is at least `MIN_FUNC` bytes, and if it ever does the table is
            // silently wrong rather than malformed - so it is checked.
            let d = u8::try_from(delta).map_err(|_| {
                format!(
                    "bucket {b} sub-bucket {j} is {delta} functions past the \
bucket's base index, and the delta is one byte. That means more than 256 \
functions start inside {PC_BUCKET_SIZE} bytes of text, which cannot happen \
while the smallest function is {MIN_FUNC} bytes"
                )
            })?;
            out.push(d);
        }
    }
    Ok(out)
}

fn put64(buf: &mut [u8], at: usize, v: u64) -> Result<(), String> {
    let s = buf
        .get_mut(at..at + 8)
        .ok_or_else(|| format!("moduledata field at {at} is past the struct"))?;
    s.copy_from_slice(&v.to_le_bytes());
    Ok(())
}

/// Write a slice header: pointer, length, capacity.
fn put_slice(buf: &mut [u8], at: usize, ptr: u64, len: u64) -> Result<(), String> {
    put64(buf, at, ptr)?;
    put64(buf, at + 8, len)?;
    put64(buf, at + 16, len)
}

/// Write a string header: pointer and length.
fn put_string(buf: &mut [u8], at: usize, ptr: u64, len: u64) -> Result<(), String> {
    put64(buf, at, ptr)?;
    put64(buf, at + 8, len)
}

/// Everything the moduledata needs that is not in the image already.
pub struct Extras {
    /// Where the pclntab was placed.
    pub pclntab_at: u64,
    /// Where the find-function table was placed.
    pub findfunctab_at: u64,
    /// Where the module's name string was placed.
    pub modulename_at: u64,
    /// How long that string is.
    pub modulename_len: u64,
    /// Where the GC program for the writable data region was placed.
    ///
    /// NOT A SYMBOL TO LOOK UP. `runtime.gcdata` is made by the linker, so
    /// this used to be a lookup by that name in the image, which found
    /// nothing and wrote zero. `runtime.modulesinit` then handed address zero
    /// to `runGCProg` and the program died in the garbage collector before
    /// `main` existed. See [`crate::gogcprog`].
    pub gcdata_at: u64,
    /// Where the GC program for the zeroed-with-pointers region was placed.
    pub gcbss_at: u64,
    /// Where the program's init task list was placed.
    pub inittasks_at: u64,
    /// How many entries it has.
    pub inittasks_len: u64,
    /// Where the runtime package's own init task list was placed.
    pub runtime_inittasks_at: u64,
    /// How many entries that one has.
    pub runtime_inittasks_len: u64,
}

/// Fill `runtime.firstmoduledata` in place.
pub fn fill(img: &mut Image, t: &Pclntab, x: &Extras) -> Result<(), String> {
    let Some(&md_addr) = img.by_name.get(&("runtime.firstmoduledata".to_string(), 0)) else {
        return Err(
            "nothing defines `runtime.firstmoduledata`. It is a symbol the \
runtime declares and the linker fills in, so its absence means the runtime's \
own object was not among the inputs"
                .into(),
        );
    };
    // Which region holds it, and where in that region's bytes.
    let Some(pl) = img
        .placed
        .iter()
        .find(|p| p.name == "runtime.firstmoduledata")
    else {
        return Err("`runtime.firstmoduledata` has an address and no placement".into());
    };
    if pl.size as usize != MODULEDATA_SIZE {
        return Err(format!(
            "`runtime.firstmoduledata` is {} bytes and this linker writes {} \
fields totalling {MODULEDATA_SIZE}. A moduledata of a different shape means \
this Go version moved a field, and every offset after it would be wrong",
            pl.size, MODULEDATA_SIZE
        ));
    }
    let region = pl.region;
    let base = img.bounds[&region].0;
    let at = (md_addr - base) as usize;

    let bounds = img.bounds.clone();

    let Some(buf) = img.bytes.get_mut(&region) else {
        return Err("the region holding the moduledata carries no bytes".into());
    };
    let md = buf
        .get_mut(at..at + MODULEDATA_SIZE)
        .ok_or_else(|| "the moduledata runs past its region".to_string())?;

    let (text, etext) = bounds[&Region::Text];
    let (rodata, erodata) = bounds[&Region::RoData];
    let (noptrdata, enoptrdata) = bounds[&Region::NoPtrData];
    let (data, edata) = bounds[&Region::Data];
    let (bss, ebss) = bounds[&Region::Bss];
    let (noptrbss, enoptrbss) = bounds[&Region::NoPtrBss];

    put64(md, md::PC_HEADER, x.pclntab_at)?;
    put_slice(
        md,
        md::FUNCNAMETAB,
        x.pclntab_at + t.funcname_off as u64,
        (t.cu_off - t.funcname_off) as u64,
    )?;
    put_slice(
        md,
        md::CUTAB,
        x.pclntab_at + t.cu_off as u64,
        ((t.filetab_off - t.cu_off) / 4) as u64,
    )?;
    put_slice(
        md,
        md::FILETAB,
        x.pclntab_at + t.filetab_off as u64,
        (t.pctab_off - t.filetab_off) as u64,
    )?;
    put_slice(
        md,
        md::PCTAB,
        x.pclntab_at + t.pctab_off as u64,
        (t.pcln_off - t.pctab_off) as u64,
    )?;
    // `pclntable` is the whole table from the function index on, because the
    // `_func` structs are addressed as offsets into it.
    put_slice(
        md,
        md::PCLNTABLE,
        x.pclntab_at + t.pcln_off as u64,
        (t.bytes.len() - t.pcln_off) as u64,
    )?;
    // `ftab` has one entry per function PLUS the sentinel, and the runtime
    // reads `ftab[len-1]` deliberately.
    put_slice(
        md,
        md::FTAB,
        x.pclntab_at + t.pcln_off as u64,
        (t.nfunc + 1) as u64,
    )?;
    put64(md, md::FINDFUNCTAB, x.findfunctab_at)?;
    put64(md, md::MINPC, t.minpc)?;
    put64(md, md::MAXPC, t.maxpc)?;
    put64(md, md::TEXT, text)?;
    put64(md, md::ETEXT, etext)?;
    put64(md, md::NOPTRDATA, noptrdata)?;
    put64(md, md::ENOPTRDATA, enoptrdata)?;
    put64(md, md::DATA, data)?;
    put64(md, md::EDATA, edata)?;
    put64(md, md::BSS, bss)?;
    put64(md, md::EBSS, ebss)?;
    put64(md, md::NOPTRBSS, noptrbss)?;
    put64(md, md::ENOPTRBSS, enoptrbss)?;
    put64(md, md::COVCTRS, 0)?;
    put64(md, md::ECOVCTRS, 0)?;
    put64(md, md::END, enoptrbss)?;
    // THESE TWO ARE READ BEFORE ANYTHING ELSE RUNS, by `modulesinit`, and a
    // zero here is a null dereference inside `runGCProg` rather than a field
    // the runtime leaves alone.
    if x.gcdata_at == 0 || x.gcbss_at == 0 {
        return Err(
            "the moduledata's GC programs have no address. `runtime.gcdata` and `runtime.gcbss` are not symbols in any object - the linker builds them - and the runtime hands both to `runGCProg` during `modulesinit`, before the first line of the program runs"
                .into(),
        );
    }
    put64(md, md::GCDATA, x.gcdata_at)?;
    put64(md, md::GCBSS, x.gcbss_at)?;
    // Every type descriptor is in the read-only region, which is what the
    // runtime means by the type section.
    put64(md, md::TYPES, rodata)?;
    put64(md, md::TYPEDESCLEN, 0)?;
    put64(md, md::ETYPES, erodata)?;
    put64(md, md::ITABOFFSET, 0)?;
    put64(md, md::ITABSIZE, 0)?;
    put64(md, md::RODATA, rodata)?;
    // Funcdata offsets in the `_func` structs are measured from here, and
    // `crate::gomodule` writes them relative to the text, so the two agree.
    put64(md, md::GOFUNC, text)?;
    put64(md, md::EPCLNTAB, x.pclntab_at + t.bytes.len() as u64)?;
    put_slice(md, md::TEXTSECTMAP, 0, 0)?;
    put_slice(md, md::INITTASKS, x.inittasks_at, x.inittasks_len)?;
    put_string(md, md::MODULENAME, x.modulename_at, x.modulename_len)?;
    md[md::HASMAIN] = 1;

    // THE LIST OF MODULES IS A LIST, AND SOMETHING HAS TO POINT AT ITS END.
    //
    // `runtime.main` reads `lastmoduledatap` before its loop over the
    // modules and stops when it reaches it. Zero is not a module, so the
    // loop ran off the end of a one-element list and faulted inside
    // `runtime.main` itself. `cmd/link` writes this in `symtab.go`, two lines
    // after it sizes the moduledata.
    write_pointer(img, "runtime.lastmoduledatap", md_addr)?;

    // THE RUNTIME'S OWN INIT LIST IS A SLICE HEADER, NOT A MODULEDATA FIELD.
    // `runtime.main` runs it before the module lists, so it is a separate
    // symbol the linker overwrites - `inittask.go` does it in six lines.
    write_slice_header(
        img,
        "runtime.runtime_inittasks",
        x.runtime_inittasks_at,
        x.runtime_inittasks_len,
    )?;
    Ok(())
}

/// Write a three-word slice header into a symbol the linker owns.
fn write_slice_header(
    img: &mut Image,
    name: &str,
    ptr: u64,
    len: u64,
) -> Result<(), String> {
    let (region, at) = own(img, name, 24)?;
    let base = img.bounds[&region].0;
    let Some(buf) = img.bytes.get_mut(&region) else {
        return Err(format!(
            "`{name}` is in {region:?}, which carries no bytes in the file"
        ));
    };
    let _ = base;
    let s = buf
        .get_mut(at..at + 24)
        .ok_or_else(|| format!("`{name}` runs past its region"))?;
    s[..8].copy_from_slice(&ptr.to_le_bytes());
    s[8..16].copy_from_slice(&len.to_le_bytes());
    s[16..24].copy_from_slice(&len.to_le_bytes());
    Ok(())
}

/// Which region a linker-owned symbol is in and where in that region's bytes.
fn own(img: &Image, name: &str, need: u64) -> Result<(Region, usize), String> {
    let Some(&addr) = img.by_name.get(&(name.to_string(), 0)) else {
        return Err(format!(
            "nothing defines `{name}`. It is a symbol the runtime declares \
and the linker fills in, so its absence means the runtime's own object was \
not among the inputs"
        ));
    };
    let Some(pl) = img.placed.iter().find(|p| p.name == name) else {
        return Err(format!("`{name}` has an address and no placement"));
    };
    if pl.size < need {
        return Err(format!(
            "`{name}` is {} byte(s) and this writes {need}",
            pl.size
        ));
    }
    let base = img.bounds[&pl.region].0;
    Ok((pl.region, (addr - base) as usize))
}

/// Write an address into a pointer-sized symbol the linker owns.
///
/// Refused rather than skipped when the symbol is not there or is in a region
/// that carries no bytes, because either case means a pointer the runtime
/// reads would stay zero.
fn write_pointer(img: &mut Image, name: &str, value: u64) -> Result<(), String> {
    let (region, at) = own(img, name, 8)?;
    let Some(buf) = img.bytes.get_mut(&region) else {
        return Err(format!(
            "`{name}` is in {region:?}, which carries no bytes in the file, \
so a value written into it would not be in the image. See \
`crate::golayout::LINKER_FILLS`"
        ));
    };
    let s = buf
        .get_mut(at..at + 8)
        .ok_or_else(|| format!("`{name}` runs past its region"))?;
    s.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

/// Write the image as an ELF executable.
pub fn emit(img: &Image, entry: u64, out: &Path) -> Result<usize, String> {
    const PAGE: u64 = 0x1000;
    let (text, etext) = img.bounds[&Region::Text];
    let (_, enoptrbss) = img.bounds[&Region::NoPtrBss];

    // One read-execute segment for the text, one read-write for everything
    // after it. The zeroed regions are in the second segment's memory size
    // and not its file size, which is what `.bss` means.
    let file_regions = [
        Region::Text,
        Region::RoData,
        Region::NoPtrData,
        Region::Data,
    ];
    let rw_start = img.bounds[&Region::RoData].0;
    let rw_file_end = img.bounds[&Region::Data].1;

    let ehsize = 64usize;
    let phentsize = 56usize;
    // THREE SEGMENTS: the text, the writable data, and the tables this linker
    // made. The tables are read-only and live past the end of the program,
    // so they cannot share either of the other two.
    let phnum = 3usize;
    let headers = ehsize + phnum * phentsize;
    let text_off = PAGE as usize;
    let text_size = (etext - text) as usize;
    let rw_off = text_off + ((text_size as u64 + PAGE - 1) / PAGE * PAGE) as usize;
    let rw_filesz = (rw_file_end - rw_start) as usize;
    let rw_memsz = (enoptrbss - rw_start) as usize;

    let mut out_bytes: Vec<u8> = Vec::new();
    out_bytes.extend([0x7f, b'E', b'L', b'F', 2, 1, 1, 0]);
    out_bytes.extend([0u8; 8]);
    out_bytes.extend(2u16.to_le_bytes()); // ET_EXEC
    out_bytes.extend(0x3eu16.to_le_bytes()); // x86-64
    out_bytes.extend(1u32.to_le_bytes());
    out_bytes.extend(entry.to_le_bytes());
    out_bytes.extend((ehsize as u64).to_le_bytes()); // program headers follow
    out_bytes.extend(0u64.to_le_bytes()); // no section headers
    out_bytes.extend(0u32.to_le_bytes());
    out_bytes.extend((ehsize as u16).to_le_bytes());
    out_bytes.extend((phentsize as u16).to_le_bytes());
    out_bytes.extend((phnum as u16).to_le_bytes());
    out_bytes.extend(0u16.to_le_bytes());
    out_bytes.extend(0u16.to_le_bytes());
    out_bytes.extend(0u16.to_le_bytes());
    if out_bytes.len() != ehsize {
        return Err(format!(
            "the ELF header came out {} bytes and it is {ehsize}",
            out_bytes.len()
        ));
    }

    let mut ph = |p_flags: u32, off: u64, vaddr: u64, filesz: u64, memsz: u64| {
        out_bytes.extend(1u32.to_le_bytes()); // PT_LOAD
        out_bytes.extend(p_flags.to_le_bytes());
        out_bytes.extend(off.to_le_bytes());
        out_bytes.extend(vaddr.to_le_bytes());
        out_bytes.extend(vaddr.to_le_bytes());
        out_bytes.extend(filesz.to_le_bytes());
        out_bytes.extend(memsz.to_le_bytes());
        out_bytes.extend(PAGE.to_le_bytes());
    };
    let (tables_start, tables_end) = img.bounds[&Region::LinkerTables];
    let tables_size = (tables_end - tables_start) as usize;
    let tables_off = rw_off + ((rw_filesz as u64 + PAGE - 1) / PAGE * PAGE) as usize;

    ph(5, text_off as u64, text, text_size as u64, text_size as u64);
    ph(
        6,
        rw_off as u64,
        rw_start,
        rw_filesz as u64,
        rw_memsz as u64,
    );
    ph(
        4,
        tables_off as u64,
        tables_start,
        tables_size as u64,
        tables_size as u64,
    );
    let _ = headers;

    while out_bytes.len() < text_off {
        out_bytes.push(0);
    }
    out_bytes.extend(img.bytes.get(&Region::Text).map(|v| v.as_slice()).unwrap_or(&[]));
    while out_bytes.len() < rw_off {
        out_bytes.push(0);
    }
    // The writable segment's regions in order, each padded to its own start.
    for r in &file_regions[1..] {
        let (start, _) = img.bounds[r];
        let want = rw_off + (start - rw_start) as usize;
        while out_bytes.len() < want {
            out_bytes.push(0);
        }
        out_bytes.extend(img.bytes.get(r).map(|v| v.as_slice()).unwrap_or(&[]));
    }
    while out_bytes.len() < tables_off {
        out_bytes.push(0);
    }
    out_bytes.extend(
        img.bytes
            .get(&Region::LinkerTables)
            .map(|v| v.as_slice())
            .unwrap_or(&[]),
    );
    std::fs::write(out, &out_bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perm = std::fs::metadata(out)
            .map_err(|e| format!("{}: {e}", out.display()))?
            .permissions();
        perm.set_mode(0o755);
        std::fs::set_permissions(out, perm).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    Ok(out_bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The field offsets have to total what the objects say the struct is.
    #[test]
    fn the_layout_totals_what_the_runtime_declares() {
        // The last field this writes is `hasmain`, and the struct continues
        // past it with `bad`, padding, two bitvectors, a map and a pointer.
        assert_eq!(md::HASMAIN, 512);
        assert_eq!(MODULEDATA_SIZE, 568);
        assert_eq!(md::MODULENAME + 16, 488, "a string is a pointer and a length");
        assert_eq!(md::TEXTSECTMAP + 24, 384, "a slice is three words");
        assert_eq!(md::FTAB + 24, md::FINDFUNCTAB);
        assert_eq!(md::PC_HEADER + 8, md::FUNCNAMETAB);
    }

    /// One bucket per 4096 bytes of text, sixteen sub-buckets each.
    #[test]
    fn the_find_table_has_a_bucket_for_every_four_kilobytes() {
        let text = 0x401000u64;
        let entries: Vec<u64> = (0..300).map(|i| text + i * 32).collect();
        let etext = text + 300 * 32;
        let t = findfunctab(text, etext, &entries).expect("a table");
        let span = etext - text;
        let nbucket = ((span + PC_BUCKET_SIZE - 1) / PC_BUCKET_SIZE) as usize;
        assert_eq!(t.len(), nbucket * (4 + N_SUB));
        assert_eq!(PC_BUCKET_SIZE, 4096);
        // The first bucket starts at function zero.
        assert_eq!(u32::from_le_bytes(t[0..4].try_into().expect("4")), 0);
    }

    /// A sub-bucket delta is one byte, and that only holds while functions
    /// are at least sixteen bytes apart.
    #[test]
    fn a_bucket_too_crowded_for_a_one_byte_delta_is_refused() {
        let text = 0x1000u64;
        // 600 functions in one 4096-byte bucket: four bytes apart.
        let entries: Vec<u64> = (0..600).map(|i| text + i * 4).collect();
        let e = findfunctab(text, text + 4096, &entries).expect_err("too crowded");
        assert!(e.contains("one byte"), "{e}");
        assert!(e.contains("256"), "{e}");
    }

    #[test]
    fn a_program_with_no_functions_is_refused() {
        let e = findfunctab(0x1000, 0x2000, &[]).expect_err("nothing to find");
        assert!(e.contains("nothing to find"), "{e}");
    }
}
