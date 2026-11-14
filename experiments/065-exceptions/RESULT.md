# Experiment 065: C++ exceptions

Fixtures: thirteen small programs written for this experiment, in `cases/`
Toolchain: `librarian cxx` for the objects; `clang 21` targeted at
`x86_64-unknown-linux-gnu` as the assembler; `g++` and libstdc++ 13 from
Ubuntu 24.04 under WSL 2 for the link and the run
Harness: `run.sh` (13 gates)

## The question

`try`, `catch` and `throw` were refused by name. The refusal said why: there
were no CFI directives, no exception table and no personality routine, and a
`try` that quietly caught nothing would be a wrong program rather than a
missing feature.

So: can our own code generator emit all three, and do the programs RUN?

## Every case is run, not read

A compiler that accepts `try` and produces a program that does not catch is
worse than one that refuses it, so no gate here reads assembly. Each case is
compiled by our compiler, linked by `g++`, executed, and its output compared
against what the program is supposed to print.

| | |
| --- | --- |
| `basic` | `throw 42` caught by `catch (int)` |
| `order` | two handlers, and the matching one is chosen |
| `ellipsis` | `catch (...)` catches a `double` no other handler names |
| `across` | a throw three frames down reaches the handler at the top |
| `cls` | a class thrown and caught BY VALUE |
| `byref` | a class caught by `const R&` |
| `derived` | a derived class thrown, caught as its base |
| `strlit` | `throw "text"` caught by `catch (const char*)` |
| `loop` | five iterations, three of them throwing, arithmetic checked |
| `rethrow` | a bare `throw;` inside a handler reaching the frame above |
| `uncaught_ok` | a `try` whose body does not throw still returns normally |
| `baredtor` | REFUSED: a throw past a local with a destructor |
| `nested` | REFUSED: a `try` inside another `try`'s body |

**13 of 13 gates pass.**

## What was built

| | |
| --- | --- |
| `cc::ast::Stmt::Try`, `Stmt::Throw` | the two nodes, in the C tree both front ends lower to |
| `cc::ast::TypeInfo` | a class's `type_info`, which this unit has to define |
| `x86::try_stmt` | the protected range, the landing pad, and the handler dispatch |
| `x86::throw_stmt` | allocate, store the value, `__cxa_throw` |
| `x86::lsda` | the exception table: call sites, actions, types |
| `x86::typeinfo` | `_ZTI` and `_ZTS` for a class, weak and in its own group |
| CFI, in every function | `.cfi_startproc`, the prologue's three directives, `.cfi_endproc` |
| `cxx::body` | `try`/`catch`/`throw` lowered, and the two holes refused |

**CFI GOES IN EVERY FUNCTION, NOT ONLY THE ONES THAT CATCH.** The unwinder
walks the stack by reading those directives, so a function in the middle of
the stack that knows nothing about exceptions still has to describe its own
prologue, or a throw below it can never reach a handler above it. Three
directives cover it, because the prologue is the same every time: the frame
pointer is always set up.

## Two defects this found, and one it was caused by

**A handler needs a call-site entry of its own, and leaving it out cost an
afternoon.** The personality routine does not treat an address missing from
the call-site table as "nothing to do here": it treats it as the compiler
having lost track, and calls `terminate`. A `throw` inside a handler is in
exactly that position, so `rethrow` aborted the program - `terminate called
after throwing an instance of 'int'` - rather than reaching the frame above.
The handler range is now in the table with no landing pad, which says "unwind
through".

**`__cxa_begin_catch` hands over a POINTER BY VALUE, not by address.** It
returns the "adjusted pointer", which for an exception of pointer type is the
thrown pointer itself rather than the address of a slot holding it. Copying
eight bytes from that address read the first word of the string and used it as
a pointer. `strlit` segfaulted.

**And one in the preprocessor, which has nothing to do with exceptions.** The
header name in `#include <...>` was taken from the raw source line, up to its
LAST `>`. libstdc++'s `<string>` carries

    #include <bits/localefwd.h>    // For operators >>, <<, and getline.

so the name came out as `bits/localefwd.h>    // For operators >`, and
`<string>` could not be opened at all - nor anything that includes it. The
closing bracket's own token column is used now, and comments are gone from the
token stream by then.

## What is NOT claimed

- **DESTRUCTORS DO NOT RUN WHILE AN EXCEPTION PASSES.** This is the biggest
  hole and the one worth stating first. Unwinding past a local object has to
  run its destructor, which needs a CLEANUP landing pad - a region whose
  action is zero, entered on the way past rather than to handle anything. None
  is emitted. A `throw` that would unwind past such an object in the SAME
  function is refused by name, and so is a `try` whose body declares one; that
  is `baredtor`. What cannot be detected is the frame in the middle: a
  function with a local object that merely CALLS something that throws will
  skip its destructor, and nothing says so. A `std::lock_guard` in such a
  frame would not release its lock. Until cleanups are emitted, exceptions
  here are for code whose unwind path owns nothing.
- **A `try` inside another `try`'s body is refused.** The call-site table has
  to be sorted and non-overlapping, so a nested region means splitting the
  enclosing one into the part before and the part after, with the inner
  handlers tried first. A `try` inside a HANDLER is fine, and so is one in a
  function the body calls.
- **`<stdexcept>` still does not parse.** The include defect above was hiding
  a second one behind it: `<typeinfo>` writes `!operator==(__arg)`, calling an
  operator by its name as an expression, which the parser does not accept.
  That is a front-end gap, not an exceptions one, and `throw
  std::runtime_error(...)` waits on it.
- **Not that typeinfo for a standard-library class is emitted.** It is
  deliberately NOT: libstdc++ exports those, and a second weak definition here
  would be preferred at link time, so a `catch` would compare against an
  address the thrower never used and never match - a silently wrong program,
  where a missing definition is a loud link error. Classes in `std`,
  `__gnu_cxx` and `__cxxabiv1` are left alone.
- **Not that a class with more than one base can be thrown.** A class with no
  bases is a `__class_type_info` and one with a single base at offset zero is
  a `__si_class_type_info`; those are the two shapes this compiler's single
  inheritance can produce, and single inheritance is all it has.
- **Not that the exception is COPY-CONSTRUCTED.** A thrown class is copied
  into the runtime's buffer as bytes. For a class with a user-written copy
  constructor that is wrong, and it is not yet detected.
- **Not a measurement of exceptions on a large tree.** Thirteen small
  programs. tinyxml2 does not throw, so 061 says nothing about this.

## The C path, after a change that touched every function

Adding CFI changed the output of every function this compiler emits, and the
preprocessor fix changed how every `#include <...>` is read. Both are in the
C path as much as the C++ one.

| | |
| --- | --- |
| `cargo test` | 458 pass, 0 fail |
| 061, tinyxml2 under its own suite | 528 pass, 0 fail, IDENTICAL to g++ on every case |
| 033, libuv | 35 of 35 units compile |
| 033, libuv under its own suite | no case fails only with our library; one fails only with gcc's |

## How to run it

```
bash run.sh
```

Needs `clang` on the path for the assembler, and WSL with `g++` for the link,
the run and the C++ include path.
