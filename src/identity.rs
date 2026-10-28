//! Identity by content.
//!
//! Principle 3: work is recognised by what it is, never by when it happened.
//! Nothing in this file reads a clock.
//!
//! An identity is a hash over a canonical, ordered, labelled stream. Labels and
//! ordering matter: without them, two different sets of facts could serialise
//! to the same bytes, and a collision here is not a performance problem, it is
//! principle 7 failing silently.
//!
//! The stream carries five kinds of fact:
//!
//! - **command** - what will be run
//! - **input** - the normalised content of each thing it reads, by path
//! - **cite** - each work this work depends on, keyed by the *interface* that
//!   work publishes rather than by its artifacts
//! - **environment** - declared facts about the world that affect the result,
//!   including the toolchain's own version
//! - **machine** - the Description of the hardware this targets
//!
//! `cite` is deliberately a kind of its own rather than an input with a made-up
//! path. It is the one field whose value is not the content of a file on disk,
//! and conflating the two would make the stream unreadable at exactly the
//! moment you need to read it: when something propagated that should not have.
//!
//! Provenance lives in `environment`, never inside an input's content. That is
//! the whole lesson of experiments 002 and 003: when a commit hash or a
//! compiler version is smuggled into an artifact's bytes, every identity
//! changes on every build and nothing is ever recognised. Normalisation lifts
//! those facts out of the bytes and states them here, where they are explicit
//! and comparable.

use std::path::Path;

use sha2::{Digest, Sha256};

const SCHEME: &str = "librarian-identity-v1";

/// A content identity. Comparing two of these answers "is this the same work?"
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Identity(String);

impl Identity {
    /// The full hex digest.
    pub fn full(&self) -> &str {
        &self.0
    }

    /// Enough to read in a table. Never used for comparison.
    pub fn short(&self) -> &str {
        &self.0[..12]
    }

    /// Where this lands in a two-level object store.
    pub fn shard(&self) -> (&str, &str) {
        self.0.split_at(2)
    }

    /// Rebuild an identity from a stored digest.
    pub fn from_hex(s: &str) -> Option<Identity> {
        let s = s.trim();
        if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            Some(Identity(s.to_ascii_lowercase()))
        } else {
            None
        }
    }
}

impl std::fmt::Display for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Hash raw bytes. Used for stored objects, where the bytes are the thing.
pub fn hash_bytes(bytes: &[u8]) -> Identity {
    let mut h = Sha256::new();
    h.update(bytes);
    Identity(format!("{:x}", h.finalize()))
}

/// Hash a file's bytes as they are, with no normalisation.
pub fn hash_file(path: &Path) -> std::io::Result<Identity> {
    Ok(hash_bytes(&std::fs::read(path)?))
}

/// Builds the identity of a unit of work.
///
/// Inputs and environment are sorted before hashing, so the order in which
/// facts are discovered cannot change the answer.
pub struct Work {
    command: String,
    inputs: Vec<(String, Identity)>,
    cites: Vec<(String, Identity)>,
    environment: Vec<(String, String)>,
    machine: Option<Identity>,
}

impl Work {
    pub fn new(command: impl Into<String>) -> Self {
        Work {
            command: command.into(),
            inputs: Vec::new(),
            cites: Vec::new(),
            environment: Vec::new(),
            machine: None,
        }
    }

    /// An input this work reads, named by a path relative to the project root.
    /// The path is part of the identity: the same bytes at a different path are
    /// different work.
    pub fn input(&mut self, rel_path: impl Into<String>, content: Identity) -> &mut Self {
        self.inputs.push((rel_path.into(), content));
        self
    }

    /// A work this work depends on, keyed by the interface that work publishes.
    ///
    /// The interface and not the artifact, and that choice is the whole point.
    /// A dependency whose method bodies were rewritten publishes the same
    /// interface, so this work's identity does not move and the rebuild stops
    /// at the boundary. A dependency whose public surface changed publishes a
    /// different interface, so it does move and the change propagates — which
    /// is the half that must never be lost.
    pub fn cites(&mut self, name: impl Into<String>, interface: Identity) -> &mut Self {
        self.cites.push((name.into(), interface));
        self
    }

    /// A declared fact about the world. Toolchain versions, flags, and any
    /// provenance normalisation lifted out of an input belong here.
    pub fn environment(&mut self, key: impl Into<String>, value: impl Into<String>) -> &mut Self {
        self.environment.push((key.into(), value.into()));
        self
    }

    /// The machine this work targets, as Assessments measured it.
    ///
    /// A result produced for one machine state is not valid for another, so the
    /// Description belongs in the key. Absent until Assessments has been run,
    /// and recorded as absent rather than silently omitted.
    pub fn machine(&mut self, description: Identity) -> &mut Self {
        self.machine = Some(description);
        self
    }

    /// The canonical stream. Exposed because an identity nobody can inspect is
    /// an identity nobody can debug - and when something propagates that should
    /// not have, this is the first thing to read.
    pub fn canonical(&self) -> String {
        let mut inputs = self.inputs.clone();
        inputs.sort();
        let mut cites = self.cites.clone();
        cites.sort();
        let mut environment = self.environment.clone();
        environment.sort();

        let mut s = String::with_capacity(256);
        s.push_str(SCHEME);
        s.push('\n');
        s.push_str("command\t");
        s.push_str(&self.command);
        s.push('\n');
        for (path, content) in &inputs {
            s.push_str("input\t");
            s.push_str(path);
            s.push('\t');
            s.push_str(content.full());
            s.push('\n');
        }
        for (name, interface) in &cites {
            s.push_str("cite\t");
            s.push_str(name);
            s.push('\t');
            s.push_str(interface.full());
            s.push('\n');
        }
        for (key, value) in &environment {
            s.push_str("env\t");
            s.push_str(key);
            s.push('\t');
            s.push_str(value);
            s.push('\n');
        }
        match &self.machine {
            Some(m) => {
                s.push_str("machine\t");
                s.push_str(m.full());
                s.push('\n');
            }
            None => s.push_str("machine\tunmeasured\n"),
        }
        s
    }

    pub fn identity(&self) -> Identity {
        hash_bytes(self.canonical().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work() -> Work {
        let mut w = Work::new("build");
        w.input("b.cs", hash_bytes(b"two"));
        w.input("a.cs", hash_bytes(b"one"));
        w.environment("toolchain", "10.0.401");
        w
    }

    #[test]
    fn order_does_not_change_identity() {
        let mut other = Work::new("build");
        other.environment("toolchain", "10.0.401");
        other.input("a.cs", hash_bytes(b"one"));
        other.input("b.cs", hash_bytes(b"two"));
        assert_eq!(work().identity(), other.identity());
    }

    #[test]
    fn content_changes_identity() {
        let mut changed = Work::new("build");
        changed.input("a.cs", hash_bytes(b"ONE"));
        changed.input("b.cs", hash_bytes(b"two"));
        changed.environment("toolchain", "10.0.401");
        assert_ne!(work().identity(), changed.identity());
    }

    #[test]
    fn path_is_part_of_identity() {
        let mut moved = Work::new("build");
        moved.input("a.cs", hash_bytes(b"one"));
        moved.input("c.cs", hash_bytes(b"two"));
        moved.environment("toolchain", "10.0.401");
        assert_ne!(work().identity(), moved.identity());
    }

    #[test]
    fn toolchain_version_changes_identity() {
        let mut upgraded = Work::new("build");
        upgraded.input("a.cs", hash_bytes(b"one"));
        upgraded.input("b.cs", hash_bytes(b"two"));
        upgraded.environment("toolchain", "10.0.402");
        assert_ne!(work().identity(), upgraded.identity());
    }

    #[test]
    fn machine_is_part_of_identity() {
        let mut measured = Work::new("build");
        measured.input("a.cs", hash_bytes(b"one"));
        measured.input("b.cs", hash_bytes(b"two"));
        measured.environment("toolchain", "10.0.401");
        measured.machine(hash_bytes(b"uncapped"));
        assert_ne!(work().identity(), measured.identity());
    }

    #[test]
    fn citing_a_work_is_part_of_identity() {
        let mut dependent = work();
        dependent.cites("Library", hash_bytes(b"interface-v1"));
        assert_ne!(work().identity(), dependent.identity());
    }

    #[test]
    fn a_changed_interface_propagates() {
        let mut before = work();
        before.cites("Library", hash_bytes(b"interface-v1"));
        let mut after = work();
        after.cites("Library", hash_bytes(b"interface-v2"));
        assert_ne!(
            before.identity(),
            after.identity(),
            "a dependency's new public surface must reach its dependents"
        );
    }

    #[test]
    fn the_order_citations_are_discovered_in_does_not_matter() {
        let mut a = work();
        a.cites("Core", hash_bytes(b"core"));
        a.cites("Util", hash_bytes(b"util"));
        let mut b = work();
        b.cites("Util", hash_bytes(b"util"));
        b.cites("Core", hash_bytes(b"core"));
        assert_eq!(a.identity(), b.identity());
    }

    #[test]
    fn a_citation_is_not_an_input_with_the_same_name() {
        let mut cited = Work::new("build");
        cited.cites("Library", hash_bytes(b"iface"));
        let mut read = Work::new("build");
        read.input("Library", hash_bytes(b"iface"));
        assert_ne!(cited.identity(), read.identity());
    }

    #[test]
    fn labels_prevent_field_confusion() {
        // Without labels, an input named "x" with content "y" and an
        // environment entry "x=y" could serialise identically.
        let mut a = Work::new("build");
        a.input("x", hash_bytes(b"y"));
        let mut b = Work::new("build");
        b.environment("x", hash_bytes(b"y").full());
        assert_ne!(a.identity(), b.identity());
    }
}
