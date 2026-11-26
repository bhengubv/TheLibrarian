//! x86-64 System V assembly, encoded from the register form.
//!
//! [`crate::emitter::MachineCode`]'s second implementation. `cc::x86` is the
//! first and it is not this: it walks a C-shaped resolved tree and emits as
//! it goes, which is a real design choice this project measured the value of
//! - the key for a unit comes out of the same parse as the object. What it
//! cannot do is take a program that did not come from C.
//!
//! So this reads [`RegisterProgram`], which is the shape
//! [`crate::lowering::RegisterForm`] has described since the chain was
//! written down and nothing produced.
//!
//! ## One encoder for five languages, said plainly
//!
//! Rust, Swift and Go reach machine code through this row of
//! [`crate::emitter::ENCODINGS`] along with C and C++, and there is ONE
//! encoder behind it because there is one target. That is the same situation
//! Java and Kotlin are in on the other side, where one encoder serves two
//! languages because `kotlinc` and `javac` stop at the same bytecode - and it
//! is why that register has two classes rather than ten.
//!
//! **All three are compiled here now**, by [`crate::rustfe`],
//! [`crate::swift`] and [`crate::go`], each reading its own language into the
//! register form this encoder takes. This paragraph used to say that nothing
//! in this tree read a line of any of them and that the gate supplied the
//! program; that was true of the gate written before the work, and the work
//! is done.
//!
//! What one encoder behind three languages still does NOT mean is three
//! questions: the three front ends are what make them three, because each
//! decides something the others do not - Go refuses to mix a string and a
//! number, Rust matches a format against its arguments, Swift puts in the
//! separator its own `print` documents.
//!
//! ## Virtual registers live in the frame
//!
//! Every named register gets eight bytes below `%rbp` and the real registers
//! are scratch. A register ALLOCATOR - deciding which names can share which
//! of the sixteen machine registers, and which have to be spilled - is the
//! thing this does not do, and it is the honest difference between this and a
//! back end. Correct, and slower than it needs to be.

use crate::lowering::{Reg, RegOp, RegisterProgram};

/// Where the arguments go, in order, under the System V ABI.
///
/// Six of them, and the seventh onwards go on the stack - which this refuses
/// rather than gets wrong, because a misplaced argument is a call that runs
/// and reads rubbish.
pub const ARG_REGISTERS: [&str; 6] = ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9"];

/// The frame offset of a virtual register, in bytes below `%rbp`.
fn slot(r: Reg) -> i64 {
    -8 * (r as i64 + 1)
}

/// Encode a register-form program as assembly text.
///
/// Text rather than an object, because that is where this layer's work ends:
/// `as` turns it into an object and `crate::linker` links it, the same two
/// steps `cc::driver` takes after `cc::x86`.
pub fn encode(program: &RegisterProgram) -> Result<String, String> {
    // AN UNWRITTEN REGISTER IS WHATEVER THE FRAME HELD, so the program would
    // run and print something. Refused before a byte is emitted.
    program.check()?;

    let n = program.registers();
    // The frame holds every virtual register, and System V wants `%rsp`
    // sixteen-byte aligned at a call. The prologue pushes `%rbp`, so the
    // frame itself has to be a multiple of sixteen to keep it that way.
    let frame = ((n * 8) + 15) / 16 * 16;

    let mut text = String::new();
    let mut rodata = String::new();
    let mut strings = 0usize;

    text.push_str("  .text\n");
    text.push_str(&format!("  .globl {}\n", program.name));
    text.push_str(&format!("  .type {}, @function\n", program.name));
    text.push_str(&format!("{}:\n", program.name));
    // THE FRAME IS DESCRIBED, which costs three directives for something this
    // program does not use. `crate::cc::driver` explains why C pays them too:
    // a frame an unwinder cannot describe stops the walk, and the exception
    // passing through may have been thrown three frames away in C++.
    text.push_str("  .cfi_startproc\n");
    text.push_str("  pushq %rbp\n");
    text.push_str("  .cfi_def_cfa_offset 16\n");
    text.push_str("  .cfi_offset %rbp, -16\n");
    text.push_str("  movq %rsp, %rbp\n");
    text.push_str("  .cfi_def_cfa_register %rbp\n");
    if frame > 0 {
        text.push_str(&format!("  subq ${frame}, %rsp\n"));
    }

    let mut returned = false;
    for o in &program.ops {
        match o {
            RegOp::Int { dst, value } => {
                text.push_str(&format!("  movq ${value}, {}(%rbp)\n", slot(*dst)));
            }
            RegOp::Str { dst, text: s } => {
                let label = format!(".LC{strings}");
                strings += 1;
                rodata.push_str(&format!("{label}:\n  .string \"{}\"\n", escape(s)));
                // RIP-RELATIVE, not absolute. An absolute address needs a
                // relocation the image may not be able to satisfy, and
                // `leaq sym(%rip)` is what every position-independent object
                // uses for exactly this.
                text.push_str(&format!("  leaq {label}(%rip), %rax\n"));
                text.push_str(&format!("  movq %rax, {}(%rbp)\n", slot(*dst)));
            }
            RegOp::Add { dst, a, b } => {
                text.push_str(&format!("  movq {}(%rbp), %rax\n", slot(*a)));
                text.push_str(&format!("  addq {}(%rbp), %rax\n", slot(*b)));
                text.push_str(&format!("  movq %rax, {}(%rbp)\n", slot(*dst)));
            }
            // THE LEFT OPERAND GOES IN %rax AND THE RIGHT IS SUBTRACTED FROM
            // IT. `subq b, a` is a - b in AT&T order, which is the order a
            // calculator printing `7 - 5 = 2` depends on and the one that
            // reads backwards to anybody used to Intel syntax.
            RegOp::Sub { dst, a, b } => {
                text.push_str(&format!("  movq {}(%rbp), %rax\n", slot(*a)));
                text.push_str(&format!("  subq {}(%rbp), %rax\n", slot(*b)));
                text.push_str(&format!("  movq %rax, {}(%rbp)\n", slot(*dst)));
            }
            // `imulq src, dst` is the two-operand form, which takes its
            // destination in a register - the one-operand `imulq` would write
            // %rdx:%rax and clobber a register this frame is using.
            RegOp::Mul { dst, a, b } => {
                text.push_str(&format!("  movq {}(%rbp), %rax\n", slot(*a)));
                text.push_str(&format!("  imulq {}(%rbp), %rax\n", slot(*b)));
                text.push_str(&format!("  movq %rax, {}(%rbp)\n", slot(*dst)));
            }
            // DIVISION IS THE ONE THAT NEEDS A SECOND REGISTER. `idivq`
            // divides %rdx:%rax, so the high half has to be the sign
            // extension of the low one or the quotient is nonsense - `cqto`
            // is that sign extension, and leaving it out is the classic way
            // to get a correct-looking divide that is wrong for negatives.
            //
            // A zero divisor traps, the same as the C program would. This
            // form has no way to raise anything, which is said here rather
            // than left to be found.
            RegOp::Div { dst, a, b } => {
                text.push_str(&format!("  movq {}(%rbp), %rax\n", slot(*a)));
                text.push_str("  cqto\n");
                text.push_str(&format!("  idivq {}(%rbp)\n", slot(*b)));
                text.push_str(&format!("  movq %rax, {}(%rbp)\n", slot(*dst)));
            }
            // `scanf("%d", &slot)`, WHICH IS THE ONE OPERATION HERE THAT
            // NEEDS AN ADDRESS. Everything else names a slot and the encoder
            // loads it; `scanf` writes THROUGH a pointer, so the slot's
            // address is computed with `leaq` and passed.
            //
            // THE SLOT IS ZEROED FIRST, deliberately. If the input is not a
            // number, `scanf` returns 0 and leaves the slot untouched - which
            // would be whatever the frame happened to hold, and the program
            // would print a number nobody typed. Zero is wrong too, but it is
            // the same wrong every time, which is the difference between a
            // bug you can see and one you cannot.
            //
            // `%al` is zeroed for the same reason as the call below: `scanf`
            // is variadic and reads it to decide whether to spill the vector
            // registers.
            RegOp::ReadInt { dst } => {
                let label = format!(".LC{strings}");
                strings += 1;
                rodata.push_str(&format!("{label}:\n  .string \"%d\"\n"));
                text.push_str(&format!("  movq $0, {}(%rbp)\n", slot(*dst)));
                text.push_str(&format!("  leaq {label}(%rip), %rdi\n"));
                text.push_str(&format!("  leaq {}(%rbp), %rsi\n", slot(*dst)));
                text.push_str("  movl $0, %eax\n");
                text.push_str("  call scanf\n");
            }
            RegOp::Call { name, args } => {
                if args.len() > ARG_REGISTERS.len() {
                    return Err(format!(
                        "the call to `{name}` has {} arguments and System V \
passes {} in registers. The rest go on the stack, which this does not do - \
and a misplaced argument is a call that runs and reads rubbish",
                        args.len(),
                        ARG_REGISTERS.len()
                    ));
                }
                for (i, a) in args.iter().enumerate() {
                    text.push_str(&format!(
                        "  movq {}(%rbp), {}\n",
                        slot(*a),
                        ARG_REGISTERS[i]
                    ));
                }
                // `%al` IS NOT OPTIONAL FOR A VARIADIC CALL. System V says it
                // holds the number of vector registers used, and `printf`
                // reads it to decide whether to spill the SSE registers.
                // Leaving it as whatever was there makes a working call into
                // one that sometimes crashes in the callee's prologue.
                text.push_str("  movl $0, %eax\n");
                text.push_str(&format!("  call {name}\n"));
            }
            RegOp::Return { status } => {
                text.push_str(&format!("  movl ${status}, %eax\n"));
                text.push_str("  leave\n");
                text.push_str("  ret\n");
                returned = true;
            }
        }
    }

    // A FUNCTION THAT RUNS OFF ITS END RETURNS WHATEVER IS IN `%rax`, which
    // is the result of the last call. The register form need not say
    // `Return`; the processor does need one.
    if !returned {
        text.push_str("  movl $0, %eax\n");
        text.push_str("  leave\n");
        text.push_str("  ret\n");
    }
    text.push_str("  .cfi_endproc\n");
    text.push_str(&format!("  .size {0}, .-{0}\n", program.name));

    if !rodata.is_empty() {
        text.push_str("\n  .section .rodata\n");
        text.push_str(&rodata);
    }
    // Without this the linker warns and gives the whole image an executable
    // stack, which is a real loss behind a warning nobody reads.
    text.push_str("\n  .section .note.GNU-stack,\"\",@progbits\n");
    Ok(text)
}

/// A string constant as `.string` wants it.
///
/// `as` reads the same escapes C does, so a backslash or a quote in the text
/// has to survive being written into assembly - and a newline has to arrive
/// as the two characters rather than as a line break, which would end the
/// directive.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_addition_is_an_instruction_and_the_answer_is_not_a_constant() {
        let a = encode(&RegisterProgram::demo()).expect("encodes");
        assert!(a.contains("addq"), "no addition:\n{a}");
        assert!(!a.contains("$7"), "the answer is an immediate:\n{a}");
        assert!(a.contains("$3") && a.contains("$4"), "{a}");
    }

    /// `%al` carries the vector-register count for a variadic call. Leaving
    /// it alone makes a call that works until the callee decides to spill.
    #[test]
    fn a_call_sets_the_vector_count() {
        let a = encode(&RegisterProgram::demo()).expect("encodes");
        let at = a.find("call printf").expect("the call");
        let before = &a[..at];
        assert!(
            before.rsplit('\n').take(3).any(|l| l.contains("movl $0, %eax")),
            "the vector count is not set just before the call:\n{a}"
        );
    }

    /// The arguments go in System V's order, and the string is first.
    #[test]
    fn the_arguments_land_in_the_abis_registers_in_order() {
        let a = encode(&RegisterProgram::demo()).expect("encodes");
        let rdi = a.find("%rdi").expect("the first argument");
        let rsi = a.find("%rsi").expect("the second");
        assert!(rdi < rsi, "the arguments are out of order:\n{a}");
    }

    /// Seven arguments is a stack argument, which this does not do.
    #[test]
    fn more_arguments_than_the_registers_hold_is_refused() {
        let mut ops = vec![];
        for i in 0..7u8 {
            ops.push(RegOp::Int {
                dst: i,
                value: i as i32,
            });
        }
        ops.push(RegOp::Call {
            name: "f".into(),
            args: (0..7).collect(),
        });
        let p = RegisterProgram {
            name: "main".into(),
            ops,
        };
        let e = encode(&p).expect_err("the seventh goes on the stack");
        assert!(e.contains("System V passes"), "{e}");
    }

    /// The frame has to stay sixteen-byte aligned at a call, which is what
    /// the ABI requires and what a callee using SSE relies on.
    #[test]
    fn the_frame_is_sixteen_byte_aligned() {
        let a = encode(&RegisterProgram::demo()).expect("encodes");
        let line = a
            .lines()
            .find(|l| l.contains("subq $"))
            .expect("a frame is opened");
        let n: i64 = line
            .trim()
            .trim_start_matches("subq $")
            .split(',')
            .next()
            .expect("a size")
            .parse()
            .expect("a number");
        assert_eq!(n % 16, 0, "{line}");
        assert!(n >= 8 * RegisterProgram::demo().registers() as i64);
    }

    /// A newline in a string constant has to reach the assembler as two
    /// characters; written literally it would end the directive.
    #[test]
    fn a_newline_in_a_constant_survives_being_written_into_assembly() {
        assert_eq!(escape("a\nb"), "a\\nb");
        assert_eq!(escape("say \"x\""), "say \\\"x\\\"");
        let a = encode(&RegisterProgram::demo()).expect("encodes");
        assert!(a.contains("librarian %d\\n"), "{a}");
        assert_eq!(
            a.lines().filter(|l| l.contains(".string")).count(),
            1,
            "the constant was split across lines:\n{a}"
        );
    }

    #[test]
    fn a_program_that_reads_an_unwritten_register_does_not_reach_the_assembler() {
        let p = RegisterProgram {
            name: "main".into(),
            ops: vec![RegOp::Call {
                name: "f".into(),
                args: vec![3],
            }],
        };
        let e = encode(&p).expect_err("v3 was never written");
        assert!(e.contains("nothing has written"), "{e}");
    }
}
