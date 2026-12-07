//! The `.pyc`, written by us.
//!
//! [`crate::packager::Pyc`]'s implementation. The marshal payload is encoded
//! here and the header is computed here; CPython is the CONTROL that imports
//! what we wrote, the same relationship `cc` has with our C compiler and
//! `javap` with [`crate::classfile`].
//!
//! ## The container is two parts and the second one is the interesting half
//!
//! A `.pyc` is a sixteen-byte header followed by a marshalled code object.
//! The header carries the magic number, a flags word, and then **how the file
//! decides whether it is stale**:
//!
//! - **Timestamp** - four bytes of the source's modification time and four of
//!   its size. This is 1976 in a file format, and it is CPython's default to
//!   this day.
//! - **Hash** - eight bytes of a keyed hash OF THE SOURCE. PEP 552, in the
//!   standard library since 2017.
//!
//! The second is this project's entire argument, shipped by somebody else, in
//! the one language of the ten whose incumbent already does it. Both are
//! written here, which is the only way to say that with a measurement rather
//! than an opinion: the same source produces the same hash-based `.pyc`
//! forever, and two timestamp-based ones differ in four bytes at offset 8 for
//! no reason a program could observe.
//!
//! ## Byte-identical output is not the bar, and that is a finding
//!
//! CPython's marshaller writes a back-reference instead of an object when
//! that object's refcount is above one, so the reference table depends on
//! interning decisions inside a running interpreter. The reference marshal
//! for `x = 1` refers to `<module>` by index because the string is interned
//! and to `b""` because the empty bytes are a singleton. **Nothing outside
//! CPython can reproduce that**, so this writer emits every object in full.
//! The result is a few bytes longer and loads identically, which is what the
//! control checks.
//!
//! ## What is bounded here
//!
//! The marshal version written is 4, and the code object layout is **CPython
//! 3.11 to 3.13**: those releases carry `qualname`, `localsplusnames`,
//! `localspluskinds` and `exceptiontable`, and 3.8 to 3.10 do not. The magic
//! number is a PARAMETER and never a constant, because it changes with the
//! bytecode and a guessed one produces a file the interpreter refuses without
//! saying why. [`Layout`] is the declared set, and a version outside it is
//! refused by name rather than written wrongly.

/// Which code object layout to write.
///
/// Declared rather than inferred: the fields moved in 3.11 and will move
/// again, and a writer that guesses produces a file that imports and then
/// misbehaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// 3.11, 3.12, 3.13 - qualname, localsplusnames, localspluskinds and
    /// exceptiontable all present, in that order.
    Py311To313,
    /// 3.8, 3.9, 3.10 - G-47.
    ///
    /// FOUR FIELDS THIS ONE HAS AND THE OTHER DOES NOT, and three the other
    /// has and this one does not, so the two orders agree only as far as the
    /// third word. `nlocals` sits between `kwonlyargcount` and `stacksize`;
    /// the single `localsplusnames` is three tuples here - `varnames`,
    /// `freevars`, `cellvars` - with no kinds bytes beside them; there is no
    /// `qualname`; and there is no `exceptiontable`, because 3.10 has no
    /// zero-cost exceptions and keeps its handlers on a block stack instead.
    ///
    /// Confirmed against a reference marshal from CPython 3.10.11 on this
    /// machine, the same way the other one was confirmed against 3.12.3.
    Py38To310,
}

/// How the file decides it is stale.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Invalidation {
    /// The source's modification time and size. CPython's default, and the
    /// rule this whole project exists to replace.
    Timestamp { mtime: u32, size: u32 },
    /// A keyed hash of the source. PEP 552.
    ///
    /// `check_source` tells the interpreter to verify the hash on import
    /// rather than trust the file; false makes it an unchecked claim, which is
    /// for a build that is certain nothing moved.
    Hash { check_source: bool },
}

/// A code object, in the fields the marshal format wants.
///
/// CLONE BECAUSE A FUNCTION'S CODE OBJECT IS WRITTEN ONCE AND MAY BE EMITTED
/// TWICE: `crate::pycode` writes a body narrow and then again wide when a
/// jump did not reach, and the second pass has to put the same constants in
/// the same places. Rebuilding the function instead would mean writing it
/// twice over, which is the same bytes for more work.
#[derive(Clone, Debug)]
pub struct CodeObject {
    pub argcount: u32,
    pub posonlyargcount: u32,
    pub kwonlyargcount: u32,
    pub stacksize: u32,
    pub flags: u32,
    pub code: Vec<u8>,
    pub consts: Vec<Const>,
    pub names: Vec<String>,
    pub localsplusnames: Vec<String>,
    pub localspluskinds: Vec<u8>,
    pub filename: String,
    pub name: String,
    pub qualname: String,
    pub firstlineno: u32,
    pub linetable: Vec<u8>,
    pub exceptiontable: Vec<u8>,
}

/// A constant a code object can hold.
///
/// Not every marshal type - the ones a module body actually puts in
/// `co_consts`. A float or a complex would be two more arms and neither
/// appears in anything this writes yet, so they are absent rather than
/// written wrongly.
#[derive(Clone, Debug)]
pub enum Const {
    None,
    True,
    False,
    Int(i32),
    /// A float. HELD AS THE f64 and written as its eight bytes.
    ///
    /// Python's `float` IS a double, so there is one kind here rather than
    /// the two a language with both would need.
    Float(f64),
    Str(String),
    Bytes(Vec<u8>),
    Tuple(Vec<Const>),
    Code(Box<CodeObject>),
}

// The type codes, from CPython's marshal.c. FLAG_REF is deliberately never
// set: see this module's header on why byte-identical output is unreachable.
const TYPE_NONE: u8 = b'N';
const TYPE_FALSE: u8 = b'F';
const TYPE_TRUE: u8 = b'T';
const TYPE_INT: u8 = b'i';
/// `TYPE_BINARY_FLOAT`, the eight-byte IEEE 754 form.
///
/// AND NOT `TYPE_FLOAT`, WHICH IS A DECIMAL STRING. marshal has both: `f` is
/// a length byte followed by the number written out in text, which CPython
/// has not produced since version 1 of the format, and `g` is the bytes.
/// Writing the text form would make the constant depend on how many digits
/// were printed - and a double has no exact short decimal, so a round trip
/// through 17 digits is a different number from the one on the page.
const TYPE_BINARY_FLOAT: u8 = b'g';
const TYPE_BYTES: u8 = b's';
const TYPE_SMALL_TUPLE: u8 = b')';
const TYPE_SHORT_ASCII: u8 = b'z';
const TYPE_UNICODE: u8 = b'u';
const TYPE_CODE: u8 = b'c';

fn w_u32(out: &mut Vec<u8>, v: u32) {
    out.extend(v.to_le_bytes());
}

fn w_bytes(out: &mut Vec<u8>, b: &[u8]) {
    out.push(TYPE_BYTES);
    w_u32(out, b.len() as u32);
    out.extend(b);
}

/// A string, in the shortest encoding that fits.
///
/// `z` carries a ONE-byte length and only ASCII, which is what every
/// identifier and filename in practice is; anything else goes out as `u` with
/// a four-byte length. Choosing wrongly is not a size question: a non-ASCII
/// string written as `z` is decoded as Latin-1 and the name silently changes.
fn w_str(out: &mut Vec<u8>, s: &str) {
    if s.is_ascii() && s.len() < 256 {
        out.push(TYPE_SHORT_ASCII);
        out.push(s.len() as u8);
        out.extend(s.as_bytes());
    } else {
        out.push(TYPE_UNICODE);
        w_u32(out, s.len() as u32);
        out.extend(s.as_bytes());
    }
}

fn w_const(out: &mut Vec<u8>, c: &Const, layout: Layout) {
    match c {
        Const::None => out.push(TYPE_NONE),
        Const::True => out.push(TYPE_TRUE),
        Const::False => out.push(TYPE_FALSE),
        Const::Int(v) => {
            out.push(TYPE_INT);
            out.extend(v.to_le_bytes());
        }
        // LITTLE-ENDIAN, which marshal's `g` is on every platform CPython
        // supports - `w_float_bin` writes the bytes through `PyFloat_Pack8`
        // with `le=1`. The `i` above is little-endian for the same reason,
        // and the class file next door is big-endian for all of it: two
        // containers, two answers, and neither is a default.
        Const::Float(v) => {
            out.push(TYPE_BINARY_FLOAT);
            out.extend(v.to_le_bytes());
        }
        Const::Str(s) => w_str(out, s),
        Const::Bytes(b) => w_bytes(out, b),
        Const::Tuple(items) => w_tuple_consts(out, items, layout),
        Const::Code(c) => w_code(out, c, layout),
    }
}

/// A tuple of constants.
///
/// `)` carries a ONE-byte count, which is why a tuple of 256 constants needs
/// the long form - and a module with that many is ordinary, so the limit is
/// checked rather than assumed.
fn w_tuple_consts(out: &mut Vec<u8>, items: &[Const], layout: Layout) {
    if items.len() < 256 {
        out.push(TYPE_SMALL_TUPLE);
        out.push(items.len() as u8);
    } else {
        out.push(b'(');
        w_u32(out, items.len() as u32);
    }
    for i in items {
        w_const(out, i, layout);
    }
}

fn w_tuple_strs(out: &mut Vec<u8>, items: &[String]) {
    if items.len() < 256 {
        out.push(TYPE_SMALL_TUPLE);
        out.push(items.len() as u8);
    } else {
        out.push(b'(');
        w_u32(out, items.len() as u32);
    }
    for i in items {
        w_str(out, i);
    }
}

/// A code object.
///
/// THE FIELD ORDER IS THE FORMAT AND NOT A CHOICE, and it is the thing that
/// moves between releases. This is the 3.11-to-3.13 order, confirmed against
/// a reference marshal from 3.12.3 rather than read off a document: argcount,
/// posonlyargcount, kwonlyargcount, stacksize, flags, code, consts, names,
/// localsplusnames, localspluskinds, filename, name, qualname, firstlineno,
/// linetable, exceptiontable.
fn w_code(out: &mut Vec<u8>, c: &CodeObject, layout: Layout) {
    out.push(TYPE_CODE);
    w_u32(out, c.argcount);
    w_u32(out, c.posonlyargcount);
    w_u32(out, c.kwonlyargcount);
    // 3.10 COUNTS THE LOCALS IN A FIELD OF ITS OWN, where 3.11 derives the
    // number from `localsplusnames` and its kinds. Every name this writer
    // puts in that list is a plain fast local - there are no cells and no
    // free variables, because nothing it compiles nests a function - so the
    // count is the length and that is exact rather than an approximation.
    if layout == Layout::Py38To310 {
        w_u32(out, c.localsplusnames.len() as u32);
    }
    w_u32(out, c.stacksize);
    w_u32(out, c.flags);
    w_bytes(out, &c.code);
    w_tuple_consts(out, &c.consts, layout);
    w_tuple_strs(out, &c.names);
    match layout {
        Layout::Py311To313 => {
            w_tuple_strs(out, &c.localsplusnames);
            w_bytes(out, &c.localspluskinds);
        }
        // THREE TUPLES AND NO KINDS. The second and third are empty for the
        // reason the count above is exact: a closure needs a cell and nothing
        // this compiles has one. Writing `localsplusnames` into `varnames`
        // and two empty tuples after it is therefore the whole conversion,
        // and not a lossy one - `localspluskinds` is checked below so that it
        // staying all-`CO_FAST_LOCAL` is a fact and not an assumption.
        Layout::Py38To310 => {
            w_tuple_strs(out, &c.localsplusnames);
            w_tuple_strs(out, &[]);
            w_tuple_strs(out, &[]);
        }
    }
    w_str(out, &c.filename);
    w_str(out, &c.name);
    if layout == Layout::Py311To313 {
        w_str(out, &c.qualname);
    }
    w_u32(out, c.firstlineno);
    w_bytes(out, &c.linetable);
    if layout == Layout::Py311To313 {
        w_bytes(out, &c.exceptiontable);
    }
}

/// Whether this code object can be written in `layout` at all.
///
/// REFUSED BY NAME RATHER THAN WRITTEN WITHOUT THE FIELD, which is the whole
/// point of [`Layout`] being declared. A 3.10 code object has nowhere to put
/// an exception table and nowhere to put a cell variable's kind, so a body
/// that has either is a body this writer cannot produce for 3.10 - and
/// dropping the field would give a file that imports, runs, and then does not
/// handle the exception it was written to handle.
pub fn fits(c: &CodeObject, layout: Layout) -> Result<(), String> {
    if layout != Layout::Py38To310 {
        return Ok(());
    }
    if !c.exceptiontable.is_empty() {
        return Err(format!(
            "`{}` has an exception table, and 3.8 to 3.10 have no field for one: those \
releases keep handlers on a BLOCK STACK - `SETUP_FINALLY`, `POP_BLOCK`, \
`JUMP_IF_NOT_EXC_MATCH` - which is a different machine from 3.11's zero-cost exceptions \
and not a different encoding of the same thing. Writing the body without the table would \
give a file that imports, runs, and silently handles nothing",
            c.name
        ));
    }
    if c.localspluskinds.iter().any(|k| *k != CO_FAST_LOCAL) {
        return Err(format!(
            "`{}` has a local that is not a plain fast local, and the 3.8-to-3.10 layout \
has no kinds table to say so: it splits the names into `varnames`, `freevars` and \
`cellvars` instead, and this writer has only ever produced the first",
            c.name
        ));
    }
    for k in &c.consts {
        if let Const::Code(inner) = k {
            fits(inner, layout)?;
        }
    }
    Ok(())
}

/// The marshalled payload on its own, without the header.
pub fn marshal(code: &CodeObject, layout: Layout) -> Vec<u8> {
    let mut out = Vec::new();
    w_code(&mut out, code, layout);
    out
}

/// The whole file.
///
/// `magic` is the four bytes `importlib.util.MAGIC_NUMBER` gives for the
/// interpreter this file is for. ASKED, NEVER GUESSED: it changes with the
/// bytecode, and a wrong one is refused by the interpreter without a useful
/// message.
pub fn write(
    magic: [u8; 4],
    invalidation: Invalidation,
    source: &[u8],
    code: &CodeObject,
    layout: Layout,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + 128);
    out.extend(magic);
    match invalidation {
        Invalidation::Timestamp { mtime, size } => {
            // Flags zero: no bit set means the old rule.
            w_u32(&mut out, 0);
            w_u32(&mut out, mtime);
            w_u32(&mut out, size);
        }
        Invalidation::Hash { check_source } => {
            // Bit 0 says hash-based; bit 1 says verify it on import.
            let flags = 1u32 | if check_source { 2 } else { 0 };
            w_u32(&mut out, flags);
            // ALL FOUR MAGIC BYTES, which is what CPython's
            // `_RAW_MAGIC_NUMBER` is: `int.from_bytes(MAGIC_NUMBER, 'little')`,
            // so the `\r\n` at the end is part of the key. The first version
            // keyed on the two-byte version number alone - 3531 instead of
            // 168627659 for 3.12 - and the interpreter was the only thing that
            // could tell, because a keyed hash's value cannot be checked by
            // reading the file.
            out.extend(source_hash(u32::from_le_bytes(magic) as u64, source).to_le_bytes());
        }
    }
    out.extend(marshal(code, layout));
    out
}

/// CPython's `_imp.source_hash`, which is SipHash-1-3 keyed on the magic
/// number.
///
/// Written out rather than called, because calling it would mean running the
/// interpreter to produce a file whose point is that we produced it. The key
/// is the raw magic number in the low word and zero in the high one, which is
/// what `_Py_KeyedHash` does - and this is the one part of the format whose
/// value cannot be checked by reading the file, so the control is the only
/// proof: an interpreter that accepts the file computed the same number.
fn source_hash(key: u64, src: &[u8]) -> u64 {
    // SipHash-1-3: one compression round per block, three finalisation rounds.
    let k0 = key;
    let k1 = 0u64;
    let mut v0 = 0x736f_6d65_7073_6575 ^ k0;
    let mut v1 = 0x646f_7261_6e64_6f6d ^ k1;
    let mut v2 = 0x6c79_6765_6e65_7261 ^ k0;
    let mut v3 = 0x7465_6462_7974_6573 ^ k1;

    fn round(v0: &mut u64, v1: &mut u64, v2: &mut u64, v3: &mut u64) {
        *v0 = v0.wrapping_add(*v1);
        *v1 = v1.rotate_left(13);
        *v1 ^= *v0;
        *v0 = v0.rotate_left(32);
        *v2 = v2.wrapping_add(*v3);
        *v3 = v3.rotate_left(16);
        *v3 ^= *v2;
        *v0 = v0.wrapping_add(*v3);
        *v3 = v3.rotate_left(21);
        *v3 ^= *v0;
        *v2 = v2.wrapping_add(*v1);
        *v1 = v1.rotate_left(17);
        *v1 ^= *v2;
        *v2 = v2.rotate_left(32);
    }

    let mut chunks = src.chunks_exact(8);
    for c in &mut chunks {
        let m = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        v3 ^= m;
        round(&mut v0, &mut v1, &mut v2, &mut v3);
        v0 ^= m;
    }
    // The last block holds the remaining bytes and the length in its top byte.
    let rest = chunks.remainder();
    let mut last = (src.len() as u64) << 56;
    for (i, b) in rest.iter().enumerate() {
        last |= (*b as u64) << (8 * i);
    }
    v3 ^= last;
    round(&mut v0, &mut v1, &mut v2, &mut v3);
    v0 ^= last;

    v2 ^= 0xff;
    round(&mut v0, &mut v1, &mut v2, &mut v3);
    round(&mut v0, &mut v1, &mut v2, &mut v3);
    round(&mut v0, &mut v1, &mut v2, &mut v3);
    v0 ^ v1 ^ v2 ^ v3
}

/// How CPython tags an ordinary local, including a parameter, in
/// `localspluskinds`.
///
/// 3.11 gave every local a kind byte: `0x20` for a local, `0x40` for a cell a
/// closure captures, `0x80` for a free variable. A function with parameters
/// and an empty `localspluskinds` is a code object CPython will read with the
/// wrong number of fast locals, and `marshal.loads` does not validate - it
/// segfaults the interpreter, which this module's header says and which is
/// why the kinds are written rather than left empty.
pub const CO_FAST_LOCAL: u8 = 0x20;

/// The source this writer's demo module is the compiled form of.
pub const DEMO_SOURCE: &[u8] =
    b"def add(a, b):\n    return a + b\n\nprint(\"librarian\", add(3, 4))\n";

/// CPython 3.12's magic number.
pub const MAGIC_312: [u8; 4] = [203, 13, 13, 10];

/// CPython 3.10's magic number - G-47.
///
/// `importlib.util.MAGIC_NUMBER` on a real 3.10.11 on this machine, not a
/// number from a table: the low word is 3439 and the two bytes after it are
/// the carriage return and newline every magic carries, which are there so a
/// text-mode transfer stops being valid rather than becoming subtly wrong.
pub const MAGIC_310: [u8; 4] = [111, 13, 13, 10];

/// A module that defines a function, calls it, and prints the result.
///
/// NOT `x = 1`. The container had only ever held a module whose whole body
/// was a store of a constant, which exercises almost nothing: no nested code
/// object, no string constant, no name table worth the name, no parameters and
/// so no `localspluskinds`. This one has all of those, and what it prints
/// depends on the nested function actually running.
///
/// THE OPCODES AND THE LINE TABLE CAME OUT OF CPYTHON 3.12.3, which was asked
/// to compile [`DEMO_SOURCE`] and then asked for every field of the result.
/// Writing bytecode from memory of a mnemonic table is how the symbol-kind
/// table in `crate::goobj` came out wrong in a way that read perfectly, and a
/// wrong code object here does not read wrong - it crashes the interpreter.
pub fn demo_module() -> CodeObject {
    let add = CodeObject {
        argcount: 2,
        posonlyargcount: 0,
        kwonlyargcount: 0,
        stacksize: 2,
        // 3 is CO_OPTIMIZED | CO_NEWLOCALS, which every function body carries
        // and a module body does not.
        flags: 3,
        // RESUME, LOAD_FAST a, LOAD_FAST b, BINARY_OP +, RETURN_VALUE
        code: vec![151, 0, 124, 0, 124, 1, 122, 0, 0, 0, 83, 0],
        consts: vec![Const::None],
        names: Vec::new(),
        localsplusnames: vec!["a".into(), "b".into()],
        localspluskinds: vec![CO_FAST_LOCAL, CO_FAST_LOCAL],
        filename: "m.py".into(),
        name: "add".into(),
        qualname: "add".into(),
        firstlineno: 1,
        linetable: vec![128, 0, 216, 11, 12, 136, 113, 137, 53, 128, 76],
        exceptiontable: Vec::new(),
    };
    CodeObject {
        argcount: 0,
        posonlyargcount: 0,
        kwonlyargcount: 0,
        stacksize: 7,
        flags: 0,
        code: vec![
            151, 0, 100, 0, 132, 0, 90, 0, 2, 0, 101, 1, 100, 1, 2, 0, 101, 0, 100, 2,
            100, 3, 171, 2, 0, 0, 0, 0, 0, 0, 171, 2, 0, 0, 0, 0, 0, 0, 1, 0, 121, 4,
        ],
        consts: vec![
            Const::Code(Box::new(add)),
            Const::Str("librarian".into()),
            Const::Int(3),
            Const::Int(4),
            Const::None,
        ],
        names: vec!["add".into(), "print".into()],
        localsplusnames: Vec::new(),
        localspluskinds: Vec::new(),
        filename: "m.py".into(),
        name: "<module>".into(),
        qualname: "<module>".into(),
        firstlineno: 1,
        linetable: vec![
            240, 3, 1, 1, 1, 242, 2, 1, 1, 17, 241, 6, 0, 1, 6, 128, 107, 145, 51, 144,
            113, 152, 33, 147, 57, 213, 0, 29,
        ],
        exceptiontable: Vec::new(),
    }
}

/// Write a `.pyc` holding [`demo_module`], for CPython to import and run.
///
/// Reached from `librarian pyc <out.pyc>`. The check is not that the bytes
/// look right: it is that the interpreter imports the module and the module
/// prints `librarian 7`, which it can only do by running the nested function.
pub fn write_cmd(out: &std::path::Path) -> Result<(), String> {
    let code = demo_module();
    let bytes = write(
        MAGIC_312,
        Invalidation::Hash {
            check_source: false,
        },
        DEMO_SOURCE,
        &code,
        Layout::Py311To313,
    );
    std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "wrote {} - {} bytes, hash-invalidated, magic {:?}",
        out.display(),
        bytes.len(),
        MAGIC_312
    );
    println!(
        "  a module defining add(a, b), calling it, and printing the result - \
{} constants, {} names, one nested code object",
        code.consts.len(),
        code.names.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `x = 1` as 3.12 compiles it, taken from a reference marshal rather
    /// than written from memory of the opcodes.
    fn x_equals_one() -> CodeObject {
        CodeObject {
            argcount: 0,
            posonlyargcount: 0,
            kwonlyargcount: 0,
            stacksize: 1,
            flags: 0,
            // RESUME 0, LOAD_CONST 0, STORE_NAME 0, RETURN_CONST 1
            code: vec![151, 0, 100, 0, 90, 0, 121, 1],
            consts: vec![Const::Int(1), Const::None],
            names: vec!["x".into()],
            localsplusnames: Vec::new(),
            localspluskinds: Vec::new(),
            filename: "m.py".into(),
            name: "<module>".into(),
            qualname: "<module>".into(),
            firstlineno: 1,
            linetable: vec![240, 3, 1, 1, 1, 216, 4, 5, 129, 1],
            exceptiontable: Vec::new(),
        }
    }

    #[test]
    fn the_header_is_sixteen_bytes_and_says_how_it_decides_it_is_stale() {
        let magic = [203, 13, 13, 10]; // 3.12
        let code = x_equals_one();
        let ts = write(
            magic,
            Invalidation::Timestamp {
                mtime: 0x1122_3344,
                size: 6,
            },
            b"x = 1\n",
            &code,
            Layout::Py311To313,
        );
        assert_eq!(&ts[0..4], &magic);
        assert_eq!(u32::from_le_bytes([ts[4], ts[5], ts[6], ts[7]]), 0, "no flag");
        assert_eq!(
            u32::from_le_bytes([ts[8], ts[9], ts[10], ts[11]]),
            0x1122_3344,
            "the modification time, which is the whole 1976 rule in four bytes"
        );
        assert_eq!(u32::from_le_bytes([ts[12], ts[13], ts[14], ts[15]]), 6);

        let h = write(
            magic,
            Invalidation::Hash { check_source: true },
            b"x = 1\n",
            &code,
            Layout::Py311To313,
        );
        assert_eq!(
            u32::from_le_bytes([h[4], h[5], h[6], h[7]]),
            3,
            "bit 0 hash-based, bit 1 check the source"
        );
        assert_eq!(ts.len(), h.len(), "both headers are sixteen bytes");
    }

    #[test]
    fn the_same_source_hashes_the_same_forever_and_a_timestamp_does_not() {
        // THIS PROJECT'S ARGUMENT, IN ONE TEST, IN THE ONE LANGUAGE WHOSE
        // INCUMBENT ALREADY WON IT. Two builds of identical source differ in
        // four bytes at offset 8 under the old rule and are identical under
        // the new one, and no program can observe the difference the four
        // bytes record.
        let magic = [203, 13, 13, 10];
        let code = x_equals_one();
        let src = b"x = 1\n";
        let a = write(magic, Invalidation::Hash { check_source: true }, src, &code, Layout::Py311To313);
        let b = write(magic, Invalidation::Hash { check_source: true }, src, &code, Layout::Py311To313);
        assert_eq!(a, b, "a hash-based pyc is a function of the source");

        let t1 = write(magic, Invalidation::Timestamp { mtime: 1000, size: 6 }, src, &code, Layout::Py311To313);
        let t2 = write(magic, Invalidation::Timestamp { mtime: 2000, size: 6 }, src, &code, Layout::Py311To313);
        assert_ne!(t1, t2, "the same source, two files");
        let differing: Vec<usize> = t1
            .iter()
            .zip(&t2)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        // CONFINED TO THE TIMESTAMP FIELD, which is the claim. The first
        // version of this asserted all four bytes differ, and 1000 against
        // 2000 differ in two - the assertion was about the numbers I happened
        // to pick rather than about the format.
        assert!(
            !differing.is_empty() && differing.iter().all(|i| (8..12).contains(i)),
            "the two files may differ only inside the four-byte modification \
time at offset 8, and they differ at {differing:?}"
        );
        assert_eq!(
            &t1[12..],
            &t2[12..],
            "everything from the size onwards is identical, so the four bytes \
record something no program can observe"
        );

        // And the hash really depends on the source rather than being a
        // constant that happens to be stable.
        let other = write(magic, Invalidation::Hash { check_source: true }, b"x = 2\n", &code, Layout::Py311To313);
        assert_ne!(&a[8..16], &other[8..16], "a different source, a different hash");
    }

    #[test]
    fn the_files_land_where_a_control_can_import_them() {
        // THE ASSERTIONS HERE ARE OURS ABOUT OUR OWN BYTES. Whether CPython
        // agrees is a different question and only an interpreter can answer
        // it - above all for the hash, which is the one field whose value
        // cannot be checked by reading the file. An interpreter that accepts
        // a `check_source` file computed the same number we did.
        //
        // Written out rather than verified here, because a test that spawns an
        // interpreter is UNASKED on a machine without one, and this project
        // counts an unasked question as lost rather than passed.
        let dir = std::env::temp_dir();
        let magic = [203, 13, 13, 10]; // 3.12
        let src = b"x = 1\n";
        let code = x_equals_one();
        std::fs::write(dir.join("librarian_pyc_src.py"), src).expect("write");
        for (name, inv) in [
            (
                "librarian_pyc_timestamp.pyc",
                Invalidation::Timestamp { mtime: 0, size: 6 },
            ),
            (
                "librarian_pyc_unchecked.pyc",
                Invalidation::Hash { check_source: false },
            ),
            (
                "librarian_pyc_checked.pyc",
                Invalidation::Hash { check_source: true },
            ),
        ] {
            let bytes = write(magic, inv, src, &code, Layout::Py311To313);
            assert_eq!(bytes.len(), 16 + marshal(&code, Layout::Py311To313).len());
            std::fs::write(dir.join(name), &bytes).expect("write");
        }
    }

    #[test]
    fn the_code_objects_field_order_is_the_one_a_reference_marshal_had() {
        // The order moved in 3.11 and will move again, so it is checked
        // against the bytes a real interpreter produced rather than against
        // anybody's memory of the layout.
        let m = marshal(&x_equals_one(), Layout::Py311To313);
        assert_eq!(m[0], TYPE_CODE, "a code object");
        // argcount, posonly, kwonly, stacksize, flags
        assert_eq!(u32::from_le_bytes([m[1], m[2], m[3], m[4]]), 0);
        assert_eq!(u32::from_le_bytes([m[13], m[14], m[15], m[16]]), 1, "stacksize");
        assert_eq!(u32::from_le_bytes([m[17], m[18], m[19], m[20]]), 0, "flags");
        assert_eq!(m[21], TYPE_BYTES, "co_code is the sixth field");
        assert_eq!(
            u32::from_le_bytes([m[22], m[23], m[24], m[25]]),
            8,
            "eight bytes of bytecode"
        );
        assert_eq!(&m[26..34], &[151, 0, 100, 0, 90, 0, 121, 1]);
        assert_eq!(m[34], TYPE_SMALL_TUPLE, "then co_consts");
        assert_eq!(m[35], 2, "two of them");
    }

    #[test]
    fn a_short_ascii_string_carries_one_length_byte_and_only_ascii() {
        // Choosing wrongly is not a size question: a non-ASCII string written
        // as `z` is decoded as Latin-1 and the name silently changes.
        let mut out = Vec::new();
        w_str(&mut out, "x");
        assert_eq!(out, vec![TYPE_SHORT_ASCII, 1, b'x']);
        let mut out = Vec::new();
        w_str(&mut out, "\u{00e9}");
        assert_eq!(out[0], TYPE_UNICODE, "not ASCII, so the long form");
    }
}
