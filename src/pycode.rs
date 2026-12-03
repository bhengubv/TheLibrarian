//! CPython bytecode, encoded from the stack form.
//!
//! [`crate::emitter::VmBytecode`]'s implementation for Python. The container
//! is [`crate::pyc`]; this is the part that produces the instructions to put
//! in it.
//!
//! ## Measured, not remembered
//!
//! Every opcode number, and every inline-cache width, was read out of the
//! interpreter on this machine - `opcode.opmap` and
//! `opcode._inline_cache_entries` - rather than written from memory of a
//! mnemonic table. [`crate::pyc`] says why in as many words: a wrong code
//! object does not read wrong, it crashes the interpreter, and
//! `marshal.loads` validates nothing.
//!
//! The numbers below are CPython **3.12**. They are not stable across
//! releases - `RETURN_CONST` did not exist before 3.12 and the cache widths
//! moved in 3.11 - so they travel with [`crate::pyc::Layout`]'s limit rather
//! than pretending to be the format.
//!
//! ## An inline cache is part of the instruction
//!
//! From 3.11 an instruction may be followed by cache entries: two bytes
//! each, written as zeros, which the interpreter overwrites as it
//! specialises. They are not optional padding. `CALL` has three and
//! `BINARY_OP` has one, so a `CALL` is eight bytes and not two, and an
//! encoder that leaves them out produces a code object whose every
//! subsequent instruction is read from the middle of the one before.
//!
//! ## Why a call needs a temporary
//!
//! CPython calls with `[NULL, callable, args...]` on the stack, so the
//! callable has to be UNDER its argument - and in a stack form the argument
//! is already on top with nothing beneath it. The JVM solves the same problem
//! with `swap`; CPython's `SWAP` cannot rotate three values, so this does
//! what a real compiler does when it must reorder: stores the value in a
//! temporary, pushes the callable, and loads it back.
//!
//! ## This encoder does not fold
//!
//! Asked to compile `print("librarian " + str(3 + 4))`, CPython emits
//! `LOAD_CONST 7`: it does the addition at compile time. This emits the
//! addition. That is not an oversight - `tools/emitter.sh` exists to tell an
//! emitter from a container holding a constant somebody typed in, and an
//! encoder that folded the gate's program would leave nothing for the
//! interpreter to compute.

use crate::lowering::{Op, StackProgram};
use crate::pyc::{CodeObject, Const};

/// The opcodes this encoder emits, read from `opcode.opmap` on CPython 3.12.
pub mod op {
    /// Starts every code object from 3.11. Its absence is not a crash; its
    /// absence is the interpreter reading the first real instruction as a
    /// resume and skipping it.
    pub const RESUME: u8 = 151;
    /// Push `co_consts[arg]`.
    pub const LOAD_CONST: u8 = 100;
    /// Pop and bind `co_names[arg]` in the module's namespace.
    pub const STORE_NAME: u8 = 90;
    /// Push whatever `co_names[arg]` is bound to.
    pub const LOAD_NAME: u8 = 101;
    /// Push NULL, which is what sits under a callable that has no `self`.
    pub const PUSH_NULL: u8 = 2;
    /// Call with `arg` positional arguments.
    pub const CALL: u8 = 171;
    /// A binary operator; the argument selects which.
    pub const BINARY_OP: u8 = 122;
    /// Discard the top of the stack.
    pub const POP_TOP: u8 = 1;
    /// Return `co_consts[arg]`. New in 3.12.
    pub const RETURN_CONST: u8 = 121;
    /// Compare the top two values; the argument says how.
    pub const COMPARE_OP: u8 = 107;
    /// Pop the top value and jump forward if it is false.
    pub const POP_JUMP_IF_FALSE: u8 = 114;
    /// Jump forward.
    pub const JUMP_FORWARD: u8 = 110;
    /// Jump backwards, and check for interrupts on the way.
    ///
    /// READ OUT OF THE INTERPRETER LIKE THE REST - `opcode.opmap` on CPython
    /// 3.12.3 gives 140, and `opcode._inline_cache_entries` gives it none.
    /// There is a 134 next to it called `JUMP_BACKWARD_NO_INTERRUPT`, which
    /// is NOT this one: it is what the interpreter uses where a signal must
    /// not be delivered, and a loop written with it cannot be interrupted
    /// with a keystroke. A program that spins would then be unkillable, so
    /// the one with the check is the one a loop gets.
    pub const JUMP_BACKWARD: u8 = 140;

    /// What `COMPARE_OP` carries for `==`.
    ///
    /// READ OFF A REAL COMPILE AND NOT WORKED OUT. `cmp_op` has `==` third,
    /// so `2 << 4` is 32 - and CPython 3.12 emits **40**. The low four bits
    /// are a hint for the specialising interpreter, which the general
    /// implementation shifts away; copying what the compiler writes is right
    /// either way, and arithmetic on the table is right only by accident.
    pub const CMP_EQUAL: u8 = 40;

    /// What `COMPARE_OP` carries for `<`.
    ///
    /// READ OFF THE SAME INTERPRETER AND NOT DERIVED FROM THE ONE ABOVE.
    /// `<` is FIRST in `cmp_op`, so the arithmetic that got 32 for `==`
    /// gets 0 for this - and 3.12.3 emits **2**. The low four bits are the
    /// specialising hint and they are not the same hint for every
    /// comparison, which is why there is no formula here and two measured
    /// numbers instead. Both came from
    /// `dis.get_instructions` over `c = (b == b) + (b < b)` on the
    /// interpreter the probe runs - with `b` a NAME rather than a literal,
    /// because 3.12 folds a comparison of two constants and prints no
    /// instruction to read the operand off.
    pub const CMP_LESS: u8 = 2;

    /// How many inline cache entries follow each instruction, in ENTRIES.
    /// Each entry is two bytes.
    pub const CACHES_CALL: usize = 3;
    /// See [`CACHES_CALL`].
    pub const CACHES_BINARY_OP: usize = 1;
    /// See [`CACHES_CALL`]. Measured, like the rest: a comparison carries one
    /// and the two jumps carry none, so a jump is two bytes and a comparison
    /// is four.
    pub const CACHES_COMPARE_OP: usize = 1;

    /// `NB_ADD`, the first entry of `opcode._nb_ops`. Addition of two ints
    /// and concatenation of two strings are the same instruction.
    pub const NB_ADD: u8 = 0;
    /// The rest of `opcode._nb_ops`, READ OUT OF THE INTERPRETER rather than
    /// remembered: the table is alphabetical by name, so these hold across
    /// 3.11 to 3.14, and the whole list was printed from `opcode._nb_ops` on
    /// this machine before any of them was written here.
    pub const NB_FLOOR_DIVIDE: u8 = 2;
    /// See [`NB_FLOOR_DIVIDE`].
    pub const NB_MULTIPLY: u8 = 5;
    /// See [`NB_FLOOR_DIVIDE`].
    pub const NB_REMAINDER: u8 = 6;
    /// See [`NB_FLOOR_DIVIDE`].
    pub const NB_SUBTRACT: u8 = 10;
    /// See [`NB_SUBTRACT`]. `&`, and the table's SECOND entry - the order is
    /// alphabetical by symbol name rather than anything a reader would guess,
    /// which is the whole reason these are read out of `dis._nb_ops` instead
    /// of counted.
    pub const NB_AND: u8 = 1;
    /// See [`NB_SUBTRACT`]. `|`.
    pub const NB_OR: u8 = 7;
    /// See [`NB_SUBTRACT`]. `<<`.
    pub const NB_LSHIFT: u8 = 3;
}

/// The name the encoder parks a value under when it has to reorder.
///
/// A module-level temporary, so it lands in the module's namespace. Named
/// distinctly rather than `_` because `_` is a name a program may be using.
pub const TEMP: &str = "_librarian_tmp";

/// A code object being built: the bytes, the tables, and the stack depth.
struct Builder {
    code: Vec<u8>,
    consts: Vec<Const>,
    names: Vec<String>,
    depth: i32,
    most: i32,
}

impl Builder {
    fn new() -> Builder {
        Builder {
            code: Vec::new(),
            consts: Vec::new(),
            names: Vec::new(),
            depth: 0,
            most: 0,
        }
    }

    /// One instruction, its argument, and its inline caches.
    ///
    /// `pops` and `pushes` are tracked here rather than counted afterwards,
    /// because `co_stacksize` has to be right and the interpreter does not
    /// check it: too small and the frame is overrun.
    fn emit(&mut self, opcode: u8, arg: u8, caches: usize, pops: i32, pushes: i32) {
        self.code.push(opcode);
        self.code.push(arg);
        for _ in 0..caches {
            self.code.extend([0u8, 0u8]);
        }
        self.depth -= pops;
        self.depth += pushes;
        self.most = self.most.max(self.depth);
    }

    /// The index of a constant, adding it if it is new.
    ///
    /// Deduplicated because an index is what the instruction carries, and two
    /// indices for one value are two things to keep in step.
    fn constant(&mut self, c: Const) -> Result<u8, String> {
        let same = |a: &Const, b: &Const| match (a, b) {
            (Const::Int(x), Const::Int(y)) => x == y,
            (Const::Str(x), Const::Str(y)) => x == y,
            (Const::None, Const::None) => true,
            _ => false,
        };
        if let Some(i) = self.consts.iter().position(|x| same(x, &c)) {
            return Ok(i as u8);
        }
        let at = self.consts.len();
        // An argument is ONE byte. Past 255 an instruction needs EXTENDED_ARG
        // in front of it, which this encoder does not write - so the limit is
        // refused rather than silently truncated to a different constant.
        if at > 0xff {
            return Err("more than 256 constants, which needs EXTENDED_ARG \
and this encoder does not write one. A truncated argument names a different \
constant and the program runs with the wrong value"
                .into());
        }
        self.consts.push(c);
        Ok(at as u8)
    }

    /// The index of a name, adding it if it is new.
    fn name(&mut self, n: &str) -> Result<u8, String> {
        if let Some(i) = self.names.iter().position(|x| x == n) {
            return Ok(i as u8);
        }
        let at = self.names.len();
        if at > 0xff {
            return Err("more than 256 names, which needs EXTENDED_ARG".into());
        }
        self.names.push(n.to_string());
        Ok(at as u8)
    }

    /// Call `callee` with the one value on top of the stack.
    ///
    /// See the module note: CPython wants the callable under its argument, so
    /// the argument is parked and reloaded.
    /// A call with no arguments, which `input()` is and `str()` is not.
    fn call_nothing(&mut self, callee: &str) -> Result<(), String> {
        let f = self.name(callee)?;
        self.emit(op::PUSH_NULL, 0, 0, 0, 1);
        self.emit(op::LOAD_NAME, f, 0, 0, 1);
        // CALL pops the callable and the NULL and pushes the result.
        self.emit(op::CALL, 0, op::CACHES_CALL, 2, 1);
        Ok(())
    }

    /// A jump whose destination is not known yet.
    ///
    /// Returns where the ARGUMENT byte is, for [`Builder::land`] to fill in.
    /// Two bytes and no caches, which is why the argument's position is the
    /// instruction's position plus one.
    fn jump(&mut self, opcode: u8, pops: i32) -> usize {
        self.emit(opcode, 0, 0, pops, 0);
        self.code.len() - 1
    }

    /// Point a jump made by [`Builder::jump`] at where the code now ends.
    ///
    /// THE OFFSET IS IN INSTRUCTION UNITS AND MEASURED FROM THE END OF THE
    /// JUMP, which is two differences from the JVM next door - that one
    /// counts bytes from the opcode. Getting either wrong lands in the middle
    /// of an instruction, and from there the interpreter reads the rest of
    /// the body as operands.
    fn land(&mut self, arg_at: usize) -> Result<(), String> {
        let after = arg_at + 1;
        let delta = self.code.len() - after;
        if delta % 2 != 0 {
            return Err(format!(
                "a jump would move {delta} bytes, which is not a whole \
number of instructions. Something emitted an odd number of bytes"
            ));
        }
        let units = delta / 2;
        if units > 0xff {
            return Err("a jump further than 255 instructions, which needs \
EXTENDED_ARG and this encoder does not write one. A truncated offset lands \
somewhere else in the body"
                .into());
        }
        self.code[arg_at] = units as u8;
        Ok(())
    }

    /// Jump backwards, to an instruction that has already been written.
    ///
    /// THE ARGUMENT IS POSITIVE AND THE DIRECTION IS IN THE OPCODE, which is
    /// the one thing to know here: `JUMP_BACKWARD` does `JUMPBY(-oparg)`, so
    /// the number it carries is how far BACK to go and never negative. An
    /// encoder that wrote a two's-complement offset here - which is what the
    /// JVM next door wants - would write a large positive number and jump
    /// forward out of the body.
    ///
    /// Measured against the interpreter's own compiler rather than reasoned
    /// about: asked to compile `while n == 0: n = 3 + 4`, CPython 3.12.3
    /// writes `JUMP_BACKWARD 8` at byte 30 to land on byte 16, and 30 + 2 -
    /// 2*8 is 16. So the count is in instruction units from the END of the
    /// jump, the same place [`Builder::land`] measures from, in the other
    /// direction.
    fn jump_back(&mut self, to: usize) -> Result<(), String> {
        self.emit(op::JUMP_BACKWARD, 0, 0, 0, 0);
        let arg_at = self.code.len() - 1;
        let after = arg_at + 1;
        if to > after {
            return Err(format!(
                "a backwards jump at {arg_at} was asked to land at {to}, \
which is ahead of it. `JUMP_BACKWARD` subtracts its argument"
            ));
        }
        let delta = after - to;
        if delta % 2 != 0 {
            return Err(format!(
                "a backwards jump would move {delta} bytes, which is not a \
whole number of instructions"
            ));
        }
        let units = delta / 2;
        if units > 0xff {
            return Err("a backwards jump further than 255 instructions, \
which needs EXTENDED_ARG and this encoder does not write one. A truncated \
offset lands somewhere else in the body"
                .into());
        }
        self.code[arg_at] = units as u8;
        Ok(())
    }

    fn call_on_top(&mut self, callee: &str) -> Result<(), String> {
        let tmp = self.name(TEMP)?;
        let f = self.name(callee)?;
        self.emit(op::STORE_NAME, tmp, 0, 1, 0);
        self.emit(op::PUSH_NULL, 0, 0, 0, 1);
        self.emit(op::LOAD_NAME, f, 0, 0, 1);
        self.emit(op::LOAD_NAME, tmp, 0, 0, 1);
        // CALL pops the argument, the callable and the NULL, and pushes the
        // result.
        self.emit(op::CALL, 1, op::CACHES_CALL, 3, 1);
        Ok(())
    }
}

/// Encode a stack-form program as a CPython module body.
pub fn encode(program: &StackProgram) -> Result<CodeObject, String> {
    // The form's own arithmetic first: a program that cannot balance would
    // get a `co_stacksize` the interpreter trusts and overruns.
    program.depth()?;

    let mut b = Builder::new();
    // EVERY CODE OBJECT FROM 3.11 STARTS HERE.
    b.emit(op::RESUME, 0, 0, 0, 0);

    emit(&program.ops, &mut b)?;

    // A MODULE BODY THAT FALLS OFF ITS END IS NOT A MODULE BODY. The stack
    // form need not say `Return`; the container does need one.
    if !matches!(program.ops.last(), Some(Op::Return)) {
        let none = b.constant(Const::None)?;
        b.emit(op::RETURN_CONST, none, 0, 0, 0);
    }

    Ok(CodeObject {
        argcount: 0,
        posonlyargcount: 0,
        kwonlyargcount: 0,
        stacksize: b.most as u32,
        // A module body carries neither CO_OPTIMIZED nor CO_NEWLOCALS.
        flags: 0,
        code: b.code,
        consts: b.consts,
        names: b.names,
        // A module body has no fast locals, so both of these are empty - and
        // they have to AGREE, which is what `crate::pyc` says costs an
        // interpreter crash when they do not.
        localsplusnames: Vec::new(),
        localspluskinds: Vec::new(),
        filename: format!("{}.py", program.name),
        name: "<module>".into(),
        qualname: "<module>".into(),
        firstlineno: 1,
        // NO LINE TABLE. Every instruction then reports the module's first
        // line in a traceback, which is a worse diagnostic and not a wrong
        // program; writing one means encoding the position deltas, and
        // nothing here has a source position to encode in the first place.
        linetable: Vec::new(),
        exceptiontable: Vec::new(),
    })
}

/// Write the instructions for a list of operations.
///
/// SEPARATE FROM `encode` BECAUSE A BRANCH HOLDS PROGRAMS: [`Op::If`] carries
/// its two arms, so emitting one means emitting a list in the middle of
/// emitting a list.
fn emit(ops: &[Op], b: &mut Builder) -> Result<(), String> {
    for o in ops {
        match o {
            Op::Int(v) => {
                let c = b.constant(Const::Int(*v))?;
                b.emit(op::LOAD_CONST, c, 0, 0, 1);
            }
            Op::Str(s) => {
                let c = b.constant(Const::Str(s.clone()))?;
                b.emit(op::LOAD_CONST, c, 0, 0, 1);
            }
            // ONE INSTRUCTION FOR BOTH. Adding two ints and joining two
            // strings are the same operator in Python, and the interpreter
            // decides from the operands - which is what the inline cache
            // after it is for.
            Op::AddInt | Op::Concat => {
                b.emit(op::BINARY_OP, op::NB_ADD, op::CACHES_BINARY_OP, 2, 1);
            }
            // `//` AND NOT `/`. Python's `/` is true division and returns
            // a float, so `7 / 5` is 1.4 and `str()` of it is "1.4". The
            // stack form carries integers only, so the operator that matches
            // it is floor division - which is also what the Python program on
            // disk writes.
            Op::SubInt => {
                b.emit(op::BINARY_OP, op::NB_SUBTRACT, op::CACHES_BINARY_OP, 2, 1)
            }
            Op::MulInt => {
                b.emit(op::BINARY_OP, op::NB_MULTIPLY, op::CACHES_BINARY_OP, 2, 1)
            }
            Op::DivInt => {
                b.emit(op::BINARY_OP, op::NB_FLOOR_DIVIDE, op::CACHES_BINARY_OP, 2, 1)
            }
            Op::RemInt => {
                b.emit(op::BINARY_OP, op::NB_REMAINDER, op::CACHES_BINARY_OP, 2, 1)
            }
            // THE THREE BITWISE OPERATORS ARE THE SAME INSTRUCTION AGAIN,
            // with the entry from `_nb_ops` that names them. CPython FOLDS
            // all three when both operands are constants - asked for
            // `3 & 1` it emits `LOAD_CONST 1` - which is the same thing it
            // does to the addition and the same reason this encoder does not:
            // a container holding the answer proves nothing about an encoder.
            Op::AndInt => {
                b.emit(op::BINARY_OP, op::NB_AND, op::CACHES_BINARY_OP, 2, 1)
            }
            Op::OrInt => {
                b.emit(op::BINARY_OP, op::NB_OR, op::CACHES_BINARY_OP, 2, 1)
            }
            Op::ShlInt => {
                b.emit(op::BINARY_OP, op::NB_LSHIFT, op::CACHES_BINARY_OP, 2, 1)
            }
            // `int(input())`, WHICH IS WHAT A PYTHON PROGRAMMER WRITES.
            // Two calls: one with no arguments to read the line, and one on
            // the result to make it a number. Nothing here is a primitive -
            // Python has no reading instruction, it has a builtin - so this
            // is the same code the program on disk would compile to.
            Op::ReadInt => {
                b.call_nothing("input")?;
                b.call_on_top("int")?;
            }
            // `input()` ON ITS OWN. The integer read above is this with
            // `int()` round it, which is what a Python programmer writes and
            // what Python compiles to - there is no reading instruction in
            // the interpreter, only the builtin.
            Op::ReadStr => b.call_nothing("input")?,
            // `a == b`, WHICH IS THE WHOLE COMPARISON IN PYTHON. No `equals`
            // and no `strcmp`: `==` on two strings compares their text, and
            // the identity comparison a Java programmer has to avoid is
            // spelled `is` here, so the two cannot be confused.
            // ONE INSTRUCTION FOR BOTH KINDS, which is the opposite of the
            // JVM next door: `==` in Python compares whatever it is given,
            // and the inline cache after it is what specialises on the types.
            // The form keeps them apart because ONE of the four encoders
            // cannot.
            Op::EqStr | Op::EqInt => {
                b.emit(
                    op::COMPARE_OP,
                    op::CMP_EQUAL,
                    op::CACHES_COMPARE_OP,
                    2,
                    1,
                );
            }
            // AN ORDERING COMPARISON IS THE SAME INSTRUCTION AS EQUALITY
            // WITH THE OTHER MEASURED OPERAND, and Python's `<` on two ints
            // is the signed one every other target here uses.
            Op::LtInt => {
                b.emit(op::COMPARE_OP, op::CMP_LESS, op::CACHES_COMPARE_OP, 2, 1);
            }
            // THE SAME TWO JUMPS AS A BRANCH, AND CPYTHON ITSELF WRITES
            // SOMETHING ELSE - which is worth setting down, because the
            // difference is about what `and` MEANS in Python rather than
            // about code size. Asked for `b and (b + b)`, 3.12.3 emits
            // `COPY 1` then `POP_JUMP_IF_FALSE` then `POP_TOP`: it keeps the
            // LEFT VALUE as the result of the whole expression, because
            // Python's `and` returns an operand and not a boolean - `'' and
            // x` is `''`.
            //
            // THIS FORM'S `&&` IS TYPED, and that is what makes the literal
            // zero below identical rather than merely close: both operands
            // are integers, an integer is falsey exactly when it is zero, so
            // the operand Python would have returned on the short-circuiting
            // path IS zero. Pushing it costs one instruction where keeping it
            // costs three. For a language whose `&&` is a boolean - Java,
            // Kotlin, ArkTS - zero is what it returns anyway, and the form
            // represents every truth value as 0 or 1 already.
            Op::AndAlso { rhs } => {
                let over_rhs = b.jump(op::POP_JUMP_IF_FALSE, 1);
                emit(rhs, b)?;
                let over_zero = b.jump(op::JUMP_FORWARD, 0);
                b.land(over_rhs)?;
                let zero = b.constant(Const::Int(0))?;
                b.emit(op::LOAD_CONST, zero, 0, 0, 1);
                b.land(over_zero)?;
            }
            // `POP_JUMP_IF_FALSE` over the first arm, `JUMP_FORWARD` over the
            // second. Python's jump reads the value's TRUTH rather than a
            // boolean, so the integer the comparison leaves works without a
            // conversion - 1 is true and 0 is false here as everywhere.
            Op::If { then, otherwise } => {
                let over_then = b.jump(op::POP_JUMP_IF_FALSE, 1);
                emit(then, b)?;
                let over_else = b.jump(op::JUMP_FORWARD, 0);
                b.land(over_then)?;
                emit(otherwise, b)?;
                b.land(over_else)?;
            }
            // THE TEST AT THE TOP AND ONE JUMP BACK AT THE BOTTOM.
            //
            // CPython ITSELF WRITES SOMETHING ELSE, and the difference is
            // worth stating because the control was run before this was
            // written: asked for `while n == 0: n = 3 + 4`, 3.12.3 emits the
            // condition TWICE - once before the body and once after it - so
            // that the usual round takes one jump instead of two. That is
            // loop inversion, an optimisation, and it doubles the condition's
            // code. This emits the condition once; the program computes the
            // same thing and the bytecode is a shape a reader can follow.
            Op::While { cond, body } => {
                let top = b.code.len();
                emit(cond, b)?;
                let over = b.jump(op::POP_JUMP_IF_FALSE, 1);
                emit(body, b)?;
                b.jump_back(top)?;
                b.land(over)?;
            }
            Op::Store(var) => {
                let n = b.name(var)?;
                b.emit(op::STORE_NAME, n, 0, 1, 0);
            }
            Op::Load(var) => {
                let n = b.name(var)?;
                b.emit(op::LOAD_NAME, n, 0, 0, 1);
            }
            Op::IntToStr => b.call_on_top("str")?,
            Op::PrintLine => {
                b.call_on_top("print")?;
                // `print` returns None and the module body must not leave it.
                b.emit(op::POP_TOP, 0, 0, 1, 0);
            }
            Op::Return => {
                let none = b.constant(Const::None)?;
                b.emit(op::RETURN_CONST, none, 0, 0, 0);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THE ADDITION IS IN THE BYTECODE AND THE ANSWER IS NOT A CONSTANT.
    ///
    /// CPython itself folds this program: asked to compile
    /// `print("librarian " + str(3 + 4))` it emits `LOAD_CONST 7`. If this
    /// encoder did the same, the row would pass on a constant and prove
    /// nothing - which is the exact failure `tools/emitter.sh` exists to
    /// catch in the four containers.
    #[test]
    fn the_addition_is_emitted_rather_than_folded() {
        let c = encode(&StackProgram::demo("m")).expect("encodes");
        assert!(
            c.code.windows(2).any(|w| w == [op::BINARY_OP, op::NB_ADD]),
            "no addition in {:?}",
            c.code
        );
        let folded = c.consts.iter().any(|k| matches!(k, Const::Int(7)));
        assert!(!folded, "the answer is sitting in the constants");
        for want in [3, 4] {
            assert!(
                c.consts.iter().any(|k| matches!(k, Const::Int(v) if *v == want)),
                "the operand {want} is not a constant, so nothing is added"
            );
        }
    }

    /// AN INLINE CACHE IS PART OF THE INSTRUCTION. Leave them out and every
    /// instruction after the first `CALL` is read from the middle of it.
    #[test]
    fn a_call_is_eight_bytes_and_a_binary_op_is_four() {
        let mut b = Builder::new();
        b.emit(op::CALL, 1, op::CACHES_CALL, 0, 0);
        assert_eq!(b.code.len(), 2 + 2 * 3, "opcode, argument, three caches");
        let mut b = Builder::new();
        b.emit(op::BINARY_OP, op::NB_ADD, op::CACHES_BINARY_OP, 0, 0);
        assert_eq!(b.code.len(), 2 + 2);
        // Measured from the interpreter rather than remembered.
        assert_eq!(op::CACHES_CALL, 3);
        assert_eq!(op::CACHES_BINARY_OP, 1);
    }

    /// Every instruction is two bytes plus its caches, so the whole body has
    /// to be even. An odd length means an argument was left off somewhere.
    #[test]
    fn the_body_is_whole_instructions() {
        let c = encode(&StackProgram::demo("m")).expect("encodes");
        assert_eq!(c.code.len() % 2, 0, "{:?}", c.code);
        assert_eq!(c.code[0], op::RESUME, "3.11 and up start here");
        assert_eq!(
            c.code[c.code.len() - 2],
            op::RETURN_CONST,
            "a module body that falls off its end is not one"
        );
    }

    /// `co_stacksize` is trusted by the interpreter and not checked, so a
    /// figure that is too small overruns the frame.
    #[test]
    fn the_stack_size_covers_the_reordering_a_call_needs() {
        let c = encode(&StackProgram::demo("m")).expect("encodes");
        // The deepest moment is inside the first call: the string still held,
        // then NULL, the callable and the argument.
        assert_eq!(c.stacksize, 4, "{:?}", c.code);
        assert!(c.stacksize as usize > StackProgram::demo("m").depth().expect("ok"));
    }

    #[test]
    fn the_temporary_and_the_builtins_are_the_only_names() {
        let c = encode(&StackProgram::demo("m")).expect("encodes");
        let mut names = c.names.clone();
        names.sort();
        assert_eq!(names, vec!["_librarian_tmp", "print", "str"]);
    }

    /// THE JUMP IS IN INSTRUCTION UNITS FROM THE END OF THE JUMP, which is
    /// two chances to be wrong by two - and from a wrong landing the
    /// interpreter reads the rest of the body as operands. So this decodes
    /// the body and checks where each jump points.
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
        let c = encode(&p).expect("encodes");
        // Every instruction boundary, walked from the start the way the
        // interpreter walks it.
        let mut starts = Vec::new();
        let mut i = 0usize;
        while i < c.code.len() {
            starts.push(i);
            let caches = match c.code[i] {
                op::CALL => op::CACHES_CALL,
                op::BINARY_OP => op::CACHES_BINARY_OP,
                op::COMPARE_OP => op::CACHES_COMPARE_OP,
                _ => 0,
            };
            i += 2 + 2 * caches;
        }
        assert_eq!(i, c.code.len(), "the body is not whole instructions");

        let at = starts
            .iter()
            .copied()
            .find(|&i| c.code[i] == op::POP_JUMP_IF_FALSE)
            .expect("the conditional jump");
        let target = at + 2 + 2 * c.code[at + 1] as usize;
        assert!(
            starts.contains(&target),
            "the jump lands inside an instruction: {:?}",
            c.code
        );
        assert_eq!(
            c.code[target - 2],
            op::JUMP_FORWARD,
            "the else arm does not start after the then arm's jump"
        );

        let at = starts
            .iter()
            .copied()
            .find(|&i| c.code[i] == op::JUMP_FORWARD)
            .expect("the unconditional jump");
        let target = at + 2 + 2 * c.code[at + 1] as usize;
        assert!(starts.contains(&target), "{:?}", c.code);
        assert_eq!(c.code[target], op::RETURN_CONST, "{:?}", c.code);
    }

    /// `==` AND THE NUMBER THE COMPILER ITSELF WRITES. `2 << 4` is 32 and
    /// CPython 3.12 emits 40; the low bits are the specialiser's hint.
    #[test]
    fn the_comparison_carries_what_a_real_compile_carries() {
        assert_eq!(op::CMP_EQUAL, 40);
        assert_eq!(op::CMP_EQUAL >> 4, 2, "`==` is the third of cmp_op");
        let p = StackProgram {
            name: "m".into(),
            ops: vec![Op::ReadStr, Op::Str("+".into()), Op::EqStr, Op::Store("t".into())],
        };
        let c = encode(&p).expect("encodes");
        assert!(
            c.code
                .windows(2)
                .any(|w| w == [op::COMPARE_OP, op::CMP_EQUAL]),
            "{:?}",
            c.code
        );
        assert!(c.names.iter().any(|n| n == "input"), "{:?}", c.names);
        assert!(!c.names.iter().any(|n| n == "int"), "a word is not a number");
    }

    #[test]
    fn an_unbalanced_program_does_not_reach_the_container() {
        let p = StackProgram {
            name: "m".into(),
            ops: vec![Op::PrintLine],
        };
        let e = encode(&p).expect_err("pops an empty stack");
        assert!(e.contains("pops an empty stack"), "{e}");
    }
}
