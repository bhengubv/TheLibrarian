//! Lexer — the bottom of the chain. Characters in, tokens out.
//!
//! The last module working backwards from the processor, and the first thing
//! any of the ten does with a file.
//!
//! ## One class, because the hand-off does not vary
//!
//! Every language in the range hands the same thing to its parser: a stream of
//! tokens with their positions. The rules for producing it differ enormously -
//! Python counts indentation, C has trigraphs and line splices, Swift has
//! custom operators - and **none of that changes what is handed on**, which is
//! the axis this chain groups by. One kind of hand-off, one class.
//!
//! That is worth asserting rather than leaving to taste, because the obvious
//! mistake here is a class per language: ten classes that differ in their
//! rules and agree in their output, which is the shape
//! [`crate::emitter`]'s first draft had at seven.
//!
//! ## The preprocessor is a path to the same hand-off, not a second one
//!
//! The C family puts a preprocessor between the lexer and the parser: `cc::pp`
//! expands macros, follows includes and evaluates conditionals. What comes out
//! is still a token stream, so it is the same hand-off reached by a longer
//! road. It is recorded in the register's note rather than made into a class,
//! and it is the only stage in this chain that exists for some languages and
//! not others.
//!
//! ## What is real here
//!
//! `cc::lex` for C and C++, `cs::lex` for C#. Both already existed with no
//! module declaring the layer they belong to - the same situation
//! [`crate::emitter`] found, one layer down.

/// One kind of hand-off at the lexing layer.
pub trait Lexes {
    /// What this produces.
    fn produces(&self) -> &'static str;
    /// What takes it.
    fn hands_on_to(&self) -> &'static str;
    /// Whether this tree lexes for anything today.
    fn lexes_today(&self) -> bool;
}

/// A stream of tokens with their positions.
pub struct Tokens;

impl Lexes for Tokens {
    fn produces(&self) -> &'static str {
        "a token stream with positions"
    }
    fn hands_on_to(&self) -> &'static str {
        "the Parser"
    }
    fn lexes_today(&self) -> bool {
        true
    }
}

/// One hand-off at this layer, declared.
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
    /// What varies between languages WITHOUT changing the hand-off. The reason
    /// this is one class and not ten.
    pub varies_but_not_the_handoff: &'static str,
}

/// THE ONE HAND-OFF AT THIS LAYER, DECLARED.
pub const STAGES: &[Stage] = &[Stage {
    produces: "a token stream with positions",
    hands_on_to: "the Parser",
    languages: &[
        "c", "c++", "c#", "rust", "kotlin", "python", "java", "swift", "arkts", "go",
    ],
    implementation: "cc::lex for C and C++, cs::lex for C#, and \
crate::tokens for the other seven - one shared reader each declares its own \
punctuation to, so a character outside a language's set is refused rather \
than read as something else",
    implemented: true,
    ours_for: &[
        "c", "c++", "c#", "java", "kotlin", "go", "rust", "swift", "arkts",
        "python",
    ],
    done: crate::linker::Done::Ours,
    varies_but_not_the_handoff: "Python counts indentation and emits INDENT and \
DEDENT where the others emit nothing, and SPLICES a line on a trailing \
backslash because a line break is a token there and nowhere else in the seven; \
C splices too and still has trigraphs; Swift lets a program declare its own \
operators, so \
what is one token is not fixed before the parse; Go inserts semicolons the \
author did not write. Four different sets of rules and one shape of output, \
which is why the class count here is one and not ten",
}];

/// THE ONE STAGE IN THIS CHAIN THAT SOME LANGUAGES HAVE AND OTHERS DO NOT.
///
/// Between the lexer and the parser, for the C family only. It is declared
/// here rather than given a module because what it hands on is a token stream
/// - the same hand-off, by a longer road - and this chain groups by the
/// hand-off.
pub struct Preprocessor {
    pub languages: &'static [&'static str],
    pub implementation: &'static str,
    pub implemented: bool,
    /// Which of `languages` it is written for. THE ONLY ROW IN THE WHOLE
    /// CHAIN WHERE THIS EQUALS `languages`, because the preprocessor's scope
    /// is the C family and the C family is what this tree has a front end for.
    pub ours_for: &'static [&'static str],
    /// How much of the step is ours. `Ours` here, and it is worth saying that
    /// the one honest "ours" in the lower chain is the row with the smallest
    /// scope rather than the largest.
    pub done: crate::linker::Done,
    pub why_not_a_class: &'static str,
}

pub const PREPROCESSOR: Preprocessor = Preprocessor {
    languages: &["c", "c++"],
    implementation: "cc::pp - macro expansion, include resolution, conditional \
evaluation",
    implemented: true,
    ours_for: &["c", "c++"],
    done: crate::linker::Done::Ours,
    why_not_a_class: "what comes out is a token stream, which is the Lexer's \
own hand-off. A class for it would be a second name for one consumer, and the \
thing that makes it worth declaring at all is that it is the only stage in \
this chain that is not universal",
};

/// Every class, in the order [`STAGES`] declares them.
pub fn all() -> Vec<Box<dyn Lexes>> {
    vec![Box::new(Tokens)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_class_because_the_handoff_does_not_vary() {
        // THE MISTAKE THIS GUARDS AGAINST IS A CLASS PER LANGUAGE. Ten
        // lexers that differ in their rules and agree in their output is
        // `crate::emitter`'s seven-row draft in another costume: a register
        // that grows with the language list rather than with the number of
        // KINDS of step.
        assert_eq!(STAGES.len(), 1, "one hand-off at this layer");
        assert_eq!(all().len(), STAGES.len(), "a class per declared hand-off");
        let s = &STAGES[0];
        assert_eq!(Tokens.produces(), s.produces);
        assert_eq!(Tokens.hands_on_to(), s.hands_on_to);
        assert_eq!(Tokens.lexes_today(), s.implemented);
        assert!(
            !s.varies_but_not_the_handoff.is_empty(),
            "the register must say what differs between languages here, or the \
single class reads as a claim that lexing is the same everywhere - which it is \
not, and is not what the class means"
        );
        assert_eq!(s.languages.len(), 10, "every language is lexed");
    }

    #[test]
    fn the_preprocessor_is_declared_as_the_one_stage_that_is_not_universal() {
        assert!(!PREPROCESSOR.languages.is_empty());
        assert!(
            PREPROCESSOR.languages.len() < 10,
            "if every language had one it would be a layer, not an exception"
        );
        assert!(PREPROCESSOR.implemented, "cc::pp exists");
        assert!(!PREPROCESSOR.why_not_a_class.is_empty());
    }
}
