//! §4 and §5: the six wrong answers, and the gap between a compiler and a
//! better compiler.
//!
//! THE SIX ROWS THAT ARE NOT REFUSALS are the reason this module exists at
//! all. Everything else in the register is something the compiler will not do;
//! these are things it DOES, wrongly, without a word - and every one of them
//! was found by running the program past the real toolchain and comparing the
//! two answers, never by reading the module. That comparison is what
//! [`differential`] is, and on a host with no control compiler it is the
//! question this suite cannot put.

use super::*;

/// A tool this question needs, or the reason it cannot be put.
fn tool(gap: &str, name: &str, why: &str) -> Result<(), String> {
    match Command::new(name).arg("--version").output() {
        Ok(o) if o.status.success() => Ok(()),
        _ => Err(format!("{gap} UNASKED on this host: {why}, and there is no `{name}` here")),
    }
}

/// OUR ANSWER AND THE CONTROL'S, FROM THE SAME SOURCE.
///
/// Both compilers build the program, both programs run, and the two outputs
/// come back. Our side assembles in process - `crate::asm`, ours since
/// 2026-12-05 - and then LINKS through `cc::driver`, which spawns the
/// platform's own linker because an ELF link needs its startup files. On
/// Windows those are across the WSL boundary, so this returns the UNASKED
/// message rather than a comparison, and the error says so.
fn differential(gap: &str, tool_name: &str, ext: &str, src: &str) -> Result<(String, String), String> {
    control(gap, tool_name)?;
    let d = scratch("diff");
    let s = put(&d, &format!("one.{ext}"), src);
    let mine = d.join("mine");
    let theirs = d.join("theirs");

    let args: Vec<String> = vec!["-o".into(), mine.display().to_string(), s.clone()];
    let built = if ext == "c" {
        crate::cc::driver::run(&args)
    } else {
        crate::cxx::driver::run(&args)
    };
    if let Err(e) = built {
        let _ = std::fs::remove_dir_all(&d);
        if e.contains("could not run") {
            return Err(format!(
                "{gap} UNASKED here: our side cannot be LINKED on this host - {} - the \
platform's startup files are across the WSL boundary. tools/gaps.sh asks this beside \
the toolchain",
                first_line(&e)
            ));
        }
        return Err(format!("{gap}: our compiler refused the program: {}", first_line(&e)));
    }

    let ran = Command::new(&mine).output();
    let control_built = Command::new(tool_name)
        .args(["-o", &theirs.display().to_string(), &s])
        .output();
    let control_ran = control_built
        .ok()
        .filter(|o| o.status.success())
        .and_then(|_| Command::new(&theirs).output().ok());

    let _ = std::fs::remove_dir_all(&d);
    let ours_said = match ran {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(e) => return Err(format!("{gap}: our program would not run: {e}")),
    };
    let theirs_said = match control_ran {
        Some(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        None => return Err(format!("{gap} UNASKED: the control could not build or run it")),
    };
    Ok((ours_said, theirs_said))
}

// ------------------------------------------------- §4 accepted and wrong

#[test]
fn g_49_a_cxx_default_member_initialiser_is_honoured() {
    let (ours, theirs) = differential(
        "G-49",
        "g++",
        "cpp",
        "#include <cstdio>\nstruct B { int a = 7; };\nint main() { B b; printf(\"%d\\n\", b.a); return 0; }\n",
    )
    .expect("the comparison");
    assert_eq!(
        ours, theirs,
        "G-49: ACCEPTED AND WRONG - ours printed \"{ours}\" where the control printed \
\"{theirs}\". The initialiser is ignored and the program prints whatever was in the stack slot"
    );
}

#[test]
fn g_50_cxx_destructors_run_in_reverse_order() {
    let (ours, theirs) = differential(
        "G-50",
        "g++",
        "cpp",
        "#include <cstdio>\nstruct D { int n; ~D() { printf(\"~%d \", n); } };\nint main() { D a{1}; D b{2}; return 0; }\n",
    )
    .expect("the comparison");
    assert_eq!(
        ours, theirs,
        "G-50: ACCEPTED AND WRONG - ours printed \"{ours}\" where the control printed \
\"{theirs}\", which is the order the language guarantees"
    );
}

#[test]
fn g_51_a_cxx_reference_member_is_bound() {
    let (ours, theirs) = differential(
        "G-51",
        "g++",
        "cpp",
        "#include <cstdio>\nstruct S { int &r; S(int &x) : r(x) {} };\nint main() { int v = 7; S s(v); printf(\"%d\\n\", s.r); return 0; }\n",
    )
    .expect("the comparison");
    assert_eq!(
        ours, theirs,
        "G-51: ACCEPTED AND WRONG - ours printed \"{ours}\" where the control printed \
\"{theirs}\": the reference member is never bound and `s.r` reads uninitialised memory"
    );
}

#[test]
fn g_52_a_cxx_global_objects_constructor_runs() {
    let (ours, theirs) = differential(
        "G-52",
        "g++",
        "cpp",
        "#include <cstdio>\nstruct S { int n; S() { n = 7; } };\nS g;\nint main() { printf(\"%d\\n\", g.n); return 0; }\n",
    )
    .expect("the comparison");
    assert_eq!(
        ours, theirs,
        "G-52: ACCEPTED AND WRONG - ours printed \"{ours}\" where the control printed \
\"{theirs}\": nothing in .init_array is being called"
    );
}

/// TWO PROGRAMS THE COMPILER SAID YES TO AND THE RUNTIME COULD NOT RUN. The
/// C# path writes CIL and needs no assembler, so this one can be put on any
/// host with a .NET runtime - this one included.
///
/// AND THE ASSEMBLY NEEDS A `runtimeconfig.json` BESIDE IT naming the
/// framework to load. That file is the host's and not the compiler's, which
/// `tools/gaps.sh` writes and the first version of this test did not: both
/// programs came back `the library 'hostpolicy.dll' required to...`, which is
/// a missing file of mine and not a defect of ours. A test that fails for the
/// wrong reason tells you nothing, and would have had this row's name on it.
#[test]
fn g_53_the_two_cs_programs_the_runtime_refused_run() {
    tool("G-53", "dotnet", "the question is whether the real runtime can run what we emitted")
        .expect("a runtime");
    let programs = [
        ("a List<int> initialiser", "using System;\nusing System.Collections.Generic;\nclass G { static void Main() { var l = new List<int> { 3, 4 }; Console.WriteLine(\"librarian \" + (l[0] + l[1])); } }\n"),
        ("a struct value", "using System;\nstruct P { public int A; public int B; }\nclass G { static void Main() { P p; p.A = 3; p.B = 4; Console.WriteLine(\"librarian \" + (p.A + p.B)); } }\n"),
    ];
    let mut broken = Vec::new();
    for (what, src) in programs {
        let d = scratch("g53");
        let out = d.join("g.dll");
        match crate::emitter::emit_cmd("c#", &out, Some(src)) {
            Err(e) => broken.push(format!("{what}: our compiler refused it: {}", first_line(&e))),
            Ok(()) => {
                let framework = installed_framework();
                std::fs::write(
                    d.join("g.runtimeconfig.json"),
                    format!(
                        "{{\n  \"runtimeOptions\": {{\n    \"framework\": {{ \"name\": \
\"Microsoft.NETCore.App\", \"version\": \"{framework}\" }},\n    \"rollForward\": \
\"latestMinor\"\n  }}\n}}\n"
                    ),
                )
                .expect("the host's own file");
                match Command::new("dotnet").arg(&out).output() {
                    Ok(o) if o.status.success() => {
                        let said = String::from_utf8_lossy(&o.stdout).trim().to_string();
                        if said != "librarian 7" {
                            broken.push(format!("{what}: it printed \"{said}\""));
                        }
                    }
                    Ok(o) => broken.push(format!(
                        "{what}: the runtime refused it - {}",
                        first_line(&String::from_utf8_lossy(&o.stderr))
                    )),
                    Err(e) => broken.push(format!("{what}: it would not run: {e}")),
                }
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
    assert!(
        broken.is_empty(),
        "G-53: ACCEPTED AND WRONG - {}. Two programs the compiler said yes to and the \
runtime could not run",
        broken.join("; ")
    );
}

/// The newest Microsoft.NETCore.App on this machine, which is what the
/// assembly has to ask for.
fn installed_framework() -> String {
    let out = Command::new("dotnet").arg("--list-runtimes").output();
    let text = out
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    text.lines()
        .filter(|l| l.starts_with("Microsoft.NETCore.App"))
        .filter_map(|l| l.split_whitespace().nth(1))
        .next_back()
        .unwrap_or("10.0.0")
        .to_string()
}

/// THE DEFECT NOBODY HAD SEEN, found in the first twenty C programs ever run
/// past the control. `(3, 7)` is right, `(i, 5)` is right and a comma in a
/// `for` header is right, so it is the READ and not the operator.
#[test]
fn g_56_the_c_comma_operator_yields_a_variable_read() {
    let (ours, theirs) = differential(
        "G-56",
        "gcc",
        "c",
        "#include <stdio.h>\nint main(void) { int i = 7; int j = (5, i); printf(\"%d\\n\", j); return 0; }\n",
    )
    .expect("the comparison");
    assert_eq!(
        ours, theirs,
        "G-56: ACCEPTED AND WRONG - ours printed \"{ours}\" where the control printed \
\"{theirs}\". The comma operator does not yield its right operand when that operand is a \
variable read"
    );
}

// ------------------------------------------------- §4 correctness, the keys

/// THE OWN-PARSE KEY COVERS THE SURFACE A UNIT USES AND NOT THE UNIT'S OWN
/// CODE, so a `static inline` body in a header carries into every includer
/// without moving any key - 020's byte gate caught 53 units served stale.
#[test]
fn g_23_a_changed_static_inline_body_moves_the_key() {
    tool(
        "G-23",
        "as",
        "the question is one unit built TWICE, with only a static inline body changed between \
the builds, and a build produces an object",
    )
    .expect("an assembler");
    let d = scratch("g23");
    let header = d.join("h.h");
    let unit = put(
        &d,
        "u.c",
        "#include \"h.h\"\nint main(void) { return seven() == 7 ? 0 : 1; }\n",
    );
    let key = |body: &str| -> Result<String, String> {
        std::fs::write(&header, format!("static inline int seven(void) {{ {body} }}\n"))
            .map_err(|e| e.to_string())?;
        let (status, said) = ours(&["own-parse", &format!("-I{}", d.display()), &unit])?;
        if status != 0 {
            return Err(format!("own-parse exited {status}: {}", first_line(&said)));
        }
        Ok(said)
    };
    let first = key("return 3 + 4;").expect("the first key");
    let second = key("int a = 3; int b = 4; return a + b;").expect("the second key");
    let _ = std::fs::remove_dir_all(&d);
    assert_ne!(
        first.trim(),
        second.trim(),
        "G-23: the body of a static inline function changed and the key did not move, so \
every includer is served stale"
    );
}

// ------------------------------------------------- §5 the principles

/// PRINCIPLE 9: THE CHEAP ROUTE IS NOT THE WIRED ONE. `build-c` still derives
/// with `ast-json` by default, a route needing a clang this host has not got.
#[test]
fn g_24_the_cheap_derivation_route_is_the_one_wired_by_default() {
    tool(
        "G-24",
        "as",
        "the question is the bookkeeping one real build leaves behind, against the compile it \
followed",
    )
    .expect("an assembler");
    let root = corpus("G-24").expect("the corpus");
    let unit = root.join("libuv/src/unix/fs.c");
    assert!(unit.is_file(), "G-24 UNASKED: {} is not here", unit.display());
    let (status, said) = ours(&["build-c", "--dry-run", &unit.display().to_string()])
        .expect("ours runs");
    assert_eq!(
        status, 0,
        "G-24: the default route does not complete on this host - `{}` - which is the row: \
the cheap route is not the wired one",
        first_line(&said)
    );
    assert!(
        !said.contains("ast-json"),
        "G-24: the wired default is still the ast-json route, which needs a clang this host \
has not got, while the cheap route measured at 6.1% to 9.8% sits beside it unused"
    );
}

/// PRINCIPLES 1 AND 2 ARE NOT WIRED: the machine Description is measured and
/// nothing consumes it, so there is no cost model for a measured machine to
/// correct. The command has to EXIT ZERO, not merely exist.
#[test]
fn g_25_the_binary_can_be_asked_what_a_unit_will_cost() {
    let d = scratch("g25");
    let c = put(&d, "one.c", "int main(void) { return 0; }\n");
    let (status, said) = ours(&["cost", &c]).expect("ours runs");
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(
        status, 0,
        "G-25: the machine is measured and no command asks what work will cost on it - `{}`",
        first_line(&said)
    );
}

/// PRINCIPLE 5: A PLAN OVER THE WORK, against physical cores and an action's
/// memory footprint.
///
/// CLOSED 2026-12-04. **The command this test asked for is not the command
/// that was built, and that is recorded rather than quietly swapped.** It was
/// written as `plan`, guessed before the command existed; the command is
/// `librarian schedule`, which is what the register and `docs/GAPS.md` say and
/// what the USAGE text lists. The question this row asks is whether anything
/// plans an order against cores and memory at all, not what the verb is
/// called, so the name is corrected here and the assertion is left exactly as
/// strict - and made stricter, since the plan has to NAME the job count it
/// chose.
#[test]
fn g_26_the_binary_can_be_asked_for_a_plan_over_the_work() {
    let d = scratch("g26");
    let c = put(&d, "one.c", "int main(void) { return 0; }\n");
    let (status, said) = ours(&["schedule", &c]).expect("ours runs");
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(
        status, 0,
        "G-26: no command plans an order against cores and memory - `{}`",
        first_line(&said)
    );
    // AND IT SAYS WHAT IT CHOSE. A command that exited 0 and printed nothing
    // would pass the line above and plan nothing.
    assert!(
        said.contains("jobs=") && said.contains("physical="),
        "G-26: the plan names neither the job count nor the physical cores it was chosen against: {said}"
    );
}

/// PRINCIPLE 8, CLOSED for one unit through one route and still asked: a build
/// with a cold catalogue, an unmeasured machine and no route off the host has
/// to complete.
#[test]
fn g_27_a_build_completes_with_nothing_warm_and_no_network() {
    tool("G-27", "as", "the question is a real build that produces its object")
        .expect("an assembler");
    let d = scratch("g27");
    let c = put(&d, "one.c", "int main(void) { return 0; }\n");
    let o = d.join("one.o");
    let (status, said) = ours(&[
        "build-c",
        "--catalogue",
        &d.join("cold").display().to_string(),
        "-o",
        &o.display().to_string(),
        &c,
    ])
    .expect("ours runs");
    let wrote = o.exists();
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        status == 0 && wrote,
        "G-27: a build with a cold catalogue did not produce its object - `{}`",
        first_line(&said)
    );
}

/// NO COMPILER STATE OUTLIVES A PROCESS: `--share-headers` replays what this
/// compiler preprocessed for the next unit in the SAME run, and a second run
/// starts from nothing.
#[test]
fn g_28_what_one_process_parsed_is_there_for_the_next_one() {
    tool(
        "G-28",
        "as",
        "the question is the same unit compiled by two processes sharing one row directory",
    )
    .expect("an assembler");
    let d = scratch("g28");
    let rows = d.join("rows");
    let c = put(&d, "one.c", "#include <stdio.h>\nint main(void) { return 0; }\n");
    let run = || ours(&["cc-batch", "--rows", &rows.display().to_string(), "-S", &c]);
    let (first_status, first_said) = run().expect("the first process");
    let (second_status, second_said) = run().expect("the second process");
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        first_status == 0 && second_status == 0,
        "G-28 UNASKED: the two runs did not both complete - `{}` then `{}`",
        first_line(&first_said),
        first_line(&second_said)
    );
    assert!(
        second_said.contains("reused") || second_said.contains("replayed"),
        "G-28: the second process parsed again, so no compiler state outlives a process - `{}`",
        first_line(&second_said)
    );
}

/// A SUITE NOBODY HERE WROTE, WITH ITS OWN VERDICT.
///
/// WHAT THIS TEST USED TO ASK AND WHY THAT WAS WRONG. It searched each
/// harness's `asks` and `runs` strings for the words "torture", "csmith",
/// "conformance", "gcc's", "llvm's" and "somebody else" - so the row could
/// have been closed by writing one of those words into a sentence. A test
/// that a sentence can satisfy is a test of the sentence. It is replaced by
/// one that asks what the row is about: a suite in the register that builds a
/// tree OUTSIDE this repository, runs what it built, and reads THAT suite's
/// own tally rather than an expectation written here.
///
/// AND THE RUNNING OF IT IS NOT IN PROCESS, deliberately. The suite is 226
/// compiles and a 545-case run, twice - once through the control - so it is a
/// row of the suite register and a probe in `tools/gaps.sh`, where it is run
/// on a POSIX host with the headers and the native binary it needs. What is
/// asked here is that such a row EXISTS and is the thing it claims to be;
/// the register's own tests then hold `tools/all.sh` to running every row.
#[test]
fn g_54_a_suite_from_outside_this_tree_is_run() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found: Vec<(&str, Vec<&str>)> = Vec::new();
    for h in crate::harnesses::HARNESSES {
        let Some(script) = h.script() else { continue };
        let Ok(text) = std::fs::read_to_string(root.join(script)) else { continue };
        // A tree outside this repository. `tools/gaps.sh` names the corpus
        // too - it compiles libuv's `fs.c` - so naming it is necessary and
        // nowhere near sufficient, which is what the next two ask.
        if !text.contains("repos/reference") {
            continue;
        }
        let mut missing = Vec::new();
        // IT RUNS WHAT IT BUILT, and reads the outside suite's OWN result.
        // A count of files that compiled is not a suite that ran.
        // `not ok ` is TAP, and it is the suite's own word for a failure -
        // a script that counts those is reading the outside runner's verdict
        // and not its own. A comment would have satisfied a search for the
        // word "TAP", which is the mistake this test was written to stop
        // making.
        if !text.contains("run.log") || !text.contains("not ok ") {
            missing.push("it never runs the outside suite and reads its own tally");
        }
        // AND A CONTROL BUILDS THE SAME THING IN THE SAME RUN, because the
        // outside suite's failures on this machine are not all ours and a
        // number without a control is not a measurement.
        if !text.contains("CONTROL") {
            missing.push("nothing builds the same suite with the control compiler");
        }
        if missing.is_empty() {
            found.push((h.name, Vec::new()));
        } else {
            found.push((h.name, missing));
        }
    }
    let good: Vec<&str> = found
        .iter()
        .filter(|(_, m)| m.is_empty())
        .map(|(n, _)| *n)
        .collect();
    assert!(
        !good.is_empty(),
        "G-54: none of the {} suites in the register builds a tree outside this \
repository, runs it and reads its own verdict, so every question asked of this compiler \
is one this tree wrote{}",
        crate::harnesses::HARNESSES.len(),
        found
            .iter()
            .filter(|(_, m)| !m.is_empty())
            .map(|(n, m)| format!(" - `{n}` comes closest and {}", m.join(" and ")))
            .collect::<Vec<_>>()
            .join("")
    );
}

/// A STRING LITERAL'S BYTES ARE THE SOURCE'S BYTES, which they were not.
///
/// Found by libuv's own suite and recorded here because the row that found it
/// is G-54's: `cc::lex::bump_char` says what the defect was and
/// `cc::parse::string_bytes` holds the other half of its fix. Every byte
/// above 0x7F in a literal was written TWICE - the byte's value became a
/// Unicode scalar and the `String` holding the token encoded it as UTF-8 - so
/// `"stra<U+00DF>e.de"` left this compiler four bytes longer than it arrived
/// and printed rubbish.
///
/// THE ASSEMBLY IS WHAT IS READ, because that is what can be read on any
/// host: `cc -S` writes a literal as `.byte 115,116,...` and the two
/// spellings are a byte list apart. The suite runs the program as well,
/// through libuv's own tests, where the defect showed up as a domain name
/// encoded two bytes too long.
#[test]
fn g_54_a_string_literal_keeps_the_bytes_the_source_gave_it() {
    let d = scratch("u8lit");
    let c = d.join("u.c");
    // Written as bytes on purpose. The literal holds U+00DF, which is `c3 9f`
    // in the file - 195 and 159 as the assembly spells them.
    std::fs::write(&c, "const char *s(void) { return \"stra\u{df}e.de\"; }\n".as_bytes())
        .expect("the source is writable");
    let out = d.join("u.s");
    let r = crate::cc::driver::run(&[
        "-S".into(),
        "-o".into(),
        out.display().to_string(),
        c.display().to_string(),
    ]);
    let asm = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        r.is_ok(),
        "G-54: a non-ASCII string literal did not compile: {}",
        first_line(&r.err().unwrap_or_default())
    );
    assert!(
        asm.contains("195,159"),
        "G-54: the literal's own bytes are not in the assembly. `U+00DF` is `c3 9f` in \
the file, so the byte list has to hold 195,159 - and this is what it holds:\n{}",
        asm.lines()
            .filter(|l| l.contains(".byte"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        !asm.contains("195,131,194,159"),
        "G-54: the literal was UTF-8 encoded a SECOND time - `c3 9f` came out as \
`c3 83 c2 9f`, which is mojibake, and the string is two bytes longer than the program \
wrote"
    );
}

/// ONE QUESTION ABOUT ONE POSITION, which the architecture calls the primary
/// path - every command here took a file LIST and answered about the whole of
/// it.
///
/// CLOSED 2026-12-04. **The flag this test asked for is not the flag that was
/// built, and that is recorded rather than quietly swapped.** It was written
/// as `--line 1 --column 5`, guessed before the command existed; `librarian
/// query` spells it `--at line:col`, which is how every editor protocol and
/// every compiler diagnostic writes a position, and it is what `docs/GAPS.md`
/// and the register say. The question this row asks is whether anything can be
/// asked about a position at all, not what the flag is called, so the spelling
/// is corrected here and the assertion is left exactly as strict. The answer's
/// own content is tested in `crate::query`.
#[test]
fn g_55_the_binary_answers_about_one_position_in_one_file() {
    let d = scratch("g55");
    let c = put(&d, "one.c", "int seven(void) { return 3 + 4; }\n");
    let (status, said) = ours(&["query", &c, "--at", "1:5"]).expect("ours runs");
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(
        status, 0,
        "G-55: nothing answers a question about one position in one file - `{}`",
        first_line(&said)
    );
    // AND THE ANSWER NAMES THE DECLARATION, because a command that exited 0
    // and said nothing would pass the line above.
    assert!(
        said.contains("seven"),
        "G-55: the position is inside `seven` and the answer does not name it: {said}"
    );
}

/// PRINCIPLES 1 AND 2 AGAIN, ONE LAYER DOWN FROM G-25: nothing measures what
/// this compiler's own work costs in MEMORY, so there is no figure to schedule
/// against, to compare between routes, or to notice growing.
#[test]
fn g_59_a_compile_reports_what_it_cost_in_memory() {
    let d = scratch("g59");
    let c = put(&d, "one.c", "int main(void) { return 0; }\n");
    let s = d.join("one.s");
    let (status, said) = ours(&["cc", "-S", "-o", &s.display().to_string(), &c]).expect("ours runs");
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(status, 0, "G-59 UNASKED: the compile itself failed: {said}");
    let lower = said.to_lowercase();
    assert!(
        lower.contains("kib") || lower.contains("peak") || lower.contains("maxrss"),
        "G-59: no command reports what a compile costs in memory. The control peaks at \
41,236 to 41,408 KiB on libuv's fs.c over three runs and we have no figure at all"
    );
}

/// CLOSED, ASKED FOR THE FIRST TIME ON 2026-11-29. Nothing in this project had
/// ever asked whether this compiler is deterministic - a gap in the test set
/// rather than in the compiler. One unit through one route is not a whole
/// tree, so the row stays and is asked every run.
#[test]
fn g_60_two_runs_over_one_unit_produce_the_same_assembly() {
    let src = "int f(int a, int b) { int n = a + b; return n * 2; }\n";
    let first = assembly(src, &[]).expect("our compiler emits assembly");
    let second = assembly(src, &[]).expect("our compiler emits assembly");
    assert_eq!(
        first, second,
        "G-60: two runs over one unit produced different assembly, so nothing downstream of \
this compiler can be cached or compared"
    );
}
