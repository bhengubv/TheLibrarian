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
        _ => Normalised::untouched(bytes),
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

    const LIFT: [&str; 2] = [
        "// swift-compiler-version:",
        "// swift-interface-format-version:",
    ];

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

    const IFACE: &str = "\
// swift-interface-format-version: 1.0
// swift-compiler-version: Swift version 6.4.1 (swift-6.4.1-RELEASE)
// swift-module-flags: -target x86_64-unknown-windows-msvc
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
    fn unknown_kinds_are_untouched() {
        let raw = b"\x00\x01binary".to_vec();
        let n = normalise(Path::new("Library.dll"), raw.clone());
        assert_eq!(n.content, raw);
        assert!(n.provenance.is_empty());
    }
}
