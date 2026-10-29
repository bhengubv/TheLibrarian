# Experiment 008 — the determinism gate for C, and what a header change costs

Toolchain: `clang 21.1.6`  |  Target: `x86_64-pc-windows-msvc`
MSVC: `14.51.36231`  |  Windows SDK: `10.0.26100.0`
Flags: `-std=c17 -O2 -mno-incremental-linker-compatible`

Plan 2 item D asks whether a native toolchain reproduces its output byte for
byte. Item A asks which units a header change genuinely affects. They are one
experiment, because the second question is only answerable if the first one
passes: "these two object files differ" means nothing until "the same input
gives the same object file" has been established.

**Determinism gate: PASS — but only with a flag, and the flag is not optional.**

## The first finding is a clock

```
  --- why that flag is in the command line ---
  COFF TimeDateStamp without the flag  1793188652  (2026-10-28 11:57:32 UTC)
  wall clock at this moment            1793188653
  that field is a clock, not content. Within 1s of now.
  with the flag                        0
```

Compiling the same C file twice with default flags produces two object files
that differ in exactly one field: bytes 4 to 7 of the COFF header, the
`TimeDateStamp`. clang writes the wall clock there for MSVC's incremental
linker. `-mno-incremental-linker-compatible` writes zero instead, and the
objects become byte-identical.

The first naive probe of this reported *identical* — because both compilations
landed in the same second. That is a gate that passes most of the time and
fails at random, which is the exact shape of
[experiment 003](../003-swift-interface-stability/RESULT.md)'s false PASS. So
the harness does not demonstrate the defect by compiling twice and hoping the
clock ticks. It decodes the field and compares it to `date +%s`. A
demonstration whose outcome depends on timing would be the same mistake a third
time.

**This is C's version of the problem Swift and C# each had.** SourceLink stamped
a commit hash into the C# assembly; Swift wrote its compiler version into the
interface; C writes the time of day into every object file. Three languages,
three different pieces of provenance, and in C's case it is literally a clock —
principle 3 says no layer may read one to decide whether work is needed, and
here the compiler reads one on our behalf and puts the answer in the artifact.

## The gate

```
######## Gate 1: does the same input give the same bytes? ########

  small  object  6f4f03e8c318  6f4f03e8c318  identical
  small  binary  d5671665c721  d5671665c721  identical
  small  runs    small fold=94406

######## Gate 1 (continued): five units and a link ########

  area   c4ecb84830a1  c4ecb84830a1  identical
  perim  5486f183217c  5486f183217c  identical
  scale  4b73ddddcde4  4b73ddddcde4  identical
  name   b48dfc0d29a7  b48dfc0d29a7  identical
  main   2340292315da  2340292315da  identical
  link   9099c2d8985a  9099c2d8985a  identical
  runs   shape: rect area=24 perimeter=14 scaled=20

  determinism gate: PASS
```

Objects *and* the linked binary, across two independent staging directories.
The link reproducing matters on its own: `lld-link` is a second tool with its
own opportunities to embed a clock, and it does not take them.

### What the gate costs: no debug information

With `-g` on this target the object embeds CodeView records, and two of those
records defeat identity in a way no flag fixes:

- the **absolute path of the output object file**, and
- the **full command line**, verbatim.

The second one is why this cannot be flagged away. `-fdebug-compilation-dir=.`
narrowed the difference from 12 bytes to 5; adding `-ffile-prefix-map` to fix
the rest made it *worse*, 8 bytes, because the flag itself appears in the
embedded command line. Any argument intended to remove path dependence
re-introduces it by being an argument.

So the honest statement of the gate is narrower than "C is deterministic":

> C reproduces byte for byte with this toolchain, on this target, at `-O2`,
> without debug information, and with the incremental-linker timestamp
> disabled. With CodeView debug information it reproduces only when the
> command line is character-for-character identical, which means relative
> paths and a fixed working directory — a constraint on the caller, not a flag.

That is a precondition for identity in C, and item D said finding out which
settings are preconditions *is* the item. It is also the kind of constraint the
Compilations contract has to carry rather than discover later.

## The ground truth is measured, not asserted

A unit genuinely needs rebuilding if and only if its object file would differ.
With the gate passing, that is not an opinion: compile the baseline, compile the
variant, compare the bytes.

So the change-pattern table below is not a claim about C semantics that a reader
has to accept. It is nine compilations of a five-unit program, with a
hand-written expectation carried alongside as a control. The measurement wins
when they disagree, and on the first run it won twice.

```
######## The change patterns, measured ########

  CHANGE                 CHANGED UNITS WHOSE OBJECT MOVED CONTROL
  01-header-comment      0 of 5  none                     agrees
  02-header-reorder      0 of 5  none                     agrees
  03-header-new-decl     0 of 5  none                     agrees
  04-inline-same-result  0 of 5  none                     agrees
  05-inline-new-result   1 of 5  scale                    agrees
      output changed: shape: rect area=24 perimeter=14 scaled=22
  06-decl-changed        2 of 5  main perim               agrees
  07-struct-layout       2 of 5  area perim               agrees
  08-macro-value         2 of 5  area scale               agrees
      output changed: shape: rect area=36 perimeter=14 scaled=30
  09-c-body              1 of 5  area                     agrees

  patterns                       9
  units rebuilt today            45   (every unit that includes the header)
  units that actually move       8
  disagreements with the control 0
```

**Eight of forty-five.** Under the rule every C build uses today — a header is
newer than the objects, so everything that includes it is stale — these nine
changes cost 45 compiles. Eight of those 45 produce a different object file. The
other 37 produce the byte-identical object that was already on disk.

Every row's program was executed, not merely linked, and the two whose output
changed are shown changing. A pattern that produces a binary nobody ran is a
pattern nobody checked.

### The two the control got wrong

Both disagreements came from the same unexamined assumption in my expectation:
that a change to the source implies a change to the object.

**`04-inline-same-result`.** A `static inline` body rewritten from `n + n` to
`n * 2`. I expected the one unit that calls it to move. Nothing moved: at `-O2`
the optimiser emits the same instruction either way, so the caller's object is
byte-identical. The row is kept, with its expectation corrected to *none*,
because "a body change nobody has to rebuild for" is a real and useful case —
and `05-inline-new-result`, which changes the value, was added to exercise the
"only the callers" case the first row had failed to test.

**`07-struct-layout`.** Two struct fields swapped. I expected every unit that
uses the struct to move, which I wrote as three units including `main`. `main`
did not move. It builds the struct positionally — `struct rect r = { 3, 4 }` —
and never names a field, so the bytes it writes are unchanged and its object is
unchanged. A layout change does not reach a unit that only constructs.

Neither of these is a subtlety a source-level analysis would have got right, and
that is the point worth keeping: **object identity is strictly more precise than
any rule about what the source says.** It is also the reason this experiment
measures rather than argues.

## What it costs, in seconds

`medium` can say which units a header change affects. It cannot say what the
difference is worth, because five compiles is five compiles either way. `large`
— 49 units over one shared header — can.

```
######## What it costs: 49 units over one header ########

  generated tree verified against MANIFEST.sha256
  49 units, 3 builds   min/med/max 11868 / 12193 / 14773 ms   (large total=36050)
  spread 23% of the median; the median is used below

  CHANGE             MOVED        TODAY        AVOIDABLE  CONTROL
  c1-comment         0 of 49      49 of 49     ~12193 ms  agrees
  c2-new-decl        0 of 49      49 of 49     ~12193 ms  agrees
  c3-struct-layout   8 of 49      49 of 49     ~10202 ms  agrees
  c4-macro-value     8 of 49      49 of 49     ~10202 ms  agrees
  c5-inline-body     4 of 49      49 of 49     ~11197 ms  agrees
```

**Adding a comment to a shared header costs twelve seconds and changes nothing.**
Not twelve seconds of a 47,000-step Android build — twelve seconds of a
49-file toy. The ratio is what transfers, and the ratio is 49 to 0.

Three timed builds rather than one, because experiment 007 measured this host's
compile spread at 47% and 131% of its median, and a single figure here would be
an indication dressed as a measurement. The spread came in at 23% this time,
which is the first compile figure in this project narrow enough to be worth
quoting without an apology.

### The generator had a degenerate unit, and the measurement caught it

The first version of `large` reported 7 of 49 for the struct-layout change where
the control said 8. The eighth unit computed `p.x * 1 + p.y`, and swapping two
fields leaves `x + (x+1)` and `(x+1) + x` identical — the unit was arithmetically
invariant to the layout change, so its object really did not move.

The control was right and the instrument was blunt, so the instrument was fixed
(the multiplier is now `i + 2`, which no unit survives). Recorded because it is
the third time in this project that a disagreement between expectation and
measurement located a defect in the harness rather than in the thing being
measured — and all three were invisible from inside the measurement.

## Why this toolchain, on this host

Item D also had to choose, and record why.

**clang 21.1.6, as already installed with the Swift toolchain**, targeting
`x86_64-pc-windows-msvc`, with the MSVC tools directory, the Windows SDK
directory and the SDK version all declared on the command line.

- **It changes no environment.** No developer prompt, no `vcvarsall`, no
  `INCLUDE` or `LIB`, nothing set for any process but the compiler's own. A
  toolchain configured by ambient state is a toolchain whose identity cannot be
  written down, which is a strange thing to build a content-identity system on.
- **Every location is a declared fact**, so the toolchain's identity can go into
  the key the same way the .NET SDK version already does — the same resolution
  the project reached for SourceLink and the Swift compiler version.
- **It is the same binary whose Swift front end passed the gate in 005**, so C's
  answer is comparable rather than a different vendor's.
- **Its output runs on the measurement host**, so 006's "the restored artifact
  actually runs" check survives into C rather than becoming "a device says so".

Rejected, with reasons:

- **MSVC `cl.exe`** needs a developer environment. That is environment variables,
  and the point above applies.
- **The Android NDK's clang** is self-contained and needs nothing declared at all,
  which is genuinely more attractive on that axis. But its output cannot be
  executed here, so every "does it run" check would acquire a device dependency.
  That belongs to a later item, not to the one establishing the floor.

## What this does not show

- **No mechanism reads any of this.** Nothing in this experiment infers which
  units to skip; there is no C front end in the librarian yet. The experiment
  establishes the number such a mechanism would have to reach — 8 of 45 on
  `medium`, 20 of 245 across `large`'s five patterns — and nothing more.
- **One host, one toolchain, one target.** The gate passing for
  `x86_64-pc-windows-msvc` says nothing about ELF, Mach-O, or a cross-compile,
  and C's non-determinism inventory differs by object format. Archive member
  order and `__DATE__` were never reached, because this Collection has no static
  library and uses neither macro.
- **`-O2` without debug information.** Stated as a precondition above rather
  than buried here, but worth repeating: the gate holds for the configuration
  that ships, not for the configuration a developer debugs in.
- **Synthetic changes.** Nine hand-chosen edits on a five-unit program and five
  on a 49-unit one. [Experiment 002](../002-replay-circleai-core/REPLAY.md) is
  what says how often changes of the invisible kind occur in real history, and
  it has not been run against a C project.
- **Nothing about interface extraction.** The hard criterion is untouched. This
  experiment says how much is theoretically on the table in C and proves the
  floor underneath it is solid. Whether anything can *reach* it is item F.

## Run it

```bash
bash experiments/008-c-determinism/run.sh
```

Needs `clang` on `PATH`, an MSVC toolset with headers, and a Windows SDK.
Override `CLANG`, `VCTOOLS`, `WINSDK` or `SDKVER` to point it elsewhere. It
writes only to `$TMPDIR/librarian-008` and modifies nothing else.
