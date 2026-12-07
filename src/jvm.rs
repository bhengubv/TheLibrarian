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
    ClassFile, Code, Frame, Method, Pool, VType, ACC_PUBLIC, ACC_STATIC, ACC_SUPER,
};
use crate::lowering::{Kind, Op, StackFunc, StackProgram};

/// The class every method of this unit belongs to.
///
/// THE ENTRY POINT'S NAME IS THE CLASS'S, which is this encoder's own
/// convention and the JVM's requirement that a public class match its file:
/// `StackProgram::name` is the class and `main` is the method inside it, so a
/// call to a function of this unit is a method ref on that class.
fn class_of(parts: &[StackFunc]) -> String {
    parts[0].name.clone()
}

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
    /// Return an int. A METHOD'S RETURN INSTRUCTION IS CHOSEN BY ITS
    /// DESCRIPTOR and the verifier checks the two agree, which is why the
    /// stack form's `ReturnValue` cannot be one opcode: a method declaring
    /// `()I` that ended in `areturn` is a class refused at load.
    pub const IRETURN: u8 = 0xac;
    /// Return a double.
    pub const DRETURN: u8 = 0xaf;
    /// Return a reference.
    pub const ARETURN: u8 = 0xb0;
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
    /// `newarray <atype>`, one byte of operand saying which primitive.
    ///
    /// AND NOT `anewarray`, WHICH IS FOR REFERENCES and takes a two-byte
    /// class index instead. An `int[]` is a primitive array; writing
    /// `anewarray` with the same operand would read the type byte as half a
    /// constant pool index.
    pub const NEWARRAY: u8 = 0xbc;
    /// The `atype` operand of [`NEWARRAY`] for `int`.
    ///
    /// TEN, FROM THE CLASS FILE FORMAT'S OWN TABLE: boolean 4, char 5, float
    /// 6, double 7, byte 8, short 9, int 10, long 11. The verifier checks the
    /// array type against the `iastore` that follows, so a wrong number here
    /// is a class refused at load rather than a program with wrong numbers.
    pub const T_INT: u8 = 10;
    /// Pop an index and an `int[]`; push the element.
    pub const IALOAD: u8 = 0x2e;
    /// Pop a value, an index and an `int[]`; store.
    pub const IASTORE: u8 = 0x4f;
    /// Load a reference from a local slot.
    pub const ALOAD: u8 = 0x19;
    /// Store a reference into a local slot.
    pub const ASTORE: u8 = 0x3a;
    /// Call a constructor or other non-virtual instance method.
    pub const INVOKESPECIAL: u8 = 0xb7;
    /// Create an uninitialised object of a class.
    pub const NEW: u8 = 0xbb;
    /// Branch if the int on top of the stack is zero. A signed two-byte
    /// offset from the opcode's OWN address, which is the part that is easy
    /// to get wrong by two.
    pub const IFEQ: u8 = 0x99;
    /// `ifeq` INVERTED, which is what a wide conditional branch is made of.
    ///
    /// G-20: the JVM has `goto_w` and NO wide conditional form - there is no
    /// `ifeq_w` in the instruction set and there never was. javac's answer,
    /// and now this one, is to invert the test and jump over a `goto_w`:
    /// `ifne +8; goto_w far` does what `ifeq far` would if it existed, and the
    /// `+8` is a constant because the two instructions are 3 and 5 bytes.
    pub const IFNE: u8 = 0x9a;
    /// `if_icmpeq` inverted. See [`IFNE`].
    pub const IF_ICMPNE: u8 = 0xa0;
    /// `if_icmplt` inverted. See [`IFNE`] - and the inverse of "less than" is
    /// "greater than or equal", not "greater than".
    pub const IF_ICMPGE: u8 = 0xa2;
    /// Branch unconditionally with a signed FOUR-byte offset.
    ///
    /// In the instruction set since 1.0 and understood by both verifiers, so
    /// there is nothing to gate on a class version here.
    pub const GOTO_W: u8 = 0xc8;
    /// Branch unconditionally, same operand shape as [`IFEQ`].
    pub const GOTO: u8 = 0xa7;
    /// Branch if the two ints on top of the stack are equal.
    pub const IF_ICMPEQ: u8 = 0x9f;
    /// Branch if the one UNDER the top is less than the top. The JVM's
    /// comparing branches read their operands in the order they were pushed,
    /// so this is `left < right` for a form that pushes the left operand
    /// first - and `if_icmpgt` with the operands the other way round is the
    /// same test, which is why getting this wrong produces a program that
    /// works on equal values and nowhere else.
    pub const IF_ICMPLT: u8 = 0xa1;
    /// `iand`. The bitwise one; `&&` is a branch and has no opcode.
    pub const IAND: u8 = 0x7e;
    /// `ior`.
    pub const IOR: u8 = 0x80;
    /// `ishl`. THE COUNT IS MASKED TO FIVE BITS by the machine, which is the
    /// JVM's own rule and not this encoder's: shifting an int by 32 is a
    /// shift by zero there.
    pub const ISHL: u8 = 0x78;
    /// Push the integer 1. `ICONST_0 + 1`, and spelled out because the
    /// comparison below reads better with both names.
    pub const ICONST_1: u8 = 0x04;
    /// `ldc2_w`, THE ONLY WAY TO PUSH A DOUBLE FROM THE POOL. There is no
    /// one-byte `ldc2`: an eight-byte constant always takes a two-byte index,
    /// because `ldc` pushes ONE word and this pushes two and the verifier
    /// tracks the difference.
    pub const LDC2_W: u8 = 0x14;
    pub const DADD: u8 = 0x63;
    pub const DSUB: u8 = 0x67;
    pub const DMUL: u8 = 0x6b;
    pub const DDIV: u8 = 0x6f;
    /// `d2i`, WHICH TRUNCATES TOWARD ZERO. JVMS says so in as many words, and
    /// it is the behaviour every one of these languages' own cast has; a
    /// rounding conversion would print 4 for `(int) 3.5`.
    pub const D2I: u8 = 0x8e;
    pub const I2D: u8 = 0x87;
    /// Discard the top value. One slot, so not a double.
    pub const POP: u8 = 0x57;
    /// Duplicate the top value and insert the copy one value down:
    /// `[a, b]` becomes `[b, a, b]`.
    ///
    /// WHAT A `throw` OF A COMPUTED MESSAGE NEEDS. `new` leaves the
    /// uninitialised reference ON TOP of the message that is already there,
    /// and `invokespecial <init>` wants the reference UNDER its argument -
    /// which is the same reordering problem `PrintLine` has and the same
    /// family of instructions solves it.
    pub const DUP_X1: u8 = 0x5a;
    /// Throw the reference on top of the stack. Nothing after it runs.
    pub const ATHROW: u8 = 0xbf;
    pub const DLOAD: u8 = 0x18;
    pub const DSTORE: u8 = 0x39;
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
    // THE UNIT'S OWN CHECK FIRST, because a call naming a function this unit
    // does not define would otherwise become an `invokestatic` on a method
    // ref the pool has no class for.
    program.check()?;
    // ONE CONSTANT POOL FOR THE WHOLE CLASS, which is what a class file has:
    // two methods calling `String.valueOf` intern one method ref between
    // them, because `Pool::add` returns an existing index for an equal entry.
    let mut pool = Pool::new();
    let parts = program.parts();
    let mut methods = Vec::new();
    for (i, f) in parts.iter().enumerate() {
        methods.push(method(program, f, i == 0, &mut pool)?);
    }
    let class = ClassFile {
        access: ACC_PUBLIC | ACC_SUPER,
        name: program.name.clone(),
        super_name: "java/lang/Object".into(),
        interfaces: Vec::new(),
        fields: Vec::new(),
        methods,
        source_file: Some(format!("{}.java", program.name)),
    };
    Ok((class, pool))
}

/// The name of the slot an indexed store parks its value in.
///
/// A NAME NO PROGRAM CAN WRITE, so it cannot collide with a local: the seven
/// front ends all read identifiers, and none of them reads `$`. The slot is
/// allocated above every named local rather than reused from one, because a
/// local's slot carries a verifier type and borrowing it would change that
/// type under the frame.
pub const TEMP: &str = "$index";

/// What a kind is called in a descriptor.
fn descriptor_of(k: Kind) -> &'static str {
    match k {
        Kind::Int => "I",
        Kind::Str => "Ljava/lang/String;",
        Kind::Float => "D",
        // THE DESCRIPTOR OF AN ARRAY IS `[` AND ITS ELEMENT'S, and `I` is the
        // element here. No front end writes a function that takes or returns
        // one yet - the form has no way to say it - so this appears only
        // where a descriptor is built for completeness.
        Kind::IntArray => "[I",
    }
}

/// A function's descriptor, which is what the verifier checks its `return`
/// instruction against.
fn signature(f: &StackFunc) -> String {
    let mut d = String::from("(");
    for (_, k) in &f.params {
        d.push_str(descriptor_of(*k));
    }
    d.push(')');
    match f.returns {
        Some(k) => d.push_str(descriptor_of(k)),
        None => d.push('V'),
    }
    d
}

/// What the verifier calls a value of this kind.
fn vtype_of(k: Kind) -> VType {
    match k {
        Kind::Int => VType::Int,
        Kind::Float => VType::Double,
        Kind::Str => VType::Object("java/lang/String".to_string()),
        // AN ARRAY IS AN `Object` TO THE VERIFIER AND ITS CLASS NAME IS THE
        // DESCRIPTOR, not a bare name: a class entry for an array type holds
        // `[I` and not `I[]` or `java/lang/Object`. The verifier matches the
        // frame against the instruction, so `[I` is what `iaload` wants to
        // find and anything else fails the load rather than the run.
        Kind::IntArray => VType::Object("[I".to_string()),
    }
}

/// One method of the class.
///
/// `entry` says whether this is `main`, and it decides three things, all of
/// them about the method's CONTRACT rather than its body: the descriptor the
/// runtime looks for, slot 0 holding `args` rather than the first parameter,
/// and the `return` the encoder owes a method that runs off its end.
fn method(
    program: &StackProgram,
    f: &StackFunc,
    entry: bool,
    pool: &mut Pool,
) -> Result<Method, String> {
    // THE DEPTH FIRST, because a program that cannot balance is one this
    // encoder would write a `max_stack` for and the verifier would refuse.
    let depth = program.depth_of(f)?;

    let parts = program.parts();
    let mut body: Vec<u8> = Vec::new();

    // THE FRAME, DECIDED BEFORE ANY OF IT IS WRITTEN, because `max_locals`
    // goes in the container and the prologue comes first.
    //
    // Slot 0 is `args`. Slot 1 is the Scanner, when the program reads at all.
    // Named locals get a slot each after that, in the order they are first
    // stored - the JVM numbers locals and the stack form names them, so this
    // is where the two meet.
    // WHETHER THIS FUNCTION READS, and not whether the unit does.
    let reads = program
        .every_of(f)
        .iter()
        .any(|o| matches!(o, Op::ReadInt | Op::ReadStr));
    // ONE SCANNER PER CLASS AND IT LIVES IN `main`'S FRAME, so a second
    // method that reads is refused BY NAME rather than given one of its own.
    // A Scanner BUFFERS: two of them on `System.in` means the first swallows
    // everything available and the second finds nothing, so the program would
    // read one number and then throw - and the bug would look like bad input
    // rather than bad code. What it would take is a static FIELD holding the
    // Scanner and a `<clinit>` to fill it, which is a class member this
    // encoder does not write.
    if reads && !entry {
        return Err(format!(
            "`{}` reads from standard input, and the one Scanner this encoder makes lives in `main`'s frame. A second Scanner on `System.in` would find nothing, because the first buffers what it reads - so this is refused rather than written as a method that reads an empty stream",
            f.name
        ));
    }
    // WHAT EACH LOCAL HOLDS, WORKED OUT BY THE FORM. `istore` on a reference
    // is a class the verifier refuses to load, and `Store` carries a name
    // rather than a type - so the form walks the program with an abstract
    // stack and says which locals are numbers and which are strings. This is
    // the one encoder of the four that cannot do without the answer.
    let mut slots: std::collections::BTreeMap<String, (u8, Kind)> =
        std::collections::BTreeMap::new();
    // SLOT 0 IS `args` IN `main` AND THE FIRST PARAMETER IN A FUNCTION, which
    // is the JVM's own numbering for a static method: the arguments occupy
    // the lowest slots, in order, before any local of the body.
    // `locals_of` puts the parameters first for exactly that reason.
    let mut next_slot: u8 = if !entry {
        0
    } else if reads {
        2
    } else {
        1
    };
    for (name, kind) in program.locals_of(f)? {
        let s = next_slot;
        // TWO SLOTS FOR A DOUBLE, AND THE NEXT LOCAL STARTS AFTER BOTH. The
        // JVM's rule, and the one mistake here that is silent: a second local
        // numbered one past a double's slot would share the double's high
        // half, so storing to one would change the other and the verifier
        // would allow it - two names, one half of one value.
        next_slot = next_slot
            .checked_add(kind.slots())
            .ok_or("more than 255 local slots, which this encoder cannot number")?;
        slots.insert(name, (s, kind));
    }

    // ONE SLOT FOR THE INDEXED STORE, AND ONLY WHERE THERE IS ONE. See the
    // `Op::SetIndexOf` arm: `iastore` wants the array and the index under the
    // value, and the value is what the form has already pushed - so it is
    // parked here. Allocated after every named local so that nothing of the
    // program shares it, and not allocated at all in a body that never stores
    // through an index, because an unused slot is a `max_locals` the verifier
    // has to be told about for nothing.
    if program
        .every_of(f)
        .iter()
        .any(|o| matches!(o, Op::SetIndexOf { .. }))
    {
        let s = next_slot;
        next_slot = next_slot
            .checked_add(1)
            .ok_or("no slot left for the indexed store's temporary")?;
        slots.insert(TEMP.to_string(), (s, Kind::Int));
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

    // G-20: NARROW FIRST, AND WIDE IF THAT WAS NOT FAR ENOUGH.
    //
    // A branch's offset is signed and two bytes, so an arm longer than 32 KiB
    // does not reach - and this used to be where the method was refused by
    // name. The wide form reaches, and costs five bytes a branch, so it is
    // not what a short method should pay: the narrow pass is tried, and the
    // method is written AGAIN in the wide form only when a real offset did
    // not fit.
    //
    // THE PROLOGUE IS NOT RE-EMITTED. `resume` is where the ops start, so the
    // Scanner setup above - which has no branches in it - stays as it is, and
    // the pool keeps every entry the first pass interned because `Pool::add`
    // already returns an existing index for an equal entry.
    // The state the prologue leaves: `args` in slot 0, the Scanner in slot 1
    // where the program reads, and every named local still holding nothing.
    // A frame that claimed a type for one of those would be refused at load.
    let start = |n: u8| {
        let mut locals = if entry {
            vec![VType::Object("[Ljava/lang/String;".to_string())]
        } else {
            f.params.iter().map(|(_, k)| vtype_of(*k)).collect()
        };
        if reads {
            locals.push(VType::Object("java/util/Scanner".to_string()));
        }
        while locals.len() < n as usize {
            locals.push(VType::Top);
        }
        St {
            stack: Vec::new(),
            locals,
            most: 0,
            frames: Vec::new(),
            lines: Vec::new(),
            handlers: Vec::new(),
        }
    };
    let resume = body.len();
    let mut st = start(next_slot);
    match emit(&f.ops, &mut body, pool, &slots, false, &mut st, &parts, f) {
        Ok(()) => {}
        Err(e) if e.starts_with(TOO_FAR) => {
            // THE FRAMES GO WITH THE BYTES. The wide pass moves every offset
            // after the first long branch, so a frame from the narrow pass
            // would name an address that is now the middle of an
            // instruction - and the verifier reports that as a bad offset
            // rather than as a stale table.
            body.truncate(resume);
            st = start(next_slot);
            emit(&f.ops, &mut body, pool, &slots, true, &mut st, &parts, f)?;
        }
        Err(e) => return Err(e),
    }
    // Offset order, and one frame per offset: a loop's backwards target is
    // recorded after the body that jumps to it, and two frames describing one
    // instruction is a table the verifier refuses.
    // AFTER THE LAST OPERATION TOO, so a program ending with something on
    // the stack is measured at its deepest rather than one operation short.
    st.note();
    let st_most = st.most;
    let mut frames = st.frames;
    frames.sort_by_key(|(at, _)| *at);
    frames.dedup_by_key(|(at, _)| *at);
    frames.retain(|(at, _)| (*at as usize) < body.len());

    // AND THE SAME TREATMENT FOR THE LINES, for one of the same reasons and
    // one of its own. Offset order is the attribute's own rule. One entry per
    // offset is not - the attribute permits several, and javac writes several
    // where a statement spans lines - but two statements that emitted no
    // bytes between them would give one offset two lines, and a reader of a
    // stack trace would get whichever the JVM happened to pick. The FIRST is
    // kept, which is the line the code at that offset actually began on.
    let mut lines = st.lines;
    // THE TABLE IS NOT SORTED, and that is deliberate: the machine takes the
    // FIRST entry whose range covers the throwing instruction, so emission
    // order - inner `try` before outer - is the order it has to keep.
    let handlers = st.handlers;
    lines.sort_by_key(|(at, _)| *at);
    lines.dedup_by_key(|(at, _)| *at);
    lines.retain(|(at, _)| (*at as usize) < body.len());

    // A METHOD THAT RUNS OFF ITS END IS A VERIFIER ERROR, not a method that
    // returns. The stack form may legitimately not say `Return`; nothing in
    // the shape requires it - so the encoder owes the container one.
    //
    // AND NOT AFTER A RAISE, which G-21 found by running one: a `main` whose
    // last statement is `throw` got a `return` after the `athrow`, and the
    // JVM refused the class with `Expecting a stack map frame` - because
    // nothing falls into an instruction after an unconditional throw, so the
    // verifier wants the state written down for it. javac leaves the
    // instruction out, which is both shorter and the honest shape: a method
    // that always raises has no normal exit to return from.
    // AND A FUNCTION THAT HANDS A VALUE BACK IS NOT OWED ONE: the unit's
    // check has already refused a body that does not end in `ReturnValue`,
    // and a `return` after an `ireturn` is an instruction nothing reaches -
    // which the verifier wants a frame for.
    if f.returns.is_none()
        && !matches!(f.ops.last(), Some(Op::Return) | Some(Op::Throw))
    {
        body.push(op::RETURN);
    }

    Ok(Method {
        access: ACC_PUBLIC | ACC_STATIC,
        name: if entry { "main".into() } else { f.name.clone() },
        descriptor: if entry {
            "([Ljava/lang/String;)V".into()
        } else {
            signature(f)
        },
            code: Some(Code {
                // ONE DEEPER THAN THE FORM. `PrintLine` puts the stream on
                // top of the string it is about to print, so the encoding
                // holds one more value than the program does - and at least
                // three when the program reads: `new` leaves a reference,
                // `dup` a second, and `getstatic` the stream on top of both.
                max_stack: std::cmp::max(
                    std::cmp::max(depth + 1, if reads { 3 } else { 0 }),
                    // AND THE MEASURED WORD DEPTH, which is the larger of the
                    // two the moment a double is on the stack: the form counts
                    // it as one value and the frame holds two words.
                    st_most,
                ) as u16,
                // `args`, the Scanner if the program reads, and one per
                // named local. Too small is a verifier error rather than a
                // wrong answer, which is the kind of mistake to prefer.
                max_locals: next_slot as u16,
                bytecode: body,
                frames,
                lines,
                handlers,
            }),
    })
}

/// What the verifier will believe at each point, carried along as the bytes
/// are written.
///
/// THE ENCODER KNOWS THE FRAMES; A READER OF THE FINISHED BYTES WOULD HAVE TO
/// WORK THEM OUT AGAIN. Every instruction here is written by one arm of one
/// match, and that arm knows exactly what it pops and pushes - so the state
/// is maintained beside the bytes rather than recovered from them by a second
/// abstract interpretation. That is also what javac does, and it is why a
/// stack map is cheap for a compiler and expensive for a disassembler.
struct St {
    stack: Vec<VType>,
    locals: Vec<VType>,
    /// `(offset, frame)`, one per branch TARGET. Collected in emission order
    /// and sorted at the end, because a loop's backwards target is recorded
    /// after the body that jumps to it.
    frames: Vec<(u16, Frame)>,
    /// THE DEEPEST THE OPERAND STACK GOT, IN WORDS RATHER THAN VALUES.
    ///
    /// WHY THE FORM'S OWN DEPTH IS NOT ENOUGH ANY MORE.
    /// [`StackProgram::depth`] counts VALUES, which is the right answer for
    /// CPython and for Ark; `max_stack` is in WORDS, and a double is two of
    /// them. A program holding a string and two doubles is three values and
    /// five words, and a `max_stack` of three is a class the verifier refuses
    /// at load. This is measured as the bytes are written, so it is the real
    /// number rather than a doubling of the other one.
    most: usize,
    /// `(offset, line)`, one per [`Op::Line`] the front end put in. The
    /// offset is where the next instruction lands, which is what the
    /// attribute means: the line a bytecode position came FROM.
    lines: Vec<(u16, u16)>,
    /// The `exception_table`, in the order the machine tries it.
    ///
    /// COLLECTED AS THE BYTES ARE WRITTEN, like the frames, and for the same
    /// reason: an entry is three offsets, and the only point at which all
    /// three are known is while the handler is being emitted. A nested `try`
    /// pushes its entry first, which is the order the JVM wants - it takes the
    /// first matching range, so the inner handler has to come before the outer
    /// one.
    handlers: Vec<crate::classfile::Handler>,
}

impl St {
    fn pop(&mut self, n: usize) {
        for _ in 0..n {
            self.stack.pop();
        }
    }

    /// Record how deep the stack is now, in words.
    ///
    /// CALLED BETWEEN OPERATIONS AND NOT INSIDE ONE, which is why it is a
    /// floor rather than the whole answer: an arm that pushes two values and
    /// consumes them both - `PrintLine` puts the stream under the string -
    /// peaks in the middle, and `encode` keeps the form's own `depth + 1`
    /// beside this for exactly that. The two together are never too small,
    /// which is the direction that matters: too small is refused at load and
    /// too large costs words nothing uses.
    fn note(&mut self) {
        let words: usize = self.stack.iter().map(|v| v.words()).sum();
        self.most = self.most.max(words);
    }

    /// Record the state at `at` as it stands.
    fn mark(&mut self, at: usize) {
        let f = Frame { locals: self.locals.clone(), stack: self.stack.clone() };
        self.frames.push((at as u16, f));
    }

    /// Record a state at `at` that is not the current one: the stack as given,
    /// the locals as they are.
    fn mark_stack(&mut self, at: usize, stack: Vec<VType>) {
        let f = Frame { locals: self.locals.clone(), stack };
        self.frames.push((at as u16, f));
    }
}

/// The locals two paths agree on.
///
/// A slot one path assigned and the other did not is `top` where they meet,
/// which is the verifier's own rule and the reason a frame cannot simply list
/// every slot the method has: claiming a type for a local that may hold
/// nothing is refused at load, and the message names the slot rather than the
/// branch.
fn merge(a: &[VType], b: &[VType]) -> Vec<VType> {
    let n = a.len().max(b.len());
    (0..n)
        .map(|i| match (a.get(i), b.get(i)) {
            (Some(x), Some(y)) if x == y => x.clone(),
            _ => VType::Top,
        })
        .collect()
}

/// Write the bytecode for a list of operations.
///
/// SEPARATE FROM `encode` BECAUSE A BRANCH HOLDS PROGRAMS. [`Op::If`] carries
/// its two arms, so emitting one means emitting a list of operations in the
/// middle of emitting a list of operations - and the frame, the pool and the
/// slot numbering are all decided before any of it, which is why they come in
/// as arguments rather than being worked out here.
/// `wide` says which shape every branch here takes: G-20, and `encode` sets
/// it by trying the narrow one and reading the marker [`TOO_FAR`] off the
/// failure. It is one flag for the whole method rather than one per branch,
/// because a per-branch decision changes instruction SIZES and so moves every
/// offset after it - the relaxation problem a real assembler iterates to a
/// fixed point on. Two passes and no fixed point is the trade here, and the
/// cost of it is five bytes a branch in a method that has one long arm.
fn emit(
    ops: &[Op],
    body: &mut Vec<u8>,
    pool: &mut Pool,
    slots: &std::collections::BTreeMap<String, (u8, Kind)>,
    wide: bool,
    st: &mut St,
    parts: &[StackFunc],
    me: &StackFunc,
) -> Result<(), String> {
    let string = || VType::Object("java/lang/String".to_string());
    // THE VERIFIER'S NAME FOR AN `int[]` IS ITS DESCRIPTOR. See `vtype_of`.
    let int_array = || VType::Object("[I".to_string());
    for o in ops {
        st.note();
        match o {
            Op::Int(v) => {
                push_int(body, pool, *v);
                st.stack.push(VType::Int);
            }
            Op::Str(s) => {
                let i = pool.string(s);
                push_constant(body, i);
                st.stack.push(string());
            }
            Op::AddInt | Op::SubInt | Op::MulInt | Op::DivInt | Op::RemInt | Op::AndInt
            | Op::OrInt | Op::ShlInt => {
                body.push(match o {
                    Op::AddInt => op::IADD,
                    Op::SubInt => op::ISUB,
                    Op::MulInt => op::IMUL,
                    Op::DivInt => op::IDIV,
                    Op::RemInt => op::IREM,
                    Op::AndInt => op::IAND,
                    Op::OrInt => op::IOR,
                    _ => op::ISHL,
                });
                st.pop(2);
                st.stack.push(VType::Int);
            }
            Op::IntToStr => {
                let m = pool.method_ref(
                    "java/lang/String",
                    "valueOf",
                    "(I)Ljava/lang/String;",
                );
                body.push(op::INVOKESTATIC);
                body.extend(m.to_be_bytes());
                st.pop(1);
                st.stack.push(string());
            }
            // A DOUBLE COMES OUT OF THE POOL AND NOT OUT OF THE
            // INSTRUCTION. There is no `dpush` and no immediate form: the
            // only double-valued constants with opcodes of their own are
            // `dconst_0` and `dconst_1`, and neither is 3.5. So the bits go
            // in the pool, where they take two slots, and `ldc2_w` names the
            // first.
            Op::Float(v) => {
                let i = pool.double(*v);
                body.push(op::LDC2_W);
                body.extend(i.to_be_bytes());
                st.stack.push(VType::Double);
            }
            Op::AddFloat | Op::SubFloat | Op::MulFloat | Op::DivFloat => {
                body.push(match o {
                    Op::AddFloat => op::DADD,
                    Op::SubFloat => op::DSUB,
                    Op::MulFloat => op::DMUL,
                    _ => op::DDIV,
                });
                st.pop(2);
                st.stack.push(VType::Double);
            }
            Op::IntToFloat => {
                body.push(op::I2D);
                st.pop(1);
                st.stack.push(VType::Double);
            }
            Op::FloatToInt => {
                body.push(op::D2I);
                st.pop(1);
                st.stack.push(VType::Int);
            }
            // `String.valueOf(double)`, WHICH PRINTS 7.0 AND NOT 7. That is
            // Java's own answer for a double and the row this serves asks for
            // what the LANGUAGE prints, so the conversion is the platform's
            // rather than a formatter written here. The ArkTS side of the
            // same operation prints `7`, because JavaScript's rule is
            // different - which is why the operation promises "this
            // machine's text" and not one spelling.
            Op::FloatToStr => {
                let m = pool.method_ref(
                    "java/lang/String",
                    "valueOf",
                    "(D)Ljava/lang/String;",
                );
                body.push(op::INVOKESTATIC);
                body.extend(m.to_be_bytes());
                st.pop(1);
                st.stack.push(string());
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
                st.pop(2);
                st.stack.push(string());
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
                st.pop(1);
            }
            // `new java.util.Scanner(System.in).nextInt()` is what a Java
            // programmer writes, and the object it needs was made once above.
            Op::ReadInt => {
                let next = pool.method_ref("java/util/Scanner", "nextInt", "()I");
                body.push(op::ALOAD);
                body.push(1);
                body.push(op::INVOKEVIRTUAL);
                body.extend(next.to_be_bytes());
                st.stack.push(VType::Int);
            }
            // `in.next()`, THE OTHER HALF OF THE SAME SCANNER. One token, not
            // one line: `nextLine` would read the rest of the line the
            // numbers came from, which after `nextInt` is an empty string -
            // the classic Scanner trap, and the reason the stack form
            // promises a WORD rather than a line.
            Op::ReadStr => {
                let next =
                    pool.method_ref("java/util/Scanner", "next", "()Ljava/lang/String;");
                body.push(op::ALOAD);
                body.push(1);
                body.push(op::INVOKEVIRTUAL);
                body.extend(next.to_be_bytes());
                st.stack.push(string());
            }
            // `a.equals(b)`, AND NOT `a == b`. On the JVM `==` compares
            // references, so two strings holding the same text can be
            // unequal - which is the single most common wrong answer in
            // Java and a bug that disappears for short literals because the
            // compiler pools them. The receiver goes under the argument and
            // the two strings are already in that order.
            Op::EqStr => {
                let m = pool.method_ref(
                    "java/lang/String",
                    "equals",
                    "(Ljava/lang/Object;)Z",
                );
                body.push(op::INVOKEVIRTUAL);
                body.extend(m.to_be_bytes());
                st.pop(2);
                st.stack.push(VType::Int);
            }
            // TWO INTS COMPARED, AND THE JVM HAS NO INSTRUCTION FOR IT.
            // `if_icmpeq` is a BRANCH, not a comparison that leaves an
            // answer - so what javac emits, and what this emits, is the
            // branch with the two constants round it:
            //
            //     if_icmpeq +7 ; iconst_0 ; goto +4 ; iconst_1
            //
            // The offsets are fixed because the four instructions are: seven
            // bytes from the branch to the `iconst_1`, four from the `goto`
            // to just past it. Both are measured from the instruction's own
            // address, like every other branch here.
            Op::EqInt | Op::LtInt => {
                body.push(if matches!(o, Op::EqInt) {
                    op::IF_ICMPEQ
                } else {
                    op::IF_ICMPLT
                });
                body.extend(7i16.to_be_bytes());
                // Both ints are gone the moment the branch is taken, and the
                // two instructions after it are each reachable two ways - so
                // a comparison needs TWO frames, in a program that may have
                // no `if` in it anywhere.
                st.pop(2);
                let base = st.stack.clone();
                body.push(op::ICONST_0);
                body.push(op::GOTO);
                body.extend(4i16.to_be_bytes());
                let one_at = body.len();
                body.push(op::ICONST_1);
                let after = body.len();
                st.stack.push(VType::Int);
                st.mark_stack(one_at, base.clone());
                let mut with = base;
                with.push(VType::Int);
                st.mark_stack(after, with);
            }
            // ORDERING IS THE SAME FOUR INSTRUCTIONS AS EQUALITY WITH ONE
            // OPCODE CHANGED, which is the shape the stack form predicted:
            // the JVM has no comparison that leaves an answer, only branches
            // that read two ints. `if_icmplt` tests the value UNDER the top
            // against the top, and the form pushes the left operand first, so
            // this is `left < right` with no reordering.
            // A SHORT-CIRCUIT IS THE SAME BYTES AS A BRANCH WHOSE SECOND ARM
            // IS `iconst_0`, and that is not a coincidence: javac compiles
            // `a && b` this way too. What differs from [`Op::If`] is the
            // STACK, not the code - each path leaves one value here where an
            // arm leaves none - and that difference lives in the form's own
            // measurement rather than in these bytes.
            //
            // TWO FRAMES, and the right side's own locals are not in either
            // of them: `a && b` may not evaluate `b`, so anything `b`
            // assigned is `top` where the paths meet. [`merge`] is what says
            // so, and it is the same merge the verifier does.
            Op::AndAlso { rhs } => {
                let if_at = branch(body, op::IFEQ, wide);
                st.pop(1);
                let before = st.locals.clone();
                let base = st.stack.clone();
                emit(rhs, body, pool, slots, wide, st, parts, me)?;
                let after_rhs = st.locals.clone();
                let goto_at = jump(body, wide);
                let zero_at = body.len();
                patch(body, if_at, zero_at)?;
                st.locals = before.clone();
                st.stack = base.clone();
                st.mark(zero_at);
                body.push(op::ICONST_0);
                let end_at = body.len();
                patch(body, goto_at, end_at)?;
                st.locals = merge(&before, &after_rhs);
                st.stack = base;
                st.stack.push(VType::Int);
                st.mark(end_at);
            }
            // `ifeq` OVER THE FIRST ARM, `goto` OVER THE SECOND, and both
            // offsets are patched once the arms are written because neither
            // length is known before.
            //
            // THE OFFSET IS FROM THE BRANCH'S OWN ADDRESS and not from the
            // byte after it, which is the mistake that lands two bytes short
            // - into the middle of an instruction, where the verifier refuses
            // the class and names an offset rather than a cause.
            Op::If { then, otherwise } => {
                let if_at = branch(body, op::IFEQ, wide);
                st.pop(1);
                let before = st.locals.clone();
                let base = st.stack.clone();
                emit(then, body, pool, slots, wide, st, parts, me)?;
                let after_then = st.locals.clone();
                let then_stack = st.stack.clone();
                let goto_at = jump(body, wide);
                let else_at = body.len();
                patch(body, if_at, else_at)?;
                // The other arm starts from the state the branch was taken
                // in, not from whatever the first arm left behind.
                st.locals = before.clone();
                st.stack = base;
                st.mark(else_at);
                emit(otherwise, body, pool, slots, wide, st, parts, me)?;
                let end_at = body.len();
                patch(body, goto_at, end_at)?;
                st.locals = merge(&after_then, &st.locals.clone());
                if st.stack.len() < then_stack.len() {
                    st.stack = then_stack;
                }
                st.mark(end_at);
            }
            // THE CONDITION IS EMITTED AGAIN AT THE TOP OF EVERY ROUND, which
            // is why the form holds it inside the loop: `ifeq` tests what the
            // condition's own instructions just pushed, and the `goto` at the
            // end lands back on the first of them rather than on the test.
            //
            // THE BACKWARDS OFFSET IS THE SAME ARITHMETIC AS THE FORWARD ONE
            // and `patch` already does it: the JVM measures from the branch's
            // own address and the offset is SIGNED, so a `goto` to a lower
            // address is a negative number and nothing special. What is
            // special is what would happen if it were computed from the byte
            // AFTER the instruction - three bytes out, into the middle of
            // whatever is there, and the verifier would name an offset.
            //
            // A STACK MAP AT THE TOP OF THE ROUND, AND A LOOP IS WHERE IT
            // STOPS BEING BOOKKEEPING. From class version 50 the verifier
            // wants one at every branch target rather than inferring it, and
            // this encoder writes 52 - so the frame below is CHECKED rather
            // than taken on trust. Version 49 was what this said until G-45
            // closed on 2026-12-05: the old inference verifier worked a
            // backwards branch out by iterating to a fixed point, which is
            // exactly the case a stack map was introduced to avoid.
            // A LOOP IS WHERE A STACK MAP STOPS BEING BOOKKEEPING. The top
            // of the round is reached from in front of the loop AND from the
            // end of the body, so the frame there is the MERGE of two states
            // - and the second one does not exist until the body has been
            // written. The bytes do not depend on the frame, so the frame is
            // recorded after the fact with the merge in it; a real assembler
            // iterating to a fixed point is doing the same thing for the
            // harder case where the code does depend on it.
            Op::While { cond, body: round } => {
                let top = body.len();
                let entry = st.locals.clone();
                let base = st.stack.clone();
                emit(cond, body, pool, slots, wide, st, parts, me)?;
                let if_at = branch(body, op::IFEQ, wide);
                st.pop(1);
                emit(round, body, pool, slots, wide, st, parts, me)?;
                let goto_at = jump(body, wide);
                patch(body, goto_at, top)?;
                let end_at = body.len();
                patch(body, if_at, end_at)?;
                let round_end = st.locals.clone();
                let merged = merge(&entry, &round_end);
                st.frames.push((
                    top as u16,
                    Frame { locals: merged.clone(), stack: base.clone() },
                ));
                st.locals = merged;
                st.stack = base;
                st.mark(end_at);
            }
            // THE INSTRUCTION FOLLOWS THE LOCAL'S KIND, which the form
            // worked out: `istore` on a reference is a class the verifier
            // refuses to load, and `astore` on an int is the same refusal the
            // other way round.
            Op::Store(name) => {
                let (slot, kind) = *slots.get(name).expect("every name was given a slot");
                body.push(match kind {
                    Kind::Int => op::ISTORE,
                    // AN ARRAY IS A REFERENCE AND `astore` IS ITS
                    // INSTRUCTION, the same one a String uses: the verifier
                    // distinguishes them by the frame's type and not by the
                    // opcode.
                    Kind::Str | Kind::IntArray => op::ASTORE,
                    Kind::Float => op::DSTORE,
                });
                body.push(slot);
                st.pop(1);
                // ONE SLOT MORE FOR A DOUBLE, because it occupies two and the
                // frame has to describe both. `st.locals` is indexed BY SLOT,
                // so the partner is a real entry here and the stack map
                // collapses the pair into one when it writes the frame.
                while st.locals.len() <= slot as usize + kind.slots() as usize - 1 {
                    st.locals.push(VType::Top);
                }
                st.locals[slot as usize] = match kind {
                    Kind::Int => VType::Int,
                    Kind::Str => string(),
                    Kind::Float => VType::Double,
                    Kind::IntArray => int_array(),
                };
                if kind == Kind::Float {
                    // THE PARTNER SLOT IS `top` AND NOTHING ELSE. The
                    // verifier's own rule: the second half of a double is not
                    // a value of any type, and naming one there is refused at
                    // load.
                    st.locals[slot as usize + 1] = VType::Top;
                }
            }
            Op::Load(name) => {
                let (slot, kind) = *slots.get(name).expect("every name was given a slot");
                body.push(match kind {
                    Kind::Int => op::ILOAD,
                    Kind::Str | Kind::IntArray => op::ALOAD,
                    Kind::Float => op::DLOAD,
                });
                body.push(slot);
                st.stack.push(match kind {
                    Kind::Int => VType::Int,
                    Kind::Str => string(),
                    Kind::Float => VType::Double,
                    Kind::IntArray => int_array(),
                });
            }
            // `newarray int` OVER A LENGTH, AND THEN NOTHING: the JVM
            // zeroes a new array, which is what this operation promises. No
            // store is emitted for the zeros and none is needed.
            Op::NewArray { len } => {
                let n = i32::try_from(*len).map_err(|_| {
                    format!("an array of {len} numbers, which is more than an `int` holds")
                })?;
                push_int(body, pool, n);
                st.stack.push(VType::Int);
                body.push(op::NEWARRAY);
                body.push(op::T_INT);
                st.pop(1);
                st.stack.push(int_array());
            }
            // `aload` THE ARRAY, PUSH THE INDEX, `iaload`. The order is the
            // instruction's own: the reference is the deeper of the two.
            Op::IndexOf { name, at } => {
                let (slot, kind) = *slots.get(name).expect("every name was given a slot");
                if kind != Kind::IntArray {
                    return Err(format!("`{name}[{at}]` indexes {}", kind.word()));
                }
                body.push(op::ALOAD);
                body.push(slot);
                st.stack.push(int_array());
                let n = i32::try_from(*at)
                    .map_err(|_| format!("an index of {at}, which is more than an `int` holds"))?;
                push_int(body, pool, n);
                st.stack.push(VType::Int);
                body.push(op::IALOAD);
                st.pop(2);
                st.stack.push(VType::Int);
            }
            // THE ONE PLACE THIS ENCODER NEEDS A TEMPORARY, and the reason is
            // the instruction: `iastore` wants the array reference and the
            // index UNDERNEATH the value, and the value is what the form has
            // already left on the stack. So the value is parked in a slot of
            // its own, the reference and the index are pushed, and it is
            // loaded back. CPython and Ark both take this operation as it
            // stands - `STORE_SUBSCR` wants the container above the value and
            // `stobjbyindex` reads the value out of the accumulator - so the
            // form is ordered for two machines of three and this one pays.
            Op::SetIndexOf { name, at } => {
                let (slot, kind) = *slots.get(name).expect("every name was given a slot");
                if kind != Kind::IntArray {
                    return Err(format!("`{name}[{at}]` indexes {}", kind.word()));
                }
                let tmp = *slots
                    .get(TEMP)
                    .map(|(s, _)| s)
                    .expect("the temporary has a slot");
                body.push(op::ISTORE);
                body.push(tmp);
                st.pop(1);
                while st.locals.len() <= tmp as usize {
                    st.locals.push(VType::Top);
                }
                st.locals[tmp as usize] = VType::Int;
                body.push(op::ALOAD);
                body.push(slot);
                st.stack.push(int_array());
                let n = i32::try_from(*at)
                    .map_err(|_| format!("an index of {at}, which is more than an `int` holds"))?;
                push_int(body, pool, n);
                st.stack.push(VType::Int);
                body.push(op::ILOAD);
                body.push(tmp);
                st.stack.push(VType::Int);
                body.push(op::IASTORE);
                st.pop(3);
            }
            Op::Return => body.push(op::RETURN),
            // `invokestatic` ON A METHOD OF THIS CLASS.
            //
            // THE DESCRIPTOR IS BUILT FROM THE CALLEE'S DECLARATION, not from
            // what is on the stack: the verifier matches the two, and a
            // method ref whose descriptor said `(I)I` for a method written
            // `(D)I` is a class refused at load. The one place the descriptor
            // can come from is the declaration, which is why
            // [`crate::lowering::StackFunc`] carries it.
            Op::CallHere { name, args } => {
                let callee = parts.iter().find(|g| &g.name == name).ok_or_else(|| {
                    format!("a call names `{name}`, which this unit does not define")
                })?;
                let m = pool.method_ref(&class_of(parts), name, &signature(callee));
                body.push(op::INVOKESTATIC);
                body.extend(m.to_be_bytes());
                // THE ARGUMENTS COME OFF IN WORDS AND NOT IN VALUES, which is
                // the one thing a double makes different here: two local slots
                // and two stack words for one argument.
                let words: usize =
                    callee.params.iter().map(|(_, k)| k.slots() as usize).sum();
                st.pop(words);
                let _ = args;
                if let Some(k) = callee.returns {
                    st.stack.push(vtype_of(k));
                }
            }
            // THE RETURN INSTRUCTION FOLLOWS THE DESCRIPTOR, which is why
            // there are three of them rather than one: `ireturn` from a
            // method declaring `()Ljava/lang/String;` is a class the verifier
            // refuses to load.
            Op::ReturnValue => {
                let k = me.returns.ok_or_else(|| {
                    format!("`{}` hands back a value and declares none", me.name)
                })?;
                body.push(match k {
                    Kind::Int => op::IRETURN,
                    Kind::Float => op::DRETURN,
                    // AN ARRAY IS A REFERENCE AND `areturn` IS ITS
                    // INSTRUCTION. No front end here declares a function
                    // returning one - an array in the register form cannot
                    // outlive its frame, and the two forms are kept able to
                    // express the same programs - so this arm is reachable
                    // only from a program written straight into the form.
                    Kind::Str | Kind::IntArray => op::ARETURN,
                });
                st.pop(k.slots() as usize);
            }
            // A POSITION, AND THE BYTE IT IS ABOUT HAS NOT BEEN WRITTEN YET.
            // `body.len()` is where the next instruction will land, which is
            // the offset the `LineNumberTable` wants: the entry says "the
            // code from here on came from line N". Recording it after the
            // instruction would attribute every statement to the one before
            // it - off by exactly one statement, and plausible enough in a
            // stack trace to send a reader to the wrong line.
            //
            // A line of 0 is left out. `u16` is the attribute's field and the
            // front ends that emit nothing never reach here, so the only way
            // to get one is a token past the end of the file.
            // AN EXCEPTION TABLE ENTRY AND A FRAME, AND THE BYTES ARE THE
            // ORDINARY ONES. This is the one control-flow operation whose
            // jump the machine makes rather than the encoder: the guarded
            // range, the handler's address and the class go in a TABLE beside
            // the code, and there is no instruction anywhere that reads them.
            // So what this arm writes is the body, a `goto` over the handler,
            // and the handler - the same shape `Op::If` writes - and the table
            // entry that turns the second half into a handler at all.
            //
            // THE RANGE IS HALF-OPEN: `end_pc` is the offset of the `goto`,
            // which is one past the last guarded instruction. Writing the last
            // instruction's own offset there would leave it unguarded, and for
            // a one-statement `try` that is the whole body - the program would
            // propagate the exception and the handler would be dead code the
            // verifier still checks.
            //
            // THE FRAME AT THE HANDLER IS THE INTERESTING ONE. Its stack is
            // exactly one entry, the exception, because that is what the
            // machine leaves there - everything else is cleared. Its LOCALS
            // are the MERGE of the state in front of the try and the state
            // after the body, and the merge is not caution: the exception can
            // be raised at ANY instruction in the range, so a local the body
            // assigns halfway through may or may not hold anything when the
            // handler runs. `top` is what the verifier calls that, and
            // claiming a type there is refused at load.
            //
            // A FRAME AT THE `goto` TOO, which a branch does not need. A
            // `try` whose body ends in a raise cannot complete normally, so
            // the `goto` after it is unreachable - and the verifier wants a
            // frame at every instruction it cannot reach by falling into.
            // javac answers this by leaving the `goto` out when it can prove
            // the body never finishes; a frame costs a few bytes and needs no
            // proof.
            Op::Try { body: guarded, caught, handler } => {
                let start = body.len();
                let entry = st.locals.clone();
                let base = st.stack.clone();
                emit(guarded, body, pool, slots, wide, st, parts, me)?;
                let end = body.len();
                if end == start {
                    return Err("a `try` with an empty body is not an \
exception table entry the JVM accepts: `start_pc` has to be strictly less \
than `end_pc`, and a range covering no instruction has no instruction that \
could raise"
                        .into());
                }
                let after_body = st.locals.clone();
                st.mark(end);
                let goto_at = jump(body, wide);
                let handler_at = body.len();
                let class = match caught {
                    crate::lowering::Caught::DivideByZero => {
                        Some("java/lang/ArithmeticException")
                    }
                    crate::lowering::Caught::Any => None,
                };
                let far = |n: usize| {
                    u16::try_from(n).map_err(|_| {
                        format!(
                            "offset {n} does not fit the exception table's \
two-byte fields, so this method is past the 65,535 bytes a `Code` attribute \
can hold"
                        )
                    })
                };
                st.handlers.push(crate::classfile::Handler {
                    start_pc: far(start)?,
                    end_pc: far(end)?,
                    handler_pc: far(handler_at)?,
                    catch_type: class.map(|c| c.to_string()),
                });
                st.locals = merge(&entry, &after_body);
                // `java/lang/Throwable` FOR A CATCH-ALL, because that is what
                // the machine pushes when the table entry names no class -
                // the frame has to say what is there and "anything" is not a
                // verification type.
                st.stack =
                    vec![VType::Object(class.unwrap_or("java/lang/Throwable").to_string())];
                st.mark(handler_at);
                // THE EXCEPTION IS DROPPED. The form has no kind for it, so
                // there is no local to store it in - see `Op::Try`'s own note.
                // Leaving it on the stack instead would have the handler's
                // first operation find an operand it did not push.
                body.push(op::POP);
                st.pop(1);
                emit(handler, body, pool, slots, wide, st, parts, me)?;
                let after_at = body.len();
                patch(body, goto_at, after_at)?;
                st.locals = merge(&after_body, &st.locals.clone());
                st.stack = base;
                st.mark(after_at);
            }
            // `new`, THE CONSTRUCTOR, AND `athrow` - AND THE REORDERING IN
            // THE MIDDLE IS THE WHOLE OF THE WORK. The message is already on
            // the stack and `new` puts the uninitialised reference on top of
            // it, where `invokespecial <init>` wants the reference UNDERNEATH
            // its argument. `dup_x1` then `swap` gets there in two bytes:
            // `[msg, exc]` to `[exc, msg, exc]` to `[exc, exc, msg]`.
            //
            // AND THE VERIFIER REPLACES BOTH COPIES AT ONCE. JVMS says the
            // `uninitialized(Offset)` type is replaced EVERYWHERE it appears
            // in the frame when `<init>` returns - stack and locals both - so
            // the deeper copy becomes the initialised class rather than
            // staying unusable. An encoder that expected only the one it
            // passed to be initialised would have written a `dup` after the
            // call and thrown a reference the verifier calls uninitialised.
            //
            // `RuntimeException` AND NOT `Exception`, because `Exception` is
            // CHECKED: a `main` that can throw one needs `throws` in its
            // descriptor's signature for javac, and the verifier does not care
            // but a reader comparing this against the Java source would be
            // comparing against a program that does not compile. The
            // unchecked one is what a `throw` with no declaration means.
            Op::Throw => {
                let cls = pool.class("java/lang/RuntimeException");
                let init = pool.method_ref(
                    "java/lang/RuntimeException",
                    "<init>",
                    "(Ljava/lang/String;)V",
                );
                body.push(op::NEW);
                body.extend(cls.to_be_bytes());
                body.push(op::DUP_X1);
                body.push(op::SWAP);
                body.push(op::INVOKESPECIAL);
                body.extend(init.to_be_bytes());
                body.push(op::ATHROW);
                // THREE WORDS AT THE PEAK, AND IT IS IN THE MIDDLE OF THE
                // ARM. `St::note` is called between operations, so a peak
                // reached inside one is invisible unless it is recorded here -
                // and `max_stack` too small is a class refused at load.
                let had = st.stack.len();
                let exc = VType::Object("java/lang/RuntimeException".to_string());
                st.stack.push(exc.clone());
                st.stack.push(exc);
                st.note();
                st.stack.truncate(had);
                st.pop(1);
                // AND A FRAME WHERE THE NEXT INSTRUCTION WOULD GO, because
                // nothing falls into it. The one above is the common case -
                // the raise is the last thing the method does and no
                // instruction follows - but a program with statements AFTER a
                // `throw` is a program the stack form can hold, and without
                // this the class is refused at load with `Expecting a stack
                // map frame` rather than compiled. Java and Kotlin both call
                // that an unreachable statement and refuse it in front of
                // here; the other two languages do not, and the frame costs a
                // few bytes in a method that has one.
                //
                // THE STATE IS THE ONE IN FRONT OF THE RAISE, less the
                // message. Any instruction reachable only by a jump is
                // checked against the jumper's own state, which the verifier
                // merges into this - and a frame at an offset nothing follows
                // is dropped by `encode`.
                st.mark(body.len());
            }
            // REFUSED BY NAME, AND NAMING WHAT IS MISSING - G-46. A class
            // here is not an instruction: it is a second `ClassFile` with its
            // own constant pool, a `<init>` method, a `field_info` for each
            // field, and `new`/`dup`/`invokespecial`/`putfield` against
            // name-and-type entries that point at it. None of that is
            // written, and the row this closes is about the Ark container.
            Op::DefineClass { name, .. } => {
                return Err(format!(
                    "`class {name}` cannot be written into a class file: a class there is \
a second `ClassFile` with its own constant pool and a `<init>` method, and this encoder \
writes one class with one method per function. G-46 closed this for the Ark container \
and not for this one"
                ))
            }
            Op::NewObjectInto { class, .. } => {
                return Err(format!(
                    "`new {class}` cannot be written into a class file: see the refusal \
for the declaration"
                ))
            }
            Op::LoadFieldOf { object, field } => {
                return Err(format!(
                    "`{object}.{field}` cannot be written into a class file: a field read \
is `getfield` against a name-and-type in the constant pool, and this encoder writes no \
fields"
                ))
            }
            Op::Line(n) => {
                if *n > 0 {
                    st.lines.push((body.len() as u16, (*n).min(u16::MAX as u32) as u16));
                }
            }
        }
    }
    Ok(())
}

/// What [`patch`] says when a narrow offset does not reach, and the one thing
/// `encode` matches on to decide to write the method again in the wide form.
///
/// A marker in the message rather than an error type, because every other
/// failure in this encoder is a string and one of them should not be special.
/// It stays out of what an author ever reads: the wide pass either succeeds or
/// fails with its own message.
const TOO_FAR: &str = "TOO_FAR";

/// The inverse of a conditional branch, for the wide form.
///
/// G-20. Only the three this encoder emits are here: a table of all sixteen
/// would be dead code, and a wrong entry in it would be a branch that runs the
/// other arm - which is the kind of defect that passes every test with a short
/// body in it.
fn inverted(opcode: u8) -> Option<u8> {
    Some(match opcode {
        op::IFEQ => op::IFNE,
        op::IF_ICMPEQ => op::IF_ICMPNE,
        op::IF_ICMPLT => op::IF_ICMPGE,
        _ => return None,
    })
}

/// A conditional branch whose target is not known yet, in the width asked for.
///
/// Returns where the branch to be patched STARTS, which in the wide form is
/// the `goto_w` and not the conditional in front of it - because the `goto_w`
/// carries the far offset and the conditional's own is the constant 8 that
/// steps over it.
fn branch(body: &mut Vec<u8>, opcode: u8, wide: bool) -> usize {
    if !wide {
        let at = body.len();
        body.push(opcode);
        body.extend([0u8, 0u8]);
        return at;
    }
    let inv = inverted(opcode).expect("this encoder emits three conditionals");
    body.push(inv);
    // Three bytes of conditional and five of `goto_w`: the byte after the pair
    // is eight on from the conditional's own address, which is where the JVM
    // measures from.
    body.extend([0u8, 8u8]);
    let at = body.len();
    body.push(op::GOTO_W);
    body.extend([0u8, 0u8, 0u8, 0u8]);
    at
}

/// An unconditional branch whose target is not known yet, in the width asked
/// for. `goto` is the one opcode with a wide form of its own.
fn jump(body: &mut Vec<u8>, wide: bool) -> usize {
    let at = body.len();
    if wide {
        body.push(op::GOTO_W);
        body.extend([0u8, 0u8, 0u8, 0u8]);
    } else {
        body.push(op::GOTO);
        body.extend([0u8, 0u8]);
    }
    at
}

/// Fill in a branch's offset, now that its target is known.
///
/// `at` is where the OPCODE is and `target` where the branch should land. The
/// JVM measures from the opcode, so the offset is their difference.
fn patch(body: &mut Vec<u8>, at: usize, target: usize) -> Result<(), String> {
    let delta = target as i64 - at as i64;
    // THE WIDTH IS READ OFF THE OPCODE RATHER THAN PASSED IN. `goto_w` is the
    // only four-byte branch there is, so the instruction already says which
    // shape it is - and a caller that got a flag wrong could otherwise write
    // an offset into the wrong number of bytes.
    if body[at] == op::GOTO_W {
        let wide = i32::try_from(delta).map_err(|_| {
            format!("a branch would jump {delta} bytes, past the four-byte form")
        })?;
        body[at + 1..at + 5].copy_from_slice(&wide.to_be_bytes());
        return Ok(());
    }
    let narrow = i16::try_from(delta).map_err(|_| {
        // G-20: THIS IS NO LONGER THE END OF THE ROAD. `encode` reads this
        // marker and writes the method again in the wide form, so an author
        // sees a refusal only if a FOUR-byte offset does not fit either -
        // which is a method past the 64 KiB a Code attribute can hold at all.
        format!("{TOO_FAR}: a branch would jump {delta} bytes")
    })?;
    body[at + 1] = narrow.to_be_bytes()[0];
    body[at + 2] = narrow.to_be_bytes()[1];
    Ok(())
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
            functions: Vec::new(),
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
            functions: Vec::new(),
        };
        let e = encode(&p).expect_err("pops an empty stack");
        assert!(e.contains("pops an empty stack"), "{e}");
    }

    /// THE OFFSET IS MEASURED FROM THE BRANCH'S OWN ADDRESS. Two bytes out
    /// lands in the middle of an instruction, and the verifier's complaint
    /// names an offset rather than a cause - so this walks the bytes and
    /// checks where each branch actually points.
    #[test]
    fn a_branch_lands_where_the_arms_begin_and_end() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Str("+".into()),
                Op::Str("+".into()),
                Op::EqStr,
                Op::If {
                    then: vec![Op::Str("yes".into()), Op::PrintLine],
                    otherwise: vec![Op::Str("no".into()), Op::PrintLine],
                },
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let (class, _) = encode(&p).expect("encodes");
        let code = &class.methods[0].code.as_ref().expect("a body").bytecode;

        let if_at = code.iter().position(|b| *b == op::IFEQ).expect("the branch");
        let off = i16::from_be_bytes([code[if_at + 1], code[if_at + 2]]) as i64;
        let else_at = (if_at as i64 + off) as usize;
        // The else arm starts right after the `goto` that ends the then arm.
        assert_eq!(code[else_at - 3], op::GOTO, "{code:02x?}");
        // And the `goto` lands past the end of the else arm.
        let goto_at = else_at - 3;
        let goff = i16::from_be_bytes([code[goto_at + 1], code[goto_at + 2]]) as i64;
        let end_at = (goto_at as i64 + goff) as usize;
        assert!(end_at > else_at, "the goto goes nowhere: {code:02x?}");
        assert_eq!(code[end_at], op::RETURN, "{code:02x?}");
    }

    /// `equals` AND NOT `==`. On the JVM `==` compares references, so two
    /// strings holding the same text can be unequal - and the bug hides
    /// behind the constant pool for short literals.
    #[test]
    fn strings_are_compared_by_their_text() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::ReadStr,
                Op::Str("+".into()),
                Op::EqStr,
                Op::If {
                    then: vec![Op::Str("yes".into()), Op::PrintLine],
                    otherwise: vec![],
                },
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let (class, pool) = encode(&p).expect("encodes");
        let image = class.write_with(pool);
        for want in [&b"equals"[..], &b"(Ljava/lang/Object;)Z"[..], &b"next"[..]] {
            assert!(
                image.windows(want.len()).any(|w| w == want),
                "{} is not in the class",
                String::from_utf8_lossy(want)
            );
        }
    }

    /// A STRING LOCAL GETS `astore`, AND AN INT GETS `istore`. The wrong one
    /// is a class the JVM refuses to load.
    #[test]
    fn a_local_is_stored_with_the_instruction_its_kind_wants() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::ReadStr,
                Op::Store("op".into()),
                Op::ReadInt,
                Op::Store("a".into()),
                Op::Load("op".into()),
                Op::Load("op".into()),
                Op::EqStr,
                Op::If { then: vec![], otherwise: vec![] },
                Op::Load("a".into()),
                Op::IntToStr,
                Op::PrintLine,
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let (class, _) = encode(&p).expect("encodes");
        let code = &class.methods[0].code.as_ref().expect("a body").bytecode;
        // Slot 1 is the Scanner, so `op` is 2 and `a` is 3.
        assert!(
            code.windows(2).any(|w| w == [op::ASTORE, 2]),
            "the string local is not a reference: {code:02x?}"
        );
        assert!(
            code.windows(2).any(|w| w == [op::ISTORE, 3]),
            "the number local is not an int: {code:02x?}"
        );
        assert!(code.windows(2).any(|w| w == [op::ALOAD, 2]));
        assert!(code.windows(2).any(|w| w == [op::ILOAD, 3]));
    }

    #[test]
    fn the_class_is_a_class_file() {
        let b = bytes_of(&StackProgram::demo("Demo"));
        assert_eq!(&b[0..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
    }

    /// THE TABLE AND THE FRAME, which are the two halves of a handler on this
    /// machine and only one of them is obvious. The table is what makes the
    /// second block a handler at all; the frame is what makes the class
    /// LOAD - from version 50 the verifier type-checks rather than infers,
    /// and a handler is reached from nowhere it can fall into.
    #[test]
    fn a_try_writes_an_exception_table_entry_and_a_frame_at_the_handler() {
        use crate::lowering::Caught;
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Try {
                    body: vec![Op::Int(7), Op::Int(0), Op::DivInt, Op::Store("n".into())],
                    caught: Caught::DivideByZero,
                    handler: vec![Op::Int(7), Op::Store("n".into())],
                },
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let (class, _) = encode(&p).expect("encodes");
        let code = class.methods[0].code.as_ref().expect("a body");
        assert_eq!(code.handlers.len(), 1, "one `try`, one entry");
        let h = &code.handlers[0];
        assert!(
            h.start_pc < h.end_pc,
            "the range is {}..{} and the specification wants it half-open \
and non-empty",
            h.start_pc,
            h.end_pc
        );
        assert!(
            h.end_pc <= h.handler_pc,
            "the guarded range reaches into the handler, so a raise inside \
the handler would be caught by its own entry and loop"
        );
        assert_eq!(
            h.catch_type.as_deref(),
            Some("java/lang/ArithmeticException")
        );
        let (_, f) = code
            .frames
            .iter()
            .find(|(at, _)| *at == h.handler_pc)
            .expect("a frame at the handler");
        assert_eq!(
            f.stack,
            vec![crate::classfile::VType::Object(
                "java/lang/ArithmeticException".to_string()
            )],
            "the frame at the handler does not describe the one value the \
machine leaves there"
        );

        // AND A CATCH-ALL WRITES NO CLASS, which is a zero index in the
        // attribute - and `Throwable` in the frame, because "anything" is
        // not a verification type.
        let any = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Try {
                    body: vec![Op::Str("x".into()), Op::Throw],
                    caught: Caught::Any,
                    handler: vec![Op::Int(7), Op::Store("n".into())],
                },
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let (class, _) = encode(&any).expect("encodes");
        let code = class.methods[0].code.as_ref().expect("a body");
        assert_eq!(code.handlers[0].catch_type, None);
        let (_, f) = code
            .frames
            .iter()
            .find(|(at, _)| *at == code.handlers[0].handler_pc)
            .expect("a frame at the handler");
        assert_eq!(
            f.stack,
            vec![crate::classfile::VType::Object("java/lang/Throwable".to_string())]
        );
    }

    /// NO `return` AFTER AN `athrow`, WHICH A REAL JVM FOUND. A `main` whose
    /// last statement is a `throw` used to get one appended - the encoder
    /// owes the container a return for a method that falls off its end - and
    /// the machine refused the class with `Expecting a stack map frame`,
    /// because nothing falls into an instruction after an unconditional
    /// throw. javac leaves it out, and so does this.
    ///
    /// THE PEAK IS THREE WORDS AND IT IS IN THE MIDDLE OF THE OPERATION:
    /// `new` puts the reference on top of the message, `dup_x1` and `swap`
    /// get it underneath, and `max_stack` too small is refused at load.
    #[test]
    fn a_method_that_ends_in_a_throw_gets_no_return_after_it() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![Op::Str("boom".into()), Op::Throw],
            functions: Vec::new(),
        };
        let (class, _) = encode(&p).expect("encodes");
        let code = class.methods[0].code.as_ref().expect("a body");
        assert_eq!(
            code.bytecode.last(),
            Some(&op::ATHROW),
            "something was written after the raise: {:02x?}",
            code.bytecode
        );
        assert!(
            code.max_stack >= 3,
            "max_stack is {} where building the exception puts three words \
on the stack at once",
            code.max_stack
        );
        for want in [op::NEW, op::DUP_X1, op::SWAP, op::INVOKESPECIAL, op::ATHROW] {
            assert!(
                code.bytecode.contains(&want),
                "the raise is missing {want:#04x}"
            );
        }
    }

}
