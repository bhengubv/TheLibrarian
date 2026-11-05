# Open questions

Not yet decided. Listed so that none of them gets settled by accident.

## What an identity actually covers

**Partly answered.** `librarian-identity-v1` is implemented in
[src/identity.rs](../src/identity.rs) and demonstrated in
[experiment 004](../experiments/004-recognition/RESULT.md): a sorted, labelled
stream over the command, each input's normalised content by path, declared
environment including toolchain version, and the machine Description. No clock
anywhere in it.

**Answered for dependents.** A work's identity carries the *interface* each of
its dependencies publishes, never their artifacts, so a change confined to a
dependency's invisible part stops at the boundary. Implemented in
[src/citations.rs](../src/citations.rs) and measured in
[experiment 006](../experiments/006-propagation/RESULT.md): six of nine change
patterns rebuilt the dependency and left the dependent on the shelf.

What remains open is the narrower half below — the substance of an input, as
distinct from its bytes. The scheme currently hashes whole files, so a comment
edit changes the identity of that project's own build. That is correct and
conservative, and it is the remaining imprecision: the comment edit stops
propagating to dependents, but it still recompiles the project it was made in.

**Now with a number, for C.**
[Experiment 008](../experiments/008-c-determinism/RESULT.md) measured which
units a header change genuinely moves, by comparing object bytes rather than by
reasoning about the source. Eight of forty-five across nine change patterns on a
five-unit program; on a 49-unit program, a comment added to the shared header
moves nothing and costs twelve seconds.

That is the size of this question in C: whole-file hashing of a shared header
makes every one of those units change identity, so the conservative scheme
recognises none of them. Narrowing the substance of an input is not a
refinement here — for C it is the whole saving.

**Answered for C, and the answer has a boundary.**
[Experiment 009](../experiments/009-translation-unit-identity/RESULT.md) decided
it: a translation unit is keyed on its preprocessed form, because the
conservative alternative is no cheaper and strictly less precise. That recovers
comment edits and macro definitions exactly — a changed macro moves precisely
the units that expand it.

It recovers **nothing** on an added declaration, or a declaration changed that a
unit does not use. The expansion of every includer contains the whole header, so
its text really did change. This is the boundary of the question: no refinement
of *what a unit reads* crosses it, only *what a unit uses*, which is the next
section.

The hard question, and the one everything else rests on.

For a unit of work, the identity must include the substance of its inputs, the
command, the environment, and the machine Description. What counts as
*substance* differs per language and is the whole difficulty: in C it is roughly
the preprocessed text, but the interesting case is narrower than that, because a
change to a function body in a header should not change the identity of anything
that only sees the declaration.

Getting this wrong in either direction is fatal — too wide and nothing is ever
recognised, too narrow and we serve a stale result and call it a cache hit. The
second failure is worse because it is silent.

## Interface extraction for native code

The missing piece that makes the whole thing worth building, and nobody has done
it for native code. Strip what dependents cannot see, hash what remains, and a
change confined to the invisible part stops there.

Open: whether this can be done on unmodified C and C++ sources, or whether it
needs the compiler's own view of the translation unit. The second is more likely
and is also the version that fits principle 4 — one system, not two that forget
each other.

**It is now known to be the only route, rather than the better one.**
[Experiment 009](../experiments/009-translation-unit-identity/RESULT.md) measured
the best available answer to "what does this unit read" — hashing the exact
preprocessed text — and it still rebuilds all 49 units of a 49-unit program when
a declaration nobody calls is added to the shared header. Identity over inputs
cannot reach that, however exact, because the text of every unit genuinely
contains the new line. Only knowing which declarations a unit *uses* can.

**Answered for C.** It needs the compiler's own view, and it works:
[experiment 010](../experiments/010-native-interface-extraction/RESULT.md) gets 2
wasted rebuilds across 290 decisions where reading the whole input wastes 160,
with zero missed changes, and is exact over the 49-unit program's 245 decisions.
Each declaration is keyed on its own AST subtree; each unit cites only what it
uses.

What is now open is not whether it can be done but **what it costs**, and that
question has moved. The steady state is answered:
[experiment 011](../experiments/011-when-to-derive/RESULT.md) remembers a key
against a fingerprint of the bytes it came from, so consulting is 0.2% of a
compile and every change scenario pays — **two of those six margins are
measurable**, and the other four are inside this machine's 35% resolution
floor, which 011's harness now measures in the same run and reports against.
All six point the same way, which is evidence about the direction and not about
any one magnitude.

**A cold build is at parity**, by deriving its keys off the critical path
([014](../experiments/014-deferred-derivation/RESULT.md)) — though total
processor time is 2.25x, so the work moved rather than went away. That parity
is also below the floor: 014 now measures its own and marks the cold row
*not measurable*, so "at parity" means this machine cannot tell the two apart
rather than that they are equal.

**And the common cases are 4–6x cheaper**, which was unmeasured until
[Plan 3's verdict](VERDICT-3.md) was written: every change scenario in 011 and
014 edited the shared header, so the whole set measured the one case where the
over-broad fingerprint can answer for nothing.

**What is open is the header change**, a loss of 7% to 25%. Deriving costs about
one compile of these units, so 49 derivations to avoid 49 compiles cannot win on
this fixture. Two things could fix it: sharing the compiler's parse, or units
large enough that compiling dominates parsing — and the second cannot be shown
on a five-line Collection.

**Answered, and the answer is the bad one.** The deciding question was how often
a shared header is actually edited, since the loss applies only to that case.
[Experiment 016](../experiments/016-libuv-fan-in/RESULT.md) measured it over
libuv's 5719 commits: **35% to 46% of the commits a Windows build cares about
touch a shared header** — 46.1% over all history, 35.0% over the last 200. The
loss is not a corner. It is roughly every other relevant commit.

What is still open is the half of it that decides whether that matters:

- **Does compiling dominate parsing at real unit sizes?** Every loss figure is
  set by a ratio measured at 0.83 on five-line units, where it is 0.83 by
  construction. libuv's median unit is 8.7 KB and its largest is 111 KB. This
  is the cheapest measurement left in the project and the one most likely to
  change a published conclusion — [Plan 4](PLAN-4.md) item A.
- **Which of those shared-header commits move object bytes?** **Answered.**
  [037](../experiments/037-the-replay-on-linux/RESULT.md) hashed every object
  across 99 commits of real history: of the **333** units the timestamp rule
  rebuilds across the 11 commits that touch a shared header, **18 moved an
  object** — so **94.6% of those rebuilds are unnecessary**, and on **4 of the
  11 commits no object moved at all**. Three of those four are commits where
  identity recognised *every* stale unit and was right about all of them, and
  still paid six to eight seconds against the rule's one. 016 counted these
  commits and said it could not tell a comment edit from a real change; this is
  that distinction, measured against object bytes rather than reasoned about.

**The first of those two is answered, and the answer is yes with a
condition.** [Experiment 035](../experiments/035-where-the-time-is/RESULT.md)
compiled every unit of two real trees under each tree's own cmake flags and
weighted the ratio by the time each unit actually costs rather than counting
each unit once. It moves: **70.1% to 58.5%** on libuv and **76.3% to 68.3%** on
a C++ tree, both under the 77.1% bar. The mechanism the move depends on is also
measured now rather than inferred from two units — extraction is nearly
constant per unit, 40 to 57 ms whatever its size, so extraction per kilobyte
falls **22-fold** across the distribution.

The condition is the optimisation level, and it is not a detail. On a debug
build the same arithmetic moves the figure **90.6% to 88.2%** and fails either
way, and the share of a build's time spent in units where a derivation is
cheaper than the compile it avoids is **73.1% optimised against 19.7% debug**.
So compiling dominates parsing at real unit sizes *when the compiler is
optimising*, which is the build a project ships and not the build a developer
spends the day in.

**And it is a Linux answer.** [036](../experiments/036-windows-denominator/RESULT.md)
re-ran 029's seven levels against the Windows SDK: libuv's median unit costs
**81-93%** of its own compile to parse there and clears at no level at all,
because the compile is dominated by the same `windows.h` parse the derivation
pays for — the parse is flat at 337-354 ms and so is the compile. Only the
109 KB unit clears, 40-59%. So the question above has two answers depending on
the platform, and the platform is the larger term.

One thing cuts the other way and carries a condition: **67.4% of libuv's
history touches nothing a Windows build reads.** Under a replay that checks out
each commit — CI, or switching branches — every modification time moves, so the
timestamp rule rebuilds all 37 units and identity rebuilds none. Edited in
place, those commits are a tie rather than a win.

**Answered for C++, and the ceiling has a number.**
[Experiment 015](../experiments/015-cpp/RESULT.md): 9 wasted rebuilds of 55
against 37 for hashing the preprocessed text, zero missed changes, determinism
passing with the same single flag C needed. Templates were not the problem —
every row that touches them is exact. The ceiling is a class being published
whole (4 of the 9) and an overload set being folded under its name (5 of the 9),
and only the first has a cheaper answer available.

**What is open for C++ is narrower than the language.** Splitting a class's
layout from its members' bodies would make the inline-method row exact, and that
is unbuilt design work rather than an unknown. Template-*heavy* code is the real
unknown: one-line templates are exact, and a header of expression templates is
where "more of the implementation is interface" stops being a sentence. Modules
change the question entirely, since `import` produces the interface artifact
Swift and C# already hand over.

**Half of that unknown now has a number, and it is the cost half.**
[Experiment 034](../experiments/034-cpp-front-end/RESULT.md) put a header of
expression templates on a density gradient and measured what a parse costs
against what the compile costs: **13%**, with clang's own front end at
**7.1%** of its own compile — the cheapest case this project has measured in
any language, because an expression template's dearness is the optimiser
collapsing the tree it built and a parse pays none of that. The same
experiment found the opposite at the other extreme: a unit of pure
metaprogramming is **99.6%** front end, so a parse pays all of it, and it has
**five times** the template specialisations of the expression-template unit.
Template count says nothing; whether an instantiation has a body to emit says
everything.

**The precision half is untouched.** 034 measured no keys and ran no replay, so
whether an expression-template header's published surface is separable at all —
the actual "more of the implementation is interface" question — is exactly as
open as 015 left it.

[Experiment 006](../experiments/006-propagation/RESULT.md) added a number to the
other side of this question. Consuming a toolchain's own interface artifact works
and it is imprecise: the .NET reference assembly keeps internal types, because
the toolchain cannot rule out `InternalsVisibleTo`, so one of the nine change
patterns propagated when nothing visible had changed. The ceiling for that
experiment was 7 of 9 and the tool reached 6 — and the missing row was decided by
the artifact, not by us.

So the choice is not only about native code, where no artifact exists. Even where
one does, extracting the interface ourselves is worth measurable precision.

## Scheduling

Principle 5 says cost in every dimension. Unresolved: whether the scheduler is
part of TheLibrarian or a separate consumer of the Catalogue. The interface it
needs may constrain the Catalogue's design, which is the reason it is listed
here rather than simply postponed.

The old reason for postponing it — that it could not be measured before the
determinism gate passed — has expired; the gate passes for three languages. See
[DECISIONS.md](DECISIONS.md) for the ground it is deferred on now.

## Where the first measurement runs

The build host, the laptop, or a handset. Each answers a different question, and
the honest sequence depends on which claim we want evidence for first.

## Editor integration

The query interface is the natural shape, and pairing with an open-source editor
build is the stated goal. Open: whether TheLibrarian serves the existing language
server protocol or its own, and whether existing per-language servers are
consumed or replaced.

## Relationship to existing toolchains

Whether TheLibrarian drives existing compilers as processes to begin with, or
owns the front ends from the start. Driving them is faster to prove and makes the
determinism gate testable almost immediately; owning them is the only way to
reach interface extraction and persistent compiler state.

Most likely both, in that order — but that is not yet a decision.

**There is now a measurement on this side of it.** Driving clang as a process
means a cold C build parses every unit twice, once to compile it and once to key
it, and that is the cost
[experiment 014](../experiments/014-deferred-derivation/RESULT.md) could move off
the critical path but not remove.
One parse producing both the object and the key is not available to a caller of
`clang -c`. So the argument for owning the front end has stopped being an appeal
to principle 4 and become a number — which is the form this project said it
would require.
