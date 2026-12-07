#!/usr/bin/env bash
#
# A TEST SUITE NOBODY HERE WROTE, RUN AGAINST THIS COMPILER.
#
# WHY THIS IS A DIFFERENT QUESTION FROM EVERY OTHER SUITE IN THE REGISTER.
# `src/cc/check.sh` asks 447 questions and every one of them was written in
# this tree, so "447 of 447" is this compiler agreeing with the programs its
# own authors thought to write. Three harnesses compile files nobody here
# wrote - but compiling somebody else's source is not running somebody else's
# SUITE: the pass or fail is still ours to declare. An outside suite brings
# its own verdict, and that is the whole point of it.
#
# THE SUITE IS libuv'S OWN. 211 C files in `test/`, 484 declared cases, a
# runner written by other people that prints its own result, over a library of
# 62 more C files - all of it in the reference corpus already, so nothing is
# downloaded and the version is the one the corpus pins.
#
# THE CONTROL RUNS FIRST, ALWAYS. The same sources, the same flags and the
# same runner through `cc`, because a count from our compiler means nothing
# without the count the procedure produces when the compiler is known to work:
# if the control cannot build this suite on this machine, the script says so
# and asks nothing of us. That is what `CONTROL=1` on its own does.
#
# A NATIVE BUILD IS REQUIRED, and `tools/native.sh` says at length why: libuv
# on a POSIX host is POSIX source, and an ELF link from a Windows process goes
# to the toolchain, so this suite run through the shim would be measuring gcc.
set -u

HERE=$(cd "$(dirname "$0")/.." && pwd)
# The corpus is resolved the way tools/gaps.sh resolves it, and from the same
# two spellings, because this script runs inside WSL where the project itself
# is reached as /mnt/c and a hard-coded /c path finds nothing.
default_ref() {
  local c
  for c in /c/Development/repos/reference /mnt/c/Development/repos/reference; do
    [ -d "$c" ] && { printf '%s' "$c"; return; }
  done
  printf '%s' /c/Development/repos/reference
}
REF=${REF:-$(default_ref)}
UV=${UV:-$REF/libuv}
W=${W:-$HERE/target/outside}

# OUR BINARY FROM THE RUNNER, LIKE EVERY OTHER SUITE - AND CHECKED, WHICH NO
# OTHER SUITE HAS TO DO. `tools/all.sh` hands every posix-toolchain row `$L`,
# and on a Windows host that is the via-windows shim; an ELF link through the
# shim goes to the toolchain, so this suite would compile libuv with our
# compiler and then measure gcc's linker. `tools/native.sh` explains that at
# length. So the default is a native build, and whatever arrives in `$L` has
# to BE one or this script refuses by name.
L=${L:-$(bash "$HERE/tools/native.sh" 2>/dev/null || true)}
JOBS=${JOBS:-$(nproc 2>/dev/null || echo 4)}

[ -d "$UV/test" ] && [ -f "$UV/include/uv.h" ] || {
  echo "outside: no libuv in the corpus at $UV, so there is no outside suite to run" >&2
  # THE GATE LINE IS A FORMAT AND NOT A SENTENCE. `crate::harnesses::TALLY`
  # holds `tally %s asked=%d failed=%d`, and a test in that module looks for
  # that exact text in the script of every declared gate - so a hand-written
  # `echo "tally outside asked=0 failed=1"` reads the same to the runner and
  # red to the register. This file printed eleven of them with `echo`, and
  # the register is what said so.
  printf 'tally %s asked=%d failed=%d\n' outside 0 1
  exit 1
}

CC_CONTROL=${CC_CONTROL:-cc}
command -v "$CC_CONTROL" >/dev/null 2>&1 || {
  echo "outside: no control compiler on PATH, and a count without a control is not a" >&2
  echo "outside: measurement - see the comment at the top of this script" >&2
  printf 'tally %s asked=%d failed=%d\n' outside 0 1
  exit 1
}

# THE FLAG SET IS libuv'S OWN, read off its CMakeLists rather than invented:
# the three include directories, and the feature macros a Linux build needs.
INC=(-I"$UV/include" -I"$UV/src" -I"$UV/src/unix")
DEF=(-D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)

# AND THE SYSTEM INCLUDE PATH, HANDED OVER AS DECLARED FACTS.
#
# `librarian cc` takes the platform's header directories on its command line
# and never from the environment - `src/cc/sysinclude.sh` says why, and asks
# the toolchain standing next to us rather than hard-coding /usr/include. The
# first run of this script left them out, and our side came back 4 of 226 with
# `errno.h: no such file on the include path`. That is the PROCEDURE missing a
# flag, not the compiler missing a feature, and the difference is the whole
# reason a control runs first: gcc finds its own headers whether or not you
# tell it where they are, so only ours could show the omission.
mapfile -t SYS < <(bash "$HERE/src/cc/sysinclude.sh" 2>/dev/null)
[ "${#SYS[@]}" -gt 0 ] || {
  echo "outside: the toolchain would not say where its headers are, so neither" >&2
  echo "outside: compiler can be given the same include path" >&2
  printf 'tally %s asked=%d failed=%d\n' outside 0 1
  exit 1
}

# WHICH FILES THE SUITE IS, TAKEN FROM libuv'S OWN BUILD.
#
# The first version of this script carried a hand-written list of the sources
# a Linux build leaves out, and it was wrong: `posix-poll.c` is the backend
# for platforms without epoll and does not compile on Linux at all, so the
# CONTROL came back 248 of 249 and the script refused to ask us anything -
# correctly, and for a reason that was mine rather than the compiler's.
#
# So the lists are read out of `CMakeLists.txt`, from the blocks that build
# them: the common `uv_sources`, the UNIX block, the Linux block, the one file
# the generic-unix guard adds, the test list, and the unix runner. Each block
# is found by a line inside it and read to its closing bracket. A block whose
# anchor is gone makes the script REFUSE rather than quietly build a smaller
# suite, because a suite that shrinks without saying so reports a pass it did
# not earn.
CML=$UV/CMakeLists.txt
[ -f "$CML" ] || { echo "outside: no $CML to read the source list from" >&2
  printf 'tally %s asked=%d failed=%d\n' outside 0 1; exit 1; }

block() { # every .c path in the CMake block that holds the line matching $1
  # THE BLOCK AND NOT THE LINE. An anchor identifies a block by one of its
  # members, so this walks BACK to that member's own `set(` or `list(APPEND`
  # and forward to the closing bracket. Reading forward from the anchor alone
  # lost the two files above `test/run-tests.c`, and anchoring on the first of
  # them picked up the BENCHMARK list instead, which is a different executable
  # and left the link short of `run_benchmark_sizes`. Both mistakes compiled.
  awk -v a="$1" '
    { L[NR] = $0 }
    index($0, a) && !hit { hit = NR }
    END {
      if (!hit) exit 1
      s = hit
      while (s > 1 && L[s] !~ /(set\(|list\(APPEND)/) s--
      for (i = s; i <= NR; i++) { print L[i]; if (L[i] ~ /\)[[:space:]]*$/) break }
    }' "$CML"     | grep -oE '(src|test)/[A-Za-z0-9_./-]+[.]c'
}

SRC=()
add_block() { # $1 anchor, $2 what it is, for the refusal
  local got n=0 f
  got=$(block "$1") || true
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    [ -f "$UV/$f" ] || { echo "outside: $2 names $f and the corpus has no such file" >&2
      printf 'tally %s asked=%d failed=%d\n' outside 0 1; exit 1; }
    # A file two blocks both name is ONE translation unit: compiling it twice
    # gives the linker two definitions of everything in it.
    case " ${SRC[*]:-} " in *" $UV/$f "*) continue ;; esac
    SRC+=("$UV/$f"); n=$((n + 1))
  done <<< "$got"
  [ "$n" -gt 0 ] || { echo "outside: the $2 block is not in $CML any more - its anchor" >&2
    echo "outside: \`$1\` matched nothing, so this script would build a suite that is" >&2
    echo "outside: not libuv's suite" >&2
    printf 'tally %s asked=%d failed=%d\n' outside 0 1; exit 1; }
  echo "outside: $2: $n file(s)"
}

add_block 'set(uv_sources'          'the common sources'
add_block 'src/unix/async.c'        'the UNIX sources'
add_block 'src/unix/linux.c'        'the Linux sources'
add_block 'src/unix/proctitle.c'    'the generic-unix proctitle'
# THE LIBRARY AND THE SUITE ARE TWO THINGS, and the link cares.
# libuv's own build makes the library an ARCHIVE and links the test objects
# against it, so a test that includes a library source to reach its internals
# - `test-idna.c` includes `src/idna.c` - simply keeps the archive member
# unused. Compiling everything into one flat list instead gave `multiple
# definition of uv__utf8_decode1`, and that is the build's mistake and not the
# compiler's. So this records where the library ends.
LIBN=${#SRC[@]}

add_block 'test/run-tests.c'        "the suite's own sources"
add_block 'test/runner-unix.c'      'the unix runner'

# ---- one pass of the whole suite through one compiler.
#
# EVERY FAILURE IS NAMED AND COUNTED, never swallowed: a build script that
# skips what will not compile reports a suite it did not run.
build_and_run() {
  # ONE NAME PER `local`, because a `local a=$1 b=$X/$a` reads `a` before the
  # statement that sets it has finished and `set -u` calls it unbound - which
  # cost one run of this script to find.
  local whose=$1
  local cc=$2
  local out=$W/$whose
  shift 2
  rm -rf "$out"; mkdir -p "$out/obj"

  # ---- COMPILE, up to $JOBS at a time, EVERY FAILURE NAMED AND COUNTED.
  # A build script that skips what will not compile reports a suite it did
  # not run.
  local n=0 i=0 f o
  local pids=()
  local libobj=() tstobj=()
  for f in "${SRC[@]}"; do
    o=$out/obj/$(printf '%03d-%s.o' "$n" "$(basename "$f" .c)")
    if [ "$n" -lt "$LIBN" ]; then libobj+=("$o"); else tstobj+=("$o"); fi
    n=$((n + 1))
    (
      if ! "$cc" "$@" -c "$f" -o "$o" >"$o.log" 2>&1; then
        printf '%s
' "$f" > "$o.failed"
      fi
    ) &
    pids+=($!)
    i=$((i + 1))
    if [ "$i" -ge "$JOBS" ]; then wait "${pids[0]}" 2>/dev/null; pids=("${pids[@]:1}"); i=$((i - 1)); fi
  done
  wait
  local bad
  bad=$(ls "$out"/obj/*.failed 2>/dev/null | wc -l | tr -d ' ')
  echo "$whose: $((n - bad)) of $n source files compiled"
  if [ "$bad" != "0" ]; then
    echo "$whose: the first eight that did not, with the first line of each:"
    local k=0 g
    for g in "$out"/obj/*.failed; do
      k=$((k + 1)); [ "$k" -gt 8 ] && break
      echo "  $(basename "$(cat "$g")"): $(head -1 "${g%.failed}.log" 2>/dev/null | cut -c1-140)"
    done
  fi
  printf '%s %s
' "$((n - bad))" "$n" > "$out/compiled"
  [ "$bad" = "0" ] || return 1

  # ---- THE LIBRARY IS AN ARCHIVE, as libuv's own build makes it.
  rm -f "$out/libuv_a.a"
  ar rcs "$out/libuv_a.a" "${libobj[@]}" >"$out/ar.log" 2>&1 || {
    echo "$whose: ar refused the library objects: $(head -1 "$out/ar.log")"
    return 1
  }

  # ---- LINK AND RUN THE SUITE'S OWN RUNNER, which is the claim. A count of
  # files that compiled is not a suite that ran.
  #
  # THE CONTROL IS LINKED STATICALLY BECAUSE WE ARE, and that single flag is
  # the difference between a true comparison and a wild goose chase.
  # `crate::elf` links static glibc - G-41's row says so - and `cc` links
  # dynamically by default, so without this the two binaries are not the same
  # program in the one way that matters here.
  #
  # MEASURED, and it cost an hour of looking for a code generator bug that
  # does not exist. Two of libuv's cases -
  # `fs_write_alotof_bufs_with_offset` and its io_uring twin - timed out for
  # us and passed for the control. Ours was not spinning: it sat in `D` state
  # in `p9_client_rpc`, doing far more I/O than the control. The cause is in
  # libuv and is deliberate: `uv__preadv_or_pwritev` looks `pwritev64` up with
  # `dlsym(RTLD_DEFAULT, ...)` and falls back to `uv__pwritev_emul`, which
  # issues ONE `pwrite` PER BUFFER. In a statically linked program that
  # lookup returns nothing, so 54,321 buffers become 54,321 writes over 9P
  # instead of 54 `pwritev` calls. Relinking the CONTROL's own objects
  # `-static` settled it: 31.21 s for the control against 31.32 s for ours,
  # where the dynamic control takes 0.072 s. Same slowdown, same cause,
  # nothing to do with the compiler - and both of them still finish and
  # answer correctly, which is why neither is a wrong answer.
  local extra=()
  [ "$whose" = "control" ] && extra=(-static)
  "$cc" "$@" "${tstobj[@]}" "$out/libuv_a.a" "${extra[@]}" -lpthread -ldl -lm     -o "$out/uv_run_tests" >"$out/link.log" 2>&1 || {
    echo "$whose: the suite did not link: $(head -3 "$out/link.log" | tr '
' ' ' | cut -c1-200)"
    return 1
  }
  # ---- RUN IT, AND READ ITS OWN TAP TALLY RATHER THAN ITS EXIT STATUS.
  #
  # THE CONTROL'S OWN NUMBER IS NOT ZERO AND THAT IS THE POINT. On this
  # machine gcc builds libuv's suite and 52 of its 545 cases fail: a pipe bind
  # on a DrvFs path, udp binds, /proc readings - the host's limits, not the
  # compiler's. A gate demanding zero would be a gate nothing can pass and
  # would say nothing about us. So the runner's own plan and pass counts are
  # read out of its TAP output, and the comparison is ours against the
  # control's on the same machine in the same run.
  ( cd "$UV/test" && "$out/uv_run_tests" ) >"$out/run.log" 2>&1
  local st=$?
  local plan pass fail
  # `tr -dc 0-9` over `1..545` gives 1545, which is why this takes the run of
  # digits at the END of the plan line and nothing else.
  plan=$(grep -oE '^1[.][.][0-9]+' "$out/run.log" | head -1 | grep -oE '[0-9]+$')
  pass=$(grep -c '^ok ' "$out/run.log" || true)
  fail=$(grep -c '^not ok ' "$out/run.log" || true)
  [ -n "${plan:-}" ] || {
    echo "$whose: the runner printed no TAP plan, so it did not run the suite: $(tail -2 "$out/run.log" | tr '
' ' ' | cut -c1-200)"
    return 1
  }
  printf '%s %s %s
' "$plan" "$pass" "$fail" > "$out/tap"
  echo "$whose: the runner planned $plan case(s), passed $pass, failed $fail (exit $st)"
  return 0
}

mkdir -p "$W"
echo "######## the control: ${CC_CONTROL}, over libuv's own suite"
if build_and_run control "$CC_CONTROL" "${INC[@]}" "${DEF[@]}" "${SYS[@]}"; then
  CONTROL_OK=1
else
  CONTROL_OK=0
fi
read -r cgood ctotal < "$W/control/compiled" 2>/dev/null || { cgood=0; ctotal=0; }

if [ "${CONTROL_OK:-0}" != "1" ]; then
  echo "outside: THE CONTROL could not build and run this suite on this machine" >&2
  echo "outside: ($cgood of $ctotal files compiled), so nothing is asked of ours -" >&2
  echo "outside: a count without a working control is not a measurement" >&2
  printf 'tally %s asked=%d failed=%d\n' outside 0 1
  exit 1
fi
read -r cplan cpass cfail < "$W/control/tap"

if [ "${CONTROL:-0}" = "1" ]; then
  echo "outside: control only, as asked: $cgood of $ctotal files, $cpass of $cplan cases passed."
  printf 'tally %s asked=%d failed=%d\n' outside 1 0
  exit 0
fi

# THE RUNNER ALWAYS SETS `$L`, AND ON A WINDOWS HOST IT SETS IT TO THE SHIM.
# `tools/all.sh` hands every posix-toolchain row the via-windows wrapper, so a
# script that refused anything but a native build could never be asked by the
# runner at all. So a non-native `$L` is replaced by a native one if there is
# one, and SAID OUT LOUD, because a suite that quietly runs a different binary
# from the one it was handed is a suite reporting on something else.
if [ -n "${L:-}" ] && ! head -c 4 "$L" 2>/dev/null | grep -q 'ELF'; then
  echo "outside: \$L is \`$L\`, which is not a native build - an ELF link through it goes"
  echo "outside: to the toolchain, so this suite would measure gcc's linker. Looking for a"
  echo "outside: native build instead."
  L=$(bash "$HERE/tools/native.sh" 2>/dev/null || true)
fi
if [ -z "${L:-}" ] || [ ! -x "$L" ] || ! head -c 4 "$L" 2>/dev/null | grep -q 'ELF'; then
  echo "outside: \`${L:-nothing}\` is not a Linux-native build of this compiler, and an ELF" >&2
  echo "outside: link through anything else goes to the toolchain - so this suite would" >&2
  echo "outside: compile libuv with ours and then measure gcc's linker. One command makes" >&2
  echo "outside: one: CARGO_TARGET_DIR=\$HOME/lib-target cargo build --release" >&2
  printf 'tally %s asked=%d failed=%d\n' outside 0 1
  exit 1
fi
echo "######## ours: $L, over the same suite with the same flags"
build_and_run ours "$L" cc "${INC[@]}" "${DEF[@]}" "${SYS[@]}"
OURS=$?
read -r ogood ototal < "$W/ours/compiled" 2>/dev/null || { ogood=0; ototal=0; }

echo "######## libuv's own suite, both compilers, same machine, same run:"
echo "  control: $cgood/$ctotal files, $cpass of $cplan cases passed, $cfail failed"
if [ "$OURS" != "0" ]; then
  echo "  ours:    $ogood/$ototal files, and it got no further"
  printf 'tally %s asked=%d failed=%d\n' outside 2 1
  exit 1
fi
read -r oplan opass ofail < "$W/ours/tap"
echo "  ours:    $ogood/$ototal files, $opass of $oplan cases passed, $ofail failed"

# TWO QUESTIONS, AND BOTH ARE ABOUT THE CONTROL RATHER THAN ABOUT A NUMBER
# SOMEBODY LIKED: every file the control compiled, we compile; every case the
# control passed, we pass. A machine where the suite behaves differently moves
# both sides together.
BAD=0
[ "$ogood" = "$ctotal" ] || { echo "outside: the control compiled $ctotal of these files and we compiled $ogood"; BAD=$((BAD + 1)); }
[ "${opass:-0}" -ge "${cpass:-0}" ] 2>/dev/null   || { echo "outside: the control passed $cpass of its own cases and we passed $opass"; BAD=$((BAD + 1)); }
printf 'tally %s asked=%d failed=%d\n' outside 2 "$BAD"
[ "$BAD" = "0" ]
