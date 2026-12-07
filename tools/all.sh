#!/usr/bin/env bash
# EVERY SUITE THIS PROJECT HAS, IN ONE RUN, WITH ONE NUMBER AT THE END.
#
# WHY. "Are all the tests green?" was answered here from memory, and the
# answer named three suites as unrunnable on this machine. Two of them need
# no toolchain and say so in their own headers; the third found all six of
# its toolchains. All three were green. Nobody had run them because nothing
# runs them: there were eight commands to remember, each with its own
# environment, and remembering is not a finish line.
#
# THE LIST IS NOT IN THIS FILE. `librarian harnesses --tsv` prints it, from
# the register in src/harnesses.rs, and a test there asserts that this script
# names no suite of its own - because a second copy of the list would drift
# from the first and the drift would read as a pass.
#
# WHAT GREEN MEANS HERE. Three things, and all three are needed:
#
#   every suite ran           a missing toolchain is UNASKED and FAILS the
#                             run. Nine suites and a silent skip means a
#                             green run on a machine with nothing installed,
#                             which is worse than no runner at all.
#   nothing failed            the suite's own exit status.
#   the count matches         each suite says how many questions it asked and
#                             the register says how many it should ask. A
#                             suite that quietly asks fewer is the shape of
#                             every false green this project has had: the
#                             failures are not failures, they are absences.
#
# IT RUNS EVERYTHING. Three rows used to be exempt - the sweeps over somebody
# else's tree - on the grounds that their output is a work list and no number
# in them means green. They were also the only harnesses asking real C whether
# this compiler can build it, and they held two files it cannot. So the run
# could print every suite green while the compiler failed on real code. A
# declared gap explains a failure and does not recolour it, so they are gates,
# and this run is red until they pass.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)

# Release first WHERE BOTH ARE CURRENT: three of these suites run the binary
# thousands of times and the debug build is a different experience. Either is
# correct, and a binary older than the tree is not - which is the part this
# used to get wrong. It took the FIRST that existed, and on this host that was
# a release build from ten hours before the commit that rewrote four of the
# files it is made of. Three suites then reported 518 green questions about
# code that is not in the tree any more.
#
# So the newest of them wins and release wins a tie.
BIN=${BIN:-}
if [ -z "$BIN" ]; then
  for c in target/release/librarian.exe target/release/librarian \
           target/debug/librarian.exe target/debug/librarian; do
    [ -x "$SRC/$c" ] || continue
    [ -z "$BIN" ] || [ "$SRC/$c" -nt "$BIN" ] || continue
    BIN=$SRC/$c
  done
fi
[ -n "$BIN" ] && [ -x "$BIN" ] || {
  echo "no librarian binary in target/; build one first"
  exit 1
}
# AND IT SAYS SO WHEN THE NEWEST IS STILL BEHIND. The newest of two stale
# binaries is not a current one, and nothing here may build: that is the
# caller's decision every time. So the run states the gap in one line and
# carries on rather than deciding for them - and a green run with this line
# above it is a green run about code that has been edited since.
STALE=$(find "$SRC/src" -name '*.rs' -newer "$BIN" 2>/dev/null | wc -l | tr -d ' ')
[ "${STALE:-0}" -eq 0 ] || printf 'note: %s source file(s) are newer than %s, which was built before them\n' \
  "$STALE" "${BIN#"$SRC"/}"

WORK=${WORK:-$SRC/tools/all-work}
ONLY=${ONLY:-}
mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
# THE LOCK IS TAKEN BY tools/lock.sh AND NOT BY A LINE HERE, and the eleven
# days this runner spent refusing to start are the whole reason. It used to
# write `$$` under `noclobber` and remove it from the trap below; a trap does
# not run when the shell is killed, so one killed run on 2026-11-26 left the
# number 72 on disk and every run in this work directory refused from that
# day until 2026-12-07. The file beside this one writes an OWNER instead and
# clears a lock only where the owner can be SHOWN to be gone - read it for
# the three proofs and for why a lock from the other side of the WSL boundary
# is never one of them.
. "$HERE/lock.sh"
if ! lock_acquire "$LOCK"; then
  printf 'another run holds %s (%s)
' "$LOCK" "$(lock_held_by "$LOCK")"
  printf '  to run beside it:   WORK=<dir> bash tools/all.sh
'
  printf '  once you are sure nothing is running:   rm %s
' "$LOCK"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

# ------------------------------------------------- the two crossings
#
# A control C compiler, and a POSIX assembler beside the suite that spawns
# one. On a Linux host both are simply there. On this Windows host neither
# is, and both are reached in the distro - which is what the two helpers next
# to this file are for. Decided ONCE here rather than per row, so that the
# reason a suite could not run is a sentence and not a surprise.
CONTROL_CMD=${CONTROL:-}
if [ -z "$CONTROL_CMD" ]; then
  if command -v cc >/dev/null 2>&1; then
    CONTROL_CMD=cc
  elif command -v wsl.exe >/dev/null 2>&1; then
    CONTROL_CMD=$HERE/cc-via-wsl.sh
  fi
fi

POSIX_HOW=
if command -v as >/dev/null 2>&1 && command -v cc >/dev/null 2>&1; then
  POSIX_HOW=host
elif command -v wsl.exe >/dev/null 2>&1; then
  POSIX_HOW=distro
fi
DISTRO=${WSL_DISTRO_NAME:-Ubuntu-24.04}
# The distro's own path for this repository. /c/x in this shell is /mnt/c/x
# there, and a suite handed the wrong one fails as "no such file" with
# nothing to say about why.
UNIX_SRC=$(printf '%s' "$SRC" | sed 's|^/\([a-z]\)/|/mnt/\1/|')

# A copy of the distro's include trees AND OF THE OBJECTS AND LIBRARIES A
# LINK OPENS, on a filesystem the Windows binary can read.
# tools/librarian-via-windows.sh explains why it is needed; this is the ONE
# place that makes it, so a fresh checkout is not red for a reason nobody
# wrote down.
#
# IT CARRIED HEADERS ONLY, AND HALF A TOOLCHAIN IS NOT A TOOLCHAIN. Two
# clangs already installed on this Windows host assemble what this tree emits
# into an ELF object, exit 0, nothing downloaded. The LINK then failed, and
# `ld.lld` named every file it could not open: Scrt1.o, crti.o, crtbeginS.o,
# crtendS.o, crtn.o, and -lgcc, -lgcc_s, -lc. So this compiler could reach
# machine code on this host and could not reach a PROGRAM - five red cases in
# the cargo suite, with no way to go green that did not put the distro in the
# link path.
#
# THE MEMBER LIST IS THE MEASURED DEMAND AND NOT A GUESS. Every name below is
# either a file `ld.lld` asked for by name, or a file named INSIDE one of the
# linker scripts it opens. Three of these "libraries" are scripts and not
# objects: libc.so names /lib/x86_64-linux-gnu/libc.so.6, libc_nonshared.a
# and the loader; libm.so names libm.so.6 and libmvec.so.1; libgcc_s.so names
# libgcc_s.so.1 relative, to be found on the search path. The paths inside
# them are ABSOLUTE and the linker prefixes them with the sysroot, which is
# why BOTH spellings are below - `lib/...` and `usr/lib/...`. On the real
# system /lib is a symlink to usr/lib; inside this copy it cannot be, because
# a symlink the distro writes onto a DrvFs mount is not one a Windows program
# can follow.
#
# WHOLE DIRECTORIES WOULD BE 706M: 666M of usr/lib/x86_64-linux-gnu and 40M
# of the gcc directory. This list takes the copy from 47M to 54M, measured on
# a sysroot built from scratch by this function and nothing else.
#
# WHAT IT DELIBERATELY DOES NOT CARRY: libc.a, libm.a, libstdc++.a and
# crtbeginT.o - the static set, which only a `-static` link opens. A row in
# the register does link statically now, handing our own linker gcc's archives
# for all ten languages, and the answer is still not this list: two of those
# rows reach archives under a HOME directory and one reaches /usr/local/go,
# and a copy big enough for them is most of the distro.
# tools/librarian-via-windows.sh hands the binary any path this copy does not
# hold, over the share WSL publishes - slower, and complete. So this list
# stays what a COMPILE opens, which is where a local copy earns its disk.
SYSROOT=${SYSROOT:-$SRC/target/wsl-sysroot}

# AND WHETHER THAT BINARY IS NATIVE TO THE SHELL THIS IS RUNNING IN, which is
# a different question from whether a POSIX toolchain is here - and the one
# combination the check below used to get wrong.
#
# MEASURED on 2026-12-05, running this file from inside the distro: `as` and
# `cc` are both there, so every POSIX suite took the host route and was handed
# `L=target/release/librarian.exe`. That binary RUNS in the distro, through
# binfmt, and it is still a Windows program: a path the distro spells
# /mnt/c/x is C:/x to it, so every single case failed as
# `/mnt/c/.../return_constant.c: not a file`. The C suite read 405 of 423
# failed where the same binary standalone reads 423 of 423, libuv swept 45 of
# 62, and four suites asked none of their questions - sixteen red suites that
# look exactly like a compiler regression and are a runner fault.
#
# THE WRAPPER IS THE ANSWER AND IT ALREADY EXISTED. tools/librarian-via-windows.sh
# translates the arguments, redirects an absolute /usr path into the sysroot
# copy, and hands the assembler and linker back to the distro; it is a
# drop-in for the binary, so every route below gets it by name without
# knowing anything about it.
NATIVE=yes
case "$BIN" in
  *.exe) [ "$(uname -s 2>/dev/null)" = Linux ] && NATIVE=no ;;
esac
if [ "$NATIVE" = no ]; then
  [ -d "$SYSROOT/usr/include" ] || {
    echo "the binary is $BIN, a Windows program, and this shell is the distro."
    echo "That crossing needs target/wsl-sysroot, which is not there - run this"
    echo "from Git Bash on the Windows side, where the runner makes it."
    exit 1
  }
  printf 'note: %s is a Windows binary and this shell is the distro, so every suite reaches it through tools/librarian-via-windows.sh\n' \
    "${BIN#"$SRC"/}"
  export WIN_BIN=$BIN
  BIN=$HERE/librarian-via-windows.sh
fi
make_sysroot() {
  # BOTH HALVES. This asked about the headers alone, so every machine that
  # already had the include-only copy from before would have skipped the
  # libraries for good - the upgrade would have been invisible and the five
  # cases would have stayed red with the fix sitting in the tree.
  [ -d "$SYSROOT/usr/include" ] \
    && [ -f "$SYSROOT/usr/lib/x86_64-linux-gnu/Scrt1.o" ] && return 0
  echo "    (copying the distro's headers and link libraries to target/wsl-sysroot, once)"
  mkdir -p "$SYSROOT" || return 1
  local u
  u=$(printf '%s' "$SYSROOT" | sed 's|^/\([a-z]\)/|/mnt/\1/|')
  local s=$WORK/sysroot.sh
  {
    printf '#!/usr/bin/env bash\n'
    printf 'set -e\n'
    printf 'mkdir -p %s\n' "$u"
    # cd /, BECAUSE THIS SHELL EXPANDS THE GLOBS AND NOT tar. `-C /` moves
    # tar, not the shell that wrote tar's arguments, so `usr/lib/gcc/*/*/...`
    # expanded against whatever directory bash happened to start in and
    # reached tar as a literal asterisk: "Cannot stat". The include glob had
    # the same latent bug all along and only worked because the shell
    # happened to start at /.
    printf 'cd /\n'
    printf 'tar -C / --dereference -cf -'
    printf ' usr/include usr/lib/gcc/*/*/include'
    # The objects every link begins and ends with.
    printf ' usr/lib/x86_64-linux-gnu/Scrt1.o'
    printf ' usr/lib/x86_64-linux-gnu/crt1.o'
    printf ' usr/lib/x86_64-linux-gnu/crti.o'
    printf ' usr/lib/x86_64-linux-gnu/crtn.o'
    printf ' usr/lib/gcc/*/*/crtbegin.o usr/lib/gcc/*/*/crtbeginS.o'
    printf ' usr/lib/gcc/*/*/crtend.o usr/lib/gcc/*/*/crtendS.o'
    # -lc, -lgcc, -lgcc_s, -lm, -lstdc++, and what their scripts name.
    printf ' usr/lib/x86_64-linux-gnu/libc.so'
    printf ' usr/lib/x86_64-linux-gnu/libc_nonshared.a'
    printf ' usr/lib/x86_64-linux-gnu/libm.so'
    printf ' usr/lib/x86_64-linux-gnu/libm.so.6'
    printf ' usr/lib/x86_64-linux-gnu/libmvec.so.1'
    printf ' usr/lib/x86_64-linux-gnu/libgcc_s.so.1'
    printf ' usr/lib/x86_64-linux-gnu/libstdc++.so.6'
    printf ' usr/lib/gcc/*/*/libgcc.a usr/lib/gcc/*/*/libgcc_eh.a'
    printf ' usr/lib/gcc/*/*/libgcc_s.so usr/lib/gcc/*/*/libstdc++.so'
    # The second spelling, for the absolute paths inside those scripts.
    printf ' lib/x86_64-linux-gnu/libc.so.6'
    printf ' lib/x86_64-linux-gnu/libm.so.6'
    printf ' lib/x86_64-linux-gnu/libmvec.so.1'
    printf ' lib/x86_64-linux-gnu/libgcc_s.so.1'
    printf ' lib64/ld-linux-x86-64.so.2'
    printf ' | tar -C %s -xf -\n' "$u"
  } > "$s"
  # MSYS_NO_PATHCONV, because this shell REWRITES any argument that looks like
  # a Unix path on its way to a Windows program. `/mnt/c/x` left here as
  # `C:/Program Files/Git/mnt/c/x`, and the distro reported the only thing it
  # could: no such file.
  MSYS_NO_PATHCONV=1 wsl.exe -d "$DISTRO" -e bash \
    "$(printf '%s' "$s" | sed 's|^/\([a-z]\)/|/mnt/\1/|')" > "$WORK/sysroot.log" 2>&1
}

# ------------------------------------------------- the tools the cargo row spawns
#
# WHY ONE ROW NEEDS A DECISION HERE. Five of the 791 cases in the cargo suite
# run our machine-code encoder end to end. That encoder produces assembly
# TEXT, and turning text into a program is `as` and `cc` - two platform
# programs our compiler SPAWNS. On this Windows host neither exists, so the
# row declares `as` in its needs and `missing_for` below marked it UNASKED:
# 791 questions not asked, where the undeclared version at least answered
# 786. Declaring a gap explains it. It does not close it, and a declaration
# that turns answers into silence is worse than the gap it describes.
#
# WHAT CLOSES IT. The assembly this tree emits is System V and ELF, and a
# clang on PATH assembles and links it with `--target=` and a `--sysroot=`
# pointed at the copy `make_sysroot` builds. MEASURED BEFORE IT IS TRUSTED:
# `native_works` below builds a whole program, because a clang that cannot
# find a sysroot would turn five honest failures into five confusing ones.
#
# AND ONLY THIS ROW. The other rows that want a toolchain declare
# `control-compiler` or `posix-toolchain`, and neither may take this route. A
# control compiler is the thing that decides whether a refusal is ours or the
# tree's, and the two candidates do not agree: over 331 files of somebody
# else's C the distro's gcc 13 and this clang 21 return the same verdict for
# 330 and differ on one. A suite that RUNS what it builds cannot take it
# either, because a Linux ELF does not run on Windows.
#
# BOTH REASONS LIVE IN src/harnesses.rs, BESIDE THE ROWS THEY ARE ABOUT, and
# the first draft of this comment put them here instead - which named two
# suites and failed the test that keeps this runner from holding a second
# copy of the register. That test was right: a runner that knows a suite by
# name is a runner that can disagree with the list.
NATIVE_CC=${NATIVE_CC:-}
NATIVE_CXX=${NATIVE_CXX:-}
command -v clang >/dev/null 2>&1 && [ -z "$NATIVE_CC" ] && NATIVE_CC=clang
command -v clang++ >/dev/null 2>&1 && [ -z "$NATIVE_CXX" ] && NATIVE_CXX=clang++
CROSS_TARGET=${CROSS_TARGET:-x86_64-unknown-linux-gnu}

# A path the tool can open. In this shell the repository is /c/x and a Windows
# program needs C:/x; `cygpath` exists only in that shell, which makes it the
# test for whether the conversion applies at all.
host_path() {
  if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else printf '%s' "$1"; fi
}

# Does that compiler really assemble AND link against that sysroot? A whole
# program, not a syntax check: the sysroot carried headers only until
# recently, and a probe that stopped at compiling would have passed throughout
# the time the link was impossible.
#
# AND WHICH LINKER IT CAN REACH IS PROBED, NOT ASSUMED. Asked plainly, this
# clang reported `unable to execute command: program not executable`: it had
# found an `ld` on PATH that it cannot start, because a Windows clang looking
# for a Linux linker finds whatever the shell put there. `-fuse-ld=lld` names
# the one that ships beside it. Both are tried, in that order, so a host whose
# clang has no lld still gets an answer rather than this run's assumption.
NATIVE_LINK_FLAGS=
native_works() {
  local w=$WORK/native-probe
  rm -rf "$w"; mkdir -p "$w" || return 1
  printf 'int main(void){return 0;}\n' > "$w/p.c"
  local cand
  for cand in "-fuse-ld=lld" ""; do
    if "$NATIVE_CC" --target="$CROSS_TARGET" --sysroot="$(host_path "$SYSROOT")" \
         $cand -o "$(host_path "$w/p")" "$(host_path "$w/p.c")" > "$w/log" 2>&1; then
      NATIVE_LINK_FLAGS=$cand
      return 0
    fi
  done
  return 1
}

TOOL_AS=; TOOL_AS_FLAGS=; TOOL_CC=; TOOL_CC_FLAGS=; TOOL_CXX=; TOOL_CXX_FLAGS=
TOOLS_HOW=none
if command -v as >/dev/null 2>&1 && command -v cc >/dev/null 2>&1; then
  # Nothing to declare: the defaults in crate::linker name exactly these.
  TOOLS_HOW=host
elif [ -n "$NATIVE_CC" ] && make_sysroot && native_works; then
  TOOLS_HOW=native
  TOOL_AS=$NATIVE_CC
  TOOL_AS_FLAGS="--target=$CROSS_TARGET"
  TOOL_CC=$NATIVE_CC
  TOOL_CC_FLAGS="--target=$CROSS_TARGET --sysroot=$(host_path "$SYSROOT") $NATIVE_LINK_FLAGS"
  # C++ links against its own runtime, which is why crate::linker carries a
  # third name rather than a second.
  TOOL_CXX=${NATIVE_CXX:-$NATIVE_CC}
  TOOL_CXX_FLAGS="--target=$CROSS_TARGET --sysroot=$(host_path "$SYSROOT") $NATIVE_LINK_FLAGS"
fi

# WHAT WILL ACTUALLY BE SPAWNED, rather than the bare name.
#
# This is what makes a row's declaration a question about THIS RUN instead of
# a question about /usr/bin. `as` is not on this host's PATH and never will
# be; the route above provides one, and a row that needs an assembler should
# be asked whether it has the assembler it is going to use.
resolved_tool() {
  case $1 in
    as)  printf '%s' "${TOOL_AS:-as}" ;;
    cc)  printf '%s' "${TOOL_CC:-cc}" ;;
    c++) printf '%s' "${TOOL_CXX:-c++}" ;;
    *)   printf '%s' "$1" ;;
  esac
}

runnable() {
  local t
  t=$(resolved_tool "$1")
  case $t in
    # A declared path, which is what a shim or a toolchain outside PATH is.
    */*|?:*) [ -f "$t" ] ;;
    *)       command -v "$t" >/dev/null 2>&1 ;;
  esac
}

if [ "$TOOLS_HOW" != host ]; then
  printf 'tools: %s' "$TOOLS_HOW"
  [ "$TOOLS_HOW" = native ] \
    && printf ' - %s for the assembler and %s for the link, against %s' \
         "$(resolved_tool as)" "$(resolved_tool cc)" "$SYSROOT"
  [ "$TOOLS_HOW" = none ] \
    && printf ' - no as/cc on PATH and no clang to stand in for them'
  printf '\n'
fi

# ------------------------------------------------- what a row is missing
missing_for() {
  local needs=$1
  case $needs in
    our-binary|own-check) ;;
    programs=*)
      local p
      for p in ${needs#programs=}; do
        runnable "$p" || echo "$p (looked for '$(resolved_tool "$p")')"
      done
      ;;
    control-compiler)
      [ -n "$CONTROL_CMD" ] || echo "a control C compiler - no cc on PATH and no wsl.exe"
      ;;
    posix-toolchain)
      [ -n "$POSIX_HOW" ] || echo "a POSIX assembler, linker and control compiler - no cc on PATH and no wsl.exe"
      ;;
    *) echo "an unknown requirement '$needs'; teach this runner about it" ;;
  esac
}

# ------------------------------------------------- running one row
run_row() {
  local name=$1 cmd=$2 needs=$3 log=$4
  local first=${cmd%% *}

  # ONLY= IS CLEARED ON THE WAY IN, and the count check is what found that it
  # had to be. `ONLY` selects a suite here and a LANGUAGE in three of the
  # suites, so `ONLY=scanner bash tools/all.sh` reached scanner.sh as "run
  # only the language called scanner", which is none of them. It ran nothing,
  # failed nothing, and reported success. The first thing this runner was
  # asked, it got wrong, and the only reason it was not a green run is that a
  # suite which asks 0 of its 67 questions is counted as having lost them.

  # cargo is the only row whose output is not ours to shape, so it is the
  # only row with a special case: its own result line is turned into the
  # tally line every other suite prints for itself. Both numbers are summed
  # over the lines it prints, because the doc tests report separately.
  if [ "$first" = "cargo" ]; then
    # THE DECLARED TOOLS, and empty is the same as unset - crate::linker's
    # `tool_from` treats a blank setting as no setting, deliberately, so the
    # `host` route passes nothing and gets `as` and `cc` exactly as before.
    ( cd "$SRC" && ONLY= \
        LIBRARIAN_AS="$TOOL_AS" LIBRARIAN_AS_FLAGS="$TOOL_AS_FLAGS" \
        LIBRARIAN_CC="$TOOL_CC" LIBRARIAN_CC_FLAGS="$TOOL_CC_FLAGS" \
        LIBRARIAN_CXX="$TOOL_CXX" LIBRARIAN_CXX_FLAGS="$TOOL_CXX_FLAGS" \
        $cmd ) > "$log" 2>&1
    local status=$?
    awk '/^test result:/ { a += $4; f += $6 }
         END { printf "tally cargo asked=%d failed=%d\n", a + 0, f + 0 }' "$log" >> "$log"
    return $status
  fi

  case $needs in
    posix-toolchain)
      if [ "$POSIX_HOW" = host ]; then
        ( cd "$SRC" && ONLY= L=$BIN W=$WORK/$name CC=cc bash $cmd ) > "$log" 2>&1
        return $?
      fi
      # The suite runs in the distro, beside the assembler it spawns, and
      # reaches our binary back across the boundary. The invocation is
      # WRITTEN TO A FILE because wsl.exe does not carry the caller's
      # variables - an empty $L there is a suite that tests nothing and says
      # it passed.
      make_sysroot || return 1
      local s=$WORK/$name.in-distro.sh
      {
        printf '#!/usr/bin/env bash\n'
        printf 'cd %s || exit 1\n' "$UNIX_SRC"
        # RUSTUP'S OWN FILE, because nothing in this distro reads it. MEASURED:
        # `command -v rustc` is empty in `wsl.exe -e bash` AND in `wsl.exe -e
        # bash -l`, ~/.cargo/env is there, and no dotfile mentions cargo - so a
        # shell that does not source it has no rust toolchain at all, and one
        # row of one suite spawns rustc by name. This is the file rustup writes
        # for exactly that purpose, so sourcing it is not a change to the
        # machine. The row is the test of this line.
        printf '[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"\n'
        printf 'export L=%s/tools/librarian-via-windows.sh\n' "$UNIX_SRC"
        # AND THE BINARY THAT CROSSING RUNS, in the spelling the distro uses
        # for it. The crossing has a default of its own - release - and a
        # default is not a choice: without this line the suite reports on
        # whatever release build is on the disk while the runner has already
        # picked a newer one, checked it is executable, and could name it.
        printf 'export WIN_BIN=%s\n' \
          "$(printf '%s' "$BIN" | sed 's|^/\([a-z]\)/|/mnt/\1/|')"
        printf 'export W=%s/target/all-%s\n' "$UNIX_SRC" "$name"
        printf 'export SHIMS=%s/target/all-%s/shims\n' "$UNIX_SRC" "$name"
        printf 'export ONLY=
'
        printf 'exec bash %s\n' "$cmd"
      } > "$s"
      MSYS_NO_PATHCONV=1 wsl.exe -d "$DISTRO" -e bash \
        "$(printf '%s' "$s" | sed 's|^/\([a-z]\)/|/mnt/\1/|')" > "$log" 2>&1
      return $?
      ;;
    control-compiler)
      # AND THE SYSROOT, WHICH IS WHY THIS ROW COULD NOT BE RUN BY HAND.
      # The front-end report asks the toolchain standing next to it for the system
      # include path, and on this host there is no such toolchain - so it takes
      # SYSROOT instead, and the copy `make_sysroot` already puts in
      # target/wsl-sysroot for the compiler's own suite is exactly it. Passed only off a
      # host toolchain: where there is a real `cc`, its own built-in path is
      # better than a copy of somebody else's.
      local root=
      if [ "$POSIX_HOW" != host ]; then
        make_sysroot || return 1
        root=$SYSROOT
      fi
      ( cd "$SRC" && ONLY= BIN=$BIN CONTROL=$CONTROL_CMD SYSROOT=$root \
          WORK=$WORK/$name bash $cmd ) > "$log" 2>&1
      return $?
      ;;
    *)
      # Unquoted on purpose: a command may carry arguments, as the
      # classifier's --self-test does.
      ( cd "$SRC" && ONLY= BIN=$BIN WORK=$WORK/$name bash $cmd ) > "$log" 2>&1
      return $?
      ;;
  esac
}

# ------------------------------------------------- the register
mapfile -t ROWS < <("$BIN" harnesses --tsv)
[ "${#ROWS[@]}" -gt 0 ] || { echo "the register printed nothing"; exit 1; }

green=0; red=0; unasked=0
asked_total=0; declared_total=0
NOTES=""

printf '\n%-12s %-8s %-7s %-7s %s\n' SUITE RESULT ASKED WANTED ''
printf '%-12s %-8s %-7s %-7s %s\n' ------------ -------- ------- ------- ''

for row in "${ROWS[@]}"; do
  IFS=$'\t' read -r name cmd cases needs <<< "$row"
  [ -n "${name:-}" ] || continue
  [ -z "$ONLY" ] || [ "$ONLY" = "$name" ] || continue

  declared_total=$((declared_total + cases))

  gone=$(missing_for "$needs")
  if [ -n "$gone" ]; then
    printf '%-12s %-8s %-7s %-7s %s\n' "$name" UNASKED "-" "$cases" "$gone"
    unasked=$((unasked + 1))
    NOTES="$NOTES  $name: not asked - $gone"$'\n'
    continue
  fi

  log=$WORK/$name.log
  rm -rf "$WORK/$name"
  run_row "$name" "$cmd" "$needs" "$log"
  status=$?

  line=$(grep -h '^tally ' "$log" 2>/dev/null | tail -1)
  if [ -z "$line" ]; then
    printf '%-12s %-8s %-7s %-7s %s\n' "$name" SILENT "-" "$cases" "no tally line; see $log"
    red=$((red + 1))
    NOTES="$NOTES  $name: printed no tally line, so nothing it did can be counted - $log"$'\n'
    continue
  fi
  a=$(printf '%s' "$line" | sed -n 's/.*asked=\([0-9]*\).*/\1/p')
  f=$(printf '%s' "$line" | sed -n 's/.*failed=\([0-9]*\).*/\1/p')
  a=${a:-0}; f=${f:-0}
  asked_total=$((asked_total + a))

  # In this order, because each case is a different true sentence and the
  # first one that fits is the one worth printing. A suite that could not ask
  # a question exits non-zero AND comes up short, and the shortfall is the
  # more useful of the two to read.
  if [ "$f" -gt 0 ]; then
    printf '%-12s %-8s %-7s %-7s %s\n' "$name" FAILED "$a" "$cases" "$f failed; see $log"
    red=$((red + 1))
    NOTES="$NOTES  $name: $f of $a failed - $log"$'\n'
  elif [ "$a" -ne "$cases" ]; then
    printf '%-12s %-8s %-7s %-7s %s\n' "$name" COUNT "$a" "$cases" "asked a different number than the register declares"
    red=$((red + 1))
    NOTES="$NOTES  $name: asked $a questions and src/harnesses.rs declares $cases. Nothing failed, which is the point: a suite that asks fewer questions than it used to has lost them, not passed them. Fix the suite, or change the number and say why."$'\n'
  elif [ "$status" -ne 0 ]; then
    printf '%-12s %-8s %-7s %-7s %s\n' "$name" EXIT "$a" "$cases" "exited $status with nothing failing; see $log"
    red=$((red + 1))
    NOTES="$NOTES  $name: asked every question, failed none, and still exited $status - $log"$'\n'
  else
    printf '%-12s %-8s %-7s %-7s %s\n' "$name" ok "$a" "$cases" ''
    green=$((green + 1))
  fi
done

echo
if [ -n "$NOTES" ]; then
  printf '%s' "$NOTES"
  echo
fi

printf '%d green, %d red, %d unasked; %d of %d questions asked\n' \
  "$green" "$red" "$unasked" "$asked_total" "$declared_total"
[ "$red" -eq 0 ] && [ "$unasked" -eq 0 ]
