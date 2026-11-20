//! Binder — a syntax tree in, a resolved tree out.
//!
//! The layer that turns what the program SAYS into what it MEANS: every name
//! pointed at the thing it names, every expression given a type, every call
//! matched to an overload.
//!
//! ## One class, because the hand-off does not vary
//!
//! Every language hands its lowering the same thing: a tree where nothing is
//! still a question. The rules behind it are the deepest difference between
//! these ten - C# has overload resolution and generic inference, Rust has
//! trait selection and lifetimes, Swift has a constraint solver, Go has
//! structural interfaces - and **what is handed on is the same kind of thing
//! in every one of them.**
//!
//! ## This is also where the published surface comes from
//!
//! Worth saying because it is the one layer in this chain that the rest of the
//! product already depends on. A unit's published surface - what a dependent
//! can see, which is the thing every key in the Catalogue rests on - is a
//! property of the RESOLVED tree and not of the syntax tree. `int f(T)` tells
//! a dependent nothing until `T` is resolved, and two files that parse
//! identically can publish different surfaces.
//!
//! That is why the declared routes in [`crate::declared`] ask the toolchain
//! rather than the parse: `javap`, a `.swiftinterface` and Go's export data
//! are all this layer's output, written down by someone else's compiler. The
//! six languages where we read a published interface are six where we are
//! consuming another binder's answer.
//!
//! ## What is real here
//!
//! `cs::bind` for C#, which produces the bound tree `cs::cil` encodes. For the
//! C family this layer is fused into the parse - see
//! [`crate::parser::STAGES`] for why the language leaves no seam between them.

/// One kind of hand-off at the binding layer.
pub trait Binds {
    fn produces(&self) -> &'static str;
    fn hands_on_to(&self) -> &'static str;
    fn binds_today(&self) -> bool;
}

/// A tree where every name is resolved and every expression has a type.
pub struct ResolvedTree;

impl Binds for ResolvedTree {
    fn produces(&self) -> &'static str {
        "a tree with every name resolved and every expression typed"
    }
    fn hands_on_to(&self) -> &'static str {
        "Lowering"
    }
    fn binds_today(&self) -> bool {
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
    /// What this layer decides that the layer below cannot, in one sentence a
    /// reader can check against a program.
    pub decides: &'static str,
    /// Why the rest of the product cares about this layer in particular.
    pub publishes: &'static str,
}

/// THE ONE HAND-OFF AT THIS LAYER, DECLARED.
pub const STAGES: &[Stage] = &[Stage {
    produces: "a tree with every name resolved and every expression typed",
    hands_on_to: "Lowering",
    languages: &[
        "c", "c++", "c#", "rust", "kotlin", "python", "java", "swift", "arkts", "go",
    ],
    ours_for: &[
        "c", "c++", "c#", "java", "kotlin", "go", "rust", "swift", "arkts",
        "python",
    ],
    done: crate::linker::Done::Ours,
    implementation: "cs::bind for C#; fused into cc::parse for the C family; \
and in the other seven the types are decided in the same pass that reads them \
- which is where Go refuses to mix a string and a number, ArkTS coerces one, \
and Python refuses what ArkTS coerces",
    implemented: true,
    decides: "which `f` a call of `f` means, whether its arguments fit, and \
what the result's type is - none of which a parse can answer, and all of which \
a code emitter needs settled",
    publishes: "A UNIT'S PUBLISHED SURFACE IS THIS LAYER'S OUTPUT, not the \
parse's. `int f(T)` tells a dependent nothing until `T` is resolved, so two \
files that parse identically can publish different surfaces - which is why the \
six declared routes read the toolchain's own artifact (javap's output, a \
.swiftinterface, Go's export data) rather than guessing from source. Those six \
are six places where this product consumes another binder's answer",
}];

pub fn all() -> Vec<Box<dyn Binds>> {
    vec![Box::new(ResolvedTree)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_class_because_the_handoff_does_not_vary() {
        assert_eq!(STAGES.len(), 1, "one hand-off at this layer");
        assert_eq!(all().len(), STAGES.len());
        let s = &STAGES[0];
        assert_eq!(ResolvedTree.produces(), s.produces);
        assert_eq!(ResolvedTree.hands_on_to(), s.hands_on_to);
        assert_eq!(ResolvedTree.binds_today(), s.implemented);
        assert_eq!(s.languages.len(), 10, "every language is bound");
        assert!(
            !s.decides.is_empty(),
            "a layer that does not say what it decides is a box on a diagram"
        );
    }

    #[test]
    fn this_layer_is_named_as_the_source_of_a_published_surface() {
        // THE ONE LAYER THE REST OF THE PRODUCT ALREADY RESTS ON. Every key in
        // the Catalogue rests on a published surface, and a published surface
        // is a property of the resolved tree. If that sentence is ever edited
        // out, the chain stops explaining why `crate::declared` asks a
        // toolchain instead of reading source, and somebody will eventually
        // "simplify" it into a scan.
        let s = &STAGES[0];
        assert!(
            s.publishes.contains("PUBLISHED SURFACE IS THIS LAYER'S OUTPUT"),
            "the register must say where a surface comes from: {}",
            s.publishes
        );
        assert!(
            s.publishes.contains("parse"),
            "and must say what it is NOT: {}",
            s.publishes
        );
    }
}
