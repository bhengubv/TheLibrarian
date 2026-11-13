# 060 — A C++ front end

`librarian cxx` compiles C++ and the programs run. It is a FRONT END: it
produces the same typed tree `librarian cc` produces and hands it to the same
code generator, so the three thousand lines of System V in `cc/x86.rs` — the
eightbyte classification, the register save area, the GOT-aware addressing,
the stack kept 16-byte aligned at every call — are reused rather than written
a second time.

```
$ BIN=.../librarian.exe bash experiments/060-a-cxx-front-end/run.sh
PASS One
PASS Two

ran      2
passed   2
failed   0
```

Between them the two programs use classes with data members and member
functions, constructors with member initialiser lists, destructors, `const`
member functions, single inheritance, virtual functions through a real vtable,
references, overloading resolved by conversion rank, operator overloading
(member and `const` member), class templates, function templates with their
arguments inferred, `new` and `delete` on both a class and a scalar, and
namespaces. The output is right line for line.

## WHAT A C++ CONSTRUCT BECOMES

The C tree cannot say `const`, cannot say `T&`, and has no notion of a class.
None of those survive to code generation in any compiler:

| C++ | the C tree |
| --- | --- |
| a member function | a free function whose first parameter is `this` |
| a constructor | a void function called after the storage exists |
| a destructor | the same, called at every exit from the scope |
| a reference | a pointer, with the dereference inserted at each use |
| a virtual call | a load from a table and an indirect call |
| a vtable | an array of pointers in `.data`, with the ABI's two leading slots |
| a base class | a member at offset zero, so a derived pointer IS a base pointer |
| a template | nothing, until it is used |

`const` decides overload resolution and the mangled name, and then it is gone.
That is why it lives in `cxx/ty.rs` and nowhere else.

## THE MANGLING IS CHECKED AGAINST g++, NOT AGAINST MY READING OF THE ABI

A mangled name is the whole of the contract with every other compiler and with
libstdc++, so `mangling-control.cpp` contains every shape the sixteen tests in
`cxx/mangle.rs` assert, and the expected strings come from compiling it with
g++ and reading `nm`. That control found two defects a careful reading of the
specification had not:

**THE SUBSTITUTION INDEX IS OFF BY ONE FROM THE ORDINAL.** Candidate 0 is
`S_`, candidate 1 is `S0_`, candidate 2 is `S1_`. `void f(C*, C*)` is
`_Z1fP1CS0_`; writing `S1_` or `S_` there produces a symbol nothing resolves.
This is not a size optimisation — a compiler that spells the type out instead
emits a different symbol from everyone else.

**A TOP-LEVEL cv-QUALIFIER ON A PARAMETER IS NOT PART OF THE TYPE.**
`void f(char * const)` and `void f(char *)` are ONE function: the qualifier
binds the callee's own copy and nothing else. g++ mangles both `_Z1fPc`.
Writing the `K` declares a second overload that does not exist.

## FIVE DEFECTS, AND HOW EACH ONE ANNOUNCED ITSELF

**A CONSTRUCTOR DECLARED ITS OWN NAME AS A FUNCTION.** A constructor's name is
the class's, so declaring it shadowed the class inside its own body. Every
member whose type was that class resolved to a dependent name, and
`return Vec2(x + o.x, y + o.y)` stopped being a temporary and became a call of
a void function. The message was "cannot convert void to class#1" at the
constructor's line — four stages from the cause, and it took a backtrace hook
on the refusal path to find. It happened TWICE, in two places that both
introduce a class's members into scope.

**AN OVERRIDE IS VIRTUAL WHETHER OR NOT IT SAYS SO.** C++ makes a function
virtual if it overrides one, and reading only the keyword left every override
out of the table: the base's own function stayed in the slot, so
`shapes[0]->area()` called `Shape::area` and returned 0 for every shape. The
match is on the SOURCE name and the parameter types, never on the mangled
name — an override's mangled name differs, because the class in it does.

**A POLYMORPHIC CLASS WITH NO WRITTEN CONSTRUCTOR GOT NONE.** `class Dog :
public Animal { ... };` declares no constructor, so `new Dog()` called none
and the vtable pointer was never installed. The first virtual call went
through whatever the heap held: a segmentation fault with no output at all,
which is the least informative way for this to be wrong.

**A `StmtExpr` WHOSE VALUE IS A PLACE YIELDS ITS ADDRESS.** `cc::x86::expr` of
a `Local` emits `lea`, because the only non-class places that reach it as
values are arrays and functions. So `int *n = new int(99);` put the address of
a stack temporary in `n`, and `*n` dereferenced it. Another crash with no
output. Every site that builds one now loads its value, and there were five.

**A MEMBER OF A CALL'S RESULT HAD NOWHERE TO LIVE.** `bv.get().x` — a class
returned by value, then a field of it. The C tree reaches a member through a
field index on something that has an address. The fix is the C parser's own
shape, `*(tmp = f(), &tmp)`, which is a place because a dereference is.

And one in the parser, which is the classic:

**THE MOST VEXING PARSE.** `Counter d(40);` was read as a declarator and `40`
as a parameter declaration — "expected a type, found `40`". A `(` after a
declarator's name opens a parameter list only if something that can start a
parameter follows it.

## WHAT IS REFUSED, BY NAME

- `try`, `catch` and `throw`. The back end emits no CFI directives, no
  exception table and no personality routine, and RAII means unwind tables
  would be needed in functions containing no `try` at all — so this touches
  every function the compiler emits. A `try` that quietly caught nothing would
  be a wrong program rather than a missing feature.
- multiple inheritance, and virtual inheritance. A second base's subobject is
  at a non-zero offset and every conversion to it has to adjust the pointer.
- a conversion operator, which the overload resolver would have to consider
  everywhere.
- a placement `new`, and `new T[n]` where T has a constructor: the ABI puts a
  count in front of the block and `delete[]` reads it.
- a pointer to a member function.
- lambdas, `decltype`, aggregate initialisation, and a class defined inside a
  function.
- a namespace-scope object with a constructor, which needs a static
  initialiser this compiler does not emit.
- a range `for` over anything but an array of known length.
- `typeid` and `dynamic_cast`. The vtable's typeinfo slot is NULL, which is
  honest rather than convenient: a real one needs `_ZTI` objects built out of
  libstdc++'s own class hierarchy. Dispatch does not read it, so virtual calls
  are ABI-correct and those two are not available.

## WHAT THE C COMPILER PAID

Two parameters, both defaulting to C. `cc::lex::tokenise_as` takes a dialect
and `Pp` carries one, so the C path lexes exactly the bytes it lexed before —
and `::`, `.*`, `->*` and raw strings live in a table of their own rather than
being added to C's. 452 tests pass, which is the 436 that passed before plus
the sixteen for the mangler. The thing that builds libuv is not a thing to put
at risk for three punctuators.
