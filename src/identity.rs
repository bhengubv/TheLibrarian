//! Identity by content.
//!
//! Principle 3: work is recognised by what it is, never by when it happened.
//! This is the smallest possible expression of that - the substance of a file,
//! reduced to something comparable, with no reference to any clock.

use std::path::PathBuf;

use sha2::{Digest, Sha256};

/// A content identity. Short enough to read in a table, long enough that two
/// different files colliding is not a thing that happens.
#[derive(Clone, PartialEq, Eq)]
pub struct Identity(String);

impl Identity {
    pub fn short(&self) -> &str {
        &self.0[..12]
    }
}

impl std::fmt::Display for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn hash_file(path: PathBuf) -> Option<Identity> {
    let bytes = std::fs::read(path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Some(Identity(format!("{:x}", hasher.finalize())))
}
