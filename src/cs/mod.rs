//! A C# compiler.
//!
//! The goal is the same shape as [`crate::cc`] — read real source, emit
//! something a machine runs — and the five parts are written as one flow
//! rather than as stages, because a stage is a place to stop:
//!
//! - [`lex`] turns text into tokens, holding interpolated strings' holes as
//!   source for the parser to re-enter.
//! - [`ast`] and [`parse`] build a tree. `<` is never disambiguated by the
//!   lexer, so the parser speculates and backtracks.
//! - [`meta`] reads reference assemblies and writes a PE file: ECMA-335
//!   tables, blobs and signatures. The one part this project already half
//!   owned, because identity reads reference assemblies to key an assembly.
//! - [`bind`] resolves names to symbols and gives every expression a type.
//!   This is the bulk of C#, and it is where a subset compiler stops being a
//!   toy.
//! - [`cil`] emits the instruction stream and hands it to [`meta`].
//!
//! What it does NOT do is written in each module rather than hidden: no LINQ
//! QUERY syntax (`from x in xs select x`), though the extension methods it
//! desugars to are emitted; no selector-taking LINQ method, because
//! inferring a selector's result type means binding a lambda before its
//! target exists; and the preprocessor is skipped rather than evaluated.
//! Those are named limits, not silence.

pub mod ast;
pub mod bind;
pub mod cil;
pub mod driver;
pub mod lex;
pub mod meta;
pub mod parse;
