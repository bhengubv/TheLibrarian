//! Lowering — a resolved tree in, the shape the emitter wants out.
//!
//! ## Two classes, because the consumer varies here and only here
//!
//! Below this, every layer hands on one kind of thing: a token stream, a
//! syntax tree, a resolved tree. Above it, [`crate::emitter`] has two
//! consumers - machine instructions and virtual machine instructions - and
//! they want the resolved tree in genuinely different shapes.
//!
//! | class | for | what the shape is |
//! | --- | --- | --- |
//! | [`RegisterForm`] | the machine-code emitter | values in registers, a fixed number of them, control flow made explicit as blocks and jumps |
//! | [`StackForm`] | the VM-bytecode emitter | operands pushed and popped, an unbounded stack, control flow still structured |
//!
//! **This is the first place in the chain where the split appears**, and it
//! appears for a reason rather than by symmetry: a register machine has
//! sixteen of something and a stack machine has as many as you like, so
//! deciding what lives where is work one shape needs and the other does not.
//! An expression tree lowers to a stack machine almost by walking it; lowering
//! the same tree for registers is where allocation, spilling and block
//! ordering live.
//!
//! The two classes are exactly the Emitter's two consumers, and a test holds
//! them to that - if the language lists ever disagree, one of the registers in
//! this chain is wrong.
//!
//! ## Where this layer is fused today, and why that is not a shortcut
//!
//! Neither class has a module-shaped implementation in this tree, and both
//! have a working one:
//!
//! - **C and C++ lower inside the emitter.** `cc::x86` walks the resolved tree
//!   and emits assembly in one pass, with no separate IR in between. That is a
//!   real design choice and the project measured what it buys: the key for a
//!   unit comes out of the SAME parse that produces the object
//!   ([032](../experiments/032-key-from-our-own-parse/RESULT.md),
//!   [038](../experiments/038-wiring-the-own-parse-key/RESULT.md)), and a
//!   second pass over a separate IR would be the second parse
//!   [030](../experiments/030-publish-cost/RESULT.md) measured at 78-94% of a
//!   whole compile.
//! - **C# lowers inside the binder.** `cs::bind` produces a bound tree already
//!   shaped for a stack machine, and `cs::cil` encodes it.
//! - **`cxx::lower` is the one piece of this layer with its own file**, and it
//!   lowers C++ constructs into the C-shaped tree `cc::x86` already handles.
//!
//! So this register records a layer that EXISTS in every compiler and has a
//! separate home in none of ours. A chain that showed it as unimplemented
//! would be wrong, and one that showed it as a module would be fiction.

/// One kind of hand-off at the lowering layer.
pub trait Lowers {
    fn produces(&self) -> &'static str;
    fn hands_on_to(&self) -> &'static str;
    /// Whether anything in this tree produces this shape today, wherever it
    /// happens to live.
    fn lowers_today(&self) -> bool;
}

/// Values in registers, control flow in blocks. For the machine-code emitter.
pub struct RegisterForm;

impl Lowers for RegisterForm {
    fn produces(&self) -> &'static str {
        "values in registers, control flow as blocks and jumps"
    }
    fn hands_on_to(&self) -> &'static str {
        "the Emitter's machine-instruction class"
    }
    fn lowers_today(&self) -> bool {
        true
    }
}

/// Operands on a stack. For the VM-bytecode emitter.
pub struct StackForm;

impl Lowers for StackForm {
    fn produces(&self) -> &'static str {
        "operands pushed and popped on an unbounded stack"
    }
    fn hands_on_to(&self) -> &'static str {
        "the Emitter's virtual-machine class"
    }
    fn lowers_today(&self) -> bool {
        true
    }
}

pub struct Shape {
    /// THE ROW'S OWN SHORT NAME, STATED RATHER THAN INFERRED.
    ///
    /// `stages` used to derive this by searching `hands_on_to` for the word
    /// "machine", and the stack row's hand-off reads "the Emitter's
    /// virtual-machine class" - which contains it. So the stack row printed
    /// `register`, and had done since the module was written. A label worked
    /// out from a sentence is wrong the first time somebody edits the
    /// sentence.
    pub tag: &'static str,
    pub produces: &'static str,
    pub hands_on_to: &'static str,
    pub languages: &'static [&'static str],
    pub implementation: &'static str,
    pub implemented: bool,
    /// WHICH LANGUAGES OF `languages` THIS IS ACTUALLY WRITTEN FOR.
    ///
    /// The row's `languages` is the scope of the hand-off - who shares this
    /// step - and it was being read as a claim about what is done. It is not
    /// the same list, and until this field existed nothing could tell them
    /// apart: one boolean turned ten languages' worth of scope into the word
    /// "ours" on screen for three languages' worth of code.
    pub ours_for: &'static [&'static str],
    /// How much of the step is ours, with the gap named. Same three-way answer
    /// `crate::linker::PROTOCOLS` carries, for the same reason.
    pub done: crate::linker::Done,
    /// Which neighbour this layer is folded into here, and why that was a
    /// decision rather than an omission.
    pub fused_into: &'static str,
}

/// THE TWO SHAPES, DECLARED.
pub const SHAPES: &[Shape] = &[
    Shape {
        tag: "register",
        produces: "values in registers, control flow as blocks and jumps",
        hands_on_to: "the Emitter's machine-instruction class",
        languages: &["c", "c++", "rust", "swift", "go"],
        ours_for: &["c", "c++", "rust", "swift", "go"],
        done: crate::linker::Done::Ours,
        implementation: "cxx::lower turns C++ constructs into the C-shaped \
tree; the register and block work happens inside cc::x86 as it emits",
        implemented: true,
        fused_into: "THE EMITTER. cc::x86 walks the resolved tree and emits \
assembly in one pass, and that is measured rather than lazy: the unit's key \
comes out of the same parse as the object (032, 038), where a second pass over \
a separate IR is the second parse 030 measured at 78-94% of a whole compile",
    },
    Shape {
        tag: "stack",
        produces: "operands pushed and popped on an unbounded stack",
        hands_on_to: "the Emitter's virtual-machine class",
        languages: &["c#", "java", "kotlin", "arkts", "python"],
        ours_for: &["c#", "java", "kotlin", "arkts", "python"],
        done: crate::linker::Done::Ours,
        implementation: "cs::bind produces a bound tree already shaped for \
a stack machine, which cs::cil encodes. StackProgram in this module is the \
shape the OTHER four lower into, with three encoders reading it and a front \
end per language writing it: crate::java, crate::kotlin, crate::arkts and \
crate::python. This row used to say that nothing produced one from a program \
in those languages, which is what has changed",
        implemented: true,
        fused_into: "THE BINDER. A stack shape is close enough to a resolved \
expression tree that lowering it is mostly walking it - which is the same \
observation as the one that makes this layer two classes rather than one",
    },
];

pub fn all() -> Vec<Box<dyn Lowers>> {
    vec![Box::new(RegisterForm), Box::new(StackForm)]
}

// ------------------------------------------------- the stack form, concretely

/// One instruction of the stack form.
///
/// THE SHAPE [`StackForm`] DESCRIBES, AS A TYPE. The register above has
/// declared this shape since the chain was written down and nothing in the
/// tree produced one: C# lowers inside its binder, straight into
/// `cs::bind`'s own tree, so there was never a form for a second language to
/// share. The four VM targets need one between them - `crate::jvm`,
/// `crate::arkbc` and `crate::pycode` all read this - and a form each would
/// be four lowerings of the same program.
///
/// Small on purpose. These are the operations `tools/emitter.sh`'s program
/// needs and no more: a gate's program is the thing that decides which
/// instructions have to exist, and inventing the rest before a caller wants
/// them is how a module grows code nobody runs.
#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /// Push an integer constant.
    Int(i32),
    /// Push a string constant.
    Str(String),
    /// Pop two integers, push their sum.
    AddInt,
    /// Pop two integers, push the second minus the first.
    ///
    /// THE ORDER MATTERS AND IT IS THE ONE EVERY STACK MACHINE USES: the left
    /// operand is pushed first, so it is the DEEPER of the two. `AddInt` and
    /// a multiplication can be written either way round and nobody notices;
    /// these three cannot, and a calculator printing `5 - 7` for `7 - 5` is
    /// the whole reason this gate computes rather than prints.
    SubInt,
    /// Pop two integers, push their product.
    MulInt,
    /// Pop two integers, push the second divided by the first, truncated
    /// toward zero.
    DivInt,
    /// Pop two integers, push the remainder of the second divided by the
    /// first.
    ///
    /// Here because ArkTS divides the way TypeScript does - 7 / 5 is 1.4 - so
    /// an ArkTS program that wants the integer takes the remainder off first.
    /// Our forms carry no floats at all, and emitting a truncating divide for
    /// a language whose `/` is not one would print 1 here and 1.4 on the real
    /// Ark virtual machine, which is the runtime that judges it.
    RemInt,
    /// Pop an integer, push its decimal text.
    IntToStr,
    /// Pop two strings, push the second followed by the first.
    Concat,
    /// Pop a string and write it to standard output, with a line ending.
    PrintLine,
    /// Read one integer from standard input and push it.
    ///
    /// WHY THIS EXISTS AT ALL. The ten calculators this form first compiled
    /// printed four sums written into their own source. A program that takes
    /// no input cannot be told from one that prints constants - the same
    /// defect as a compiler gate whose program is a snippet beside the
    /// encoder - so the gate it passed proved nothing a reader would want.
    ///
    /// WHAT EACH RUNTIME DOES WITH IT is not the same work in each: CPython
    /// has `int(input())` and needs two calls; the JVM has no reading
    /// primitive and needs an object; and the Ark virtual machine standalone
    /// has no standard input at all. The operation is one thing; whether an
    /// encoder can honour it is per encoder, and a refusal names itself.
    ReadInt,
    /// Pop a value and store it in a local called this.
    ///
    /// BY NAME AND NOT BY SLOT, because the four encoders number their
    /// locals differently - CPython keeps names in `co_names`, the JVM
    /// numbers slots from the frame, Ark uses registers - and a slot chosen
    /// here would be right for one of them and wrong for three.
    Store(String),
    /// Push the value of the local called this.
    Load(String),
    /// Read one whitespace-separated word from standard input and push it.
    ///
    /// WHY A WORD AND NOT A LINE. The four runtimes behind this form read
    /// differently - the JVM's `Scanner.next()` takes a token, CPython's
    /// `input()` takes a line, `scanf("%s")` takes a token - and a form that
    /// promised a LINE would be a promise two of the three break. A word is
    /// what all of them deliver for input with one thing on each line, which
    /// is what the programs this compiles are given.
    ReadStr,
    /// Pop two strings, push 1 if they hold the same text and 0 if not.
    ///
    /// SEPARATE FROM THE BRANCH BELOW, because they are separate in every
    /// machine underneath: the JVM compares with `String.equals` and branches
    /// with `ifeq`, CPython with `COMPARE_OP` and `POP_JUMP_IF_FALSE`, Ark
    /// with `eq` and `jeqz`. Fusing them here would mean three encoders each
    /// taking one operation apart again.
    EqStr,
    /// Pop two integers, push 1 if they are equal and 0 if not.
    ///
    /// A SECOND OPERATION AND NOT THE SAME ONE, because the JVM has to be
    /// told: `String.equals` is a call on a reference and `if_icmpeq` reads
    /// two ints off the stack, and giving either the other's operands is a
    /// class its verifier refuses. CPython and Ark use one instruction for
    /// both and do not care, which is why this split belongs to the form
    /// rather than to a front end.
    ///
    /// WHY IT EXISTS AT ALL: the only thing the ten calculators could not do
    /// once they could pick an operator was CHECK THE DIVISOR. Three of them
    /// did - C, C++ and C# go through their own compilers - and the other
    /// seven divided by whatever they were given, which on the machine side
    /// is a hardware fault rather than a wrong answer. Text comparison could
    /// not ask whether a number is zero. This can.
    EqInt,
    /// Pop two integers, push 1 if the second is less than the first, 0 if
    /// not.
    ///
    /// THE SECOND IS THE LEFT OPERAND, the same way round as [`Op::SubInt`]
    /// and for the same reason: the left operand is pushed first, so it is
    /// the deeper of the two. `EqInt` could be written either way round and
    /// nobody would notice; this cannot, and a compiler that printed `4 < 3`
    /// for `3 < 4` would answer every one of these programs with the other
    /// arm of the branch.
    ///
    /// SIGNED, because every integer in both of these forms is.
    LtInt,
    /// Pop two integers, push their bitwise and.
    ///
    /// NOT THE LOGICAL ONE, and the distance between them is the reason
    /// [`Op::AndAlso`] exists below rather than this operation standing in
    /// for both. This is one instruction on all three machines and it reads
    /// both its operands; `&&` reads the second one only sometimes.
    AndInt,
    /// Pop two integers, push their bitwise or.
    OrInt,
    /// Pop two integers, push the second shifted left by the first.
    ///
    /// Order again, and this one is not symmetric either.
    ShlInt,
    /// Pop an integer - the left operand of a `&&`. If it is zero, push zero
    /// and run nothing else. Otherwise run `rhs`, whose one value becomes the
    /// value of the whole operation.
    ///
    /// SHORT-CIRCUITING IS CONTROL FLOW, NOT ARITHMETIC, and that is the
    /// whole argument for an operation here instead of an [`Op::AndInt`] over
    /// two zero-or-one values. `a && b` in all five of this side's languages
    /// is defined not to evaluate `b` when `a` is false, and the difference is
    /// observable the moment `b` divides, reads, calls or throws:
    /// `n != 0 && 7 / n == 1` is a correct program in Java and a division by
    /// zero in a compiler that evaluated both sides. A probe whose operands
    /// are constants cannot tell the two apart - which is exactly why the
    /// wrong one must not be what passes it.
    ///
    /// AND IT IS STRUCTURED, which is what [`StackForm`] says this shape's
    /// control flow is. The register form carries no equivalent on purpose:
    /// that shape is labels and jumps, so a front end writing one emits the
    /// jumps itself, and the only subtlety there - writing the destination
    /// before the first jump, so no path leaves it unwritten - belongs to the
    /// front end rather than to the form.
    ///
    /// `rhs` LEAVES EXACTLY ONE VALUE, and it is an expression rather than a
    /// statement list for that reason: the two arms of [`Op::If`] have to
    /// leave the stack as they found it, and the two sides of this have to
    /// leave one value each. They are different rules, so they are different
    /// operations.
    AndAlso {
        /// The right operand, run only when the left one is not zero.
        rhs: Vec<Op>,
    },
    /// Pop an integer; run `then` if it is not zero and `otherwise` if it is.
    ///
    /// STRUCTURED, WHICH IS WHAT THIS SHAPE SAYS IT IS. [`StackForm`] has
    /// described its control flow as structured since the chain was written
    /// down, against [`RegisterForm`]'s "blocks and jumps" - so a branch here
    /// is an operation with two arms inside it rather than a label and a
    /// jump. The three encoders all turn it back into a jump, because all
    /// three machines have jumps and none has an `if`; what they do NOT have
    /// to do is work out where the arms begin and end, which is the part a
    /// label would make them re-derive.
    ///
    /// BOTH ARMS LEAVE THE STACK AS THEY FOUND IT, and [`StackProgram::depth`]
    /// refuses a program where one does not. A branch whose arms disagree
    /// about the depth gives the container one `max_stack` for two different
    /// programs, and which one runs depends on the input.
    If {
        /// Run when the condition is not zero.
        then: Vec<Op>,
        /// Run when it is. Empty for an `if` with no `else`.
        otherwise: Vec<Op>,
    },
    /// Run `cond`; if what it leaves is not zero, run `body` and go round
    /// again. Leave the loop the first time it leaves zero.
    ///
    /// THE CONDITION LIVES INSIDE THE LOOP, AND THAT IS THE WHOLE DIFFERENCE
    /// FROM [`Op::If`]. A branch's condition is computed by the operations
    /// BEFORE it and tested once. A loop's has to be computed again every
    /// round, so the operations that compute it are held here rather than
    /// left outside - a form that kept them outside would encode
    /// `while n == 0` as a test of the value `n` held before the loop, which
    /// never changes, and every such program would spin forever on a machine
    /// while looking right on the page.
    ///
    /// `cond` LEAVES EXACTLY ONE VALUE AND `body` LEAVES NONE, which
    /// [`StackProgram::depth`] insists on for the reason the branch above
    /// gives: one `max_stack` is written for the whole method, and a round
    /// that grew the stack would overflow a frame that verified - after some
    /// number of rounds nobody can read off the page.
    ///
    /// NOTHING HERE SAYS WHICH WAY A JUMP GOES. The three encoders turn this
    /// back into a test and two jumps, one of them backwards, and their
    /// offset rules genuinely differ - the JVM counts from the branch's own
    /// address, CPython in instruction units from the end of the jump, Ark
    /// from the jump's own address. That is three encoders' work, and a form
    /// that named an offset here would be deciding it for one of them.
    While {
        /// Worked out before every round; leaves one value to test.
        cond: Vec<Op>,
        /// Run while that value is not zero. Leaves the stack as it found it.
        body: Vec<Op>,
    },
    /// Leave the entry point.
    Return,
    /// Call a function THIS UNIT DEFINES: pop `args` values - the last
    /// argument on top - and push what it hands back, if it hands anything
    /// back.
    ///
    /// THE NAME AND A COUNT, AND NOTHING ELSE. The signature lives on
    /// [`StackFunc`], where the declaration put it, so a call site carries no
    /// types for the three encoders to disagree about - the same argument
    /// [`Op::Store`] makes about a local's slot. What the count is FOR is
    /// [`StackProgram::depth`]: a call's effect on the stack cannot be read
    /// off its name.
    CallHere {
        /// Which function of this unit.
        name: String,
        /// How many values it takes off the stack.
        args: usize,
    },
    /// Push a new array of `len` numbers, every one of them zero.
    ///
    /// EMPTY AND THEN FILLED, rather than built from the top `len` values of
    /// the stack. Those are the same thing on CPython - `BUILD_LIST` takes
    /// them - and they are NOT the same thing on the JVM, where `iastore`
    /// wants the array reference and the index UNDERNEATH the value: an array
    /// built from values already pushed would have to be reordered through a
    /// temporary on every store. Zero is also what `int[2]` holds in Java and
    /// Kotlin before anything is written, so the operation matches a real
    /// language's own meaning rather than only the encoders' convenience.
    NewArray { len: usize },
    /// Push `name[at]`, where `name` is a local holding an array.
    ///
    /// THE ARRAY IS A NAMED LOCAL AND NOT A STACK VALUE, which is the same
    /// decision as [`Op::Load`] and made for the same reason twice over: Ark's
    /// `ldobjbyindex` reads the object out of the accumulator and its index
    /// out of an IMMEDIATE, and the JVM's `aload` is how an array reference
    /// gets onto the stack at all. A front end that writes `[3, 4][0]` with no
    /// name in it mints one, the way `crate::pycode` mints a temporary.
    ///
    /// AND THE INDEX IS A CONSTANT. See [`RegOp::Index`]: the register form
    /// has no bounds check to write, so an index it cannot prove is refused -
    /// and a form with a computed index on three machines and a constant one
    /// on three others would be two forms. The three languages whose machines
    /// DO check (`java`, `kotlin`, `python`, `arkts`) therefore give up
    /// something they could have had, and that is written down rather than
    /// quietly true.
    IndexOf { name: String, at: usize },
    /// Pop a number and store it at `name[at]`.
    SetIndexOf { name: String, at: usize },
    /// Pop one value and leave the current function with it.
    ///
    /// AND NOT [`Op::Return`], WHICH LEAVES THE ENTRY POINT. The two are
    /// different contracts and the JVM makes the difference an instruction:
    /// `main` is `void` and ends in `return`, a function handing back an
    /// integer ends in `ireturn`, and one handing back a string in `areturn`.
    /// A single operation would have the encoder guess which, from a frame it
    /// has already written.
    ReturnValue,
    /// Push a double constant.
    ///
    /// AN f64 IN THE OPERATION AND NOT AN INDEX INTO A POOL. Two of the three
    /// machines hold a double in their constant pool and one does not, and
    /// their pools are numbered differently - so an index decided here would
    /// be right for one encoder and meaningless to the others, which is the
    /// same argument [`Op::Store`] makes about a local's slot.
    Float(f64),
    /// Pop two doubles, push their sum.
    AddFloat,
    /// Pop two doubles, push the second minus the first.
    ///
    /// THE ORDER, AGAIN, AND IT MATTERS MORE HERE THAN IT DOES FOR INTEGERS:
    /// a subtraction the wrong way round gives the negation of the answer,
    /// which for `3.5 - 3.5` is zero either way. The deeper operand is the
    /// left one, the same as [`Op::SubInt`].
    SubFloat,
    /// Pop two doubles, push their product.
    MulFloat,
    /// Pop two doubles, push the second divided by the first.
    ///
    /// NO CHECK AND NO TRAP. Dividing a double by zero is infinity in IEEE
    /// 754 and in all three of these machines, which is not what
    /// [`Op::DivInt`] does on any of them - said here rather than left for
    /// somebody to find out from a program that printed `inf`.
    DivFloat,
    /// Pop an integer, push it as a double.
    IntToFloat,
    /// Pop a double, push it as an integer, truncated toward zero.
    ///
    /// TRUNCATION AND NOT ROUNDING, because that is what every one of the
    /// seven languages' own conversion does - `as i32`, `Int(d)`, `int(d)`,
    /// `(int) d`, `d.toInt()` - and a form that rounded would print 4 for
    /// `Int(3.5)` where every one of those compilers prints 3.
    FloatToInt,
    /// Pop a double, push its text.
    ///
    /// A THIRD CONVERSION AND NOT [`Op::IntToStr`] WITH A WIDER INPUT,
    /// because the three machines do not agree on what the text IS. 7.0
    /// prints as `7.0` from Java's `String.valueOf(double)` and from
    /// CPython's `str`, and as `7` from the Ark virtual machine, which is
    /// JavaScript's rule. The operation says "the text this machine would
    /// print"; it does not promise one spelling across the three, and a form
    /// that promised one would be making two of the encoders lie.
    FloatToStr,
    /// The operations after this one came from this line of the source.
    ///
    /// NOT AN OPERATION THE MACHINE RUNS. It pushes nothing, pops nothing and
    /// emits no byte; what it does is let an encoder write down WHERE the
    /// next byte came from. The JVM's `LineNumberTable` is the attribute that
    /// turns a crash into `T.java:2`, and it maps a bytecode offset to a
    /// source line - a mapping only the encoder can build, because only the
    /// encoder knows the offset, and only the front end knows the line.
    ///
    /// WHY A MARKER AND NOT A FIELD ON EVERY OPERATION. A line on each `Op`
    /// would be a field that thirty-odd arms carry and three encoders ignore,
    /// and every front end would have to fill it in for operations it
    /// synthesises - a concatenation's `IntToStr` has no line of its own. A
    /// marker is emitted where a front end genuinely knows the answer, which
    /// is at the head of a statement, and nowhere else.
    ///
    /// AN ENCODER MAY IGNORE IT, and two of the three do: a `.pyc` carries
    /// its line table in a different shape and the Ark container carries none
    /// at all. Ignoring it is correct rather than a gap, because the marker
    /// says what the source was, not what the container must hold.
    Line(u32),
    /// Run `body`. If it raises something `caught` matches, run `handler`
    /// instead of the rest of `body` and carry on after the whole operation.
    ///
    /// STRUCTURED, LIKE [`Op::If`] AND [`Op::While`], AND FOR THE SAME REASON
    /// TWICE OVER. All three machines express a handler as a RANGE - the JVM's
    /// `exception_table` holds `start_pc`, `end_pc`, `handler_pc`; CPython's
    /// `co_exceptiontable` holds a start, a length and a target; Ark's code
    /// item holds `start_pc`, `length` and a catch list - and a range is two
    /// offsets, which only the encoder knows. A form that carried offsets here
    /// would be deciding them for one of the three.
    ///
    /// BOTH LISTS LEAVE THE STACK AS THEY FOUND IT, and [`StackProgram::depth`]
    /// refuses a program where one does not - the same rule a branch's arms
    /// follow. There is a second rule here that a branch has no need of: A TRY
    /// MAY NOT BEGIN WITH ANYTHING ON THE STACK. All three machines CLEAR the
    /// operand stack when they enter a handler and then push the exception, so
    /// anything the guarded code was sitting on top of is gone by the time the
    /// handler runs - and the JVM's verifier says so in as many words: the
    /// frame at a handler has exactly one entry on its stack. A try inside an
    /// expression would lose the operands under it with no instruction
    /// anywhere to blame.
    ///
    /// THE EXCEPTION OBJECT IS DROPPED AND NOT BOUND. `catch (e)` parses in
    /// all four front ends and the name goes nowhere: this form has three
    /// kinds and none of them is a reference, so a local holding an exception
    /// would be typed `a number` on the JVM - and `istore` on a reference is a
    /// class its verifier refuses to load. A fourth kind whose only operation
    /// is "store it" would be a write-only local, which is worse than saying
    /// so. What a handler can do is everything the form can already do, which
    /// is what these programs ask of it.
    Try {
        /// The guarded operations.
        body: Vec<Op>,
        /// Which raise this handler takes.
        caught: Caught,
        /// Run when one of those is raised inside `body`.
        handler: Vec<Op>,
    },
    /// Pop a string and raise a machine-native error carrying it as its
    /// message.
    ///
    /// A STRING AND NOT AN EXCEPTION, because the form has no exception to
    /// push. What each encoder builds out of it is that machine's own error
    /// class - `java/lang/RuntimeException`, Python's `Exception`,
    /// JavaScript's `Error` - which is the same promise [`Op::FloatToStr`]
    /// makes: the thing this machine would have made, not one spelling across
    /// the three.
    ///
    /// NOTHING AFTER IT RUNS, and the measurement below does not know that: it
    /// counts this as one pop and no push and goes on. That is deliberately
    /// the conservative direction - a `max_stack` worked out over unreachable
    /// code is too large and never too small, and too large costs words
    /// nothing uses while too small is refused at load.
    Throw,
    /// Declare a class whose fields have constant initial values, and bind it
    /// to its name - G-46.
    ///
    /// WHAT A CLASS IS HERE IS A SHAPE AND A CONSTRUCTOR, and nothing else:
    /// no methods, no inheritance, no field a program can write. That is not
    /// a smaller version of the general thing - it is the WHOLE of what the
    /// row asks for, which is a record that holds a field, and every machine
    /// builds the same object out of it.
    ///
    /// THE INITIAL VALUES ARE CONSTANTS AND THE CONSTRUCTOR IS SYNTHESISED.
    /// `class R { v: number = 7 }` has no constructor on the page, and the
    /// one the real compiler writes for it is `ldai 7; stobjbyname v, this`
    /// and a return - measured, from `es2abc --dump-assembly` on exactly this
    /// programme. An encoder can write that from the field list alone, so the
    /// form carries the fields rather than a [`StackFunc`] with a `this` the
    /// other two machines would have to invent.
    ///
    /// IT LEAVES THE STACK AS IT FOUND IT. The binding is to the name, the
    /// way [`Op::Store`] binds one, and not to a value on the stack: a class
    /// is not a value this form has a kind for.
    DefineClass {
        /// What the class is called, and what [`Op::NewObject`] names.
        name: String,
        /// Each field, in declaration order, with the value it starts at.
        fields: Vec<(String, Lit)>,
    },
    /// Build an instance of a class [`Op::DefineClass`] declared and bind it
    /// to a local - G-46.
    ///
    /// INTO A NAMED LOCAL AND NOT ONTO THE STACK, and that is the one
    /// decision in this row worth arguing about. An object is not any of this
    /// form's three [`Kind`]s, so an object on the stack would need a fourth -
    /// and a fourth kind is not a word: on the JVM a reference occupies one
    /// slot where a double occupies two, `istore` on one is a class the
    /// verifier refuses to load, and every place that counts slots would have
    /// to learn it. For a record built once and read by name - which is what
    /// this row asks for and what every programme here writes - the local IS
    /// where the object lives, so the form says so and the stack never holds
    /// one. An object-valued expression is refused by name rather than
    /// half-typed.
    ///
    /// NO ARGUMENTS, because the constructor takes none: the field values are
    /// in the declaration. A constructor with parameters is a second thing
    /// and is refused by name rather than half-written.
    NewObjectInto {
        /// The class, which must be one this program declares.
        class: String,
        /// The local the instance is bound to.
        local: String,
    },
    /// Push one field of the object a local holds - G-46.
    ///
    /// BY NAME AND NOT BY INDEX, which is the opposite of [`Op::IndexOf`] next
    /// door and is the machines' own difference: an Ark field is reached with
    /// `ldobjbyname` against a string in the file's own table, and a JVM field
    /// with `getfield` against a name-and-type. Neither has an index to use.
    LoadFieldOf {
        /// The local holding the object. See [`Op::NewObjectInto`] for why it
        /// is a name here rather than a value on the stack.
        object: String,
        /// Which field. Refused if the object's class has no such one.
        field: String,
    },
}

/// A value that is known where it is written - G-46.
///
/// THE THREE KINDS THE FORM ALREADY HAS, which is the point: a field's
/// initial value is a constant of the same vocabulary as everything else
/// here, so it needs no new kind and no new conversion. See [`Kind`].
#[derive(Clone, Debug, PartialEq)]
pub enum Lit {
    /// A whole number.
    Int(i32),
    /// A number written with a fractional part.
    Float(f64),
    /// A string.
    Str(String),
}

impl Lit {
    /// Which kind of value this is, for the arithmetic every form checks.
    pub fn kind(&self) -> Kind {
        match self {
            Lit::Int(_) => Kind::Int,
            Lit::Float(_) => Kind::Float,
            Lit::Str(_) => Kind::Str,
        }
    }
}

/// What a handler takes.
///
/// A KIND AND NOT A CLASS NAME, which is the same argument [`Op::Store`]
/// makes about a local's slot: the three machines spell their exception
/// hierarchies differently and share none of it. A divide by zero is
/// `java.lang.ArithmeticException` on the JVM, `ZeroDivisionError` in CPython
/// and nothing at all on the Ark virtual machine - where `7 / 0` is
/// `Infinity`, because that machine runs JavaScript's arithmetic and
/// JavaScript has no integer division to fault. So a front end that wrote
/// `"ArithmeticException"` here would be handing two encoders a name they
/// cannot look up, and one of them would have to guess which of its own
/// classes was meant.
///
/// TWO, AND BOTH ARE ASKED FOR BY A PROGRAM. The four programs this closes
/// G-21 with are three divisions by zero and one `throw`, and those are
/// exactly the two shapes: catch the arithmetic fault, or catch whatever
/// comes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Caught {
    /// The error an integer division by zero raises.
    ///
    /// AND NOT EVERY MACHINE HAS ONE. Ark divides the way JavaScript does, so
    /// there is no raise to catch and `crate::arkbc` refuses this by name
    /// rather than writing a handler that can never run. That refusal is the
    /// honest answer for that machine and it is why this is a kind rather
    /// than a class: a name would have had the encoder silently write a catch
    /// for a class the runtime never throws.
    DivideByZero,
    /// Anything at all.
    ///
    /// The JVM writes `catch_type = 0`, CPython a handler with no
    /// `CHECK_EXC_MATCH` in front of it, and Ark a catch block whose
    /// `type_idx` is zero. All three already have the concept, which is why
    /// this one needs no refusal anywhere.
    Any,
}

impl Caught {
    /// The word for this in an error message.
    pub fn word(self) -> &'static str {
        match self {
            Caught::DivideByZero => "a division by zero",
            Caught::Any => "anything",
        }
    }
}

/// What a value in the stack form is.
///
/// TWO, AND THE FORM ITSELF DID NOT NEED THEM UNTIL NOW. The JVM numbers its
/// locals and types them: `istore` on a reference is a class the verifier
/// refuses to load. So the moment a program stores a STRING in a local - which
/// is what reading an operator and remembering it is - something has to say
/// which of the two it is, and the operations are what say it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Int,
    Str,
    /// A double.
    ///
    /// THE THIRD, AND THE JVM IS AGAIN WHY THERE HAS TO BE ONE. A double
    /// occupies TWO local slots and two stack words there, and `istore` on
    /// one is a class the verifier refuses to load - so a form that called a
    /// double a number would give the encoder one slot for a value that needs
    /// two, and the frame after it would be off by one for every local that
    /// followed.
    ///
    /// SINGLE PRECISION IS NOT HERE. Every one of the seven languages this
    /// form serves writes an unsuffixed `3.5` as a double - Rust's `f64`,
    /// Swift's `Double`, Go's `float64`, Java's and Kotlin's `double`,
    /// Python's `float`, ArkTS's `number` - so one kind covers the literal
    /// each of them actually writes. A `float` would be a second kind, four
    /// more instructions per machine and a second rounding, for a literal
    /// none of these programs has.
    Float,
    /// AN ARRAY OF NUMBERS, AND NOT AN ARRAY OF ANYTHING.
    ///
    /// `Kind` IS `Copy` AND AN ELEMENT TYPE WOULD END THAT: `Array(Box<Kind>)`
    /// is a heap allocation in a type that is passed by value through every
    /// one of these functions, and `Array(Array(Int))` is a shape no front
    /// end here can write anyway. So this is ONE kind for the one array the
    /// seven languages' programs build, and an array of strings, of doubles or
    /// of arrays is refused BY NAME rather than typed wrongly - which is the
    /// honest version of "no type system" getting one step smaller.
    IntArray,
}

impl Kind {
    /// The word for this kind in an error message.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Int => "a number",
            Kind::Str => "a string",
            Kind::Float => "a double",
            Kind::IntArray => "an array of numbers",
        }
    }

    /// How many local slots and stack words a value of this kind takes.
    ///
    /// ONE FOR TWO OF THEM AND TWO FOR A DOUBLE, which is the JVM's rule and
    /// nobody else's: CPython's stack holds objects and Ark's registers hold
    /// tagged values, so both count one. The number lives here rather than in
    /// `crate::jvm` because `max_locals` is written into the container before
    /// a byte of the body, and the slot a later local gets depends on it.
    pub fn slots(self) -> u8 {
        match self {
            // AN ARRAY REFERENCE IS ONE SLOT, however long the array is: the
            // elements live in the object and not in the frame. That is true
            // on all three of these machines and NOT true of the register
            // form, where an array IS frame slots - which is why the two
            // forms carry it differently.
            Kind::Int | Kind::Str | Kind::IntArray => 1,
            Kind::Float => 2,
        }
    }
}

/// A program in the stack form: a name and a list of operations.
///
/// No labels and no jumps, which is the difference from [`RegisterForm`]
/// rather than an omission: control flow in this shape is STRUCTURED, and
/// [`Op::If`] and [`Op::While`] are what that means - a branch is an
/// operation holding its two arms and a loop one holding its condition and
/// its body, so their boundaries are in the form rather than worked out from
/// where the jumps land.
///
/// This paragraph used to say "no blocks and no jumps", and that was true
/// until the ten calculators had to be told WHICH operator to apply. The loop
/// arrived the same way, with G-18: a shape with no way round is a shape that
/// compiles arithmetic and no program.
/// One function of the stack form that is not the entry point.
///
/// ITS SIGNATURE IS DECLARED AND ITS LOCALS ARE NOT, which looks inconsistent
/// and is the one thing that cannot be otherwise. A local's kind falls out of
/// the operations - [`StackProgram::locals`] walks them with an abstract
/// stack, the way the JVM's own verifier does - because every write to it is
/// in the body. A call's RESULT is not: nothing at the call site says what
/// comes back, and the callee may be below the caller in the file. So the one
/// thing a call site cannot derive is the one thing written down, which is
/// also what every one of these languages writes at the declaration.
#[derive(Clone, Debug)]
pub struct StackFunc {
    /// What an [`Op::CallHere`] names it by.
    pub name: String,
    /// Each parameter, in order, with what it holds.
    ///
    /// NAMED, UNLIKE THE REGISTER FORM'S COUNT, because this side's locals
    /// are named: the body reads a parameter with [`Op::Load`] and the
    /// encoders number the locals themselves, parameters first, which is what
    /// both the JVM and CPython require.
    pub params: Vec<(String, Kind)>,
    /// What it hands back, or `None` if it hands back nothing.
    ///
    /// AN OPTION AND NOT A KIND, because the entry point is one of these too
    /// when [`StackProgram::parts`] hands it over, and `main` hands back
    /// nothing. A kind with a fourth "void" member would put a value's
    /// vocabulary on something that is not a value.
    pub returns: Option<Kind>,
    /// The operations, in order.
    pub ops: Vec<Op>,
}

#[derive(Clone, Debug)]
pub struct StackProgram {
    /// What the entry point is called. The JVM wants this to match the file.
    pub name: String,
    /// The operations, in order.
    pub ops: Vec<Op>,
    /// Every other function of the same unit.
    pub functions: Vec<StackFunc>,
}

impl StackProgram {
    /// The program every row of the emitter gate runs.
    ///
    /// IT COMPUTES ITS ANSWER. `3 + 4` and not `7`: the four bytecode
    /// containers in this tree already hold a hand-written body that prints
    /// `librarian 7`, so a gate that accepted a printed constant would pass
    /// on those and prove nothing about an emitter. The addition, the
    /// conversion and the concatenation all have to survive encoding.
    pub fn demo(name: &str) -> StackProgram {
        StackProgram {
            name: name.to_string(),
            ops: vec![
                Op::Str("librarian ".into()),
                Op::Int(3),
                Op::Int(4),
                Op::AddInt,
                Op::IntToStr,
                Op::Concat,
                Op::PrintLine,
                Op::Return,
            ],
            functions: Vec::new(),
        }
    }

    /// Every function of this unit, the entry point first.
    ///
    /// The same answer [`RegisterProgram::parts`] gives, for the same reason:
    /// the entry point's contract differs - a name the runtime demands, and
    /// nothing handed back - and an encoder that had to know that would have
    /// the asymmetry copied into it.
    pub fn parts(&self) -> Vec<StackFunc> {
        let mut out = vec![StackFunc {
            name: self.name.clone(),
            params: Vec::new(),
            returns: None,
            ops: self.ops.clone(),
        }];
        out.extend(self.functions.iter().cloned());
        out
    }

    /// Refuse a unit no encoder should be asked to emit.
    ///
    /// The three things only the unit can answer: a call naming a function
    /// that is not here, two functions with one name, and a function whose
    /// body does not end by handing back what it declares. The first two
    /// would be an undefined symbol or a silently chosen duplicate; the third
    /// is a frame the JVM's verifier refuses to load, which is the good case,
    /// and a `None` back from CPython, which is not.
    pub fn check(&self) -> Result<(), String> {
        let parts = self.parts();
        let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for f in &parts {
            if !seen.insert(f.name.as_str()) {
                return Err(format!(
                    "two functions in this unit are called `{}`",
                    f.name
                ));
            }
        }
        for f in &parts {
            for o in self.every_of(f) {
                if let Op::CallHere { name, args } = o {
                    let callee = parts.iter().find(|g| &g.name == name).ok_or_else(|| {
                        format!(
                            "`{}` calls `{name}`, which this unit does not define",
                            f.name
                        )
                    })?;
                    if callee.params.len() != *args {
                        return Err(format!(
                            "`{}` calls `{name}` with {args} argument(s) and \
`{name}` declares {}",
                            f.name,
                            callee.params.len()
                        ));
                    }
                }
            }
            self.depth_of(f)?;
            self.locals_of(f)?;
            match f.returns {
                Some(_) if !matches!(f.ops.last(), Some(Op::ReturnValue)) => {
                    return Err(format!(
                        "`{}` declares a result and does not end by handing one \
back. A function that runs off its end hands back whatever the machine has - \
`None` in CPython, and a frame the JVM refuses to load",
                        f.name
                    ))
                }
                None if f.ops.iter().any(|o| matches!(o, Op::ReturnValue)) => {
                    return Err(format!(
                        "`{}` hands back a value and declares none",
                        f.name
                    ))
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// How deep the operand stack gets, and what it ends with.
    ///
    /// Every one of the three encoders has to declare a stack depth to its
    /// container - the JVM's `max_stack`, CPython's `co_stacksize`, Ark's
    /// number of registers - and a figure that is too small is a verifier
    /// error in one of them and a silent overwrite in another. Computed once
    /// here rather than counted three times.
    pub fn depth(&self) -> Result<usize, String> {
        self.depth_of(&self.parts()[0])
    }

    /// As [`StackProgram::depth`], for one function of the unit.
    pub fn depth_of(&self, f: &StackFunc) -> Result<usize, String> {
        let funcs = self.parts();
        let (at, most) = measure(&f.ops, 0, &funcs)?;
        if at != 0 {
            return Err(format!(
                "the program ends with {at} value(s) still on the stack. \
Every operand pushed has to be consumed, or the container is asked for a \
frame that outlives the method"
            ));
        }
        Ok(most as usize)
    }

    /// Every operation in the program, the arms of its branches included.
    ///
    /// WHY THE ENCODERS NEED THIS AND NOT `ops`. Two of the three number
    /// their locals before they emit a byte - the JVM's `max_locals` and
    /// Ark's register count both go in the container ahead of the body - so
    /// they have to see every `Store` there is. A walk over `ops` alone stops
    /// at the outside of a branch, and a local first stored INSIDE one would
    /// get no slot and a panic, or worse a slot somebody else is using.
    pub fn every(&self) -> Vec<&Op> {
        self.every_in(&self.ops)
    }

    /// As [`StackProgram::every`], for one function of the unit.
    ///
    /// BY REFERENCE INTO THE FUNCTION'S OWN `ops`, which is why this takes a
    /// `&StackFunc` and not an index: [`StackProgram::parts`] hands out
    /// copies, and a walk over a copy that outlived it would borrow nothing.
    pub fn every_of<'a>(&self, f: &'a StackFunc) -> Vec<&'a Op> {
        self.every_in(&f.ops)
    }

    fn every_in<'a>(&self, ops: &'a [Op]) -> Vec<&'a Op> {
        let mut out = Vec::new();
        fn walk<'a>(ops: &'a [Op], out: &mut Vec<&'a Op>) {
            for o in ops {
                out.push(o);
                match o {
                    Op::If { then, otherwise } => {
                        walk(then, out);
                        walk(otherwise, out);
                    }
                    // A LOOP HOLDS ITS CONDITION AS WELL AS ITS BODY, and the
                    // condition is where a counting loop's `Load` is. A walk
                    // that missed it would leave the JVM a local it never
                    // numbered.
                    Op::While { cond, body } => {
                        walk(cond, out);
                        walk(body, out);
                    }
                    // AND A SHORT-CIRCUIT HOLDS ITS RIGHT SIDE, which is
                    // where a `Load` can live too: `n != 0 && n < 4` reads
                    // the local twice and the second read is in here.
                    Op::AndAlso { rhs } => walk(rhs, out),
                    // AND A TRY HOLDS TWO LISTS, either of which may be the
                    // only place a local is stored: `n` assigned in a handler
                    // and nowhere else would get no slot on the JVM and a
                    // panic here.
                    Op::Try { body, handler, .. } => {
                        walk(body, out);
                        walk(handler, out);
                    }
                    _ => {}
                }
            }
        }
        walk(ops, &mut out);
        out
    }

    /// Whether anything in the program reads from standard input.
    ///
    /// Asked by [`crate::jvm`] before it emits anything, because the one
    /// Scanner a reading program needs is made in the prologue.
    pub fn reads(&self) -> bool {
        self.every()
            .iter()
            .any(|o| matches!(o, Op::ReadInt | Op::ReadStr))
    }

    /// Each named local, in the order it is first stored, and what it holds.
    ///
    /// WORKED OUT FROM THE OPERATIONS, because nothing else could say it.
    /// `Store` carries a name and not a type - the four encoders number and
    /// type their locals differently, so a type decided by a front end would
    /// be a type three of them have to ignore - and the JVM is the one that
    /// cannot ignore it: `istore` on a reference is a class its verifier
    /// refuses to load. So this walks the program with an abstract stack, the
    /// same way that verifier does, and the answer falls out of the
    /// operations rather than being declared beside them.
    ///
    /// A name stored as both kinds is REFUSED. The JVM would give it one slot
    /// and two types, and which one the frame holds would depend on the
    /// input.
    pub fn locals(&self) -> Result<Vec<(String, Kind)>, String> {
        self.locals_of(&self.parts()[0])
    }

    /// As [`StackProgram::locals`], for one function of the unit.
    ///
    /// ITS PARAMETERS COME FIRST AND IN ORDER, because that is where both
    /// machines that number locals put them: the JVM gives slot 0 to the
    /// first parameter of a static method, and CPython's `co_varnames` begins
    /// with them. An encoder that numbered them in the order the body first
    /// touched them would hand a caller's argument to the wrong name.
    pub fn locals_of(&self, f: &StackFunc) -> Result<Vec<(String, Kind)>, String> {
        let funcs = self.parts();
        let mut known: std::collections::BTreeMap<String, Kind> =
            std::collections::BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for (n, k) in &f.params {
            if known.insert(n.clone(), *k).is_some() {
                return Err(format!(
                    "`{}` declares two parameters called `{n}`",
                    f.name
                ));
            }
            order.push(n.clone());
        }
        let mut shapes = Shapes::default();
        kinds(
            &f.ops,
            &mut Vec::new(),
            &mut known,
            &mut order,
            &funcs,
            f.returns,
            &mut shapes,
        )?;
        Ok(order
            .into_iter()
            .map(|n| {
                let k = known[&n];
                (n, k)
            })
            .collect())
    }
}

/// How deep `ops` goes, starting from a stack already `at` deep.
///
/// Returns where the stack ends up and the deepest it got. Recursive because
/// [`Op::If`] holds programs, and the arms are measured from the depth the
/// condition leaves rather than from zero.
fn measure(ops: &[Op], at: i32, funcs: &[StackFunc]) -> Result<(i32, i32), String> {
    let mut at = at;
    let mut most = at;
    for (i, op) in ops.iter().enumerate() {
        if let Op::If { then, otherwise } = op {
            at -= 1;
            if at < 0 {
                return Err(format!(
                    "operation {i} ({op:?}) takes 1 operand and the stack \
holds {} at that point. A program that pops an empty stack is not a program \
the encoders can be asked about",
                    at + 1
                ));
            }
            let (then_at, then_most) = measure(then, at, funcs)?;
            let (else_at, else_most) = measure(otherwise, at, funcs)?;
            // BOTH ARMS HAVE TO LEAVE IT WHERE THEY FOUND IT. One `max_stack`
            // is written for the whole method, and an arm that returns a
            // different depth makes the figure right for one input and wrong
            // for another.
            if then_at != at || else_at != at {
                return Err(format!(
                    "a branch's arms leave the stack {then_at} and \
{else_at} deep, where it was {at} before the branch. Both arms are statement \
lists and have to leave it as they found it - the container is given one \
stack depth for the whole method"
                ));
            }
            most = most.max(then_most).max(else_most);
            continue;
        }
        if let Op::While { cond, body } = op {
            // THE CONDITION IS MEASURED FROM THE DEPTH THE LOOP STARTS AT,
            // because that is what it finds on every round: the stack it is
            // given the first time is the stack the body gives it back.
            let (cond_at, cond_most) = measure(cond, at, funcs)?;
            if cond_at != at + 1 {
                return Err(format!(
                    "operation {i} is a loop whose condition leaves the stack \
{cond_at} deep where it was {at} before it. A condition has to leave exactly \
one value for the test to take, and this one leaves {}",
                    cond_at - at
                ));
            }
            // The test takes the condition's value, which puts the stack back
            // where the loop found it before the body runs.
            let (body_at, body_most) = measure(body, at, funcs)?;
            if body_at != at {
                return Err(format!(
                    "a loop's body leaves the stack {body_at} deep, where it \
was {at} when the round began. A body that does not leave it as it found it \
grows the stack by that much every round, and the container is given one \
stack depth for the whole method"
                ));
            }
            most = most.max(cond_most).max(body_most);
            continue;
        }
        if let Op::AndAlso { rhs } = op {
            at -= 1;
            if at < 0 {
                return Err(format!(
                    "operation {i} ({op:?}) takes 1 operand and the stack \
holds {} at that point. A program that pops an empty stack is not a program \
the encoders can be asked about",
                    at + 1
                ));
            }
            // THE RIGHT SIDE LEAVES ONE VALUE, not the stack as it found it.
            // That is the difference from a branch's arms and it is not a
            // relaxation: the value of `a && b` is either that one value or
            // the zero the left side short-circuits to, so both paths through
            // this operation leave exactly one - which is what the `at + 1`
            // below records.
            let (rhs_at, rhs_most) = measure(rhs, at, funcs)?;
            if rhs_at != at + 1 {
                return Err(format!(
                    "operation {i} is a short-circuit `&&` whose right side \
leaves the stack {rhs_at} deep where it was {at} before it. The right side is \
an expression and has to leave exactly one value, because that value is the \
value of the whole operation on the path that evaluates it"
                ));
            }
            at += 1;
            most = most.max(rhs_most).max(at);
            continue;
        }
        if let Op::Try { body, caught, handler } = op {
            // A TRY MAY NOT BEGIN WITH ANYTHING ON THE STACK, and this is the
            // machines' rule rather than a convenience. All three CLEAR the
            // operand stack on entering a handler and push the exception, so
            // whatever the guarded code was sitting on top of is gone when the
            // handler runs - and on the JVM the frame at a handler is
            // type-checked against a stack of exactly one entry, so a deeper
            // one is refused at load. A try in the middle of an expression
            // would lose those operands with no instruction to blame.
            if at != 0 {
                return Err(format!(
                    "operation {i} is a `try` that begins with {at} value(s) \
on the stack. The three machines clear the operand stack when they enter a \
handler and push the exception, so a `try` inside an expression loses \
whatever was under it - which is why this is refused here rather than \
encoded ({} is what this one catches)",
                    caught.word()
                ));
            }
            let (body_at, body_most) = measure(body, at, funcs)?;
            let (handler_at, handler_most) = measure(handler, at, funcs)?;
            if body_at != at || handler_at != at {
                return Err(format!(
                    "a try's body leaves the stack {body_at} deep and its \
handler {handler_at}, where it was {at} before. Both are statement lists and \
have to leave it as they found it - the container is given one stack depth \
for the whole method"
                ));
            }
            // AND AT LEAST ONE WORD, FOR THE EXCEPTION ITSELF. Every one of
            // the three pushes it at the handler, so a method whose guarded
            // code needs no stack at all still needs room for that one value.
            most = most.max(body_most).max(handler_most).max(at + 1);
            continue;
        }
        let (pops, pushes) = match op {
            Op::Int(_) | Op::Str(_) => (0, 1),
            Op::AddInt
            | Op::SubInt
            | Op::MulInt
            | Op::DivInt
            | Op::RemInt
            | Op::Concat
            | Op::EqStr
            | Op::EqInt
            | Op::LtInt
            | Op::AndInt
            | Op::OrInt
            | Op::ShlInt => (2, 1),
            Op::IntToStr => (1, 1),
            // A DOUBLE IS ONE VALUE HERE AND TWO WORDS ON THE JVM, and this
            // measurement is the form's own depth rather than the JVM's
            // `max_stack`. `crate::jvm` multiplies by [`Kind::slots`] where it
            // writes the frame; counting two here would make CPython and Ark
            // reserve a word neither machine has.
            Op::Float(_) => (0, 1),
            Op::AddFloat | Op::SubFloat | Op::MulFloat | Op::DivFloat => (2, 1),
            Op::IntToFloat | Op::FloatToInt | Op::FloatToStr => (1, 1),
            Op::PrintLine => (1, 0),
            Op::ReadInt | Op::ReadStr | Op::Load(_) => (0, 1),
            Op::Store(_) => (1, 0),
            // AN ARRAY IS ONE VALUE ON THE STACK whatever its length: the
            // slots are the object's, not the stack's. `NewArray` pushes a
            // reference and `len` says how big the object is.
            Op::NewArray { .. } | Op::IndexOf { .. } => (0, 1),
            Op::SetIndexOf { .. } => (1, 0),
            // ONE POP AND NO PUSH, AND NOTHING AFTER IT RUNS.
            // See [`Op::Throw`]: the operations following a raise are
            // unreachable, and measuring them anyway is the direction
            // that costs words rather than the one refused at load.
            Op::Throw => (1, 0),
            Op::If { .. }
            | Op::While { .. }
            | Op::AndAlso { .. }
            | Op::Try { .. } => {
                unreachable!("handled above")
            }
            Op::Return => (0, 0),
            // A CALL'S EFFECT ON THE STACK IS IN THE CALLEE'S SIGNATURE AND
            // NOWHERE ELSE, which is why this measurement is given the
            // unit's functions. A call site carrying its own copy of "and it
            // returns something" would be a second place for the answer to
            // live, and the two would disagree the first time a declaration
            // changed.
            Op::CallHere { name, args } => {
                let callee = funcs
                    .iter()
                    .find(|g| &g.name == name)
                    .ok_or_else(|| format!("a call names `{name}`, which this unit does not define"))?;
                (*args as i32, if callee.returns.is_some() { 1 } else { 0 })
            }
            // ONE POP AND NO PUSH, AND NOTHING AFTER IT RUNS - the same
            // conservative direction [`Op::Throw`] takes, for the same
            // reason.
            Op::ReturnValue => (1, 0),
            // A POSITION IS NOT AN OPERAND. It touches the stack at neither
            // end, which is what lets a front end put one between any two
            // operations without changing the frame the container is asked
            // for.
            Op::Line(_) => (0, 0),
            // A DECLARATION IS NOT AN OPERAND EITHER - G-46. It binds a name,
            // the way `Op::Store` does, and the value it binds is a class,
            // which this form has no kind for.
            Op::DefineClass { .. } => (0, 0),
            // NEITHER IS BUILDING ONE - G-46. It binds a local, and the
            // object never reaches the stack; see [`Op::NewObjectInto`].
            Op::NewObjectInto { .. } => (0, 0),
            // AND READING A FIELD IS A PUSH AND NOTHING ELSE, because the
            // object it reads from is a local and not an operand.
            Op::LoadFieldOf { .. } => (0, 1),
        };
        at -= pops;
        if at < 0 {
            return Err(format!(
                "operation {i} ({op:?}) takes {pops} operand(s) and the \
stack holds {} at that point. A program that pops an empty stack is not a \
program the encoders can be asked about",
                at + pops
            ));
        }
        at += pushes;
        most = most.max(at);
    }
    Ok((at, most))
}

/// Walk `ops` with an abstract stack of kinds, recording what each local
/// holds and refusing an operation given the wrong kind.
///
/// This is the stack form's type check, and it exists because one encoder
/// needs the answer rather than because the form wanted a type system. The
/// refusals are the JVM verifier's refusals, moved to where the cause is
/// still visible: its own message names a method and an offset.
/// Insist that `name` is a local holding an array.
///
/// THE LENGTH IS NOT CHECKED HERE AND THAT IS NOT AN OVERSIGHT. The stack
/// form does not carry it: an array arrives as a `NewArray` whose `len` is
/// known where it is written, and the local that holds it may be stored again.
/// The three machines underneath this form all bounds-check at run time, so an
/// index past the end raises rather than reads - which is a different failure
/// from the register form's, where there is nothing to raise and the length IS
/// carried. The front end that knows the literal's length is where the two are
/// made to agree.
fn array(
    known: &std::collections::BTreeMap<String, Kind>,
    name: &str,
    at: usize,
) -> Result<(), String> {
    match known.get(name) {
        Some(Kind::IntArray) => Ok(()),
        Some(k) => Err(format!(
            "`{name}[{at}]` indexes {}, which is not an array",
            k.word()
        )),
        None => Err(format!(
            "`{name}[{at}]` reads `{name}` before anything stores it, so nothing says what it holds"
        )),
    }
}

/// What the classes of a body are, and which locals hold their instances.
///
/// SEPARATE FROM `known` NEXT DOOR, which maps a local to one of the three
/// [`Kind`]s: an object is not one of them, so a local holding an object is
/// recorded here and NOT there - and a local in both would be a local the
/// walk disagrees with itself about, which is the check below.
#[derive(Default)]
struct Shapes {
    /// Each class this body declares, with its fields in order - G-46.
    classes: std::collections::BTreeMap<String, Vec<(String, Kind)>>,
    /// Each local holding an instance, and of what class.
    objects: std::collections::BTreeMap<String, String>,
}

fn kinds(
    ops: &[Op],
    stack: &mut Vec<Kind>,
    known: &mut std::collections::BTreeMap<String, Kind>,
    order: &mut Vec<String>,
    funcs: &[StackFunc],
    returns: Option<Kind>,
    shapes: &mut Shapes,
) -> Result<(), String> {
    for op in ops {
        match op {
            Op::Int(_) => stack.push(Kind::Int),
            Op::Str(_) => stack.push(Kind::Str),
            Op::ReadInt => stack.push(Kind::Int),
            Op::ReadStr => stack.push(Kind::Str),
            Op::AddInt | Op::SubInt | Op::MulInt | Op::DivInt | Op::RemInt => {
                two(op, stack, Kind::Int)?;
                stack.push(Kind::Int);
            }
            Op::Concat => {
                two(op, stack, Kind::Str)?;
                stack.push(Kind::Str);
            }
            Op::EqInt | Op::LtInt | Op::AndInt | Op::OrInt | Op::ShlInt => {
                two(op, stack, Kind::Int)?;
                stack.push(Kind::Int);
            }
            Op::AndAlso { rhs } => {
                one(op, stack, Kind::Int)?;
                // THE RIGHT SIDE SEES THE STACK WITH THE LEFT VALUE ALREADY
                // TAKEN, because the test takes it before the jump - the same
                // rule a loop's condition follows next door.
                let mut r = stack.clone();
                kinds(rhs, &mut r, known, order, funcs, returns, shapes)?;
                match r.pop() {
                    Some(Kind::Int) => {}
                    Some(k) => {
                        return Err(format!(
                            "the right side of a `&&` leaves {} and the test \
wants {}. None of the three machines branches on text",
                            k.word(),
                            Kind::Int.word()
                        ))
                    }
                    None => {
                        return Err("the right side of a `&&` leaves nothing \
for the test to take"
                            .into())
                    }
                }
                stack.push(Kind::Int);
            }
            Op::EqStr => {
                two(op, stack, Kind::Str)?;
                // AN INTEGER AND NOT A THIRD KIND. None of the three machines
                // has a boolean in its operand stack: the JVM's `ifeq` reads
                // an int, CPython's jump reads any object's truth, Ark's
                // `jeqz` reads the accumulator. One is true and zero is
                // false, which is what every one of them already does.
                stack.push(Kind::Int);
            }
            Op::IntToStr => {
                one(op, stack, Kind::Int)?;
                stack.push(Kind::Str);
            }
            Op::Float(_) => stack.push(Kind::Float),
            Op::AddFloat | Op::SubFloat | Op::MulFloat | Op::DivFloat => {
                two(op, stack, Kind::Float)?;
                stack.push(Kind::Float);
            }
            Op::IntToFloat => {
                one(op, stack, Kind::Int)?;
                stack.push(Kind::Float);
            }
            Op::FloatToInt => {
                one(op, stack, Kind::Float)?;
                stack.push(Kind::Int);
            }
            Op::FloatToStr => {
                one(op, stack, Kind::Float)?;
                stack.push(Kind::Str);
            }
            Op::PrintLine => {
                one(op, stack, Kind::Str)?;
            }
            Op::Store(name) => {
                let k = stack
                    .pop()
                    .ok_or_else(|| format!("{op:?} with nothing to store"))?;
                match known.get(name) {
                    None => {
                        known.insert(name.clone(), k);
                        order.push(name.clone());
                    }
                    Some(had) if *had != k => {
                        return Err(format!(
                            "`{name}` is stored as {} here and as {} \
elsewhere. One local cannot hold both: the JVM would give it one slot and two \
types, and which the frame holds would depend on the input",
                            k.word(),
                            had.word()
                        ))
                    }
                    Some(_) => {}
                }
            }
            Op::NewArray { len } => {
                if *len == 0 {
                    return Err("an array of no numbers. Every one of these machines can hold one, and no program here can do anything with it - so it is refused where it is written rather than indexed where it cannot be"
                        .into());
                }
                stack.push(Kind::IntArray);
            }
            Op::IndexOf { name, at } => {
                array(known, name, *at)?;
                stack.push(Kind::Int);
            }
            Op::SetIndexOf { name, at } => {
                one(op, stack, Kind::Int)?;
                array(known, name, *at)?;
            }
            Op::Load(name) => {
                let k = known.get(name).copied().ok_or_else(|| {
                    format!(
                        "`{name}` is read before anything stores it, so \
nothing says what it holds"
                    )
                })?;
                stack.push(k);
            }
            Op::If { then, otherwise } => {
                one(op, stack, Kind::Int)?;
                // EACH ARM SEES THE SAME STACK, which is what makes a branch
                // a branch. The depth check next door has already refused any
                // program where they do not leave it the same either.
                let mut a = stack.clone();
                kinds(then, &mut a, known, order, funcs, returns, shapes)?;
                let mut b = stack.clone();
                kinds(otherwise, &mut b, known, order, funcs, returns, shapes)?;
            }
            Op::While { cond, body } => {
                // THE CONDITION IS WALKED FIRST AND ITS VALUE IS TAKEN HERE,
                // rather than popped off the stack the loop was given: the
                // condition's own operations are what push it, and they are
                // inside the loop.
                let mut c = stack.clone();
                kinds(cond, &mut c, known, order, funcs, returns, shapes)?;
                match c.pop() {
                    Some(Kind::Int) => {}
                    Some(k) => {
                        return Err(format!(
                            "a loop's condition leaves {} and the test wants \
{}. None of the three machines branches on text: the JVM's `ifeq` reads an \
int, CPython's jump an object's truth, Ark's `jeqz` the accumulator",
                            k.word(),
                            Kind::Int.word()
                        ))
                    }
                    None => {
                        return Err("a loop's condition leaves nothing for \
the test to take"
                            .into())
                    }
                }
                // THE BODY SEES THE STACK THE LOOP BEGAN WITH, which is the
                // same rule the two arms above follow, and the depth check
                // next door has already refused a body that does not hand it
                // back that way.
                let mut b = stack.clone();
                kinds(body, &mut b, known, order, funcs, returns, shapes)?;
            }
            Op::Try { body, handler, .. } => {
                // EACH LIST SEES THE STACK THE TRY BEGAN WITH, which the depth
                // check next door has already insisted is empty, and the
                // exception the machine pushes at the handler is not in either
                // of them: this form cannot name its kind, and the three
                // encoders each take it off the stack themselves before the
                // handler's first operation.
                let mut a = stack.clone();
                kinds(body, &mut a, known, order, funcs, returns, shapes)?;
                let mut b = stack.clone();
                kinds(handler, &mut b, known, order, funcs, returns, shapes)?;
            }
            Op::Throw => {
                one(op, stack, Kind::Str)?;
            }
            // A CALL TAKES ITS ARGUMENTS OFF THE STACK WITH THE LAST ONE ON
            // TOP, which is the order they were pushed in, so the parameters
            // are checked in REVERSE. Getting this backwards would accept
            // `f(7, "x")` for `f(s: Str, n: Int)` and hand the JVM an
            // `istore` on a reference.
            Op::CallHere { name, args } => {
                let callee = funcs.iter().find(|g| &g.name == name).ok_or_else(|| {
                    format!("a call names `{name}`, which this unit does not define")
                })?;
                if callee.params.len() != *args {
                    return Err(format!(
                        "`{name}` is called with {args} argument(s) and declares {}",
                        callee.params.len()
                    ));
                }
                for (n, k) in callee.params.iter().rev() {
                    match stack.pop() {
                        Some(got) if got == *k => {}
                        Some(got) => {
                            return Err(format!(
                                "`{name}`'s parameter `{n}` wants {} and is given {}",
                                k.word(),
                                got.word()
                            ))
                        }
                        None => {
                            return Err(format!(
                                "`{name}` is called with the stack empty where its \
parameter `{n}` should be"
                            ))
                        }
                    }
                }
                if let Some(k) = callee.returns {
                    stack.push(k);
                }
            }
            // WHAT A FUNCTION HANDS BACK IS CHECKED AGAINST WHAT IT
            // DECLARED, here, because this is the walk that knows what the
            // value on top of the stack IS. A function declaring a number
            // and handing back a string is `ireturn` on a reference, which
            // the JVM's verifier refuses to load - the good case - and a
            // string printed as a number in CPython, which is not.
            Op::ReturnValue => {
                let want = returns.ok_or_else(|| {
                    "a value is handed back by something that declares no result".to_string()
                })?;
                one(op, stack, want)?;
            }
            Op::Return | Op::Line(_) => {}
            // A CLASS IS DECLARED ONCE AND ITS FIELDS ARE DISTINCT - G-46.
            // Two fields of one name would be two `stobjbyname` against the
            // same property, and the second value would win with nothing
            // anywhere to say which.
            Op::DefineClass { name, fields } => {
                let mut shape: Vec<(String, Kind)> = Vec::new();
                for (n, v) in fields {
                    if shape.iter().any(|(m, _)| m == n) {
                        return Err(format!(
                            "`class {name}` declares the field `{n}` twice"
                        ));
                    }
                    shape.push((n.clone(), v.kind()));
                }
                if shapes.classes.insert(name.clone(), shape).is_some() {
                    return Err(format!("`class {name}` is declared twice"));
                }
            }
            // AN INSTANCE GOES IN A LOCAL THAT HOLDS NOTHING ELSE. A name
            // bound to a number here and to an object there is a local whose
            // kind depends on the path, which is what every one of the three
            // verifiers refuses - and this refuses it where the cause is
            // still on the page.
            Op::NewObjectInto { class, local } => {
                if !shapes.classes.contains_key(class) {
                    return Err(format!(
                        "`new {class}` names a class this program does not declare"
                    ));
                }
                if known.contains_key(local) {
                    return Err(format!(
                        "`{local}` already holds {} and is given an instance of \
`{class}`. A local holds one kind of thing",
                        known[local].word()
                    ));
                }
                match shapes.objects.get(local) {
                    Some(had) if had != class => {
                        return Err(format!(
                            "`{local}` holds an instance of `{had}` and is given one \
of `{class}`"
                        ))
                    }
                    _ => {
                        shapes.objects.insert(local.clone(), class.clone());
                    }
                }
            }
            // AND READING A FIELD IS WHERE A NAME THAT IS NOT AN OBJECT, AND
            // A FIELD THE CLASS HAS NOT GOT, ARE BOTH CAUGHT. On the Ark
            // machine `ldobjbyname` of an absent property is `undefined` and
            // the programme prints `undefined` - a wrong answer and not a
            // refusal, which is the failure this register is about.
            Op::LoadFieldOf { object, field } => {
                let class = shapes.objects.get(object).ok_or_else(|| {
                    format!("`{object}.{field}` reads a field of `{object}`, which holds no object")
                })?;
                let shape = &shapes.classes[class];
                let k = shape
                    .iter()
                    .find(|(n, _)| n == field)
                    .map(|(_, k)| *k)
                    .ok_or_else(|| {
                        format!(
                            "`class {class}` has no field `{field}`. It has {}",
                            if shape.is_empty() {
                                "none".to_string()
                            } else {
                                shape
                                    .iter()
                                    .map(|(n, _)| n.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            }
                        )
                    })?;
                stack.push(k);
            }
        }
    }
    Ok(())
}

/// Pop one value and insist on its kind.
fn one(op: &Op, stack: &mut Vec<Kind>, want: Kind) -> Result<(), String> {
    match stack.pop() {
        Some(k) if k == want => Ok(()),
        Some(k) => Err(format!(
            "{op:?} is given {} and wants {}",
            k.word(),
            want.word()
        )),
        None => Err(format!("{op:?} with an empty stack")),
    }
}

/// Pop two values and insist on both kinds.
fn two(op: &Op, stack: &mut Vec<Kind>, want: Kind) -> Result<(), String> {
    one(op, stack, want)?;
    one(op, stack, want)
}

// ---------------------------------------------- the register form, concretely

/// A virtual register. Numbered, and as many as the program wants.
///
/// NOT A MACHINE REGISTER. The whole difference between this shape and
/// [`StackProgram`] is that operands have NAMES here, and deciding which of
/// the sixteen real ones each name lives in is the encoder's problem - which
/// is the work [`RegisterForm`] has always said this layer exists to do.
pub type Reg = u8;

/// One instruction of the register form.
///
/// Operands are named rather than implied, which is the one structural
/// difference from [`Op`]: a stack machine knows where its operands are and a
/// register machine has to be told.
#[derive(Clone, PartialEq, Debug)]
pub enum RegOp {
    /// `dst` holds this integer.
    Int { dst: Reg, value: i32 },
    /// `dst` holds the address of this string.
    Str { dst: Reg, text: String },
    /// Read one integer from standard input into `dst`.
    ///
    /// THE ONLY OPERATION HERE THAT NEEDS AN ADDRESS, because the C library
    /// call behind it writes through a pointer. Everything else in this form
    /// names slots and lets the encoder load them.
    ReadInt { dst: Reg },
    /// `dst` holds this double.
    ///
    /// EVERY VIRTUAL REGISTER IS AN EIGHT-BYTE FRAME SLOT ALREADY, so a
    /// double needs no second register class and the allocator learns
    /// nothing: what changes is which processor register the encoder loads it
    /// into. An integer goes through a general-purpose register and a double
    /// through an `%xmm`, and no instruction here mixes the two - the
    /// conversions below are the only crossings, which is exactly what the
    /// psABI says of `cvtsi2sd` and `cvttsd2si`.
    Float { dst: Reg, value: f64 },
    /// `dst = a + b`, as doubles.
    AddF { dst: Reg, a: Reg, b: Reg },
    /// `dst = a - b`, as doubles.
    SubF { dst: Reg, a: Reg, b: Reg },
    /// `dst = a * b`, as doubles.
    MulF { dst: Reg, a: Reg, b: Reg },
    /// `dst = a / b`, as doubles.
    ///
    /// NO TRAP, UNLIKE [`RegOp::Div`]. `divsd` by zero sets a flag and
    /// produces an infinity; `idivq` by zero is #DE and the process dies.
    /// Same spelling in the source, two different machines underneath, so the
    /// two operations say so separately.
    DivF { dst: Reg, a: Reg, b: Reg },
    /// `dst` holds what `src` holds, as a double.
    IntToFloat { dst: Reg, src: Reg },
    /// `dst` holds what `src` holds, truncated toward zero.
    FloatToInt { dst: Reg, src: Reg },
    /// `dst = a + b`, as integers.
    Add { dst: Reg, a: Reg, b: Reg },
    /// `dst = a - b`, as integers.
    Sub { dst: Reg, a: Reg, b: Reg },
    /// `dst = a * b`, as integers.
    Mul { dst: Reg, a: Reg, b: Reg },
    /// `dst = a / b`, as integers, truncated toward zero.
    ///
    /// DIVISION BY ZERO IS NOT CHECKED HERE and the machine traps on it, which
    /// is what C does with the same program. Said rather than left to be
    /// discovered: this form has no way to raise anything.
    Div { dst: Reg, a: Reg, b: Reg },
    /// Read one whitespace-separated word from standard input; `dst` holds
    /// the address of the text.
    ///
    /// A FIXED BUFFER, AND THE ENCODER OWNS IT. This form has no way to ask
    /// for memory, so the text goes in a fixed-size slot the encoder reserves
    /// in the frame and `dst` names where it is - which is the same answer C
    /// gives a program that writes `char word[64]; scanf("%63s", word);`.
    ReadStr { dst: Reg },
    /// `dst` holds the number the text at `src` spells.
    ///
    /// WHY THIS EXISTS AND THE STACK FORM HAS NO EQUIVALENT. Rust reads in
    /// three statements - make a buffer, read a LINE into it, parse the line -
    /// and the parse is a step of its own in the language. Lowering
    /// `read_line` straight to `scanf("%d")`, which is what this did before,
    /// made a program that reads text into a String look like one that reads
    /// a number, and there was then no way to read a word at all. The four
    /// languages on the other side each have one call that reads a number
    /// (`nextInt`, `int(input())`, `readInt`), so their form does not need
    /// the halves apart.
    ///
    /// A TEXT THAT IS NOT A NUMBER BECOMES ZERO, which is what `atoi` does
    /// and not what Rust's `.unwrap()` does - Rust would panic. Said rather
    /// than hidden: this form has no way to raise anything.
    StrToInt { dst: Reg, src: Reg },
    /// `dst` holds what `src` holds.
    ///
    /// WHY AN ASSIGNMENT NEEDS AN OPERATION OF ITS OWN, and why rebinding the
    /// name would have been the wrong fix. Everything above produces its value
    /// in a register the front end has just allocated, so a front end that
    /// read `n = 3 + 4` could simply point `n` at the addition's register and
    /// emit nothing. That works for straight-line code and is wrong the moment
    /// there is a branch: after `if c { n = 1 } else { n = 2 }` the name would
    /// point at one arm's register, which [`RegisterProgram::check`] refuses
    /// by name as written only on a path a jump can skip - correctly, because
    /// on the other path it holds whatever the frame did.
    ///
    /// An assignment writes STORAGE THAT ALREADY EXISTS. That is what the name
    /// means in the language, it is what a loop needs - a loop body assigns to
    /// a variable the condition then reads again - and G-61 in
    /// [`crate::gaps`] sits underneath G-18 for exactly that reason. So the
    /// write is explicit, the checker counts it as a write to `dst`, and the
    /// register a variable lives in never changes.
    Move { dst: Reg, src: Reg },
    /// `dst` is 1 if `a` and `b` hold the same number, 0 if not.
    ///
    /// NO CALL, UNLIKE THE STRING COMPARISON BELOW. `cmpq` and `sete` are two
    /// instructions the processor has; comparing text is `strcmp`, which is
    /// somebody else's code. That asymmetry is real and it is why these are
    /// two operations here as well as on the stack side.
    EqInt { dst: Reg, a: Reg, b: Reg },
    /// `dst` is 1 if the strings at `a` and `b` hold the same text, 0 if not.
    ///
    /// A STRING COMPARISON IS A CALL ON THIS SIDE, and that is the honest
    /// difference from the stack form: the three virtual machines have an
    /// instruction for it and the processor does not. `strcmp` is in the same
    /// library as the `printf` and `scanf` these programs already call.
    EqStr { dst: Reg, a: Reg, b: Reg },
    /// `dst` is 1 if `a` is less than `b`, 0 if not.
    ///
    /// ORDERING AND NOT EQUALITY, which on this side is a second instruction
    /// after the same compare rather than a second comparison: `cmpq` sets
    /// the flags once and `sete` and `setl` read different ones of them.
    /// Signed, because every integer in both forms is.
    Lt { dst: Reg, a: Reg, b: Reg },
    /// `dst = a & b`, bit by bit.
    ///
    /// THE BITWISE ONE, AND THIS FORM HAS NO LOGICAL ONE. `a && b` is control
    /// flow - it does not evaluate `b` when `a` is false - and this shape's
    /// control flow is [`RegOp::Label`] and [`RegOp::JumpIfZero`], so a front
    /// end writing a `&&` writes those. What it has to get right is that the
    /// destination is written BEFORE the first jump, or
    /// [`RegisterProgram::check`] refuses it as written only on a path a jump
    /// can skip - correctly, because on the short-circuiting path nothing
    /// else would have written it. The stack form carries an operation for
    /// this instead, because that shape's control flow is structured; the
    /// asymmetry is the two shapes, not an omission in one of them.
    And { dst: Reg, a: Reg, b: Reg },
    /// `dst = a | b`, bit by bit.
    Or { dst: Reg, a: Reg, b: Reg },
    /// `dst = a << b`.
    ///
    /// THE ONE OPERATION HERE WHOSE OPERANDS ARE NOT INTERCHANGEABLE SLOTS:
    /// the processor takes a variable shift count in `cl` and nowhere else,
    /// so the encoder has to move `b` there whatever register the allocator
    /// gave it. Named here because a form that looked symmetric would hide a
    /// constraint the encoder cannot avoid.
    Shl { dst: Reg, a: Reg, b: Reg },
    /// A place a jump can name.
    ///
    /// BLOCKS AND JUMPS, WHICH IS WHAT [`RegisterForm`] HAS ALWAYS SAID THIS
    /// SHAPE IS. The stack form's [`Op::If`] holds its arms; here the arms
    /// are stretches of instructions between labels, because that is what a
    /// processor has - and keeping the two different is the whole reason this
    /// layer has two classes.
    Label(u32),
    /// Go to the label with this number.
    Jump { to: u32 },
    /// Go to the label with this number if `cond` holds zero.
    JumpIfZero { cond: Reg, to: u32 },
    /// Call a function the linker will resolve, with these registers as its
    /// arguments in order. The result is discarded.
    ///
    /// The name is external on purpose: the machine side's whole point is
    /// that it hands an object to a linker, and a call to something another
    /// object defines is the thing an object is for.
    Call { name: String, args: Vec<Reg> },
    /// Call a function THIS UNIT DEFINES, with these registers as its
    /// arguments in order, and keep its result in `dst`.
    ///
    /// TWO CALL OPERATIONS AND NOT ONE WITH AN OPTIONAL DESTINATION, and the
    /// difference is what can be CHECKED rather than how the processor
    /// encodes it - `call f` is the same instruction either way.
    /// [`RegOp::Call`]'s name is external and unchecked on purpose: the
    /// machine side's whole point is that it hands an object to a linker, and
    /// nothing here can know what another object defines. This one names a
    /// function in the same unit, so [`RegisterProgram::check`] can insist it
    /// exists and that the argument count matches what it declares - and an
    /// `Option<Reg>` on one operation would leave the checker unable to tell
    /// "discard what `printf` returned", which is ordinary, from "the
    /// destination was left out", which is a front end's bug.
    CallHere { dst: Reg, name: String, args: Vec<Reg> },
    /// Leave the entry point with this status.
    ///
    /// AND NOT A FUNCTION'S RESULT, which is [`RegOp::ReturnValue`]. The two
    /// are different operations because they are different contracts: this
    /// one is what `main` hands the operating system, which takes the low
    /// EIGHT BITS of it and nothing else, and that one is a value a caller in
    /// this same program reads whole. A single operation would make
    /// `return 3 + 4` from a function and `exit(7)` the same instruction, and
    /// a function returning 256 would hand its caller a zero.
    /// Leave the ADDRESS of the `len` registers starting at `base` in `dst`.
    ///
    /// THE STORAGE IS REGISTERS AND THERE IS NO ALLOCATION AT ALL. Every
    /// virtual register of this form is an eight-byte frame slot, so an array
    /// of two numbers is two adjacent slots and this operation takes their
    /// address. Nothing is allocated, nothing is freed, and the limit is the
    /// same sentence: an array cannot outlive the frame it was written in, so
    /// nothing in this form hands one back or takes one as a parameter.
    ///
    /// THE SLOTS ARE FILLED BY ORDINARY WRITES BEFORE THIS RUNS, with
    /// [`RegOp::Int`] or [`RegOp::Move`] into `base` upwards - which is why
    /// `check` can insist every one of them has been written and why this
    /// operation does not need to carry the values. One operation, one job.
    Array { dst: Reg, base: Reg, len: usize },
    /// `dst = base[at]`, where `base` holds an address an [`RegOp::Array`]
    /// left and `at` is a CONSTANT.
    ///
    /// AN IMMEDIATE AND NOT A REGISTER, AND THAT IS THIS FORM'S BOUNDS CHECK.
    /// `Array` says how long the array is, `check` knows which register holds
    /// which array, so an index past the end is refused where it is written -
    /// exactly, with no instruction emitted and no comparison at run time. A
    /// computed index would need a test and somewhere to jump when it fails,
    /// and this form has no trap, no panic and nothing to print: it would
    /// either read the frame past the array - the wrong answer this whole
    /// register shape is checked to avoid - or need a machine's whole
    /// unwinding story. So it is not expressible, and the front ends that
    /// lower to this refuse a computed index by name.
    Index { dst: Reg, base: Reg, at: usize },
    /// `base[at] = src`.
    SetIndex { base: Reg, at: usize, src: Reg },
    Return { status: i32 },
    /// Leave this function with the value `src` holds.
    ReturnValue { src: Reg },
}

/// One function of the register form.
///
/// THE ENTRY POINT IS NOT ONE OF THESE and that is the asymmetry below: it
/// has a name the runtime demands and it leaves with a process status rather
/// than a value, so [`RegisterProgram`] carries it inline and holds the rest
/// in a list. [`RegisterProgram::parts`] hands every consumer the same shape
/// anyway, so no encoder has to know about the difference.
#[derive(Clone, Debug)]
pub struct Func {
    /// What a [`RegOp::CallHere`] names it by, and what the assembler emits.
    pub name: String,
    /// How many of the lowest-numbered virtual registers are its parameters.
    ///
    /// THE CALLER WRITES THEM, WHICH IS WHY THIS IS A COUNT AND NOT A LIST.
    /// `v0` to `v{params-1}` hold the arguments when the body starts, so the
    /// body reads them like any other written register - and
    /// [`Func::check`] has to know that, or every parameter reads as a
    /// register nothing has written.
    pub params: u8,
    /// The instructions, in order.
    pub ops: Vec<RegOp>,
}

/// WHAT A FILE HOLDS, WHICH IS NOT THE SAME QUESTION AS WHETHER IT IS A
/// PROGRAM - and the two were one question until 2026-12-07.
///
/// Every front end in this tree had ONE entry point, `compile`, and it
/// answered both at once: it read the file and then required of it an entry
/// point with at least one statement in it. G-01 to G-07 are measured over a
/// MEDIAN-SIZED FILE OUT OF SOMEBODY ELSE'S TREE, and six of the seven such
/// files are a library or a declaration module - `geometry.rs` is `pub enum`
/// and `impl`, `Charsets.kt` is an `object` of constants,
/// `ExceptionPrompt.d.ets` is `export declare` and nothing else. None of them
/// declares a `main` and none of them ever will. So those rows demanded an
/// artifact that a right answer cannot produce, however good the parser gets,
/// while their own sentences said `READS EVERY BYTE OF A REAL FILE`: a
/// criterion a CORRECT answer fails, which is the mirror of the
/// criterion-a-wrong-answer-satisfies defect the 2026-11-29 audit took out of
/// eleven probes.
///
/// So the reader hands back what it read and the two gates sit above it:
///
/// - `read` lexes, parses and LOWERS every declaration in the file, and is
///   `Ok` only when every token was consumed by a reader that understood it.
///   A file with no entry point is read; it is simply read as a file with no
///   entry point, which is what it is.
/// - `compile` is `read` plus the two requirements a PROGRAM has to meet: an
///   entry point exists, and it holds at least one statement. BOTH ARE
///   UNCHANGED AND BOTH STILL REFUSE IN THEIR OWN WORDS. The second one is
///   there so that a gate over a program's OUTPUT cannot pass on an empty
///   file, and nothing about splitting the question weakens it - `emit` and
///   every row that runs a program still go through `compile`.
///
/// Two of these because the two lowered forms share no operation: of the
/// seven front ends written here, the three that end at a linker lower into
/// [`RegOp`] and the four that end at a container lower into [`Op`]. One
/// struct over both would be an enum every front end has to unwrap. The
/// other two of the ten languages that end at a linker are C and C++, whose
/// front end is `crate::cc` and has its own reader - see `crate::reading`.
#[derive(Clone, Debug)]
pub struct RegisterReading {
    /// The entry point's instructions and how many statements went into them,
    /// or `None` when the file declares no entry point.
    ///
    /// A COUNT AND NOT A BOOL, because `main` with nothing in it is a
    /// different fact from no `main` at all and the two refusals say
    /// different things.
    pub entry: Option<(Vec<RegOp>, usize)>,
    /// Every other function the file declares.
    pub functions: Vec<Func>,
}

/// The same, for the four languages that lower into the stack form.
#[derive(Clone, Debug)]
pub struct StackReading {
    /// What the entry point is called, which for Java is read OUT OF THE FILE
    /// rather than handed in: a class declares its own name and the JVM wants
    /// it to match the file.
    pub name: String,
    /// The entry point's operations and its statement count, or `None` where
    /// the file declares none.
    pub entry: Option<(Vec<Op>, usize)>,
    /// Every other function the file declares.
    pub functions: Vec<StackFunc>,
}

/// A program in the register form: an entry point, and the functions it is
/// compiled beside.
#[derive(Clone, Debug)]
pub struct RegisterProgram {
    /// The entry point's name. `main`, for anything a C runtime starts.
    pub name: String,
    /// The entry point's instructions, in order.
    pub ops: Vec<RegOp>,
    /// Every other function of the same unit.
    ///
    /// A LIST AND NOT A TREE: a function a function calls is not its child,
    /// and nesting them would make the depth of the call graph into the depth
    /// of the data structure. They are all in one unit and they can call each
    /// other.
    pub functions: Vec<Func>,
}

impl RegisterProgram {
    /// The program the machine-code rows of the emitter gate run.
    ///
    /// The same answer the stack form's demo computes, by the same rule: the
    /// addition is an instruction and `7` is nowhere in the program.
    pub fn demo() -> RegisterProgram {
        RegisterProgram {
            name: "main".into(),
            ops: vec![
                RegOp::Str {
                    dst: 0,
                    text: "librarian %d\n".into(),
                },
                RegOp::Int { dst: 1, value: 3 },
                RegOp::Int { dst: 2, value: 4 },
                RegOp::Add { dst: 3, a: 1, b: 2 },
                RegOp::Call {
                    name: "printf".into(),
                    args: vec![0, 3],
                },
                RegOp::Return { status: 0 },
            ],
            functions: Vec::new(),
        }
    }

    /// Every function of this unit, the entry point first.
    ///
    /// ONE SHAPE FOR EVERY CONSUMER. The entry point is carried inline
    /// because its contract differs - a name the runtime demands, and a
    /// process status rather than a value - and an encoder that had to know
    /// that would have the asymmetry copied into it. So it is answered here,
    /// once.
    pub fn parts(&self) -> Vec<Func> {
        let mut out = vec![Func {
            name: self.name.clone(),
            params: 0,
            ops: self.ops.clone(),
        }];
        out.extend(self.functions.iter().cloned());
        out
    }

    /// How many virtual registers the ENTRY POINT names.
    ///
    /// Per function and not per unit, because each one opens its own frame:
    /// a unit's registers are not a pool its functions share.
    pub fn registers(&self) -> usize {
        self.parts()[0].registers()
    }

    /// Refuse a program no encoder should be asked to emit.
    ///
    /// Every function's own check, and then the two things only the unit can
    /// answer: a call naming a function that is not here, and a call whose
    /// argument count is not what the callee declares. BOTH WOULD LINK: an
    /// unknown name becomes an undefined symbol the linker reports, which is
    /// the good case, and a wrong argument count links CLEANLY and reads
    /// whatever the register held - a program that runs and prints something.
    pub fn check(&self) -> Result<(), String> {
        let parts = self.parts();
        let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for f in &parts {
            if !seen.insert(f.name.as_str()) {
                return Err(format!(
                    "two functions in this unit are called `{}`. The assembler \
would emit the name twice and the linker would pick one",
                    f.name
                ));
            }
        }
        for f in &parts {
            f.check()?;
            for o in &f.ops {
                let (name, args) = match o {
                    RegOp::CallHere { name, args, .. } => (name, args),
                    _ => continue,
                };
                let callee = parts.iter().find(|g| &g.name == name).ok_or_else(|| {
                    format!(
                        "`{}` calls `{name}`, which this unit does not define. A \
call to something outside it is `Call`, whose name the linker resolves",
                        f.name
                    )
                })?;
                if callee.params as usize != args.len() {
                    return Err(format!(
                        "`{}` calls `{name}` with {} argument(s) and `{name}` \
declares {}. The call would link and read whatever the register held",
                        f.name,
                        args.len(),
                        callee.params
                    ));
                }
            }
        }
        // THE ENTRY POINT LEAVES WITH A STATUS AND A FUNCTION WITH A VALUE,
        // and mixing them is refused by name rather than encoded. `main`'s
        // status is truncated to eight bits by the operating system, so a
        // function that returned 256 through it would hand its caller a zero.
        if self.ops.iter().any(|o| matches!(o, RegOp::ReturnValue { .. })) {
            return Err(format!(
                "the entry point `{}` returns a value. What `main` hands back \
is a process status - `Return` - and the operating system keeps eight bits of \
it",
                self.name
            ));
        }
        for f in &self.functions {
            if f.ops.iter().any(|o| matches!(o, RegOp::Return { .. })) {
                return Err(format!(
                    "`{}` leaves with a process status. Only the entry point \
does that; a function hands its caller a value",
                    f.name
                ));
            }
            // A FUNCTION THAT RUNS OFF ITS END HANDS BACK WHATEVER `%rax`
            // HELD, which is the result of the last call it made or the
            // remains of its own arithmetic. Refused here rather than
            // emitted, because it is a program that runs and prints
            // something.
            if !matches!(f.ops.last(), Some(RegOp::ReturnValue { .. })) {
                return Err(format!(
                    "`{}` does not end by returning a value. A function that \
runs off its end hands its caller whatever the result register happened to \
hold",
                    f.name
                ));
            }
        }
        Ok(())
    }
}

/// Refuse an index this form cannot prove is inside its array.
fn bound(
    lengths: &std::collections::BTreeMap<Reg, usize>,
    base: Reg,
    at: usize,
    how: &str,
) -> Result<(), String> {
    let len = lengths.get(&base).ok_or_else(|| {
        format!(
            "v{base} is indexed and no `Array` has left an address there. An address this form did not compute is a number being used as one, and the slot it points at is whatever the frame holds"
        )
    })?;
    if at >= *len {
        return Err(format!(
            "v{base}[{at}] is {how} and the array holds {len}. There is no bounds check on this machine and nothing to raise, so the program would {how} the frame past the array and run"
        ));
    }
    Ok(())
}

impl Func {
    /// How many virtual registers the program names.
    ///
    /// The encoder needs this before it emits anything, because the frame it
    /// opens with has to be big enough for all of them and the prologue comes
    /// first.
    pub fn registers(&self) -> usize {
        let mut most: i32 = -1;
        let mut seen = |r: Reg| most = most.max(r as i32);
        for o in &self.ops {
            match o {
                RegOp::Int { dst, .. }
                | RegOp::Str { dst, .. }
                | RegOp::ReadInt { dst }
                | RegOp::ReadStr { dst } => seen(*dst),
                RegOp::Add { dst, a, b }
                | RegOp::Sub { dst, a, b }
                | RegOp::Mul { dst, a, b }
                | RegOp::Div { dst, a, b }
                | RegOp::EqStr { dst, a, b }
                | RegOp::EqInt { dst, a, b }
                | RegOp::Lt { dst, a, b }
                | RegOp::And { dst, a, b }
                | RegOp::Or { dst, a, b }
                | RegOp::Shl { dst, a, b }
                | RegOp::AddF { dst, a, b }
                | RegOp::SubF { dst, a, b }
                | RegOp::MulF { dst, a, b }
                | RegOp::DivF { dst, a, b } => {
                    seen(*dst);
                    seen(*a);
                    seen(*b);
                }
                RegOp::Float { dst, .. } => seen(*dst),
                RegOp::StrToInt { dst, src }
                | RegOp::Move { dst, src }
                | RegOp::IntToFloat { dst, src }
                | RegOp::FloatToInt { dst, src } => {
                    seen(*dst);
                    seen(*src);
                }
                RegOp::Call { args, .. } => {
                    for a in args {
                        seen(*a);
                    }
                }
                RegOp::CallHere { dst, args, .. } => {
                    seen(*dst);
                    for a in args {
                        seen(*a);
                    }
                }
                RegOp::ReturnValue { src } => seen(*src),
                // EVERY SLOT OF THE RUN AND NOT JUST ITS FIRST. The frame has
                // to hold the whole array, and a frame sized by `base` alone
                // would put the second element where the next local goes.
                RegOp::Array { dst, base, len } => {
                    seen(*dst);
                    for k in 0..*len {
                        seen(base.saturating_add(k as Reg));
                    }
                }
                RegOp::Index { dst, base, .. } => {
                    seen(*dst);
                    seen(*base);
                }
                RegOp::SetIndex { base, src, .. } => {
                    seen(*base);
                    seen(*src);
                }
                RegOp::JumpIfZero { cond, .. } => seen(*cond),
                RegOp::Label(_) | RegOp::Jump { .. } | RegOp::Return { .. } => {}
            }
        }
        // A PARAMETER NEEDS ITS SLOT WHETHER OR NOT THE BODY NAMES IT. The
        // caller writes `v0` to `v{params-1}` before the body starts, so a
        // frame sized only by what the body mentions would have the caller
        // writing past the end of it.
        (most + 1).max(self.params as i32) as usize
    }

    /// Refuse a program that reads a register nothing has written.
    ///
    /// An unwritten slot is whatever the stack happened to hold, so the
    /// program runs and prints something. That is the failure this shape can
    /// have and the stack form cannot: a stack machine cannot read an operand
    /// that was never pushed, and a register machine can.
    pub fn check(&self) -> Result<(), String> {
        // WHERE EVERY LABEL IS, FIRST, because a jump's target decides which
        // writes a later read can count on.
        let mut label_at: std::collections::BTreeMap<u32, usize> =
            std::collections::BTreeMap::new();
        for (i, o) in self.ops.iter().enumerate() {
            if let RegOp::Label(n) = o {
                if label_at.insert(*n, i).is_some() {
                    return Err(format!(
                        "label {n} appears twice. A jump to it would have two \
destinations and the encoder would pick one"
                    ));
                }
            }
        }
        // EVERY JUMP, AS A STRETCH IT CAN SKIP. A jump at `k` to a label at
        // `t` means the instructions between them may not run, so a write in
        // there cannot be relied on by a read after `t`. A jump that goes the
        // other way skips nothing and repeats a stretch instead, so it is
        // collected apart - `rounds` holds those as (top, jump).
        let mut skips: Vec<(usize, usize)> = Vec::new();
        let mut rounds: Vec<(usize, usize)> = Vec::new();
        let mut jumps: Vec<(usize, usize)> = Vec::new();
        for (i, o) in self.ops.iter().enumerate() {
            let to = match o {
                RegOp::Jump { to } | RegOp::JumpIfZero { to, .. } => *to,
                _ => continue,
            };
            let t = *label_at.get(&to).ok_or_else(|| {
                format!("a jump names label {to}, which the program does not have")
            })?;
            jumps.push((i, t));
            // A BACKWARDS JUMP IS A LOOP, and it is sorted here rather than
            // refused. This sentence used to refuse one, on the grounds that
            // "written before read" over a loop is a question about every path
            // round it; the argument below is why the forward reasoning
            // survives a loop, and G-18 is why it had to.
            if t <= i {
                rounds.push((t, i));
            } else {
                skips.push((i, t));
            }
        }
        // A LOOP IS ONLY ENTERED AT ITS TOP, AND THIS IS WHAT CHECKS THAT
        // RATHER THAN ASSUMING IT. The argument underneath `reaches` holds
        // because every round of a loop runs the whole stretch from the label
        // it jumps back to; a jump that landed PAST that label from outside
        // would start a round in the middle, skipping writes the reads after
        // it count on. Nothing in this tree emits such a jump - every front
        // end here lowers structured syntax - so this refuses a program no
        // front end writes, which is the point: the soundness of the check
        // below is then a property of the form and not of its callers.
        for &(top, back) in &rounds {
            for &(from, to) in &jumps {
                if to > top && to <= back && !(top <= from && from <= back) {
                    return Err(format!(
                        "a jump at operation {from} lands at operation {to}, \
inside the stretch operations {top} to {back} go round, past the top of it. A \
round that starts in the middle skips the writes the rest of it reads, and \
this check reasons about a loop entered at its top"
                    ));
                }
            }
        }
        // A write at `j` is reachable from a read at `i` only if no jump can
        // step over it: that is, no jump at `k < j` lands at `t` with
        // `j < t <= i`.
        //
        // BACKWARDS JUMPS ARE NOT IN THAT LIST AND DO NOT BELONG IN IT, which
        // is the whole of what a loop changes here. A backwards jump cannot
        // step over a write: it would have to satisfy `k < j` and `j < t` with
        // `t <= k`, which reads `k < j < t <= k`. What it can do is run a
        // stretch AGAIN, and running an instruction a second time cannot
        // unwrite a register. The read below still insists on a write EARLIER
        // IN THE TEXT, so a body that reads what a later instruction in the
        // same body writes is refused - correctly, because the first round
        // through reads whatever the frame held. The guard above is what makes
        // that an argument rather than a hope.
        let reaches = |j: usize, i: usize| -> bool {
            !skips.iter().any(|&(k, t)| k < j && j < t && t <= i)
        };
        let mut writes: Vec<Vec<usize>> = vec![Vec::new(); self.registers()];
        // HOW LONG EACH ARRAY IS, BY THE REGISTER THAT HOLDS ITS ADDRESS.
        // This is what makes a constant index provable rather than checked at
        // run time - see [`RegOp::Index`] for why there is nothing to check
        // it with at run time.
        let mut lengths: std::collections::BTreeMap<Reg, usize> =
            std::collections::BTreeMap::new();
        let params = self.params;
        let read = |r: Reg,
                    at: usize,
                    writes: &Vec<Vec<usize>>,
                    what: &str|
         -> Result<(), String> {
            // A PARAMETER IS WRITTEN BY THE CALLER, BEFORE THE FIRST
            // INSTRUCTION. There is no earlier index to record that at, and
            // inventing one - a write at operation 0 - would still fail a
            // read AT operation 0, which is where a one-line function reads
            // its argument. So it is a rule rather than a bookkeeping entry.
            if (r as usize) < params as usize {
                return Ok(());
            }
            let w = writes.get(r as usize).map(|v| v.as_slice()).unwrap_or(&[]);
            if w.is_empty() {
                return Err(format!(
                    "{what} reads v{r}, which nothing has written. An \
unwritten register is whatever the frame happened to hold, so the program \
runs and prints something"
                ));
            }
            if !w.iter().any(|&j| j < at && reaches(j, at)) {
                return Err(format!(
                    "{what} reads v{r}, which is only written on a path a \
jump can skip. On the other path it is whatever the frame happened to hold, \
so the program runs and prints something"
                ));
            }
            Ok(())
        };
        for (i, o) in self.ops.iter().enumerate() {
            match o {
                RegOp::Int { dst, .. }
                | RegOp::Str { dst, .. }
                | RegOp::ReadInt { dst }
                | RegOp::ReadStr { dst } => writes[*dst as usize].push(i),
                RegOp::Add { dst, a, b } => {
                    read(*a, i, &writes, "an addition")?;
                    read(*b, i, &writes, "an addition")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::Sub { dst, a, b }
                | RegOp::Mul { dst, a, b }
                | RegOp::Div { dst, a, b } => {
                    read(*a, i, &writes, "an arithmetic operation")?;
                    read(*b, i, &writes, "an arithmetic operation")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::EqStr { dst, a, b } => {
                    read(*a, i, &writes, "a string comparison")?;
                    read(*b, i, &writes, "a string comparison")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::EqInt { dst, a, b } | RegOp::Lt { dst, a, b } => {
                    read(*a, i, &writes, "a comparison")?;
                    read(*b, i, &writes, "a comparison")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::And { dst, a, b }
                | RegOp::Or { dst, a, b }
                | RegOp::Shl { dst, a, b } => {
                    read(*a, i, &writes, "a bitwise operation")?;
                    read(*b, i, &writes, "a bitwise operation")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::Float { dst, .. } => writes[*dst as usize].push(i),
                RegOp::AddF { dst, a, b }
                | RegOp::SubF { dst, a, b }
                | RegOp::MulF { dst, a, b }
                | RegOp::DivF { dst, a, b } => {
                    read(*a, i, &writes, "a double arithmetic operation")?;
                    read(*b, i, &writes, "a double arithmetic operation")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::IntToFloat { dst, src } | RegOp::FloatToInt { dst, src } => {
                    read(*src, i, &writes, "a conversion between a number and a double")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::StrToInt { dst, src } => {
                    read(*src, i, &writes, "a conversion to a number")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::Move { dst, src } => {
                    read(*src, i, &writes, "an assignment")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::JumpIfZero { cond, .. } => {
                    read(*cond, i, &writes, "a conditional jump")?;
                }
                RegOp::Array { dst, base, len } => {
                    if *len == 0 {
                        return Err("an array of no numbers. The address would be the next local's slot, and an index into it would read that local"
                            .into());
                    }
                    for k in 0..*len {
                        let r = base.checked_add(k as Reg).ok_or_else(|| {
                            format!("an array of {len} numbers from v{base} runs past v255")
                        })?;
                        read(r, i, &writes, "an array literal")?;
                    }
                    lengths.insert(*dst, *len);
                    writes[*dst as usize].push(i);
                }
                RegOp::Index { dst, base, at } => {
                    read(*base, i, &writes, "an index")?;
                    bound(&lengths, *base, *at, "read")?;
                    writes[*dst as usize].push(i);
                }
                RegOp::SetIndex { base, at, src } => {
                    read(*base, i, &writes, "an indexed store")?;
                    read(*src, i, &writes, "an indexed store")?;
                    bound(&lengths, *base, *at, "written")?;
                }
                RegOp::Call { name, args } => {
                    for a in args {
                        read(*a, i, &writes, &format!("the call to `{name}`"))?;
                    }
                }
                RegOp::CallHere { dst, name, args } => {
                    for a in args {
                        read(*a, i, &writes, &format!("the call to `{name}`"))?;
                    }
                    writes[*dst as usize].push(i);
                }
                RegOp::ReturnValue { src } => {
                    read(*src, i, &writes, "a return")?;
                }
                RegOp::Label(_) | RegOp::Jump { .. } | RegOp::Return { .. } => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_is_declared_and_every_declared_one_has_a_class() {
        let classes = all();
        assert_eq!(classes.len(), SHAPES.len());
        for (c, d) in classes.iter().zip(SHAPES) {
            assert_eq!(c.produces(), d.produces);
            assert_eq!(c.hands_on_to(), d.hands_on_to);
            assert_eq!(c.lowers_today(), d.implemented, "{}", d.produces);
            assert!(!d.implementation.is_empty(), "{}", d.produces);
            assert!(
                !d.fused_into.is_empty(),
                "every shape here is folded into a neighbour, and a register \
that does not say which is a register claiming a module that does not exist"
            );
        }
        assert_eq!(SHAPES.len(), 2, "two shapes, one per emitter consumer");
    }

    /// The gate's program computes rather than states, and the stack
    /// arithmetic that every encoder depends on agrees with it.
    #[test]
    fn the_demo_program_balances_and_is_three_deep() {
        let p = StackProgram::demo("Demo");
        // Three: the string, then both operands of the addition.
        assert_eq!(p.depth().expect("a balanced program"), 3);
        assert!(
            p.ops.contains(&Op::AddInt),
            "the answer has to be computed, or a container holding a typed-in \
constant would pass the row"
        );
        assert!(!p.ops.iter().any(|o| matches!(o, Op::Str(s) if s.contains('7'))));
    }

    /// A program that pops more than it pushed is refused by name, because
    /// every encoder asks this for its container's stack depth and the three
    /// containers fail differently: the JVM's verifier refuses the class,
    /// CPython reads past its own frame.
    #[test]
    fn an_unbalanced_program_is_refused_rather_than_measured() {
        let p = StackProgram { name: "X".into(), ops: vec![Op::AddInt], functions: Vec::new() };
        let e = p.depth().expect_err("pops an empty stack");
        assert!(e.contains("pops an empty stack"), "{e}");

        let p = StackProgram { name: "X".into(), ops: vec![Op::Int(1)], functions: Vec::new() };
        let e = p.depth().expect_err("leaves a value behind");
        assert!(e.contains("still on the stack"), "{e}");
    }

    /// The register form's own demo computes its answer too, and names
    /// every operand it reads.
    #[test]
    fn the_register_demo_computes_and_reads_only_what_it_wrote() {
        let p = RegisterProgram::demo();
        p.check().expect("every operand is written before it is read");
        assert_eq!(p.registers(), 4);
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Add { .. })));
        assert!(
            !p.ops.iter().any(|o| matches!(o, RegOp::Int { value, .. } if *value == 7)),
            "the answer is in the program rather than computed by it"
        );
    }

    /// THE FAILURE A STACK FORM CANNOT HAVE. A stack machine cannot read an
    /// operand nobody pushed; a register machine reads whatever the frame
    /// held, and the program runs and prints something.
    #[test]
    fn reading_a_register_nothing_wrote_is_refused() {
        let p = RegisterProgram {
            name: "main".into(),
            ops: vec![RegOp::Add { dst: 0, a: 1, b: 2 }],
            functions: Vec::new(),
        };
        let e = p.check().expect_err("v1 was never written");
        assert!(e.contains("nothing has written"), "{e}");
    }

    /// A BRANCH IS MEASURED THROUGH BOTH ARMS, and an arm that does not
    /// leave the stack where it found it is refused - one `max_stack` is
    /// written for the whole method.
    #[test]
    fn a_branch_whose_arms_disagree_about_the_stack_is_refused() {
        let balanced = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Int(1),
                Op::If {
                    then: vec![Op::Str("a".into()), Op::PrintLine],
                    otherwise: vec![Op::Str("b".into()), Op::PrintLine],
                },
            ],
            functions: Vec::new(),
        };
        assert_eq!(balanced.depth().expect("both arms balance"), 1);

        let lopsided = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Int(1),
                Op::If {
                    then: vec![Op::Int(2)],
                    otherwise: vec![],
                },
            ],
            functions: Vec::new(),
        };
        let e = lopsided.depth().expect_err("the then arm leaves one behind");
        assert!(e.contains("leave the stack"), "{e}");
    }

    /// A LOCAL FIRST STORED INSIDE AN ARM STILL GETS A SLOT. A walk over the
    /// outer operations alone would miss it, and the JVM encoder numbers
    /// every local before it writes a byte.
    #[test]
    fn a_local_inside_a_branch_is_found_and_typed() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::ReadStr,
                Op::Store("op".into()),
                Op::Int(1),
                Op::If {
                    then: vec![Op::Int(7), Op::Store("n".into())],
                    otherwise: vec![Op::Int(8), Op::Store("n".into())],
                },
            ],
            functions: Vec::new(),
        };
        assert_eq!(
            p.locals().expect("both kinds are determined"),
            vec![("op".to_string(), Kind::Str), ("n".to_string(), Kind::Int)]
        );
        assert!(p.reads(), "it reads a word");
    }

    /// ONE NAME CANNOT HOLD BOTH KINDS. The JVM would give it one slot and
    /// two types, and which the frame holds would depend on the input.
    #[test]
    fn a_local_stored_as_both_a_number_and_a_string_is_refused() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Int(1),
                Op::Store("x".into()),
                Op::Str("a".into()),
                Op::Store("x".into()),
            ],
            functions: Vec::new(),
        };
        let e = p.locals().expect_err("one slot, two types");
        assert!(e.contains("cannot hold both"), "{e}");
    }

    /// The comparison takes two strings and leaves a number, because none of
    /// the three machines has a boolean on its operand stack.
    #[test]
    fn comparing_two_strings_leaves_something_a_branch_can_read() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Str("+".into()),
                Op::Str("+".into()),
                Op::EqStr,
                Op::If {
                    then: vec![Op::Str("same".into()), Op::PrintLine],
                    otherwise: vec![],
                },
            ],
            functions: Vec::new(),
        };
        assert_eq!(p.depth().expect("balances"), 2);
        p.locals().expect("the kinds work out");

        let wrong = StackProgram {
            name: "T".into(),
            ops: vec![Op::Int(1), Op::Int(2), Op::EqStr, Op::Store("x".into())],
            functions: Vec::new(),
        };
        let e = wrong.locals().expect_err("numbers are not strings");
        assert!(e.contains("wants a string"), "{e}");
    }

    /// A REGISTER WRITTEN ONLY ON ONE SIDE OF A BRANCH IS REFUSED, which is
    /// the same failure `check` has always been for, now that a jump can
    /// step over a write.
    #[test]
    fn a_register_written_only_on_a_path_a_jump_can_skip_is_refused() {
        let p = RegisterProgram {
            name: "main".into(),
            ops: vec![
                RegOp::Int { dst: 0, value: 0 },
                RegOp::JumpIfZero { cond: 0, to: 1 },
                RegOp::Int { dst: 1, value: 7 },
                RegOp::Label(1),
                RegOp::Call {
                    name: "printf".into(),
                    args: vec![1],
                },
                RegOp::Return { status: 0 },
            ],
            functions: Vec::new(),
        };
        let e = p.check().expect_err("v1 is written only when the jump is not taken");
        assert!(e.contains("a jump can skip"), "{e}");

        // And written before the jump, it is fine.
        let ok = RegisterProgram {
            name: "main".into(),
            ops: vec![
                RegOp::Int { dst: 0, value: 0 },
                RegOp::Int { dst: 1, value: 7 },
                RegOp::JumpIfZero { cond: 0, to: 1 },
                RegOp::Label(1),
                RegOp::Call {
                    name: "printf".into(),
                    args: vec![1],
                },
                RegOp::Return { status: 0 },
            ],
            functions: Vec::new(),
        };
        ok.check().expect("written before the jump");
    }

    /// A jump to a label that is not there is refused by name rather than
    /// encoded.
    ///
    /// THIS TEST USED TO ASSERT THAT A BACKWARDS JUMP IS REFUSED TOO, and
    /// that half is gone with G-18 rather than kept: a suite that asserts a
    /// limit after the limit has been lifted is asserting that finished work
    /// is absent. What replaced it is the loop below, which is checked rather
    /// than refused.
    #[test]
    fn a_jump_to_a_label_that_is_not_there_is_refused() {
        let p = RegisterProgram {
            name: "main".into(),
            ops: vec![RegOp::Jump { to: 9 }, RegOp::Return { status: 0 }],
            functions: Vec::new(),
        };
        let e = p.check().expect_err("no label 9");
        assert!(e.contains("does not have"), "{e}");
    }

    /// A LOOP THAT GOES ROUND IS CHECKED AND PASSES. This is the shape every
    /// front end on the machine side lowers `while n == 0 { n = 3 + 4 }` to,
    /// written out here so that the form's own gate holds it rather than only
    /// the seven front ends above it.
    #[test]
    fn a_loop_that_assigns_what_its_condition_reads_is_checked_and_passes() {
        let p = RegisterProgram {
            name: "main".into(),
            ops: vec![
                RegOp::Int { dst: 0, value: 0 },
                RegOp::Label(0),
                RegOp::Int { dst: 1, value: 0 },
                RegOp::EqInt { dst: 2, a: 0, b: 1 },
                RegOp::JumpIfZero { cond: 2, to: 1 },
                RegOp::Int { dst: 3, value: 3 },
                RegOp::Int { dst: 4, value: 4 },
                RegOp::Add { dst: 5, a: 3, b: 4 },
                RegOp::Move { dst: 0, src: 5 },
                RegOp::Jump { to: 0 },
                RegOp::Label(1),
                RegOp::Str { dst: 6, text: "librarian %d\n".into() },
                RegOp::Call { name: "printf".into(), args: vec![6, 0] },
                RegOp::Return { status: 0 },
            ],
            functions: Vec::new(),
        };
        p.check()
            .expect("the variable is written before the loop and again inside it");
    }

    /// THE FIRST ROUND IS STILL A ROUND. A body that reads what a LATER
    /// instruction in the same body writes is right from the second round on
    /// and reads whatever the frame held on the first, so it is refused - the
    /// one thing allowing backwards jumps must not have cost.
    #[test]
    fn a_loop_body_that_reads_what_it_writes_later_is_refused() {
        let p = RegisterProgram {
            name: "main".into(),
            ops: vec![
                RegOp::Int { dst: 0, value: 1 },
                RegOp::Label(0),
                RegOp::JumpIfZero { cond: 0, to: 1 },
                // v1 is read here and written next, which is backwards.
                RegOp::Move { dst: 2, src: 1 },
                RegOp::Int { dst: 1, value: 7 },
                RegOp::Jump { to: 0 },
                RegOp::Label(1),
                RegOp::Return { status: 0 },
            ],
            functions: Vec::new(),
        };
        let e = p.check().expect_err("v1 is read before anything writes it");
        assert!(e.contains("nothing has written"), "{e}");
    }

    /// A LOOP WHOSE BODY MAY NOT RUN AT ALL is the other half of the same
    /// question: `while` tests before it runs anything, so a register written
    /// only inside the body is unwritten after a loop that went round zero
    /// times. The forward exit jump is what says so, and it still does.
    #[test]
    fn a_register_written_only_inside_a_loop_is_refused_after_it() {
        let p = RegisterProgram {
            name: "main".into(),
            ops: vec![
                RegOp::Int { dst: 0, value: 0 },
                RegOp::Label(0),
                RegOp::JumpIfZero { cond: 0, to: 1 },
                RegOp::Int { dst: 1, value: 7 },
                RegOp::Jump { to: 0 },
                RegOp::Label(1),
                RegOp::Call { name: "printf".into(), args: vec![1] },
                RegOp::Return { status: 0 },
            ],
            functions: Vec::new(),
        };
        let e = p.check().expect_err("the body can run zero times");
        assert!(e.contains("a jump can skip"), "{e}");
    }

    /// A ROUND THAT STARTS IN THE MIDDLE IS REFUSED, which is what makes the
    /// argument above an argument: every write before a read inside a loop
    /// runs on every round only because the loop is entered at its top.
    #[test]
    fn a_jump_into_the_middle_of_a_loop_is_refused() {
        let p = RegisterProgram {
            name: "main".into(),
            ops: vec![
                RegOp::Int { dst: 0, value: 1 },
                // Into the loop, past its top.
                RegOp::Jump { to: 2 },
                RegOp::Label(0),
                RegOp::Int { dst: 1, value: 7 },
                RegOp::Label(2),
                RegOp::Call { name: "printf".into(), args: vec![1] },
                RegOp::Jump { to: 0 },
                RegOp::Return { status: 0 },
            ],
            functions: Vec::new(),
        };
        let e = p.check().expect_err("the round can start in the middle");
        assert!(e.contains("past the top"), "{e}");
    }

    /// A LOOP IN THE STACK FORM IS MEASURED THROUGH ITS CONDITION AND ITS
    /// BODY, and the two rules that make one `max_stack` right for every
    /// round are both refused when broken.
    #[test]
    fn a_loop_is_measured_and_its_two_depth_rules_are_enforced() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Int(0),
                Op::Store("n".into()),
                Op::While {
                    cond: vec![Op::Load("n".into()), Op::Int(0), Op::EqInt],
                    body: vec![Op::Int(3), Op::Int(4), Op::AddInt, Op::Store("n".into())],
                },
                Op::Str("librarian ".into()),
                Op::Load("n".into()),
                Op::IntToStr,
                Op::Concat,
                Op::PrintLine,
                Op::Return,
            ],
            functions: Vec::new(),
        };
        // Two for the condition's operands, two for the body's, two for the
        // concatenation: the deepest is two.
        assert_eq!(p.depth().expect("a balanced loop"), 2);
        assert_eq!(
            p.locals().expect("the kinds work out"),
            vec![("n".to_string(), Kind::Int)]
        );
        // THE LOCAL THE CONDITION READS IS FOUND BY THE WALK, which is what
        // the JVM numbers its frame from.
        assert!(p
            .every()
            .iter()
            .filter(|o| matches!(o, Op::Load(n) if n == "n"))
            .count()
            >= 2);

        let no_value = StackProgram {
            name: "T".into(),
            ops: vec![Op::While { cond: vec![], body: vec![] }],
            functions: Vec::new(),
        };
        let e = no_value.depth().expect_err("nothing to test");
        assert!(e.contains("exactly one value"), "{e}");

        let grows = StackProgram {
            name: "T".into(),
            ops: vec![Op::While {
                cond: vec![Op::Int(1)],
                body: vec![Op::Int(2)],
            }],
            functions: Vec::new(),
        };
        let e = grows.depth().expect_err("a round that grows the stack");
        assert!(e.contains("when the round began"), "{e}");

        let text = StackProgram {
            name: "T".into(),
            ops: vec![Op::While {
                cond: vec![Op::Str("x".into())],
                body: vec![],
            }],
            functions: Vec::new(),
        };
        let e = text.locals().expect_err("none of the machines branches on text");
        assert!(e.contains("the test wants"), "{e}");
    }

    /// THE FOUR OPERATORS G-22 ADDED ARE THE SAME SHAPE AS THE ARITHMETIC,
    /// which is the whole reason they are four operations and not four
    /// special cases: two integers in, one integer out, and the order of the
    /// two is the one every stack machine uses.
    #[test]
    fn the_four_new_operations_measure_and_type_like_the_arithmetic() {
        for op in [Op::LtInt, Op::AndInt, Op::OrInt, Op::ShlInt] {
            let p = StackProgram {
                name: "T".into(),
                ops: vec![Op::Int(6), Op::Int(3), op.clone(), Op::Store("x".into())],
                functions: Vec::new(),
            };
            assert_eq!(p.depth().expect("balances"), 2, "{op:?}");
            assert_eq!(
                p.locals().expect("the kinds work out"),
                vec![("x".to_string(), Kind::Int)],
                "{op:?}"
            );

            // AND NONE OF THEM TAKES TEXT. None of the three machines has a
            // bitwise operation on a string, and the JVM's verifier is the
            // one that would refuse the class rather than answer oddly.
            let wrong = StackProgram {
                name: "T".into(),
                ops: vec![Op::Str("a".into()), Op::Str("b".into()), op.clone()],
                functions: Vec::new(),
            };
            let e = wrong.locals().expect_err("text is not a number");
            assert!(e.contains("wants a number"), "{op:?}: {e}");
        }
    }

    /// A SHORT-CIRCUIT LEAVES ONE VALUE ON BOTH PATHS, which is a different
    /// rule from a branch's arms and the reason it is a different operation.
    #[test]
    fn a_short_circuit_leaves_one_value_and_both_of_its_rules_are_enforced() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Int(3),
                Op::Int(4),
                Op::LtInt,
                Op::AndAlso {
                    rhs: vec![Op::Int(3), Op::Int(1), Op::AndInt, Op::Int(1), Op::EqInt],
                },
                Op::If {
                    then: vec![Op::Str("yes".into()), Op::PrintLine],
                    otherwise: vec![],
                },
                Op::Return,
            ],
            functions: Vec::new(),
        };
        // Two for the comparison's operands, and the right side gets no
        // deeper than the two its own `and` needs.
        assert_eq!(p.depth().expect("a balanced short-circuit"), 2);
        p.locals().expect("the kinds work out");

        // A RIGHT SIDE THAT LEAVES NOTHING is the arms' rule applied to an
        // expression, and it is refused with its own sentence rather than
        // the branch's.
        let empty = StackProgram {
            name: "T".into(),
            ops: vec![Op::Int(1), Op::AndAlso { rhs: vec![] }, Op::Store("x".into())],
            functions: Vec::new(),
        };
        let e = empty.depth().expect_err("nothing for the value to be");
        assert!(e.contains("exactly one value"), "{e}");

        // AND A RIGHT SIDE THAT LEAVES TWO is the same refusal: the value of
        // the whole operation is one value, on either path.
        let two = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Int(1),
                Op::AndAlso { rhs: vec![Op::Int(1), Op::Int(2)] },
                Op::Store("x".into()),
            ],
            functions: Vec::new(),
        };
        let e = two.depth().expect_err("two values where one was wanted");
        assert!(e.contains("exactly one value"), "{e}");

        // AND IT DOES NOT BRANCH ON TEXT, which is the same answer the loop
        // next door gives.
        let text = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Int(1),
                Op::AndAlso { rhs: vec![Op::Str("a".into())] },
                Op::Store("x".into()),
            ],
            functions: Vec::new(),
        };
        let e = text.locals().expect_err("none of the machines branches on text");
        assert!(e.contains("the test wants"), "{e}");
    }

    /// A LOCAL READ ONLY INSIDE A SHORT-CIRCUIT'S RIGHT SIDE IS STILL FOUND.
    /// Two of the three encoders number their locals before they emit a byte,
    /// and `n != 0 && n < 4` reads the local twice - the second read inside
    /// the operation.
    #[test]
    fn every_walks_into_a_short_circuits_right_side() {
        let p = StackProgram {
            name: "T".into(),
            ops: vec![
                Op::Int(2),
                Op::Store("n".into()),
                Op::Load("n".into()),
                Op::Int(0),
                Op::EqInt,
                Op::AndAlso {
                    rhs: vec![Op::Load("n".into()), Op::Int(4), Op::LtInt],
                },
                Op::If { then: vec![], otherwise: vec![] },
                Op::Return,
            ],
            functions: Vec::new(),
        };
        p.depth().expect("balances");
        assert_eq!(
            p.every()
                .iter()
                .filter(|o| matches!(o, Op::Load(n) if n == "n"))
                .count(),
            2,
            "the read inside the right side was not walked"
        );
    }

    /// THE REGISTER SIDE HAS NO SHORT-CIRCUIT OPERATION AND WRITES THE JUMPS,
    /// and this is the shape all three front ends on that side produce -
    /// written out here so the form's own gate holds it.
    ///
    /// THE ZERO BEFORE THE FIRST JUMP IS WHAT MAKES IT PASS, and the second
    /// half of this test is the same program without it.
    #[test]
    fn a_short_circuit_written_as_jumps_is_checked_and_passes() {
        let ops = |zero_first: bool| {
            let mut v = vec![
                RegOp::Int { dst: 1, value: 3 },
                RegOp::Int { dst: 2, value: 4 },
                RegOp::Lt { dst: 3, a: 1, b: 2 },
            ];
            if zero_first {
                v.push(RegOp::Int { dst: 0, value: 0 });
            }
            v.extend([
                RegOp::JumpIfZero { cond: 3, to: 0 },
                RegOp::Int { dst: 4, value: 3 },
                RegOp::Int { dst: 5, value: 1 },
                RegOp::And { dst: 6, a: 4, b: 5 },
                RegOp::EqInt { dst: 7, a: 6, b: 5 },
                RegOp::JumpIfZero { cond: 7, to: 0 },
                RegOp::Int { dst: 0, value: 1 },
                RegOp::Label(0),
                RegOp::Call { name: "printf".into(), args: vec![0] },
                RegOp::Return { status: 0 },
            ]);
            RegisterProgram { name: "main".into(), ops: v, functions: Vec::new() }
        };
        ops(true)
            .check()
            .expect("the destination is written before the first jump");
        let e = ops(false)
            .check()
            .expect_err("every write to v0 is on a path a jump can skip");
        assert!(e.contains("a jump can skip"), "{e}");
    }

    /// The four new register operations read both their operands, which is
    /// what `check` is for on this side.
    #[test]
    fn the_four_new_register_operations_read_what_they_are_given() {
        for (what, make) in [
            ("a comparison", 0usize),
            ("a bitwise operation", 1),
            ("a bitwise operation", 2),
            ("a bitwise operation", 3),
        ]
        .iter()
        .enumerate()
        .map(|(i, (w, _))| {
            (
                *w,
                match i {
                    0 => RegOp::Lt { dst: 0, a: 1, b: 2 },
                    1 => RegOp::And { dst: 0, a: 1, b: 2 },
                    2 => RegOp::Or { dst: 0, a: 1, b: 2 },
                    _ => RegOp::Shl { dst: 0, a: 1, b: 2 },
                },
            )
        }) {
            let p = RegisterProgram { name: "main".into(), ops: vec![make.clone()], functions: Vec::new() };
            let e = p.check().expect_err("v1 was never written");
            assert!(e.contains("nothing has written"), "{make:?}: {e}");
            assert!(e.contains(what), "{make:?} should be named {what}: {e}");
            assert_eq!(p.registers(), 3, "{make:?}");
        }
    }

    #[test]
    fn the_two_shapes_are_exactly_the_emitters_two_consumers() {
        // THE JOIN THAT KEEPS THE CHAIN HONEST. This layer splits in two
        // because the layer above it has two consumers. If the language lists
        // ever drift apart, one of these registers is wrong - and the failure
        // would otherwise show up as a compiler lowering into a shape its
        // emitter cannot read.
        for (shape, want) in SHAPES.iter().zip(crate::emitter::ENCODINGS) {
            let mut mine: Vec<&str> = shape.languages.to_vec();
            let mut theirs: Vec<&str> = want.languages.to_vec();
            mine.sort_unstable();
            theirs.sort_unstable();
            assert_eq!(
                mine, theirs,
                "`{}` lowers for a different set of languages than `{}` emits for",
                shape.produces, want.name
            );
        }
    }

    #[test]
    fn the_split_begins_here_and_is_two_wide() {
        // THIS LAYER IS WHERE THE CHAIN STOPS HANDING ON ONE KIND OF THING.
        //
        // An earlier version of this test reached down into the layers below
        // to assert they hand on one kind each. That made Lowering depend on
        // three modules above it in nothing and below it in the chain, so a
        // change to any of them could fail this one - and a layer that cannot
        // be finished without its neighbours is not a layer.
        //
        // The only join Lowering owns is the one upwards, to the consumer that
        // made it two classes, and that is the test above.
        assert_eq!(SHAPES.len(), 2, "lowering is where the split begins");
        let mut consumers: Vec<&str> = SHAPES.iter().map(|s| s.hands_on_to).collect();
        consumers.sort_unstable();
        consumers.dedup();
        assert_eq!(
            consumers.len(),
            2,
            "two shapes that hand on to the same consumer would be one shape"
        );
    }

    /// A TRY MAY NOT BEGIN WITH ANYTHING ON THE STACK, and the reason is the
    /// three machines rather than this module's convenience: all of them
    /// CLEAR the operand stack when they enter a handler. A `try` in the
    /// middle of an expression would lose whatever was under it, with no
    /// instruction anywhere to blame.
    #[test]
    fn a_try_inside_an_expression_is_refused_because_the_handler_clears_the_stack() {
        let p = StackProgram {
            name: "m".into(),
            ops: vec![
                Op::Str("librarian ".into()),
                Op::Try {
                    body: vec![Op::Int(7), Op::Store("n".into())],
                    caught: Caught::DivideByZero,
                    handler: vec![Op::Int(3), Op::Store("n".into())],
                },
                Op::PrintLine,
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let why = p.depth().err().expect("a try over a live operand is refused");
        assert!(
            why.contains("clear the operand stack"),
            "the refusal does not say why: {why:?}"
        );

        // AND THE SAME TRY AT STATEMENT LEVEL IS FINE, which is the control:
        // without it the assertion above would also pass on a module that
        // refused every `try` there is.
        let ok = StackProgram {
            name: "m".into(),
            ops: vec![
                Op::Try {
                    body: vec![Op::Int(7), Op::Store("n".into())],
                    caught: Caught::DivideByZero,
                    handler: vec![Op::Int(3), Op::Store("n".into())],
                },
                Op::Load("n".into()),
                Op::IntToStr,
                Op::PrintLine,
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let depth = ok.depth().expect("a try at statement level balances");
        assert!(
            depth >= 1,
            "the depth is {depth}, and every machine pushes the exception at \
the handler - so one word is the floor even for a body that needs none"
        );
    }

    /// A LOCAL FIRST STORED INSIDE A HANDLER STILL GETS A SLOT. Two of the
    /// three encoders number their locals before they emit a byte, so a walk
    /// that stopped at the outside of a `try` would leave one of them a name
    /// it never numbered - a panic in the encoder, or worse a slot somebody
    /// else is using.
    #[test]
    fn a_local_stored_only_in_a_handler_is_still_one_of_the_programs_locals() {
        let p = StackProgram {
            name: "m".into(),
            ops: vec![
                Op::Try {
                    body: vec![Op::Int(7), Op::Int(0), Op::DivInt, Op::Store("a".into())],
                    caught: Caught::DivideByZero,
                    handler: vec![Op::Str("x".into()), Op::Store("b".into())],
                },
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let locals = p.locals().expect("the kinds work out");
        assert_eq!(
            locals,
            vec![("a".to_string(), Kind::Int), ("b".to_string(), Kind::Str)],
            "a handler's own local is missing or mistyped"
        );
    }

    /// A HANDLER THAT LEAVES SOMETHING BEHIND IS REFUSED, the same way a
    /// branch's arm is: one `max_stack` is written for the whole method, and
    /// a list that does not hand the stack back makes the figure right for
    /// one input and wrong for another.
    #[test]
    fn a_handler_has_to_leave_the_stack_as_it_found_it() {
        let p = StackProgram {
            name: "m".into(),
            ops: vec![
                Op::Try {
                    body: vec![Op::Int(7), Op::Store("n".into())],
                    caught: Caught::Any,
                    handler: vec![Op::Int(3)],
                },
                Op::Return,
            ],
            functions: Vec::new(),
        };
        let why = p.depth().err().expect("an unbalanced handler is refused");
        assert!(
            why.contains("handler") && why.contains("leave it as they found it"),
            "the refusal does not name the rule: {why:?}"
        );
    }

    /// A THROW TAKES A STRING AND NOT A NUMBER. The operation promises an
    /// error carrying a MESSAGE, and the three encoders each call a
    /// constructor that takes one.
    #[test]
    fn a_throw_wants_the_message_it_promises() {
        let p = StackProgram {
            name: "m".into(),
            ops: vec![Op::Int(7), Op::Throw],
            functions: Vec::new(),
        };
        let why = p
            .locals()
            .err()
            .expect("a throw of a number is refused");
        assert!(
            why.contains("Throw"),
            "the refusal does not name the operation: {why:?}"
        );
    }

}
