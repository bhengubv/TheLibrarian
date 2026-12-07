//! Ark bytecode, encoded from the stack form.
//!
//! [`crate::emitter::VmBytecode`]'s implementation for ArkTS. The container
//! is [`crate::abc`]; this produces the instructions to put in it.
//!
//! ## Measured off a real file, opcode by opcode
//!
//! `es2abc` was asked to compile
//!
//! ```text
//! var a = 3; var b = 4; print("librarian " + (a + b));
//! ```
//!
//! `ark_disasm` gave the mnemonics and the bytes of its `func_main_0` gave
//! the numbers. That is the only way to get them: the ISA assigns opcodes by
//! position in a table generated at build time, so there is no document to
//! read them off, and a wrong one is a container the runtime either rejects
//! or - worse - runs.
//!
//! What the file settled, and none of it was guessable:
//!
//! - `ldai` is **0x62** and takes a four-byte immediate.
//! - `add2` is **0x0a**, an inline-cache slot and a register.
//! - **`add2 slot, v` computes `acc = v + acc`.** The REGISTER is the
//!   left operand. The other way round gives `7librarian ` for the gate's
//!   program, which is a wrong answer that still prints.
//! - `ldglobalvar` is 0x41 and `stglobalvar` 0x7f, both with a two-byte slot
//!   and a two-byte string index - a different operand shape from
//!   `tryldglobalbyname`, whose slot is one byte.
//!
//! ## A register machine wearing a stack form
//!
//! Ark has an accumulator and numbered registers, so the stack form's
//! operands live in `v0`, `v1`, ... and the depth is a register number. That
//! is a translation rather than an impedance mismatch: every push is a `sta`
//! and every binary operation loads the top into the accumulator and names
//! the one below it.
//!
//! ## Conversion is the language's own
//!
//! `IntToStr` could be nothing here, because `"a" + 7` in JavaScript already
//! produces `"a7"` and the concatenation that follows would convert anyway.
//! It is emitted as `"" + value` instead - the same `add2`, against an empty
//! string - because a stack form that says "convert" and an encoder that
//! quietly does not is a form whose operations do not mean what they say.

use crate::abc::{self, Method};
use crate::lowering::{Op, StackProgram};

/// The opcodes, read out of a file `es2abc` produced on this machine.
pub mod op {
    /// `acc = reg + acc`. An inline-cache slot and a register.
    pub const ADD2: u8 = 0x0a;
    /// `sub2`, `mul2`, `div2` and `mod2`, which follow `add2`.
    ///
    /// CONFIRMED BY RUNNING AND NOT BY READING. Every other number in this
    /// writer was read out of an `.abc` that `es2abc` produced on this
    /// machine, because the published ISA covers bytecode 12.0.6.0 and this
    /// SDK writes 24.0.0.0. There is no `es2abc` on this machine, so these
    /// four could not be read that way.
    ///
    /// What they were checked against instead is the real Ark virtual
    /// machine, which IS here. `tools/calculator.sh` runs the `.abc` and
    /// compares four printed answers against `12`, `2`, `35` and `1`. A wrong
    /// opcode does not pass that, and nor does a right opcode with its
    /// operands the wrong way round: `7 - 5` would print `-2`. The runtime is
    /// the judge, which is the standard every other row of that gate is held
    /// to.
    pub const SUB2: u8 = 0x0b;
    /// See [`SUB2`].
    pub const MUL2: u8 = 0x0c;
    /// See [`SUB2`].
    pub const DIV2: u8 = 0x0d;
    /// See [`SUB2`].
    pub const MOD2: u8 = 0x0e;
    /// `acc = (reg == acc)`, the same operand shape as the five above.
    ///
    /// READ OFF THE REAL DISASSEMBLER. `ark_disasm` IS on this machine even
    /// though `es2abc` is not, so this and the two jumps below were settled
    /// the way the first batch of opcodes was: write the byte into a body we
    /// control and ask the tool what it is called. It answered `eq 0x1, v0`
    /// for this one, `jmp` for 0x4e and `jeqz` for 0x50 - which is better
    /// evidence than the published ISA, four major versions behind this SDK.
    pub const EQ: u8 = 0x0f;
    /// `acc = (reg < acc)`, the same operand shape as [`EQ`] above.
    ///
    /// READ BACK OFF `ark_disasm`, like [`EQ`] and the two jumps, and for the
    /// same reason: there is no `es2abc` on this machine to compile a
    /// reference file with, and the published ISA covers bytecode 12.0.6.0
    /// where this SDK writes 24.0.0.0. So the four numbers here and below
    /// were written into a body this writer controls and the real
    /// disassembler was asked what they are called. It answered `less`,
    /// `shl2`, `and2` and `or2`, in a body whose other instructions it named
    /// correctly - and then the real virtual machine ran it and printed
    /// `librarian 7`.
    ///
    /// THE DISASSEMBLER IS THE PART THAT MATTERS HERE and the run alone would
    /// not have been enough, which is worth setting down: the program this
    /// row compiles computes `3 | 4`, and `3 ^ 4` is also 7. An `or2` that
    /// was really `xor2` would have printed the right answer. Reading the
    /// mnemonic back is what tells those two apart.
    pub const LESS: u8 = 0x11;
    /// `acc = reg << acc`. See [`LESS`] for where the number came from.
    pub const SHL2: u8 = 0x15;
    /// `acc = reg & acc`. See [`LESS`].
    pub const AND2: u8 = 0x18;
    /// `acc = reg | acc`. See [`LESS`].
    pub const OR2: u8 = 0x19;
    /// Jump, with a signed two-byte offset.
    ///
    /// THE OFFSET IS FROM THE JUMP'S OWN ADDRESS. Written with a zero operand
    /// the disassembler put its label ON the jump, which is what says so -
    /// and the JVM next door measures the same way while CPython does not.
    ///
    /// TWO BYTES AND NOT ONE, though a one-byte form exists at 0x4d: an arm
    /// of this calculator is comfortably longer than the 127 bytes that
    /// reaches, and an offset that does not fit is a jump into the middle of
    /// an instruction.
    pub const JMP_IMM16: u8 = 0x4e;
    /// Jump if the accumulator is zero or otherwise false, same operand.
    pub const JEQZ_IMM16: u8 = 0x50;
    /// Call what is in the accumulator with one argument from a register.
    pub const CALLARG1: u8 = 0x2a;
    /// Load a string constant into the accumulator, by region index.
    pub const LDA_STR: u8 = 0x3e;
    /// Load a global by name, without asserting that it exists.
    pub const TRYLDGLOBALBYNAME: u8 = 0x3f;
    /// Load a register into the accumulator.
    pub const LDA: u8 = 0x60;
    /// Store the accumulator into a register.
    pub const STA: u8 = 0x61;
    /// Load a four-byte immediate integer into the accumulator.
    pub const LDAI: u8 = 0x62;
    /// Load an EIGHT-byte immediate double into the accumulator.
    ///
    /// THE ENTRY AFTER `ldai`, AND IT WAS NOT GUESSED. `ark_disasm`'s own
    /// mnemonic table reads `lda.str`, `lda`, `sta`, `ldai`, `fldai`,
    /// `returnundefined` - and the first four of those are 0x3e, 0x60, 0x61
    /// and 0x62 here, each confirmed by running. So `fldai` sits at 0x63 and
    /// the number is CONFIRMED THE SAME WAY the four before it were: the
    /// emitted .abc is read back by `ark_disasm` and then RUN, and a wrong
    /// opcode does not print 7 for 3.5 plus 3.5.
    ///
    /// EIGHT BYTES AND NOT FOUR, which is the part an `ldai` with a different
    /// mnemonic would get wrong: the operand is the IEEE 754 double, little
    /// endian, and a four-byte operand would leave the next instruction
    /// reading the top half of the number as an opcode.
    pub const FLDAI: u8 = 0x63;
    /// Call the accumulator with no arguments.
    ///
    /// `callarg1` above is 0x2a and this is the entry before it. CONFIRMED BY
    /// RUNNING, like `sub2` and its three: there is no `es2abc` on this
    /// machine to read the number out of, and the real virtual machine is
    /// here - a wrong opcode does not produce 107 from 100 and 7.
    pub const CALLARG0: u8 = 0x29;
    /// `new`, with a contiguous run of registers holding the constructor and
    /// its arguments.
    ///
    /// `newobjrange slot, count, v` where `count` INCLUDES the constructor,
    /// so `new Error("x")` is a count of two over `v0` holding `Error` and
    /// `v1` holding the message. A count of one would call the constructor
    /// with no message, and the thrown object's `message` would be empty -
    /// a wrong answer that still throws and still gets caught.
    ///
    /// 0x08, AND 0x09 PRINTED THE RIGHT ANSWER FROM THE WRONG BYTES - which
    /// is the whole argument for reading a mnemonic back rather than trusting
    /// a run. The first attempt here used 0x09, on the reasoning that
    /// `newobjrange` sits in front of [`ADD2`] in the published table. The
    /// program RAN and printed `librarian 7`. `ark_disasm` then read the same
    /// four bytes as `newlexenv 0x1`, `ldtrue`, `ldnull`, `throw`: 0x09 is
    /// `newlexenv` and takes ONE operand, so the count and the register were
    /// eaten as two instructions of their own and what the program threw was
    /// `null`. A `catch (e)` catches null, the handler ran, and the answer was
    /// right for a program that never built an `Error` at all.
    ///
    /// WHAT SETTLED IT was sweeping all 256 single-byte opcodes into that
    /// position and asking the disassembler what each one is. Exactly one
    /// read back as `newobjrange 0x1, 0x2, v1` - the slot, the count and the
    /// register this writer meant - and that one is 0x08. (0x83 is the same
    /// instruction with two-byte immediates and 0xfd the `wide.` prefix in
    /// front of it; neither takes these operands.) The same sweep is what
    /// G-20 used to establish that this machine has no wide jump.
    pub const NEWOBJRANGE: u8 = 0x08;
    /// The prefix byte the `throw` family shares.
    ///
    /// A PREFIXED OPCODE AND NOT A PLAIN ONE, which is the first thing to get
    /// wrong here: nine instructions share this byte and the second byte picks
    /// between them. `throw.notexists`, `throw.constassignment` and
    /// `throw.ifnotobject` are among them, and every one of those raises a
    /// DIFFERENT error from the one the program asked for.
    pub const THROW_PREFIX: u8 = 0xfe;
    /// Throw what is in the accumulator. The second byte of the prefix group.
    ///
    /// READ BACK OFF `ark_disasm`, which names `0xfe 0x00` as plain `throw` -
    /// and it did so even in the run where [`NEWOBJRANGE`] was wrong, because
    /// a prefixed opcode's length does not depend on what came before it.
    pub const THROW: u8 = 0x00;
    /// Return with no value.
    pub const RETURN_UNDEFINED: u8 = 0x65;
    /// Return what is in the accumulator.
    ///
    /// THE BYTE BEFORE `returnundefined`, and read back off `ark_disasm` as
    /// plain `return` rather than reasoned about: the sweep that found
    /// [`DEFINEFUNC`] put all 256 single-byte opcodes in one position and
    /// asked the disassembler to name each, and 0x64 came back `return`.
    pub const RETURN: u8 = 0x64;
    /// Make a closure out of a method of this file. `definefunc slot, id,
    /// argc` leaves it in the accumulator.
    ///
    /// FOUND BY THE SAME SWEEP, and it was one of the THIRTY-SEVEN BYTES THE
    /// DISASSEMBLER REFUSED - which is how it was found rather than in spite
    /// of it. `ark_disasm` aborts on those three (0x33, 0x34, 0x35) because
    /// each carries a 16-bit id that resolves through the region index, and
    /// the swept file's index held strings: a method id pointing at a string
    /// is not a method. The published instruction set puts `definefunc`,
    /// `definemethod` and `defineclasswithbuffer` immediately after
    /// `supercallthisrange`, which the sweep names at 0x32 - so the three
    /// that crash are the three that take a method, in that order.
    ///
    /// CONFIRMED BY RUNNING AND BY READING BACK: with a real method in the
    /// region index the disassembler names it, and the program prints 7.
    pub const DEFINEFUNC: u8 = 0x33;
    /// `callargs2 slot, va, vb` - a call with two arguments.
    pub const CALLARGS2: u8 = 0x2b;
    /// `callargs3 slot, va, vb, vc` - a call with three.
    pub const CALLARGS3: u8 = 0x2c;
    /// `createemptyarray slot` - leave a new empty array in the accumulator.
    ///
    /// AND NOT `createarraywithbuffer`, which takes a LITERAL ARRAY out of
    /// the container's own literal-array region: that is what `es2abc` writes
    /// for `[3, 4]`, and it would put the values in the file rather than in
    /// the program. The shared form's operation makes an array of zeros and
    /// fills it with instructions, which is the same program on all three
    /// machines; a buffer would be a fourth shape for one of them.
    ///
    /// EMPTY MEANS LENGTH ZERO, so the zeros this operation promises are
    /// written with `stobjbyindex` - and in JavaScript a store past the end
    /// EXTENDS the array, which is what makes that enough. Two bytes, from
    /// the sweep.
    pub const CREATEEMPTYARRAY: u8 = 0x05;
    /// `ldobjbyindex slot, index:u16` - the object in the accumulator, the
    /// element left there. Four bytes, from the sweep.
    ///
    /// THE INDEX IS A TWO-BYTE IMMEDIATE AND NOT A REGISTER, which is the
    /// third machine to say so and the reason the shared form's index is a
    /// constant: `crate::x64` has nothing to bounds-check with, and this one
    /// has nowhere to put a computed index at all. There is a
    /// `ldobjbyvalue` that takes one; the form would need both.
    pub const LDOBJBYINDEX: u8 = 0x3a;
    /// `stobjbyindex slot, v_obj, index:u16` - the value in the accumulator,
    /// the object in a register. Five bytes, from the sweep.
    pub const STOBJBYINDEX: u8 = 0x3b;
    /// `callrange slot, argc, vfirst` - a call with any number, over a
    /// CONTIGUOUS run of registers.
    ///
    /// WHICH IS WHY THE OPERAND STACK LIVES IN REGISTERS 0 UPWARDS: the
    /// arguments of a call are the top of the stack, so they are already
    /// contiguous and already in order, and nothing has to be moved to make
    /// this instruction's promise true.
    pub const CALLRANGE: u8 = 0x73;

    /// `ldhole` - put the hole in the accumulator. No operands.
    ///
    /// EVERY ONE OF THESE SIX WAS READ OUT OF A FILE THE REAL COMPILER WROTE,
    /// and not guessed - G-46. `es2abc --extension=ts --dump-assembly` was
    /// given exactly the programme the gap register's probe uses, and the
    /// bytes of the `.abc` beside it were matched against the assembly it
    /// printed, instruction by instruction, using the eight opcodes above
    /// that were already confirmed by running. That is why the operand WIDTHS
    /// are here too: `sttoglobalrecord` takes a two-byte slot where
    /// `tryldglobalbyname` takes a one-byte one, which no amount of reading
    /// the mnemonic would tell anybody, and an encoder off by one byte writes
    /// a body the machine reads as different instructions.
    ///
    /// The hole is what a class's binding holds while the class is being
    /// built, and `defineclasswithbuffer` wants it in the register it is
    /// given.
    pub const LDHOLE: u8 = 0x70;

    /// `ldobjbyname slot, name` - a one-byte slot and a two-byte string id.
    /// Reads the named property of the object in the accumulator into it.
    pub const LDOBJBYNAME: u8 = 0x42;

    /// `stobjbyname slot, name, v` - a one-byte slot, a two-byte string id
    /// and a register. Writes the accumulator into the named property of the
    /// object the register holds.
    pub const STOBJBYNAME: u8 = 0x43;

    /// `sttoglobalrecord slot, name` - a TWO-byte slot and a two-byte string
    /// id. Binds the accumulator to a name in the global record, which is
    /// what a top-level `let` is.
    pub const STTOGLOBALRECORD: u8 = 0x48;

    /// `stconsttoglobalrecord slot, name` - the same shape, for a `const`.
    ///
    /// A DIFFERENT INSTRUCTION AND NOT A FLAG, which is the Ark machine's own
    /// doing: the record records which bindings may be written, so a `const`
    /// reassigned at run time raises there rather than silently changing.
    pub const STCONSTTOGLOBALRECORD: u8 = 0x47;

    /// `defineclasswithbuffer slot, method, literal, argc, v` - a one-byte
    /// slot, a two-byte method id, a two-byte literal-array id, a two-byte
    /// argument count and a register.
    ///
    /// THE METHOD IS THE CONSTRUCTOR and the literal array is the class's
    /// shape. Both ids are positions in the method-string-literal region
    /// index, which is why [`crate::abc::RegionEntry`] had to grow a third
    /// kind for this row.
    pub const DEFINECLASSWITHBUFFER: u8 = 0x35;
}

/// One method's body.
pub struct Body {
    /// Its name, as the method item will carry it.
    pub name: String,
    /// How many formal parameters it declares.
    ///
    /// NOT `num_args`, WHICH IS THIS PLUS THREE: an ECMAScript method is
    /// handed the function object, the new target and `this` before anything
    /// the program wrote, and those three are in the count the format stores.
    pub params: usize,
    /// The instructions.
    pub code: Vec<u8>,
    /// How many registers below the arguments it needs.
    pub registers: u32,
    /// The guarded ranges, in the order the runtime tries them.
    pub try_blocks: Vec<abc::TryBlock>,
}

/// What the encoder produced: the entry's body, the region index every body
/// of the unit shares, and the other bodies.
pub struct Encoded {
    /// The instructions.
    pub code: Vec<u8>,
    /// What a `lda.str`, a `tryldglobalbyname` or a `definefunc` operand
    /// indexes. This is the method-string-literal region index, and the
    /// operands are POSITIONS in it rather than file offsets.
    ///
    /// ONE INDEX FOR THE WHOLE UNIT and not one per body, because that is
    /// what the format has: the index belongs to the region, and every
    /// method in it numbers from the same list.
    pub region: Vec<abc::RegionEntry>,
    /// How many registers the body uses.
    pub registers: u32,
    /// The guarded ranges, in the order the runtime tries them.
    ///
    /// G-21. Empty until this row closed, and `crate::abc` has been able to
    /// write them since it was first written - which is why the row was about
    /// the FORM and the front ends rather than about this container.
    pub try_blocks: Vec<abc::TryBlock>,
    /// The unit's other methods, in the order the record will hold them.
    ///
    /// THE SYNTHESISED CONSTRUCTORS ARE AT THE END OF THIS - G-46. A class
    /// declared by [`crate::lowering::Op::DefineClass`] has no constructor on
    /// the page, so the encoder writes one, and its place here is what the
    /// `defineclasswithbuffer` operand names.
    pub functions: Vec<Body>,
    /// The literal arrays the bodies refer to - G-46.
    ///
    /// ONE PER CLASS, which is what the real compiler writes: a class's
    /// buffer describes its SHAPE and is the same two elements whether the
    /// class has no fields or two - measured with `es2abc` on all three.
    pub literal_arrays: Vec<abc::LiteralArray>,
}

impl Encoded {
    /// The strings of the region index, for a reader that wants only those.
    pub fn strings(&self) -> Vec<&str> {
        self.region
            .iter()
            .filter_map(|e| match e {
                abc::RegionEntry::Str(s) => Some(s.as_str()),
                abc::RegionEntry::Method { .. } | abc::RegionEntry::Literal(_) => None,
            })
            .collect()
    }
}

/// A body being built.
struct Builder {
    code: Vec<u8>,
    /// The region index, carried from body to body of one unit.
    region: Vec<abc::RegionEntry>,
    /// How many operands are live, which is also the next free register.
    depth: u32,
    /// The highest register touched, plus one.
    registers: u32,
    /// The next inline-cache slot. Every site that can be specialised needs
    /// its own, and the control's run from zero upwards across the function.
    slot: u32,
    /// The guarded ranges, collected as the body is written.
    try_blocks: Vec<abc::TryBlock>,
    /// WHERE THE ARGUMENTS BEGIN, so that touching one does not count as a
    /// register of the frame.
    ///
    /// THIS COST A WRONG ANSWER AND IS WORTH THE FIELD. An Ark method's
    /// arguments live at `num_vregs` upwards, so a parameter's register is
    /// computed FROM the frame size - and `registers` was the highest
    /// register touched, which the parameter then raised. Six registers
    /// claimed where two were used, the arguments moved up four, and every
    /// `lda` of a parameter read a slot the runtime had left `undefined`:
    /// `twice(3)` printed NaN. The frame cannot be measured by what the body
    /// touched when part of what it touched is placed against the
    /// measurement.
    args_from: Option<u32>,
    /// The literal arrays this unit has built so far - G-46. Carried from
    /// body to body, like `region`, because the index they are reached
    /// through belongs to the unit and not to one method.
    literal_arrays: Vec<abc::LiteralArray>,
    /// The constructors this unit has synthesised so far - G-46.
    ///
    /// COLLECTED HERE BECAUSE THE CLASS IS DECLARED IN THE MIDDLE OF A BODY.
    /// A `defineclasswithbuffer` names its constructor by the method's PLACE
    /// in the record, so the method has to exist before the record is
    /// written, and the operation that needs it is one instruction in the
    /// entry's own stream.
    ctors: Vec<Body>,
    /// Which register each declared class lives in, in this body - G-46.
    classes: std::collections::BTreeMap<String, u32>,
}

impl Builder {
    fn new() -> Builder {
        Builder {
            code: Vec::new(),
            region: Vec::new(),
            depth: 0,
            registers: 0,
            slot: 0,
            try_blocks: Vec::new(),
            args_from: None,
            literal_arrays: Vec::new(),
            ctors: Vec::new(),
            classes: std::collections::BTreeMap::new(),
        }
    }

    /// The index of a literal array in the region index, adding the array
    /// itself to the unit - G-46.
    ///
    /// A NEW ARRAY EVERY TIME AND NO DEDUPLICATION, because the two classes
    /// that would share one are two classes: the real compiler writes a
    /// buffer per class, and a shared one would be a saving of nine bytes
    /// against a file shaped unlike any the shipping compiler writes.
    fn literal_id(&mut self, la: abc::LiteralArray) -> Result<u16, String> {
        let at = self.literal_arrays.len();
        self.literal_arrays.push(la);
        self.entry(abc::RegionEntry::Literal(at))
    }

    /// The index of a string in the region index, adding it if it is new.
    fn string(&mut self, s: &str) -> Result<u16, String> {
        let found = self.region.iter().position(
            |x| matches!(x, abc::RegionEntry::Str(y) if y == s),
        );
        if let Some(i) = found {
            return Ok(i as u16);
        }
        self.entry(abc::RegionEntry::Str(s.to_string()))
    }

    /// The index of a method of this unit in the region index.
    ///
    /// THE SAME LIST AS THE STRINGS, which is the one thing to get right
    /// here: a `definefunc` id and a `lda.str` id are positions in one
    /// index, so a method and a string compete for the same numbers.
    fn method_id(&mut self, method: usize) -> Result<u16, String> {
        let found = self.region.iter().position(
            |x| matches!(x, abc::RegionEntry::Method { record, method: m }
                         if *record == 0 && *m == method),
        );
        if let Some(i) = found {
            return Ok(i as u16);
        }
        self.entry(abc::RegionEntry::Method { record: 0, method })
    }

    fn entry(&mut self, e: abc::RegionEntry) -> Result<u16, String> {
        let at = self.region.len();
        if at > u16::MAX as usize {
            return Err("more than 65,535 entries in the region index, and the \
operand is two bytes"
                .into());
        }
        self.region.push(e);
        Ok(at as u16)
    }

    /// The next inline-cache slot.
    ///
    /// One byte in every instruction this encoder emits, so a program with
    /// more than 256 cacheable sites needs the wide forms. Refused rather
    /// than wrapped: a slot that collides with another site's is a cache
    /// that answers for the wrong instruction.
    fn next_slot(&mut self) -> Result<u8, String> {
        let s = self.slot;
        if s > 0xff {
            return Err("more than 256 inline-cache sites, which needs the \
wide form of these instructions. A wrapped slot is a cache answering for \
another instruction"
                .into());
        }
        self.slot += 1;
        Ok(s as u8)
    }

    /// A register number, checked against the one-byte operand.
    fn reg(&mut self, n: u32) -> Result<u8, String> {
        if n > 0xff {
            return Err(format!(
                "register v{n} does not fit the one-byte operand these \
instructions carry"
            ));
        }
        // AN ARGUMENT IS NOT A REGISTER OF THE FRAME. See `args_from`.
        if self.args_from.is_none_or(|a| n < a) {
            self.registers = self.registers.max(n + 1);
        }
        Ok(n as u8)
    }

    /// Store the accumulator into the next free register.
    fn push_acc(&mut self) -> Result<(), String> {
        let r = self.reg(self.depth)?;
        self.code.push(op::STA);
        self.code.push(r);
        self.depth += 1;
        Ok(())
    }

    /// `acc = v{left} + acc`, where the accumulator already holds the right.
    fn add_reg(&mut self, left: u32) -> Result<(), String> {
        self.binary_reg(op::ADD2, left)
    }

    /// A jump whose destination is not known yet.
    ///
    /// Returns where the two offset bytes are, for [`Builder::land`].
    fn jump(&mut self, opcode: u8) -> usize {
        self.code.push(opcode);
        let at = self.code.len();
        self.code.extend([0u8, 0u8]);
        at
    }

    /// Point a jump made by [`Builder::jump`] at where the body now ends.
    ///
    /// THE OFFSET IS FROM THE JUMP'S OWN ADDRESS, which is one before the
    /// bytes this fills in. Little-endian and signed, like every other
    /// operand here.
    fn land(&mut self, at: usize) -> Result<(), String> {
        self.land_at(at, self.code.len())
    }

    /// Point a jump at an instruction that has already been written.
    ///
    /// THE SAME ARITHMETIC AS [`Builder::land`] AND THAT IS THE POINT: the
    /// offset is signed, so a jump to a lower address is a negative number
    /// and needs no second opcode. CPython next door does need one -
    /// `JUMP_BACKWARD` carries how far back as a POSITIVE number - and the
    /// two encoders differ here because the two machines do.
    fn land_at(&mut self, at: usize, target: usize) -> Result<(), String> {
        let from = at as i64 - 1;
        let delta = target as i64 - from;
        let narrow = i16::try_from(delta).map_err(|_| {
            format!(
                "a jump would move {delta} bytes, and the offset is a signed \
two-byte number. An arm this long needs the four-byte form, which this writer \
does not emit - and a wrapped offset lands in the middle of an instruction"
            )
        })?;
        let bytes = narrow.to_le_bytes();
        self.code[at] = bytes[0];
        self.code[at + 1] = bytes[1];
        Ok(())
    }

    /// One register dance for all five arithmetic opcodes.
    ///
    /// The accumulator already holds the RIGHT operand and `v` names the
    /// left, which is how `add2` was written above - and an order that only
    /// matters for the three that are not commutative.
    fn binary_reg(&mut self, opcode: u8, left: u32) -> Result<(), String> {
        let slot = self.next_slot()?;
        let r = self.reg(left)?;
        self.code.push(opcode);
        self.code.push(slot);
        self.code.push(r);
        Ok(())
    }
}

/// Encode a stack-form program as the body of `func_main_0`.
pub fn encode(program: &StackProgram) -> Result<Encoded, String> {
    // THE UNIT'S OWN CHECKS FIRST - a call to a name no function of this
    // program declares would otherwise become a `definefunc` naming a method
    // that is not there, and the file would be rejected by the runtime rather
    // than by this.
    program.check()?;

    let parts = program.parts();
    // A METHOD'S PLACE IN THE RECORD IS ITS PLACE HERE, because `file` writes
    // the methods in this order and a `definefunc` id resolves to the method
    // ITEM. One list, read twice, rather than two that could disagree.
    let mut where_of: std::collections::BTreeMap<String, (usize, usize)> =
        std::collections::BTreeMap::new();
    for (i, f) in parts.iter().enumerate() {
        where_of.insert(f.name.clone(), (i, f.params.len()));
    }

    let mut region: Vec<abc::RegionEntry> = Vec::new();
    let mut literal_arrays: Vec<abc::LiteralArray> = Vec::new();
    // G-46: the constructors every `DefineClass` makes, in the order they
    // were declared. They go after the program's own functions, which is
    // what `Builder::ctor_id` counts on.
    let mut ctors: Vec<Body> = Vec::new();
    let mut bodies: Vec<Body> = Vec::new();
    for f in &parts {
        let one = body(
            program,
            f,
            &where_of,
            &mut region,
            &mut literal_arrays,
            &mut ctors,
        )?;
        bodies.push(one);
    }
    bodies.extend(ctors);

    let entry = bodies.remove(0);
    Ok(Encoded {
        code: entry.code,
        region,
        registers: entry.registers,
        try_blocks: entry.try_blocks,
        functions: bodies,
        literal_arrays,
    })
}

/// One method's body: its instructions, its registers and its ranges.
fn body(
    program: &StackProgram,
    f: &crate::lowering::StackFunc,
    where_of: &std::collections::BTreeMap<String, (usize, usize)>,
    region: &mut Vec<abc::RegionEntry>,
    literal_arrays: &mut Vec<abc::LiteralArray>,
    ctors: &mut Vec<Body>,
) -> Result<Body, String> {
    // The form's own arithmetic first, so a body that cannot balance does
    // not become a register count the runtime trusts.
    let depth = program.depth_of(f)?;

    // NAMED LOCALS GET REGISTERS ABOVE THE OPERAND STACK. This writer
    // allocates the stack into registers 0 upwards as it goes, so a local
    // sharing that range would be overwritten by the next expression - and
    // the program would print whatever the stack last left there. `depth` is
    // the most the stack ever holds, so starting the locals at it keeps the
    // two apart by construction rather than by care.
    // EVERY OPERATION AND NOT JUST THE OUTER ONES, because a branch holds
    // programs: a local first stored inside an arm would otherwise get no
    // register at all.
    let mut locals: std::collections::BTreeMap<String, u32> =
        std::collections::BTreeMap::new();
    let params: Vec<&String> = f.params.iter().map(|(n, _)| n).collect();
    // A CLASS NEEDS A REGISTER OF ITS OWN - G-46, and it is allocated in the
    // same sweep for the same reason: `defineclasswithbuffer` is given a
    // register and the class object is what stays in it, so a class that
    // shared the operand stack's range would be overwritten by the next
    // expression and `new` would be given whatever was left there.
    //
    // A SEPARATE MAP AND NOT A NAME IN `locals`, because a class and a
    // variable may be called the same thing: ArkTS keeps types and values in
    // different namespaces, so `class R {}` and `let R = 1` are both legal in
    // one file and must not be one register.
    let mut classes: std::collections::BTreeMap<String, u32> =
        std::collections::BTreeMap::new();
    for o in program.every_of(f) {
        match o {
            Op::Store(name) | Op::Load(name) => {
                // A PARAMETER IS NOT A LOCAL ON THIS MACHINE. It is an
                // ARGUMENT, and the format puts the arguments ABOVE the
                // locals - see below.
                if params.contains(&name) {
                    continue;
                }
                if !locals.contains_key(name) {
                    let at = depth as u32 + locals.len() as u32;
                    locals.insert(name.clone(), at);
                }
            }
            // AN INSTANCE LIVES IN A LOCAL, so the local it is bound to is
            // allocated here like any other - see `Op::NewObjectInto`.
            Op::NewObjectInto { local, .. } => {
                if !params.contains(&local) && !locals.contains_key(local) {
                    let at = depth as u32 + locals.len() as u32;
                    locals.insert(local.clone(), at);
                }
            }
            Op::DefineClass { name, .. } => {
                if !classes.contains_key(name) {
                    classes.insert(name.clone(), 0);
                }
            }
            _ => {}
        }
    }
    // THE CLASSES GO ABOVE THE LOCALS, numbered after them, so that adding a
    // class moves no local's register.
    let after_locals = depth as u32 + locals.len() as u32;
    for (i, at) in classes.values_mut().enumerate() {
        *at = after_locals + i as u32;
    }

    // HOW MANY REGISTERS THE FRAME HOLDS BELOW THE ARGUMENTS, COMPUTED
    // BEFORE A BYTE IS WRITTEN AND NOT COUNTED AFTERWARDS.
    //
    // THIS IS WHAT A PARAMETER COSTS. The arguments of an Ark method live at
    // `num_vregs` upwards, so naming one means knowing `num_vregs` - and
    // counting the registers a body touched only tells you that at the end.
    // The allocation above already fixes the number, so it is taken from
    // there; the alternative was writing every body twice.
    let frame = depth as u32 + locals.len() as u32 + classes.len() as u32;
    // ECMASCRIPT HANDS THREE ARGUMENTS NOBODY WROTE: the function object, the
    // new target and `this`. A parameter is the fourth onwards, and reading
    // the first of them as the parameter would read `this`.
    const IMPLICIT: u32 = 3;
    for (i, (n, _)) in f.params.iter().enumerate() {
        let at = frame + IMPLICIT + i as u32;
        if at > 0xff {
            return Err(format!(
                "`{n}` would be register v{at}, and these instructions carry \
one byte for a register"
            ));
        }
        locals.insert(n.clone(), at);
    }

    let mut b = Builder::new();
    if !f.params.is_empty() {
        b.args_from = Some(frame);
    }
    b.region = std::mem::take(region);
    b.literal_arrays = std::mem::take(literal_arrays);
    b.classes = classes;
    let r = emit(&f.ops, &mut b, &locals, where_of);
    *region = std::mem::take(&mut b.region);
    *literal_arrays = std::mem::take(&mut b.literal_arrays);
    ctors.append(&mut b.ctors);
    r?;

    // A BODY THAT FALLS OFF ITS END IS NOT A BODY. A function always ends in
    // `ReturnValue` - `StackProgram::check` refuses one that does not - so
    // this is the entry's `returnundefined` and nothing else.
    if !matches!(f.ops.last(), Some(Op::Return) | Some(Op::ReturnValue)) {
        b.code.push(op::RETURN_UNDEFINED);
    }

    Ok(Body {
        name: f.name.clone(),
        params: f.params.len(),
        code: b.code,
        // THE COMPUTED FRAME, which `Builder::reg` has kept the arguments
        // out of - see `Builder::args_from` for the wrong answer that cost.
        registers: frame.max(b.registers),
        try_blocks: b.try_blocks,
    })
}

/// Write the body for a list of operations.
///
/// SEPARATE FROM `encode` BECAUSE A BRANCH HOLDS PROGRAMS, and because the
/// register numbering for the named locals is decided before any of it.
fn emit(
    ops: &[Op],
    b: &mut Builder,
    locals: &std::collections::BTreeMap<String, u32>,
    where_of: &std::collections::BTreeMap<String, (usize, usize)>,
) -> Result<(), String> {
    for o in ops {
        match o {
            Op::Int(v) => {
                b.code.push(op::LDAI);
                b.code.extend(v.to_le_bytes());
                b.push_acc()?;
            }
            Op::Str(s) => {
                let i = b.string(s)?;
                b.code.push(op::LDA_STR);
                b.code.extend(i.to_le_bytes());
                b.push_acc()?;
            }
            // A DOUBLE IS AN IMMEDIATE HERE AND A POOL ENTRY ON THE JVM. The
            // Ark machine has `fldai` with the eight bytes in the instruction;
            // the JVM has no double-valued immediate at all and needs
            // `ldc2_w` into a two-slot pool entry. Same operation, and the
            // distance between those two is why the form carries the f64
            // rather than an index.
            Op::Float(v) => {
                b.code.push(op::FLDAI);
                b.code.extend(v.to_bits().to_le_bytes());
                b.push_acc()?;
            }
            // THE DOUBLE ARITHMETIC IS THE INTEGER ARITHMETIC, and that is
            // this machine rather than a shortcut: ArkTS numbers ARE doubles,
            // `add2` dispatches on what it is given, and there is no `fadd2`
            // in the instruction set to reach for. The JVM needs four more
            // opcodes for the same four operations because its `iadd` would
            // read the two halves of a double as two integers.
            //
            // AND THERE IS NO CONVERSION PAIR EITHER. `IntToFloat` and
            // `FloatToInt` are nothing on this machine - one number type, so
            // nothing to convert between - which is NOT the same as ignoring
            // them: `FloatToInt` is asked to TRUNCATE, and a JavaScript
            // number that is not whole stays not whole. So it is refused by
            // name rather than emitted as a no-op that would print 3.5 where
            // the program asked for 3.
            Op::IntToFloat => {}
            Op::FloatToInt => {
                return Err("a conversion from a double to an integer, which this machine has no instruction for: an ArkTS number IS a double, so there is nothing to convert to - and emitting nothing would leave 3.5 where the program asked for 3. `Math.trunc` is a call on a global object and this encoder writes no property loads"
                    .into())
            }
            Op::AddInt | Op::AddFloat | Op::Concat => {
                if b.depth < 2 {
                    return Err("an addition with fewer than two operands".into());
                }
                let right = b.depth - 1;
                let left = b.depth - 2;
                let rr = b.reg(right)?;
                b.code.push(op::LDA);
                b.code.push(rr);
                b.add_reg(left)?;
                // The result replaces the pair.
                b.depth = left;
                b.push_acc()?;
            }
            // THE SAME SHAPE AS THE ADDITION ABOVE, with the opcode
            // chosen - and the operand ORDER is the part that cannot be
            // reasoned about, only run. `add2` is commutative and these three
            // are not: `sub2` with its operands the wrong way round prints
            // `-2` for `7 - 5`, which is a calculator that looks like it
            // works until somebody reads it. `tools/calculator.sh` runs the
            // .abc on the real virtual machine and checks all four answers,
            // which is what settles it.
            //
            // THE FOUR NEW ONES ARE IN THE SAME ARM AND THAT IS THE WHOLE
            // ARGUMENT FOR THE SHAPE: `less`, `shl2`, `and2` and `or2` take
            // the left operand from a register and the right from the
            // accumulator exactly as `sub2` does, so an ordering comparison
            // and a shift - neither of them commutative - need no code of
            // their own here beyond the opcode. Three of the four would print
            // a plausible wrong answer with the operands reversed, which is
            // why `tools/gaps.sh` runs the result on the real virtual machine.
            Op::SubInt
            | Op::MulInt
            | Op::DivInt
            | Op::RemInt
            | Op::LtInt
            | Op::AndInt
            | Op::OrInt
            | Op::ShlInt
            // THE THREE REMAINING DOUBLE OPERATIONS, ON THE SAME INSTRUCTIONS
            // AS THEIR INTEGER TWINS - one number type, so `sub2`, `mul2` and
            // `div2` dispatch on what they are handed. `DivFloat` is the one
            // that differs in MEANING rather than in opcode: `div2` on two
            // ArkTS numbers is true division, which is exactly what a double
            // division is, where `Op::DivInt` through the same opcode is the
            // reason that operation's comment says this machine divides the
            // way TypeScript does.
            | Op::SubFloat
            | Op::MulFloat
            | Op::DivFloat => {
                if b.depth < 2 {
                    return Err(format!("{o:?} with fewer than two operands"));
                }
                let opcode = match o {
                    Op::SubInt | Op::SubFloat => op::SUB2,
                    Op::MulInt | Op::MulFloat => op::MUL2,
                    Op::DivInt | Op::DivFloat => op::DIV2,
                    Op::LtInt => op::LESS,
                    Op::AndInt => op::AND2,
                    Op::OrInt => op::OR2,
                    Op::ShlInt => op::SHL2,
                    _ => op::MOD2,
                };
                let right = b.depth - 1;
                let left = b.depth - 2;
                let rr = b.reg(right)?;
                b.code.push(op::LDA);
                b.code.push(rr);
                b.binary_reg(opcode, left)?;
                b.depth = left;
                b.push_acc()?;
            }
            // `readInt()`, A GLOBAL OUR HOST PUTS IN THE GLOBAL OBJECT.
            //
            // The standalone Ark virtual machine has no standard input, and
            // `print` - the only output these programs have - is the VM's own
            // builtin for the standalone case. A host puts functions in the
            // global object; that is what a host is for. So `readInt` sits
            // beside `print`, and `tools/ark/host.cpp` is where it comes
            // from. An ArkTS file calling it says so in its own comment
            // rather than implying it is in the language.
            Op::ReadInt => {
                let name = b.string("readInt")?;
                let load = b.next_slot()?;
                b.code.push(op::TRYLDGLOBALBYNAME);
                b.code.push(load);
                b.code.extend(name.to_le_bytes());
                // `tryldglobalbyname` leaves the callee in the accumulator,
                // which is where `callarg0` wants it.
                let call = b.next_slot()?;
                b.code.push(op::CALLARG0);
                b.code.push(call);
                b.push_acc()?;
            }
            // `readStr()`, THE OTHER GLOBAL OUR HOST PUTS THERE, and the same
            // three instructions as the integer read above - which is the
            // point: neither is a language feature, both are what this
            // environment provides, and the ArkTS file that calls them says
            // so in its own comment.
            Op::ReadStr => {
                let name = b.string("readStr")?;
                let load = b.next_slot()?;
                b.code.push(op::TRYLDGLOBALBYNAME);
                b.code.push(load);
                b.code.extend(name.to_le_bytes());
                let call = b.next_slot()?;
                b.code.push(op::CALLARG0);
                b.code.push(call);
                b.push_acc()?;
            }
            // `eq`, WHICH COMPARES THE TEXT because that is what JavaScript's
            // `==` does to two strings. No `equals` call as on the JVM and no
            // `strcmp` as on the processor: one instruction, the same shape as
            // the arithmetic above.
            // ONE OPCODE FOR BOTH KINDS, as in CPython and unlike the JVM:
            // `eq` compares whatever is in the accumulator against the
            // register.
            Op::EqStr | Op::EqInt => {
                if b.depth < 2 {
                    return Err("a comparison with fewer than two operands".into());
                }
                let right = b.depth - 1;
                let left = b.depth - 2;
                let rr = b.reg(right)?;
                b.code.push(op::LDA);
                b.code.push(rr);
                b.binary_reg(op::EQ, left)?;
                b.depth = left;
                b.push_acc()?;
            }
            // THE SAME TWO JUMPS AS A BRANCH, AND A DIFFERENT DEPTH EITHER
            // SIDE OF THEM. Both paths through a `&&` leave one value where a
            // branch's arms leave none, so this ends one deeper than it
            // started - and the value lands in the SAME register on both
            // paths, which is what makes the two paths one expression as far
            // as everything after it is concerned.
            Op::AndAlso { rhs } => {
                if b.depth < 1 {
                    return Err("a `&&` with no left operand".into());
                }
                let top = b.depth - 1;
                let cr = b.reg(top)?;
                b.code.push(op::LDA);
                b.code.push(cr);
                b.depth = top;
                let start = b.depth;

                let over_rhs = b.jump(op::JEQZ_IMM16);
                emit(rhs, b, locals, where_of)?;
                let over_zero = b.jump(op::JMP_IMM16);
                b.land(over_rhs)?;
                // THE SHORT-CIRCUITING PATH PUTS ZERO WHERE THE RIGHT SIDE
                // WOULD HAVE PUT ITS VALUE, which is the register the writer
                // was about to use when it took the jump - so `depth` goes
                // back to where the test left it first.
                b.depth = start;
                b.code.push(op::LDAI);
                b.code.extend(0i32.to_le_bytes());
                b.push_acc()?;
                b.land(over_zero)?;
                b.depth = start + 1;
            }
            // `jeqz` OVER THE FIRST ARM AND `jmp` OVER THE SECOND, with both
            // offsets filled in once the arms are written.
            //
            // THE CONDITION GOES THROUGH THE ACCUMULATOR, because that is the
            // only thing `jeqz` reads - everything in this writer lives in a
            // register and Ark has no test against one.
            Op::If { then, otherwise } => {
                if b.depth < 1 {
                    return Err("a branch with no condition".into());
                }
                let top = b.depth - 1;
                let cr = b.reg(top)?;
                b.code.push(op::LDA);
                b.code.push(cr);
                b.depth = top;
                let start = b.depth;

                let over_then = b.jump(op::JEQZ_IMM16);
                emit(then, b, locals, where_of)?;
                let over_else = b.jump(op::JMP_IMM16);
                b.land(over_then)?;
                // THE SECOND ARM STARTS WHERE THE FIRST ONE DID. Both leave
                // the stack as they found it - `depth` refuses a program
                // where they do not - so this is putting the writer back
                // rather than guessing.
                b.depth = start;
                emit(otherwise, b, locals, where_of)?;
                b.land(over_else)?;
                b.depth = start;
            }
            // `jeqz` OUT OF THE LOOP AND `jmp` BACK TO THE TOP OF THE
            // CONDITION, which is the whole of a loop on this machine: the
            // offset is signed, so the way back needs no opcode of its own.
            //
            // THE CONDITION IS EMITTED INSIDE THE LOOP, and on this machine
            // that has a second consequence beyond re-reading the variable:
            // the condition's instructions take inline-cache SLOTS, and a
            // slot is one byte. A loop does not multiply them - the body is
            // written once however many times it runs - but it does mean a
            // loop's condition costs slots that an `if`'s condition would
            // have spent outside it. G-20 is the row that measures where
            // those run out.
            Op::While { cond, body } => {
                let start = b.depth;
                let top = b.code.len();
                emit(cond, b, locals, where_of)?;
                if b.depth < 1 {
                    return Err("a loop whose condition leaves nothing to \
test"
                        .into());
                }
                let at = b.depth - 1;
                let cr = b.reg(at)?;
                b.code.push(op::LDA);
                b.code.push(cr);
                b.depth = at;
                let out = b.jump(op::JEQZ_IMM16);
                emit(body, b, locals, where_of)?;
                let back = b.jump(op::JMP_IMM16);
                b.land_at(back, top)?;
                b.land(out)?;
                b.depth = start;
            }
            // THE TOP OF THE STACK MOVES INTO THE LOCAL'S REGISTER. Two
            // instructions and not one: Ark has no register-to-register move,
            // so the value goes through the accumulator.
            // AN EMPTY ARRAY AND THEN ITS ZEROS, ONE INSTRUCTION EACH. The
            // operation promises `len` numbers all zero; `createemptyarray`
            // gives length zero, and a store past the end of a JavaScript
            // array extends it - so the stores both fill it and size it.
            Op::NewArray { len } => {
                let slot = b.next_slot()?;
                b.code.push(op::CREATEEMPTYARRAY);
                b.code.push(slot);
                b.push_acc()?;
                let to = b.reg(b.depth - 1)?;
                for k in 0..*len {
                    let at = u16::try_from(k).map_err(|_| {
                        format!("an array of {len} numbers, and the index operand is two bytes")
                    })?;
                    let s = b.next_slot()?;
                    b.code.push(op::LDAI);
                    b.code.extend(0i32.to_le_bytes());
                    b.code.push(op::STOBJBYINDEX);
                    b.code.push(s);
                    b.code.push(to);
                    b.code.extend(at.to_le_bytes());
                }
            }
            Op::IndexOf { name, at } => {
                let from = *locals.get(name).expect("every name was given a register");
                let from = b.reg(from)?;
                let i = u16::try_from(*at)
                    .map_err(|_| format!("an index of {at}, and the operand is two bytes"))?;
                let slot = b.next_slot()?;
                b.code.push(op::LDA);
                b.code.push(from);
                b.code.push(op::LDOBJBYINDEX);
                b.code.push(slot);
                b.code.extend(i.to_le_bytes());
                b.push_acc()?;
            }
            // THE VALUE GOES INTO THE ACCUMULATOR AND THE ARRAY STAYS IN ITS
            // REGISTER, which is exactly the shape `stobjbyindex` takes: this
            // encoder reorders nothing, and nor does `crate::pycode`. The JVM
            // is the one that pays, with a temporary.
            Op::SetIndexOf { name, at } => {
                if b.depth < 1 {
                    return Err(format!("{o:?} with nothing to store"));
                }
                let top = b.depth - 1;
                let value = b.reg(top)?;
                let arr = *locals.get(name).expect("every name was given a register");
                let arr = b.reg(arr)?;
                let i = u16::try_from(*at)
                    .map_err(|_| format!("an index of {at}, and the operand is two bytes"))?;
                let slot = b.next_slot()?;
                b.code.push(op::LDA);
                b.code.push(value);
                b.code.push(op::STOBJBYINDEX);
                b.code.push(slot);
                b.code.push(arr);
                b.code.extend(i.to_le_bytes());
                b.depth = top;
            }
            Op::Store(name) => {
                if b.depth < 1 {
                    return Err(format!("{o:?} with nothing to store"));
                }
                let top = b.depth - 1;
                let from = b.reg(top)?;
                let to = *locals.get(name).expect("every name was given a register");
                let to = b.reg(to)?;
                b.code.push(op::LDA);
                b.code.push(from);
                b.code.push(op::STA);
                b.code.push(to);
                b.depth = top;
            }
            Op::Load(name) => {
                let from = *locals.get(name).expect("every name was given a register");
                let from = b.reg(from)?;
                b.code.push(op::LDA);
                b.code.push(from);
                b.push_acc()?;
            }
            Op::IntToStr | Op::FloatToStr => {
                // `"" + value`, which is the language's own conversion and
                // the same instruction the concatenation uses.
                //
                // ONE ARM FOR BOTH, AND THE ANSWERS DIFFER WHERE THE LANGUAGE
                // DIFFERS. `add2` with a string on one side is JavaScript's
                // ToString, so 7.0 comes out as `7` here where Java's
                // `String.valueOf(double)` gives `7.0` and CPython's `str`
                // gives `7.0`. That is the machine's rule and not a loss:
                // [`Op::FloatToStr`] promises the text THIS machine prints.
                if b.depth < 1 {
                    return Err("a conversion with nothing to convert".into());
                }
                let value = b.depth - 1;
                let empty = b.string("")?;
                let scratch = b.depth;
                let sr = b.reg(scratch)?;
                b.code.push(op::LDA_STR);
                b.code.extend(empty.to_le_bytes());
                b.code.push(op::STA);
                b.code.push(sr);
                let vr = b.reg(value)?;
                b.code.push(op::LDA);
                b.code.push(vr);
                b.add_reg(scratch)?;
                // Back where the value was; the depth never moved.
                b.depth = value;
                b.push_acc()?;
            }
            Op::PrintLine => {
                if b.depth < 1 {
                    return Err("a print with nothing to print".into());
                }
                let value = b.depth - 1;
                let name = b.string("print")?;
                let load = b.next_slot()?;
                b.code.push(op::TRYLDGLOBALBYNAME);
                b.code.push(load);
                b.code.extend(name.to_le_bytes());
                // `tryldglobalbyname` leaves the callee in the accumulator,
                // which is exactly where `callarg1` wants it - so unlike the
                // JVM and CPython there is nothing to reorder.
                let call = b.next_slot()?;
                let vr = b.reg(value)?;
                b.code.push(op::CALLARG1);
                b.code.push(call);
                b.code.push(vr);
                b.depth = value;
            }
            Op::Return => b.code.push(op::RETURN_UNDEFINED),
            // A CALL TO A FUNCTION OF THIS UNIT, AND NO REORDERING AT ALL.
            //
            // THE ARGUMENTS ARE ALREADY WHERE THE INSTRUCTION WANTS THEM. The
            // operand stack lives in registers 0 upwards, so the top `args`
            // of it are a contiguous run in order - which is exactly what a
            // `callargs` or a `callrange` takes. `definefunc` then leaves the
            // callee in the ACCUMULATOR, which is where the call looks for
            // it. CPython has to park and reload every argument to get the
            // callable underneath them, and the JVM has to push the callee
            // first; this machine needs neither.
            //
            // A CLOSURE PER CALL SITE AND NOT A GLOBAL BOUND ONCE. `es2abc`
            // writes a `definefunc` followed by a `sttoglobalrecord` for a
            // top-level `function`, and then a `tryldglobalbyname` at each
            // call. That is two instructions more in total and a name in the
            // global record - which is a thing another program could see. A
            // call inside this unit does not need the name to exist, so it
            // is not made to.
            Op::CallHere { name, args } => {
                if b.depth < *args as u32 {
                    return Err(format!(
                        "`{name}` is called with {args} argument(s) and only {} are on the stack",
                        b.depth
                    ));
                }
                let (which, declared) = where_of
                    .get(name)
                    .ok_or_else(|| format!("`{name}` is not a function of this unit"))?;
                if declared != args {
                    return Err(format!(
                        "`{name}` declares {declared} parameter(s) and is called with {args}"
                    ));
                }
                let id = b.method_id(*which)?;
                let argc = u8::try_from(*args).map_err(|_| {
                    format!("`{name}` is called with {args} arguments, and the count is one byte")
                })?;
                let slot = b.next_slot()?;
                b.code.push(op::DEFINEFUNC);
                b.code.push(slot);
                b.code.extend(id.to_le_bytes());
                b.code.push(argc);
                let first = b.depth - *args as u32;
                let call = b.next_slot()?;
                match *args {
                    0 => {
                        b.code.push(op::CALLARG0);
                        b.code.push(call);
                    }
                    1 => {
                        let v = b.reg(first)?;
                        b.code.push(op::CALLARG1);
                        b.code.push(call);
                        b.code.push(v);
                    }
                    2 => {
                        let a = b.reg(first)?;
                        let c = b.reg(first + 1)?;
                        b.code.push(op::CALLARGS2);
                        b.code.push(call);
                        b.code.push(a);
                        b.code.push(c);
                    }
                    3 => {
                        let a = b.reg(first)?;
                        let c = b.reg(first + 1)?;
                        let d = b.reg(first + 2)?;
                        b.code.push(op::CALLARGS3);
                        b.code.push(call);
                        b.code.push(a);
                        b.code.push(c);
                        b.code.push(d);
                    }
                    // FOUR OR MORE OVER THE CONTIGUOUS RUN. The short forms
                    // above are what `es2abc` writes for the counts it has
                    // them for, and this is the general one.
                    _ => {
                        let v = b.reg(first)?;
                        b.code.push(op::CALLRANGE);
                        b.code.push(call);
                        b.code.push(argc);
                        b.code.push(v);
                    }
                }
                // The result replaces the arguments.
                b.depth = first;
                b.push_acc()?;
            }
            // HANDING A VALUE BACK: `return` takes what is in the
            // accumulator, so the top of the stack is loaded into it first.
            Op::ReturnValue => {
                if b.depth < 1 {
                    return Err("a return with no value to hand back".into());
                }
                let top = b.depth - 1;
                let v = b.reg(top)?;
                b.code.push(op::LDA);
                b.code.push(v);
                b.code.push(op::RETURN);
                b.depth = top;
            }
            // A SOURCE LINE IS DROPPED HERE, and that is the honest
            // answer rather than a gap: the Ark record this writes holds
            // methods and nothing else - no debug information and no line
            // number program - so there is nowhere to put one. The marker
            // says where the source was; it does not say the container has
            // to hold it.
            // A TRY BLOCK IN THE CODE ITEM, AND NO INSTRUCTION AT ALL. Ark is
            // the third machine to express a handler as a range beside the
            // code rather than as an instruction in it - `start_pc`, a
            // length, and a catch list with a type, an address and a SIZE.
            // The size is this machine's own requirement: the JVM and CPython
            // both name only where a handler begins.
            //
            // THE EXCEPTION ARRIVES IN THE ACCUMULATOR, which is what
            // `es2abc` relies on when it writes `sta` as a catch block's first
            // instruction for `catch (e)`. Nothing here reads it - the form
            // has no kind for it - and nothing here has to preserve it
            // either, because every operation in this writer loads what it
            // needs into the accumulator before using it.
            Op::Try { body: guarded, caught, handler } => {
                if *caught == crate::lowering::Caught::DivideByZero {
                    return Err("this machine has no division by zero to \
catch. Ark runs JavaScript's arithmetic, where `7 / 0` is `Infinity` and \
nothing is raised - so a catch for it would be a handler the runtime can \
never enter, and writing one would be claiming a program works here that \
does nothing at all. The two machines that do raise are the JVM and CPython"
                        .into());
                }
                let start = b.depth;
                let from = b.code.len();
                emit(guarded, b, locals, where_of)?;
                let to = b.code.len();
                if to == from {
                    return Err("a try block of zero length guards no \
instruction, so nothing in it could throw"
                        .into());
                }
                let over = b.jump(op::JMP_IMM16);
                let handler_at = b.code.len();
                b.depth = start;
                emit(handler, b, locals, where_of)?;
                let handler_end = b.code.len();
                b.land(over)?;
                b.depth = start;
                let far = |n: usize| {
                    u32::try_from(n).expect("a body this writer produced is \
shorter than four gigabytes")
                };
                b.try_blocks.push(abc::TryBlock {
                    start_pc: far(from),
                    length: far(to - from),
                    // `type_idx` ZERO IS THE CATCH-ALL, which is this
                    // container's own convention and the reason a typed catch
                    // is refused above rather than approximated: a nonzero
                    // index names an entry in the CLASS region index, and
                    // this writer builds no classes to put there.
                    catches: vec![abc::CatchBlock {
                        type_idx: 0,
                        handler_pc: far(handler_at),
                        code_size: far(handler_end - handler_at),
                    }],
                });
            }
            // `new Error(message)` AND THEN `throw`, AND THE REGISTERS HAVE TO
            // BE CONSECUTIVE. `newobjrange` names a RUN of registers - the
            // constructor and then its arguments - so the message cannot stay
            // where the stack left it: it is copied up one, the constructor
            // goes in the register below it, and the run starts there.
            //
            // THE MESSAGE IS COPIED BEFORE THE CONSTRUCTOR IS LOADED, which
            // is not an ordering preference: `tryldglobalbyname` leaves its
            // answer in the accumulator, and the copy goes through the
            // accumulator too. The other order loses one of them.
            Op::Throw => {
                if b.depth < 1 {
                    return Err("a throw with no message on the stack".into());
                }
                let msg = b.depth - 1;
                let at = b.depth;
                let msg_reg = b.reg(msg)?;
                let ctor_reg = b.reg(at)?;
                let arg_reg = b.reg(at + 1)?;
                b.code.push(op::LDA);
                b.code.push(msg_reg);
                b.code.push(op::STA);
                b.code.push(arg_reg);
                let slot = b.next_slot()?;
                let name = b.string("Error")?;
                b.code.push(op::TRYLDGLOBALBYNAME);
                b.code.push(slot);
                b.code.extend(name.to_le_bytes());
                b.code.push(op::STA);
                b.code.push(ctor_reg);
                let make = b.next_slot()?;
                b.code.push(op::NEWOBJRANGE);
                b.code.push(make);
                // TWO: THE CONSTRUCTOR AND THE ONE ARGUMENT. The count
                // includes the constructor, so one here would build an
                // `Error` with no message.
                b.code.push(2);
                b.code.push(ctor_reg);
                // THE PREFIX AND THEN THE INSTRUCTION. Nine members of this
                // family share the first byte.
                b.code.push(op::THROW_PREFIX);
                b.code.push(op::THROW);
                b.depth = msg;
            }
            Op::Line(_) => {}
            // A CLASS IS A CONSTRUCTOR AND A SHAPE - G-46.
            //
            // THE WHOLE SEQUENCE IS THE REAL COMPILER'S, instruction for
            // instruction, read off `es2abc --dump-assembly` on the gap
            // register's own programme. The `ldobjbyname prototype` and the
            // `lda` after it look inert - the property is read and thrown
            // away - and they are written anyway, because nothing on this
            // host can RUN an `.abc` to find out whether the class is
            // finished by that read. A sequence the shipping compiler writes
            // is known to load; one with two instructions taken out of it is
            // a guess, and this row is about containers that are accepted and
            // broken.
            Op::DefineClass { name, fields } => {
                let vc = *b.classes.get(name).ok_or_else(|| {
                    format!("`class {name}` got no register, which is this encoder's own bug")
                })?;
                let vc = b.reg(vc)?;
                // THE CONSTRUCTOR FIRST, because the instruction that defines
                // the class names it.
                let which = where_of.len() + b.ctors.len();
                let ctor = constructor(name, fields, b)?;
                b.ctors.push(ctor);
                let method = b.method_id(which)?;
                // THE SHAPE, WHICH IS THE SAME TWO ELEMENTS FOR EVERY CLASS.
                // Measured: `es2abc` writes `num = 2` and one tagged integer
                // zero for a class with no fields, one field or two. The
                // fields are not in here - they are in the constructor.
                let literal = b.literal_id(abc::LiteralArray {
                    literals: vec![abc::Literal::Integer(0)],
                })?;
                let proto = b.string("prototype")?;
                let s1 = b.next_slot()?;
                let s2 = b.next_slot()?;
                b.code.push(op::LDHOLE);
                b.code.push(op::STA);
                b.code.push(vc);
                b.code.push(op::DEFINECLASSWITHBUFFER);
                b.code.push(s1);
                b.code.extend(method.to_le_bytes());
                b.code.extend(literal.to_le_bytes());
                // The argument count of the constructor, which is none.
                b.code.extend(0u16.to_le_bytes());
                b.code.push(vc);
                b.code.push(op::STA);
                b.code.push(vc);
                b.code.push(op::LDOBJBYNAME);
                b.code.push(s2);
                b.code.extend(proto.to_le_bytes());
                b.code.push(op::LDA);
                b.code.push(vc);
            }
            // `new R()` - THE CLASS IS THE WHOLE ARGUMENT RANGE. `newobjrange
            // slot, 1, v` builds an instance of what `v` holds and takes no
            // constructor arguments, so the range is one register long.
            //
            // THROUGH A SCRATCH REGISTER AND NOT THE CLASS'S OWN, so that a
            // second `new R()` still finds the class where it left it. The
            // real compiler writes `mov` for this move; this writes `lda`
            // and `sta`, because `mov`'s four-bit register form cannot name a
            // register above v15 and these two can name any of 256.
            Op::NewObjectInto { class, local } => {
                let vc = *b.classes.get(class).ok_or_else(|| {
                    format!("`new {class}` names a class this body does not declare")
                })?;
                let vc = b.reg(vc)?;
                let vl = *locals.get(local).ok_or_else(|| {
                    format!("`{local}` got no register, which is this encoder's own bug")
                })?;
                let vl = b.reg(vl)?;
                let scratch = b.reg(b.depth)?;
                let slot = b.next_slot()?;
                b.code.push(op::LDA);
                b.code.push(vc);
                b.code.push(op::STA);
                b.code.push(scratch);
                b.code.push(op::NEWOBJRANGE);
                b.code.push(slot);
                b.code.push(1);
                b.code.push(scratch);
                b.code.push(op::STA);
                b.code.push(vl);
            }
            // `r.v` - ONE INSTRUCTION, because the object is in a register.
            Op::LoadFieldOf { object, field } => {
                let vo = *locals.get(object).ok_or_else(|| {
                    format!("`{object}.{field}` reads from `{object}`, which got no register")
                })?;
                let vo = b.reg(vo)?;
                let name = b.string(field)?;
                let slot = b.next_slot()?;
                b.code.push(op::LDA);
                b.code.push(vo);
                b.code.push(op::LDOBJBYNAME);
                b.code.push(slot);
                b.code.extend(name.to_le_bytes());
                b.push_acc()?;
            }
        }
    }
    Ok(())
}

/// The constructor a `class` with constant field values needs - G-46.
///
/// WRITTEN HERE AND NOT BY A FRONT END, because there is nothing to decide:
/// every field's value is a constant on the page, so the body is one load and
/// one `stobjbyname` per field and then `this` back. Measured against the
/// real compiler's own: for `class R { v: number = 7 }` it writes `ldai 0x7;
/// stobjbyname 0x0, v, a2; lda a2; return`, and this writes the same.
///
/// `a2` IS `this`, AND IT IS REGISTER 2. An ECMAScript method is handed the
/// function object, the new target and `this` before anything the program
/// wrote, and the arguments live at `num_vregs` upwards - so a constructor
/// with no frame registers of its own finds `this` at v2. Getting that number
/// wrong writes the fields onto the function object instead, and every read
/// of them afterwards is `undefined`.
fn constructor(
    name: &str,
    fields: &[(String, crate::lowering::Lit)],
    b: &mut Builder,
) -> Result<Body, String> {
    use crate::lowering::Lit;
    const THIS: u8 = 2;
    let mut code: Vec<u8> = Vec::new();
    // ITS OWN SLOT NUMBERING, which is what the format wants: the slots of a
    // method index that method's own cache, and the real compiler's
    // constructor starts at zero while the entry it sits beside is already
    // past ten.
    let mut slot: u32 = 0;
    for (field, value) in fields {
        match value {
            Lit::Int(v) => {
                code.push(op::LDAI);
                code.extend(v.to_le_bytes());
            }
            Lit::Float(v) => {
                code.push(op::FLDAI);
                code.extend(v.to_bits().to_le_bytes());
            }
            Lit::Str(s) => {
                let i = b.string(s)?;
                code.push(op::LDA_STR);
                code.extend(i.to_le_bytes());
            }
        }
        let id = b.string(field)?;
        if slot > 0xff {
            return Err(format!(
                "`class {name}` has more than 256 fields, and the inline-cache \
slot of a `stobjbyname` is one byte"
            ));
        }
        code.push(op::STOBJBYNAME);
        code.push(slot as u8);
        code.extend(id.to_le_bytes());
        code.push(THIS);
        slot += 1;
    }
    // A CONSTRUCTOR HANDS BACK `this`, which is what the machine expects of
    // one: `returnundefined` here would make `new R()` undefined.
    code.push(op::LDA);
    code.push(THIS);
    code.push(op::RETURN);
    Ok(Body {
        // THE NAME THE REAL COMPILER GIVES IT, so that a disassembly of our
        // file and of its own read alike. It is a method of `L_GLOBAL;` here
        // and the leading dot `es2abc` prints is the record qualification its
        // dumper adds, not part of the name.
        name: format!("#~{name}=#{name}"),
        params: 0,
        code,
        // NO FRAME REGISTERS, which is what puts `this` at v2.
        registers: 0,
        try_blocks: Vec::new(),
    })
}

/// The whole `.abc`, with the encoded body in its global record.
pub fn file(program: &StackProgram) -> Result<abc::AbcFile, String> {
    let e = encode(program)?;
    // THE ENTRY FIRST AND THE FUNCTIONS AFTER IT, in the order `encode`
    // numbered them: a `definefunc` id resolves to a method ITEM, so the
    // record's order IS the numbering and the two cannot be written apart.
    let mut methods = vec![method("func_main_0", e.registers, 0, e.code, e.try_blocks)];
    for f in e.functions {
        methods.push(method(&f.name, f.registers, f.params, f.code, f.try_blocks));
    }
    Ok(abc::AbcFile {
        version: abc::VERSION_24,
        records: vec![abc::Record {
            name: "L_GLOBAL;".into(),
            access_flags: 1,
            source_lang: abc::lang::ECMASCRIPT,
            methods,
            fields: Vec::new(),
            annotations: Vec::new(),
            source_file: None,
        }],
        literal_arrays: e.literal_arrays,
        region: e.region,
    })
}

/// One method item, with the argument count the format wants.
fn method(
    name: &str,
    registers: u32,
    params: usize,
    code: Vec<u8>,
    try_blocks: Vec<abc::TryBlock>,
) -> Method {
    Method {
        name: name.to_string(),
        access_flags: 264,
        num_vregs: registers,
        // AN ECMASCRIPT METHOD TAKES THREE BEFORE ANYTHING THE PROGRAM WROTE
        // - the function object, the new target and `this` - and `num_vregs`
        // and `num_args` are counted separately by the format. The frame puts
        // the arguments above the registers, which is why `body` has to know
        // the register count before it can name a parameter.
        num_args: 3 + params as u32,
        code,
        try_blocks,
        debug: None,
        annotations: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THE ADDITION IS IN THE BODY AND THE ANSWER IS NOT A STRING.
    ///
    /// `crate::abc` already writes a file whose body prints `librarian 7`
    /// from a constant somebody typed in. This has to compute it.
    #[test]
    fn the_addition_is_emitted_and_the_answer_is_not_a_constant() {
        let e = encode(&StackProgram::demo("m")).expect("encodes");
        assert!(e.code.contains(&op::ADD2), "no addition: {:02x?}", e.code);
        assert!(e.code.contains(&op::LDAI), "nothing is loaded as a number");
        assert!(
            !e.strings().iter().any(|s| s.contains('7')),
            "the answer is a string constant: {:?}",
            e.strings()
        );
        assert!(e.strings().iter().any(|s| *s == "librarian "));
        assert!(e.strings().iter().any(|s| *s == "print"));
    }

    /// THE REGISTER IS THE LEFT OPERAND, measured off a real file.
    ///
    /// The other way round gives `7librarian ` for the gate's program, which
    /// prints and is wrong - the kind of defect a container check cannot see.
    #[test]
    fn the_accumulator_holds_the_right_operand() {
        // Str, Int, Int, AddInt: the two integers are v1 and v2, and the
        // addition loads v2 into the accumulator and names v1.
        let p = StackProgram {
            name: "m".into(),
            ops: vec![Op::Int(3), Op::Int(4), Op::AddInt, Op::IntToStr, Op::PrintLine],
            functions: Vec::new(),
        };
        let e = encode(&p).expect("encodes");
        let at = e
            .code
            .windows(2)
            .position(|w| w[0] == op::LDA && w[1] == 1)
            .expect("the top of the stack is loaded");
        assert_eq!(e.code[at + 2], op::ADD2, "{:02x?}", e.code);
        assert_eq!(e.code[at + 4], 0, "and the one below it is the register");
    }

    /// A conversion that quietly does nothing is a form whose operations do
    /// not mean what they say, even where the result would be the same.
    ///
    /// THE CONTROL CHANGED WHEN `encode` STARTED CALLING `check`. It used to
    /// be the same program with the `IntToStr` taken out - and that program
    /// is now REFUSED, by name, because a `PrintLine` over a number is not a
    /// program this form holds. So the control is a program that prints a
    /// string it already had, and the first assertion below is the refusal
    /// itself: the form got stronger and the test says where.
    #[test]
    fn converting_an_integer_emits_an_instruction() {
        let why = encode(&StackProgram {
            name: "m".into(),
            ops: vec![Op::Int(7), Op::PrintLine],
            functions: Vec::new(),
        })
        .err()
        .expect("a number is not a string");
        assert!(why.contains("wants a string"), "{why}");
        let plain = encode(&StackProgram {
            name: "m".into(),
            ops: vec![Op::Str("7".into()), Op::PrintLine],
            functions: Vec::new(),
        })
        .expect("encodes");
        let converted = encode(&StackProgram {
            name: "m".into(),
            ops: vec![Op::Int(7), Op::IntToStr, Op::PrintLine],
            functions: Vec::new(),
        })
        .expect("encodes");
        assert!(
            converted.code.len() > plain.code.len(),
            "the conversion emitted nothing"
        );
        assert!(converted.strings().iter().any(|s| s.is_empty()));
    }

    /// Every cacheable site needs its own slot; two sites sharing one is a
    /// cache that answers for the wrong instruction.
    #[test]
    fn each_cacheable_site_gets_its_own_slot() {
        let e = encode(&StackProgram::demo("m")).expect("encodes");
        let mut slots = Vec::new();
        let mut i = 0;
        while i < e.code.len() {
            match e.code[i] {
                op::ADD2 => {
                    slots.push(e.code[i + 1]);
                    i += 3;
                }
                op::CALLARG1 => {
                    slots.push(e.code[i + 1]);
                    i += 3;
                }
                op::TRYLDGLOBALBYNAME => {
                    slots.push(e.code[i + 1]);
                    i += 4;
                }
                op::LDAI => i += 5,
                op::LDA_STR => i += 3,
                op::LDA | op::STA => i += 2,
                _ => i += 1,
            }
        }
        let mut sorted = slots.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), slots.len(), "two sites share a slot: {slots:?}");
        assert!(slots.len() >= 3, "the demo has at least three: {slots:?}");
    }

    /// Every instruction boundary in a body, walked the way the virtual
    /// machine walks it. A jump that does not land on one of these is a jump
    /// into the middle of an instruction.
    fn boundaries(code: &[u8]) -> Vec<usize> {
        let mut at = Vec::new();
        let mut i = 0usize;
        while i < code.len() {
            at.push(i);
            i += match code[i] {
                op::LDAI => 5,
                op::TRYLDGLOBALBYNAME => 4,
                op::ADD2 | op::SUB2 | op::MUL2 | op::DIV2 | op::MOD2 | op::EQ => 3,
                op::CALLARG1 => 3,
                op::LDA_STR => 3,
                op::JMP_IMM16 | op::JEQZ_IMM16 => 3,
                op::LDA | op::STA | op::CALLARG0 => 2,
                op::RETURN_UNDEFINED => 1,
                other => panic!("unknown opcode {other:#04x} at {i} in {code:02x?}"),
            };
        }
        assert_eq!(i, code.len(), "the body ends inside an instruction");
        at
    }

    /// THE OFFSET IS FROM THE JUMP'S OWN ADDRESS, which the disassembler is
    /// what settled - and being out by the instruction's own length lands in
    /// the middle of the next one.
    #[test]
    fn a_branch_lands_on_an_instruction_and_not_inside_one() {
        let p = StackProgram {
            name: "m".into(),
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
        let e = encode(&p).expect("encodes");
        let at = boundaries(&e.code);
        assert!(e.code.contains(&op::EQ), "no comparison: {:02x?}", e.code);

        let j = at
            .iter()
            .copied()
            .find(|&i| e.code[i] == op::JEQZ_IMM16)
            .expect("the conditional jump");
        let off = i16::from_le_bytes([e.code[j + 1], e.code[j + 2]]) as i64;
        let target = (j as i64 + off) as usize;
        assert!(
            at.contains(&target),
            "the jump lands inside an instruction: {:02x?}",
            e.code
        );
        assert_eq!(
            e.code[target - 3],
            op::JMP_IMM16,
            "the else arm does not start after the then arm's jump"
        );

        let j = at
            .iter()
            .copied()
            .find(|&i| e.code[i] == op::JMP_IMM16)
            .expect("the unconditional jump");
        let off = i16::from_le_bytes([e.code[j + 1], e.code[j + 2]]) as i64;
        let target = (j as i64 + off) as usize;
        assert!(at.contains(&target), "{:02x?}", e.code);
        assert_eq!(e.code[target], op::RETURN_UNDEFINED, "{:02x?}", e.code);
    }

    /// A local first stored INSIDE an arm still gets a register, and it is
    /// above the operand stack like every other one.
    #[test]
    fn a_local_inside_a_branch_gets_a_register_of_its_own() {
        let p = StackProgram {
            name: "m".into(),
            ops: vec![
                Op::Int(1),
                Op::If {
                    then: vec![Op::Int(7), Op::Store("n".into())],
                    otherwise: vec![Op::Int(8), Op::Store("n".into())],
                },
                Op::Load("n".into()),
                Op::IntToStr,
                Op::PrintLine,
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let e = encode(&p).expect("encodes");
        boundaries(&e.code);
        let depth = p.depth().expect("balances");
        assert!(
            e.registers as usize > depth,
            "the local shares the operand stack's registers"
        );
    }

    #[test]
    fn the_body_ends_by_returning() {
        let e = encode(&StackProgram {
            name: "m".into(),
            ops: vec![Op::Str("x".into()), Op::PrintLine],
            functions: Vec::new(),
        })
        .expect("encodes");
        assert_eq!(*e.code.last().expect("bytes"), op::RETURN_UNDEFINED);
    }

    #[test]
    fn the_file_carries_the_strings_the_body_indexes() {
        let f = file(&StackProgram::demo("m")).expect("a file");
        let bytes = f.write().expect("writes");
        assert_eq!(&bytes[..5], b"PANDA");
        assert!(f.region.len() >= 3);
    }

    /// A TRY BLOCK IN THE CODE ITEM, AND A REFUSAL FOR THE KIND THIS MACHINE
    /// HAS NOT GOT. Ark runs JavaScript's arithmetic: `7 / 0` is `Infinity`
    /// and nothing is raised, so a handler for the arithmetic fault could
    /// never be entered - and writing one would claim a program works here
    /// that does nothing at all.
    #[test]
    fn a_try_writes_a_block_and_the_arithmetic_kind_is_refused_by_name() {
        use crate::lowering::Caught;
        let arithmetic = StackProgram {
            name: "m".into(),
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
        let why = encode(&arithmetic)
            .err()
            .expect("the arithmetic kind is refused on this machine");
        assert!(
            why.contains("Infinity"),
            "the refusal does not say what this machine does instead: {why:?}"
        );

        let thrown = StackProgram {
            name: "m".into(),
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
        let e = encode(&thrown).expect("a throw and a catch-all encode");
        assert_eq!(e.try_blocks.len(), 1, "one `try`, one block");
        let t = &e.try_blocks[0];
        assert!(t.length > 0, "the guarded range is empty");
        assert_eq!(t.catches.len(), 1);
        assert_eq!(
            t.catches[0].type_idx, 0,
            "a nonzero type index names an entry in the class region index, \
and this writer builds no classes to put there"
        );
        assert!(
            t.catches[0].handler_pc >= t.start_pc + t.length,
            "the handler is inside the range it handles, so a raise in the \
handler would be caught by the same block and loop"
        );
        assert!(
            t.catches[0].code_size > 0,
            "the handler is zero bytes long - this container names a SIZE \
and not just an address, which is the one thing it wants that the other two \
machines do not"
        );

        // AND THE RAISE BUILDS AN OBJECT. `newobjrange` is what tells a real
        // `Error` from the bytes that printed the right answer while throwing
        // `null`: see the opcode's own note.
        assert!(
            e.code.contains(&op::NEWOBJRANGE),
            "nothing in the body constructs anything, so what it throws \
carries no message: {:02x?}",
            e.code
        );
        assert!(
            e.code
                .windows(2)
                .any(|w| w == [op::THROW_PREFIX, op::THROW]),
            "no prefixed `throw` in the body"
        );
        assert!(
            e.strings().iter().any(|s| *s == "Error"),
            "the constructor is not looked up by name, so nothing says which \
class is built"
        );
    }

}
