# Architecture

Nine modules. The Catalogue is the product; the others exist to fill it and to
keep what is in it honest.

```
        Assessments ──────── Description ────────┐
     (what the machine is)                       │
                                                 ▼
        Collection ────────────────────────▶ Compilations
     (frozen test inputs)                        │
                            Units ───────────────▶│
                 (what one unit reads,           │ work units
                  where the language             │
                  will not say)                  │
                        Interface ───────────────▶│
                 (what a header publishes,       │
                  per declaration)               │
                        Citations ───────────────▶│
                 (who cites whom, and            │
                  what they read of it)          ▼
                                             Catalogue
                                   (identity ▸ outputs + interface)
                                                 │
                                                 ▼
                                           Benchmarking
                                      (two axes, N runs)
                                                 │
                                                 ▼
                                            Marginalia
                                   (measurement + machine state)
```

## Assessments

Inventories every hardware resource on a device, then determines for each one
whether its limit is physical or imposed.

Output is a **Description**: the measured truth about the machine, in a form
every layer above can consume. Not a datasheet, not a vendor declaration —
measurement.

The module reports two classes of limit and never conflates them. See
[ASSESSMENTS.md](ASSESSMENTS.md).

## Access

What this process may actually use of the machine Assessments just described,
which is a different number and was missing.

**The defect this module exists for.** Started under a Windows affinity mask
of two processors - the mask read back as 3 against a system mask of 255, so
the restriction was provably in force - Assessments reported `cpu.logical 8
physical` and `imposed: none found by the checks that ran`, while six of the
eight were unreachable. It answers what the machine HAS. Nothing answered what
the process may REACH, and every layer above plans against the first number:
`--jobs auto` starts eight compilers on two processors.

Five rows, each of which can be put in force and seen to fire:

| row | the limit |
| --- | --- |
| `access.cpu` | how many of the machine's logical processors are reachable |
| `access.cpu_rate` | a job object's or cgroup's ceiling on processor time |
| `access.memory` | a job object's or cgroup's ceiling on memory |
| `access.priority` | where the process sits in the scheduler's queue |
| `access.throttle` | whether the platform is deliberately running it slowly |

**Three of the five are the process's own and are lifted; two are not and are
named.** An affinity mask, a priority class and an execution-speed throttle
belong to the process: `librarian free --apply` widens them, a child inherits
the widening, and the same workload is run before and after because a lift
that moves a row and not the machine is not a lift. A job object's rate and
memory caps were set from outside and cannot be relaxed from inside by
anybody, so those carry their owner instead of a pretence. Nothing in this
module touches a system setting, a security setting or another process.

**Proved on both platforms, against restrictions really in force.** The five
rows are put in force and seen to fire, and seen not to fire when nothing is:
`tools/hostages.sh` asks 15 questions and `tools/freed.sh` 10, and both ask
all of them on Windows AND on Linux. Each platform restricts a process its own
way and both are known here, so neither is the platform where the questions
are skipped.

| limit | Windows | Linux |
| --- | --- | --- |
| affinity | `start /affinity 3` | `taskset -c 0,1` |
| priority | `start /low` | `nice -n 10` |
| rate cap | a job object it creates | `systemd-run --user CPUQuota=20%` |
| memory cap | a job object it creates | `systemd-run --user MemoryMax=512M` |
| throttle | a per-process EcoQoS state | none, and that is the answer |

**It took a native Linux build to get there, and until that existed none of
the Linux branches had executed once** - they compiled under `cfg` and were
never run, which is the same shape as this project's declared gap about
`crate::gpu`'s Linux loader. The parsing is still separated from the files and
tested against text captured out of Ubuntu-24.04, including restricted
captures, because those tests run on either host and catch a format
misreading without a distro; the live run is what proves the paths.

**Four things were measured rather than assumed and each changed the design.**
A process in `init.scope` cannot move itself into a cgroup it creates, even
under a slice it owns - the common ancestor is the root and the write is
refused - so the route is `systemd-run --user`. A bare `systemd-run` sends the
unit's output to the journal and the gate read nothing, which looked exactly
like a detector that had not fired; `--pipe` is required. `RLIMIT_NICE` is 0 on
an ordinary account, so the Linux priority lift is REFUSED and the right
behaviour is to try, fail and name CAP_SYS_NICE as the owner. And cgroup v2
gives the root no `cpu.max` at all - `init.scope` has one and
`/sys/fs/cgroup` does not - so a reader that looked at the mount point would
have reported `uncapped` on every machine forever.

**What is still unproved, named rather than left to be found:** cgroup v1.
This machine is v2 only, so `quota_in_v1` is tested against the documented
format and not against a live v1 hierarchy. And these paths are proved on one
Linux, not on every Linux.

**Every row is a reading, not a fact**, so none of them enters a work identity
and no catalogue is invalidated by this module arriving. The same source under
a two-processor mask produces byte-identical objects and merely takes longer,
which is Assessments' own rule: an identity is over what can change an output,
not over what can change a cost. `access.memory` is the one row that can
change an output - a compiler that cannot allocate produces no object - and it
is still a reading, because the ceiling belongs to whoever launched the
process and not to the machine.

## Linker and Packager

**The chain from the processor backwards.** Working out where every language's
build ENDS, rather than where it starts, is what produced these two: the last
step that is ours is a linker for five of the ten and a bytecode container for
the other five, and there are far fewer of each than there are languages.

`librarian stages` prints the whole map.

### Linker - two protocols for five languages

C, C++, Rust and Swift all hand off to the **platform's** linker. Rust and
Swift ship none; they invoke the C toolchain's driver, which calls `ld`, `lld`
or `mold` on Linux and `link.exe` or `lld-link` on Windows. **Go does not**: it
has its own `cmd/link`, never touches the system one for a pure-Go build, and
its archives hold Go object files rather than ELF, so the system linker could
not read them.

**The split is by protocol and the classes are not named after languages**,
because the membership is a default rather than a property: cgo moves Go onto
the system linker, and Rust or Swift can be pointed straight at `lld`. A pair
of classes called `Native` and `Go` would be wrong the first time either
happened.

**On an ELF host the step is ours end to end.** `OwnLinker` hands the inputs to
`crate::elf`, which reads the objects, pulls the archive members it needs to a
fixpoint, applies the relocations, builds the global offset table and the
thread-local template, writes the ifunc table glibc's startup applies, and
emits the executable. `cc::driver` links through it, and `src/cc/check.sh`
links and RUNS **394 programs against static glibc that way: 394 passed, 0
failed.** The platform is asked only where its own `crt1.o`, `crti.o`,
`crtbeginT.o`, `libc.a`, `libgcc.a` and terminators live - that query returns a
path, and no other linker is in the chain.

Three defects stood between a link that completed and a program that ran, and
each was silent in a different way. A `.tbss` section advanced the data cursor
by its **file** length rather than its memory length, so the uninitialised half
of the thread-local template overlapped the global offset table; the slot it
landed on was `__rela_iplt_end`, so glibc's ifunc loop compared a start above
its end, ran zero times, left all 37 slots null, and the program called address
zero. Initialised and uninitialised thread-local sections were laid out
interleaved, which `PT_TLS` cannot describe - it has one file length and one
memory length, so every `.tdata` must precede every `.tbss` or an initialised
variable reads zero in every thread. And sections were placed **object by
object instead of grouped by name**: glibc builds `_init` from `crti.o`'s
prologue and `crtn.o`'s `add $8,%rsp; ret`, so four hundred objects came
between the two halves and `_init` fell into its own padding, two zero bytes
that decode as `add %al,(%rax)`. A linker groups input sections by name and
concatenates each group in command-line order; ours now does.

`libm.a` on a GNU system is a **linker script** rather than an archive -
`GROUP ( libm-2.39.a libmvec.a )` - so `crate::elf` reads `INPUT` and `GROUP`
and expands them. A `-lfoo` inside one is refused by name, because this linker
is given its inputs as paths and has no search path to resolve that against.

`SystemLinker` builds a command line for the platform's linker and is what runs
on **Windows**, where the output would have to be PE/COFF and this tree cannot
write that yet. That is the whole remaining distance on this protocol, and
`PROTOCOLS` records it as `Partly` naming exactly that.

### Go's own protocol - the reader is no longer the gap

`crate::goobj` reads Go's object format. What `go tool compile -o x.o` writes is
not an object at all: it is an **`ar` archive** holding `__.PKGDEF`, the export
data another compilation reads, and `_go_.o`, the object - and `crate::elf`
already walked `ar`. Each member then opens with a **text preamble** rather than
a binary header, so the magic sits 147 bytes into a real file and a reader that
checks byte zero sees `go objec` and reports the wrong kind of file. The magic
itself is ` go120ld` on a **1.27.3** toolchain, because it names the format
revision and not the release; the toolchain version is in the preamble.

`librarian goobj` agrees with `go tool nm` on every named symbol and kind in a
real object - `main.main` as text, `main..inittask` as no-pointer data,
`go:cuinfo.*` as DWARF unit info, and `gclocals<middot>g5+hNtRBP6YXNjfog7aZjQ==`,
the **content-hashed** symbol the first version of the reader silently skipped.
Go keys those on content exactly as this project keys a unit on content, which
makes them the most interesting rows in the file and the worst to drop.

The symbol-kind table was written from memory first and every wrong name read
like a real one: it called `main..inittask` a string where it is no-pointer
data, and a one-line program's DWARF entries "go func". `go tool nm` printing
`D` for the first of them is what caught it. It is pinned to
`cmd/internal/objabi/symkind.go` now, with a test that also rules out the three
names it used to give.

**What is still missing for Go is not the reader.** A Go executable is not the
sum of its objects: the runtime reads `runtime.pclntab` and a moduledata at
start-up to find functions, types and interface tables, `cmd/link` synthesises
both, and without them the runtime cannot take its first step. `GoLinker` still
refuses - and its refusal now names *that*, having previously named the reader.
A test used to pin the refusal to the words "object format" and "ELF", which
was right while the reader was the gap and became a stale sentence the day the
reader landed; the test pins `pclntab` and `moduledata` now.

### The fourth container - Ark bytecode

`crate::abc` writes `.abc`, and `ark_disasm` - the SDK's own reader - reads it
back, prints our named record, attributes our method to it and disassembles both
bodies to `returnundefined`. That is the standard the other three containers are
held to: `javap -v -p` for a class file, CPython importing and running a `.pyc`.

**Every number in it was measured, not read off a page.** The published format
description covers bytecode **12.0.6.0** and the SDK installed here writes
**24.0.0.0**, so a writer built from the document would have been wrong about a
version it never saw. What the real file settled: the checksum is an Adler-32 of
everything from **byte 12** onwards, past the magic and past the checksum field
itself; `num_literalarrays` and the region header's four reserved words are
**`0xffffffff`** where they do not apply, so a writer putting zeroes there would
claim a literal array index at offset zero; a method's second `u16` is a **proto
index** set to `0xffff` because ECMAScript methods are untyped, which is why
nothing here needs a proto item; `returnundefined` is opcode **`0x65`**, read out
of the real file's own one-byte code item; and class items are **not aligned**,
the real file having put them at 140, 189, 239, 287 and 338.

Before writing a byte, the documented layout was used to parse the real file
field by field - every name decoded, every offset consistent, the method's code
item reading vregs 0, args 3, size 1. A layout that cannot read the real file
cannot write one either, and that parse is what turned the format from a
description into a measurement.

Not written: fields, literal arrays, annotations, debug information, line number
programs, try blocks. The register says all of that rather than leaving it to be
found - and it says only that now, because `crate::arkts` compiles ArkTS into
the container through `crate::arkbc`, so the missing front end this sentence
used to end on is no longer one of the gaps.

### The lower chain says how much of each step is ours

Every row below the Linker and the Packager - Emitter, Lowering, Binder, Parser,
Lexer - carries `ours_for` beside `languages`, because the two are different
questions and one boolean was blurring them. `languages` is the **scope of the
hand-off**: who shares this step, which is why the chain groups by hand-off
rather than by language. `ours_for` is what is written. The table reads `2 of 5`,
`1 of 5`, `3 of 10`, with `done` naming the gap, and a test refuses any row that
claims the whole step while covering a language it is not written for.

Only C, C++ and C# have a front end in this tree. `crate::scan` reads all ten
and is not a parser: it matches the top-level shapes it is shown, refuses
anything else, and reports the refusals. The one `ours` in the lower chain is the
**preprocessor** - C and C++, 2 of 2 - the row with the smallest scope.

### Packager - four containers for five languages

| container | last mile | languages |
| --- | --- | --- |
| CIL in a PE assembly | RyuJIT, at run time | C# |
| JVM class file | HotSpot C1/C2, at run time | Java, **Kotlin** |
| Ark bytecode | ArkCompiler, jitting or ahead of time | ArkTS |
| `.pyc` | **none** - CPython's loop reads it as data | Python |

**Kotlin sharing Java's container is the finding, not a tidiness.** kotlinc
stops at the same `.class` files `javac` produces, and past that point the JVM
cannot tell which language wrote them - so one JIT serves both, Kotlin's
declared route can read those files with `jvm-abi-gen`, and
[046](../experiments/046-kotlin-abi-and-rust-metadata/RESULT.md) had to keep
`inline` bodies in the published surface because the JVM inlines across the
unit boundary either way.

**Python is in this module rather than one of its own.** The step we would own
is the same shape - write bytecode into a container - and that a `.pyc` is
interpreted rather than compiled further is a fact about the runtime. It is
also the only row in the range whose incumbent already does content identity
by default: CPython has hashed the source to invalidate a `.pyc` since 2017.

**There is deliberately no universal module form.** The obvious shape is one
`pack(module)` and a type every language lowers into, and that type would be a
lie: CIL's metadata tables, a JVM constant pool and Ark's bytecode share no
structure. So the trait declares the container - what it is, who runs it,
whether we can write it - and the one class that can write its own container
takes its own language's form. `CilAssembly` is that one, and `crate::cs`
already produced the image it writes.

**Both registers are held to the code by tests**, including one that counts
all ten languages across the two and fails if any appears twice or none.

## Benchmarking

Before-and-after measurement, for the hardware and for the compiled output.

Owns three gates that the whole project depends on, documented in
[BENCHMARKING.md](BENCHMARKING.md):

- **Determinism.** Build the same input twice; outputs must be byte-identical.
  Passing for C#, Swift and C — each after turning off a different piece of
  embedded provenance, and C's pass holds only without debug information.
- **Variance.** Every number is N runs with a reported distribution. Implemented
  as `librarian measure`: a distribution needs at least two usable runs or it
  reports no measurement rather than a mean of one, a run that answered a
  different question than the arm asked is discarded *with its reason printed*,
  and volatile machine state is probed at both ends of every run — a run whose
  state moved is flagged and kept, because dropping the unstable ones would
  select for the quiet ones and report a spread the machine does not have.
- **Two axes.** Measure the cost of compiling *and* the speed of the result.
  Satisfied by construction on the recognition path, since what comes off the
  shelf is the byte-identical artifact the compiler produced — a proof rather
  than a measurement, and one that expires the moment this project generates
  anything itself.

It also answers principle 9, because a principle that has to be measured
continuously belongs in the tool rather than in a document. `librarian measure`
returns PASS or FAIL on it. See
[experiment 007](../experiments/007-variance/RESULT.md).

## Compilations

Front ends and lowering paths for the language range.

The contract is defined by the differences between languages, not by their
commonality. No language is the reference implementation that the others adapt
to. Specifically: C is not the shape of the system, and the fact that most
existing intermediate representations are C-shaped is a known failure to avoid,
not a precedent to follow.

A language is onboarded by supplying three things and nothing else:

1. **Identity.** How a unit of work in this language is reduced to an identity —
   what counts as its substance, and what is incidental. For C this is
   [Units](#units), and the answer took a measurement to settle.
2. **Interface extraction.** How to separate what dependents can see from what
   they cannot, so a change confined to the invisible part stops there. Swift and
   C# hand over an artifact; for C it is [Interface](#interface-extraction), and
   it had to be built.
3. **Lowering.** How the language reaches the target, consuming the Description.

If a language cannot be expressed in those three without widening them, the
contract is wrong and gets fixed. That is the point of running ten.

**C++ was the first real test of that, and the contract held.** Onboarding it
needed no fourth thing: identity and lowering came over unchanged, and interface
extraction needed four new rules inside the existing module rather than a new
shape ([015](../experiments/015-cpp/RESULT.md)). What it did expose is that
"interface extraction" has a part nobody had named — **which declarations in the
compiler's view are the author's, and which the reading unit caused to exist.**
C answers that with two flags. C++ answers it four ways.

## Units

What a single translation unit reads, in a language that will not tell you.

Swift and C# hand over a unit's inputs. C does not: a `.c` file's real inputs
are whatever the preprocessor pulls in, transitively, under the macros in force,
and `#if` decides that set. Only the preprocessor evaluates `#if`, so the answer
costs a compiler process however it is obtained.

Two schemes, both implemented, both safe — neither missed a real change in any
pattern at either Collection size:

- **closure** — the source plus every project header `-MM` says it opens, each
  hashed whole.
- **preprocessed** — the expansion itself, hashed as one thing.

The second is used, and the reason is that the first is **not cheaper**. `-MM`
runs the preprocessor too; it pays for an expansion and keeps a list of
filenames. With cost equal, precision decides, and the exact scheme wastes 160
rebuilds across 290 decisions where the conservative one wastes 258. Measured in
[experiment 009](../experiments/009-translation-unit-identity/RESULT.md).

**What neither scheme reaches is the point of the module's existence.** Add a
declaration to a shared header and every includer's expansion contains a new
line, so every key moves although no object does. That is not a flaw to be
fixed: the text really did change. It is the boundary of identity-over-inputs,
and crossing it means knowing which declarations a unit *uses* — interface
extraction, not identity.

## Interface extraction

Separating what dependents can see from what they cannot, where the language
provides nothing.

Swift emits a module interface and C# a reference assembly. C emits neither: a
header is pasted in as text, and the language has no statement of a translation
unit's public surface. This is the module the concept said does not exist, and
the kill criterion the project was built to test.

It asks two questions of the compiler's own AST rather than of a parser of our
own, because a second parser is a second opinion and the compiler's is the one
that counts:

- **What does this header publish?** One identity per declaration, over that
  declaration's own subtree, with positions and per-unit flags removed so that
  moving a declaration does not change it.
- **Which of those does this unit use?** The unit cites only those, so a change
  to a declaration it never refers to does not reach it.

Measured in
[experiment 010](../experiments/010-native-interface-extraction/RESULT.md): 2
wasted rebuilds across 290 decisions where hashing the whole preprocessed input
wastes 160, zero missed changes, and exact over the 49-unit program.

**Deriving a key costs about as much as compiling the unit**, and nothing about
the implementation changes that: `-fsyntax-only` alone is 83% of a compile on
these units, so the compiler's understanding is the work and code generation is
the cheap part. Serialising the AST — the cause the first result named — is 11%
of it.

So the key is not re-derived when it need not be. The Catalogue remembers
`fingerprint → key` over the bytes the key came from, and the compiler is asked
only when those bytes move. The steady state is **0.2% of a compile**, and every
change scenario costs less to decide than it avoids
([experiment 011](../experiments/011-when-to-derive/RESULT.md)).

**A cold build is at parity in the time anybody waits**, because the keys it
derives are needed by the *next* build and are derived off the critical path —
[experiment 014](../experiments/014-deferred-derivation/RESULT.md). Total
processor time is 2.25x: the work moved rather than went away, and both numbers
are reported for that reason.

**The two common cases are 4–6x cheaper than rebuilding.** Editing one
implementation file leaves every project header untouched, so 48 of 49
fingerprints still hit. That row was missing from every experiment until the
verdict was written, because all the change scenarios edited the shared header —
the one case where the over-broad fingerprint can answer for nothing.

**What remains a loss is the header change**, by 7% to 25%. Deriving a key costs
about what compiling one of these units costs, so spending 49 derivations to
avoid 49 compiles cannot win. No placement of the work fixes that — only sharing
the compiler's own parse, or translation units large enough that compiling
dominates parsing, and a five-line Collection cannot show the second.

Two things it will not do. It drops clang's own `isUsed` bit, which looks exactly
like the dependency relation and is not set for types, so trusting it would let a
struct field reordering move no key. And it refuses rather than guessing when a
type is spelled with its own source position in it, since that would put back
what dropping positions took out.

**C++ turned `isUsed` from a special case into the module's central problem.**
A reading unit can cause nodes to appear in a header's subtree, and C only ever
does it with flags. C++ does it structurally, and
[experiment 015](../experiments/015-cpp/RESULT.md) found four shapes of the same
fact — a usage flag, a template instantiation recorded as a child of its
template, a special member the compiler synthesised because some unit needed
one, and a `needsImplicit` bit saying it had not synthesised it yet. Each is
dropped, and each is safe to drop for one reason: what is dropped is derived
from what is kept. An instantiation is the pattern plus its arguments; a
synthesised copy constructor is a function of the fields. Nothing the author
wrote is in any of them.

All four were caught by the gate rather than by reading the compiler's
documentation, and until all four were fixed the tool **refused to key C++ at
all**. That is the intended behaviour and the reason the gate is a gate.

The walk therefore distinguishes a *scope* from a *declaration*. `namespace` and
`extern "C"` are walked through, so what a C++ header publishes is its
declarations rather than one identity per namespace. A class is not: `private`
controls name lookup rather than object layout, so a private field changes the
object's size and a virtual function changes its vtable. Every member is part of
what a class publishes, which is the ceiling for C++ and a property of the
language rather than of this module.

## Citations

What one piece of work depends on, and what it reads of it.

A scholar citing another work cites the published text, not the author's drafts.
If the author rewrites a paragraph without touching the sentence you quoted, your
citation still holds and your own work does not need rewriting.

That is the mechanism. A work's identity carries one `cite` per dependency,
holding the identity of the **interface** that dependency publishes — never its
artifacts. A dependency whose method bodies changed publishes the same interface,
so the dependent's identity does not move and the rebuild stops at the boundary.
A dependency whose public surface changed publishes a different one, so it does
move and the change propagates.

Projects are therefore visited dependencies first: a dependent cannot be
identified until it is known what its dependencies publish.

Two refusals, both expensive and both required. A citation that cannot be
resolved is an error rather than a shorter key, and a dependency whose interface
the Catalogue cannot name forces a rebuild. Being keyed on a dependency we cannot
describe is being keyed on nothing, and principle 7 does not care that the
alternative was cheaper.

Measured synthetically in
[experiment 006](../experiments/006-propagation/RESULT.md) — six of nine change
patterns stopped at the boundary — and on real history in
[experiment 012](../experiments/012-real-history-with-dependents/RESULT.md),
where 30 commits over an 8-project graph avoided 28% of the dependent rebuilds
the timestamp rule would do, and identity was never worse than timestamps on any
commit.

Two things bound the saving, and neither is a flaw in the mechanism. **Graph
shape**: a change reaches the leaf consumer almost always, so a narrow chain
ending in one root avoids less than a wide graph with independent leaves.
**Packaging churn**: a `<Version>` is genuinely visible to dependents, so a
version bump propagates correctly and saves nothing.

## Catalogue

The memory. Content-addressed, persistent, grows across runs, never starts empty.

A manifest records what a work produced *and which of those outputs is its
interface*, because the interface is what dependents key on and a work that
cannot name one cannot be cited.

Two properties do the work:

- A unit of work is keyed by its **identity** — the substance of its inputs, the
  command, the environment, and the Description of the machine it targets.
  Never by time, never by path, never by order of arrival.
- An identity that is **expensive to derive** is remembered against a cheap
  fingerprint of the bytes it was derived from, so the derivation runs only when
  those bytes move. Not a second cache: the key is a deterministic function of
  those bytes, so the fingerprint is the same question asked cheaply. Needed
  because a C translation unit's key costs a compiler process where a C#
  project's costs a file hash.
  The fingerprint therefore has to cover **the version of the rules that derive
  the key**, and did not until
  [experiment 015](../experiments/015-cpp/RESULT.md) caught it: a key is only a
  function of those bytes for a given version of the walk, so changing the walk
  served keys the old walk had computed and reported them as hits. Principle 7's
  silent failure arriving through the cache rather than through the compiler,
  and the second time in this project that a cache was the most dangerous
  component in it.
- Something already held is **recognised**, not recomputed. A work unit whose
  identity is present is returned from the shelf.

The Description belongs in the key. A result produced for a capped machine is not
a valid result for an uncapped one, and silently reusing it is the exact mistake
the project exists to stop.

## Collection

Frozen, versioned test programs per language, at several sizes. The control.

Before-and-after is meaningless without an unchanging input. The Collection is
pinned and changes only deliberately, with a version bump that invalidates
affected measurements rather than quietly mixing them.

It also carries the **change patterns**, and they are not the same set in every
language. In Swift and C# the interesting change is a method body, because the
saving is that the interface does not move. In C that case is already free, and
the expense is a shared header: a change to any line of it rebuilds every unit
that includes it, whether or not that unit could care. So C's patterns are
header-centred — a macro, a struct layout, a `static inline` body, a declaration
one unit uses and another does not — and the Collection is shaped so that each
can be attributed to exactly the units it affects.

C++ is where "not the same set" stops being a caveat. Its patterns are a
template body, a private member, an overload added to an existing name, a
`constexpr` body and a virtual function added to a class template — five cases
C has no vocabulary for. See [the C++ Collection](../collection/cpp/README.md).

**A fixture has to be checked for exercising the case it was built for.** The
C++ Collection was built to exercise vague linkage through a function template,
and at `-O2` the optimiser inlined it and emitted nothing, so the determinism
gate passed without ever asking the question
([015](../experiments/015-cpp/RESULT.md)). A polymorphic class template is what
survives, and the harness now verifies that some symbol really is defined in
more than one object rather than taking the fixture's word for it.

Once the determinism gate passes for a language, the Collection yields a ground
truth rather than an assertion: a unit genuinely needs rebuilding if and only if
its object file would differ, which is a fact on disk. The hand-written
expectation is kept alongside as a control, and the measurement wins. In
[experiment 008](../experiments/008-c-determinism/RESULT.md) it won twice, both
times against the assumption that a change to the source implies a change to the
object.

## Marginalia

Every measurement, bound to the exact machine state it was taken on — including
whether caps were lifted, which governor was active, and what the thermal state
was.

Without this, numbers from a capped and an uncapped machine get averaged
together and the dataset becomes worthless while still looking usable. This is
the module that makes the project honest, and it is the one most likely to be
skipped under time pressure.

## Interface

A librarian answers a query rather than processing a batch. An editor's language
server is a query interface over a program. That is the same shape — which means
the editor-facing interface is not something bolted on afterwards, it is the
interface the concept already implies.

Consequence: the query path is primary and the batch path is a caller of it, not
the other way round.

## What is deliberately not here

- No scheduler yet. Cost-in-every-dimension scheduling is principle 5 and it is
  real work. The original reason for deferring it — that it could not be
  measured before the determinism gate passed — expired when that gate passed
  for Swift and C#. It is deferred now because a scheduler for a system that
  cannot do interface extraction is polish on something that may not be worth
  building. See [PLAN-2.md](PLAN-2.md).
- No remote or shared catalogue. Single-machine first; the identity scheme is
  what makes sharing possible later, so getting identity right is the
  prerequisite and distribution is not.
