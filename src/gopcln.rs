//! `runtime.pclntab` — the table a Go executable needs beyond the sum of its
//! objects.
//!
//! [`crate::goobj`] reads Go's object format, and reading it was never what
//! stood between this tree and a Go executable. A Go binary carries a table
//! the runtime walks at start-up to answer "which function is this program
//! counter in, what is its stack frame here, and which source line is it" -
//! and `cmd/link` synthesises it out of the objects rather than finding it in
//! them. Without it the runtime cannot take its first step, because the very
//! first thing a panic, a stack scan or a garbage collection does is ask that
//! question.
//!
//! ## Measured against a real one before a byte was written
//!
//! The header in the binary `go build` produced on this machine:
//!
//! ```text
//! magic      0xfffffff1      minLC 1   ptrSize 8
//! nfunc      1480            nfiles  180
//! textStart  0
//! funcnameOffset 72          pclnOffset 290336
//! ```
//!
//! `funcnameOffset` being **72** is what confirms the header's length, since
//! the name table starts on the byte after it. Parsing the real table by this
//! layout resolved `internal/abi.BoundsDecode` at entry offset 0 and a
//! sentinel entry of `0x7cb61` - the size of the text - which is what turned
//! the layout from a description into a measurement.
//!
//! The magic names the format revision, not the release: `0xfffffff1` is what
//! Go has written since 1.20, and the toolchain here is **1.27.3**. The same
//! trap [`crate::goobj`] has, where the object magic still says `go120ld`.
//!
//! ## The two encodings that are easy to get subtly wrong
//!
//! **A pc-value program starts its value at `-1`, not at zero.** The runtime's
//! `step` reads a zig-zag varint value delta and a plain varint pc delta, and
//! a value delta of zero ends the program - except on the first entry, where
//! zero is a legal delta. So a function whose stack pointer offset is zero
//! throughout does **not** encode as a zero: it encodes as `+1` from `-1`,
//! which is zig-zag `2`. Writing the value you want rather than the delta from
//! `-1` produces a table that reads one less than the truth everywhere, and
//! the runtime would believe every frame is one byte smaller than it is.
//!
//! **A file index goes through two tables.** `pcfile` yields a number that
//! indexes `cutab` at the function's own `cuOffset`, and what it finds there
//! is an offset into `filetab`. One indirection per compilation unit, so that
//! a function's file numbers are its own unit's and not the whole program's.
//!
//! ## What this does NOT do
//!
//! It builds the table. It does not link a Go executable: that also needs
//! `runtime.firstmoduledata` pointed at this table and at the type and
//! interface tables, Go's own relocations applied across all 31 packages a
//! hello-world pulls in, and the runtime's own objects laid out. This is one
//! of those pieces, and [`crate::linker::PROTOCOLS`] names the rest.

/// The format revision Go has written since 1.20.
pub const MAGIC: u32 = 0xffff_fff1;

/// The header's length. Confirmed by `funcnameOffset` being 72 in a real file.
pub const HEADER_SIZE: usize = 72;

/// One `_func`, without its trailing pcdata and funcdata arrays.
pub const FUNC_SIZE: usize = 44;

/// The smallest instruction size on this architecture, which is the unit every
/// pc delta is counted in.
pub const MIN_LC: u8 = 1;

/// Pointer size, in bytes.
pub const PTR_SIZE: u8 = 8;

/// One function to describe in the table.
#[derive(Clone, Debug)]
pub struct Func {
    /// The symbol name, as the runtime will report it.
    pub name: String,
    /// Where the function starts, as an offset from the start of the text.
    pub entry_off: u32,
    /// How many bytes of instructions it has.
    pub size: u32,
    /// In and out argument bytes, or -1 where it is not known.
    pub args: i32,
    /// The source file it came from.
    pub file: String,
    /// The line its declaration is on.
    pub start_line: i32,
    /// The stack frame size, which `pcsp` reports to a stack walk.
    pub frame_size: u32,
}

impl Func {
    /// A function with no frame of its own - a leaf that touches no stack.
    pub fn leaf(name: &str, entry_off: u32, size: u32, file: &str, line: i32) -> Self {
        Func {
            name: name.to_string(),
            entry_off,
            size,
            args: 0,
            file: file.to_string(),
            start_line: line,
            frame_size: 0,
        }
    }
}

/// Append `v` as an unsigned varint, which is how both halves of a pc-value
/// entry are stored.
pub fn uvarint_into(out: &mut Vec<u8>, v: u32) {
    uvarint(out, v)
}

/// A pc-value program with one entry per `(value, up to this offset)` pair.
///
/// THE SHARED ENCODER, because [`crate::gowrite`] writes the same six tables
/// into an object that this module writes into a linked image, and two
/// encoders for one format is how the two drift apart.
pub fn program(pairs: &[(i32, u32)]) -> Vec<u8> {
    let mut p = Vec::new();
    let mut value = -1i32;
    let mut pc = 0u32;
    for (v, end) in pairs {
        uvarint(&mut p, zigzag(v - value));
        uvarint(&mut p, end.saturating_sub(pc));
        value = *v;
        pc = *end;
    }
    p.push(0);
    p
}

fn uvarint(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            return;
        }
    }
}

/// Zig-zag a signed delta the way the runtime's `step` un-zig-zags it.
///
/// `step` reads an unsigned varint and, if the low bit is set, takes the
/// one's complement of the rest. So -1 is 1, +1 is 2, -2 is 3, +2 is 4.
fn zigzag(v: i32) -> u32 {
    if v < 0 {
        (((-v - 1) as u32) << 1) | 1
    } else {
        (v as u32) << 1
    }
}

/// A pc-value program holding one value for the whole length of a function.
///
/// THE VALUE STARTS AT -1. The first delta has to carry it to `value`, so a
/// program for the value zero is a delta of +1 and not a delta of zero - and a
/// delta of zero on any entry but the first is what ends the program.
fn constant_program(value: i32, length: u32) -> Vec<u8> {
    let mut p = Vec::new();
    uvarint(&mut p, zigzag(value - (-1)));
    uvarint(&mut p, length);
    p.push(0);
    p
}

/// Where each piece of the table ended up, for a report and for a test.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// How many functions it describes.
    pub nfunc: usize,
    /// How many source files it names.
    pub nfiles: usize,
    /// Offset of the function name table.
    pub funcname_off: usize,
    /// Offset of the compilation-unit file index.
    pub cu_off: usize,
    /// Offset of the file name table.
    pub filetab_off: usize,
    /// Offset of the pc-value programs.
    pub pctab_off: usize,
    /// Offset of the function index, which is also where `_func` offsets are
    /// measured from.
    pub pcln_off: usize,
    /// The whole table's length.
    pub size: usize,
}

/// Build a `runtime.pclntab`.
///
/// `text_size` is the length of the whole text, which the sentinel entry at
/// the end of the function index carries: the runtime finds the function
/// containing a program counter by binary search, and the last entry is what
/// bounds the final function.
pub fn build(funcs: &[Func], text_size: u32) -> Result<(Vec<u8>, Layout), String> {
    if funcs.is_empty() {
        return Err("a pclntab with no functions in it: the runtime looks up \
every program counter in this table, so an empty one is a program where no \
code belongs to any function"
            .into());
    }
    // THE FUNCTIONS MUST BE IN ENTRY ORDER. The runtime binary-searches the
    // index, so an unsorted table does not merely look wrong - it returns the
    // wrong function for a program counter, quietly, for the rest of the
    // program's life.
    for w in funcs.windows(2) {
        if w[1].entry_off <= w[0].entry_off {
            return Err(format!(
                "`{}` starts at {:#x} and `{}` starts at {:#x}, so the \
functions are not in increasing entry order. The runtime finds a function by \
binary search and would return the wrong one rather than fail",
                w[0].name, w[0].entry_off, w[1].name, w[1].entry_off
            ));
        }
    }
    if let Some(last) = funcs.last() {
        let end = last.entry_off + last.size;
        if end > text_size {
            return Err(format!(
                "`{}` ends at {end:#x} and the text is {text_size:#x} bytes, \
so the sentinel entry that bounds the last function would be inside it",
                last.name
            ));
        }
    }

    // ---- the function names, one copy of each
    let mut funcname: Vec<u8> = Vec::new();
    let mut name_off: std::collections::BTreeMap<&str, u32> =
        std::collections::BTreeMap::new();
    for f in funcs {
        if !name_off.contains_key(f.name.as_str()) {
            name_off.insert(f.name.as_str(), funcname.len() as u32);
            funcname.extend(f.name.as_bytes());
            funcname.push(0);
        }
    }

    // ---- the file names, one copy of each
    //
    // A leading NUL so that nothing legitimate lives at offset zero: the
    // runtime treats a file offset of zero as "no file", and a real name there
    // would be unreportable.
    let mut filetab: Vec<u8> = vec![0];
    let mut file_off: std::collections::BTreeMap<&str, u32> =
        std::collections::BTreeMap::new();
    for f in funcs {
        if !file_off.contains_key(f.file.as_str()) {
            file_off.insert(f.file.as_str(), filetab.len() as u32);
            filetab.extend(f.file.as_bytes());
            filetab.push(0);
        }
    }

    // ---- one compilation unit, holding every file
    //
    // `pcfile` yields an index into `cutab` starting at the function's own
    // `cuOffset`, and the entry it finds there is an offset into `filetab`.
    // With one unit every function's `cuOffset` is zero and its file index is
    // that file's position in this list.
    let mut cu_files: Vec<&str> = Vec::new();
    for f in funcs {
        if !cu_files.contains(&f.file.as_str()) {
            cu_files.push(f.file.as_str());
        }
    }
    let mut cutab: Vec<u8> = Vec::new();
    for name in &cu_files {
        cutab.extend(file_off[*name].to_le_bytes());
    }

    // ---- the pc-value programs
    //
    // Offset zero is a single zero byte, which is an empty program: a function
    // with nothing to say about a value points there rather than carrying a
    // program that says nothing.
    let mut pctab: Vec<u8> = vec![0];
    struct Progs {
        pcsp: u32,
        pcfile: u32,
        pcln: u32,
    }
    let mut progs: Vec<Progs> = Vec::with_capacity(funcs.len());
    for f in funcs {
        let file_index = cu_files
            .iter()
            .position(|n| *n == f.file.as_str())
            .expect("every function's file is in the unit's list") as i32;
        let pcsp = pctab.len() as u32;
        pctab.extend(constant_program(f.frame_size as i32, f.size));
        let pcfile = pctab.len() as u32;
        pctab.extend(constant_program(file_index, f.size));
        let pcln = pctab.len() as u32;
        pctab.extend(constant_program(f.start_line, f.size));
        progs.push(Progs { pcsp, pcfile, pcln });
    }

    // ---- lay the pieces out
    let align4 = |v: usize| (v + 3) & !3usize;
    let funcname_off = HEADER_SIZE;
    let cu_off = align4(funcname_off + funcname.len());
    let filetab_off = cu_off + cutab.len();
    let pctab_off = filetab_off + filetab.len();
    let pcln_off = align4(pctab_off + pctab.len());

    // The index is `nfunc + 1` pairs: every function, then a sentinel whose
    // entry offset is the end of the text.
    let functab_len = (funcs.len() + 1) * 8;
    let funcs_at = pcln_off + functab_len;

    let mut func_offs: Vec<u32> = Vec::with_capacity(funcs.len());
    let mut funcdata: Vec<u8> = Vec::new();
    for _ in funcs {
        // `funcoff` is measured from `pcln_off`, not from the start of the
        // file, which is the one offset in this table that is relative to
        // something other than the table itself.
        func_offs.push((funcs_at + funcdata.len() - pcln_off) as u32);
        funcdata.extend(std::iter::repeat(0u8).take(FUNC_SIZE));
    }

    let total = funcs_at + funcdata.len();
    let mut out: Vec<u8> = Vec::with_capacity(total);

    // ---- the header
    out.extend(MAGIC.to_le_bytes());
    out.push(0);
    out.push(0);
    out.push(MIN_LC);
    out.push(PTR_SIZE);
    out.extend((funcs.len() as u64).to_le_bytes());
    out.extend((cu_files.len() as u64).to_le_bytes());
    // `textStart` is zero in the real file, and every entry offset in the
    // table is relative to it, so zero means "offsets from the start of the
    // text" rather than "the text is at address zero".
    out.extend(0u64.to_le_bytes());
    out.extend((funcname_off as u64).to_le_bytes());
    out.extend((cu_off as u64).to_le_bytes());
    out.extend((filetab_off as u64).to_le_bytes());
    out.extend((pctab_off as u64).to_le_bytes());
    out.extend((pcln_off as u64).to_le_bytes());
    if out.len() != HEADER_SIZE {
        return Err(format!(
            "the header came out {} bytes and a real one is {HEADER_SIZE}, \
which is why `funcnameOffset` reads 72 in the file go build produced. Every \
other offset in the table is measured from the start, so a header of the wrong \
length moves all of them",
            out.len()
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

    // ---- the function index
    for (f, off) in funcs.iter().zip(&func_offs) {
        out.extend(f.entry_off.to_le_bytes());
        out.extend(off.to_le_bytes());
    }
    // The sentinel. Its second word is not read; the first bounds the last
    // function, and without it a program counter in that function would be
    // searched for in an interval with no end.
    out.extend(text_size.to_le_bytes());
    out.extend(0u32.to_le_bytes());

    // ---- the `_func` structs
    for (f, p) in funcs.iter().zip(&progs) {
        let name = name_off[f.name.as_str()];
        out.extend(f.entry_off.to_le_bytes());
        out.extend(name.to_le_bytes());
        out.extend(f.args.to_le_bytes());
        out.extend(0u32.to_le_bytes()); // deferreturn: no deferred call
        out.extend(p.pcsp.to_le_bytes());
        out.extend(p.pcfile.to_le_bytes());
        out.extend(p.pcln.to_le_bytes());
        out.extend(0u32.to_le_bytes()); // npcdata
        out.extend(0u32.to_le_bytes()); // cuOffset: one unit, so always zero
        out.extend(f.start_line.to_le_bytes());
        out.push(0); // funcID: nothing special to the runtime
        out.push(0); // flag
        out.push(0); // pad
        out.push(0); // nfuncdata
    }

    if out.len() != total {
        return Err(format!(
            "the table came out {} bytes where the layout reserved {total}",
            out.len()
        ));
    }
    Ok((
        out,
        Layout {
            nfunc: funcs.len(),
            nfiles: cu_files.len(),
            funcname_off,
            cu_off,
            filetab_off,
            pctab_off,
            pcln_off,
            size: total,
        },
    ))
}

/// Write a `runtime.pclntab` describing a few functions, for Go's own reader
/// to read back.
///
/// Reached from `librarian gopcln <out>`. The point is not the file: it is
/// that `debug/gosym`, which is the package Go ships for reading this table,
/// resolves the functions out of it.
pub fn write_cmd(out: &std::path::Path) -> Result<(), String> {
    // Three functions, because one of each hides every off-by-one: the index
    // is binary-searched, so the interesting cases are the first, the last and
    // the one in between.
    let funcs = vec![
        Func::leaf("main.main", 0x00, 0x40, "/src/main.go", 7),
        Func::leaf("main.helper", 0x40, 0x20, "/src/main.go", 19),
        Func::leaf("runtime.library", 0x60, 0x30, "/src/runtime.go", 3),
    ];
    let (bytes, layout) = build(&funcs, 0x90)?;
    std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "wrote {} - {} bytes, {} function(s), {} file(s)",
        out.display(),
        layout.size,
        layout.nfunc,
        layout.nfiles
    );
    println!(
        "  funcname at {}, cutab {}, filetab {}, pctab {}, functab {}",
        layout.funcname_off,
        layout.cu_off,
        layout.filetab_off,
        layout.pctab_off,
        layout.pcln_off
    );
    for f in &funcs {
        println!(
            "  {:<18} entry {:#06x} size {:#x} line {}",
            f.name, f.entry_off, f.size, f.start_line
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> Vec<Func> {
        vec![
            Func::leaf("main.main", 0x00, 0x40, "/src/main.go", 7),
            Func::leaf("main.helper", 0x40, 0x20, "/src/main.go", 19),
            Func::leaf("runtime.library", 0x60, 0x30, "/src/runtime.go", 3),
        ]
    }

    /// The header, against the one measured in the binary `go build` produced.
    #[test]
    fn the_header_is_the_shape_a_real_one_has() {
        let (b, l) = build(&three(), 0x90).expect("three functions");
        assert_eq!(u32::from_le_bytes([b[0], b[1], b[2], b[3]]), MAGIC);
        assert_eq!([b[4], b[5]], [0, 0], "two pad bytes");
        assert_eq!(b[6], MIN_LC);
        assert_eq!(b[7], PTR_SIZE);
        let q = |at: usize| u64::from_le_bytes(b[at..at + 8].try_into().expect("8 bytes"));
        assert_eq!(q(8), 3, "nfunc");
        assert_eq!(q(16), 2, "nfiles");
        assert_eq!(q(24), 0, "textStart, as the real file has it");
        assert_eq!(
            q(32), HEADER_SIZE as u64,
            "funcnameOffset is 72 in a real file, which is what fixes the \
header's length"
        );
        assert_eq!(l.funcname_off, HEADER_SIZE);
        assert_eq!(q(64) as usize, l.pcln_off);
    }

    /// A pc-value program's value starts at -1, so the value zero is a delta
    /// of +1. Getting this wrong reads one less than the truth everywhere and
    /// nothing about the table looks malformed.
    #[test]
    fn a_constant_program_encodes_the_delta_from_minus_one() {
        assert_eq!(zigzag(0), 0);
        assert_eq!(zigzag(1), 2);
        assert_eq!(zigzag(-1), 1);
        assert_eq!(zigzag(2), 4);
        assert_eq!(zigzag(-2), 3);
        // Value 0 over 0x40 bytes: delta +1 (zig-zag 2), length 0x40, end.
        assert_eq!(constant_program(0, 0x40), vec![2, 0x40, 0]);
        // Value 7: delta +8, zig-zag 16.
        assert_eq!(constant_program(7, 3), vec![16, 3, 0]);
        // And the program is terminated, which is what stops the runtime
        // reading the next function's program as more of this one.
        assert_eq!(*constant_program(0, 1).last().expect("a byte"), 0);
    }

    /// Read the table back the way the runtime does and check it answers.
    #[test]
    fn every_function_is_found_at_its_own_entry() {
        let funcs = three();
        let (b, l) = build(&funcs, 0x90).expect("three functions");
        let u32_at = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().expect("4"));
        let name_at = |off: usize| {
            let start = l.funcname_off + off;
            let end = b[start..].iter().position(|&c| c == 0).expect("a NUL") + start;
            String::from_utf8_lossy(&b[start..end]).into_owned()
        };
        for (i, f) in funcs.iter().enumerate() {
            let entry = u32_at(l.pcln_off + i * 8);
            let funcoff = u32_at(l.pcln_off + i * 8 + 4) as usize;
            assert_eq!(entry, f.entry_off, "{} is indexed at its entry", f.name);
            let fa = l.pcln_off + funcoff;
            assert_eq!(u32_at(fa), f.entry_off, "and the _func agrees");
            assert_eq!(name_at(u32_at(fa + 4) as usize), f.name);
            assert_eq!(u32_at(fa + 36) as i32, f.start_line);
            assert_eq!(b[fa + 43], 0, "nfuncdata");
        }
        // The sentinel bounds the last function.
        assert_eq!(u32_at(l.pcln_off + funcs.len() * 8), 0x90);
    }

    /// A file number goes through `cutab` to reach `filetab`, one indirection
    /// per compilation unit. Two files, so the second is not reachable by
    /// accident.
    #[test]
    fn a_file_number_reaches_its_name_through_the_unit_table() {
        let funcs = three();
        let (b, l) = build(&funcs, 0x90).expect("three functions");
        let read = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().expect("4"));
        let file_name = |index: usize| {
            let off = read(l.cu_off + index * 4) as usize;
            let start = l.filetab_off + off;
            let end = b[start..].iter().position(|&c| c == 0).expect("a NUL") + start;
            String::from_utf8_lossy(&b[start..end]).into_owned()
        };
        assert_eq!(file_name(0), "/src/main.go");
        assert_eq!(file_name(1), "/src/runtime.go");
        // Nothing real lives at filetab offset zero, because the runtime reads
        // zero as "no file".
        assert_eq!(b[l.filetab_off], 0);
    }

    /// The index is binary-searched, so an unsorted table returns the wrong
    /// function rather than failing.
    #[test]
    fn functions_out_of_entry_order_are_refused() {
        let funcs = vec![
            Func::leaf("second", 0x40, 0x10, "a.go", 1),
            Func::leaf("first", 0x00, 0x10, "a.go", 2),
        ];
        let e = build(&funcs, 0x80).expect_err("out of order");
        assert!(e.contains("increasing entry order"), "{e}");
        assert!(e.contains("binary search"), "{e}");
    }

    #[test]
    fn a_function_running_past_the_text_is_refused() {
        let funcs = vec![Func::leaf("main.main", 0x00, 0x40, "a.go", 1)];
        let e = build(&funcs, 0x20).expect_err("past the end");
        assert!(e.contains("sentinel"), "{e}");
    }

    #[test]
    fn a_table_with_no_functions_is_refused() {
        let e = build(&[], 0x10).expect_err("nothing to describe");
        assert!(e.contains("no functions"), "{e}");
    }
}
