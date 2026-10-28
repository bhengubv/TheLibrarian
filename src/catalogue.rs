//! The Catalogue. The thing that remembers.
//!
//! A work identity maps to a manifest; a manifest names output files by path
//! and by the identity of their bytes; those bytes live once in an object
//! store, however many manifests point at them.
//!
//! ```text
//!   <root>/index/<aa>/<rest>     the manifest for one work identity
//!   <root>/objects/<aa>/<rest>   the bytes of one output, stored once
//! ```
//!
//! Both layers are content-addressed, so nothing here reads a clock and
//! nothing is ever overwritten with different bytes under the same name.
//!
//! Manifests are text, deliberately. The Swift module interface is readable
//! and the .NET reference assembly is not, and that difference decided which
//! of the two we could reason about. The same applies to our own records: when
//! something is recalled that should not have been, you read the manifest.
//!
//! Principle 8 governs the failure modes: a missing or unreadable catalogue is
//! a miss, never an error. With nothing on the shelf the behaviour is exactly
//! the status quo, and everything above that is earned.

use std::io;
use std::path::{Path, PathBuf};

use crate::identity::{hash_bytes, Identity};

const MANIFEST_SCHEME: &str = "librarian-manifest-v1";

/// What one piece of remembered work produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Output path relative to the project root, and the identity of its bytes.
    pub outputs: Vec<(String, Identity)>,
}

impl Manifest {
    fn render(&self) -> String {
        let mut entries = self.outputs.clone();
        entries.sort();
        let mut s = String::from(MANIFEST_SCHEME);
        s.push('\n');
        for (path, id) in entries {
            s.push_str(&path);
            s.push('\t');
            s.push_str(id.full());
            s.push('\n');
        }
        s
    }

    fn parse(text: &str) -> Option<Manifest> {
        let mut lines = text.lines();
        if lines.next()? != MANIFEST_SCHEME {
            return None;
        }
        let mut outputs = Vec::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let (path, hex) = line.split_once('\t')?;
            outputs.push((path.to_string(), Identity::from_hex(hex)?));
        }
        Some(Manifest { outputs })
    }
}

pub struct Catalogue {
    root: PathBuf,
}

/// What a lookup found. `Recalled` is the only one that avoids work.
#[derive(Debug, PartialEq, Eq)]
pub enum Recall {
    /// Nothing on the shelf for this identity.
    Unknown,
    /// A manifest exists and every object it names is present.
    Recalled(Manifest),
    /// A manifest exists but an object is missing, so it cannot be honoured.
    /// Treated exactly as a miss. Reported separately because a catalogue that
    /// quietly loses objects is worth noticing.
    Incomplete,
}

impl Catalogue {
    pub fn open(root: impl Into<PathBuf>) -> Catalogue {
        Catalogue { root: root.into() }
    }

    fn sharded(&self, kind: &str, id: &Identity) -> PathBuf {
        let (head, rest) = id.shard();
        self.root.join(kind).join(head).join(rest)
    }

    /// Ask whether this work is already held.
    ///
    /// Never returns an error: an unreadable catalogue is a miss. Principle 8.
    pub fn recall(&self, work: &Identity) -> Recall {
        let Ok(text) = std::fs::read_to_string(self.sharded("index", work)) else {
            return Recall::Unknown;
        };
        let Some(manifest) = Manifest::parse(&text) else {
            return Recall::Incomplete;
        };
        for (_, object) in &manifest.outputs {
            if !self.sharded("objects", object).exists() {
                return Recall::Incomplete;
            }
        }
        Recall::Recalled(manifest)
    }

    /// Put work on the shelf: store each output's bytes, then the manifest.
    ///
    /// Objects are written before the manifest that names them, so a run
    /// interrupted halfway leaves orphaned objects rather than a manifest
    /// pointing at bytes that are not there. Wasteful, never wrong.
    pub fn remember(
        &self,
        work: &Identity,
        base: &Path,
        outputs: &[String],
    ) -> io::Result<Manifest> {
        let mut entries = Vec::with_capacity(outputs.len());
        for rel in outputs {
            let bytes = std::fs::read(base.join(rel))?;
            let object = hash_bytes(&bytes);
            self.write_once(&self.sharded("objects", &object), &bytes)?;
            entries.push((rel.clone(), object));
        }
        let manifest = Manifest { outputs: entries };
        self.write_once(&self.sharded("index", work), manifest.render().as_bytes())?;
        Ok(manifest)
    }

    /// Put a recalled manifest's outputs back on disk. Returns how many files
    /// were written.
    pub fn restore(&self, manifest: &Manifest, base: &Path) -> io::Result<usize> {
        for (rel, object) in &manifest.outputs {
            let bytes = std::fs::read(self.sharded("objects", object))?;
            let target = base.join(rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(target, bytes)?;
        }
        Ok(manifest.outputs.len())
    }

    /// Content-addressed, so identical bytes at the same address are already
    /// correct and rewriting them would only risk tearing a reader's view.
    fn write_once(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if path.exists() {
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let staging = path.with_extension("partial");
        std::fs::write(&staging, bytes)?;
        match std::fs::rename(&staging, path) {
            Ok(()) => Ok(()),
            // Another process won the race and the content is identical.
            Err(_) if path.exists() => {
                let _ = std::fs::remove_file(&staging);
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// Bytes currently held. Principle 9 needs a number, and this is the half
    /// of it we can measure directly.
    pub fn size_on_disk(&self) -> u64 {
        fn walk(dir: &Path) -> u64 {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return 0;
            };
            entries
                .flatten()
                .map(|e| match e.path() {
                    p if p.is_dir() => walk(&p),
                    p => std::fs::metadata(p).map(|m| m.len()).unwrap_or(0),
                })
                .sum()
        }
        walk(&self.root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!("librarian-test-{name}"));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Scratch(p)
        }
        fn file(&self, name: &str, body: &str) -> String {
            std::fs::write(self.0.join(name), body).unwrap();
            name.to_string()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn work(tag: &str) -> Identity {
        hash_bytes(tag.as_bytes())
    }

    #[test]
    fn an_empty_catalogue_is_a_miss_not_an_error() {
        let s = Scratch::new("empty");
        let c = Catalogue::open(s.0.join("catalogue"));
        assert_eq!(c.recall(&work("anything")), Recall::Unknown);
    }

    #[test]
    fn what_is_remembered_is_recalled() {
        let s = Scratch::new("roundtrip");
        let c = Catalogue::open(s.0.join("catalogue"));
        let out = s.file("Library.dll", "pretend bytes");
        let id = work("build-1");

        c.remember(&id, &s.0, &[out.clone()]).unwrap();
        let Recall::Recalled(m) = c.recall(&id) else {
            panic!("should have been recalled");
        };
        assert_eq!(m.outputs.len(), 1);

        std::fs::remove_file(s.0.join(&out)).unwrap();
        assert_eq!(c.restore(&m, &s.0).unwrap(), 1);
        assert_eq!(
            std::fs::read_to_string(s.0.join(&out)).unwrap(),
            "pretend bytes"
        );
    }

    #[test]
    fn identical_outputs_are_stored_once() {
        let s = Scratch::new("dedupe");
        let c = Catalogue::open(s.0.join("catalogue"));
        let a = s.file("a.dll", "same bytes");
        let b = s.file("b.dll", "same bytes");
        c.remember(&work("w1"), &s.0, &[a]).unwrap();
        let before = c.size_on_disk();
        c.remember(&work("w2"), &s.0, &[b]).unwrap();
        let after = c.size_on_disk();
        // The second manifest costs a manifest, not another copy of the bytes.
        assert!(
            after - before < 200,
            "object was stored twice: grew by {}",
            after - before
        );
    }

    #[test]
    fn a_missing_object_is_a_miss_never_a_wrong_answer() {
        let s = Scratch::new("incomplete");
        let c = Catalogue::open(s.0.join("catalogue"));
        let out = s.file("Library.dll", "bytes");
        let id = work("build-2");
        let m = c.remember(&id, &s.0, &[out]).unwrap();

        let (head, rest) = m.outputs[0].1.shard();
        std::fs::remove_file(s.0.join("catalogue").join("objects").join(head).join(rest)).unwrap();

        assert_eq!(c.recall(&id), Recall::Incomplete);
    }

    #[test]
    fn a_corrupt_manifest_is_a_miss_never_a_wrong_answer() {
        let s = Scratch::new("corrupt");
        let c = Catalogue::open(s.0.join("catalogue"));
        let id = work("build-3");
        let (head, rest) = id.shard();
        let p = s.0.join("catalogue").join("index").join(head);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join(rest), "not a manifest").unwrap();
        assert_eq!(c.recall(&id), Recall::Incomplete);
    }

    #[test]
    fn manifests_round_trip_as_text() {
        let m = Manifest {
            outputs: vec![
                ("b.dll".into(), hash_bytes(b"two")),
                ("a.dll".into(), hash_bytes(b"one")),
            ],
        };
        let parsed = Manifest::parse(&m.render()).unwrap();
        let mut expected = m.outputs.clone();
        expected.sort();
        assert_eq!(parsed.outputs, expected);
    }
}
