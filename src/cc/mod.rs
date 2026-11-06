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
//! to object files** - and the 35 of them that libuv's Linux build actually
//! uses link into a working library, which is the claim that matters and is
//! further down this page.** Sixteen of the rest open another platform's headers -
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
//! IT BUILDS LIBUV, AND LIBUV'S OWN TEST SUITE AGREES. Compiling every unit
//! is not the same claim as producing a library that works, and the gap
//! between the two was where the real defects were. All 35 units that libuv's
//! cmake lists for Linux compile, link into a `libuv.a`, and that archive
//! passes libuv's own suite: **426 passed, 57 failed, 1 timed out - the same
//! three numbers gcc's build of the same 35 units gets on this machine, with
//! no test failing under one and passing under the other.**
//!
//! The 57 are this machine's floor, not a result: the suite's test list
//! declares every test on every platform, so the Windows and macOS ones fail
//! identically under both libraries, and `tty` has no terminal to open in a
//! non-interactive shell. The comparison is the measurement - a bare pass
//! count would mean nothing - and it is why gcc's build is run first, every
//! time, from the same test objects with only the library swapped. That also
//! makes every call into the library a gcc caller against a librarian callee,
//! which is the cross-ABI check of the `cross` cases at library scale.
//!
//! Getting there took three defects that 317 control cases had no reason to
//! find, and each one was silent rather than a refusal:
//!
//!   - AN ARRAY SIZED BY ITS INITIALISER was never completed, so
//!     `static const char fmt[] = "%u.%u.%u.%u"` emitted ONE byte and
//!     `inet_ntop4` formatted through `"%"`. `uv_inet_ntop` returned ENOSPC
//!     for every address and 191 of libuv's tests failed - everything that
//!     formats, binds or connects. See `parse::complete_array`.
//!   - `__attribute__((packed))` WAS INVISIBLE, because glibc's `cdefs.h`
//!     deletes every attribute unless `__GNUC__` or `__clang__` is defined,
//!     on the stated grounds that none of its own uses matter. One does:
//!     `bits/epoll.h` packs `struct epoll_event`, which came out 16 bytes
//!     with `data` at offset 8 where the kernel writes 12 with `data` at 4.
//!     Every epoll event was read shifted by four bytes. See
//!     `parse::attributes`, and `pp::define_builtins` for why `__GNUC__` is
//!     now defined and `__GNUC_MINOR__` deliberately is not.
//!   - THE ADDRESS OF AN EXTERNAL SYMBOL used a RIP-relative `lea`, which
//!     cannot name something the dynamic linker owns: `uv_pipe_getsockname`
//!     passes `getsockname` itself, and the link failed outright on a PIE.
//!     That one was loud, and only because PIE is the default here.
//!
//! WHICH UNIT CARRIES A DEFECT IS A MEASUREMENT, NOT A DEDUCTION. The epoll
//! layout was found by linking an archive of gcc's 35 objects with exactly
//! ONE of librarian's swapped in, 35 times: `linux.o` failed and the other
//! 34 passed, which named the unit before any theory about what the assertion
//! meant. `experiments/033-libuv-built-and-tested/bisect.sh` is that script.
//!
//! THE DELIBERATE DIFFERENCES FROM `cc`, all of them silent-by-omission risks
//! that are written down here rather than left to be rediscovered:
//!
//!   - TYPE QUALIFIERS ARE DROPPED, so `const char *` against `char *` is
//!     accepted where a real compiler rejects it.
//!   - `long double` IS `double` - 8 bytes where the ABI says 16. Nothing in
//!     libuv uses one, but gcc's `max_align_t` is built out of
//!     `__alignof__(long double)`, so it is 8-aligned here and 16 there.
//!     A struct holding a `long double` has the wrong layout, and that is a
//!     real ABI divergence rather than a missing feature.
//!   - `__attribute__((mode))`, `vector_size`, `transparent_union`,
//!     `may_alias` and `ext_vector_type` are REFUSED BY NAME. They change a
//!     type, and dropping one silently is the defect that cost the epoll
//!     layout - so the compiler stops instead. Everything else gcc accepts
//!     there affects diagnostics or optimisation and is dropped.
//!   - IMPLICIT FUNCTION DECLARATIONS are refused, which C99 removed and
//!     `cc` still accepts with a warning. It is the only unit of libuv where
//!     the two disagree about whether the program is valid.
//!   - `va_arg` OF A STRUCT, and a struct as an inline-assembly operand, are
//!     refused by name. Neither appears in libuv.
//!   - THE C11 ATOMIC FENCES - `__c11_atomic_thread_fence` and
//!     `__c11_atomic_signal_fence` - are refused rather than dropped. The
//!     read-modify-write builtins in both gcc's and clang's spellings are
//!     implemented; a fence has no lowering here, and a fence silently
//!     dropped is a wrong answer on a weakly ordered machine.
//!
//! UNUSED STATIC DEFINITIONS ARE NO LONGER EMITTED, which was a defect and was
//! also what stopped a key from being precise. Every `static` function defined
//! in every header a unit read went into its object, used or not, so editing
//! any inline function's body in any header changed every object that included
//! it - and no identity over *what a unit uses* can be more precise than the
//! compiler's dead-code elimination.
//! `x86::reachable` emits a definition only when something reachable refers to
//! it: external linkage always, plus everything the unit's own file writes,
//! plus every label a global's initialiser points at, plus every
//! identifier-like word of file-scope assembly, closed to a fixed point over
//! what each emitted body mentions. `libuv.a` went from **681,410 to 571,090
//! bytes** - 110,320 bytes of code nothing called - against gcc's 495,290,
//! with libuv's suite unchanged at 426/57/1 on both sides. See
//! [038](../../experiments/038-wiring-the-own-parse-key/RESULT.md).

pub mod ast;
pub mod driver;
pub mod lex;
pub mod parse;
pub mod publish;
pub mod pp;
pub mod x86;
