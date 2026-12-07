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

use crate::lowering::{Op, StackFunc, StackProgram};
use crate::pyc;
use crate::pyc::{CodeObject, Const};

/// The opcodes this encoder emits, read from `opcode.opmap` on CPython 3.12.
pub mod op {
    /// Starts every code object from 3.11. Its absence is not a crash; its
    /// absence is the interpreter reading the first real instruction as a
    /// resume and skipping it.
    pub const RESUME: u8 = 151;
    /// The prefix that makes an argument wider than one byte.
    ///
    /// G-20: every instruction here is two bytes - an opcode and ONE byte of
    /// argument - so a jump further than 255 instructions did not reach, and
    /// the encoder refused the program by name. `EXTENDED_ARG` is how CPython
    /// itself answers that: the interpreter accumulates
    /// `oparg = (oparg << 8) | arg` across a run of them, so three in front of
    /// a jump give it a four-byte argument.
    ///
    /// AND `EXTENDED_ARG 0` IS A NO-OP PREFIX, which is what makes a fixed
    /// reservation legal: starting the accumulation from zero reconstructs
    /// exactly the number the four bytes spell.
    pub const EXTENDED_ARG: u8 = 144;
    /// Push `co_consts[arg]`.
    pub const LOAD_CONST: u8 = 100;
    /// Pop and bind `co_names[arg]` in the module's namespace.
    pub const STORE_NAME: u8 = 90;
    /// Push whatever `co_names[arg]` is bound to.
    pub const LOAD_NAME: u8 = 101;
    /// Push NULL, which is what sits under a callable that has no `self`.
    pub const PUSH_NULL: u8 = 2;
    /// Make a function out of the code object on top of the stack.
    ///
    /// ARGUMENT ZERO AND NO CACHES, both read off a `dis` of a real `def` on
    /// this machine. The argument is a flag set - defaults, annotations, a
    /// closure - and a `def` with none of those is 0; from 3.11 the qualname
    /// lives in the code object rather than being pushed beside it, which is
    /// why there is one `LOAD_CONST` in front of this and not two.
    pub const MAKE_FUNCTION: u8 = 132;
    /// Leave the function with the value on top of the stack.
    ///
    /// NOT `RETURN_CONST`, WHICH IS WHAT CPYTHON WRITES FOR `return 3 + 4`:
    /// it folds the addition and returns the constant. This encoder does not
    /// fold, so the addition is instructions and what comes back is whatever
    /// they left.
    pub const RETURN_VALUE: u8 = 83;
    /// Push a fast local.
    ///
    /// THE INSTRUCTION A FUNCTION USES WHERE A MODULE USES `LOAD_NAME`, and
    /// the difference is not a preference: a function's code object carries
    /// CO_OPTIMIZED, so its locals live in the frame's fast slots and
    /// `LOAD_NAME` would look for them in a mapping that does not hold them.
    pub const LOAD_FAST: u8 = 124;
    /// Store into a fast local.
    pub const STORE_FAST: u8 = 125;
    /// Push a global, and a NULL under it when the argument's low bit is set.
    ///
    /// INSIDE A FUNCTION THIS IS HOW `str` AND `print` ARE REACHED, for the
    /// same reason: `LOAD_NAME` in an optimized frame does not look where the
    /// module's names are. THE ARGUMENT IS `index << 1 | push_null`, one
    /// number doing two jobs - read off the control's `LOAD_GLOBAL 1 (NULL +
    /// str)` for a name at index 0.
    pub const LOAD_GLOBAL: u8 = 116;
    /// `LOAD_GLOBAL`'s inline caches, from `opcode._inline_cache_entries`.
    pub const CACHES_GLOBAL: usize = 4;
    /// Take the top `n` values and leave a list of them.
    ///
    /// A LIST AND NOT A TUPLE, because the elements are written to: a
    /// `BUILD_TUPLE` would make `xs[0] = 3` a `TypeError` at run time, which
    /// is a program that loads and fails rather than one that is refused.
    /// Python has no fixed-size array, and a list IS what `[3, 4]` builds -
    /// read off a `dis` of exactly that line on this machine.
    pub const BUILD_LIST: u8 = 103;
    /// Pop an index and a container; push the element.
    pub const BINARY_SUBSCR: u8 = 25;
    /// Its inline cache. ONE, AND NOT ZERO: a subscript is specialised by the
    /// container's type, so the interpreter reserves a slot after it. An
    /// encoder that wrote none would leave the next instruction two bytes
    /// early and the interpreter would read a cache word as an opcode.
    pub const CACHES_SUBSCR: usize = 1;
    /// Pop an index, a container and a value; store.
    ///
    /// THE VALUE IS THE DEEPEST OF THE THREE, which is the order the shared
    /// form chose and the reason it chose it: `xs[1] = 7` compiles on this
    /// machine to `LOAD_CONST 7; LOAD_NAME xs; LOAD_CONST 1; STORE_SUBSCR`,
    /// so the value is already where it needs to be and this encoder reorders
    /// nothing. `crate::jvm` pays for that with a temporary.
    pub const STORE_SUBSCR: u8 = 60;
    /// Its inline cache. One, for the same reason as the load's.
    pub const CACHES_STORE_SUBSCR: usize = 1;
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

    /// Does nothing. CPython puts one at the head of a `try` so that the
    /// `try:` line has an instruction of its own to attribute.
    pub const NOP: u8 = 9;
    /// At the head of a handler: push the exception the machine was handling
    /// BEFORE this one, then push this one back on top of it.
    ///
    /// READ OFF A REAL COMPILE on CPython 3.12.3, like every other number
    /// here: `opcode.opmap` gives 35, and the disassembly of a `try/except`
    /// shows it as the first instruction of the handler. It is what makes
    /// `sys.exc_info()` right inside a handler and what the cleanup block
    /// below exists to undo.
    pub const PUSH_EXC_INFO: u8 = 35;
    /// Pop a class and test the exception under it against it, leaving a
    /// boolean. The exception STAYS on the stack - which is why the handler
    /// pops it separately once the test has passed.
    pub const CHECK_EXC_MATCH: u8 = 36;
    /// Pop the saved exception state and restore it. The other half of
    /// [`PUSH_EXC_INFO`].
    pub const POP_EXCEPT: u8 = 89;
    /// Re-raise the exception on the stack. The argument says whether the
    /// instruction offset under it is to be used - 0 for a `try` whose class
    /// did not match, 1 for the cleanup block.
    pub const RERAISE: u8 = 119;
    /// Push a copy of the value `arg` deep. Used once, as `COPY 3`, in the
    /// cleanup block - and it is 120 rather than something near `DUP`,
    /// because CPython has no `DUP`.
    pub const COPY: u8 = 120;
    /// Raise. `arg` says how many values it takes: one, the exception.
    ///
    /// NOT [`RERAISE`], AND THE TWO ARE NEXT DOOR TO EACH OTHER IN THE TABLE
    /// - 130 against 119, both measured off the interpreter. `RERAISE` takes
    /// an exception the machine is already handling and keeps its traceback;
    /// this one starts a new raise. Swapping them produces a program that
    /// loses the traceback, or worse re-raises inside code that was not
    /// handling anything.
    pub const RAISE_VARARGS: u8 = 130;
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
    /// See [`NB_SUBTRACT`]. `/`, TRUE division, which is the one a double
    /// wants - and the one [`NB_FLOOR_DIVIDE`] above is deliberately not,
    /// because the stack form's integer division truncates.
    pub const NB_TRUE_DIVIDE: u8 = 11;
}

/// The opcodes CPython 3.10 uses for the same work, read from `opcode.opmap`
/// on a real 3.10.11 on this machine - G-47.
///
/// A SECOND TABLE AND NOT A SET OF OFFSETS FROM THE FIRST, because the
/// difference between 3.10 and 3.12 is not a renumbering. Six of the
/// instructions [`op`] uses **do not exist** in 3.10 - there is no `RESUME`,
/// no `PUSH_NULL`, no `CALL`, no `BINARY_OP`, no `RETURN_CONST` and no
/// `JUMP_BACKWARD` - and three of them do the work of several 3.10 opcodes
/// each. So this is a different machine with a smaller instruction set, and
/// the places where the SHAPE differs rather than the number are the methods
/// on [`Builder`] that switch on [`Py`].
///
/// Four differences are not opcode numbers at all and each one is a program
/// that runs and does the wrong thing if it is missed:
///
/// - **No inline caches.** Every instruction is exactly two bytes. An encoder
///   that wrote 3.12's cache entries here would have the interpreter read
///   each cache word as an opcode.
/// - **The conditional jumps are ABSOLUTE.** `opcode.hasjabs` on 3.10 holds
///   `POP_JUMP_IF_FALSE`, and its argument is an instruction index from the
///   start of the body rather than a distance from the end of the jump.
/// - **The comparison argument is the index into `cmp_op`**, which 3.10 gives
///   as `['<', '<=', '==', '!=', '>', '>=']`, and not 3.12's shifted
///   encoding: `==` is 2 here and 40 there.
/// - **A call takes the callable with no NULL under it.** `CALL_FUNCTION n`
///   expects `[callable, args...]`, so the `PUSH_NULL` a module body writes
///   for 3.12 and the low bit `LOAD_GLOBAL` carries there are both absent.
pub mod op310 {
    /// The prefix that makes an argument wider than one byte. The same number
    /// as 3.12's, and the same accumulation rule.
    pub const EXTENDED_ARG: u8 = 144;
    pub const LOAD_CONST: u8 = 100;
    pub const STORE_NAME: u8 = 90;
    pub const LOAD_NAME: u8 = 101;
    pub const LOAD_FAST: u8 = 124;
    pub const STORE_FAST: u8 = 125;
    pub const LOAD_GLOBAL: u8 = 116;
    pub const MAKE_FUNCTION: u8 = 132;
    pub const RETURN_VALUE: u8 = 83;
    pub const BUILD_LIST: u8 = 103;
    pub const BINARY_SUBSCR: u8 = 25;
    pub const STORE_SUBSCR: u8 = 60;
    pub const POP_TOP: u8 = 1;
    pub const NOP: u8 = 9;
    pub const COMPARE_OP: u8 = 107;
    pub const RAISE_VARARGS: u8 = 130;
    /// `CALL_FUNCTION`, which 3.11 replaced with `PRECALL` and `CALL`.
    pub const CALL_FUNCTION: u8 = 131;
    /// Absolute, in instruction units. See the module note.
    pub const POP_JUMP_IF_FALSE: u8 = 114;
    /// Relative and forwards, like 3.12's.
    pub const JUMP_FORWARD: u8 = 110;
    /// Absolute, in instruction units, and the only backwards jump 3.10 has.
    pub const JUMP_ABSOLUTE: u8 = 113;

    /// 3.10 HAS ONE OPCODE PER BINARY OPERATOR where 3.11 has `BINARY_OP`
    /// with a `_nb_ops` index. Every number below came out of
    /// `opcode.opmap` on 3.10.11; the gaps in the sequence are the
    /// in-place forms, which this encoder never writes.
    pub const BINARY_ADD: u8 = 23;
    pub const BINARY_SUBTRACT: u8 = 24;
    pub const BINARY_MULTIPLY: u8 = 20;
    pub const BINARY_TRUE_DIVIDE: u8 = 27;
    pub const BINARY_FLOOR_DIVIDE: u8 = 26;
    pub const BINARY_MODULO: u8 = 22;
    pub const BINARY_AND: u8 = 64;
    pub const BINARY_OR: u8 = 66;
    pub const BINARY_LSHIFT: u8 = 62;

    /// The index into `cmp_op`, which 3.10 gives as
    /// `['<', '<=', '==', '!=', '>', '>=']`.
    pub const CMP_LESS: u8 = 0;
    /// See [`CMP_LESS`].
    pub const CMP_EQUAL: u8 = 2;
}

/// WHICH CPYTHON A BODY IS BEING WRITTEN FOR - G-47.
///
/// DECLARED AND NEVER INFERRED, which is the same decision
/// [`crate::pyc::Layout`] makes about the field order and for a harder
/// reason: a wrong opcode number is not a file the interpreter refuses, it is
/// a file that imports and then reads its own body as operands. There is no
/// `Py::V311` or `Py::V313` here even though they share 3.12's code-object
/// LAYOUT, because they do not share its opcodes - `RETURN_CONST` arrived in
/// 3.12 and several moved in 3.13 - and a variant that named a version this
/// encoder has not been measured against would be the accepted-and-broken
/// failure the whole gap register is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Py {
    /// 3.8, 3.9, 3.10: no inline caches, absolute conditional jumps, one
    /// opcode per binary operator, and the code object carries `nlocals`,
    /// `varnames`, `freevars` and `cellvars`.
    V310,
    /// 3.12: inline caches, relative jumps, `BINARY_OP`, and the code object
    /// carries `qualname`, `localsplusnames`, `localspluskinds` and
    /// `exceptiontable`.
    V312,
}

impl Py {
    /// The code-object layout this version wants.
    pub fn layout(self) -> pyc::Layout {
        match self {
            Py::V310 => pyc::Layout::Py38To310,
            Py::V312 => pyc::Layout::Py311To313,
        }
    }

    /// The magic number of the interpreter this version is for.
    pub fn magic(self) -> [u8; 4] {
        match self {
            Py::V310 => pyc::MAGIC_310,
            Py::V312 => pyc::MAGIC_312,
        }
    }

    /// The version as a command line writes it, for a diagnostic and for the
    /// flag that chooses it.
    pub fn named(self) -> &'static str {
        match self {
            Py::V310 => "3.10",
            Py::V312 => "3.12",
        }
    }

    /// The numbers that are only numbers. See [`Codes`].
    pub fn codes(self) -> Codes {
        match self {
            Py::V310 => Codes {
                extended_arg: op310::EXTENDED_ARG,
                load_const: op310::LOAD_CONST,
                store_name: op310::STORE_NAME,
                load_name: op310::LOAD_NAME,
                load_fast: op310::LOAD_FAST,
                store_fast: op310::STORE_FAST,
                make_function: op310::MAKE_FUNCTION,
                return_value: op310::RETURN_VALUE,
                build_list: op310::BUILD_LIST,
                binary_subscr: op310::BINARY_SUBSCR,
                store_subscr: op310::STORE_SUBSCR,
                pop_top: op310::POP_TOP,
                nop: op310::NOP,
                compare_op: op310::COMPARE_OP,
                raise_varargs: op310::RAISE_VARARGS,
                jump_forward: op310::JUMP_FORWARD,
                pop_jump_if_false: op310::POP_JUMP_IF_FALSE,
                caches_subscr: 0,
                caches_store_subscr: 0,
                caches_compare: 0,
                cmp_equal: op310::CMP_EQUAL,
                cmp_less: op310::CMP_LESS,
                jump_back: op310::JUMP_ABSOLUTE,
                back_is_absolute: true,
                conditional_is_absolute: true,
            },
            Py::V312 => Codes {
                extended_arg: op::EXTENDED_ARG,
                load_const: op::LOAD_CONST,
                store_name: op::STORE_NAME,
                load_name: op::LOAD_NAME,
                load_fast: op::LOAD_FAST,
                store_fast: op::STORE_FAST,
                make_function: op::MAKE_FUNCTION,
                return_value: op::RETURN_VALUE,
                build_list: op::BUILD_LIST,
                binary_subscr: op::BINARY_SUBSCR,
                store_subscr: op::STORE_SUBSCR,
                pop_top: op::POP_TOP,
                nop: op::NOP,
                compare_op: op::COMPARE_OP,
                raise_varargs: op::RAISE_VARARGS,
                jump_forward: op::JUMP_FORWARD,
                pop_jump_if_false: op::POP_JUMP_IF_FALSE,
                caches_subscr: op::CACHES_SUBSCR,
                caches_store_subscr: op::CACHES_STORE_SUBSCR,
                caches_compare: op::CACHES_COMPARE_OP,
                cmp_equal: op::CMP_EQUAL,
                cmp_less: op::CMP_LESS,
                jump_back: op::JUMP_BACKWARD,
                back_is_absolute: false,
                conditional_is_absolute: false,
            },
        }
    }

    /// Which versions can be asked for, and by what name.
    ///
    /// TWO, AND THE TWO THAT ARE ON THIS HOST TO RUN THE RESULT. 3.8 and 3.9
    /// share 3.10's code-object layout and, for every instruction this
    /// encoder writes, its opcode numbers - and they do NOT share its magic
    /// number, which is the one field an interpreter checks before anything
    /// else. Accepting their names would hand back a file stamped 3.10 that
    /// 3.8 refuses to import, so a near miss is refused by name instead; the
    /// layout variant is still called `Py38To310`, because the layout really
    /// is theirs and adding them is a magic number and an interpreter to
    /// measure against.
    ///
    /// 3.11 and 3.13 are refused for the opposite reason: they share 3.12's
    /// LAYOUT and not its OPCODES.
    pub fn from_name(name: &str) -> Result<Py, String> {
        match name {
            "3.10" => Ok(Py::V310),
            "3.12" => Ok(Py::V312),
            other => Err(format!(
                "`--python {other}` is not a version this encoder has been measured \
against. It writes 3.10 - one opcode per binary operator, absolute conditional jumps, no \
inline caches - and 3.12, and both interpreters were on the host that measured them. 3.8 \
and 3.9 share 3.10's layout and not its magic number, so a file written for them would be \
stamped 3.10 and refused on import; 3.11 and 3.13 share 3.12's layout and NOT its \
opcodes, so a file written for them would import and then read its own body as operands"
            )),
        }
    }
}

/// The opcode numbers that differ between versions BY VALUE ONLY, so a
/// lookup is the whole of the difference - G-47.
///
/// SEPARATE FROM THE METHODS ON [`Builder`] ON PURPOSE. Everything in here is
/// one instruction either way and the encoder need only use the right number;
/// everything that is a different SHAPE - a call, a binary operator, a
/// backwards jump, the `None` a body returns - is a method, because no table
/// of numbers can express "three instructions here and one there".
#[derive(Clone, Copy, Debug)]
pub struct Codes {
    pub extended_arg: u8,
    pub load_const: u8,
    pub store_name: u8,
    pub load_name: u8,
    pub load_fast: u8,
    pub store_fast: u8,
    pub make_function: u8,
    pub return_value: u8,
    pub build_list: u8,
    pub binary_subscr: u8,
    pub store_subscr: u8,
    pub pop_top: u8,
    pub nop: u8,
    pub compare_op: u8,
    pub raise_varargs: u8,
    pub jump_forward: u8,
    pub pop_jump_if_false: u8,
    pub caches_subscr: usize,
    pub caches_store_subscr: usize,
    pub caches_compare: usize,
    pub cmp_equal: u8,
    pub cmp_less: u8,
    /// The opcode that jumps BACKWARDS. 3.12 has a dedicated
    /// `JUMP_BACKWARD` whose argument is a positive distance; 3.10 has
    /// `JUMP_ABSOLUTE`, whose argument is a position. See
    /// [`Codes::back_is_absolute`].
    pub jump_back: u8,
    /// Whether [`Codes::jump_back`] carries a position rather than a
    /// distance. True on 3.10.
    pub back_is_absolute: bool,
    /// WHETHER `pop_jump_if_false` IS AN INDEX FROM THE START OF THE BODY.
    /// True on 3.10, where `opcode.hasjabs` holds it, and false from 3.11,
    /// where every jump is a distance. A relative argument read as an
    /// absolute one lands near the top of the body and the program loops.
    pub conditional_is_absolute: bool,
}

/// Which binary operator, for [`Builder::binary`].
///
/// AN ENUM AND NOT AN OPCODE, because 3.10 has one instruction per operator
/// and 3.11 has one instruction with the operator as its argument: there is
/// no number that means `+` on both.
#[derive(Clone, Copy, Debug)]
pub enum Nb {
    Add,
    Subtract,
    Multiply,
    FloorDivide,
    TrueDivide,
    Remainder,
    And,
    Or,
    ShiftLeft,
}

impl Nb {
    /// The argument 3.11 and up give `BINARY_OP`: an index into
    /// `opcode._nb_ops`, every number of it measured.
    fn arg312(self) -> u8 {
        match self {
            Nb::Add => op::NB_ADD,
            Nb::Subtract => op::NB_SUBTRACT,
            Nb::Multiply => op::NB_MULTIPLY,
            Nb::FloorDivide => op::NB_FLOOR_DIVIDE,
            Nb::TrueDivide => op::NB_TRUE_DIVIDE,
            Nb::Remainder => op::NB_REMAINDER,
            Nb::And => op::NB_AND,
            Nb::Or => op::NB_OR,
            Nb::ShiftLeft => op::NB_LSHIFT,
        }
    }

    /// The WHOLE OPCODE 3.10 uses, which takes no argument at all.
    fn op310(self) -> u8 {
        match self {
            Nb::Add => op310::BINARY_ADD,
            Nb::Subtract => op310::BINARY_SUBTRACT,
            Nb::Multiply => op310::BINARY_MULTIPLY,
            Nb::FloorDivide => op310::BINARY_FLOOR_DIVIDE,
            Nb::TrueDivide => op310::BINARY_TRUE_DIVIDE,
            Nb::Remainder => op310::BINARY_MODULO,
            Nb::And => op310::BINARY_AND,
            Nb::Or => op310::BINARY_OR,
            Nb::ShiftLeft => op310::BINARY_LSHIFT,
        }
    }
}

/// One entry of a `co_exceptiontable`.
///
/// OFFSETS IN BYTES HERE AND IN CODE UNITS IN THE TABLE, and the conversion
/// happens once, where the table is written. Every other offset in this
/// encoder is a byte offset into `code`, so a struct carrying units would be
/// the one thing in the module measured differently - and a factor of two is
/// the mistake that lands a handler in the middle of an instruction.
struct Range {
    /// The first guarded instruction.
    start: usize,
    /// One past the last guarded instruction. The TABLE holds a length, and
    /// that length is `(end - start) / 2` - confirmed against a real compile:
    /// a range printed as `8 to 166` carries 80, and `(166 - 8) / 2 + 1` is
    /// 80.
    end: usize,
    /// Where the handler begins.
    target: usize,
    /// What to truncate the operand stack to before pushing the exception.
    ///
    /// NOT THE DEPTH AT THE HANDLER - the depth the machine UNWINDS TO. That
    /// is what makes a `try` inside an expression representable at all in
    /// CPython and not on the JVM, and the stack form refuses it anyway
    /// because the other two machines cannot.
    depth: i32,
    /// Whether the machine pushes the raising instruction's offset under the
    /// exception. The cleanup block needs it; a body's own entry does not.
    lasti: bool,
}

/// Write one value of an exception table entry.
///
/// SIX BITS A BYTE, MOST SIGNIFICANT FIRST, 0x40 ON EVERY BYTE BUT THE LAST,
/// and 0x80 on the FIRST byte of an entry and nowhere else. The reader is
/// what settles this - `parse_varint` in `ceval.c` reads `val = p[0] & 63`
/// and loops `while (p[0] & 64)` - and 0x80 is how it finds where an entry
/// starts when it scans.
///
/// MEASURED WITH A VALUE OVER 63, because every value in a short program's
/// table fits in one chunk and a one-chunk encoding cannot tell this scheme
/// from four others. A `try` with forty statements in it gave
/// `[132, 65, 16, 65, 29, 0, 193, 29, 7, 65, 39, 3, ...]` for ranges printed
/// as `8 to 166 -> 186`: 65 is 0x40 | 1 and 16 is 16, so the length is
/// `(1 << 6) | 16` - 80 units, which is `(166 - 8) / 2 + 1`. And 193 is
/// `0x80 | 0x40 | 1`, the entry marker and the continuation on one byte.
fn varint(out: &mut Vec<u8>, value: u32, first: bool) {
    let mut chunks: Vec<u8> = Vec::new();
    let mut n = value;
    loop {
        chunks.push((n & 0x3f) as u8);
        n >>= 6;
        if n == 0 {
            break;
        }
    }
    chunks.reverse();
    let last = chunks.len() - 1;
    for (i, c) in chunks.iter().enumerate() {
        let mut byte = *c;
        if i != last {
            byte |= 0x40;
        }
        if i == 0 && first {
            byte |= 0x80;
        }
        out.push(byte);
    }
}

/// The whole `co_exceptiontable` for a body.
fn exception_table(ranges: &[Range]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for r in ranges {
        if r.end <= r.start {
            return Err(format!(
                "an exception table entry guards {} bytes, and a range that \
covers no instruction has nothing in it that could raise",
                r.end as i64 - r.start as i64
            ));
        }
        for v in [r.start, (r.end - r.start), r.target] {
            if v % 2 != 0 {
                return Err(format!(
                    "an exception table offset of {v} is not a whole number \
of instructions. Something emitted an odd number of bytes"
                ));
            }
        }
        if r.depth < 0 {
            return Err(format!(
                "an exception table entry unwinds to depth {}, which is not \
a stack",
                r.depth
            ));
        }
        varint(&mut out, (r.start / 2) as u32, true);
        varint(&mut out, ((r.end - r.start) / 2) as u32, false);
        varint(&mut out, (r.target / 2) as u32, false);
        // THE LAST FIELD IS TWO THINGS IN ONE NUMBER: the depth shifted up
        // and `lasti` in the bottom bit. `dis` prints them apart - `[1]
        // lasti` - and the byte is 3.
        varint(&mut out, ((r.depth as u32) << 1) | u32::from(r.lasti), false);
    }
    Ok(out)
}

/// The name the encoder parks a value under when it has to reorder.
///
/// A module-level temporary, so it lands in the module's namespace. Named
/// distinctly rather than `_` because `_` is a name a program may be using.
pub const TEMP: &str = "_librarian_tmp";

/// How many parameters a function may declare.
///
/// NOT A LIMIT OF CPYTHON'S, which is the limit of `co_argcount`: it is the
/// limit of what this encoder can address, since a fast slot's index is one
/// byte and anything past it needs `EXTENDED_ARG`. Named so the refusal can
/// say the number rather than a reader having to find it.
pub const MOST_FASTS: usize = 256;

/// A code object being built: the bytes, the tables, and the stack depth.
struct Builder {
    code: Vec<u8>,
    consts: Vec<Const>,
    names: Vec<String>,
    depth: i32,
    most: i32,
    /// WHETHER EVERY JUMP RESERVES ROOM FOR A FOUR-BYTE ARGUMENT.
    ///
    /// G-20, and `crate::jvm` makes the same decision for the same reason: a
    /// per-jump choice changes instruction SIZES and so moves every offset
    /// after it, which is the relaxation problem an assembler iterates to a
    /// fixed point on. One flag for the whole body, set by trying the narrow
    /// form first, costs two passes and no fixed point - and leaves a short
    /// program byte-for-byte what it was.
    wide: bool,
    /// The exception table's entries, collected as the bytes are written.
    ///
    /// An entry is three offsets and only the point at which the handler is
    /// being emitted knows all three - the same reason `crate::jvm` collects
    /// its own table the same way.
    handlers: Vec<Range>,
    /// THE FAST LOCALS, WHEN THIS IS A FUNCTION BODY, AND `None` WHEN IT IS
    /// A MODULE BODY.
    ///
    /// Not a `bool` beside a list, because the two are never independent: a
    /// module body has no fast slots at all, and `Some(empty)` is a function
    /// that happens to have no locals yet. The parameters are the first
    /// entries of this, in declaration order, which is what `co_argcount`
    /// means - see [`Builder::function`].
    fasts: Option<Vec<String>>,
    /// WHICH CPYTHON THIS BODY IS FOR - G-47.
    py: Py,
    /// `py.codes()`, cached because every `emit` reads it. See [`Codes`].
    c: Codes,
}

/// How many `EXTENDED_ARG` go in front of a jump in the wide form. Three, for
/// a four-byte argument - which is the whole of what a jump could ever need,
/// since a code object past four gigabytes is not a thing this will meet.
const PREFIXES: usize = 3;

/// What a narrow pass says when an offset does not reach, and the one thing
/// [`encode`] matches on to write the body again with the room reserved.
/// A marker in the message rather than an error type, because every other
/// failure here is a string and one of them should not be special.
const TOO_FAR: &str = "TOO_FAR";


impl Builder {
    fn new(py: Py) -> Builder {
        Builder {
            code: Vec::new(),
            consts: Vec::new(),
            names: Vec::new(),
            depth: 0,
            most: 0,
            wide: false,
            handlers: Vec::new(),
            fasts: None,
            py,
            c: py.codes(),
        }
    }

    /// A builder for a FUNCTION body, whose parameters are its first fast
    /// locals.
    ///
    /// IN THAT ORDER AND NO OTHER, because `co_argcount` says only HOW MANY
    /// of `localsplusnames` are parameters: the names themselves are matched
    /// to the caller's arguments by position, so a parameter that was not
    /// among the first `argcount` of them would be handed somebody else's
    /// value - silently, since nothing checks.
    fn function(py: Py, params: &[String]) -> Builder {
        let mut b = Builder::new(py);
        b.fasts = Some(params.to_vec());
        b
    }

    /// The index of a fast local, adding it if it is new.
    fn fast(&mut self, n: &str) -> Result<u8, String> {
        let fasts = self.fasts.as_mut().ok_or_else(|| {
            format!("`{n}` as a fast local in a module body, which has none")
        })?;
        if let Some(i) = fasts.iter().position(|x| x == n) {
            return Ok(i as u8);
        }
        let at = fasts.len();
        if at >= MOST_FASTS {
            return Err(format!(
                "more than {MOST_FASTS} locals in one function, which needs \
`EXTENDED_ARG` in front of every one of them"
            ));
        }
        fasts.push(n.to_string());
        Ok(at as u8)
    }

    /// Push a local's value, by whichever instruction this body uses.
    fn load_local(&mut self, n: &str) -> Result<(), String> {
        if self.fasts.is_some() {
            let i = self.fast(n)?;
            self.emit(self.c.load_fast, i, 0, 0, 1);
        } else {
            let i = self.name(n)?;
            self.emit(self.c.load_name, i, 0, 0, 1);
        }
        Ok(())
    }

    /// Store into a local, by whichever instruction this body uses.
    fn store_local(&mut self, n: &str) -> Result<(), String> {
        if self.fasts.is_some() {
            let i = self.fast(n)?;
            self.emit(self.c.store_fast, i, 0, 1, 0);
        } else {
            let i = self.name(n)?;
            self.emit(self.c.store_name, i, 0, 1, 0);
        }
        Ok(())
    }

    /// Put a callable on the stack with the NULL that `CALL` wants under it.
    ///
    /// TWO INSTRUCTIONS AT MODULE LEVEL AND ONE INSIDE A FUNCTION, which is
    /// the control's own shape: `LOAD_GLOBAL` can push the NULL itself and
    /// `LOAD_NAME` cannot, so a module writes `PUSH_NULL` in front of it.
    /// Either way the stack is two deeper afterwards, which is what `CALL`
    /// pops along with the arguments.
    fn push_callable(&mut self, callee: &str) -> Result<(), String> {
        let i = self.name(callee)?;
        // 3.10 HAS NO NULL UNDER THE CALLABLE AT ALL. `CALL_FUNCTION n`
        // expects `[callable, args...]`, so the whole two-deep arrangement
        // below is 3.11's and not the format's - and `LOAD_GLOBAL` there
        // carries no flag bit either, which is why the index goes in whole.
        if self.py == Py::V310 {
            let k = if self.fasts.is_some() {
                op310::LOAD_GLOBAL
            } else {
                op310::LOAD_NAME
            };
            self.emit(k, i, 0, 0, 1);
            return Ok(());
        }
        if self.fasts.is_some() {
            // `index << 1`, so an index past 127 does not fit the byte. The
            // refusal is here rather than in `name`, because at module level
            // the same index is used whole and 255 of them are fine.
            let arg = i.checked_mul(2).ok_or_else(|| {
                format!(
                    "`{callee}` is name number {i} of a function, and \
`LOAD_GLOBAL` has room for 128"
                )
            })? | 1;
            self.emit(op::LOAD_GLOBAL, arg, op::CACHES_GLOBAL, 0, 2);
        } else {
            self.emit(op::PUSH_NULL, 0, 0, 0, 1);
            self.emit(self.c.load_name, i, 0, 0, 1);
        }
        Ok(())
    }

    /// The instruction every 3.11-and-up code object opens with, and NOTHING
    /// AT ALL before that - G-47.
    ///
    /// `RESUME` is where the interpreter checks for signals and where a
    /// generator comes back to; 3.10 has neither the opcode nor the need, and
    /// a byte 151 in a 3.10 body is `LIST_EXTEND`.
    fn resume(&mut self) {
        if self.py == Py::V312 {
            self.emit(op::RESUME, 0, 0, 0, 0);
        }
    }

    /// Return a constant: ONE instruction in 3.12 and TWO before it - G-47.
    ///
    /// `RETURN_CONST` arrived in 3.12. 3.10 loads the constant and returns
    /// the top of the stack, so the depth arithmetic nets to the same nothing
    /// by a different route.
    fn return_const(&mut self, i: u8) {
        match self.py {
            Py::V310 => {
                self.emit(self.c.load_const, i, 0, 0, 1);
                self.emit(self.c.return_value, 0, 0, 1, 0);
            }
            Py::V312 => self.emit(op::RETURN_CONST, i, 0, 0, 0),
        }
    }

    /// `a OP b`: ONE instruction with an argument, or ONE OPCODE PER
    /// OPERATOR - G-47.
    ///
    /// 3.11 folded every binary operator into `BINARY_OP`, whose argument
    /// indexes `opcode._nb_ops`, and gave it an inline cache. 3.10 has
    /// `BINARY_ADD`, `BINARY_SUBTRACT` and the rest, each taking no argument
    /// and carrying no cache. Both pop two and push one, so only the bytes
    /// differ.
    fn binary(&mut self, nb: Nb) {
        match self.py {
            Py::V310 => self.emit(nb.op310(), 0, 0, 2, 1),
            Py::V312 => {
                self.emit(op::BINARY_OP, nb.arg312(), op::CACHES_BINARY_OP, 2, 1)
            }
        }
    }

    /// Make a function out of a code object and bind it to `name` - G-47.
    ///
    /// THE QUALIFIED NAME IS ON THE STACK BEFORE 3.11 AND IN THE CODE OBJECT
    /// FROM 3.11, which is the difference that segfaults rather than
    /// complains. 3.10's `MAKE_FUNCTION` pops the qualname string and then
    /// the code object; 3.11 moved the name into `co_qualname` and left one
    /// thing to pop. Writing the 3.11 shape under a 3.10 magic gave
    /// `MAKE_FUNCTION` the module's own `__name__` string where it wanted a
    /// code object, and CPython 3.10.11 crashed with no message at all -
    /// measured on this host before this method existed.
    fn make_function(&mut self, code: &CodeObject, name: &str) -> Result<(), String> {
        let c = self.constant(Const::Code(Box::new(code.clone())))?;
        self.emit(self.c.load_const, c, 0, 0, 1);
        if self.py == Py::V310 {
            let q = self.constant(Const::Str(name.to_string()))?;
            self.emit(self.c.load_const, q, 0, 0, 1);
            self.emit(self.c.make_function, 0, 0, 2, 1);
        } else {
            self.emit(self.c.make_function, 0, 0, 1, 1);
        }
        Ok(())
    }

    /// Call what [`Builder::push_callable`] put on the stack - G-47.
    ///
    /// THE STACK EFFECT DIFFERS AND NOT ONLY THE OPCODE. 3.12's `CALL` pops
    /// the callable, the NULL beneath it and the arguments; 3.10's
    /// `CALL_FUNCTION` pops the callable and the arguments, because 3.10 put
    /// no NULL there. Getting this wrong does not fail: `co_stacksize` comes
    /// out one too large or one too small, and the second overruns the frame.
    fn call(&mut self, argc: u8) {
        match self.py {
            Py::V310 => {
                self.emit(op310::CALL_FUNCTION, argc, 0, argc as i32 + 1, 1)
            }
            Py::V312 => {
                self.emit(op::CALL, argc, op::CACHES_CALL, argc as i32 + 2, 1)
            }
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
            // BY BITS AND NOT BY VALUE, so `0.0` and `-0.0` stay two
            // constants - which they are in Python, where `0.0 == -0.0` is
            // true and `str()` of them differs.
            (Const::Float(x), Const::Float(y)) => x.to_bits() == y.to_bits(),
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
        self.push_callable(callee)?;
        // CALL pops the callable and the NULL and pushes the result.
        self.call(0);
        Ok(())
    }

    /// A jump whose destination is not known yet.
    ///
    /// Returns where the ARGUMENT byte is, for [`Builder::land`] to fill in.
    /// Two bytes and no caches, which is why the argument's position is the
    /// instruction's position plus one.
    fn jump(&mut self, opcode: u8, pops: i32) -> usize {
        // G-20: THE ROOM IS RESERVED BEFORE THE JUMP, not found afterwards.
        // Three `EXTENDED_ARG 0` in front give the jump a four-byte argument
        // and mean nothing at all when the number turns out to be small.
        if self.wide {
            for _ in 0..PREFIXES {
                self.emit(self.c.extended_arg, 0, 0, 0, 0);
            }
        }
        self.emit(opcode, 0, 0, pops, 0);
        self.code.len() - 1
    }

    /// Write a jump's argument into the room [`Builder::jump`] reserved.
    ///
    /// THE BYTES GO IN BIG-ENDIAN ORDER, AND THAT IS THE INTERPRETER'S DOING:
    /// it shifts what it has by eight and ORs the next argument in, so the
    /// first prefix carries the MOST significant byte. The prefixes sit two
    /// bytes apart with the last immediately before the jump, so the jump's
    /// own argument is the fourth and lowest byte.
    fn set_arg(&mut self, arg_at: usize, units: usize) -> Result<(), String> {
        if !self.wide {
            if units > 0xff {
                return Err(format!("{TOO_FAR}: a jump of {units} instructions"));
            }
            self.code[arg_at] = units as u8;
            return Ok(());
        }
        let v = u32::try_from(units).map_err(|_| {
            format!("a jump of {units} instructions is past a four-byte argument")
        })?;
        for (n, byte) in v.to_be_bytes().iter().enumerate() {
            self.code[arg_at - 2 * (PREFIXES - n)] = *byte;
        }
        Ok(())
    }

    /// Point a jump made by [`Builder::jump`] at where the code now ends.
    ///
    /// THE OFFSET IS IN INSTRUCTION UNITS AND MEASURED FROM THE END OF THE
    /// JUMP, which is two differences from the JVM next door - that one
    /// counts bytes from the opcode. Getting either wrong lands in the middle
    /// of an instruction, and from there the interpreter reads the rest of
    /// the body as operands.
    fn land(&mut self, arg_at: usize) -> Result<(), String> {
        // G-47: ON 3.10 A CONDITIONAL JUMP CARRIES A POSITION AND A FORWARD
        // JUMP CARRIES A DISTANCE, so the form of the number depends on which
        // instruction reserved the room - and the code itself says which,
        // because the opcode is the byte before the argument whether or not
        // `EXTENDED_ARG` prefixes sit in front of it. Measured on 3.10.11,
        // not reasoned about: asked to compile `if n == 0: n = 1`, it writes
        // `POP_JUMP_IF_FALSE 9` at byte 8 to land on byte 18, and 18 / 2 is
        // 9. A relative 5 written there would jump to byte 10, into the
        // middle of the body it was meant to skip.
        if self.c.conditional_is_absolute
            && self.code[arg_at - 1] == self.c.pop_jump_if_false
        {
            let at = self.code.len();
            if at % 2 != 0 {
                return Err(format!(
                    "a jump would land at byte {at}, which is not a whole \
number of instructions in"
                ));
            }
            return self.set_arg(arg_at, at / 2);
        }
        let after = arg_at + 1;
        let delta = self.code.len() - after;
        if delta % 2 != 0 {
            return Err(format!(
                "a jump would move {delta} bytes, which is not a whole \
number of instructions. Something emitted an odd number of bytes"
            ));
        }
        self.set_arg(arg_at, delta / 2)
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
        // Through `jump`, so the wide form reserves its room here too: a
        // backwards jump past 255 instructions was the other half of G-20.
        let arg_at = self.jump(self.c.jump_back, 0);
        // G-47: 3.10 HAS NO BACKWARDS JUMP AT ALL. `JUMP_ABSOLUTE` carries
        // the position of its destination, so there is no direction in it and
        // nothing to subtract - and `to` is already a byte position.
        if self.c.back_is_absolute {
            if to % 2 != 0 {
                return Err(format!(
                    "a jump was asked to land at byte {to}, which is not a \
whole number of instructions in"
                ));
            }
            return self.set_arg(arg_at, to / 2);
        }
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
        self.set_arg(arg_at, delta / 2)
    }

    fn call_on_top(&mut self, callee: &str) -> Result<(), String> {
        self.store_local(TEMP)?;
        self.push_callable(callee)?;
        self.load_local(TEMP)?;
        // CALL pops the argument, the callable and the NULL, and pushes the
        // result.
        self.call(1);
        Ok(())
    }
}

/// Encode a stack-form program as a CPython 3.12 module body.
///
/// The version this compiler wrote for alone until G-47; kept because every
/// caller that does not care still means this one.
pub fn encode(program: &StackProgram) -> Result<CodeObject, String> {
    encode_for(program, Py::V312)
}

/// Encode a stack-form program as the module body of a NAMED CPython - G-47.
pub fn encode_for(program: &StackProgram, py: Py) -> Result<CodeObject, String> {
    // THE UNIT'S OWN CHECKS FIRST - an unknown callee or the wrong number of
    // arguments would otherwise be written as a `CALL` that fails at run
    // time, with nothing in the container to say why.
    program.check()?;
    // The form's own arithmetic next: a program that cannot balance would
    // get a `co_stacksize` the interpreter trusts and overruns.
    program.depth()?;

    let parts = program.parts();
    // EVERY FUNCTION IS WRITTEN BEFORE THE MODULE BODY IS, because the body
    // holds each one as a constant and a constant has to exist to be
    // numbered. `parts` puts the entry first, so the rest are the functions.
    let mut defs = Vec::new();
    for f in parts.iter().skip(1) {
        defs.push((f.name.clone(), function(program, f, py)?));
    }

    let (b, table) = written(&program.ops, None, &defs, py)?;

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
        // G-21: THE TABLE IS WHAT A `try` IS HERE. From 3.11 there is no
        // instruction that opens one, so an empty table means no program in
        // this container handles anything - which is what it meant until this
        // row closed.
        exceptiontable: table,
    })
}

/// One function of the unit, as the code object the module body holds.
///
/// A SEPARATE CODE OBJECT AND NOT A STRETCH OF THE MODULE'S BYTES, because
/// the two are compiled differently: this one carries CO_OPTIMIZED, so its
/// locals are frame slots reached by `LOAD_FAST` rather than entries in a
/// mapping reached by `LOAD_NAME`. Mixing the two is the one mistake that
/// looks like it works - a `LOAD_NAME` inside a function finds the module's
/// value of the same name, which is often there.
fn function(
    program: &StackProgram,
    f: &StackFunc,
    py: Py,
) -> Result<CodeObject, String> {
    // The arithmetic of THIS body, not the entry's.
    program.depth_of(f)?;

    let mut params = Vec::new();
    for (n, _) in &f.params {
        // TWO PARAMETERS OF ONE NAME WOULD SHARE A SLOT, and `co_argcount`
        // would still say two: the caller's second argument would land on
        // top of the first and the function would read one value for both.
        if params.contains(n) {
            return Err(format!("`{}` declares the parameter `{n}` twice", f.name));
        }
        params.push(n.clone());
    }

    let (b, table) = written(&f.ops, Some(&params), &[], py)?;
    // WHAT THE BUILDER ENDED WITH AND NOT WHAT WAS DECLARED: a local gets its
    // slot the first time it is stored, so the builder's list is the only one
    // that matches the indices in the bytes.
    let fasts = b
        .fasts
        .ok_or("a function body was written without fast locals")?;

    Ok(CodeObject {
        argcount: f.params.len() as u32,
        posonlyargcount: 0,
        kwonlyargcount: 0,
        stacksize: b.most as u32,
        // CO_OPTIMIZED | CO_NEWLOCALS, read off `co_flags` of a real `def` on
        // this machine. The pair always travels together: optimized says the
        // locals are slots, newlocals says the frame makes them.
        flags: 3,
        code: b.code,
        consts: b.consts,
        names: b.names,
        localspluskinds: vec![pyc::CO_FAST_LOCAL; fasts.len()],
        localsplusnames: fasts,
        filename: format!("{}.py", program.name),
        name: f.name.clone(),
        // THE SAME AS THE NAME, which is true of a function declared at
        // module level and not of a nested one - and nothing here nests.
        qualname: f.name.clone(),
        firstlineno: 1,
        linetable: Vec::new(),
        exceptiontable: table,
    })
}

/// Write one body's instructions and its exception table.
///
/// `fasts` is the parameters when this is a function body and `None` when it
/// is a module body; `defs` are the functions a module body has to make
/// before its own statements run, and are empty for a function.
fn written(
    ops: &[Op],
    fasts: Option<&[String]>,
    defs: &[(String, CodeObject)],
    py: Py,
) -> Result<(Builder, Vec<u8>), String> {
    // THE OPENING IS WRITTEN TWICE IN THE WORST CASE, so it is one closure
    // rather than two copies that could drift apart.
    let open = |wide: bool| -> Result<Builder, String> {
        let mut b = match fasts {
            Some(p) => Builder::function(py, p),
            None => Builder::new(py),
        };
        b.wide = wide;
        // EVERY CODE OBJECT FROM 3.11 STARTS HERE.
        b.resume();
        for (name, code) in defs {
            // A `def` IS THREE INSTRUCTIONS, OR FOUR BEFORE 3.11: the code
            // object, the qualified name where the version wants one, the
            // function made out of them, and the name bound to it. See
            // `Builder::make_function`.
            b.make_function(code, name)?;
            b.store_local(name)?;
        }
        Ok(b)
    };

    // G-20: NARROW FIRST, AND WIDE IF THAT WAS NOT FAR ENOUGH.
    //
    // A jump's argument is one byte, so a branch further than 255
    // instructions did not reach, and this is where the program used to be
    // refused by name. The wide form reaches and costs six bytes a jump, so
    // it is not what a short body should pay: the narrow pass is tried, and
    // the body is written AGAIN with the room reserved only when a real
    // offset did not fit.
    //
    // THE WHOLE BUILDER IS REMADE rather than rewound, because `RESUME` and
    // the constants are cheap to redo and a half-rewound builder is a thing
    // to get wrong. `crate::jvm` rewinds instead, and the difference is that
    // its prologue opens a Scanner.
    let mut b = open(false)?;
    if let Err(e) = emit(ops, &mut b) {
        if !e.starts_with(TOO_FAR) {
            return Err(e);
        }
        b = open(true)?;
        emit(ops, &mut b)?;
    }

    // THE TABLE IS ENCODED FROM WHAT THE PASS THAT SURVIVED COLLECTED, which
    // matters because the wide pass REMAKES the builder: a table built in the
    // narrow pass would name offsets the wide one moved.
    let table = exception_table(&b.handlers)?;

    // A BODY THAT FALLS OFF ITS END IS NOT A BODY. The stack form need not
    // say `Return`; the container does need one. A function always ends in
    // `ReturnValue` - `StackProgram::check` refuses one that does not - so
    // this is the module's `None` and nothing else.
    let ends = matches!(ops.last(), Some(Op::Return) | Some(Op::ReturnValue));
    if !ends {
        let none = b.constant(Const::None)?;
        b.return_const(none);
    }

    Ok((b, table))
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
                b.emit(b.c.load_const, c, 0, 0, 1);
            }
            Op::Str(s) => {
                let c = b.constant(Const::Str(s.clone()))?;
                b.emit(b.c.load_const, c, 0, 0, 1);
            }
            // ONE INSTRUCTION FOR BOTH. Adding two ints and joining two
            // strings are the same operator in Python, and the interpreter
            // decides from the operands - which is what the inline cache
            // after it is for.
            Op::AddInt | Op::Concat => {
                b.binary(Nb::Add);
            }
            // `//` AND NOT `/`. Python's `/` is true division and returns
            // a float, so `7 / 5` is 1.4 and `str()` of it is "1.4". The
            // stack form carries integers only, so the operator that matches
            // it is floor division - which is also what the Python program on
            // disk writes.
            Op::SubInt => {
                b.binary(Nb::Subtract)
            }
            Op::MulInt => {
                b.binary(Nb::Multiply)
            }
            Op::DivInt => {
                b.binary(Nb::FloorDivide)
            }
            Op::RemInt => {
                b.binary(Nb::Remainder)
            }
            // THE THREE BITWISE OPERATORS ARE THE SAME INSTRUCTION AGAIN,
            // with the entry from `_nb_ops` that names them. CPython FOLDS
            // all three when both operands are constants - asked for
            // `3 & 1` it emits `LOAD_CONST 1` - which is the same thing it
            // does to the addition and the same reason this encoder does not:
            // a container holding the answer proves nothing about an encoder.
            Op::AndInt => {
                b.binary(Nb::And)
            }
            Op::OrInt => {
                b.binary(Nb::Or)
            }
            Op::ShlInt => {
                b.binary(Nb::ShiftLeft)
            }
            // THE DOUBLES, AND CPython NEEDS NO NEW INSTRUCTION FOR THREE OF
            // THE FOUR. `BINARY_OP` dispatches on the operands, so adding two
            // floats is the same instruction as adding two ints and the
            // inline cache after it is what specialises. The ONE that differs
            // is the division: `/` on two floats is true division and `//`
            // would floor the answer, which is a different number the moment
            // the result is not whole.
            Op::Float(v) => {
                let c = b.constant(Const::Float(*v))?;
                b.emit(b.c.load_const, c, 0, 0, 1);
            }
            Op::AddFloat => {
                b.binary(Nb::Add)
            }
            Op::SubFloat => {
                b.binary(Nb::Subtract)
            }
            Op::MulFloat => {
                b.binary(Nb::Multiply)
            }
            Op::DivFloat => {
                b.binary(Nb::TrueDivide)
            }
            // AND THE CONVERSIONS ARE BUILTINS RATHER THAN INSTRUCTIONS,
            // which is the same answer this encoder gives for reading input:
            // Python has no conversion opcode, it has `float`, `int` and
            // `str`, and that is what the program on disk compiles to as
            // well. `int(3.5)` TRUNCATES toward zero - `round` is the one
            // that would not - and `str(7.0)` is `7.0`, which is Python's own
            // spelling and not the Ark machine's.
            Op::IntToFloat => b.call_on_top("float")?,
            Op::FloatToInt => b.call_on_top("int")?,
            Op::FloatToStr => b.call_on_top("str")?,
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
                    b.c.compare_op,
                    b.c.cmp_equal,
                    b.c.caches_compare,
                    2,
                    1,
                );
            }
            // AN ORDERING COMPARISON IS THE SAME INSTRUCTION AS EQUALITY
            // WITH THE OTHER MEASURED OPERAND, and Python's `<` on two ints
            // is the signed one every other target here uses.
            Op::LtInt => {
                b.emit(b.c.compare_op, b.c.cmp_less, b.c.caches_compare, 2, 1);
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
                let over_rhs = b.jump(b.c.pop_jump_if_false, 1);
                emit(rhs, b)?;
                let over_zero = b.jump(b.c.jump_forward, 0);
                b.land(over_rhs)?;
                let zero = b.constant(Const::Int(0))?;
                b.emit(b.c.load_const, zero, 0, 0, 1);
                b.land(over_zero)?;
            }
            // `POP_JUMP_IF_FALSE` over the first arm, `JUMP_FORWARD` over the
            // second. Python's jump reads the value's TRUTH rather than a
            // boolean, so the integer the comparison leaves works without a
            // conversion - 1 is true and 0 is false here as everywhere.
            Op::If { then, otherwise } => {
                let over_then = b.jump(b.c.pop_jump_if_false, 1);
                emit(then, b)?;
                let over_else = b.jump(b.c.jump_forward, 0);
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
                let over = b.jump(b.c.pop_jump_if_false, 1);
                emit(body, b)?;
                b.jump_back(top)?;
                b.land(over)?;
            }
            // `len` ZEROS AND A `BUILD_LIST` OVER THEM. CPython has no "make
            // a list of n zeros" instruction - `[0] * n` is a multiplication
            // at run time - so the zeros are pushed and taken. The operation
            // promises an array of zeros and this is what that costs here:
            // `len` constants, which for the lengths a program writes by hand
            // is cheaper than loading `0`, building a one-element list and
            // multiplying.
            Op::NewArray { len } => {
                let n = u8::try_from(*len).map_err(|_| {
                    format!("an array of {len} numbers, and `BUILD_LIST` takes one byte")
                })?;
                let zero = b.constant(Const::Int(0))?;
                for _ in 0..*len {
                    b.emit(b.c.load_const, zero, 0, 0, 1);
                }
                b.emit(b.c.build_list, n, 0, n as i32, 1);
            }
            Op::IndexOf { name, at } => {
                b.load_local(name)?;
                let c = b.constant(Const::Int(i32::try_from(*at).map_err(|_| {
                    format!("an index of {at}, which is more than an `int` holds")
                })?))?;
                b.emit(b.c.load_const, c, 0, 0, 1);
                b.emit(b.c.binary_subscr, 0, b.c.caches_subscr, 2, 1);
            }
            // THE VALUE IS ALREADY ON THE STACK AND STAYS WHERE IT IS. See
            // `STORE_SUBSCR`: the container and the index go above it, which
            // is the order a real `dis` of `xs[1] = 7` shows.
            Op::SetIndexOf { name, at } => {
                b.load_local(name)?;
                let c = b.constant(Const::Int(i32::try_from(*at).map_err(|_| {
                    format!("an index of {at}, which is more than an `int` holds")
                })?))?;
                b.emit(b.c.load_const, c, 0, 0, 1);
                b.emit(b.c.store_subscr, 0, b.c.caches_store_subscr, 3, 0);
            }
            Op::Store(var) => b.store_local(var)?,
            Op::Load(var) => b.load_local(var)?,
            Op::IntToStr => b.call_on_top("str")?,
            Op::PrintLine => {
                b.call_on_top("print")?;
                // `print` returns None and the module body must not leave it.
                b.emit(b.c.pop_top, 0, 0, 1, 0);
            }
            // A CALL TO A FUNCTION OF THIS UNIT.
            //
            // THE ARGUMENTS ARE ALREADY ON THE STACK AND CPYTHON WANTS THEM
            // ABOVE THE CALLABLE, so every one of them is parked and
            // reloaded - the same reordering `call_on_top` does for one
            // value, and for the same reason. The top of the stack is the
            // LAST argument, so they are stored downwards and loaded back
            // upwards.
            Op::CallHere { name, args } => {
                for i in (0..*args).rev() {
                    b.store_local(&format!("{TEMP}{i}"))?;
                }
                b.push_callable(name)?;
                for i in 0..*args {
                    b.load_local(&format!("{TEMP}{i}"))?;
                }
                let n = u8::try_from(*args).map_err(|_| {
                    format!("`{name}` is called with {args} arguments, and `CALL` has room for 255")
                })?;
                // CALL pops the arguments, the callable and the NULL, and
                // pushes the one result.
                b.call(n);
            }
            // HANDING A VALUE BACK, WHICH IS NOT `RETURN_CONST`: see the
            // opcode's note. What is on the stack is whatever the body
            // computed, and the caller reads it.
            Op::ReturnValue => b.emit(b.c.return_value, 0, 0, 1, 0),
            Op::Return => {
                let none = b.constant(Const::None)?;
                b.return_const(none);
            }
            // CPython CARRIES ITS LINES IN A DIFFERENT SHAPE, which is why
            // the marker is dropped rather than used: `co_linetable` is a
            // varint-encoded delta stream covering every instruction, not a
            // table of offsets, and the writer here fills it with a single
            // entry for the whole body. Threading real lines through it is
            // its own row; inventing half an entry would be worse.
            // AN EXCEPTION TABLE AND NOT AN INSTRUCTION, which is the one
            // thing to know about CPython 3.11 and later: `SETUP_FINALLY` is
            // gone. There is no instruction that opens a `try` - the guarded
            // range, the handler's address and the stack depth to unwind to
            // live in `co_exceptiontable`, which costs nothing at run time
            // until something raises. That is the whole reason the version
            // range in `crate::pyc` matters here: a 3.10 encoder would be
            // writing a different program, not different numbers.
            //
            // THE SHAPE IS READ OFF A REAL COMPILE on 3.12.3 and not reasoned
            // out. Asked for `try: n = 7 // 0` with
            // `except ZeroDivisionError: n = 3 + 4`, it writes
            // `PUSH_EXC_INFO`, `LOAD_NAME`, `CHECK_EXC_MATCH`,
            // `POP_JUMP_IF_FALSE`, `POP_TOP`, the body, `POP_EXCEPT`, a jump -
            // then `RERAISE 0` for the class that did not match and a cleanup
            // block of `COPY 3`, `POP_EXCEPT`, `RERAISE 1` with two table
            // entries pointing at it.
            //
            // THE ONE THING DONE DIFFERENTLY IS THE LAYOUT: CPython parks the
            // handler past the module's `RETURN_CONST` and has it jump back,
            // which is a code-locality choice. This writes it inline with a
            // `JUMP_FORWARD` over it. The table does not care - it holds
            // offsets - and a reader following the bytes in order can see the
            // handler belongs to the `try` above it.
            //
            // THE CLEANUP BLOCK IS NOT OPTIONAL BOOKKEEPING. If the handler
            // itself raises, the exception state `PUSH_EXC_INFO` saved has to
            // be put back, or `sys.exc_info()` stays wrong for the rest of the
            // program. None of these programs raises inside a handler, which
            // is exactly why leaving it out would have passed.
            Op::Try { body: guarded, caught, handler } => {
                // G-47: REFUSED BY NAME ON 3.10, because a `try` there is not
                // a table at all - it is `SETUP_FINALLY`, `POP_BLOCK` and
                // `JUMP_IF_NOT_EXC_MATCH` pushing and popping a block stack
                // the frame carries, and none of the five instructions below
                // exists. A container with the 3.11 shape and a 3.10 magic
                // would be loaded and then crash the interpreter, so
                // `crate::pyc::fits` refuses the same thing from the other
                // side.
                if b.py == Py::V310 {
                    return Err("a `try` cannot be written for CPython 3.10: \
it handles exceptions with a block stack and `SETUP_FINALLY`, which this \
encoder does not write. 3.12 is the lowest version a guarded body can be \
asked for"
                        .into());
                }
                let d0 = b.depth;
                // A LINE OF ITS OWN FOR THE `try:`, which is what CPython puts
                // there and costs two bytes. It is also the instruction that
                // makes an empty guarded range impossible to write by
                // accident.
                b.emit(b.c.nop, 0, 0, 0, 0);
                let g_start = b.code.len();
                emit(guarded, b)?;
                let g_end = b.code.len();
                if g_end == g_start {
                    return Err("a `try` with an empty body guards no \
instruction, so nothing in the range could raise and the handler is \
unreachable"
                        .into());
                }
                let over = b.jump(b.c.jump_forward, 0);
                let h_start = b.code.len();
                // THE MACHINE ARRIVES HERE WITH THE EXCEPTION ON THE STACK,
                // having truncated it to the depth the table entry names.
                // Nothing fell through to this point, so the depth is set
                // rather than carried.
                b.depth = d0 + 1;
                b.most = b.most.max(b.depth);
                b.emit(op::PUSH_EXC_INFO, 0, 0, 0, 1);
                let no_match = match caught {
                    crate::lowering::Caught::DivideByZero => {
                        let n = b.name("ZeroDivisionError")?;
                        b.emit(b.c.load_name, n, 0, 0, 1);
                        // THE EXCEPTION IS NOT POPPED BY THE TEST. It takes
                        // the class off the top and leaves a boolean above
                        // the exception, which is why the `POP_TOP` below is
                        // a separate instruction rather than part of the
                        // match.
                        b.emit(op::CHECK_EXC_MATCH, 0, 0, 1, 1);
                        Some(b.jump(b.c.pop_jump_if_false, 1))
                    }
                    // A BARE `except:`, WHICH IS WHAT A CATCH-ALL IS HERE.
                    // No class to load and no test - and no `RERAISE 0`
                    // either, because there is no path on which this handler
                    // declines.
                    crate::lowering::Caught::Any => None,
                };
                b.emit(b.c.pop_top, 0, 0, 1, 0);
                emit(handler, b)?;
                let h_end = b.code.len();
                b.emit(op::POP_EXCEPT, 0, 0, 1, 0);
                let done = b.jump(b.c.jump_forward, 0);
                let declined = match no_match {
                    None => None,
                    Some(at) => {
                        b.land(at)?;
                        let here = b.code.len();
                        // THE STACK HERE IS THE SAVED STATE AND THE
                        // EXCEPTION, because the jump that landed took the
                        // boolean and nothing else.
                        b.depth = d0 + 2;
                        b.most = b.most.max(b.depth);
                        b.emit(op::RERAISE, 0, 0, 1, 0);
                        Some(here)
                    }
                };
                let c_start = b.code.len();
                // AND THE MACHINE ARRIVES HERE WITH THREE: the saved state,
                // the instruction offset `lasti` asked for, and the new
                // exception. `COPY 3` reaches past the other two for the saved
                // state, which is what `POP_EXCEPT` then restores.
                b.depth = d0 + 3;
                b.most = b.most.max(b.depth);
                b.emit(op::COPY, 3, 0, 0, 1);
                b.emit(op::POP_EXCEPT, 0, 0, 1, 0);
                b.emit(op::RERAISE, 1, 0, 1, 0);
                b.land(over)?;
                b.land(done)?;
                b.depth = d0;
                // THE THREE ENTRIES, AND THE ORDER IS THE MACHINE'S: it takes
                // the first range that covers the raising instruction, so the
                // guarded body comes before the handler's own.
                //
                // `lasti` IS FALSE FOR THE BODY AND TRUE FOR THE OTHER TWO,
                // which is what the control writes. It says whether the
                // machine pushes the offset of the raising instruction under
                // the exception - the cleanup block needs it, because
                // `RERAISE 1` uses it to put the traceback back where it was.
                b.handlers.push(Range {
                    start: g_start,
                    end: g_end,
                    target: h_start,
                    depth: d0,
                    lasti: false,
                });
                b.handlers.push(Range {
                    start: h_start,
                    end: h_end,
                    target: c_start,
                    depth: d0 + 1,
                    lasti: true,
                });
                if let Some(at) = declined {
                    b.handlers.push(Range {
                        start: at,
                        end: at + 2,
                        target: c_start,
                        depth: d0 + 1,
                        lasti: true,
                    });
                }
            }
            // `raise Exception(message)`, WHICH IS A CALL AND THEN A RAISE.
            // Python has no instruction that makes an exception: the class is
            // a builtin, calling it is an ordinary call, and `RAISE_VARARGS 1`
            // takes the one object it leaves. The message is already on the
            // stack and the callable has to go under it, which is the
            // reordering `call_on_top` exists for.
            Op::Throw => {
                b.call_on_top("Exception")?;
                b.emit(b.c.raise_varargs, 1, 0, 1, 0);
            }
            Op::Line(_) => {}
            // REFUSED BY NAME, AND NAMING WHAT IS MISSING - G-46. A `class`
            // in CPython is a code object run with its own namespace, whose
            // resulting dictionary `__build_class__` is handed along with the
            // name - so it needs `LOAD_BUILD_CLASS`, a nested code object
            // that writes `__qualname__`, and `__init__` with `self`. This
            // encoder writes none of it, and the row this closes is about the
            // Ark container.
            Op::DefineClass { name, .. } => {
                return Err(format!(
                    "`class {name}` cannot be written into a `.pyc` here: a class is built \
by `LOAD_BUILD_CLASS` over a code object of its own, which this encoder does not write. \
G-46 closed this for the Ark container and not for this one"
                ))
            }
            Op::NewObjectInto { class, .. } => {
                return Err(format!(
                    "`{class}()` cannot be written into a `.pyc` here: see the refusal for \
the declaration"
                ))
            }
            Op::LoadFieldOf { object, field } => {
                return Err(format!(
                    "`{object}.{field}` cannot be written into a `.pyc` here: an attribute \
read is `LOAD_ATTR`, which this encoder does not write"
                ))
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A programme with a `def`, a `while` and a comparison in it, which is
    /// where the two versions differ in SHAPE rather than in numbers.
    #[cfg(test)]
    fn shapes() -> StackProgram {
        crate::python::compile(
            "def twice(n: int) -> int:\n    return n + n\n\n\ni = 0\nwhile i < 2:\n    \
i = i + 1\nif i == 2:\n    print(\"librarian \" + str(twice(2) + 3))\n",
        )
        .expect("the programme compiles")
    }

    /// Every code object of a body, the module's first - G-47.
    #[cfg(test)]
    fn bodies(c: CodeObject) -> Vec<CodeObject> {
        let mut all = vec![c];
        let mut seen = 0;
        while seen < all.len() {
            for k in all[seen].consts.clone() {
                if let Const::Code(inner) = k {
                    all.push(*inner);
                }
            }
            seen += 1;
        }
        all
    }

    /// The opcodes of a body, which are its even bytes on 3.10 - G-47.
    ///
    /// EVERY 3.10 INSTRUCTION IS EXACTLY TWO BYTES, caches and all, which is
    /// what makes this stepping sound there and wrong for 3.12.
    #[cfg(test)]
    fn opcodes310(code: &[u8]) -> Vec<u8> {
        code.iter().step_by(2).copied().collect()
    }

    /// NOT ONE 3.11-OR-LATER INSTRUCTION IN A 3.10 BODY - G-47.
    ///
    /// The register's rule is that a container which is accepted and broken
    /// is worse than one refused, and this is the shape of that failure: all
    /// six of these are valid 3.10 bytes meaning something else entirely, so
    /// a body carrying them imports and then runs the wrong instructions.
    #[test]
    fn a_three_ten_body_holds_no_instruction_three_ten_does_not_have() {
        for body in bodies(encode_for(&shapes(), Py::V310).expect("3.10 is written")) {
            for (code, name) in [
                (op::RESUME, "RESUME"),
                (op::CALL, "CALL"),
                (op::BINARY_OP, "BINARY_OP"),
                (op::RETURN_CONST, "RETURN_CONST"),
                (op::JUMP_BACKWARD, "JUMP_BACKWARD"),
                (op::PUSH_NULL, "PUSH_NULL"),
            ] {
                assert!(
                    !opcodes310(&body.code).contains(&code),
                    "`{}` written for 3.10 holds `{name}`",
                    body.name
                );
            }
        }
    }

    /// AND THE 3.12 BODY STILL HOLDS THEM, which is the other half: a test
    /// that only said "no 3.11 instructions" would pass on a body with no
    /// instructions at all.
    #[test]
    fn the_three_twelve_body_still_holds_the_instructions_three_twelve_has() {
        let c = encode_for(&shapes(), Py::V312).expect("3.12 is written");
        let all: Vec<u8> = bodies(c).iter().flat_map(|b| b.code.clone()).collect();
        for (code, name) in [
            (op::RESUME, "RESUME"),
            (op::CALL, "CALL"),
            (op::BINARY_OP, "BINARY_OP"),
        ] {
            assert!(all.contains(&code), "3.12 lost `{name}`");
        }
    }

    /// A 3.10 `def` PUTS ITS QUALIFIED NAME ON THE STACK - G-47.
    ///
    /// THE DIFFERENCE THAT SEGFAULTS RATHER THAN COMPLAINS. 3.10's
    /// `MAKE_FUNCTION` pops the name and then the code object; 3.11 moved the
    /// name into `co_qualname` and left one thing to pop. Measured: with the
    /// 3.11 shape under a 3.10 magic, CPython 3.10.11 crashed with no
    /// message on this very programme.
    #[test]
    fn a_three_ten_def_loads_two_constants_before_making_the_function() {
        let c = encode_for(&shapes(), Py::V310).expect("3.10 is written");
        let ops = opcodes310(&c.code);
        let at = ops
            .iter()
            .position(|o| *o == op310::MAKE_FUNCTION)
            .expect("the module makes a function");
        assert!(at >= 2, "`MAKE_FUNCTION` is the first instruction");
        assert_eq!(
            (ops[at - 2], ops[at - 1]),
            (op310::LOAD_CONST, op310::LOAD_CONST),
            "3.10 wants the code object AND the qualified name under \
`MAKE_FUNCTION`"
        );
        assert!(
            c.consts.iter().any(|k| matches!(k, Const::Str(s) if s == "twice")),
            "the qualified name is not among the constants"
        );
        // AND 3.12 LOADS ONE. The same assertion the other way round, so a
        // change that gave both versions two constants would be caught.
        let d = encode_for(&shapes(), Py::V312).expect("3.12 is written");
        let at = d
            .code
            .iter()
            .position(|o| *o == op::MAKE_FUNCTION)
            .expect("the module makes a function");
        assert_eq!(
            d.code[at - 2],
            op::LOAD_CONST,
            "3.12 wants the code object alone under `MAKE_FUNCTION`"
        );
    }

    /// 3.10's CONDITIONAL JUMP CARRIES A POSITION AND ITS FORWARD JUMP A
    /// DISTANCE - G-47.
    ///
    /// Both are checked by FOLLOWING them: the argument is read out of the
    /// body and the destination it names has to be an instruction boundary
    /// inside the body and, for the conditional, past the jump. A relative
    /// number written where 3.10 wants an absolute one lands in the middle of
    /// the body it was meant to skip, and the interpreter reads the rest as
    /// operands.
    #[test]
    fn a_three_ten_conditional_jump_names_a_position() {
        let c = encode_for(&shapes(), Py::V310).expect("3.10 is written");
        let code = &c.code;
        let mut asked = 0;
        for i in (0..code.len()).step_by(2) {
            if code[i] == op310::POP_JUMP_IF_FALSE {
                let to = code[i + 1] as usize * 2;
                assert!(
                    to > i && to <= code.len(),
                    "a conditional jump at {i} names {to}, which is not ahead of it \
inside a body of {} bytes - so the argument is a distance and not a position",
                    code.len()
                );
                asked += 1;
            }
            if code[i] == op310::JUMP_ABSOLUTE {
                let to = code[i + 1] as usize * 2;
                assert!(
                    to < i,
                    "the loop's `JUMP_ABSOLUTE` at {i} names {to}, which is not behind it"
                );
                asked += 1;
            }
        }
        // THE PROGRAMME HAS A `while` AND AN `if`, so both kinds are in it.
        // Without this the test passes on a body with no jumps.
        assert!(asked >= 2, "only {asked} jump(s) were checked");
    }

    /// A `try` IS REFUSED FOR 3.10 BY NAME - G-47.
    ///
    /// 3.10 handles exceptions with a block stack and not a table, and this
    /// encoder does not write one. The refusal is the whole point: a file
    /// with 3.11's instructions under a 3.10 magic would import.
    #[test]
    fn a_guarded_body_is_refused_for_three_ten_and_written_for_three_twelve() {
        let p = crate::python::compile(
            "try:\n    n = 7 // 0\nexcept ZeroDivisionError:\n    n = 3 + 4\n\
print(\"librarian \" + str(n))\n",
        )
        .expect("the programme compiles");
        assert!(encode_for(&p, Py::V312).is_ok(), "3.12 takes a try");
        let e = encode_for(&p, Py::V310).expect_err("3.10 has no table");
        assert!(
            e.contains("3.10") && e.contains("block stack"),
            "the refusal does not say why: {e}"
        );
    }

    /// ONLY THE TWO VERSIONS THERE IS AN INTERPRETER FOR - G-47.
    ///
    /// 3.8 and 3.9 share 3.10's layout and not its magic number; 3.11 and
    /// 3.13 share 3.12's layout and not its opcodes. Both are near misses,
    /// and a near miss here is a file that is accepted and broken.
    #[test]
    fn only_the_measured_versions_can_be_named() {
        assert_eq!(Py::from_name("3.10"), Ok(Py::V310));
        assert_eq!(Py::from_name("3.12"), Ok(Py::V312));
        for other in ["3.8", "3.9", "3.11", "3.13", "3.7", "4.0", "", "3.1O"] {
            let e = Py::from_name(other).expect_err("a near miss is refused");
            assert!(e.contains(other), "the refusal does not name `{other}`: {e}");
        }
        // THE MAGIC AND THE LAYOUT COME FROM THE SAME PLACE, so they cannot
        // drift apart: that pairing is the one an interpreter checks first
        // and crashes on second.
        assert_eq!(Py::V310.magic(), pyc::MAGIC_310);
        assert_eq!(Py::V310.layout(), pyc::Layout::Py38To310);
        assert_eq!(Py::V312.magic(), pyc::MAGIC_312);
        assert_eq!(Py::V312.layout(), pyc::Layout::Py311To313);
        assert_ne!(Py::V310.magic(), Py::V312.magic());
    }

    /// WHAT THE CONTAINER REFUSES FROM ITS OWN SIDE - G-47.
    ///
    /// `pyc::fits` is the second half of the question `encode_for` asks: the
    /// encoder refuses what it cannot WRITE for a version, and this refuses a
    /// code object whose FIELDS the layout has nowhere to put. Both, because
    /// the two are different code and a file that passes one alone is the
    /// failure this register is about.
    #[test]
    fn the_container_refuses_a_body_the_three_ten_layout_cannot_hold() {
        let ok = encode_for(&shapes(), Py::V310).expect("3.10 is written");
        assert!(pyc::fits(&ok, pyc::Layout::Py38To310).is_ok());
        let guarded = crate::python::compile(
            "try:\n    n = 7 // 0\nexcept ZeroDivisionError:\n    n = 3 + 4\n\
print(\"librarian \" + str(n))\n",
        )
        .expect("the programme compiles");
        let table = encode_for(&guarded, Py::V312).expect("3.12 is written");
        assert!(!table.exceptiontable.is_empty(), "nothing to refuse");
        let e = pyc::fits(&table, pyc::Layout::Py38To310)
            .expect_err("3.10 has no field for a table");
        assert!(
            e.to_lowercase().contains("block stack"),
            "the refusal does not say why: {e}"
        );
        // AND THE 3.11-TO-3.13 LAYOUT TAKES IT, so the refusal is about the
        // layout and not about the body.
        assert!(pyc::fits(&table, pyc::Layout::Py311To313).is_ok());
    }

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
        let mut b = Builder::new(Py::V312);
        b.emit(op::CALL, 1, op::CACHES_CALL, 0, 0);
        assert_eq!(b.code.len(), 2 + 2 * 3, "opcode, argument, three caches");
        let mut b = Builder::new(Py::V312);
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
            functions: Vec::new(),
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
            functions: Vec::new(),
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
            functions: Vec::new(),
        };
        let e = encode(&p).expect_err("pops an empty stack");
        assert!(e.contains("pops an empty stack"), "{e}");
    }

    /// THE VARINT IS THE ONE CPython'S OWN READER PARSES, held to bytes read
    /// off a real compile rather than to an argument about bit layouts.
    ///
    /// Asked for a `try` with forty statements in it, CPython 3.12.3 wrote
    /// `[132, 65, 16, 65, 29, 0, ...]` for a range `dis` prints as
    /// `8 to 166 -> 186 [0]`. Every one of those four numbers is reproduced
    /// here: 132 is `0x80 | 4`, the entry marker on a start of 4 code units;
    /// 65 and 16 are `0x40 | 1` and 16, a length of `(1 << 6) | 16`; and the
    /// target is the same two-byte shape again.
    ///
    /// A ONE-CHUNK VALUE CANNOT TELL THIS SCHEME FROM FOUR OTHERS, which is
    /// why the control had forty statements in it: every number in a short
    /// program's table fits in six bits, and an encoder that put the
    /// continuation bit in the wrong place, or wrote the chunks the other way
    /// round, would produce exactly the same bytes for all of them.
    #[test]
    fn the_exception_tables_varint_is_the_one_the_interpreter_parses() {
        let mut out = Vec::new();
        varint(&mut out, 4, true);
        assert_eq!(out, vec![132], "the entry marker or the chunk is wrong");

        let mut out = Vec::new();
        varint(&mut out, 80, false);
        assert_eq!(
            out,
            vec![65, 16],
            "a value over 63 is not two six-bit chunks with the continuation \
on the first"
        );

        let mut out = Vec::new();
        varint(&mut out, 93, true);
        assert_eq!(
            out,
            vec![193, 29],
            "the marker and the continuation do not share a byte - 193 is \
`0x80 | 0x40 | 1`, which is what the control wrote"
        );

        // AND THE WHOLE ENTRY, in the order the format wants: start, length,
        // target, then the depth with `lasti` in its bottom bit.
        let table = exception_table(&[Range {
            start: 8,
            end: 168,
            target: 186,
            depth: 0,
            lasti: false,
        }])
        .expect("the entry encodes");
        assert_eq!(
            table,
            vec![132, 65, 16, 65, 29, 0],
            "the entry is not the six bytes CPython wrote for the same range"
        );
    }

    /// A TRY IS A TABLE AND NOT AN INSTRUCTION, which is what changed in
    /// CPython 3.11 and what this encoder has to get right: there is no
    /// `SETUP_FINALLY` to emit, so a body with no table in it handles
    /// nothing however many handler instructions it carries.
    #[test]
    fn a_try_writes_three_table_entries_and_a_cleanup_block() {
        use crate::lowering::Caught;
        let p = StackProgram {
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
        let c = encode(&p).expect("encodes");
        assert!(
            !c.exceptiontable.is_empty(),
            "no table, so nothing is guarded"
        );
        // THREE ENTRIES: the body, the handler's own, and the `RERAISE 0` a
        // typed `except` needs for the class that did not match. Each begins
        // with its high bit set, which is how the reader finds them.
        let entries = c.exceptiontable.iter().filter(|b| **b & 0x80 != 0).count();
        assert_eq!(
            entries, 3,
            "the table holds {entries} entries where a typed `except` needs \
three: {:?}",
            c.exceptiontable
        );
        for want in [
            op::PUSH_EXC_INFO,
            op::CHECK_EXC_MATCH,
            op::POP_EXCEPT,
            op::RERAISE,
            op::COPY,
        ] {
            assert!(
                c.code.contains(&want),
                "the body has no {want} in it, so the handler is not the \
shape CPython's own compiler writes"
            );
        }

        // AND A BARE `except:` WRITES TWO, because there is no path on which
        // it declines - no class to test, so no `RERAISE 0` to guard.
        let any = StackProgram {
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
        let c = encode(&any).expect("encodes");
        let entries = c.exceptiontable.iter().filter(|b| **b & 0x80 != 0).count();
        assert_eq!(entries, 2, "a catch-all needs two entries, not {entries}");
        assert!(
            !c.code.contains(&op::CHECK_EXC_MATCH),
            "a bare `except:` tests a class it was not given"
        );
        assert!(
            c.code.contains(&op::RAISE_VARARGS),
            "nothing in the body raises"
        );
    }

}
