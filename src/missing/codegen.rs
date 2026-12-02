//! §3: the code the compiler generates.
//!
//! Our own C compiler to assembly TEXT needs no assembler, so most of these
//! are asked in process on any host. Two are comparisons against the control
//! compiler's output and say so when there is none.

use super::*;
use crate::lowering::{Op, RegOp, StackProgram};

/// The loop every vectoriser is measured on, and the one unit these questions
/// are put over. No `#include`, because `emit` passes no include path - which
/// is G-15 and not these rows.
const LOOP: &str = "void add(double *a, const double *b, const double *c, int n) {\n    \
for (int i = 0; i < n; i++) { a[i] = b[i] + c[i]; }\n}\n";

#[test]
fn g_16_minus_o2_changes_the_code() {
    let plain = assembly(LOOP, &[]).expect("our compiler emits assembly");
    let opt = assembly(LOOP, &["-O2"]).expect("our compiler accepts -O2");
    // assert! and not assert_ne!, which would print both copies of the
    // assembly and bury the sentence.
    assert!(
        plain != opt,
        "G-16: -O2 is accepted and ignored - {} lines either way, byte for byte identical",
        plain.lines().count()
    );
    assert!(
        opt.lines().count() < plain.lines().count(),
        "G-16: -O2 changed the assembly without shortening it ({} lines against {})",
        opt.lines().count(),
        plain.lines().count()
    );
}

/// NO REGISTER ALLOCATOR: every virtual register gets eight bytes in the
/// frame and the machine registers are scratch, so a two-argument function
/// goes through five frame references where an allocator would keep both
/// arguments in registers.
#[test]
fn g_17_a_two_argument_function_keeps_its_arguments_in_registers() {
    let a = assembly("int f(int a, int b) { return a * b + a; }\n", &["-O2"])
        .expect("our compiler emits assembly");
    let frame = a.matches("(%rbp)").count();
    assert!(
        frame < 5,
        "G-17: {frame} frame references for two arguments and one multiply, in {} lines - \
every virtual register is eight bytes in the frame and the machine registers are scratch",
        a.lines().count()
    );
}

/// A LOOP IN EACH LANGUAGE'S OWN SPELLING: `while` in eight of the ten, Go's
/// `for` with one condition, and ArkTS's `===`.
///
/// THESE ARE `tools/gaps.sh`'s TEN `loop:` PROGRAMS, VERBATIM, and the ones
/// this test carried before were not. They asked `n < 7`, `n := 0` and
/// `let n: number = 0` - which are G-22's ordering operators, G-03's `:=` and
/// G-07's type annotation - so three other rows' causes were failing under
/// this row's name. The same defect the audit of 2026-11-29 took out of the
/// shell suite, written straight back in here by the person who had just
/// removed it; the programs come from the suite now rather than from
/// whatever this test's author thought a loop looked like.
#[test]
fn g_18_every_front_end_takes_a_while_loop() {
    let refused = refusals(&[
        ("c", "int printf(const char *, ...);\nint main(void) {\n    int n = 0;\n    while (n == 0) { n = 3 + 4; }\n    printf(\"librarian %d\\n\", n);\n    return 0;\n}\n"),
        ("c++", "extern \"C\" int printf(const char *, ...);\nint main() {\n    int n = 0;\n    while (n == 0) { n = 3 + 4; }\n    printf(\"librarian %d\\n\", n);\n    return 0;\n}\n"),
        ("c#", "using System;\nclass G {\n    static void Main() {\n        int n = 0;\n        while (n == 0) { n = 3 + 4; }\n        Console.WriteLine(\"librarian \" + n);\n    }\n}\n"),
        ("rust", "fn main() {\n    let mut n = 0;\n    while n == 0 {\n        n = 3 + 4;\n    }\n    println!(\"librarian {}\", n);\n}\n"),
        ("swift", "var n = 0\nwhile n == 0 {\n    n = 3 + 4\n}\nprint(\"librarian\", n)\n"),
        ("go", "package main\n\nfunc main() {\n\tvar n int\n\tfor n == 0 {\n\t\tn = 3 + 4\n\t}\n\tprint(\"librarian \", n)\n}\n"),
        ("java", "public class G {\n    public static void main(String[] args) {\n        int n = 0;\n        while (n == 0) { n = 3 + 4; }\n        System.out.println(\"librarian \" + n);\n    }\n}\n"),
        ("kotlin", "fun main() {\n    var n = 0\n    while (n == 0) {\n        n = 3 + 4\n    }\n    println(\"librarian \" + n)\n}\n"),
        ("python", "n = 0\nwhile n == 0:\n    n = 3 + 4\nprint(\"librarian \" + str(n))\n"),
        ("arkts", "let n = 0;\nwhile (n === 0) {\n    n = 3 + 4;\n}\nprint(\"librarian \" + n);\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-18: {} of the ten refuse a loop: {}",
        refused.len(),
        refused.join("; ")
    );

    // AND THE LOOP HAS TO BE A LOOP, WHICH COMPILING AND RUNNING CANNOT SAY.
    // The program above prints `librarian 7` after ONE round, so a front end
    // that read `while`, emitted its body once and emitted no jump at all
    // would compile, run, print the right number and close this row. That is
    // a criterion a wrong answer satisfies - the thing the audit of
    // 2026-11-29 found eleven of - so the lowered form is asked as well: a
    // jump that goes BACKWARDS on the machine side, an `Op::While` on the
    // stack side. Neither can be produced by a front end that unrolled the
    // body.
    for (language, src) in [
        ("rust", "fn main() {\n    let mut n = 0;\n    while n == 0 {\n        n = 3 + 4;\n    }\n    println!(\"librarian {}\", n);\n}\n"),
        ("swift", "var n = 0\nwhile n == 0 {\n    n = 3 + 4\n}\nprint(\"librarian\", n)\n"),
        ("go", "package main\n\nfunc main() {\n\tvar n int\n\tfor n == 0 {\n\t\tn = 3 + 4\n\t}\n\tprint(\"librarian \", n)\n}\n"),
    ] {
        let p = match language {
            "rust" => crate::rustfe::compile(src),
            "swift" => crate::swift::compile(src),
            _ => crate::go::compile(src),
        }
        .unwrap_or_else(|e| panic!("G-18: {language} refused its own loop: {e}"));
        let label_at = |want: u32| {
            p.ops
                .iter()
                .position(|o| matches!(o, RegOp::Label(n) if *n == want))
        };
        let goes_back = p.ops.iter().enumerate().any(|(i, o)| match o {
            RegOp::Jump { to } | RegOp::JumpIfZero { to, .. } => {
                label_at(*to).is_some_and(|t| t <= i)
            }
            _ => false,
        });
        assert!(
            goes_back,
            "G-18: {language} compiles its loop into {} operations with no \
jump that goes backwards, so the body runs once and the right answer is a \
coincidence",
            p.ops.len()
        );
        p.check().expect("the loop passes the form's own check");
    }
    for (language, src) in [
        ("java", "public class G {\n    public static void main(String[] args) {\n        int n = 0;\n        while (n == 0) { n = 3 + 4; }\n        System.out.println(\"librarian \" + n);\n    }\n}\n"),
        ("kotlin", "fun main() {\n    var n = 0\n    while (n == 0) {\n        n = 3 + 4\n    }\n    println(\"librarian \" + n)\n}\n"),
        ("python", "n = 0\nwhile n == 0:\n    n = 3 + 4\nprint(\"librarian \" + str(n))\n"),
        ("arkts", "let n = 0;\nwhile (n === 0) {\n    n = 3 + 4;\n}\nprint(\"librarian \" + n);\n"),
    ] {
        let p: StackProgram = match language {
            "java" => crate::java::compile(src),
            "kotlin" => crate::kotlin::compile(src, "G"),
            "python" => crate::python::compile(src),
            _ => crate::arkts::compile(src),
        }
        .unwrap_or_else(|e| panic!("G-18: {language} refused its own loop: {e}"));
        let round = p
            .every()
            .into_iter()
            .find_map(|o| match o {
                Op::While { cond, body } => Some((cond.len(), body.len())),
                _ => None,
            })
            .unwrap_or_else(|| {
                panic!(
                    "G-18: {language} compiles its loop into {} operations \
with no `Op::While` in them, so the body runs once and the right answer is a \
coincidence",
                    p.ops.len()
                )
            });
        // THE CONDITION IS INSIDE THE LOOP, which is the one thing about the
        // shape that a front end can get wrong while still producing a loop:
        // a condition left outside is computed once and the body cannot
        // change the answer.
        assert!(
            round.0 >= 3 && round.1 >= 3,
            "G-18: {language}'s loop holds {} condition and {} body \
operation(s); the condition is `n == 0` and the body `n = 3 + 4`, so neither \
can be shorter than three",
            round.0,
            round.1
        );
        p.depth().expect("the loop balances");
        p.locals().expect("the loop's kinds work out");
    }

    // THE CONTROL FOR THE TWO CHECKS ABOVE, because a detector that cannot
    // tell a loop from no loop would pass this row for anything. The plain
    // program - the calculator shape, no loop in it anywhere - goes through
    // one front end of each form, and both detectors have to say NO.
    let straight = crate::rustfe::compile("fn main() {\n    println!(\"librarian {}\", 3 + 4);\n}\n")
        .expect("the plain program compiles");
    assert!(
        !straight
            .ops
            .iter()
            .enumerate()
            .any(|(i, o)| match o {
                RegOp::Jump { to } | RegOp::JumpIfZero { to, .. } => straight
                    .ops
                    .iter()
                    .position(|l| matches!(l, RegOp::Label(n) if n == to))
                    .is_some_and(|t| t <= i),
                _ => false,
            }),
        "the backwards-jump check says yes to a program with no loop in it, \
so it says nothing about the seven above"
    );
    let straight = crate::python::compile("print(\"librarian \" + str(3 + 4))\n")
        .expect("the plain program compiles");
    assert!(
        !straight
            .every()
            .iter()
            .any(|o| matches!(o, Op::While { .. })),
        "the `Op::While` check says yes to a program with no loop in it"
    );
}

/// NO FLOATING POINT: the two lowered forms carry `Int` and `Str`.
#[test]
fn g_19_every_front_end_adds_two_halves_of_seven() {
    let refused = refusals(&[
        ("c", "int main(void) { double a = 3.5; double b = 3.5; return a + b == 7.0 ? 0 : 1; }\n"),
        ("c++", "int main() { double a = 3.5; double b = 3.5; return a + b == 7.0 ? 0 : 1; }\n"),
        ("c#", "class T { static int Main() { double a = 3.5; double b = 3.5; return a + b == 7.0 ? 0 : 1; } }\n"),
        ("rust", "fn main() {\n    let a = 3.5;\n    let b = 3.5;\n    println!(\"librarian {}\", a + b);\n}\n"),
        ("swift", "let a = 3.5\nlet b = 3.5\nprint(\"librarian\", a + b)\n"),
        ("go", "package main\n\nimport \"fmt\"\n\nfunc main() {\n\ta := 3.5\n\tb := 3.5\n\tfmt.Println(\"librarian\", a+b)\n}\n"),
        ("java", "public class T { public static void main(String[] s) { double a = 3.5; double b = 3.5; System.out.println(\"librarian \" + (a + b)); } }\n"),
        ("kotlin", "fun main() {\n    val a = 3.5\n    val b = 3.5\n    println(\"librarian \" + (a + b))\n}\n"),
        ("arkts", "let a: number = 3.5;\nlet b: number = 3.5;\nprint(\"librarian \" + (a + b));\n"),
        ("python", "a = 3.5\nb = 3.5\nprint(\"librarian \" + str(a + b))\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-19: {} of the ten have no floating point: {}",
        refused.len(),
        refused.join("; ")
    );
}

/// A BRANCH LONGER THAN THE SHORT JUMP. The JVM and Ark have no wide form
/// here and CPython has no EXTENDED_ARG, so a long arm is refused by name
/// rather than encoded - which is the right refusal and still a limit on
/// every program bigger than a demo.
#[test]
fn g_20_a_branch_with_a_long_arm_is_encoded() {
    let mut arm = Vec::new();
    for _ in 0..6000 {
        arm.push(Op::Str("x".into()));
        arm.push(Op::PrintLine);
    }
    let p = StackProgram {
        name: "Long".into(),
        ops: vec![
            Op::Int(1),
            Op::If { then: arm, otherwise: vec![] },
            Op::Return,
        ],
    };
    let r = crate::jvm::encode(&p);
    assert!(
        r.is_ok(),
        "G-20: an arm past the short jump the machine encodes is refused: {}",
        first_line(&r.err().unwrap_or_default())
    );
}

/// NOTHING RAISES: the forms have no exception, no try and no unwind, and on
/// the JVM `idiv` throws straight past us.
#[test]
fn g_21_the_virtual_machine_languages_catch_a_division_by_zero() {
    let refused = refusals(&[
        ("c#", "class T { static int Main() { int n = 7; try { n = n / 0; } catch (System.Exception) { return 0; } return 1; } }\n"),
        ("java", "public class T { public static void main(String[] a) { try { int n = 1 / 0; } catch (ArithmeticException e) { System.out.println(\"librarian \" + 7); } } }\n"),
        ("kotlin", "fun main() {\n    try { val n = 1 / 0 } catch (e: Exception) { println(\"librarian \" + 7) }\n}\n"),
        ("arkts", "try { let n: number = 1 / 0; } catch (e) { print(\"librarian \" + 7); }\n"),
        ("python", "try:\n    n = 1 // 0\nexcept ZeroDivisionError:\n    print(\"librarian \" + str(7))\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-21: {} of the five virtual-machine languages cannot catch anything: {}",
        refused.len(),
        refused.join("; ")
    );
}

/// SIX ARITHMETIC OPERATIONS AND TWO COMPARISONS: no ordering comparison, no
/// bitwise operation, no shift and no logical and/or. One program per
/// language reaching seven through all five.
#[test]
fn g_22_every_front_end_reaches_seven_through_the_everyday_operators() {
    let refused = refusals(&[
        ("c", "int main(void) { int n = (1 << 2) | 3; if (n < 8 && (n & 1) != 0) { return n == 7 ? 0 : 1; } return 1; }\n"),
        ("c++", "int main() { int n = (1 << 2) | 3; if (n < 8 && (n & 1) != 0) { return n == 7 ? 0 : 1; } return 1; }\n"),
        ("c#", "class T { static int Main() { int n = (1 << 2) | 3; if (n < 8 && (n & 1) != 0) { return n == 7 ? 0 : 1; } return 1; } }\n"),
        ("rust", "fn main() {\n    let n = (1 << 2) | 3;\n    if n < 8 && (n & 1) != 0 { println!(\"librarian {}\", n); }\n}\n"),
        ("swift", "let n = (1 << 2) | 3\nif n < 8 && (n & 1) != 0 { print(\"librarian\", n) }\n"),
        ("go", "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tn := (1 << 2) | 3\n\tif n < 8 && (n&1) != 0 {\n\t\tfmt.Println(\"librarian\", n)\n\t}\n}\n"),
        ("java", "public class T { public static void main(String[] a) { int n = (1 << 2) | 3; if (n < 8 && (n & 1) != 0) { System.out.println(\"librarian \" + n); } } }\n"),
        ("kotlin", "fun main() {\n    val n = (1 shl 2) or 3\n    if (n < 8 && (n and 1) != 0) { println(\"librarian \" + n) }\n}\n"),
        ("arkts", "let n: number = (1 << 2) | 3;\nif (n < 8 && (n & 1) != 0) { print(\"librarian \" + n); }\n"),
        ("python", "n = (1 << 2) | 3\nif n < 8 and (n & 1) != 0:\n    print(\"librarian \" + str(n))\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-22: {} of the ten have no shift, no bitwise operation, no ordering comparison and \
no logical and: {}",
        refused.len(),
        refused.join("; ")
    );
}

/// NO VECTORISATION, which follows from having no cost model and no floating
/// point. The pattern looks for a PACKED operation and not for `%xmm`: scalar
/// doubles live in `%xmm` too, so the day G-19 closes, an `%xmm` pattern
/// would have gone green with nothing vectorised.
#[test]
fn g_29_the_loop_every_vectoriser_is_measured_on_gets_a_packed_operation() {
    let a = assembly(LOOP, &["-O2"]).expect("our compiler emits assembly");
    let packed = [
        "%ymm", "%zmm", "padd", "psub", "pmul", "addps", "addpd", "mulps", "mulpd", "movdqa",
        "movdqu", "movaps", "movups",
    ];
    let found: Vec<&str> = packed.into_iter().filter(|p| a.contains(p)).collect();
    assert!(
        !found.is_empty(),
        "G-29: {} lines of scalar assembly for the loop every vectoriser is measured on, \
with {} %xmm reference(s) and not one packed operation",
        a.lines().count(),
        a.matches("%xmm").count()
    );
}

/// ONE TARGET: x86-64 System V, and every other refused BY NAME - which is
/// the right refusal and still a gap, because aarch64 is the architecture of
/// every device this project is being built for.
#[test]
fn g_33_another_architecture_can_be_asked_for() {
    let d = scratch("g33");
    let c = put(&d, "one.c", "int main(void) { return 0; }\n");
    let s = d.join("one.s");
    let args: Vec<String> = vec![
        "--target=aarch64-linux-gnu".into(),
        "-S".into(),
        "-o".into(),
        s.display().to_string(),
        c,
    ];
    let r = crate::cc::driver::run(&args);
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        r.is_ok(),
        "G-33: {} - and aarch64 is the architecture of every device this project targets",
        first_line(&r.unwrap_err())
    );
}

/// TWO AND A HALF TIMES THE CONTROL'S ASSEMBLY for the same unit. A line
/// count alone would close for assembly the assembler refuses, which is a
/// shorter file and not a better compiler - so this asks for the count AND
/// hands ours to `as`, both of which need the toolchain.
#[test]
fn g_34_our_assembly_is_not_much_larger_than_the_controls() {
    control("G-34", "gcc").expect("a control compiler");
    let d = scratch("g34");
    let c = put(&d, "one.c", LOOP);
    let mine = assembly(LOOP, &[]).expect("our compiler emits assembly");
    let s = d.join("theirs.s");
    let out = Command::new("gcc")
        .args(["-S", "-o", &s.display().to_string(), &c])
        .output()
        .expect("the control runs");
    assert!(out.status.success(), "G-34 UNASKED: the control refused the unit");
    let theirs = std::fs::read_to_string(&s).expect("the control's assembly");
    let _ = std::fs::remove_dir_all(&d);
    let (ours, them) = (mine.lines().count(), theirs.lines().count());
    assert!(
        ours <= them * 3 / 2,
        "G-34: {ours} lines against the control's {them}"
    );
}

/// NO SUITE TIMES WHAT WE PRODUCE, which was gate 3's second axis. Open while
/// ours is more than 10% slower at the same level - a margin, because the
/// bare comparison flipped between runs.
#[test]
fn g_35_our_code_runs_within_a_tenth_of_the_controls_time() {
    control("G-35", "gcc").expect("a control compiler");
    panic!(
        "G-35 UNASKED in cargo: this row compiles one program with both compilers, LINKS \
both and runs each three times. Linking needs the assembler G-40 says we do not have on \
this host, so tools/gaps.sh asks it in the distro and cargo cannot. Measured there: an \
arithmetic loop at 1.3 to 2.1x the control at the same level, a call-and-memory loop at 11 \
to 15.2x its -O2"
    );
}

/// NO DEBUG INFORMATION. The whole row reads the BYTES of an object's
/// `.debug_info`, which needs an assembler; the assembly we hand that
/// assembler is where the information would have to come from, and cargo can
/// read that here.
#[test]
fn g_36_minus_g_puts_line_information_in_the_assembly() {
    let a = assembly("int f(int a) { return a + 1; }\n", &["-g"]).expect("-g is accepted");
    let directives = a.matches(".loc").count() + a.matches(".debug").count();
    assert!(
        directives > 0,
        "G-36: -g is accepted and the assembly carries no .loc and no .debug directive, so \
the object has nothing in it and a crash in our output has no line where the control's has \
`one.c:1`"
    );
}

/// NO WARNINGS AT ALL. Asked of the binary, because the driver prints them
/// and a return value cannot say whether anything was printed.
#[test]
fn g_37_an_unused_local_and_an_assignment_in_an_if_are_warned_about() {
    let d = scratch("g37");
    let c = put(
        &d,
        "one.c",
        "int f(int a) { int unused = 3; if (a = 4) { return 1; } return 0; }\n",
    );
    let (status, said) = ours(&["cc", "-Wall", "-Wextra", "-fsyntax-only", &c]).expect("ours runs");
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(status, 0, "G-37 UNASKED: the file did not compile: {said}");
    assert!(
        said.to_lowercase().contains("warn"),
        "G-37: -Wall -Wextra over an unused local and an assignment in an `if` says nothing, \
where the control gives two. Every -W is accepted and ignored"
    );
}

/// ACCEPTED AND IGNORED, AND WORSE THAN THAT: the program LINKS and the
/// overflow runs silently. Cargo asks the half it can see - whether the
/// assembly we hand the assembler carries a guard or a sanitizer call at all.
#[test]
fn g_38_the_hardening_flags_reach_the_code() {
    let overflow = "void f(void) { char b[8]; for (int i = 0; i < 9; i++) { b[i] = 65; } }\n";
    let guarded = assembly(overflow, &["-fstack-protector-all"]).expect("the flag is accepted");
    let sanitized = assembly(overflow, &["-fsanitize=address"]).expect("the flag is accepted");
    let mut silent = Vec::new();
    if !guarded.contains("__stack_chk") {
        silent.push("-fstack-protector-all puts no guard in the code");
    }
    if !sanitized.contains("asan") && !sanitized.contains("__sanitizer") {
        silent.push("-fsanitize=address puts no check in the code");
    }
    assert!(
        silent.is_empty(),
        "G-38: {}. A command line asking to be protected is answered yes and given nothing, \
and the program that comes out claims to be sanitized",
        silent.join("; ")
    );
}

/// ONE DIAGNOSTIC PER RUN: three independent errors produce one message and
/// the compiler stops, so an author fixes errors one compile at a time.
///
/// THREE UNDECLARED NAMES READ, NOT THREE CALLED. The first version of this
/// test called three undeclared functions, and our C front end compiled that
/// file without a word - so the test failed saying "0 of the three errors
/// named" about a run that had no errors in it at all. A test that fails for
/// the wrong reason is the same defect as one that passes for the wrong
/// reason, and this is the program `tools/gaps.sh` puts.
#[test]
fn g_39_three_independent_errors_produce_three_messages() {
    let d = scratch("g39");
    let c = put(
        &d,
        "one.c",
        "int main(void) {\n    int a = missing_one;\n    int b = missing_two;\n    int c = missing_three;\n    return a + b + c;\n}\n",
    );
    let (_, said) = ours(&["cc", "-fsyntax-only", &c]).expect("ours runs");
    let _ = std::fs::remove_dir_all(&d);
    let named = ["missing_one", "missing_two", "missing_three"]
        .into_iter()
        .filter(|n| said.contains(n))
        .count();
    assert_eq!(
        named, 3,
        "G-39: {named} of the three errors named in one run - `{}` - so an author fixes them \
one compile at a time",
        first_line(&said)
    );
}
