# 059 — The refusals that are gone

`librarian cs` compiled C#-shaped programs. The list of what it refused was
most of real C#: generics, async, iterators, `try`/`switch`/`foreach`/`using`/
`lock`, lambdas and delegates, and a preprocessor that was skipped rather than
evaluated. All of it is emitted now, and ten programs prove it by running on
the .NET runtime.

```
$ bash experiments/059-the-refusals-that-are-gone/run.sh
PASS All      PASS As      PASS Cap     PASS Chain   PASS Fe
PASS Flt      PASS Gen     PASS It      PASS Lam     PASS Two

ran      10
passed   10
failed   0
```

`programs/All.cs` uses every one of them at once, and its output is right line
for line: the preprocessor keeps one branch of an `#if`; a generic `Store<T>`
holds a `List<T>`; an iterator *inside* that generic type yields its items; a
closure over a loop variable gives `100 110 120` rather than three copies of
the last one; a `catch ... when` filter takes one exception and leaves another
to the clause after it; and an async pipeline of two awaits returns 12.

## WHAT IT TOOK, PART BY PART

**The preprocessor is evaluated.** Skipping it kept BOTH branches of every
`#if`, which is a parse error on any file whose branches declare different
members — and that is most files that have one. The defines come from the
caller, because they are a property of the build and not of the file. A dead
branch is skipped a character at a time rather than by searching for `#endif`,
because the skipped region may contain conditionals of its own.

**Exceptions needed the method body's second section.** A fat header with the
`MoreSects` flag and a table of clauses after the code. `throw`, `rethrow`,
typed catches, `finally`, and filter clauses with `endfilter`. A `return`
inside a protected region is not a `ret`: it stores to a local the emitter
allocates for itself and `leave`s to the end of the method, because `ret`
inside a `try` is invalid IL.

**`using` and `lock` are try/finally.** `lock` takes a temporary first, so it
releases the object it took even where evaluating the expression twice would
give something else.

**`switch` is a chain, not a jump table.** A table needs dense integer labels;
a chain is correct for every label type the language allows, strings included.
Its `break` goes to the end of the switch and its `continue` to the enclosing
loop, which is why a `break`-able region that is not a loop had to exist.

**Generics went in at the metadata layer.** TypeSpec, MethodSpec,
GenericParam, the `GENERICINST`, `VAR` and `MVAR` signature forms, and
MemberRefs whose parent is a TypeSpec. The rule that governs all of it: a
member of a constructed type carries the DEFINITION's signature — `void
Add(!0)`, not `void Add(int32)` — and the instantiation lives in the parent.
Writing the substituted signature names a member the runtime has not got.

**Delegates are a class the runtime implements.** Two methods with no IL,
`runtime managed` rather than abstract — the same `None` body in the binder,
two different things in metadata. A lambda becomes a method and a `newobj` of
the delegate's constructor over `ldftn`.

**Closures needed a display class per SCOPE.** One per method is the obvious
design and it is wrong: three lambdas made in three turns of a loop all read
the last value. Each scope that captures gets its own instance, holding a
reference to the one outside it, so a loop body's variable is fresh each time
round while an outer one stays shared. `programs/Chain.cs` is the proof —
`100 110 120`, and then `200` after the outer variable changes.

**Iterators and async are the same shape twice.** A `yield` and an `await` are
both resumption points: the method returns and later carries on at the next
statement with every local still in place. Nothing in a statement tree
expresses that, so the body becomes a `MoveNext` with a jump table at the top
and every local moved into a field — a field survives a return and a stack
slot does not. The iterator's generated class declares two methods named
`GetEnumerator` and two named `get_Current`, differing only in return type:
C# cannot write that and IL can, and it is what satisfies both the generic and
the non-generic interface without a single MethodImpl row.

## EIGHT DEFECTS, AND WHERE EACH ONE CAME FROM

Three were found by the runtime refusing the program, three by its own output
being wrong, and two by reading the code around a change. The first six were
invisible to 436 unit tests.

**`for (..; i = i + 1)` emitted a `pop` on an empty stack.** Every such loop
was an invalid program. The statement arm already knew that an assignment
stores and leaves nothing; the `for` step did not. It is one function now.
Pre-existing, and found by the first `for` loop that ran.

**One `ldelem` for every element type.** `ldelem.i4` on a `char[]` reads four
bytes where two live, and on a `double[]` it reads the bottom half of the
number. `stelem.i2` was written as `stelem.i` as well, so a `char[]` store
wrote a pointer-sized value. Found by a program printing a blank where a `y`
belonged.

**`callvirt` on a struct VALUE.** `kv.Value` on a `KeyValuePair` and
`1.ToString()` both took this path, and both produced an engine error rather
than a message. A struct receiver needs its ADDRESS, and one that is not
addressable as written goes through a local the emitter owns.

**An auto-property on the left of `=` bound to its GETTER.** The emitter
popped the value. `r.Name = "x"` compiled, ran, and did nothing. It happened
twice — once for plain types and again for constructed ones, because the
second path did not exist yet.

**A method-wide display class shared a loop body's variable.** `20 20 20`
where `0 10 20` belonged. Found by running the program, not by reading the
lowering.

**The MethodSpec cache held the row and returned the token.** The second use
of a generic method got a bare row number, which the runtime read as a module
token: "Bad method token". It needs TWO awaits in one method to show up,
because one await never hits the cache. The MemberRef cache above it carries a
comment recording the identical mistake.

**Field initialisers were parsed and dropped.** `List<T> items = new
List<T>();` is not a declaration with a value — it is an assignment that runs
in the constructor. Every such field stayed null and the first use threw.
Pre-existing, and it took a generic type holding a collection to surface.

**`catch ... when` was parsed and thrown away.** The comment on it said that
made the catch broader and never narrower, as though that were safe. It is
not: a clause that says no is a clause that must not handle the exception.
Making `catch` work at all is what turned this from a missing feature into a
wrong answer, so it became a real filter clause.

## TWO WRONG ANSWERS FOUND BY READING, NOT BY RUNNING

**`==` on strings was `ceq`.** Reference equality, which is right for two
interned literals and wrong for anything built at run time — exactly the shape
of bug that passes every small test. It is `String.op_Equality` now.

**`return` found its wanted type by searching for the first method of the
enclosing type with a matching `static`.** Right only where the type has one
such method; two statics with different return types coerced to the wrong one.

And one piece of machinery that had quietly diverged: there were two copies of
`type_decl`, and only one of them drained the parser's pending-member list. A
top-level `class P { int a, b; }` lost `b` while the same line in a nested type
kept it. They are one function now.

## WHAT IS STILL REFUSED, BY NAME

- the referenced API is a table, not read from the reference assemblies
- overloads resolve by arity and widening, not by better-conversion
- generic constraints are parsed and not checked
- `foreach` needs an array, a string, or a sequence named in the table
- `yield` inside `try`, `using`, `lock` or `foreach` — resuming would be a
  branch INTO a protected region, which IL does not allow at all
- a lambda argument needs one candidate method, not an overload set
- no `ref` or `out` parameters, no operator overloading, no events
