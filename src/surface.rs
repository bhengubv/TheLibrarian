//! A rough published surface, for every language in the range.
//!
//! This module exists because of an order-of-work correction. Six plans went
//! depth-first on C: three derivation routes, a compiler of our own, and a
//! measured verdict — while eight of the ten languages had no code at all. A
//! perfectly finished half of a spanner, split lengthwise, turns no bolt. The
//! outline has to be complete before any part of it is worth polishing.
//!
//! So this is the thinnest honest thing that can be said about a unit of work
//! in any of the ten: **what does this file publish, and what does it mention?**
//! It is not a parser and it does not pretend to be one. It is a scanner over
//! text with the comments and string bodies blanked out, which recognises the
//! shapes it has been shown and **refuses the file when it meets one it has
//! not**.
//!
//! ## Why a scanner is allowed to be this crude
//!
//! Principle 7 decides it. A property recovered by inference, where certainty
//! is not available, must answer "changed". That makes roughness cheap in
//! exactly one direction:
//!
//! - A declaration the scanner fails to recognise is a **refusal**. The file
//!   does not key, so it is rebuilt every time. Wasteful, never wrong.
//! - A declaration it recognises but renders too coarsely moves its published
//!   digest more often than it needs to. Dependents rebuild when they need not.
//!   Wasteful, never wrong.
//!
//! The one direction that would be wrong — a change that moves no digest — is
//! held off by two decisions rather than by hope:
//!
//! 1. **The unit's own bytes are always an input to its own identity**, so no
//!    edit to a file can leave that file's own key where it was. This is the
//!    same correction experiment 038 had to make to the own-parse route after
//!    its byte gate caught 49 units served stale: the published surface
//!    deliberately excludes the unit's own code, so it cannot double as a unit
//!    key.
//! 2. **A declaration's digest covers its whole extent**, body included, not
//!    its signature. Rendering a signature and calling it the published surface
//!    is what let an edit to a `static inline` body in a header move every
//!    includer's object and no includer's key. For a scanner that cannot tell
//!    which bodies are inlined into dependents, the only sound answer is to
//!    include every body — which costs precision and keeps the gate.
//!
//! What that buys per language varies enormously, and that is the point of
//! running ten. Rust states visibility, so its surface is nearly exact. Python
//! can replace anything at runtime, so its answer is a convention about
//! underscores and is recorded as the floor it is.
//!
//! ## What this is not
//!
//! Not interface extraction. [`crate::interface`] asks the compiler's own AST
//! what a header publishes, per declaration, and measures 2 wasted rebuilds in
//! 290 against this kind of scheme's 160. Where a real route exists for a
//! language, it wins and this one is not consulted. This is the floor under the
//! eight languages that have no route, so that the outline is complete and the
//! shape of the thing is visible — including the parts that will need tearing
//! out.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use crate::identity::{hash_bytes, Identity};

/// The scheme name, in every digest this module produces.
const SURFACE_SCHEME: &str = "librarian-surface-v1";

/// The fingerprint index kind for this route.
///
/// Its own, separate from `unit-fingerprints` and
/// `unit-fingerprints-libclang`, because two indexes sharing a fingerprint
/// space answer each other's questions — which is a wrong answer rather than a
/// slow one.
pub const FINGERPRINTS: &str = "unit-fingerprints-surface";

/// HOW LOOSE THIS SCANNER'S ANSWER IS, PER LANGUAGE, DECLARED WHERE A TEST CAN
/// READ IT.
///
/// This module's header is honest about being a scanner rather than a parser:
/// roughness costs rebuilds and cannot serve a stale artifact, and that is the
/// whole licence for it. But two of the ways it is rough change what a figure
/// MEANS, and those were written in prose:
///
/// - **A file is not always the unit.** For six of the ten the language's own
///   unit of compilation is larger, so a per-file figure is a figure about
///   files. The sentence that said so named five of the six.
/// - **Visibility is not always stated by the language.** Python's answer is a
///   convention about underscores, which the header calls the floor it is.
///
/// A reader quoting "this route keys 99.5% of a tree" needs to know which of
/// those two applies to the language they are quoting, and prose cannot be
/// checked. So each language declares both, [`tests`] asserts the table is
/// TOTAL over [`ALL`] and agrees with
/// [`Language::file_is_the_unit`], and a language added to the range cannot be
/// keyed silently - the same argument `declared.rs` makes for its route
/// mapping, which is where this pattern comes from.
pub struct Looseness {
    pub language: Language,
    /// Whether a file is this language's own unit of compilation.
    pub file_is_unit: bool,
    /// What a figure from this route is therefore about.
    pub figure_is_about: &'static str,
    /// How visibility is decided here, and what that cannot know.
    pub visibility: &'static str,
}

/// One entry per language in the range. Total, and checked to be.
pub const LOOSENESS: &[Looseness] = &[
    Looseness {
        language: Language::C,
        file_is_unit: true,
        figure_is_about: "a translation unit, which is what the compiler builds",
        visibility: "`static` says it, so the answer is the language's own",
    },
    Looseness {
        language: Language::Cpp,
        file_is_unit: true,
        figure_is_about: "a translation unit, which is what the compiler builds",
        visibility: "`static` and an anonymous namespace say it",
    },
    Looseness {
        language: Language::CSharp,
        file_is_unit: false,
        figure_is_about: "a file, where the unit is an assembly of many",
        visibility: "`private` and `file` say it; the default is internal and is \
read as published, which widens the surface rather than narrowing it",
    },
    Looseness {
        language: Language::Java,
        file_is_unit: true,
        figure_is_about: "a class, and a file holds one public class",
        visibility: "`private` says it",
    },
    Looseness {
        language: Language::Kotlin,
        file_is_unit: false,
        figure_is_about: "a file, where the unit is a source set",
        visibility: "`private` says it",
    },
    Looseness {
        language: Language::Rust,
        file_is_unit: false,
        figure_is_about: "a file, where the unit is a crate",
        visibility: "`pub` states it, so this is the most exact of the ten",
    },
    Looseness {
        language: Language::Swift,
        file_is_unit: false,
        figure_is_about: "a file, where the unit is a module",
        visibility: "`public` and `open` state it",
    },
    Looseness {
        language: Language::Go,
        file_is_unit: false,
        figure_is_about: "a file, where the unit is a package",
        visibility: "an initial capital states it, which is the language's own rule",
    },
    Looseness {
        language: Language::Python,
        file_is_unit: true,
        figure_is_about: "a module, which is the file",
        visibility: "A CONVENTION ABOUT UNDERSCORES, and nothing more. Anything \
can be replaced at run time, so this is a floor and is recorded as one",
    },
    Looseness {
        language: Language::ArkTs,
        file_is_unit: false,
        figure_is_about: "a file, where the unit is a module. THIS IS THE ONE THE \
PROSE LEFT OUT",
        visibility: "`export` states it",
    },
];

/// One of the ten. Chosen for diversity of compilation model, which is why a
/// single scanner has to stretch from textual inclusion to an interpreted
/// module with no link step at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Language {
    C,
    Cpp,
    CSharp,
    Java,
    Kotlin,
    Rust,
    Swift,
    Go,
    Python,
    ArkTs,
}

pub const ALL: [Language; 10] = [
    Language::C,
    Language::Cpp,
    Language::CSharp,
    Language::Java,
    Language::Kotlin,
    Language::Rust,
    Language::Swift,
    Language::Go,
    Language::Python,
    Language::ArkTs,
];

impl Language {
    pub fn name(self) -> &'static str {
        match self {
            Language::C => "c",
            Language::Cpp => "c++",
            Language::CSharp => "c#",
            Language::Java => "java",
            Language::Kotlin => "kotlin",
            Language::Rust => "rust",
            Language::Swift => "swift",
            Language::Go => "go",
            Language::Python => "python",
            Language::ArkTs => "arkts",
        }
    }

    /// The unit of compilation, as [LANGUAGES.md](../docs/LANGUAGES.md) names
    /// it. Recorded in the output because a key over the wrong unit is a key
    /// over nothing, and this scanner's unit is always the file.
    pub fn unit(self) -> &'static str {
        match self {
            Language::C | Language::Cpp => "translation unit",
            Language::CSharp => "assembly",
            Language::Java => "class",
            Language::Kotlin => "file set",
            Language::Rust => "crate",
            Language::Swift => "module",
            Language::Go => "package",
            Language::Python => "module",
            Language::ArkTs => "module",
        }
    }

    /// Whether this scanner's unit is the language's own unit of compilation.
    ///
    /// For C it is. For Rust the unit is a crate and this scans a file, so a
    /// file's surface is a part of a crate's surface and not a substitute for
    /// it. Stated rather than glossed, because a figure this route produces for
    /// such a language is a figure about FILES and not about what the compiler
    /// builds.
    ///
    /// The six are in [`LOOSENESS`] rather than in this sentence. They were
    /// listed here as five - ArkTS was missing - and a list that is wrong about
    /// its own subject is worse than no list, because a reader believes it.
    pub fn file_is_the_unit(self) -> bool {
        matches!(
            self,
            Language::C | Language::Cpp | Language::Java | Language::Python
        )
    }

    /// The rules that derived a digest, in the digest.
    ///
    /// Experiment 015 caught the absence of this: a key is only a function of
    /// the bytes for a given version of the walk, so changing the walk without
    /// changing this string serves keys the old walk computed and reports them
    /// as hits.
    ///
    /// **v3: FOUR SHAPES THE WALK USED TO LOSE TRACK OF.** v2 read three
    /// constructs from their first line only - an attribute, a statement whose
    /// head spans lines, and a declaration whose type does - and read C# raw
    /// string literals as two empty strings. Each left the lines that continue
    /// them claimed by nobody, which refused the file. Measured over four real
    /// trees of 10,073 files: 44 of the 47 files they refused now key.
    ///
    /// The version has to move for a second reason as well, and it is the one
    /// worth stating. Extending an extent past the end of a head changes which
    /// lines a row covers, so a file that keyed under v2 can publish a
    /// different digest under v3 - a C# class whose base list spans two lines
    /// is one. How many is not measured here, and the bump is what makes the
    /// question unnecessary: no v2 digest is ever compared with a v3 one.
    pub fn rules(self) -> String {
        format!(
            "surface-v3-{}-declarations-bodies-and-folded-remainder",
            self.name()
        )
    }

    /// Whether a declaration can begin with an identifier this scanner has
    /// never seen.
    ///
    /// True for C and C++, where a type name is just a name: `uv_loop_t *loop;`
    /// is a declaration and no keyword in it says so. A table of type keywords
    /// refused 298 of libuv's 369 files for exactly this reason. So for these
    /// two the question is not "which keyword is this" but "which identifier is
    /// being declared", which is the declarator.
    fn bare_declarations(self) -> bool {
        matches!(self, Language::C | Language::Cpp)
    }

    /// Whether this language copies a declaration's BODY across a unit
    /// boundary, so that a private item reached from a published one is part
    /// of what dependents compile against.
    ///
    /// **Rust only, and the list is short for reasons rather than by
    /// accident.** Go does it too — that is
    /// [052](../experiments/052-go-export-data/RESULT.md) — but Go's route is
    /// the compiler's own export data, which answers the question without
    /// being asked. Kotlin's `inline` does it and the language forbids a
    /// public `inline` function from touching private members, so there is
    /// nothing for a walk to reach. C and C++ put inline bodies in headers,
    /// where the preprocessed text already carries them. Swift's interface
    /// carries `@inlinable` bodies itself.
    ///
    /// So this is for the one language whose toolchain publishes nothing
    /// usable and whose surface is therefore ours to compute —
    /// [053](../experiments/053-rust-and-visibility/RESULT.md) measured both
    /// halves of that.
    pub fn inlines_across_units(self) -> bool {
        matches!(self, Language::Rust)
    }

    /// The attribute that makes a declaration's body travel, where the
    /// language spells it as an attribute above the declaration rather than
    /// as a modifier on it.
    fn inline_attribute(self) -> Option<&'static str> {
        match self {
            Language::Rust => Some("inline"),
            _ => None,
        }
    }

    /// How far this language's route has got. See [`Ladder`].
    ///
    /// Every entry here is traceable: a tree on this disk, or an experiment in
    /// `experiments/`. Nothing in it is a judgement about how finished
    /// something feels.
    pub fn ladder(self) -> Ladder {
        match self {
            Language::C => Ladder {
                scanner: true,
                real_code: Some("libuv, 369 of 369"),
                complete: true,
                own_unit: true,
                real_route: Some("libclang, own-parse, ast-json"),
                determinism: Some("008, 023"),
                replayed: Some("020, 037"),
                missing: "nothing on this ladder, and rung 3 was earned by \
                          asking the BUILD rather than the scanner. 057 took \
                          CMake's own compile_commands.json and handed every \
                          one of libuv's 473 units back to the compiler as a \
                          dependency scan: 473 of 473 found every header \
                          they open, and a unit compiled with a deliberately \
                          broken include fails, so the zero is a measurement \
                          and not a silence. None of the 473 is os390.c - \
                          the build appends it only under OS390, with \
                          zoslib's include directory - and no z/OS header \
                          appears in any of the 473 lists, so the four \
                          __MVS__ branches are never taken here. The scanner \
                          still reports six files and is right to: it reads \
                          lines, and a line cannot tell a missing project \
                          header from a library nobody shipped. Two of those \
                          six were INVISIBLE until 057, because they are \
                          written `# include` with a space after the hash, \
                          and the same blindness folded 2161 macro rows into \
                          the remainder. What is left is not a rung: libuv \
                          was measured on Linux, so this machine's own unit \
                          set is unmeasured, and CircleAI's C shows 5 \
                          unresolved includes nobody has read",
            },
            Language::Cpp => Ladder {
                scanner: true,
                real_code: Some("re2, 55 of 55"),
                complete: true,
                own_unit: true,
                real_route: Some("ast-json"),
                determinism: Some("015"),
                replayed: Some("041"),
                missing: "nothing on this ladder. This entry used to say that \
                          re2's 63 holes were the fixture rather than the \
                          route, and that a tree whose own dependencies were \
                          present would clear the rung. 057 ran that \
                          argument: re2's four declared dependencies - \
                          abseil-cpp 20250814.1, googletest 1.17.0, \
                          benchmark 1.9.4, pybind11 3.0.0 - were fetched and \
                          placed beside it, and 63 became ONE. Then the \
                          build was asked, which is what earns the rung: 51 \
                          units in CMake's compile_commands.json, 51 of 51 \
                          found every header they open, and no ICU header in \
                          any list - the one file left is parse.cc, whose \
                          ICU includes sit inside #if defined(RE2_USE_ICU) \
                          and re2 looks for ICU only when that is ON. \
                          python/_re2.cc and app/app.ts are not units here \
                          at all. What is left is not a rung: ICU turned ON \
                          is a different build and unmeasured, and -M proves \
                          every header was found rather than that the unit \
                          compiles",
            },
            Language::CSharp => Ladder {
                scanner: true,
                real_code: Some("CircleAI, 1764 of 1783"),
                complete: true,
                own_unit: true,
                real_route: Some("the reference assembly, 1313x"),
                determinism: Some("001"),
                replayed: Some("002, 012"),
                missing: "nothing on this ladder - `librarian build <csproj>` \
                          keys an assembly, which is its unit. What is left for \
                          C# is not a rung: it is the one language where the \
                          cost criterion PASSES, so the open question is \
                          whether that survives a tree nobody chose to flatter \
                          it. 19 of 1783 files still refuse the scanner",
            },
            Language::Java => Ladder {
                scanner: true,
                real_code: Some("circleone, 42 of 42"),
                complete: true,
                own_unit: true,
                real_route: Some("045, javap -package -constants"),
                determinism: Some("043, nothing turned off"),
                replayed: Some("058, and it avoided 1909 of 3093 - 61%"),
                missing: "nothing on this ladder, and the last rung cost \
                          the route a soundness fix first. `javap -public` \
                          prints public members only, and 058 measured two \
                          kinds of edit leaving the surface byte-identical \
                          while the DEPENDENT's bytes moved: a PROTECTED \
                          signature, which a subclass in another package \
                          compiles against, and a PACKAGE-PRIVATE one, \
                          which a sibling file in the same package does. \
                          `-package` is the only visibility matching the \
                          dependent on all three cases; -private \
                          over-reports on the third, where nothing outside \
                          the unit can see anything. Four routes in this \
                          range have now been caught missing a change - go \
                          doc (052), the Rust scanner (053), Kotlin's \
                          visibility reading (056) - every one found by \
                          compiling a dependent. THE DEFECT'S COST IS A \
                          NUMBER: the same 1425 commits of jsoup avoided \
                          2299 of 3093 events on `-public` and 1909 of the \
                          same 3093 on `-package`, so the unsound route \
                          inflated the figure by 390 events and 13 points. \
                          61% sits between Go's 14.9% and Python's 85%, \
                          with 13 refusals of 3106 attempts and every \
                          cause named - 9 a private constructor jsoup's \
                          own history briefly left unreachable, 2 \
                          com.sun.xml.internal.ws.util, which a JDK of \
                          2025 no longer has. The replay ran as six \
                          parallel slices merged in global commit order, \
                          which reproduces the sequential event count \
                          exactly. 42 files of circleone is still thin \
                          evidence for the EARLIER rungs, since the 230 it \
                          used to show were a build-time copy of another \
                          project and jsoup's 102 files are the replay's \
                          alone. It is the ONLY \
                          language in the range whose unit is a file, so the \
                          scanner and the route agree about what they are \
                          describing. Rung 5 was WRONG until \
                          [051](../experiments/051-the-inlining-class/RESULT.md) \
                          and is right again: `javap -public` alone prints \
                          `public static final int LIMIT;` with no value, \
                          while `javac` folds that value into every \
                          dependent - a dependent of `LIMIT = 1` holds \
                          `iconst_1` and never reads the field. The surface \
                          held across 1 -> 2 and the rebuild would not have \
                          happened. `-constants` prints the value, 045 \
                          re-ran with every Java digest moved and its \
                          verdicts unchanged at 0 wasted of 4, so soundness \
                          cost no precision. The reason it survived three \
                          experiments is that 045's five variants change \
                          structure and never a VALUE",
            },
            Language::Kotlin => Ladder {
                scanner: true,
                real_code: Some("CircleAI, 580 of 581"),
                complete: true,
                own_unit: true,
                real_route: Some("046, its own ABI generator, scored by 056"),
                determinism: Some("043, nothing turned off"),
                replayed: Some("048, and it avoided 1 of 49"),
                missing: "nothing on this ladder, and rung 5 was earned \
                          without writing a route. 046 gave Kotlin a sound \
                          one - jvm-abi-gen, the plugin Gradle itself \
                          uses, which strips non-inline bodies and KEEPS \
                          inline ones - and then withheld the rung, \
                          because it wasted one rebuild of five exactly as \
                          the scanner does, on a variant named \"a comment \
                          no interface should carry\". That name was an \
                          ASSERTION. \
                          [056](../experiments/056-kotlins-rung-5-at-the-dependent/RESULT.md) \
                          put a DEPENDENT in the harness and compiled it \
                          against every variant: a comment above a public \
                          inline function shifts its line numbers, the ABI \
                          keeps them, and the dependent's own \
                          SourceDebugExtension moves with them - \
                          `11#2,2:10` becomes `13#2,2:10`, two bytes in \
                          the ABI and two in the dependent, both for the \
                          same reason. Scored against the dependent the \
                          route is 0 missed and 0 wasted of 5 and the \
                          SCANNER is 1 missed and 1 wasted, so it is not a \
                          tie, and the half the scanner loses is the one \
                          that cannot be traded away. The same comment at \
                          the END of the file moves neither, which is what \
                          makes the award precise rather than lucky. 051 \
                          and 052 had already established that soundness \
                          can only be checked at the dependent; the \
                          discipline had been applied to the MISSED column \
                          in both and never to the WASTED one, where a \
                          route gets punished for being right. What moves \
                          is debug metadata and the dependent's behaviour \
                          is identical, so a project defining its surface \
                          as everything-except-debug-information would \
                          score it the other way - this one cannot, \
                          because identity claims the shelf IS what a \
                          rebuild would produce. A second dependent that \
                          inlines nothing holds across all six variants, \
                          which is the UNIT grain costing both routes two \
                          of five and deciding nothing. Rung 7 is 048's \
                          and needed no re-run: 1 avoided of 49 through \
                          this same ABI route, and the near-zero is the \
                          fixture - CircleAI's kotlin/ is 46 additive \
                          commits against 3 of maintenance. Rung 4 is \
                          earned: 4 source sets over 576 files on CircleAI",
            },
            Language::Rust => Ladder {
                scanner: true,
                real_code: Some("CircleAI, 496 of 496"),
                complete: true,
                own_unit: true,
                real_route: Some("054, a scanner that cannot miss a change"),
                determinism: Some("043, -C link-arg=/DEBUG:NONE"),
                replayed: Some("048, and it avoided 0 of 36"),
                missing: "a replay that is CURRENT, and nothing else - \
                          048's 0 of 36 was re-run through 054's scanner \
                          and came back identical, so rung 7 stands on the \
                          route that exists rather than the one it \
                          replaced. Rung 5 was earned on 2026-11-09, and \
                          the award changed the RUNG as well as the row. \
                          053 measured the scanner missing a change - a \
                          private helper reached from a public generic and \
                          a public #[inline] fn went from `n * 1` to `n * \
                          10`, the dependent's answers went from `4 5` to \
                          `31 41`, and the surface held at `d192badc9690` \
                          - and measured that Go's fix does not transfer, \
                          since .rmeta moves when a COMMENT is reworded \
                          and is therefore an identity with nothing to \
                          lift. \
                          [054](../experiments/054-reachability-in-the-scanner/RESULT.md) \
                          closed it: a private declaration's body is in \
                          the published surface when it is reachable from \
                          a published declaration whose own body travels, \
                          walked transitively over the crate. Four cases, \
                          two that must move and two that must hold, 4 of \
                          4 - sound, and still holding on a private body \
                          nothing exposes, which a conservative fix would \
                          not. The rung's words were \"a route better than \
                          the scanner\", and Rust's route IS the scanner, \
                          because its toolchain publishes nothing usable; \
                          a comparison against itself is not a \
                          measurement, so the rung now also reads \"or \
                          where the toolchain publishes nothing, a scanner \
                          that cannot miss a change\". That was left open \
                          for a day rather than decided while implementing \
                          it. Two things 054 found are worth more than the \
                          rule: a head-only version of the test reported \
                          ZERO exposed declarations on a 362-file crate \
                          and looked like it worked, because 29 of that \
                          crate's 30 public generic functions are indented \
                          inside an impl block and a Rust row is a \
                          top-level item - reading the whole extent \
                          reports 1372; and the cross-file case was never \
                          broken but OVER-reported, since a helper in \
                          another module must carry pub(crate) and this \
                          scanner reads that as published, which no \
                          dependent can name. Rung 4 is earned: 2 crates \
                          over 363 files, and every file in tests/ is its \
                          OWN crate, which is Cargo's rule and which a \
                          directory fallback got wrong until a real tree \
                          showed it",
            },
            Language::Swift => Ladder {
                scanner: true,
                real_code: Some("CircleAI, 577 of 578"),
                complete: true,
                own_unit: true,
                real_route: Some("044, 045 - the interface it emits"),
                determinism: Some("005"),
                replayed: Some("047, and it avoided 0 of 3"),
                missing: "nothing on this ladder, and the last rung came with \
                          a zero: 047 replayed 10 commits of a real module \
                          and identity avoided NONE of the 3 rebuilds \
                          timestamps would do. The fixture is why - 3 files, \
                          where nearly everything is public, so nearly every \
                          edit is a surface change. The two larger Swift \
                          packages here cannot be measured: CircleAI's \
                          imports CryptoKit, which is Apple-only, and \
                          aether-protocol needs swift-crypto fetched. Its \
                          route keys a MODULE and the artifact is handed over \
                          by the toolchain for nothing - the thing C had to \
                          have invented",
            },
            Language::Go => Ladder {
                scanner: true,
                real_code: Some("CircleAI, 539 of 539"),
                complete: true,
                own_unit: true,
                real_route: Some("052, its own export data"),
                determinism: Some("043, -trimpath"),
                replayed: Some("055, and it avoided 283 of 1904 - 14.9%"),
                missing: "nothing on this ladder, and the figure is the \
                          lowest in the range that is not a near-zero: \
                          [055](../experiments/055-a-go-history-replayed/RESULT.md) \
                          replayed 2253 commits of pocketbase and identity \
                          held the surface for 14.9% of the 1904 package \
                          edits a timestamp rule would rebuild for, \
                          against Python's 85%. That is 048's reading \
                          TESTED rather than restated - the figure is a \
                          property of the commits - and the split by \
                          package says it in a line: `tools/dbutils` holds \
                          41% and `tools/search` 29% while `forms` holds \
                          2% and `models/settings` 0%, because a leaf \
                          utility's edits are mostly bodies and `core` and \
                          `apis` ARE the product's API. Principle 9 is a \
                          per-unit inequality, and this tree says identity \
                          pays for `tools/*` and not for `core`. All 287 \
                          avoided events were read by diff rather than \
                          sampled, and the ten the audit flagged were \
                          every one correct - including an exported `var` \
                          whose VALUE changed, which is sound because Go \
                          cannot fold a package-level var into a \
                          dependent, the exact mirror of 051's folded Java \
                          constant. The audit also found a defect in 049's \
                          harness: `git log -1 <sha> -- <pathspec>` WALKS \
                          to an ancestor when a commit's own diff has no \
                          added-or-modified file, so two commits that only \
                          DELETE or RENAME produced four events against \
                          file lists they never touched and it printed 15%. \
                          Flattering direction, for the third time here; \
                          the fix is `git show`, and it corrects Python's \
                          figure to 2595 of 3039, still 85%. 57 events \
                          refused, 3.0%, and 43 of those are a DEPENDENCY \
                          that no longer compiles with Go 1.27.3 rather \
                          than pocketbase's code - a compiling route is \
                          hostage to a graph that ages, where a parsing \
                          route is not. Rung 5 was WITHDRAWN and then \
                          earned again in one day. \
                          [051](../experiments/051-the-inlining-class/RESULT.md) \
                          measured `go doc -all` missing a change - an \
                          exported body went from `x + y` to `x - y`, the \
                          dependent answered 7 then -1, and the surface \
                          held - and \
                          [052](../experiments/052-go-export-data/RESULT.md) \
                          found the text scanner unsound too, because \
                          inlining is TRANSITIVE: a PRIVATE helper reached \
                          through an exported inlinable function is \
                          inlined into the dependent, whose answer went \
                          from 7 to 34 while the scanner held at \
                          `de5cf8b9ae69`. A published surface cannot be \
                          computed from VISIBILITY in this language. The \
                          route is Go's own export data - `go list -export \
                          -trimpath` names the archive, `go tool pack x` \
                          takes `__.PKGDEF` out, and two header lines are \
                          lifted - at 0 missed and 0 wasted on the five \
                          variants against `go doc`'s 2 missed and 1 \
                          wasted and the scanner's 1 missed. It COMPILES \
                          where `go doc` typechecked, which is what the \
                          replay's 3h30 bought, and its default build is \
                          the least reproducible in the range: 164,806 \
                          bytes move",
            },
            Language::Python => Ladder {
                scanner: true,
                real_code: Some("CircleAI, 977 of 981"),
                complete: true,
                own_unit: true,
                real_route: Some("046, its own ast"),
                determinism: Some("043, hash-based pyc"),
                replayed: Some("049, and it avoided 2595 of 3039 - 85%"),
                missing: "nothing on this ladder, and the last rung came \
                          with the highest figure in the range: 049 replayed \
                          1685 commits of yt-dlp's core and identity held \
                          the surface for 85% of the 3039 module edits a \
                          timestamp rule would rebuild for. 048 had argued \
                          that its three near-zeros were the fixtures rather \
                          than the routes, from a pair inside one repository; \
                          this is that argument's prediction run in a fourth \
                          language against a maintenance history, and it \
                          could have failed. What it cannot see is a \
                          star-import re-export: a package __init__ that \
                          publishes `from ._utils import *` prints no \
                          declarations, so the product refuses it rather \
                          than claim an empty surface - 81 events of 3039, \
                          failing closed. Rung 3 is earned: 0 unresolved \
                          imports of 981 on CircleAI, where 2 modules shared \
                          a name and scan now cites EVERY candidate rather \
                          than refusing - broader than what the file reads, \
                          which costs a rebuild and cannot miss a change. \
                          Rung 5 is earned at 0 wasted of 4 against the \
                          scanner's 1, through Python's own ast - a parse \
                          rather than a compile, which is a weaker claim than \
                          asking a compiler and the strongest footing Python \
                          offers. The floor stays the language's besides, \
                          since anything can be replaced at runtime",
            },
            Language::ArkTs => Ladder {
                scanner: true,
                real_code: Some("CircleAI, 1017 of 1021"),
                complete: true,
                own_unit: true,
                real_route: Some("045, the .d.ets via the OpenHarmony SDK"),
                determinism: Some("043, nothing turned off"),
                replayed: Some("058, and it avoided 99 of 2019 - 4%"),
                missing: "nothing on this ladder, and its last rung is the \
                          weakest of the ten - which is said here rather than \
                          left for a reader to work out. 058 replayed 2325 \
                          commits of OpenHarmony's app samples against the \
                          API 11 SDK they were written for: 2019 \
                          unit-modification events over 2838 units, the \
                          second-largest denominator in the range, and 99 \
                          avoided. FOUR PERCENT, with 3509 refusals. Both \
                          gates ran - every avoided event's diff read, 72 \
                          touching nothing a dependent sees and 27 flagged, \
                          with the same classifier flagging 23 of 60 \
                          propagating events - and the refusals bucket into \
                          ordinary API drift between the samples' eras and \
                          one SDK. The figure is low because the history is \
                          ADDITIVE: samples are added once and rarely edited, \
                          which is 048's lesson about yt-dlp's 1043 \
                          extractors in another language, and 049 excluded \
                          those for it. Getting here cost four trees, four \
                          SDKs and five defects of my own, every one found by \
                          running a gate rather than by reasoning: a route \
                          passing flags where the SDK's ets block has none, \
                          PerSource keeping a whole closure, a config pinned \
                          to the tip, an alias reader blind to package.json, \
                          and a clone that could not check out an LFS \
                          repository and so reported a silent zero. What is \
                          left is not a rung: OpenHarmony's own applications \
                          cannot be compiled at all against a published SDK, \
                          because they use system members it strips, so an \
                          ArkTS tree that is both maintained and buildable \
                          here is still unfound.",
            },
        }
    }

    /// The directive that publishes a name without declaring anything.
    ///
    /// A `#define` in a header is as public as a function in it, and folding
    /// macros into the remainder would make every macro edit rebuild every
    /// dependent. Named, so one macro moving moves one row.
    fn macro_directive(self) -> Option<&'static str> {
        match self {
            Language::C | Language::Cpp => Some("#define"),
            _ => None,
        }
    }

    pub fn of_path(path: &Path) -> Option<Language> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "c" => Language::C,
            "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => Language::Cpp,
            "h" => Language::C,
            "cs" => Language::CSharp,
            "java" => Language::Java,
            "kt" | "kts" => Language::Kotlin,
            "rs" => Language::Rust,
            "swift" => Language::Swift,
            "go" => Language::Go,
            "py" | "pyi" => Language::Python,
            "ets" | "ts" => Language::ArkTs,
            _ => return None,
        })
    }

    fn syntax(self) -> Syntax {
        // Shared shapes, named once so a change reaches every language that
        // has them rather than one at a time.
        const SLASH: &[&str] = &["//"];
        const HASH: &[&str] = &["#"];
        const C_BLOCK: Option<(&str, &str)> = Some(("/*", "*/"));

        // `char_literal` on the single quote is not a nicety. In Rust `'a` is a
        // lifetime, and reading `<'a>` as an unterminated character literal
        // blanks the rest of the file — which is exactly how a struct's fields
        // came to be scanned as top-level declarations and 114 lines of one
        // tree went unaccounted for. Where `'` delimits a string rather than a
        // character, as in Python and ArkTS, it is false.
        const QUOTES: &[Delim] = &[
            Delim { open: "\"", close: "\"", escaped: true, char_literal: false },
            Delim { open: "'", close: "'", escaped: true, char_literal: true },
        ];
        const QUOTES_AND_BACKTICK: &[Delim] = &[
            Delim { open: "\"", close: "\"", escaped: true, char_literal: false },
            Delim { open: "'", close: "'", escaped: true, char_literal: false },
            Delim { open: "`", close: "`", escaped: true, char_literal: false },
        ];
        // C# 11 raw string literals, longest first for the same reason
        // Python's are. A `"""` met by the single-quote rule closes on its own
        // second character, and everything to the real close is scanned as
        // code: a test holding a JSON document in a raw string had its braces
        // counted, its enclosing method's extent cut short, and the file
        // refused on the JSON.
        const CS_QUOTES: &[Delim] = &[
            Delim { open: "\"\"\"", close: "\"\"\"", escaped: false, char_literal: false },
            Delim { open: "\"", close: "\"", escaped: true, char_literal: false },
            Delim { open: "'", close: "'", escaped: true, char_literal: true },
        ];
        const PY_QUOTES: &[Delim] = &[
            // Longest first: a triple quote met by the single-quote rule would
            // close immediately and leave the docstring's text scanned as code.
            Delim { open: "\"\"\"", close: "\"\"\"", escaped: false, char_literal: false },
            Delim { open: "'''", close: "'''", escaped: false, char_literal: false },
            Delim { open: "\"", close: "\"", escaped: true, char_literal: false },
            Delim { open: "'", close: "'", escaped: true, char_literal: false },
        ];

        match self {
            Language::C => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: QUOTES,
                imports: &["#include"],
                declarations: &[
                    "struct", "union", "enum", "typedef", "static", "extern", "inline",
                    "const", "void", "char", "short", "int", "long", "float", "double",
                    "signed", "unsigned", "_Bool", "_Atomic",
                ],
                modifiers: &["static", "extern", "inline", "const", "volatile", "_Noreturn"],
                publish: Publish::UnlessModifier(&["static"]),
                layout: Layout::Braces,
                annotation_starts: &["#"],
            },
            Language::Cpp => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: QUOTES,
                imports: &["#include", "import"],
                declarations: &[
                    "class", "struct", "union", "enum", "typedef", "using", "namespace",
                    "template", "static", "extern", "inline", "constexpr", "consteval",
                    "const", "void", "char", "short", "int", "long", "float", "double",
                    "signed", "unsigned", "bool", "auto", "concept",
                ],
                modifiers: &[
                    "static", "extern", "inline", "constexpr", "consteval", "const",
                    "volatile", "virtual", "explicit", "friend", "mutable", "thread_local",
                ],
                publish: Publish::UnlessModifier(&["static"]),
                layout: Layout::Braces,
                annotation_starts: &["#", "[["],
            },
            Language::CSharp => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: CS_QUOTES,
                imports: &["using", "global"],
                declarations: &[
                    "class", "struct", "interface", "enum", "record", "delegate",
                    "namespace", "event",
                ],
                modifiers: &[
                    "public", "private", "protected", "internal", "static", "sealed",
                    "abstract", "partial", "readonly", "async", "virtual", "override",
                    "unsafe", "ref", "file", "new", "extern", "volatile", "required",
                ],
                publish: Publish::UnlessModifier(&["private", "file"]),
                layout: Layout::Braces,
                annotation_starts: &["[", "#"],
            },
            Language::Java => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: QUOTES,
                imports: &["import", "package"],
                declarations: &["class", "interface", "enum", "record"],
                modifiers: &[
                    "public", "private", "protected", "static", "final", "abstract",
                    "sealed", "non-sealed", "strictfp", "default", "synchronized",
                    "native", "transient", "volatile",
                ],
                publish: Publish::UnlessModifier(&["private"]),
                layout: Layout::Braces,
                annotation_starts: &["@"],
            },
            Language::Kotlin => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: QUOTES,
                imports: &["import", "package"],
                declarations: &[
                    "class", "interface", "object", "fun", "val", "var", "typealias",
                    "enum", "data", "sealed", "annotation",
                ],
                modifiers: &[
                    "public", "private", "protected", "internal", "open", "abstract",
                    "final", "override", "data", "sealed", "inline", "suspend", "lateinit",
                    "const", "operator", "infix", "tailrec", "external", "expect",
                    "actual", "annotation", "enum", "companion", "inner", "value",
                ],
                publish: Publish::UnlessModifier(&["private", "internal"]),
                layout: Layout::Braces,
                annotation_starts: &["@"],
            },
            Language::Rust => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: QUOTES,
                imports: &["use", "extern"],
                declarations: &[
                    "fn", "struct", "enum", "trait", "impl", "mod", "type", "const",
                    "static", "union", "macro_rules",
                ],
                modifiers: &["pub", "unsafe", "async", "const", "extern", "default", "crate"],
                publish: Publish::OnlyWithModifier(&["pub"]),
                layout: Layout::Braces,
                annotation_starts: &["#"],
            },
            Language::Swift => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: QUOTES,
                imports: &["import", "@_exported"],
                declarations: &[
                    "class", "struct", "enum", "protocol", "extension", "func", "var",
                    "let", "typealias", "actor", "subscript", "init", "operator",
                    "precedencegroup", "macro",
                ],
                modifiers: &[
                    "public", "private", "fileprivate", "internal", "package", "open",
                    "final", "static", "class", "override", "mutating", "nonmutating",
                    "convenience", "required", "lazy", "weak", "unowned", "indirect",
                    "dynamic", "optional", "nonisolated", "distributed",
                ],
                publish: Publish::UnlessModifier(&["private", "fileprivate"]),
                layout: Layout::Braces,
                annotation_starts: &["@"],
            },
            Language::Go => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: &[
                    Delim { open: "\"", close: "\"", escaped: true, char_literal: false },
                    Delim { open: "`", close: "`", escaped: false, char_literal: false },
                    Delim { open: "'", close: "'", escaped: true, char_literal: true },
                ],
                imports: &["import", "package"],
                declarations: &["func", "type", "var", "const"],
                modifiers: &[],
                // Go states visibility in the identifier itself, which is the
                // only language in the range that does.
                publish: Publish::ByCapital,
                layout: Layout::Braces,
                annotation_starts: &[],
            },
            Language::Python => Syntax {
                line_comments: HASH,
                block_comment: None,
                strings: PY_QUOTES,
                imports: &["import", "from"],
                declarations: &["def", "class", "async"],
                modifiers: &["async"],
                // The honest floor. Anything can be replaced at runtime, so
                // what dependents can see is not fully answerable even in
                // principle. A leading underscore is a convention, recorded as
                // a measured limit rather than as an answer.
                publish: Publish::UnlessLeadingUnderscore,
                layout: Layout::Indentation,
                annotation_starts: &["@"],
            },
            Language::ArkTs => Syntax {
                line_comments: SLASH,
                block_comment: C_BLOCK,
                strings: QUOTES_AND_BACKTICK,
                imports: &["import", "export"],
                declarations: &[
                    "class", "interface", "enum", "function", "const", "let", "var",
                    "type", "namespace", "declare", "struct", "abstract", "async",
                ],
                modifiers: &[
                    "export", "default", "declare", "abstract", "async", "static",
                    "readonly", "public", "private", "protected", "override",
                ],
                publish: Publish::OnlyWithModifier(&["export"]),
                layout: Layout::Braces,
                annotation_starts: &["@"],
            },
        }
    }
}

/// How far a language's route has actually got, as seven facts rather than an
/// opinion.
///
/// This exists because "ten languages are done" and "ten languages have a
/// rough route" are different sentences, and only one of them is true. Each
/// rung is a thing somebody can check, and each one names the evidence for it,
/// so the answer to *how much further* is a count rather than a feeling.
///
/// The rungs are in the order they have to be climbed. A language cannot be
/// replayed over real history before it has a route, and a route whose unit is
/// the wrong size cannot be measured against a build that uses the right one.
pub struct Ladder {
    /// 1. A route in `src/`, at all.
    pub scanner: bool,
    /// 2. Run against a real tree, named. Not a fixture written to pass.
    pub real_code: Option<&'static str>,
    /// 3. Every in-project import on that tree resolved, so the propagation
    ///    half has no holes in it.
    pub complete: bool,
    /// 4. The unit of the BEST route available is the language's own unit of
    ///    compilation. Where this is false, every figure is a figure about
    ///    files and the language builds something larger.
    ///
    ///    Scored against the best route rather than against the scanner, which
    ///    is a correction: rungs 5 and 7 were already scored that way, and
    ///    scoring this one against the scanner alone said C# had the wrong
    ///    unit while `librarian build <csproj>` had been keying assemblies all
    ///    along. The inconsistency was mine and it flattered nothing — it
    ///    understated two languages.
    pub own_unit: bool,
    /// 5. A route better than this scanner — the compiler's own view, or an
    ///    interface artifact the toolchain already produces.
    pub real_route: Option<&'static str>,
    /// 6. The determinism gate passes: the same input builds byte-identically,
    ///    or identity has nothing to key on.
    pub determinism: Option<&'static str>,
    /// 7. Replayed over real history with both correctness gates run.
    pub replayed: Option<&'static str>,
    /// The next rung, in a sentence. This is the "how far to go" column, and
    /// it is deliberately specific: a vague one would let the distance look
    /// shorter than it is.
    pub missing: &'static str,
}

impl Ladder {
    pub fn reached(&self) -> usize {
        [
            self.scanner,
            self.real_code.is_some(),
            self.complete,
            self.own_unit,
            self.real_route.is_some(),
            self.determinism.is_some(),
            self.replayed.is_some(),
        ]
        .iter()
        .filter(|x| **x)
        .count()
    }

    /// `+` reached, `-` not. Seven characters, in rung order.
    pub fn marks(&self) -> String {
        [
            self.scanner,
            self.real_code.is_some(),
            self.complete,
            self.own_unit,
            self.real_route.is_some(),
            self.determinism.is_some(),
            self.replayed.is_some(),
        ]
        .iter()
        .map(|x| if *x { '+' } else { '-' })
        .collect()
    }
}

pub const RUNGS: [&str; 7] = [
    "a route in src/",
    "run against a real tree",
    "every in-project import resolved",
    "the best route's unit is the language's unit",
    // Rung 5 had one clause until 054, and the second one is a decision
    // rather than a discovery.
    //
    // "Better than the scanner" assumes the scanner is the thing being
    // improved on, which is true for nine of the ten. Rust's toolchain
    // publishes nothing usable — 053 measured `.rmeta` moving when a comment
    // is reworded, so it is an identity and not a surface — so for Rust the
    // scanner IS the route, and a comparison against itself is not a
    // measurement. The rung then has to say what it is actually for: not
    // that a second artifact won a contest, but that the route a dependent's
    // key rests on cannot miss a change.
    //
    // 054 made Rust's scanner sound and the rung was left unawarded for a
    // day, because widening it changes what a rung means for every language
    // and that is not a call to make while implementing one of them.
    "a route better than the scanner, or where the toolchain publishes \
     nothing, a scanner that cannot miss a change",
    "the determinism gate passes",
    "replayed over real history",
];

struct Delim {
    open: &'static str,
    close: &'static str,
    /// Whether a backslash escapes the closing delimiter.
    escaped: bool,
    /// Whether this delimiter opens a *character* literal, which must be
    /// checked to be one before it is believed. See [`looks_like_char`].
    char_literal: bool,
}

/// Whether a quote at `i` opens a character literal rather than something else
/// spelled with the same mark.
///
/// `'x'`, `'\n'` and `'\u{1f600}'` are characters. `'a` in `Parser<'a>` is a
/// lifetime, and believing it would blank the rest of the file.
fn looks_like_char(b: &[u8], i: usize) -> bool {
    b.get(i + 1) == Some(&b'\\') || b.get(i + 2) == Some(&b'\'')
}

enum Publish {
    /// Published unless one of these modifiers restricts it. The default for
    /// languages whose unstated visibility is at least module-wide.
    UnlessModifier(&'static [&'static str]),
    /// Published only when one of these says so.
    OnlyWithModifier(&'static [&'static str]),
    /// Go: an exported identifier begins with an upper-case letter.
    ByCapital,
    /// Python: a leading underscore asks not to be used. A convention, not a
    /// rule the runtime enforces.
    UnlessLeadingUnderscore,
}

enum Layout {
    Braces,
    Indentation,
}

struct Syntax {
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    strings: &'static [Delim],
    imports: &'static [&'static str],
    declarations: &'static [&'static str],
    modifiers: &'static [&'static str],
    publish: Publish,
    layout: Layout,
    /// Prefixes of a top-level line that decorates the declaration below it
    /// rather than being one: an attribute, an annotation, a preprocessor
    /// directive. Not a refusal, and not part of a name.
    annotation_starts: &'static [&'static str],
}

/// One declaration the scanner could name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub kind: String,
    /// Over the declaration's whole extent, comments removed and whitespace
    /// collapsed. The body is in here deliberately — see the module note.
    pub digest: Identity,
    pub published: bool,
    /// The identifiers this declaration mentions. Seeds the use-closure, and
    /// is never part of a digest: in a digest they would move a key when a body
    /// was reformatted.
    pub mentions: Vec<String>,
    pub line: usize,
    /// Whether this declaration's own BODY travels to dependents, so that
    /// everything the body reaches is part of what dependents compile
    /// against — a Rust `#[inline]` function, or a generic one, whose body is
    /// in the metadata or monomorphised in the caller's crate.
    ///
    /// [053](../experiments/053-rust-and-visibility/RESULT.md) is why this
    /// field exists. A private helper reached through one of these is
    /// compiled into the dependent, and a surface computed from VISIBILITY
    /// cannot see it: the helper went from `n * 1` to `n * 10`, the
    /// dependent's answers went from `4 5` to `31 41`, and the scanner held.
    /// The flag seeds a reachability walk rather than deciding anything on
    /// its own — [`crate::scan`] runs it across a whole crate, because the
    /// helper is usually in another file.
    pub exposes_body: bool,
}

/// Why a file cannot be keyed. Each one costs a rebuild and nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub line: usize,
    pub why: String,
    pub text: String,
}

/// What one file says about itself.
#[derive(Clone, Debug)]
pub struct Surface {
    pub language: Language,
    pub rows: Vec<Row>,
    /// What this file names as a dependency, verbatim, in the order found.
    pub imports: Vec<String>,
    /// Every identifier the file mentions, comments and string bodies excluded.
    pub mentions: BTreeSet<String>,
    pub refusals: Vec<Refusal>,
    /// The file's own bytes. Always an input to its own identity.
    pub own: Identity,
    pub lines: usize,
    /// Everything at the top level that could not be given a name: a
    /// conditional directive, an attribute, a module-level statement, a
    /// declarator shape the scanner cannot read. One digest over the lot,
    /// published, so a change to any of it reaches every dependent.
    ///
    /// This is where a language's roughness shows up as a number. A file whose
    /// remainder is most of it has a surface that moves on nearly every edit —
    /// never wrong, and not yet worth much.
    pub folded: Option<Identity>,
    pub folded_lines: usize,
}

impl Surface {
    /// Whether this file can be keyed at all.
    ///
    /// One refusal is enough. A declaration no dependent can name cannot be
    /// excluded from anybody's key, so a surface with a hole in it is not a
    /// smaller surface — it is an unsound one.
    pub fn keyable(&self) -> bool {
        self.refusals.is_empty()
    }

    /// The digest of what dependents can see.
    ///
    /// Sorted and labelled, for the reason the identity stream is: an
    /// unlabelled field can be mistaken for another one, and this is read
    /// exactly when something has been recognised that should not have been.
    pub fn published(&self) -> Identity {
        let mut rows: Vec<(&str, &str, &str)> = self
            .rows
            .iter()
            .filter(|r| r.published)
            .map(|r| (r.name.as_str(), r.kind.as_str(), r.digest.full()))
            .collect();
        rows.sort();
        let mut s = String::with_capacity(128 + rows.len() * 96);
        s.push_str(SURFACE_SCHEME);
        s.push('\n');
        s.push_str("rules\t");
        s.push_str(&self.language.rules());
        s.push('\n');
        for (name, kind, digest) in rows {
            s.push_str("publishes\t");
            s.push_str(kind);
            s.push('\t');
            s.push_str(name);
            s.push('\t');
            s.push_str(digest);
            s.push('\n');
        }
        // The remainder is part of the surface, not a note beside it. Leaving
        // it out would be the silent failure: a conditional directive or a
        // module-level statement that moved no digest.
        match &self.folded {
            Some(f) => {
                s.push_str("remainder\t");
                s.push_str(f.full());
                s.push('\n');
            }
            None => s.push_str("remainder\tnone\n"),
        }
        hash_bytes(s.as_bytes())
    }

    /// The names this file publishes. What a dependent can cite it by.
    pub fn published_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .rows
            .iter()
            .filter(|r| r.published)
            .map(|r| r.name.clone())
            .collect();
        names.sort();
        names.dedup();
        names
    }
}

/// Read one file and say what it publishes.
pub fn read(path: &Path) -> io::Result<Surface> {
    let language = Language::of_path(path).ok_or_else(|| {
        io::Error::other(format!(
            "{}: no route for this extension. A language the scanner has not \
             been shown is a refusal, not a guess",
            path.display()
        ))
    })?;
    let bytes = std::fs::read(path)?;
    // BYTES THAT ARE NOT UTF-8 ARE NOT A FILE THIS SCANNER HAS BEEN SHOWN, and
    // reading them lossily is the one kind of wrong this module does not get to
    // be. `from_utf8_lossy` turns every invalid byte into the same replacement
    // character, so two sources that differ collapse to one text and hash to
    // one digest. Measured on two one-line headers whose only difference is a
    // single byte - `83 8d` against `83 8e`, two ordinary Shift-JIS characters
    // - both published `0aa34eb9fade`. The file's OWN key moved, because that
    // is taken over the real bytes, so the file itself would rebuild; its
    // dependents would not. That is a change reaching nobody, which is the
    // single failure principle 7 does not tolerate.
    //
    // It was not caught by the sweep on purpose. Shift-JIS puts `\` and `[` in
    // the second byte of ordinary characters, so the mojibake escaped a closing
    // quote, the quote phase inverted, and the unbalanced brackets left every
    // later line unclaimed. Two of CircleAI's headers were refused by that
    // accident, for a reason that named none of this. A file encoded in
    // anything else would have keyed.
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text.to_owned(),
        Err(e) => return Ok(not_utf8(language, &bytes, e.valid_up_to())),
    };
    let mut surface = of_source(language, &text);
    // The file's own bytes as they are on disk, not the lossy copy: a key over
    // a repaired copy of a file is a key over something that is not there.
    surface.own = hash_bytes(&bytes);
    Ok(surface)
}

/// A refusal naming the encoding, for a file that is not UTF-8.
///
/// Refused rather than repaired, and refused with the cause stated. Nothing
/// here guesses at a codepage: a scanner that re-encoded Shift-JIS on a hunch
/// would be keying a file that is not the one on disk, which is the mistake
/// [`read`] already refuses to make about its own digest. The row still carries
/// `own` over the real bytes, so the file rebuilds correctly - what is withheld
/// is any claim about what it publishes.
fn not_utf8(language: Language, bytes: &[u8], valid_up_to: usize) -> Surface {
    let newlines = |upto: usize| bytes[..upto].iter().filter(|b| **b == b'\n').count();
    Surface {
        language,
        rows: Vec::new(),
        imports: Vec::new(),
        mentions: BTreeSet::new(),
        refusals: vec![Refusal {
            line: newlines(valid_up_to) + 1,
            // The CAUSE is the encoding; the byte offset is the example. They
            // were one string first, and the report's "commonest first"
            // tally then listed eighteen causes of one file each because no
            // two files break at the same byte.
            why: "not valid UTF-8, so this file is in some other encoding. Every \
                  invalid byte reads as one replacement character, which makes two \
                  different sources identical to this scanner and would publish one \
                  digest for both - a change no dependent would be told about"
                .to_string(),
            text: format!(
                "first invalid byte at offset {valid_up_to}: {:#04x}",
                bytes.get(valid_up_to).copied().unwrap_or(0)
            ),
        }],
        own: hash_bytes(bytes),
        lines: newlines(bytes.len()) + usize::from(!bytes.is_empty()),
        folded: None,
        folded_lines: 0,
    }
}

/// The scanner. Separate from [`read`] so every test is a string rather than a
/// temporary directory.
pub fn of_source(language: Language, src: &str) -> Surface {
    let syn = language.syntax();
    let (no_comments, code) = scrub(src, &syn);
    let lines: Vec<&str> = src.lines().collect();
    let code_lines: Vec<&str> = code.lines().collect();
    let plain_lines: Vec<&str> = no_comments.lines().collect();

    let mut rows = Vec::new();
    let mut imports = Vec::new();
    let mut refusals = Vec::new();
    let mut mentions = BTreeSet::new();

    for word in identifiers(&code) {
        mentions.insert(word);
    }

    let depths = depth_at_line_start(&code_lines, &syn);

    // THE INVARIANT, and the reason folding is allowed to be crude.
    //
    // Every non-blank line has to be accounted for by exactly one of three
    // things: a named declaration's extent, an import, or the folded
    // remainder. A line nobody claims is a line this scanner lost track of —
    // and a lost line is how a change goes missing, which is the one failure
    // principle 7 does not tolerate. So an unaccounted line is a refusal, and
    // the whole file is rebuilt.
    //
    // With that invariant checked, anything the scanner cannot name can be
    // folded into one published lump instead of refused: the text is still
    // inside the published digest, so a change to it still reaches every
    // dependent. It costs precision — one edit anywhere in the remainder moves
    // the whole file's surface — and it cannot miss.
    let mut covered = vec![false; code_lines.len()];
    let mut folded: Vec<usize> = Vec::new();
    // WHICH LINES BELONG TO AN ANNOTATION, INCLUDING THE ONES THAT CONTINUE IT.
    //
    // An attribute that opens a bracket and closes it three lines later is one
    // annotation, and the inline-attribute test below has to be able to walk up
    // over all of it. Reading `starts_with_any` for that walk only recognises
    // the FIRST line of such a group, so `#[inline]` sitting above a
    // multi-line attribute would stop the walk at a line like `)]` and narrow
    // the surface - which is the one direction this scanner is not allowed to
    // be wrong in.
    let mut attr_lines = vec![false; code_lines.len()];

    let mut i = 0;
    while i < code_lines.len() {
        let raw = code_lines[i];
        let trimmed = raw.trim();
        let at_top = match syn.layout {
            Layout::Braces => depths[i] == 0,
            Layout::Indentation => !raw.starts_with([' ', '\t']),
        };
        if trimmed.is_empty() {
            covered[i] = true;
            i += 1;
            continue;
        }
        if !at_top {
            // Inside something. It is covered by whichever declaration claimed
            // it, and the sweep at the end catches it if nothing did.
            i += 1;
            continue;
        }

        // A macro publishes a name and declares nothing. `#define` in a header
        // is as public as a function in it, so it gets a row of its own rather
        // than going into the remainder, where every macro edit would move
        // every dependent.
        if let Some(directive) = language.macro_directive() {
            if close_up_directive(trimmed).starts_with(directive) {
                let end = continued_to(&code_lines, i);
                match words(trimmed).into_iter().nth(1) {
                    Some(name) => {
                        rows.push(span_row(
                            name,
                            "macro".to_string(),
                            true,
                            &plain_lines,
                            &code_lines,
                            i,
                            end,
                        ));
                    }
                    // `#define` with nothing after it. Folded rather than
                    // guessed at.
                    None => folded.push(i),
                }
                mark(&mut covered, i, end);
                i = end + 1;
                continue;
            }
        }

        if let Some(found) = starts_with_word(&close_up_directive(trimmed), syn.imports) {
            // `export` in ArkTS is both an import keyword and a modifier, and
            // `export function add(…) {` opens a brace — so the group rule
            // below would swallow the function as though it were a list of
            // imported names. A line that declares something is a declaration
            // first, whatever keyword it begins with.
            let also_declares = (found == "export" || found == "using" || found == "import")
                && has_declaration(trimmed, &syn);

            // An import that opens a bracket, in any language that has one:
            // Go's `import ( … )`, ArkTS's `import { … } from './x'`. Reading
            // only the first line left every line inside at a depth no
            // declaration claimed, and the sweep refused the file on the
            // closing bracket — 503 of CircleAI's 539 Go files, and every
            // multi-line import in ArkTS.
            if let Some(end) = if also_declares {
                None
            } else {
                bracket_group_end(&code_lines, i)
            } {
                imports.push(plain_lines.get(i).unwrap_or(&"").trim().to_string());
                // The closing line is where `} from './x'` names the module.
                if end != i {
                    imports.push(plain_lines.get(end).unwrap_or(&"").trim().to_string());
                }
                // Only a real import LIST names one dependency per line. An
                // `export default defineConfig({ … })` is a statement, and
                // handing its contents to the resolver would invent imports
                // out of object keys.
                if found == "import" {
                    for k in (i + 1)..end {
                        let inner = plain_lines.get(k).copied().unwrap_or("").trim();
                        if !inner.is_empty() {
                            imports.push(inner.to_string());
                        }
                    }
                }
                mark(&mut covered, i, end);
                i = end + 1;
                continue;
            }
            imports.push(plain_lines.get(i).unwrap_or(&"").trim().to_string());
            if !also_declares {
                covered[i] = true;
                i += 1;
                continue;
            }
        }

        if is_punctuation_only(trimmed) {
            // Closes something already claimed, or is stray punctuation. Either
            // way it carries no name and no code.
            covered[i] = true;
            i += 1;
            continue;
        }

        // An annotation line that also declares something is a declaration,
        // not an annotation. `@main struct DemoApp: ExampleApp {` folded as an
        // attribute left the struct's whole body claimed by nobody, and the
        // sweep refused 10 of xtool's Swift files on it.
        //
        // The test is a declaration KEYWORD, deliberately, and not the
        // bare-declarator path C and C++ use: `#if defined(ONE)` would
        // otherwise be read as a declaration of something called `defined`.
        if starts_with_any(trimmed, syn.annotation_starts) && !has_declaration(trimmed, &syn) {
            // An attribute, an annotation or a conditional directive. It
            // changes what follows it — `#if`, `@Override`, `#[repr(C)]` — so
            // it goes into the remainder rather than being dropped.
            //
            // AND IT RUNS TO THE END OF ITS BRACKET, like every other group on
            // this walk. Reading only the first line is the same bookkeeping
            // failure the import handler above had to correct: an attribute
            // written over several lines left its continuation lines claimed by
            // nobody and the sweep refused the whole file on them. Measured
            // across four real trees, that single line of arithmetic was 33 of
            // 47 refusals - every Android `[Activity(…)]` written one argument
            // per line, Kotlin's `@Deprecated` with a concatenated message,
            // Swift's `@available`, and `@pytest.mark.parametrize` over three
            // lines. The group is folded entire, so its text is still inside
            // the published digest and a change to any of it still reaches
            // every dependent.
            let end = bracket_group_end(&code_lines, i).unwrap_or(i);
            for k in i..=end {
                if !code_lines[k].trim().is_empty() {
                    folded.push(k);
                }
                attr_lines[k] = true;
            }
            mark(&mut covered, i, end);
            i = end + 1;
            continue;
        }

        match declaration_at(&code_lines, &plain_lines, &depths, i, &syn, language) {
            Ok((mut row, next)) => {
                mark(&mut covered, i, next.saturating_sub(1));
                // Whether this declaration's body travels to dependents.
                //
                // The test reads the whole EXTENT, not the head, and that is
                // the correction that made this rule work at all. A Rust
                // row is a top-level item, so nearly every method lives
                // inside an `impl` block and the row is the impl — named
                // after the type, with a head like `impl Foo {` that says
                // nothing about the generics inside it. On CircleAI's crate
                // **29 of its 30 public generic functions are indented
                // inside an impl**, so a head-only test found ZERO exposed
                // declarations in a 362-file crate and looked like a working
                // rule.
                //
                // Reading the extent over-approximates: one generic method
                // makes the whole impl expose everything it mentions. That
                // widens the surface, which costs a rebuild and cannot miss
                // a change.
                //
                // The attribute test also looks ABOVE the declaration,
                // because `#[inline]` on a top-level item is folded into the
                // remainder on its own line and is not inside the extent.
                if language.inlines_across_units() {
                    let attr = language.inline_attribute();
                    let last = next.saturating_sub(1).min(code_lines.len().saturating_sub(1));
                    for k in i..=last {
                        let line = code_lines[k].trim();
                        if line.contains("fn ") && generic_head(line) {
                            row.exposes_body = true;
                            break;
                        }
                        if generic_head(line) && starts_with_word(line, &["impl"]).is_some() {
                            row.exposes_body = true;
                            break;
                        }
                        if let Some(a) = attr {
                            if starts_with_any(line, syn.annotation_starts) && line.contains(a) {
                                row.exposes_body = true;
                                break;
                            }
                        }
                    }
                    if let Some(a) = attr {
                        let mut k = i;
                        while k > 0 && !row.exposes_body {
                            let above = code_lines[k - 1].trim();
                            if above.is_empty() {
                                k -= 1;
                                continue;
                            }
                            // `attr_lines` rather than `starts_with_any`, so a
                            // multi-line attribute is walked over whole: its
                            // last line is `)]` and starts with nothing.
                            if !attr_lines[k - 1] {
                                break;
                            }
                            if above.contains(a) {
                                row.exposes_body = true;
                            }
                            k -= 1;
                        }
                    }
                }
                rows.push(row);
                i = next;
            }
            Err((_why, end)) => {
                // Folded, not refused, in every language — and the invariant is
                // what makes that safe rather than convenient. The text goes
                // into the published digest either way, so the change still
                // reaches every dependent; what is lost is the ability to say
                // WHICH declaration moved.
                //
                // Every top level in the range has shapes that are not named
                // declarations: C and C++ because a declarator can take any
                // form the grammar allows, Python and ArkTS because statements
                // there run on import, C# because a file can be a program, and
                // all of them because of macros, conditionals and generated
                // code. Refusing each of those would rebuild whole files for
                // shapes we can account for exactly.
                //
                // So the only refusal left is the sweep below: a line the
                // scanner's own bookkeeping lost. That one cannot be folded,
                // because folding it would mean knowing it was there.
                let end = end.min(code_lines.len().saturating_sub(1));
                for k in i..=end {
                    if !code_lines[k].trim().is_empty() {
                        folded.push(k);
                    }
                }
                mark(&mut covered, i, end);
                i = end + 1;
            }
        }
    }

    // The sweep. Anything still unclaimed means the scanner's own bookkeeping
    // did not add up on this file, which is the only kind of refusal that
    // cannot be reasoned away.
    for (n, line) in code_lines.iter().enumerate() {
        if !covered[n] && !line.trim().is_empty() {
            refusals.push(Refusal {
                line: n + 1,
                why: "a line no declaration, import or remainder accounts for".to_string(),
                text: lines.get(n).unwrap_or(&"").trim().chars().take(96).collect(),
            });
        }
    }

    folded.sort_unstable();
    folded.dedup();
    let folded_digest = if folded.is_empty() {
        None
    } else {
        let text: Vec<&str> = folded
            .iter()
            .map(|n| plain_lines.get(*n).copied().unwrap_or(""))
            .collect();
        Some(hash_bytes(collapse(&text.join("\n")).as_bytes()))
    };

    Surface {
        language,
        rows,
        imports,
        mentions,
        refusals,
        own: hash_bytes(src.as_bytes()),
        lines: lines.len(),
        folded: folded_digest,
        folded_lines: folded.len(),
    }
}

fn mark(covered: &mut [bool], from: usize, to: usize) {
    let last = to.min(covered.len().saturating_sub(1));
    for c in covered.iter_mut().take(last + 1).skip(from) {
        *c = true;
    }
}

/// If the line at `start` opens a bracket that closes on a later line, which
/// line that is.
///
/// Counted here rather than read out of the depth table, because Python has no
/// depth table — its blocks are indentation, so every line reads as depth 0 —
/// and `from .contracts import ( … )` is the commonest multi-line import in
/// the range. 372 of CircleAI's 981 Python files refused on the names inside
/// one.
fn bracket_group_end(code: &[&str], start: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (n, line) in code.iter().enumerate().skip(start) {
        for ch in line.chars() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        if depth <= 0 {
            // Balanced on its own line: an ordinary one-line import.
            return if n > start { Some(n) } else { None };
        }
    }
    None
}

/// Where a backslash-continued line ends. A multi-line macro is one line of
/// source as far as the preprocessor is concerned, and as far as its digest is.
fn continued_to(code: &[&str], start: usize) -> usize {
    let mut i = start;
    while i < code.len() && code[i].trim_end().ends_with('\\') {
        i += 1;
    }
    i.min(code.len().saturating_sub(1))
}

/// A row over a span of lines, with its mentions gathered from the same span.
fn span_row(
    name: String,
    kind: String,
    published: bool,
    plain_lines: &[&str],
    code_lines: &[&str],
    from: usize,
    to: usize,
) -> Row {
    let last_plain = to.min(plain_lines.len().saturating_sub(1));
    let last_code = to.min(code_lines.len().saturating_sub(1));
    let body = plain_lines[from..=last_plain].join("\n");
    let mut mentions = identifiers(&code_lines[from..=last_code].join("\n"));
    mentions.sort();
    mentions.dedup();
    Row {
        name,
        kind,
        digest: hash_bytes(collapse(&body).as_bytes()),
        published,
        mentions,
        line: from + 1,
        // Set by the caller, which is the only place that can see the
        // attribute lines above a declaration: `#[inline]` is folded into the
        // remainder on its own line, so a row built from the declaration's
        // extent alone cannot know about it.
        exposes_body: false,
    }
}

/// Whether a declaration head is generic: a `<` before whatever opens the
/// declaration's parameters or body.
///
/// `fn f<T>(x: T)` is generic; `fn f(x: Vec<i32>)` is not, and the position
/// test is what separates them. Being wrong in the generic direction costs
/// precision and nothing else, since it only ever widens what the surface
/// carries.
fn generic_head(head: &str) -> bool {
    let stop = head
        .find(['(', '{', '=', ';'])
        .unwrap_or(head.len());
    head[..stop].contains('<')
}

/// Blank out what is not code.
///
/// Two copies, both byte-for-byte the same length as the source so an offset in
/// either indexes the other:
///
/// - `no_comments` keeps string bodies. Digests are taken over this, because a
///   comment must not move a key and a string literal must.
/// - `code` blanks string bodies too. Scanning and identifier collection use
///   this, so a keyword inside a string is not a declaration.
fn scrub(src: &str, syn: &Syntax) -> (String, String) {
    let b = src.as_bytes();
    let mut plain = b.to_vec();
    let mut code = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\n' {
            i += 1;
            continue;
        }
        // A line comment.
        if let Some(open) = syn.line_comments.iter().find(|m| at(b, i, m)) {
            let _ = open;
            while i < b.len() && b[i] != b'\n' {
                plain[i] = b' ';
                code[i] = b' ';
                i += 1;
            }
            continue;
        }
        // A block comment. Unterminated is not an error here: the refusal for
        // it comes from the unbalanced braces it leaves behind.
        if let Some((open, close)) = syn.block_comment {
            if at(b, i, open) {
                let mut j = i;
                while j < b.len() && !at(b, j, close) {
                    if b[j] != b'\n' {
                        plain[j] = b' ';
                        code[j] = b' ';
                    }
                    j += 1;
                }
                let end = (j + close.len()).min(b.len());
                for k in j..end {
                    if b[k] != b'\n' {
                        plain[k] = b' ';
                        code[k] = b' ';
                    }
                }
                i = end;
                continue;
            }
        }
        // A string. The delimiter list is longest-first per language.
        if let Some(d) = syn
            .strings
            .iter()
            .find(|d| at(b, i, d.open) && (!d.char_literal || looks_like_char(b, i)))
        {
            let start = i;
            let mut j = i + d.open.len();
            while j < b.len() {
                if d.escaped && b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if at(b, j, d.close) {
                    j += d.close.len();
                    break;
                }
                j += 1;
            }
            let end = j.min(b.len());
            for k in start..end {
                if b[k] != b'\n' {
                    code[k] = b' ';
                }
            }
            i = end;
            continue;
        }
        i += 1;
    }
    (
        String::from_utf8(plain).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()),
        String::from_utf8(code).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()),
    )
}

fn at(b: &[u8], i: usize, needle: &str) -> bool {
    let n = needle.as_bytes();
    i + n.len() <= b.len() && &b[i..i + n.len()] == n
}

/// Brace depth at the start of each line, counted over the scrubbed copy.
///
/// A preprocessor directive's brackets are NOT counted, and that is not a
/// shortcut. libuv writes
///
/// ```text
///   #define UV_BEGIN_DISABLE_CRT_ASSERT()  \
///     {                                    \
///       …
///   #define UV_END_DISABLE_CRT_ASSERT()    \
///       …                                  \
///     }
/// ```
///
/// — a brace opened in one macro and closed in another. Counted as block
/// structure, the depth stays one too deep for the rest of the file, every
/// later top-level line looks nested, nothing claims it, and the sweep refuses
/// the file. A macro is text the preprocessor pastes, not a block.
fn depth_at_line_start(lines: &[&str], syn: &Syntax) -> Vec<i32> {
    let mut out = Vec::with_capacity(lines.len());
    let mut depth = 0i32;
    let hash_directives = syn.annotation_starts.contains(&"#");
    let mut in_directive = false;
    for line in lines {
        out.push(depth);
        if !matches!(syn.layout, Layout::Braces) {
            continue;
        }
        let trimmed = line.trim();
        if hash_directives {
            if trimmed.starts_with('#') {
                in_directive = true;
            }
            if in_directive {
                // A continued directive runs on until a line that does not
                // end in a backslash.
                in_directive = line.trim_end().ends_with('\\');
                continue;
            }
        }
        for ch in trimmed.chars() {
            match ch {
                '{' | '(' | '[' => depth += 1,
                '}' | ')' | ']' => depth -= 1,
                _ => {}
            }
        }
        if depth < 0 {
            depth = 0;
        }
    }
    out
}

/// A preprocessor directive with the space between `#` and its name closed up,
/// so one spelling can be matched against.
///
/// C and C++ allow whitespace between the `#` and the directive name, and real
/// code uses it to show nesting. libuv writes
///
///     #if defined(__MVS__)
///     # include "zos-base.h"
///     #endif
///
/// and matching only the closed-up spelling did not MISREAD those lines, it
/// made them INVISIBLE: no import, no citation, and no hole where a header is
/// not in the tree. Two of libuv's files read a z/OS header this way, so the
/// scan reported four unresolved includes when there are six, and 1121 `#
/// define` macros went into the remainder instead of getting a row each. Both
/// errors are in the flattering direction.
///
/// Borrowed when there is nothing to close up, which is almost every line.
pub fn close_up_directive(line: &str) -> Cow<'_, str> {
    let rest = match line.strip_prefix('#') {
        Some(rest) if rest.starts_with([' ', '\t']) => rest,
        _ => return Cow::Borrowed(line),
    };
    Cow::Owned(format!("#{}", rest.trim_start()))
}

fn starts_with_word<'a>(line: &str, words: &[&'a str]) -> Option<&'a str> {
    let first = line
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '#' || c == '@'))
        .next()
        .unwrap_or("");
    words.iter().copied().find(|w| *w == first)
}

fn starts_with_any(line: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| line.starts_with(p))
}

fn is_punctuation_only(line: &str) -> bool {
    !line.is_empty() && line.chars().all(|c| !c.is_alphanumeric() && c != '_')
}

fn has_declaration(line: &str, syn: &Syntax) -> bool {
    words(line).iter().any(|w| syn.declarations.contains(&w.as_str()))
}

/// Every identifier-shaped word in a line, in order.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in line.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Every identifier in a whole scrubbed source, deduplicated by the caller.
/// A leading digit makes it a number rather than a name.
fn identifiers(code: &str) -> Vec<String> {
    words(code)
        .into_iter()
        .filter(|w| !w.starts_with(|c: char| c.is_ascii_digit()))
        .collect()
}

/// Read one top-level declaration starting at `start`.
///
/// Returns the row and the line to continue from, or why the file cannot be
/// keyed. Erring here is the whole safety of the module: a declaration that
/// cannot be named is refused rather than skipped, because a name nobody can
/// cite cannot be excluded from anybody's key either.
/// The error carries the extent as well as the reason, so a caller that folds
/// rather than refuses knows how much to fold. Advancing one line instead
/// would scan the inside of a statement as though it were the top level.
type NotADeclaration = (String, usize);

fn declaration_at(
    code: &[&str],
    plain: &[&str],
    depths: &[i32],
    start: usize,
    syn: &Syntax,
    language: Language,
) -> Result<(Row, usize), NotADeclaration> {
    let end = extent(code, depths, start, syn);
    let head = code[start];

    let line_words = words(head);
    if line_words.is_empty() {
        return Err(("a top-level line with no identifier in it".to_string(), end));
    }

    let keyword = line_words
        .iter()
        .find(|w| syn.declarations.contains(&w.as_str()))
        .cloned();

    // In C and C++ a declaration need not contain a keyword at all, because a
    // type name is just a name. `uv_loop_t *loop;` declares something and says
    // so with nothing but identifiers, and a table of type keywords refused
    // 298 of libuv's 369 files on exactly this.
    let kind = match (&keyword, language.bare_declarations()) {
        (Some(k), _) => k.clone(),
        (None, true) => "declaration".to_string(),
        (None, false) => {
            return Err((
                format!(
                    "no declaration keyword the {} scanner knows",
                    language.name()
                ),
                end,
            ))
        }
    };

    // Which end of the line the name is on depends on the language. C puts the
    // declarator after the type; everything else puts the name after the
    // keyword. And a `typedef struct { … } name;` puts it on the LAST line of
    // the extent, which is why the fallback looks there.
    let name = if language.bare_declarations() {
        declarator_name(head, syn)
            .or_else(|| declarator_name(code.get(end).copied().unwrap_or(""), syn))
            .or_else(|| name_after(&line_words, &kind, syn))
    } else {
        name_after(&line_words, &kind, syn)
            .or_else(|| declarator_name(code.get(end).copied().unwrap_or(""), syn))
    };
    let name = match name {
        Some(n) => n,
        None => {
            return Err((
                format!("a `{kind}` with no name a dependent could cite it by"),
                end,
            ))
        }
    };

    let published = publishes(&line_words, &name, syn);
    Ok((
        span_row(name, kind, published, plain, code, start, end),
        end + 1,
    ))
}

/// The identifier being declared, where the type is itself just a name.
///
/// The last identifier before whichever of `(`, `=`, `[`, `;` or `{` comes
/// first, skipping keywords and modifiers:
///
/// ```text
///   uv_loop_t *loop;                        -> loop
///   int add(int a, int b) {                 -> add
///   static uv_once_t once = UV_ONCE_INIT;   -> once
///   typedef struct uv_loop_s uv_loop_t;     -> uv_loop_t
///   } uv_buf_t;                             -> uv_buf_t
/// ```
///
/// It gets function-pointer declarators wrong, and that costs precision rather
/// than soundness: the row's digest covers the declaration's whole extent
/// whatever the row is called, and two rows that end up sharing a name both
/// appear in the published stream with their own digests.
fn declarator_name(line: &str, syn: &Syntax) -> Option<String> {
    let cut = line.find(['(', '=', '[', ';', '{']).unwrap_or(line.len());
    words(&line[..cut])
        .into_iter()
        .filter(|w| {
            !syn.modifiers.contains(&w.as_str())
                && !syn.declarations.contains(&w.as_str())
                && !w.chars().next().is_some_and(|c| c.is_ascii_digit())
        })
        .next_back()
}

/// Where a declaration ends.
///
/// For a brace language: the line where depth returns to where it started,
/// having risen; or, if it never rises, the first line that ends a statement.
/// For an indentation language: the line before the next line at column zero.
fn extent(code: &[&str], depths: &[i32], start: usize, syn: &Syntax) -> usize {
    match syn.layout {
        Layout::Indentation => {
            // A HEAD THAT SPANS LINES PUTS ITS OWN CLOSE BACK AT COLUMN ZERO.
            //
            //     for _c, _w in zip(
            //         "ABCDEFG",
            //         (667, 667, 722),
            //     ):
            //         _HELVETICA_WIDTHS[_c] = _w
            //
            // An indentation walk starting at `start + 1` meets `):` at column
            // zero, ends the statement one line above it, and leaves the body
            // underneath claimed by nobody - which the sweep refuses the file
            // for. The same shape in a `def` whose parameters are one per line
            // orphans the whole function body. So the walk begins after the
            // head's bracket closes, not after its first line.
            let head_end = bracket_group_end(code, start).unwrap_or(start);
            let mut i = head_end + 1;
            while i < code.len() {
                let line = code[i];
                if !line.trim().is_empty() && !line.starts_with([' ', '\t']) {
                    return i - 1;
                }
                i += 1;
            }
            code.len() - 1
        }
        Layout::Braces => {
            // The first line that leaves us back at the depth we started from
            // ends the declaration — whether it closed a block it opened, or
            // never opened one at all.
            //
            // The second half of that is not a detail. An earlier version
            // required the depth to have risen first, so `pub fn ok() {}` —
            // which opens and closes on its own line — had an extent running
            // to the end of the file, and every top-level line after it was
            // swallowed and never examined. A line the scanner never looks at
            // cannot refuse, so an unnameable declaration below a one-line one
            // would have been silently excluded from every dependent's key.
            // That is the 041 defect, reached through the extent rather than
            // through the walk.
            let base = depths[start];
            let mut i = start;
            while i < code.len() {
                if depths.get(i + 1).copied().unwrap_or(base) <= base {
                    // The brace that opens this declaration's body may be on a
                    // line of its own. Without looking ahead for it, a C#
                    // class's extent is its own header line, every member
                    // below it sits at a depth no declaration claimed, and the
                    // sweep refuses the file: 602 of circle-concierge's 626.
                    let mut j = i + 1;
                    while j < code.len() && code[j].trim().is_empty() {
                        j += 1;
                    }
                    if j < code.len()
                        && code[j].trim_start().starts_with('{')
                        && depths.get(j + 1).copied().unwrap_or(base) > base
                    {
                        i = j;
                        continue;
                    }
                    // AND A HEAD THAT IS NOT FINISHED YET. Angle brackets are
                    // not brackets to this scanner, so a declaration whose TYPE
                    // spans sixteen lines sits at depth zero the whole way
                    // down:
                    //
                    //     export const DEFAULT_AI_OPTIONS: Readonly<Required<
                    //       Pick<
                    //         AIOptions,
                    //         | "systemPrompt"
                    //       >
                    //     >> = {
                    //
                    // The extent ended on the first line, the object literal
                    // that follows was claimed by nobody, and four of
                    // CircleAI's files were refused on it. A line that ends in
                    // an operator, or is followed by one that begins with an
                    // operator, is unfinished - so it keeps going.
                    if j < code.len() && continues_head(code[i], code[j]) {
                        i = j;
                        continue;
                    }
                    return i;
                }
                i += 1;
            }
            code.len() - 1
        }
    }
}

/// Whether `next` continues `line` rather than beginning something new.
///
/// Deliberately a short list of operators that cannot END a declaration, and a
/// short list that cannot BEGIN one. That direction matters: joining two lines
/// that belong apart would put a following declaration inside this one's
/// extent, and a private declaration swallowing a published one would drop a
/// name from the published surface - the one direction this scanner must not be
/// wrong in. A line ending in `<` or `,`, or followed by one starting with `|`
/// or `>`, is not a declaration anybody could have finished reading.
fn continues_head(line: &str, next: &str) -> bool {
    const TRAILING: [char; 9] = ['<', ',', '|', '=', '+', '&', '(', '[', ':'];
    const LEADING: [char; 6] = ['|', '>', '.', '+', '&', ','];
    let line = line.trim_end();
    let next = next.trim_start();
    line.ends_with(|c| TRAILING.contains(&c)) || next.starts_with(|c| LEADING.contains(&c))
}

/// The name a dependent would cite this declaration by.
///
/// The first identifier after the declaration keyword that is not itself a
/// keyword or a modifier. Deliberately the bare name: a change to what a name
/// reaches moves the row for that name anyway, because the row's digest covers
/// the declaration's whole extent.
fn name_after(line_words: &[String], kind: &str, syn: &Syntax) -> Option<String> {
    let mut seen_kind = false;
    for w in line_words {
        if !seen_kind {
            if w == kind {
                seen_kind = true;
            }
            continue;
        }
        if syn.modifiers.contains(&w.as_str()) || syn.declarations.contains(&w.as_str()) {
            continue;
        }
        if w.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        return Some(w.clone());
    }
    // A declaration whose name precedes its keyword: `uv_handle_t` in a
    // `typedef`, a Go `func (r Receiver) Name()`. The last identifier on the
    // line is the better guess, and a guess here is still a name a dependent
    // can cite — a wrong one costs precision, not soundness, because the
    // digest covers the whole extent either way.
    line_words
        .iter()
        .rev()
        .find(|w| {
            !syn.modifiers.contains(&w.as_str())
                && !syn.declarations.contains(&w.as_str())
                && !w.chars().next().is_some_and(|c| c.is_ascii_digit())
        })
        .cloned()
}

fn publishes(line_words: &[String], name: &str, syn: &Syntax) -> bool {
    match syn.publish {
        Publish::UnlessModifier(restricting) => !line_words
            .iter()
            .any(|w| restricting.contains(&w.as_str())),
        Publish::OnlyWithModifier(allowing) => {
            line_words.iter().any(|w| allowing.contains(&w.as_str()))
        }
        Publish::ByCapital => name.chars().next().is_some_and(|c| c.is_uppercase()),
        Publish::UnlessLeadingUnderscore => !name.starts_with('_'),
    }
}

/// Collapse runs of whitespace to one space and trim.
///
/// So reindenting a declaration does not move its digest. Not a tokeniser:
/// `a +b` and `a + b` collapse to the same thing and `a+b` does not, which
/// costs a false rebuild on a reformat and never a missed change.
fn collapse(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(language: Language, src: &str) -> Surface {
        of_source(language, src)
    }

    #[test]
    fn every_language_declares_how_loose_its_answer_is() {
        // TOTAL OVER THE RANGE, AND AGREEING WITH THE CODE. A language added
        // with no entry would be keyed by this route and quoted as though its
        // figure were about a unit of compilation, which for six of the ten it
        // is not.
        assert_eq!(
            LOOSENESS.len(),
            ALL.len(),
            "the looseness register is not total over the range"
        );
        for l in ALL {
            let e = LOOSENESS
                .iter()
                .find(|e| e.language == l)
                .unwrap_or_else(|| panic!("{} declares no looseness", l.name()));
            assert_eq!(
                e.file_is_unit,
                l.file_is_the_unit(),
                "{} says one thing in the register and another in the code",
                l.name()
            );
            assert!(!e.figure_is_about.is_empty(), "{}", l.name());
            assert!(!e.visibility.is_empty(), "{}", l.name());
        }
        let mut seen: Vec<&str> = LOOSENESS.iter().map(|e| e.language.name()).collect();
        let before = seen.len();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(before, seen.len(), "a language is in the register twice");
    }

    #[test]
    fn six_of_the_ten_produce_a_figure_about_files() {
        // The count is asserted because the prose got it wrong: it named five,
        // and ArkTS - whose unit is a module - was missing. A number is harder
        // to be casually wrong about than a list.
        let files = LOOSENESS.iter().filter(|e| !e.file_is_unit).count();
        assert_eq!(
            files, 6,
            "the number of languages whose figure is about files has changed; the \
             register and `file_is_the_unit` must both say so deliberately"
        );
        for e in LOOSENESS.iter().filter(|e| !e.file_is_unit) {
            assert!(
                e.figure_is_about.contains("file"),
                "{} is not file-keyed and does not say its figure is about files",
                e.language.name()
            );
            assert_ne!(
                e.language.unit(),
                "translation unit",
                "{} cannot both be larger than a file and be a translation unit",
                e.language.name()
            );
        }
    }

    #[test]
    fn every_language_in_the_range_has_a_route() {
        // The whole point of this module. Ten, not two.
        assert_eq!(ALL.len(), 10);
        for l in ALL {
            assert!(!l.rules().is_empty(), "{} has no rules string", l.name());
            assert!(!l.unit().is_empty());
        }
    }

    #[test]
    fn rules_differ_per_language() {
        // Two languages sharing a rules string would let one answer for the
        // other out of one catalogue.
        let mut seen = BTreeSet::new();
        for l in ALL {
            assert!(seen.insert(l.rules()), "{} shares a rules string", l.name());
        }
    }

    #[test]
    fn extensions_resolve() {
        for (path, want) in [
            ("a.c", Language::C),
            ("a.h", Language::C),
            ("a.cc", Language::Cpp),
            ("a.cs", Language::CSharp),
            ("A.java", Language::Java),
            ("a.kt", Language::Kotlin),
            ("a.rs", Language::Rust),
            ("a.swift", Language::Swift),
            ("a.go", Language::Go),
            ("a.py", Language::Python),
            ("a.ets", Language::ArkTs),
        ] {
            assert_eq!(Language::of_path(Path::new(path)), Some(want), "{path}");
        }
        assert_eq!(Language::of_path(Path::new("a.txt")), None);
    }

    // ---- the one test that matters, ten times --------------------------------
    //
    // A comment edit must not move the published surface. A signature change
    // must. The first is what the whole scheme is for; the second is principle
    // 7, and it is the one that must never fail.

    struct Case {
        language: Language,
        before: &'static str,
        commented: &'static str,
        body_changed: &'static str,
        signature_changed: &'static str,
        published: &'static str,
        private: &'static str,
    }

    fn cases() -> Vec<Case> {
        vec![
            Case {
                language: Language::C,
                before: "int add(int a, int b) {\n  return a + b;\n}\nstatic int hidden(void) {\n  return 1;\n}\n",
                commented: "/* a comment */\nint add(int a, int b) {\n  return a + b;\n}\nstatic int hidden(void) {\n  return 1;\n}\n",
                body_changed: "int add(int a, int b) {\n  return b + a;\n}\nstatic int hidden(void) {\n  return 1;\n}\n",
                signature_changed: "long add(int a, int b) {\n  return a + b;\n}\nstatic int hidden(void) {\n  return 1;\n}\n",
                published: "add",
                private: "hidden",
            },
            Case {
                language: Language::Cpp,
                before: "class Shape {\npublic:\n  int area() { return 1; }\n};\nstatic int helper() { return 2; }\n",
                commented: "// what a shape is\nclass Shape {\npublic:\n  int area() { return 1; }\n};\nstatic int helper() { return 2; }\n",
                body_changed: "class Shape {\npublic:\n  int area() { return 7; }\n};\nstatic int helper() { return 2; }\n",
                signature_changed: "class Shape {\npublic:\n  long area() { return 1; }\n};\nstatic int helper() { return 2; }\n",
                published: "Shape",
                private: "helper",
            },
            Case {
                language: Language::CSharp,
                before: "public class Door {\n  public void Open() { }\n}\nprivate class Hinge {\n  void Turn() { }\n}\n",
                commented: "// a door\npublic class Door {\n  public void Open() { }\n}\nprivate class Hinge {\n  void Turn() { }\n}\n",
                body_changed: "public class Door {\n  public void Open() { Log(); }\n}\nprivate class Hinge {\n  void Turn() { }\n}\n",
                signature_changed: "public class Door {\n  public void Open(bool wide) { }\n}\nprivate class Hinge {\n  void Turn() { }\n}\n",
                published: "Door",
                private: "Hinge",
            },
            Case {
                language: Language::Java,
                before: "public class Door {\n  void open() { }\n}\nprivate class Hinge {\n  void turn() { }\n}\n",
                commented: "// a door\npublic class Door {\n  void open() { }\n}\nprivate class Hinge {\n  void turn() { }\n}\n",
                body_changed: "public class Door {\n  void open() { log(); }\n}\nprivate class Hinge {\n  void turn() { }\n}\n",
                signature_changed: "public class Door {\n  void open(boolean wide) { }\n}\nprivate class Hinge {\n  void turn() { }\n}\n",
                published: "Door",
                private: "Hinge",
            },
            Case {
                language: Language::Kotlin,
                before: "class Door {\n  fun open() { }\n}\nprivate class Hinge {\n  fun turn() { }\n}\n",
                commented: "// a door\nclass Door {\n  fun open() { }\n}\nprivate class Hinge {\n  fun turn() { }\n}\n",
                body_changed: "class Door {\n  fun open() { log() }\n}\nprivate class Hinge {\n  fun turn() { }\n}\n",
                signature_changed: "class Door {\n  fun open(wide: Boolean) { }\n}\nprivate class Hinge {\n  fun turn() { }\n}\n",
                published: "Door",
                private: "Hinge",
            },
            Case {
                language: Language::Rust,
                before: "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\nfn hidden() -> i32 {\n    1\n}\n",
                commented: "/// adds\npub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\nfn hidden() -> i32 {\n    1\n}\n",
                body_changed: "pub fn add(a: i32, b: i32) -> i32 {\n    b + a\n}\nfn hidden() -> i32 {\n    1\n}\n",
                signature_changed: "pub fn add(a: i64, b: i32) -> i32 {\n    a + b\n}\nfn hidden() -> i32 {\n    1\n}\n",
                published: "add",
                private: "hidden",
            },
            Case {
                language: Language::Swift,
                before: "public func add(a: Int, b: Int) -> Int {\n    return a + b\n}\nprivate func hidden() -> Int {\n    return 1\n}\n",
                commented: "// adds\npublic func add(a: Int, b: Int) -> Int {\n    return a + b\n}\nprivate func hidden() -> Int {\n    return 1\n}\n",
                body_changed: "public func add(a: Int, b: Int) -> Int {\n    return b + a\n}\nprivate func hidden() -> Int {\n    return 1\n}\n",
                signature_changed: "public func add(a: Int, b: Int, c: Int) -> Int {\n    return a + b\n}\nprivate func hidden() -> Int {\n    return 1\n}\n",
                published: "add",
                private: "hidden",
            },
            Case {
                language: Language::Go,
                before: "func Add(a int, b int) int {\n\treturn a + b\n}\nfunc hidden() int {\n\treturn 1\n}\n",
                commented: "// Add adds.\nfunc Add(a int, b int) int {\n\treturn a + b\n}\nfunc hidden() int {\n\treturn 1\n}\n",
                body_changed: "func Add(a int, b int) int {\n\treturn b + a\n}\nfunc hidden() int {\n\treturn 1\n}\n",
                signature_changed: "func Add(a int64, b int) int {\n\treturn a + b\n}\nfunc hidden() int {\n\treturn 1\n}\n",
                published: "Add",
                private: "hidden",
            },
            Case {
                language: Language::Python,
                before: "def add(a, b):\n    return a + b\n\ndef _hidden():\n    return 1\n",
                commented: "# adds\ndef add(a, b):\n    return a + b\n\ndef _hidden():\n    return 1\n",
                body_changed: "def add(a, b):\n    return b + a\n\ndef _hidden():\n    return 1\n",
                signature_changed: "def add(a, b, c):\n    return a + b\n\ndef _hidden():\n    return 1\n",
                published: "add",
                private: "_hidden",
            },
            Case {
                language: Language::ArkTs,
                before: "export function add(a: number, b: number): number {\n  return a + b;\n}\nfunction hidden(): number {\n  return 1;\n}\n",
                commented: "// adds\nexport function add(a: number, b: number): number {\n  return a + b;\n}\nfunction hidden(): number {\n  return 1;\n}\n",
                body_changed: "export function add(a: number, b: number): number {\n  return b + a;\n}\nfunction hidden(): number {\n  return 1;\n}\n",
                signature_changed: "export function add(a: number, b: number, c: number): number {\n  return a + b;\n}\nfunction hidden(): number {\n  return 1;\n}\n",
                published: "add",
                private: "hidden",
            },
        ]
    }

    // ---- the product's own claim, ten times ------------------------------
    //
    // The tests above ask what the scanner PUBLISHES. These ask what the
    // product DOES with it: a unit whose surface is already held is
    // recognised, and one whose surface moved is not. That is the whole
    // mechanism, and until now it was tested once, language-agnostically, in
    // `catalogue.rs` - so no test said it holds for Kotlin.
    //
    // No toolchain is involved. The scanner route reads source text, which is
    // why this can run for all ten on any machine; the declared routes each
    // need their language's compiler and are measured in their own
    // experiments.

    struct Shelf(std::path::PathBuf);

    impl Shelf {
        fn new(name: &str) -> Shelf {
            let p = std::env::temp_dir().join(format!("librarian-test-ten-{name}"));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Shelf(p)
        }
    }

    impl Drop for Shelf {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// What a dependent of this unit would cite.
    fn cited(language: Language, src: &str) -> crate::identity::Identity {
        surface(language, src).published()
    }

    #[test]
    fn a_unit_already_held_is_recognised_in_every_language() {
        use crate::catalogue::{Catalogue, Recall};
        for case in cases() {
            let shelf = Shelf::new(case.language.name().replace(['+', '#'], "p").as_str());
            let c = Catalogue::open(shelf.0.join("catalogue"));
            let before = cited(case.language, case.before);

            // Nothing is on the shelf, so the first question is a miss. A
            // catalogue that answered here would be answering about work it
            // has never seen.
            assert_eq!(c.recall(&before), Recall::Unknown, "{}", case.language.name());

            std::fs::write(shelf.0.join("out"), b"pretend artifact").unwrap();
            c.remember(&before, &shelf.0, &["out".to_string()], None).unwrap();

            // The same source, asked again.
            assert!(
                matches!(c.recall(&cited(case.language, case.before)), Recall::Recalled(_)),
                "{} was not recognised",
                case.language.name()
            );

            // A comment is not a change to what dependents see, so it is
            // STILL recognised. This is the row the whole project exists for.
            assert!(
                matches!(c.recall(&cited(case.language, case.commented)), Recall::Recalled(_)),
                "{}: a comment lost the shelf",
                case.language.name()
            );

            // A signature change is, so it is not. Principle 7, and the one
            // that must never fail.
            assert_eq!(
                c.recall(&cited(case.language, case.signature_changed)),
                Recall::Unknown,
                "{}: a signature change was served from the shelf",
                case.language.name()
            );
        }
    }

    #[test]
    fn the_range_is_ten_and_every_one_of_them_is_exercised() {
        // A language added to `ALL` without a fixture would be covered by
        // `every_language_in_the_range_has_a_route` - which only reads its
        // rules string - and by nothing that asks it a question. This is the
        // test that fails when that happens.
        let covered: BTreeSet<Language> = cases().iter().map(|c| c.language).collect();
        assert_eq!(covered.len(), ALL.len(), "a language has no fixture");
        for l in ALL {
            assert!(covered.contains(&l), "{} has no fixture", l.name());
        }
    }

    #[test]
    fn two_languages_never_answer_for_each_other() {
        // One catalogue holds every language. Two of them producing the same
        // identity for different source would let a Kotlin unit be served a
        // Java artifact, and the rules string is what stops it - this is that
        // guarantee asked as a question rather than asserted about strings.
        let mut seen: std::collections::BTreeMap<crate::identity::Identity, &str> =
            Default::default();
        for case in cases() {
            let id = cited(case.language, case.before);
            if let Some(other) = seen.insert(id, case.language.name()) {
                panic!("{} and {} publish the same identity", other, case.language.name());
            }
        }
    }

    #[test]
    fn every_language_keys_its_own_fixture() {
        for c in cases() {
            let s = surface(c.language, c.before);
            assert!(
                s.keyable(),
                "{} refused its own fixture: {:?}",
                c.language.name(),
                s.refusals
            );
            assert!(
                !s.rows.is_empty(),
                "{} found no declarations at all",
                c.language.name()
            );
        }
    }

    #[test]
    fn a_comment_does_not_move_the_published_surface() {
        // The whole reason the scheme exists. If this fails the language's
        // route is worth nothing, because a comment is the commonest edit
        // there is.
        for c in cases() {
            let before = surface(c.language, c.before);
            let after = surface(c.language, c.commented);
            assert!(after.keyable(), "{}: {:?}", c.language.name(), after.refusals);
            assert_eq!(
                before.published(),
                after.published(),
                "{}: a comment moved the published surface",
                c.language.name()
            );
        }
    }

    #[test]
    fn a_comment_does_move_the_units_own_identity() {
        // And it must, while the unit's own bytes are what stands in for its
        // own code. Crude, and the reason no file can be served stale.
        for c in cases() {
            let before = surface(c.language, c.before);
            let after = surface(c.language, c.commented);
            assert_ne!(
                before.own, after.own,
                "{}: the unit's own identity must cover its own bytes",
                c.language.name()
            );
        }
    }

    #[test]
    fn a_signature_change_reaches_dependents() {
        // Principle 7. A missed change here is the silent failure the whole
        // project is built to avoid.
        for c in cases() {
            let before = surface(c.language, c.before);
            let after = surface(c.language, c.signature_changed);
            assert_ne!(
                before.published(),
                after.published(),
                "{}: a signature change did not reach dependents",
                c.language.name()
            );
        }
    }

    #[test]
    fn a_body_change_reaches_dependents_too_and_that_is_the_cost() {
        // Not a defect: a scanner cannot tell which bodies are inlined into
        // dependents, and a declaration defined in a header carries its body
        // into every includer. 038's byte gate caught exactly this, four units
        // served stale, when the key covered a signature and not a body. So
        // every body is in, and this test records what that costs rather than
        // leaving it to be discovered as a surprise.
        for c in cases() {
            let before = surface(c.language, c.before);
            let after = surface(c.language, c.body_changed);
            assert_ne!(
                before.published(),
                after.published(),
                "{}: a body change should move the surface under this scheme",
                c.language.name()
            );
        }
    }

    #[test]
    fn visibility_is_read_per_language() {
        for c in cases() {
            let s = surface(c.language, c.before);
            let names = s.published_names();
            assert!(
                names.iter().any(|n| n == c.published),
                "{}: {:?} is published and was not found in {:?}",
                c.language.name(),
                c.published,
                names
            );
            assert!(
                !names.iter().any(|n| n == c.private),
                "{}: {:?} is not published and was reported as published",
                c.language.name(),
                c.private
            );
        }
    }

    #[test]
    fn a_private_declarations_body_does_not_reach_dependents() {
        // The saving, stated as a test. Editing what dependents cannot see must
        // leave the published surface where it was.
        let before = surface(
            Language::Rust,
            "pub fn add(a: i32) -> i32 {\n    a\n}\nfn hidden() -> i32 {\n    1\n}\n",
        );
        let after = surface(
            Language::Rust,
            "pub fn add(a: i32) -> i32 {\n    a\n}\nfn hidden() -> i32 {\n    2\n}\n",
        );
        assert_eq!(
            before.published(),
            after.published(),
            "a private function's body must not reach dependents"
        );
        assert_ne!(before.own, after.own, "but the file's own key must move");
    }

    // ---- refusing rather than guessing --------------------------------------

    #[test]
    fn an_unnameable_top_level_shape_still_reaches_dependents() {
        // The defect experiment 041 found twice, fixed in the one place it can
        // be fixed once. The scanner cannot name this line, so it goes into the
        // published remainder — never dropped. Dropping it would exclude it
        // from every dependent's key, which is the silent wrong answer.
        //
        // An earlier version refused the file instead. Folding is better and
        // not weaker: the line is still inside the published digest, so the
        // change still propagates, and the file can still be recognised when
        // nothing moved.
        let before = surface(Language::Rust, "pub fn ok() {}\nthis is not rust at all\n");
        let after = surface(Language::Rust, "pub fn ok() {}\nthis is not rust either\n");
        assert!(before.keyable(), "{:?}", before.refusals);
        assert_eq!(before.folded_lines, 1, "the line must be in the remainder");
        assert_ne!(
            before.published(),
            after.published(),
            "a change to a line the scanner cannot name must still reach dependents"
        );
    }

    #[test]
    fn a_conditional_directive_reaches_dependents() {
        // `#if` decides which declarations exist. A scanner that dropped it
        // would report the same surface for two files that declare different
        // things.
        let before = surface(
            Language::C,
            "#if defined(ONE)\nint go(void) { return 1; }\n#endif\n",
        );
        let after = surface(
            Language::C,
            "#if defined(TWO)\nint go(void) { return 1; }\n#endif\n",
        );
        assert!(before.keyable(), "{:?}", before.refusals);
        assert_ne!(before.published(), after.published());
    }

    #[test]
    fn a_macro_is_published_by_name() {
        // A `#define` in a header is as public as a function in it, and it has
        // its own row so that one macro moving moves one row.
        let s = surface(Language::C, "#define UV_VERSION_MINOR 48\nint go(void);\n");
        assert!(s.keyable(), "{:?}", s.refusals);
        assert!(
            s.published_names().iter().any(|n| n == "UV_VERSION_MINOR"),
            "{:?}",
            s.published_names()
        );
    }

    #[test]
    fn a_lifetime_is_not_a_character_literal() {
        // The bug that made a struct's fields look like top-level declarations:
        // `'a` read as an unterminated character literal blanks the rest of the
        // file, and everything after it is scanned at the wrong depth.
        let s = surface(
            Language::Rust,
            "pub struct Parser<'a> {\n    src: &'a str,\n    n: usize,\n}\npub fn go() {}\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        let names = s.published_names();
        assert!(names.iter().any(|n| n == "Parser"), "{names:?}");
        assert!(names.iter().any(|n| n == "go"), "{names:?}");
        assert!(
            !names.iter().any(|n| n == "src"),
            "a struct field is not a top-level declaration: {names:?}"
        );
    }

    #[test]
    fn a_real_character_literal_is_still_a_literal() {
        let s = surface(
            Language::Rust,
            "pub fn sep() -> char {\n    '\\n'\n}\npub fn q() -> char {\n    '}'\n}\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names().len(), 2, "{:?}", s.published_names());
    }

    #[test]
    fn c_declarations_need_no_keyword() {
        // In C a type name is just a name, so this declares something and no
        // keyword in it says so. A table of type keywords refused 298 of
        // libuv's 369 files on exactly this shape.
        let s = surface(
            Language::C,
            "uv_loop_t *loop;\nstatic uv_once_t once = UV_ONCE_INIT;\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        let names = s.published_names();
        assert!(names.iter().any(|n| n == "loop"), "{names:?}");
        assert!(
            !names.iter().any(|n| n == "once"),
            "a static is not published: {names:?}"
        );
    }

    #[test]
    fn a_typedef_names_itself_on_its_last_line() {
        let s = surface(
            Language::C,
            "typedef struct {\n  char *base;\n  size_t len;\n} uv_buf_t;\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert!(
            s.published_names().iter().any(|n| n == "uv_buf_t"),
            "{:?}",
            s.published_names()
        );
    }

    #[test]
    fn an_unknown_extension_is_refused_rather_than_guessed() {
        let dir = std::env::temp_dir().join("librarian-surface-ext");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("thing.zig");
        std::fs::write(&p, "pub fn main() void {}").unwrap();
        assert!(read(&p).is_err(), "a language we have not been shown is a refusal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_keyword_inside_a_string_is_not_a_declaration() {
        let s = surface(
            Language::Rust,
            "pub fn describe() -> &'static str {\n    \"pub fn not_real() {}\"\n}\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names(), vec!["describe".to_string()]);
    }

    #[test]
    fn a_keyword_inside_a_comment_is_not_a_declaration() {
        let s = surface(
            Language::Go,
            "// func Fake() {}\nfunc Real() int {\n\treturn 1\n}\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names(), vec!["Real".to_string()]);
    }

    #[test]
    fn a_python_docstring_is_not_scanned_as_code() {
        // A triple-quoted string met by the single-quote rule would close at
        // once and leave its text scanned as declarations.
        let s = surface(
            Language::Python,
            "def real(a):\n    \"\"\"def fake(): pass\"\"\"\n    return a\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names(), vec!["real".to_string()]);
    }

    #[test]
    fn imports_are_recorded_verbatim() {
        let s = surface(
            Language::Python,
            "import os\nfrom pathlib import Path\n\ndef go():\n    return os\n",
        );
        assert_eq!(s.imports, vec!["import os", "from pathlib import Path"]);
    }

#[test]
    fn a_directive_indented_after_the_hash_is_still_a_directive() {
        // C and C++ allow whitespace between `#` and the directive name, and
        // libuv uses it to show nesting inside `#if`. Matching only the
        // closed-up spelling made the line invisible rather than wrong: no
        // import, so no hole where the header is not in the tree.
        let s = surface(
            Language::C,
            "#if defined(__MVS__)\n# include \"Zos.h\"\n#endif\n# define FOO 1\nint go(void);\n",
        );
        assert_eq!(s.imports.len(), 1, "{:?}", s.imports);
        assert!(
            s.published_names().iter().any(|n| n == "FOO"),
            "{:?}",
            s.published_names()
        );
    }

    #[test]
    fn closing_up_a_directive_leaves_everything_else_alone() {
        assert_eq!(close_up_directive("#include \"x.h\""), "#include \"x.h\"");
        assert_eq!(close_up_directive("#  include \"x.h\""), "#include \"x.h\"");
        assert_eq!(close_up_directive("#\tdefine A 1"), "#define A 1");
        // Not a directive, and a line that merely contains a hash is not one
        // either.
        assert_eq!(close_up_directive("int x = 1; // # include"), "int x = 1; // # include");
    }

    #[test]
    fn c_includes_are_imports() {
        let s = surface(
            Language::C,
            "#include <stdio.h>\n#include \"local.h\"\nint go(void) {\n  return 0;\n}\n",
        );
        assert_eq!(s.imports.len(), 2, "{:?}", s.imports);
        assert!(s.keyable(), "{:?}", s.refusals);
    }

    #[test]
    fn an_export_that_also_declares_is_both() {
        // ArkTS writes `export` as a modifier on a declaration and as a
        // statement of its own. A scanner that stopped at the keyword would
        // find no declarations in a module that exports everything.
        let s = surface(
            Language::ArkTs,
            "export function one(): number {\n  return 1;\n}\nexport { one };\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names(), vec!["one".to_string()]);
    }

    #[test]
    fn mentions_seed_the_closure_and_are_not_in_the_digest() {
        // Reformatting a body must not move a digest, so identifiers travel
        // beside the row rather than inside it. 038's second mechanism: a
        // closure seeded from a rendering that holds only a hex digest cites
        // nothing.
        let s = surface(
            Language::Rust,
            "pub fn caller() {\n    helper();\n}\nfn helper() {}\n",
        );
        let row = s.rows.iter().find(|r| r.name == "caller").unwrap();
        assert!(
            row.mentions.iter().any(|m| m == "helper"),
            "a body's identifiers must travel with the row: {:?}",
            row.mentions
        );
    }

    #[test]
    fn whitespace_only_changes_do_not_move_a_digest() {
        let before = surface(Language::Rust, "pub fn add(a: i32) -> i32 {\n    a\n}\n");
        let after = surface(
            Language::Rust,
            "pub fn add(a: i32) -> i32 {\n\n        a\n\n}\n",
        );
        assert_eq!(
            before.published(),
            after.published(),
            "reindenting must not move a key"
        );
    }

    #[test]
    fn the_published_digest_names_its_own_rules() {
        // Two languages, the same declaration text, must not produce the same
        // published digest: the rules string is in it.
        let rust = surface(Language::Rust, "pub fn add() {}\n");
        let swift = surface(Language::Swift, "public func add() {}\n");
        assert_ne!(rust.published(), swift.published());
    }

    #[test]
    fn an_empty_file_publishes_nothing_and_still_keys() {
        for l in ALL {
            let s = of_source(l, "");
            assert!(s.keyable(), "{} refused an empty file", l.name());
            assert!(s.rows.is_empty());
        }
    }

    // ---------------------------------------------------------------- heads
    // that span lines. Four shapes, measured against four real trees: 44 of
    // the 47 files those trees refused were one of these, and every one of
    // them was the same bookkeeping failure - a construct read from its first
    // line only, leaving the lines that continue it claimed by nobody.

    #[test]
    fn an_attribute_written_over_several_lines_is_one_annotation() {
        // Every Android `[Activity(…)]` in two of the trees, one argument per
        // line. The attribute is folded whole and the class below it still
        // gets its own row - which is what a dependent cites.
        let s = surface(
            Language::CSharp,
            "[Activity(Label = \"Circle AI\",\n          Icon = \"@mipmap/ic\",\n          MainLauncher = true)]\npublic class HomeActivity\n{\n    public int N = 1;\n}\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names(), vec!["HomeActivity".to_string()]);
        // The attribute's text is inside the published digest, so editing it
        // still reaches every dependent.
        let moved = surface(
            Language::CSharp,
            "[Activity(Label = \"Circle AI\",\n          Icon = \"@mipmap/other\",\n          MainLauncher = true)]\npublic class HomeActivity\n{\n    public int N = 1;\n}\n",
        );
        assert!(moved.keyable());
        assert_ne!(s.published(), moved.published(), "an attribute edit reached nobody");
    }

    #[test]
    fn a_python_head_that_spans_lines_keeps_the_body_under_it() {
        // `for … zip(` and `def f(` with one argument per line both put their
        // own close back at column zero, and an indentation walk that starts
        // one line in ends the statement there. The body below it was refused.
        let s = surface(
            Language::Python,
            "WIDTHS = {}\nfor _c, _w in zip(\n    \"AB\",\n    (667, 722),\n):\n    WIDTHS[_c] = _w\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);

        let f = surface(
            Language::Python,
            "def make(\n    clock,\n    options=None,\n):\n    store = Store()\n    return store\n",
        );
        assert!(f.keyable(), "{:?}", f.refusals);
        assert_eq!(f.published_names(), vec!["make".to_string()]);
        // The body is inside the row, not lost: changing it moves the surface.
        let g = surface(
            Language::Python,
            "def make(\n    clock,\n    options=None,\n):\n    store = Other()\n    return store\n",
        );
        assert_ne!(f.published(), g.published(), "a body edit reached nobody");
    }

    #[test]
    fn a_declaration_whose_type_spans_lines_keeps_its_initialiser() {
        // Angle brackets are not brackets to this scanner, so a generic type
        // written over several lines sits at depth zero the whole way down and
        // the object literal after `>> = {` was claimed by nobody.
        let s = surface(
            Language::ArkTs,
            "export const DEFAULTS: Readonly<Required<\n  Pick<\n    Options,\n    | \"systemPrompt\"\n    | \"topK\"\n  >\n>> = {\n  systemPrompt: \"hello\",\n  topK: 5,\n};\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names(), vec!["DEFAULTS".to_string()]);
        let moved = surface(
            Language::ArkTs,
            "export const DEFAULTS: Readonly<Required<\n  Pick<\n    Options,\n    | \"systemPrompt\"\n    | \"topK\"\n  >\n>> = {\n  systemPrompt: \"hello\",\n  topK: 7,\n};\n",
        );
        assert_ne!(s.published(), moved.published(), "an initialiser edit reached nobody");
    }

    #[test]
    fn a_head_is_only_joined_to_a_line_that_cannot_begin_a_declaration() {
        // THE DIRECTION THAT WOULD BE WRONG. Joining two lines that belong
        // apart puts the second declaration inside the first one's extent, and
        // a private declaration swallowing a published one would drop a name
        // from the published surface. So two complete declarations in a row
        // stay two rows.
        let s = surface(
            Language::CSharp,
            "public class A\n{\n}\npublic class B\n{\n}\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names(), vec!["A".to_string(), "B".to_string()]);
        assert!(!continues_head("public class A", "public class B"));
        assert!(continues_head("export const X: Readonly<Required<", "  Pick<"));
        assert!(continues_head("  >", ">> = {"));
    }

    #[test]
    fn a_raw_string_holding_braces_does_not_end_the_method_it_is_in() {
        // C# 11 `\"\"\"` met by the single-quote rule closes on its own second
        // character, and the JSON inside gets its braces counted.
        let s = surface(
            Language::CSharp,
            "public class T\n{\n    public void M()\n    {\n        const string json = \"\"\"\n            [ { \"name\": \"Good\" } ]\n            \"\"\";\n    }\n}\n",
        );
        assert!(s.keyable(), "{:?}", s.refusals);
        assert_eq!(s.published_names(), vec!["T".to_string()]);
    }

    // ------------------------------------------------- and the one that is
    // not a gap in the scanner but a hole in its soundness.

    #[test]
    fn two_sources_that_differ_must_never_publish_one_digest() {
        // THE FAILURE PRINCIPLE 7 DOES NOT TOLERATE, found in two of
        // CircleAI's headers. `from_utf8_lossy` turns every invalid byte into
        // the same replacement character, so these two Shift-JIS characters -
        // differing in one byte - became the same text.
        let dir = std::env::temp_dir().join("librarian-surface-encoding");
        let _ = std::fs::create_dir_all(&dir);
        let one = dir.join("one.h");
        let two = dir.join("two.h");
        std::fs::write(&one, b"#define A \"\x83\x8d\"\n").unwrap();
        std::fs::write(&two, b"#define A \"\x83\x8e\"\n").unwrap();

        let a = read(&one).unwrap();
        let b = read(&two).unwrap();

        // Refused, with the encoding named rather than some downstream symptom
        // of it - the quote phase inverting on a `\\` that is really the second
        // byte of a character.
        for (s, path) in [(&a, &one), (&b, &two)] {
            assert!(!s.keyable(), "{} keyed a file that is not UTF-8", path.display());
            assert_eq!(s.refusals.len(), 1);
            assert!(s.refusals[0].why.contains("not valid UTF-8"), "{}", s.refusals[0].why);
            assert!(s.refusals[0].text.contains("first invalid byte"));
            assert!(s.rows.is_empty(), "a file this scanner cannot read published a row");
        }

        // The file's own key still moves, so the file itself rebuilds. It is
        // the published surface that is withheld.
        assert_ne!(a.own, b.own, "the own-bytes key is taken over the real bytes");

        let _ = std::fs::remove_file(&one);
        let _ = std::fs::remove_file(&two);
    }

    #[test]
    fn a_file_that_is_utf8_still_reads_from_disk() {
        // The control for the gate above: the ordinary path must be untouched.
        let dir = std::env::temp_dir().join("librarian-surface-encoding");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("ok.h");
        std::fs::write(&path, "#define A 1\nint add(int a);\n").unwrap();
        let s = read(&path).unwrap();
        assert!(s.keyable(), "{:?}", s.refusals);
        assert!(s.published_names().contains(&"A".to_string()));
        let _ = std::fs::remove_file(&path);
    }
}
