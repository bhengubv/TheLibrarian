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

# Release first: three of these suites run the binary thousands of times and
# the debug build is a different experience. Either is correct.
BIN=${BIN:-}
if [ -z "$BIN" ]; then
  for c in target/release/librarian.exe target/release/librarian \
           target/debug/librarian.exe target/debug/librarian; do
    [ -x "$SRC/$c" ] && { BIN=$SRC/$c; break; }
  done
fi
[ -n "$BIN" ] && [ -x "$BIN" ] || {
  echo "no librarian binary in target/; build one first"
  exit 1
}

WORK=${WORK:-$SRC/tools/all-work}
ONLY=${ONLY:-}
mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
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

# A copy of the distro's include trees on a filesystem the Windows binary can
# open. tools/librarian-via-windows.sh explains why it is needed; this makes
# it once, with that file's own command, so a fresh checkout is not red for a
# reason nobody wrote down.
SYSROOT=${SYSROOT:-$SRC/target/wsl-sysroot}
make_sysroot() {
  [ -d "$SYSROOT/usr/include" ] && return 0
  echo "    (copying the distro's headers to target/wsl-sysroot, once)"
  mkdir -p "$SYSROOT" || return 1
  local u
  u=$(printf '%s' "$SYSROOT" | sed 's|^/\([a-z]\)/|/mnt/\1/|')
  local s=$WORK/sysroot.sh
  {
    printf '#!/usr/bin/env bash\n'
    printf 'set -e\n'
    printf 'mkdir -p %s\n' "$u"
    printf 'tar -C / --dereference -cf - usr/include usr/lib/gcc/*/*/include'
    printf ' | tar -C %s -xf -\n' "$u"
  } > "$s"
  # MSYS_NO_PATHCONV, because this shell REWRITES any argument that looks like
  # a Unix path on its way to a Windows program. `/mnt/c/x` left here as
  # `C:/Program Files/Git/mnt/c/x`, and the distro reported the only thing it
  # could: no such file.
  MSYS_NO_PATHCONV=1 wsl.exe -d "$DISTRO" -e bash \
    "$(printf '%s' "$s" | sed 's|^/\([a-z]\)/|/mnt/\1/|')" > "$WORK/sysroot.log" 2>&1
}

# ------------------------------------------------- what a row is missing
missing_for() {
  local needs=$1
  case $needs in
    our-binary|own-check) ;;
    programs=*)
      local p
      for p in ${needs#programs=}; do
        command -v "$p" >/dev/null 2>&1 || echo "$p (not on PATH)"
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
    ( cd "$SRC" && ONLY= $cmd ) > "$log" 2>&1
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
        printf 'export L=%s/tools/librarian-via-windows.sh\n' "$UNIX_SRC"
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
