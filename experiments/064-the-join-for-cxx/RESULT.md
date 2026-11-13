# Experiment 064: the join, for C++

Fixtures: a six-unit tree written for this experiment (`tree.sh`), and
tinyxml2 as experiment 061 holds it
Toolchain: `librarian cxx` for the objects and the keys; `clang 21` targeted
at `x86_64-unknown-linux-gnu` as the assembler; libstdc++ 13 from Ubuntu 24.04
under WSL 2, read over UNC
Harness: `join.sh` (15 gates), `real.sh` (10 gates), `cost.sh` (the timings)

## The question

The two halves of this project did not meet for C++. One half works out what a
file publishes and whether it moved; the other compiles. For C they have met
since [038](../038-wiring-the-own-parse-key/RESULT.md): `build-c --policy
published` makes the object and the key out of one parse, and recognises a unit
whose key is already held. For C++ there was no key at all. `librarian cxx`
compiled, and that was the end of it.

So: can a C++ unit be keyed by the same compiler that compiles it, and will a
build then skip the units that did not really change?

## What was built

| | |
| --- | --- |
| `cxx::ast::SurfaceRow` | one row of the published surface, per declaration, filled by the parse that produces the tree |
| `cxx::publish::attach` | those rows, into the lowered `cc::ast::Unit`, so `cc::publish`'s closure can read them |
| `cxx --publish-key`, `--publish`, `-H` | the key, the surface and the file list, as `cc` has had them |
| `cxx::driver::run_capturing` | one call, in process, returning the object, the key and every file opened |
| `interface::own_parse` | dispatches on the source's extension, so one function serves both front ends |
| `build-c` / `build-cxx` | one command, the front end chosen per source file |

**A C++ ROW IS A DIGEST OF ITS DECLARATION'S TOKENS, not a rendering of a
type.** The C front end renders the type, which is finer: two declarations of
the same type render identically however they were spelled. C++ cannot use that
road, because the tree everything lowers to is the C one. It has no `const`, no
`T&` and no notion of a class, so `void f(const T&)` and `void f(T*)` would
render the same: two overloads, two symbols, one key, and a change that reaches
a dependent without moving anything. Tokens say everything the spelling says.
Comments and indentation are not tokens, so they move nothing; a renamed
parameter moves the key where it need not, which costs a rebuild nobody owed.

`DeclRow` therefore carries an optional front-end rendering. The C parser leaves
it `None` and nothing about the C path changes.

## The six units, and who reads what

    shared.h   a b c        maths.h   b d        text.h   e f

Six rather than one, because the claim is about SKIPPING and a one-unit tree
cannot show a skip. tinyxml2 is two units, so it cannot either.

## What the build decides, under each policy

`published` never spends a parse on a question: the cheap fingerprint over a
unit's closure recognises, or the unit is compiled and its key falls out of that
same compile. `eager` spends a parse when the fingerprint misses, and asks the
key. They differ on exactly the two cases the key exists for.

| the edit | `published` | `eager` | what `make` does |
| --- | --- | --- | --- |
| nothing | nothing rebuilt | nothing rebuilt | nothing rebuilt |
| a comment in `shared.h` | **a b c** | nothing rebuilt | a b c |
| a declaration nobody uses, in `shared.h` | **a b c** | nothing rebuilt | a b c |
| `Config::height` becomes `long` | a b c | a b c | a b c |
| `doubled`'s body, in `maths.h` | b d | b d | b d |

Both policies rebuild exactly the readers of a real change and nobody else,
which is the half that must never be lost. The two rows in bold are the price of
`published` not asking: its fingerprint is over bytes, and a comment moves
bytes.

**15 of 15 gates pass**, including that every object taken off the shelf is
byte-identical to one compiled on the spot, and that two cold builds produce the
same six objects.

## What it costs, for the edit the two policies answer differently

A comment added to `shared.h`, five runs each, alternating (`cost.sh`):

| | wall, ms | units rebuilt |
| --- | --- | --- |
| `published` | 179.8  175.5  175.3  170.9  168.1 | 3 of 6 |
| `eager` | 71.0  72.7  71.0  63.2  72.4 | 0 of 6 |

Asking is two and a half times cheaper than rebuilding here, and that is a fact
about this corpus rather than about the idea. A compile of one of these units is
about 46 ms, of which about 36 ms is the assembler process, measured as the
difference between `-fsyntax-only` and `-c` in the same conditions so that
process startup cancels. Six parses cost about 16 ms in total, measured as the
difference between the comment case and the untouched case. On a corpus where
code generation dominates, the balance would move:
[038](../038-wiring-the-own-parse-key/RESULT.md) measured our parse at 93-109%
of our own compile for libuv's C units.

The first two runs of this measurement said 290 against 74, and then 182 against
179, which is why it is five runs with every one printed rather than a number in
a sentence.

## The same thing on real C++

tinyxml2's library unit, through the same command. Its header is 2400 lines and
it opens libstdc++'s C headers; the whole published surface is **657
declarations, of which 100 are used**, over 719 macros, with 13 declarations
carrying no citable name.

| | |
| --- | --- |
| cold | compiled and keyed by our own compiler, nothing fell back, 3.0 s, a 236,464-byte object |
| nothing touched | recognised, and the object off the shelf byte-identical, 50 ms |
| a comment in `tinyxml2.h` | `published` rebuilds it, its fingerprint being over bytes |
| the key, after a comment | unmoved |
| the key, after a class nobody uses is added | unmoved |
| the key, after `StrPair::_flags` becomes `long` | moved |
| the key, after an inline body in `StrPair` changes | moved |

**10 of 10 gates pass.** The last four ask our compiler for the key directly
rather than through `--policy eager`, and the reason is worth stating: under
`eager` the OBJECT comes from the toolchain's compiler, not ours. An eager build
of tinyxml2 on this host would be measuring whether clang can compile for Linux
against WSL's libstdc++ over UNC, which is a fact about clang.

50 ms for the recognised build against 3.0 s for the cold one is a sixtyfold
difference on ONE unit, and one unit is the least favourable case there is:
nothing is amortised, and the whole of the bookkeeping is paid once.

## What is NOT claimed

- **The C build path's replay was not re-run.** This touched code the C path
  shares: `DeclRow`, `render_row`, `interface::fingerprint`, and both drivers'
  argument handling. `cargo test` (458), experiment 062's mangling comparison
  (37 of 37 names identical to g++), 061's tinyxml2 suite (528 pass, 0 fail,
  identical to g++ on every case) and 033's libuv build (35 of 35 units) all
  pass. 020's replay, which is the gate that would catch a wrong recognition on
  C, needs a LINUX `librarian`, and there is no Rust toolchain in this WSL
  installation. Named, not measured.
- **Not that a C++ key is as sharp as a C one.** A token digest moves for a
  renamed parameter, a reordered pair of members, and a changed default
  argument. Each of those costs a rebuild that a rendering of the type would
  not. The direction is the safe one.
- **Not that libstdc++ is in the key.** It sits outside the project root, so the
  closure excludes it exactly as it excludes glibc for C, and what stands in for
  it is the compiler version in the identity. A libstdc++ upgraded in place
  without its version changing would not be noticed.
- **Not that C++ exceptions work.** `try`, `catch` and `throw` are still refused
  by name. tinyxml2 does not use them; the next tree might.
- **Not a measurement of a large C++ tree.** Six synthetic units and one real
  one. The shape of the result would not change with more units; the numbers in
  the cost table would.

## One defect this found, in the C path

`interface::fingerprint` writes `absent` for a closure path it has no content
hash for, which is right for a file that was deleted and wrong for one that was
never collected. `collect_headers` went by extension and knew `.h`, `.hh`,
`.hpp` and `.inc`. A project header spelled `.tcc` or `.hxx`, which is C++ and
is why this surfaced here, was therefore written into every fingerprint as a
constant, and an edit to it moved nothing. It now hashes the file from disk, and
`absent` means absent.

## How to run it

```
bash join.sh     # the six-unit tree, 15 gates, both policies
bash real.sh     # tinyxml2, 10 gates
bash cost.sh     # what the comment costs, N runs each, alternating
```

`join.sh` and `cost.sh` need `clang` on the path, for the assembler. `real.sh`
needs that and WSL with `g++`, for the C++ include path and for experiment 061's
tree. `N=` overrides the run count.
