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
    /// Leave the entry point.
    Return,
}

/// A program in the stack form: a name and a list of operations.
///
/// No blocks and no jumps, which is the difference from [`RegisterForm`]
/// rather than an omission: control flow in this shape is still structured,
/// and nothing here needs any yet.
#[derive(Clone, Debug)]
pub struct StackProgram {
    /// What the entry point is called. The JVM wants this to match the file.
    pub name: String,
    /// The operations, in order.
    pub ops: Vec<Op>,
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
        }
    }

    /// How deep the operand stack gets, and what it ends with.
    ///
    /// Every one of the three encoders has to declare a stack depth to its
    /// container - the JVM's `max_stack`, CPython's `co_stacksize`, Ark's
    /// number of registers - and a figure that is too small is a verifier
    /// error in one of them and a silent overwrite in another. Computed once
    /// here rather than counted three times.
    pub fn depth(&self) -> Result<usize, String> {
        let mut at = 0i32;
        let mut most = 0i32;
        for (i, op) in self.ops.iter().enumerate() {
            let (pops, pushes) = match op {
                Op::Int(_) | Op::Str(_) => (0, 1),
                Op::AddInt
                | Op::SubInt
                | Op::MulInt
                | Op::DivInt
                | Op::RemInt
                | Op::Concat => (2, 1),
                Op::IntToStr => (1, 1),
                Op::PrintLine => (1, 0),
                Op::ReadInt | Op::Load(_) => (0, 1),
                Op::Store(_) => (1, 0),
                Op::Return => (0, 0),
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
        if at != 0 {
            return Err(format!(
                "the program ends with {at} value(s) still on the stack. \
Every operand pushed has to be consumed, or the container is asked for a \
frame that outlives the method"
            ));
        }
        Ok(most as usize)
    }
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
    /// Call a function the linker will resolve, with these registers as its
    /// arguments in order. The result is discarded.
    ///
    /// The name is external on purpose: the machine side's whole point is
    /// that it hands an object to a linker, and a call to something another
    /// object defines is the thing an object is for.
    Call { name: String, args: Vec<Reg> },
    /// Leave the entry point with this status.
    Return { status: i32 },
}

/// A program in the register form.
#[derive(Clone, Debug)]
pub struct RegisterProgram {
    /// The entry point's name. `main`, for anything a C runtime starts.
    pub name: String,
    /// The instructions, in order.
    pub ops: Vec<RegOp>,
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
        }
    }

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
                RegOp::Int { dst, .. } | RegOp::Str { dst, .. } | RegOp::ReadInt { dst } => seen(*dst),
                RegOp::Add { dst, a, b }
                | RegOp::Sub { dst, a, b }
                | RegOp::Mul { dst, a, b }
                | RegOp::Div { dst, a, b } => {
                    seen(*dst);
                    seen(*a);
                    seen(*b);
                }
                RegOp::Call { args, .. } => {
                    for a in args {
                        seen(*a);
                    }
                }
                RegOp::Return { .. } => {}
            }
        }
        (most + 1) as usize
    }

    /// Refuse a program that reads a register nothing has written.
    ///
    /// An unwritten slot is whatever the stack happened to hold, so the
    /// program runs and prints something. That is the failure this shape can
    /// have and the stack form cannot: a stack machine cannot read an operand
    /// that was never pushed, and a register machine can.
    pub fn check(&self) -> Result<(), String> {
        let mut written: Vec<bool> = vec![false; self.registers()];
        let mut read = |r: Reg, written: &Vec<bool>, what: &str| -> Result<(), String> {
            if !written.get(r as usize).copied().unwrap_or(false) {
                return Err(format!(
                    "{what} reads v{r}, which nothing has written. An \
unwritten register is whatever the frame happened to hold, so the program \
runs and prints something"
                ));
            }
            Ok(())
        };
        for o in &self.ops {
            match o {
                RegOp::Int { dst, .. }
                | RegOp::Str { dst, .. }
                | RegOp::ReadInt { dst } => written[*dst as usize] = true,
                RegOp::Add { dst, a, b } => {
                    read(*a, &written, "an addition")?;
                    read(*b, &written, "an addition")?;
                    written[*dst as usize] = true;
                }
                RegOp::Sub { dst, a, b }
                | RegOp::Mul { dst, a, b }
                | RegOp::Div { dst, a, b } => {
                    read(*a, &written, "an arithmetic operation")?;
                    read(*b, &written, "an arithmetic operation")?;
                    written[*dst as usize] = true;
                }
                RegOp::Call { name, args } => {
                    for a in args {
                        read(*a, &written, &format!("the call to `{name}`"))?;
                    }
                }
                RegOp::Return { .. } => {}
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
        let p = StackProgram { name: "X".into(), ops: vec![Op::AddInt] };
        let e = p.depth().expect_err("pops an empty stack");
        assert!(e.contains("pops an empty stack"), "{e}");

        let p = StackProgram { name: "X".into(), ops: vec![Op::Int(1)] };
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
        };
        let e = p.check().expect_err("v1 was never written");
        assert!(e.contains("nothing has written"), "{e}");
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
}
