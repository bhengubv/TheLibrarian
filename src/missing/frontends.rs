//! §1 and §2: the ten front ends, and the three that read somebody else's
//! code.
//!
//! Every test here is in process and needs no toolchain, so these twenty
//! questions can be put on any machine that can build this tree. A refusal
//! quoted by one of them is the front end's own words.

use super::*;

// --------------------------------------------------------------- the sigils
//
// ONE PROGRAM PER LANGUAGE WHOSE ONLY NOVELTY IS THE SIGIL on nearly every
// line of real code in that language. G-01 to G-07 are one language each
// because "seven front ends cannot read their own language" is seven
// different refusals, and a single row would go green the day six were fixed.

#[test]
fn g_01_the_rust_front_end_reads_an_attribute() {
    let e = front_end(
        "rust",
        "#[derive(Clone)]\nstruct X;\nfn main() {\n    println!(\"librarian {}\", 3 + 4);\n}\n",
    );
    assert!(
        e.is_ok(),
        "G-01: `#` is the attribute sigil and it is on line 1 of nearly every real .rs: {}",
        first_line(&e.unwrap_err())
    );
}

#[test]
fn g_02_the_swift_front_end_reads_an_attribute() {
    let e = front_end(
        "swift",
        "@inline(__always) func f() -> Int { return 3 + 4 }\nprint(\"librarian\", f())\n",
    );
    assert!(
        e.is_ok(),
        "G-02: `@` is Swift's attribute sigil: {}",
        first_line(&e.unwrap_err())
    );
}

#[test]
fn g_03_the_go_front_end_reads_a_short_variable_declaration() {
    let e = front_end(
        "go",
        "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tn := 3 + 4\n\tfmt.Println(\"librarian\", n)\n}\n",
    );
    assert!(
        e.is_ok(),
        "G-03: `:=` is on nearly every line of real Go: {}",
        first_line(&e.unwrap_err())
    );
}

#[test]
fn g_04_the_java_front_end_reads_an_annotation() {
    let e = front_end(
        "java",
        "public class T {\n    @SuppressWarnings(\"unused\")\n    public static void main(String[] a) {\n        System.out.println(\"librarian \" + (3 + 4));\n    }\n}\n",
    );
    assert!(
        e.is_ok(),
        "G-04: `@` is Java's annotation sigil: {}",
        first_line(&e.unwrap_err())
    );
}

#[test]
fn g_05_the_kotlin_front_end_reads_a_type_annotation() {
    let e = front_end(
        "kotlin",
        "fun main() {\n    val n: Int = 3 + 4\n    println(\"librarian \" + n)\n}\n",
    );
    assert!(
        e.is_ok(),
        "G-05: `:` is Kotlin's type annotation: {}",
        first_line(&e.unwrap_err())
    );
}

#[test]
fn g_06_the_python_front_end_reads_a_line_continuation() {
    let e = front_end("python", "n = 3 + \\\n    4\nprint(\"librarian \" + str(n))\n");
    assert!(
        e.is_ok(),
        "G-06: `\\` continues a line, and `\\u` in a string is the same lexer: {}",
        first_line(&e.unwrap_err())
    );
}

#[test]
fn g_07_the_arkts_front_end_reads_a_type_annotation() {
    let e = front_end(
        "arkts",
        "let n: number = 3 + 4;\nprint(\"librarian \" + n);\n",
    );
    assert!(
        e.is_ok(),
        "G-07: `:` is ArkTS's type annotation: {}",
        first_line(&e.unwrap_err())
    );
}

/// THE TEST SET IS A GAP TOO, and this is the one row whose subject is the
/// corpus rather than the compiler: five of the ten languages have no real
/// tree in it, so five of the seven rows above can only ever be asked about
/// code written here - which is the shape of every false green this project
/// has had.
#[test]
fn g_08_the_corpus_holds_a_real_tree_for_every_one_of_the_ten() {
    let root = corpus("G-08").expect("the corpus");
    let want = [
        ("c", "c"),
        ("c++", "cpp"),
        ("c#", "cs"),
        ("rust", "rs"),
        ("swift", "swift"),
        ("go", "go"),
        ("java", "java"),
        ("kotlin", "kt"),
        ("arkts", "ets"),
        ("python", "py"),
    ];
    let mut missing = Vec::new();
    for (language, ext) in want {
        if !has_a_file_with(&root, ext, 0) {
            missing.push(language);
        }
    }
    assert!(
        missing.is_empty(),
        "G-08: no real tree under {} for: {}",
        root.display(),
        missing.join(" ")
    );
}

/// Bounded, because the corpus is somebody else's whole source tree and a
/// walk of all of it is not what this question needs.
fn has_a_file_with(dir: &Path, ext: &str, depth: usize) -> bool {
    if depth > 3 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut dirs = Vec::new();
    for e in entries.filter_map(Result::ok) {
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
        } else if p.extension().is_some_and(|x| x == ext) {
            return true;
        }
    }
    dirs.iter().any(|d| has_a_file_with(d, ext, depth + 1))
}

/// All ten at once, which is what the row is about: each front end declares
/// only the punctuation its own calculator uses.
#[test]
fn g_09_every_front_end_reads_its_own_languages_everyday_sigil() {
    let refused = refusals(&[
        ("c", "#define SEVEN (3 + 4)\nint main(void) { return SEVEN == 7 ? 0 : 1; }\n"),
        ("c++", "[[maybe_unused]] static int f() { return 3 + 4; }\nint main() { return f() == 7 ? 0 : 1; }\n"),
        ("c#", "[System.Obsolete]\nclass T { static int Main() { return 3 + 4 == 7 ? 0 : 1; } }\n"),
        ("rust", "#[derive(Clone)]\nstruct X;\nfn main() { println!(\"librarian {}\", 3 + 4); }\n"),
        ("swift", "@inline(__always) func f() -> Int { return 3 + 4 }\nprint(\"librarian\", f())\n"),
        ("go", "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tn := 3 + 4\n\tfmt.Println(\"librarian\", n)\n}\n"),
        ("java", "public class T {\n    @SuppressWarnings(\"unused\")\n    public static void main(String[] a) { System.out.println(\"librarian \" + (3 + 4)); }\n}\n"),
        ("kotlin", "fun main() {\n    val n: Int = 3 + 4\n    println(\"librarian \" + n)\n}\n"),
        ("arkts", "let n: number = 3 + 4;\nprint(\"librarian \" + n);\n"),
        ("python", "n = 3 + \\\n    4\nprint(\"librarian \" + str(n))\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-09: {} of the ten refuse their own language's everyday punctuation: {}",
        refused.len(),
        refused.join("; ")
    );
}

/// A SECOND FUNCTION. Every front end here reads one `main` and nothing else:
/// no second function, no class, no struct, no import, no module.
#[test]
fn g_10_every_front_end_takes_a_second_function_called_from_main() {
    let refused = refusals(&[
        ("c", "static int f(void) { return 3 + 4; }\nint main(void) { return f() == 7 ? 0 : 1; }\n"),
        ("c++", "static int f() { return 3 + 4; }\nint main() { return f() == 7 ? 0 : 1; }\n"),
        ("c#", "class T {\n    static int F() { return 3 + 4; }\n    static int Main() { return F() == 7 ? 0 : 1; }\n}\n"),
        ("rust", "fn f() -> i32 {\n    3 + 4\n}\nfn main() {\n    println!(\"librarian {}\", f());\n}\n"),
        ("swift", "func f() -> Int { return 3 + 4 }\nprint(\"librarian\", f())\n"),
        ("go", "package main\n\nimport \"fmt\"\n\nfunc f() int { return 3 + 4 }\n\nfunc main() { fmt.Println(\"librarian\", f()) }\n"),
        ("java", "public class T {\n    static int f() { return 3 + 4; }\n    public static void main(String[] a) { System.out.println(\"librarian \" + f()); }\n}\n"),
        ("kotlin", "fun f(): Int { return 3 + 4 }\nfun main() { println(\"librarian \" + f()) }\n"),
        ("arkts", "function f(): number { return 3 + 4; }\nprint(\"librarian \" + f());\n"),
        ("python", "def f():\n    return 3 + 4\n\nprint(\"librarian \" + str(f()))\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-10: {} of the ten cannot call a function of their own: {}",
        refused.len(),
        refused.join("; ")
    );
}

/// TWO TYPES, `Int` AND `Str`. An array of two numbers is the narrowest
/// question about the type system there is.
#[test]
fn g_11_every_front_end_indexes_an_array_of_two_numbers() {
    let refused = refusals(&[
        ("c", "int main(void) { int a[2]; a[0] = 3; a[1] = 4; return a[0] + a[1] == 7 ? 0 : 1; }\n"),
        ("c++", "int main() { int a[2]; a[0] = 3; a[1] = 4; return a[0] + a[1] == 7 ? 0 : 1; }\n"),
        ("c#", "class T { static int Main() { int[] a = new int[2]; a[0] = 3; a[1] = 4; return a[0] + a[1] == 7 ? 0 : 1; } }\n"),
        ("rust", "fn main() {\n    let a = [3, 4];\n    println!(\"librarian {}\", a[0] + a[1]);\n}\n"),
        ("swift", "let a = [3, 4]\nprint(\"librarian\", a[0] + a[1])\n"),
        ("go", "package main\n\nimport \"fmt\"\n\nfunc main() {\n\ta := [2]int{3, 4}\n\tfmt.Println(\"librarian\", a[0]+a[1])\n}\n"),
        ("java", "public class T { public static void main(String[] s) { int[] a = {3, 4}; System.out.println(\"librarian \" + (a[0] + a[1])); } }\n"),
        ("kotlin", "fun main() {\n    val a = intArrayOf(3, 4)\n    println(\"librarian \" + (a[0] + a[1]))\n}\n"),
        ("arkts", "let a: number[] = [3, 4];\nprint(\"librarian \" + (a[0] + a[1]));\n"),
        ("python", "a = [3, 4]\nprint(\"librarian \" + str(a[0] + a[1]))\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-11: {} of the ten have no array: {}",
        refused.len(),
        refused.join("; ")
    );
}

/// THE ONE THE PAGE HAD BEEN WRONG ABOUT. docs/GAPS.md said these front ends
/// had "print, assign and branch" for as long as it existed, and assign was
/// never asked as a command until the audit of 2026-11-29.
///
/// THE TEN PROGRAMS ARE `tools/gaps.sh`'S OWN, character for character, and
/// that is a correction. The first version of this test wrote `n := 0` for Go
/// and `let n: number = 0` for ArkTS - a short variable declaration and a type
/// annotation, which are G-03 and G-07, neither of them this row. So the test
/// failed with another row's cause under this row's name, which is precisely
/// the defect the audit had just finished taking out of the shell suite. Each
/// program here uses the binding its own front end already has, so what is
/// being asked is the assignment and nothing else.
#[test]
fn g_61_every_front_end_takes_an_assignment_statement() {
    let refused = refusals(&[
        ("c", "int printf(const char *, ...);
int main(void) { int n = 0; n = 3 + 4; printf(\"librarian %d\\n\", n); return 0; }
"),
        ("c++", "extern \"C\" int printf(const char *, ...);
int main() { int n = 0; n = 3 + 4; printf(\"librarian %d\\n\", n); return 0; }
"),
        ("c#", "using System;
class G {
    static void Main() { int n = 0; n = 3 + 4; Console.WriteLine(\"librarian \" + n); }
}
"),
        ("rust", "fn main() {
    let mut n;
    n = 3 + 4;
    println!(\"librarian {}\", n);
}
"),
        ("swift", "var n = 0
n = 3 + 4
print(\"librarian\", n)
"),
        ("go", "package main

func main() {
	var n int
	n = 3 + 4
	print(\"librarian \", n)
}
"),
        ("java", "public class G {
    public static void main(String[] args) {
        int n = 0;
        n = 3 + 4;
        System.out.println(\"librarian \" + n);
    }
}
"),
        ("kotlin", "fun main() {
    var n = 0
    n = 3 + 4
    println(\"librarian \" + n)
}
"),
        ("arkts", "let n = 0;
n = 3 + 4;
print(\"librarian \" + n);
"),
        ("python", "n = 0
n = 3 + 4
print(\"librarian \" + str(n))
"),
    ]);
    assert!(
        refused.is_empty(),
        "G-61: {} of the ten have no assignment statement, which a loop needs as well: {}",
        refused.len(),
        refused.join("; ")
    );

    // AND IT HAS TO BE AN ASSIGNMENT RATHER THAN A SECOND BINDING, which is
    // the whole difference the row is about: a front end could satisfy
    // everything above by pointing the name at the expression's own register
    // and emitting nothing, and that program would be wrong the moment the
    // assignment were inside a branch. So the two forms are asked for the
    // operation itself - a write to storage that already exists.
    let go = crate::go::compile(
        "package main

func main() {
	var n int
	n = 3 + 4
	print(\"librarian \", n)
}
",
    )
    .expect("Go takes the assignment");
    assert!(
        go.ops.iter().any(|o| matches!(o, crate::lowering::RegOp::Move { .. })),
        "G-61: Go's assignment emitted no write to the variable's register, so the name was rebound to the expression's own: {:?}",
        go.ops
    );

    let java = crate::java::compile(
        "public class G {
    public static void main(String[] args) {
        int n = 0;
        n = 3 + 4;
        System.out.println(\"librarian \" + n);
    }
}
",
    )
    .expect("Java takes the assignment");
    let stores = java
        .ops
        .iter()
        .filter(|o| matches!(o, crate::lowering::Op::Store(name) if name == "n"))
        .count();
    assert_eq!(
        stores, 2,
        "G-61: the declaration and the assignment should both store to `n`, and the local's slot is decided by name so both write the same one: {:?}",
        java.ops
    );
}

// ------------------------------------------------- §2 the three real compilers

/// CLOSED on 2026-11-28 and still asked, because a closed row deleted the day
/// it goes green is a regression nobody will see. The whole question is 33 of
/// libuv's units against the control; cargo asks the narrower one - the unit
/// the rest of the register is measured on - and says so.
#[test]
fn g_12_our_c_compiler_compiles_a_real_unit_the_control_compiles() {
    control("G-12", "gcc").expect("a control compiler");
    let root = corpus("G-12").expect("the corpus");
    let unit = root.join("libuv/src/unix/fs.c");
    assert!(
        unit.is_file(),
        "G-12 UNASKED: {} is not here, and this row is about somebody else's code",
        unit.display()
    );
    let d = scratch("g12");
    let s = d.join("fs.s");
    let args: Vec<String> = vec![
        "-S".into(),
        "-o".into(),
        s.display().to_string(),
        format!("-I{}", root.join("libuv/include").display()),
        format!("-I{}", root.join("libuv/src").display()),
        unit.display().to_string(),
    ];
    let r = crate::cc::driver::run(&args);
    let _ = std::fs::remove_dir_all(&d);
    assert!(r.is_ok(), "G-12: {}", first_line(&r.unwrap_err()));
}

/// THE ONE PRODUCTION THAT KEEPS LIBSTDC++ OUT: an unnamed template
/// parameter, which `bits/memoryfwd.h` has on line 64. The other half of this
/// row - the five standard headers - needs the C++ include path off a real
/// gcc, so cargo asks the production itself.
#[test]
fn g_13_the_cxx_front_end_reads_an_unnamed_template_parameter() {
    let e = front_end(
        "c++",
        "template<typename> struct X { int v; };\nint main() { X<int> x; x.v = 7; return x.v == 7 ? 0 : 1; }\n",
    );
    assert!(
        e.is_ok(),
        "G-13: and until it does, every libstdc++ header stops inside bits/: {}",
        first_line(&e.unwrap_err())
    );
}

#[test]
fn g_14_the_cs_front_end_reads_an_event_declaration() {
    let e = front_end(
        "c#",
        "class T {\n    public delegate void H();\n    public event H E;\n    static int Main() { return 0; }\n}\n",
    );
    assert!(e.is_ok(), "G-14: {}", first_line(&e.unwrap_err()));
}

/// `emit` IS THE ENTRY POINT THE TEN-LANGUAGE GATE CALLS, and it passes no
/// include path, so through it every real C file dies on its first #include.
#[test]
fn g_15_emit_passes_an_include_path_so_a_real_include_resolves() {
    let d = scratch("g15");
    let out = d.join("program");
    let r = crate::emitter::emit_cmd(
        "c",
        &out,
        Some("#include <stdio.h>\nint main(void) { printf(\"librarian %d\\n\", 3 + 4); return 0; }\n"),
    );
    let _ = std::fs::remove_dir_all(&d);
    let e = match r {
        Ok(()) => return,
        Err(e) => e,
    };
    // On a host with no assembler the same call fails later and for another
    // reason, which is G-40's row and not this one.
    assert!(
        !e.contains("could not run"),
        "G-15 UNASKED here: emit reached the assembler before the include path could be \
judged, which is G-40 on this host: {}",
        first_line(&e)
    );
    panic!("G-15: {}", first_line(&e));
}

/// FOUR C CONSTRUCTS, each its own program, because "four are refused" goes
/// green when one is fixed.
#[test]
fn g_30_the_four_refused_c_constructs_compile() {
    let refused = refusals(&[
        ("c", "struct B { int a : 4; int b : 4; };\nint main(void) { struct B b; b.a = 3; b.b = 4; return b.a + b.b == 7 ? 0 : 1; }\n"),
        ("c", "int main(void) { int n = 7; return _Generic(n, int: 0, default: 1); }\n"),
        ("c", "_Alignas(16) static int n = 7;\nint main(void) { return n == 7 ? 0 : 1; }\n"),
        ("c", "int main(void) { _Complex double z = 3.5 + 3.5; return 0; }\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-30: {} of the four: {}",
        refused.len(),
        refused.join("; ")
    );
}

#[test]
fn g_31_the_four_refused_cxx_constructs_compile() {
    let refused = refusals(&[
        ("c++", "int main() { auto f = [] { return 3 + 4; }; return f() == 7 ? 0 : 1; }\n"),
        ("c++", "int main() { int *p = nullptr; return p == nullptr ? 0 : 1; }\n"),
        ("c++", "struct A { int a; };\nstruct B { int b; };\nstruct C : A, B { };\nint main() { C c; c.a = 3; c.b = 4; return c.a + c.b == 7 ? 0 : 1; }\n"),
        ("c++", "struct P { int a; int b; };\nint main() { P p { 3, 4 }; return p.a + p.b == 7 ? 0 : 1; }\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-31: {} of the four: {}",
        refused.len(),
        refused.join("; ")
    );
}

#[test]
fn g_32_the_five_refused_cs_constructs_compile() {
    let refused = refusals(&[
        ("c#", "interface I { int V(); }\nclass A : I { public int V() { return 7; } }\nclass T { static int Main() { I i = new A(); return i.V() == 7 ? 0 : 1; } }\n"),
        ("c#", "class Box<T> { public T V; }\nclass T2 { static int Main() { var b = new Box<int>(); b.V = 7; return b.V == 7 ? 0 : 1; } }\n"),
        ("c#", "class T { static int Main() { int[] a = { 3, 4 }; return a[0] + a[1] == 7 ? 0 : 1; } }\n"),
        ("c#", "using System.Linq;\nclass T { static int Main() { var a = new int[] { 3, 4 }; return a.Sum() == 7 ? 0 : 1; } }\n"),
        ("c#", "using System.Threading.Tasks;\nclass T { static async Task<int> F() { return 7; } static int Main() { return F().Result == 7 ? 0 : 1; } }\n"),
    ]);
    assert!(
        refused.is_empty(),
        "G-32: {} of the five: {}",
        refused.len(),
        refused.join("; ")
    );
}

/// A DEEP EXPRESSION MUST REFUSE THE FILE, NOT END THE PROCESS.
///
/// In process this question would take the test runner down with it and
/// report nothing, which is why it is asked of the binary. The control
/// compiles 1,600 of these; we compile 160 and die on 180 with
/// STATUS_STACK_OVERFLOW, no file and no line.
#[test]
fn g_58_a_deeply_nested_expression_is_refused_rather_than_fatal() {
    let bin = our_binary().expect("the binary");
    let d = scratch("g58");
    let deep = format!("int main(void) {{ return {}7{} ; }}\n", "(".repeat(400), ")".repeat(400));
    let src = put(&d, "deep.c", &deep);
    let out = Command::new(&bin)
        .args(["cc", "-fsyntax-only", &src])
        .output()
        .expect("the compiler runs");
    let _ = std::fs::remove_dir_all(&d);

    let status = out.status.code().unwrap_or(-1);
    let mut said = String::from_utf8_lossy(&out.stdout).into_owned();
    said.push_str(&String::from_utf8_lossy(&out.stderr));
    let said = said.trim().to_string();

    assert!(
        !said.contains("overflowed its stack") && status >= 0 && status < 128,
        "G-58: 400 nested parentheses ended the process - status {status}, saying \"{}\" - \
where a compiler owes the author a named cause. 160 compile and 180 do this, so it is the \
recursive descent and not one production",
        said.chars().take(64).collect::<String>()
    );
    assert!(
        !said.is_empty(),
        "G-58: the compiler said nothing at all about 400 nested parentheses, status {status}"
    );
}
