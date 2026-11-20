//! Go's own object format — the reader the `go` linker protocol was missing.
//!
//! [`crate::linker::PROTOCOLS`] has said since this chain was declared that
//! the Go protocol needs "a reader for Go's own object format. The archives
//! are `ar` and crate::elf walks those already; the members inside them are
//! not ELF, so there is nothing yet to resolve symbols in". This is that
//! reader, and it is written against the bytes a real `go tool compile`
//! produced on this machine rather than against a description of them.
//!
//! ## What `go tool compile -o x.o` actually writes
//!
//! Not an object. An **`ar` archive** with two members: `__.PKGDEF`, which is
//! the export data another compilation reads, and `_go_.o`, which is the
//! object. `crate::elf::ar_members` already walks that, because Go uses the
//! same archive format everybody else does.
//!
//! Each member then opens with a **text preamble** rather than a binary
//! header: a line reading `go object linux amd64 go1.27.3 GOAMD64=v1 X:...`,
//! the package name, a blank line, and a line holding one `!`. That last line
//! ends the preamble and the binary header begins on the next byte. A reader
//! that assumes byte zero is the magic sees `go objec` and concludes it has
//! the wrong kind of file - which is exactly what the first reading here did.
//!
//! ## The header, and why the magic does not name the version
//!
//! 96 bytes: an 8-byte magic, an 8-byte fingerprint, a `uint32` of flags and
//! 19 `uint32` block offsets. The magic on this machine is `\0go120ld` even
//! though the toolchain is **1.27.3**, because the magic names the FORMAT
//! revision and the format has not changed since 1.20. Reading a version out
//! of the magic would have dated this file wrong by seven releases; the
//! toolchain version is in the text preamble, where [`Object::toolchain`]
//! takes it from.
//!
//! The strings are not a block. They sit immediately after the header, and a
//! string reference is a length and an offset into the object - which is why
//! the first name offset in a real file is 96, the byte after the header.
//!
//! ## What this does NOT do
//!
//! It does not link. A Go executable is not the sum of its objects:
//! `cmd/link` synthesises `runtime.pclntab` and the `moduledata` the runtime
//! reads at start-up to find functions, types and interface tables, and
//! without those the runtime cannot take its first step. That is the honest
//! remaining distance on this protocol, and [`crate::linker::PROTOCOLS`] says
//! so in those words now instead of blaming the reader.

use std::collections::BTreeMap;

/// The format revision, not the toolchain's version. See the module note.
pub const MAGIC: &[u8; 8] = b"\x00go120ld";

/// Bytes before the first block offset: magic, fingerprint, flags, offsets.
pub const HEADER_SIZE: usize = 96;

/// How many block offsets the header carries.
pub const NBLK: usize = 19;

/// One symbol record, packed with no padding.
pub const SYM_SIZE: usize = 21;
/// One relocation record. See [`SYM_SIZE`].
pub const RELOC_SIZE: usize = 23;
/// One aux record. See [`SYM_SIZE`].
pub const AUX_SIZE: usize = 9;
/// One referenced-symbol name record. See [`SYM_SIZE`].
pub const REF_NAME_SIZE: usize = 16;
/// One imported-package record. See [`SYM_SIZE`].
pub const IMPORTED_PKG_SIZE: usize = 16;
/// A length and an offset, both `uint32`.
pub const STRING_REF_SIZE: usize = 8;

/// Block indices into the header's offset array, in the order it stores them.
pub mod blk {
    /// Packages this one imports, each with the fingerprint it was built from.
    pub const AUTOLIB: usize = 0;
    /// The package paths a [`super::SymRef`]'s `pkg` indexes.
    pub const PKG_IDX: usize = 1;
    /// Source file names.
    pub const FILE: usize = 2;
    /// Symbols this object defines.
    pub const SYMDEF: usize = 3;
    /// Content-addressed definitions, keyed on a short hash.
    pub const HASHED64DEF: usize = 4;
    /// Content-addressed definitions, keyed on a truncated SHA-256.
    pub const HASHEDDEF: usize = 5;
    /// Definitions that belong to no package.
    pub const NONPKGDEF: usize = 6;
    /// References to symbols that belong to no package.
    pub const NONPKGREF: usize = 7;
    /// Flags for referenced symbols.
    pub const REF_FLAGS: usize = 8;
    /// The hashes for [`HASHED64DEF`].
    pub const HASH64: usize = 9;
    /// The hashes for [`HASHEDDEF`].
    pub const HASH: usize = 10;
    /// Where each symbol's relocations start.
    pub const RELOC_IDX: usize = 11;
    /// Where each symbol's aux records start.
    pub const AUX_IDX: usize = 12;
    /// Where each symbol's data starts.
    pub const DATA_IDX: usize = 13;
    /// The relocations themselves.
    pub const RELOC: usize = 14;
    /// The aux records themselves.
    pub const AUX: usize = 15;
    /// The symbol data itself.
    pub const DATA: usize = 16;
    /// Names for referenced symbols that carry one.
    pub const REF_NAME: usize = 17;
    /// One past the last byte of the object.
    pub const END: usize = 18;
}

/// Package indices with a meaning rather than a package.
///
/// They count DOWN from `(1 << 31) - 1`, so they cannot be told from an
/// ordinary index by magnitude alone - only by comparing against each one.
pub mod pkg {
    /// The symbol belongs to no package.
    pub const NONE: u32 = (1 << 31) - 1;
    /// Indexes the short-hashed definitions.
    pub const HASHED64: u32 = NONE - 1;
    /// Indexes the hashed definitions.
    pub const HASHED: u32 = NONE - 2;
    /// A symbol the runtime predefines.
    pub const BUILTIN: u32 = NONE - 3;
    /// Indexes this object's own definitions.
    pub const SELF: u32 = NONE - 4;
    /// A package index of zero is not a package.
    pub const INVALID: u32 = 0;
}

/// Which table a symbol reference points into, and where in it.
///
/// `pkg` is read against [`pkg`]'s constants before it is read as an index,
/// because the special values sit at the top of the range rather than the
/// bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SymRef {
    /// The table, or the importing package's index.
    pub pkg: u32,
    /// The position in whichever table `pkg` names.
    pub sym: u32,
}

impl SymRef {
    /// `{0, 0}`, which Go uses where there is no symbol.
    pub fn is_nil(&self) -> bool {
        self.pkg == pkg::INVALID && self.sym == 0
    }

    /// What this reference points into, in words, for a report.
    pub fn table(&self) -> &'static str {
        match self.pkg {
            pkg::SELF => "this object",
            pkg::HASHED64 => "short-hashed",
            pkg::HASHED => "hashed",
            pkg::BUILTIN => "a runtime builtin",
            pkg::NONE => "no package",
            pkg::INVALID => "nothing",
            _ => "an imported package",
        }
    }
}

/// One symbol this object defines.
#[derive(Clone, Debug)]
pub struct Sym {
    /// Empty for a symbol Go did not need to name, which is most of the
    /// per-function metadata.
    pub name: String,
    /// Which calling convention. Go carries two and wraps between them.
    pub abi: u16,
    /// Go's own symbol kind. 1 is text; the rest are data of various sorts.
    pub kind: u8,
    /// First flag byte, as stored.
    pub flag: u8,
    /// Second flag byte, as stored.
    pub flag2: u8,
    /// The symbol's size in bytes.
    pub size: u32,
    /// Required alignment, or zero where Go did not state one.
    pub align: u32,
    /// The symbol's own bytes, as sliced out of the data block.
    pub data: Vec<u8>,
    /// Relocations that patch this symbol's data.
    pub relocs: Vec<Reloc>,
    /// Aux records hanging off this symbol, such as its function metadata.
    pub aux: Vec<Aux>,
}

/// One patch to apply to a symbol's data.
#[derive(Clone, Copy, Debug)]
pub struct Reloc {
    /// Where in the symbol's data the patch goes.
    pub off: i32,
    /// How many bytes it covers.
    pub size: u8,
    /// Go's own relocation type.
    pub kind: u16,
    /// The addend.
    pub add: i64,
    /// What it points at.
    pub sym: SymRef,
}

/// A record hanging off a symbol - its function information, its DWARF, and
/// the rest of what Go attaches rather than inlines.
#[derive(Clone, Copy, Debug)]
pub struct Aux {
    /// Go's own aux kind.
    pub kind: u8,
    /// The symbol it names.
    pub sym: SymRef,
}

/// A package this object was compiled against, and the fingerprint it saw.
#[derive(Clone, Debug)]
pub struct Imported {
    /// The import path.
    pub path: String,
    /// The fingerprint of the package as this object saw it.
    ///
    /// A mismatch here is how Go refuses to link objects from two different
    /// builds of a dependency, and it is the same argument this project makes
    /// about identity - except Go only checks it at the package boundary.
    pub fingerprint: [u8; 8],
}

/// One Go object, read.
#[derive(Clone, Debug)]
pub struct Object {
    /// Where it came from, for an error message.
    pub from: String,
    /// The preamble's fifth word: the toolchain that wrote it. The magic
    /// cannot say, because it names the format revision instead.
    pub toolchain: String,
    /// The preamble's first line in full.
    pub preamble: String,
    /// THE WHOLE PREAMBLE, because the package's own path is on its second
    /// line and nowhere else.
    ///
    /// An object carries a fingerprint for every package it imports and does
    /// not say in its binary header what package it IS. That is in the text a
    /// reader has to skip past to find the header, which makes the preamble
    /// content rather than decoration.
    pub preamble_body: String,
    /// This object's own fingerprint.
    pub fingerprint: [u8; 8],
    /// The header's flag word, as stored.
    pub flags: u32,
    /// The packages it imports.
    pub imports: Vec<Imported>,
    /// The package paths a [`SymRef`]'s `pkg` indexes, one-based.
    pub packages: Vec<String>,
    /// Source files, in the order the object lists them.
    pub files: Vec<String>,
    /// What it defines.
    pub symbols: Vec<Sym>,
    /// Definitions keyed on a short hash of their own contents.
    pub hashed64defs: Vec<Sym>,
    /// Definitions keyed on a truncated SHA-256 of their own contents.
    pub hasheddefs: Vec<Sym>,
    /// Definitions belonging to no package.
    pub nonpkgdefs: Vec<Sym>,
    /// REFERENCES to symbols belonging to no package, which are a different
    /// table from the definitions and are indexed as though they continued it.
    ///
    /// A `PkgIdxNone` reference's index counts through `nonpkgdefs` first and
    /// then into this list, so `nonpkgdefs.len() + i` is how a relocation
    /// names entry `i`. Their names are not in the record - a `Sym` here
    /// carries an empty name - and come from the RefName block instead, which
    /// is what that block is for: 64,481 of the 163,042 relocation targets in
    /// a hello-world point into these two tables.
    pub nonpkgrefs: Vec<Sym>,
    /// Names for symbols it references but does not define.
    pub refnames: BTreeMap<(u32, u32), String>,
}

impl Object {
    /// The name a `PkgIdxNone` reference at `index` names.
    ///
    /// The index counts through the definitions and then into the references,
    /// as though the two tables were one.
    ///
    /// A NON-PACKAGE REFERENCE CARRIES ITS OWN NAME. The first version of
    /// this looked the name up in the RefName block, on the reasoning that
    /// the block exists for exactly this - and the block is EMPTY in these
    /// objects: `hello.o`'s RefName offset and its end offset are the same
    /// number, 1385. So every such reference came back unnamed, and the one
    /// relocation in the program's entry point - the five-byte
    /// `jmp _rt0_amd64` - resolved to an anonymous symbol and jumped into the
    /// read-only data.
    ///
    /// RefName stays as a fallback because it is where an imported package's
    /// references are named, and those are the 471 of 163,042 that the block
    /// does cover.
    pub fn nonpkg_name(&self, index: u32) -> Option<(String, u16)> {
        let i = index as usize;
        let own = if i < self.nonpkgdefs.len() {
            Some(&self.nonpkgdefs[i])
        } else {
            self.nonpkgrefs.get(i - self.nonpkgdefs.len())
        };
        if let Some(s) = own {
            if !s.name.is_empty() {
                return Some((s.name.clone(), s.abi));
            }
        }
        // A RefName entry carries no ABI, so one that only appears there is
        // taken as ABI0 - which is what a symbol with no wrapper is.
        self.refnames
            .get(&(pkg::NONE, index))
            .cloned()
            .map(|n| (n, 0))
    }

    /// Every symbol name this object defines, in order, skipping the unnamed
    /// metadata symbols.
    pub fn defines(&self) -> Vec<String> {
        self.symbols
            .iter()
            .chain(self.hashed64defs.iter())
            .chain(self.hasheddefs.iter())
            .chain(self.nonpkgdefs.iter())
            .filter(|s| !s.name.is_empty())
            .map(|s| s.name.clone())
            .collect()
    }

    /// Every symbol this object references but does not define.
    pub fn undefined(&self) -> Vec<String> {
        let mine: Vec<String> = self.defines();
        let mut out: Vec<String> = Vec::new();
        for n in self.refnames.values() {
            if !n.is_empty() && !mine.contains(n) && !out.contains(n) {
                out.push(n.clone());
            }
        }
        out
    }
}

/// Whether these bytes open with a Go object's text preamble.
///
/// Checked on the preamble and not the magic, because the magic is 147 bytes
/// in on a real file and a reader has to know what it is holding before it
/// can go looking for it.
pub fn is_go_object(bytes: &[u8]) -> bool {
    bytes.starts_with(b"go object ")
}

/// Read a `u32` at `at`, or say which read ran off the end.
fn u32_at(from: &str, bytes: &[u8], at: usize) -> Result<u32, String> {
    if at + 4 > bytes.len() {
        return Err(format!(
            "{from}: a 4-byte field at {at:#x} runs past the end of {} bytes",
            bytes.len()
        ));
    }
    Ok(u32::from_le_bytes([
        bytes[at],
        bytes[at + 1],
        bytes[at + 2],
        bytes[at + 3],
    ]))
}

/// Read a `u16` at `at`.
fn u16_at(from: &str, bytes: &[u8], at: usize) -> Result<u16, String> {
    if at + 2 > bytes.len() {
        return Err(format!(
            "{from}: a 2-byte field at {at:#x} runs past the end of {} bytes",
            bytes.len()
        ));
    }
    Ok(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
}

/// Read an `i64` at `at`.
fn i64_at(from: &str, bytes: &[u8], at: usize) -> Result<i64, String> {
    if at + 8 > bytes.len() {
        return Err(format!(
            "{from}: an 8-byte field at {at:#x} runs past the end of {} bytes",
            bytes.len()
        ));
    }
    let mut b = [0u8; 8];
    b.copy_from_slice(&bytes[at..at + 8]);
    Ok(i64::from_le_bytes(b))
}

/// One byte at `at`.
fn u8_at(from: &str, bytes: &[u8], at: usize) -> Result<u8, String> {
    bytes.get(at).copied().ok_or_else(|| {
        format!(
            "{from}: a byte at {at:#x} runs past the end of {} bytes",
            bytes.len()
        )
    })
}

/// Resolve a string reference: a length and an offset into the whole object.
fn string_at(from: &str, bytes: &[u8], at: usize) -> Result<String, String> {
    let len = u32_at(from, bytes, at)? as usize;
    let off = u32_at(from, bytes, at + 4)? as usize;
    if len == 0 {
        return Ok(String::new());
    }
    if off + len > bytes.len() {
        return Err(format!(
            "{from}: a string of {len} bytes at {off:#x} runs past the end of \
{} bytes. A string reference is a length and an offset into the object, and \
the strings sit immediately after the {HEADER_SIZE}-byte header rather than \
in a block of their own",
            bytes.len()
        ));
    }
    Ok(String::from_utf8_lossy(&bytes[off..off + len]).into_owned())
}

/// Read a symbol reference.
fn symref_at(from: &str, bytes: &[u8], at: usize) -> Result<SymRef, String> {
    Ok(SymRef {
        pkg: u32_at(from, bytes, at)?,
        sym: u32_at(from, bytes, at + 4)?,
    })
}

/// Where `needle` first appears in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    (0..=haystack.len() - needle.len()).find(|&i| &haystack[i..i + needle.len()] == needle)
}

/// Read one Go object out of the bytes of an archive member.
///
/// `from` names the member for errors and is not read for anything else.
pub fn parse(from: &str, member: &[u8]) -> Result<Object, String> {
    if !is_go_object(member) {
        return Err(format!(
            "{from}: not a Go object. A Go object member opens with the text \
`go object <goos> <goarch> <version>`, and these bytes open with {:?}",
            String::from_utf8_lossy(&member[..member.len().min(16)])
        ));
    }
    // THE PREAMBLE ENDS AT A LINE HOLDING ONE `!`, AND THE BINARY HEADER
    // STARTS AFTER IT.
    //
    // On the object measured here that is byte 147. Treating byte zero as the
    // magic reads `go objec` and reports the wrong kind of file - which is the
    // first thing this reader did.
    let Some(bang) = find(member, b"\n!\n") else {
        return Err(format!(
            "{from}: a Go object's text preamble ends with a line holding just \
`!`, and there is no such line, so where the binary header starts cannot be \
known"
        ));
    };
    let start = bang + 3;
    let body = &member[start..];
    let preamble = String::from_utf8_lossy(&member[..bang]).into_owned();
    let first_line = preamble.lines().next().unwrap_or_default().to_string();
    // `go object linux amd64 go1.27.3 GOAMD64=v1 ...`
    let toolchain = first_line
        .split_whitespace()
        .nth(4)
        .unwrap_or_default()
        .to_string();

    if body.len() < HEADER_SIZE {
        return Err(format!(
            "{from}: the binary header is {HEADER_SIZE} bytes and only {} \
remain after the preamble",
            body.len()
        ));
    }
    if &body[..8] != MAGIC.as_slice() {
        return Err(format!(
            "{from}: the magic after the preamble is {:?} and this reader \
knows {:?}. The magic names the FORMAT revision rather than the toolchain, so \
a new Go release does not change it - a different value here is a different \
format",
            String::from_utf8_lossy(&body[..8]),
            String::from_utf8_lossy(MAGIC.as_slice())
        ));
    }
    let mut fingerprint = [0u8; 8];
    fingerprint.copy_from_slice(&body[8..16]);
    let flags = u32_at(from, body, 16)?;
    let mut offs = [0u32; NBLK];
    for (i, o) in offs.iter_mut().enumerate() {
        *o = u32_at(from, body, 20 + i * 4)?;
    }
    // THE END OFFSET IS A CHECKABLE FACT, SO IT IS CHECKED. It said 1385 on
    // the object measured here, against a member of 1532 bytes and a preamble
    // of 147 - which is how the preamble's length was confirmed rather than
    // assumed.
    let end = offs[blk::END] as usize;
    if end > body.len() {
        return Err(format!(
            "{from}: the header says the object ends at {end} and there are \
only {} bytes after the preamble",
            body.len()
        ));
    }
    // The blocks have to run forwards, or every length computed from a pair of
    // them is a wrapped subtraction rather than a size.
    for i in 1..NBLK {
        if offs[i] < offs[i - 1] {
            return Err(format!(
                "{from}: block {i} starts at {} and block {} starts at {}, so \
the blocks do not run forwards and no block's length can be taken from the \
pair",
                offs[i],
                i - 1,
                offs[i - 1]
            ));
        }
    }
    let blk_at = |i: usize| offs[i] as usize;

    // ---- the packages it was compiled against
    let mut imports = Vec::new();
    let mut at = blk_at(blk::AUTOLIB);
    while at + IMPORTED_PKG_SIZE <= blk_at(blk::PKG_IDX) {
        let path = string_at(from, body, at)?;
        let mut fp = [0u8; 8];
        fp.copy_from_slice(&body[at + 8..at + 16]);
        imports.push(Imported {
            path,
            fingerprint: fp,
        });
        at += IMPORTED_PKG_SIZE;
    }

    // ---- the package table a SymRef's `pkg` indexes
    let mut packages = Vec::new();
    let mut at = blk_at(blk::PKG_IDX);
    while at + STRING_REF_SIZE <= blk_at(blk::FILE) {
        packages.push(string_at(from, body, at)?);
        at += STRING_REF_SIZE;
    }

    // ---- source files
    let mut files = Vec::new();
    let mut at = blk_at(blk::FILE);
    while at + STRING_REF_SIZE <= blk_at(blk::SYMDEF) {
        files.push(string_at(from, body, at)?);
        at += STRING_REF_SIZE;
    }

    let read_sym = |at: usize| -> Result<Sym, String> {
        Ok(Sym {
            name: string_at(from, body, at)?,
            abi: u16_at(from, body, at + 8)?,
            kind: u8_at(from, body, at + 10)?,
            flag: u8_at(from, body, at + 11)?,
            flag2: u8_at(from, body, at + 12)?,
            size: u32_at(from, body, at + 13)?,
            align: u32_at(from, body, at + 17)?,
            data: Vec::new(),
            relocs: Vec::new(),
            aux: Vec::new(),
        })
    };
    let idx = |block: usize, i: usize| -> Result<usize, String> {
        Ok(u32_at(from, body, blk_at(block) + i * 4)? as usize)
    };

    // ---- the definitions, and the three index arrays that cut up their
    // relocations, aux records and data.
    //
    // THE INDEX ARRAYS SPAN ALL FOUR TABLES, IN ORDER: the package's own
    // definitions, the short-hashed, the hashed, then the ones belonging to
    // no package. `rt0_linux_amd64.o` has 6 + 0 + 8 + 2 = 16 definitions and
    // its DataIdx holds 17 entries, which is how that was settled rather than
    // assumed.
    //
    // The first version of this reader attached data, relocations and aux
    // records to the first table only and read the other three with sizes and
    // no bytes. Nothing complained: `_rt0_amd64_linux` came out as a 5-byte
    // function carrying zero bytes, got an address like everything else, and
    // the program segfaulted on its own entry instruction because the entry
    // was five zero bytes.
    //
    // Each array holds N+1 entries for N definitions: definition `i` owns
    // everything from entry `i` up to entry `i + 1`, and the last entry is
    // the total.
    let n_own = (blk_at(blk::HASHED64DEF) - blk_at(blk::SYMDEF)) / SYM_SIZE;
    let n_hashed64 = (blk_at(blk::HASHEDDEF) - blk_at(blk::HASHED64DEF)) / SYM_SIZE;
    let n_hashed = (blk_at(blk::NONPKGDEF) - blk_at(blk::HASHEDDEF)) / SYM_SIZE;
    let n_nonpkg = (blk_at(blk::NONPKGREF) - blk_at(blk::NONPKGDEF)) / SYM_SIZE;
    let total_defs = n_own + n_hashed64 + n_hashed + n_nonpkg;

    // The arrays say how many definitions they cover, and that has to agree.
    let data_entries = (blk_at(blk::RELOC) - blk_at(blk::DATA_IDX)) / 4;
    if data_entries != total_defs + 1 {
        return Err(format!(
            "{from}: the four definition tables hold {total_defs} symbols and \
the data index has {data_entries} entries, which covers {}. Those two have to \
agree, because a symbol's bytes are the span between its own entry and the \
next one",
            data_entries.saturating_sub(1)
        ));
    }

    let read_body = |g: usize, s: &mut Sym| -> Result<(), String> {
        let (d0, d1) = (idx(blk::DATA_IDX, g)?, idx(blk::DATA_IDX, g + 1)?);
        let (b0, b1) = (blk_at(blk::DATA) + d0, blk_at(blk::DATA) + d1);
        if d1 < d0 || b1 > body.len() {
            return Err(format!(
                "{from}: definition {g} claims data from {b0:#x} to {b1:#x}, \
which is not a range inside {} bytes",
                body.len()
            ));
        }
        s.data = body[b0..b1].to_vec();

        let (r0, r1) = (idx(blk::RELOC_IDX, g)?, idx(blk::RELOC_IDX, g + 1)?);
        if r1 < r0 {
            return Err(format!(
                "{from}: definition {g} claims relocations {r0}..{r1}, which \
runs backwards"
            ));
        }
        for r in r0..r1 {
            let at = blk_at(blk::RELOC) + r * RELOC_SIZE;
            s.relocs.push(Reloc {
                off: u32_at(from, body, at)? as i32,
                size: u8_at(from, body, at + 4)?,
                kind: u16_at(from, body, at + 5)?,
                add: i64_at(from, body, at + 7)?,
                sym: symref_at(from, body, at + 15)?,
            });
        }

        let (a0, a1) = (idx(blk::AUX_IDX, g)?, idx(blk::AUX_IDX, g + 1)?);
        if a1 < a0 {
            return Err(format!(
                "{from}: definition {g} claims aux records {a0}..{a1}, which \
runs backwards"
            ));
        }
        for a in a0..a1 {
            let at = blk_at(blk::AUX) + a * AUX_SIZE;
            s.aux.push(Aux {
                kind: u8_at(from, body, at)?,
                sym: symref_at(from, body, at + 1)?,
            });
        }
        Ok(())
    };

    let mut global = 0usize;
    let mut symbols = Vec::with_capacity(n_own);
    for i in 0..n_own {
        let mut s = read_sym(blk_at(blk::SYMDEF) + i * SYM_SIZE)?;
        read_body(global, &mut s)?;
        global += 1;
        symbols.push(s);
    }
    let mut hashed64defs = Vec::with_capacity(n_hashed64);
    for i in 0..n_hashed64 {
        let mut s = read_sym(blk_at(blk::HASHED64DEF) + i * SYM_SIZE)?;
        read_body(global, &mut s)?;
        global += 1;
        hashed64defs.push(s);
    }
    let mut hasheddefs = Vec::with_capacity(n_hashed);
    for i in 0..n_hashed {
        let mut s = read_sym(blk_at(blk::HASHEDDEF) + i * SYM_SIZE)?;
        read_body(global, &mut s)?;
        global += 1;
        hasheddefs.push(s);
    }
    let mut nonpkgdefs = Vec::with_capacity(n_nonpkg);
    for i in 0..n_nonpkg {
        let mut s = read_sym(blk_at(blk::NONPKGDEF) + i * SYM_SIZE)?;
        read_body(global, &mut s)?;
        global += 1;
        nonpkgdefs.push(s);
    }

    // ---- references to symbols belonging to no package
    let mut nonpkgrefs = Vec::new();
    let mut at = blk_at(blk::NONPKGREF);
    while at + SYM_SIZE <= blk_at(blk::REF_FLAGS) {
        nonpkgrefs.push(read_sym(at)?);
        at += SYM_SIZE;
    }

    // ---- names for referenced symbols
    let mut refnames = BTreeMap::new();
    let mut at = blk_at(blk::REF_NAME);
    while at + REF_NAME_SIZE <= end {
        let r = symref_at(from, body, at)?;
        let name = string_at(from, body, at + 8)?;
        refnames.insert((r.pkg, r.sym), name);
        at += REF_NAME_SIZE;
    }

    Ok(Object {
        from: from.to_string(),
        toolchain,
        preamble: first_line,
        preamble_body: preamble,
        fingerprint,
        flags,
        imports,
        packages,
        files,
        symbols,
        hashed64defs,
        hasheddefs,
        nonpkgdefs,
        nonpkgrefs,
        refnames,
    })
}

/// Go's symbol kinds, named, for a report.
///
/// FROM `cmd/internal/objabi/symkind.go`, NOT FROM MEMORY. The first version
/// of this table was written from memory and was wrong in a way that read
/// perfectly: it called `main..inittask` a string where it is no-pointer data,
/// and the three unnamed symbols in a one-line Go program "go func" where they
/// are DWARF function and line entries. `go tool nm` on the same object said
/// `D` for the first of those, which is what caught it. A table of plausible
/// names is worse than no table, because nothing about the output looks wrong.
pub fn kind_name(kind: u8) -> &'static str {
    match kind {
        0 => "none",
        1 => "text",
        2 => "text, FIPS",
        3 => "read-only data",
        4 => "read-only data, FIPS",
        5 => "no-pointer data",
        6 => "no-pointer data, FIPS",
        7 => "data",
        8 => "data, FIPS",
        9 => "bss",
        10 => "no-pointer bss",
        11 => "thread-local bss",
        12 => "dwarf unit info",
        13 => "dwarf constant",
        14 => "dwarf function",
        15 => "dwarf abstract function",
        16 => "dwarf type",
        17 => "dwarf variable",
        18 => "dwarf range",
        19 => "dwarf location",
        20 => "dwarf lines",
        21 => "dwarf address",
        22 => "fuzzer counter",
        23 => "coverage counter",
        24 => "coverage aux variable",
        25 => "unwind information",
        _ => "a kind this reader does not know",
    }
}

/// Read every Go object out of an archive and report what is in it.
///
/// Reached from `librarian goobj <path>`. Reports rather than links, because
/// linking needs the two things named in the module note.
pub fn read_cmd(path: &std::path::Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !crate::elf::is_archive(&bytes) {
        // A bare member, which is what `go tool compile` writes when asked for
        // one, is read directly.
        let o = parse(&path.display().to_string(), &bytes)?;
        report(&o);
        return Ok(());
    }
    let members = crate::elf::ar_members(&path.display().to_string(), &bytes)?;
    let mut read = 0usize;
    for (name, mb) in &members {
        if !is_go_object(mb) {
            println!("  {name:<12} {} bytes, not an object", mb.len());
            continue;
        }
        if name == "__.PKGDEF" {
            // The export data, which is a Go object by format and a published
            // surface by purpose. This project has a module for exactly that
            // question, so it is named rather than parsed as code.
            println!(
                "  {name:<12} {} bytes, the export data another compilation \
reads - a published surface, which is crate::interface's question",
                mb.len()
            );
            continue;
        }
        let o = parse(&format!("{}({name})", path.display()), mb)?;
        report(&o);
        read += 1;
    }
    if read == 0 {
        return Err(format!(
            "{}: an archive with no Go object member in it. `go tool compile` \
writes `__.PKGDEF` and `_go_.o`, and only the second is an object",
            path.display()
        ));
    }
    Ok(())
}

/// Print one object.
fn report(o: &Object) {
    println!("{}", o.from);
    println!("  preamble    {}", o.preamble);
    println!("  toolchain   {}", o.toolchain);
    println!("  fingerprint {}", hex(&o.fingerprint));
    println!("  flags       {:#x}", o.flags);
    if !o.imports.is_empty() {
        println!("  imports");
        for i in &o.imports {
            println!("    {:<28} {}", i.path, hex(&i.fingerprint));
        }
    }
    if !o.files.is_empty() {
        println!("  files       {}", o.files.join(", "));
    }
    // FOUR TABLES, COUNTED SEPARATELY. The earlier wording - "5 symbols, 2 of
    // them belonging to no package" - read as though the 2 were part of the 5,
    // and they are a different table.
    println!(
        "  defines     {} in this package, {} short-hashed, {} hashed, {} in \
no package",
        o.symbols.len(),
        o.hashed64defs.len(),
        o.hasheddefs.len(),
        o.nonpkgdefs.len()
    );
    if !o.nonpkgrefs.is_empty() {
        println!(
            "  references  {} symbol(s) belonging to no package",
            o.nonpkgrefs.len()
        );
    }
    for s in o
        .symbols
        .iter()
        .chain(o.hashed64defs.iter())
        .chain(o.hasheddefs.iter())
        .chain(o.nonpkgdefs.iter())
    {
        let name = if s.name.is_empty() {
            "(unnamed metadata)"
        } else {
            &s.name
        };
        println!(
            "    {:<40} {:<22} abi {} size {} align {} data {} relocs {} aux {}",
            name,
            kind_name(s.kind),
            s.abi,
            s.size,
            s.align,
            s.data.len(),
            s.relocs.len(),
            s.aux.len()
        );
    }
    let u = o.undefined();
    if !u.is_empty() {
        println!("  wants       {}", u.join(", "));
    }
}

/// Bytes as hex, for a fingerprint.
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build an object by hand, so the reader is checked on both hosts rather
    /// than only where Go is installed.
    ///
    /// The shape is the real one: a text preamble, a 96-byte header, the
    /// strings straight after it, then the blocks. One defined symbol with one
    /// byte of data, one relocation and no aux records.
    fn hand_built() -> Vec<u8> {
        let preamble = b"go object linux amd64 go1.27.3 GOAMD64=v1\nmain\n\n!\n";
        let mut body: Vec<u8> = Vec::new();
        body.extend(MAGIC.iter());
        body.extend([1u8, 2, 3, 4, 5, 6, 7, 8]); // fingerprint
        body.extend(0u32.to_le_bytes()); // flags
        let offs_at = body.len();
        body.extend([0u8; NBLK * 4]);
        assert_eq!(body.len(), HEADER_SIZE, "the header is a fixed 96 bytes");

        // strings, immediately after the header
        let name_off = body.len() as u32;
        let name = b"main.main";
        body.extend(name.iter());
        let pkg_off = body.len() as u32;
        let pkgname = b"runtime";
        body.extend(pkgname.iter());

        let mut offs = [0u32; NBLK];
        // autolib: one imported package
        offs[blk::AUTOLIB] = body.len() as u32;
        body.extend((pkgname.len() as u32).to_le_bytes());
        body.extend(pkg_off.to_le_bytes());
        body.extend([9u8, 9, 9, 9, 9, 9, 9, 9]);
        // pkgidx: one entry
        offs[blk::PKG_IDX] = body.len() as u32;
        body.extend((pkgname.len() as u32).to_le_bytes());
        body.extend(pkg_off.to_le_bytes());
        // file: none
        offs[blk::FILE] = body.len() as u32;
        // symdef: one symbol
        offs[blk::SYMDEF] = body.len() as u32;
        body.extend((name.len() as u32).to_le_bytes());
        body.extend(name_off.to_le_bytes());
        body.extend(1u16.to_le_bytes()); // abi
        body.push(1); // kind: text
        body.push(0); // flag
        body.push(0); // flag2
        body.extend(1u32.to_le_bytes()); // size
        body.extend(8u32.to_le_bytes()); // align
        for b in [
            blk::HASHED64DEF,
            blk::HASHEDDEF,
            blk::NONPKGDEF,
            blk::NONPKGREF,
            blk::REF_FLAGS,
            blk::HASH64,
            blk::HASH,
        ] {
            offs[b] = body.len() as u32;
        }
        // relocidx: two entries for one symbol - 0 and 1
        offs[blk::RELOC_IDX] = body.len() as u32;
        body.extend(0u32.to_le_bytes());
        body.extend(1u32.to_le_bytes());
        // auxidx: 0 and 0
        offs[blk::AUX_IDX] = body.len() as u32;
        body.extend(0u32.to_le_bytes());
        body.extend(0u32.to_le_bytes());
        // dataidx: 0 and 1
        offs[blk::DATA_IDX] = body.len() as u32;
        body.extend(0u32.to_le_bytes());
        body.extend(1u32.to_le_bytes());
        // reloc: one
        offs[blk::RELOC] = body.len() as u32;
        body.extend(4u32.to_le_bytes()); // off
        body.push(8); // size
        body.extend(7u16.to_le_bytes()); // kind
        body.extend(16i64.to_le_bytes()); // add
        body.extend(pkg::SELF.to_le_bytes());
        body.extend(0u32.to_le_bytes());
        // aux: none
        offs[blk::AUX] = body.len() as u32;
        // data: one byte
        offs[blk::DATA] = body.len() as u32;
        body.push(0xc3);
        // refname: one
        offs[blk::REF_NAME] = body.len() as u32;
        body.extend(pkg::NONE.to_le_bytes());
        body.extend(3u32.to_le_bytes());
        body.extend((pkgname.len() as u32).to_le_bytes());
        body.extend(pkg_off.to_le_bytes());
        offs[blk::END] = body.len() as u32;

        for (i, o) in offs.iter().enumerate() {
            let at = offs_at + i * 4;
            body[at..at + 4].copy_from_slice(&o.to_le_bytes());
        }
        let mut out = preamble.to_vec();
        out.extend(body);
        out
    }

    #[test]
    fn the_header_is_found_after_the_text_preamble() {
        let o = parse("hand-built", &hand_built()).expect("a Go object");
        assert_eq!(o.toolchain, "go1.27.3");
        assert_eq!(o.preamble, "go object linux amd64 go1.27.3 GOAMD64=v1");
        assert_eq!(hex(&o.fingerprint), "0102030405060708");
    }

    /// The magic sits 147 bytes into a real file. Reading byte zero gets
    /// `go objec`, which is the preamble and not the magic, and the first
    /// version of this reader reported the wrong kind of file because of it.
    #[test]
    fn byte_zero_is_not_the_magic() {
        let bytes = hand_built();
        assert_eq!(&bytes[..8], b"go objec");
        assert_ne!(&bytes[..8], MAGIC.as_slice());
    }

    #[test]
    fn a_symbol_carries_its_data_its_relocations_and_its_size() {
        let o = parse("hand-built", &hand_built()).expect("a Go object");
        assert_eq!(o.symbols.len(), 1);
        let s = &o.symbols[0];
        assert_eq!(s.name, "main.main");
        assert_eq!(kind_name(s.kind), "text");
        assert_eq!(s.abi, 1);
        assert_eq!(s.size, 1);
        assert_eq!(s.align, 8);
        assert_eq!(s.data, vec![0xc3]);
        assert_eq!(s.relocs.len(), 1);
        assert_eq!(s.relocs[0].off, 4);
        assert_eq!(s.relocs[0].size, 8);
        assert_eq!(s.relocs[0].kind, 7);
        assert_eq!(s.relocs[0].add, 16);
        assert_eq!(s.relocs[0].sym.pkg, pkg::SELF);
        assert!(s.aux.is_empty());
    }

    #[test]
    fn the_imported_package_carries_the_fingerprint_it_was_seen_with() {
        let o = parse("hand-built", &hand_built()).expect("a Go object");
        assert_eq!(o.imports.len(), 1);
        assert_eq!(o.imports[0].path, "runtime");
        // The template writes decimal 9, which is 0x09 - the first version of
        // this assertion expected "99" and the reader was right.
        assert_eq!(hex(&o.imports[0].fingerprint), "0909090909090909");
    }

    /// The special package indices count DOWN from the top of the range, so a
    /// reader that treats a large index as an ordinary one reads the wrong
    /// table. Each is checked by value rather than by magnitude.
    #[test]
    fn a_special_package_index_names_a_table_rather_than_a_package() {
        assert_eq!(SymRef { pkg: pkg::SELF, sym: 0 }.table(), "this object");
        assert_eq!(
            SymRef { pkg: pkg::BUILTIN, sym: 0 }.table(),
            "a runtime builtin"
        );
        assert_eq!(SymRef { pkg: pkg::NONE, sym: 0 }.table(), "no package");
        assert_eq!(SymRef { pkg: 1, sym: 0 }.table(), "an imported package");
        assert!(SymRef { pkg: 0, sym: 0 }.is_nil());
        // And they really do descend, which is the part that surprises.
        assert!(pkg::SELF < pkg::BUILTIN);
        assert!(pkg::BUILTIN < pkg::HASHED);
        assert!(pkg::HASHED < pkg::HASHED64);
        assert!(pkg::HASHED64 < pkg::NONE);
    }

    #[test]
    fn something_that_is_not_a_go_object_is_refused_by_name() {
        let e = parse("x.o", b"\x7fELF\x02\x01\x01").expect_err("an ELF object");
        assert!(e.contains("not a Go object"), "{e}");
    }

    #[test]
    fn a_preamble_with_no_terminator_is_refused() {
        let e = parse("x.o", b"go object linux amd64 go1.27.3\nmain\n")
            .expect_err("no bang line");
        assert!(e.contains("holding just"), "{e}");
    }

    /// A header whose blocks run backwards would make every length a wrapped
    /// subtraction, so it is refused before any of them is taken.
    #[test]
    fn blocks_that_run_backwards_are_refused() {
        let mut bytes = hand_built();
        let bang = find(&bytes, b"\n!\n").expect("the terminator") + 3;
        // Point the file block before the autolib block.
        let at = bang + 20 + blk::FILE * 4;
        bytes[at..at + 4].copy_from_slice(&0u32.to_le_bytes());
        let e = parse("x.o", &bytes).expect_err("backwards blocks");
        assert!(e.contains("do not run forwards"), "{e}");
    }

    /// The last block offset is a fact the file states about itself, so a file
    /// that claims to end past its own bytes is refused rather than read to
    /// whatever is there.
    #[test]
    fn an_end_past_the_bytes_is_refused() {
        let mut bytes = hand_built();
        let bang = find(&bytes, b"\n!\n").expect("the terminator") + 3;
        let at = bang + 20 + blk::END * 4;
        bytes[at..at + 4].copy_from_slice(&999_999u32.to_le_bytes());
        let e = parse("x.o", &bytes).expect_err("end past the bytes");
        assert!(e.contains("says the object ends at"), "{e}");
    }
    /// PINNED TO `cmd/internal/objabi/symkind.go`, because the first version of
    /// this table was written from memory and every wrong name still read like
    /// a real one. These five are the ones a one-line Go program actually
    /// produces, which is why they are the ones chosen.
    #[test]
    fn the_symbol_kinds_are_gos_own_numbering() {
        assert_eq!(kind_name(1), "text", "STEXT is 1");
        assert_eq!(kind_name(5), "no-pointer data", "SNOPTRDATA is 5");
        assert_eq!(kind_name(7), "data", "SDATA is 7");
        assert_eq!(kind_name(12), "dwarf unit info", "SDWARFCUINFO is 12");
        assert_eq!(kind_name(14), "dwarf function", "SDWARFFCN is 14");
        assert_eq!(kind_name(20), "dwarf lines", "SDWARFLINES is 20");
        // And the names this table used to give those same numbers, so the
        // mistake cannot come back wearing its old clothes.
        for (n, wrong) in [(5u8, "string"), (7, "go func"), (12, "bss")] {
            assert_ne!(kind_name(n), wrong, "kind {n} was called {wrong} once");
        }
    }
}
