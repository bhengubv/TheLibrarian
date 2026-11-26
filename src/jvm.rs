//! JVM bytecode, encoded from the stack form.
//!
//! [`crate::emitter::VmBytecode`]'s implementation for Java and Kotlin, and
//! the first thing in this tree that PRODUCES instructions for a virtual
//! machine other than the CLR.
//!
//! ## What was here before, and why it did not count
//!
//! [`crate::classfile`] has written a class a JVM runs for some time, and its
//! `main` prints. But that body is seventeen bytes typed into
//! `printing_class` by hand: a `getstatic`, an `ldc` of a finished string and
//! an `invokevirtual`. A container holding instructions somebody wrote out is
//! not an emitter, and the difference shows the moment the program has to
//! COMPUTE something - the gate's program adds `3 + 4`, and there is no way
//! to type that answer into a constant pool.
//!
//! So this reads a [`StackProgram`] and produces the bytecode for it. The
//! container is unchanged; what is new is that the bytes in the `Code`
//! attribute were derived rather than dictated.
//!
//! ## Java and Kotlin are one encoder, and that is a fact rather than a
//! shortcut
//!
//! `kotlinc` stops at the same `.class` files `javac` produces and the JVM
//! cannot tell which language wrote them - [`crate::packager`] says so in its
//! register and leans on it for Kotlin's published surface. Everything that
//! differs between the two languages is in front of this layer. So the gate's
//! Kotlin row runs this encoder under a different class name, and a reader
//! who thinks that is cheating should be told that it is what the real
//! toolchain does.
//!
//! ## The one instruction that is not a translation
//!
//! `PrintLine` pops a string. The JVM's `println` is an instance method on
//! `System.out`, so the receiver has to be UNDER its argument - and in a
//! stack form the string is already on top with nothing beneath it. Hence
//! `getstatic` then `swap`: push the stream, exchange the two, call. A
//! register machine would not need it and a stack machine with a `print`
//! instruction would not either; the JVM has neither.

use crate::classfile::{
    ClassFile, Code, Method, Pool, ACC_PUBLIC, ACC_STATIC, ACC_SUPER,
};
use crate::lowering::{Op, StackProgram};

/// The opcodes this encoder emits.
///
/// From the Java Virtual Machine Specification's own table. Each one is here
/// because an [`Op`] needs it, and the list is short for the same reason the
/// stack form is.
pub mod op {
    /// Push the integer 0. The constants 0 to 5 have an opcode each.
    pub const ICONST_0: u8 = 0x03;
    /// Push a sign-extended byte.
    pub const BIPUSH: u8 = 0x10;
    /// Push a sign-extended short.
    pub const SIPUSH: u8 = 0x11;
    /// Push a constant pool entry, one-byte index.
    pub const LDC: u8 = 0x12;
    /// Push a constant pool entry, two-byte index, for a pool over 255 deep.
    pub const LDC_W: u8 = 0x13;
    /// Exchange the top two values. Both must be category 1 - not a long and
    /// not a double, which occupy two slots and have no `swap`.
    pub const SWAP: u8 = 0x5f;
    /// Pop two ints, push their sum.
    pub const IADD: u8 = 0x60;
    /// `isub`. The JVM subtracts the TOP of the stack from the one beneath
    /// it, which is the order the stack form pushes its operands in.
    pub const ISUB: u8 = 0x64;
    /// `imul`.
    pub const IMUL: u8 = 0x68;
    /// `idiv`, which truncates toward zero and throws on a zero divisor.
    pub const IDIV: u8 = 0x6c;
    /// `irem`.
    pub const IREM: u8 = 0x70;
    /// Return from a void method.
    pub const RETURN: u8 = 0xb1;
    /// Push a static field's value.
    pub const GETSTATIC: u8 = 0xb2;
    /// Call an instance method; the receiver is under the arguments.
    pub const INVOKEVIRTUAL: u8 = 0xb6;
    /// Call a static method.
    pub const INVOKESTATIC: u8 = 0xb8;
    /// Duplicate the top value. Needed because `new` leaves one reference and
    /// both the constructor call and the store want it.
    pub const DUP: u8 = 0x59;
    /// Load an int from a local slot.
    pub const ILOAD: u8 = 0x15;
    /// Store an int into a local slot.
    pub const ISTORE: u8 = 0x36;
    /// Load a reference from a local slot.
    pub const ALOAD: u8 = 0x19;
    /// Store a reference into a local slot.
    pub const ASTORE: u8 = 0x3a;
    /// Call a constructor or other non-virtual instance method.
    pub const INVOKESPECIAL: u8 = 0xb7;
    /// Create an uninitialised object of a class.
    pub const NEW: u8 = 0xbb;
}

/// Push a constant pool index, choosing the width the index needs.
///
/// `ldc` carries ONE byte. A pool deeper than 255 needs `ldc_w`, and emitting
/// `ldc` with a truncated index is a class that verifies and then pushes the
/// wrong constant - which is a wrong answer with no error anywhere.
fn push_constant(body: &mut Vec<u8>, index: u16) {
    if index <= 0xff {
        body.push(op::LDC);
        body.push(index as u8);
    } else {
        body.push(op::LDC_W);
        body.extend(index.to_be_bytes());
    }
}

/// Push an integer, in the narrowest form that holds it.
///
/// Not an optimisation. `iconst_<n>` and `bipush` exist because the common
/// cases are small, and a `ldc` of an Integer entry for the number 3 would
/// put a constant in the pool for something the instruction set can say in
/// one byte.
fn push_int(body: &mut Vec<u8>, pool: &mut Pool, v: i32) {
    match v {
        0..=5 => body.push(op::ICONST_0 + v as u8),
        -128..=127 => {
            body.push(op::BIPUSH);
            body.push(v as i8 as u8);
        }
        -32768..=32767 => {
            body.push(op::SIPUSH);
            body.extend((v as i16).to_be_bytes());
        }
        _ => {
            let i = pool.integer(v);
            push_constant(body, i);
        }
    }
}

/// Encode a stack-form program as a class whose `main` runs it.
///
/// The pool comes back with it because a body refers to the pool by index, so
/// the indices have to be settled before the bytes exist -
/// [`ClassFile::write_with`] exists for exactly this.
pub fn encode(program: &StackProgram) -> Result<(ClassFile, Pool), String> {
    // THE DEPTH FIRST, because a program that cannot balance is one this
    // encoder would write a `max_stack` for and the verifier would refuse.
    let depth = program.depth()?;

    let mut pool = Pool::new();
    let mut body: Vec<u8> = Vec::new();

    // THE FRAME, DECIDED BEFORE ANY OF IT IS WRITTEN, because `max_locals`
    // goes in the container and the prologue comes first.
    //
    // Slot 0 is `args`. Slot 1 is the Scanner, when the program reads at all.
    // Named locals get a slot each after that, in the order they are first
    // stored - the JVM numbers locals and the stack form names them, so this
    // is where the two meet.
    let reads = program.ops.iter().any(|o| matches!(o, Op::ReadInt));
    let mut slots: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new();
    let mut next_slot: u8 = if reads { 2 } else { 1 };
    for o in &program.ops {
        if let Op::Store(name) | Op::Load(name) = o {
            if !slots.contains_key(name) {
                let s = next_slot;
                next_slot = next_slot
                    .checked_add(1)
                    .ok_or("more than 255 locals, which this encoder cannot number")?;
                slots.insert(name.clone(), s);
            }
        }
    }

    // ONE SCANNER, CREATED ONCE, AND THAT IS NOT A TIDINESS CHOICE. A Scanner
    // BUFFERS what it reads from the stream. Two of them on `System.in` means
    // the first swallows everything available and the second finds nothing -
    // so a calculator reading two numbers would read one and then throw. The
    // bug would look like bad input rather than bad code.
    if reads {
        let scanner = pool.class("java/util/Scanner");
        let stream = pool.field_ref("java/lang/System", "in", "Ljava/io/InputStream;");
        let init = pool.method_ref(
            "java/util/Scanner",
            "<init>",
            "(Ljava/io/InputStream;)V",
        );
        body.push(op::NEW);
        body.extend(scanner.to_be_bytes());
        body.push(op::DUP);
        body.push(op::GETSTATIC);
        body.extend(stream.to_be_bytes());
        body.push(op::INVOKESPECIAL);
        body.extend(init.to_be_bytes());
        body.push(op::ASTORE);
        body.push(1);
    }

    for o in &program.ops {
        match o {
            Op::Int(v) => push_int(&mut body, &mut pool, *v),
            Op::Str(s) => {
                let i = pool.string(s);
                push_constant(&mut body, i);
            }
            Op::AddInt => body.push(op::IADD),
            Op::SubInt => body.push(op::ISUB),
            Op::MulInt => body.push(op::IMUL),
            Op::DivInt => body.push(op::IDIV),
            Op::RemInt => body.push(op::IREM),
            Op::IntToStr => {
                let m = pool.method_ref(
                    "java/lang/String",
                    "valueOf",
                    "(I)Ljava/lang/String;",
                );
                body.push(op::INVOKESTATIC);
                body.extend(m.to_be_bytes());
            }
            Op::Concat => {
                // `a.concat(b)` is a followed by b, and the JVM wants the
                // receiver under the argument - which is the order the two
                // strings are already in.
                let m = pool.method_ref(
                    "java/lang/String",
                    "concat",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                );
                body.push(op::INVOKEVIRTUAL);
                body.extend(m.to_be_bytes());
            }
            Op::PrintLine => {
                // See the module note: the receiver has to go under the
                // argument, and the argument is already on top.
                let f = pool.field_ref(
                    "java/lang/System",
                    "out",
                    "Ljava/io/PrintStream;",
                );
                let m = pool.method_ref(
                    "java/io/PrintStream",
                    "println",
                    "(Ljava/lang/String;)V",
                );
                body.push(op::GETSTATIC);
                body.extend(f.to_be_bytes());
                body.push(op::SWAP);
                body.push(op::INVOKEVIRTUAL);
                body.extend(m.to_be_bytes());
            }
            // `new java.util.Scanner(System.in).nextInt()` is what a Java
            // programmer writes, and the object it needs was made once above.
            Op::ReadInt => {
                let next = pool.method_ref("java/util/Scanner", "nextInt", "()I");
                body.push(op::ALOAD);
                body.push(1);
                body.push(op::INVOKEVIRTUAL);
                body.extend(next.to_be_bytes());
            }
            // INTEGERS ONLY, and the verifier is what enforces it: `istore`
            // on a reference is a class the JVM refuses to load, loudly,
            // rather than one that runs and computes something else. Nothing
            // here stores a string, and if a front end starts to, that
            // refusal is where it will be told.
            Op::Store(name) => {
                let slot = *slots.get(name).expect("every name was given a slot");
                body.push(op::ISTORE);
                body.push(slot);
            }
            Op::Load(name) => {
                let slot = *slots.get(name).expect("every name was given a slot");
                body.push(op::ILOAD);
                body.push(slot);
            }
            Op::Return => body.push(op::RETURN),
        }
    }

    // A METHOD THAT RUNS OFF ITS END IS A VERIFIER ERROR, not a method that
    // returns. The stack form may legitimately not say `Return` - nothing in
    // the shape requires it - so the encoder owes the container one.
    if !matches!(program.ops.last(), Some(Op::Return)) {
        body.push(op::RETURN);
    }

    let class = ClassFile {
        access: ACC_PUBLIC | ACC_SUPER,
        name: program.name.clone(),
        super_name: "java/lang/Object".into(),
        interfaces: Vec::new(),
        fields: Vec::new(),
        methods: vec![Method {
            access: ACC_PUBLIC | ACC_STATIC,
            name: "main".into(),
            descriptor: "([Ljava/lang/String;)V".into(),
            code: Some(Code {
                // ONE DEEPER THAN THE FORM. `PrintLine` puts the stream on
                // top of the string it is about to print, so the encoding
                // holds one more value than the program does.
                // ONE DEEPER THAN THE FORM for `PrintLine`, and at least
                // three when the program reads: `new` leaves a reference,
                // `dup` a second, and `getstatic` the stream on top of both.
                max_stack: std::cmp::max(depth + 1, if reads { 3 } else { 0 }) as u16,
                // `args`, the Scanner if the program reads, and one per
                // named local. Too small is a verifier error rather than a
                // wrong answer, which is the kind of mistake to prefer.
                max_locals: next_slot as u16,
                bytecode: body,
            }),
        }],
        source_file: Some(format!("{}.java", program.name)),
    };
    Ok((class, pool))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes_of(p: &StackProgram) -> Vec<u8> {
        let (class, pool) = encode(p).expect("the demo encodes");
        let _ = &class;
        let (class, pool) = (class, pool);
        class.write_with(pool)
    }

    /// THE ANSWER IS COMPUTED, AND THIS IS THE ASSERTION THAT SAYS SO.
    ///
    /// `iadd` has to be in the body. Without it the class could still print
    /// `librarian 7` - by holding the finished string in its constant pool,
    /// which is exactly what `classfile::printing_class` does and exactly why
    /// that was never an emitter.
    #[test]
    fn the_addition_is_in_the_bytecode_and_the_answer_is_not_in_the_pool() {
        let p = StackProgram::demo("Demo");
        let (class, pool) = encode(&p).expect("encodes");
        let code = class.methods[0].code.as_ref().expect("main has a body");
        assert!(
            code.bytecode.contains(&op::IADD),
            "no addition: {:?}",
            code.bytecode
        );
        let image = class.write_with(pool);
        let needle = b"librarian 7";
        assert!(
            !image.windows(needle.len()).any(|w| w == needle),
            "the finished answer is in the file, so the row could pass \
without the emitter computing anything"
        );
        // And the halves that ARE constants are there, which is what makes
        // the absence above meaningful rather than a misspelling.
        let half = b"librarian ";
        assert!(image.windows(half.len()).any(|w| w == half));
    }

    /// The small integers cost one byte each and put nothing in the pool.
    #[test]
    fn an_integer_is_pushed_in_the_narrowest_form_that_holds_it() {
        let mut body = Vec::new();
        let mut pool = Pool::new();
        push_int(&mut body, &mut pool, 3);
        assert_eq!(body, vec![op::ICONST_0 + 3]);
        body.clear();
        push_int(&mut body, &mut pool, 100);
        assert_eq!(body, vec![op::BIPUSH, 100]);
        body.clear();
        push_int(&mut body, &mut pool, -200);
        assert_eq!(body, vec![op::SIPUSH, 0xff, 0x38]);
        assert_eq!(pool.count(), 1, "none of those needed a pool entry");
        body.clear();
        push_int(&mut body, &mut pool, 70_000);
        assert_eq!(body[0], op::LDC, "too wide for an immediate");
        assert!(pool.count() > 1, "that one is a constant");
    }

    /// `max_stack` has to cover the extra value `PrintLine` puts on top.
    ///
    /// Too small is a `VerifyError` at class load, which names a method and
    /// an offset and not the reason.
    #[test]
    fn the_declared_stack_covers_the_receiver_print_pushes() {
        let p = StackProgram::demo("Demo");
        let (class, _) = encode(&p).expect("encodes");
        let code = class.methods[0].code.as_ref().expect("a body");
        assert_eq!(p.depth().expect("balanced"), 3);
        assert_eq!(code.max_stack, 4, "three operands and the stream");
    }

    /// A program with no `Return` still gets one, because a method that runs
    /// off its end does not verify.
    #[test]
    fn a_body_that_does_not_say_return_is_given_one() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![Op::Str("x".into()), Op::PrintLine],
        };
        let (class, _) = encode(&p).expect("encodes");
        let code = class.methods[0].code.as_ref().expect("a body");
        assert_eq!(*code.bytecode.last().expect("bytes"), op::RETURN);
    }

    /// An unbalanced program is refused here rather than written and refused
    /// by the verifier, where the message names an offset instead of a cause.
    #[test]
    fn an_unbalanced_program_does_not_reach_the_container() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![Op::AddInt],
        };
        let e = encode(&p).expect_err("pops an empty stack");
        assert!(e.contains("pops an empty stack"), "{e}");
    }

    #[test]
    fn the_class_is_a_class_file() {
        let b = bytes_of(&StackProgram::demo("Demo"));
        assert_eq!(&b[0..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
    }
}
