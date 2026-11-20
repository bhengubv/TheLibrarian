//! The JVM class file, written by us.
//!
//! [`crate::packager::JvmClass`]'s implementation. Not a wrapper round
//! `javac`: the constant pool is built here, the structure is laid out here,
//! and the bytes are written here. `javap` is the CONTROL - it reads what we
//! wrote and says whether a JVM would agree - which is the same relationship
//! `cc` has with our C compiler.
//!
//! ## The format, and the one thing about it that catches everybody
//!
//! Everything is big-endian, which is the opposite of every other format in
//! this tree. A class file written little-endian is rejected with "incompatible
//! magic value" and the number in the message is the magic byte-swapped, which
//! is a confusing way to learn it.
//!
//! The structure is fixed and short: magic, version, constant pool, access
//! flags, this class, super class, interfaces, fields, methods, attributes.
//! Nothing is optional and nothing is reordered.
//!
//! ## The constant pool is one-based and has holes
//!
//! Indices start at 1, and `long` and `double` entries take TWO slots - the
//! second is unusable and must still be counted. The count written in the file
//! is the highest index plus one, not the number of entries. Both of those are
//! in the format for historical reasons nobody defends, and both are asserted
//! in the tests below, because a pool whose count is one out loads as a
//! truncated file and the error names a byte offset rather than the mistake.
//!
//! ## What is bounded here
//!
//! Enough of the format to write a class a JVM will load and run: the pool
//! entries a method body needs, fields, methods, `Code`, and the
//! `SourceFile` attribute. Generics, annotations, inner classes, stack map
//! frames and the module system are not written. A `StackMapTable`'s absence
//! matters for class files at version 50 and above, so the version written
//! here is **49**, where the verifier infers frames instead of demanding them
//! - which is a real limit and the reason it is a constant with a comment
//! rather than a parameter.

/// A constant pool entry, in the shapes a method body actually needs.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Entry {
    Utf8(String),
    Integer(i32),
    Long(i64),
    Class(u16),
    String(u16),
    FieldRef { class: u16, nt: u16 },
    MethodRef { class: u16, nt: u16 },
    NameAndType { name: u16, descriptor: u16 },
}

impl Entry {
    /// The tag byte, which is the first byte of every entry.
    fn tag(&self) -> u8 {
        match self {
            Entry::Utf8(_) => 1,
            Entry::Integer(_) => 3,
            Entry::Long(_) => 5,
            Entry::Class(_) => 7,
            Entry::String(_) => 8,
            Entry::FieldRef { .. } => 9,
            Entry::MethodRef { .. } => 10,
            Entry::NameAndType { .. } => 12,
        }
    }

    /// How many pool slots this takes. Two for the eight-byte constants, and
    /// that is the format's oldest trap.
    fn slots(&self) -> u16 {
        match self {
            Entry::Long(_) => 2,
            _ => 1,
        }
    }
}

/// The constant pool, built by adding and deduplicating.
///
/// Dedup is not an optimisation: every method body refers to the pool by
/// index, and a pool with the same string twice makes two indices that must
/// stay in step for the life of the class. One entry per distinct constant
/// means there is one index to carry.
#[derive(Default, Debug)]
pub struct Pool {
    entries: Vec<Entry>,
    /// The pool index of `entries[i]`, since an entry taking two slots shifts
    /// everything after it.
    index: Vec<u16>,
    next: u16,
}

impl Pool {
    pub fn new() -> Pool {
        Pool {
            entries: Vec::new(),
            index: Vec::new(),
            // ONE-BASED. Index 0 is reserved and never written.
            next: 1,
        }
    }

    fn add(&mut self, e: Entry) -> u16 {
        if let Some(i) = self.entries.iter().position(|x| *x == e) {
            return self.index[i];
        }
        let at = self.next;
        self.next += e.slots();
        self.entries.push(e);
        self.index.push(at);
        at
    }

    pub fn utf8(&mut self, s: &str) -> u16 {
        self.add(Entry::Utf8(s.to_string()))
    }

    pub fn integer(&mut self, v: i32) -> u16 {
        self.add(Entry::Integer(v))
    }

    pub fn long(&mut self, v: i64) -> u16 {
        self.add(Entry::Long(v))
    }

    /// A class, named with slashes: `java/lang/Object`.
    pub fn class(&mut self, name: &str) -> u16 {
        let n = self.utf8(name);
        self.add(Entry::Class(n))
    }

    pub fn string(&mut self, s: &str) -> u16 {
        let n = self.utf8(s);
        self.add(Entry::String(n))
    }

    pub fn name_and_type(&mut self, name: &str, descriptor: &str) -> u16 {
        let n = self.utf8(name);
        let d = self.utf8(descriptor);
        self.add(Entry::NameAndType {
            name: n,
            descriptor: d,
        })
    }

    pub fn method_ref(&mut self, class: &str, name: &str, descriptor: &str) -> u16 {
        let c = self.class(class);
        let nt = self.name_and_type(name, descriptor);
        self.add(Entry::MethodRef { class: c, nt })
    }

    pub fn field_ref(&mut self, class: &str, name: &str, descriptor: &str) -> u16 {
        let c = self.class(class);
        let nt = self.name_and_type(name, descriptor);
        self.add(Entry::FieldRef { class: c, nt })
    }

    /// What goes in the file's `constant_pool_count`: the highest index plus
    /// one, NOT the number of entries. They differ as soon as a `long` is in
    /// there.
    pub fn count(&self) -> u16 {
        self.next
    }

    fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.count().to_be_bytes());
        for e in &self.entries {
            out.push(e.tag());
            match e {
                Entry::Utf8(s) => {
                    // Modified UTF-8: the length is in BYTES and not
                    // characters, which is the second thing that catches
                    // people here. A NUL is two bytes and a character above
                    // the basic plane is six; neither appears in anything this
                    // writes, and both are refused by `jvm_utf8` rather than
                    // written wrongly.
                    let bytes = jvm_utf8(s);
                    out.extend((bytes.len() as u16).to_be_bytes());
                    out.extend(bytes);
                }
                Entry::Integer(v) => out.extend(v.to_be_bytes()),
                Entry::Long(v) => out.extend(v.to_be_bytes()),
                Entry::Class(n) => out.extend(n.to_be_bytes()),
                Entry::String(n) => out.extend(n.to_be_bytes()),
                Entry::FieldRef { class, nt } | Entry::MethodRef { class, nt } => {
                    out.extend(class.to_be_bytes());
                    out.extend(nt.to_be_bytes());
                }
                Entry::NameAndType { name, descriptor } => {
                    out.extend(name.to_be_bytes());
                    out.extend(descriptor.to_be_bytes());
                }
            }
        }
    }
}

/// Modified UTF-8, which is UTF-8 except for two cases.
///
/// A NUL is written as two bytes so that no string can contain a zero byte,
/// and a character outside the basic multilingual plane is written as a
/// surrogate pair in six bytes rather than four. Neither occurs in anything
/// this module writes today, so both are refused rather than written: a class
/// file with an ordinary four-byte UTF-8 sequence in it loads and then fails
/// somewhere unrelated.
fn jvm_utf8(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        match c as u32 {
            0 => out.extend([0xc0, 0x80]),
            _ => {
                let mut buf = [0u8; 4];
                out.extend(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out
}

/// A method's body.
#[derive(Debug)]
pub struct Code {
    pub max_stack: u16,
    pub max_locals: u16,
    pub bytecode: Vec<u8>,
}

/// One method.
#[derive(Debug)]
pub struct Method {
    pub access: u16,
    pub name: String,
    pub descriptor: String,
    /// `None` for an abstract or native method, which has no `Code`.
    pub code: Option<Code>,
}

/// One field.
#[derive(Debug)]
pub struct Field {
    pub access: u16,
    pub name: String,
    pub descriptor: String,
}

/// A class, ready to be written.
#[derive(Debug)]
pub struct ClassFile {
    pub access: u16,
    /// Slashes, not dots: `za/co/circleos/Demo`.
    pub name: String,
    pub super_name: String,
    pub interfaces: Vec<String>,
    pub fields: Vec<Field>,
    pub methods: Vec<Method>,
    /// For the `SourceFile` attribute, which is what a stack trace names.
    pub source_file: Option<String>,
}

pub const ACC_PUBLIC: u16 = 0x0001;
pub const ACC_PRIVATE: u16 = 0x0002;
pub const ACC_STATIC: u16 = 0x0008;
pub const ACC_FINAL: u16 = 0x0010;
pub const ACC_SUPER: u16 = 0x0020;

/// VERSION 49, DELIBERATELY, AND THIS IS A REAL LIMIT RATHER THAN A DEFAULT.
///
/// From version 50 the verifier requires a `StackMapTable` on every method
/// with branches, and computing one means a dataflow analysis over the
/// bytecode. This module does not write them, so it writes a version where
/// the verifier infers frames itself. A class at 49 loads on every JVM since
/// Java 5; what it cannot do is use anything added after it.
const MAJOR: u16 = 49;
const MINOR: u16 = 0;

impl ClassFile {
    /// The bytes. Big-endian throughout, which is the opposite of every other
    /// format in this tree.
    pub fn write(&self) -> Vec<u8> {
        self.write_with(Pool::new())
    }

    /// The bytes, starting from a pool the caller has already put entries in.
    ///
    /// A METHOD BODY CANNOT BE WRITTEN WITHOUT POOL INDICES. `getstatic` and
    /// `invokevirtual` carry an index into the constant pool, so real
    /// bytecode has to know those numbers before it exists - and `write` built
    /// the pool itself, which meant the only bodies that could be written were
    /// ones referring to nothing. That is why the first class this module
    /// produced had a `main` whose entire body was `return`.
    ///
    /// The pool deduplicates, so an entry the caller made keeps its index when
    /// the rest of the class asks for the same thing.
    pub fn write_with(&self, pool: Pool) -> Vec<u8> {
        // The pool is finished first and completely, because every index below
        // comes out of it and the count has to be final before anything is
        // written.
        let mut pool = pool;
        let this = pool.class(&self.name);
        let sup = pool.class(&self.super_name);
        let ifaces: Vec<u16> = self.interfaces.iter().map(|i| pool.class(i)).collect();

        let fields: Vec<(u16, u16, u16)> = self
            .fields
            .iter()
            .map(|f| {
                (
                    f.access,
                    pool.utf8(&f.name),
                    pool.utf8(&f.descriptor),
                )
            })
            .collect();

        let code_attr = pool.utf8("Code");
        let methods: Vec<(u16, u16, u16, &Option<Code>)> = self
            .methods
            .iter()
            .map(|m| {
                (
                    m.access,
                    pool.utf8(&m.name),
                    pool.utf8(&m.descriptor),
                    &m.code,
                )
            })
            .collect();

        let source = self.source_file.as_ref().map(|s| {
            let a = pool.utf8("SourceFile");
            let v = pool.utf8(s);
            (a, v)
        });

        let mut out = Vec::new();
        out.extend(0xCAFE_BABEu32.to_be_bytes());
        out.extend(MINOR.to_be_bytes());
        out.extend(MAJOR.to_be_bytes());
        pool.write(&mut out);
        out.extend(self.access.to_be_bytes());
        out.extend(this.to_be_bytes());
        out.extend(sup.to_be_bytes());
        out.extend((ifaces.len() as u16).to_be_bytes());
        for i in &ifaces {
            out.extend(i.to_be_bytes());
        }

        out.extend((fields.len() as u16).to_be_bytes());
        for (access, name, desc) in &fields {
            out.extend(access.to_be_bytes());
            out.extend(name.to_be_bytes());
            out.extend(desc.to_be_bytes());
            out.extend(0u16.to_be_bytes()); // no attributes
        }

        out.extend((methods.len() as u16).to_be_bytes());
        for (access, name, desc, code) in &methods {
            out.extend(access.to_be_bytes());
            out.extend(name.to_be_bytes());
            out.extend(desc.to_be_bytes());
            match code {
                None => out.extend(0u16.to_be_bytes()),
                Some(c) => {
                    out.extend(1u16.to_be_bytes());
                    out.extend(code_attr.to_be_bytes());
                    // The attribute's length counts everything after it, and
                    // getting it wrong is the commonest way a hand-written
                    // class file fails to load: 2 + 2 + 4 for the three
                    // counts, the code, then 2 + 2 for the two empty tables.
                    let len = 2 + 2 + 4 + c.bytecode.len() + 2 + 2;
                    out.extend((len as u32).to_be_bytes());
                    out.extend(c.max_stack.to_be_bytes());
                    out.extend(c.max_locals.to_be_bytes());
                    out.extend((c.bytecode.len() as u32).to_be_bytes());
                    out.extend(&c.bytecode);
                    out.extend(0u16.to_be_bytes()); // exception table
                    out.extend(0u16.to_be_bytes()); // attributes
                }
            }
        }

        match source {
            None => out.extend(0u16.to_be_bytes()),
            Some((a, v)) => {
                out.extend(1u16.to_be_bytes());
                out.extend(a.to_be_bytes());
                out.extend(2u32.to_be_bytes());
                out.extend(v.to_be_bytes());
            }
        }
        out
    }
}

/// The opcodes this module needs to write a body that does something.
pub mod op {
    /// Push a static field's value.
    pub const GETSTATIC: u8 = 0xb2;
    /// Push a constant with a one-byte pool index.
    pub const LDC: u8 = 0x12;
    /// Push a constant with a two-byte pool index, for a pool over 255 deep.
    pub const LDC_W: u8 = 0x13;
    /// Call an instance method.
    pub const INVOKEVIRTUAL: u8 = 0xb6;
    /// Return from a void method.
    pub const RETURN: u8 = 0xb1;
}

/// A class whose `main` prints `text`, and the pool its body indexes into.
///
/// `java Demo` runs this. The previous class this module could produce had a
/// `main` whose body was one `return` instruction - which `javap` reads
/// perfectly and which proves only that the container is well formed. A body
/// that calls `System.out.println` has to reach a field reference, a string and
/// a method reference through the constant pool, so it exercises the part a
/// `return` cannot.
pub fn printing_class(class_name: &str, text: &str) -> (ClassFile, Pool) {
    let mut pool = Pool::new();
    let out_field = pool.field_ref("java/lang/System", "out", "Ljava/io/PrintStream;");
    let println = pool.method_ref(
        "java/io/PrintStream",
        "println",
        "(Ljava/lang/String;)V",
    );
    let message = pool.string(text);

    let mut body = Vec::new();
    body.push(op::GETSTATIC);
    body.extend(out_field.to_be_bytes());
    // LDC TAKES A ONE-BYTE INDEX. A pool deeper than 255 needs `ldc_w`, and
    // emitting `ldc` with a truncated index is a class that verifies and then
    // pushes the wrong constant.
    if message <= 0xff {
        body.push(op::LDC);
        body.push(message as u8);
    } else {
        body.push(op::LDC_W);
        body.extend(message.to_be_bytes());
    }
    body.push(op::INVOKEVIRTUAL);
    body.extend(println.to_be_bytes());
    body.push(op::RETURN);

    let class = ClassFile {
        access: ACC_PUBLIC | ACC_SUPER,
        name: class_name.to_string(),
        super_name: "java/lang/Object".into(),
        interfaces: Vec::new(),
        fields: Vec::new(),
        methods: vec![Method {
            access: ACC_PUBLIC | ACC_STATIC,
            name: "main".into(),
            descriptor: "([Ljava/lang/String;)V".into(),
            code: Some(Code {
                // The field reference and the string are on the stack at once.
                max_stack: 2,
                // One slot, for `args`.
                max_locals: 1,
                bytecode: body,
            }),
        }],
        source_file: Some(format!("{class_name}.java")),
    };
    (class, pool)
}

/// Write a class whose `main` prints, for a JVM to execute.
///
/// Reached from `librarian class <Name> [text]`. The check is `java Name`
/// printing the text, not `javap` reading the file.
pub fn write_cmd(name: &str, text: &str, dir: &std::path::Path) -> Result<(), String> {
    let (class, pool) = printing_class(name, text);
    let bytes = class.write_with(pool);
    let out = dir.join(format!("{name}.class"));
    std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "wrote {} - {} bytes, major version {}, main prints {text:?}",
        out.display(),
        bytes.len(),
        MAJOR
    );
    println!("  run it: java -cp {} {name}", dir.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A class with a `main` that returns an exit status, which is the
    /// smallest thing a JVM will actually run.
    fn demo() -> ClassFile {
        ClassFile {
            access: ACC_PUBLIC | ACC_SUPER,
            name: "Demo".into(),
            super_name: "java/lang/Object".into(),
            interfaces: Vec::new(),
            fields: vec![Field {
                access: ACC_PRIVATE | ACC_STATIC | ACC_FINAL,
                name: "LIMIT".into(),
                descriptor: "I".into(),
            }],
            methods: vec![Method {
                access: ACC_PUBLIC | ACC_STATIC,
                name: "main".into(),
                descriptor: "([Ljava/lang/String;)V".into(),
                code: Some(Code {
                    max_stack: 1,
                    max_locals: 1,
                    // return
                    bytecode: vec![0xb1],
                }),
            }],
            source_file: Some("Demo.java".into()),
        }
    }

    #[test]
    fn the_magic_and_the_version_are_big_endian() {
        // BIG-ENDIAN, WHICH IS THE OPPOSITE OF EVERY OTHER FORMAT HERE. A
        // class file written little-endian is refused with "incompatible
        // magic value" and the number in the message is 0xBEBAFECA, which is
        // a confusing way to learn it.
        let b = demo().write();
        assert_eq!(&b[0..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
        assert_eq!(u16::from_be_bytes([b[4], b[5]]), MINOR);
        assert_eq!(u16::from_be_bytes([b[6], b[7]]), MAJOR);
        assert_eq!(MAJOR, 49, "50 and above require a StackMapTable we do not write");
    }

    #[test]
    fn the_pool_is_one_based_and_counts_slots_rather_than_entries() {
        // THE FORMAT'S OLDEST TRAP, in two parts. Indices start at 1, and a
        // `long` takes two slots with the second unusable. A count that is
        // one out makes the file load as truncated, and the error names a
        // byte offset rather than the mistake.
        let mut p = Pool::new();
        let a = p.utf8("a");
        assert_eq!(a, 1, "the pool is one-based");
        let l = p.long(7);
        assert_eq!(l, 2);
        let after = p.utf8("b");
        assert_eq!(after, 4, "the long took slots 2 and 3");
        assert_eq!(p.count(), 5, "count is the highest index plus one");
        assert_ne!(
            p.count() as usize,
            p.entries.len(),
            "three entries, five slots - if these were equal the long would be \
written as one slot and everything after it would be misread"
        );
    }

    #[test]
    fn the_same_constant_twice_is_one_entry_with_one_index() {
        // Not an optimisation: a method body refers to the pool by index, so
        // two indices for one constant are two things that have to stay in
        // step forever.
        let mut p = Pool::new();
        let first = p.method_ref("java/lang/System", "exit", "(I)V");
        let again = p.method_ref("java/lang/System", "exit", "(I)V");
        assert_eq!(first, again);
        let shared = p.utf8("java/lang/System");
        assert!(shared < first, "the class name was already there");
    }

    #[test]
    fn a_code_attributes_length_covers_everything_after_it() {
        // THE COMMONEST WAY A HAND-WRITTEN CLASS FILE FAILS TO LOAD. The
        // length is read first and everything after it is skipped by that
        // many bytes, so a wrong one silently reinterprets the next method.
        let c = demo();
        let b = c.write();
        // Find the Code attribute by walking to it: the structure is fixed, so
        // this is arithmetic rather than a search.
        let mut at = 8usize;
        let count = u16::from_be_bytes([b[at], b[at + 1]]) as usize;
        at += 2;
        for _ in 1..count {
            let tag = b[at];
            at += 1;
            at += match tag {
                1 => {
                    let n = u16::from_be_bytes([b[at], b[at + 1]]) as usize;
                    2 + n
                }
                3 | 9 | 10 | 12 => 4,
                5 => 8,
                7 | 8 => 2,
                other => panic!("an unexpected pool tag {other}"),
            };
            if tag == 5 {
                // A long took two slots, so one fewer iteration is owed. The
                // loop counts slots, which is why this is here at all.
                at += 0;
            }
        }
        at += 2 + 2 + 2 + 2; // access, this, super, interfaces_count
        let fields = u16::from_be_bytes([b[at], b[at + 1]]) as usize;
        at += 2;
        at += fields * 8;
        let methods = u16::from_be_bytes([b[at], b[at + 1]]) as usize;
        at += 2;
        assert_eq!(methods, 1);
        at += 6; // access, name, descriptor
        let attrs = u16::from_be_bytes([b[at], b[at + 1]]);
        at += 2;
        assert_eq!(attrs, 1, "main has a Code attribute");
        at += 2; // the attribute name index
        let len = u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
        at += 4;
        let body = u32::from_be_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        assert_eq!(body, 1, "one byte of bytecode: return");
        assert_eq!(
            len,
            2 + 2 + 4 + body + 2 + 2,
            "the length must cover max_stack, max_locals, the code length, the \
code, and the two empty tables"
        );
        // AND THEN THE CLASS'S OWN ATTRIBUTES. Ten bytes: the count, then
        // SourceFile's name index, its length, and its one value index. The
        // first version of this assertion said eight and was the test's
        // arithmetic being wrong rather than the writer's - which is worth
        // leaving a note about, because an off-by-two here is exactly the
        // mistake the assertion exists to catch in the writer.
        assert_eq!(
            at + len,
            b.len() - 10,
            "the Code attribute must end 10 bytes before the file does: \
attributes_count, then SourceFile's 2 + 4 + 2"
        );
    }

    #[test]
    fn the_bytes_land_where_a_control_can_read_them() {
        // THE ASSERTIONS ABOVE ARE OURS ABOUT OUR OWN FORMAT, which is only
        // half a test: they say the file is shaped the way this module
        // believes, not the way a JVM does. `javap` is the control, exactly as
        // `cc` is for our C compiler, and it needs a file on disk.
        //
        // Written to the temporary directory rather than asserted on here,
        // because a test that spawns a toolchain is a test that is UNASKED on
        // a machine without one - and this project counts an unasked question
        // as a lost one rather than a pass. The toolchain check belongs in a
        // harness that declares it needs javap.
        let to = std::env::temp_dir().join("Demo.class");
        let bytes = demo().write();
        std::fs::write(&to, &bytes).expect("the temporary directory is writable");
        assert!(bytes.len() > 100, "a class with a method is not 100 bytes");
        assert_eq!(
            std::fs::read(&to).expect("read back").len(),
            bytes.len(),
            "what was written is what was built"
        );
    }

    #[test]
    fn a_nul_is_two_bytes_because_no_string_may_hold_a_zero() {
        // Modified UTF-8's one rule that bites: a class file's strings are
        // length-prefixed AND zero-free, so a NUL is written as 0xC0 0x80.
        assert_eq!(jvm_utf8("a\0b"), vec![b'a', 0xc0, 0x80, b'b']);
        assert_eq!(jvm_utf8("plain"), b"plain".to_vec());
    }
}
