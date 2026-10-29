# The C++ Collection

Frozen test programs in C++, at two sizes, with C++'s own change patterns.
Driven by [experiment 015](../../experiments/015-cpp/RESULT.md).

The patterns are **not** C's with a different file extension.
[ARCHITECTURE.md](../../docs/ARCHITECTURE.md#collection) says the Collection
carries the change patterns and that they differ per language, and C++ is where
that stops being a caveat: C's expensive case is a shared header, and C++ adds
four places a change can hide that C has no equivalent of.

## What each size is for

**`small/`** — one unit, no project headers. The determinism floor. It exercises
what C's one-unit program cannot: a class with inline members, a template
instantiated at two types, and a constexpr evaluated at compile time.

**`medium/`** — five units over two project headers, shaped so that every
pattern below attributes to a known set of units. `include/shape.hpp` holds one
of each hiding place:

| In the header | Why it is there |
| --- | --- |
| `constexpr int SCALE` | C's macro, with a type. Reaches whoever expands it. |
| `class Rect` | Layout, an in-class inline body, and a private field. |
| `template <typename T> T twice(T)` | A body that *is* the interface, instantiated by two units. |
| `constexpr int scaled(int)` | A body evaluated in its caller. |
| `template <typename T> struct Tagged` | A polymorphic class template: vtable and RTTI under vague linkage. |
| `describe(int)` / `describe(const Rect&)` | An overload set: resolution depends on the whole set. |
| `int perimeter(const Rect&)` | Declared here, defined in a `.cpp`. The one free case. |
| `int unused_here(int)` | A declaration exactly one unit reads. |

The units are deliberately uneven about what they touch:

| Unit | Touches | So it is the control for |
| --- | --- | --- |
| `area.cpp` | `Rect` by reference, `area()` | reading a field without constructing |
| `scale.cpp` | `scaled`, `SCALE` | the constexpr path, never mentions `Rect` |
| `perim.cpp` | `Rect`, `twice`, `Tagged` | instantiating a template |
| `name.cpp` | `unused_here`, `text.hpp` | a unit that names none of the above |
| `main.cpp` | constructs `Rect`, `twice`, `Tagged` | depending on a class's *size* |

### Vague linkage, and why `twice` was not enough

`Tagged<int>` is instantiated by both `perim.cpp` and `main.cpp`, which puts its
vtable, its destructor and its whole RTTI chain in both objects for the linker
to deduplicate. That is vague linkage, and it is the determinism question C does
not have.

It is a polymorphic class rather than the function template because **`twice`
turned out not to exercise it.** At `-O2` the optimiser inlines a one-line
template and emits no COMDAT at all: a check across the five objects found no
symbol defined in more than one of them except `@feat.00`, a COFF feature flag.
Taking the address of `&twice<int>` did not help either — clang folded it. A
probe across four candidate constructs found that a polymorphic class template
is the one that survives, and `Tagged` reaches it through a heap pointer because
a stack object's virtual call is devirtualised and emits nothing.

The experiment asks the general question — *which symbols are defined in more
than one object* — rather than naming one, because the first version named a
mangled symbol and could therefore only answer about the construct that had been
guessed.

## Namespaces are not decoration

Every declaration sits inside `namespace shape` or `namespace text`, because
that is what a real C++ header does. The fixture is shaped to catch what that
costs rather than to avoid it, and it caught it on the first run: a flat walk
over the compiler's AST publishes `shape` as a single declaration, so every
unit cites it and a comment anywhere in the namespace moves every key. See
[experiment 015](../../experiments/015-cpp/RESULT.md).

## The change patterns

The expectation below is the **control**, in the manner of
[008](../../experiments/008-c-determinism/RESULT.md). The ground truth is which
object files differ, which is a fact on disk once the determinism gate passes.
Where the two disagree, the measurement wins and the disagreement is a finding.

| Variant | What changes | Units expected to move |
| --- | --- | --- |
| `01-header-comment` | a comment | none |
| `02-header-reorder` | a declaration moved, same text | none |
| `03-new-decl` | a declaration nobody calls | none |
| `04-template-body` | `twice` returns `v+v+v` | `perim`, `main` |
| `05-private-member` | `int tag_` appended to `Rect` | `main` |
| `06-overload-added` | `describe(double)` added | none |
| `07-constexpr-body` | `scaled` returns `n*SCALE+1` | `scale` |
| `08-constant-value` | `SCALE` becomes 3 | `scale` |
| `09-inline-method-body` | `area()` returns `w_*h_*2` | `area` |
| `10-cpp-body` | `perimeter`'s body, in the `.cpp` | `perim` |
| `11-virtual-added` | `rank()` added to `Tagged` | `perim`, `main` |

Two of those rows are the predictions
[VERDICT-2](../../docs/VERDICT-2.md#c-on-paper) wrote down before any C++ was
measured, and they are here to be wrong if the verdict was:

- **`05-private-member` moves whoever constructs the class.** The field is
  appended, so `w_` and `h_` keep their offsets and a unit that reads a field
  through an inline accessor is untouched. Only the unit that builds a `Rect`
  depends on its size.
- **`06-overload-added` moves every user of the name.** No object moves, because
  no call resolves differently — so this row is where interface extraction
  rebuilds units it did not have to, and the size of that is the ceiling the
  verdict predicted.

Every pattern's program is linked **and executed**, not merely compiled. A
pattern that produces a binary nobody ran is a pattern nobody checked.

## How the variants were produced

[make-variants.py](make-variants.py), by exact replacement against the baseline,
each one asserted to match in exactly one place so that a pattern cannot
silently fail to apply.

The resulting files are **committed literally** rather than generated at run
time: the Collection is the control, and a control rebuilt on every run is not
frozen. The script is committed too, so that editing the baseline and
regenerating is a reviewable diff rather than eleven hand edits — which is how
a pattern drifts away from the thing it was meant to isolate.

```bash
python -I collection/cpp/make-variants.py    # from the repository root
```
