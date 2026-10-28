# Contract validation — C and ArkTS

Plan 1, item H. On paper deliberately: the purpose is to find out whether the
contract is general *before* effort is spent making it real.

The contract, from [ARCHITECTURE.md](ARCHITECTURE.md), is three things and
nothing else:

1. **Identity** — how a unit of work is reduced to an identity.
2. **Interface extraction** — how to separate what dependents can see from what
   they cannot.
3. **Lowering** — how the language reaches the target.

If a language cannot be expressed in those three without widening them, the
contract is wrong and gets fixed. That is the point of running ten.

Swift is the reference answer. These two are the extremes.

---

## C

### 1. Identity — survives, awkwardly

**Unit of work:** the translation unit. Clear enough.

**What its inputs are, is not clear at all.** A C source file's real inputs are
whatever the preprocessor pulls in, transitively, under whatever macros are in
force. You cannot know that set without running the preprocessor, which means
identity cannot be computed from the source text alone.

Two honest options:

- **Hash the preprocessed output.** Exact, and it costs a preprocessor run per
  file before you know whether you needed one. Possibly still cheaper than
  compiling, which is a measurement we have not taken.
- **Hash the file plus its include closure**, discovered from the compiler's own
  dependency output. Cheaper, but conservative: it includes headers the
  preprocessor would have skipped under the live macro state, so it
  over-reports. Safe direction.

The contract does not need widening for this. `Work::input` takes a path and a
content identity, and both options produce exactly that. What changes is how
much work it takes to produce the list — which is a cost, not a contract
violation.

**But the environment grows.** Every `-D`, every `-I`, the include search order,
the target triple. All of it belongs in declared environment, and the contract
already has a place for it. Larger than Swift's, same shape.

### 2. Interface extraction — the real problem

This is where C has nothing to offer.

A header is pasted in as text. The language has no module system and provides
no artifact that states a translation unit's public surface. There is no
equivalent of `.swiftinterface` and none of a reference assembly.

Worse, the usual case is inverted. Change a function *body* in a `.c` file and
nothing downstream needs to recompile — only the link changes. Change one
character in a widely included header and every translation unit that includes
it recompiles, whether or not the thing that changed is anything they use. That
second case is the one that costs the 47,000 steps, and C gives us no artifact
to compare.

Three candidate answers, none free:

- **Declaration-level identity.** Parse the header, hash each declaration
  separately, and make a dependent's identity depend only on the declarations it
  actually references. This is the correct answer and it needs a C parser with
  the compiler's own view. It is also precisely `ijar` for native code — the
  thing that does not exist.
- **Preprocessed-interface approximation.** Emit the header's preprocessed form
  with function bodies elided, and hash that. Cheaper, coarser, and defensible.
  A body change inside a `static inline` would still propagate, which is correct
  but conservative.
- **Nothing.** Treat every header change as propagating. That is the status quo
  with extra steps, and it is what the contract gives you if interface
  extraction returns "unknown".

**Finding:** the contract survives, because principle 7 already defines the
fallback — when the visible part cannot be separated with confidence, the answer
is "changed". C gets a *more conservative* answer, not a broken one. But C with
the fallback saves nothing on the case that matters, so for C the contract being
satisfiable is not the same as it being useful. That distinction should be
stated in the architecture and is not.

### 3. Lowering — no issue

Native code, a target triple, a toolchain. Already what Swift does.

---

## ArkTS

### 1. Identity — survives cleanly

**Unit of work:** the module. ArkTS has real modules with explicit `export`, and
imports are statically resolvable. The input set is readable from the source
without running anything, which makes it *easier* than C and comparable to
Swift.

**Environment:** the ArkTS compiler, the API version of the SDK, and the target
bytecode version. The compiler reports its bytecode version directly
(`es2abc --bc-version` → `24.0.0.0`), which is exactly the kind of fact that
belongs in declared environment rather than hidden inside an artifact.

One real complication: the **SDK's API stubs** are inputs. `/ets/api` is a large
tree of declarations every module depends on. Treating the whole SDK as one
input makes any SDK change invalidate everything; treating each file separately
is correct but means a large input set. The contract handles both — it is a cost
question again, not a contract question.

### 2. Interface extraction — tractable, and nobody has done it

ArkTS is typed and has explicit `export`. A module's public surface is
well-defined and derivable from the source, which puts it closer to Swift than
to C.

But no artifact is emitted for it. The compiler produces `.abc` bytecode and
nothing that states the module's surface alone. So the surface is *derivable*
where C's is not, and *not provided* where Swift's is. It sits between the two,
and the work is a declaration extractor over typed source rather than a parser
fighting a preprocessor.

The escape hatches matter. ArkTS deliberately restricts TypeScript's dynamic
features precisely so it can be compiled ahead of time — which is the property
that makes extraction possible at all. Where it does permit dynamism, principle
7's fallback applies.

### 3. Lowering — a new shape, and the contract holds

ArkTS is the first in the range that lowers to **bytecode for a managed runtime
with an ahead-of-time path**. Swift, C and Rust all lower to machine code.

This is the case the contract was most at risk from, and it holds: `Work`
carries a command, inputs, environment and machine, and none of those assume a
native target. The bytecode version goes in environment. The machine Description
matters less, because bytecode is less machine-specific — which is a *property of
the result*, not a widening of the contract.

The on-device argument changes shape here though. Half the point of compiling on
the device is fitting the binary to that machine. A bytecode target defers that
decision to its runtime. So for ArkTS the Catalogue's value is front-loaded —
parsing, type-checking, extraction — and the device-specific tail is thinner.
Worth noting because it undercuts nothing, but it does mean the ten languages
will not all benefit in the same proportion.

---

## Verdict

**The contract survives both extremes without widening.** Identity, interface
extraction and lowering are enough to express a textual-inclusion native
language with no module system, and a typed script language targeting a managed
runtime, without either becoming a special case.

Two things this surfaced that the architecture does not currently say:

- **Satisfiable is not the same as useful.** For C, the honest fallback — treat
  it as changed — is available and saves nothing on the case that matters. The
  contract should record which languages have a real interface artifact, which
  have a derivable surface, and which have neither, because the expected benefit
  differs by category and we should not be surprised later.
- **The benefit is not uniform across targets.** Bytecode targets gain less from
  a machine-specific catalogue than native ones do. That is a property of the
  target, not a flaw, but the on-device thesis should say so rather than imply
  every language gains equally.

Neither is a reason to change the contract. Both are reasons to change what we
claim for it.
