# 055 — Go's history replayed, and what the audit took off the figure

> **283 of 1904 unit-modification events avoided — 14.9%.** 2253 commits of
> pocketbase, every package surfaced through 052's export-data route, 3h30 of
> wall clock. Python's replay gave 85% on the same harness; this is the same
> question asked of a different kind of tree, and 048's reading holds — **the
> figure is a property of the commits, not of the language.**
>
> The run itself printed **15%**. The audit took it to 14.9%, because
> `git log -1 <sha> -- <pathspec>` **walks**: on a commit whose own diff has
> no added-or-modified file, log prints the nearest ANCESTOR that does. Two
> such commits produced four events against file lists they never changed,
> the surface held because nothing in those units had moved, and the run
> recorded four avoided rebuilds that do not exist. **Flattering direction,
> nothing complaining** — the third time in this project.
>
> That bug was in 049's harness, so it was in Python's published figure too:
> four spurious AVOIDED and one spurious refusal. 2595 of 3039 is still 85%,
> and 049's RESULT.md now says so.

## What the replay says

```
  commits touching the scope             2253
  units first seen (added)                 57
  unit-modification events               1908     1904 after the audit
  refused (no surface at that commit)      57
  its surface moved - propagates         1621
  surface held - AVOIDED                  287      283 after the audit
  of the rebuilds timestamps would do     15%      14.9%
  wall                                 12596s     3h30
```

The route is [052](../052-go-export-data/RESULT.md)'s: `go list -export
-trimpath` names the archive the compiler wrote, `go tool pack x` extracts
`__.PKGDEF`, and `src/normalise.rs` lifts the object header and build id as
provenance. Not `go doc -all`, which 051 measured missing an inlined body and
052 measured missing 5 changes of 14 on real commits.

The harness is [049](../049-a-python-history-replayed/run.sh)'s, parameterised
— 024's rule. Nothing here is a second replay implementation.

## Why 14.9% and not 85%

pocketbase is a maintained product. yt-dlp's core is a library whose commits
are mostly extractor plumbing and bug fixes inside function bodies. The split
by package says it plainly:

```
   41%   12 events   tools/dbutils
   32%   31 events   plugins/jsvm/internal/types
   29%   64 events   tools/search
   24%   77 events   tools/filesystem
   19%  290 events   core
   17%  285 events   apis
    2%  107 events   forms
    2%   49 events   tests
    0%   26 events   models/settings
```

**A leaf utility package holds a fifth to two fifths of the time; the
packages the product is made of almost never hold.** `core` and `apis` carry
the app's whole API surface, and a commit that touches them usually touches
what a dependent sees. `forms` and `models/settings` are nothing but exported
types, so any edit at all moves them.

That is not a disappointing result, it is the measurement working. Principle 9
is an inequality, `D < C(1 - R/S)`, and it is a per-unit inequality: this tree
says identity pays for `tools/*` and not for `core`. A system that claimed 85%
everywhere would be the suspicious one.

## Every AVOIDED event was read

All 287, by diff, not a sample. The classifier flags any changed line that
could be part of what a dependent sees — an exported func, type, const, var,
struct field or interface method — and it deliberately over-flags, because an
anonymous struct inside a function body looks exactly like an exported
struct's field and telling them apart needs a parser.

```
  274  the diff touched nothing exported - bodies, comments, private names
   10  flagged, read by hand
    3  no diff at all for that unit at that commit    <- the walk bug
```

The same classifier on 120 propagating events flags 36, so it is not vacuous.

**The ten flagged, every one correct:**

| commit | unit | what it really was |
|---|---|---|
| `274d4992` `96d09a30` `65aa1141` `a2b14bcb` | `tools/auth` | anonymous structs **inside** `FetchAuthUser` bodies — `Id int` to `Id int64`, fields added and renamed, all local |
| `6d0303de` | `apis` | a local struct inside `authWithOAuth2` |
| `64eefb44` | `apis` | a field added to `providerInfo`, which is **unexported** |
| `9322b13d` | `daos` | a method call inside `FindCollectionsByType` |
| `afbbc1d9` | `migrations/logs` | a `CREATE INDEX` line inside a SQL string in `func init()` |
| `8e582acb` | `.` | **comments only**, on exported fields of `Config`: `// default to 600` became `// default to core.DefaultDataMaxOpenConns`. Names and types unchanged. `core` propagated at the same commit, as it must — it gained an exported `const` block |
| `f475967a` | `tools/tokenizer` | an exported **var's value** changed — see below |

### The one worth a paragraph

```go
-var DefaultSeparators = []rune{',', ' ', '\t', '\n'}
+var DefaultSeparators = []rune{','}
```

An exported name, a changed value, and the surface held. That is correct, and
it is correct for a reason worth writing down rather than by luck: a
package-level `var` in Go is addressable and writable from anywhere, so the
compiler cannot fold its value into a dependent. The dependent compiles
against the var's **type**, which export data records, and links against its
symbol, which the package's own object code initialises. No dependent needs
recompiling.

It is the exact mirror of [051](../051-the-inlining-class/RESULT.md)'s Java
finding, where a `static final` constant IS folded into the dependent's class
file and `javap -public` hid it. Same shape of edit, opposite answer, and the
difference is a language rule rather than a judgment call. **A `const` here
would have had to move the surface** — Go's export data carries constant
values, which is why 052's `v6-constvalue` variant moved.

Behaviour changed for anyone who calls the tokenizer. Identity is not a
behaviour claim; it is a claim about what has to be rebuilt.

## The walk bug

The audit's section D asks a question the replay cannot ask itself: which
commits have no added-or-modified file at all?

```
  19ad8273 updated migration timestamp               no events
  a79f3a7c removed test js file                      forms/validators AVOIDED, models/schema AVOIDED
  1b633720 updated views migrations to use SaveCo    daos AVOIDED, migrations AVOIDED
  ef965aaf removed unused tinymce assets             no events
  4396369b removed unused css file                   no events
  5 such commits of 2253
```

`a79f3a7c` deletes one `.js.erb` file. `1b633720` renames one migration. Both
are pure deletions or renames as far as `--diff-filter=AM` is concerned, so
the harness's

```bash
git log -1 --first-parent --format='' --name-only --diff-filter=AM "$sha" -- "$SCOPE"
```

printed **commit `84309446`'s** file list instead of `a79f3a7c`'s — log with a
pathspec and a diff filter walks until it finds a commit that matches. The
harness then re-surfaced `forms/validators` and `models/schema` at today's
bytes, found them unchanged since the ancestor, and wrote down two avoided
rebuilds.

The fix is `git show`, which resolves one object and never walks. Checked
three ways before it went in: nothing on the pure-deletion commit, the right
files on a normal commit, all 484 files on the root commit, and identical to
`git diff <sha>^ <sha>` on a merge commit in both fixtures.

**Two things this is worth remembering for.** The first is that the defect
inflated the answer, like 048's and 054's before it, and only a check that
asked a different question found it. The second is cheaper: *`git log -1
<sha> -- <path>` does not mean "that commit".* It means "the newest commit up
to there that touched this path".

It corrects Python's figure too, which is in
[049](../049-a-python-history-replayed/RESULT.md): 2595 avoided of 3039
events, 81 refusals, **85%** — unchanged to the integer, four events smaller.

## The refusals are the route being hostage, not failing

57 events refused, 3.0% of the events, and each one was re-run to find out
why:

```
   43  a DEPENDENCY no longer compiles with Go 1.27.3
   14  the TREE did not typecheck at that commit
```

Forty of the 43 are one line in `golang.org/x/tools`, across eleven pinned
versions from v0.10.0 to v0.19.0:

```
tokeninternal.go:78:9: invalid array length -delta * delta (constant -256 of type int64)
```

Two more are `modernc.org/sqlite@v1.30.1` and one is a missing `go.sum` entry
in `goja_nodejs`. None of them is pocketbase's code. The other 14 are the tree
itself — `WithExecHook undefined`, `dbx.ExecHookFunc undefined`,
`new.Indexes undefined`, `updates to go.mod needed` — commits whose code
needed a dependency version their own `go.mod` did not require.

Refusing is principle 7 doing its job: when certainty is unavailable the
answer is "changed", and the harness excludes the event rather than counting
it as a hold. But the cause is a real and permanent cost of this route, and it
is the cost Python's arm does not pay:

**A compiling route is hostage to its whole dependency graph, and the graph
ages.** Python's replay parses, so a 2021 commit parses in 2026. Go's replay
builds, so a 2023 commit has to build with today's compiler against
dependencies pinned in 2023 — and 43 of these events say that it cannot. The
older the history, the worse this gets, and nothing in the design fixes it.
Keeping a toolchain per era would, and that is a different system.

## What this does not show

- **Not a cost measurement.** Nothing derives a dependent, so what the 283
  avoided rebuilds would have been worth is unmeasured. 14.9% of events is not
  14.9% of build time: the packages that hold are the small ones.
- **One tree, one language, one Go.** 2253 commits of one product on Go
  1.27.3. A library-shaped Go tree would give a different figure, and the
  refusal count is specific to this version of the compiler.
- **The audit's classifier has no parser.** It matches shapes of lines. It
  over-flags by design, and all ten flags were read; what it could still miss
  is a changed line whose shape resembles none of its five patterns.
- **The replay was run with the defective walk** and corrected by arithmetic
  afterwards, event by event, rather than re-run. A re-run costs 3h30 and
  would change four events out of 1908. That is a stated choice, not an
  oversight: the four events are named above, and `run.sh` now has the fix.
- **Test files are excluded** by `REJECT='_test[.]go$'`, because a `_test.go`
  file compiles into the test binary rather than the package. Anything a
  dependent cannot see is out of scope, and so is anything only the tests see.
- **No determinism claim here.** That is 043's gate, which Go passes
  separately.

## Run it

```bash
bash experiments/055-a-go-history-replayed/run.sh
```

Needs `go` on PATH, a pocketbase checkout with history at `FIXTURE`, and 3h30.
`WORK` sets where it writes; it writes nothing anywhere else and never touches
the original fixture. The audit and the refusal pass can be re-run on their
own against an existing `WORK`:

```bash
python experiments/055-a-go-history-replayed/audit.py <work-dir>
```

```bash
bash experiments/055-a-go-history-replayed/why-refused.sh <work-dir>
```
