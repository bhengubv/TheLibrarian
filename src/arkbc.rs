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
    /// Call the accumulator with no arguments.
    ///
    /// `callarg1` above is 0x2a and this is the entry before it. CONFIRMED BY
    /// RUNNING, like `sub2` and its three: there is no `es2abc` on this
    /// machine to read the number out of, and the real virtual machine is
    /// here - a wrong opcode does not produce 107 from 100 and 7.
    pub const CALLARG0: u8 = 0x29;
    /// Return with no value.
    pub const RETURN_UNDEFINED: u8 = 0x65;
}

/// What the encoder produced: the body, the strings it refers to, and how
/// many registers it used.
pub struct Encoded {
    /// The instructions.
    pub code: Vec<u8>,
    /// The strings, in the order a `lda.str` or `tryldglobalbyname` operand
    /// indexes them. This is the method-string-literal region index, and the
    /// operands are POSITIONS in it rather than file offsets.
    pub strings: Vec<String>,
    /// How many registers the body uses.
    pub registers: u32,
}

/// A body being built.
struct Builder {
    code: Vec<u8>,
    strings: Vec<String>,
    /// How many operands are live, which is also the next free register.
    depth: u32,
    /// The highest register touched, plus one.
    registers: u32,
    /// The next inline-cache slot. Every site that can be specialised needs
    /// its own, and the control's run from zero upwards across the function.
    slot: u32,
}

impl Builder {
    fn new() -> Builder {
        Builder {
            code: Vec::new(),
            strings: Vec::new(),
            depth: 0,
            registers: 0,
            slot: 0,
        }
    }

    /// The index of a string in the region index, adding it if it is new.
    fn string(&mut self, s: &str) -> Result<u16, String> {
        if let Some(i) = self.strings.iter().position(|x| x == s) {
            return Ok(i as u16);
        }
        let at = self.strings.len();
        if at > u16::MAX as usize {
            return Err("more than 65,535 strings, and the operand is two bytes".into());
        }
        self.strings.push(s.to_string());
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
        self.registers = self.registers.max(n + 1);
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
    // The form's own arithmetic first, so a program that cannot balance does
    // not become a register count the runtime trusts.
    let depth = program.depth()?;

    let mut b = Builder::new();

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
    for o in program.every() {
        if let Op::Store(name) | Op::Load(name) = o {
            if !locals.contains_key(name) {
                let at = depth as u32 + locals.len() as u32;
                locals.insert(name.clone(), at);
            }
        }
    }

    emit(&program.ops, &mut b, &locals)?;

    if !matches!(program.ops.last(), Some(Op::Return)) {
        b.code.push(op::RETURN_UNDEFINED);
    }

    Ok(Encoded {
        code: b.code,
        strings: b.strings,
        registers: b.registers,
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
            Op::AddInt | Op::Concat => {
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
            | Op::ShlInt => {
                if b.depth < 2 {
                    return Err(format!("{o:?} with fewer than two operands"));
                }
                let opcode = match o {
                    Op::SubInt => op::SUB2,
                    Op::MulInt => op::MUL2,
                    Op::DivInt => op::DIV2,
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
                emit(rhs, b, locals)?;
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
                emit(then, b, locals)?;
                let over_else = b.jump(op::JMP_IMM16);
                b.land(over_then)?;
                // THE SECOND ARM STARTS WHERE THE FIRST ONE DID. Both leave
                // the stack as they found it - `depth` refuses a program
                // where they do not - so this is putting the writer back
                // rather than guessing.
                b.depth = start;
                emit(otherwise, b, locals)?;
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
                emit(cond, b, locals)?;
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
                emit(body, b, locals)?;
                let back = b.jump(op::JMP_IMM16);
                b.land_at(back, top)?;
                b.land(out)?;
                b.depth = start;
            }
            // THE TOP OF THE STACK MOVES INTO THE LOCAL'S REGISTER. Two
            // instructions and not one: Ark has no register-to-register move,
            // so the value goes through the accumulator.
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
            Op::IntToStr => {
                // `"" + value`, which is the language's own conversion and
                // the same instruction the concatenation uses.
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
        }
    }
    Ok(())
}

/// The whole `.abc`, with the encoded body in its global record.
pub fn file(program: &StackProgram) -> Result<abc::AbcFile, String> {
    let e = encode(program)?;
    Ok(abc::AbcFile {
        version: abc::VERSION_24,
        records: vec![abc::Record {
            name: "L_GLOBAL;".into(),
            access_flags: 1,
            source_lang: abc::lang::ECMASCRIPT,
            methods: vec![Method {
                name: "func_main_0".into(),
                access_flags: 264,
                num_vregs: e.registers,
                // An ECMAScript entry point takes three, and they are not the
                // registers above: `num_vregs` and `num_args` are counted
                // separately by the format.
                num_args: 3,
                code: e.code,
                try_blocks: Vec::new(),
                debug: None,
                annotations: Vec::new(),
            }],
            fields: Vec::new(),
            annotations: Vec::new(),
            source_file: None,
        }],
        literal_arrays: Vec::new(),
        string_literals: e.strings,
    })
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
            !e.strings.iter().any(|s| s.contains('7')),
            "the answer is a string constant: {:?}",
            e.strings
        );
        assert!(e.strings.iter().any(|s| s == "librarian "));
        assert!(e.strings.iter().any(|s| s == "print"));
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
    #[test]
    fn converting_an_integer_emits_an_instruction() {
        let plain = encode(&StackProgram {
            name: "m".into(),
            ops: vec![Op::Int(7), Op::PrintLine],
        })
        .expect("encodes");
        let converted = encode(&StackProgram {
            name: "m".into(),
            ops: vec![Op::Int(7), Op::IntToStr, Op::PrintLine],
        })
        .expect("encodes");
        assert!(
            converted.code.len() > plain.code.len(),
            "the conversion emitted nothing"
        );
        assert!(converted.strings.iter().any(|s| s.is_empty()));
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
        })
        .expect("encodes");
        assert_eq!(*e.code.last().expect("bytes"), op::RETURN_UNDEFINED);
    }

    #[test]
    fn the_file_carries_the_strings_the_body_indexes() {
        let f = file(&StackProgram::demo("m")).expect("a file");
        let bytes = f.write().expect("writes");
        assert_eq!(&bytes[..5], b"PANDA");
        assert!(f.string_literals.len() >= 3);
    }
}
