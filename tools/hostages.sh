#!/usr/bin/env bash
# DOES THE HOSTAGE DETECTOR DETECT? ASKED BOTH WAYS, ON BOTH PLATFORMS.
#
# WHY THIS EXISTS. `librarian assess` inventories the machine and classifies
# every limit as physical or imposed, and on the machine this was written for
# it reports `imposed: none found by the checks that ran`. That sentence is
# identical whether the detector works or is broken, and nothing in this tree
# had ever made it say anything else. A detector with no positive control is a
# function nobody has called.
#
# It was broken, and the control found it in a minute. Started under a Windows
# affinity mask of two processors - the mask read back as 3 against a system
# mask of 255, so the restriction was provably in force - the assessment
# reported `cpu.logical 8 physical` with nothing imposed, while six of the
# eight were unreachable. Everything above it then plans against eight:
# `--jobs auto` starts eight compilers on two processors.
#
# TWO HALVES, AND BOTH ARE QUESTIONS:
#
#   the negative control   nothing is restricted, so no row may cry wolf
#   the positive controls  one limit really in force, and the row for it MUST
#                          fire while the other four stay quiet
#
# The second half cannot be faked. A detector that says IMPOSED about
# everything passes the first half and fails here.
#
# THE SAME FIFTEEN QUESTIONS ON WINDOWS AND ON LINUX, which is the point of the
# table below. Each platform restricts a process its own way and this script
# knows both, so neither platform is the one where the questions are skipped. A
# suite that reports UNASKED on half the machines it runs on is a suite that
# made the untested half look like the tested one.
#
#   limit        Windows                      Linux
#   affinity     start /affinity 3            taskset -c 0,1
#   priority     start /low                   nice -n 10
#   rate cap     a job object it makes        systemd-run --user CPUQuota=20%
#   memory cap   a job object it makes        systemd-run --user MemoryMax=512M
#   throttle     a per-process EcoQoS state   none: the platform has no such
#                                             mechanism, which is itself the
#                                             answer the row must give
#
# Every one of those was measured before it was written into this script. The
# Linux cgroup route is `systemd-run --user` and not a cgroup of our own
# making, because a process in `init.scope` cannot move itself into one: the
# common ancestor is the root and the root is not ours. Tried, refused,
# recorded, routed around.
#
# Nothing here touches a system setting, a security setting or another process,
# and nothing outlives the run.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN"; exit 1; }
WORK=${WORK:-$SRC/tools/hostages-work}

mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

pass=0
fail=0
unasked=0
FAILED=""
UNASKED=""

ok() { pass=$((pass + 1)); printf '  PASS  %s\n' "$1"; }
no() {
  fail=$((fail + 1))
  FAILED="$FAILED  $1"$'\n'
  printf '  FAIL  %s\n' "$1"
}
skip() {
  unasked=$((unasked + 1))
  UNASKED="$UNASKED  $1"$'\n'
  printf '  ----  %s\n' "$1"
}

case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN* | Windows_NT) PLATFORM=windows ;;
  Linux) PLATFORM=linux ;;
  *) PLATFORM=other ;;
esac
echo
echo "platform: $PLATFORM, binary: $BIN"

WINBIN=$(cygpath -w "$BIN" 2>/dev/null || echo "$BIN")
[ "$PLATFORM" = linux ] && export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}

# A Windows restriction can only be applied when a process is created, and
# `start` is the only thing that does it. A FILE AND NOT A COMMAND LINE: a
# Windows path carried through bash's quoting and then cmd's is where this kind
# of harness goes wrong without saying so. NOT under MSYS_NO_PATHCONV, which
# stops bash rewriting `//c` into the `/c` cmd needs and makes every control
# read empty - this gate reported the detector missing four limits in a row
# before that was found.
start_under() {
  local opts=$1
  shift
  printf '@echo off\r\nstart %s /b /wait "" "%s" %s\r\n' "$opts" "$WINBIN" "$*" \
    > "$WORK/run.cmd"
  cmd //c "$(cygpath -w "$WORK/run.cmd")" 2>/dev/null
}

# `--pipe` and not a bare `systemd-run`: without it the unit's stdout goes to
# the journal and this script reads nothing, which looked exactly like a
# detector that had not fired.
sd_under() {
  local prop=$1
  shift
  systemd-run --user -q --pipe --wait --collect -p "$prop" "$BIN" "$@" 2>/dev/null
}

# One restriction, applied the way this platform applies it, around one
# librarian invocation. Returns 3 where the platform has no such mechanism.
restricted() {                 # $1 = which limit, $2.. = librarian args
  local which=$1
  shift
  case "$PLATFORM:$which" in
    windows:affinity) start_under "/affinity 3" "$@" ;;
    windows:priority) start_under "/low" "$@" ;;
    windows:rate)     "$BIN" "$1" --control cpu-rate "${@:2}" 2>/dev/null ;;
    windows:memory)   "$BIN" "$1" --control memory "${@:2}" 2>/dev/null ;;
    windows:throttle) "$BIN" "$1" --control throttle "${@:2}" 2>/dev/null ;;
    linux:affinity)   taskset -c 0,1 "$BIN" "$@" 2>/dev/null ;;
    linux:priority)   nice -n 10 "$BIN" "$@" 2>/dev/null ;;
    linux:rate)       sd_under CPUQuota=20% "$@" ;;
    linux:memory)     sd_under MemoryMax=512M "$@" ;;
    linux:throttle)   return 3 ;;
    *) return 4 ;;
  esac
}

verdict() { awk -F'\t' -v r="$2" '$1 == r { print $3 }' <<< "$1"; }
value_of() { awk -F'\t' -v r="$2" '$1 == r { print $2 }' <<< "$1"; }

ROWS="access.cpu access.cpu_rate access.memory access.priority access.throttle"

# Every row but one, for the "nothing else moved" checks.
others_quiet() {               # $1 = the tsv, $2 = the row that may move
  local n=0 row
  for row in $ROWS; do
    [ "$row" = "$2" ] && continue
    [ "$(verdict "$1" "$row")" = unrestricted ] || n=$((n + 1))
  done
  echo "$n"
}

# ---------------------------------------------------------------------------
echo
echo "THE NEGATIVE CONTROL - nothing is restricted, so no row may cry wolf."
echo

plain=$("$BIN" access --tsv 2>/dev/null)
for row in $ROWS; do
  v=$(verdict "$plain" "$row")
  case "$v" in
    unrestricted) ok "$row reads unrestricted on an unrestricted process" ;;
    "") no "$row IS MISSING from the listing, so the question was never asked" ;;
    *) no "$row reads $v on an unrestricted process - the detector is crying wolf" ;;
  esac
done
TOTAL=$(value_of "$plain" access.cpu | awk '{ print $3 }')

# ---------------------------------------------------------------------------
echo
echo "THE POSITIVE CONTROLS - one limit really in force, each time."
echo

masked=$(restricted affinity access --tsv)
if [ "$(verdict "$masked" access.cpu)" = IMPOSED ]; then
  ok "access.cpu fires under a two-processor restriction"
else
  no "ACCESS.CPU READ '$(verdict "$masked" access.cpu)' WITH SIX OF $TOTAL PROCESSORS WITHHELD - the detector did not notice"
fi

# THE FRACTION AND NOT ONLY THE VERDICT. A row that fires with the wrong
# numbers is a row a scheduler cannot use, and the number a build divides work
# by is the whole purpose of this one.
val=$(value_of "$masked" access.cpu)
if [ "$val" = "2 of $TOTAL logical processors reachable" ]; then
  ok "access.cpu names the fraction: $val"
else
  no "access.cpu fired and reads '$val' where two of $TOTAL are reachable"
fi

n=$(others_quiet "$masked" access.cpu)
if [ "$n" -eq 0 ]; then
  ok "the restriction moved access.cpu and left the other four unrestricted"
else
  no "the restriction moved $n other row(s), so a reader cannot tell which limit is in force"
fi

low=$(restricted priority access --tsv)
if [ "$(verdict "$low" access.priority)" = IMPOSED ]; then
  ok "access.priority fires on a process put at the back of the queue ($(value_of "$low" access.priority))"
else
  no "ACCESS.PRIORITY READ '$(verdict "$low" access.priority)' ON A DELIBERATELY LOWERED PROCESS"
fi

rate=$(restricted rate access --tsv)
if [ "$(verdict "$rate" access.cpu_rate)" = IMPOSED ]; then
  ok "access.cpu_rate fires under a real rate cap ($(value_of "$rate" access.cpu_rate))"
else
  no "ACCESS.CPU_RATE READ '$(verdict "$rate" access.cpu_rate)' WITH A RATE CAP REALLY IN FORCE"
fi

mem=$(restricted memory access --tsv)
if [ "$(verdict "$mem" access.memory)" = IMPOSED ]; then
  ok "access.memory fires under a real memory cap ($(value_of "$mem" access.memory))"
else
  no "ACCESS.MEMORY READ '$(verdict "$mem" access.memory)' WITH A MEMORY CAP REALLY IN FORCE"
fi

# THE THROTTLE, WHICH IS THE ONE LIMIT ONE PLATFORM DOES NOT HAVE.
#
# Windows can mark a process for efficiency rather than speed. Linux has no
# per-process equivalent, and that is not a question this gate cannot ask - it
# is a different answer to the same question. The row must say so, in words,
# and must not quietly read `unrestricted` as though it had looked.
thr=$(restricted throttle access --tsv)
if [ $? -eq 3 ]; then
  v=$(verdict "$plain" access.throttle)
  val=$(value_of "$plain" access.throttle)
  if [ "$v" = unrestricted ] && [ "$val" = "no such mechanism here" ]; then
    ok "access.throttle says this platform has no such mechanism, rather than reading unrestricted as though it had looked"
  else
    no "access.throttle reads '$val' / '$v' on a platform with no such mechanism"
  fi
elif [ "$(verdict "$thr" access.throttle)" = IMPOSED ]; then
  ok "access.throttle fires when the platform is really throttling this process"
else
  no "ACCESS.THROTTLE READ '$(verdict "$thr" access.throttle)' WITH THE THROTTLE REALLY SET"
fi

n=$(others_quiet "$rate" access.cpu_rate)
if [ "$n" -eq 0 ]; then
  ok "a rate cap moved access.cpu_rate and left the other four unrestricted"
else
  no "a rate cap moved $n other row(s)"
fi

# ---------------------------------------------------------------------------
echo
echo "AND IT HAS TO BE WIRED INTO THE THING PEOPLE RUN."
echo
# A row nobody sees is not a finding. `librarian access` is cheap and exists
# for these controls; `librarian assess` is what a person runs, and the whole
# defect was that IT said nothing.
full=$(restricted affinity assess --path "$WORK")
missing=""
for row in $ROWS; do
  grep -q "^$row " <<< "$full" || missing="$missing $row"
done
if [ -z "$missing" ]; then
  ok "librarian assess carries all five access rows"
else
  no "librarian assess is missing:$missing"
fi

n=$(awk '$1 == "imposed" { print $2 }' <<< "$full")
if [ "$n" != "none" ] && [ -n "$n" ]; then
  ok "librarian assess counts the withheld processors as imposed ($n)"
else
  no "LIBRARIAN ASSESS REPORTS 'imposed none found' WHILE PROCESSORS ARE UNREACHABLE - the original defect, unfixed"
fi

echo
if [ -n "$UNASKED" ]; then
  echo "unasked - a question that could not be put is not a question answered:"
  printf '%s' "$UNASKED"
fi
if [ -n "$FAILED" ]; then
  echo "failed:"
  printf '%s' "$FAILED"
fi
printf '%d pass, %d fail, %d unasked\n' "$pass" "$fail" "$unasked"

printf 'tally %s asked=%d failed=%d\n' hostages "$((pass + fail))" "$fail"
[ "$fail" -eq 0 ] && [ "$unasked" -eq 0 ]
