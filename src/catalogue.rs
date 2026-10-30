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

const MANIFEST_SCHEME: &str = "librarian-manifest-v2";
/// The first scheme, which recorded outputs but could not say which of them was
/// the interface. Still read, so a catalogue filled before Citations existed
/// stays useful for work nothing cites.
const MANIFEST_SCHEME_V1: &str = "librarian-manifest-v1";
/// A recorded list of names. See [`Catalogue::note_list`].
const LIST_SCHEME: &str = "librarian-list-v1";

/// What one piece of remembered work produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Output path relative to the project root, and the identity of its bytes.
    pub outputs: Vec<(String, Identity)>,
    /// Which of those outputs is the interface — what dependents can see.
    ///
    /// `None` means this work published no interface, either because the
    /// toolchain produced none or because the manifest predates the question.
    /// Dependents must not be recognised against a `None`: being keyed on a
    /// dependency we cannot describe is being keyed on nothing.
    pub interface: Option<Identity>,
}

impl Manifest {
    /// Lines are labelled for the same reason the identity stream is: an
    /// unlabelled field is a field that can be mistaken for another one, and a
    /// manifest is read exactly when something has already gone wrong.
    fn render(&self) -> String {
        let mut entries = self.outputs.clone();
        entries.sort();
        let mut s = String::from(MANIFEST_SCHEME);
        s.push('\n');
        if let Some(interface) = &self.interface {
            s.push_str("interface\t");
            s.push_str(interface.full());
            s.push('\n');
        }
        for (path, id) in entries {
            s.push_str("output\t");
            s.push_str(&path);
            s.push('\t');
            s.push_str(id.full());
            s.push('\n');
        }
        s
    }

    fn parse(text: &str) -> Option<Manifest> {
        let mut lines = text.lines();
        match lines.next()? {
            MANIFEST_SCHEME => {}
            MANIFEST_SCHEME_V1 => return Self::parse_v1(lines),
            _ => return None,
        }
        let mut outputs = Vec::new();
        let mut interface = None;
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let (label, rest) = line.split_once('\t')?;
            match label {
                "interface" => interface = Some(Identity::from_hex(rest)?),
                "output" => {
                    let (path, hex) = rest.split_once('\t')?;
                    outputs.push((path.to_string(), Identity::from_hex(hex)?));
                }
                // An unknown label means a newer writer recorded something this
                // reader does not understand. Refusing is a miss; guessing
                // would be a wrong answer.
                _ => return None,
            }
        }
        Some(Manifest {
            outputs,
            interface,
        })
    }

    fn parse_v1<'a>(lines: impl Iterator<Item = &'a str>) -> Option<Manifest> {
        let mut outputs = Vec::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let (path, hex) = line.split_once('\t')?;
            outputs.push((path.to_string(), Identity::from_hex(hex)?));
        }
        Some(Manifest {
            outputs,
            interface: None,
        })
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
    ///
    /// `interface` names which of `outputs` is the interface artifact. The
    /// interface identity is therefore the identity of that output's bytes and
    /// not a second, separately computed thing — one fact, recorded once, so
    /// the two can never disagree.
    pub fn remember(
        &self,
        work: &Identity,
        base: &Path,
        outputs: &[String],
        interface: Option<&str>,
    ) -> io::Result<Manifest> {
        let mut entries = Vec::with_capacity(outputs.len());
        for rel in outputs {
            let bytes = std::fs::read(base.join(rel))?;
            let object = hash_bytes(&bytes);
            self.write_once(&self.sharded("objects", &object), &bytes)?;
            entries.push((rel.clone(), object));
        }
        let manifest = Manifest {
            interface: interface.and_then(|want| {
                entries
                    .iter()
                    .find(|(rel, _)| rel == want)
                    .map(|(_, id)| id.clone())
            }),
            outputs: entries,
        };
        self.write_once(&self.sharded("index", work), manifest.render().as_bytes())?;
        Ok(manifest)
    }

    /// Remember that one identity was derived from another.
    ///
    /// For when computing a key is itself expensive. A C translation unit's
    /// declaration-level key costs a compiler process to derive, but it is a
    /// deterministic function of the bytes it was derived from — so a cheap
    /// fingerprint of those bytes can stand in for the question, and the
    /// compiler is only asked when the bytes actually change.
    ///
    /// `kind` separates one index from another; nothing stops two from sharing
    /// a fingerprint space, and a collision between unrelated questions would
    /// be a wrong answer rather than a slow one.
    pub fn note(&self, kind: &str, from: &Identity, to: &Identity) -> io::Result<()> {
        self.write_once(&self.sharded(kind, from), to.full().as_bytes())
    }

    /// What was derived from this fingerprint last time, if anything.
    ///
    /// Never an error: an unreadable note is a miss, and a miss costs the
    /// derivation we were trying to avoid. Principle 8.
    pub fn noted(&self, kind: &str, from: &Identity) -> Option<Identity> {
        let text = std::fs::read_to_string(self.sharded(kind, from)).ok()?;
        Identity::from_hex(&text)
    }

    /// Remember a list of names against an identity.
    ///
    /// Added for one job: a unit's fingerprint should cover the headers that
    /// unit actually reads, not every header in the tree. Experiment 019
    /// measured the difference — 47% of a replay's wall time went on commits
    /// where a header nothing read had moved — and to compute a narrow
    /// fingerprint you have to know the closure *before* you ask the compiler,
    /// which means it has to have been written down.
    ///
    /// Text and labelled, like [`Manifest`], and for the same reason: this is
    /// read exactly when something has already been recognised that should not
    /// have been.
    pub fn note_list(&self, kind: &str, from: &Identity, items: &[String]) -> io::Result<()> {
        let mut s = String::from(LIST_SCHEME);
        s.push('\n');
        for item in items {
            // A name with a tab or a newline in it would make the record
            // ambiguous on the way back, and an ambiguous record is a wrong
            // answer rather than a miss.
            if item.contains('\t') || item.contains('\n') {
                return Err(io::Error::other(format!(
                    "{item:?} cannot be recorded: a name holding a tab or a \
                     newline could not be read back unambiguously"
                )));
            }
            s.push_str("item\t");
            s.push_str(item);
            s.push('\n');
        }
        // Not write_once: this address is a unit's name, which does not change
        // when its contents do, so the list under it legitimately changes when
        // a unit starts or stops including something.
        let path = self.sharded(kind, from);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let staging = path.with_extension("partial");
        std::fs::write(&staging, s.as_bytes())?;
        std::fs::rename(&staging, &path)
    }

    /// The list recorded against this identity, if any.
    ///
    /// Never an error, and an unreadable or unknown record is `None` rather
    /// than an empty list. The difference matters: an empty list would be read
    /// as "this unit reads no headers", which is a fingerprint covering
    /// nothing, which would recognise everything.
    pub fn noted_list(&self, kind: &str, from: &Identity) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(self.sharded(kind, from)).ok()?;
        let mut lines = text.lines();
        if lines.next()? != LIST_SCHEME {
            return None;
        }
        let mut items = Vec::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let (label, rest) = line.split_once('\t')?;
            if label != "item" {
                return None;
            }
            items.push(rest.to_string());
        }
        Some(items)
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

    /// How many distinct pieces of work are held, and how many stored objects
    /// they share between them.
    ///
    /// The other half of principle 9: bytes alone cannot say whether a shelf is
    /// expensive, because the question is bytes *per work remembered*, and a
    /// store where many manifests point at few objects is one that is paying
    /// for itself.
    pub fn held(&self) -> (usize, usize) {
        fn count(dir: &Path) -> usize {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return 0;
            };
            entries
                .flatten()
                .map(|e| match e.path() {
                    p if p.is_dir() => count(&p),
                    // Staging files are not yet anything; counting them would
                    // report a shelf that is fuller than it is.
                    p if p.extension().map(|x| x == "partial").unwrap_or(false) => 0,
                    _ => 1,
                })
                .sum()
        }
        (
            count(&self.root.join("index")),
            count(&self.root.join("objects")),
        )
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

        c.remember(&id, &s.0, &[out.clone()], None).unwrap();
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
        c.remember(&work("w1"), &s.0, &[a], None).unwrap();
        let before = c.size_on_disk();
        c.remember(&work("w2"), &s.0, &[b], None).unwrap();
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
        let m = c.remember(&id, &s.0, &[out], None).unwrap();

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
            interface: Some(hash_bytes(b"one")),
        };
        let parsed = Manifest::parse(&m.render()).unwrap();
        let mut expected = m.outputs.clone();
        expected.sort();
        assert_eq!(parsed.outputs, expected);
        assert_eq!(parsed.interface, m.interface);
    }

    #[test]
    fn the_interface_is_the_identity_of_the_named_output() {
        let s = Scratch::new("interface");
        let c = Catalogue::open(s.0.join("catalogue"));
        let implementation = s.file("Library.dll", "everything");
        let interface = s.file("ref.dll", "only what is visible");

        let m = c
            .remember(
                &work("build-iface"),
                &s.0,
                &[implementation, interface.clone()],
                Some(&interface),
            )
            .unwrap();

        assert_eq!(
            m.interface,
            Some(hash_bytes(b"only what is visible")),
            "the interface identity must be the interface output's own bytes"
        );
    }

    #[test]
    fn an_interface_that_was_not_produced_is_recorded_as_absent() {
        let s = Scratch::new("no-interface");
        let c = Catalogue::open(s.0.join("catalogue"));
        let out = s.file("App.dll", "bytes");
        // Naming an output that is not there must not invent an identity.
        let m = c
            .remember(&work("build-none"), &s.0, &[out], Some("ref/App.dll"))
            .unwrap();
        assert_eq!(m.interface, None);
    }

    #[test]
    fn a_manifest_written_before_citations_existed_still_reads() {
        let v1 = format!(
            "{}\nLibrary.dll\t{}\n",
            MANIFEST_SCHEME_V1,
            hash_bytes(b"bytes").full()
        );
        let m = Manifest::parse(&v1).expect("v1 must still parse");
        assert_eq!(m.outputs.len(), 1);
        assert_eq!(
            m.interface, None,
            "an older manifest cannot claim to know an interface"
        );
    }

    #[test]
    fn the_shelf_counts_what_it_holds_and_what_is_shared() {
        // Principle 9 asks for bytes *per work remembered*, so this count sits
        // directly under a kill criterion's verdict.
        let s = Scratch::new("held");
        let c = Catalogue::open(s.0.join("catalogue"));
        assert_eq!(c.held(), (0, 0), "an empty shelf holds nothing");

        let a = s.file("a.dll", "same bytes");
        let b = s.file("b.dll", "same bytes");
        c.remember(&work("w1"), &s.0, &[a], None).unwrap();
        c.remember(&work("w2"), &s.0, &[b], None).unwrap();

        // Two works, one object: the two outputs are byte-identical, and a
        // store where many manifests point at few objects is one that is paying
        // for itself.
        assert_eq!(c.held(), (2, 1));
    }

    #[test]
    fn a_staged_write_is_not_yet_held() {
        let s = Scratch::new("staging");
        let root = s.0.join("catalogue");
        let c = Catalogue::open(&root);
        let out = s.file("Library.dll", "bytes");
        c.remember(&work("w1"), &s.0, &[out], None).unwrap();

        // An interrupted write leaves a .partial behind. Counting it would
        // report a fuller shelf than exists, and inflate the cost per work.
        let dir = root.join("objects");
        let shard = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        std::fs::write(shard.join("abc.partial"), "half a write").unwrap();

        assert_eq!(c.held(), (1, 1), "staging files are not objects");
    }

    #[test]
    fn a_note_is_recalled() {
        let s = Scratch::new("note");
        let c = Catalogue::open(&s.0);
        let from = work("cheap-fingerprint");
        let to = work("expensive-key");
        c.note("unit-fingerprints", &from, &to).unwrap();
        assert_eq!(c.noted("unit-fingerprints", &from), Some(to));
    }

    #[test]
    fn an_unknown_note_is_a_miss_not_an_error() {
        let s = Scratch::new("note-miss");
        let c = Catalogue::open(&s.0);
        assert_eq!(c.noted("unit-fingerprints", &work("never-seen")), None);
    }

    #[test]
    fn notes_of_different_kinds_do_not_collide() {
        // Two indexes sharing a fingerprint space would answer each other's
        // questions, which is a wrong answer rather than a slow one.
        let s = Scratch::new("note-kinds");
        let c = Catalogue::open(&s.0);
        let from = work("same-fingerprint");
        c.note("unit-fingerprints", &from, &work("one")).unwrap();
        c.note("other-index", &from, &work("two")).unwrap();
        assert_eq!(c.noted("unit-fingerprints", &from), Some(work("one")));
        assert_eq!(c.noted("other-index", &from), Some(work("two")));
    }

    #[test]
    fn a_corrupt_note_is_a_miss_never_a_wrong_answer() {
        let s = Scratch::new("note-corrupt");
        let c = Catalogue::open(&s.0);
        let from = work("fingerprint");
        c.note("unit-fingerprints", &from, &work("key")).unwrap();
        let (head, rest) = from.shard();
        std::fs::write(s.0.join("unit-fingerprints").join(head).join(rest), "not a digest")
            .unwrap();
        assert_eq!(c.noted("unit-fingerprints", &from), None);
    }

    #[test]
    fn a_list_round_trips() {
        let s = Scratch::new("list");
        let c = Catalogue::open(&s.0);
        let from = work("unit-name");
        let items = vec!["src/a.c".to_string(), "include/b.h".to_string()];
        c.note_list("closures", &from, &items).unwrap();
        assert_eq!(c.noted_list("closures", &from), Some(items));
    }

    #[test]
    fn an_unrecorded_list_is_none_and_not_an_empty_list() {
        // The difference is the whole safety of a narrow fingerprint. An empty
        // list reads as "this unit depends on no headers", and a fingerprint
        // over nothing recognises everything.
        let s = Scratch::new("list-miss");
        let c = Catalogue::open(&s.0);
        assert_eq!(c.noted_list("closures", &work("never-seen")), None);
    }

    #[test]
    fn an_empty_list_is_still_distinguishable_from_no_list() {
        let s = Scratch::new("list-empty");
        let c = Catalogue::open(&s.0);
        let from = work("reads-nothing");
        c.note_list("closures", &from, &[]).unwrap();
        assert_eq!(c.noted_list("closures", &from), Some(vec![]));
    }

    #[test]
    fn a_list_can_be_replaced_because_a_units_includes_change() {
        // Unlike a manifest, this address is a unit's name rather than its
        // content, so the list under it must be allowed to move.
        let s = Scratch::new("list-replace");
        let c = Catalogue::open(&s.0);
        let from = work("unit-name");
        c.note_list("closures", &from, &["a.h".to_string()]).unwrap();
        c.note_list("closures", &from, &["a.h".to_string(), "b.h".to_string()])
            .unwrap();
        assert_eq!(
            c.noted_list("closures", &from),
            Some(vec!["a.h".to_string(), "b.h".to_string()])
        );
    }

    #[test]
    fn a_corrupt_list_is_a_miss_never_a_wrong_answer() {
        let s = Scratch::new("list-corrupt");
        let c = Catalogue::open(&s.0);
        let from = work("unit-name");
        c.note_list("closures", &from, &["a.h".to_string()]).unwrap();
        let (head, rest) = from.shard();
        std::fs::write(s.0.join("closures").join(head).join(rest), "not a list").unwrap();
        assert_eq!(c.noted_list("closures", &from), None);
    }

    #[test]
    fn a_name_that_could_not_be_read_back_is_refused() {
        let s = Scratch::new("list-ambiguous");
        let c = Catalogue::open(&s.0);
        assert!(c
            .note_list("closures", &work("u"), &["has\ttab".to_string()])
            .is_err());
    }

    #[test]
    fn a_label_this_reader_does_not_know_is_a_miss() {
        let text = format!(
            "{}\nprovenance\tsomething-new\noutput\ta.dll\t{}\n",
            MANIFEST_SCHEME,
            hash_bytes(b"x").full()
        );
        assert_eq!(Manifest::parse(&text), None);
    }
}
