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
//! AND A LIST THAT IS TOTAL OVER THE SCRIPTS CAN STILL BE SILENT ABOUT THE
//! SUBJECT. Every row below was green - 1783 of 1783 questions, eleven
//! suites, nothing red - when the product was asked whether it did the three
//! things it claims: detect a withheld capability, help free one, and compile
//! ten languages for less than the tools people use. It detected nothing,
//! because the detector had never been made to fire; it freed nothing,
//! because `assess` says in its own help that it never lifts; and it is
//! cheaper than the incumbent in one language of ten. None of that was a
//! failing row, because none of it was a row. `hostages`, `freed` and
//! `efficiency` are those three questions, and `efficiency` is red by nine.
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
    /// How many questions a green run of it asks.
    pub cases: usize,
}

/// What a suite needs before it can say anything. Declared rather than
/// discovered, because a suite that is silently skipped reads as a pass.
pub enum Needs {
    /// Our own binary and nothing else. The scanner reads source text, which
    /// is why these are the suites that can be asked about ten languages on
    /// one machine in one run.
    ///
    /// AND "NOTHING ELSE" IS THE WHOLE CLAIM, which two rows made while
    /// spawning eight other compilers and running what they linked. It is the
    /// cheapest thing in this enum to declare and the only one that promises
    /// something about the script's whole body, so it is the one worth
    /// doubting: if the script calls a program this tree did not build, this
    /// is the wrong variant.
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
    ///
    /// AND NOT A CROSS COMPILER STANDING IN FOR ONE. tools/all.sh can now
    /// assemble and link with a clang that targets Linux, without the distro,
    /// and using it here would be faster and wrong. The control is what
    /// decides whether a refusal is OURS or the tree's, so replacing it
    /// changes the verdict and not the plumbing.
    ///
    /// MEASURED, over the 331 C files these rows read: the distro's gcc 13
    /// and clang 21 return the same verdict for 330 and differ on one.
    /// `src/unix/bsd-proctitle.c` calls `setproctitle`, which has no
    /// declaration on Linux; gcc warns and clang 21 makes it an error. This
    /// compiler follows gcc there deliberately - `src/cc/check.sh` compiles
    /// and RUNS that exact case - so a clang control would be stricter than
    /// the behaviour this compiler is written to match, and would file a
    /// failure of ours under "the tree's problem". One file in 331 is a small
    /// number; a false green is not a small thing.
    ControlCompiler,
    /// A POSIX assembler, linker and control compiler, and the suite itself
    /// runs beside them. On a Windows host that means the distro, and
    /// `tools/librarian-via-windows.sh` is how our binary is reached from
    /// inside it.
    ///
    /// AND IT STAYS THE DISTRO NOW THAT A NATIVE ROUTE EXISTS, for two
    /// different reasons worth keeping apart. `src/cc/check.sh` runs both
    /// binaries it builds and compares their output, and a Linux ELF does not
    /// run on Windows: that is the host's limit and not a gap in this tree.
    /// The two sweeps execute nothing and could run anywhere, but they
    /// attribute every failure with a control compiler, and
    /// [`Needs::ControlCompiler`] above says why that one may not be swapped.
    PosixToolchain,
}

/// THERE IS NO THIRD COLOUR, AND THERE USED TO BE.
///
/// Three rows carried a `Report` verdict: counts and causes, where the number
/// WAS the finding and nothing exited non-zero. The runner named them at the
/// end of every run and said in as many words that it claimed nothing about
/// them, which sounded careful and was not.
///
/// Those three were the only harnesses pointed at code nobody here wrote.
/// Between them they held two files the real compiler builds and ours cannot -
/// so the tree could report every suite green while a C compiler failed on
/// real C. A declared gap explains a failure; it does not recolour it. If the
/// tests are green the thing works, and if it does not work the tests are red.
///
/// So the verdict is gone and the number it carried is all that is left: every
/// row asks a fixed count of questions and fails the run on any of them. The
/// three that became gates are red today, by one, one and two.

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
    // THE RUNNER'S OWN LOCK, AND IT IS FIRST BECAUSE NOTHING ELSE RUNS WHEN
    // IT IS WRONG. `tools/all.sh` took its lock with one line - `$$` under
    // `noclobber`, removed from an EXIT trap - and a trap does not run when
    // the shell is killed. On 2026-11-26 one was, and the number 72 stayed
    // on disk: from that day until 2026-12-07 every `bash tools/all.sh` in
    // the default work directory refused in one line and exited 1. TEN
    // DAYS in which the runner this register exists to drive could not be
    // started, and no suite anywhere asked whether it could. The measurement
    // that found it only measured anything because it had been pointed at
    // another work directory for an unrelated reason.
    //
    // SO THE LOCK NOW WRITES AN OWNER AND tools/lock.sh IS ASKED ABOUT IT.
    // Fourteen cases, and the half that matters is the half about NOT
    // clearing: a version that cleared every lock it saw would pass a gate
    // which only asked whether dead locks clear, and two runs writing over
    // one work directory is a failure nobody would read as one. Both
    // directions were proved by control before this row was declared - the
    // environment gate removed, and the boot proof removed - and each
    // control turned red on exactly the cases about the thing it broke.
    //
    // AND THE DECLARATION OVERSTATES WHAT IT NEEDS, which is worth saying
    // rather than leaving to be discovered. It needs a POSIX shell with
    // `/proc` and no toolchain at all; `PosixToolchain` is what sends a row
    // into the distro on this host, and it also demands an assembler and a
    // control compiler. On a machine with a POSIX shell and no `cc` this row
    // is therefore UNASKED when it could have run. The honest fix is a
    // lighter requirement in the runner's vocabulary, which is a change to
    // the runner and not something to fold into the lock fix.
    Harness {
        name: "lock-check",
        runs: "tools/lock-check.sh",
        asks: "whether the runner's own lock can tell a dead owner from a live one, in both directions",
        needs: Needs::PosixToolchain,
        cases: 14,
    },
    // THE BOTTOM LAYER AS ONE GATE. Ten rows, one per language, each asking
    // whether OUR last step produces something the real runtime accepts -
    // and nothing else. A suite total over the parts can be green while the
    // subject of the claim is broken, so the claim gets its own gate.
    //
    // AND IT NEEDS A WHOLE TOOLCHAIN BESIDE IT, HAVING DECLARED THAT IT
    // NEEDED NOTHING. This row said `OurBinary` - "our own binary and nothing
    // else" - while tools/layer.sh spawns gcc, g++, rustc, swiftc, go,
    // dotnet, java and python3, and then RUNS the program it built. On this
    // Windows host both halves of that are the distro: there is no gcc here,
    // and a Linux ELF does not run here either.
    //
    // AND IT IS THE ONE ROW THAT LINKS STATICALLY, which is why the sysroot
    // copy in tools/all.sh is not enough for it on a Windows host: it hands
    // our own linker gcc's crtbeginT.o, libc.a, libm.a and libstdc++.a, and
    // the rust and swift rows name archives under a HOME directory while the
    // go row names Go's packages under /usr/local/go. Copying all of that
    // would be copying most of the distro, so the crossing reaches them where
    // they lie instead.
    //
    // THE FALSE DECLARATION IS WHAT LOST THE SUITE. `run_row` switches on it,
    // so the row went down the branch that hands a suite `BIN` and `WORK`
    // while this script reads `L` and `W` - and 10 of 10 rows failed against
    // the default in its own first lines, a path in a home directory in
    // another operating system. The register being wrong cost more than the
    // toolchain being absent would have.
    Harness {
        name: "layer",
        runs: "tools/layer.sh",
        asks: "for each of the ten languages, does our final step produce something the real runtime runs",
        needs: Needs::PosixToolchain,
        cases: 10,
    },
    // AND THE LAYER ABOVE IT, THE SAME WAY. Ten rows again, one per
    // language, asking whether the instructions OUR emitter produces run.
    // Seven are red: there is no emitter for those languages yet, and a gate
    // written before the work is supposed to say so.
    // AND THE SAME DECLARATION, FOR THE SAME REASON: every row of it ends in
    // `-> the REAL runtime`, and five of them end in running an ELF.
    Harness {
        name: "emitter",
        runs: "tools/emitter.sh",
        asks: "for each of the ten languages, do the instructions our emitter produces run",
        needs: Needs::PosixToolchain,
        cases: 10,
    },
    // THE PRODUCT CLAIM ITSELF, WHICH NO ROW ABOVE ASKS.
    //
    // `emitter` reports ten green and that is ten SNIPPETS: every row of it
    // feeds a front end a program written as a constant beside the encoder,
    // and Rust's whole program is `println!("librarian {}", 3 + 4)`. On
    // 2026-11-26 `emit` was given the ability to take a file, and handed a
    // real source file from a real codebase seven of the ten stopped inside
    // the LEXER on a single character - Java on `=`, Python on `-`.
    //
    // So the thing this project exists to do - a codebase in, an app out, ten
    // times - had no gate, and the suite that looked like one could not fail:
    // its subject was written beside it. `green-is-not-a-product` in one row.
    //
    // This one reads ten calculators off disk, one per language, and the
    // runtime's own output decides. It is RED by ten when it is written,
    // which is the state of the work rather than a defect in the suite.
    //
    // AND IT HAS ASKED AN EASIER QUESTION TWICE. First it asked for four
    // fixed sums, which ten programs printed from their own source. Then it
    // asked seven of the ten for all four answers and only three of them to
    // apply the operator they were given, because the two lowered forms had
    // no comparison and no jump - honest, and still a table where seven rows
    // answered something different from three. Both forms have a branch now
    // and the question is one: BE TOLD WHICH SUM TO DO, AND DO IT. Three runs
    // per language, because one would pass a program that always multiplied.
    Harness {
        name: "calculator",
        runs: "tools/calculator.sh",
        asks: "for each of the ten languages, is a calculator read off disk compiled here, told which sum to do, and does it do that one",
        // POSIX-TOOLCHAIN, THE SAME AS `emitter`, AND THE REGISTER'S OWN
        // TEST IS WHY. This row first declared `own-check`, and
        // `every_suite_takes_its_binary_and_its_work_directory_from_the_runner`
        // refused it: all.sh's own-check branch never sets `L`, so the suite
        // would fall back to its own default path and report ten rows about a
        // binary nobody built. Five rows here assemble and link, which is what
        // `posix-toolchain` means, and the four runtimes beyond that - dotnet,
        // java, python3 and an Ark host - are named by the row that cannot
        // reach one, exactly as `emitter` does it.
        needs: Needs::PosixToolchain,
        cases: 10,
    },
    Harness {
        name: "cargo",
        runs: "cargo test",
        // AND TEN OF THEM ARE ONE PER LANGUAGE. There is one test per
        // language asking whether this tree can produce a program in it and
        // encode it, and each fails until that language can be. This suite
        // read 721 passed, 0 failed while half the emitter layer did not
        // exist, because nothing in it asked that question - a total green by
        // omission. All ten pass now; the point of keeping them is that the
        // next language to be added arrives red.
        asks: "every claim the crate makes about itself, in process - including one per language that fails until that language can be emitted",
        // AND `as`, BECAUSE FIVE OF THESE CASES SPAWN IT. The machine-code
        // encoder produces assembly text and `crate::linker::assemble` hands
        // it to the platform assembler, so this suite needs one as much as it
        // needs cargo. Undeclared, it cost this tree two prose explanations
        // and two commit messages saying why a Windows host reads 784 of 789.
        needs: Needs::Programs(&["cargo", "as"]),
        // 791 UNTIL SIX QUESTIONS WERE ADDED, and the runner is what noticed:
        // the run read `cargo COUNT 797 791 - asked a different number than
        // the register declares`, with nothing failing. That is the check
        // working rather than complaining. The six are the tests that made
        // the layer and emitter suites provable instead of argued about -
        // four here, one in crate::elf, one in crate::golink - and a number
        // moved WITHOUT a reason beside it is how a suite quietly loses
        // questions, so this is the reason.
        //
        // 799 SINCE TWO MORE WERE ADDED, and the same check noticed again -
        // `cargo COUNT 799 797`, nothing failing. The two are in
        // crate::native: that every route reaches Route::ALL, and that the
        // replay harness can be asked for every route this product offers.
        // The second one was WRITTEN WITHOUT EVER BEING SEEN RED, which is
        // not a test, so it was run against the committed harness before this
        // number moved. It failed there, on the sentence it exists to print:
        // "nothing in experiments/020-replay-measured/measure.py invokes
        // `librarian routes`". A count that rises for a test nobody watched
        // fail buys the suite nothing.
        //
        // 802 SINCE THE libclang ROUTE WAS TOLD WHERE CLANG'S HEADERS ARE.
        // Three in crate::libclang: that the flags handed to the parse name a
        // resource directory, that one the build named is left alone, and that
        // the directory is found beside the library the loader was told to
        // use. Two of the three were seen red first, on their own sentences -
        // "the parse is not told where clang's headers are: [\"-Iinclude\"]"
        // and "the headers beside the named library were not found". The
        // third passed before the fix, because code that adds nothing cannot
        // override anything; it is a guard against the fix going too far, and
        // it is declared here as such rather than counted as a red.
        //
        // 811 SINCE THE FIVE FINDINGS OF THE C-SLICE READ WERE GIVEN TESTS.
        // Nine, and EIGHT OF THEM ARE RED ON PURPOSE: each one asserts that a
        // defect found by reading the slice is absent, and each fails on its
        // own sentence until the defect is fixed. They are a work list in the
        // suite rather than a paragraph in a report, which is the rule this
        // register already applies to `hostages`, `freed` and `efficiency`.
        //
        //   crate::cc::x86      a packed struct with an unaligned field is
        //                       MEMORY class, and travels on the stack (2 red)
        //                       plus one control: an ordinary two-int struct
        //                       still travels in a register (green)
        //   crate::cc::driver   two inline-assembly operands are never given
        //                       the same register, in the self-move shape
        //                       check.sh already passes by accident, and in
        //                       the general shape (2 red)
        //   crate::interface    the own-parse key names the compiler that
        //                       emitted the object (1 red)
        //   crate::libclang     the resource directory this route now passes
        //                       into the parse is a fact in its key (1 red)
        //   crate::native       the fingerprint index is not shared between
        //                       routes, and a unit's name says which route
        //                       keyed it (2 red)
        //
        // 814 SINCE THE FIVE WERE FIXED, and the eight above are green on the
        // fixes rather than on a changed question: not one of their sentences
        // was edited to fit. Three more were added WITH the fixes and are
        // declared here as born green, because a count that rises for a test
        // nobody watched fail buys the suite nothing:
        //
        //   crate::interface    the compiler fact in the own-parse key is
        //                       computed over the code generator's own text,
        //                       and not over the package version alone -
        //                       which would move for no rebuild
        //   crate::native       no two routes share a fingerprint index, and
        //                       a unit's name moves with its index, with the
        //                       published policy's name following the policy
        //                       rather than the route it ignores
        //
        // ONE OF THE EIGHT COULD NOT HAVE GONE GREEN AS WRITTEN, and that is
        // recorded here because it is the same class of defect as a false
        // PASS. `the_fingerprint_index_is_not_shared_between_routes` searched
        // this tree's own source for a literal it also contained itself, so
        // it would have gone on failing after the defect was gone. The needle
        // is built from pieces now, and the test's own prose says why.
        //
        // AND ONE OF THE EIGHT WAS NOT A TEST AT ALL, which the fixes are
        // what exposed. `a_named_register_is_not_handed_out_to_an_r_operand_as_well`
        // collected every register named by every `movl` in the whole
        // function and asserted that none repeated - and the prologue of a
        // function with three locals moves them through %eax several times,
        // so it was red before the fix for a reason that had nothing to do
        // with the fix and red after it for the same reason. It asks the
        // template's own emitted line now, which is where the defect was, and
        // the line before the fix - recovered from the recorded red run - is
        // in the test's own prose beside the line after it. The count does
        // not move for a rewrite; the reason does.
        // 815 SINCE THE AGREEMENT GATE BECAME ASKABLE. One red test, and it
        // is about the gate rather than about a route:
        //
        //   crate::native       the command that runs
        //                       `interface::published_consistently` can be
        //                       told which route to ask about. It could not,
        //                       and there is exactly one caller of that gate
        //                       in the product, so the claim the whole
        //                       mechanism rests on - a header's published
        //                       surface is a property of the header - had
        //                       only ever been gated on the JSON route. The
        //                       libclang route carries the C row's measured
        //                       figure and had never been through it.
        // 817 SINCE A HEADER CAN BE ASKED WHAT IT PUBLISHES. One red test
        // and one guard born with the change:
        //
        //   crate::libclang     a header's surface carries the macro
        //                       definitions a dependent can expand, and the
        //                       parse asks for the preprocessing record
        //                       without which libclang reports none. RED:
        //                       this route had no header surface at all, and
        //                       `interface.rs` already says why one holding
        //                       declarations alone may never be consulted by
        //                       a fingerprint - a macro-only header changing
        //                       is a real libuv commit.
        //                       It also passed on its FIRST run, before
        //                       anything existed, because a test that reads
        //                       its own file matches itself. Third time in
        //                       this tree; every needle is split now.
        //   crate::libclang     the surface stream moves when a macro moves,
        //                       when a declaration moves, and for a macro
        //                       defined as nothing against one not defined -
        //                       and carries nothing about where the file
        //                       lives. Born green.
        // 824 SINCE A KEY CAN BE REBUILT FROM HEADER SURFACES INSTEAD OF
        // FROM A PARSE OF THE UNIT. Seven, all red first - `rebuild_key` did
        // not exist, `own_names` was not carried out of a parse, and the
        // use-set closure was written out twice with no name:
        //
        //   crate::interface    the use-set closes through a chain and
        //                       terminates on a cycle. Declared once now,
        //                       because both routes' `view` and the rebuild
        //                       all close the same set.
        //   crate::libclang     a rebuilt key closes the use-set over the NEW
        //                       surfaces, so a header newly publishing a name
        //                       this unit already writes is cited and the key
        //                       moves. Reusing the recorded citation list
        //                       would have missed it with `own` unmoved.
        //   crate::libclang     a rebuild refuses a header the unit read that
        //                       no surface reached - which `by_file` cannot
        //                       tell from a header that publishes nothing.
        //   crate::libclang     a rebuild refuses when a macro the unit could
        //                       expand moved, because `own` is post-expansion
        //                       and is the one input a rebuild cannot
        //                       recompute.
        //   crate::libclang     a rebuild refuses two surfaces that disagree
        //                       about one name, which is 010's gate 1 failing.
        //   crate::libclang     a rebuild refuses surfaces from two different
        //                       libclangs.
        //   crate::libclang     one fact list builds both keys: exactly one
        //                       `Work::new` in the file, and both callers go
        //                       through it.
        //
        // AND ONE THAT WENT RED FROM THAT CHANGE RATHER THAN BEING WRITTEN
        // FOR IT, which is the register's own record that the suite works:
        // `the_resource_directory_this_route_uses_is_a_fact_in_its_key` reads
        // `view`'s body for `key.resource`, and extracting the fact list into
        // `unit_work` moved the fact out of that body while leaving it in the
        // key. The string was NOT put back - one fact list is the point - so
        // the test now asks where the list is, and separately that `view`
        // reaches its key through that list. No new case: the same question,
        // able to find its answer.
        //
        // 827 SINCE THAT REBUILD CAN BE ASKED ACROSS COMMITS. Three, all red
        // first - there was no record, so nothing a parse produced could
        // outlive the process that produced it:
        //
        //   crate::libclang     a record reads back as what was written, and
        //                       renders to itself a second time. Gate 0 for
        //                       067: every question it asks compares a key
        //                       rebuilt now against a key recorded then, so a
        //                       record that drops a field reports a key that
        //                       MOVED - a false finding, not a visible fault.
        //   crate::libclang     an unreadable record is refused and names the
        //                       line: no version line, an identity that will
        //                       not parse, a name belonging to no unit, a row
        //                       nobody writes. 067 runs unattended over a
        //                       hundred commits, where a skipped unit is a
        //                       question not asked counted as answered.
        //   crate::libclang     a value that would not read back is refused
        //                       when WRITTEN - a tab in a path or a parser
        //                       string would return as two fields, and the
        //                       damage would surface a commit later as a
        //                       moved key in a record nobody would doubt.
        //
        // 828 SINCE THE TEN LANGUAGES CAN BE HANDED A FILE. One, red first,
        // because the two comment syntaxes in this tree CONFLICT:
        //
        //   crate::tokens      Python divides where the others comment. `//`
        //                      opens a line comment in every C-shaped
        //                      language here and is FLOOR DIVISION in
        //                      Python, so the comment style is a parameter.
        //                      RED: the shared lexer read `str(7 // 5)` as
        //                      `str(7` and refused the program for an
        //                      unclosed call - a confusing error about a
        //                      correct line. It also asserts `#` is still
        //                      refused for the others, where it is Rust's
        //                      attribute sigil and must not be skipped.
        //
        // 856 SINCE THE TWO LOWERED FORMS GOT A COMPARISON AND A BRANCH.
        // Twenty-eight more, and they are where a branch can be silently
        // wrong rather than loud:
        //
        //   crate::lowering    a branch's two arms have to leave the stack as
        //                      they found it, because ONE stack depth is
        //                      written for the whole method - and a register
        //                      written only on a path a jump can skip is
        //                      refused, which is the failure `check` has
        //                      always been for now that a jump exists.
        //   crate::jvm         the offset is measured from the branch's OWN
        //                      address, and a local's kind decides `istore`
        //                      against `astore`. Either one wrong is a class
        //                      the verifier refuses while naming an offset.
        //   crate::pycode      the offset is in INSTRUCTION UNITS from the
        //                      END of the jump, which is two chances to be
        //                      out by two - and from a wrong landing the
        //                      interpreter reads the rest of the body as
        //                      operands. The test decodes the body and
        //                      checks every jump lands on a boundary.
        //   crate::arkbc       the same, with the offset from the jump's own
        //                      address and little-endian.
        //   the seven front    each language's own spelling of equality, and
        //   ends               the pair that disagree: Kotlin's `==` is
        //                      right where Java's compares references, on the
        //                      same two characters and through the same
        //                      encoder.
        //
        // 857 SINCE THE FORMS COMPARE NUMBERS AS WELL AS TEXT. One more, and
        // it is the one that closed the last gap in the ten calculators:
        //
        //   crate::python      both of Python's block forms, because the
        //                      divisor check needs the indented one -
        //                      `if op == "/": if b == 0: ...` is a syntax
        //                      error in Python too. The lexer counts columns
        //                      now and emits INDENT and DEDENT, which no
        //                      other language in this tree has, and a stray
        //                      indent is refused rather than absorbed into a
        //                      block it does not belong to.
        //
        // 862 SINCE THE GAPS GOT A REGISTER, AND 863 SINCE THE AUDIT OF
        // 2026-11-29. Six, in crate::gaps. Five of them are one question
        // asked four ways - are the three copies of the gap list the same
        // list? - and the sixth is about the register's own honesty:
        //
        //   crate::gaps        every gap in the register is cited by
        //                      docs/GAPS.md AND every id that page cites is
        //                      in the register - both directions, because a
        //                      gap on the page with nothing asking about it
        //                      is the defect the page's own last section
        //                      forbids. RED first: the page was prose with no
        //                      ids in it at all.
        //   crate::gaps        every gap has a `probe_G_nn` in tools/gaps.sh
        //                      and every probe there has a gap. The suite
        //                      reports a gap it cannot ask about and does not
        //                      count it, so the runner already fails the run
        //                      - with a sentence about arithmetic. This fails
        //                      with the id.
        //   crate::gaps        the suite keeps no list of its own: it asks
        //                      `librarian gaps --tsv`, for the reason
        //                      tools/all.sh asks `harnesses --tsv`.
        //   crate::gaps        the ids are `G-nn`, each once, in order - a
        //                      duplicate is two gaps sharing one probe.
        //   crate::gaps        the `gaps` row above declares one question per
        //                      gap, so adding a gap without a probe fails
        //                      here as well as there.
        //   crate::gaps        no row is marked `unmeasured`, because every
        //                      row is asked every run and nobody-has-asked
        //                      cannot be true of a question a command puts.
        //                      RED when written: two rows said unmeasured and
        //                      thirteen said read while their probes had been
        //                      running a command all along. The suite read
        //                      that column off the register and never printed
        //                      it, so the drift had nothing looking at it.
        //
        // AND BOTH NEEDLES ARE BUILT FROM PIECES, because a test that
        // searches a file for a literal it also contains matches itself.
        // Fourth time in this tree; the two reverse-direction searches here
        // are spelled `format!("{}-", 'G')` for that reason alone.
        //
        // 925 SINCE EVERY GAP BECAME A FAILING TEST, 2026-12-01, which is the
        // 62 of crate::missing: one per row of the register, plus the join
        // that holds the two lists together.
        //
        // WHY THAT NUMBER IS A SUITE THAT CANNOT GO GREEN YET, and why it is
        // the point rather than a defect. Every test in this tree until now
        // was written BESIDE the code it covers, after that code worked - so
        // this suite's reach was the implementation's reach, and it had no way
        // to be red for a thing nobody had built. It read 858 passed over a
        // compiler that prints the wrong number for a C comma operator, cannot
        // build a program from two files, and whose six front ends refuse an
        // assignment statement. All of that was in the gap register and in
        // tools/gaps.sh, both of which live outside `cargo test`.
        //
        // So the gaps are asked here too, as tests that FAIL, and the failures
        // are the work list. 58 of the 62 are red today. Four are not: the
        // join above, G-61 and G-18 - the assignment and the loop, both
        // closed on 2026-12-02, each by the test that had been reporting it -
        // and G-60 - the one row that was closed on the day it was
        // written. A row that closes turns one of them green, which is what
        // this number is for.
        //
        // 929 SINCE G-61 CLOSED, 2026-12-02. Four more, one in each front end
        // that gained a mutable binding - crate::rustfe, crate::swift,
        // crate::kotlin, crate::arkts - because `let`, `var` and `const` are
        // immutable in those four languages and each reports an assignment to
        // one BY NAME. A front end that quietly accepted it would be reading a
        // language nobody wrote, and the register's own line about G-61 claims
        // that refusal, so something has to hold it.
        //
        // 934 SINCE G-18 CLOSED, THE SAME DAY. Five more, all in
        // crate::lowering, and every one of them about the loop rather than
        // about a front end: a loop that goes round passes the register
        // form's check, a body that reads what it writes later is still
        // refused, a register written only inside a loop is still refused
        // after it, a jump into the middle of a loop is refused, and the
        // stack form's loop is measured through its condition and its body.
        // The backwards-jump refusal that used to be asserted is gone with
        // the limit it described - a suite that keeps asserting a lifted
        // limit is asserting that finished work is absent.
        //
        // 940 SINCE THE SEVEN FRONT ENDS READ THEIR OWN SIGIL, 2026-12-03. Six
        // more, one per place the work landed: the shared lexer's line
        // continuation, Go's `:=`, Kotlin's and ArkTS's type annotation, Rust's
        // attribute and Java's annotation. The two attribute tests assert a
        // SPLIT rather than acceptance - the lint family is read because it
        // changes diagnostics this compiler does not emit, and every other
        // attribute is refused by name because it changes the program - and
        // Java's old assertion that `@` was not a character it read is gone
        // with the limit it described.
        //
        // AND A TEST THAT CANNOT BE ASKED ON THIS HOST FAILS SAYING SO.
        // Thirteen rows are comparisons against gcc, g++ or a real assembler,
        // and Windows has none: they fail with `UNASKED`, naming the tool and
        // pointing at tools/gaps.sh, which asks them beside the toolchain in
        // the distro. Not skipped and not passed - `Needs` above exists
        // because a silently skipped suite reads as a pass, and the same
        // argument holds one test at a time.
        // 952 SINCE THE SEVEN READ THE EVERYDAY OPERATORS, 2026-12-03.
        // Twelve more. Seven are one per front end, each asserting the
        // precedence of THAT language rather than a shared ladder, because no
        // two of the seven agree: Go's `|` groups with `+` and its `&` with
        // `*`, Swift puts `<<` above multiplication, Kotlin has no bitwise
        // operators at all and reads `and`, `or` and `shl` as infix functions
        // that bind tighter than a comparison, Java's `&` is looser than `==`
        // while Rust's and ArkTS's are tighter, and Python's `and` sits below
        // the comparisons. A single ladder would have been seven wrong
        // answers with one right one hidden among them.
        //
        // THE OTHER FIVE HOLD THE TWO LOWERED FORMS, which is where this
        // row's work actually was: four new operations each, and a short
        // circuit that only one of the two forms carries as an operation.
        // `Op::AndAlso` is structured, like `If` and `While`, because
        // short-circuiting IS control flow; the register form has no
        // equivalent and the three front ends that use it emit jumps, with
        // the destination written BEFORE the first jump so that
        // `RegisterProgram::check` - which refuses a register written only on
        // a path a jump can skip - accepts it. Two of the five assert the
        // same program with and without that leading write, so the guard is
        // shown refusing as well as accepting.
        //
        // AND SIX OF THE SEVEN FRONT ENDS' OLD LIMIT TESTS MOVED rather than
        // went: `!` is now read by Java, ArkTS, Kotlin and Python, so the
        // tests that named it foreign name a character that still is.
        // 953 SINCE THE SIX WRONG ANSWERS WERE FIXED, 2026-12-04. One more,
        // and the reason it is only one is the point: of the six rows closed
        // that day - G-49 to G-53 and G-56 - five are comparisons against
        // g++, gcc or the .NET runtime, and the first four of those cannot be
        // asked on Windows at all. They fail here as `UNASKED` and pass in
        // the distro, which is the arrangement this row's `Needs` describes.
        //
        // THE ONE THAT COULD BE ASKED FOR FREE NOW IS. G-56's own probe is
        // our answer against gcc's and there is no gcc here, so it failed as
        // `UNASKED` while the defect it describes - the comma operator
        // yielding an address where a value belongs - was visible in the
        // assembly with no toolchain involved: `cc -S` is the whole pipeline
        // except the assembler. A wrong answer that can be asked for nothing
        // should not wait for a distro, so `cc::tests` asks it.
        //
        // 954 SINCE THE FIVE CHEAP REFUSALS WERE WORKED THROUGH, 2026-12-04.
        // One more again, and the same reason runs through it: of G-15, G-44,
        // G-58, G-39 and G-20, four have questions that need a distro - a
        // real `make` to read our dependency rule, a real `gcc` to say how
        // many errors a file has, a JVM and a CPython to run a long branch.
        // The one that can be asked here is the shape of the rule itself,
        // which is what `include` either reads or mis-reads, so `cc::tests`
        // asks it: a backslash inside a path is Make's escape, and the rule
        // that carried one was read under a name no file has.
        //
        // 959 SINCE FOUR OF THE NINE PRINCIPLES ROWS CLOSED, 2026-12-04. Five
        // more: a cost model that separates a fixed cost from a per-byte one,
        // a peak-memory figure on both hosts, and a position query - and these
        // are rows cargo CAN ask, because none of them needs a toolchain. That
        // is the first batch in a while where the register and this suite
        // moved together.
        // STILL 959 AFTER THE 2026-12-04 EVENING BATCH, and that is worth
        // saying rather than leaving as an unchanged number. G-37, G-57 and
        // G-14 closed, and G-41 narrowed, with NO new case: every one of them
        // already had a failing test in `src/missing/` asking the right
        // question, so what changed is that three of those tests now pass and
        // each of them got STRICTER on the way through. G-37's asks for both
        // of the control's warnings and for silence on the two the control
        // declines to give; G-14's asks both forms an event is written in;
        // G-41's list still holds `libm.so`, because a path that is not there
        // is refused for being a missing file rather than for being an input
        // too many, which is the right refusal. A row that closes without the
        // suite growing is the suite having been right in advance.
        //
        // 960 SINCE ONE MORE WAS ADDED, on 2026-12-05, and it is a REFUSAL
        // rather than a claim: C++ aggregate initialisation landed - `S s{3,
        // 4}` on a class with no constructor, which used to be refused as "no
        // constructor of `S` takes 2 argument(s)" and blamed the program for
        // the one thing it did not do - and it goes as far as a scalar tail. A
        // member the brace does not reach and that is a CLASS would have to be
        // value-initialised, which is not done, so `cxx::mod`'s register
        // gained an entry and that entry needs a case proving a program can
        // still reach it. The number moving without a reason beside it is how
        // a suite quietly loses questions.
        //
        // 967 SINCE G-31 CLOSED, on 2026-12-05, and SEVEN of the eight new
        // cases are refusals. That is the shape of a row closing honestly:
        // lambdas and multiple inheritance both landed, and what is left of
        // each is narrow and named - a capture of `this`, an init-capture, a
        // capture pack, an array captured by copy, a lambda returning a
        // lambda, a polymorphic base written after a plain one, and one
        // function overriding virtuals in two bases. Each needs a case
        // proving a program still reaches its message, because a refusal that
        // stops firing tells the next reader their correct program is wrong.
        // The eighth replaced `multiple_inheritance_is_refused`, which could
        // no longer be true of a compiler that implements it.
        //
        // 978 SINCE G-32 CLOSED, on 2026-12-05, and these eleven are the
        // other shape: four of them guard a WRONG ANSWER that the row's work
        // uncovered rather than a refusal. `int p = 3, q = 4;` declared
        // neither name; a base class's field was invisible by its own name
        // inside a derived method; `override` was parsed and dropped, so
        // `B b = new D(); b.V()` ran B's body; and a class's base list was
        // parsed and dropped entirely. Each of those compiled and ran before,
        // which is why a case for it is worth more than one for a message.
        // Three are refusals that have to keep firing - a brace initialiser
        // without an array type, a LINQ selector, two base classes - and one
        // names the `using System.Linq;` a missing extension method needs,
        // because "not a member" sent the reader to look at the array.
        //
        // 981 SINCE G-45 CLOSED, later the same day, and the three are all in
        // `crate::classfile`: a `full_frame`'s offset_delta is its own offset
        // the first time and the gap MINUS ONE after it, a trailing undefined
        // local is left off rather than written as `top`, and a reference in a
        // frame names a class that is in the constant pool. Each of those
        // writes a table the JVM LOADS when it is wrong - the verifier reads
        // the frame it was given and refuses the method for a state it was
        // told about, so the message names a slot and not the mistake.
        //
        // 987 SINCE G-36 CLOSED on 2026-12-05, and all six are in
        // `crate::cc::dwarf`: a DIE's values are the forms its abbreviation
        // declares, every `ref4` points at the start of a DIE and not into
        // the middle of one, a signed LEB's computed length is the length it
        // encodes to, an array's bound is its last index and not its length,
        // a struct that points at itself terminates, and a rendered unit has
        // the four sections and the whole abbreviation table. The first of
        // those is the failure the module exists to make impossible: a DIE
        // whose shape disagrees with its abbreviation produces a section that
        // READS, which `readelf` prints without complaint, and describes
        // something else.
        //
        // AND 1000 SINCE G-21 CLOSED the same day, which is thirteen more
        // across six modules: the stack form refuses a `try` over a live
        // operand and insists both of its lists balance, `crate::jvm` writes
        // the exception table entry and the frame at the handler and no
        // `return` after an `athrow`, `crate::pycode`'s exception-table
        // varint reproduces the bytes a real compile wrote, `crate::arkbc`
        // refuses the arithmetic kind by name on a machine that has no such
        // fault, and each of the four front ends is held to its OWN
        // language's clause - `catch (Exception e)` accepted in Python and
        // refused on the JVM, which is right both times.
        //
        // AND 1008 SINCE G-42 CLOSED on 2026-12-05, which is eight more in
        // crate::coff: the marker a short-import member carries is its SECOND
        // sixteen-bit word, an ordinal import and a data import are read as
        // what they are, the lookup table and the address table are built
        // from ONE order because the loader walks them in step, an ordinal
        // cell has the top bit set and puts no name in the image, an object
        // calling into a DLL gets a six-byte thunk whose displacement reaches
        // its slot, a data import called by its own name is refused, a line of
        // nothing but libraries is not a link, and `.idata` makes three
        // sections - exactly one 0x200 block of headers, with nothing spare.
        //
        // AND A 1009TH, WHICH EIGHT ROWS OF tools/gaps.sh PAID FOR OVER TWO
        // RUNS: whether a PE link is in play is read from the OBJECTS, and an
        // ELF link from a Windows process still goes to the toolchain.
        // Forking on the host alone opened seven closed rows - the Windows
        // binary cross-compiles through a distro's assembler, so it handed
        // ELF objects to the PE writer and they answered `machine 0x457f`,
        // which is an ELF magic read as a COFF machine field. Forking on the
        // format alone opened one, because `OwnLinker` opens the platform's
        // startup files itself and from Windows those are across the
        // boundary: `libm.so.6: The system cannot find the path specified`.
        // AND EIGHTEEN MORE FOR THE ASSEMBLER ITSELF, which is 1027. Eleven are
        // the measurements that do not need a control on the PATH: that a
        // branch close by is two bytes and a distant one five, that relaxing
        // one branch is what lets the next one relax, that the direction of
        // an SSE move is a whole byte of opcode, that the prefix telling four
        // identical opcodes apart IS the precision, that a prefix on a line of
        // its own binds to the instruction under it, that two instructions on
        // one line are both encoded, that the object says ET_REL and x86-64
        // and has no entry point, that a name nothing defines goes in
        // undefined, that a rip-relative reference leaves zeros and an addend
        // of minus four, that a mnemonic, a register and a directive outside
        // the set are each refused BY NAME, and that a value too wide for
        // four bytes takes the ten-byte load without being told to.
        //
        // FOUR THAT THE CONTROL'S BYTES FOUND AND NOTHING ELSE WOULD HAVE:
        // `movq` is two instructions and the registers decide which,
        // a call to a GLOBAL in this same section keeps its relocation, the
        // operand-size prefix comes before `lock` and not after it, and a
        // pc-relative reference to a local label is resolved here. Every one
        // of the four was a program that RAN.
        //
        // AND THREE MORE THAT ONLY RUNNING THE PROGRAM FOUND, which is 1027:
        // `.bss` was left out of every object because its bytes are empty by
        // definition, so a `static int m[4096]` had no storage and its symbol
        // fell into `.text` - bench2 SEGFAULTED with a `.text` byte-identical
        // to the control's; the `.bss` header then said size zero for the
        // same reason; `.loc` and `.file` were refused, which took a closed
        // row (G-36) from `gdb` stopping at dbg.c:15 to `cc -c -g refused the
        // program`; and a difference of two labels is a constant this has to
        // work out, because the format cannot ask the linker to subtract.
        //
        // AND NINE MORE WITH G-17, WHICH IS 1036 - the register allocator,
        // and four of the nine are assembler cases the allocator's output
        // needed. FOUR ON THE ASSEMBLER: a relocation suffix names the
        // relocation and is not part of the symbol (`@PLT` had survived only
        // because GNU ld strips it back off as a courtesy, and `@GOTPCREL`
        // failed four `check.sh` cases outright), a suffix outside the set is
        // refused BY NAME, the stack note is written even though it has no
        // bytes (its absence is what gives a program an executable stack),
        // and a widening with a REGISTER source is a different encoding from
        // one with a memory source - a form this compiler had never emitted
        // until locals lived in registers.
        //
        // FIVE ON THE ALLOCATOR: a local whose address is never taken lives
        // in a register, one whose address IS taken keeps its frame slot, an
        // odd number of saves is padded at BOTH ends (the epilogue's half was
        // missing and 120 of the 423 `check.sh` cases segfaulted, because
        // `ret` took the pad for the return address), a function containing
        // inline assembly promotes nothing, and a stack-passed parameter is
        // found past the saved registers rather than at a constant 16 - the
        // last of which fifteen `check.sh` cases caught by reading the word
        // next to the one they wanted and returning a plausible wrong number.
        //
        // AND THREE MORE FOR THE FRAME INFORMATION, WHICH IS 1039. G-17's
        // prologue is what exposed it: the `.cfi_` directives this compiler
        // writes in EVERY function were read and DROPPED by our own
        // assembler, so no `.eh_frame` was written and an unwinder had
        // nothing to walk. gdb coped by assuming the CFA is `%rbp + 16`,
        // which held for every prologue this compiler had ever written -
        // and the moment one saved a register before `push %rbp`, gdb read
        // a `double` as the return address and printed a struct out of the
        // wrong slots. The three are: the directives become the frame
        // description the control writes, byte for byte; a frame is
        // relocated against the SECTION rather than the interposable global
        // name of the function it describes; and a function that can catch
        // names its personality and its exception table in the frame.
        //
        // 1,084 ON 2026-12-06, counted from the run rather than carried
        // forward: 1,055 passed and 29 failed, and every one of the 29 is a
        // `missing::` row - eleven of them rows that are open, eighteen of
        // them rows the shell suite closes but the in-process test cannot,
        // because linking an ELF needs the host's startup files across the
        // WSL boundary.
        cases: 1084,
    },
    // EVERY GAP THIS COMPILER HAS, AS ONE QUESTION EACH.
    //
    // docs/GAPS.md was prose, and prose about a gap goes stale in both
    // directions - a gap that was fixed merely looks pessimistic, while a
    // gap that came back is not on the page at all. So the gaps are a
    // register in src/gaps.rs, this suite asks every row of it, and three
    // tests there hold the register, the page and the suite to each other.
    //
    // IT IS RED BY THE NUMBER OF OPEN GAPS, from its first run, the same way
    // `calculator` was red by ten and `emitter` by seven. A gate written
    // before the work is supposed to say so, and a green run of this one
    // means the list is empty.
    //
    // POSIX-TOOLCHAIN, because half of these probes ask our compiler about
    // somebody else's headers - libuv's, libstdc++'s - and the other half
    // RUN what they built, in five languages that end in an ELF and four
    // that end in a virtual machine.
    Harness {
        name: "gaps",
        runs: "tools/gaps.sh",
        asks: "every gap in docs/GAPS.md, asked as a command, so that a gap closing is an answer changing",
        needs: Needs::PosixToolchain,
        cases: crate::gaps::GAPS.len(),
    },
    // A SUITE NOBODY HERE WROTE, which is the one thing no other row in this
    // table is. Every count above is this tree agreeing with questions this
    // tree thought to ask; three rows compile files other people wrote, and
    // compiling somebody else's source is not running somebody else's SUITE -
    // the pass or fail there is still ours to declare. libuv's suite brings
    // its own verdict: 189 test sources, a TAP plan of its own, and a runner
    // written by other people over a library of 36 more C files, all of it in
    // the reference corpus already so nothing is downloaded.
    //
    // TWO QUESTIONS, AND BOTH OF THEM ARE ABOUT THE CONTROL. The control
    // builds and runs the same suite with the same flags in the same run, and
    // its own number is NOT zero: on this machine 52 of its 545 cases fail on
    // a pipe bind over DrvFs, udp binds and /proc readings, which are the
    // host's limits and not a compiler's. A gate demanding zero would be a
    // gate nothing passes and would say nothing about us. So the two
    // questions are: every file the control compiled, we compile; every case
    // the control passed, we pass.
    //
    // POSIX-TOOLCHAIN AND A NATIVE BUILD BOTH. libuv on a POSIX host is POSIX
    // source, and `tools/native.sh` says why an ELF link from a Windows
    // process would make this suite a measurement of gcc.
    Harness {
        name: "outside",
        runs: "tools/outside.sh",
        asks: "libuv's own test suite, built and run by this compiler, against the control's own result on the same machine",
        needs: Needs::PosixToolchain,
        cases: 2,
    },
    Harness {
        name: "collection",
        runs: "tools/collection.sh",
        asks: "every file of the frozen Collection: keyed, or refused with a named cause",
        needs: Needs::OurBinary,
        // 110 SINCE THE TEN CALCULATORS JOINED THE COLLECTION. This suite
        // walks every file under collection/, so adding
        // collection/calculator/ added ten questions - and the runner caught
        // the gap rather than absorbing it, which is what the count is for.
        //
        // The ten are not duplicates of the per-language files already here:
        // those are one declaration each, for the scanner to publish a
        // surface from. These are whole programs with four operators and five
        // statements, which is a different question about the same language.
        cases: 110,
    },
    Harness {
        name: "ten",
        runs: "tools/ten.sh",
        asks: "ten languages, three questions each, through the CLI rather than in process",
        needs: Needs::OurBinary,
        cases: 30,
    },
    Harness {
        name: "scanner",
        runs: "tools/scanner.sh",
        asks: "ten languages, seven change patterns each, against the text scanner",
        needs: Needs::OurBinary,
        cases: 67,
    },
    Harness {
        name: "replay",
        runs: "tools/replay.sh",
        asks: "a constructed history per language, replayed commit by commit against known verdicts",
        needs: Needs::Programs(&["git"]),
        cases: 124,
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
        cases: 34,
    },
    Harness {
        name: "check",
        runs: "src/cc/check.sh",
        asks: "C programs compiled AND RUN, against what the control compiler does with them",
        needs: Needs::PosixToolchain,
        // 450 SINCE libuv'S OWN SUITE WAS RUN. Three of these cases are
        // three defects it found that 447 programs written here never did:
        // a non-ASCII byte in a string literal written twice, the character
        // constant that moved when that was fixed, and a tentative
        // definition after an `extern` declaration emitting nothing.
        cases: 450,
    },
    Harness {
        name: "check-aarch64",
        runs: "src/cc/check64.sh",
        asks: "the same C programs compiled by the OTHER code generator, assembled and linked by the cross toolchain, and RUN under qemu against aarch64-linux-gnu-gcc",
        // THE SAME REQUIREMENT AS `check` AND NOT A LIGHTER ONE, which is
        // what this variant buys and the reason it is not `OwnCheck`. This
        // suite reaches our binary the same way, through the same crossing,
        // and `tools/all.sh` hands a `posix-toolchain` row the `L` and `W`
        // the script reads - an `own-check` row is invoked with `BIN` and
        // `WORK` instead, so declaring the lighter requirement would have run
        // the suite with no binary to test and no work directory to test it
        // in. TWO THINGS MORE THAN `check` NEEDS, and they are the suite's
        // own to check: a compiler for an architecture this machine is not,
        // and an emulator to run what it builds. `src/cc/check.sh` aborts
        // naming whichever is missing, so the row goes RED with the name in
        // its log rather than UNASKED - which is the right colour, because a
        // requirement nobody installed is not a question nobody asked.
        needs: Needs::PosixToolchain,
        // FEWER THAN THE x86-64 ROW ASKS, and the difference is the CONTROL
        // rather than this compiler: `check` and `reject` both SKIP a case
        // the control disagrees with the premise of, and a cross `gcc`
        // rejects a handful the host one accepts. A skipped case measures
        // nothing, so it is not in `asked` - which is why this number is not
        // 450 and must not be written as though it were.
        cases: 436,
    },
    Harness {
        name: "classifier",
        runs: "tools/compiler.sh --self-test",
        asks: "the refusal classifier, over two files whose answers are known, in both directions",
        needs: Needs::ControlCompiler,
        cases: 3,
    },
    Harness {
        name: "front-end",
        runs: "tools/compiler.sh",
        asks: "how much of a real C tree the front end reads, and what stopped the rest",
        needs: Needs::ControlCompiler,
        cases: 331,
    },
    Harness {
        name: "sweep",
        runs: "src/cc/sweep.sh",
        asks: "every unit of a real tree parsed, with the failure causes grouped and counted",
        needs: Needs::PosixToolchain,
        cases: 62,
    },
    Harness {
        name: "sweep-obj",
        runs: "src/cc/sweep-obj.sh",
        asks: "every unit of a real tree compiled to an object, with the causes grouped",
        needs: Needs::PosixToolchain,
        cases: 62,
    },
    // THE THREE THAT ASK WHAT THE PRODUCT CLAIMS.
    //
    // Everything above this asks whether a part works: whether a surface
    // moves when it should, whether an object is byte-identical, whether a
    // refusal belongs to the tree or to us. All of it is necessary and none
    // of it is the claim. Asked "are all the tests green" this register
    // answered yes - 1783 of 1783 - and asked "so do we have a product" the
    // answer was no, because not one of those questions was about detecting a
    // withheld capability, freeing one, or costing less than the tool people
    // use today. A suite can be total over its scripts and silent about its
    // subject, and that is what these three close.
    Harness {
        name: "hostages",
        runs: "tools/hostages.sh",
        asks: "whether the hostage detector fires when a limit is really in force, and stays quiet when none is",
        needs: Needs::OwnCheck(
            "a Windows host. Two of the five limits can only be applied when a \
process is created - an affinity mask and a priority class - which `start` does; the \
other three the binary imposes on itself through a job object or a per-process state. \
On Linux the equivalents are a cgroup's, and a process cannot put itself into one \
without writing files that belong to the machine, so the route there is a harness \
that creates the cgroup and launches the binary inside it",
        ),
        cases: 15,
    },
    Harness {
        name: "freed",
        runs: "tools/freed.sh",
        asks: "whether the lift frees what is ours, refuses what is not, reaches a child, and is worth something measured",
        needs: Needs::OwnCheck(
            "the same Windows host as `hostages`, and for the same reason: a lift \
can only be proved against a restriction, and the restriction has to be applied from \
outside the process for two of the three rows",
        ),
        cases: 10,
    },
    Harness {
        name: "efficiency",
        runs: "tools/efficiency.sh",
        asks: "ten languages: is the same work cheaper through this tree than through the tool people use today",
        needs: Needs::Programs(&["dotnet"]),
        cases: 10,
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
        path: "tools/lock.sh",
        is_not_a_suite_because: "the run lock - how it is taken, and the three proofs that let a dead owner's lock be cleared without ever clearing a live one. Sourced by tools/all.sh, which takes the lock, and by tools/lock-check.sh, which asks whether each proof holds: one definition, so the gate cannot pass a copy of the reasoning while the runner runs a different one",
    },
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
        path: "tools/toolchains.sh",
        is_not_a_suite_because: "the six declared toolchains and how to invoke each \
one, sourced by declared.sh which asks whether their verdicts are right and by \
efficiency.sh which asks what they cost - one table, two harnesses, for the same \
reason patterns.sh is one table",
    },
    Helper {
        path: "tools/native.sh",
        is_not_a_suite_because: "the path of a Linux-native build of this compiler, or nothing - and it deliberately does not MAKE one: crate::linker sends an ELF link to our own linker on a Linux host and to the toolchain from anywhere else, so a row about our linker asked through the Windows binary is answered by gcc. It finds the binary that can answer and prints the one command that makes one when there is none",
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
        path: "tools/arkhost.sh",
        is_not_a_suite_because: "it BUILDS a runtime the arkts row borrows. The OpenHarmony SDK ships the Ark virtual machine as a shared library and no program that runs an `.abc`, so this compiles the twenty-line host that drives it - scaffolding beside `java` and `dotnet`, not a question about our output",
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
    /// How many questions a green run asks.
    pub fn cases(&self) -> usize {
        self.cases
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

/// The text of the branch `run_row` in tools/all.sh takes for one row's
/// declared needs. Its own `case`, and not the one in `missing_for`: both
/// switch on the same keywords and that one comes first in the file.
#[cfg(test)]
fn run_row_branch(runner: &str, needs: &str) -> String {
    let start = runner
        .find("run_row() {")
        .expect("tools/all.sh defines run_row");
    let body = &runner[start..];
    let body = &body[..body.find("\nmapfile").unwrap_or(body.len())];

    // A keyword with no branch of its own falls through to `*)`, which is
    // where every suite that needs nothing but our binary is run.
    let head = format!("\n    {needs})");
    let head = if body.contains(&head) {
        head
    } else {
        "\n    *)".to_string()
    };
    let at = body.find(&head).expect("run_row has a branch for every row");
    let rest = &body[at + head.len()..];
    rest[..rest.find("\n      ;;").unwrap_or(rest.len())].to_string()
}

/// THE RUNNER CHOOSES A BINARY, CHECKS IT IS EXECUTABLE, AND TWO SUITES NEVER
/// RECEIVED IT.
///
/// MEASURED on this Windows host before this test existed: `layer` and
/// `emitter` failed 10 of 10 while twelve suites were green, and neither
/// failure was about compiling anything. tools/emitter.sh printed `line 69:
/// /c/Users/user/librarian-target/release/librarian: No such file or
/// directory` for all ten of its rows; tools/layer.sh printed `gcc: command
/// not found` nine times before it got that far. Both read `$L` and `$W`, and
/// the branch of `run_row` their declaration routes them down sets `BIN` and
/// `WORK`. So those twenty rows tested the default in their own first lines -
/// a path in a home directory on another operating system - and the run read
/// as our last step being broken in ten languages.
///
/// THE TWO SPELLINGS ARE BOTH DELIBERATE. A suite that runs in the distro
/// beside a POSIX toolchain is handed `L` and `W`, because `L` is where
/// tools/librarian-via-windows.sh goes; a suite that runs on the host is
/// handed `BIN` and `WORK`. Three suites in src/cc take the first pair and
/// nine in tools take the second. Nothing held the runner and the scripts to
/// one spelling per row, and a mismatch costs a suite every question it asks
/// while looking exactly like a product that does not work.
///
/// SO THIS READS THE RUNNER RATHER THAN RESTATING IT. It finds the branch
/// `run_row` takes for the row's declared needs and asks whether that branch
/// sets the name the script reads. The convention written out again here would
/// be a second copy of it, which is the defect this whole file exists to
/// prevent.
#[test]
fn every_suite_takes_its_binary_and_its_work_directory_from_the_runner() {
    let root = repo_root();
    let runner =
        std::fs::read_to_string(root.join("tools/all.sh")).expect("the runner is readable");

    for h in HARNESSES {
        let Some(script) = h.script() else { continue };
        let text = std::fs::read_to_string(root.join(script)).expect("the script is readable");
        let needs = h.needs.tsv();
        let branch = run_row_branch(&runner, &needs);

        for (what, spellings) in [
            ("our binary", ["L", "BIN"]),
            ("its work directory", ["W", "WORK"]),
        ] {
            let reads: Vec<&str> = spellings
                .iter()
                .copied()
                .filter(|n| text.contains(&format!("{n}=${{{n}:-")))
                .collect();
            assert_eq!(
                reads.len(),
                1,
                "{script} takes {what} from {reads:?}; every suite takes it from exactly \
one of {spellings:?}, with a default, so that the runner has one name to hand it"
            );
            let name = reads[0];
            assert!(
                branch.contains(&format!("{name}=")),
                "{script} takes {what} from ${name}, and the `{needs}` branch of run_row in \
tools/all.sh - the branch this row's needs select - never sets {name}. The suite falls \
back to its own default and tests that instead, which is how a suite reports every row \
red without ever receiving the thing under test"
            );
        }
    }
}

/// AND THE CROSSING TAKES A BINARY TOO, WITH A DEFAULT NOBODY CHOSE.
///
/// A suite that runs in the distro is handed `L=tools/librarian-via-windows.sh`,
/// and that script reads `WIN_BIN` with a default of
/// `target/release/librarian.exe`. The runner, meanwhile, has already chosen a
/// binary: it looks for release, falls back to debug, and refuses to run at all
/// if neither is executable. It then told the crossing nothing, so what three
/// suites tested was whichever release build happened to be on the disk.
///
/// MEASURED, on the commit that added this test: six source files were newer
/// than `target/release/librarian.exe` - src/linker.rs, src/emitter.rs,
/// src/cc/driver.rs and src/cxx/driver.rs among them - and that binary was
/// built ten hours before the commit that changed all four. `check`, `sweep`
/// and `sweep-obj` had just reported 518 green questions about code that was
/// not in the tree any more.
///
/// A suite reporting on a binary nobody pointed it at is the same defect as a
/// suite reporting on no binary at all, and it is harder to see: the first
/// fails every row, and this one passes.
#[test]
fn the_crossing_is_handed_the_binary_the_runner_chose() {
    let root = repo_root();
    let runner =
        std::fs::read_to_string(root.join("tools/all.sh")).expect("the runner is readable");
    let crossing = std::fs::read_to_string(root.join("tools/librarian-via-windows.sh"))
        .expect("the crossing is readable");

    assert!(
        crossing.contains("WIN_BIN=${WIN_BIN:-"),
        "tools/librarian-via-windows.sh no longer takes the binary from $WIN_BIN; this \
test is about the runner agreeing with it, so teach it the new name"
    );
    let branch = run_row_branch(&runner, "posix-toolchain");
    assert!(
        branch.contains("WIN_BIN="),
        "the `posix-toolchain` branch of run_row in tools/all.sh never sets WIN_BIN, so \
tools/librarian-via-windows.sh falls back to its own default and the suite reports on a \
binary the runner did not choose and did not check"
    );
}

/// AND IT HANDED THE PLATFORM TOOLS TO TWO SUBCOMMANDS OUT OF THE SET THAT
/// SPAWN THEM.
///
/// MEASURED, with the two rows finally routed to the distro: `emitter` asked
/// all 10 of its questions and failed 5 - c, c++, rust, swift and go, each one
/// `could not run `as`: program not found` - while the five rows that end in a
/// container passed against real runtimes. The crossing generates the wrappers
/// that hand assembling and linking back to the distro, and then injected them
/// as `--assembler` and `--linker` only when the subcommand was `cc` or `cxx`.
/// `librarian emit` assembles and links as well, so five rows reached machine
/// code with no assembler to send it to.
///
/// A LIST OF SUBCOMMANDS IS THE WRONG SHAPE FOR A TOOLCHAIN. [`crate::linker`]
/// takes every platform tool from a named environment variable, and an exported
/// name is ambient for every subcommand - including the ones written after the
/// crossing was. So the crossing exports those names, and this test reads them
/// from the Rust rather than spelling them again: renaming one fails here
/// instead of quietly costing a suite five rows.
///
/// AND AN EXPORT ALONE DOES NOT CROSS THAT BOUNDARY, which is why this test
/// asks for two things and the first version of it asked for one. It passed,
/// and the five rows failed exactly as before. MEASURED, in the distro:
/// `export PROBE=reached; cmd.exe /c "echo %PROBE%"` prints `%PROBE%`. WSL
/// hands a variable to a Windows process only when `WSLENV` names it, so a
/// tool exported and not listed there is a tool the binary never hears about -
/// and a test satisfied by the export alone is a test that agrees with a
/// mechanism that does not work.
#[test]
fn the_crossing_names_every_platform_tool_the_linker_reads() {
    let crossing = std::fs::read_to_string(repo_root().join("tools/librarian-via-windows.sh"))
        .expect("the crossing is readable");
    let shared: String = crossing
        .lines()
        .filter(|l| l.trim_start().starts_with("export WSLENV="))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        !shared.is_empty(),
        "tools/librarian-via-windows.sh sets no WSLENV, so nothing it exports reaches \
the Windows binary it runs"
    );
    for (what, var) in [
        ("an assembler", crate::linker::AS_ENV),
        ("a C linker", crate::linker::CC_ENV),
        ("a C++ linker", crate::linker::CXX_ENV),
    ] {
        assert!(
            crossing.contains(&format!("export {var}=")),
            "tools/librarian-via-windows.sh never exports {var}, so a suite running in \
the distro has {what} for whichever subcommands that script happens to name, and none \
for the rest"
        );
        assert!(
            shared.contains(var),
            "tools/librarian-via-windows.sh exports {var} and does not name it in \
WSLENV, so {what} is set in the distro and absent in the Windows process that spawns it"
        );
    }
}

/// AND THE INSIDE OF A LINKER SCRIPT IS NOT THE CROSSING'S TO TRANSLATE.
///
/// It rewrites every absolute path on the command line, and the paths that
/// cost the last five rows were not on the command line: Ubuntu's `libm.a` is
/// a script naming `/usr/lib/x86_64-linux-gnu/libm-2.39.a`, and nothing knows
/// that name until [`crate::elf`] reads the script. So the linker resolves such
/// a path against a declared root, the crossing is what declares it, and both
/// halves are needed - with the root unset the link stops at `The system cannot
/// find the path specified` on a file that is sitting there.
#[test]
fn the_crossing_declares_the_root_the_linker_resolves_against() {
    let crossing = std::fs::read_to_string(repo_root().join("tools/librarian-via-windows.sh"))
        .expect("the crossing is readable");
    let var = crate::elf::ROOT_ENV;
    assert!(
        crossing.contains(&format!("export {var}=")),
        "tools/librarian-via-windows.sh declares no {var}, so a path named inside a \
linker script is looked for on the one host that cannot have it"
    );
    let shared: String = crossing
        .lines()
        .filter(|l| l.trim_start().starts_with("export WSLENV="))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        shared.contains(var),
        "{var} is exported and not named in WSLENV, so the binary never receives it"
    );
}

/// THE CARGO ROW HAS TO DECLARE THE ASSEMBLER, AND IT DECLARED ONLY CARGO.
///
/// MEASURED, both ways, on the same commit. On this Windows host the suite
/// reads 784 of 789 and the five failures all say `could not run \`as\`:
/// program not found`. In Ubuntu 24.04 with GNU as 2.42 on PATH the same
/// commit reads 789 of 789.
///
/// Five of these cases run our machine-code encoder end to end, and that
/// encoder produces assembly TEXT - turning it into an object is `as`, a
/// platform tool `crate::linker::assemble` spawns. So an assembler is a
/// precondition of this suite exactly as much as cargo is, and the row said
/// only cargo.
///
/// WHAT THAT COST IS THE POINT. `Needs` exists so a suite states its
/// preconditions instead of failing mysteriously, and `missing_for` in
/// tools/all.sh reads them. With the assembler undeclared, a host without one
/// got five red rows and no register anywhere said why - so the reason was
/// written into prose twice and into two commit messages instead, which is
/// the undeclared gap this type was added to stop.
///
/// AND THAT CLAIM WAS WRONG WHEN IT WAS WRITTEN. This said the row still
/// runs where there is no assembler, because `run_row` reaches cargo before
/// it consults the needs. It does not: tools/all.sh calls `missing_for` in
/// the loop BEFORE it calls `run_row`, so declaring the assembler turned a
/// row that answered 786 questions into a row marked UNASKED that answers
/// none. Measured by running it: `ONLY=cargo bash tools/all.sh` printed
/// `cargo UNASKED - 791  as (not on PATH)`.
///
/// So the declaration had to be made true rather than softened. tools/all.sh
/// now CHOOSES the assembler and linker it will spawn - the host's, or a
/// clang targeting Linux against the sysroot copy, probed before it is
/// trusted - and `missing_for` asks whether that chosen program can run
/// instead of whether `/usr/bin/as` exists. The row declares what it needs,
/// the runner provides it where it can, and a host where neither is possible
/// is still UNASKED with the gap named.
#[test]
fn the_cargo_row_declares_the_assembler_its_machine_code_cases_spawn() {
    let cargo = HARNESSES
        .iter()
        .find(|h| h.name == "cargo")
        .expect("the cargo row");
    let Needs::Programs(p) = &cargo.needs else {
        panic!("the cargo row names the programs it needs");
    };
    assert!(p.contains(&"cargo"), "{p:?}");
    assert!(
        p.contains(&"as"),
        "five of these cases hand assembly to `as` and the row does not say \
so, which is how a host without one reads 784 of 789 with no stated cause: \
{p:?}"
    );

    // AND THE REASON IS LIVE RATHER THAN HISTORICAL. If nothing in this tree
    // emitted machine code, no case would spawn an assembler and this
    // declaration would be cargo-cult. The machine-code class is what makes
    // it true, so the test reads it rather than trusting the comment above.
    assert!(
        crate::emitter::ENCODINGS
            .iter()
            .any(|e| e.tag == "machine" && e.implemented),
        "nothing emits machine code, so `as` would not be a precondition"
    );
}

#[test]
fn every_row_is_a_gate_and_the_runner_needs_no_switch_to_reach_one() {
    // THE SHAPE THAT MADE A FALSE GREEN POSSIBLE, ASSERTED AWAY.
    //
    // Three rows used to be reports: no exit status anybody read, no number
    // that meant green, named at the end of a run with a sentence saying the
    // run claimed nothing about them. They were also the only harnesses
    // pointed at somebody else's code, and they held two real failures. So the
    // tree could print every suite green while the compiler could not build
    // real C.
    //
    // Every row is a gate now, which means the runner reaches all of them with
    // no switch and no second code path - and a REPORTS=1 flag would be
    // exactly the hole this closed, so its absence is asserted too.
    let runner = std::fs::read_to_string("tools/all.sh").expect("tools/all.sh");
    assert!(
        !runner.contains("REPORTS"),
        "the runner has a switch for rows it does not gate, and there are none"
    );
    for h in HARNESSES {
        assert!(
            h.cases > 0,
            "{} is in the register with no number, so nothing it finds can fail a run",
            h.name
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
        assert!(
            h.cases > 0,
            "{} asks nothing; a suite with no questions is not a finish line, and \
`no number means green here` is how two real failures stayed out of the count",
            h.name
        );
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
