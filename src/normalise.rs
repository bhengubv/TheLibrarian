//! Lifting provenance out of content.
//!
//! Twice, in two unrelated toolchains, embedded provenance was the thing
//! standing between us and a usable identity:
//!
//! - SourceLink stamps the commit hash into a .NET assembly's
//!   `AssemblyInformationalVersion`, which lands in the reference assembly. A
//!   replay of real history reported that *nothing* was ever invisible, which
//!   was an artifact of the stamp and not a fact about the code.
//! - A Swift module interface carries `// swift-compiler-version:` in its
//!   header. Upgrade the compiler and every interface on earth changes.
//!
//! Neither is a bug. Both facts are real and both can affect the result. The
//! mistake is *where they live*. Inside the bytes they are invisible, they
//! defeat recognition silently, and you cannot tell a real change from a stamp.
//! Lifted out, they become declared environment: explicit, comparable, and part
//! of the identity on purpose.
//!
//! So normalisation never discards a fact. It moves it.

/// Content with its provenance separated out.
pub struct Normalised {
    /// The bytes to hash as content.
    pub content: Vec<u8>,
    /// Facts removed from those bytes, to be declared as environment instead.
    /// Sorted, so the same artifact always reports them the same way.
    pub provenance: Vec<(String, String)>,
}

impl Normalised {
    fn untouched(content: Vec<u8>) -> Self {
        Normalised {
            content,
            provenance: Vec::new(),
        }
    }
}

/// Separate provenance from content, choosing the rule by file extension.
///
/// An unknown kind is returned untouched. That is the safe direction: we hash
/// more than we need to, recognise less than we could, and never serve
/// something stale because we threw away a fact that mattered.
pub fn normalise(path: &std::path::Path, bytes: Vec<u8>) -> Normalised {
    match path.extension().and_then(|e| e.to_str()) {
        Some("swiftinterface") => swift_interface(bytes),
        Some("pkgdef") => go_export(bytes),
        _ => Normalised::untouched(bytes),
    }
}

/// Go's export data — the `__.PKGDEF` member of the archive `go list -export`
/// names. Two ASCII header lines, then binary.
///
/// This is the artifact that made Go's route sound.
/// [051](../experiments/051-the-inlining-class/RESULT.md) measured both of the
/// alternatives missing a change: `go doc -all` prints no bodies, and the text
/// scanner decides by VISIBILITY, which cannot work in a language where
/// inlining is transitive — a private helper reached through an exported
/// inlinable function is inlined into the dependent, and the dependent's
/// answer went from 7 to 34 while the scanner held.
///
/// Two facts about the run have to come out, and they are LIFTED rather than
/// dropped, so that a compiler upgrade is visible in the key and absent from
/// the surface:
///
///   * `go object windows amd64 go1.27.3 GOAMD64=v1 X:...` — the compiler,
///     its target and its experiments.
///   * `build id "..."` — a hash over the build inputs, which include the
///     things being lifted. Leaving it in makes the surface a function of its
///     own provenance.
///
/// The source path is NOT lifted. `-trimpath`, which this route passes and
/// which 043 already established for Go's determinism gate, reduces it to
/// `probe/a/a.go` — module-relative, and which files a package is made of is
/// part of what the package is.
///
/// Operating on bytes rather than text is the point: everything after the
/// second line is the compiler's binary encoding, and `String::from_utf8`
/// would refuse the whole artifact.
fn go_export(bytes: Vec<u8>) -> Normalised {
    const LIFT: [(&[u8], &str); 2] = [
        (b"go object ", "object-header"),
        (b"build id ", "build-id"),
    ];

    let mut rest = bytes.as_slice();
    let mut provenance = Vec::new();
    // Only leading lines, and only in order. A `build id` further in is
    // content: this walks the header and stops at the first line that is not
    // one of these, rather than searching the binary for a pattern that
    // could occur inside it.
    loop {
        let Some(nl) = rest.iter().position(|b| *b == b'\n') else {
            break;
        };
        let line = &rest[..nl];
        let Some((prefix, key)) = LIFT
            .iter()
            .find(|(p, _)| line.starts_with(p))
            .map(|(p, k)| (*p, *k))
        else {
            break;
        };
        let value = String::from_utf8_lossy(&line[prefix.len()..])
            .trim()
            .trim_matches('"')
            .to_string();
        provenance.push((format!("go.{key}"), value));
        rest = &rest[nl + 1..];
    }

    provenance.sort();
    Normalised {
        content: rest.to_vec(),
        provenance,
    }
}

/// A Swift module interface is text, and its provenance is in comment lines at
/// the top. Being text is what makes this tractable - the equivalent for a .NET
/// reference assembly means parsing metadata, which is why that one is handled
/// at the build invocation instead, for now.
fn swift_interface(bytes: Vec<u8>) -> Normalised {
    let Ok(text) = String::from_utf8(bytes) else {
        return Normalised::untouched(Vec::new());
    };

    const LIFT: [&str; 3] = [
        "// swift-compiler-version:",
        "// swift-interface-format-version:",
        // Swift's own name for this line says it is ignorable, and it carries
        // `-interface-compiler-version 6.4.1`. Keeping it in the content put
        // the compiler's version back into the bytes through a second door,
        // which is the defect this module exists to stop — found by emitting a
        // real interface rather than by reading the one quoted in experiment
        // 003, whose header had three lines where 6.4.1 emits four.
        "// swift-module-flags-ignorable:",
    ];
    // `// swift-module-flags:` is deliberately NOT lifted. It holds the
    // target, the language mode and library-evolution — facts that change what
    // the module IS rather than facts about the run that produced it.

    let mut content = String::with_capacity(text.len());
    let mut provenance = Vec::new();

    for line in text.lines() {
        match LIFT.iter().find(|p| line.starts_with(**p)) {
            Some(prefix) => {
                let key = prefix.trim_start_matches("// ").trim_end_matches(':');
                let value = line[prefix.len()..].trim().to_string();
                provenance.push((format!("swift.{key}"), value));
            }
            None => {
                content.push_str(line);
                content.push('\n');
            }
        }
    }

    provenance.sort();
    Normalised {
        content: content.into_bytes(),
        provenance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The header as Swift 6.4.1 actually emits it — four lines, not three.
    /// Taken from a real `-emit-module-interface` run rather than retyped,
    /// because the fixture in experiment 003 was missing the fourth and the
    /// test over it passed while the real artifact would have failed.
    const IFACE: &str = "\
// swift-interface-format-version: 1.0
// swift-compiler-version: Swift version 6.4.1 (swift-6.4.1-RELEASE)
// swift-module-flags: -target x86_64-unknown-windows-msvc -disable-objc-interop -enable-library-evolution -language-mode 5 -module-name Demo
// swift-module-flags-ignorable:  -formal-cxx-interoperability-mode=off -interface-compiler-version 6.4.1
public struct Catalogue {
  public init()
}
";

    #[test]
    fn compiler_version_is_lifted_not_dropped() {
        let n = normalise(Path::new("Demo.swiftinterface"), IFACE.as_bytes().to_vec());
        let text = String::from_utf8(n.content.clone()).unwrap();
        assert!(!text.contains("6.4.1"), "version still in content");
        assert!(
            n.provenance
                .iter()
                .any(|(k, v)| k == "swift.swift-compiler-version" && v.contains("6.4.1")),
            "version was discarded instead of lifted: {:?}",
            n.provenance
        );
    }

    #[test]
    fn a_compiler_upgrade_leaves_content_identical() {
        let upgraded = IFACE.replace("6.4.1", "6.5.0");
        let a = normalise(Path::new("x.swiftinterface"), IFACE.as_bytes().to_vec());
        let b = normalise(Path::new("x.swiftinterface"), upgraded.into_bytes());
        assert_eq!(a.content, b.content, "content should be unaffected");
        assert_ne!(a.provenance, b.provenance, "but the fact must survive");
    }

    #[test]
    fn a_real_declaration_change_still_changes_content() {
        let changed = IFACE.replace("public init()", "public init()\n  public func clear()");
        let a = normalise(Path::new("x.swiftinterface"), IFACE.as_bytes().to_vec());
        let b = normalise(Path::new("x.swiftinterface"), changed.into_bytes());
        assert_ne!(a.content, b.content);
    }

    #[test]
    fn the_version_does_not_survive_in_a_second_line() {
        // The whole header, as emitted. No part of the content may hold the
        // compiler's version, by any route.
        let n = normalise(Path::new("Demo.swiftinterface"), IFACE.as_bytes().to_vec());
        let text = String::from_utf8(n.content).unwrap();
        assert!(
            !text.contains("6.4.1"),
            "the version is still in the content:\n{text}"
        );
    }

    #[test]
    fn the_flags_that_change_what_a_module_is_stay_in_the_content() {
        // `-enable-library-evolution` decides what the interface even contains.
        // Lifting it would make two genuinely different modules hash alike.
        let n = normalise(Path::new("Demo.swiftinterface"), IFACE.as_bytes().to_vec());
        let text = String::from_utf8(n.content).unwrap();
        assert!(text.contains("-enable-library-evolution"), "{text}");
    }

    #[test]
    fn unknown_kinds_are_untouched() {
        let raw = b"\x00\x01binary".to_vec();
        let n = normalise(Path::new("Library.dll"), raw.clone());
        assert_eq!(n.content, raw);
        assert!(n.provenance.is_empty());
    }
}
