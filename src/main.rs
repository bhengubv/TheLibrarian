//! librarian - measures how much of a build is work that did not need to happen.
//!
//! `replay` walks the real history of a real repository. For each commit that
//! touched a project it builds that project and records two hashes: the
//! interface artifact, which is what dependents can see, and the implementation
//! artifact, which is everything.
//!
//! A commit where the implementation changed but the interface did not is a
//! commit whose dependents were rebuilt for nothing. Counting those is the
//! whole point. If the count is low, the central claim of this project is false
//! and we should find that out now.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

// THE CHAIN, BOTTOM UP: from the processor backwards, which is the order it
// was built in and the order it has to be read in. Each hands its output to
// the one above it, and `elf` is the only one of them nothing else in this
// list depends on, because it is where the chain meets the machine. The
// other modules here are alphabetical; these eight are not a set anybody
// can reorder without saying why.
mod asm;
mod elf;
mod ehframe;
mod x64;
mod coff;
mod macho;
mod goobj;
mod gowrite;
mod gox64;
mod gobuiltins;
mod gopcln;
mod golink;
mod golayout;
mod gomodule;
mod goblocks;
mod gogcprog;
mod goimage;
mod linker;
mod abc;
mod arkbc;
mod packager;
mod emitter;
mod lowering;
mod binder;
mod parser;
mod lexer;
mod access;
mod assessments;
mod benchmarking;
mod build;
mod cc;
mod catalogue;
mod cs;
mod cxx;
mod declared;
mod dictionary;
mod citations;
mod gaps;
mod grammars;
/// A failing test per gap. Test-only: see src/missing/mod.rs.
#[cfg(test)]
mod missing;
mod gpu;
mod harnesses;
mod identity;
mod interface;
mod json;
mod libclang;
mod marginalia;
mod native;
mod normalise;
// The container formats `packager` writes itself.
mod tokens;
mod arkts;
mod python;
mod go;
mod rustfe;
mod swift;
mod classfile;
mod java;
mod jvm;
mod kotlin;
mod pyc;
mod pycode;
mod reading;
mod report;
mod scan;
mod cost;
mod memory;
mod query;
mod schedule;
mod surface;
mod units;

use identity::hash_file;
use report::{Outcome, Replay, Row};

const USAGE: &str = "\
librarian build <path-to-csproj> [--catalogue <dir>]

  Build a project and everything it cites, or recognise what has already been
  built and take it from the shelf. The catalogue persists between runs.

  Projects are visited dependencies first, and each one keys on the interface
  its dependencies publish rather than on their artifacts. A dependency that
  was rebuilt without changing its public surface therefore leaves its
  dependents recognised: the rebuild stops at the boundary.

librarian explain <path-to-csproj>

  Print the canonical stream this project's identity is computed from, and the
  identity itself. For when something was recognised, or was not, and you need
  to see why.

librarian measure <path-to-csproj> [--runs N] [--catalogue <dir>]

  Measure compiling this project against recognising it, N runs each, and
  report the distribution rather than a mean. Default 5 runs.

  Also answers principle 9: whether consulting the shelf costs less than the
  work it avoids, and what a build that recognises nothing pays for our
  bookkeeping. PASS or FAIL, with the numbers.

librarian unit <source.c>... [--scheme closure|preprocessed|declarations|both]
               [--root <dir>] [--explain] [--cost] [--runs N]
               [--derive ast-json|libclang] [--catalogue <dir>]
               -- <cc> [flags...]

  Compute the identity of one or more C translation units, under either of the
  two answers to \"what does this unit read\":

    closure       the source plus every project header the compiler says it
                  opens. Conservative: a change anywhere in a header moves
                  every includer's key.
    preprocessed  what the preprocessor actually produced. Exact, and it costs
                  a preprocessor run to find out.
    declarations  interface extraction: each project header declaration keyed
                  on its own subtree of the compiler's AST, and this unit
                  keyed on only the ones it uses. The only scheme that can
                  ignore a declaration nobody calls. --root says where the
                  project ends and the toolchain's own headers begin.

  A declaration-level key costs a compiler process to derive, so it is also
  remembered against a cheap fingerprint of the bytes it came from: the
  compiler is asked only when those bytes move. --fresh bypasses that and
  always asks, which is what a determinism check has to do.

  --derive  which parser answers \"what does this unit use\". `librarian routes`
          lists them and this command takes the names from that enum rather
          than keeping a list. Default ast-json, which is what this command
          asked whatever anybody wanted until now - and this command is the
          only place `published_consistently` runs, the gate that asks whether
          a header's published surface is the same no matter which unit the
          compiler was asked about. So the libclang route - the one measured
          UNDER the bar, and the one carrying the C row's figure - had never
          been through it.

          own-parse is refused here and says so: it keys a unit by what it
          reads and renders no published surface, so there is nothing for the
          gate to compare. `librarian build-c --derive own-parse` is where
          that route is used.

  Everything the compiler needs is declared after `--`, never taken from the
  environment, so the toolchain is a fact in the key rather than ambient state.

  --cost  measure what each scheme costs against what a compile costs, N runs
          each with the distribution reported. This is the number that decides
          which scheme is worth paying for.

  --jobs N  with --cost and --scheme declarations: measure the whole batch of
          units at N-way parallelism and report its wall time, rather than one
          unit at a time. The baseline to compare against is this same report
          at --jobs 1, never a sum of per-unit figures.

librarian build-c <source.c|source.cpp>... [--root <dir>] [--catalogue <dir>] [--jobs N]
                  [--policy eager|deferred|published|compile] [--per-unit]
                  [--derive own-parse|ast-json|libclang] [--jobs auto|<n>] [--key-isystem <dir>]...
                  [--key-assembler <tool>] [--key-assembler-flag <flag>]...
                  [--share-headers] -- <cc> [flags...]

  Build C or C++ translation units, recognising whatever is already held.

  --derive defaults to own-parse, which is principle 9: it costs 7.4% of a
  compile where the ast-json route costs 74.8%, and a route that cheap has to
  be the wired one or the principle is a slogan. Every build on it says so, and
  says what is thinner about its evidence. `--derive ast-json` asks for the
  other one.
  Reports the wall time to the last object separately from the bookkeeping that
  follows it, because principle 8 is about the build somebody waits for and
  gate 3 will not let only one of the two numbers be quoted.

  `build-cxx` is the same command. WHICH FRONT END READS A UNIT IS DECIDED PER
  SOURCE FILE, by its extension - .cpp, .cc, .cxx, .c++, .cp and .ii are C++
  and everything else is C - so one invocation builds a mixed tree. Which one
  answered is a fact in the unit's key, because the two publish rows of
  different shapes and a unit must never be recognised from the other's
  answer.

  --per-unit  also print one tab-separated line per unit with its verdict, for
          a caller that has to compare which units were rebuilt against which
          ones another rule would have rebuilt. A count cannot answer that.

    deferred  (default) derive a unit's key only when it could hit. A unit
              never recorded before is compiled at once and its key is
              derived afterwards, where nobody is waiting.
    eager     derive whenever the cheap fingerprint misses, before deciding
              whether to compile. What experiment 011 measured.
    compile   compile everything and remember nothing: the status quo, run
              through this same code so that a baseline is not a different
              program with a different process model.
    published OUR compiler makes the object and the key out of one parse, and
              never spends a parse on a question. Needs --key-isystem.

  --share-headers  keep every include our compiler preprocesses and replay it
          for the next unit whose macro state matches. Experiment 039 measured
          2.5-3.1x on a build of libuv with every object byte-identical. Only
          our own compiler can use it, so it does nothing under a policy that
          leaves the compiling to the toolchain. Off by default, deliberately:
          a cache of preprocessed output is the kind of thing that is wrong in
          a way nobody notices, and the gate for it lives in 039.

librarian cc-batch --obj <dir> [--rows <dir>] [--share-headers] [--budget N]
                   [--stage-timing] --flags <cc flags...> --sources <file.c>...

  Compile a list of units in ONE process. --share-headers keeps every include
  this compiler preprocesses and replays it for the next unit whose macro state
  matches, which is the saving experiment 039 measured: 98.5% of the bytes a
  build reads are read again by another unit. Off by default, and the gate for
  it is that every object and every key is identical either way.

librarian cc [-E|-S|-c|-fsyntax-only] [-I dir] [-isystem dir]
             [-D name[=value]] [-U name] [-H] [-o out] <source.c>

  The compiler. Not a wrapper around one: experiment 030 measured that a
  separate tool pays a SECOND parse of the same source, 78-94% of a whole
  compile on libuv's median unit, which is the cost no amount of caching can
  recover. The only way out measured so far is to be inside the compiler.

  -E  preprocess only. The first mode, because a preprocessor tested only
      against its own author's imagination is not tested - and pointing it at
      a real header is worth more than another twenty unit tests.

  -H  list every file opened, as `cc -H` does. That list is what a unit's
      identity is built from.

  -S  emit x86-64 System V assembly. -c assembles it to an object and the
      default links an executable. The assembler and linker stay separate
      programs, as they are for gcc: emitting assembly is where a compiler's
      own work ends, and `as` is not a second parse of the same source.

librarian cost <unit>... [--verify] [flags...]

  What a unit will cost on THIS machine, before it is compiled. G-25: the
  machine was measured and nothing consumed the measurement, so there was no
  cost model for a measurement to correct.

  The rate is MEASURED rather than written down. The first unit named is
  compiled for real and its time divided by the bytes its preprocessor
  produced; that rate predicts the rest, and it is printed with every answer so
  a reader can see what the prediction rests on.

  Predicted from PREPROCESSED bytes and not source bytes, because a 200-line
  file that includes <stdio.h> is 30,000 lines by the time the parser sees it,
  and a parser's work is in what it parses.

  --verify  compile the others too and print the error on each prediction,
            which is the correction principle 2 asks for, performed rather
            than promised.

librarian schedule [<unit>...] [--units N] [--jobs N|auto] [--path <dir>]...

  How many compilers to run on this machine, and what that was decided from.
  Physical cores rather than logical ones, because an SMT sibling shares a
  cache rather than adding one - `crate::schedule` has the measurement.

  Also what the work costs in memory, per job and in total, taken from this
  process's own peak. A figure with its provenance on it rather than a
  prediction.

  Name the units and it counts them, and asks about the directory they are in
  - which is part of the machine. `--units N` still works and wins where both
  are given, because a caller who types a number means it.

  --jobs auto  you decide. A number says a person decided, and the plan is
               printed beside it as an opinion.

librarian query <file> --at <line>[:<col>]

  One question about one position in one file: which declaration covers it,
  that declaration's own key, whether it is published, and what it mentions.
  G-55 - the architecture says this path is primary and every batch command a
  caller of it, and nothing here could be asked about a position.

  The extent is taken to run from a declaration's own line to the line before
  the next one, because a surface row carries a start and no end; the answer
  prints that extent so a reader sees what was assumed. A column is reported
  and not used to narrow the answer, since nothing in a surface is finer than
  a line.

librarian assess [--catalogue <dir>] [--path <dir>]...

  Inventory this machine's resources and classify each limit as physical or
  imposed, and save the Description beside the catalogue. Measures and
  reports; never lifts anything.

  --path  measure a directory the work actually happens in: what a stat and a
          64 KB read cost there. The filesystem is part of the machine - the
          same tree on a translation layer and on a local disk builds nine
          times apart (experiment 039) - and a stat is what an include search
          pays, once per directory per include. Defaults to here and the
          temporary directory.

  Measured readings are reported and deliberately NOT part of the machine
  identity: an identity is over what can change an output, and a bandwidth or a
  stat latency changes only the cost. One that moved with them would miss on
  every unit as soon as the machine got busy.

  Until this has been run, builds record the machine as unmeasured - which is
  a different identity, deliberately.

  IT DESCRIBES THE MACHINE AND NOT THIS PROCESS'S ACCESS TO IT, and that
  distinction cost a defect: under a two-processor affinity mask this reported
  `cpu.logical 8 physical` and `imposed: none found`. `librarian access` is
  the other question and `librarian free` lifts what is ours of it.

librarian access [--tsv]

  What this process may use of the machine it is on, which is not the same
  question as what the machine has. Five rows: how many processors are
  reachable, whether a rate cap or a memory cap is in force, where it sits in
  the scheduler, and whether the platform is deliberately running it slowly.

  It exists because `assess` got this wrong. Under a Windows affinity mask of
  two processors - the mask read back as 3 against a system mask of 255, so
  the restriction was provably in force - `assess` reported `cpu.logical 8
  physical` and `imposed: none found`, while six of the eight were
  unreachable. Everything above then plans against eight, so `--jobs auto`
  starts eight compilers on two processors.

  Cheap on purpose: no bandwidth probe, no dispatch, no write to the disk, so
  a positive control can afford to run it five ways.

librarian free [--apply] [--tsv] [-- <command> [args...]]

  What is withheld from this process, and whose the remedy is. With --apply,
  lift the ones that are ours and measure what the lift bought.

  A process's own affinity mask, priority class and execution-speed throttle
  belong to the process: lifting them changes this program and nothing else,
  and a child inherits the lift - which is what `-- <command>` is for, so the
  build that follows runs on the whole machine.

  A job object's or a cgroup's rate and memory caps were set from outside and
  cannot be relaxed from inside. Those are reported with their owner instead
  of pretended at. Nothing here touches a system setting, a security setting
  or another process.

  --apply runs the same workload before and after and prints both figures,
  because a lift that moves a row and not the machine's behaviour is not a
  lift. That is gate 3 and not a flourish.

librarian scan <dir> [--language <name>] [--per-file] [--catalogue <dir>]
               [--refusals N]

  Point it at a tree, in any of the ten languages. Nothing is compiled and no
  toolchain is needed.

  It reads every file in the range, asks what each one publishes, and keys each
  one on its own bytes plus the published surface of the in-project files it
  imports. Run it again after an edit and it reports which files publish the
  same surface as before - the files whose dependents do not need rebuilding.

  Per language it prints how many files it could key and how many it REFUSED.
  A refused file is rebuilt every time: the scanner is shown a set of top-level
  shapes and refuses anything else, because a declaration no dependent can name
  cannot be excluded from anybody's key either. The refusal count is the honest
  measure of how far along a language's route is.

  It also counts files with an UNRESOLVED import - something that looks
  in-project and was not found in the tree. A change there would reach them
  without this seeing it, so those files are excluded from every claim.

  --language  one of: c, c++, c#, java, kotlin, rust, swift, go, python, arkts
  --per-file  one line per file with its two digests and its state
  --per-unit  one line per UNIT of compilation with its surface and its key,
              where the unit is larger than a file: a Go package, a Rust
              crate, a Kotlin source set. This is the layer a replay reads,
              because it is the thing the compiler actually builds

  This reports what would not need rebuilding. It never reports what that
  saved, because it compiles nothing and so cannot know what a compile costs.

librarian interface <source>... --language swift|arkts|java|go|python --module-name <M>
                    [--out <dir>] [--root <dir>] [--catalogue <dir>] [--fresh]
                    [--explain] -- <compiler> [flags...]

  Key a unit on the interface its own toolchain publishes. Swift writes a
  .swiftinterface and ArkTS a .d.ets: the public surface, in text, with the
  bodies stripped - the artifact this project had to invent for C.

  Asking the compiler beats guessing from the source, because the compiler is
  the thing whose opinion decides. One route, parameterised by language, rather
  than one per language.

  The cheap question is asked first: a unit whose sources have not moved cannot
  have a different surface, so the compiler is not run at all. --fresh bypasses
  that and always emits, which is what a stability check has to do.

  Provenance is lifted before hashing. A Swift interface carries the compiler's
  version in TWO header lines as of 6.4.1, and left in the content every
  interface on earth changes when the compiler is upgraded.

  The compiler is declared after `--` and never read out of the environment.
  swiftc on Windows needs the MSVC environment loaded for its clang headers.

  --language arkts wants the OpenHarmony SDK's own compiler, which is a patched
  TypeScript inside ets-loader: it reads .ets and emits .d.ets. Stock tsc emits
  .d.ts, so it cannot satisfy this route - which is the point of naming the
  artifact's extension in the route rather than in a comment.

librarian languages

  How far each of the ten routes has actually got: seven rungs, each one a
  thing somebody can check, and the one that is missing named in a sentence.
  Ends with a single count, because \"ten languages have a route\" and \"ten
  languages are done\" are different sentences and this is the difference.

librarian stages

  The chain from the processor backwards, for all ten languages: where
  each build ENDS, and what the last step that is ours actually is.

  Five languages reach machine code at build time and every one of them
  ends at a linker - but there are two linkers, not five: C, C++, Rust
  and Swift hand off to the platform's, and Go has its own. Five stop at
  a bytecode container and something else does the last mile - four
  containers, because Java and Kotlin stop at the same `.class` files.

  Two of those six final steps are written here. The rest are declared
  and refuse by name: a stage with no caller is code nobody runs, and a
  stage nobody declared is a gap nobody sees.

librarian harnesses [--tsv]

  Every suite this project has: what each one asks, how many questions that
  is, and what has to be on the machine before it can be asked. The suites
  that are REPORTS rather than gates are marked, because a work list has no
  number that means green.

  tools/all.sh runs the list and compares its own count against this table.
  It takes the list from here rather than keeping one, so the two cannot
  disagree. --tsv is what it reads.

librarian read <language> <file>

  Read a file of one of the seven front ends written here - rust, swift, go,
  java, kotlin, python, arkts - and say what was in it. Every token has to be
  consumed by a reader that understood it, every declaration parsed and
  lowered, and NOTHING is required of the whole: a file with no entry point is
  read as a file with no entry point, which is what a library module is.

  `emit` is this plus a program: an entry point, with at least one statement
  in it. That is the command for an artifact, and it is unchanged. The two are
  separate because G-01 to G-07 are measured over a median-sized file out of
  somebody else's tree, and six of those seven files are libraries.

  C, C++ and C# are refused here by name: `cc -fsyntax-only`,
  `cxx -fsyntax-only` and `cs --parse-only` have asked this of them all along.

librarian dictionary [<language>]

  What each of the ten languages CONSISTS OF, and how much of it this tree
  reads. Every entry carries a smallest whole file that uses the feature, and
  its mark is produced by running that file through the front end rather than
  by anybody writing it down: `cargo test` fails when a mark and the compiler
  disagree.

  `read: true` means the file was read - lexed, parsed and lowered. It does
  NOT mean the feature works. Reading a `trait` declaration is not
  implementing traits, and a dictionary that blurred the two would be a green
  tick over an unimplemented language.

  With no language, one row each and the total.

librarian gaps [--tsv]

  Every gap this compiler still has: what it cannot do, how we know, and the
  question that decides whether it still cannot. docs/GAPS.md is the same
  list for a reader; tools/gaps.sh asks every row of it and is RED by the
  number still open, which is the state of the work and not a defect in the
  suite.

  A gap leaves the list when a command on this machine shows it closed, and
  the command goes in the line that replaces it. A gap is never removed for
  being somebody else's to fix: that is what the line says instead.

librarian header-surface <header>... [--root <dir>] [--explain]
                         -- <cc> [flags...]

  WHAT A HEADER PUBLISHES, from a parse of that header alone: every project
  file the parse reached, each with its own identity over the declarations it
  publishes and the macros it defines.

  One parse answers for more than one file. 066 measured one parse of
  `src/unix/internal.h` answering for SEVEN of the ten headers libuv's units
  read - three of which cannot be parsed on their own at all - and three such
  parses covering nine of the ten at 183.9 ms against the 7835.7 ms it takes
  to derive the same declarations once per unit.

  A header that cannot be parsed on its own is refused with the compiler's own
  sentence. That is not an error in the header: `include/uv/threadpool.h` is
  written to be included after `uv.h`, which is where `struct uv__queue` comes
  from. Ask about a header that reaches it instead.

  This route only. The surface is NOT consulted by any fingerprint and the
  index computes no key from it: what it covers is declarations and macro
  definitions, and a header can change a dependent in ways neither of those
  carries. `rebuild-check` below does compute a key from it, and checks that
  key against the one a parse produces - which is necessary and is not
  enough. What would earn an index the right to consult it is a gate over
  object bytes.

librarian rebuild-check <source>... --header <h>... [--root <dir>]
                        [--record <file>] [--from <file>] [--explain]
                        -- <cc> [flags...]

  A UNIT'S KEY WITHOUT PARSING THE UNIT. Each header named is parsed once;
  each unit's key is then rebuilt by closing its use-set again over those
  surfaces, with no parse of the unit at all. 066 measured the saving this is
  built on: three parses answer for nine of libuv's ten headers, 183.9 ms
  against the 7835.7 ms it takes to derive the same declarations once per
  unit.

  Without --from, every unit IS parsed, and the parsed key and the rebuilt
  key must be equal. A disagreement is a defect and exits non-zero. One thing
  this mode cannot test is the macro half: both sides take it from the same
  parse, so that comparison passes by construction, and the run says so.

  --record <file> writes down what a rebuild needs and a parse alone can
  produce - each unit's own declarations, every name they write, what it read,
  and per file the identity of its macro half. --from <file> rebuilds from a
  record instead of parsing, which is how the question is asked ACROSS
  commits: write the record at one commit, check out the next, and ask whether
  the key rebuilt from the new headers is the key that was recorded.

  A unit `rebuild_key` refuses is reported as one that must be parsed, with
  the reason. That is not a failure and it is not a guess - it is the
  measurement. Four things are refused rather than answered: a header the unit
  read that no surface reached, a macro that moved in any file it reads, two
  surfaces from different libclangs or different builtin headers, and a name
  two surfaces disagree about.

  AND A MOVED KEY IS NOT A VERDICT. Whether a key that moved SHOULD have
  moved is a question about object bytes, which is 010's method and
  experiment 067's job. This command is what that experiment drives.

librarian routes

  Every route that answers \"what does this unit use\": its name, a tab, and
  whether it parses with OUR compiler (`our-parse`) or with somebody else's
  (`their-parse`). A route that parses with ours has to be told where the
  system headers are - `src/cc/sysinclude.sh` - and a caller that drives this
  binary needs to know which ones those are.

  A harness measuring this binary takes the list from here rather than keeping
  one, the same way tools/all.sh takes the suite register from
  `harnesses --tsv`.

librarian surface <file>...

  One file, every declaration it publishes, and the reason for any refusal.
  For when a file is rebuilt every time and the question is which line did it.

librarian replay --repo <path> --project <path-to-csproj> [--commits N] [--work <dir>]
                 [--graph] [--catalogue <dir>]

  --repo      repository to read history from. Never modified: it is cloned
              locally and all checkouts happen in the clone.
  --project   path to the .csproj, relative to the repository root.
  --commits   how many of the most recent commits touching that project to
              replay. Default 25.
  --work      where to put the clone. Default: a sibling temp directory.
  --graph     replay the whole citation graph rather than one project, and
              count what was avoided: per commit, how many projects the
              timestamp rule would rebuild against how many identity did.
              Commits are selected by touching any project in the graph.
";

struct Args {
    repo: PathBuf,
    project: String,
    commits: usize,
    work: Option<PathBuf>,
    /// Replay the whole citation graph and count avoided dependent rebuilds,
    /// rather than one project's interface against its implementation.
    graph: bool,
    catalogue: Option<PathBuf>,
}

/// HOW MUCH STACK THE COMPILER RUNS ON, AND WHY IT IS NOT THE DEFAULT.
///
/// G-58: a recursive-descent parser's depth is the input's nesting depth, and
/// this one died on 180 nested parentheses with `thread 'main' has overflowed
/// its stack` - no file, no line, nothing an author can act on - where the
/// control compiled 1,600. Windows gives a main thread one megabyte, and
/// MEASURED against that: 160 levels survived and 180 did not, so a level of
/// nesting costs this parser something near six kilobytes of frame.
///
/// There are two halves to not crashing, and a limit alone is the wrong one.
/// `crate::cc::parse` refuses past a stated depth, so the process always
/// answers - but a limit low enough for one megabyte would be around 150, and
/// a compiler that refuses what every other compiler takes is a worse
/// compiler. So the work runs on a thread with room for the limit that is
/// actually wanted: 64 MiB against a 1,000-level ceiling is a factor of ten
/// of headroom over the measured cost.
const STACK: usize = 64 * 1024 * 1024;

fn main() {
    // The whole of it, on a stack this program chose rather than one the
    // operating system picked for it. `join` hands back a panic, so a real
    // bug still aborts the process exactly as it did before.
    let worker = std::thread::Builder::new()
        .name("librarian".into())
        .stack_size(STACK)
        .spawn(dispatch)
        .expect("a thread for the compiler");
    if worker.join().is_err() {
        std::process::exit(101);
    }
}

fn dispatch() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print!("{USAGE}");
        return;
    }
    match args[0].as_str() {
        "build" => {
            if let Err(e) = cmd_build(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "measure" => {
            if let Err(e) = cmd_measure(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "build-c" | "build-cxx" => {
            if let Err(e) = cmd_build_c(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "cc" => {
            if let Err(e) = cc::driver::run(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "cs" => {
            if let Err(e) = cs::driver::run(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "cxx" => {
            if let Err(e) = cxx::driver::run(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "cc-batch" => {
            if let Err(e) = cmd_cc_batch(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "header-surface" => {
            if let Err(e) = cmd_header_surface(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "rebuild-check" => {
            if let Err(e) = cmd_rebuild_check(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "unit" => {
            if let Err(e) = cmd_unit(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "explain" => {
            if let Err(e) = cmd_explain(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "assess" => {
            let catalogue = match args.iter().position(|a| a == "--catalogue") {
                Some(i) => match args.get(i + 1) {
                    Some(v) => PathBuf::from(v),
                    None => {
                        eprintln!("error: --catalogue needs a value");
                        std::process::exit(2);
                    }
                },
                None => build::default_catalogue(),
            };
            // WHICH DIRECTORIES THE WORK HAPPENS IN, because the filesystem is
            // part of the machine and the same tree on two of them builds nine
            // times apart - experiment 039. Defaults to here and the temporary
            // directory.
            let mut paths: Vec<PathBuf> = Vec::new();
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--path" {
                    match args.get(i + 1) {
                        Some(v) => paths.push(PathBuf::from(v)),
                        None => {
                            eprintln!("error: --path needs a value");
                            std::process::exit(2);
                        }
                    }
                    i += 2;
                    continue;
                }
                i += 1;
            }
            let description = if paths.is_empty() {
                assessments::assess()
            } else {
                assessments::assess_for(&paths)
            };
            print!("{}", description.report());
            match description.save(&catalogue) {
                Ok(p) => println!("saved        {}", p.display()),
                Err(e) => {
                    eprintln!("error: could not save the description: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        // THE PLAN OVER THE WORK, WHICH IS PRINCIPLE 5 ASKED OUT LOUD.
        //
        // G-26 said no scheduler exists. That had stopped being true -
        // `crate::schedule` decides the job count from physical cores rather
        // than logical ones, and `cc-batch --jobs auto` has been using it -
        // but nothing could be ASKED for a plan, and a decision no command
        // reports is a decision nobody can check. So this is the engine that
        // was already there, given a door.
        //
        // IT MEASURES THE MACHINE RATHER THAN READING A SAVED FILE, because
        // `crate::assessments` is the module that decides what is measured
        // and what is read, and a plan from a description saved on another day
        // is a plan about another machine.
        //
        // AND IT CARRIES THE MEMORY FIGURE, which is the half of this row that
        // was genuinely missing: "an action's memory footprint is represented
        // nowhere". `crate::memory` reports this process's own peak, which is
        // a compiler's own footprint measured by the compiler - and the plan
        // says what that is per job so a person can see the product against
        // what the machine has.
        "schedule" => {
            // ZERO MEANS "NOT SAID", and `crate::schedule::plan` then does
            // not clamp the job count to the amount of work. Defaulting this
            // to 1 made `schedule --jobs auto` answer `jobs=1` on a
            // four-core machine, which is a true answer to a question nobody
            // asked - there is one unit, so one compiler - dressed as the
            // machine's capacity.
            let mut units = 0usize;
            let mut asked: Option<usize> = None;
            let mut paths: Vec<PathBuf> = Vec::new();
            let mut named: Vec<PathBuf> = Vec::new();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--units" => {
                        match args.get(i + 1).and_then(|v| v.parse::<usize>().ok()) {
                            Some(n) => units = n,
                            None => {
                                eprintln!("error: --units needs a number");
                                std::process::exit(2);
                            }
                        }
                        i += 2;
                    }
                    // `auto` IS THE QUESTION AND A NUMBER IS AN ANSWER.
                    // `--jobs auto` means "you decide", which is what this
                    // command is for; `--jobs 4` says a person decided, and
                    // the plan is then printed as an opinion beside it, which
                    // is what `Plan::overridden` is.
                    "--jobs" => {
                        match args.get(i + 1).map(|s| s.as_str()) {
                            Some("auto") => asked = None,
                            Some(v) => match v.parse::<usize>() {
                                Ok(n) => asked = Some(n),
                                Err(_) => {
                                    eprintln!("error: --jobs takes a number or `auto`");
                                    std::process::exit(2);
                                }
                            },
                            None => {
                                eprintln!("error: --jobs takes a number or `auto`");
                                std::process::exit(2);
                            }
                        }
                        i += 2;
                    }
                    "--path" => {
                        match args.get(i + 1) {
                            Some(v) => paths.push(PathBuf::from(v)),
                            None => {
                                eprintln!("error: --path needs a value");
                                std::process::exit(2);
                            }
                        }
                        i += 2;
                    }
                    // A COMMAND THAT PLANS OVER WORK TAKES THE WORK.
                    //
                    // It used to refuse a bare path with "`schedule` does not
                    // take <file>", so the only way to say how much there was
                    // to do was `--units N` - a count, hand-typed, of files
                    // the caller already had in hand. Naming the units is both
                    // shorter and the thing a build system actually has, and
                    // their directory is the directory the work is in, which
                    // is what `assess_for` wants to be asked about: 039
                    // compiled the same unit nine times slower on a 9p mount.
                    //
                    // `--units N` still works and still wins where both are
                    // given, because a caller who says a number means it.
                    other if !other.starts_with("--") => {
                        named.push(PathBuf::from(other));
                        i += 1;
                    }
                    other => {
                        eprintln!("error: `schedule` does not take {other}");
                        std::process::exit(2);
                    }
                }
            }
            if units == 0 {
                units = named.len();
            }
            for u in &named {
                if let Some(d) = u.parent() {
                    let d = if d.as_os_str().is_empty() { PathBuf::from(".") } else { d.to_path_buf() };
                    if !paths.contains(&d) {
                        paths.push(d);
                    }
                }
            }
            let described = if paths.is_empty() {
                assessments::assess_for(&[PathBuf::from(".")])
            } else {
                assessments::assess_for(&paths)
            };
            let plan = schedule::plan(&described, units, asked);
            println!("{}", plan.line());
            // AND NO PER-JOB FOOTPRINT FROM THIS PROCESS'S OWN PEAK, which is
            // what the first version of this printed and which was a wrong
            // number wearing a measurement.
            //
            // MEASURED: it read 530,264 KiB. This process had just measured
            // the machine, and measuring memory copy bandwidth means
            // allocating buffers to copy - so the high-water mark it reported
            // was the ASSESSMENT's, not a compiler's. A high-water mark only
            // grows, so there is no way to take the assessment back out of it
            // from in here.
            //
            // The figure a scheduler wants is what ONE COMPILE costs, and the
            // process that knows it is the one that did nothing else:
            // `librarian cc` reports its own peak, which is G-59. So this
            // points at that rather than inventing a figure.
            println!(
                "footprint	per_job_kib=unmeasured	why=this process measured the machine first and a peak only grows, so ask `librarian cc` for a compile's own"
            );
            for p in &plan.proposals {
                println!("propose  {p}");
            }
            return;
        }
        // WHAT A UNIT WILL COST, BEFORE IT IS COMPILED.
        //
        // G-25: the machine Description was measured and nothing consumed it,
        // so there was no cost model for a measurement to correct. `crate::cost`
        // says why the rate is measured rather than written down, and why the
        // figure it predicts from is PREPROCESSED bytes.
        "cost" => {
            if let Err(e) = cost::run(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // ONE QUESTION ABOUT ONE POSITION, which G-55 says is the primary
        // path and which nothing here could be asked. `crate::query` says what
        // it answers and what the extent between neighbours assumes.
        "query" => {
            if let Err(e) = query::run(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "access" => {
            if let Err(e) = access::access_cmd(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "free" => {
            if let Err(e) = access::free_cmd(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "scan" => {
            if let Err(e) = scan::run(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "interface" => {
            if let Err(e) = declared::run(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // THE GO SIDE OF THE LINKER, AS FAR AS IT GOES. Reports what is in
        // a Go object rather than linking it, because linking needs the
        // pclntab and the moduledata that `crate::goobj` names.
        // THE FOURTH CONTAINER. Writes an `.abc` the SDK's own reader reads
        // back, which is the standard the other three are held to.
        "abc" => {
            let out = args.get(1).map(String::as_str).unwrap_or("out.abc");
            if let Err(e) = abc::write_cmd(std::path::Path::new(out), args.get(2).map(String::as_str)) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // THE EMITTER LAYER'S OWN COMMAND. One shape for all ten languages:
        // three go through the front end this tree has, and seven refuse by
        // name saying what would have to be written. `tools/emitter.sh` is
        // ten rows over this.
        "emit" => {
            let Some(lang) = args.get(1) else {
                eprintln!("error: emit needs a language");
                std::process::exit(2);
            };
            let out = match args.iter().position(|a| a == "-o") {
                Some(i) => match args.get(i + 1) {
                    Some(v) => std::path::PathBuf::from(v),
                    None => {
                        eprintln!("error: -o needs a path");
                        std::process::exit(2);
                    }
                },
                None => std::path::PathBuf::from("a.out"),
            };
            // A REAL SOURCE FILE, WHEN ONE IS NAMED. Any argument that
            // is not the language and not part of `-o` is the program to
            // compile; with none, each front end falls back to the snippet
            // written beside it, which is what tools/emitter.sh asks for.
            //
            // AND THE FLAGS THE FRONT END NEEDS ARE FORWARDED. `-I`,
            // `-isystem` and `-D` are how a C or C++ file is told where its
            // headers are; dropping them here was G-15, which made every
            // real file fail on its first `#include` through this entry
            // point while `librarian cc` compiled the same file.
            let mut src: Option<String> = None;
            let mut flags: Vec<String> = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "-o" {
                    i += 2;
                    continue;
                }
                // The two-word forms, which must not be split up: `-isystem
                // /usr/include` is one fact and half of it is nonsense.
                // `--python 3.10` IS TWO WORDS TOO - G-47. It picks which
                // interpreter the `.pyc` is for, and half of it says nothing.
                if args[i] == "-isystem"
                    || args[i] == "-include"
                    || args[i] == "--python"
                    || args[i] == "--go-file"
                    || args[i] == "--go-header"
                    || args[i] == "--go-os"
                {
                    flags.push(args[i].clone());
                    if let Some(v) = args.get(i + 1) {
                        flags.push(v.clone());
                    }
                    i += 2;
                    continue;
                }
                if args[i].starts_with("-I") || args[i].starts_with("-D") {
                    flags.push(args[i].clone());
                    i += 1;
                    continue;
                }
                src = Some(args[i].clone());
                i += 1;
            }
            let text = match &src {
                Some(p) => match std::fs::read_to_string(p) {
                    Ok(t) => Some(t),
                    Err(e) => {
                        eprintln!("error: {p}: {e}");
                        std::process::exit(1);
                    }
                },
                None => None,
            };
            // THE SOURCE'S OWN PATH, for the one container that records it.
            // A Go object carries a file list and its line table indexes it,
            // so a traceback through what we wrote names the file the
            // program was in - and the only place that path is known is
            // here, where the file was read.
            if let (Some(p), false) = (&src, flags.iter().any(|f| f == "--go-file")) {
                if lang == "go" {
                    flags.push("--go-file".into());
                    flags.push(p.clone());
                }
            }
            if let Err(e) = emitter::emit_cmd_with(lang, &out, text.as_deref(), &flags) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // THE OTHER QUESTION A FRONT END CAN BE ASKED, and the one G-01 to
        // G-07 are measured on since 2026-12-07: was every declaration in
        // this file READ? `emit` above requires a PROGRAM of the file, and
        // the median-sized file of somebody else's tree is a library module
        // six times out of seven - so those rows demanded an artifact a
        // correct answer cannot produce. `crate::reading` carries the whole
        // of why, and what was NOT weakened to split them.
        "read" => {
            let Some(lang) = args.get(1) else {
                eprintln!("error: read needs a language and a file");
                std::process::exit(2);
            };
            let Some(path) = args.get(2) else {
                eprintln!("error: read {lang} needs a file to read");
                std::process::exit(2);
            };
            if let Err(e) = reading::read_cmd(lang, std::path::Path::new(path)) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // AND THE QUESTION UNDER BOTH OF THEM: what is this language made
        // of, and how much of it can we read at all? `read` and `emit` ask
        // about a FILE; until this existed nothing in the tree could be
        // asked about a LANGUAGE, so the only way to find out what the seven
        // small front ends accept was to run one and see where it stopped.
        "dictionary" => {
            if let Err(e) = dictionary::cmd(args.get(1).map(String::as_str)) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // The table a Go executable needs beyond the sum of its objects.
        "gopcln" => {
            let out = args.get(1).map(String::as_str).unwrap_or("pclntab.bin");
            if let Err(e) = gopcln::write_cmd(std::path::Path::new(out)) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // A `.pyc` CPython imports and RUNS - a module with a nested
        // function, not a store of a constant.
        "pyc" => {
            let out = args.get(1).map(String::as_str).unwrap_or("m.pyc");
            if let Err(e) = pyc::write_cmd(std::path::Path::new(out)) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // A class a JVM EXECUTES, not one javap merely reads.
        "class" => {
            let name = args.get(1).map(String::as_str).unwrap_or("Demo");
            let text = args.get(2).map(String::as_str).unwrap_or("librarian 7");
            let dir = std::path::Path::new(".");
            if let Err(e) = classfile::write_cmd(name, text, dir) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // The Windows half of the Linker: COFF in, PE out.
        "link-pe" => {
            let objs: Vec<std::path::PathBuf> = args[1..]
                .iter()
                .take_while(|a| *a != "-o" && *a != "--entry")
                .filter(|a| !a.starts_with("--"))
                .map(std::path::PathBuf::from)
                .collect();
            let out = match args.iter().position(|a| a == "-o") {
                Some(i) => match args.get(i + 1) {
                    Some(v) => std::path::PathBuf::from(v),
                    None => {
                        eprintln!("error: -o needs a path");
                        std::process::exit(2);
                    }
                },
                None => std::path::PathBuf::from("a.exe"),
            };
            let entry = match args.iter().position(|a| a == "--entry") {
                Some(i) => args.get(i + 1).cloned().unwrap_or_else(|| "mainCRTStartup".into()),
                None => "mainCRTStartup".to_string(),
            };
            if let Err(e) = coff::link(&objs, &out, &entry) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        // Resolution across every package a Go program pulls in.
        "golink" => {
            let Some(cfg) = args.get(1) else {
                eprintln!("error: golink needs the path to an importcfg.link");
                std::process::exit(2);
            };
            let pkgs = match golink::importcfg(std::path::Path::new(cfg)) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            };
            if let Err(e) = golink::report_cmd(&pkgs) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "goobj" => {
            let Some(path) = args.get(1) else {
                eprintln!("error: goobj needs a path to a Go object or archive");
                std::process::exit(2);
            };
            if let Err(e) = goobj::read_cmd(std::path::Path::new(path)) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            // Every other arm returns here. Leaving this one to fall
            // through printed the whole usage text after a successful
            // report, which reads as a failure.
            return;
        }
        "link" => {
            let objs: Vec<std::path::PathBuf> = args[1..]
                .iter()
                .take_while(|a| *a != "-o")
                // A FLAG IS NOT AN OBJECT. `--explain` was taken as a
                // path and the linker refused it as "not an ELF file",
                // which is a true sentence about the wrong thing.
                .filter(|a| !a.starts_with("--"))
                .map(std::path::PathBuf::from)
                .collect();
            let out = match args.iter().position(|a| a == "-o") {
                Some(i) => match args.get(i + 1) {
                    Some(v) => std::path::PathBuf::from(v),
                    None => {
                        eprintln!("error: -o needs a path");
                        std::process::exit(2);
                    }
                },
                None => std::path::PathBuf::from("a.out"),
            };
            let explain = args.iter().any(|a| a == "--explain");
            if let Err(e) = elf::link(&objs, &out, explain) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "stages" => {
            if let Err(e) = packager::stages_cmd() {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "harnesses" => {
            if let Err(e) = harnesses::harnesses_cmd(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "as" => {
            // THE ASSEMBLER, ASKED OF THE BINARY DIRECTLY.
            //
            // `librarian as in.s -o out.o`. This is the same entry the
            // driver uses, exposed so the assembly we emit can be diffed
            // against a control assembler's bytes without a compile in the
            // way.
            let mut source: Option<String> = None;
            let mut out: Option<String> = None;
            let mut rest = args[1..].iter();
            while let Some(a) = rest.next() {
                if a == "-o" {
                    out = rest.next().cloned();
                } else {
                    source = Some(a.clone());
                }
            }
            let (Some(source), Some(out)) = (source, out) else {
                eprintln!("error: as needs a source file and -o <object>");
                std::process::exit(1);
            };
            if let Err(e) =
                asm::assemble_file(std::path::Path::new(&source), std::path::Path::new(&out))
            {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "gaps" => {
            if let Err(e) = gaps::gaps_cmd(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "routes" => {
            // THE ROUTE LIST, ASKED OF THE BINARY RATHER THAN COPIED.
            //
            // `tools/all.sh` reads the suite register from `harnesses --tsv`
            // for exactly this reason, and the rule it is an instance of is
            // the one this project keeps relearning: a fact stated in two
            // places drifts. `experiments/020-replay-measured/measure.py`
            // stated this one for itself, as a tuple of two names, and so the
            // harness that produces every cost figure refused `libclang` -
            // the only route this project has measured UNDER the bar it has
            // to clear. `tools/efficiency.sh` then failed C on a figure from
            // a route nobody chose.
            //
            // One name per line, nothing else, so a caller can read it
            // without parsing anything.
            for r in native::Route::ALL {
                println!(
                    "{}\t{}",
                    r.name(),
                    if r.parses_with_our_compiler() {
                        "our-parse"
                    } else {
                        "their-parse"
                    }
                );
            }
            return;
        }
        "languages" => {
            if let Err(e) = scan::languages_cmd(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "surface" => {
            if let Err(e) = scan::surface_cmd(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "replay" => {}
        other => {
            eprintln!("unknown command: {other}\n\n{USAGE}");
            std::process::exit(2);
        }
    }

    let parsed = match parse(&args[1..]) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let outcome = if parsed.graph {
        let catalogue = parsed
            .catalogue
            .clone()
            .unwrap_or_else(build::default_catalogue);
        run_graph(parsed, catalogue)
    } else {
        run(parsed)
    };
    if let Err(e) = outcome {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut repo = None;
    let mut project = None;
    let mut commits = 25usize;
    let mut work = None;
    let mut graph = false;
    let mut catalogue = None;
    let mut i = 0;
    while i < args.len() {
        let need = |i: usize| -> Result<&String, String> {
            args.get(i + 1)
                .ok_or_else(|| format!("{} needs a value", args[i]))
        };
        match args[i].as_str() {
            "--repo" => {
                repo = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--project" => {
                project = Some(need(i)?.replace('\\', "/"));
                i += 2;
            }
            "--commits" => {
                commits = need(i)?.parse().map_err(|_| "--commits needs a number")?;
                i += 2;
            }
            "--work" => {
                work = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--graph" => {
                graph = true;
                i += 1;
            }
            "--catalogue" => {
                catalogue = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(Args {
        repo: repo.ok_or("--repo is required")?,
        project: project.ok_or("--project is required")?,
        commits,
        work,
        graph,
        catalogue,
    })
}

fn run(args: Args) -> Result<(), String> {
    let repo = args
        .repo
        .canonicalize()
        .map_err(|e| format!("cannot read --repo: {e}"))?;

    let work = match args.work {
        Some(w) => w,
        None => std::env::temp_dir().join("librarian-replay"),
    };
    if work.exists() {
        std::fs::remove_dir_all(&work).map_err(|e| format!("cannot clear {work:?}: {e}"))?;
    }

    eprintln!("cloning {} (the source repository is never modified)", plain(&repo));
    git(
        Path::new("."),
        &[
            "clone",
            "--local",
            "--no-checkout",
            "--quiet",
            &plain(&repo),
            &plain(&work),
        ],
    )?;

    let project_dir = Path::new(&args.project)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let log = git(
        &work,
        &[
            "log",
            "--format=%H",
            &format!("-n{}", args.commits),
            "--",
            &project_dir,
        ],
    )?;
    let mut shas: Vec<String> = log.lines().map(|s| s.trim().to_string()).collect();
    shas.reverse(); // oldest first, so consecutive pairs read forwards in time

    if shas.is_empty() {
        return Err(format!("no commits touch {project_dir}"));
    }
    eprintln!("{} commits touch {}", shas.len(), project_dir);

    let csproj = work.join(&args.project);
    let mut replay = Replay::new(repo.clone(), args.project.clone());

    for (n, sha) in shas.iter().enumerate() {
        eprint!("[{:>3}/{}] {} ", n + 1, shas.len(), &sha[..8]);
        git(&work, &["checkout", "--force", "--quiet", sha])?;

        if !csproj.exists() {
            eprintln!("skip - project absent at this commit");
            replay.push(Row::skipped(sha, "project absent"));
            continue;
        }

        let subject = git(&work, &["log", "-1", "--format=%s", sha])
            .unwrap_or_default()
            .trim()
            .to_string();

        match build(&csproj) {
            Err(why) => {
                eprintln!("skip - {why}");
                replay.push(Row::skipped(sha, &why));
            }
            Ok(()) => {
                let iface =
                    find_artifact(&csproj, Artifact::Interface).and_then(|p| hash_file(&p).ok());
                let impl_ = find_artifact(&csproj, Artifact::Implementation)
                    .and_then(|p| hash_file(&p).ok());
                match (iface, impl_) {
                    (Some(i), Some(m)) => {
                        eprintln!("ok");
                        replay.push(Row::built(sha, &subject, i, m));
                    }
                    _ => {
                        eprintln!("skip - artifacts not found after build");
                        replay.push(Row::skipped(sha, "artifacts not found"));
                    }
                }
            }
        }
    }

    let out = replay.render();
    println!("{out}");

    let mut summary = String::new();
    let _ = write!(summary, "{}", replay.summary());
    eprintln!("\n{summary}");
    Ok(())
}

/// Replay a real history over a whole project graph, counting what was avoided.
///
/// Experiment 002 replayed one project and could count commits and nothing
/// else: with no dependents, "16 of 29 changes were invisible" was as far as it
/// reached. This counts the avoided work, which needs two numbers per commit.
///
/// **STALE** is what the timestamp rule would rebuild. That is not "everything":
/// `git checkout` only rewrites files that differ between the two commits, so
/// what goes stale is the projects this commit actually touched, plus every
/// project downstream of them — their outputs become newer than their
/// dependents'. Getting this wrong in our own favour would be the easiest way
/// to report a flattering number.
///
/// **REBUILT** is what identity rebuilt, from the same `build::run` that
/// `librarian build` uses. Not a model of it.
fn run_graph(args: Args, catalogue: PathBuf) -> Result<(), String> {
    use std::collections::{BTreeMap, BTreeSet};

    let repo = args
        .repo
        .canonicalize()
        .map_err(|e| format!("cannot read --repo: {e}"))?;
    let work = match args.work {
        Some(w) => w,
        None => std::env::temp_dir().join("librarian-replay-graph"),
    };
    if work.exists() {
        std::fs::remove_dir_all(&work).map_err(|e| format!("cannot clear {work:?}: {e}"))?;
    }

    eprintln!(
        "cloning {} (the source repository is never modified)",
        plain(&repo)
    );
    git(
        Path::new("."),
        &[
            "clone",
            "--local",
            "--no-checkout",
            "--quiet",
            &plain(&repo),
            &plain(&work),
        ],
    )?;
    // `citations::graph` strips the Windows extended-length prefix from the
    // paths it reports, and `canonicalize` adds it. Comparing the two forms
    // makes every `strip_prefix` fail, which left the directory list empty —
    // and `git log --` with no pathspec lists the whole history, so the first
    // run replayed three commits that touch nothing in the graph. It reported
    // zero avoided, which is why it was noticed: a bug of this shape that
    // flattered the result would have been much harder to see.
    let clone = PathBuf::from(plain(
        &work.canonicalize().map_err(|e| e.to_string())?,
    ));
    let csproj = clone.join(&args.project);

    // The graph is read once at the tip to decide which commits are worth
    // replaying. It is re-read at every commit, because it changes.
    git(&clone, &["checkout", "--force", "--quiet", "HEAD"])?;
    if !csproj.exists() {
        return Err(format!("{} is not in this repository", args.project));
    }
    let tip = citations::graph(&csproj).map_err(|e| e.to_string())?;
    let mut dirs: Vec<String> = Vec::new();
    for project in &tip.order {
        if let Some(rel) = relative(&clone, project) {
            if let Some(parent) = Path::new(&rel).parent() {
                dirs.push(parent.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    dirs.sort();
    dirs.dedup();
    // A pathspec we failed to build is not a pathspec that matches everything.
    if dirs.len() != tip.order.len() {
        return Err(format!(
            "located {} of {} project directories under {}; refusing to select commits \
             from a pathspec that is not the graph",
            dirs.len(),
            tip.order.len(),
            clone.display()
        ));
    }
    eprintln!(
        "{} projects in the graph at the tip: {}",
        tip.order.len(),
        dirs.join(" ")
    );

    // Commits that touch any project in the graph. A commit elsewhere in the
    // repository leaves the whole graph recognised, which is true and tells us
    // nothing, so those are not replayed and the result says so.
    let mut log_args: Vec<String> = vec![
        "log".into(),
        "--format=%H".into(),
        format!("-n{}", args.commits),
        "--".into(),
    ];
    log_args.extend(dirs.iter().cloned());
    let refs: Vec<&str> = log_args.iter().map(|s| s.as_str()).collect();
    let log = git(&clone, &refs)?;
    let mut shas: Vec<String> = log.lines().map(|s| s.trim().to_string()).collect();
    shas.reverse();
    if shas.is_empty() {
        return Err("no commits touch any project in the graph".into());
    }
    eprintln!("{} commits touch it", shas.len());

    let mut replay = report::GraphReplay::new(repo.clone(), args.project.clone());
    let mut previous: Option<String> = None;

    for (n, sha) in shas.iter().enumerate() {
        eprint!("[{:>3}/{}] {} ", n + 1, shas.len(), &sha[..8]);
        git(&clone, &["checkout", "--force", "--quiet", sha])?;
        if !csproj.exists() {
            eprintln!("skip - the root project is absent here");
            replay.push(report::GraphRow::skipped(sha, "root project absent"));
            previous = Some(sha.clone());
            continue;
        }

        let graph = match citations::graph(&csproj) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("skip - the graph does not resolve: {e}");
                replay.push(report::GraphRow::skipped(sha, "graph does not resolve"));
                previous = Some(sha.clone());
                continue;
            }
        };

        // name -> directory, and name -> what it cites, both at this commit.
        let mut owner_dirs: Vec<(String, String)> = Vec::new();
        let mut cited_by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for project in &graph.order {
            let name = citations::name_of(project);
            if let Some(rel) = relative(&clone, project) {
                if let Some(parent) = Path::new(&rel).parent() {
                    let mut dir = parent.to_string_lossy().replace('\\', "/");
                    if !dir.is_empty() && !dir.ends_with('/') {
                        dir.push('/');
                    }
                    owner_dirs.push((dir, name.clone()));
                }
            }
            let cites = graph
                .cites
                .get(project)
                .map(|c| c.iter().map(|x| x.name.clone()).collect())
                .unwrap_or_default();
            cited_by_name.insert(name, cites);
        }
        // Longest directory first, so a nested project wins over its parent.
        owner_dirs.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

        // What this commit touched, as project names.
        let touched: BTreeSet<String> = match &previous {
            None => cited_by_name.keys().cloned().collect(),
            Some(prev) => {
                // --no-renames matters. With rename detection on, --name-only
                // reports a moved file once, at its destination, so a file
                // moved *out* of a project leaves that project looking
                // untouched. One commit here moves Arithmetic.cs from
                // CircleAI.Tools to CircleAI.Assistant, and Tools was reported
                // as unchanged while its build genuinely moved. The timestamp
                // rule sees a deletion and an addition, so we must too.
                //
                // The failure was in our own favour to spot and against us in
                // the number: it under-reported what the timestamp rule would
                // rebuild, which understates the saving.
                let diff = git(&clone, &["diff", "--name-only", "--no-renames", prev, sha])
                    // A diff we cannot read is not a diff that found nothing.
                    .map_err(|e| format!("cannot diff {prev}..{sha}: {e}"))?;
                let mut set = BTreeSet::new();
                for line in diff.lines() {
                    let path = line.trim().replace('\\', "/");
                    if let Some((_, name)) = owner_dirs.iter().find(|(d, _)| path.starts_with(d)) {
                        set.insert(name.clone());
                    }
                }
                set
            }
        };

        // Downstream closure: a project whose dependency went stale is stale.
        let mut stale = touched.clone();
        loop {
            let mut grew = false;
            for (name, cites) in &cited_by_name {
                if stale.contains(name) {
                    continue;
                }
                if cites.iter().any(|c| stale.contains(c)) {
                    stale.insert(name.clone());
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }

        let subject = git(&clone, &["log", "-1", "--format=%s", sha])
            .unwrap_or_default()
            .trim()
            .to_string();

        match build::run(&csproj, &catalogue) {
            Err(e) => {
                let why: String = e.to_string().chars().take(70).collect();
                eprintln!("skip - {why}");
                replay.push(report::GraphRow::skipped(sha, &why));
            }
            Ok(outcomes) => {
                let rebuilt_names: Vec<String> = outcomes
                    .iter()
                    .filter(|o| !o.recognised)
                    .map(|o| o.name.clone())
                    .collect();
                eprintln!(
                    "{} of {} rebuilt, {} stale by timestamp",
                    rebuilt_names.len(),
                    outcomes.len(),
                    stale.len()
                );
                replay.push(report::GraphRow {
                    sha: sha.clone(),
                    subject,
                    projects: outcomes.len(),
                    stale: stale.len(),
                    rebuilt: rebuilt_names.len(),
                    rebuilt_names,
                    micros: outcomes.iter().map(|o| o.micros).sum(),
                    note: None,
                });
            }
        }
        previous = Some(sha.clone());
    }

    println!("{}", replay.render());
    eprintln!("\n{}", replay.summary());
    Ok(())
}

/// A project's path relative to the clone root, with forward slashes.
fn relative(root: &Path, project: &Path) -> Option<String> {
    project
        .strip_prefix(root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
}

enum Artifact {
    Interface,
    Implementation,
}

/// Build one project, asking for the interface artifact explicitly in case the
/// project does not request it itself.
fn build(csproj: &Path) -> Result<(), String> {
    let dir = csproj.parent().unwrap();
    // A clean build every time. Incremental state would make the hashes a
    // measurement of the cache rather than of the code.
    for stale in ["obj", "bin"] {
        let _ = std::fs::remove_dir_all(dir.join(stale));
    }
    let out = Command::new("dotnet")
        .args([
            "build",
            &csproj.to_string_lossy(),
            "-c",
            "Release",
            "--nologo",
            "-v",
            "quiet",
            "-p:ProduceReferenceAssembly=true",
            "-p:Deterministic=true",
            // Build metadata defeats content identity, and it does so silently.
            // SourceLink stamps the commit hash into AssemblyInformationalVersion,
            // which lands in the interface artifact - so every commit changes the
            // interface whether or not a single declaration moved. Measured
            // without this, a real repository reports that nothing is ever
            // invisible, which is an artifact of the stamp and not a fact about
            // the code.
            "-p:IncludeSourceRevisionInInformationalVersion=false",
            "-p:SourceRevisionId=",
        ])
        .output()
        .map_err(|e| format!("cannot run dotnet: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let text = String::from_utf8_lossy(&out.stdout);
        let first = text
            .lines()
            .find(|l| l.contains("error"))
            .unwrap_or("build failed")
            .trim();
        Err(first.chars().take(90).collect())
    }
}

/// The interface artifact lands under obj in a `ref` directory; the
/// implementation under bin. Both are found by walking rather than by assuming
/// a framework moniker.
fn find_artifact(csproj: &Path, which: Artifact) -> Option<PathBuf> {
    let dir = csproj.parent()?;
    let stem = csproj.file_stem()?.to_string_lossy().to_string();
    let (root, want_ref) = match which {
        Artifact::Interface => (dir.join("obj"), true),
        Artifact::Implementation => (dir.join("bin"), false),
    };
    let mut found = Vec::new();
    walk(&root, &mut found);
    found
        .into_iter()
        .filter(|p| p.extension().map(|e| e == "dll").unwrap_or(false))
        .filter(|p| p.file_stem().map(|s| s == stem.as_str()).unwrap_or(false))
        .find(|p| build::is_interface(p) == want_ref)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// `canonicalize` on Windows returns an extended-length path (`\\?\C:\...`).
/// Git treats that as a remote with an invalid hostname, so it has to come off
/// before any path reaches git.
fn plain(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => rest.to_string(),
        None => s,
    }
}

fn git(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

// Keeps the compiler honest about the unused variant warning when only one
// outcome is constructed in a given run.
#[allow(dead_code)]
fn _outcomes() -> [Outcome; 3] {
    [Outcome::Invisible, Outcome::Propagates, Outcome::Skipped]
}

fn cmd_build(args: &[String]) -> Result<(), String> {
    let csproj = args
        .first()
        .ok_or("build needs a path to a .csproj")
        .map(PathBuf::from)?;
    let catalogue = match args.iter().position(|a| a == "--catalogue") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--catalogue needs a value")?),
        None => build::default_catalogue(),
    };

    let outcomes = build::run(&csproj, &catalogue).map_err(|e| e.to_string())?;
    let last = outcomes.last().ok_or("nothing to build")?;

    // Dependencies first, so the column reads in the order the work happened
    // and a ripple that stopped is visible as the row where it stopped.
    println!(
        "{:<16} {:<14} {:<14} {:>6} {:>7} {:>7}  {}",
        "WORK", "IDENTITY", "PUBLISHES", "IN", "OUT", "MS", "VERDICT"
    );
    for o in &outcomes {
        println!(
            "{:<16} {:<14} {:<14} {:>6} {:>7} {:>7}  {}",
            o.name,
            o.identity.short(),
            match &o.interface {
                Some(i) => i.short().to_string(),
                None => "-".to_string(),
            },
            o.inputs,
            o.outputs,
            benchmarking::ms(o.micros),
            if o.recognised {
                "RECOGNISED - nothing was compiled"
            } else {
                "built"
            }
        );
        for (name, interface) in &o.cited {
            println!("{:<16}   cites {} at {}", "", name, interface.short());
        }
    }

    let recognised = outcomes.iter().filter(|o| o.recognised).count();
    println!();
    println!(
        "works      {} visited, {} recognised, {} compiled",
        outcomes.len(),
        recognised,
        outcomes.len() - recognised
    );
    println!("machine    {}", last.machine.short());
    println!(
        "took       {} ms",
        benchmarking::ms(outcomes.iter().map(|o| o.micros).sum())
    );
    println!(
        "shelf      {:.1} MB  {}",
        last.catalogue_bytes as f64 / 1_048_576.0,
        catalogue.display()
    );
    println!(
        "marginalia {} measurements held  {}",
        last.recorded,
        last.ledger.display()
    );
    Ok(())
}

fn cmd_measure(args: &[String]) -> Result<(), String> {
    let csproj = args
        .first()
        .ok_or("measure needs a path to a .csproj")
        .map(PathBuf::from)?;
    let catalogue = match args.iter().position(|a| a == "--catalogue") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--catalogue needs a value")?),
        None => build::default_catalogue(),
    };
    let runs: usize = match args.iter().position(|a| a == "--runs") {
        Some(i) => args
            .get(i + 1)
            .ok_or("--runs needs a value")?
            .parse()
            .map_err(|_| "--runs needs a number")?,
        None => 5,
    };
    if runs < 2 {
        return Err("--runs must be at least 2: one run is not a measurement".into());
    }

    let scratch = benchmarking::scratch();
    eprintln!("compiling {runs} times with a cold shelf, then recognising {runs} times");

    let compile =
        benchmarking::compile_series(&csproj, runs, &scratch).map_err(|e| e.to_string())?;
    let recognise =
        benchmarking::recognise_series(&csproj, &catalogue, runs).map_err(|e| e.to_string())?;

    for series in [&compile, &recognise] {
        println!("\n=== {} ===", series.what);
        match &series.distribution {
            Some(d) => {
                println!("  runs        {} used of {}", d.used, series.runs.len());
                println!(
                    "  min/med/max {} / {} / {} ms",
                    benchmarking::ms(d.min),
                    benchmarking::ms(d.median),
                    benchmarking::ms(d.max)
                );
                println!("  spread      {:.1}% of the median", d.spread_pct());
                println!(
                    "  phases      identify {}  recall {}  transfer {}  compile {} ms (median)",
                    benchmarking::ms(d.phases.identify),
                    benchmarking::ms(d.phases.recall),
                    benchmarking::ms(d.phases.transfer),
                    benchmarking::ms(d.phases.compile)
                );
            }
            // Only PASS or FAIL. No measurement means the test was wrong.
            None => println!(
                "  NO MEASUREMENT - fewer than two usable runs of {}",
                series.runs.len()
            ),
        }
        for (n, why) in series.discarded() {
            println!("  discarded   run {n}: {why}");
        }
        if series.unstable() > 0 {
            println!(
                "  unstable    {} run(s) saw the machine state move mid-run, kept and flagged",
                series.unstable()
            );
        }
    }

    println!("\n=== Machine state ===");
    for (k, v) in &compile.state {
        println!("  {k:<26} {v}");
    }

    let (Some(c), Some(r)) = (&compile.distribution, &recognise.distribution) else {
        return Err("no measurement, so principle 9 is not answered".into());
    };

    let shelf = benchmarking::Shelf::read(&catalogue, c, r);
    let (pass, why) = shelf.verdict();
    println!("\n=== Principle 9: is the shelf cheaper than the clerk? ===");
    println!("  compile            {} ms (median)", benchmarking::ms(shelf.compile_us));
    println!("  consult            {} ms (median)", benchmarking::ms(shelf.consult_us));
    println!(
        "  saved per hit      {} ms, consulting is {:.0}x cheaper",
        benchmarking::ms(shelf.saved_us().unsigned_abs()),
        shelf.cheaper_by()
    );
    println!(
        "  cost of a miss     {} ms of bookkeeping on a build that recognised nothing",
        benchmarking::ms(shelf.overhead_on_compile_us)
    );
    println!(
        "  shelf              {} bytes over {} works and {} objects",
        shelf.bytes, shelf.works, shelf.objects
    );
    println!("  per work           {} bytes", shelf.bytes_per_work());
    println!(
        "  per second saved   {:.0} bytes",
        shelf.bytes_per_second_saved()
    );
    println!("  verdict            {} - {}", if pass { "PASS" } else { "FAIL" }, why);

    if !pass {
        std::process::exit(1);
    }
    Ok(())
}

/// What a header publishes, asked of the header rather than of its readers.
///
/// The compiler and every flag come after `--`, like every other command here
/// and for the reason 008 established: a toolchain configured by ambient state
/// is a toolchain whose identity cannot be written down. It matters twice over
/// for this one - a surface derived under different flags from the unit that
/// reads the header would disagree with it for a reason that has nothing to do
/// with the header.
fn cmd_header_surface(args: &[String]) -> Result<(), String> {
    let split = args
        .iter()
        .position(|a| a == "--")
        .ok_or("header-surface needs the compiler and its flags after `--`")?;
    let (mine, theirs) = (&args[..split], &args[split + 1..]);
    let cc = theirs
        .first()
        .ok_or("nothing after `--`: name the compiler to use")?;
    let toolchain = units::Toolchain::new(cc.clone(), theirs[1..].to_vec());

    let mut headers: Vec<PathBuf> = Vec::new();
    let mut root = PathBuf::from(".");
    let mut explain = false;
    let mut i = 0;
    while i < mine.len() {
        match mine[i].as_str() {
            "--root" => {
                root = PathBuf::from(mine.get(i + 1).ok_or("--root needs a value")?);
                i += 2;
            }
            "--explain" => {
                explain = true;
                i += 1;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown argument: {other}"))
            }
            other => {
                headers.push(PathBuf::from(other));
                i += 1;
            }
        }
    }
    if headers.is_empty() {
        return Err("header-surface needs at least one header".into());
    }

    println!("route libclang");
    let mut refused = 0usize;
    for header in &headers {
        let name = header.to_string_lossy().replace('\\', "/");
        match libclang::header_surface(header, &toolchain, &root) {
            Ok(s) => {
                println!();
                println!(
                    "{}  {} file(s) in {} ms",
                    name,
                    s.by_file.len(),
                    benchmarking::ms(s.micros)
                );
                println!(
                    "  {:<34} {:<14} {:>6} {:>7}",
                    "FILE", "SURFACE", "DECLS", "MACROS"
                );
                for f in s.by_file.values() {
                    println!(
                        "  {:<34} {:<14} {:>6} {:>7}",
                        f.file,
                        f.identity.short(),
                        f.declarations.len(),
                        f.macros.len()
                    );
                }
                if explain {
                    // EVERY ROW, because the first question anybody asks of
                    // two surfaces that disagree is WHICH row - and a count
                    // cannot answer it.
                    for f in s.by_file.values() {
                        println!();
                        println!("  --- {} {} ---", f.file, f.identity.short());
                        for (name, id) in &f.declarations {
                            println!("  D	{name}	{}", id.short());
                        }
                        for (name, body) in &f.macros {
                            println!("  M	{name}	{}", body.chars().take(90).collect::<String>());
                        }
                    }
                    println!();
                    println!("  parser {}", s.parser);
                }
            }
            // REFUSED, AND THE RUN CONTINUES. A header that is only meaningful
            // after another is refused by the parse, and that refusal is the
            // measurement 066 is built on - so it is printed per header and
            // does not take the other headers with it.
            Err(why) => {
                refused += 1;
                println!();
                println!("{name}  REFUSED");
                println!("  {}", why.to_string().replace('\n', " "));
            }
        }
    }
    println!();
    println!(
        "{} of {} header(s) answered on their own",
        headers.len() - refused,
        headers.len()
    );
    Ok(())
}

/// A UNIT'S KEY WITHOUT PARSING THE UNIT, AGAINST THE KEY A PARSE PRODUCES.
///
/// WHAT THIS IS FOR. 037 measured where identity loses on C, and it is not
/// the price of a question - libclang extraction is 58.5% of a compile
/// against a 74.8% bar - but how many are asked. On the eleven commits that
/// touch a shared header, the timestamp rule rebuilds 333 units and this
/// route derives for all 333 to avoid 249 compiles. 066 measured the
/// alternative: three header parses answer for nine of the ten headers
/// libuv's units read, 183.9 ms against 7835.7 ms. This command is where that
/// second number is turned into keys and CHECKED, because a cheaper answer
/// that is a different answer is not an answer.
///
/// TWO QUESTIONS, AND ONLY ONE OF THEM IS A GATE.
///
/// Without `--from`, it parses each unit AND rebuilds its key from the
/// surfaces, and the two must agree. A disagreement is a defect and this
/// command exits non-zero on one. What it does NOT test is the macro half:
/// `rebuild_key` compares the macro identity the unit last saw against the
/// one these surfaces carry, and in this mode both come from the same parse,
/// so that comparison passes by construction. The run says so in a line
/// rather than letting a green read as more than it is.
///
/// With `--from <record>`, it rebuilds from a record written at an EARLIER
/// commit and reports, per unit, whether the key moved - which is the real
/// question, and not one this command can mark pass or fail on its own. A key
/// that moved is right if the unit's object moved and wrong if it did not,
/// and object bytes are 010's method and experiment 067's job.
///
/// `machine` is `None` on both sides, deliberately: a machine fact in one key
/// and not the other would read as a disagreement about declarations.
fn cmd_rebuild_check(args: &[String]) -> Result<(), String> {
    let split = args
        .iter()
        .position(|a| a == "--")
        .ok_or("rebuild-check needs the compiler and its flags after `--`")?;
    let (mine, theirs) = (&args[..split], &args[split + 1..]);
    let cc = theirs
        .first()
        .ok_or("nothing after `--`: name the compiler to use")?;
    let toolchain = units::Toolchain::new(cc.clone(), theirs[1..].to_vec());

    let mut sources: Vec<PathBuf> = Vec::new();
    let mut headers: Vec<PathBuf> = Vec::new();
    let mut root = PathBuf::from(".");
    let mut record_to: Option<PathBuf> = None;
    let mut from: Option<PathBuf> = None;
    let mut explain = false;
    let mut i = 0;
    while i < mine.len() {
        match mine[i].as_str() {
            "--root" => {
                root = PathBuf::from(mine.get(i + 1).ok_or("--root needs a value")?);
                i += 2;
            }
            "--header" => {
                headers.push(PathBuf::from(
                    mine.get(i + 1).ok_or("--header needs a value")?,
                ));
                i += 2;
            }
            "--record" => {
                record_to = Some(PathBuf::from(
                    mine.get(i + 1).ok_or("--record needs a value")?,
                ));
                i += 2;
            }
            "--from" => {
                from = Some(PathBuf::from(mine.get(i + 1).ok_or("--from needs a value")?));
                i += 2;
            }
            "--explain" => {
                explain = true;
                i += 1;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown argument: {other}"))
            }
            other => {
                sources.push(PathBuf::from(other));
                i += 1;
            }
        }
    }
    if headers.is_empty() {
        return Err("rebuild-check needs at least one --header: the surfaces are what a key is rebuilt from, and with none of them there is nothing to rebuild from".into());
    }

    println!("route libclang");

    // THE HEADERS FIRST, and a refusal is printed and survived: 066 measured
    // that three of libuv's ten headers cannot be parsed on their own, and the
    // answer for those is a surface from a header that reaches them. A run
    // that stopped on the first refusal could not ask the question at all.
    let mut surfaces: Vec<libclang::Surfaces> = Vec::new();
    let mut refused_headers = 0usize;
    let mut header_micros = 0u128;
    for header in &headers {
        let name = header.to_string_lossy().replace('\\', "/");
        match libclang::header_surface(header, &toolchain, &root) {
            Ok(s) => {
                header_micros += s.micros;
                surfaces.push(s);
            }
            Err(why) => {
                refused_headers += 1;
                println!("  {name}  REFUSED  {}", why.to_string().replace('\n', " "));
            }
        }
    }
    if surfaces.is_empty() {
        return Err(
            "no header answered on its own, so there is no surface to rebuild a key from".into(),
        );
    }
    println!(
        "{} of {} header(s) answered, in {} ms",
        headers.len() - refused_headers,
        headers.len(),
        benchmarking::ms(header_micros)
    );

    // The macro half of every file these parses reached, as it is NOW.
    let mut now_macros: std::collections::BTreeMap<String, identity::Identity> =
        std::collections::BTreeMap::new();
    for s in &surfaces {
        for (file, f) in &s.by_file {
            now_macros.insert(file.clone(), f.macro_identity.clone());
        }
    }

    if let Some(path) = &from {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let record = libclang::Record::parse(&text).map_err(|e| e.to_string())?;
        // SAID, NOT SILENTLY ABSORBED. A record made under another libclang or
        // another set of builtin headers is not comparable with these
        // surfaces, and every difference below would be attributable to that
        // rather than to the code.
        if record.parser != surfaces[0].parser {
            println!(
                "note: the record was written by {} and these surfaces come from {}, so a moved key below may be the parser and not the code",
                record.parser, surfaces[0].parser
            );
        }
        let resource_now = surfaces[0]
            .resource
            .as_ref()
            .map(|p| p.display().to_string().replace('\\', "/"));
        if record.resource != resource_now {
            println!(
                "note: the record was written under builtin headers {:?} and this run uses {:?}, so a moved key below may be those and not the code",
                record.resource, resource_now
            );
        }

        println!();
        println!("  {:<44} {:>9}  {}", "UNIT", "REBUILD", "VERDICT");
        let (mut same, mut moved, mut parse_me) = (0usize, 0usize, 0usize);
        let mut rebuild_micros = 0u128;
        for (source, was) in &record.units {
            if !sources.is_empty()
                && !sources
                    .iter()
                    .any(|s| s.to_string_lossy().replace('\\', "/") == *source)
            {
                continue;
            }
            match libclang::rebuild_key(
                Path::new(source),
                &toolchain,
                None,
                &was.own,
                &was.own_names,
                &was.reads,
                &record.macros,
                &surfaces,
            ) {
                Ok(r) => {
                    rebuild_micros += r.micros;
                    if r.identity == was.identity {
                        same += 1;
                        println!(
                            "  {:<44} {:>9}  same key {}",
                            source,
                            benchmarking::ms(r.micros),
                            r.identity.short()
                        );
                    } else {
                        moved += 1;
                        println!(
                            "  {:<44} {:>9}  MOVED {} -> {}",
                            source,
                            benchmarking::ms(r.micros),
                            was.identity.short(),
                            r.identity.short()
                        );
                        if explain {
                            println!("{}", r.canonical);
                        }
                    }
                }
                // NOT A FAILURE AND NOT A GUESS: the unit has to be parsed,
                // and saying which units those are is the measurement. A
                // scheme whose refusals cover every unit is the timestamp
                // rule with extra steps, and this is the column that shows it.
                Err(why) => {
                    parse_me += 1;
                    println!(
                        "  {:<44} {:>9}  must be parsed: {}",
                        source,
                        "-",
                        why.to_string().replace('\n', " ")
                    );
                }
            }
        }
        println!();
        println!(
            "{same} same, {moved} moved, {parse_me} must be parsed; {} ms of rebuilding over {} ms of header parsing",
            benchmarking::ms(rebuild_micros),
            benchmarking::ms(header_micros)
        );
        println!(
            "whether a moved key is right is not a question this command can answer: that is object bytes, and experiment 067 asks it"
        );
        return Ok(());
    }

    if sources.is_empty() {
        return Err(
            "rebuild-check needs at least one source to parse, or --from <record> to rebuild from"
                .into(),
        );
    }

    println!();
    println!(
        "  {:<40} {:>9} {:>9}  {}",
        "UNIT", "PARSE", "REBUILD", "VERDICT"
    );
    let mut record = libclang::Record {
        parser: surfaces[0].parser.clone(),
        resource: surfaces[0]
            .resource
            .as_ref()
            .map(|p| p.display().to_string().replace('\\', "/")),
        macros: now_macros.clone(),
        units: std::collections::BTreeMap::new(),
    };
    let (mut agree, mut disagree, mut parse_me) = (0usize, 0usize, 0usize);
    let (mut parse_micros, mut rebuild_micros) = (0u128, 0u128);
    for source in &sources {
        let name = source.to_string_lossy().replace('\\', "/");
        let v = libclang::view(source, &toolchain, &root, None)
            .map_err(|why| format!("{name}: {why}"))?;
        parse_micros += v.micros;
        record.units.insert(
            name.clone(),
            libclang::Recorded {
                own: v.own.clone(),
                identity: v.identity.clone(),
                own_names: v.own_names.clone(),
                reads: v.reads.clone(),
            },
        );
        match libclang::rebuild_key(
            source,
            &toolchain,
            None,
            &v.own,
            &v.own_names,
            &v.reads,
            &now_macros,
            &surfaces,
        ) {
            Ok(r) => {
                rebuild_micros += r.micros;
                if r.identity == v.identity {
                    agree += 1;
                    println!(
                        "  {:<40} {:>9} {:>9}  agree {}",
                        name,
                        benchmarking::ms(v.micros),
                        benchmarking::ms(r.micros),
                        r.identity.short()
                    );
                } else {
                    disagree += 1;
                    println!(
                        "  {:<40} {:>9} {:>9}  DISAGREE parse {} rebuild {}",
                        name,
                        benchmarking::ms(v.micros),
                        benchmarking::ms(r.micros),
                        v.identity.short(),
                        r.identity.short()
                    );
                    if explain {
                        println!("  --- what the parse keyed on ---");
                        println!("{}", v.canonical);
                        println!("  --- what the rebuild keyed on ---");
                        println!("{}", r.canonical);
                    }
                }
            }
            Err(why) => {
                parse_me += 1;
                println!(
                    "  {:<40} {:>9} {:>9}  must be parsed: {}",
                    name,
                    benchmarking::ms(v.micros),
                    "-",
                    why.to_string().replace('\n', " ")
                );
            }
        }
    }

    if let Some(path) = &record_to {
        let text = record.render().map_err(|e| e.to_string())?;
        std::fs::write(path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
        println!();
        println!(
            "wrote {} unit(s) and {} file(s) of macros to {}",
            record.units.len(),
            record.macros.len(),
            path.display()
        );
    }

    println!();
    println!(
        "{agree} agree, {disagree} disagree, {parse_me} must be parsed; {} ms of rebuilding against {} ms of parsing",
        benchmarking::ms(rebuild_micros),
        benchmarking::ms(parse_micros)
    );
    // WHAT THIS GREEN DOES NOT COVER, in the run that produces it.
    println!(
        "the macro half is not under test here: both sides took it from this same parse, so that comparison passed by construction. --from <record> is where it is asked"
    );
    if disagree > 0 {
        return Err(format!(
            "{disagree} unit(s) whose key rebuilt from the surfaces is not the key the parse computed - a rebuilt key that is a different key may not be served"
        ));
    }
    Ok(())
}

/// Both answers to "what does a C translation unit read", side by side.
///
/// The compiler and every flag come after `--` rather than from the
/// environment, deliberately. Experiment 008 established that a toolchain
/// configured by ambient state is a toolchain whose identity cannot be written
/// down, and this is the command that writes it down.
fn cmd_unit(args: &[String]) -> Result<(), String> {
    let split = args
        .iter()
        .position(|a| a == "--")
        .ok_or("unit needs the compiler and its flags after `--`")?;
    let (mine, theirs) = (&args[..split], &args[split + 1..]);
    let cc = theirs
        .first()
        .ok_or("nothing after `--`: name the compiler to use")?;
    let toolchain = units::Toolchain::new(cc.clone(), theirs[1..].to_vec());

    let mut sources: Vec<PathBuf> = Vec::new();
    let mut only: Option<units::Scheme> = None;
    let mut declarations = false;
    let mut fresh = false;
    let mut jobs: Option<usize> = None;
    let mut root = PathBuf::from(".");
    let mut explain = false;
    let mut cost = false;
    let mut route = native::Route::AstJson;
    let mut runs = 5usize;
    let mut catalogue: Option<PathBuf> = None;
    let mut i = 0;
    while i < mine.len() {
        match mine[i].as_str() {
            "--root" => {
                root = PathBuf::from(mine.get(i + 1).ok_or("--root needs a value")?);
                i += 2;
            }
            "--scheme" => {
                let v = mine.get(i + 1).ok_or("--scheme needs a value")?;
                if v == "declarations" {
                    declarations = true;
                } else if v == "both" {
                    only = None;
                } else {
                    only = Some(
                        units::Scheme::parse(v)
                            .ok_or_else(|| format!("unknown scheme: {v}"))?,
                    );
                }
                i += 2;
            }
            "--runs" => {
                runs = mine
                    .get(i + 1)
                    .ok_or("--runs needs a value")?
                    .parse()
                    .map_err(|_| "--runs needs a number")?;
                i += 2;
            }
            "--jobs" => {
                jobs = Some(
                    mine.get(i + 1)
                        .ok_or("--jobs needs a value")?
                        .parse()
                        .map_err(|_| "--jobs needs a number")?,
                );
                i += 2;
            }
            "--catalogue" => {
                catalogue = Some(PathBuf::from(
                    mine.get(i + 1).ok_or("--catalogue needs a value")?,
                ));
                i += 2;
            }
            "--derive" => {
                let v = mine.get(i + 1).ok_or("--derive needs a value")?;
                route = native::Route::parse(v).ok_or_else(|| {
                    format!("unknown route: {v}; `librarian routes` lists them")
                })?;
                i += 2;
            }
            "--explain" => {
                explain = true;
                i += 1;
            }
            // Bypass the fingerprint index and ask the compiler. For the
            // stability gate, which has to test that our derivation is
            // deterministic rather than that our cache agrees with itself.
            "--fresh" => {
                fresh = true;
                i += 1;
            }
            "--cost" => {
                cost = true;
                i += 1;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown argument: {other}"))
            }
            other => {
                sources.push(PathBuf::from(other));
                i += 1;
            }
        }
    }
    if sources.is_empty() {
        return Err("unit needs at least one C source file".into());
    }

    let catalogue = catalogue.unwrap_or_else(build::default_catalogue);
    let machine = assessments::saved_description(&catalogue);

    // Interface extraction is reported on its own, because what it produces is
    // a different shape: not one key over a set of files, but a key over this
    // unit's own declarations plus a citation of each declaration it uses.
    if declarations {
        // --jobs turns the cost report into a whole-batch measurement at that
        // level of parallelism; without it the per-unit table is unchanged.
        if let Some(jobs) = jobs {
            if !cost {
                return Err("--jobs is only meaningful with --cost".into());
            }
            // A BATCH FIGURE FROM ANOTHER ROUTE WOULD BE A FIGURE ABOUT
            // ANOTHER PARSER. This report measures the JSON route, and a
            // silent default is how a number ends up quoted against the
            // wrong route - which is exactly what `tools/efficiency.sh`
            // did to the C row.
            if !matches!(route, native::Route::AstJson) {
                return Err(format!(
                    "--jobs measures the ast-json route only, and you asked for \
{}; drop --jobs for the per-unit table, which honours every route",
                    route.name()
                ));
            }
            return unit_cost_batch(&sources, &toolchain, &root, jobs, runs);
        }
        return unit_declarations(
            &sources, &toolchain, &root, &catalogue, machine, explain, cost, runs, fresh, route,
        );
    }
    if cost {
        return unit_cost(&sources, &toolchain, runs);
    }

    let schemes = match only {
        Some(s) => vec![s],
        None => vec![units::Scheme::Closure, units::Scheme::Preprocessed],
    };

    println!(
        "{:<28} {:<14} {:<14} {:>5} {:>8}",
        "UNIT", "SCHEME", "IDENTITY", "FILES", "MS"
    );
    for source in &sources {
        for scheme in &schemes {
            let u = units::identify(source, &toolchain, *scheme, machine.clone())
                .map_err(|e| e.to_string())?;
            println!(
                "{:<28} {:<14} {:<14} {:>5} {:>8}",
                u.source.to_string_lossy().replace('\\', "/"),
                // What the unit says it is, not what we asked for. They cannot
                // disagree today, and a field nobody reads is how they start to.
                u.scheme.name(),
                u.identity.short(),
                u.inputs.len(),
                benchmarking::ms(u.micros)
            );
            if explain {
                for line in u.canonical.lines() {
                    println!("    {line}");
                }
                println!();
            }
        }
    }
    Ok(())
}

/// What a whole batch of units costs at a given level of parallelism.
///
/// Plan 3 item B. Every figure before this was one unit at a time, and the
/// baseline here is deliberately a batch at **one** job rather than the sum of
/// per-unit medians: comparing a sum against a wall time would mix two
/// different things and the ratio would be meaningless.
fn unit_cost_batch(
    sources: &[PathBuf],
    toolchain: &units::Toolchain,
    root: &Path,
    jobs: usize,
    runs: usize,
) -> Result<(), String> {
    if runs < 2 {
        return Err("--runs must be at least 2: one run is not a measurement".into());
    }
    let scratch = std::env::temp_dir().join("librarian-unit-batch");
    std::fs::create_dir_all(&scratch).map_err(|e| format!("cannot create {scratch:?}: {e}"))?;
    let headers = interface::headers_of(root).map_err(|e| e.to_string())?;

    // Each unit gets its own object and expansion path. Sharing one would be
    // harmless serially and a race at eight jobs — the kind of defect that
    // shows up as a number rather than as an error.
    let object = |s: &Path| -> PathBuf {
        let stem = s.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        scratch.join(format!("{stem}.o"))
    };

    // Min and max as well as the median. The first run of experiment 013
    // reported cold taxes of 91, 115, 90, 129 and 109 percent across five
    // levels of parallelism — not monotonic, which is the signature of noise
    // comparable to the effect. Quoting those medians against each other
    // without a spread would be exactly the single-figure mistake gate 2
    // exists to stop, one level up.
    let series = |what: &str,
                  f: &(dyn Fn() -> std::io::Result<u128> + Sync)|
     -> Result<units::Spread, String> {
        let mut taken = Vec::with_capacity(runs);
        for _ in 0..runs {
            taken.push(f().map_err(|e| format!("{what}: {e}"))?);
        }
        taken.sort_unstable();
        Ok(units::Spread {
            runs,
            min: taken[0],
            median: taken[taken.len() / 2],
            max: taken[taken.len() - 1],
        })
    };

    let compile = series("compile", &|| {
        units::batch(sources, jobs, |s| {
            units::compile_cost(s, toolchain, &object(s)).map(|_| ())
        })
    })?;
    let syntax = series("syntax", &|| {
        units::batch(sources, jobs, |s| units::syntax_only_cost(s, toolchain).map(|_| ()))
    })?;
    let extract = series("extract", &|| {
        units::batch(sources, jobs, |s| {
            interface::view(s, toolchain, root, None).map(|_| ())
        })
    })?;

    // The warm arm needs its own index, populated first, so the measurement is
    // the steady state rather than a first derivation.
    let index = catalogue::Catalogue::open(scratch.join("fingerprints"));
    units::batch(sources, 1, |s| {
        interface::key(s, toolchain, root, &headers, None, Some(&index)).map(|_| ())
    })
    .map_err(|e| e.to_string())?;
    let warm = series("warm", &|| {
        units::batch(sources, jobs, |s| {
            interface::key(s, toolchain, root, &headers, None, Some(&index)).map(|_| ())
        })
    })?;

    println!(
        "{:>5} {:>10} {:>10} {:>10} {:>9} {:>9} {:>9} {:>8}",
        "JOBS", "COMPILE", "SYNTAX", "EXTRACT", "WARM", "COLD TAX", "WARM TAX", "SPREAD"
    );
    // The spread reported is the worst of the two arms the cold tax is built
    // from, because that is the one that decides whether a difference between
    // two rows is a difference at all.
    let worst_spread = compile.spread_pct().max(extract.spread_pct());
    println!(
        "{:>5} {:>7} ms {:>7} ms {:>7} ms {:>6} ms {:>8.0}% {:>8.2}% {:>7.0}%",
        jobs,
        benchmarking::ms(compile.median),
        benchmarking::ms(syntax.median),
        benchmarking::ms(extract.median),
        benchmarking::ms(warm.median),
        if compile.median > 0 {
            extract.median as f64 / compile.median as f64 * 100.0
        } else {
            0.0
        },
        if compile.median > 0 {
            warm.median as f64 / compile.median as f64 * 100.0
        } else {
            0.0
        },
        worst_spread
    );
    // The band the cold tax could be anywhere in, given those spreads. A row
    // whose band overlaps another row's is not a different number from it.
    if compile.median > 0 && compile.min > 0 {
        println!(
            "{:>5} cold tax band {:.0}%-{:.0}%, from extract {}-{} ms over compile {}-{} ms",
            "",
            extract.min as f64 / compile.max as f64 * 100.0,
            extract.max as f64 / compile.min as f64 * 100.0,
            benchmarking::ms(extract.min),
            benchmarking::ms(extract.max),
            benchmarking::ms(compile.min),
            benchmarking::ms(compile.max)
        );
    }
    Ok(())
}

/// Interface extraction, per unit: what each project header publishes and which
/// of those declarations this unit actually uses.
fn unit_declarations(
    sources: &[PathBuf],
    toolchain: &units::Toolchain,
    root: &Path,
    catalogue_root: &Path,
    machine: Option<identity::Identity>,
    explain: bool,
    cost: bool,
    runs: usize,
    fresh: bool,
    route: native::Route,
) -> Result<(), String> {
    // A ROUTE THAT PUBLISHES NOTHING CANNOT BE GATED, AND SAYING SO IS THE
    // WHOLE POINT. Deriving by another route and printing a verdict would be
    // a report about a parser nobody asked for.
    if matches!(route, native::Route::OwnParse) {
        return Err(format!(
            "the {} route keys a unit by what it reads and renders no published \
surface, so this command's consistency gate has nothing to compare; \
`librarian build-c --derive own-parse` is where that route is used",
            route.name()
        ));
    }
    // WHICH PARSER ANSWERED, printed before any figure. A table that does not
    // say which route produced it is a table that can be quoted against the
    // wrong one.
    println!("route {}", route.name());
    if cost {
        println!(
            "{:<18} {:>9} {:>8} {:>7} {:>7} {:>8} {:>8} {:>8}",
            "UNIT", "EXTRACT", "WARM", "PARSE", "WALK", "SYNTAX", "COMPILE", "DUMP KB"
        );
        let scratch = std::env::temp_dir().join("librarian-unit-cost");
        std::fs::create_dir_all(&scratch).map_err(|e| format!("cannot create {scratch:?}: {e}"))?;
        let (mut extract_total, mut compile_total, mut dump_total) = (0u128, 0u128, 0usize);
        let (mut syntax_total, mut ours_total, mut warm_total) = (0u128, 0u128, 0u128);
        // A catalogue of its own, so the warm figure measures this index and
        // not whatever a previous run happened to leave lying about.
        let index = catalogue::Catalogue::open(scratch.join("fingerprints"));
        let headers = interface::headers_of(root).map_err(|e| e.to_string())?;
        for source in sources {
            let extract = units::series(runs, || {
                native::view_by(route, source, toolchain, root, None).map(|v| v.micros)
            })
            .map_err(|e| e.to_string())?;
            let compile = units::series(runs, || {
                units::compile_cost(source, toolchain, &scratch.join("unit.o"))
            })
            .map_err(|e| e.to_string())?;
            let syntax = units::series(runs, || units::syntax_only_cost(source, toolchain))
                .map_err(|e| e.to_string())?;
            let view = native::view_by(route, source, toolchain, root, None)
                .map_err(|e| e.to_string())?;
            // Populate, then measure the steady state: what it costs to ask
            // when the bytes have not moved. This is the figure comparable to
            // C#'s 4.2 ms recognition, and the one 010 did not have.
            native::keyed_by(route, source, toolchain, root, &headers, None, Some(&index))
                .map_err(|e| e.to_string())?;
            let warm = units::series(runs, || {
                native::keyed_by(route, source, toolchain, root, &headers, None, Some(&index))
                    .map(|k| k.micros)
                    .map_err(|e| std::io::Error::other(e.to_string()))
            })
            .map_err(|e| e.to_string())?;
            warm_total += warm.median;
            extract_total += extract.median;
            compile_total += compile.median;
            syntax_total += syntax.median;
            ours_total += view.phases.ours();
            dump_total += view.dump_bytes;
            println!(
                "{:<18} {:>6} ms {:>5} ms {:>4} ms {:>4} ms {:>5} ms {:>5} ms {:>8}",
                source.to_string_lossy().replace('\\', "/"),
                benchmarking::ms(extract.median),
                benchmarking::ms(warm.median),
                benchmarking::ms(view.phases.parse),
                benchmarking::ms(view.phases.walk),
                benchmarking::ms(syntax.median),
                benchmarking::ms(compile.median),
                view.dump_bytes / 1024
            );
        }
        println!();
        println!("  units              {}", sources.len());
        println!("  extract total      {} ms", benchmarking::ms(extract_total));
        println!("  compile total      {} ms", benchmarking::ms(compile_total));
        println!(
            "  parse only         {} ms   (the compiler understanding the unit, no AST written)",
            benchmarking::ms(syntax_total)
        );
        println!(
            "  ours of that       {} ms   (reading the JSON back and walking it)",
            benchmarking::ms(ours_total)
        );
        println!("  AST read           {} KB of JSON", dump_total / 1024);
        // The three numbers that say which fix is the right one: what the
        // compiler has to do anyway, what writing the AST out adds, and what we
        // spend reading it back.
        let serialising = extract_total.saturating_sub(syntax_total + ours_total);
        println!(
            "  writing it out     {} ms   (extract, less parsing and less our own work)",
            benchmarking::ms(serialising)
        );
        if compile_total > 0 {
            let share = extract_total as f64 / compile_total as f64;
            println!("  asking costs       {:.0}% of doing", share * 100.0);
            if share >= 1.0 {
                // A hit rate cannot exceed 100%, so there is no rate at which
                // this pays. Saying "pays above a 110% hit rate" would dress a
                // loss up as a threshold.
                println!(
                    "  verdict            NO HIT RATE PAYS: asking the compiler costs more \
                     than letting it compile"
                );
            } else {
                println!(
                    "  verdict            pays above a {:.0}% hit rate",
                    share * 100.0
                );
            }
            let floor = (syntax_total + ours_total) as f64 / compile_total as f64;
            println!(
                "  the floor          {:.0}% of a compile, if the AST were never serialised",
                floor * 100.0
            );
            // The steady state, which is the figure C# is measured on. 010
            // compared C's cold derivation against C#'s warm consult, which
            // overstated the gap; this is the comparable number.
            println!();
            println!(
                "  warm total         {} ms   (the fingerprint index answering, no compiler)",
                benchmarking::ms(warm_total)
            );
            let warm_share = warm_total as f64 / compile_total as f64;
            println!(
                "  consulting costs   {:.2}% of a compile, so it pays above a {:.2}% hit rate",
                warm_share * 100.0,
                warm_share * 100.0
            );
            if warm_total > 0 {
                println!(
                    "  warm is            {:.0}x cheaper than deriving the same key",
                    extract_total as f64 / warm_total as f64
                );
            }
        }
        return Ok(());
    }

    let index = catalogue::Catalogue::open(catalogue_root);
    // Once for the whole run, not once per unit. The count is printed because
    // the fingerprint covers every project header whether a unit includes it or
    // not, and that is the figure that says how broad the invalidation is.
    let headers = interface::headers_of(root).map_err(|e| e.to_string())?;
    println!(
        "fingerprint covers {} project header(s) at {}",
        headers.count,
        headers.digest.short()
    );
    // OWN is the other half of the key, and worth a column of its own: when
    // something propagated that should not have, the first question is whether
    // the change landed in this unit or in a declaration it cites, and these
    // two columns answer it without reading the stream.
    println!(
        "{:<20} {:<14} {:<14} {:>5} {:>5} {:>8} {:>8}  {}",
        "UNIT", "IDENTITY", "OWN", "PUBLD", "USES", "DUMP KB", "MS", "FROM"
    );
    let mut views = Vec::new();
    for source in sources {
        let keyed = native::keyed_by(
            route,
            source,
            toolchain,
            root,
            &headers,
            machine.clone(),
            if fresh { None } else { Some(&index) },
        )
        .map_err(|e| e.to_string())?;
        // A remembered key has no AST behind it, by design — that is the saving.
        // So the row shows what is actually known rather than re-deriving the
        // detail just to fill columns.
        let Some(v) = keyed.view.as_ref() else {
            println!(
                "{:<20} {:<14} {:<14} {:>5} {:>5} {:>8} {:>8}  index",
                source.to_string_lossy().replace('\\', "/"),
                keyed.identity.short(),
                "-",
                "-",
                "-",
                "-",
                benchmarking::ms(keyed.micros)
            );
            continue;
        };
        println!(
            "{:<20} {:<14} {:<14} {:>5} {:>5} {:>8} {:>8}  {}",
            v.source.to_string_lossy().replace('\\', "/"),
            v.identity.short(),
            v.own.short(),
            v.published.len(),
            v.uses.len(),
            v.dump_bytes / 1024,
            benchmarking::ms(keyed.micros),
            if keyed.remembered { "index" } else { "compiler" }
        );
        for (name, id) in &v.uses {
            println!("{:<20}   uses {} at {}", "", name, id.short());
        }
        if explain {
            println!("    --- what the project headers publish ---");
            for p in v.published.values() {
                println!(
                    "    {:<16} {}  from {}{}",
                    p.name,
                    p.identity.short(),
                    p.file,
                    if v.uses.iter().any(|(n, _)| n == &p.name) {
                        ""
                    } else {
                        "   (not used here)"
                    }
                );
            }
            println!("    --- the key ---");
            for line in v.canonical.lines() {
                println!("    {line}");
            }
            println!();
        }
        views.push(v.clone());
    }

    // The gate the mechanism rests on. If a declaration hashes differently
    // depending on which unit the compiler was asked about, then "what this
    // header publishes" is not a property of the header and nothing above it
    // means anything.
    let disagreements = interface::published_consistently(&views);
    println!();
    if views.len() < sources.len() {
        // A remembered key carries no AST, so the gate has nothing to compare
        // for those units. Saying "consistent" would be claiming a check that
        // did not run.
        println!(
            "note: {} of {} keys came from the index, so the consistency gate below              speaks only for the {} that were derived",
            sources.len() - views.len(),
            sources.len(),
            views.len()
        );
    }
    if views.is_empty() {
        println!("not checked: every key came from the index, so no declaration was read");
    } else if disagreements.is_empty() {
        println!(
            "published consistently: every declaration hashed the same from all {} units read",
            views.len()
        );
    } else {
        println!("INCONSISTENT - a declaration's identity depends on who read it:");
        for (name, ids) in &disagreements {
            println!("  {name}: {}", ids.join(", "));
        }
        return Err("the published surface is not a property of the header".into());
    }
    Ok(())
}

/// The deciding number for Plan 2 item E: is a preprocessor run cheaper than
/// the compile it might avoid?
fn unit_cost(sources: &[PathBuf], toolchain: &units::Toolchain, runs: usize) -> Result<(), String> {
    if runs < 2 {
        return Err("--runs must be at least 2: one run is not a measurement".into());
    }
    let scratch = std::env::temp_dir().join("librarian-unit-cost");
    std::fs::create_dir_all(&scratch).map_err(|e| format!("cannot create {scratch:?}: {e}"))?;

    println!(
        "{:<26} {:>9} {:>13} {:>10} {:>13} {:>8}",
        "UNIT", "CLOSURE", "PREPROCESSED", "COMPILE", "COMPILE(.i)", "SPREAD"
    );
    let (mut closure_total, mut pre_total, mut compile_total) = (0u128, 0u128, 0u128);
    let (mut split_pre_total, mut split_compile_total) = (0u128, 0u128);
    let mut runs_used = 0usize;
    for source in sources {
        let object = scratch.join("unit.o");
        let closure = units::series(runs, || {
            units::identify(source, toolchain, units::Scheme::Closure, None).map(|u| u.micros)
        })
        .map_err(|e| e.to_string())?;
        let pre = units::series(runs, || {
            units::identify(source, toolchain, units::Scheme::Preprocessed, None).map(|u| u.micros)
        })
        .map_err(|e| e.to_string())?;
        let compile = units::series(runs, || units::compile_cost(source, toolchain, &object))
            .map_err(|e| e.to_string())?;

        // The same work, split in two: preprocess to a file, then compile that
        // instead of the source. On a miss this is what the exact scheme really
        // costs, because the compile was going to preprocess anyway.
        let expansion = scratch.join("unit.i");
        let mut split_pre = Vec::with_capacity(runs);
        let mut split_compile = Vec::with_capacity(runs);
        for _ in 0..runs {
            let (a, b) = units::split_compile_cost(source, toolchain, &expansion, &object)
                .map_err(|e| e.to_string())?;
            split_pre.push(a);
            split_compile.push(b);
        }
        split_pre.sort_unstable();
        split_compile.sort_unstable();
        let split_pre_median = split_pre[split_pre.len() / 2];
        let split_compile_median = split_compile[split_compile.len() / 2];

        closure_total += closure.median;
        pre_total += pre.median;
        compile_total += compile.median;
        split_pre_total += split_pre_median;
        split_compile_total += split_compile_median;
        runs_used = closure.runs.min(pre.runs).min(compile.runs);
        println!(
            "{:<26} {:>6} ms {:>10} ms {:>7} ms {:>10} ms {:>7.0}%",
            source.to_string_lossy().replace('\\', "/"),
            benchmarking::ms(closure.median),
            benchmarking::ms(pre.median),
            benchmarking::ms(compile.median),
            benchmarking::ms(split_compile_median),
            compile.spread_pct()
        );
    }

    println!();
    println!("  units              {}", sources.len());
    // The count the measurement used, not the one the argument asked for.
    println!("  runs each          {runs_used}, median reported");
    println!("  closure total      {} ms", benchmarking::ms(closure_total));
    println!("  preprocessed total {} ms", benchmarking::ms(pre_total));
    println!("  compile total      {} ms", benchmarking::ms(compile_total));
    println!();

    if compile_total == 0 || pre_total == 0 || split_compile_total == 0 {
        return Err("a zero total means the measurement did not run".into());
    }

    // The two schemes cost about the same, and the reason is worth stating:
    // -MM runs the preprocessor too. The conservative option was supposed to be
    // the cheap one, and its only advantage over the exact one was cost.
    let difference = pre_total as i128 - closure_total as i128;
    println!(
        "  the exact scheme costs {} ms {} than the conservative one, {:.1}% of a compile",
        benchmarking::ms(difference.unsigned_abs()),
        if difference > 0 { "more" } else { "less" },
        difference.abs() as f64 / compile_total as f64 * 100.0
    );
    println!();

    // Item E's question, asked twice, because the answer depends on whether the
    // preprocessor run is thrown away or handed to the compiler.
    let naive = pre_total as f64 / compile_total as f64;
    println!("  === if the preprocessor run is discarded ===");
    println!(
        "  asking costs       {:.0}% of doing, so it only pays above a {:.0}% hit rate",
        naive * 100.0,
        naive * 100.0
    );
    println!();
    println!("  === if the compiler is handed the expansion instead ===");
    println!(
        "  preprocess         {} ms, then compile the expansion {} ms, total {} ms",
        benchmarking::ms(split_pre_total),
        benchmarking::ms(split_compile_total),
        benchmarking::ms(split_pre_total + split_compile_total)
    );
    let marginal = (split_pre_total + split_compile_total) as i128 - compile_total as i128;
    println!(
        "  against a straight compile of {} ms: {} {} ms, {:.1}% of a compile",
        benchmarking::ms(compile_total),
        if marginal > 0 { "costing" } else { "saving" },
        benchmarking::ms(marginal.unsigned_abs()),
        marginal.abs() as f64 / compile_total as f64 * 100.0
    );
    let breakeven = marginal as f64 / split_compile_total as f64;
    if breakeven <= 0.0 {
        println!(
            "  verdict            the exact option is FREE: preprocessing separately costs no \
             more than letting the compile do it, so any hit rate above zero pays"
        );
    } else {
        println!(
            "  verdict            the exact option pays above a {:.0}% hit rate",
            breakeven * 100.0
        );
    }
    Ok(())
}

fn cmd_explain(args: &[String]) -> Result<(), String> {
    let csproj = args
        .first()
        .ok_or("explain needs a path to a .csproj")
        .map(PathBuf::from)?;
    let catalogue = match args.iter().position(|a| a == "--catalogue") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--catalogue needs a value")?),
        None => build::default_catalogue(),
    };
    let machine = assessments::saved_description(&catalogue);
    let (known, unknown) =
        build::known_interfaces(&csproj, &catalogue).map_err(|e| e.to_string())?;
    let (work, _) = build::identify(&csproj, machine, &known).map_err(|e| e.to_string())?;
    print!("{}", work.canonical());
    println!("\nidentity\t{}", work.identity());

    // A key printed as if it were complete, when a citation's interface is not
    // held yet, would explain a recognition that cannot happen.
    if !unknown.is_empty() {
        println!(
            "\nincomplete\tnot in the catalogue yet, so this key is not the one a build \
             would use: {}",
            unknown.join(", ")
        );
    }
    Ok(())
}

/// Compile a list of units in ONE process, which is what makes header sharing
/// measurable and checkable.
///
/// `librarian cc` is one unit per process, and a shelf of preprocessed includes
/// can never hit there: include guards mean each header is read once per unit
/// anyway. The saving is across units, so measuring it needs a batch - and so
/// does checking it, because the gate is that every object and every key comes
/// out identical whether the shelf was on or off.
///
/// `--rows` writes each unit's published surface, so the gate can compare keys
/// and not only object bytes.
fn cmd_cc_batch(args: &[String]) -> Result<(), String> {
    let mut obj: Option<PathBuf> = None;
    let mut rows: Option<PathBuf> = None;
    let mut share = false;
    let mut budget = 0usize;
    let mut stage = false;
    let mut flags: Vec<String> = Vec::new();
    let mut sources: Vec<String> = Vec::new();
    // Two lists, each introduced by its own flag, because the toolchain's flags
    // and the sources cannot be told apart by shape: `-D_GNU_SOURCE` and
    // `idna.c` are both just words.
    let mut list = 0u8;
    let mut i = 0;
    while i < args.len() {
        let need = |i: usize| -> Result<&String, String> {
            args.get(i + 1).ok_or_else(|| format!("{} needs a value", args[i]))
        };
        match args[i].as_str() {
            "--obj" => {
                obj = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--rows" => {
                rows = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--budget" => {
                budget = need(i)?.parse().map_err(|_| "--budget needs a number")?;
                i += 2;
            }
            "--share-headers" => {
                share = true;
                i += 1;
            }
            "--stage-timing" => {
                stage = true;
                i += 1;
            }
            "--flags" => {
                list = 1;
                i += 1;
            }
            "--sources" => {
                list = 2;
                i += 1;
            }
            other => {
                match list {
                    1 => flags.push(other.to_string()),
                    2 => sources.push(other.to_string()),
                    _ => {
                        return Err(format!(
                            "{other}: say --flags or --sources before a list of either"
                        ))
                    }
                }
                i += 1;
            }
        }
    }
    if sources.is_empty() {
        return Err("cc-batch needs --sources <file.c>...".into());
    }
    let obj = obj.ok_or("cc-batch needs --obj <dir> to write the objects into")?;
    std::fs::create_dir_all(&obj).map_err(|e| format!("{}: {e}", obj.display()))?;
    if let Some(r) = &rows {
        std::fs::create_dir_all(r).map_err(|e| format!("{}: {e}", r.display()))?;
    }
    // G-28: THE SHELF IS READ FROM THE ROW DIRECTORY BEFORE ANYTHING IS
    // COMPILED, and written back to it afterwards. `--rows` is the directory
    // two processes share in this command, so it is where state that outlives
    // a process belongs; with no `--rows` the shelf is this process's own and
    // the row stays exactly as it was.
    //
    // WHAT IS PRINTED IS WHAT HAPPENED. A shelf read is three numbers - held,
    // kept and stale - and the third is the one that matters: an entry whose
    // headers have changed since is DROPPED, by content and not by timestamp,
    // which is `crate::cc::shelf` writing down why.
    let shelf_file = rows.as_ref().map(|r| r.join("headers.shelf"));
    if share {
        match &shelf_file {
            None => cc::pp::share_headers(budget),
            Some(f) => match cc::pp::load_shelf(f, budget) {
                Ok(l) => {
                    if l.held > 0 {
                        println!(
                            "shelf	reused={}	stale={}	of={}	tokens={}	from={}",
                            l.kept,
                            l.stale,
                            l.held,
                            l.tokens,
                            f.display()
                        );
                    }
                }
                Err(why) => {
                    // A SHELF THAT CANNOT BE READ IS REPORTED AND NOT FATAL.
                    // The answer to a corrupt cache is to preprocess again,
                    // which is what `load_shelf` has already left set up -
                    // but a cache that is silently never used is a
                    // performance bug nobody can see.
                    println!("shelf	unusable	{}	{why}", f.display());
                }
            },
        }
    }

    let started = std::time::Instant::now();
    for s in &sources {
        let stem = Path::new(s)
            .file_stem()
            .map(|x| x.to_string_lossy().to_string())
            .ok_or_else(|| format!("{s}: no file name"))?;
        let mut a = flags.clone();
        if stage {
            a.push("--stage-timing".into());
        }
        a.push("-c".into());
        a.push("-o".into());
        a.push(obj.join(format!("{stem}.o")).display().to_string());
        if let Some(r) = &rows {
            a.push("--publish".into());
            a.push(r.join(format!("{stem}.rows")).display().to_string());
        }
        a.push(s.clone());
        cc::driver::run(&a).map_err(|e| format!("{s}: {e}"))?;
    }
    let wall = started.elapsed();

    println!(
        "batch\t{}\tunits\t{}\tms\tshare={}",
        sources.len(),
        wall.as_millis(),
        share
    );
    if let Some(r) = cc::pp::shelf_report() {
        // Reported, not assumed. A shelf that held nothing and a shelf that hit
        // on everything both finish the build; only these numbers say which.
        println!(
            "shelf\thits={}\tmisses={}\tentries={}\tkept={}\trefused={}\ttokens_held={}",
            r.hits, r.misses, r.entries, r.kept, r.refused, r.held_tokens
        );
    }
    if let Some(f) = &shelf_file {
        match cc::pp::save_shelf(f) {
            Ok(w) if w.entries > 0 => println!(
                "shelf	saved={}	tokens={}	bytes={}	to={}",
                w.entries,
                w.tokens,
                w.bytes,
                f.display()
            ),
            Ok(_) => {}
            Err(why) => println!("shelf	not saved	{}	{why}", f.display()),
        }
    }
    Ok(())
}

/// Build C translation units, reporting what the build cost and what followed
/// it as two numbers that are never added together for the reader.
fn cmd_build_c(args: &[String]) -> Result<(), String> {
    let split = args
        .iter()
        .position(|a| a == "--")
        .ok_or("build-c needs the compiler and its flags after `--`")?;
    let (mine, theirs) = (&args[..split], &args[split + 1..]);
    let cc = theirs
        .first()
        .ok_or("nothing after `--`: name the compiler to use")?;
    let toolchain = units::Toolchain::new(cc.clone(), theirs[1..].to_vec());

    let mut sources: Vec<PathBuf> = Vec::new();
    let mut root = PathBuf::from(".");
    let mut catalogue: Option<PathBuf> = None;
    let mut jobs = 1usize;
    let mut policy = native::Policy::Deferred;
    let mut per_unit = false;
    // The system include path for our own compiler, which `--policy published`
    // needs and nothing else does. Declared on the command line rather than
    // discovered, because it changes the key: `src/cc/sysinclude.sh` is how a
    // caller finds it, and it reads the list out of the toolchain standing next
    // to us rather than guessing /usr/include.
    let mut ours = interface::Ours::default();
    // G-24, AND THE REASON IT WAS NOT THIS BEFORE IS GONE.
    //
    // Principle 9 says the cheap route has to be the WIRED one, and this
    // command defaulted to the route measured at 74.8% of a compile while the
    // cheap one - a function call in this binary rather than a compiler
    // process reading back tens of megabytes of AST JSON - sat behind a flag
    // at 7.4%.
    //
    // What kept it behind the flag was a known missed change: a `static
    // inline` body in a header was said not to be in the published key, so an
    // edit to one moved every includer's object and no includer's key.
    // MEASURED 2026-12-05, four builds in a row: cold compiles, unchanged
    // recognises, a changed `static inline` BODY compiles, and it recognises
    // again after. `publish::render_row` carries a digest of the body, so the
    // surface moves when the body does. That was the whole of the objection.
    //
    // WHAT IS STILL TRUE IS SAID OUT LOUD on every build that uses it: this
    // route has been through 8 commits of libuv, not the 100 the ast-json
    // route has, and a unit our compiler cannot describe falls back to
    // ast-json and is reported as `fellback`. `--derive ast-json` is one flag.
    let mut route = native::Route::OwnParse;
    let mut share_headers = false;
    let mut i = 0;
    while i < mine.len() {
        let need = |i: usize| -> Result<&String, String> {
            mine.get(i + 1).ok_or_else(|| format!("{} needs a value", mine[i]))
        };
        match mine[i].as_str() {
            "--root" => {
                root = PathBuf::from(need(i)?);
                i += 2;
            }
            "--catalogue" => {
                catalogue = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--jobs" => {
                let v = need(i)?;
                // `auto` asks the machine. Anything else is a number and
                // is obeyed: schedule.rs never overrides what a person
                // said, it only says what it would have chosen.
                if v == "auto" {
                    jobs = 0;
                } else {
                    jobs = v.parse().map_err(|_| "--jobs needs a number or auto")?;
                }
                i += 2;
            }
            "--policy" => {
                let v = need(i)?;
                policy = native::Policy::parse(v)
                    .ok_or_else(|| format!("unknown policy: {v}"))?;
                i += 2;
            }
            // Which units, not how many. A replay has to compare this set
            // against the set the timestamp rule would have rebuilt, and a
            // count cannot say whether identity rebuilt something the
            // timestamp rule did not — which is a correctness claim, not a
            // performance one.
            "--per-unit" => {
                per_unit = true;
                i += 1;
            }
            "--key-isystem" => {
                ours.sysinclude.push(PathBuf::from(need(i)?));
                i += 2;
            }
            // THE ASSEMBLER OUR COMPILER HANDS ITS OUTPUT TO, declared for the
            // same reason the include path is: it changes the object, so it is
            // a fact in the key rather than whatever `as` happens to mean on
            // the machine. On a host with no `as` at all,
            // `--key-assembler clang --key-assembler-flag --target=x86_64-unknown-linux-gnu`
            // is one.
            "--key-assembler" => {
                ours.assembler = Some(need(i)?.clone());
                i += 2;
            }
            "--key-assembler-flag" => {
                ours.assembler_flags.push(need(i)?.clone());
                i += 2;
            }
            "--derive" => {
                let v = need(i)?;
                route = native::Route::parse(v)
                    .ok_or_else(|| format!("unknown derivation route: {v}"))?;
                i += 2;
            }
            // Only our own compiler can use it, so it is only worth anything
            // under `--derive own-parse`. Harmless otherwise: the shelf stays
            // empty because nothing asks it anything.
            "--share-headers" => {
                share_headers = true;
                i += 1;
            }
            other if other.starts_with("--") => return Err(format!("unknown argument: {other}")),
            other => {
                sources.push(PathBuf::from(other));
                i += 1;
            }
        }
    }
    if sources.is_empty() {
        return Err("build-c needs at least one C or C++ source file".into());
    }
    let catalogue_root = catalogue.unwrap_or_else(build::default_catalogue);
    let shelf = catalogue::Catalogue::open(&catalogue_root);
    let machine = assessments::saved_description(&catalogue_root);

    if (policy == native::Policy::Published || route == native::Route::OwnParse)
        && ours.sysinclude.is_empty()
    {
        // ASK THE TOOLCHAIN BEFORE REFUSING, because own-parse is now the
        // default and a default that refuses until the caller runs a shell
        // script by hand is a default in name only. `Ours::asked_of` puts
        // `src/cc/sysinclude.sh`'s own question to the compiler named after
        // `--` on this command line - it is not a guess and not the
        // environment, it is that compiler's answer about itself.
        //
        // And it is PRINTED, every time, because it is a fact in the key. A
        // key fact nobody is shown is ambient state wearing a declaration's
        // clothes, which is the whole thing identity.rs forbids.
        let cxx = sources.iter().any(|s| interface::is_cxx(s));
        ours.sysinclude = interface::Ours::asked_of(&toolchain.cc, cxx);
        if ours.sysinclude.is_empty() {
            return Err("deriving the key with our own compiler needs the system include path, and asking the toolchain for it produced nothing: pass --key-isystem <dir> for each directory `src/cc/sysinclude.sh` prints, or ask for the other route with --derive ast-json. Guessing it would put a wrong fact in every key."
                .into());
        }
        println!(
            "asked     {} for its {} include path: {}",
            toolchain.cc,
            if cxx { "c++" } else { "c" },
            ours.sysinclude
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    if share_headers {
        cc::pp::share_headers(0);
    }
    // `--jobs auto` left this at 0, which means "ask the machine". The
    // plan is printed whether or not it decided, because a number chosen
    // for a person is worth nothing if they cannot see what it was chosen
    // from - and because the filesystem proposal is the largest saving
    // this program can point at.
    if jobs == 0 {
        let described = assessments::assess_for(&[root.clone()]);
        let plan = schedule::plan(&described, sources.len(), None);
        println!("{}", plan.line());
        for p in &plan.proposals {
            println!("propose  {p}");
        }
        jobs = plan.jobs;
    }
    let outcome = native::build(
        &sources,
        &toolchain,
        &root,
        &shelf,
        machine,
        jobs,
        policy,
        &ours,
        route,
    )
    .map_err(|e| e.to_string())?;

    println!("route     {}", route.name());
    if let Some(r) = cc::pp::shelf_report() {
        println!(
            "shelf     hits={} misses={} entries={} kept={} refused={} tokens_held={}",
            r.hits, r.misses, r.entries, r.kept, r.refused, r.held_tokens
        );
    }
    if route == native::Route::OwnParse {
        // Still loud, and now it is the DEFAULT being declared rather than a
        // flag being warned about. 038 measured 4 units served from the shelf
        // whose objects had moved, on the commit that edits `src/queue.h` -
        // ten `static inline` functions whose bodies were said not to be in
        // the published key. That is fixed and measured: `publish::render_row`
        // carries a digest of each body, and four builds in a row on
        // 2026-12-05 compiled cold, recognised unchanged, COMPILED after only
        // a `static inline` body moved, and recognised again after. What is
        // left to say is the evidence that is thinner, which is this.
        eprintln!(
            "NOTE: this build keyed its units with our own compiler, which is \
the default because it costs 7.4% of a compile against the ast-json route's \
74.8% - principle 9. Both of 020's gates pass over 8 commits of libuv - 233 \
units served from the shelf, all byte-identical, nothing rebuilt that the \
timestamp rule would have skipped - and that is 8 commits, not the 100 the \
ast-json route is measured over. A unit our compiler cannot describe is keyed \
by the ast-json route instead and reported as `fellback`; libuv needs that for \
3 of its 35. `--derive ast-json` asks for the other one. See \
experiments/038-wiring-the-own-parse-key/RESULT.md."
        );
    }
    println!(
        "{:<8} {:>6} {:>11} {:>9} {:>8} {:>11} {:>11} {:>11}",
        "POLICY", "UNITS", "RECOGNISED", "COMPILED", "DERIVED", "WALL", "DEFERRED", "TOTAL"
    );
    println!(
        "{:<8} {:>6} {:>11} {:>9} {:>8} {:>8} ms {:>8} ms {:>8} ms",
        outcome.policy.name(),
        outcome.units.len(),
        outcome.recognised(),
        outcome.compiled(),
        outcome.derived_on_path(),
        benchmarking::ms(outcome.wall_us),
        benchmarking::ms(outcome.deferred_us),
        benchmarking::ms(outcome.total_us())
    );
    if !outcome.unkeyable.is_empty() {
        // Named, not just counted. These units were keyed by the OTHER route,
        // so a reader can see how much of a result attributed to one route was
        // actually produced by the other.
        println!(
            "fellback\t{}\tunit(s) our own compiler could not describe, keyed \
by the AST-JSON route instead",
            outcome.unkeyable.len()
        );
        for (path, why) in outcome.unkeyable.iter().take(5) {
            println!("  {}\t{}", path.display(), why.lines().next().unwrap_or(""));
        }
    }
    if outcome.walk_us > 0 {
        // The marginal cost of every key this build produced, from inside the
        // compiler. On its own line so a parser of the table above is not
        // affected by its arrival.
        println!("walk	{}", outcome.walk_us);
    }
    if per_unit {
        // Machine-readable and stable: one line per unit, tab separated, after
        // a marker. A replay parses this, so the columns are fixed and the
        // prose above them is not.
        println!();
        println!("--- per unit ---");
        for u in &outcome.units {
            println!(
                "unit\t{}\t{}\t{}",
                u.source.to_string_lossy().replace('\\', "/"),
                match u.verdict {
                    native::Verdict::Recognised => "recognised",
                    native::Verdict::Compiled => "compiled",
                },
                if u.derived_on_path { "derived" } else { "-" }
            );
        }
        // Microseconds, so a caller is not re-parsing a column laid out for a
        // reader. The two numbers stay separate here as everywhere else.
        println!("time\t{}\t{}", outcome.wall_us, outcome.deferred_us);
    }
    println!();
    println!("WALL is the build somebody waits for: the time to the last object on disk.");
    println!("DEFERRED is bookkeeping that followed it and that the build did not need.");
    println!("DERIVED counts units where a compiler process was spent on a key before the");
    println!("build could proceed - the cost this policy exists to avoid paying twice.");
    Ok(())
}
