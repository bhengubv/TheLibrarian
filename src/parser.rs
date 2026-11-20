//! Parser — tokens in, a syntax tree out.
//!
//! ## One class, because the hand-off does not vary
//!
//! Every language hands its binder the same thing: a tree of what the program
//! SAYS, with no name resolved and no type decided. The grammars have nothing
//! in common and the trees have different node sets, and neither of those
//! changes the kind of hand-off - which is the axis this chain groups by.
//!
//! The distinction worth holding on to is between what a parse KNOWS and what
//! it does not. A parser can say "this is a call of something named `f` with
//! two arguments". It cannot say which `f`, or whether two arguments is
//! right, or what the result's type is. Everything in that second list is the
//! layer above.
//!
//! ## C is the language where that line is not where you would put it
//!
//! `cc::parse` resolves types as it goes, because C's grammar cannot be parsed
//! without them: `(a) * b` is a multiplication or a cast depending on whether
//! `a` names a type, and nothing short of a symbol table answers that. So the
//! C family's parse and bind are FUSED, and that is recorded in the register
//! rather than pretended away - a chain that claimed a clean boundary where
//! the language does not have one would be a map of a different compiler.
//!
//! ## What is real here
//!
//! `cc::parse` for C, `cxx::parse` for C++, `cs::parse` for C#.

/// One kind of hand-off at the parsing layer.
pub trait Parses {
    fn produces(&self) -> &'static str;
    fn hands_on_to(&self) -> &'static str;
    fn parses_today(&self) -> bool;
}

/// A tree of what the program says, with nothing resolved.
pub struct SyntaxTree;

impl Parses for SyntaxTree {
    fn produces(&self) -> &'static str {
        "a syntax tree, with no name resolved and no type decided"
    }
    fn hands_on_to(&self) -> &'static str {
        "the Binder"
    }
    fn parses_today(&self) -> bool {
        true
    }
}

pub struct Stage {
    pub produces: &'static str,
    pub hands_on_to: &'static str,
    pub languages: &'static [&'static str],
    pub implementation: &'static str,
    pub implemented: bool,
    /// WHICH LANGUAGES OF `languages` THIS IS ACTUALLY WRITTEN FOR.
    ///
    /// The row's `languages` is the scope of the hand-off - who shares this
    /// step - and it was being read as a claim about what is done. It is not
    /// the same list, and until this field existed nothing could tell them
    /// apart: one boolean turned ten languages' worth of scope into the word
    /// "ours" on screen for three languages' worth of code.
    pub ours_for: &'static [&'static str],
    /// How much of the step is ours, with the gap named. Same three-way answer
    /// `crate::linker::PROTOCOLS` carries, for the same reason.
    pub done: crate::linker::Done,
    /// Languages where this layer is not separable from the one above it, and
    /// why. An empty list would be a claim, so it is a field rather than a
    /// comment.
    pub fused_with_the_binder: &'static [&'static str],
    pub why_fused: &'static str,
}

/// THE ONE HAND-OFF AT THIS LAYER, DECLARED.
pub const STAGES: &[Stage] = &[Stage {
    produces: "a syntax tree, with no name resolved and no type decided",
    hands_on_to: "the Binder",
    languages: &[
        "c", "c++", "c#", "rust", "kotlin", "python", "java", "swift", "arkts", "go",
    ],
    ours_for: &[
        "c", "c++", "c#", "java", "kotlin", "go", "rust", "swift", "arkts",
        "python",
    ],
    done: crate::linker::Done::Ours,
    implementation: "cc::parse for C, cxx::parse for C++, cs::parse for C#, \
and a reader per language in crate::{java, kotlin, go, rust, swift, arkts, \
python} for the other seven",
    implemented: true,
    fused_with_the_binder: &["c", "c++"],
    why_fused: "C's grammar cannot be parsed without a symbol table: `(a) * b` \
is a multiplication or a cast depending on whether `a` names a type, and \
nothing but resolution answers that. So the C family resolves as it parses and \
there is no point between the two to hand anything on. C++ inherits it and \
adds more - `a<b>(c)` is a call of a template or two comparisons on the same \
grounds",
}];

pub fn all() -> Vec<Box<dyn Parses>> {
    vec![Box::new(SyntaxTree)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_class_because_the_handoff_does_not_vary() {
        assert_eq!(STAGES.len(), 1, "one hand-off at this layer");
        assert_eq!(all().len(), STAGES.len());
        let s = &STAGES[0];
        assert_eq!(SyntaxTree.produces(), s.produces);
        assert_eq!(SyntaxTree.hands_on_to(), s.hands_on_to);
        assert_eq!(SyntaxTree.parses_today(), s.implemented);
        assert_eq!(s.languages.len(), 10, "every language is parsed");
    }

    #[test]
    fn the_languages_that_cannot_separate_this_layer_are_named() {
        // A CHAIN THAT CLAIMS A BOUNDARY THE LANGUAGE DOES NOT HAVE IS A MAP
        // OF A DIFFERENT COMPILER. C's parse and bind are one pass here
        // because C's grammar requires it, and that is a fact about C rather
        // than a shortcut taken in this tree - so it is declared, with the
        // reason, and the reason has to mention the construct.
        let s = &STAGES[0];
        assert!(
            !s.fused_with_the_binder.is_empty(),
            "if no language fused these two, this field would be the claim - \
and C does"
        );
        for l in s.fused_with_the_binder {
            assert!(
                s.languages.contains(l),
                "{l} is fused with the binder and is not in the language list"
            );
        }
        assert!(
            s.why_fused.contains("cast"),
            "the reason must name the construct, or it is an assertion: {}",
            s.why_fused
        );
    }
}
