//! `runtime.pclntab` built from real objects, and the moduledata around it.
//!
//! [`crate::gopcln`] builds a pclntab from a list of functions somebody hands
//! it, and Go's own `debug/gosym` reads it back. This builds one from a laid
//! out program instead: the functions, their pc-value programs and their
//! garbage-collection maps all come out of the objects.
//!
//! ## Where a function's information actually lives
//!
//! Not in the symbol. A text symbol carries AUX RECORDS pointing at other
//! symbols, and those symbols' data is the information:
//!
//! ```text
//! AuxFuncInfo  1   args, locals, funcID, flag, start line, file list
//! AuxFuncdata  2   the garbage-collection maps, as addresses
//! AuxPcsp      7   stack pointer delta, as a pc-value program
//! AuxPcfile    8   file index
//! AuxPcline    9   line number
//! AuxPcdata   11   the per-function tables the runtime indexes
//! ```
//!
//! So building the table is a walk of aux records, and the pc-value programs
//! are copied out of other symbols' data rather than computed.
//!
//! ## What the runtime checks before anything else runs
//!
//! `moduledataverify1` runs in `schedinit`, before the scheduler, before
//! `main`. It checks the pcHeader's magic, `pad1`, `pad2`, `minLC` and
//! `ptrSize`, and then that **every ftab entry's `entryoff` is no greater
//! than the next one's**. An unsorted function table is not a wrong answer
//! later; it is a `throw` at start-up. That is why the ftab is sorted here
//! and asserted rather than assumed.

use crate::golayout::{Image, Region, SymId};
use crate::golink::{Program, Resolved};
use crate::gopcln;
use std::collections::BTreeMap;

/// Aux record kinds, from `cmd/internal/goobj/objfile.go`.
pub mod aux {
    /// The symbol's Go type.
    pub const GOTYPE: u8 = 0;
    /// Args, locals, funcID, flag, start line, file list.
    pub const FUNC_INFO: u8 = 1;
    /// A garbage-collection map.
    pub const FUNCDATA: u8 = 2;
    /// Stack pointer deltas.
    pub const PCSP: u8 = 7;
    /// File indices.
    pub const PCFILE: u8 = 8;
    /// Line numbers.
    pub const PCLINE: u8 = 9;
    /// Inlining tree positions.
    pub const PCINLINE: u8 = 10;
    /// A per-function table the runtime indexes.
    pub const PCDATA: u8 = 11;
}

/// What a text symbol's aux records said about it.
#[derive(Clone, Debug, Default)]
pub struct FuncInfo {
    /// In and out argument bytes.
    pub args: u32,
    /// Local variable bytes.
    pub locals: u32,
    /// The runtime's own id for a handful of special functions.
    pub func_id: u8,
    /// Flags the runtime reads, such as whether the frame is a topmost one.
    pub flag: u8,
    /// The line the declaration is on.
    pub start_line: i32,
    /// The pc-value program for stack pointer deltas.
    pub pcsp: Vec<u8>,
    /// The pc-value program for file indices.
    pub pcfile: Vec<u8>,
    /// The pc-value program for line numbers.
    pub pcline: Vec<u8>,
    /// The per-function tables, in order.
    pub pcdata: Vec<Vec<u8>>,
    /// The garbage-collection maps, as addresses in the image.
    pub funcdata: Vec<u64>,
}

/// Read the bytes of whatever a reference points at.
fn aux_data(p: &Program, img: &Image, from: usize, r: crate::goobj::SymRef) -> Option<Vec<u8>> {
    match p.resolve(from, r).ok()? {
        Resolved::Named { name, abi } => {
            let id = img.id_of_name.get(&(name, abi))?;
            crate::golayout::sym_of(p, *id).map(|s| s.data.clone())
        }
        Resolved::Anonymous {
            object,
            table,
            index,
        } => crate::golayout::sym_of(
            p,
            SymId {
                object,
                table,
                index,
            },
        )
        .map(|s| s.data.clone()),
        Resolved::Nothing => None,
    }
}

/// The address of whatever a reference points at.
fn aux_addr(p: &Program, img: &Image, from: usize, r: crate::goobj::SymRef) -> Option<u64> {
    match p.resolve(from, r).ok()? {
        Resolved::Named { name, abi } => img.by_name.get(&(name, abi)).copied(),
        Resolved::Anonymous {
            object,
            table,
            index,
        } => img
            .addr
            .get(&SymId {
                object,
                table,
                index,
            })
            .copied(),
        Resolved::Nothing => None,
    }
}

/// Gather one function's information out of its aux records.
pub fn func_info(p: &Program, img: &Image, id: SymId) -> FuncInfo {
    let mut fi = FuncInfo::default();
    let Some(s) = crate::golayout::sym_of(p, id) else {
        return fi;
    };
    for a in &s.aux {
        match a.kind {
            aux::FUNC_INFO => {
                if let Some(d) = aux_data(p, img, id.object, a.sym) {
                    // Args, Locals, FuncID, FuncFlag, two pad bytes, StartLine
                    // - the order `FuncInfo.Write` puts them in. The two pad
                    // bytes exist to bring StartLine onto a four-byte
                    // boundary, and a reader that leaves them out reads the
                    // line number out of the middle of two fields.
                    if d.len() >= 16 {
                        fi.args = u32::from_le_bytes(d[0..4].try_into().expect("4"));
                        fi.locals = u32::from_le_bytes(d[4..8].try_into().expect("4"));
                        fi.func_id = d[8];
                        fi.flag = d[9];
                        fi.start_line = i32::from_le_bytes(d[12..16].try_into().expect("4"));
                    }
                }
            }
            aux::PCSP => fi.pcsp = aux_data(p, img, id.object, a.sym).unwrap_or_default(),
            aux::PCFILE => fi.pcfile = aux_data(p, img, id.object, a.sym).unwrap_or_default(),
            aux::PCLINE => fi.pcline = aux_data(p, img, id.object, a.sym).unwrap_or_default(),
            aux::PCDATA => {
                fi.pcdata
                    .push(aux_data(p, img, id.object, a.sym).unwrap_or_default());
            }
            aux::FUNCDATA => {
                fi.funcdata
                    .push(aux_addr(p, img, id.object, a.sym).unwrap_or(0));
            }
            aux::GOTYPE | aux::PCINLINE => {}
            _ => {}
        }
    }
    fi
}

/// Where a function calls `runtime.deferreturn`, as an offset from its entry.
///
/// Zero where it does not call it, which is what `_func.deferreturn` means by
/// absent.
///
/// THE PANIC MACHINERY NEEDS THIS AND NOTHING ELSE DOES. A function with
/// open-coded defers has its deferred calls inlined into the body, and when a
/// panic unwinds through such a frame `initOpenCodedDefers` has to find the
/// `deferreturn` call to resume at. Written as zero, every panic in the
/// program - including the one reporting another fault - died with
/// `missing deferreturn` instead of the message it was carrying.
///
/// `computeDeferReturn` in `cmd/link/internal/ld/pcln.go` subtracts one on
/// x86-64 because the relocation covers bytes 1..5 of the five-byte call, so
/// the instruction starts a byte before the field.
fn deferreturn_off(p: &Program, id: SymId) -> u32 {
    let Some(s) = crate::golayout::sym_of(p, id) else {
        return 0;
    };
    for r in &s.relocs {
        if r.kind & !crate::golayout::rel::WEAK != crate::golayout::rel::CALL {
            continue;
        }
        if let Ok(Resolved::Named { name, abi }) = p.resolve(id.object, r.sym) {
            // ABIInternal: the only `runtime.deferreturn` a compiled call
            // reaches. The ABI0 wrapper is a different symbol.
            if name == "runtime.deferreturn" && abi == 1 {
                return (r.off as u32).saturating_sub(1);
            }
        }
    }
    0
}

/// A built table and where its pieces are.
pub struct Pclntab {
    /// The bytes.
    pub bytes: Vec<u8>,
    /// Offset of the function index within them.
    pub pcln_off: usize,
    /// Offset of the function name table.
    pub funcname_off: usize,
    /// Offset of the compilation-unit file index.
    pub cu_off: usize,
    /// Offset of the file name table.
    pub filetab_off: usize,
    /// Offset of the pc-value programs.
    pub pctab_off: usize,
    /// How many functions it describes.
    pub nfunc: usize,
    /// How many files.
    pub nfiles: usize,
    /// The lowest and highest function entry, as image addresses.
    pub minpc: u64,
    /// See [`Pclntab::minpc`].
    pub maxpc: u64,
}

/// Build the table from a laid out program.
pub fn build(p: &Program, img: &Image) -> Result<Pclntab, String> {
    // Every placed text symbol, in address order. The runtime binary-searches
    // this, so the order is the interface.
    let mut funcs: Vec<(u64, SymId, String, u64)> = img
        .placed
        .iter()
        .filter(|pl| pl.region == Region::Text && !pl.name.is_empty())
        .map(|pl| (pl.addr, pl.id, pl.name.clone(), pl.size))
        .collect();
    funcs.sort_by_key(|f| f.0);
    if funcs.is_empty() {
        return Err("no functions were placed, so there is nothing for the \
runtime to look a program counter up in"
            .into());
    }
    let text_start = img.bounds[&Region::Text].0;
    let minpc = funcs[0].0;
    let maxpc = funcs
        .last()
        .map(|f| f.0 + f.3)
        .expect("a non-empty list has a last");

    // ---- names
    let mut funcname: Vec<u8> = Vec::new();
    let mut name_off: BTreeMap<String, u32> = BTreeMap::new();
    for (_, _, name, _) in &funcs {
        if !name_off.contains_key(name) {
            name_off.insert(name.clone(), funcname.len() as u32);
            funcname.extend(name.as_bytes());
            funcname.push(0);
        }
    }

    // ---- files, and one cutab segment per object
    //
    // A file index in a pc-value program is local to its compilation unit, and
    // `cutab` is what turns it into a position in `filetab`. One segment per
    // object, and each function records where its own segment starts.
    let mut filetab: Vec<u8> = vec![0];
    let mut file_off: BTreeMap<String, u32> = BTreeMap::new();
    let mut cutab: Vec<u8> = Vec::new();
    let mut cu_of_object: BTreeMap<usize, u32> = BTreeMap::new();
    let mut nfiles = 0usize;
    for (oi, o) in p.objects.iter().enumerate() {
        cu_of_object.insert(oi, (cutab.len() / 4) as u32);
        for f in &o.files {
            let off = match file_off.get(f) {
                Some(v) => *v,
                None => {
                    let at = filetab.len() as u32;
                    filetab.extend(f.as_bytes());
                    filetab.push(0);
                    file_off.insert(f.clone(), at);
                    nfiles += 1;
                    at
                }
            };
            cutab.extend(off.to_le_bytes());
        }
    }

    // ---- the pc-value programs, one copy of each
    let mut pctab: Vec<u8> = vec![0];
    let mut prog_off: BTreeMap<Vec<u8>, u32> = BTreeMap::new();
    let mut intern = |pctab: &mut Vec<u8>, prog: &[u8]| -> u32 {
        if prog.is_empty() {
            return 0;
        }
        if let Some(v) = prog_off.get(prog) {
            return *v;
        }
        let at = pctab.len() as u32;
        pctab.extend(prog);
        prog_off.insert(prog.to_vec(), at);
        at
    };

    struct Built {
        entry_off: u32,
        name_off: u32,
        info: FuncInfo,
        pcsp: u32,
        pcfile: u32,
        pcln: u32,
        pcdata: Vec<u32>,
        /// Where this function calls `runtime.deferreturn`; see
        /// [`deferreturn_off`].
        deferreturn: u32,
        /// WHERE THIS FUNCTION'S OWN COMPILATION UNIT STARTS IN `cutab`.
        ///
        /// Every function got object zero's segment in the first version, so
        /// every file index was looked up in the runtime's file list: gosym
        /// read our table, found all 5,025 functions and reported `main.main`
        /// as living in `runtime/cgroup_linux.go`. A file index is local to
        /// its unit, so the unit has to travel with the function.
        cu_offset: u32,
    }
    let mut built: Vec<Built> = Vec::with_capacity(funcs.len());
    for (addr, id, name, _) in &funcs {
        let info = func_info(p, img, *id);
        let pcsp = intern(&mut pctab, &info.pcsp);
        let pcfile = intern(&mut pctab, &info.pcfile);
        let pcln = intern(&mut pctab, &info.pcline);
        let pcdata: Vec<u32> = info
            .pcdata
            .iter()
            .map(|d| intern(&mut pctab, d))
            .collect();
        built.push(Built {
            entry_off: (addr - text_start) as u32,
            name_off: name_off[name],
            info,
            pcsp,
            pcfile,
            pcln,
            pcdata,
            deferreturn: deferreturn_off(p, *id),
            cu_offset: cu_of_object.get(&id.object).copied().unwrap_or(0),
        });
    }

    // ---- lay the table out
    let align4 = |v: usize| (v + 3) & !3usize;
    let funcname_off = gopcln::HEADER_SIZE;
    let cu_off = align4(funcname_off + funcname.len());
    let filetab_off = cu_off + cutab.len();
    let pctab_off = filetab_off + filetab.len();
    let pcln_off = align4(pctab_off + pctab.len());
    let functab_len = (built.len() + 1) * 8;

    // Each `_func` is 44 bytes plus its pcdata and funcdata arrays, so the
    // offsets have to be computed before any of them is written.
    let mut func_offs: Vec<u32> = Vec::with_capacity(built.len());
    let mut funcs_len = 0usize;
    for b in &built {
        func_offs.push((functab_len + funcs_len) as u32);
        funcs_len += gopcln::FUNC_SIZE + b.pcdata.len() * 4 + b.info.funcdata.len() * 4;
        funcs_len = align4(funcs_len);
    }

    let mut out: Vec<u8> = Vec::new();
    out.extend(gopcln::MAGIC.to_le_bytes());
    out.push(0);
    out.push(0);
    out.push(gopcln::MIN_LC);
    out.push(gopcln::PTR_SIZE);
    out.extend((built.len() as u64).to_le_bytes());
    out.extend((nfiles as u64).to_le_bytes());
    // `textStart` is the address the entry offsets are measured from. Go's own
    // binary carries zero here and the runtime adds `moduledata.text`, so this
    // carries zero too and the offsets stay relative to the text.
    out.extend(0u64.to_le_bytes());
    out.extend((funcname_off as u64).to_le_bytes());
    out.extend((cu_off as u64).to_le_bytes());
    out.extend((filetab_off as u64).to_le_bytes());
    out.extend((pctab_off as u64).to_le_bytes());
    out.extend((pcln_off as u64).to_le_bytes());
    if out.len() != gopcln::HEADER_SIZE {
        return Err(format!(
            "the pcHeader came out {} bytes and the runtime's is {}",
            out.len(),
            gopcln::HEADER_SIZE
        ));
    }
    out.extend(&funcname);
    while out.len() < cu_off {
        out.push(0);
    }
    out.extend(&cutab);
    out.extend(&filetab);
    out.extend(&pctab);
    while out.len() < pcln_off {
        out.push(0);
    }

    // ---- the function index, then the `_func` structs
    for (b, off) in built.iter().zip(&func_offs) {
        out.extend(b.entry_off.to_le_bytes());
        out.extend(off.to_le_bytes());
    }
    // THE SENTINEL. `moduledataverify1` reads `ftab[nftab].entryoff` and the
    // comment in the runtime says so in as many words: it is legal, and it is
    // what bounds the last function.
    out.extend(((maxpc - text_start) as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());

    let funcs_base = out.len();
    for (b, off) in built.iter().zip(&func_offs) {
        while out.len() - pcln_off < *off as usize {
            out.push(0);
        }
        out.extend(b.entry_off.to_le_bytes());
        out.extend(b.name_off.to_le_bytes());
        out.extend(b.info.args.to_le_bytes());
        out.extend(b.deferreturn.to_le_bytes());
        out.extend(b.pcsp.to_le_bytes());
        out.extend(b.pcfile.to_le_bytes());
        out.extend(b.pcln.to_le_bytes());
        out.extend((b.pcdata.len() as u32).to_le_bytes());
        out.extend(b.cu_offset.to_le_bytes());
        out.extend(b.info.start_line.to_le_bytes());
        out.push(b.info.func_id);
        out.push(b.info.flag);
        out.push(0);
        out.push(b.info.funcdata.len() as u8);
        for v in &b.pcdata {
            out.extend(v.to_le_bytes());
        }
        // A funcdata entry is a 32-bit offset from `moduledata.gofunc` in a
        // modern Go binary. This writes the offset from the text, which is
        // what `gofunc` is set to below, so the two agree.
        for v in &b.info.funcdata {
            let off32 = if *v == 0 {
                u32::MAX
            } else {
                (*v - text_start) as u32
            };
            out.extend(off32.to_le_bytes());
        }
    }
    let _ = funcs_base;

    Ok(Pclntab {
        bytes: out,
        pcln_off,
        funcname_off,
        cu_off,
        filetab_off,
        pctab_off,
        nfunc: built.len(),
        nfiles,
        minpc,
        maxpc,
    })
}

/// Check the one invariant the runtime throws on.
///
/// `moduledataverify1` walks the function index and refuses a pair where the
/// earlier entry offset is greater than the later one. Checking it here means
/// the failure names the two functions instead of being a `throw` with a hex
/// number in a program that has not reached `main`.
pub fn verify(t: &Pclntab) -> Result<(), String> {
    for i in 0..t.nfunc {
        let a = u32::from_le_bytes(
            t.bytes[t.pcln_off + i * 8..t.pcln_off + i * 8 + 4]
                .try_into()
                .expect("4 bytes"),
        );
        let b = u32::from_le_bytes(
            t.bytes[t.pcln_off + (i + 1) * 8..t.pcln_off + (i + 1) * 8 + 4]
                .try_into()
                .expect("4 bytes"),
        );
        if a > b {
            return Err(format!(
                "function index entry {i} starts at {a:#x} and entry {} starts \
at {b:#x}. The runtime's moduledataverify1 refuses that before the scheduler \
starts, because it binary-searches this table",
                i + 1
            ));
        }
    }
    Ok(())
}

/// Report what was built.
pub fn report(p: &Program, img: &Image) -> Result<Pclntab, String> {
    let t = build(p, img)?;
    verify(&t)?;
    println!(
        "  pclntab: {} bytes, {} function(s), {} file(s)",
        t.bytes.len(),
        t.nfunc,
        t.nfiles
    );
    println!(
        "    funcname {} cutab {} filetab {} pctab {} functab {}",
        t.funcname_off, t.cu_off, t.filetab_off, t.pctab_off, t.pcln_off
    );
    println!(
        "    minpc {:#x} maxpc {:#x}, sorted and verified the way the runtime \
verifies it",
        t.minpc, t.maxpc
    );
    // Written out so Go's own debug/gosym can be asked whether it agrees,
    // which is the standard the hand-built table in crate::gopcln is held to.
    if let Ok(dest) = std::env::var("LIBRARIAN_PCLNTAB_OUT") {
        std::fs::write(&dest, &t.bytes).map_err(|e| format!("{dest}: {e}"))?;
        println!("    written to {dest} for debug/gosym to read");
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pad bytes in a FuncInfo are not optional: StartLine is at offset
    /// twelve because of them, and a reader that packs the fields reads a
    /// line number out of the middle of two other fields.
    #[test]
    fn the_start_line_is_at_offset_twelve() {
        // Args, Locals, FuncID, FuncFlag, pad, pad, StartLine
        let mut d = Vec::new();
        d.extend(8u32.to_le_bytes());
        d.extend(16u32.to_le_bytes());
        d.push(3);
        d.push(1);
        d.push(0);
        d.push(0);
        d.extend(4321i32.to_le_bytes());
        assert_eq!(d.len(), 16);
        assert_eq!(u32::from_le_bytes(d[0..4].try_into().expect("4")), 8);
        assert_eq!(u32::from_le_bytes(d[4..8].try_into().expect("4")), 16);
        assert_eq!(d[8], 3);
        assert_eq!(d[9], 1);
        assert_eq!(i32::from_le_bytes(d[12..16].try_into().expect("4")), 4321);
    }

    /// The aux kinds, pinned to the toolchain's own numbering.
    #[test]
    fn the_aux_kinds_are_gos_own_numbering() {
        assert_eq!(aux::GOTYPE, 0);
        assert_eq!(aux::FUNC_INFO, 1);
        assert_eq!(aux::FUNCDATA, 2);
        assert_eq!(aux::PCSP, 7);
        assert_eq!(aux::PCFILE, 8);
        assert_eq!(aux::PCLINE, 9);
        assert_eq!(aux::PCINLINE, 10);
        assert_eq!(aux::PCDATA, 11);
    }

    /// The verifier has to catch exactly what the runtime catches.
    #[test]
    fn an_unsorted_function_index_is_refused_the_way_the_runtime_refuses_it() {
        let mut t = Pclntab {
            bytes: vec![0u8; 64],
            pcln_off: 0,
            funcname_off: 0,
            cu_off: 0,
            filetab_off: 0,
            pctab_off: 0,
            nfunc: 2,
            nfiles: 0,
            minpc: 0,
            maxpc: 0,
        };
        // entry offsets 0x40, 0x10, 0x80 - the middle pair runs backwards.
        t.bytes[0..4].copy_from_slice(&0x40u32.to_le_bytes());
        t.bytes[8..12].copy_from_slice(&0x10u32.to_le_bytes());
        t.bytes[16..20].copy_from_slice(&0x80u32.to_le_bytes());
        let e = verify(&t).expect_err("out of order");
        assert!(e.contains("moduledataverify1"), "{e}");
        assert!(e.contains("0x40"), "{e}");
    }
}
