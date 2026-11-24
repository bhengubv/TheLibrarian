# What version 1 is

Decided 2026-11-06, after Plan 6 and experiments 037 to 042.

Version 1 is **the catalogue, the C and C# routes, and the cost printed on
every build**. It is not a claim to be faster for C, because on real C history
it is not, and the number is in the output rather than in a footnote.

## The one sentence

> A build that recognises work by its substance, hands back the byte-identical
> artifact when it has seen it before, refuses to guess when it cannot answer,
> and tells you what asking cost.

Every word of that is measured. Nothing in it says "faster".

## What version 1 claims, with the measurement

| | |
| --- | --- |
| **It never serves a wrong artifact.** | **15,390 units** served from the shelf across five 100-commit replays compiled to byte-identical objects: 3588 (020, Windows), 3361 (037, Linux, JSON route), 3301 (037, own-parse route), 3103 (037, published policy), 2037 (041, C++). Zero missed changes in all five. |
| **It never rebuilds more than the timestamp rule.** | The subset gate held on every commit of every replay. Identity's rebuild set is always a subset of Make's. |
| **It avoids most of what Make rebuilds, in C.** | 73.1% of unit rebuilds over 99 commits on Windows; 71.3% on Linux; 54.7% by the own-parse route. **37.1% on C++**, where the tree's compiles are 11 ms. |
| **It costs more than it saves, by the shipped route.** | 4.53x the wall time on Windows, 6.15x on Linux, 2.18x by the own-parse route, **7.29x on C++**. The bar is `D < C(1 - R/S)`, which on Linux is **74.8%** of a compile; the shipped derivation costs **387%** on libuv and **227%** on re2. |
| **It wins for managed code.** | Recognition is 4.2 ms against a 5.5 s compile — 1313x — and a build that recognises nothing pays 0.2% for the bookkeeping. |
| **It says what the machine is and what is being withheld.** | 14 measured facts, an identity over the facts alone, and the imposed limits listed with what lifting each would be worth. It lifts none of them. |

## What is in

- **The Catalogue.** Content-addressed, persistent, grows across runs, with the
  fingerprint index that makes a warm question cost 0.2% of a compile.
- **C**, through three derivation routes, all three gated over real history:
  - `--derive ast-json`, the published route. Someone else's compiler, its AST
    as JSON. Correct, measured, expensive.
  - `--derive own-parse`, our own compiler in process. 54.7% avoided at 2.18x,
    with the three defects 038 found fixed and both gates passing.
  - `--derive libclang`, the AST walked where it is. 026's route, in `src/`
    since [042](../experiments/042-the-libclang-scheme-on-windows/RESULT.md),
    needing a libclang shared library and saying so when there is none.
- **C#**, the route the project started from and the one that pays.
- **A compiler of our own for C**, which builds libuv and passes libuv's own
  test suite at parity with gcc's build of the same units.
- **Assessments**, measuring rather than listing: the cache hierarchy and what
  shares it, memory copy bandwidth, and what a stat and a 64 KB read cost in a
  named directory.
- **The scheduler's one number** — how many compilers to run, from physical
  cores and the unit count, with the imposed filesystem proposed and not acted
  on.
- **The determinism gate**, passing for C, C# and Swift on Windows and Linux.
- **The shared-header shelf**, which makes our own compiler build libuv 2.5-3.1x
  faster, **off by default**, because it is our compiler only and the rest of
  the product does not depend on it.

## What is deliberately out

- **Eight of the ten languages.** C++ now has a replay over real history
  ([041](../experiments/041-a-cpp-tree-replayed/RESULT.md)) and 034 measured
  its front end, but only through the JSON route and only on one ordinary
  tree; the other seven are design work with no code behind them. The
  language range is a plan, not a claim.
- **A shared or remote catalogue.** Every figure here is one machine's.
- **Accelerator enumeration.** `accelerator.gpu` and `accelerator.inference`
  are still `unmeasured`, and that is the honest answer rather than a gap
  quietly filled in.
- **The clang plugin route.** It is the only route measured inside the bar
  (8-13%), and it needs an LLVM built with `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS`.
  That is an environment decision and it is not taken here.
- **Energy.** Processor time is measured with a job object and a control that
  refuses a reading it cannot reproduce. It is not joules.
- **Lifting anything.** Assessments proposes. A person decides.

## What the version number means to a catalogue

A catalogue written by version 1 is readable by version 1. These are the
strings that make that true, and changing any of them is a new version:

| | |
| --- | --- |
| machine description | `librarian-description-v4` |
| unit fingerprint | `librarian-unit-fingerprint-v2` |
| the JSON route's rules | `declarations-v5-typedef-tags-enum-constants-anonymous-positions-macro-locations` |
| the own-parse route's rules | `own-parse-v2-publish-rows-macros-tested-bodies` |
| the libclang route's rules | `libclang-v1-cursor-subtree-typedef-tags-enum-constants` |
| the fingerprint index kinds | `unit-fingerprints`, `unit-fingerprints-own-parse`, `unit-fingerprints-libclang` |
| the unit name | `librarian-unit-name-v2` |

The machine description moved twice inside version 1, from v2 to v3 to v4, as
the inventory grew to cover the graphics unit, the panel, the links and then
the cache hierarchy. Each move was deliberate and each one cost every catalogue
written before it: a description that omits a resource is not a smaller version
of one that includes it, so nothing recorded against the old one is allowed to
answer for the new.

A route's rules string and its index kind are both in the key space, so three
routes share one catalogue without any of them answering for another. That is
what makes a route a route rather than a fork of the product.

## What would make it version 2

One thing: **the inequality cleared for C on a real tree, with both gates
passing.** `D < C(1 - R/S)`, measured, on history nobody chose to flatter it.

Version 1 ships without it, with the number printed. That is the whole point of
printing the number.

## What this version is honest about

- The kill criterion "the bookkeeping costs more than it saves" **fires for C
  by the shipped route** and is unresolved rather than cleared. 038's own-parse
  route narrows it to 2.18x and does not close it.
- Anything that makes compiling cheaper makes identity's case worse. That has
  now happened six times — a precompiled header, Linux, our own compiler, the
  shared-header shelf, the published policy, and a C++ tree whose units
  compile in 11 ms — and it is a property of the ratio rather than a run of
  bad luck.
- The policy that makes the key free avoids nothing: 362 rebuilds against the
  timestamp rule's 362, because it never spends a parse on the question. The
  saving and the cheapness are the same resource spent twice.
