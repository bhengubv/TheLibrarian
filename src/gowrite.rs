//! Writing Go's own object format - the other half of [`crate::goobj`].
//!
//! [`crate::goobj`] reads the format; this writes it, and the two share the
//! block numbering, the record sizes and the constants rather than keeping
//! two descriptions of one layout.
//!
//! ## Why a writer at all
//!
//! G-48 said "nothing here writes a Go object: `emit go` goes through
//! crate::x64 to an executable, so what we compile cannot enter a `go
//! build`". That is the gap this closes. What `go tool compile -o x.a`
//! produces is an `ar` archive with two members - `__.PKGDEF`, the export
//! data another compilation reads, and `_go_.o`, the object - and the Go
//! linker reads the second one. So does this.
//!
//! ## Measured, not described
//!
//! Every choice here was read out of an object `go tool compile` produced on
//! this machine and then handed BACK to `go tool link`, which is the only
//! judge that matters: a file the reader likes and the linker refuses is not
//! an object. What the control settled, in the order it cost time:
//!
//! - **The preamble's first line has to match the linker's own, exactly.**
//!   Not the format revision, not the release - the whole string, down to
//!   the `X:` list of enabled experiments. `go tool link` compares it as
//!   text and says `linked object header mismatch` on a difference of one
//!   character. `go tool compile -V=full` does NOT print it (it prints
//!   `compile version go1.27.3` and stops), so [`HEADER`] is the string
//!   measured here and `--go-header` is how another toolchain is named.
//! - **A metadata symbol carries no name.** Giving the function's `FuncInfo`
//!   a name of its own made it a global data symbol, and the collector then
//!   wanted a Go type for it: `missing Go type information for global symbol
//!   main..funcinfo: size 28`. Go's own objects leave all of that unnamed,
//!   and the aux records find it by index.
//! - **A text symbol must carry DWARF.** With no `AuxDwarfInfo` the linker
//!   PANICS - `trying to get oreader for invalid sym 0`, inside
//!   `writedebugaddr` - rather than linking a binary without debug
//!   information. `-dwarf=false` does not change what the compiler writes
//!   either, so the function DIE and its line program are not optional.
//! - **A runtime function can be referenced BY NAME.** Go's own compiler
//!   reaches `runtime.printstring` through the builtin index - entry 36 of
//!   [`crate::gobuiltins`] - and that index moves with the release. A
//!   `PkgIdxNone` reference carrying the name resolves to the same symbol
//!   and does not, so that is what this writes.
//!
//! ## What this does NOT write
//!
//! No `Hashed64Defs` and no `HashedDefs`: Go's content-addressed symbols are
//! keyed on a hash of their own contents, which is how two packages share
//! one `gclocals` bitmap, and this writes every symbol as a definition of
//! its own package instead. Nothing is lost but the sharing. No `Autolib`
//! entries either, because an object that imports nothing has no
//! fingerprints to carry - which is also why the fingerprint in the header
//! is zero.

use crate::goobj::{self, blk, pkg, SymRef, HEADER_SIZE, NBLK};

/// The toolchain the header names.
pub const TOOLCHAIN: &str = "go1.27.3";

/// The architecture, and the only one this writes code for.
pub const ARCH: &str = "amd64";

/// The build configuration the header carries after the version.
///
/// MEASURED, AND NOT DERIVABLE FROM THE TOOLCHAIN. `go tool compile -V=full`
/// prints `compile version go1.27.3` and stops; the `X:` list is the
/// EXPERIMENTS the release enables by default, which is a constant inside
/// the toolchain rather than something it will tell you. This is the string
/// both Go installations on this machine wrote on 2026-12-06 - the Windows
/// one and the Linux one in the distro, which differ in the first word of
/// the header and in nothing else.
pub const FLAGS: &str = "GOAMD64=v1 X:regabiwrappers,regabiargs,dwarf5,jsonv2,greenteagc,randomizedheapbase64,sizespecializedmalloc";

/// The first line of the preamble, for a target operating system.
///
/// IT IS A TARGET RATHER THAN A DECORATION. `cmd/link` holds the string it
/// expects and compares ours against it as text - `linked object header
/// mismatch`, on a difference of one character - so the operating system in
/// it is as much a part of the target as the architecture is. The Windows
/// linker here wants `windows` and the Linux one in the distro wants
/// `linux`, and that one word is the whole difference between them.
pub fn header(os: &str) -> String {
    format!("go object {os} {ARCH} {TOOLCHAIN} {FLAGS}")
}

/// The operating system this compiler is running on, which is the target
/// nothing else names.
pub fn host_os() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

/// Go's symbol kinds, from `cmd/internal/objabi/symkind.go`.
pub mod kind {
    /// A function.
    pub const TEXT: u8 = 1;
    /// Read-only data: strings, pc-value tables, pointer maps.
    pub const RODATA: u8 = 3;
    /// Data the collector does not scan.
    pub const NOPTRDATA: u8 = 5;
    /// Ordinary data.
    pub const DATA: u8 = 7;
    /// A compilation unit's own DWARF strings.
    pub const DWARFCUINFO: u8 = 12;
    /// A function's DWARF DIE.
    pub const DWARFFCN: u8 = 14;
    /// A function's DWARF line-number program.
    pub const DWARFLINES: u8 = 20;
    /// Windows unwind information.
    pub const SEHUNWINDINFO: u8 = 25;
}

/// `Sym.Flag`, from `cmd/internal/goobj/objfile.go`.
pub mod flag {
    /// More than one object may define it; the linker keeps one.
    pub const DUPOK: u8 = 1;
    /// Not visible outside this object.
    pub const LOCAL: u8 = 2;
}

/// `Sym.Flag2`.
pub mod flag2 {
    /// Reached from elsewhere by `//go:linkname`, which is how the runtime
    /// starts `main.main`.
    pub const LINKNAME: u8 = 1 << 4;
}

/// Aux record kinds, in the order `cmd/internal/goobj` numbers them.
pub mod aux {
    /// The symbol's Go type.
    pub const GOTYPE: u8 = 0;
    /// The function's [`super::FuncInfo`].
    pub const FUNCINFO: u8 = 1;
    /// One of the function's funcdata tables, in index order.
    pub const FUNCDATA: u8 = 2;
    /// Its DWARF DIE.
    pub const DWARFINFO: u8 = 3;
    /// Its DWARF location list.
    pub const DWARFLOC: u8 = 4;
    /// Its DWARF ranges.
    pub const DWARFRANGES: u8 = 5;
    /// Its DWARF line-number program.
    pub const DWARFLINES: u8 = 6;
    /// The stack-pointer-delta table.
    pub const PCSP: u8 = 7;
    /// The file-index table.
    pub const PCFILE: u8 = 8;
    /// The line-number table.
    pub const PCLINE: u8 = 9;
    /// The inlining-tree-index table.
    pub const PCINLINE: u8 = 10;
    /// One of the function's pcdata tables, in index order.
    pub const PCDATA: u8 = 11;
    /// Windows unwind information.
    pub const SEHUNWINDINFO: u8 = 14;
}

/// The relocation kinds this writes, from `cmd/internal/objabi/reloctype.go`.
pub mod rel {
    /// The symbol's address, eight bytes.
    pub const ADDR: u16 = 1;
    /// A `call` displacement.
    pub const CALL: u16 = 7;
    /// A displacement from the end of the instruction.
    pub const PCREL: u16 = 14;
    /// A one-byte index into the DWARF text-address table. DWARF 5.
    pub const DWTXTADDR_U1: u16 = 103;
}

/// The pcdata table indices, from `internal/abi/symtab.go`.
pub mod pcdata {
    /// Whether an instruction may be preempted asynchronously.
    pub const UNSAFE_POINT: usize = 0;
    /// Which of the function's stack maps applies.
    pub const STACK_MAP_INDEX: usize = 1;
}

/// Values the [`pcdata::UNSAFE_POINT`] table carries.
pub mod unsafepoint {
    /// Safe to preempt here.
    pub const SAFE: i32 = -1;
    /// Not safe to preempt here.
    pub const UNSAFE: i32 = -2;
}

/// One symbol to write.
#[derive(Clone, Debug)]
pub struct Symbol {
    /// The name, or empty for the metadata symbols that carry none.
    pub name: String,
    /// Which calling convention: 0 for ABI0, 1 for ABIInternal.
    pub abi: u16,
    /// One of [`kind`].
    pub kind: u8,
    /// A mask of [`flag`].
    pub flag: u8,
    /// A mask of [`flag2`].
    pub flag2: u8,
    /// The size the linker records, which is the data's length except for a
    /// DWARF unit-info symbol, where Go stores zero.
    pub size: u32,
    /// Required alignment, or zero for none.
    pub align: u32,
    /// The bytes.
    pub data: Vec<u8>,
    /// Patches to apply to them.
    pub relocs: Vec<goobj::Reloc>,
    /// What hangs off it.
    pub aux: Vec<goobj::Aux>,
}

impl Symbol {
    /// A symbol with a name, a kind and its bytes, and nothing else set.
    pub fn new(name: &str, kind: u8, data: Vec<u8>) -> Symbol {
        Symbol {
            name: name.to_string(),
            abi: 0,
            kind,
            flag: 0,
            flag2: 0,
            size: data.len() as u32,
            align: 0,
            data,
            relocs: Vec::new(),
            aux: Vec::new(),
        }
    }

    /// The same, with no name: what every per-function metadata symbol is.
    pub fn unnamed(kind: u8, data: Vec<u8>) -> Symbol {
        Symbol::new("", kind, data)
    }

    /// With an alignment.
    pub fn aligned(mut self, align: u32) -> Symbol {
        self.align = align;
        self
    }

    /// With flags.
    pub fn flagged(mut self, flag: u8) -> Symbol {
        self.flag = flag;
        self
    }
}

/// A function's `FuncInfo`, which is a symbol of its own.
///
/// The layout is `cmd/internal/goobj/funcinfo.go`'s `Write`: two `uint32`s,
/// two bytes, two pad bytes, the start line, then a counted list of file
/// indices and a counted list of inlining-tree nodes. 28 bytes for a
/// function on one file with no inlining, which is what the control measured.
#[derive(Clone, Debug)]
pub struct FuncInfo {
    /// Bytes of arguments.
    pub args: u32,
    /// Bytes of frame, the saved frame pointer included.
    pub locals: u32,
    /// `abi.FuncID`; 0 for an ordinary function.
    pub func_id: u8,
    /// `abi.FuncFlag`.
    pub func_flag: u8,
    /// The line the function starts on.
    pub start_line: i32,
    /// Indices into the object's own file list.
    pub files: Vec<u32>,
}

impl FuncInfo {
    /// The bytes.
    pub fn bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(28);
        b.extend(self.args.to_le_bytes());
        b.extend(self.locals.to_le_bytes());
        b.push(self.func_id);
        b.push(self.func_flag);
        b.push(0);
        b.push(0);
        b.extend(self.start_line.to_le_bytes());
        b.extend((self.files.len() as u32).to_le_bytes());
        for f in &self.files {
            b.extend(f.to_le_bytes());
        }
        // No inlining tree, and the count is written rather than left out:
        // the reader takes the number after the file list as the node count.
        b.extend(0u32.to_le_bytes());
        b
    }
}

/// One object to write.
#[derive(Clone, Debug)]
pub struct Object {
    /// The preamble's first line. [`HEADER`] unless a caller names another.
    pub header: String,
    /// The package this object is, which lives on the preamble's second line
    /// and nowhere in the binary header.
    pub package: String,
    /// Source files, in the order a file index counts them.
    pub files: Vec<String>,
    /// What this object defines.
    pub defs: Vec<Symbol>,
    /// Symbols it references and does not define, by name.
    pub nonpkgrefs: Vec<String>,
}

impl Object {
    /// A reference to this object's own definition `i`.
    pub fn own(i: usize) -> SymRef {
        SymRef {
            pkg: pkg::SELF,
            sym: i as u32,
        }
    }

    /// A reference to the `i`th name in [`Object::nonpkgrefs`].
    ///
    /// THE INDEX COUNTS THROUGH THE NON-PACKAGE DEFINITIONS FIRST, and this
    /// writes none of those, so a reference's index is its position in the
    /// list. [`crate::goobj::Object::nonpkg_name`] reads it back the same way.
    pub fn referenced(i: usize) -> SymRef {
        SymRef {
            pkg: pkg::NONE,
            sym: i as u32,
        }
    }

    /// Lay the object out and return its bytes, preamble and all.
    pub fn write(&self) -> Result<Vec<u8>, String> {
        if self.defs.is_empty() {
            return Err("a Go object with no definitions in it".into());
        }
        // ---- the strings, which are not a block: they sit immediately after
        // the header and a string reference is a length and an offset into
        // the object.
        let mut all: Vec<&str> = Vec::new();
        for f in &self.files {
            if !f.is_empty() && !all.contains(&f.as_str()) {
                all.push(f);
            }
        }
        for d in &self.defs {
            if !d.name.is_empty() && !all.contains(&d.name.as_str()) {
                all.push(&d.name);
            }
        }
        for r in &self.nonpkgrefs {
            if !r.is_empty() && !all.contains(&r.as_str()) {
                all.push(r);
            }
        }
        let mut out: Vec<u8> = vec![0u8; HEADER_SIZE];
        let mut offset_of: std::collections::BTreeMap<&str, u32> = std::collections::BTreeMap::new();
        for s in &all {
            offset_of.insert(s, out.len() as u32);
            out.extend(s.as_bytes());
        }
        let sref = |out: &mut Vec<u8>, s: &str| {
            if s.is_empty() {
                out.extend(0u32.to_le_bytes());
                out.extend(0u32.to_le_bytes());
            } else {
                out.extend((s.len() as u32).to_le_bytes());
                out.extend(offset_of[s].to_le_bytes());
            }
        };

        let mut offs = [0u32; NBLK];
        macro_rules! mark {
            ($b:expr) => {
                offs[$b] = out.len() as u32
            };
        }

        // Autolib: nothing, because this imports no package.
        mark!(blk::AUTOLIB);
        // PkgIdx: one empty entry, which is what the control carried. A
        // reference's `pkg` never indexes it here.
        mark!(blk::PKG_IDX);
        sref(&mut out, "");
        mark!(blk::FILE);
        for f in &self.files {
            sref(&mut out, f);
        }
        mark!(blk::SYMDEF);
        for d in &self.defs {
            sref(&mut out, &d.name);
            out.extend(d.abi.to_le_bytes());
            out.push(d.kind);
            out.push(d.flag);
            out.push(d.flag2);
            out.extend(d.size.to_le_bytes());
            out.extend(d.align.to_le_bytes());
        }
        mark!(blk::HASHED64DEF);
        mark!(blk::HASHEDDEF);
        mark!(blk::NONPKGDEF);
        mark!(blk::NONPKGREF);
        for r in &self.nonpkgrefs {
            sref(&mut out, r);
            // ABIInternal, because every runtime function this references is
            // a Go function. A reference's remaining fields are not read.
            out.extend(1u16.to_le_bytes());
            out.push(0);
            out.push(0);
            out.push(0);
            out.extend(0u32.to_le_bytes());
            out.extend(0u32.to_le_bytes());
        }
        mark!(blk::REF_FLAGS);
        mark!(blk::HASH64);
        mark!(blk::HASH);
        // The three index arrays, N+1 entries each: definition `i` owns
        // everything from entry `i` up to entry `i + 1`.
        mark!(blk::RELOC_IDX);
        let mut n = 0u32;
        for d in &self.defs {
            out.extend(n.to_le_bytes());
            n += d.relocs.len() as u32;
        }
        out.extend(n.to_le_bytes());
        mark!(blk::AUX_IDX);
        let mut n = 0u32;
        for d in &self.defs {
            out.extend(n.to_le_bytes());
            n += d.aux.len() as u32;
        }
        out.extend(n.to_le_bytes());
        mark!(blk::DATA_IDX);
        let mut n = 0u32;
        for d in &self.defs {
            out.extend(n.to_le_bytes());
            n += d.data.len() as u32;
        }
        out.extend(n.to_le_bytes());
        mark!(blk::RELOC);
        for d in &self.defs {
            for r in &d.relocs {
                out.extend((r.off as u32).to_le_bytes());
                out.push(r.size);
                out.extend(r.kind.to_le_bytes());
                out.extend(r.add.to_le_bytes());
                out.extend(r.sym.pkg.to_le_bytes());
                out.extend(r.sym.sym.to_le_bytes());
            }
        }
        mark!(blk::AUX);
        for d in &self.defs {
            for a in &d.aux {
                out.push(a.kind);
                out.extend(a.sym.pkg.to_le_bytes());
                out.extend(a.sym.sym.to_le_bytes());
            }
        }
        mark!(blk::DATA);
        for d in &self.defs {
            out.extend(&d.data);
        }
        // RefName is for tools rather than for the linker, and the control's
        // was empty: a non-package reference carries its own name in the
        // record above.
        mark!(blk::REF_NAME);
        mark!(blk::END);

        let mut header: Vec<u8> = Vec::with_capacity(HEADER_SIZE);
        header.extend(goobj::MAGIC.as_slice());
        // A fingerprint of zero, because nothing imports this object and a
        // fingerprint is only ever checked at a package boundary.
        header.extend([0u8; 8]);
        header.extend(0u32.to_le_bytes());
        for o in offs {
            header.extend(o.to_le_bytes());
        }
        if header.len() != HEADER_SIZE {
            return Err(format!(
                "the header came to {} bytes and the format's is {HEADER_SIZE}",
                header.len()
            ));
        }
        out[..HEADER_SIZE].copy_from_slice(&header);

        let mut file = Vec::with_capacity(out.len() + self.header.len() + 8);
        file.extend(self.header.as_bytes());
        file.push(b'\n');
        file.extend(self.package.as_bytes());
        file.extend(b"\n\n!\n");
        file.extend(out);
        Ok(file)
    }
}

/// An `ar` archive, which is what `go tool compile -o x.a` writes.
///
/// The same format [`crate::elf::ar_members`] reads: an eight-byte magic and
/// then a 60-byte text header per member, each padded to an even length.
pub fn archive(members: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out: Vec<u8> = b"!<arch>\n".to_vec();
    for (name, data) in members {
        let head = format!(
            "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
            name, 0, 0, 0, "644", data.len()
        );
        out.extend(head.as_bytes());
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(b'\n');
        }
    }
    out
}

/// A minimal `__.PKGDEF`, which this writes so the archive is the shape a
/// `go build` expects rather than the one the linker alone needs.
///
/// WHAT IS IN A REAL ONE AND NOT IN THIS: the export data another
/// compilation reads to type-check against this package - the `$$B` section
/// of the control, 254 bytes for a `main` with one function - and the
/// package's fingerprint. Nothing imports a `main` package, so nothing reads
/// either, and this says so rather than writing bytes that look like export
/// data and are not.
pub fn pkgdef(header: &str, package: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(header.as_bytes());
    out.push(b'\n');
    out.extend(package.as_bytes());
    out.extend(b"\n\n$$B\n$$\n");
    out
}

/// A whole archive for one program: the object, the `__.PKGDEF` beside it,
/// and every symbol a Go function needs around it.
///
/// WHAT A GO FUNCTION NEEDS AROUND IT, which is most of this function and is
/// the part a reader comes here for. A text symbol on its own is not a Go
/// function: `cmd/link` wants, for the entry point alone,
///
///  - a `FuncInfo` giving its frame and the file it is on,
///  - two funcdata tables, the arguments' pointer map and the locals',
///  - four pc-value tables, for the stack-pointer delta, the file, the line
///    and the inlining tree,
///  - two more pcdata tables, for whether an instruction may be preempted
///    and which stack map applies,
///  - a DWARF DIE and a DWARF line-number program,
///  - and the compilation unit's own producer and package-name strings.
///
/// Eleven symbols for one function, and every one of them is computed here
/// from the code [`crate::gox64`] produced rather than copied from an object
/// the Go compiler wrote.
pub fn archive_for(
    program: &crate::lowering::RegisterProgram,
    package: &str,
    file: &str,
    header: &str,
) -> Result<(Vec<u8>, usize), String> {
    let c = crate::gox64::compile(program, package)?;
    // ONE LINE FOR THE WHOLE FUNCTION, AND SAID RATHER THAN IMPLIED. The
    // register form carries no line numbers - nothing between the front end
    // and here records one - so the line table puts every instruction on
    // line 1. A traceback through this function names the file correctly and
    // the line only approximately, and `go tool objdump` shows `:1`.
    const LINE: i32 = 1;
    let size = c.code.len() as u32;
    let entry = format!("{package}.{}", program.name);

    // ---- the pc-value tables
    let pcsp = crate::gopcln::program(&c.sp);
    let pcfile = crate::gopcln::program(&[(0, size)]);
    let pcline = crate::gopcln::program(&[(LINE, size)]);
    let pcinline = crate::gopcln::program(&[(-1, size)]);
    // NOT PREEMPTIBLE ANYWHERE, which is the conservative answer and the
    // honest one: the table says where the runtime may stop a goroutine
    // between instructions, and working that out needs to know which
    // instructions are in the middle of a sequence the runtime would have to
    // restart. Saying `unsafe` throughout costs this function the chance of
    // being preempted asynchronously and cannot be wrong.
    let unsafepoint = crate::gopcln::program(&[(unsafepoint::UNSAFE, size)]);
    let stackmap = crate::gopcln::program(&[(0, size)]);

    // ---- the collector's map of the frame
    //
    // ALL ZEROS, AND CORRECT RATHER THAN HOPEFUL. See [`crate::gox64`]: the
    // only addresses this compiler puts in a frame slot are addresses of
    // string constants in read-only data, and the collector does not follow
    // those. A word with no bit set is a word it does not look at.
    let words = (c.frame / 8).max(1);
    let mut gclocals = Vec::new();
    gclocals.extend(words.to_le_bytes());
    let bitmap = ((words as usize + 7) / 8 + 3) / 4 * 4;
    gclocals.extend(std::iter::repeat(0u8).take(bitmap));

    // ---- the DWARF function DIE, by the linker's own abbrev table
    //
    // Abbreviation 3 is `DW_ABRV_FUNCTION` in `cmd/internal/dwarf`, and its
    // attributes are in this order: the name, the low address as an index
    // into the unit's address table, the high address as a LENGTH, the frame
    // base as a one-byte expression block, the file as four bytes, the line
    // as a varint, and a flag saying the function is external. Then one zero
    // byte, because the abbreviation says the DIE has children and this one
    // has none.
    const DW_ABRV_FUNCTION: u8 = 3;
    const DW_OP_CALL_FRAME_CFA: u8 = 0x9c;
    let mut die = vec![DW_ABRV_FUNCTION];
    die.extend(entry.as_bytes());
    die.push(0);
    let addrx_at = die.len() as i32;
    die.push(0);
    crate::gopcln::uvarint_into(&mut die, size);
    die.push(1);
    die.push(DW_OP_CALL_FRAME_CFA);
    die.extend(1u32.to_le_bytes());
    crate::gopcln::uvarint_into(&mut die, LINE as u32);
    die.push(1);
    die.push(0);

    // ---- the DWARF line-number program
    //
    // `DW_LNE_set_address` with the function's address, the file, one row for
    // the line the whole function is on, an advance over its length, and the
    // end of the sequence. The special opcode is the standard arithmetic -
    // `(line_delta - line_base) + line_range * address_delta + opcode_base` -
    // with the three parameters `cmd/link` puts in the unit's header.
    const LINE_BASE: i32 = -4;
    const LINE_RANGE: i32 = 10;
    const OPCODE_BASE: i32 = 11;
    const DW_LNS_ADVANCE_PC: u8 = 2;
    const DW_LNS_SET_FILE: u8 = 4;
    let mut lines = vec![0x00, 0x09, 0x02];
    let addr_at = lines.len() as i32;
    lines.extend([0u8; 8]);
    lines.push(DW_LNS_SET_FILE);
    crate::gopcln::uvarint_into(&mut lines, 1);
    let special = (LINE - 1 - LINE_BASE) + LINE_RANGE * 0 + OPCODE_BASE;
    if !(0..=255).contains(&special) {
        return Err(format!("line {LINE} does not fit one DWARF line opcode"));
    }
    lines.push(special as u8);
    lines.push(DW_LNS_ADVANCE_PC);
    crate::gopcln::uvarint_into(&mut lines, size);
    lines.extend([0x00, 0x01, 0x01]);

    // ---- the symbols, in the order their indices count
    const MAIN: usize = 0;
    const FUNCINFO: usize = 2;
    const PCSP: usize = 3;
    const PCFILE: usize = 4;
    const PCLINE: usize = 5;
    const PCINLINE: usize = 6;
    const UNSAFE: usize = 7;
    const STACKMAP: usize = 8;
    const GCLOCALS: usize = 9;
    const DWFCN: usize = 10;
    const DWLINES: usize = 11;
    const RODATA_AT: usize = 14;

    let frame_info = FuncInfo {
        args: 0,
        locals: c.frame + 8,
        func_id: 0,
        func_flag: 0,
        start_line: LINE,
        files: vec![0],
    };

    // ---- the runtime functions the code calls, by name and in the order the
    // code first calls them.
    let mut refs: Vec<String> = Vec::new();
    for p in &c.patches {
        if let crate::gox64::Target::Runtime(n) = &p.target {
            if !refs.contains(n) {
                refs.push(n.clone());
            }
        }
    }
    let mut relocs: Vec<goobj::Reloc> = Vec::new();
    for p in &c.patches {
        let (kind, sym) = match &p.target {
            crate::gox64::Target::Runtime(n) => (
                p.kind,
                Object::referenced(refs.iter().position(|r| r == n).expect("just collected")),
            ),
            crate::gox64::Target::Rodata(i) => (p.kind, Object::own(RODATA_AT + i)),
        };
        relocs.push(goobj::Reloc {
            off: p.off as i32,
            size: 4,
            kind,
            add: 0,
            sym,
        });
    }

    let mut main = Symbol::new(&entry, kind::TEXT, c.code);
    main.abi = 1;
    main.flag2 = flag2::LINKNAME;
    main.relocs = relocs;
    main.aux = vec![
        goobj::Aux { kind: aux::FUNCINFO, sym: Object::own(FUNCINFO) },
        goobj::Aux { kind: aux::FUNCDATA, sym: Object::own(GCLOCALS) },
        goobj::Aux { kind: aux::FUNCDATA, sym: Object::own(GCLOCALS) },
        goobj::Aux { kind: aux::DWARFINFO, sym: Object::own(DWFCN) },
        goobj::Aux { kind: aux::DWARFLINES, sym: Object::own(DWLINES) },
        goobj::Aux { kind: aux::PCSP, sym: Object::own(PCSP) },
        goobj::Aux { kind: aux::PCFILE, sym: Object::own(PCFILE) },
        goobj::Aux { kind: aux::PCLINE, sym: Object::own(PCLINE) },
        goobj::Aux { kind: aux::PCINLINE, sym: Object::own(PCINLINE) },
        goobj::Aux { kind: aux::PCDATA, sym: Object::own(UNSAFE) },
        goobj::Aux { kind: aux::PCDATA, sym: Object::own(STACKMAP) },
    ];

    let mut dwfcn = Symbol::unnamed(kind::DWARFFCN, die);
    dwfcn.relocs = vec![goobj::Reloc {
        off: addrx_at,
        size: 1,
        kind: rel::DWTXTADDR_U1,
        add: 0,
        sym: Object::own(MAIN),
    }];
    let mut dwlines = Symbol::unnamed(kind::DWARFLINES, lines);
    dwlines.relocs = vec![goobj::Reloc {
        off: addr_at,
        size: 8,
        kind: rel::ADDR,
        add: 0,
        sym: Object::own(MAIN),
    }];

    let mut producer = Symbol::new(
        &format!("go:cuinfo.producer.{package}"),
        kind::DWARFCUINFO,
        b"librarian".to_vec(),
    )
    .flagged(flag::DUPOK);
    // A UNIT-INFO SYMBOL STORES ZERO FOR ITS SIZE and carries its bytes
    // anyway, which is what the control's two did: the linker reads the data
    // and never the size.
    producer.size = 0;
    let mut pkgname = Symbol::new(
        &format!("go:cuinfo.packagename.{package}"),
        kind::DWARFCUINFO,
        package.as_bytes().to_vec(),
    )
    .flagged(flag::DUPOK);
    pkgname.size = 0;

    let mut defs = vec![
        main,
        // THE INIT TASK, which is how the runtime finds a package's
        // initialisers. Eight zero bytes is a package with none: the runtime
        // reads a state word and a count, and a count of zero is nothing to
        // run.
        Symbol::new(&format!("{package}..inittask"), kind::NOPTRDATA, vec![0u8; 8]),
        Symbol::unnamed(kind::DATA, frame_info.bytes()),
        Symbol::unnamed(kind::RODATA, pcsp).aligned(1),
        Symbol::unnamed(kind::RODATA, pcfile).aligned(1),
        Symbol::unnamed(kind::RODATA, pcline).aligned(1),
        Symbol::unnamed(kind::RODATA, pcinline).aligned(1),
        Symbol::unnamed(kind::RODATA, unsafepoint).aligned(1),
        Symbol::unnamed(kind::RODATA, stackmap).aligned(1),
        Symbol::new(&format!("{package}..gclocals"), kind::RODATA, gclocals)
            .flagged(flag::DUPOK)
            .aligned(4),
        dwfcn,
        dwlines,
        producer,
        pkgname,
    ];
    if defs.len() != RODATA_AT {
        return Err(format!(
            "the symbol table starts its read-only data at {} and the relocations were \
written for {RODATA_AT}",
            defs.len()
        ));
    }
    for (name, bytes) in &c.rodata {
        defs.push(
            Symbol::new(name, kind::RODATA, bytes.clone())
                .flagged(flag::DUPOK | flag::LOCAL)
                .aligned(1),
        );
    }

    let object = Object {
        header: header.to_string(),
        package: package.to_string(),
        files: vec![file.to_string()],
        defs,
        nonpkgrefs: refs,
    };
    let bytes = object.write()?;
    let n = object.defs.len();
    Ok((
        archive(&[
            ("__.PKGDEF", pkgdef(header, package)),
            ("_go_.o", bytes),
        ]),
        n,
    ))
}
