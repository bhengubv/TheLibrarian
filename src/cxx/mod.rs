//! The C++ compiler.
//!
//! IT LOWERS TO THE C COMPILER'S TREE RATHER THAN HAVING A BACK END OF ITS
//! OWN. [`crate::cc::x86`] is three thousand lines of System V: the eightbyte
//! classification that decides how a struct is passed, a register save area
//! for varargs, GOT-aware addressing, a stack kept 16-byte aligned at every
//! call. That code builds libuv and its archive passes libuv's own test suite
//! at the same numbers gcc gets. Writing a second one would be the worst
//! trade available here.
//!
//! So this is a FRONT END. It produces a [`crate::cc::ast::Unit`] - the same
//! typed tree the C parser produces - and hands it to the same code generator.
//! `cc/mod.rs` says an intermediate form earns its keep once there are
//! several front ends to lower from; this is that second front end, and the C
//! tree is that form.
//!
//! WHAT THAT COSTS, AND WHY IT IS STILL RIGHT. The C tree cannot say
//! `const`, cannot say `T&`, and has no notion of a class. None of those
//! survive to code generation in any compiler:
//!
//!   - `const` decides overload resolution and the mangled name, and then it
//!     is gone. It lives in this module's own type system and nowhere else.
//!   - a reference IS a pointer once the front end has decided where the
//!     automatic dereferences go.
//!   - a member function IS a free function whose first parameter is `this`,
//!     and a virtual call IS a load from a table and an indirect call -
//!     machinery `cc::x86::call` already has, including the fix it records for
//!     an indirect callee being clobbered by its own arguments.
//!
//! The pipeline:
//!
//!   cc::lex    text        -> tokens, in the C++ dialect
//!   cc::pp     tokens      -> tokens, with directives executed
//!   parse      tokens      -> a typed C++ tree, with classes and templates
//!   mangle     a decl      -> its Itanium ABI symbol name
//!   lower      C++ tree    -> a cc::ast::Unit
//!   cc::x86    that unit   -> x86-64 System V assembly
//!
//! THE ITANIUM ABI IS MATCHED RATHER THAN INVENTED. A C++ compiler whose
//! `std::string` is not the system one cannot include `<string>`, and a
//! compiler that cannot include `<string>` compiles a C++-shaped language
//! rather than C++. So the mangling is the real one, the vtable layout is the
//! real one, and the output links against the real libstdc++.

pub mod ast;
pub mod body;
pub mod exprs;
pub mod driver;
pub mod lower;
pub mod mangle;
pub mod parse;
pub mod publish;
pub mod ty;
