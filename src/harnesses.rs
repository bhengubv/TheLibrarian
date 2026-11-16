//! THE HARNESSES, DECLARED, SO THAT "ARE ALL THE TESTS GREEN" HAS AN ANSWER.
//!
//! WHY THIS EXISTS, PRECISELY. Asked that question, this author answered it
//! from memory and named three harnesses as outside the answer because they
//! needed toolchains and recorded histories that were not on the machine. Two
//! of the three need no toolchain at all and say so in their own first ten
//! lines; the third found every one of its six toolchains here. All three
//! were green, and nobody had run them because nothing ever runs them.
//!
//! A list of suites kept in somebody's head is not a finish line. It cannot
//! be wrong in a way that anything notices, which is the same defect as a
//! fixture-only test: it passes by construction. So the list is a table, the
//! number of questions each suite asks is a NUMBER in that table, and
//! `tools/all.sh` runs every row and compares what it counted against what is
//! declared here. A suite that quietly asks fewer questions than it used to
//! is the shape of every false green this project has had.
//!
//! WHAT THESE TESTS CAN AND CANNOT PROVE. `cargo test` cannot run these
//! harnesses: one of them takes half an hour, four of them want compilers for
//! six languages, and one runs in a different operating system. What it can
//! prove is that the table is TOTAL over the scripts in the tree, that every
//! row names a file that is there, that every gate prints the one line the
//! runner reads, and that the runner carries no list of its own to drift
//! from. The passing is proved by running them; this is what makes sure none
//! of them can be forgotten.

#[cfg(test)]
use std::path::{Path, PathBuf};

/// One suite, and what it costs to ask it.
pub struct Harness {
    /// What `tools/all.sh` prints and `ONLY=` selects.
    pub name: &'static str,
    /// The command, from the repository root. Where it names a script in this
    /// tree, the tests below hold that script to the contract.
    pub runs: &'static str,
    /// The question it asks, in one sentence.
    pub asks: &'static str,
    /// What has to be on the machine before it can be asked.
    pub needs: Needs,
    /// What a run of it produces.
    pub verdict: Verdict,
}

/// What a suite needs before it can say anything. Declared rather than
/// discovered, because a suite that is silently skipped reads as a pass.
pub enum Needs {
    /// Our own binary and nothing else. The scanner reads source text, which
    /// is why these are the suites that can be asked about ten languages on
    /// one machine in one run.
    OurBinary,
    /// Our binary plus these programs, each one on PATH. The runner checks
    /// them by name and reports a missing one as UNASKED.
    Programs(&'static [&'static str]),
    /// The suite checks its own requirements and names what is missing, which
    /// is better than the runner guessing: six routes cannot be reduced to a
    /// list of command names - one of them is a jar.
    OwnCheck(&'static str),
    /// A real C compiler, to attribute a refusal to the tree or to us. On a
    /// Windows host `tools/cc-via-wsl.sh` is the route to one.
    ControlCompiler,
    /// A POSIX assembler, linker and control compiler, and the suite itself
    /// runs beside them. On a Windows host that means the distro, and
    /// `tools/librarian-via-windows.sh` is how our binary is reached from
    /// inside it.
    PosixToolchain,
}

/// What a run of a suite produces. The distinction matters: a report has no
/// number that means green, and reading one as a gate is how a work list
/// becomes a pass.
pub enum Verdict {
    /// Exits non-zero on any failure, and asks exactly this many questions.
    Gate(usize),
    /// Counts and causes, where the number IS the finding. Named here so
    /// nobody mistakes it for a gate.
    Report(&'static str),
}

/// The last line every gating harness prints, so that one runner can read all
/// of them without knowing anything about their tables:
///
/// ```text
/// tally <name> asked=<n> failed=<m>
/// ```
///
/// `asked` counts the questions that were actually put, so a suite that could
/// not ask one does not get to count it. The runner compares it against this
/// register and fails on a mismatch in either direction.
pub const TALLY: &str = "tally %s asked=%d failed=%d";

pub const HARNESSES: &[Harness] = &[
    Harness {
        name: "cargo",
        runs: "cargo test",
        asks: "every claim the crate makes about itself, in process",
        needs: Needs::Programs(&["cargo"]),
        verdict: Verdict::Gate(573),
    },
    Harness {
        name: "collection",
        runs: "tools/collection.sh",
        asks: "every file of the frozen Collection: keyed, or refused with a named cause",
        needs: Needs::OurBinary,
        verdict: Verdict::Gate(100),
    },
    Harness {
        name: "ten",
        runs: "tools/ten.sh",
        asks: "ten languages, three questions each, through the CLI rather than in process",
        needs: Needs::OurBinary,
        verdict: Verdict::Gate(30),
    },
    Harness {
        name: "scanner",
        runs: "tools/scanner.sh",
        asks: "ten languages, seven change patterns each, against the text scanner",
        needs: Needs::OurBinary,
        verdict: Verdict::Gate(67),
    },
    Harness {
        name: "replay",
        runs: "tools/replay.sh",
        asks: "a constructed history per language, replayed commit by commit against known verdicts",
        needs: Needs::Programs(&["git"]),
        verdict: Verdict::Gate(124),
    },
    Harness {
        name: "declared",
        runs: "tools/declared.sh",
        asks: "the six declared routes, asked of each language's own compiler, over the same patterns",
        needs: Needs::OwnCheck(
            "swiftc, javac, javap, the Kotlin compiler jar, go, python and the SDK's \
own tsc - named with their paths by `missing_tool`, because one of them is a jar \
and two are reached through a batch file",
        ),
        verdict: Verdict::Gate(34),
    },
    Harness {
        name: "check",
        runs: "src/cc/check.sh",
        asks: "C programs compiled AND RUN, against what the control compiler does with them",
        needs: Needs::PosixToolchain,
        verdict: Verdict::Gate(385),
    },
    Harness {
        name: "classifier",
        runs: "tools/compiler.sh --self-test",
        asks: "the refusal classifier, over two files whose answers are known, in both directions",
        needs: Needs::ControlCompiler,
        verdict: Verdict::Gate(3),
    },
    Harness {
        name: "front-end",
        runs: "tools/compiler.sh",
        asks: "how much of a real C tree the front end reads, and what stopped the rest",
        needs: Needs::ControlCompiler,
        verdict: Verdict::Report(
            "the rate is a property of the tree it was pointed at, so there is no \
number that means green - the work list is the output",
        ),
    },
    Harness {
        name: "sweep",
        runs: "src/cc/sweep.sh",
        asks: "every unit of a real tree parsed, with the failure causes grouped and counted",
        needs: Needs::PosixToolchain,
        verdict: Verdict::Report(
            "the same reason as `front-end`, which is the Windows-host route to this \
question; twenty units failing for one cause is an afternoon and twenty causes is \
a different project, and only the grouping says which",
        ),
    },
    Harness {
        name: "sweep-obj",
        runs: "src/cc/sweep-obj.sh",
        asks: "every unit of a real tree compiled to an object, with the causes grouped",
        needs: Needs::PosixToolchain,
        verdict: Verdict::Report(
            "a work list for the back end, ordered by how many units each cause costs",
        ),
    },
];

/// A script in the tree that is NOT a suite, with the reason it is not. Here
/// so that the completeness test below can be total over the scripts rather
/// than over the ones that happened to be remembered.
pub struct Helper {
    pub path: &'static str,
    pub is_not_a_suite_because: &'static str,
}

pub const HELPERS: &[Helper] = &[
    Helper {
        path: "tools/all.sh",
        is_not_a_suite_because: "it is the runner: it asks this register for the list \
and runs every row of it",
    },
    Helper {
        path: "tools/patterns.sh",
        is_not_a_suite_because: "the change-pattern table, sourced by scanner.sh, \
declared.sh and replay.sh - one table, so a row where two routes disagree is a \
finding and not a typo",
    },
    Helper {
        path: "tools/cc-via-wsl.sh",
        is_not_a_suite_because: "a control compiler for a Windows host, reached in the distro",
    },
    Helper {
        path: "tools/librarian-via-windows.sh",
        is_not_a_suite_because: "our binary for a caller inside the distro, which is \
how `check` crosses",
    },
    Helper {
        path: "src/cc/sysinclude.sh",
        is_not_a_suite_because: "the system include path, asked of the toolchain \
rather than guessed",
    },
];

impl Needs {
    /// One line a person reads.
    pub fn says(&self) -> String {
        match self {
            Needs::OurBinary => "our binary, and nothing else".to_string(),
            Needs::Programs(p) => p.join(", "),
            Needs::OwnCheck(_) => "it checks and names its own".to_string(),
            Needs::ControlCompiler => "a control C compiler".to_string(),
            Needs::PosixToolchain => "a POSIX assembler, linker and control compiler".to_string(),
        }
    }

    /// One word the runner switches on, plus its argument. Separate from
    /// [`Needs::says`] because a sentence a script parses stops being a
    /// sentence anybody is willing to improve.
    pub fn tsv(&self) -> String {
        match self {
            Needs::OurBinary => "our-binary".to_string(),
            Needs::Programs(p) => format!("programs={}", p.join(" ")),
            Needs::OwnCheck(_) => "own-check".to_string(),
            Needs::ControlCompiler => "control-compiler".to_string(),
            Needs::PosixToolchain => "posix-toolchain".to_string(),
        }
    }
}

impl Harness {
    /// How many questions a green run asks, or 0 where there is no such
    /// number because the suite is a report.
    pub fn cases(&self) -> usize {
        match self.verdict {
            Verdict::Gate(n) => n,
            Verdict::Report(_) => 0,
        }
    }

    /// The script in this tree that the command starts, if it names one.
    /// `cargo test` names none, and nothing below holds cargo to a contract
    /// written here.
    pub fn script(&self) -> Option<&'static str> {
        let first = self.runs.split(' ').next().unwrap_or("");
        if first.ends_with(".sh") {
            Some(first)
        } else {
            None
        }
    }
}

pub fn harnesses_cmd(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--tsv") {
        // name, command, questions, needs. Read by tools/all.sh, which is why
        // this register is the only list of suites in the repository.
        for h in HARNESSES {
            println!("{}\t{}\t{}\t{}", h.name, h.runs, h.cases(), h.needs.tsv());
        }
        return Ok(());
    }

    println!("librarian harnesses - every suite, what it asks, and what it needs\n");
    println!("{:<11} {:<30} {:>6}  {}", "name", "runs", "asked", "needs");
    let mut gates = 0usize;
    let mut asked = 0usize;
    for h in HARNESSES {
        let n = h.cases();
        if n > 0 {
            gates += 1;
            asked += n;
        }
        println!(
            "{:<11} {:<30} {:>6}  {}",
            h.name,
            h.runs,
            if n > 0 { n.to_string() } else { "-".to_string() },
            h.needs.says()
        );
    }
    println!("\n{gates} gates, {asked} questions when every one of them is asked.");
    println!("tools/all.sh runs them and compares its own count against this table.\n");

    for h in HARNESSES {
        println!("{:<11} {}", h.name, h.asks);
        if let Verdict::Report(why) = h.verdict {
            println!("{:<11} REPORTED, NOT GATED: {}", "", why);
        }
        if let Needs::OwnCheck(what) = h.needs {
            println!("{:<11} needs {}", "", what);
        }
    }
    Ok(())
}

#[cfg(test)]
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// Every `.sh` in the two directories that hold them, so that the register
/// cannot be total by leaving something out.
#[cfg(test)]
fn every_script() -> Vec<String> {
    let root = repo_root();
    let mut found = Vec::new();
    for dir in ["tools", "src/cc"] {
        let entries = std::fs::read_dir(root.join(dir)).expect("the directory is there");
        for e in entries {
            let e = e.expect("the entry is readable");
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".sh") {
                found.push(format!("{dir}/{name}"));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn every_script_in_the_tree_is_either_a_suite_or_a_declared_helper() {
    // THE POINT OF THE WHOLE FILE. A script nobody declared is a script
    // nobody runs, and "are all the tests green" cannot be answered over a
    // list that is missing one.
    for path in every_script() {
        let a_suite = HARNESSES.iter().any(|h| h.script() == Some(path.as_str()));
        let a_helper = HELPERS.iter().any(|h| h.path == path);
        assert!(
            a_suite || a_helper,
            "{path} is a script in this tree and is neither a suite in HARNESSES nor \
a declared helper in HELPERS. If it tests something, declare it so tools/all.sh \
runs it; if it does not, say what it is for."
        );
        assert!(
            !(a_suite && a_helper),
            "{path} is declared twice, once as a suite and once as a helper"
        );
    }
}

#[test]
fn every_declared_suite_and_helper_names_a_file_that_is_there() {
    let root = repo_root();
    for h in HARNESSES {
        if let Some(script) = h.script() {
            assert!(
                root.join(script).is_file(),
                "{} runs {script}, which is not in the tree",
                h.name
            );
        }
    }
    for h in HELPERS {
        assert!(
            root.join(h.path).is_file(),
            "{} is declared a helper and is not in the tree",
            h.path
        );
    }
}

#[test]
fn every_gate_prints_the_one_line_the_runner_reads() {
    // A gate the runner cannot read is a gate that reports nothing, and the
    // runner would have to grow a special case per suite - which is the
    // second list this file exists to prevent.
    let root = repo_root();
    for h in HARNESSES {
        let Some(script) = h.script() else { continue };
        if h.cases() == 0 {
            continue;
        }
        let text = std::fs::read_to_string(root.join(script)).expect("the script is readable");
        assert!(
            text.contains(TALLY),
            "{script} is a gate and never prints `{TALLY}`, so tools/all.sh cannot \
count what it asked"
        );
        assert!(
            text.contains(h.name),
            "{script} is declared as `{}` and never prints that name, so its tally \
line cannot be attributed",
            h.name
        );
    }
}

#[test]
fn the_runner_keeps_no_list_of_its_own() {
    // It must ask the binary. A second copy of this table inside the runner
    // would drift from it silently, and the drift would look like a pass.
    let text =
        std::fs::read_to_string(repo_root().join("tools/all.sh")).expect("the runner is readable");
    assert!(
        text.contains("harnesses --tsv"),
        "tools/all.sh does not ask `librarian harnesses --tsv` for the list"
    );
    for h in HARNESSES {
        let Some(script) = h.script() else { continue };
        assert!(
            !text.contains(script),
            "tools/all.sh names {script} itself; it must take every suite from the \
register so that the two cannot disagree"
        );
    }
}

#[test]
fn the_names_and_the_commands_are_each_unique() {
    let mut names: Vec<&str> = HARNESSES.iter().map(|h| h.name).collect();
    names.sort();
    let before = names.len();
    names.dedup();
    assert_eq!(before, names.len(), "two suites share a name: {names:?}");

    let mut runs: Vec<&str> = HARNESSES.iter().map(|h| h.runs).collect();
    runs.sort();
    let before = runs.len();
    runs.dedup();
    assert_eq!(before, runs.len(), "two suites share a command: {runs:?}");

    let mut helpers: Vec<&str> = HELPERS.iter().map(|h| h.path).collect();
    helpers.sort();
    let before = helpers.len();
    helpers.dedup();
    assert_eq!(before, helpers.len(), "a helper is declared twice");
}

#[test]
fn every_row_says_how_many_questions_it_asks_or_why_it_has_no_number() {
    for h in HARNESSES {
        assert!(
            !h.name.is_empty() && !h.asks.is_empty(),
            "a row with no sentence"
        );
        match h.verdict {
            Verdict::Gate(n) => assert!(
                n > 0,
                "{} is a gate that asks nothing; a suite with no questions is not a \
finish line",
                h.name
            ),
            Verdict::Report(why) => assert!(
                !why.is_empty(),
                "{} is reported rather than gated and does not say why",
                h.name
            ),
        }
        if let Needs::Programs(p) = h.needs {
            assert!(!p.is_empty(), "{} needs programs and names none", h.name);
        }
        if let Needs::OwnCheck(what) = h.needs {
            assert!(
                !what.is_empty(),
                "{} checks its own and does not say what",
                h.name
            );
        }
    }
    for h in HELPERS {
        assert!(
            !h.is_not_a_suite_because.is_empty(),
            "{} is excluded from the suites without a reason",
            h.path
        );
    }
}
