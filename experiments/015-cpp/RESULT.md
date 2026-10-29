# Experiment 015 — C++ measured

Toolchain: `clang 21.1.6` | Target: `x86_64-pc-windows-msvc` | `-std=c++20 -O2`
Fixture: [the C++ Collection](../../collection/cpp/README.md) — 5 units, 2
headers, 11 change patterns

Plan 3 item D. [VERDICT-2](../../docs/VERDICT-2.md#c-on-paper) answered C++ on
paper and said so: it concluded the mechanism transfers without widening, and
that the ceiling is lower than C's because more of C++'s implementation is
genuinely part of its interface. This is the measurement.

**The verdict's reasoning was right, including both predictions it wrote down
to be wrong about.** The mechanism transfers, nothing missed a real change, and
the ceiling is lower — measurably so.

| | wasted rebuilds | of | missed changes |
| --- | --- | --- | --- |
| hashing the include closure | 42 | 55 | 0 |
| hashing the preprocessed text | 37 | 55 | 0 |
| **declaration-level identity** | **9** | **55** | **0** |

The compiler moved 9 of 55. Declaration-level identity moved 18 — exactly twice
what it had to — against 46 and 51 for reading the whole input. For comparison,
C wastes 2 of 290 and is exact over its 49-unit program
([010](../010-native-interface-extraction/RESULT.md)); on the like-for-like
five-unit fixture C wastes 2 of 45. So **C++ is about four times as imprecise as
C, and still wastes a quarter of what the best alternative wastes.**

All 11 patterns agreed with the control written before the run. Zero
disagreements, so nothing here is a correction.

**The precision figures above reproduced exactly across two whole runs** — they
are hash comparisons, so they should, and checking is cheap. The cost figures
did not, and are reported as bands below for that reason.

## Bad news first: the mechanism refused to key C++ at all

**Four defects, found one at a time, each fix revealing the next.** Every one of
them is the same fact in a different disguise — *a reading unit can cause nodes
to appear in a header's subtree* — and C only ever does that with flags, which
is why the C implementation had an omission list rather than a principle.

The gate that caught three of the four is the published-surface gate: if `Rect`
hashes differently depending on which `.cpp` the compiler was asked about, then
"what this header publishes" is not a thing. **It fired, and the tool produced no
keys for C++ rather than wrong ones.** Principle 7 behaving as advertised.

**One. A namespace was published as a single declaration.** Not a consistency
failure — a precision collapse. The walk read the AST dump's top level and
nothing below it, which is all C needs. Every declaration a real C++ header
publishes sits inside a namespace, so `shape` came back as one identity over the
whole header and every unit cited it: a comment anywhere in the namespace would
move every key. The precision of hashing the whole file, reached by a more
expensive route. The probe that found it reported `PUBLD 1`.

**Two. A template's identity depended on who instantiated it.** clang records
each instantiation as a *child of the template's own node*, so
`template <typename T> T twice(T)` carries a child `twice(int)` in the unit that
called it with an `int` and no such child in the unit that never did.

**Three. A class's identity depended on who constructed one.** Constructing a
`Rect` makes clang declare its copy and move constructors and hang them off the
class, so four units saw nine children and the fifth saw eleven.

**Four. And whether the compiler had got round to it yet.** After three was
fixed, `Rect` *still* disagreed, by two fields buried in the class's
`definitionData` summary: `copyCtor.needsImplicit` and `moveCtor.needsImplicit`
were true in the four units that had not caused the member to be declared and
absent in the one that had. Found by diffing the two renderings field by field
rather than by guessing a fifth time.

## What the fixes are, and why none is a special case for C++

Four rules in [src/interface.rs](../../src/interface.rs), each categorical.

**Some declaration kinds are a scope rather than a declaration of substance**,
and are walked through instead of published: `NamespaceDecl` and
`LinkageSpecDecl`. The second is the commoner case in practice — `extern "C" {}`
is how a C header is made includable from C++, so a project that has one at all
has one around nearly every declaration.

**A class is deliberately not in that list**, and that is the C++ ceiling rather
than an oversight. Descending into it would publish members separately, and a
member is not separable: `private` controls name lookup, not object layout, so
adding a private field changes the object's size, and adding any virtual
function changes its vtable. Every member is part of what a class publishes.
That is a property of the language.

**A template declaration's children that carry their own template arguments are
dropped**, because some unit asked for them. The discriminator is structural —
an instantiation carries no `isImplicit` and no `templateSpecializationKind` in
this dump format — and it was established by measurement rather than by reading
the format's documentation: a probe dumped a header holding a primary template,
a partial specialization and an explicit specialization, from a unit that
instantiates and a unit that does not.

**Anything marked `isImplicit` is dropped at any depth**, and the two
`needsImplicit` flags join `isUsed` on the omission list.

**Every one of the four drops something derived from something kept**, which is
the single argument that makes all of them safe. An instantiation is the pattern
plus its arguments, and the pattern is hashed. A synthesised copy constructor is
a function of the fields and bases, and those are hashed. A specialization the
author declared — explicit or partial — also appears as a *sibling* of the
template at namespace level, where it is published under the same name and
folded in; only the ones nobody wrote appear solely as children. Both directions
are tested, which matters more than the drops: `a_private_field_still_moves_the_class`
and `a_changed_template_body_still_moves_its_identity` are the tests that would
catch an over-eager rule, and the pattern table is the measurement that would.

A fifth thing fell out of making the walk recursive, and it was a latent defect
rather than one C++ introduced. The file attribution is sequential state — clang
writes `loc.file` only when it changes, so a node without one is in the same
file as the node *before it in document order*, not the same file as its parent.
The flat loop only updated that state from top-level nodes, so a namespace
holding declarations from several files would leave the next top-level node
attributed to the wrong file. C has no construct that triggers it. Threading one
`current` through a pre-order traversal is the only shape that keeps the rule
true.

## And a defect in the index, found by using the tool

The run immediately after the namespace fix returned **the broken keys**, from
the fingerprint index, reporting `FROM index` with nothing to suggest anything
was wrong.

The index maps bytes to a key and skips the compiler. That is sound only because
a key is a deterministic function of those bytes — *for a given version of the
walk*. The fingerprint covered the compiler, its flags, the machine and every
project header's content. It did not cover the version of our own extraction
rules. So changing the walk served keys the old walk had computed, as if they
were current: principle 7's silent failure arriving through the cache instead of
through the compiler.

Fixed by putting a rules version in the fingerprint, with a test that fails when
the omission or scope tables move so that the version cannot be forgotten. The
test cannot see a change to the rendering code, and says so.

This was not found by a gate. It was found by looking at a `FROM index` column
and asking why a number had not changed. Worth recording as the second time in
this project that a cache was the most dangerous component in it.

## Exactly which rows set the ceiling

Nine wasted rebuilds, and every one of them is in three rows. The other eight
patterns are exact.

| Pattern | compiler moved | identity moved | wasted |
| --- | --- | --- | --- |
| `05-private-member` | `main` | `area perim scale main` | 3 |
| `06-overload-added` | none | `area scale main` | 3 |
| `09-inline-method-body` | `area` | `area perim scale main` | 3 |

Two causes, both deliberate, and the nine divide between them:

**A class is published whole — 4 of the 9.** `Rect` is one identity, so any
change to it moves every unit that cites it. In `05` the field is appended, so
`w_` and `h_` keep their offsets and `area.cpp` and `perim.cpp` are genuinely
untouched; only `main.cpp`, which constructs a `Rect` and therefore depends on
its size, had to move. In `09` only `area.cpp` calls `area()`, but `perim.cpp`
and `main.cpp` cite the class and so move with it.

This is the one with a clear next move: publish a class as its layout and
vtable, plus each member's body separately. `09` would become exact. It is real
design work and it is not done here.

**An overload set is folded under its name — 5 of the 9.** `describe(int)` and
`describe(const Rect&)` share one identity, so `06` moves all three users of the
name although no call resolves differently. That is not laziness: overload
resolution is a property of the whole candidate set, so adding `describe(long)`
really can change what a call with a `short` argument binds to. Keying on
anything narrower means reproducing overload resolution, which is reproducing a
large part of the language.

**And the fold propagates.** `scale.cpp` names no class at all — it defines
`describe(int)` and calls `scaled`. But `describe`'s folded identity mentions
`Rect`, so closing the use-set transitively gives `scale.cpp` a citation of
`Rect`, and it moves in both `05` and `09`. That accounts for 2 of the 5. It is
correct — a change to `Rect` can change which `describe` a call binds to — and
it is the one place where two conservatisms compound rather than add.

## What the predictions said

Both of [VERDICT-2](../../docs/VERDICT-2.md#c-on-paper)'s written predictions
held, measured against object bytes:

- **"The private-member row moves every unit that constructs the class."** It
  did. `main.cpp` constructs a `Rect`; the field was appended so the accessors
  compiled identically, and the four other objects did not move.
- **"The overload row moves every user of the name."** It did — `area`, `scale`
  and `main` use `describe`; `perim` does not and did not move.

A third row was added after the verdict and is exact: adding a virtual function
to a class template moves precisely the two units that emit its vtable.

## What C++ costs

Two independent runs of the whole experiment, so these are bands rather than
figures. The C column is from [011](../011-when-to-derive/RESULT.md) and is a
single run's median, so it should be read as no tighter than this one's.

| | C++ (2 runs) | C, same five-unit shape |
| --- | --- | --- |
| deriving a key | **121–122% of a compile** | 116% |
| the floor if the AST were never serialised | 103–112% | 104% |
| consulting the fingerprint index | **0.11–0.17% of a compile** | 0.2% |

The same regime, not a worse one. `-fsyntax-only` is again most of a compile, so
the parse is the work and there is no implementation trick that makes asking
cheap — which is what [011](../011-when-to-derive/RESULT.md) established for C
and [014](../014-deferred-derivation/RESULT.md) worked around by deriving off
the critical path.

**The floor is the loose one, and it is loose by construction.** It is not
measured; it is extraction *minus* parsing *minus* our own walk, so it
subtracts three independently noisy timings and keeps the noise of all three.
Nine points of spread across two runs is what that arithmetic produces on this
host, and a third run on the fixture before `Tagged` was added gave 104%. The
honest reading is "about a compile, possibly a little over" — which is the same
conclusion C reached, and not a figure to divide anything by.

**No cost-at-scale claim is made for C++.** There is no large C++ fixture, and
`main.cpp` alone produces 17 MB of the fixture's 18 MB of JSON because it
includes `<cstdio>`. The per-unit rows are the ones to read; the total is one
unit's weight with four others attached.

## The determinism gate passes, and nearly cleared a question nobody asked

C++ reproduces byte for byte on this target with the **same single flag** C
needed — `-mno-incremental-linker-compatible`, which
[008](../008-c-determinism/RESULT.md) showed by decoding the COFF
`TimeDateStamp` to be a wall clock. Template instantiation order, vague linkage
and inline emission contributed nothing. One unit, five units, the link, and
all eleven patterns: identical.

**The first version of the gate was worthless and said so.** Plan 3 named vague
linkage as a determinism source C has no equivalent of, so the harness checked
that the fixture produced it — by looking for one mangled symbol,
`??$twice@H@shape@@YAHH@Z`, in two objects. It found it in neither and reported
`NOT EXERCISED`, which is how I learned that **at `-O2` clang inlines a one-line
function template and emits no COMDAT at all.** Asking the general question —
which symbols are defined in more than one object — found none across all five,
other than `@feat.00`, a COFF feature flag every object carries.

A probe over four candidate constructs settled what survives `-O2`. A
polymorphic class template does: instantiating `Tagged<int>` emits its vtable,
its deleting destructor and its five-node RTTI chain into every unit that does.
Taking the address of a function template instantiation does **not** — clang
folds it. An `inline` variable does. A large `inline` function was inlined
anyway.

So the fixture gained `Tagged`, reached through a heap pointer because a stack
object's virtual call is devirtualised and emits nothing, and the gate now
reports **8 symbols defined in more than one object**, every one of them
reproducing. The check asks the general question rather than naming a symbol,
because a check that names one can only answer about the construct its author
guessed.

That sequence is the whole value of the check being in the harness rather than
in a sentence. The byte comparison was passing the entire time. What it was not
doing was covering the case the plan said to cover.

## What this does not show

- **Cost at scale.** No large C++ fixture, so the 122% is five units' worth and
  one of them dominates. Whether a real C++ tree's parse-to-compile ratio is
  better or worse than C's is unmeasured.
- **Real history.** Eleven synthetic patterns on five units. The same gap item C
  names for C, and wider here, because C++ history contains refactorings C has
  no vocabulary for.
- **Modules.** `import` changes the question completely: a C++20 module emits an
  interface artifact, which is the case Swift and C# are in and where this
  module would have less to do. Untouched.
- **Templates at the depth that hurts.** `twice` and `Tagged` are one-liners. A
  header of expression templates or recursive metaprogramming is where "more of
  the implementation is interface" stops being a sentence and starts being most
  of the file, and a five-line Collection cannot show it.
- **Anything about build time.** [014](../014-deferred-derivation/RESULT.md)'s
  question asked of a language this experiment has only sized.

## Run it

```bash
bash experiments/015-cpp/run.sh
```

Needs `cargo build --release` first, plus `clang`, an MSVC toolset with C++
headers and a Windows SDK. Override `CLANG`, `VCTOOLS`, `WINSDK` or `SDKVER` to
point it elsewhere. It writes only to `$TMPDIR/librarian-015`.
