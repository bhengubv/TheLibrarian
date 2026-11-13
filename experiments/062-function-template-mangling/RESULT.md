# A function template's mangled name

## The question

Experiment 061 left one divergence recorded rather than fixed. tinyxml2
compiled, linked and passed its own 528-assertion suite, and 061's own
mangling control disagreed with g++ on exactly two names - the two
instantiations of a function template:

    g++         _ZN2ns4growIPKcLm10EEEPT_RNS_3VecIS3_XT0_EEES3_
    librarian   _ZN2ns4growIPKcLm10EEEPS1_RNS_3VecIS1_Lm10EEES1_

Both name `ns::grow<const char*, 10>`. One of them resolves against a
g++-compiled caller and the other does not. It never produced a wrong
program - an unresolved symbol is loud and names what it wanted - and it
would stop a librarian-compiled library being used from anywhere else the
moment a template instantiation crossed the boundary.

## The control, first

`control.cpp` declares twenty-seven template shapes and `control.sh` asks g++
what it calls each one; `compare.sh` then builds the same file with this
compiler and diffs the two symbol tables. Nothing here is derived from the
specification; the specification is a description of what compilers do, and
the thing that has to match is the compiler.

The answer, in one line: **after the template-argument list the ABI writes
the DECLARATION's return and parameter types, with the template parameters
still in them, and not the arguments they were substituted with.**

    template <class T, unsigned long N> void grow(T *p, Vec<T, N> &v);

    grow<const char *, 10>  ->  _ZN2ns4growIPKcLm10EEEvPT_RNS_3VecIS3_XT0_EEE
                                                       ^^^^ ^^^^^^^^^^^^^^^^
`PT_` is `T*`. `S3_` is `T_` again, as a substitution - a template parameter
is a substitution candidate like any other type. `XT0_E` is `N`: an
expression written where a template argument belongs, which the ABI wraps,
because the bare `T0_` would read as a TYPE parameter in that position.

The control pins the rest of it too, and each one is a place a hand-written
mangler goes wrong once:

| written                     | g++                       |
|-----------------------------|---------------------------|
| `T (&)[N]`                  | `RAT0__T_` - an array bound is an expression, NOT a template argument, so it is written bare |
| `Vec<T, N + 1>`             | `IT_XplT0_Li1EE` - `pl` is BINARY plus; the unary one is `ps` |
| `typename T::value`         | `NT_5valueE` |
| `void (*)(T)`               | `PFvT_E` |
| `const T` as a parameter    | `T_` - a top-level qualifier is not part of the type |
| `T a[4]` as a parameter     | `PT_` - a parameter decays |
| `Box<T, 4>`'s `4`           | `Lm4E` for `unsigned long N`, `Li4E` for `int N` |
| a member template of a class template | the CLASS's parameter is already an argument; only the function's own is `T_` |
| `Pool<SIZE>` for `int SIZE`           | `PoolIXT0_EE`, and `Li4E` in the argument list where `unsigned long` gives `Lm4E` |
| `Pool<N>` inside `Outer<T, N>`        | `PoolILi4EE` - the CLASS's parameter is already an argument there, so it is a constant and not a pattern |
| `const T a[4]` as a parameter         | `PKT_` - the qualifier is the ELEMENT's and survives the decay, unlike `T *const`, which is `PT_` |

## The root cause: two things were dropped, in two different places

**One, the parser threw away a non-type parameter's type.** `src/cxx/parse.rs`
read it and discarded it, with a comment saying only type parameters are
substituted:

    // A non-type parameter. Its type is read and dropped
    let _ = self.type_expr()?;
    params.push(self.name()?);

The ABI writes a non-type argument as `L <type> <value> E`, so `10` for an
`int` parameter is `Li10E` and for an `unsigned long` one `Lm10E` - two
different symbols. With the type gone the sign was all that was left, and the
mangler guessed `m` for everything non-negative. It also meant nothing could
tell a type parameter from a non-type one, which is the other half of the
same question: one is written `T_` and the other, in an argument list,
`XT0_E`.

**Two, instantiation kept only what it resolved to.** `instantiate_fn_keyed`
declares each template parameter as the argument it was given and then
resolves the declaration against that scope, so `ty::Func` holds `const
char**` where the template wrote `T*`. That is exactly right for code
generation, which is what the rest of the compiler wants, and it leaves the
mangler with nothing to write the name from. The declaration did not survive
instantiation.

## The fix

**`ast::TParam`** - the parser keeps each template parameter's name AND the
written type of a non-type one. `ty::TParamTy` is the same thing resolved,
and `ty::Class` and `ty::Func` both carry a list of them beside their
arguments, so every argument list can be written with the type the ABI wants.

**`mangle::Pat`** - a type in a template's signature, as written. The parts
that mention a parameter are kept as pattern; everything else is `Pat::Done`,
a resolved `Ty` that goes through the ordinary path untouched. That gate is
what keeps this from reaching any name that is not a template's. `Lower::
pattern` builds one from the written `TypeExpr` with the parameter names in
hand, and `ty::Func::pat_ret` / `pat_params` carry it to the mangler.

**`mangle::PExpr`** - the ABI's expression encoding, as far as a non-type
argument needs it: a parameter, a literal and the operators between them,
with its own operator table because unary `-` is `ng` and binary `-` is `mi`.

## What the gate found that the control did not

Making a non-type parameter a constant broke tinyxml2, loudly, in five
places: `ITEMS_PER_BLOCK is not a constant`, `PoolElementSize is a type, not
a value`. The cause was one the whole project had been walking around:

    template <class NodeType, int PoolElementSize>
    NodeType *CreateUnlinkedNode( MemPoolT<PoolElementSize>& pool );

`MemPoolT<PoolElementSize>` names a class by a NUMBER, and nothing in the
syntax says so - the parser tries a type-id first and a parameter's name
reads as one. `resolve_path` understood a value in that position only when it
arrived as `Sym::Type(Ty::Value)`, so a parameter declared as a constant
resolved to a dependent name, `MemPoolT` was instantiated on it, and every
use of the parameter inside that second class reported a type where it wanted
a value. Four of the five errors were three frames from the cause.

`Lower::resolve_targ` is where the distinction is now made, and every
argument list goes through it: a bare name that resolves to a constant is the
constant.

Two other gaps surfaced the same way and are fixed:

- a member function template called THROUGH AN OBJECT with its arguments
  written - `holder.create<int>(1)` - was not wired at all. A template is not
  among its class's methods until something instantiates it, so the lookup
  found nothing and the message said the class had no such member.
- a non-type parameter inside a function template's BODY was declared as a
  type, so `N` could not be used as the number it is.

## What the gates say

| gate | result |
|------|--------|
| `experiments/062` control, 27 shapes / 37 symbols | IDENTICAL to g++, name for name |
| `experiments/061` tinyxml2 mangled names | 32 agree exactly, was 30 - the two that differed were both `ns::grow`, and both now read `_ZN2ns4growIPKcLm10EEEPT_RNS_3VecIS3_XT0_EEES3_` |
| `experiments/061` tinyxml2's own suite | Pass 528, Fail 0; identical to g++'s build on every case |
| `experiments/061` class layouts | identical |
| `experiments/060` C++ miniatures | 2 of 2 |
| `experiments/059` C# programs | 10 of 10 |
| `src/cc/check.sh` | 363 of 363 |
| `experiments/033` libuv | 35 of 35 units compile; 397/86/1 on both sides, nothing differing - see below |
| unit tests | 456 |

Three of those unit tests are new, and every expected string in them came
out of `nm` rather than out of a reading of the ABI.

libuv had one test to account for and it is accounted for in
`experiments/063-libuv-sigchld`: `spawn_exercise_sigchld_issue` fails under
**both** builds, 20 of 20 each when run alone, and 033's own run stage now
reports 397/86/1 on both sides with nothing differing. It is a test written
to provoke a kernel into losing SIGCHLD and WSL2 obliges. Not a defect in
either compiler, and nothing to do with this change: libuv is C, `librarian
cc` never enters `src/cxx`, and `src/cc` was not modified.

## What is still not right

- **An argument list whose expression is not a parameter, a literal or an
  operator between them** - a function call, `sizeof` of a dependent type -
  is written as the constant it folded to. That is this compiler's old
  spelling, kept exactly where the new encoding is not reached, and it fails
  the same loud way.
- **`decltype(e)` naming a template parameter** has no pattern form and is
  mangled as what it resolved to. Nothing in this project writes one.
- **A class template nested inside a class** is not registered at all, so it
  has neither an instantiation nor a pattern.
