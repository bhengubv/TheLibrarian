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
//
// AND THE PROGRAMS ARE `tools/gaps.sh`'S OWN `sigil:` ROW, CHARACTER FOR
// CHARACTER. That is a correction made on 2026-12-03, and it is the THIRD time
// this defect has been taken out of tests written in this file: G-01 asked for
// `#[derive(Clone)]` over a `struct X;` - a declaration, which is G-10, and a
// derive, which WRITES an impl the file does not contain - and G-03 called
// `fmt.Println`, which is an import resolved out of a package and not the `:=`
// the row is about. Each would have failed under its own id with another row's
// cause, which is exactly what the audit of 2026-11-29 removed from the shell
// suite.
//
// WHAT THESE ROWS ACTUALLY ASK IS LARGER THAN THE SIGIL, and the register is
// where that is written: `probe_G_01` to `probe_G_07` take a MEDIAN-SIZED REAL
// FILE out of somebody else's tree and ask the front end to read it whole.
//
// SO EACH TEST ASKS BOTH, IN THAT ORDER, and that is the second correction of
// 2026-12-03. The sigil went in and six of these tests went green while their
// rows stayed open, because the test was asking less than the row - and a
// green test in this module means the gap is closed. `crate::missing` says a
// narrow question is allowed where cargo cannot reach as far as the shell
// suite, and here it can reach exactly as far: the corpus is a directory on
// this machine and reading a file needs no toolchain. There was no reason to
// ask less, and asking less read as finished work.
//
// The sigil half stays because it names the RUNG: a row that fails on the
// whole file after clearing its sigil is a different sentence from one that
// never got past line 1, and `tools/gaps.sh`'s own `blame` exists to make
// that distinction every run.

/// A median-sized real file of the language, the way `real_file` in
/// `tools/gaps.sh` picks one: documentation and test directories left out,
/// because a snippet in a tutorial is not what a compiler is for, and the
/// MEDIAN rather than the largest or the first, so the question is neither a
/// stub nor the hardest file in the tree.
fn median_real_file(root: &Path, ext: &str, apps: &[&str]) -> Option<PathBuf> {
    median_picked(root, ext, apps, None)
}

/// The median-sized real file of the language THAT IS A PROGRAM - one whose
/// text carries `needle`, the language's own entry point. G-65.
///
/// THE SAME LITERAL `probe_G_65` GREPS FOR, which is why both halves use a
/// plain substring rather than an expression: `grep -F` there and
/// `str::contains` here cannot drift apart, and two halves that pick
/// different files are two rows.
fn median_program_file(
    root: &Path,
    ext: &str,
    apps: &[&str],
    needle: &str,
) -> Option<PathBuf> {
    median_picked(root, ext, apps, Some(needle))
}

/// One walk, two pickers. `median_real_file` and `median_program_file` differ
/// only in whether a candidate has to contain something, and a second copy of
/// the walk would be a second answer to "which files are in the running".
fn median_picked(
    root: &Path,
    ext: &str,
    apps: &[&str],
    needle: Option<&str>,
) -> Option<PathBuf> {
    fn walk(
        dir: &Path,
        ext: &str,
        needle: Option<&str>,
        depth: usize,
        out: &mut Vec<(u64, PathBuf)>,
    ) {
        // TWELVE AND NOT SIX, so that this agrees with the shell suite - G-08.
        // `real_file` in `tools/gaps.sh` uses `find`, which has no bound at
        // all, and AOSP's Dialer puts its sources at
        // `java/com/android/dialer/calllog/ui/menu/...` - seven directories
        // down before the first file. A bound that stops above the code reads
        // as "no tree for java" here while the shell finds 1,168 files, and
        // two answers to one question is the thing this module exists to
        // prevent.
        if depth > 12 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.filter_map(Result::ok) {
            let p = e.path();
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            if p.is_dir() {
                // `testdata` FOR THE SAME REASON, added 2026-12-07 when
                // `median_program_file` first ran and picked
                // `cmd/link/internal/ld/testdata/deadcode/structof_funcof.go`
                // - a six-line fixture written to be fed to a linker test.
                if matches!(
                    name.as_str(),
                    ".git" | "test" | "tests" | "testing" | "testdata"
                ) || name.starts_with("doc")
                {
                    continue;
                }
                walk(&p, ext, needle, depth + 1, out);
            } else if p.extension().is_some_and(|x| x == ext) {
                // THE CONTENT IS READ ONLY WHERE SOMETHING IS LOOKED FOR,
                // because the unfiltered walk crosses 8,088 files in the Go
                // standard library alone and reading all of them to pick one
                // is a question nobody asks twice.
                if let Some(n) = needle {
                    match std::fs::read_to_string(&p) {
                        Ok(t) if t.contains(n) => {}
                        _ => continue,
                    }
                }
                if let Ok(m) = e.metadata() {
                    out.push((m.len(), p));
                }
            }
        }
    }
    let mut found = Vec::new();
    for app in apps {
        let d = if *app == "." { root.to_path_buf() } else { root.join(app) };
        if d.is_dir() {
            walk(&d, ext, needle, 0, &mut found);
        }
        if !found.is_empty() {
            break;
        }
    }
    // AND THE REAL TREES THAT ARE NOT IN THE CORPUS - G-08. The same three
    // roots `outside_roots` names in `tools/gaps.sh`, for the same reason and
    // in the same order: the corpus answers first, so a language it covers
    // never reaches these.
    if found.is_empty() {
        for d in outside_roots(ext) {
            if d.is_dir() {
                walk(&d, ext, needle, 0, &mut found);
            }
            if !found.is_empty() {
                break;
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort();
    Some(found[found.len() / 2].1.clone())
}

/// WHERE REAL CODE OF A LANGUAGE LIVES OUTSIDE THE CORPUS - G-08.
///
/// FIVE ROOTS, and four of them were already on this disk - read where they
/// lie, never written to and never copied into the corpus: the Go standard
/// library that ships with the Go toolchain, AOSP's Dialer for Java, the
/// ArkTS SDK's own `.d.ets`, and scriban in the NuGet cache for C#. THE
/// FIFTH WAS FETCHED on 2026-12-06 - kotlin-stdlib's sources - because the
/// machine had no human-written Kotlin on it at all, which is a fact about
/// this disk rather than a defect a probe could fix. The long form of why
/// each one is here, and why Circle OS's own 4,110 Java files are NOT, is in
/// `outside_roots` in `tools/gaps.sh`, which this must stay in step with.
fn outside_roots(ext: &str) -> Vec<PathBuf> {
    // FORWARD SLASHES ON WINDOWS TOO. Both `Path` and the Win32 calls under
    // it take them, and a path written with backslashes in a Rust string is a
    // row of escapes waiting to be got wrong - this function was written with
    // them once, and the escape for a tab ate the "t" of `toolchains`.
    let candidates: &[&str] = match ext {
        "go" => &["C:/Development/toolchains/go/src", "/mnt/c/Development/toolchains/go/src"],
        "java" => &[
            "C:/Development/repos/CircleOS_packages_apps_Dialer",
            "/mnt/c/Development/repos/CircleOS_packages_apps_Dialer",
        ],
        "ets" => &["C:/Development/toolchains/arkts", "/mnt/c/Development/toolchains/arkts"],
        // C# FROM THE NUGET CACHE - added 2026-12-06. Scriban 7.2.4 by
        // Alexandre Mutel, BSD-2-Clause: 170 files, 2,170-byte median, a
        // lexer and a parser and a runtime. Somebody else's C#, which is what
        // the row asks for - this project's own is in `circle-concierge` and
        // `CircleAI` and proves nothing about reading other people's code.
        "cs" => &[
            "C:/Users/user/.nuget/packages/scriban/7.2.4/src",
            "/mnt/c/Users/user/.nuget/packages/scriban/7.2.4/src",
        ],
        // KOTLIN - fetched 2026-12-06 and the only root here that was not
        // already on the disk. kotlin-stdlib 2.2.21's own sources, 374 `.kt`
        // files with a 2,902-byte median, JetBrains, Apache-2.0, at the
        // version this machine's Gradle cache already carries. The search
        // that came first is in `tools/gaps.sh`.
        "kt" => &[
            "C:/Development/toolchains/kotlin/stdlib-2.2.21-sources",
            "/mnt/c/Development/toolchains/kotlin/stdlib-2.2.21-sources",
        ],
        _ => &[],
    };
    candidates.iter().map(PathBuf::from).collect()
}

/// The row's own question: a real file of this language, read whole.
///
/// `crate::reading::read` AND NOT `front_end`, SINCE 2026-12-07. `front_end`
/// calls each language's `compile`, which requires a PROGRAM of the file - an
/// entry point with at least one statement in it - and six of the seven files
/// this function picks are library or declaration modules that declare no
/// entry point and never will. So this half asked the same unsatisfiable
/// question the shell probe did, and `crate::reading` carries the whole of
/// why that is the mirror of the defect the 2026-11-29 audit removed.
///
/// THE PROGRAM HALF IS NOT LOST, it is G-65, and the soundness half that
/// `front_end` adds goes with it: a register read before it was written is a
/// property of a program and this question is about a file's text.
fn reads_a_real_file(gap: &str, language: &str, ext: &str, apps: &[&str]) {
    let root = match corpus(gap) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    let Some(f) = median_real_file(&root, ext, apps) else {
        panic!(
            "{gap} UNASKED: there is no real {language} tree under {}, so this row can \
only be asked about code written here - which is G-08's own row and the shape of every \
false green this project has had",
            root.display()
        );
    };
    let src = match std::fs::read_to_string(&f) {
        Ok(s) => s,
        Err(e) => panic!("{gap} UNASKED: {} would not read: {e}", f.display()),
    };
    if let Err(e) = crate::reading::read(language, &src) {
        panic!(
            "{gap}: {} ({} bytes) - {}",
            f.file_name().unwrap_or_default().to_string_lossy(),
            src.len(),
            first_line(&e)
        );
    }
}

#[test]
fn g_01_the_rust_front_end_reads_an_attribute() {
    let e = front_end(
        "rust",
        "#[allow(unused)]\nfn main() {\n    println!(\"librarian {}\", 3 + 4);\n}\n",
    );
    assert!(
        e.is_ok(),
        "G-01: `#` is the attribute sigil and it is on line 1 of nearly every real .rs: {}",
        first_line(&e.unwrap_err())
    );
    reads_a_real_file("G-01", "rust", "rs", &["craft-libs", "craft-launcher"]);
}

/// THE ONE SIGIL WITH NOTHING TO ATTACH TO. Swift's `@` goes on a
/// DECLARATION - `@discardableResult` on a func, `@main` on a type - and this
/// subset's Swift program is top-level statements with no declaration in it.
/// So unlike the other six this row cannot be asked without G-10, and the
/// program below is the shell suite's own rather than something smaller that
/// would pretend otherwise.
#[test]
fn g_02_the_swift_front_end_reads_an_attribute() {
    let e = front_end(
        "swift",
        "@discardableResult\nfunc seven() -> Int {\n    return 3 + 4\n}\nprint(\"librarian\", seven())\n",
    );
    assert!(
        e.is_ok(),
        "G-02: `@` is Swift's attribute sigil, and it sits on a declaration - so this row \
is on top of G-10: {}",
        first_line(&e.unwrap_err())
    );
    reads_a_real_file("G-02", "swift", "swift", &["xtool"]);
}

#[test]
fn g_03_the_go_front_end_reads_a_short_variable_declaration() {
    let e = front_end(
        "go",
        "package main\n\nfunc main() {\n\tn := 3 + 4\n\tprint(\"librarian \", n)\n}\n",
    );
    assert!(
        e.is_ok(),
        "G-03: `:=` is on nearly every line of real Go: {}",
        first_line(&e.unwrap_err())
    );
    reads_a_real_file("G-03", "go", "go", &["."]);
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
    reads_a_real_file("G-04", "java", "java", &["."]);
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
    reads_a_real_file("G-05", "kotlin", "kt", &["."]);
}

#[test]
fn g_06_the_python_front_end_reads_a_line_continuation() {
    let e = front_end("python", "n = 3 + \\\n    4\nprint(\"librarian \" + str(n))\n");
    assert!(
        e.is_ok(),
        "G-06: `\\` continues a line, and `\\u` in a string is the same lexer: {}",
        first_line(&e.unwrap_err())
    );
    reads_a_real_file("G-06", "python", "py", &["AnyPS5", "re2"]);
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
    reads_a_real_file("G-07", "arkts", "ets", &["."]);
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
        // The corpus, and then the three roots outside it that this machine
        // already carries - G-08. `median_real_file` is the same walk the
        // rows above take, so this row cannot say a tree is there that they
        // cannot find, or the other way round.
        if !has_a_file_with(&root, ext, 0)
            && median_real_file(&root, ext, &["."]).is_none()
        {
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

/// THE ARTIFACT, OVER SOMEBODY ELSE'S WHOLE PROGRAM - split out of the seven
/// rows above on 2026-12-07.
///
/// Those seven required `emit` to produce a runnable artifact from a
/// median-sized real file, and six of the seven files they pick are library or
/// declaration modules with no entry point in them: a criterion a CORRECT
/// answer cannot satisfy. They ask `read` now. **This row is where the
/// artifact question went, and it did not go away.**
///
/// ONE ROW AND NOT SEVEN, which is the opposite of the choice G-01 to G-07
/// made and is deliberate: those are seven different parsers, this is one
/// question about the end of the chain. It names every language that failed
/// and which half failed, so it cannot go green on six of seven.
///
/// WHAT THIS HALF ASKS IS NARROWER THAN THE SHELL'S, and the difference is
/// named rather than left for a reader to find: `probe_G_65` writes the
/// artifact to disk and requires it to be there, which for Rust, Swift and Go
/// needs an assembler. In process this asks `front_end` - the file lowered to
/// a PROGRAM and that program sound - which is the whole of the question up
/// to the bytes. `crate::missing` says why a narrower question is allowed
/// where cargo cannot reach as far, and this is one of those places.
#[test]
fn g_65_a_real_program_out_of_the_corpus_is_lowered_whole() {
    let root = corpus("G-65").expect("the corpus");
    // THE LANGUAGE'S OWN ENTRY POINT, written out per language rather than
    // guessed at. Python runs a module the moment it is imported, so what
    // marks a Python file written to be RUN is `if __name__`.
    let want: &[(&str, &str, &[&str], &str)] = &[
        ("rust", "rs", &["craft-libs", "craft-launcher"], "fn main("),
        ("swift", "swift", &["xtool"], "@main"),
        ("go", "go", &["."], "func main("),
        ("java", "java", &["."], "static void main("),
        ("kotlin", "kt", &["."], "fun main("),
        ("python", "py", &["AnyPS5", "re2"], "if __name__"),
        ("arkts", "ets", &["."], "@Entry"),
    ];
    let mut open: Vec<String> = Vec::new();
    for (language, ext, apps, needle) in want {
        let Some(f) = median_program_file(&root, ext, apps, needle) else {
            // HALF OF THIS ROW AND NOT AN EXCUSE FOR IT. A test set with no
            // runnable program of a language in it cannot answer this however
            // good the compiler gets, which is G-08's lesson one level up.
            open.push(format!(
                "{language}: the corpus holds no .{ext} carrying `{needle}`"
            ));
            continue;
        };
        let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
        let src = match std::fs::read_to_string(&f) {
            Ok(s) => s,
            Err(e) => {
                open.push(format!("{language}: {name} would not read: {e}"));
                continue;
            }
        };
        if let Err(e) = front_end(language, &src) {
            open.push(format!("{language}: {name}: {}", first_line(&e)));
        }
    }
    assert!(
        open.is_empty(),
        "G-65: {} of 7 languages do not lower a real program out of {}: {}",
        open.len(),
        root.display(),
        open.join("; ")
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
        ("rust", "#[allow(unused)]\nfn main() {\n    println!(\"librarian {}\", 3 + 4);\n}\n"),
        ("swift", "@discardableResult\nfunc seven() -> Int {\n    return 3 + 4\n}\nprint(\"librarian\", seven())\n"),
        ("go", "package main\n\nfunc main() {\n\tn := 3 + 4\n\tprint(\"librarian \", n)\n}\n"),
        ("java", "@SuppressWarnings(\"unused\")\npublic class G {\n    public static void main(String[] args) {\n        System.out.println(\"librarian \" + (3 + 4));\n    }\n}\n"),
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
    // BOTH FORMS, because they are two different things in the parser and this
    // test had only the first: the field form is a delegate FIELD, and the
    // accessor form is a PAIR OF METHODS named `add_E` and `remove_E`, which
    // are the names the runtime looks for.
    let field = front_end(
        "c#",
        "class T {\n    public delegate void H();\n    public event H E;\n    static int Main() { return 0; }\n}\n",
    );
    assert!(field.is_ok(), "G-14, the field form: {}", first_line(&field.unwrap_err()));
    let accessors = front_end(
        "c#",
        "class T {\n    public delegate void H();\n    H inner;\n    public event H E { add { inner = value; } remove { inner = null; } }\n    public event H A, B;\n    static int Main() { return 0; }\n}\n",
    );
    assert!(
        accessors.is_ok(),
        "G-14, the accessor form: {}",
        first_line(&accessors.unwrap_err())
    );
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
    // On a host whose linker is across the WSL boundary the same call fails
    // later and for another reason, which is not this row. The assembler is
    // ours as of 2026-12-05, so what is left to spawn here is `cc`.
    assert!(
        !e.contains("could not run"),
        "G-15 UNASKED here: emit reached the LINKER before the include path could be \
judged, and an ELF link from this host cannot open the platform's startup files: {}",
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

/// G-63 AND G-64: THE ELEVENTH LANGUAGE, WHICH IS WHERE WORK ON A DEVICE IS
/// WRITTEN.
///
/// Both rows were added on 2026-12-07 because of a failure in somebody else's
/// tree: a bug in ggml made its GPU path about twenty-five times slower, and
/// no command in this project would have printed a different number for it.
/// The register had no row about an accelerator at all - not an open row, a
/// question that was never asked, which the page calls the worse of the two.
///
/// WHAT THIS ONE ASKS, AND WHY IT IS NOT ABOUT A PARSE ERROR. `.cu` is C
/// syntax with qualifiers and a launch on top, and `build-c` routes by
/// EXTENSION: its own rule is that `.cpp`, `.cc`, `.cxx`, `.c++`, `.cp` and
/// `.ii` are C++ and everything else is C. So a `.cu` goes to the C front end,
/// and a refusal that says `expected ;, found void` tells a reader nothing
/// about why. The silent half is worse and is the second assertion: a host
/// pass defines the qualifiers away, which is what a real build does, and then
/// the file is valid C with nothing left to refuse.
#[test]
fn g_63_an_accelerator_dialect_is_refused_by_name() {
    let d = scratch("g63");
    let kernel = put(
        &d,
        "k.cu",
        "__global__ void add(const float *a, float *c, int n) {\n  \
int i = blockIdx.x * blockDim.x + threadIdx.x;\n  if (i < n) c[i] = a[i] + 1.0f;\n}\n\
int main(void) { float *a = 0, *c = 0; add<<<16, 256>>>(a, c, 4096); return 0; }\n",
    );
    let said = crate::cc::driver::run(&["-fsyntax-only".to_string(), kernel])
        .err()
        .unwrap_or_default();
    // THE SCRATCH PATH IS TAKEN OUT OF THE MESSAGE BEFORE IT IS SEARCHED, and
    // this test passed its first assertion for that exact reason before the
    // line existed: the directory was called `dialect`, the refusal quotes the
    // file's whole path, and `dialect` was one of the words being looked for.
    // A test that matches its own scaffolding is the defect `crate::gaps`
    // records having made three times, and it made it a fourth time here.
    let said = said.replace(&d.display().to_string(), "<dir>");
    let names_it = ["cuda", "opencl", "metal", "sycl", "accelerator"]
        .iter()
        .any(|w| said.to_lowercase().contains(w));

    // AND THE ONE THAT IS NOT REFUSED AT ALL.
    let quiet = put(
        &d,
        "quiet.cu",
        "#define __global__\n__global__ void scale(float *c, int n) { \
for (int i = 0; i < n; i++) c[i] = c[i] * 2.0f; }\n\
int main(void) { float v[4] = {1, 2, 3, 4}; scale(v, 4); return (int)v[3]; }\n",
    );
    let compiled = crate::cc::driver::run(&["-fsyntax-only".to_string(), quiet]).is_ok();
    let _ = std::fs::remove_dir_all(&d);

    assert!(
        names_it,
        "G-63: a .cu with a kernel and a launch is refused without naming the dialect - `{}`",
        first_line(&said)
    );
    assert!(
        !compiled,
        "G-63: a .cu whose qualifiers are defined away is accepted as C, so a CUDA file in a \
tree is compiled to a host object with nothing said about the extension"
    );
}
/// G-64: A REAL ACCELERATOR FILE OUT OF SOMEBODY ELSE'S TREE.
///
/// THE ROW SAID THE CORPUS HELD NONE, AND THAT WAS MY SEARCH AND NOT THE
/// CORPUS. `has_a_file_with` above stops at depth 3 on purpose - the corpus is
/// somebody else's whole source tree and G-08 does not need a deep walk - and
/// the shaders are at depth 7:
/// AnyPS5/core/libs/prx/libSceAgcDriver/Graphics/shaders. The shell probe
/// searched to 8 and found all eight the first time it ran, which is the only
/// reason the register says anything true about them. So the search here has
/// its own depth, and the question is the one that was asked for: is a REAL
/// accelerator file read.
///
/// WHAT COUNTS AS AN ANSWER. Read - a clean compile with assembly on disk - or
/// refused by what the file IS. `unknown directive #version` is neither: it is
/// the C preprocessor calling a GLSL compute shader bad C, which is the
/// criterion-a-wrong-answer-satisfies shape this module exists to refuse. The
/// message names every file that got neither, because `an accelerator file is
/// not read` with no name is a row that goes green when one of eight is fixed.
#[test]
fn g_64_a_corpus_accelerator_source_is_read_or_refused_by_name() {
    let root = corpus("G-64").expect("the corpus");
    let mut found = Vec::new();
    accelerator_sources(&root, 0, &mut found);
    assert!(
        !found.is_empty(),
        "G-64 UNASKED: no .cu, .cuh, .cl, .metal, .comp or .hip under {}, so there is no real tree to put the question to and a front end measured only on source written here is the false green G-08 is a row about",
        root.display()
    );
    let d = scratch("g64");
    let out = d.join("one.s");
    let mut blind = Vec::new();
    for src in &found {
        let _ = std::fs::remove_file(&out);
        let said = crate::cc::driver::run(&[
            "-S".to_string(),
            "--no-memory-report".to_string(),
            src.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
        ]);
        let read = said.is_ok() && std::fs::metadata(&out).map(|m| m.len() > 0).unwrap_or(false);
        if read {
            continue;
        }
        let why = said.err().unwrap_or_default();
        let e = why.to_lowercase();
        let names_it = ["glsl", "spir-v", "spirv", "compute shader", "cuda", "opencl", "metal", "hip"]
            .iter()
            .any(|w| e.contains(w));
        if !names_it {
            let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            blind.push(format!("{name}: {}", first_line(&why)));
        }
    }
    let total = found.len();
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        blind.is_empty(),
        "G-64: {} of {total} accelerator sources in the corpus are neither read nor refused by what they are - {}. `.comp` is not in build-c's C++ list, so it is routed to the C front end by the rule that everything else is C, exactly as a `.cu` is, and the C preprocessor then complains about the first line of a language it was never given",
        blind.len(),
        blind.join("; ")
    );
}

/// DEEPER THAN `has_a_file_with`, AND THAT DEPTH IS THE WHOLE POINT - see
/// G-64. Bounded all the same, because this is somebody else's source tree.
fn accelerator_sources(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs = Vec::new();
    for e in entries.filter_map(Result::ok) {
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
        } else if p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| matches!(x, "cu" | "cuh" | "cl" | "metal" | "comp" | "hip"))
        {
            out.push(p);
        }
    }
    for d in dirs {
        accelerator_sources(&d, depth + 1, out);
    }
}

/// G-66: HOW MUCH OF EACH LANGUAGE'S OWN GRAMMAR DO THE TEN READ?
///
/// THE QUESTION THAT HAD NO ASKER. `read` and `emit` ask about a FILE, so
/// until 2026-12-08 the only way to learn what a front end accepts was to run
/// it over something and see where it stopped - measuring the instrument by
/// the weather. [`crate::grammars`] is the other half: every production of
/// all ten, generated by `tools/grammars.py` from the published document, so
/// the denominator belongs to the standard and not to us.
///
/// THE FIRST ATTEMPT GOT THAT WRONG AND IS WORTH RECORDING. Written the same
/// morning, [`crate::dictionary`] counted its own 124 hand-picked entries and
/// reported `rust 2 of 12`, which reads as a sixth of Rust; two of its
/// samples were also wrong about the LANGUAGE rather than about this
/// compiler. The numerator was measured and the denominator was invented.
///
/// WHAT THIS ASKS: every production of every grammar has a sample that reads.
/// A production nobody has asked about counts as UNREAD, because there is no
/// third colour here. So the number is a floor - tight for the seven small
/// front ends, which stop early enough that few samples reach anything, and
/// loose for C, C++ and C#, whose own suites ask far more of them than twelve
/// samples do.
///
/// WHAT IT DOES NOT ASK is whether a production a sample reaches is
/// IMPLEMENTED. Reading is lexing, parsing and lowering; `front_end` above
/// asks the soundness half, and running the program is `tools/gaps.sh`'s.
#[test]
fn g_66_the_ten_front_ends_read_their_own_published_grammars() {
    let (read, total) = crate::dictionary::verify()
        .expect("every stored mark agrees with the front end");
    let mut per: Vec<String> = Vec::new();
    for d in crate::dictionary::DICTIONARIES {
        let (ok, all) = d.covered();
        if ok < all {
            per.push(format!("{} {ok}/{all}", d.language));
        }
    }
    assert!(
        per.is_empty(),
        "G-66: {read} of {total} productions of the ten published grammars are \
read, {} of them with no sample at all - {}",
        total - read,
        per.join(", ")
    );
}
