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

//! WHAT IT READS AND WHAT IT EMITS, which are now the same number for a reason
//! rather than by accident: **44 of libuv's 62 units parse, and all 44 compile
//! to object files.** Sixteen of the rest open another platform's headers -
//! `mach/mach.h`, `FindDirectory.h`, `kvm.h` - one reads a `uv_loop_s` member
//! that exists only where the poll backend is used, and one calls
//! `setproctitle`, which nothing on this machine declares. `cc` compiles that
//! last one with a warning, under the implicit-declaration rule C89 had and C99
//! removed; this compiler refuses it, which is a deliberate difference and the
//! only unit where the two disagree about whether the program is valid.
//!
//! The four that used to parse and not compile were all ONE gap - a struct
//! passed or returned by value - and `x86::classify` closes it with System V's
//! eightbyte classification. `uv_buf_init` returns a struct and
//! `buf = uv_buf_init(...)` assigns the result, which is why those four were
//! `uv-common.c`, `fs.c`, `stream.c` and `udp.c` rather than an exotic corner.
//!
//! THE ABI IS CHECKED AGAINST `cc`, NOT AGAINST ITSELF. The caller's plan and
//! the callee's plan come from one function precisely so they cannot disagree,
//! which is exactly what would make a shared mistake invisible: both sides
//! would put the struct in the same wrong place and every test would pass. So
//! `check.sh`'s `cross` cases compile one half of a call with each compiler and
//! link them, in both directions.
//!
//! Those two numbers were also the same once before, and that time the reason
//! was a harness defect rather than a property of the compiler: `sweep-obj.sh`
//! was running `-fsyntax-only`, so it reported the parse rate twice and "the
//! back end adds no failures of its own" was never measured. It has a
//! self-check now - it refuses to report a rate if no object file was written -
//! and the 44 above is that harness compiling.
//!
//! A SECOND DECLARATION IS NOW CHECKED AGAINST THE FIRST, which 032's M5
//! found missing: `long uv_run(uv_loop_t*, uv_run_mode);` followed by a
//! definition returning `int` was silently accepted, with the definition's own
//! signature governing the code. `Types::compatible` implements C11 6.2.7, and
//! the hard half is what it must still ALLOW - `int f()` then `int f(int)`,
//! `extern int a[]` completed by `int a[4]`, `void g(int a[10])` against
//! `void g(int *a)` - because rejecting correct C is worse than the gap was.
//!
//! One difference remains and is deliberate: this compiler drops type
//! qualifiers, so `const char *` against `char *` is accepted where a real
//! compiler rejects it. Qualifiers would have to be carried in the type system
//! before that could be caught, and nothing else needs them yet.

pub mod ast;
pub mod driver;
pub mod lex;
pub mod parse;
pub mod publish;
pub mod pp;
pub mod x86;
