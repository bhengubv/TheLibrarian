# 033 — libuv, built by our own compiler, under libuv's own test suite

**Compiling every unit is not the same claim as producing a library that
works.** 032 left the compiler at 44 of libuv's 62 units parsing and all 44
emitting objects, and that was reported as the compiler reading real code. It
is a weaker statement than it sounds: an object file that assembles proves the
back end emitted *something*, not that the something is right. Three silent
defects were sitting behind that number, and all three are the kind no
hand-written case was going to find.

So this experiment asks the next question instead: take the 35 units libuv's
own cmake lists for a Linux build, link them into a `libuv.a`, and run
**libuv's test suite** against it.

## The answer

| | librarian | gcc 13.3.0 |
| --- | --- | --- |
| units compiled | **35 of 35** | 35 of 35 |
| archive | 681,410 bytes | 495,290 bytes |
| tests passed | **426** | 426 |
| tests failed | **57** | 57 |
| tests timed out | **1** | 1 |
| failing under one and not the other | **none** | none |

**The three numbers are the same three numbers, and no test passes under one
library and fails under the other.**

### Why gcc is run first, every time

The suite opens sockets, spawns processes, reads `/proc` and wants a terminal.
57 of its tests fail here with **gcc's** library, because libuv's test list
declares every test on every platform and this is Linux in WSL: the `tty_*`
cases have no terminal, `osx_*` and `*_win` are other platforms', and
`spawn_no_path` and friends depend on the environment. A bare pass count
against librarian's library would have meant nothing.

The comparison is the measurement. gcc's build defines the floor; a test that
fails under both is this machine, and a test that fails only under
librarian's library is a defect in librarian. That is the whole design of
`suite.sh`, and it is the only reason the 426 above can be read as a result.

### And the tests are built with gcc in both runs

Only the library under test changes. Every call from a test into libuv is
therefore a **gcc caller against a librarian callee**, so the suite is the
cross-compiler ABI check of 032's 20 `cross` cases carried out at library
scale, over 190 test units and 484 tests, on shapes nobody chose.

## What it found, and all three were silent

### 1. An array sized by its initialiser was never sized

`char s[] = "abc"` takes its length from the initialiser — C11 6.7.9p22 — and
this compiler left the type incomplete. Nothing refused it. `size_of` of an
incomplete array is 0, and every consumer rounded that off differently:

- a static object emitted `.byte` clamped to `max(1)`, so
  `static const char fmt[] = "%u.%u.%u.%u";` became **one byte** in `.data`,
- an automatic object got a frame slot of no size and its elements landed on
  whatever was next to it,
- `sizeof` answered 0, so `sizeof a / sizeof a[0]` was a loop that never ran.

libuv's `inet_ntop4` formats through exactly such a static, so
`uv_inet_ntop` returned `UV_ENOSPC` for every address it was ever given.
**191 of 484 tests failed** — every test that formats, binds or connects —
and the shape of that failure list is what said it was one defect rather than
191.

The fix completes the type at all four sites that can declare one
(`parse::complete_array`), and 15 control cases now cover the shape at each
storage class. Every one of them prints `sizeof` as well as the contents,
because the contents alone passed for an automatic array while its size was
still zero.

### 2. `__attribute__((packed))` was invisible, and glibc says that is fine

`sys/cdefs.h`:

```c
/* GCC and clang have various useful declarations that can be made with
   the '__attribute__' syntax.  All of the ways we use this do fine if
   they are omitted for compilers that don't understand it.  */
#if !(defined __GNUC__ || defined __clang__)
# define __attribute__(xyz)	/* Ignore */
#endif
```

**That comment is false for at least one of its own uses.**
`bits/epoll.h` has `#define __EPOLL_PACKED __attribute__ ((__packed__))` and
`sys/epoll.h` applies it to `struct epoll_event`. With the attribute deleted,
the struct is 16 bytes with `data` at offset 8; the **kernel** writes 12 bytes
with `data` at offset 4. librarian never defined `__GNUC__` — on the explicit
grounds, written in `pp.rs`, that claiming to be gcc would be a lie — so
glibc removed the attribute before the parser could see it, and every epoll
event came back shifted by four bytes.

libuv caught it with its own assertion, `(unsigned) fd < loop->nwatchers` in
`uv__io_poll`, reading an `fd` that belonged to the next event along. Three
tests failed on it: `poll_duplex`, `poll_unidirectional`, `watcher_cross_stop`.

The fix is in three parts and the third is a decision:

- `parse::attributes` parses `__attribute__` wherever gcc allows one — before
  a tag, after a tag, after a struct body, at every seam of a declarator, on a
  parameter, after a bit-field width — honours `packed` and `aligned(n)` at
  both record and member level, and **refuses by name** the ones that would
  change a type and are not implemented (`mode`, `vector_size`,
  `transparent_union`, `may_alias`, `ext_vector_type`). Dropping one of those
  silently is this defect again.
- `__asm__ ("name")` after a declarator renames the symbol, which is how
  glibc redirects its large-file functions. It only becomes visible once
  `__GNUC__` is defined, and a skipped label links to whatever happens to
  share the name.
- **`__GNUC__` is now defined, and `__GNUC_MINOR__` deliberately is not.**
  The guard is not asking "are you gcc", it is asking "do you understand
  `__attribute__` syntax", and the answer is now yes. glibc's own
  `__GNUC_PREREQ(maj, min)` is defined as 0 unless *both* macros exist, so the
  attributes survive and not one version-gated gcc path opens. It is the
  smallest answer that is true.

That decision has a cost and it was measured rather than assumed: the first
run after it **dropped libuv from 35 units to 1**, because attributes then
arrived in places the parser had never met. gcc's own `stddef.h` writes
`__attribute__((__aligned__(__alignof__(long long))))` for `max_align_t`, and
the first version of the attribute parser read `aligned`'s argument as a
literal. It is a constant expression, `__alignof__` is an operator, and every
unit includes `stddef.h`.

### 3. The address of an external symbol was not position-independent

`addr` formed every global's address with `lea name(%rip)`, under a comment
claiming that works "for anything in this object and for anything the linker
can resolve directly". The second half is false: a symbol in `libc.so` has no
address until the program is loaded. `uv_pipe_getsockname` passes
`getsockname` *itself* to a helper, so the link failed:

```
relocation R_X86_64_PC32 against symbol `getsockname@@GLIBC_2.2.5'
  can not be used when making a PIE object
```

This one was loud, and only because PIE is the default on this toolchain —
without it the link would have succeeded with an address written into `.text`.
A symbol this unit does not define now goes through the GOT, and nine control
cases cover both directions, including the string literals and own-symbol
cases that must *not* go through it.

A fourth, smaller thing came with it: no object declared
`.note.GNU-stack`, so the linker assumed the toolchain was too old to say and
marked the whole program's stack executable. One object without it is enough,
and it was never going to be more than a warning.

## Which unit carries a defect is a measurement

`bisect.sh` links an archive of gcc's 35 objects with exactly **one** of
librarian's swapped in, 35 times, and runs one test. For the epoll layout,
`linux.o` failed and the other 34 passed — which named the unit before any
theory about what the assertion meant. That is a minute of machine time
against an afternoon of reading `uv__io_poll`, and the project has a long
record of the reading producing a confident wrong story.

## The control suite

317 cases before this experiment, **363 after**, all matching `cc`:

| added | what for |
| --- | --- |
| 9 | the address of an external function or object, and the own-symbol and string cases that must stay a `lea` |
| 15 | an array sized by its initialiser, at every storage class, checking `sizeof` as well as contents |
| 22 | `packed` and `aligned` at record and member level, `struct epoll_event` read from the real header, attributes in every position gcc allows, and `__asm__` labels |

Three of those cases were wrong when first written and are worth recording,
because each is a way a suite lies. Two asked for a second header the harness
does not provide and failed to compile rather than measuring anything. Two
more tried to score `mode` and `vector_size` as refusals — but `cc`
implements both, so `reject` skipped them, and **a skipped case measures
nothing**: librarian's refusal there is a deliberate difference and belongs in
the compiler's documentation, not in a harness that compares against `cc`.

## What this does not show

- **It is one tree, on one platform, in WSL.** 35 units and 484 tests of one
  library is a better sample than 317 hand-written cases, and it is still one
  library whose authors write in a particular style.
- **The 57 shared failures are not analysed one by one.** They fail under gcc
  too, which is all that is needed to exclude them, but it does mean the suite
  is exercising 426 tests here rather than 484.
- **`long double` is still `double`**, 8 bytes where the ABI says 16, so
  `max_align_t` is 8-aligned here and 16 under gcc. Nothing in libuv uses one.
  A control case for it was written, failed honestly, and was removed rather
  than left scoring a long-double gap as an attribute defect — the gap is now
  named in `cc/mod.rs` with the others.
- **It says nothing about cost.** No key was published and no catalogue was
  touched in this experiment. `D` is 032's measurement and is unchanged.
- **The timeout is a timeout.** One test exceeds 60s under both libraries and
  is counted as such rather than as a failure, because a loaded machine
  producing a slow test is not a compiler defect — the lesson `sweep-obj.sh`
  already carries.

## Re-running it

```
bash experiments/033-libuv-built-and-tested/compile.sh   # the 35 units
bash experiments/033-libuv-built-and-tested/suite.sh     # both libraries, 484 tests each
T=poll_duplex bash experiments/033-libuv-built-and-tested/bisect.sh
```

`suite.sh` copies libuv to `/tmp` first, because the reference checkout is
read-only and this suite writes files into its working directory. It refuses
to report a rate if the extracted test list is implausibly short — the first
run of it reported a suite of **one** file, because libuv's CMakeLists in a
Windows checkout is CRLF and the extraction was anchored on `$`.

## A second harness, and one test that did not agree

`suite-windows.sh` runs the same comparison with a **Windows-built**
`librarian.exe` driven from WSL, which is the arrangement the C++ front end
is developed under. Its floor is different from `suite.sh`'s above (398 pass,
85 fail, 1 timeout under gcc rather than 426/57/1), because it builds and
runs from a Windows checkout and more of the environment-dependent cases fall
over. The comparison is still the measurement.

On 2026-11-13 that harness reported **one test failing under librarian's
library and not under gcc's**: `spawn_exercise_sigchld_issue`, three suite
runs in a row, and still on our side when `order.sh` reversed the running
order. **It was not a defect in librarian's output**, and the account is
`experiments/063-libuv-sigchld`:

- the real test, run alone twenty times under each build, alternating, fails
  **20 of 20 under gcc's library as well as ours**;
- 033's own run stage, re-run with the same binaries once the investigation
  was done, reports `gcc 397/86/1` and `lib 397/86/1` and prints "none - the
  same tests fail in both builds". gcc went 398 to 397: it now fails the test
  too.

The test exists to provoke a kernel into losing SIGCHLD, and on WSL2 it
succeeds. It went from working-sometimes to working-never during the
investigation and took the asymmetry with it. **It is now a test this
comparison cannot see past on this machine** - failing on both sides, it
could hide a real difference as easily as it invented one.
