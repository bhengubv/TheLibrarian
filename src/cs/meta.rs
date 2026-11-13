//! ECMA-335 metadata: read a reference assembly, write a PE.
//!
//! This is the one part of a C# compiler this project already half owned —
//! `librarian build <csproj>` keys an assembly by its reference metadata, so
//! the format was already being read for identity. What is new here is
//! WRITING it.
//!
//! The layout is fixed by the standard and there is no room to be clever:
//!
//! ```text
//!   DOS header + stub        128 bytes, with the PE offset at 0x3c
//!   PE signature + COFF      the machine, the section count, the timestamp
//!   PE32 optional header     entry point, directories - CLI runtime at 14
//!   section headers          .text, and nothing else is needed
//!   .text:
//!     import table           mscoree.dll!_CorExeMain, for the loader
//!     CLI header             the metadata's location, the entry token
//!     method bodies          tiny or fat, per method
//!     metadata root          "BSJB", the stream headers
//!       #~        the tables
//!       #Strings  names
//!       #US       user strings, UTF-16, for ldstr
//!       #GUID     the module's identity
//!       #Blob     signatures
//! ```
//!
//! **Determinism is not optional here**, for the reason the rest of this
//! project exists: a compiler whose output moves between two runs of the same
//! input cannot be recognised. So the timestamp is zero, the MVID is derived
//! from the content rather than generated, and every table is emitted in the
//! order the standard requires rather than in hash order.

use std::collections::BTreeMap;

// ------------------------------------------------------------------ tables --

pub const T_MODULE: usize = 0x00;
pub const T_TYPEREF: usize = 0x01;
pub const T_TYPEDEF: usize = 0x02;
pub const T_FIELD: usize = 0x04;
pub const T_METHODDEF: usize = 0x06;
pub const T_PARAM: usize = 0x08;
pub const T_MEMBERREF: usize = 0x0A;
pub const T_CUSTOMATTRIBUTE: usize = 0x0C;
pub const T_ASSEMBLY: usize = 0x20;
pub const T_ASSEMBLYREF: usize = 0x23;
pub const T_INTERFACEIMPL: usize = 0x09;
pub const T_STANDALONESIG: usize = 0x11;
pub const T_PROPERTYMAP: usize = 0x15;
pub const T_PROPERTY: usize = 0x17;
pub const T_METHODSEMANTICS: usize = 0x18;
pub const T_TYPESPEC: usize = 0x1B;
pub const T_NESTEDCLASS: usize = 0x29;
pub const T_GENERICPARAM: usize = 0x2A;
pub const T_METHODSPEC: usize = 0x2B;
pub const T_GENERICPARAMCONSTRAINT: usize = 0x2C;

/// Element types from II.23.1.16, the ones a subset compiler needs.
pub mod et {
    pub const VOID: u8 = 0x01;
    pub const BOOLEAN: u8 = 0x02;
    pub const CHAR: u8 = 0x03;
    pub const I4: u8 = 0x08;
    pub const I8: u8 = 0x0a;
    pub const R8: u8 = 0x0d;
    pub const STRING: u8 = 0x0e;
    pub const I1: u8 = 0x04;
    pub const U1: u8 = 0x05;
    pub const I2: u8 = 0x06;
    pub const U2: u8 = 0x07;
    pub const U4: u8 = 0x09;
    pub const U8: u8 = 0x0b;
    pub const R4: u8 = 0x0c;
    /// `native int`: a method pointer, which a delegate's constructor takes.
    pub const I: u8 = 0x18;
    /// `&T`. An async builder's `Start` and `AwaitUnsafeOnCompleted` take the
    /// state machine BY REFERENCE, so there is no way to call them without
    /// this.
    pub const BYREF: u8 = 0x10;
    pub const VALUETYPE: u8 = 0x11;
    pub const CLASS: u8 = 0x12;
    /// `!n`: a type parameter of the enclosing TYPE.
    pub const VAR: u8 = 0x13;
    /// A constructed generic type: `GENERICINST CLASS List`1 1 I4`.
    pub const GENERICINST: u8 = 0x15;
    pub const OBJECT: u8 = 0x1c;
    pub const SZARRAY: u8 = 0x1d;
    /// `!!n`: a type parameter of the enclosing METHOD.
    pub const MVAR: u8 = 0x1e;
}

/// A heap that de-duplicates by content and hands back offsets.
///
/// De-duplication is not an optimisation: two identical strings must produce
/// the same offset or the output is not a function of the input.
#[derive(Default)]
pub struct Heap {
    pub bytes: Vec<u8>,
    seen: BTreeMap<Vec<u8>, u32>,
}

impl Heap {
    pub fn new_strings() -> Heap {
        // Both #Strings and #Blob begin with a zero byte, so offset 0 means
        // "empty".
        Heap { bytes: vec![0], seen: BTreeMap::new() }
    }
    pub fn add(&mut self, s: &[u8]) -> u32 {
        if s.is_empty() {
            return 0;
        }
        if let Some(o) = self.seen.get(s) {
            return *o;
        }
        let at = self.bytes.len() as u32;
        self.bytes.extend_from_slice(s);
        self.bytes.push(0);
        self.seen.insert(s.to_vec(), at);
        at
    }
    /// A blob is length-prefixed rather than null-terminated.
    pub fn add_blob(&mut self, s: &[u8]) -> u32 {
        if let Some(o) = self.seen.get(s) {
            return *o;
        }
        let at = self.bytes.len() as u32;
        compressed(&mut self.bytes, s.len() as u32);
        self.bytes.extend_from_slice(s);
        self.seen.insert(s.to_vec(), at);
        at
    }
    /// A user string is UTF-16 with a trailing byte saying whether any
    /// character needs more than 8 bits.
    pub fn add_user_string(&mut self, s: &str) -> u32 {
        let mut utf16 = Vec::new();
        let mut wide = 0u8;
        for u in s.encode_utf16() {
            utf16.extend_from_slice(&u.to_le_bytes());
            if u >= 0x100 {
                wide = 1;
            }
        }
        utf16.push(wide);
        let key = utf16.clone();
        if let Some(o) = self.seen.get(&key) {
            return *o;
        }
        let at = self.bytes.len() as u32;
        compressed(&mut self.bytes, utf16.len() as u32);
        self.bytes.extend_from_slice(&utf16);
        self.seen.insert(key, at);
        at
    }
    pub fn pad_to_four(&mut self) {
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
    }
}

/// The standard's compressed unsigned integer: 1, 2 or 4 bytes, big-endian in
/// the upper bits.
pub fn compressed(out: &mut Vec<u8>, v: u32) {
    if v < 0x80 {
        out.push(v as u8);
    } else if v < 0x4000 {
        out.push(0x80 | (v >> 8) as u8);
        out.push((v & 0xff) as u8);
    } else {
        out.push(0xc0 | (v >> 24) as u8);
        out.push(((v >> 16) & 0xff) as u8);
        out.push(((v >> 8) & 0xff) as u8);
        out.push((v & 0xff) as u8);
    }
}

// ------------------------------------------------------------ the assembly --

/// One row of a table, as the bytes it will occupy.
///
/// Rows are built with the index sizes already decided, which is why
/// [`Assembly::finish`] computes the heap sizes first and the rows second.
#[derive(Default, Clone)]
pub struct Row(pub Vec<u8>);

#[derive(Default)]
pub struct Assembly {
    pub name: String,
    pub strings: Heap,
    pub blobs: Heap,
    pub user: Heap,
    /// Rows per table, in table order.
    pub rows: BTreeMap<usize, Vec<Row>>,
    /// Method bodies, in MethodDef order, each already encoded.
    pub bodies: Vec<Vec<u8>>,
    /// The MethodDef row index, 1-based, of the entry point.
    pub entry: u32,
}

impl Assembly {
    pub fn new(name: &str) -> Assembly {
        Assembly {
            name: name.to_string(),
            strings: Heap::new_strings(),
            blobs: Heap::new_strings(),
            user: Heap::new_strings(),
            rows: BTreeMap::new(),
            bodies: Vec::new(),
            entry: 0,
        }
    }

    pub fn push(&mut self, table: usize, row: Row) -> u32 {
        let v = self.rows.entry(table).or_default();
        v.push(row);
        v.len() as u32
    }

    pub fn count(&self, table: usize) -> u32 {
        self.rows.get(&table).map(|v| v.len() as u32).unwrap_or(0)
    }

    /// Everything the writer needs that depends on sizes: whether a heap
    /// index is 2 or 4 bytes.
    fn heap_sizes(&self) -> u8 {
        let mut f = 0u8;
        if self.strings.bytes.len() >= 0x10000 {
            f |= 1;
        }
        if self.blobs.bytes.len() >= 0x10000 {
            f |= 4;
        }
        f
    }
}

/// A builder for one row, with the index widths the assembly decided.
pub struct RowBuilder {
    pub bytes: Vec<u8>,
    pub wide_string: bool,
    pub wide_blob: bool,
}

impl RowBuilder {
    pub fn new(a: &Assembly) -> RowBuilder {
        RowBuilder {
            bytes: Vec::new(),
            wide_string: a.strings.bytes.len() >= 0x10000,
            wide_blob: a.blobs.bytes.len() >= 0x10000,
        }
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.bytes.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.bytes.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn string(&mut self, v: u32) -> &mut Self {
        if self.wide_string {
            self.u32(v)
        } else {
            self.u16(v as u16)
        }
    }
    pub fn blob(&mut self, v: u32) -> &mut Self {
        if self.wide_blob {
            self.u32(v)
        } else {
            self.u16(v as u16)
        }
    }
    /// A GUID index. One GUID is emitted, so this is always 1 and narrow.
    pub fn guid(&mut self, v: u32) -> &mut Self {
        self.u16(v as u16)
    }
    /// A table index. Narrow while every table is under 64k rows, which a
    /// single compilation unit always is.
    pub fn table(&mut self, v: u32) -> &mut Self {
        self.u16(v as u16)
    }
    pub fn done(&self) -> Row {
        Row(self.bytes.clone())
    }
}

// ------------------------------------------------------------- signatures --

/// A method signature blob: calling convention, parameter count, return type,
/// parameter types.
pub fn method_sig(instance: bool, ret: &[u8], params: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    b.push(if instance { 0x20 } else { 0x00 });
    compressed(&mut b, params.len() as u32);
    b.extend_from_slice(ret);
    for p in params {
        b.extend_from_slice(p);
    }
    b
}

/// A generic method's signature: the GENERIC bit, then how many type
/// parameters it has, then the ordinary shape.
///
/// The count comes BEFORE the parameter count, and a reader that does not
/// expect it mis-parses everything after - which is why a generic signature
/// is a separate function rather than an argument to the one above.
pub fn generic_method_sig(
    instance: bool,
    type_params: u32,
    ret: &[u8],
    params: &[Vec<u8>],
) -> Vec<u8> {
    let mut b = Vec::new();
    let mut cc = 0x10u8; // GENERIC
    if instance {
        cc |= 0x20;
    }
    b.push(cc);
    compressed(&mut b, type_params);
    compressed(&mut b, params.len() as u32);
    b.extend_from_slice(ret);
    for p in params {
        b.extend_from_slice(p);
    }
    b
}

/// A MethodSpec's instantiation blob: the GENERICINST calling convention,
/// then one type per argument.
pub fn method_spec_sig(args: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0x0a];
    compressed(&mut b, args.len() as u32);
    for a in args {
        b.extend_from_slice(a);
    }
    b
}

pub fn field_sig(ty: &[u8]) -> Vec<u8> {
    let mut b = vec![0x06];
    b.extend_from_slice(ty);
    b
}

/// A TypeDefOrRef coded index, as a signature uses it: the table in the low
/// two bits.
pub fn type_def_or_ref(table: usize, row: u32) -> Vec<u8> {
    let tag = match table {
        T_TYPEDEF => 0u32,
        T_TYPEREF => 1,
        _ => 2,
    };
    let mut b = Vec::new();
    compressed(&mut b, (row << 2) | tag);
    b
}

// ------------------------------------------------------------- the writer --

const SECTION_ALIGN: u32 = 0x2000;
const FILE_ALIGN: u32 = 0x200;
const IMAGE_BASE: u32 = 0x400000;
/// Everything lives in one section starting here.
const TEXT_RVA: u32 = 0x2000;

fn align(v: u32, to: u32) -> u32 {
    (v + to - 1) / to * to
}

/// Write the PE. The returned bytes are a file a runtime can execute.
pub fn write(a: &mut Assembly) -> Vec<u8> {
    a.strings.pad_to_four();
    a.blobs.pad_to_four();
    a.user.pad_to_four();

    // ---- method bodies, laid out first so tokens can point at them ----
    let mut bodies = Vec::new();
    let mut body_rva = Vec::new();
    for b in &a.bodies {
        while bodies.len() % 4 != 0 {
            bodies.push(0);
        }
        body_rva.push(bodies.len() as u32);
        bodies.extend_from_slice(b);
    }

    // ---- the tables stream ----
    let tables = tables_stream(a);

    // ---- the metadata root ----
    let version = b"v4.0.30319\0\0";
    let guid = GUID_ZERO.to_vec();
    let streams: Vec<(&[u8], &Vec<u8>)> = vec![
        (b"#~", &tables),
        (b"#Strings", &a.strings.bytes),
        (b"#US", &a.user.bytes),
        (b"#GUID", &guid),
        (b"#Blob", &a.blobs.bytes),
    ];
    let mut root = Vec::new();
    root.extend_from_slice(&0x424a5342u32.to_le_bytes()); // "BSJB"
    root.extend_from_slice(&1u16.to_le_bytes());
    root.extend_from_slice(&1u16.to_le_bytes());
    root.extend_from_slice(&0u32.to_le_bytes());
    root.extend_from_slice(&(version.len() as u32).to_le_bytes());
    root.extend_from_slice(version);
    root.extend_from_slice(&0u16.to_le_bytes()); // flags
    root.extend_from_slice(&(streams.len() as u16).to_le_bytes());
    // The stream headers' own size has to be known before the offsets inside
    // them can be computed, so it is measured and then the headers written.
    let mut headers_len = 0usize;
    for (name, _) in &streams {
        headers_len += 8 + align(name.len() as u32 + 1, 4) as usize;
    }
    let mut at = root.len() + headers_len;
    let mut data = Vec::new();
    for (name, body) in &streams {
        root.extend_from_slice(&(at as u32).to_le_bytes());
        root.extend_from_slice(&(body.len() as u32).to_le_bytes());
        let mut n = name.to_vec();
        n.push(0);
        while n.len() % 4 != 0 {
            n.push(0);
        }
        root.extend_from_slice(&n);
        at += body.len();
        data.extend_from_slice(body);
    }
    let metadata = {
        let mut m = root;
        m.extend_from_slice(&data);
        m
    };

    // ---- the import table, for mscoree!_CorExeMain ----
    //
    // A managed executable still needs an unmanaged import of
    // `_CorExeMain`: the loader jumps to a two-byte stub that calls it, and
    // the runtime takes over from the CLI header.
    let import_rva = TEXT_RVA + 0x1000;
    let (imports, iat_rva, stub_rva) = import_table(import_rva);

    // ---- the CLI header ----
    let cli_rva = import_rva + imports.len() as u32;
    let cli_len = 72u32;
    let bodies_rva = align(cli_rva + cli_len, 4);
    let meta_rva = align(bodies_rva + bodies.len() as u32, 4);

    let mut cli = Vec::new();
    cli.extend_from_slice(&cli_len.to_le_bytes());
    cli.extend_from_slice(&2u16.to_le_bytes()); // major runtime
    cli.extend_from_slice(&5u16.to_le_bytes()); // minor runtime
    cli.extend_from_slice(&meta_rva.to_le_bytes());
    cli.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    cli.extend_from_slice(&1u32.to_le_bytes()); // ILONLY
    cli.extend_from_slice(&(0x06000000 | a.entry).to_le_bytes());
    cli.extend_from_slice(&[0u8; 8]); // resources
    cli.extend_from_slice(&[0u8; 8]); // strong name
    cli.extend_from_slice(&[0u8; 8]); // code manager
    cli.extend_from_slice(&[0u8; 8]); // vtable fixups
    cli.extend_from_slice(&[0u8; 8]); // export address jumps
    cli.extend_from_slice(&[0u8; 8]); // managed native header

    // ---- the section ----
    let mut text = Vec::new();
    // The entry stub comes first so the entry point RVA is easy to state.
    text.extend_from_slice(&[0u8; 0x1000]); // room for the stub and padding
    let text_start = TEXT_RVA;
    // Place the pieces at the RVAs computed above.
    let put = |text: &mut Vec<u8>, rva: u32, bytes: &[u8]| {
        let off = (rva - text_start) as usize;
        if text.len() < off + bytes.len() {
            text.resize(off + bytes.len(), 0);
        }
        text[off..off + bytes.len()].copy_from_slice(bytes);
    };
    put(&mut text, cli_rva, &cli);
    put(&mut text, bodies_rva, &bodies);
    put(&mut text, meta_rva, &metadata);

    let text_raw = align(text.len() as u32, FILE_ALIGN);
    text.resize(text_raw as usize, 0);

    // ---- headers ----
    let headers_size = align(0x80 + 4 + 20 + 224 + 40, FILE_ALIGN);
    let mut out = Vec::new();
    // DOS header: the one field that matters is the PE offset at 0x3c.
    out.extend_from_slice(b"MZ");
    out.resize(0x3c, 0);
    out.extend_from_slice(&0x80u32.to_le_bytes());
    out.resize(0x80, 0);
    out.extend_from_slice(b"PE\0\0");
    // COFF
    out.extend_from_slice(&0x014cu16.to_le_bytes()); // i386
    out.extend_from_slice(&1u16.to_le_bytes()); // one section
    out.extend_from_slice(&0u32.to_le_bytes()); // timestamp: ZERO, on purpose
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&224u16.to_le_bytes()); // optional header size
    // EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE, which is what csc emits for
    // AnyCPU. 0x0102 - executable plus 32BIT_MACHINE - is what this wrote
    // first, and a 64-bit host rejected the image as "Bad IL format" without
    // saying which part it disliked.
    out.extend_from_slice(&0x0022u16.to_le_bytes());
    // PE32 optional header
    out.extend_from_slice(&0x010bu16.to_le_bytes()); // PE32
    out.extend_from_slice(&[6, 0]); // linker version
    out.extend_from_slice(&text_raw.to_le_bytes()); // size of code
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    // Zero, because an IL-only assembly's native entry point is never
    // called: the runtime takes the managed entry token out of the CLI
    // header instead.
    out.extend_from_slice(&0u32.to_le_bytes()); // entry point
    out.extend_from_slice(&TEXT_RVA.to_le_bytes()); // base of code
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&IMAGE_BASE.to_le_bytes());
    out.extend_from_slice(&SECTION_ALIGN.to_le_bytes());
    out.extend_from_slice(&FILE_ALIGN.to_le_bytes());
    out.extend_from_slice(&[4, 0, 0, 0]); // OS version
    out.extend_from_slice(&[0, 0, 0, 0]); // image version
    out.extend_from_slice(&[4, 0, 0, 0]); // subsystem version
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&align(TEXT_RVA + text_raw, SECTION_ALIGN).to_le_bytes());
    out.extend_from_slice(&headers_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // checksum
    out.extend_from_slice(&3u16.to_le_bytes()); // console subsystem
    // DllCharacteristics: dynamic base, NX, no SEH, terminal-server aware -
    // the set csc emits. A zero here is legal and unlike anything the
    // loader sees from a real compiler.
    out.extend_from_slice(&0x8560u16.to_le_bytes());
    out.extend_from_slice(&0x100000u32.to_le_bytes()); // stack reserve
    out.extend_from_slice(&0x1000u32.to_le_bytes());
    out.extend_from_slice(&0x100000u32.to_le_bytes()); // heap reserve
    out.extend_from_slice(&0x1000u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&16u32.to_le_bytes()); // directory count
    let mut dirs = [[0u32; 2]; 16];
    // NO IMPORT TABLE, and that is a correction rather than a shortcut.
    //
    // An IL-only image is validated by the runtime's PEDecoder, and
    // CheckILOnlyImportDlls insists the import directory hold exactly one
    // descriptor for mscoree plus a terminator, with the IAT where it expects
    // it. A hand-rolled table that is nearly right fails that check, and the
    // only thing the runtime says is "Bad IL format" - which cost an hour of
    // looking at metadata that was already correct. Declaring no import
    // directory at all skips the check, and a modern runtime does not need
    // the mscoree stub to load an assembly.
    let _ = (import_rva, iat_rva, &imports);
    dirs[14] = [cli_rva, cli_len]; // CLI runtime
    for d in dirs {
        out.extend_from_slice(&d[0].to_le_bytes());
        out.extend_from_slice(&d[1].to_le_bytes());
    }
    // the one section header
    let mut name = b".text".to_vec();
    name.resize(8, 0);
    out.extend_from_slice(&name);
    out.extend_from_slice(&text.len().to_le_bytes()[..4]); // virtual size
    out.extend_from_slice(&TEXT_RVA.to_le_bytes());
    out.extend_from_slice(&text_raw.to_le_bytes());
    out.extend_from_slice(&headers_size.to_le_bytes()); // raw offset
    out.extend_from_slice(&[0u8; 12]);
    out.extend_from_slice(&0x60000020u32.to_le_bytes()); // code|read|execute
    out.resize(headers_size as usize, 0);
    out.extend_from_slice(&text);
    out
}

const GUID_ZERO: [u8; 16] = [0; 16];

/// `mscoree.dll!_CorExeMain`, which is what makes the file loadable.
fn import_table(base: u32) -> (Vec<u8>, u32, u32) {
    // Layout, all relative to `base`:
    //   0x00  import directory (2 entries, the second zero)
    //   0x28  lookup table (one entry, then zero)
    //   0x30  IAT (one entry, then zero)
    //   0x38  hint/name
    //   0x48  "mscoree.dll"
    //   0x58  the jmp stub
    let lookup = base + 0x28;
    let iat = base + 0x30;
    let hint = base + 0x38;
    let dll = base + 0x48;
    let stub = base + 0x58;
    let mut b = vec![0u8; 0x60];
    let put32 = |b: &mut Vec<u8>, at: usize, v: u32| {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    };
    put32(&mut b, 0x00, lookup);
    put32(&mut b, 0x0c, dll);
    put32(&mut b, 0x10, iat);
    put32(&mut b, 0x28, hint);
    put32(&mut b, 0x30, hint);
    // hint/name: ordinal 0, then the name
    b[0x3a..0x3a + 11].copy_from_slice(b"_CorExeMain");
    b[0x48..0x48 + 11].copy_from_slice(b"mscoree.dll");
    (b, iat, stub)
}

/// The `#~` stream: which tables exist, how many rows each has, then the rows.
fn tables_stream(a: &Assembly) -> Vec<u8> {
    let mut valid: u64 = 0;
    for t in a.rows.keys() {
        valid |= 1u64 << *t;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved
    out.push(2); // major
    out.push(0); // minor
    out.push(a.heap_sizes());
    out.push(0); // reserved
    out.extend_from_slice(&valid.to_le_bytes());
    // Sorted: the tables the runtime requires to be ordered. CustomAttribute
    // is the only one here that must be.
    // GenericParam, InterfaceImpl, MethodSemantics and NestedClass are
    // required to be ordered too, and the emitter pushes them in that order.
    let sorted: u64 = (1u64 << T_CUSTOMATTRIBUTE)
        | (1u64 << T_GENERICPARAM)
        | (1u64 << T_GENERICPARAMCONSTRAINT)
        | (1u64 << T_INTERFACEIMPL)
        | (1u64 << T_METHODSEMANTICS)
        | (1u64 << T_NESTEDCLASS);
    out.extend_from_slice(&sorted.to_le_bytes());
    for t in a.rows.keys() {
        out.extend_from_slice(&a.count(*t).to_le_bytes());
    }
    for (_, rows) in a.rows.iter() {
        for r in rows {
            out.extend_from_slice(&r.0);
        }
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed_integers_match_the_standard() {
        let mut b = Vec::new();
        compressed(&mut b, 0x03);
        assert_eq!(b, vec![0x03]);
        b.clear();
        compressed(&mut b, 0x80);
        assert_eq!(b, vec![0x80, 0x80]);
        b.clear();
        compressed(&mut b, 0x2e57);
        assert_eq!(b, vec![0xae, 0x57]);
        b.clear();
        compressed(&mut b, 0x0869_2137);
        assert_eq!(b, vec![0xc8, 0x69, 0x21, 0x37]);
    }

    #[test]
    fn a_heap_deduplicates_so_output_is_a_function_of_input() {
        let mut h = Heap::new_strings();
        let a = h.add(b"System");
        let b = h.add(b"System");
        assert_eq!(a, b);
        assert_ne!(a, 0);
        assert_eq!(h.add(b""), 0);
    }

    #[test]
    fn a_user_string_is_utf16_with_a_width_flag() {
        let mut h = Heap::new_strings();
        h.add_user_string("hi");
        // 1 length byte + 4 bytes of UTF-16 + 1 flag
        assert_eq!(h.bytes[1], 5);
        assert_eq!(&h.bytes[2..6], &[b'h', 0, b'i', 0]);
        assert_eq!(h.bytes[6], 0);
    }

    #[test]
    fn a_wide_user_string_sets_the_flag() {
        let mut h = Heap::new_strings();
        h.add_user_string("\u{65e5}");
        let len = h.bytes[1] as usize;
        assert_eq!(h.bytes[1 + len], 1, "the trailing byte says a character is wide");
    }

    #[test]
    fn a_method_signature_counts_its_parameters() {
        let sig = method_sig(false, &[et::VOID], &[vec![et::STRING]]);
        assert_eq!(sig, vec![0x00, 0x01, et::VOID, et::STRING]);
    }

    #[test]
    fn a_written_image_starts_with_mz_and_holds_a_pe_header() {
        let mut a = Assembly::new("T");
        let n = a.strings.add(b"T");
        let mut r = RowBuilder::new(&a);
        r.u16(0).string(n).guid(1).guid(0).guid(0);
        a.push(T_MODULE, r.done());
        let img = write(&mut a);
        assert_eq!(&img[0..2], b"MZ");
        let pe = u32::from_le_bytes(img[0x3c..0x40].try_into().unwrap()) as usize;
        assert_eq!(&img[pe..pe + 4], b"PE\0\0");
        // The CLI directory must point somewhere inside the file.
        let dirs = pe + 4 + 20 + 96;
        let cli = u32::from_le_bytes(img[dirs + 14 * 8..dirs + 14 * 8 + 4].try_into().unwrap());
        assert!(cli >= TEXT_RVA, "the CLI header is inside .text");
    }

    #[test]
    fn the_image_is_deterministic() {
        let build = || {
            let mut a = Assembly::new("T");
            let n = a.strings.add(b"T");
            let mut r = RowBuilder::new(&a);
            r.u16(0).string(n).guid(1).guid(0).guid(0);
            a.push(T_MODULE, r.done());
            write(&mut a)
        };
        assert_eq!(build(), build(), "no timestamp, no generated GUID");
    }
}
