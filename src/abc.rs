//! Ark bytecode — the `.abc` container ArkTS stops at.
//!
//! The fourth of [`crate::packager`]'s four containers, and the last one to
//! be written. The others are [`crate::cs::cil`] for CIL,
//! [`crate::classfile`] for a JVM class file and [`crate::pyc`] for CPython
//! bytecode.
//!
//! ## Measured, not described
//!
//! Every number here was read out of a file `es2abc` produced on this machine
//! rather than taken from a document. The published format description is for
//! bytecode version **12.0.6.0** and the SDK installed here writes
//! **24.0.0.0**, so a writer built from the document alone would have been
//! wrong about a version it never saw. What the real file settled:
//!
//! - The magic is `PANDA` and three zero bytes, and the header is 60 bytes.
//! - The checksum is an **Adler-32 of everything from byte 12 onwards** -
//!   past the magic and past the checksum field itself. Computed over the
//!   real file it came to `0x41016565`, which is the value the file stores.
//! - `num_literalarrays` and `literalarray_idx_off` are **`0xffffffff`** when
//!   there are none, not zero. So are the region header's four reserved
//!   words. A writer that put zeroes there would be writing a file that says
//!   there is a literal array index at offset zero.
//! - A method's second `u16` is a **proto index**, and ECMAScript methods set
//!   it to `0xffff` because they are untyped. The 010 Editor template calls
//!   that field `reserved`, which is how it reads if you only ever see
//!   ECMAScript objects - and it is why nothing here needs a proto item.
//! - `returnundefined` is opcode **`0x65`**, read out of the one-byte code
//!   item of `func_main_0` in the real file rather than guessed from a
//!   mnemonic table.
//! - Class items are **not aligned**: the real file put them at 140, 189, 239,
//!   287 and 338.
//!
//! ## What this writes
//!
//! A file with records, each with methods, each with a code item. Enough for
//! `ark_disasm` - the SDK's own reader - to read it back and print the
//! records and methods it holds. That is the same standard the other three
//! containers are held to: `javap` for a class file, CPython itself for a
//! `.pyc`.
//!
//! ## What this does NOT write
//!
//! Fields, literal arrays, annotations, debug information or line number
//! programs. A record here can hold methods and nothing else, and the code
//! item carries instructions with no try blocks. [`crate::packager`] says so
//! in the register rather than leaving it to be discovered.

/// `PANDA` and three zero bytes.
pub const MAGIC: [u8; 8] = [b'P', b'A', b'N', b'D', b'A', 0, 0, 0];

/// The fixed header, in bytes.
pub const HEADER_SIZE: usize = 60;

/// One region header, in bytes: ten `u32`s.
pub const REGION_HEADER_SIZE: usize = 40;

/// The bytecode version the SDK installed here writes.
///
/// NOT the version the published format description covers, which is
/// 12.0.6.0. The two are seven major versions apart and this one is what the
/// tool on this machine accepts.
///
/// AND THERE ARE TWO SDKs ON THIS MACHINE, which is worth the line it takes
/// because the difference looks exactly like a bug in this writer. The Linux
/// SDK at `/opt/ohos-sdk/unpacked` - the one `tools/gaps.sh` reaches, and
/// the one the Ark host at `~/arkhost` is linked against - writes
/// `18 00 00 00` at offset 12 and its `ark_disasm --version` says "Bytecode
/// version 24.0.0.0, minimum supported 0.0.0.2". The Windows SDK unpacked
/// under `C:/Development/toolchains/arkts` is OLDER: its `es2abc` writes
/// `0d 00 01 00` and its `ark_disasm` refuses ours outright - "Maximum
/// supported abc file version on the current system image is 13.0.1.0".
/// Measured on 2026-12-06, both of them, after the newer number was briefly
/// taken for the wrong one.
pub const VERSION_24: [u8; 4] = [24, 0, 0, 0];

/// What `es2abc` writes where a count or an offset does not apply.
///
/// Zero would be a claim that the section is at the start of the file.
pub const ABSENT: u32 = 0xffff_ffff;

/// A proto index of `0xffff`, which is what an untyped ECMAScript method
/// carries instead of pointing at a proto item.
pub const NO_PROTO: u16 = 0xffff;

/// Class tags, which end a class item's tag list.
pub mod class_tag {
    /// Ends the list.
    pub const NOTHING: u8 = 0;
    /// A ULEB128 count then that many `u16` interface indices.
    pub const INTERFACES: u8 = 1;
    /// A single byte naming the source language.
    pub const SOURCE_LANG: u8 = 2;
    /// A `u32` offset to an annotation the runtime can see.
    pub const RUNTIME_ANNOTATION: u8 = 3;
    /// A `u32` offset to an annotation only tools see.
    pub const ANNOTATION: u8 = 4;
    /// A `u32` offset to a runtime type annotation.
    pub const RUNTIME_TYPE_ANNOTATION: u8 = 5;
    /// A `u32` offset to a type annotation.
    pub const TYPE_ANNOTATION: u8 = 6;
    /// A `u32` offset to the source file's name.
    pub const SOURCE_FILE: u8 = 7;
}

/// Field tags.
pub mod field_tag {
    /// Ends the list.
    pub const NOTHING: u8 = 0;
    /// A signed LEB128 holding the field's constant value.
    pub const INT_VALUE: u8 = 1;
    /// A value whose width comes from the field's own type.
    pub const VALUE: u8 = 2;
    /// A `u32` offset to annotations the runtime can see.
    pub const RUNTIME_ANNOTATIONS: u8 = 3;
    /// A `u32` offset to annotations only tools see.
    pub const ANNOTATIONS: u8 = 4;
}

/// Method tags.
pub mod method_tag {
    /// Ends the list.
    pub const NOTHING: u8 = 0;
    /// A `u32` offset to a code item.
    pub const CODE: u8 = 1;
    /// A single byte naming the source language.
    pub const SOURCE_LANG: u8 = 2;
    /// A `u32` offset to a runtime annotation.
    pub const RUNTIME_ANNOTATION: u8 = 3;
    /// A `u32` offset to a runtime parameter annotation.
    pub const RUNTIME_PARAM_ANNOTATION: u8 = 4;
    /// A `u32` offset to the method's debug information.
    pub const DEBUG_INFO: u8 = 5;
    /// A `u32` offset to annotations.
    pub const ANNOTATIONS: u8 = 6;
}

/// Source languages, as the one-byte `SOURCE_LANG` tag stores them.
pub mod lang {
    /// What ArkTS compiles to, and what the real file said.
    pub const ECMASCRIPT: u8 = 0;
}

/// The opcodes this writer needs.
///
/// Read out of a real code item, not from a mnemonic table: `func_main_0` in
/// the file `es2abc` produced has a one-byte body and that byte is `0x65`,
/// which `ark_disasm` prints as `returnundefined`.
pub mod op {
    /// Return with no value.
    pub const RETURN_UNDEFINED: u8 = 0x65;
    /// Load a global by name, trying rather than asserting it exists. Takes a
    /// one-byte slot and a two-byte index into the string region.
    pub const TRYLDGLOBALBYNAME: u8 = 0x3f;
    /// Store the accumulator into a register.
    pub const STA: u8 = 0x61;
    /// Load a string constant into the accumulator, by region index.
    pub const LDA_STR: u8 = 0x3e;
    /// Load a register into the accumulator.
    pub const LDA: u8 = 0x60;
    /// Call what is in the accumulator with one argument.
    pub const CALLARG1: u8 = 0x2a;
}

/// One field in a record.
///
/// `class_idx` and `type_idx` are indices into the class region index, not
/// file offsets: the same indirection a method's class index goes through.
#[derive(Clone, Debug)]
pub struct Field {
    /// The field's name.
    pub name: String,
    /// Which entry of the class region index gives its type.
    pub type_idx: u16,
    /// Access flags, as stored.
    pub access_flags: u32,
    /// A constant value, for a field that has one. Written as the `INT_VALUE`
    /// tag, which is a SIGNED LEB128 - a negative constant written unsigned
    /// reads as an enormous positive one.
    pub int_value: Option<i64>,
    /// Offsets of annotations on the field, if any.
    pub annotations: Vec<u32>,
}

/// One catch block of a try block.
#[derive(Clone, Debug)]
pub struct CatchBlock {
    /// Which class region index entry names the exception type. Zero catches
    /// everything, which is how a `finally` is expressed.
    pub type_idx: u32,
    /// Where the handler starts, as an offset into the method's code.
    pub handler_pc: u32,
    /// How many bytes of handler there are.
    pub code_size: u32,
}

/// One guarded range of a method's code.
#[derive(Clone, Debug)]
pub struct TryBlock {
    /// Where the guarded range starts, as an offset into the code.
    pub start_pc: u32,
    /// How long the guarded range is.
    pub length: u32,
    /// The handlers, in the order they are tried.
    pub catches: Vec<CatchBlock>,
}

/// A method's debug information.
///
/// The line number program is a byte sequence the debugger interprets, and a
/// single zero byte ends one. A method with nothing to say still needs the
/// terminator, which is why [`DebugInfo::none`] is not an empty vector.
#[derive(Clone, Debug)]
pub struct DebugInfo {
    /// The first line of the method.
    pub line_start: u32,
    /// The names of the parameters, as string offsets.
    pub parameters: Vec<u32>,
    /// The line number program.
    pub program: Vec<u8>,
}

impl DebugInfo {
    /// Debug information that says only where the method starts.
    pub fn none(line_start: u32) -> Self {
        DebugInfo {
            line_start,
            parameters: Vec::new(),
            // END_SEQUENCE and nothing else.
            program: vec![lnp::END_SEQUENCE],
        }
    }
}

/// Line number program opcodes.
pub mod lnp {
    /// Ends the program. A program without it runs into whatever follows.
    pub const END_SEQUENCE: u8 = 0x00;
    /// A ULEB128 offset into the string table: the source file's name.
    pub const SET_FILE: u8 = 0x09;
    /// A ULEB128 offset: the source code itself, for a generated file.
    pub const SET_SOURCE_CODE: u8 = 0x0a;
    /// Advances the line by a signed LEB128 and emits a row.
    pub const ADVANCE_LINE: u8 = 0x02;
    /// Advances the program counter by a ULEB128.
    pub const ADVANCE_PC: u8 = 0x01;
}

/// A literal array: a tagged list of constants a method can load as a unit.
#[derive(Clone, Debug)]
pub struct LiteralArray {
    /// The literals, in order.
    pub literals: Vec<Literal>,
}

/// One literal, with the tag that says how wide it is.
#[derive(Clone, Debug)]
pub enum Literal {
    /// A boolean.
    Bool(bool),
    /// A 32-bit integer.
    Integer(i32),
    /// A 64-bit integer.
    BigInt(i64),
    /// A double.
    Double(f64),
    /// A string, by offset into the file's strings.
    String(u32),
    /// A method, by offset.
    Method(u32),
    /// Nothing - the hole a sparse array leaves.
    Null,
}

impl Literal {
    /// The tag byte that precedes the value.
    ///
    /// From `literal_data_accessor.h`. The tag is what makes the array
    /// readable without a schema, and it is why a literal array can hold a
    /// mixture.
    pub fn tag(&self) -> u8 {
        match self {
            Literal::Bool(_) => 0x01,
            Literal::Integer(_) => 0x02,
            Literal::BigInt(_) => 0x03,
            Literal::Double(_) => 0x04,
            Literal::String(_) => 0x05,
            Literal::Method(_) => 0x06,
            Literal::Null => 0x00,
        }
    }
}

/// One method in a record.
#[derive(Clone, Debug)]
pub struct Method {
    /// The method's name, as it will appear in the string table.
    pub name: String,
    /// Access flags, as stored. The real file's `func_main_0` carried 264.
    pub access_flags: u32,
    /// How many virtual registers the body needs.
    pub num_vregs: u32,
    /// How many arguments it takes. ECMAScript entry points take three.
    pub num_args: u32,
    /// The instructions.
    pub code: Vec<u8>,
    /// Guarded ranges of the code, with their handlers.
    pub try_blocks: Vec<TryBlock>,
    /// The method's debug information, if any is written.
    pub debug: Option<DebugInfo>,
    /// Offsets of annotations on the method.
    pub annotations: Vec<u32>,
}

impl Method {
    /// A static method whose body calls the global `print` with one string.
    ///
    /// THE SEVENTEEN BYTES CAME OUT OF `es2abc`. Asked to compile
    /// `print("librarian 7");` it produced exactly this sequence, and
    /// `ark_disasm` reads it back as:
    ///
    /// ```text
    /// tryldglobalbyname 0x0, "print"
    /// sta v0
    /// lda.str "librarian 7"
    /// sta v1
    /// lda v0
    /// callarg1 0x1, v1
    /// returnundefined
    /// ```
    ///
    /// The two string operands are **region indices**, not file offsets: each
    /// is a position in the method-string-literal region index, and that array
    /// holds the offsets. A body that referred to strings by their offsets
    /// would decode as nonsense, and this writer emitted an index of size zero
    /// until it had a body that needed one.
    ///
    /// `text_index` and `print_index` are positions in
    /// [`AbcFile::string_literals`].
    pub fn printing(name: &str, text_index: u16, print_index: u16) -> Self {
        let mut code = Vec::new();
        code.push(op::TRYLDGLOBALBYNAME);
        code.push(0x00); // the inline cache slot
        code.extend(print_index.to_le_bytes());
        code.push(op::STA);
        code.push(0x00); // v0
        code.push(op::LDA_STR);
        code.extend(text_index.to_le_bytes());
        code.push(op::STA);
        code.push(0x01); // v1
        code.push(op::LDA);
        code.push(0x00); // v0
        code.push(op::CALLARG1);
        code.push(0x01); // the call's own slot
        code.push(0x01); // the argument, v1
        code.push(op::RETURN_UNDEFINED);
        Method {
            name: name.to_string(),
            access_flags: 264,
            // Two registers, because the sequence parks the callee in v0 and
            // the argument in v1.
            num_vregs: 2,
            num_args: 3,
            code,
            try_blocks: Vec::new(),
            debug: None,
            annotations: Vec::new(),
        }
    }

    /// A static method whose whole body returns undefined - the shape of an
    /// ArkTS module's entry point, and the one the real file held.
    pub fn entry_point(name: &str) -> Self {
        Method {
            name: name.to_string(),
            access_flags: 264,
            num_vregs: 0,
            num_args: 3,
            code: vec![op::RETURN_UNDEFINED],
            try_blocks: Vec::new(),
            debug: None,
            annotations: Vec::new(),
        }
    }
}

/// One record - what Ark calls a class.
#[derive(Clone, Debug)]
pub struct Record {
    /// The name, in the mangled form the format uses: `L_GLOBAL;`.
    pub name: String,
    /// Access flags, as stored. 1 for an ordinary record.
    pub access_flags: u32,
    /// The source language this record came from.
    pub source_lang: u8,
    /// Its methods.
    pub methods: Vec<Method>,
    /// Its fields.
    pub fields: Vec<Field>,
    /// Offsets of annotations on the record.
    pub annotations: Vec<u32>,
    /// The source file's name, as a string offset, for the `SOURCE_FILE` tag.
    pub source_file: Option<u32>,
}

impl Record {
    /// A record with one entry point in it, which is what a module compiles
    /// to.
    pub fn global_with_entry_point() -> Self {
        Record {
            name: "L_GLOBAL;".into(),
            access_flags: 1,
            source_lang: lang::ECMASCRIPT,
            methods: vec![Method::entry_point("func_main_0")],
            fields: Vec::new(),
            annotations: Vec::new(),
            source_file: None,
        }
    }
}

/// One entry of the method-string-literal region index.
///
/// THE INDEX HOLDS THREE KINDS OF THING AND ITS NAME SAYS SO, which is the
/// fact this type exists to make unmissable: every 16-bit id embedded in a
/// method body - a `lda.str`'s string, a `tryldglobalbyname`'s name, a
/// `definefunc`'s method - is a POSITION IN THIS ONE LIST, and the list holds
/// offsets to items of whatever kind. It was a `Vec<String>` while the only
/// bodies this wrote referred to strings, and `definefunc` is what made the
/// difference visible: a method id resolved through the same index, so a
/// strings-only list had nowhere for the method to go.
#[derive(Clone, Debug)]
pub enum RegionEntry {
    /// A string a body refers to.
    Str(String),
    /// A method of this file, named by its record and its place in it.
    ///
    /// NOT AN OFFSET, because the offset is not known until the class items
    /// are laid out - and a caller computing it would be doing the writer's
    /// job with the writer's information. Out of range is refused by name.
    Method { record: usize, method: usize },
    /// A literal array of this file, by its place in [`AbcFile::literal_arrays`]
    /// - G-46.
    ///
    /// THE THIRD KIND THE INDEX'S NAME ALREADY PROMISED. It was called the
    /// method-string-literal region index while it held two of the three,
    /// because that is what the format calls it; `defineclasswithbuffer` is
    /// the instruction that needed the third, and `createarraywithbuffer`
    /// takes the same kind of operand. Measured: in a file `es2abc` wrote for
    /// a class with one field, the class's literal buffer is entry 7 of this
    /// index and the header's own `num_literalarrays` is **absent** - so this
    /// index is the only way the instruction reaches it.
    Literal(usize),
}

/// A whole `.abc` file, ready to be written.
#[derive(Clone, Debug)]
pub struct AbcFile {
    /// The bytecode version to write.
    pub version: [u8; 4],
    /// The records, in the order they will be indexed.
    pub records: Vec<Record>,
    /// Literal arrays, in the order a `lda` operand indexes them.
    ///
    /// The header's `num_literalarrays` and `literalarray_idx_off` were both
    /// `0xffffffff` while there were none - which is what `es2abc` writes for
    /// absent, and not zero. With any here, both become real.
    pub literal_arrays: Vec<LiteralArray>,
    /// What a method body's 16-bit ids index, in that order.
    ///
    /// These become items in the file, and their offsets become the
    /// **method-string-literal region index** - the array a `lda.str`, a
    /// `tryldglobalbyname` or a `definefunc` operand is a position in. An
    /// empty list means a region index of size zero, which is what this
    /// writer emitted while the only body it could write was a bare return.
    pub region: Vec<RegionEntry>,
}

impl Default for AbcFile {
    fn default() -> Self {
        AbcFile {
            version: VERSION_24,
            records: Vec::new(),
            literal_arrays: Vec::new(),
            region: Vec::new(),
        }
    }
}

/// Append `v` as an unsigned LEB128.
fn uleb(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if v == 0 {
            return;
        }
    }
}

/// Append `v` as a SIGNED LEB128.
///
/// A field's constant value uses this, and the difference matters: -1 written
/// unsigned is 0xffffffff, which reads back as four billion rather than as
/// minus one.
fn sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0);
        if done {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// Append a string the way the format stores one.
///
/// A ULEB128 of the UTF-16 length shifted left one bit, with the low bit set
/// when the content is ASCII only, then the MUTF-8 bytes, then a NUL. The
/// real file's `L_GLOBAL;` stored 19, which is `9 << 1 | 1`.
fn mutf8(out: &mut Vec<u8>, s: &str) {
    let utf16_len: u32 = s.encode_utf16().count() as u32;
    let ascii = s.bytes().all(|b| b < 0x80);
    uleb(out, (utf16_len << 1) | u32::from(ascii));
    // MUTF-8 differs from UTF-8 in exactly two places: a NUL is written as
    // two bytes so it cannot terminate the string, and a character outside
    // the basic multilingual plane is written as a surrogate pair. The same
    // encoding a JVM class file uses, and `crate::classfile` says the same
    // thing about it.
    for c in s.chars() {
        if c == '\0' {
            out.extend([0xc0, 0x80]);
        } else if (c as u32) < 0x1_0000 {
            let mut buf = [0u8; 4];
            out.extend(c.encode_utf8(&mut buf).as_bytes());
        } else {
            let mut u = [0u16; 2];
            for unit in c.encode_utf16(&mut u) {
                let v = *unit as u32;
                out.push(0xe0 | ((v >> 12) as u8));
                out.push(0x80 | (((v >> 6) & 0x3f) as u8));
                out.push(0x80 | ((v & 0x3f) as u8));
            }
        }
    }
    out.push(0);
}

/// Adler-32, which is what the header's checksum field holds.
///
/// Written out rather than taken from a crate, for the same reason the
/// SipHash in [`crate::pyc`] is: the value has to match what somebody else's
/// reader computes, and a dependency that is almost right is harder to find
/// than ten lines that are checkable against a known answer.
pub fn adler32(bytes: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

impl AbcFile {
    /// Lay the file out and return its bytes.
    ///
    /// The order is `es2abc`'s own: header, class index, index section, class
    /// region index, then the records with their methods, then the code
    /// items, then the strings. Forward references - a method's name and its
    /// code - are patched once the targets are placed, which is why the
    /// offsets are collected rather than computed by hand.
    pub fn write(&self) -> Result<Vec<u8>, String> {
        if self.records.is_empty() {
            return Err("an `.abc` with no records in it: a container that \
holds nothing would be read as a file with a class index of length zero, \
which is a different thing from a file with no classes"
                .into());
        }
        let n = self.records.len();
        let mut out = vec![0u8; HEADER_SIZE];

        let class_idx_off = out.len();
        out.extend(std::iter::repeat(0u8).take(n * 4));

        let index_section_off = out.len();
        out.extend(std::iter::repeat(0u8).take(REGION_HEADER_SIZE));

        let class_region_idx_off = out.len();
        out.extend(std::iter::repeat(0u8).take(n * 4));

        // ---- the records
        let start_off = out.len();
        // Where each method's name and code offsets have to be written back.
        let mut name_patches: Vec<(usize, String)> = Vec::new();
        let mut code_patches: Vec<(usize, usize)> = Vec::new();
        let mut debug_patches: Vec<(usize, usize)> = Vec::new();
        let mut class_offs: Vec<u32> = Vec::new();
        let mut methods_flat: Vec<&Method> = Vec::new();
        let mut method_item_offs: std::collections::BTreeMap<(usize, usize), u32> =
            std::collections::BTreeMap::new();

        for (ri, r) in self.records.iter().enumerate() {
            class_offs.push(out.len() as u32);
            // The name is INLINE at the class item's own offset, which is why
            // the class index can point straight at it.
            mutf8(&mut out, &r.name);
            out.extend(0u32.to_le_bytes()); // super_class_off: no superclass
            uleb(&mut out, r.access_flags);
            uleb(&mut out, r.fields.len() as u32);
            uleb(&mut out, r.methods.len() as u32);
            out.push(class_tag::SOURCE_LANG);
            out.push(r.source_lang);
            // THE TAG LIST IS ORDERED AND TERMINATED. Each tag's payload width
            // is fixed by the tag, so a reader walks the list without knowing
            // which tags to expect - and a missing terminator makes it read
            // the first field as another tag.
            if let Some(src) = r.source_file {
                out.push(class_tag::SOURCE_FILE);
                out.extend(src.to_le_bytes());
            }
            for a in &r.annotations {
                out.push(class_tag::ANNOTATION);
                out.extend(a.to_le_bytes());
            }
            out.push(class_tag::NOTHING);

            // ---- the fields, before the methods, as the class item's order
            // says
            for f in &r.fields {
                let class_idx = class_offs.len() as u16 - 1;
                out.extend(class_idx.to_le_bytes());
                out.extend(f.type_idx.to_le_bytes());
                name_patches.push((out.len(), f.name.clone()));
                out.extend(0u32.to_le_bytes());
                uleb(&mut out, f.access_flags);
                if let Some(v) = f.int_value {
                    out.push(field_tag::INT_VALUE);
                    sleb(&mut out, v);
                }
                for a in &f.annotations {
                    out.push(field_tag::ANNOTATIONS);
                    out.extend(a.to_le_bytes());
                }
                out.push(field_tag::NOTHING);
            }
            for (mi, m) in r.methods.iter().enumerate() {
                // WHERE THE METHOD ITEM BEGINS, which is what a `definefunc`
                // id resolves to by way of the region index.
                method_item_offs.insert((ri, mi), out.len() as u32);
                let class_idx = class_offs.len() as u16 - 1;
                out.extend(class_idx.to_le_bytes());
                out.extend(NO_PROTO.to_le_bytes());
                name_patches.push((out.len(), m.name.clone()));
                out.extend(0u32.to_le_bytes()); // name_off, patched below
                uleb(&mut out, m.access_flags);
                out.push(method_tag::CODE);
                code_patches.push((out.len(), methods_flat.len()));
                out.extend(0u32.to_le_bytes()); // code_off, patched below
                if m.debug.is_some() {
                    out.push(method_tag::DEBUG_INFO);
                    debug_patches.push((out.len(), methods_flat.len()));
                    out.extend(0u32.to_le_bytes()); // debug_off, patched below
                }
                for a in &m.annotations {
                    out.push(method_tag::ANNOTATIONS);
                    out.extend(a.to_le_bytes());
                }
                out.push(method_tag::NOTHING);
                methods_flat.push(m);
            }
        }

        // ---- the code items
        let mut code_offs: Vec<u32> = Vec::new();
        for m in &methods_flat {
            code_offs.push(out.len() as u32);
            uleb(&mut out, m.num_vregs);
            uleb(&mut out, m.num_args);
            uleb(&mut out, m.code.len() as u32);
            uleb(&mut out, m.try_blocks.len() as u32);
            out.extend(&m.code);
            // THE TRY BLOCKS FOLLOW THE INSTRUCTIONS, not precede them: the
            // code's length is declared above, so a reader skips the code to
            // reach them. Each block's handlers follow it inline.
            for t in &m.try_blocks {
                uleb(&mut out, t.start_pc);
                uleb(&mut out, t.length);
                uleb(&mut out, t.catches.len() as u32);
                for c in &t.catches {
                    uleb(&mut out, c.type_idx);
                    uleb(&mut out, c.handler_pc);
                    uleb(&mut out, c.code_size);
                }
            }
        }

        // ---- the debug information, one item per method that has any
        let mut debug_offs: Vec<u32> = vec![0; methods_flat.len()];
        for (i, m) in methods_flat.iter().enumerate() {
            let Some(d) = &m.debug else { continue };
            debug_offs[i] = out.len() as u32;
            uleb(&mut out, d.line_start);
            uleb(&mut out, d.parameters.len() as u32);
            for pname in &d.parameters {
                out.extend(pname.to_le_bytes());
            }
            // The constant pool a line number program can index. Empty here,
            // because the program this writes refers to nothing.
            uleb(&mut out, 0);
            out.extend(&d.program);
        }

        // ---- the line number program index
        //
        // The header's `num_lnps` and `lnp_idx_off` were zero while nothing
        // had debug information. One entry per program, and the header below
        // carries the count.
        let lnp_offs: Vec<u32> = debug_offs.iter().copied().filter(|o| *o != 0).collect();
        let lnp_idx_off = if lnp_offs.is_empty() {
            0u32
        } else {
            while out.len() % 4 != 0 {
                out.push(0);
            }
            let at = out.len() as u32;
            for o in &lnp_offs {
                out.extend(o.to_le_bytes());
            }
            at
        };

        // ---- the literal arrays, and the index that numbers them
        // TWO DIFFERENT LISTS, TWO DIFFERENT NAMES.
        //
        // This was `literal_offs` and so was the list of string offsets
        // below, which shadowed it. By the time the header was written the
        // name meant the strings, so the header said this file had two
        // literal arrays while the offset to the literal array index stayed
        // at `ABSENT` - a file claiming two arrays and no index to find them
        // by. The runtime's own validator refuses exactly that pair, and the
        // container was rejected before a single instruction ran.
        let mut literal_array_offs: Vec<u32> = Vec::with_capacity(self.literal_arrays.len());
        for la in &self.literal_arrays {
            while out.len() % 4 != 0 {
                out.push(0);
            }
            literal_array_offs.push(out.len() as u32);
            // A COUNT, THEN TAGGED VALUES. The tag is what lets one array
            // hold a mixture, and it is why the count is of literals rather
            // than of bytes.
            //
            // AND THE COUNT IS TWICE THE NUMBER OF LITERALS - G-46, and this
            // was wrong here until the real compiler was asked. `es2abc` was
            // given `const xs: number[] = [3, 4, 5]` and wrote **6** into
            // this field over three tagged integers; given a class with one
            // field it wrote **2** over one. So the field counts a tag and
            // its value as two things, which is also what its own dumper
            // prints - `index 0 tag 0 val 2` in front of every real entry is
            // the tag counted as an element of its own. Nothing in this tree
            // had ever used a literal array, so the old count had never been
            // read by the runtime; the first file that used one would have
            // been refused or read half an array.
            out.extend(((2 * la.literals.len()) as u32).to_le_bytes());
            for l in &la.literals {
                out.push(l.tag());
                match l {
                    Literal::Bool(v) => out.push(u8::from(*v)),
                    Literal::Integer(v) => out.extend(v.to_le_bytes()),
                    Literal::BigInt(v) => out.extend(v.to_le_bytes()),
                    Literal::Double(v) => out.extend(v.to_le_bytes()),
                    Literal::String(off) | Literal::Method(off) => {
                        out.extend(off.to_le_bytes())
                    }
                    Literal::Null => {}
                }
            }
        }
        // NO LITERAL ARRAY INDEX AT ALL, AND THAT IS THE REAL COMPILER'S OWN
        // ARRANGEMENT - G-46, measured rather than chosen. A file `es2abc`
        // wrote for a class with one field holds the class's literal buffer
        // and says `num_literalarrays = 0xffffffff`,
        // `literalarray_idx_off = 0xffffffff` - and the buffer is reached as
        // entry 7 of the method-string-literal region index, which is what
        // the `defineclasswithbuffer` operand indexes.
        //
        // THIS USED TO WRITE A SECOND INDEX and fill the header's pair in
        // from it. Nothing in this tree had ever written a literal array, so
        // neither arrangement had been read by the runtime; the one the
        // shipping compiler writes is the one that is known to load, and the
        // other was a guess with a plausible shape.
        let literalarray_idx_off = ABSENT;

        // ---- the strings, written once each
        let mut strings: std::collections::BTreeMap<String, u32> =
            std::collections::BTreeMap::new();
        for (_, name) in &name_patches {
            if !strings.contains_key(name) {
                let at = out.len() as u32;
                mutf8(&mut out, name);
                strings.insert(name.clone(), at);
            }
        }

        // ---- what a body's ids index, IN ORDER
        //
        // Their positions in this list are what an `lda.str` or a
        // `definefunc` operand is, so the order is part of the bytecode and
        // not a detail of the layout.
        //
        // A METHOD'S ENTRY IS ITS METHOD ITEM'S OFFSET, which the class items
        // above have already been laid out at - so this can only be built
        // here and not before.
        let mut string_offs: Vec<u32> = Vec::with_capacity(self.region.len());
        for e in &self.region {
            match e {
                RegionEntry::Str(lit) => match strings.get(lit) {
                    Some(at) => string_offs.push(*at),
                    None => {
                        let at = out.len() as u32;
                        mutf8(&mut out, lit);
                        strings.insert(lit.clone(), at);
                        string_offs.push(at);
                    }
                },
                RegionEntry::Method { record, method } => {
                    let at = method_item_offs
                        .get(&(*record, *method))
                        .ok_or_else(|| {
                            format!(
                                "the region index names method {method} of record {record}, and this file has no such method"
                            )
                        })?;
                    string_offs.push(*at);
                }
                // G-46. The arrays were laid out above, so their offsets are
                // already known here - unlike a method's, which had to wait
                // for the class items.
                RegionEntry::Literal(i) => {
                    let at = literal_array_offs.get(*i).ok_or_else(|| {
                        format!(
                            "the region index names literal array {i}, and this file \
holds {}",
                            literal_array_offs.len()
                        )
                    })?;
                    string_offs.push(*at);
                }
            }
        }


        // ---- the method-string-literal region index
        let mslr_off = if string_offs.is_empty() {
            start_off as u32
        } else {
            let at = out.len() as u32;
            for o in &string_offs {
                out.extend(o.to_le_bytes());
            }
            at
        };

        // ---- patch the forward references
        for (at, name) in &name_patches {
            let off = strings[name];
            out[*at..*at + 4].copy_from_slice(&off.to_le_bytes());
        }
        for (at, which) in &code_patches {
            out[*at..*at + 4].copy_from_slice(&code_offs[*which].to_le_bytes());
        }
        for (at, which) in &debug_patches {
            out[*at..*at + 4].copy_from_slice(&debug_offs[*which].to_le_bytes());
        }
        for (i, off) in class_offs.iter().enumerate() {
            let at = class_idx_off + i * 4;
            out[at..at + 4].copy_from_slice(&off.to_le_bytes());
            let at = class_region_idx_off + i * 4;
            out[at..at + 4].copy_from_slice(&off.to_le_bytes());
        }

        // ---- the region header
        let mut rh: Vec<u8> = Vec::with_capacity(REGION_HEADER_SIZE);
        rh.extend((start_off as u32).to_le_bytes());
        rh.extend((out.len() as u32).to_le_bytes());
        rh.extend((n as u32).to_le_bytes());
        rh.extend((class_region_idx_off as u32).to_le_bytes());
        // The count belongs to the method-string-literal region index that
        // `mslr_off` points at, so it counts STRINGS.
        rh.extend((string_offs.len() as u32).to_le_bytes());
        rh.extend(mslr_off.to_le_bytes());
        // FOUR RESERVED WORDS, ALL ONES. The real file had 0xffffffff in each
        // and a zero here would be an offset into the header.
        for _ in 0..4 {
            rh.extend(ABSENT.to_le_bytes());
        }
        debug_assert_eq!(rh.len(), REGION_HEADER_SIZE);
        out[index_section_off..index_section_off + REGION_HEADER_SIZE].copy_from_slice(&rh);

        // ---- the header, last, because the checksum covers the rest
        let mut h: Vec<u8> = Vec::with_capacity(HEADER_SIZE);
        h.extend(MAGIC);
        h.extend(0u32.to_le_bytes()); // checksum, filled in below
        h.extend(self.version);
        h.extend((out.len() as u32).to_le_bytes()); // filesize
        h.extend(0u32.to_le_bytes()); // foreign_off
        h.extend(0u32.to_le_bytes()); // foreign_size
        h.extend((n as u32).to_le_bytes());
        h.extend((class_idx_off as u32).to_le_bytes());
        h.extend((lnp_offs.len() as u32).to_le_bytes());
        h.extend(lnp_idx_off.to_le_bytes());
        // THE HEADER'S PAIR IS ABOUT LITERAL ARRAYS, not about strings - and
        // it is ABSENT whether or not this file holds any, which is what the
        // real compiler writes. See where `literalarray_idx_off` is set.
        // Absent is all ones, not zero: see this module's note.
        h.extend(ABSENT.to_le_bytes());
        h.extend(literalarray_idx_off.to_le_bytes());
        h.extend(1u32.to_le_bytes()); // num_index_regions
        h.extend((index_section_off as u32).to_le_bytes());
        if h.len() != HEADER_SIZE {
            return Err(format!(
                "the header came out {} bytes and the format's is \
{HEADER_SIZE}. Every offset in the file is measured from the start, so a \
header of the wrong length moves all of them",
                h.len()
            ));
        }
        out[..HEADER_SIZE].copy_from_slice(&h);

        // THE CHECKSUM COVERS FROM BYTE 12, past the magic and past itself.
        // Measured on the real file: the Adler-32 of its bytes from 12 onwards
        // is 0x41016565, which is what it stores at byte 8.
        let sum = adler32(&out[12..]);
        out[8..12].copy_from_slice(&sum.to_le_bytes());
        Ok(out)
    }
}

/// Write an `.abc` holding one global record with one entry point.
///
/// Reached from `librarian abc <out.abc>`. The smallest file the SDK's own
/// reader will read back, which is what makes it a check rather than a
/// demonstration.
pub fn write_cmd(out: &std::path::Path, also: Option<&str>) -> Result<(), String> {
    // THE GLOBAL RECORD'S ENTRY POINT CALLS `print` NOW. A body that is one
    // `returnundefined` tells a reader the container is well formed and
    // nothing else; this one has to reach two strings through the region
    // index and park two values in registers, which is the part a bare return
    // cannot exercise.
    let literals = vec!["librarian 7".to_string(), "print".to_string()];
    let mut records = vec![Record {
        name: "L_GLOBAL;".into(),
        access_flags: 1,
        source_lang: lang::ECMASCRIPT,
        methods: vec![Method::printing("func_main_0", 0, 1)],
        fields: Vec::new(),
        annotations: Vec::new(),
        source_file: None,
    }];
    // A SECOND, NAMED RECORD ON REQUEST.
    //
    // `ark_disasm` does not print `_GLOBAL` under RECORDS - the real `es2abc`
    // output does not either, with five classes in the file and four listed -
    // so a file holding only the global record cannot show that the record was
    // read rather than assumed. A named one can.
    if let Some(name) = also {
        records.push(Record {
            name: format!("L{name};"),
            access_flags: 1,
            source_lang: lang::ECMASCRIPT,
            methods: vec![Method::entry_point(&format!("{name}_method"))],
            fields: Vec::new(),
            annotations: Vec::new(),
            source_file: None,
        });
    }
    let f = AbcFile {
        version: VERSION_24,
        records,
        literal_arrays: Vec::new(),
        region: literals.into_iter().map(RegionEntry::Str).collect(),
    };
    let bytes = f.write()?;
    std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "wrote {} - {} bytes, version {}, {} record(s), checksum {:#010x}",
        out.display(),
        bytes.len(),
        f.version.map(|x| x.to_string()).join("."),
        f.records.len(),
        adler32(&bytes[12..])
    );
    println!(
        "  read it back with the SDK's own reader: ark_disasm {} out.pa",
        out.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A known answer, so the checksum is not merely self-consistent.
    ///
    /// Adler-32 of "Wikipedia" is 0x11E60398, which is the value in the
    /// algorithm's own published example. A checksum routine checked only
    /// against itself passes whatever it computes.
    #[test]
    fn the_checksum_matches_a_published_answer() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(adler32(b""), 1);
    }

    /// The length is the UTF-16 length doubled with an ASCII flag in the low
    /// bit. `L_GLOBAL;` stored 19 in the real file, and 9 << 1 | 1 is 19.
    #[test]
    fn a_string_stores_its_utf16_length_and_its_ascii_flag() {
        let mut v = Vec::new();
        mutf8(&mut v, "L_GLOBAL;");
        assert_eq!(v[0], 19, "9 << 1 | 1");
        assert_eq!(&v[1..10], b"L_GLOBAL;");
        assert_eq!(v[10], 0, "and a NUL terminator");

        let mut v = Vec::new();
        mutf8(&mut v, "func_main_0");
        assert_eq!(v[0], 23, "11 << 1 | 1");

        // A non-ASCII string clears the flag, and the length stays a UTF-16
        // length rather than a byte count.
        let mut v = Vec::new();
        mutf8(&mut v, "é");
        assert_eq!(v[0], 1 << 1, "one UTF-16 unit, not ASCII");
    }

    /// MUTF-8's whole reason for existing: a NUL inside a string must not
    /// terminate it.
    #[test]
    fn an_embedded_nul_does_not_terminate_the_string() {
        let mut v = Vec::new();
        mutf8(&mut v, "a\0b");
        assert_eq!(v[1..5], [b'a', 0xc0, 0x80, b'b']);
        assert_eq!(*v.last().expect("a terminator"), 0);
        assert_eq!(v.iter().filter(|&&b| b == 0).count(), 1, "only the end");
    }

    fn one_record() -> Vec<u8> {
        AbcFile {
            version: VERSION_24,
            records: vec![Record::global_with_entry_point()],
            literal_arrays: Vec::new(),
            region: Vec::new(),
        }
        .write()
        .expect("a file with one record")
    }

    #[test]
    fn the_header_is_the_shape_the_real_file_had() {
        let b = one_record();
        assert_eq!(&b[..8], MAGIC.as_slice(), "PANDA and three zeroes");
        assert_eq!(&b[12..16], VERSION_24.as_slice());
        let filesize = u32::from_le_bytes([b[16], b[17], b[18], b[19]]);
        assert_eq!(filesize as usize, b.len(), "the header states its own size");
        let num_classes = u32::from_le_bytes([b[28], b[29], b[30], b[31]]);
        assert_eq!(num_classes, 1);
        let class_idx_off = u32::from_le_bytes([b[32], b[33], b[34], b[35]]);
        assert_eq!(class_idx_off as usize, HEADER_SIZE, "straight after it");
        let regions = u32::from_le_bytes([b[52], b[53], b[54], b[55]]);
        assert_eq!(regions, 1);
    }

    /// The field that would be easiest to get wrong by being reasonable.
    #[test]
    fn an_absent_section_is_all_ones_and_not_zero() {
        let b = one_record();
        let num_lit = u32::from_le_bytes([b[44], b[45], b[46], b[47]]);
        let lit_off = u32::from_le_bytes([b[48], b[49], b[50], b[51]]);
        assert_eq!(num_lit, ABSENT, "es2abc writes -1, and zero would be an \
offset into the header");
        assert_eq!(lit_off, ABSENT);
    }

    #[test]
    fn the_checksum_in_the_file_is_the_checksum_of_the_file() {
        let b = one_record();
        let stored = u32::from_le_bytes([b[8], b[9], b[10], b[11]]);
        assert_eq!(stored, adler32(&b[12..]), "from byte 12, past itself");
        // And it is not accidentally right because everything is zero.
        assert_ne!(stored, 0);
        assert_ne!(stored, 1);
    }

    /// The class index and the region's class index both point at the record,
    /// and the record's first bytes are its own name.
    #[test]
    fn the_class_index_points_at_a_record_whose_name_is_inline() {
        let b = one_record();
        let class_off = u32::from_le_bytes([b[60], b[61], b[62], b[63]]) as usize;
        assert_eq!(b[class_off], 19, "the name's length comes first");
        assert_eq!(&b[class_off + 1..class_off + 10], b"L_GLOBAL;");

        let index_section_off =
            u32::from_le_bytes([b[56], b[57], b[58], b[59]]) as usize;
        let rh: Vec<u32> = (0..10)
            .map(|i| {
                let at = index_section_off + i * 4;
                u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
            })
            .collect();
        assert_eq!(rh[0] as usize, class_off, "the region starts at the record");
        assert_eq!(rh[1] as usize, b.len(), "and ends at the end of the file");
        assert_eq!(rh[2], 1, "one class in the region");
        let region_idx = rh[3] as usize;
        assert_eq!(
            u32::from_le_bytes([
                b[region_idx],
                b[region_idx + 1],
                b[region_idx + 2],
                b[region_idx + 3]
            ]) as usize,
            class_off
        );
        for r in &rh[6..10] {
            assert_eq!(*r, ABSENT, "the reserved words are all ones");
        }
    }

    /// The method points at a code item whose body is the one instruction,
    /// and the proto index is the untyped marker rather than an index.
    #[test]
    fn the_method_carries_an_untyped_proto_and_a_one_byte_body() {
        let b = one_record();
        let class_off = u32::from_le_bytes([b[60], b[61], b[62], b[63]]) as usize;
        // name (1 + 9 + 1), super (4), flags (1), num_fields (1),
        // num_methods (1), SOURCE_LANG tag (2), NOTHING (1)
        let m = class_off + 11 + 4 + 1 + 1 + 1 + 2 + 1;
        assert_eq!(u16::from_le_bytes([b[m], b[m + 1]]), 0, "class index 0");
        assert_eq!(
            u16::from_le_bytes([b[m + 2], b[m + 3]]),
            NO_PROTO,
            "an ECMAScript method is untyped, so this is 0xffff and not an \
index into a proto item"
        );
        let name_off = u32::from_le_bytes([b[m + 4], b[m + 5], b[m + 6], b[m + 7]]) as usize;
        assert_eq!(b[name_off], 23, "11 << 1 | 1");
        assert_eq!(&b[name_off + 1..name_off + 12], b"func_main_0");
        // access_flags 264 takes two bytes as a ULEB128: 0x88 0x02.
        assert_eq!([b[m + 8], b[m + 9]], [0x88, 0x02]);
        assert_eq!(b[m + 10], method_tag::CODE);
        let code_off =
            u32::from_le_bytes([b[m + 11], b[m + 12], b[m + 13], b[m + 14]]) as usize;
        assert_eq!(b[m + 15], method_tag::NOTHING);
        assert_eq!(b[code_off], 0, "num_vregs");
        assert_eq!(b[code_off + 1], 3, "num_args: an entry point takes three");
        assert_eq!(b[code_off + 2], 1, "code_size");
        assert_eq!(b[code_off + 3], 0, "tries_size");
        assert_eq!(
            b[code_off + 4],
            op::RETURN_UNDEFINED,
            "0x65, read out of the real file's own code item"
        );
    }

    /// THE PAIR IN THE HEADER IS ABOUT LITERAL ARRAYS AND NOTHING ELSE.
    ///
    /// A file with string literals and no literal arrays once reported two
    /// literal arrays - the string count - beside an index offset of
    /// `ABSENT`. The runtime's validator refuses a file that claims arrays it
    /// gives no way to reach, so the container never ran. This asks for both
    /// readings at once: the header's pair must say absent while the region
    /// header's count says two.
    #[test]
    fn strings_do_not_leak_into_the_literal_array_fields() {
        let f = AbcFile {
            version: VERSION_24,
            literal_arrays: Vec::new(),
            region: vec![
                RegionEntry::Str("librarian 7".into()),
                RegionEntry::Str("print".into()),
            ],
            records: vec![Record {
                name: "L_GLOBAL;".into(),
                access_flags: 1,
                source_lang: lang::ECMASCRIPT,
                methods: vec![Method::printing("func_main_0", 0, 1)],
                fields: Vec::new(),
                annotations: Vec::new(),
                source_file: None,
            }],
        };
        let b = f.write().expect("one record and two strings");
        let num_lit = u32::from_le_bytes([b[44], b[45], b[46], b[47]]);
        let lit_off = u32::from_le_bytes([b[48], b[49], b[50], b[51]]);
        assert_eq!(num_lit, ABSENT, "no literal arrays, so absent");
        assert_eq!(lit_off, ABSENT, "and no index to reach them by");

        let index_section_off =
            u32::from_le_bytes([b[56], b[57], b[58], b[59]]) as usize;
        let at = index_section_off + 4 * 4;
        let strings_in_region =
            u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        assert_eq!(strings_in_region, 2, "the two strings the body reaches");
    }

    #[test]
    fn a_container_with_no_records_is_refused() {
        let e = AbcFile::default().write().expect_err("nothing to hold");
        assert!(e.contains("no records"), "{e}");
    }

    /// Two records and two methods, so the index and the patching are
    /// exercised past the one-of-each case that hides every off-by-one.
    #[test]
    fn two_records_each_get_an_index_entry_and_their_own_methods() {
        let f = AbcFile {
            version: VERSION_24,
            literal_arrays: Vec::new(),
            region: Vec::new(),
            records: vec![
                Record {
                    name: "L_GLOBAL;".into(),
                    access_flags: 1,
                    source_lang: lang::ECMASCRIPT,
                    methods: vec![Method::entry_point("func_main_0")],
                    fields: Vec::new(),
                    annotations: Vec::new(),
                    source_file: None,
                },
                Record {
                    name: "LOther;".into(),
                    access_flags: 1,
                    source_lang: lang::ECMASCRIPT,
                    methods: vec![
                        Method::entry_point("one"),
                        Method::entry_point("two"),
                    ],
                    fields: Vec::new(),
                    annotations: Vec::new(),
                    source_file: None,
                },
            ],
        };
        let b = f.write().expect("two records");
        let num_classes = u32::from_le_bytes([b[28], b[29], b[30], b[31]]);
        assert_eq!(num_classes, 2);
        let a = u32::from_le_bytes([b[60], b[61], b[62], b[63]]) as usize;
        let c = u32::from_le_bytes([b[64], b[65], b[66], b[67]]) as usize;
        assert!(c > a, "the second record comes after the first");
        assert_eq!(&b[a + 1..a + 10], b"L_GLOBAL;");
        assert_eq!(&b[c + 1..c + 8], b"LOther;");
        // The second record's class index is 1, not 0.
        let m = c + 9 + 4 + 1 + 1 + 1 + 2 + 1;
        assert_eq!(u16::from_le_bytes([b[m], b[m + 1]]), 1);
        let stored = u32::from_le_bytes([b[8], b[9], b[10], b[11]]);
        assert_eq!(stored, adler32(&b[12..]));
    }
}
