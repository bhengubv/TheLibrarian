//! The published surface of a C++ unit, handed to the C compiler's own
//! closure.
//!
//! [`crate::cc::publish`] already answers the hard half: given a table of
//! declarations and the identifiers a unit writes, which declarations does
//! this unit actually DEPEND on, closed transitively, and what is the digest
//! of those. None of that is specific to C, so none of it is written twice.
//!
//! What is specific to C++ is the ROW. The C parser publishes a resolved type
//! and renders it; this front end cannot, for the reason
//! [`super::ast::SurfaceRow`] gives, so it publishes a digest of the
//! declaration's tokens instead. The closure does not care which of the two it
//! is looking at.

use crate::cc::ast::{DeclRow, RowKind, Unit, VOID};

/// Hex digits are letters, and `cc::publish` reads identifiers back OUT of a
/// row's rendering to close the use set. A rendering spelled in hex therefore
/// contributes words like `ad`, `beef` and `face` to the seed, and any
/// declaration answering to one of those joins every closure that touches this
/// row.
///
/// That is wasted rebuilds rather than wrong answers, and it is also entirely
/// avoidable: the same bytes written in decimal contain no letters at all, so
/// there is nothing for the word splitter to find.
fn letterless(hex: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for chunk in hex.as_bytes().chunks(16) {
        let text = std::str::from_utf8(chunk).unwrap_or("0");
        parts.push(u64::from_str_radix(text, 16).unwrap_or(0).to_string());
    }
    parts.join(".")
}

/// Copy what the C++ parse published into the lowered unit, so that
/// `cc::publish::compute_with` can close over it.
///
/// Called AFTER lowering rather than before, because lowering adds mentions of
/// its own: a call it resolved to a mangled symbol is a dependence on the
/// declaration that symbol came from, and it appears in no token of the source.
pub fn attach(parsed: &super::ast::Unit, unit: &mut Unit) {
    unit.mentions.extend(parsed.mentions.iter().cloned());
    unit.mentions.sort();
    unit.mentions.dedup();
    unit.anon += parsed.anon;
    for row in &parsed.surface {
        unit.decls.push(DeclRow {
            names: row.names.clone(),
            // Nothing reads these three: `rendered` is set, so the row renders
            // itself and the type is never consulted. They are filled in
            // honestly rather than left to a default that would look like a
            // claim about the declaration.
            ty: VOID,
            kind: RowKind::Object,
            storage: "",
            is_typedef: false,
            is_unit: row.is_unit,
            // A C++ row's digest already covers the declaration's whole token
            // range, bodies included, so there is no separate body to attach.
            body: None,
            body_mentions: row.mentions.clone(),
            rendered: Some(letterless(&row.digest)),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rendering_carries_no_letters_for_the_word_splitter_to_find() {
        let hex = "deadbeefcafef00d0123456789abcdef\
                   deadbeefcafef00d0123456789abcdef";
        let out = letterless(hex);
        assert!(
            !out.chars().any(|c| c.is_ascii_alphabetic()),
            "a hex rendering would seed the closure with words: {out}"
        );
    }

    #[test]
    fn two_different_digests_render_differently() {
        let a = letterless(&"0".repeat(63).to_string());
        let b = letterless(&format!("{}1", "0".repeat(63)));
        assert_ne!(a, b, "the rendering has to keep the digest's whole value");
    }
}
