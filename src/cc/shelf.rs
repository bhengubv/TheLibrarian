//! The bytes a shelf of preprocessed includes is written in, and the rule
//! that says whether one read back is still true.
//!
//! G-28 OF THE GAP REGISTER IS WHAT THIS IS FOR. `--share-headers` replays
//! what this compiler preprocessed for the next unit in the SAME run, and the
//! row's complaint was that a second run starts from nothing: the shelf is a
//! `static` in [`crate::cc::pp`] and a process is where it ends. So the shelf
//! is written to a file at the end of a batch and read back at the start of
//! the next one.
//!
//! ## What is in here and what is not
//!
//! THE PRIMITIVES ONLY. This module knows how to put a number, a string, a
//! list and an optional into a byte vector and take them out again; what a
//! shelf entry IS stays in `pp`, beside the types, because an encoder written
//! away from the thing it encodes goes stale the moment a field is added.
//! What stops that going stale silently is [`VERSION`]: a file whose version
//! is not this one is discarded rather than read, so a changed field is a
//! cold start and never a wrong replay.
//!
//! ## Why a hash of every file and not a timestamp
//!
//! A SHELF ENTRY IS A CLAIM ABOUT WHAT A HEADER PREPROCESSES TO, and the
//! claim is false the moment the header changes. Every build system in the
//! world answers that with a modification time, and this tree has a rule
//! against it: `src/identity.rs` exists because a timestamp is a fact about
//! the filesystem and not about the content. A file restored from a backup, a
//! checkout that moved a branch, a clock that went backwards - each gives a
//! timestamp that says "unchanged" about bytes that changed. So every file an
//! entry opened is recorded by the SHA-256 of its bytes, and an entry whose
//! files no longer hash the same is dropped on load.
//!
//! THAT COSTS A READ OF EVERY HEADER, which is the honest price and is still
//! a fraction of preprocessing one: the files are in the operating system's
//! cache, having just been written there by whatever produced the shelf, and
//! hashing a megabyte is microseconds where expanding it is milliseconds.
//! The number is reported rather than claimed - see `pp::load_shelf`.

use std::path::{Path, PathBuf};

/// The format's version, and the whole of the compatibility story.
///
/// A SHELF IS A CACHE AND A CACHE MAY BE THROWN AWAY, which is what makes
/// this enough: a file written by another version is discarded and the units
/// are preprocessed again. Nothing is migrated and nothing is guessed at.
/// Raise it whenever anything `pp` writes into one of these changes shape.
pub const VERSION: u32 = 1;

/// What the file begins with, so that a file which is not one of these is
/// refused before a single length is read out of it.
pub const MAGIC: &[u8; 8] = b"LIBSHELF";

/// Bytes going out.
#[derive(Default)]
pub struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer { bytes: Vec::with_capacity(1 << 20) }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.bytes.push(u8::from(v));
    }

    /// A LENGTH AND EVERY NUMBER ARE LITTLE-ENDIAN AND FIXED WIDTH, which is
    /// the dull choice on purpose: a variable-length integer would save a few
    /// per cent of a file nobody keeps and costs a reader that can disagree
    /// with its writer.
    pub fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u64(&mut self, v: u64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.bytes.extend_from_slice(s.as_bytes());
    }

    pub fn path(&mut self, p: &Path) {
        self.str(&p.to_string_lossy());
    }

    pub fn list<T>(&mut self, items: &[T], mut each: impl FnMut(&mut Writer, &T)) {
        self.u32(items.len() as u32);
        for it in items {
            each(self, it);
        }
    }

    pub fn option<T>(&mut self, item: Option<&T>, mut some: impl FnMut(&mut Writer, &T)) {
        match item {
            None => self.u8(0),
            Some(v) => {
                self.u8(1);
                some(self, v);
            }
        }
    }
}

/// Bytes coming in.
///
/// EVERY READ IS FALLIBLE AND NOTHING IS TRUSTED. This file was written by
/// another process - the same program, normally, and that is an assumption and
/// not a guarantee. A length that runs off the end, a tag that is not a tag,
/// a string that is not UTF-8: each is an error that makes the whole shelf a
/// cold start, which is the one failure mode a cache is allowed.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    pub fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).ok_or("a length past the end of the universe")?;
        if end > self.bytes.len() {
            return Err(format!(
                "wants {n} bytes at {} and the file holds {}",
                self.at,
                self.bytes.len()
            ));
        }
        let s = &self.bytes[self.at..end];
        self.at = end;
        Ok(s)
    }

    pub fn magic(&mut self) -> Result<(), String> {
        if self.take(MAGIC.len())? != MAGIC {
            return Err("not a shelf file".into());
        }
        Ok(())
    }

    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    pub fn bool(&mut self) -> Result<bool, String> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(format!("{other} is not a yes or a no")),
        }
    }

    pub fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn u64(&mut self) -> Result<u64, String> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn str(&mut self) -> Result<String, String> {
        let n = self.u32()? as usize;
        let b = self.take(n)?;
        String::from_utf8(b.to_vec()).map_err(|_| "a string that is not UTF-8".to_string())
    }

    pub fn path(&mut self) -> Result<PathBuf, String> {
        Ok(PathBuf::from(self.str()?))
    }

    pub fn list<T>(
        &mut self,
        mut each: impl FnMut(&mut Reader<'a>) -> Result<T, String>,
    ) -> Result<Vec<T>, String> {
        let n = self.u32()? as usize;
        // A LENGTH IS CHECKED AGAINST WHAT IS LEFT BEFORE IT IS BELIEVED,
        // because `Vec::with_capacity` of a number read out of a file is how a
        // corrupt length becomes an allocation of gigabytes. One byte is the
        // smallest anything here encodes to, so a count larger than the bytes
        // remaining is impossible whatever the element type.
        if n > self.bytes.len() - self.at.min(self.bytes.len()) {
            return Err(format!("a list of {n} in {} bytes", self.bytes.len() - self.at));
        }
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(each(self)?);
        }
        Ok(out)
    }

    pub fn option<T>(
        &mut self,
        mut some: impl FnMut(&mut Reader<'a>) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(some(self)?)),
            other => Err(format!("{other} is not a present or absent")),
        }
    }
}

/// The SHA-256 of a file's bytes, as the hexadecimal this tree writes
/// everywhere else.
///
/// THE SAME DIGEST `src/identity.rs` USES, and for the same reason: a key
/// made of content is a key that is wrong only if the content is.
pub fn digest_of(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).ok()?;
    let mut h = Sha256::new();
    h.update(&bytes);
    Some(format!("{:x}", h.finalize()))
}

/// What a load did, so the build can print it rather than claim it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Loaded {
    /// Entries the file held.
    pub held: usize,
    /// Entries whose files still hash the same, and which are now on the
    /// shelf.
    pub kept: usize,
    /// Entries dropped because a file they read has changed.
    pub stale: usize,
    /// Tokens the kept entries carry.
    pub tokens: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_primitive_comes_back_as_it_went_in() {
        let mut w = Writer::new();
        w.u8(7);
        w.bool(true);
        w.bool(false);
        w.u32(0xdead_beef);
        w.u64(u64::MAX);
        w.str("a header's name");
        w.str("");
        w.path(Path::new("/usr/include/stdio.h"));
        w.list(&[1u32, 2, 3], |w, v| w.u32(*v));
        w.option(Some(&5u32), |w, v| w.u32(*v));
        w.option(None::<&u32>.copied().as_ref(), |w, v| w.u32(*v));
        let bytes = w.into_bytes();

        let mut r = Reader::new(&bytes);
        assert_eq!(r.u8().unwrap(), 7);
        assert!(r.bool().unwrap());
        assert!(!r.bool().unwrap());
        assert_eq!(r.u32().unwrap(), 0xdead_beef);
        assert_eq!(r.u64().unwrap(), u64::MAX);
        assert_eq!(r.str().unwrap(), "a header's name");
        assert_eq!(r.str().unwrap(), "");
        assert_eq!(r.path().unwrap(), PathBuf::from("/usr/include/stdio.h"));
        assert_eq!(r.list(|r| r.u32()).unwrap(), vec![1, 2, 3]);
        assert_eq!(r.option(|r| r.u32()).unwrap(), Some(5));
        assert_eq!(r.option(|r| r.u32()).unwrap(), None);
        assert!(r.done());
    }

    /// A FILE THAT RUNS OUT IS AN ERROR AND NOT A PANIC, which is the whole
    /// point of every read here returning a `Result`: this file came from
    /// another process.
    #[test]
    fn a_truncated_file_is_refused_rather_than_read() {
        let mut w = Writer::new();
        w.str("a long enough string to be cut in half");
        let bytes = w.into_bytes();
        let mut r = Reader::new(&bytes[..10]);
        let why = r.str().expect_err("a cut string cannot be read");
        assert!(why.contains("the file holds"), "{why}");
    }

    /// AND A LENGTH NOBODY COULD HONOUR IS REFUSED BEFORE IT IS ALLOCATED.
    #[test]
    fn a_corrupt_length_does_not_become_an_allocation() {
        let mut w = Writer::new();
        w.u32(u32::MAX);
        let bytes = w.into_bytes();
        let mut r = Reader::new(&bytes);
        let why = r
            .list(|r| r.u32())
            .expect_err("a list of four billion in four bytes cannot be read");
        assert!(why.contains("bytes"), "{why}");
    }

    #[test]
    fn a_file_that_is_not_one_of_these_is_refused_by_its_first_eight_bytes() {
        let mut r = Reader::new(b"not a shelf at all");
        assert!(r.magic().is_err());
        let mut w = Writer::new();
        w.bytes.extend_from_slice(MAGIC);
        let ok = w.into_bytes();
        assert!(Reader::new(&ok).magic().is_ok());
    }

    #[test]
    fn a_digest_is_of_the_content_and_not_of_the_name() {
        let dir = std::env::temp_dir().join(format!("librarian-shelf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.h");
        let b = dir.join("b.h");
        std::fs::write(&a, "#define N 1\n").unwrap();
        std::fs::write(&b, "#define N 1\n").unwrap();
        assert_eq!(digest_of(&a), digest_of(&b));
        std::fs::write(&b, "#define N 2\n").unwrap();
        assert_ne!(digest_of(&a), digest_of(&b));
        assert_eq!(digest_of(&dir.join("nothing.h")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
