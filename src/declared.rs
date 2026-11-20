//! The route for languages whose toolchain already publishes an interface.
//!
//! For C there is no such artifact, so [`crate::interface`] had to reconstruct
//! one from clang's AST — the piece CONCEPT.md says does not exist anywhere.
//! For most of the range there is [`crate::surface`], a scanner over text that
//! refuses what it cannot name.
//!
//! But some toolchains will simply tell you. Swift writes a
//! `.swiftinterface`; ArkTS writes a `.d.ets`. Both are the public surface,
//! in text, with the bodies stripped — and asking the compiler is always better
//! than guessing from the source, because the compiler is the thing whose
//! opinion decides.
//!
//! ## One route, not one per language
//!
//! 024's rule. [005](../experiments/005-swift-determinism/RESULT.md),
//! [008](../experiments/008-c-determinism/RESULT.md),
//! [015](../experiments/015-cpp/RESULT.md) and
//! [023](../experiments/023-linux-determinism/RESULT.md) each wrote their own
//! determinism harness and two of them ended up measuring slightly different
//! things. The mechanism here is identical for every such language:
//!
//! 1. fingerprint the sources, and if the answer is already recorded, **do not
//!    run the compiler at all**;
//! 2. run it, and refuse on a non-zero exit or a missing artifact;
//! 3. lift the provenance out of the artifact — [`crate::normalise`];
//! 4. hash what is left; that is what dependents cite.
//!
//! What varies is a [`Route`]: the flags, where the artifact lands, and what
//! the language calls its unit.
//!
//! ## What the two routes measure differently, and why
//!
//! Swift does not emit what a module does not expose. TypeScript emits
//! `private entries;` — the name, with the type elided — because in TypeScript
//! a private member affects whether two classes are assignable, so it really is
//! observable to a dependent. The over-report is the language's rule rather
//! than a defect, and it is the same shape as C# keeping internal types in a
//! reference assembly because `InternalsVisibleTo` cannot be ruled out, and as
//! C++ publishing a class whole ([015](../experiments/015-cpp/RESULT.md)).
//!
//! Both fail in the safe direction. Neither under-reports.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::identity::{hash_bytes, Identity, Work};
use crate::json::Value;
use crate::normalise;

/// Where a language's interface artifact lands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Artifact {
    /// One file for the whole module, named after it: Swift's
    /// `<module>.swiftinterface`.
    PerModule(&'static str),
    /// One file per source, collected by extension: ArkTS's `.d.ets`.
    /// The surface is the set, which is why this hashes a sorted list of
    /// (path, content) rather than a single file.
    PerSource(&'static str),
    /// Every file under the artifact root, whatever it is called.
    ///
    /// Kotlin's ABI output is a directory of class files AND a
    /// `META-INF/main.kotlin_module`. The module file is part of what the
    /// compiler publishes — it says which file each top-level declaration
    /// came from — so collecting only `*.class` would drop a real piece of
    /// the surface.
    Tree,
}

/// An output directory passed INSIDE a single argument rather than as the
/// next word.
///
/// Kotlin's ABI generator is a compiler plugin, and a plugin is configured
/// with `-P plugin:<id>:<option>=<value>` — one argument holding a colon, an
/// equals sign and a path. Two words, not three, and the path cannot be
/// separated from the option name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EmbeddedOut {
    pub flag: &'static str,
    pub prefix: &'static str,
    /// The subdirectory of the output root it names.
    pub subdir: &'static str,
}

/// A second stage, for a toolchain whose compiler emits no text interface of
/// its own but ships a tool that will print one.
///
/// Java is the instance. `javac` writes class files, which hold the bodies, so
/// hashing them would move the surface on every body change.
/// `javap -public -constants` prints the public signatures and the values
/// `javac` folds into dependents, and nothing else — the same artifact Swift
/// and TypeScript write directly, one tool later. Dropping `-constants` makes
/// it cheaper and unsound; see [`JAVA`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refine {
    /// Run the refiner over the class files the compiler produced and capture
    /// its standard output as the artifact.
    ClassesToStdout {
        flags: &'static [&'static str],
        /// How the refiner is told where the classes are.
        classpath_flag: &'static str,
        /// The extension the captured output is given.
        ext: &'static str,
    },
    /// The first tool PRINTS A PATH to an archive, and the interface is one
    /// member inside it. Go is the instance: `go list -export` names the
    /// archive its build cache already holds, and `go tool pack x` takes the
    /// member out.
    ///
    /// The distinction from [`Refine::ClassesToStdout`] is where the artifact
    /// comes from. Java's refiner READS the compiler's output directory and
    /// prints a new thing; Go's first stage produces no output of its own and
    /// hands over a filename, so the archive is copied in before the refiner
    /// runs — a cache entry is not ours to work inside.
    ArchiveMemberFromPath {
        flags: &'static [&'static str],
        /// The member to take out, named exactly as the archive holds it.
        member: &'static str,
        /// The extension the extracted member is given, which is also what
        /// [`crate::normalise`] dispatches on.
        ext: &'static str,
    },
}

/// A compiler whose settings do not all have command-line flags, so they have
/// to arrive in a config file.
///
/// There is exactly one in the range and it is not a quirk of ours.
/// OpenHarmony's patched TypeScript learns that ArkUI's declarative grammar
/// exists from `compilerOptions.ets` - a table of every component name, every
/// decorator and which of them take parameters - and tsc has no flag for it.
/// Without it `Column() {` inside `build()` is a syntax error, which is most
/// of a real application:
/// [058](../experiments/058-two-histories-and-a-wall/RESULT.md) measured the
/// route surfacing ONE of 24 sampled files of OpenHarmony's own Settings, and
/// the same compiler driven by a config taking parse errors from 6 to 0 and
/// emitted artifacts from 1 to 17.
///
/// The split of ownership is the point. The CALLER declares the toolchain's
/// own config, the way it declares the compiler, after `--base-config`. The
/// ROUTE owns only what it needs to emit an interface - `ours` below - and
/// writes a derived config beside the artifacts. Neither guesses at the
/// other's settings.
///
/// **The caller's config is a fact in the key**, hashed into the surface
/// stream and into the fingerprint, because two different configurations
/// produce two different declaration files and must not share an answer.
pub struct ConfigFile {
    /// The flag the compiler reads a config with. tsc: `-p`.
    pub flag: &'static str,
    /// What the derived config is called inside the output directory.
    pub name: &'static str,
    /// The object the compiler's own settings live in. tsc: `compilerOptions`.
    pub options: &'static str,
    /// The array the input files live in. tsc: `files`.
    pub inputs: &'static str,
    /// The setting that names the output directory. tsc: `outDir`.
    pub out: &'static str,
    /// The settings the ROUTE owns, as (key, JSON text) pairs. Everything
    /// else comes from the caller's config, which is the toolchain's.
    pub ours: &'static [(&'static str, &'static str)],
    /// Top-level keys to drop, because they would add inputs the route did
    /// not ask for. tsc's `include` and `exclude` sweep directories.
    pub drop: &'static [&'static str],
}

/// What the caller declares the toolchain's own config with.
pub const BASE_CONFIG: &str = "--base-config";

/// A language whose toolchain publishes its own interface.
pub struct Route {
    pub name: &'static str,
    /// The rules that produced a digest, in the digest. Experiment 015 caught
    /// the absence of this: a key is only a function of the input for a given
    /// version of the derivation.
    pub rules: &'static str,
    /// This route's own fingerprint index. Two indexes sharing a fingerprint
    /// space answer each other's questions, which is a wrong answer rather
    /// than a slow one.
    pub fingerprints: &'static str,
    /// What the language calls one unit of compilation.
    pub unit: &'static str,
    /// The flags that make an interface exist at all. Supplied by the route
    /// rather than by the caller, because they are what the route IS — and
    /// recorded in the key, so they are a declared fact and not ambient state.
    pub emit_flags: &'static [&'static str],
    /// Whether the module's name is passed to the compiler, and how.
    pub module_flag: Option<&'static str>,
    /// Whether the output directory is passed, and how. The second element
    /// is a subdirectory of the output root, for a route that writes two
    /// kinds of output and keys only one of them: Kotlin's compiler writes
    /// full class files with `-d` while its plugin writes the ABI elsewhere,
    /// and only the ABI is the surface.
    pub out_flag: Option<(&'static str, &'static str)>,
    /// An output directory that has to travel inside one argument.
    pub embedded_out: Option<EmbeddedOut>,
    /// Where under the output root this route's artifacts are. `""` is the
    /// root itself.
    pub artifact_root: &'static str,
    /// A flag naming the compiler's own primary output and the extension it
    /// takes. Swift's `-o Demo.swiftmodule`, beside which the interface lands.
    pub primary_out: Option<(&'static str, &'static str)>,
    /// Whether this route's tool accepts `@<file>` in place of a source list.
    ///
    /// Set only where it has been tried. `swiftc`, `javac` and the Kotlin
    /// compiler all take a response file; `go doc` takes a package and a
    /// Python script takes whatever it was written to take, so neither of
    /// those needs one.
    pub argfile: bool,
    /// When the tool PRINTS the interface instead of writing a file, the
    /// extension the captured output is given.
    ///
    /// `go doc` and a walk of Python's `ast` both print. An empty print is a
    /// refusal: an empty interface is not an interface.
    pub stdout_artifact: Option<&'static str>,
    /// A second tool that turns the compiler's output into the text interface.
    /// When this is set, a second toolchain must be declared after a second
    /// `--`, because the refiner is a fact in the key like the compiler is.
    pub refine: Option<Refine>,
    /// Settings that have to arrive in a file rather than as flags. When this
    /// is set, `emit_flags`, `module_flag`, `out_flag` and the source list all
    /// go into the config instead of onto the command line.
    pub config: Option<ConfigFile>,
    pub artifact: Artifact,
}

/// Swift. `-language-mode` is not optional: `-emit-module-interface` refuses
/// without an explicit one, which experiment 003 found the hard way.
pub const SWIFT: Route = Route {
    name: "swift",
    rules: "swift-module-interface-v1-provenance-lifted",
    fingerprints: "unit-fingerprints-swift",
    unit: "module",
    emit_flags: &[
        "-emit-module",
        "-emit-module-interface",
        "-enable-library-evolution",
        "-language-mode",
        "5",
    ],
    module_flag: Some("-module-name"),
    out_flag: None,
    embedded_out: None,
    artifact_root: "",
    primary_out: Some(("-o", "swiftmodule")),
    argfile: true,
    stdout_artifact: None,
    refine: None,
    config: None,
    artifact: Artifact::PerModule("swiftinterface"),
};

/// Java, through `javac` and then `javap -public -constants`.
///
/// The only language in the range whose unit — a class — is a file, so the
/// scanner's unit and this route's unit agree. `-g:none` is the flag
/// [043](../experiments/043-determinism-six-languages/RESULT.md) already
/// established for its determinism gate, and it does a second job here: it
/// drops the SourceFile attribute, so `javap` does not print
/// `Compiled from "Catalogue.java"` and there is no provenance to lift.
///
/// **`-constants` is not a refinement, it is a soundness fix.** Without it
/// this route could miss a change, which is the one failure this project
/// cannot have. `javac` folds a `public static final int` into every
/// dependent that reads it — a dependent of `LIMIT = 1` compiles to
/// `iconst_1`, not to a field read — and `javap -public` alone prints
/// `public static final int LIMIT;` with no value, identically before and
/// after the constant changes. Measured in
/// [051](../experiments/051-the-inlining-class/RESULT.md): the surface held
/// at `7c815bded98d` across `LIMIT = 1` → `2` while the dependent kept
/// `iconst_1`. `-constants` prints `public static final int LIMIT = 1;` and
/// the surface moves.
///
/// It is the same defect that kept `javap` away from Kotlin — an `inline`
/// function's body is part of its contract — arriving by a second door. The
/// rules string names the flag because a surface computed without it is not
/// comparable with one computed with it.
pub const JAVA: Route = Route {
    name: "java",
    rules: "java-visible-signatures-v3-via-javap-package-constants",
    fingerprints: "unit-fingerprints-java",
    unit: "class",
    emit_flags: &["-g:none"],
    module_flag: None,
    out_flag: Some(("-d", "")),
    embedded_out: None,
    artifact_root: "",
    primary_out: None,
    argfile: true,
    stdout_artifact: None,
    // `-package`, NOT `-public`, and that is a soundness fix rather than a
    // widening.
    //
    // `javap -public` prints public members only, so two kinds of change left
    // the surface identical while the DEPENDENT's bytes moved — measured at
    // the dependent, which is 051 and 052's standard:
    //
    //   * a PROTECTED signature. `protected int f(int)` became
    //     `protected long f(int)`; `javap -public` was byte-identical and a
    //     subclass in another package recompiled to different bytes. A
    //     protected member is API: that is what subclassing means.
    //   * a PACKAGE-PRIVATE signature. `int h(int)` became `long h(int)`;
    //     `-public` AND `-protected` both held, and a second file in the same
    //     package recompiled to different bytes. Java's unit here is the
    //     FILE, so a sibling in the same package is a dependent like any
    //     other.
    //
    // `-package` prints package, protected and public, which is exactly the
    // set another file can see. `-private` would move too and would
    // over-report: a private member is invisible outside its own top-level
    // class, which is this unit.
    //
    // This is the fourth route in the range caught missing a change —
    // `go doc -all` (052), the Rust scanner (053), Kotlin's visibility
    // reading (056) — and all four were found the same way: compile a
    // dependent and look at its bytes.
    refine: Some(Refine::ClassesToStdout {
        flags: &["-package", "-constants"],
        classpath_flag: "-classpath",
        ext: "japi",
    }),
    config: None,
    artifact: Artifact::PerModule("japi"),
};

/// ArkTS, through the OpenHarmony SDK's own compiler.
///
/// This route used to run stock TypeScript as a stand-in, and said so in every
/// line it printed. It no longer has to: the SDK is on the disk — 5.1.0.107,
/// API 18 — and `ets-loader` ships a patched TypeScript 4.9.5 that reads
/// `.ets`, parses `struct` and the state decorators, and emits `.d.ets`.
/// Stock `tsc` does none of the three: it refuses the extension outright with
/// TS6054.
///
/// The artifact extension is what makes that a fact in the key rather than a
/// claim in a comment. A route asking for `d.ets` cannot be satisfied by a
/// compiler that writes `d.ts`, so a stand-in refuses here instead of
/// answering under ArkTS's name.
pub const ARKTS: Route = Route {
    name: "arkts",
    rules: "arkts-declaration-file-v4-sdk-tsconfig",
    fingerprints: "unit-fingerprints-arkts",
    unit: "module",
    // THE OPTIONS ARE THE SDK'S OWN, and v2's were not.
    //
    // v2 emitted with `--target ES2022 --module ESNext --strict`, which were
    // chosen when 045's fixture was one self-contained file and no option
    // changed the answer. On a real ArkTS application they are not what the
    // toolchain uses and they are not survivable: the OpenHarmony SDK's own
    // `ets-loader/tsconfig.json` sets `target: es2021`, `module: commonjs`,
    // `moduleResolution: node`, `lib: [es2021]`, `skipLibCheck: true`,
    // `noImplicitAny: false`, `experimentalDecorators`, `esModuleInterop`
    // and `alwaysStrict`, and it does NOT set `strict`. Compiling one file of
    // a current HarmonyOS application under v2's flags produced **134
    // errors**; under the SDK's own, **none**.
    //
    // That matters beyond a refusal count. A declaration file is what a
    // DEPENDENT compiles against, and `strictNullChecks` changes inferred
    // types - so under v2 the route emitted a surface the real build never
    // produces. It is the same defect [052](../experiments/052-go-export-data/RESULT.md)
    // found in `go doc -all`: an artifact about the code rather than the
    // artifact the build hands on.
    //
    // Every published ArkTS digest moves, which is why the rules string says
    // v3 rather than keeping v2's name over different bytes.
    emit_flags: &[
        "--declaration",
        "--emitDeclarationOnly",
        "--target",
        "ES2021",
        "--module",
        "CommonJS",
        "--moduleResolution",
        "node",
        "--lib",
        "es2021",
        "--skipLibCheck",
        "--noImplicitAny",
        "false",
        "--experimentalDecorators",
        "--esModuleInterop",
        "--alwaysStrict",
    ],
    module_flag: None,
    // Both of these move into the config. `emit_flags` above are kept, and
    // deliberately: they are what v3 established the SDK's own options to be,
    // they are what the surface stream records, and a caller whose config
    // omits one of them still gets a declaration emit. The config wins where
    // they overlap, because the config is the toolchain's.
    out_flag: None,
    embedded_out: None,
    artifact_root: "",
    primary_out: None,
    argfile: false,
    stdout_artifact: None,
    refine: None,
    config: Some(ConfigFile {
        flag: "-p",
        name: "tsconfig.json",
        options: "compilerOptions",
        inputs: "files",
        out: "outDir",
        // Only what it takes to make a declaration file exist, and the two
        // settings that would stop one existing: `allowJs` cannot be combined
        // with a declaration emit, and a source map is not a surface.
        ours: &[
            ("declaration", "true"),
            ("emitDeclarationOnly", "true"),
            ("allowJs", "false"),
            ("sourceMap", "false"),
        ],
        // `include` and `exclude` sweep directories, so a caller's config
        // written for a whole application would hand tsc the whole
        // application instead of this unit.
        drop: &["include", "exclude"],
    }),
    artifact: Artifact::PerSource("d.ets"),
};

/// Go, through its own export data.
///
/// The unit is a package, so the "source" handed over is a package directory
/// rather than a list of files — the only route in here whose argument is not
/// a file. `go list -export` builds what it must and prints the path of the
/// archive its cache holds; `go tool pack x` takes `__.PKGDEF` out of it; and
/// [`crate::normalise`] lifts the two header lines before anything is hashed.
///
/// **This route replaced `go doc -all`, which could miss a change.** The
/// comment that used to sit here said Go's export data carries inlinable
/// bodies "but a body change cannot decide whether a dependent COMPILES, and
/// that is the decision being keyed". That argument is wrong, and
/// [051](../experiments/051-the-inlining-class/RESULT.md) measured it wrong
/// twice over:
///
///   * `go doc -all`. An exported function's body went from `x + y` to
///     `x - y`, signature and doc comment untouched. The compiler reported
///     `inlining call to a.Add`, the dependent's binary changed, the program
///     answered 7 and then -1, and the surface held at `2f914bb32a5c`.
///   * the TEXT SCANNER, which was the obvious fallback and is worse. It
///     decides by visibility, and inlining is transitive: a PRIVATE helper
///     reached through an exported inlinable function is inlined into the
///     dependent too — `inlining call to a.helper` — and the dependent's
///     answer went from 7 to 34 while the scanner held at `de5cf8b9ae69`.
///
/// So a published surface cannot be computed from visibility in this
/// language, and the export data is not merely the better artifact, it is the
/// only sound one. It costs one over-report the scanner does not have: a
/// private body that happens NOT to be inlined anywhere still moves it. That
/// is the safe direction, and the measurement above is what the unsafe
/// direction looks like.
///
/// It is the same correction `jvm-abi-gen` made for Kotlin — ask the
/// compiler what crosses the boundary rather than a document about what a
/// reader should know.
pub const GO: Route = Route {
    name: "go",
    rules: "go-export-data-v2-pkgdef-provenance-lifted",
    fingerprints: "unit-fingerprints-go",
    unit: "package",
    // -trimpath is not an optimisation here. Without it the export data
    // carries the absolute source path, which makes every copy of a package
    // a different surface — 044's defect, in a third artifact.
    emit_flags: &["list", "-export", "-trimpath", "-f", "{{.Export}}"],
    module_flag: None,
    out_flag: None,
    embedded_out: None,
    artifact_root: "",
    primary_out: None,
    argfile: false,
    stdout_artifact: None,
    refine: Some(Refine::ArchiveMemberFromPath {
        flags: &["x"],
        member: "__.PKGDEF",
        ext: "pkgdef",
    }),
    config: None,
    artifact: Artifact::PerModule("pkgdef"),
};

/// Python, through its own parser.
///
/// **A weaker claim than the others, and the difference matters.** Swift, Java
/// and ArkTS each ask a COMPILER what it publishes. Python has no compiler to
/// ask, so this asks the `ast` module — Python's own parser, the same one the
/// interpreter uses — and prints the public names and signatures itself. The
/// parse is Python's; the printing is ours, in
/// [`tools/py-surface.py`](../tools/py-surface.py), which is declared after
/// `--` like any other toolchain and is therefore a fact in the key.
///
/// Python's floor stays the language's: anything can be replaced at runtime,
/// so no static surface is the last word. What this buys is the same thing the
/// others buy — bodies out, signatures in — on the strongest footing Python
/// offers.
pub const PYTHON: Route = Route {
    name: "python",
    rules: "python-public-declarations-v1-via-ast",
    fingerprints: "unit-fingerprints-python",
    unit: "module",
    emit_flags: &[],
    module_flag: None,
    out_flag: None,
    embedded_out: None,
    artifact_root: "",
    primary_out: None,
    argfile: false,
    stdout_artifact: Some("pyapi"),
    refine: None,
    config: None,
    artifact: Artifact::PerModule("pyapi"),
};

/// Kotlin, through its own ABI generator.
///
/// **The route `javap` could not give it.** Kotlin compiles to JVM class
/// files, so the obvious move was Java's route unchanged — and it is unsound.
/// Kotlin's surface is not only its Java-visible signatures: an `inline`
/// function's BODY is part of its contract, because every caller inlines it.
/// `javap -public` prints no bodies, so rewriting an inline function would
/// leave the surface unmoved and the dependents unrebuilt. That is a missed
/// change, the one failure this project cannot have, and it is why this route
/// is not Java's.
///
/// `jvm-abi-gen.jar` ships in the Kotlin distribution and is the plugin
/// Gradle itself uses for ABI-based incremental compilation. It strips
/// non-inline bodies and KEEPS inline ones, which is exactly the distinction
/// that matters. Measured on four questions before it was written:
///
/// | | |
/// | --- | --- |
/// | the same bytes twice | **same** |
/// | a private body rewritten | **same** |
/// | a public signature changed | **CHANGED** |
/// | an `inline` body rewritten | **CHANGED** |
///
/// The plugin jar is part of the toolchain, so it is declared after `--` with
/// the compiler and lands in the key, like `node tsc.js` and `javap` do:
///
/// ```text
/// -- java -cp .../kotlin-compiler.jar \
///      org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
///      -kotlin-home .../kotlinc -Xplugin=.../jvm-abi-gen.jar
/// ```
///
/// The compiler's own entry point rather than `kotlinc.bat`: the batch
/// wrapper re-splits any argument holding whitespace, `=`, `;` or `,`, and
/// the plugin option holds two of those. It arrives as
/// `'C:\Program' is not recognized`, which looks like a path problem and is
/// a quoting one.
pub const KOTLIN: Route = Route {
    name: "kotlin",
    rules: "kotlin-abi-v1-via-jvm-abi-gen",
    fingerprints: "unit-fingerprints-kotlin",
    unit: "file set",
    // Nothing. 043 established that kotlinc reproduces with nothing turned
    // off, and the ABI output reproduces too — so a flag here would be a
    // flag this route does not need.
    emit_flags: &[],
    module_flag: Some("-module-name"),
    out_flag: Some(("-d", "classes")),
    embedded_out: Some(EmbeddedOut {
        flag: "-P",
        prefix: "plugin:org.jetbrains.kotlin.jvm.abi:outputDir=",
        subdir: "abi",
    }),
    artifact_root: "abi",
    primary_out: None,
    argfile: true,
    stdout_artifact: None,
    refine: None,
    config: None,
    artifact: Artifact::Tree,
};

pub const ALL: [&Route; 6] = [&SWIFT, &ARKTS, &JAVA, &GO, &PYTHON, &KOTLIN];

pub fn by_name(name: &str) -> Option<&'static Route> {
    ALL.iter()
        .copied()
        .find(|r| r.name == name.to_ascii_lowercase())
}

/// What one unit publishes.
#[derive(Debug)]
pub struct Published {
    pub route: &'static str,
    pub module: String,
    pub sources: Vec<PathBuf>,
    /// The artifact files the compiler produced, in sorted order. Kept so a
    /// surprising propagation can be read rather than disassembled — the whole
    /// argument for a text artifact.
    pub artifacts: Vec<PathBuf>,
    /// The digest of those artifacts with provenance lifted out. What a
    /// dependent cites.
    pub surface: Identity,
    /// Facts taken out of the bytes and declared instead.
    pub provenance: Vec<(String, String)>,
    pub declarations: usize,
    /// Whether `declarations` means anything. False for an artifact that is
    /// not text - Kotlin's class tree, Go's export data - where a count of
    /// zero would read as "declares nothing" rather than "cannot be read".
    pub countable: bool,
    pub emit_us: u128,
}

/// The toolchain's own config, pulled out of the flags the caller declared.
///
/// `None` when the route has no config file, which is nine of the ten. An
/// error when the route needs one and the caller did not declare it, because a
/// route quietly falling back to flags is how ArkTS came to refuse 23 of 24
/// real files and look like a fixture problem.
///
/// Returns the path and the digest of its bytes. The digest is what goes into
/// the key: the same sources compiled under a different configuration are
/// different work.
pub fn base_config(
    route: &'static Route,
    toolchain: &[String],
) -> io::Result<Option<(PathBuf, Identity)>> {
    if route.config.is_none() {
        // Declared but unusable is a mistake worth naming rather than ignoring.
        if toolchain.iter().any(|a| a == BASE_CONFIG) {
            return Err(io::Error::other(format!(
                "{BASE_CONFIG} was declared, but the {} route takes its \
                 settings as flags and would ignore it",
                route.name
            )));
        }
        return Ok(None);
    }
    let at = toolchain.iter().position(|a| a == BASE_CONFIG).ok_or_else(|| {
        io::Error::other(format!(
            "the {} route reads its settings from a config file, so the \
             toolchain's own config has to be declared: `-- node tsc.js \
             {BASE_CONFIG} <path>`. Its contents are a fact in the key like \
             the compiler is",
            route.name
        ))
    })?;
    let path = toolchain
        .get(at + 1)
        .ok_or_else(|| io::Error::other(format!("{BASE_CONFIG} needs a path after it")))?;
    let bytes =
        std::fs::read(path).map_err(|e| io::Error::other(format!("{BASE_CONFIG} {path}: {e}")))?;
    Ok(Some((PathBuf::from(path), hash_bytes(&bytes))))
}

/// Everything after `--` except the config's own flag and path, which the
/// route reads rather than passes on.
fn passed_through<'a>(extra: &'a [String], has_config: bool) -> Vec<&'a String> {
    if !has_config {
        return extra.iter().collect();
    }
    let mut keep = Vec::new();
    let mut skip = false;
    for a in extra {
        if skip {
            skip = false;
            continue;
        }
        if a == BASE_CONFIG {
            skip = true;
            continue;
        }
        keep.push(a);
    }
    keep
}

/// Set a key in an ordered object, replacing it in place if it is there.
///
/// In place rather than appended, because the order is what gets hashed and an
/// override that moved a key would change the config's digest for no reason.
fn set(fields: &mut Vec<(String, Value)>, key: &str, value: Value) {
    if let Some(slot) = fields.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value;
    } else {
        fields.push((key.to_string(), value));
    }
}

/// Write the config the compiler is actually given: the caller's, plus what
/// the route needs, plus this unit's sources.
///
/// The caller's config is the toolchain's and is not second-guessed. The route
/// overrides only the handful of settings in [`ConfigFile::ours`] and the
/// output directory, and drops the keys that would sweep in files nobody asked
/// for.
fn derive_config(
    cfg: &ConfigFile,
    base: &Path,
    sources: &[PathBuf],
    out: &Path,
) -> io::Result<PathBuf> {
    let text = std::fs::read_to_string(base)?;
    let parsed = crate::json::parse(&text)
        .map_err(|e| io::Error::other(format!("{} is not JSON: {e}", base.display())))?;
    let Value::Object(mut top) = parsed else {
        return Err(io::Error::other(format!(
            "{} is JSON but not an object, so it is not a config",
            base.display()
        )));
    };

    let mut options = match top.iter().find(|(k, _)| k == cfg.options).map(|(_, v)| v) {
        Some(Value::Object(f)) => f.clone(),
        _ => Vec::new(),
    };
    for (k, json) in cfg.ours {
        let value = crate::json::parse(json)
            .map_err(|e| io::Error::other(format!("route setting {k}: {e}")))?;
        set(&mut options, k, value);
    }
    set(&mut options, cfg.out, Value::String(slashes(out)));
    set(&mut top, cfg.options, Value::Object(options));

    // The caller's own inputs stay - a config may name declarations the
    // compiler has to load, which ArkUI's globals are - and this unit's
    // sources are appended to them.
    let mut inputs = match top.iter().find(|(k, _)| k == cfg.inputs).map(|(_, v)| v) {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    for s in sources {
        inputs.push(Value::String(slashes(s)));
    }
    set(&mut top, cfg.inputs, Value::Array(inputs));
    top.retain(|(k, _)| !cfg.drop.contains(&k.as_str()));

    let path = out.join(cfg.name);
    std::fs::write(&path, crate::json::render(&Value::Object(top)))?;
    Ok(path)
}

/// A path a config file can hold on either platform. A backslash is an escape
/// in JSON, so a compiler reading `C:\\Users` would be handed a tab.
fn slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// The arguments a route states as FLAGS, which is nine of the ten.
fn flag_args(
    route: &'static Route,
    module: &str,
    sources: &[PathBuf],
    out: &Path,
    cmd: &mut Command,
) -> io::Result<()> {
    cmd.args(route.emit_flags);
    if let Some(flag) = route.module_flag {
        cmd.arg(flag).arg(module);
    }
    if let Some((flag, subdir)) = route.out_flag {
        let dir = sub_out(out, subdir);
        std::fs::create_dir_all(&dir)?;
        cmd.arg(flag).arg(&dir);
    }
    if let Some(e) = route.embedded_out {
        let dir = sub_out(out, e.subdir);
        std::fs::create_dir_all(&dir)?;
        cmd.arg(e.flag)
            .arg(format!("{}{}", e.prefix, dir.display()));
    }
    // A response file when the names alone would overrun a command line.
    // Windows stops one at 32 KB and CircleAI's Kotlin source set is 32,703
    // bytes of paths, so the limit is not theoretical - it is the next unit
    // along. 30,000 leaves room for the flags, which are counted too.
    let listed: usize = sources.iter().map(|s| s.as_os_str().len() + 3).sum();
    if route.argfile && listed > 30_000 {
        let list = out.join("sources.argfile");
        let mut text = String::new();
        for s in sources {
            text.push_str(&s.to_string_lossy());
            text.push('\n');
        }
        std::fs::write(&list, text)?;
        cmd.arg(format!("@{}", list.display()));
    } else {
        for s in sources {
            cmd.arg(s);
        }
    }
    if let Some((flag, ext)) = route.primary_out {
        // Swift names its own output and the interface lands beside it.
        cmd.arg(flag).arg(out.join(format!("{module}.{ext}")));
    }
    Ok(())
}

/// Emit a unit's interface and describe it.
///
/// `toolchain` is the compiler and any flags it needs, declared by the caller
/// after `--` and never read out of the environment, so the toolchain is a fact
/// in the key.
pub fn emit(
    route: &'static Route,
    module: &str,
    sources: &[PathBuf],
    toolchain: &[String],
    refiner: &[String],
    out: &Path,
) -> io::Result<Published> {
    if sources.is_empty() {
        return Err(io::Error::other("no sources given"));
    }
    let (program, extra) = toolchain
        .split_first()
        .ok_or_else(|| io::Error::other("no compiler declared after `--`"))?;
    if route.refine.is_some() && refiner.is_empty() {
        return Err(io::Error::other(format!(
            "{} needs a second tool to print its interface. Declare it after a \
             second `--`, e.g. `-- javac -- javap`. It is a fact in the key \
             like the compiler is",
            route.name
        )));
    }

    // A stale artifact from an earlier run is the exact trap experiment 003
    // fell into: its harness looked for an interface file afterwards without
    // asking whether the compiler had succeeded, and read the previous
    // variant's.
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out)?;

    let base = base_config(route, toolchain)?;
    let mut cmd = Command::new(program);
    cmd.args(passed_through(extra, base.is_some()));
    match &route.config {
        // Settings with no flag, so they go into a file the route writes
        // from the caller's. The sources go in there too, which is why
        // nothing below this line puts them on the command line.
        Some(cfg) => {
            let (path, _) = base.as_ref().expect("a config route has a base config");
            let derived = derive_config(cfg, path, sources, out)?;
            cmd.arg(cfg.flag).arg(&derived);
        }
        None => flag_args(route, module, sources, out, &mut cmd)?,
    }

    let started = Instant::now();
    let done = cmd.output()?;
    let emit_us = started.elapsed().as_micros();

    if !done.status.success() {
        let err = String::from_utf8_lossy(&done.stderr);
        let outp = String::from_utf8_lossy(&done.stdout);
        let first = err
            .lines()
            .chain(outp.lines())
            .find(|l| l.to_lowercase().contains("error"))
            .unwrap_or_else(|| err.lines().next().unwrap_or("no output"));
        return Err(io::Error::other(format!(
            "{program} failed ({}): {first}",
            done.status
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signal".into()),
        )));
    }

    // A tool that prints its interface rather than writing it. The capture
    // happens here, so everything downstream — normalisation, the digest, the
    // declaration count — sees a file like any other artifact.
    if let Some(ext) = route.stdout_artifact {
        if done.stdout.is_empty() {
            return Err(io::Error::other(format!(
                "{program} succeeded and printed nothing. An empty interface \
                 is not an interface"
            )));
        }
        std::fs::write(out.join(format!("{module}.{ext}")), &done.stdout)?;
    }

    // The second stage, where the compiler writes no text interface itself.
    if let Some(Refine::ClassesToStdout {
        flags,
        classpath_flag,
        ext,
    }) = route.refine
    {
        let (rprog, rextra) = refiner.split_first().ok_or_else(|| {
            io::Error::other("no refiner declared after the second `--`")
        })?;
        let classes = class_names(out);
        if classes.is_empty() {
            return Err(io::Error::other(format!(
                "{program} succeeded but produced no class files under {}",
                out.display()
            )));
        }
        let mut r = Command::new(rprog);
        r.args(rextra)
            .args(flags)
            .arg(classpath_flag)
            .arg(out)
            .args(&classes);
        let printed = r.output()?;
        if !printed.status.success() {
            let err = String::from_utf8_lossy(&printed.stderr);
            return Err(io::Error::other(format!(
                "{rprog} failed: {}",
                err.lines().next().unwrap_or("no output")
            )));
        }
        if printed.stdout.is_empty() {
            return Err(io::Error::other(format!(
                "{rprog} printed nothing for {}. An empty interface is not an \
                 interface",
                classes.join(", ")
            )));
        }
        std::fs::write(out.join(format!("{module}.{ext}")), &printed.stdout)?;
    }

    // The second stage, where the first tool named a file instead of writing
    // one.
    if let Some(Refine::ArchiveMemberFromPath { flags, member, ext }) = route.refine {
        let (rprog, rextra) = refiner.split_first().ok_or_else(|| {
            io::Error::other("no refiner declared after the second `--`")
        })?;
        let printed = String::from_utf8_lossy(&done.stdout);
        let named = printed.trim();
        if named.is_empty() {
            return Err(io::Error::other(format!(
                "{program} succeeded and named no archive. A unit whose \
                 surface we cannot read is one we cannot describe"
            )));
        }
        // Copied, not read in place. `go list -export` names an entry in the
        // build cache, which the toolchain owns and may evict or rewrite; the
        // refiner also extracts into its working directory, and that is not a
        // directory to be writing in.
        let local = out.join(format!("{module}.a"));
        std::fs::copy(named, &local).map_err(|e| {
            io::Error::other(format!("could not take a copy of {named}: {e}"))
        })?;
        let mut r = Command::new(rprog);
        r.current_dir(out)
            .args(rextra)
            .args(flags)
            .arg(format!("{module}.a"))
            .arg(member);
        let taken = r.output()?;
        if !taken.status.success() {
            let err = String::from_utf8_lossy(&taken.stderr);
            return Err(io::Error::other(format!(
                "{rprog} failed on {module}.a: {}",
                err.lines().next().unwrap_or("no output")
            )));
        }
        let extracted = out.join(member);
        if !extracted.exists() {
            return Err(io::Error::other(format!(
                "{rprog} succeeded but {member} is not under {}. An absent \
                 member is not an empty one",
                out.display()
            )));
        }
        std::fs::rename(&extracted, out.join(format!("{module}.{ext}")))?;
        // The archive is not the artifact. Leaving it behind would put the
        // compiled object into the output directory beside the surface.
        let _ = std::fs::remove_file(&local);
    }

    let artifacts = collect(route, module, sources, out)?;
    if artifacts.is_empty() {
        return Err(io::Error::other(format!(
            "{program} succeeded but emitted no interface under {}. A unit \
             whose surface we cannot read is one we cannot describe",
            out.display()
        )));
    }

    // Sorted and labelled, for the reason the identity stream is: an
    // unlabelled field can be mistaken for another one, and this is read
    // exactly when something has been recognised that should not have been.
    let mut stream = String::from(route.rules);
    stream.push('\n');
    // The toolchain's own config, where there is one. Two configurations
    // produce two different declaration files out of the same sources, so a
    // surface that did not record which one was used would answer the wrong
    // question - the same mistake as reading the compiler out of the
    // environment. Only the DIGEST, because the config holds absolute paths
    // and a key that moved with a work directory would recognise nothing.
    if let Some((_, id)) = &base {
        stream.push_str("base-config\t");
        stream.push_str(id.full());
        stream.push('\n');
    }
    let mut provenance: Vec<(String, String)> = Vec::new();
    let mut declarations = 0usize;
    let mut countable = false;
    for a in &artifacts {
        let rel = a
            .strip_prefix(out)
            .unwrap_or(a)
            .to_string_lossy()
            .replace('\\', "/");
        let n = normalise::normalise(a, std::fs::read(a)?);
        // Only where the artifact is text. Reading names out of class bytes
        // with a line-based reader produces a number, and a number nobody can
        // act on is worse than no number. Go's export data is binary after
        // its two header lines, so `from_utf8` is the test rather than a
        // second list of extensions to keep in step — a lossy conversion
        // would have counted declarations in the compiler's own encoding.
        if route.artifact != Artifact::Tree {
            if let Ok(text) = String::from_utf8(n.content.clone()) {
                declarations += declaration_names(&text).len();
                countable = true;
            }
        }
        provenance.extend(n.provenance);
        stream.push_str("artifact\t");
        stream.push_str(&rel);
        stream.push('\t');
        stream.push_str(hash_bytes(&n.content).full());
        stream.push('\n');
    }
    provenance.sort();
    provenance.dedup();

    Ok(Published {
        route: route.name,
        module: module.to_string(),
        sources: sources.to_vec(),
        artifacts,
        surface: hash_bytes(stream.as_bytes()),
        provenance,
        declarations,
        countable,
        emit_us,
    })
}

/// Every class the compiler left in `out`, named as the refiner expects them.
///
/// A path relative to the output root with the separators turned into dots and
/// the extension dropped, which is how a class is addressed on a classpath.
/// Nested classes keep their `$`, because that is their name.
fn class_names(out: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut stack = vec![out.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|x| x.to_str()) == Some("class") {
                let rel = p.strip_prefix(out).unwrap_or(&p).with_extension("");
                names.push(rel.to_string_lossy().replace(['\\', '/'], "."));
            }
        }
    }
    names.sort();
    names
}

/// A subdirectory of the output root, or the root itself when the route names
/// none.
fn sub_out(out: &Path, subdir: &str) -> PathBuf {
    if subdir.is_empty() {
        out.to_path_buf()
    } else {
        out.join(subdir)
    }
}

/// Every file under `dir`, recursively.
fn every_file(dir: &Path, found: &mut Vec<PathBuf>) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                found.push(p);
            }
        }
    }
}

fn collect(
    route: &Route,
    module: &str,
    sources: &[PathBuf],
    out: &Path,
) -> io::Result<Vec<PathBuf>> {
    // Not `out` itself: a route can write two kinds of output and key only
    // one of them. Kotlin's compiler writes full class files with `-d` while
    // its plugin writes the ABI beside them, and hashing both would put every
    // method body back into the surface.
    let root = sub_out(out, route.artifact_root);
    let mut found = Vec::new();
    match route.artifact {
        Artifact::PerModule(ext) => {
            let p = root.join(format!("{module}.{ext}"));
            if p.exists() {
                found.push(p);
            }
        }
        Artifact::PerSource(ext) => {
            // THE SOURCES GIVEN, and not every declaration under `out`.
            //
            // tsc writes a declaration file for every source it had to read,
            // and it has no `-implicit:none` the way javac does. Keeping all
            // of them made the surface of ONE ArkTS file the surface of its
            // whole closure: `PrefUtil.ets` came back with 11 artifacts, ten
            // of them another module's, so an edit anywhere in the closure
            // moved a key that names one file. 045's fixture was a single
            // self-contained file, where the two readings are the same thing.
            //
            // Matched on the file name rather than on the path, because
            // `outDir` mirrors the tree below the longest common prefix of
            // the INPUTS, which moves when the inputs do. Two sources sharing
            // a stem keep each other's declaration, which is broader than
            // what was asked for and cannot miss a change.
            let wanted: Vec<String> = sources
                .iter()
                .filter_map(|s| s.file_stem().map(|n| format!("{}.{ext}", n.to_string_lossy())))
                .collect();
            every_file(&root, &mut found);
            found.retain(|p| {
                p.file_name()
                    .map(|n| wanted.iter().any(|w| w == &n.to_string_lossy().to_string()))
                    .unwrap_or(false)
            });
        }
        Artifact::Tree => every_file(&root, &mut found),
    }
    found.sort();
    Ok(found)
}

/// The identity of the work that produced this unit.
///
/// Its sources by content, the flags that produced it, the provenance lifted
/// out of the artifact, and the machine. The surface is deliberately NOT an
/// input: it is the output, and a key over its own output is a key over
/// nothing.
pub fn key(p: &Published, route: &Route, root: &Path, machine: Option<Identity>) -> io::Result<Identity> {
    let mut w = Work::new(format!("{}-interface", route.name));
    for s in &p.sources {
        for f in source_files(s)? {
            let rel = f
                .strip_prefix(root)
                .unwrap_or(&f)
                .to_string_lossy()
                .replace('\\', "/");
            w.input(rel, hash_bytes(&std::fs::read(&f)?));
        }
    }
    w.environment("rules", route.rules);
    w.environment("unit", route.unit);
    w.environment("module", &p.module);
    w.environment("emit-flags", route.emit_flags.join(" "));
    for (k, v) in &p.provenance {
        w.environment(k.clone(), v.clone());
    }
    if let Some(m) = machine {
        w.machine(m);
    }
    Ok(w.identity())
}

/// A cheap digest over the sources and the rules.
///
/// Whether a unit's surface has moved is a deterministic function of these
/// bytes, so the same question can be asked cheaply and the compiler run only
/// when the answer could have changed. Experiment 011 measured that at 0.2% of
/// a compile on the C side; here what is avoided is a whole compiler process.
/// The files a declared source stands for.
///
/// Every route but Go's is handed files. Go's unit is a PACKAGE, which is a
/// directory, and `go doc` wants the package rather than its files — so the
/// source argument is a directory and the bytes to hash are the files in it.
///
/// Hashing the directory itself is not merely wrong, it fails: reading a
/// directory on Windows is `Access is denied (os error 5)`, which arrived as
/// five refusals that looked like the route being broken.
fn source_files(s: &Path) -> io::Result<Vec<PathBuf>> {
    if !s.is_dir() {
        return Ok(vec![s.to_path_buf()]);
    }
    let mut found = Vec::new();
    for e in std::fs::read_dir(s)?.flatten() {
        let p = e.path();
        // One level. A Go package is the files in ONE directory: a
        // subdirectory is a different package, and hashing it here would key
        // this package on one it does not import.
        if p.is_file() {
            found.push(p);
        }
    }
    found.sort();
    Ok(found)
}

/// What the compiler would be asked about, cheaply, so it can be asked only
/// when the answer could have changed.
///
/// `base` is the digest of the toolchain's own config where the route has one.
/// Without it a config change would leave every unit RECOGNISED against a
/// surface emitted under different settings, which is the one failure this
/// whole project exists to prevent.
pub fn fingerprint(
    route: &Route,
    module: &str,
    sources: &[PathBuf],
    base: Option<&Identity>,
) -> io::Result<Identity> {
    let mut stream = String::from(route.rules);
    stream.push('\n');
    stream.push_str(module);
    stream.push('\n');
    if let Some(id) = base {
        stream.push_str("base-config\t");
        stream.push_str(id.full());
        stream.push('\n');
    }
    let mut rows: Vec<String> = Vec::new();
    for s in sources {
        for f in source_files(s)? {
            rows.push(format!(
                "{}\t{}",
                f.to_string_lossy().replace('\\', "/"),
                hash_bytes(&std::fs::read(&f)?)
            ));
        }
    }
    rows.sort();
    for r in rows {
        stream.push_str(&r);
        stream.push('\n');
    }
    Ok(hash_bytes(stream.as_bytes()))
}

/// The public names an interface artifact declares.
///
/// Deliberately shallow: these artifacts hold declarations and no bodies, so
/// the name after the keyword is the whole of it. A count and a list for the
/// report — the digest is over the text, so a change this misses still moves
/// the surface.
pub fn declaration_names(interface: &str) -> Vec<String> {
    const INTRODUCES: [&str; 16] = [
        "struct", "class", "enum", "protocol", "extension", "func", "var", "let",
        "typealias", "actor", "init", "function", "const", "interface", "type",
        "namespace",
    ];
    /// Modifiers, never a name. `get count(): number` declares `count`.
    const SKIP: [&str; 13] = [
        "import", "export", "declare", "public", "private", "protected", "get",
        "set", "static", "readonly", "abstract", "async", "override",
    ];
    let mut out = Vec::new();
    for line in interface.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") || t.starts_with('*') || t.starts_with("/*") {
            continue;
        }
        if t.starts_with("import ") {
            continue;
        }
        let words: Vec<&str> = t
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .collect();
        match words.iter().position(|w| INTRODUCES.contains(w)) {
            Some(at) => {
                if let Some(name) = words.get(at + 1) {
                    if !INTRODUCES.contains(name) && !SKIP.contains(name) {
                        out.push((*name).to_string());
                    }
                }
            }
            // A member of a class in a declaration file carries no keyword at
            // all: `add(key: string, value: string): void;`. Reading only
            // keyword-introduced declarations found the class and none of its
            // members, which is most of what a dependent actually cites.
            None => {
                // A private member is in the digest and is not a published
                // name. It appears in the artifact because TypeScript cannot
                // leave it out — see the module note — not because anybody can
                // call it.
                if t.starts_with("private ") || t.starts_with("private;") {
                    continue;
                }
                let cut = t.find(['(', ':', '=', ';']).unwrap_or(t.len());
                if cut == t.len() {
                    continue;
                }
                // The LAST identifier before the bracket, not the first word.
                // Java and javap put the return type in front of the name —
                // `public java.lang.String describe();` — so taking the first
                // non-modifier word read `java` as the declaration. The same
                // rule the C scanner needs, for the same reason.
                let name = t[..cut]
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .filter(|w| !w.is_empty() && !SKIP.contains(w))
                    .next_back();
                if let Some(name) = name {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

/// `librarian interface` — key a unit on the interface its own compiler emits.
pub fn run(args: &[String]) -> Result<(), String> {
    let mut sources: Vec<PathBuf> = Vec::new();
    let mut language: Option<&'static Route> = None;
    let mut module: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut root: Option<PathBuf> = None;
    let mut catalogue: Option<PathBuf> = None;
    let mut fresh = false;
    let mut explain = false;
    let mut measure_cost = false;
    // Three, because gate 2 wants a distribution and a toolchain invocation is
    // dear enough that five of them is a noticeable wait in a suite.
    let mut runs: usize = 3;
    let mut toolchain: Vec<String> = Vec::new();

    let mut i = 0;
    let mut after = false;
    while i < args.len() {
        if after {
            toolchain.push(args[i].clone());
            i += 1;
            continue;
        }
        let need = |i: usize| -> Result<&String, String> {
            args.get(i + 1)
                .ok_or_else(|| format!("{} needs a value", args[i]))
        };
        match args[i].as_str() {
            "--" => {
                after = true;
                i += 1;
            }
            "--language" => {
                let want = need(i)?;
                language = Some(by_name(want).ok_or_else(|| {
                    format!(
                        "no declared-interface route for {want:?}. There are: {}",
                        ALL.iter().map(|r| r.name).collect::<Vec<_>>().join(", ")
                    )
                })?);
                i += 2;
            }
            "--module-name" => {
                module = Some(need(i)?.clone());
                i += 2;
            }
            "--out" => {
                out = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--root" => {
                root = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--catalogue" => {
                catalogue = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--fresh" => {
                fresh = true;
                i += 1;
            }
            "--cost" => {
                measure_cost = true;
                i += 1;
            }
            "--runs" => {
                runs = need(i)?
                    .parse()
                    .map_err(|_| "--runs needs a number".to_string())?;
                i += 2;
            }
            "--explain" => {
                explain = true;
                i += 1;
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown argument: {other}"))
            }
            // A response file, because a large unit cannot be named on a
            // command line. CircleAI's Kotlin source set is 322 paths and
            // 32,703 bytes; Windows stops a command line at 32 KB, and the
            // control that found this failed with "Argument list too long"
            // before it reached the compiler at all.
            //
            // The same convention every toolchain here already uses, so a
            // caller does not have to learn a new one.
            other if other.starts_with('@') => {
                let list = &other[1..];
                let text = std::fs::read_to_string(list)
                    .map_err(|e| format!("cannot read the source list {list}: {e}"))?;
                for line in text.lines() {
                    let line = line.trim();
                    if !line.is_empty() {
                        sources.push(PathBuf::from(line));
                    }
                }
                i += 1;
            }
            other => {
                sources.push(PathBuf::from(other));
                i += 1;
            }
        }
    }

    let route = language.ok_or_else(|| {
        format!(
            "--language is required. Routes that exist: {}",
            ALL.iter().map(|r| r.name).collect::<Vec<_>>().join(", ")
        )
    })?;
    let module = module.ok_or("--module-name is required")?;
    if toolchain.is_empty() {
        return Err("declare the compiler after `--`, e.g. `-- swiftc` or `-- tsc`. \
                    Nothing is read out of the environment, so the toolchain is \
                    a fact in the key"
            .to_string());
    }
    // A second `--` separates the compiler from the tool that prints its
    // interface: `-- javac -- javap`. Both are facts in the key.
    let mut stages = toolchain.split(|a| a == "--");
    let compile: Vec<String> = stages.next().unwrap_or_default().to_vec();
    let refiner: Vec<String> = stages.next().unwrap_or_default().to_vec();
    let out = out.unwrap_or_else(|| std::env::temp_dir().join(format!("librarian-{}", route.name)));
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let catalogue = catalogue.unwrap_or_else(crate::build::default_catalogue);
    let shelf = crate::catalogue::Catalogue::open(&catalogue);

    let base = base_config(route, &compile).map_err(|e| e.to_string())?;
    let fp = fingerprint(route, &module, &sources, base.as_ref().map(|(_, id)| id))
        .map_err(|e| e.to_string())?;
    println!("route       {} ({})", route.name, route.unit);
    println!("module      {module}");
    println!("sources     {}", sources.len());
    println!("fingerprint {}", fp.short());

    if measure_cost {
        return cost(
            route,
            &module,
            &sources,
            &compile,
            &refiner,
            &out,
            &root,
            &shelf,
            base.as_ref().map(|(_, id)| id),
            runs,
        );
    }

    if !fresh {
        if let Some(held) = shelf.noted(route.fingerprints, &fp) {
            println!("surface     {}  recognised — no compiler run", held.short());
            println!("verdict     RECOGNISED");
            return Ok(());
        }
    }

    let p = emit(route, &module, &sources, &compile, &refiner, &out)
        .map_err(|e| e.to_string())?;
    let k = key(&p, route, &root, None).map_err(|e| e.to_string())?;

    println!("surface     {}  what dependents can see", p.surface.short());
    println!("key         {}", k.short());
    println!("artifacts   {}", p.artifacts.len());
    for a in &p.artifacts {
        println!("            {}", a.display());
    }
    if route.artifact == Artifact::Tree {
        println!(
            "declares    not counted — this artifact is the compiler's own \
             binary ABI, not text"
        );
    } else {
        // A binary artifact has no readable declaration count, and printing
        // `0` for it says something false in the same shape as something
        // true. Kotlin's class tree and Go's export data both land here. The
        // flag is carried rather than inferred from the count, because a TEXT
        // artifact that declares nothing recognisable is a different fact
        // from one that cannot be read at all.
        if p.countable {
            println!("declares    {} public names", p.declarations);
        } else {
            println!(
                "declares    not counted — this artifact is not text, so a \
                 count would be a number nobody can act on"
            );
        }
    }
    println!("emitted in  {:.1} ms", p.emit_us as f64 / 1000.0);
    for (name, value) in &p.provenance {
        println!("lifted      {name} = {value}");
    }
    if p.provenance.is_empty() {
        println!("lifted      nothing — this artifact carries no provenance header");
    }
    if explain {
        println!("\npublished names");
        for a in &p.artifacts {
            if let Ok(text) = std::fs::read_to_string(a) {
                for n in declaration_names(&text) {
                    println!("  {n}");
                }
            }
        }
    }

    match shelf.note(route.fingerprints, &fp, &p.surface) {
        Ok(()) => println!("verdict     EMITTED and recorded"),
        // Principle 8: not being able to write the note costs the next run a
        // compiler invocation and nothing else.
        Err(e) => println!("verdict     EMITTED, not recorded: {e}"),
    }
    Ok(())
}


/// WHETHER CONSULTING THE SHELF COSTS LESS THAN THE WORK IT AVOIDS, FOR ONE
/// LANGUAGE, MEASURED IN THIS RUN.
///
/// WHY THIS IS HERE AND NOT IN A HARNESS. `librarian measure` answers exactly
/// this question for C#, and it is the only row of `tools/efficiency.sh` that
/// passes - not because C# is special but because it was the only language
/// with a command that would answer. Seven rows failed with "no compiling
/// route in this tree", which was true of a compiler of OUR OWN and false of
/// the thing that matters: every one of those languages has a route here that
/// runs its own toolchain, keys what comes out, and skips the toolchain when
/// the sources have not moved. What was missing was the clock.
///
/// WHAT IT MEASURES, PRECISELY, because the narrow reading is the honest one.
/// Two arms over the same unit:
///
/// - **derive** - the fingerprint, the toolchain, and the key. What it costs
///   when this unit is not held.
/// - **consult** - the fingerprint and one shelf lookup. What it costs when
///   it is.
///
/// Both numbers are a distribution over `--runs`, which is gate 2: a single
/// number is noise wearing the clothes of a finding.
///
/// WHAT IT DOES NOT MEASURE, stated rather than left to be assumed. This is a
/// saving per UNIT whose sources have not moved. It is not a whole build
/// replayed over real history - that is 037, 041, 049, 055 and 058, and each
/// of them took hours. A unit-level win is the mechanism a build-level win is
/// made of, and it is not the same claim.
///
/// AND THE MISS IS REPORTED, not just the hit. A shelf that saves a second on
/// a hit and costs a second on a miss has not helped anybody, so the cost of
/// consulting is printed as what a unit that is NOT held pays for the
/// bookkeeping. That is principle 9, and `librarian measure` prints the same
/// pair for the same reason.
#[allow(clippy::too_many_arguments)]
fn cost(
    route: &'static Route,
    module: &str,
    sources: &[PathBuf],
    compile: &[String],
    refiner: &[String],
    out: &Path,
    root: &Path,
    shelf: &crate::catalogue::Catalogue,
    base_id: Option<&Identity>,
    runs: usize,
) -> Result<(), String> {
    use std::time::Instant;
    if runs == 0 {
        return Err("--runs must be at least 1".into());
    }

    let mut derive: Vec<u128> = Vec::new();
    let mut compiler: Vec<u128> = Vec::new();
    let mut consult: Vec<u128> = Vec::new();
    let mut held: Option<(Identity, Identity)> = None;

    // THE DERIVE ARM DOES NOT CONSULT, which is why nothing has to be
    // forgotten between runs: a unit that is not held would have missed
    // anyway, so the honest cost of not being held is the fingerprint, the
    // compiler and the key, with no lookup in it.
    for _ in 0..runs {
        let t = Instant::now();
        let fp = fingerprint(route, module, sources, base_id).map_err(|e| e.to_string())?;
        let p = emit(route, module, sources, compile, refiner, out).map_err(|e| e.to_string())?;
        let _k = key(&p, route, root, None).map_err(|e| e.to_string())?;
        derive.push(t.elapsed().as_micros());
        compiler.push(p.emit_us);
        held = Some((fp, p.surface));
    }

    let (fp, surface) = held.expect("runs >= 1");
    shelf
        .note(route.fingerprints, &fp, &surface)
        .map_err(|e| format!("the shelf would not take the note: {e}"))?;

    for _ in 0..runs {
        let t = Instant::now();
        let fp = fingerprint(route, module, sources, base_id).map_err(|e| e.to_string())?;
        let got = shelf.noted(route.fingerprints, &fp);
        consult.push(t.elapsed().as_micros());
        // A CONSULT THAT MISSED IS NOT A CONSULT. Timing a lookup that found
        // nothing would measure the fast path of the wrong arm and report it
        // as a recognition, which is the shape of every false green here.
        if got.as_ref() != Some(&surface) {
            return Err(format!(
                "the shelf did not hand back the surface it was given ({:?} against {}), \
so the recognition arm recognised nothing and its timings mean nothing",
                got.map(|i| i.short().to_string()),
                surface.short()
            ));
        }
    }

    let stat = |v: &mut Vec<u128>| {
        v.sort_unstable();
        (v[0], v[v.len() / 2], v[v.len() - 1])
    };
    let (dlo, dmed, dhi) = stat(&mut derive);
    let (_clo, cmed, _chi) = stat(&mut compiler);
    let (klo, kmed, khi) = stat(&mut consult);
    let ms = |u: u128| u as f64 / 1000.0;

    println!("\n=== deriving this surface, {runs} run(s) ===");
    println!(
        "  min/med/max {:.1} / {:.1} / {:.1} ms",
        ms(dlo),
        ms(dmed),
        ms(dhi)
    );
    println!(
        "  the toolchain itself is {:.1} ms of that, {:.0}%",
        ms(cmed),
        if dmed > 0 { cmed as f64 / dmed as f64 * 100.0 } else { 0.0 }
    );
    println!("\n=== recognising it, {runs} run(s) ===");
    println!(
        "  min/med/max {:.3} / {:.3} / {:.3} ms",
        ms(klo),
        ms(kmed),
        ms(khi)
    );
    println!("  no toolchain ran");

    println!("\n=== Principle 9: is the shelf cheaper than the clerk? ===");
    println!("  derive          {:.1} ms (median)", ms(dmed));
    println!("  consult         {:.3} ms (median)", ms(kmed));
    let cheaper = kmed < dmed;
    let times = if kmed > 0 { dmed as f64 / kmed as f64 } else { f64::INFINITY };
    println!(
        "  saved per hit   {:.1} ms, consulting is {:.0}x cheaper",
        ms(dmed.saturating_sub(kmed)),
        times
    );
    println!(
        "  cost of a miss  {:.3} ms of bookkeeping on a unit that is not held, {:.2}% of a derivation",
        ms(kmed),
        if dmed > 0 { kmed as f64 / dmed as f64 * 100.0 } else { 0.0 }
    );
    println!(
        "  what this is    a saving per unit whose sources have not moved. NOT a build \nreplayed over real history, which is what 049, 055 and 058 measured in hours."
    );
    if cheaper {
        println!(
            "  verdict         PASS - consulting is {:.0}x cheaper than asking {}, and \ncosts a miss {:.2}%",
            times,
            compile.first().map(|s| s.as_str()).unwrap_or("the toolchain"),
            if dmed > 0 { kmed as f64 / dmed as f64 * 100.0 } else { 0.0 }
        );
    } else {
        println!(
            "  verdict         FAIL - consulting costs {:.3} ms against a derivation's {:.1} ms, \nso the shelf is not cheaper than the work it replaces",
            ms(kmed),
            ms(dmed)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_asks_javap_for_everything_another_file_can_see() {
        // `-public` misses two kinds of change, both measured at the
        // dependent in 058: a protected signature, which a subclass in
        // another package compiles against, and a package-private one, which
        // a sibling file in the same package does. Java's unit is the FILE,
        // so a sibling is a dependent like any other.
        //
        // `-private` would be the other mistake: a private member cannot be
        // seen outside its own top-level class, which is this unit, so
        // keying it would report edits nobody can observe.
        let Some(Refine::ClassesToStdout { flags, .. }) = &JAVA.refine else {
            panic!("java is a two-stage route");
        };
        assert!(flags.contains(&"-package"), "{flags:?}");
        assert!(!flags.contains(&"-public"), "-public misses protected: {flags:?}");
        assert!(!flags.contains(&"-private"), "-private over-reports: {flags:?}");
        assert!(flags.contains(&"-constants"), "051's class: {flags:?}");
    }



    // ---- one test per route, and the route's own soundness claim ----------
    //
    // Six declared routes, and until now three of them had no test of their
    // own. A route's doc comment states what it does and why, and a comment
    // is not a gate: each of these asserts the property the comment claims,
    // so the property cannot be edited away by someone who did not know it
    // was load-bearing. Every one of them is a claim some experiment paid
    // for, and the four routes caught MISSING A CHANGE were each caught by
    // compiling a dependent and reading its bytes.

    #[test]
    fn go_trims_the_path_or_every_copy_of_a_package_is_a_new_surface() {
        // Not an optimisation. Without `-trimpath` the export data carries
        // the absolute source path, so the same package checked out twice
        // publishes two surfaces and nothing is ever recognised. 044's
        // defect, in a third artifact.
        assert!(GO.emit_flags.contains(&"-trimpath"), "{:?}", GO.emit_flags);
        assert!(GO.emit_flags.contains(&"-export"), "{:?}", GO.emit_flags);
    }

    #[test]
    fn go_keys_the_package_definition_and_not_the_whole_archive() {
        // The archive holds compiled code as well as the surface. Keying the
        // archive would move the surface for any change to a body.
        let Some(Refine::ArchiveMemberFromPath { member, .. }) = &GO.refine else {
            panic!("go reads one member out of an archive");
        };
        assert_eq!(*member, "__.PKGDEF");
    }

    #[test]
    fn python_prints_its_surface_and_asks_no_compiler() {
        // A WEAKER CLAIM THAN THE OTHERS, AND IT SHOULD STAY VISIBLE. Swift,
        // Java, Kotlin, Go and ArkTS each ask a compiler what a unit
        // publishes. Python has none to ask, so the route drives Python's own
        // `ast` module and prints the public names itself. The printing is
        // ours and is therefore declared after `--` like any toolchain, which
        // is what puts it in the key.
        assert!(PYTHON.stdout_artifact.is_some(), "python's route prints");
        assert!(PYTHON.emit_flags.is_empty(), "there is no compiler to flag");
        assert!(PYTHON.refine.is_none(), "one stage, not two");
        assert!(PYTHON.config.is_none());
    }

    #[test]
    fn kotlin_keeps_inline_bodies_which_is_why_it_is_not_javas_route() {
        // Kotlin compiles to JVM class files, so `javap` looked like the
        // answer and is unsound: an `inline` function's BODY is part of its
        // contract, because every caller inlines it. `javap -public` prints
        // no bodies, so rewriting an inline function would leave the surface
        // unmoved and its dependents unrebuilt - a missed change.
        //
        // The ABI plugin keeps inline bodies and drops the rest, and the two
        // outputs go to two directories. Only the plugin's is the surface,
        // and this is the assertion that says so: if the artifact root ever
        // became the compiler's own `-d` directory, the surface would be full
        // class files and every body change would propagate.
        let out = KOTLIN.out_flag.expect("the compiler writes class files");
        let plugin = KOTLIN.embedded_out.as_ref().expect("the plugin writes the ABI");
        assert_eq!(out.0, "-d");
        assert_ne!(out.1, KOTLIN.artifact_root, "the surface is the compiler's own output");
        assert_eq!(plugin.subdir, KOTLIN.artifact_root, "the ABI is not what is keyed");
        assert!(KOTLIN.refine.is_none(), "javap is not in this route");
    }

    #[test]
    fn kotlins_plugin_option_travels_inside_one_argument() {
        // `-Xplugin=` and the plugin's own `-P plugin:...=dir` are not two
        // flags with a value each; the directory rides inside the option.
        // Splitting it produced `'C:\Program' is not recognized`, which
        // reads as a path problem and is a quoting one.
        let plugin = KOTLIN.embedded_out.as_ref().unwrap();
        assert_eq!(plugin.flag, "-P");
        assert!(plugin.prefix.ends_with('='), "{:?}", plugin.prefix);
        assert!(plugin.prefix.contains("jvm.abi"), "{:?}", plugin.prefix);
    }

    #[test]
    fn every_route_names_the_unit_its_language_names() {
        // A key over the wrong unit is a key over nothing. The scanner always
        // keys a file; a declared route is supposed to key the language's own
        // unit, which is rung 4 of the ladder, and these are the five where
        // the two differ.
        use crate::surface::Language;
        for (route, language) in [
            (&SWIFT, Language::Swift),
            (&ARKTS, Language::ArkTs),
            (&JAVA, Language::Java),
            (&GO, Language::Go),
            (&PYTHON, Language::Python),
            (&KOTLIN, Language::Kotlin),
        ] {
            assert_eq!(
                route.unit,
                language.unit(),
                "{} keys a {} where the language's unit is a {}",
                route.name,
                route.unit,
                language.unit()
            );
        }
    }

    #[test]
    fn a_two_stage_route_is_the_only_kind_that_refines() {
        // A refiner is a second toolchain and has to be declared after a
        // second `--`, because it is a fact in the key like the compiler is.
        // A route that refined without saying so would key the output of a
        // tool nobody named.
        for r in ALL {
            if r.refine.is_some() {
                assert!(
                    matches!(r.name, "java" | "go"),
                    "{} grew a second stage without a word about it",
                    r.name
                );
            }
        }
    }

    #[test]
    fn each_of_the_ten_languages_has_a_route_and_says_which() {
        // THE WHOLE RANGE, NOT THE SIX THAT PUBLISH SOMETHING. Four languages
        // have no declared route and each has a reason that is a measurement
        // rather than an omission:
        //
        //   C, C++  - our own front end keys them from the parse that
        //             compiles them, which no external artifact can beat
        //   C#      - a reference assembly, through `src/cs`
        //   Rust    - the toolchain publishes nothing usable. 046 measured
        //             `--emit=metadata` and rejected it: a `.rmeta` carries
        //             the crate hash, so it is an identity and not a surface.
        //             The text scanner beats it, so for Rust the scanner IS
        //             the route.
        //
        // The point of the test is that the mapping is TOTAL. A language
        // added to the range with neither a declared route nor a recorded
        // reason would otherwise be keyed by the scanner silently.
        use crate::surface::Language;
        let declared = ["swift", "arkts", "java", "go", "python", "kotlin"];
        let own_front_end = [Language::C, Language::Cpp, Language::CSharp];
        let scanner_is_the_route = [Language::Rust];
        for l in crate::surface::ALL {
            let has_declared = declared.contains(&l.name());
            let covered = has_declared
                || own_front_end.contains(&l)
                || scanner_is_the_route.contains(&l);
            assert!(covered, "{} has no route and no reason", l.name());
            if has_declared {
                assert!(by_name(l.name()).is_some(), "{} is listed and absent", l.name());
            }
        }
        assert_eq!(
            declared.len() + own_front_end.len() + scanner_is_the_route.len(),
            crate::surface::ALL.len(),
            "a language is in two categories or in none"
        );
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!("librarian-test-declared-{name}"));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Scratch(p)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn a_config_route_refuses_when_the_toolchain_config_is_not_declared() {
        // The whole reason ArkTS's gap went unnoticed is that a route with no
        // config quietly fell back to flags and refused real files one at a
        // time. Refusing up front names the cause once.
        let err = base_config(&ARKTS, &["node".into(), "tsc.js".into()])
            .expect_err("a config route must say so");
        let text = err.to_string();
        assert!(text.contains(BASE_CONFIG), "{text}");
        assert!(text.contains("fact in the key"), "{text}");
    }

    #[test]
    fn a_flag_route_refuses_a_config_rather_than_ignoring_it() {
        let err = base_config(&JAVA, &["javac".into(), BASE_CONFIG.into(), "x.json".into()])
            .expect_err("declared and unusable is a mistake, not a no-op");
        assert!(err.to_string().contains("would ignore it"), "{err}");
    }

    #[test]
    fn the_derived_config_keeps_the_callers_settings_and_adds_the_routes() {
        let work = Scratch::new("derive");
        let base = work.0.join("base.json");
        std::fs::write(
            &base,
            // A caller's config: the toolchain's own options, one input it
            // needs loaded, and an `include` that would sweep a whole tree.
            concat!(
                "{\"compilerOptions\":{\"target\":\"es2021\",\"declaration\":false},",
                "\"files\":[\"globals.d.ts\"],\"include\":[\"**/*\"]}"
            ),
        )
        .unwrap();
        let out = work.0.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let cfg = ARKTS.config.as_ref().unwrap();
        let derived =
            derive_config(cfg, &base, &[PathBuf::from("a/b.ets")], &out).unwrap();
        let text = std::fs::read_to_string(&derived).unwrap();
        let v = crate::json::parse(&text).unwrap();
        let options = v.get("compilerOptions").unwrap();

        // The caller's setting survives untouched.
        assert_eq!(options.str_at("target"), Some("es2021"));
        // The route's override wins where they overlap.
        assert_eq!(options.get("declaration"), Some(&Value::Bool(true)));
        assert_eq!(options.get("emitDeclarationOnly"), Some(&Value::Bool(true)));
        // The output directory is the route's, with separators a config can
        // hold.
        assert!(
            !options.str_at("outDir").unwrap().contains('\\'),
            "a backslash in a config is a JSON escape: {:?}",
            options.str_at("outDir")
        );
        // The caller's input is kept and the unit's source appended.
        let files = v.get("files").unwrap().as_array().unwrap();
        assert_eq!(files.len(), 2, "{files:?}");
        assert_eq!(files[0], Value::String("globals.d.ts".into()));
        assert_eq!(files[1], Value::String("a/b.ets".into()));
        // And the key that would have swept in a whole tree is gone.
        assert!(v.get("include").is_none(), "include survived: {text}");
    }

    #[test]
    fn the_toolchain_config_is_part_of_the_fingerprint() {
        // Two configurations over the same sources are different work. Without
        // this, changing a compiler option leaves every unit RECOGNISED
        // against a surface emitted under the old one.
        let work = Scratch::new("fp-config");
        let src = work.0.join("a.ets");
        std::fs::write(&src, "export const a = 1;\n").unwrap();
        let one = crate::identity::hash_bytes(b"{}");
        let two = crate::identity::hash_bytes(b"{\"compilerOptions\":{}}");
        let without = fingerprint(&ARKTS, "A", &[src.clone()], None).unwrap();
        let with_one = fingerprint(&ARKTS, "A", &[src.clone()], Some(&one)).unwrap();
        let with_two = fingerprint(&ARKTS, "A", &[src], Some(&two)).unwrap();
        assert_ne!(without, with_one);
        assert_ne!(with_one, with_two);
    }


    const SWIFT_IFACE: &str = "\
// swift-interface-format-version: 1.0
// swift-compiler-version: Swift version 6.4.1 (swift-6.4.1-RELEASE)
// swift-module-flags: -target x86_64-unknown-windows-msvc -enable-library-evolution
// swift-module-flags-ignorable:  -interface-compiler-version 6.4.1
import Swift
public struct Catalogue {
  public init()
  public var count: Swift::Int {
    get
  }
  public func store(_ name: Swift::String)
}
public func describe() -> Swift::String
";

    const DTS: &str = "\
export declare class Catalogue {
    private entries;
    constructor();
    get count(): number;
    add(key: string, value: string): void;
    describe(): string;
}
";

    #[test]
    fn every_route_has_its_own_rules_and_index() {
        // Several routes share one catalogue only because each names its own
        // rules and its own index. Either colliding would let one answer for
        // another.
        let mut rules = std::collections::BTreeSet::new();
        let mut idx = std::collections::BTreeSet::new();
        for r in ALL {
            assert!(rules.insert(r.rules), "{} shares a rules string", r.name);
            assert!(idx.insert(r.fingerprints), "{} shares an index", r.name);
        }
        // And neither may collide with the scanner's.
        assert!(!idx.contains(crate::surface::FINGERPRINTS));
    }

    #[test]
    fn the_swift_flags_name_a_language_mode() {
        // `-emit-module-interface` refuses without an explicit one, which cost
        // experiment 003 a run to discover.
        assert!(SWIFT.emit_flags.contains(&"-language-mode"));
        assert!(SWIFT.emit_flags.contains(&"-enable-library-evolution"));
    }

    #[test]
    fn the_arkts_flags_emit_declarations_and_nothing_else() {
        // Emitting JavaScript as well would put compiled bodies in the output
        // directory and the surface would then move on every body change.
        assert!(ARKTS.emit_flags.contains(&"--emitDeclarationOnly"));
        assert!(ARKTS.emit_flags.contains(&"--declaration"));
    }

    #[test]
    fn a_language_without_a_route_is_named_rather_than_guessed() {
        assert!(by_name("swift").is_some());
        assert!(by_name("arkts").is_some());
        assert!(by_name("rust").is_none(), "no route yet, and it must say so");
    }

    #[test]
    fn swift_declarations_are_read_off_the_interface() {
        let names = declaration_names(SWIFT_IFACE);
        for want in ["Catalogue", "count", "store", "describe"] {
            assert!(names.iter().any(|n| n == want), "{want} missing: {names:?}");
        }
        assert!(
            !names.iter().any(|n| n == "Swift"),
            "an import was read as a declaration: {names:?}"
        );
    }

    #[test]
    fn arkts_declarations_are_read_off_the_declaration_file() {
        let names = declaration_names(DTS);
        for want in ["Catalogue", "count", "add", "describe"] {
            assert!(names.iter().any(|n| n == want), "{want} missing: {names:?}");
        }
    }

    #[test]
    fn a_swift_compiler_upgrade_does_not_move_the_surface() {
        // The whole reason normalisation runs before the digest. 6.4.1 writes
        // its version into TWO header lines and both have to be lifted.
        let a = normalise::normalise(
            Path::new("x.swiftinterface"),
            SWIFT_IFACE.as_bytes().to_vec(),
        );
        let b = normalise::normalise(
            Path::new("x.swiftinterface"),
            SWIFT_IFACE.replace("6.4.1", "6.5.0").into_bytes(),
        );
        assert_eq!(hash_bytes(&a.content), hash_bytes(&b.content));
        assert_ne!(a.provenance, b.provenance, "the fact must survive");
    }

    #[test]
    fn a_declaration_file_leaks_a_private_member_and_that_is_the_language() {
        // TypeScript emits `private entries;` because a private member decides
        // whether two classes are assignable, so a dependent really can see
        // that it exists. The over-report is the language's rule, not a defect,
        // and it is the same shape as C# keeping internal types.
        assert!(DTS.contains("private entries"));
        let without = DTS.replace("    private entries;\n", "");
        assert_ne!(
            hash_bytes(DTS.as_bytes()),
            hash_bytes(without.as_bytes()),
            "adding a private member moves an ArkTS surface, and is measured \
             rather than wished away"
        );
    }

    #[test]
    fn no_sources_is_a_refusal() {
        let e = emit(&SWIFT, "Demo", &[], &["swiftc".into()], &[], Path::new(".")).unwrap_err();
        assert!(e.to_string().contains("no sources"), "{e}");
    }

    #[test]
    fn no_declared_compiler_is_a_refusal() {
        // Never read out of the environment: the toolchain is a fact in the
        // key, so a missing one is an error rather than a default.
        let e = emit(&SWIFT, "Demo", &[PathBuf::from("a.swift")], &[], &[], Path::new("."))
            .unwrap_err();
        assert!(e.to_string().contains("no compiler declared"), "{e}");
    }

    const JAVAP: &str = "\
public class Catalogue {
  public Catalogue();
  public int count();
  public void add(java.lang.String, java.lang.String);
  public java.lang.String describe();
}
";

    #[test]
    fn a_two_stage_route_refuses_without_its_second_tool() {
        // The refiner is a fact in the key like the compiler is, so it is
        // declared rather than found next to javac on disk.
        let e = emit(
            &JAVA,
            "Demo",
            &[PathBuf::from("Catalogue.java")],
            &["javac".into()],
            &[],
            Path::new("."),
        )
        .unwrap_err();
        assert!(e.to_string().contains("second `--`"), "{e}");
    }

    #[test]
    fn java_signatures_are_read_off_javap() {
        let names = declaration_names(JAVAP);
        for want in ["Catalogue", "count", "add", "describe"] {
            assert!(names.iter().any(|n| n == want), "{want} missing: {names:?}");
        }
    }

    #[test]
    fn java_is_the_one_language_whose_unit_is_a_file() {
        // Everywhere else the scanner keys a file and the language builds
        // something larger, so a per-file figure describes something the
        // compiler does not produce. A Java class is a file.
        assert_eq!(JAVA.unit, "class");
        assert!(crate::surface::Language::Java.file_is_the_unit());
        assert!(!crate::surface::Language::Swift.file_is_the_unit());
    }

    #[test]
    fn no_route_shares_a_rules_string_with_the_scanner() {
        // Three declared routes and ten scanner routes in one catalogue. A
        // collision would let one answer for another.
        for r in ALL {
            for l in crate::surface::ALL {
                assert_ne!(r.rules, l.rules(), "{} collides with {}", r.name, l.name());
            }
        }
    }
}
