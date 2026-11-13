# 061 — tinyxml2, built by our own C++ front end, under tinyxml2's own test suite

060 produced a C++ front end and two programs that ran. That is a weaker
statement than it sounds: both programs were written here, so both were
written around whatever the compiler happened to accept. This experiment
hands it somebody else's code and somebody else's tests.

**tinyxml2 11.0.0**: one library unit of 3,100 lines, a header of 2,400, and
`xmltest.cpp` — 528 assertions over parsing, printing, entities, attributes,
UTF-8, the DOM API and file round trips.

## The answer

| | librarian | g++ 13.3.0 |
| --- | --- | --- |
| library units compiled | **1 of 1** | 1 of 1 |
| classes declared / functions emitted | 79 / 581 | — |
| assertions passed | **528** | 528 |
| assertions failed | **0** | 0 |
| differing on any case | **none** | none |
| every class size and layout | **identical** | identical |

**The two runs agree on all 528 assertions, and the two compilers agree on the
size of every class in the header.**

## Why the test program is built by g++

`xmltest.cpp` is compiled by **g++ in both runs**; only `tinyxml2.cpp` changes.
So every call from the test into the library is a g++ caller against a
librarian callee, with g++'s idea of the layout, the vtable and the mangled
name on one side and ours on the other. That is what makes the suite an ABI
check rather than a self-consistency check — and it is what found most of what
follows. A program compiled entirely by this compiler would have linked and
run with `this` in every mangled name and one destructor slot in every vtable.

`sizes.cpp` makes the layout half of that explicit: it prints `sizeof` for
every class in the header, is compiled by both compilers, and the two outputs
are diffed.

## What it found

Forty-odd defects. They group.

### The ones a self-written test could not have found

- **`this` was a mangled parameter.** This front end gives a non-static member
  an explicit first parameter, because the C tree it lowers to has no notion
  of a member — and the mangler wrote it. `XMLElement::FindOrCreateAttribute`
  came out `...FindOrCreateAttributeEPS_PKc` where every other compiler says
  `...EPKc`. Self-consistent, and resolvable by nothing else. The sixteen
  mangling unit tests build their own `Func` values and so never had a `this`
  to leave out; the test now in `mangle.rs` does.
- **Every prefix of a nested name is a substitution candidate**, not just the
  whole class. `tinyxml2::XMLNode*` is `PS0_`, not `PS_`.
- **A class used as a type is a nested name**: `PNS_7XMLNodeE`, not
  `P8tinyxml27XMLNode`, which reads as two source names with nothing joining
  them.
- **A vtable has two destructor slots**, `D1` and `D0`. One slot put every
  virtual function after it one place earlier than every other compiler, and
  the deleting destructor — which `delete p` through a base pointer calls —
  did not exist.
- **A nested class's mangled name carries its enclosing instantiation.**
  `MemPoolT<88>::Block` and `MemPoolT<40>::Block` had the same symbol and
  different sizes; the assembler caught the collision between the two
  `DynArray<Block*,10>` that follow from them.
- **A template instantiation belongs to the scope the template was declared
  in**, not the scope that first used it — otherwise which name a unit emits
  depends on where the first use happens to be.
- **Inline functions, templates, vtables, inline variables and local statics
  need weak comdat linkage.** Emitted as ordinary strong globals, any two
  units of a program that both use one cannot be linked.
- **A constructor and a destructor have a second name**, `C2` and `D2`, for
  the base subobject. Without virtual bases it is the same code, aliased; a
  separately compiled derived constructor calls the base's `C2` and would not
  have found one.
- **A template's own name, without its arguments, is a substitution
  candidate.** Leaving it out shifted every later index down by one:
  `Vec<const char*,10>::Push(const char*)` takes `S2_` and we wrote `S1_`.
- **A template's arguments go inside its nested name**, before the `E` that
  closes it. Written after, `ns::grow<...>` came out `_ZN2ns4growEI...`, which
  is not a name.

### The one that cost the most to find

`const Entity& entity = entities[i];`

A reference local holds an address, and this front end knew that. But it
initialised it through `local_place`, which for a reference is *the place the
reference names* — a dereference of the slot. Storing the address through that
copied the sixteen bytes of the `Entity` to whatever the uninitialised slot
happened to hold. The write landed 681 bytes above the frame, in a caller's
caller's stack, and corrupted an object three frames up: the printer's output
buffer, whose first element it overwrote with a pointer.

Nothing reported anything. The document parsed. The tree was correct — 6,205
nodes, the same count g++ produced. The output was `<` followed by seven bytes
of a pointer, and then the rest of the document, correct.

Finding it took nine layers of instrumentation on a copy of tinyxml2, and two
of those layers were wrong in instructive ways: the first printed
`_value.GetStr()`, which NORMALISES THE StrPair IN PLACE and so changed the
program — both builds then failed identically, which looks exactly like a
fixed bug. The second printed from inside the entity loop and moved the frame
enough to turn the corruption into a crash.

### Silent wrong answers

- **Widening a conversion was keyed on the destination's sign, not the
  source's.** `(unsigned long)(int)-1` came out `0x00000000FFFFFFFF`. tinyxml2
  asks `nBytes == static_cast<size_t>(-1)` to find out whether a length was
  given; the comparison was false, so it never called `strlen`, and
  `new char[nBytes+1]` asked for `0xFFFFFFFF + 1`. **This is in the C
  compiler, and libuv's whole suite passed with it in place** — the C gate
  was re-run after the fix and the numbers are below.
- **An integer literal too large for `int` is not an `int`.**
  `-123456789012345678` was truncated to 32 bits at the point of use, so an
  `int64_t` initialised from it looked right and printed wrong.
- **An integer literal's suffix names its type.** `0UL` read as a 32-bit
  unsigned made `all == ~0UL` false.
- **Overload resolution compares argument by argument**, not by each
  candidate's worst conversion. `XMLUtil::ToStr(v, buf, BUF_SIZE)` passes an
  enumerator as its third argument; counting that as the worst conversion of
  every candidate made them all tie, so the first declared won.
  `ToStr(bool)` and `ToStr(double)` both became `ToStr(int)` — `true` was
  written as `"1"` and `1.5` as `"1"`. (An unscoped enum also *promotes* to
  int; it does not merely convert.)
- **An array sized by its initialiser.** `static const unsigned char bom[] =
  { 0xef, 0xbb, 0xbf, 0 };` had an unknown bound, the back end clamps an
  unknown size to one byte, and every document saved with a byte-order mark
  came out with `ef` alone.
- **A function-local `static` is not a local.** The same `bom` was a stack
  array with no initialiser, so `Write(reinterpret_cast<const char*>(bom))`
  took `strlen` of the stack.
- **An aggregate initialiser at namespace scope was dropped.**
  `_errorNames[]` was nineteen nulls — every error message said `(null)` —
  and the entity table was all zeros.
- **A member with a constructor is constructed whether or not the
  initialiser list names it**, and in declaration order. `Pool<32> _pool;`
  left out of `Doc() {}` was never initialised at all, and its first use read
  a stack value as a length.
- **`const` is part of a virtual function's signature.** `ToText()` and
  `ToText() const` are two slots; matching on name and parameters alone
  collapsed them, and XMLNode declares six such pairs.
- **A derived declaration hides the base's of the same name.**
  `XMLDocument::Clear` calling `DeleteNode(_unlinked[0])` could pick
  `XMLNode::DeleteNode`, a static function of the same signature that skips
  the unlinking — a double free.
- **A qualified call is not a virtual call.** `XMLNode::ParseDeep(...)`
  written inside `XMLElement::ParseDeep` dispatched straight back to itself.
- **A call that returns a reference returns a place.** `a[i]` was the
  element's *address*.
- **A data member hides a namespace-scope name** inside a member function.

### Features it needed and did not have

Placement new; default arguments; base-class initialisers; varargs
(`__builtin_va_list`, `va_start`, `va_end`, `va_copy`); non-type template
parameters as *values*; member function templates with some arguments written
and the rest deduced; explicit class specialisation (by exact arguments, with
the partial form accepted and refused where it would be chosen); the
complete-class context, so a member body can use a type declared eighty lines
below it; out-of-line constructor and destructor definitions; out-of-line
static data member definitions; class scopes kept after the closing brace, so
an out-of-line body sees its class's enumerators and a qualified name reaches
another class's; the receiver's const-ness in overload resolution; a
functional cast on a built-in; `new T*[n]`; and a dozen pieces of syntax —
an attribute between `class` and its tag, `noexcept(expr)`, a qualified
parameter type, a template argument that is a type-id, a named cast as a
postfix expression, a nested type named through its class, and a template-id
as the qualifier of one (`Vec<const char*,10>::Cell`).

## The mangled names, asked of g++

`mangling.sh` compiles one program — a class template in a namespace with a
non-type argument, a nested class of an instantiation, const and non-const
virtual overloads, a nested enum as a parameter, a static data member, a
function template — with both compilers and diffs the symbols each one
*defines*. **32 of g++'s names are produced exactly.** What differs:

- **A function template whose signature mentions its own parameters** was the
  one spelling difference this experiment left behind, and it is **fixed in
  `experiments/062`**, which is where the whole account of it lives. The ABI
  writes such a signature in terms of the parameters — `PT_` for `T*`,
  `XT0_E` for a non-type one — and this compiler wrote the substituted types,
  because a `Func` carried resolved types and not the syntax they came from.
  Both instantiations of `ns::grow` now read
  `_ZN2ns4growIPKcLm10EEEPT_RNS_3VecIS3_XT0_EEES3_`, character for character
  what g++ emits, which is what took the count here from 30 to 32.
- **`_ZTI` and `_ZTS`**, the typeinfo objects. Refused by design: a real one
  needs objects built out of libstdc++'s own class hierarchy, and the two
  things that read it, `dynamic_cast` and `typeid`, are refused by name.
- **Symbols we emit that g++ discards** — every member of an instantiation
  rather than the used ones, and libstdc++'s `constexpr` helpers. Larger
  output, nothing else: they are comdat and the linker keeps one.

The control is what made the first four of those visible at all, and it is
what caught `this` in the mangled name, the single destructor slot, the
missing `C2`, the missing substitution candidate for a template's own name,
and the argument list written outside the nested name instead of inside it.

## The C compiler, re-verified

The conversion fix below is in `cc::x86` and touches every widening cast the C
compiler emits, so libuv's gate was taken again rather than assumed
(`experiments/033`'s method, run with the Windows-built compiler):

| | librarian | gcc 13.3.0 |
| --- | --- | --- |
| libuv units compiled | **35 of 35** | 35 of 35 |
| tests passed | **398** | 398 |
| tests failed | **85** | 85 |
| timed out | 1 | 1 |
| failing under one and not the other | **none** | none |

The 85 failures and the one timeout are this machine: the suite opens sockets,
spawns processes, reads `/proc` and wants a terminal, and it declares every
test on every platform. **The same tests fail in both builds**, which is the
whole point of running gcc's first.

One of them, `spawn_exercise_sigchld_issue`, is flaky rather than
platform-bound: run fifteen times it passed 13 times under our build and once
under gcc's. An earlier run of the suite caught it on the wrong side of that
coin and reported a one-test difference.

`src/cc/check.sh`, the C compiler's own run-and-compare suite, is also green:
**363 of 363**, every case built by both compilers and both binaries run.

The harness is `experiments/033/suite-windows.sh`: 033's own `suite.sh` wants
a Linux-built compiler and `-c`, and this one takes the same measurement with
the `.exe`, asking for assembly and running `as` on the WSL side.

## What is still refused, by name

**Exceptions.** `try`, `catch` and `throw` are refused by name. tinyxml2 does
not use them, which is why this experiment could reach a verdict without
them; the next real codebase will not be so accommodating. It needs CFI, a
`.gcc_except_table`, a personality routine and landing pads in `cc::x86`.

Also refused, each by name rather than guessed: a partial specialisation at
the point where one would be chosen; `va_arg`, whose second argument is a
type; a local `static` with a constructor, which needs a run-once guard; a
namespace-scope object with a constructor; `new T[n]` where T has a
constructor, which needs the ABI's cookie; a pointer to a member function;
`dynamic_cast` and `typeid`, which need real typeinfo objects; and
`using Base::f;` inside a class, which un-hides the base's overloads of a
name the derived class also declares - dropping it was harmless while the
whole chain was collected into one overload set, and is not now that a
derived declaration hides properly.

## How to run it

```
bash tx2.sh all      # the control, then ours, then the comparison
bash sizes.sh        # every class size, both compilers, diffed
bash mangling.sh     # every mangled name, both compilers, diffed
```

All three expect `g++`, `as` and `ar` on the path and the compiler built at
`target/debug/librarian.exe`. The tree is copied out of the read-only
reference checkout into a work directory; **not into `/tmp`**, which WSL2
discards when it shuts the distribution down — that silently threw away an
instrumented copy of the source and made the next measurement look like the
instrumentation had done nothing.
