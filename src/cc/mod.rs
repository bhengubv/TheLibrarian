//! The C compiler.
//!
//! Not a wrapper around one. Thirty-one experiments in this repository measured
//! content identity by driving `clang` as a process, and
//! [030](../../experiments/030-publish-cost/RESULT.md) measured what that
//! costs: a separate tool parses the unit a SECOND time, and that second parse
//! alone is 78-94% of the whole compile. The only way out measured so far is to
//! be inside the compiler - and the shortest way to be inside a compiler is to
//! be one.
//!
//! The pipeline, each stage a module:
//!
//!   lex      text        -> preprocessing tokens
//!   pp       pp-tokens   -> pp-tokens, with directives executed
//!   parse    pp-tokens   -> a typed tree, with layouts and conversions
//!   x86      typed tree  -> x86-64 System V assembly
//!   publish  typed tree  -> the published surface and the key
//!
//! `publish` hangs off the same tree as `x86` rather than after it, which is
//! the whole point: `--publish` adds a walk, not a parse. There is no separate
//! `sema` module - the parser types as it goes, because C's grammar needs the
//! type of every name to parse the next declaration anyway.
//!
//! There is no intermediate form, and that is a decision rather than an
//! omission: an IR earns its keep when there are optimisation passes to run
//! over it or several targets to lower to, and this compiler has neither yet.
//!
//! The assembler and the linker stay separate programs, as they are for gcc and
//! for clang's own driver. Emitting assembly is where a compiler's own work
//! ends; shelling out to `as` is not the thing 030 measured the cost of,
//! because it is not a second parse of the same source.
//!
//! WHAT IDENTITY GETS OUT OF THIS, which is the reason it lives in this crate:
//! one parse produces both the object and the key. `librarian cc -c -o x.o
//! --publish x.rows` is one process, one preprocessing run, one parse, and two
//! outputs.
//! [031](../../experiments/031-clang-plugin/RESULT.md) proved that possible as
//! a clang plugin at 8-13% of a compile. Here there is no plugin and no host to
//! export symbols, because the walk and the codegen read the same tree.

//! WHAT IT READS TODAY: 44 of libuv's 62 units, which is every one of them that
//! can compile on Linux at all. Of the other 18, sixteen open another
//! platform's headers - `mach/mach.h`, `FindDirectory.h`, `kvm.h` - one reads a
//! `uv_loop_s` member that exists only where the poll backend is used, and one
//! calls `setproctitle`, which nothing on this machine declares. `cc` compiles
//! that last one with a warning, under the implicit-declaration rule C89 had
//! and C99 removed; this compiler refuses it. That is a deliberate difference
//! and it is the only unit where the two disagree about whether the program is
//! valid.
//!
//! WHAT IT DOES NOT CHECK, found by 032's M5 and written down rather than
//! left to be rediscovered: a definition is not checked against an earlier
//! declaration of the same name. `long uv_run(uv_loop_t*, uv_run_mode);`
//! followed by a definition returning `int` is a diagnostic in every real
//! compiler and is silently accepted here, with the definition's own signature
//! governing the code. It is a wrong program accepted rather than a right one
//! miscompiled, which is the less bad of the two - but it is why M5 moved no
//! object and therefore proved nothing, and a compiler that does not compare a
//! prototype against its definition is not type-checking C.
//!
//! The fix is not free: `extern int a[];` completed later by `int a[10];` is
//! legal and renders differently, as does a function declared without a
//! prototype and later defined with one. Getting those wrong would reject
//! correct code, so this waits for the rules to be written out properly rather
//! than being bolted on from the render comparison that is already here.

pub mod ast;
pub mod driver;
pub mod lex;
pub mod parse;
pub mod publish;
pub mod pp;
pub mod x86;
