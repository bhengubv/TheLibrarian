//! The Swift route: a module keyed on the interface its own compiler emits.
//!
//! Every other language in the range made this project build something. For C
//! there is no artifact at all, so [`crate::interface`] had to reconstruct one
//! from the compiler's AST — the piece CONCEPT.md says does not exist anywhere.
//! For the other eight there is [`crate::surface`], a scanner over text that
//! refuses what it cannot name.
//!
//! **Swift already hands it over.** `-emit-module-interface` writes a
//! `.swiftinterface`: the module's public surface, in text, with every body
//! stripped. It is the artifact C needed inventing, produced by the toolchain
//! for nothing, and until now nothing in `src/` read it.
//!
//! [Experiment 003](../experiments/003-swift-interface-stability/RESULT.md)
//! measured that it is stable under a comment, a body change and a new private
//! member, and moves on a new public method. This module is that finding wired
//! into the product rather than living in a shell script.
//!
//! ## Why it is more precise than the C# route
//!
//! A .NET reference assembly keeps internal types, because the toolchain cannot
//! rule out that another assembly was granted access to them. Swift simply does
//! not emit what the module does not expose. Both fail in the safe direction —
//! neither under-reports — but C# over-reports, and an over-report is a rebuild
//! nobody needed.
//!
//! ## Two things this gets right that were got wrong before
//!
//! **The exit status is checked.** 003's harness looked for an interface file
//! afterwards and did not ask whether the compiler had succeeded, so one
//! variant that has never compiled read a stale artifact from the previous
//! variant and was recorded as a PASS. An absent or stale artifact here is a
//! refusal: a module whose interface we cannot produce is one we cannot
//! describe, and principle 7 does not care that guessing would have been
//! cheaper.
//!
//! **Provenance is lifted before hashing.** The header carries the compiler's
//! version, in two separate lines as of 6.4.1. Left in the content, every
//! interface on earth changes when the compiler is upgraded and nothing is ever
//! recognised — which is what [experiment 002](../experiments/002-replay-circleai-core/REPLAY.md)
//! measured as 0% before SourceLink was stripped out of the .NET side.
//! [`crate::normalise`] moves those facts into declared environment, where they
//! are still in the key and no longer in the bytes.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::identity::{hash_bytes, Identity, Work};
use crate::normalise;

/// The rules that produced a digest, in the digest.
///
/// Experiment 015 caught the absence of this on the C side: a key is only a
/// function of the input for a given version of the derivation, so changing
/// what this module does without changing this string serves keys the old
/// version computed and reports them as hits.
pub const RULES: &str = "swift-module-interface-v1-provenance-lifted";

/// This route's own fingerprint index. Separate from every other, because two
/// indexes sharing a fingerprint space answer each other's questions.
pub const FINGERPRINTS: &str = "unit-fingerprints-swift";

/// The flags that make an interface exist at all.
///
/// Supplied by the route rather than by the caller, because they are what the
/// route IS — and recorded in the key as environment, so they are a declared
/// fact rather than ambient state. `-language-mode` is not optional:
/// `-emit-module-interface` refuses without an explicit one, which experiment
/// 003 found the hard way.
pub const EMIT_FLAGS: [&str; 5] = [
    "-emit-module",
    "-emit-module-interface",
    "-enable-library-evolution",
    "-language-mode",
    "5",
];

/// What one Swift module publishes.
#[derive(Debug)]
pub struct Module {
    pub name: String,
    pub sources: Vec<PathBuf>,
    /// Where the emitted interface landed. Kept so a surprising propagation can
    /// be read rather than disassembled — the whole argument for a text
    /// artifact.
    pub interface: PathBuf,
    /// The digest of the interface with its provenance lifted out. This is what
    /// a dependent cites.
    pub published: Identity,
    /// Facts taken out of the bytes and declared instead.
    pub provenance: Vec<(String, String)>,
    /// Public declarations named in the interface. A count, for the report; the
    /// digest is over the text.
    pub declarations: usize,
    pub emit_us: u128,
}

impl Module {
    /// The names a dependent could cite this module by.
    ///
    /// Read off the interface rather than guessed at from the source, which is
    /// the difference between this route and the scanner.
    pub fn published_names(&self) -> Vec<String> {
        let Ok(text) = std::fs::read_to_string(&self.interface) else {
            return Vec::new();
        };
        let mut names = declaration_names(&text);
        names.sort();
        names.dedup();
        names
    }
}

/// Emit a module's interface and describe it.
///
/// `toolchain` is the compiler and any flags it needs — a target, an SDK path —
/// declared by the caller after `--` and never read out of the environment, so
/// the toolchain is a fact in the key.
pub fn emit(
    module_name: &str,
    sources: &[PathBuf],
    toolchain: &[String],
    out: &Path,
) -> io::Result<Module> {
    if sources.is_empty() {
        return Err(io::Error::other("no Swift sources given"));
    }
    let (program, extra) = toolchain
        .split_first()
        .ok_or_else(|| io::Error::other("no compiler declared after `--`"))?;

    std::fs::create_dir_all(out)?;
    let swiftmodule = out.join(format!("{module_name}.swiftmodule"));
    let interface = out.join(format!("{module_name}.swiftinterface"));
    // A stale interface from an earlier run is the exact trap 003 fell into.
    let _ = std::fs::remove_file(&interface);

    let mut cmd = Command::new(program);
    cmd.args(extra)
        .args(EMIT_FLAGS)
        .arg("-module-name")
        .arg(module_name);
    for s in sources {
        cmd.arg(s);
    }
    cmd.arg("-o").arg(&swiftmodule);

    let started = Instant::now();
    let done = cmd.output()?;
    let emit_us = started.elapsed().as_micros();

    if !done.status.success() {
        let err = String::from_utf8_lossy(&done.stderr);
        let first = err
            .lines()
            .find(|l| l.contains("error"))
            .unwrap_or_else(|| err.lines().next().unwrap_or("no output"));
        return Err(io::Error::other(format!(
            "{program} failed ({}): {first}",
            done.status
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signal".into()),
        )));
    }
    if !interface.exists() {
        return Err(io::Error::other(format!(
            "{} succeeded but emitted no interface at {}. A module whose \
             surface we cannot read is one we cannot describe",
            program,
            interface.display()
        )));
    }

    let bytes = std::fs::read(&interface)?;
    let n = normalise::normalise(&interface, bytes);
    let text = String::from_utf8_lossy(&n.content).into_owned();

    Ok(Module {
        name: module_name.to_string(),
        sources: sources.to_vec(),
        interface,
        published: hash_bytes(&n.content),
        provenance: n.provenance,
        declarations: declaration_names(&text).len(),
        emit_us,
    })
}

/// The identity of the work that produced this module.
///
/// Its sources by content, the flags that produced it, the provenance lifted
/// out of the artifact, and the machine. The published surface is deliberately
/// NOT an input to this: it is the output, and a key over its own output would
/// be a key over nothing.
pub fn key(module: &Module, root: &Path, machine: Option<Identity>) -> io::Result<Identity> {
    let mut w = Work::new("swift-module");
    for s in &module.sources {
        let rel = s
            .strip_prefix(root)
            .unwrap_or(s)
            .to_string_lossy()
            .replace('\\', "/");
        w.input(rel, hash_bytes(&std::fs::read(s)?));
    }
    w.environment("rules", RULES);
    w.environment("module-name", &module.name);
    w.environment("emit-flags", EMIT_FLAGS.join(" "));
    for (k, v) in &module.provenance {
        w.environment(k.clone(), v.clone());
    }
    if let Some(m) = machine {
        w.machine(m);
    }
    Ok(w.identity())
}

/// A cheap digest over the sources and the rules.
///
/// The question "has this module's surface moved" is a deterministic function
/// of these bytes, so the same question can be asked cheaply and the compiler
/// run only when the answer could have changed. That is the mechanism
/// experiment 011 measured at 0.2% of a compile on the C side; here the thing
/// avoided is a `swiftc` invocation.
pub fn fingerprint(module_name: &str, sources: &[PathBuf]) -> io::Result<Identity> {
    let mut stream = String::from(RULES);
    stream.push('\n');
    stream.push_str(module_name);
    stream.push('\n');
    let mut rows: Vec<String> = Vec::new();
    for s in sources {
        rows.push(format!(
            "{}\t{}",
            s.to_string_lossy().replace('\\', "/"),
            hash_bytes(&std::fs::read(s)?)
        ));
    }
    rows.sort();
    for r in rows {
        stream.push_str(&r);
        stream.push('\n');
    }
    Ok(hash_bytes(stream.as_bytes()))
}

/// `librarian swift-module` — key a Swift module on the interface its compiler
/// emits.
pub fn run(args: &[String]) -> Result<(), String> {
    let mut sources: Vec<PathBuf> = Vec::new();
    let mut module_name: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut root: Option<PathBuf> = None;
    let mut catalogue: Option<PathBuf> = None;
    let mut fresh = false;
    let mut explain = false;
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
            "--module-name" => {
                module_name = Some(need(i)?.clone());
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

    let module_name = module_name.ok_or("--module-name is required")?;
    if toolchain.is_empty() {
        return Err("declare the compiler after `--`, e.g. `-- swiftc -target …`. \
                    Nothing is read out of the environment, so the toolchain is \
                    a fact in the key"
            .to_string());
    }
    let out = out.unwrap_or_else(|| std::env::temp_dir().join("librarian-swift"));
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let catalogue = catalogue.unwrap_or_else(crate::build::default_catalogue);
    let shelf = crate::catalogue::Catalogue::open(&catalogue);

    let fp = fingerprint(&module_name, &sources).map_err(|e| e.to_string())?;
    println!("module      {module_name}");
    println!("sources     {}", sources.len());
    println!("fingerprint {}", fp.short());

    // The cheap question first. A module whose sources have not moved cannot
    // have a different surface, so there is nothing for the compiler to say.
    if !fresh {
        if let Some(held) = shelf.noted(FINGERPRINTS, &fp) {
            println!("surface     {}  recognised — no compiler run", held.short());
            println!("verdict     RECOGNISED");
            return Ok(());
        }
    }

    let m = emit(&module_name, &sources, &toolchain, &out).map_err(|e| e.to_string())?;
    let k = key(&m, &root, None).map_err(|e| e.to_string())?;

    println!("surface     {}  what dependents can see", m.published.short());
    println!("key         {}", k.short());
    println!("interface   {}", m.interface.display());
    println!("declares    {} public names", m.declarations);
    println!("emitted in  {:.1} ms", m.emit_us as f64 / 1000.0);
    if m.provenance.is_empty() {
        println!("provenance  none lifted — check the header has not changed shape");
    } else {
        for (key_name, value) in &m.provenance {
            println!("lifted      {key_name} = {value}");
        }
    }
    if explain {
        println!("\npublished names");
        for n in m.published_names() {
            println!("  {n}");
        }
    }

    match shelf.note(FINGERPRINTS, &fp, &m.published) {
        Ok(()) => println!("verdict     EMITTED and recorded"),
        // Principle 8: not being able to write the note costs the next run a
        // compiler invocation and nothing else.
        Err(e) => println!("verdict     EMITTED, not recorded: {e}"),
    }
    Ok(())
}

/// The public names an interface declares.
///
/// Deliberately shallow: a `.swiftinterface` holds declarations and no bodies,
/// so the name after the keyword is the whole of it. This is a count and a list
/// for the report — the digest is over the text, so a change this misses still
/// moves the key.
fn declaration_names(interface: &str) -> Vec<String> {
    const INTRODUCES: [&str; 11] = [
        "struct", "class", "enum", "protocol", "extension", "func", "var", "let",
        "typealias", "actor", "init",
    ];
    let mut out = Vec::new();
    for line in interface.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") || t.starts_with("import ") {
            continue;
        }
        let words: Vec<&str> = t
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .collect();
        let Some(at) = words.iter().position(|w| INTRODUCES.contains(w)) else {
            continue;
        };
        if let Some(name) = words.get(at + 1) {
            if !INTRODUCES.contains(name) {
                out.push((*name).to_string());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const IFACE: &str = "\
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

    #[test]
    fn the_rules_are_their_own() {
        // Three routes share one catalogue only because each names its own
        // rules and its own index. Either of these colliding would let one
        // answer for another.
        assert_ne!(RULES, crate::surface::Language::Swift.rules());
        assert_ne!(FINGERPRINTS, crate::surface::FINGERPRINTS);
    }

    #[test]
    fn the_emit_flags_name_a_language_mode() {
        // `-emit-module-interface` refuses without an explicit one, which cost
        // experiment 003 a run to discover.
        assert!(EMIT_FLAGS.contains(&"-language-mode"));
        assert!(EMIT_FLAGS.contains(&"-enable-library-evolution"));
    }

    #[test]
    fn the_declarations_are_read_off_the_interface() {
        let names = declaration_names(IFACE);
        for want in ["Catalogue", "count", "store", "describe"] {
            assert!(names.iter().any(|n| n == want), "{want} missing: {names:?}");
        }
    }

    #[test]
    fn the_header_is_not_a_declaration() {
        let names = declaration_names(IFACE);
        assert!(
            !names.iter().any(|n| n.contains("swift")),
            "a header comment was read as a declaration: {names:?}"
        );
        assert!(
            !names.iter().any(|n| n == "Swift"),
            "an import was read as a declaration: {names:?}"
        );
    }

    #[test]
    fn a_compiler_upgrade_does_not_move_the_published_surface() {
        // The whole reason normalisation runs before the digest. Both version
        // lines have to be lifted, and 6.4.1 emits two.
        let before = normalise::normalise(
            Path::new("x.swiftinterface"),
            IFACE.as_bytes().to_vec(),
        );
        let after = normalise::normalise(
            Path::new("x.swiftinterface"),
            IFACE.replace("6.4.1", "6.5.0").into_bytes(),
        );
        assert_eq!(
            hash_bytes(&before.content),
            hash_bytes(&after.content),
            "a compiler upgrade must not move a module's published surface"
        );
        assert_ne!(
            before.provenance, after.provenance,
            "but the fact must survive, as declared environment"
        );
    }

    #[test]
    fn a_new_public_declaration_does_move_it() {
        let grown = IFACE.replace(
            "public func describe() -> Swift::String",
            "public func describe() -> Swift::String\npublic func clear()",
        );
        let a = normalise::normalise(Path::new("x.swiftinterface"), IFACE.as_bytes().to_vec());
        let b = normalise::normalise(Path::new("x.swiftinterface"), grown.into_bytes());
        assert_ne!(hash_bytes(&a.content), hash_bytes(&b.content));
    }

    #[test]
    fn no_sources_is_a_refusal() {
        let e = emit("Demo", &[], &["swiftc".to_string()], Path::new(".")).unwrap_err();
        assert!(e.to_string().contains("no Swift sources"), "{e}");
    }

    #[test]
    fn no_declared_compiler_is_a_refusal() {
        // Never read out of the environment: the toolchain is a fact in the
        // key, so a missing one is an error rather than a default.
        let e = emit("Demo", &[PathBuf::from("a.swift")], &[], Path::new(".")).unwrap_err();
        assert!(e.to_string().contains("no compiler declared"), "{e}");
    }

    #[test]
    fn a_compiler_that_is_not_there_is_a_refusal_not_a_silent_miss() {
        let e = emit(
            "Demo",
            &[PathBuf::from("a.swift")],
            &["swiftc-that-does-not-exist".to_string()],
            Path::new(std::env::temp_dir().join("librarian-swift-test").to_str().unwrap()),
        )
        .unwrap_err();
        // Either the spawn failed or the compiler did; both are refusals and
        // neither may be reported as "nothing published".
        assert!(!e.to_string().is_empty());
    }
}
