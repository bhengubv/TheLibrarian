#!/usr/bin/env bash
# DOES THE LIFT ACTUALLY FREE ANYTHING, DOES IT KNOW WHAT IS NOT ITS TO FREE,
# AND DOES IT REACH THE BUILD? ON BOTH PLATFORMS.
#
# Detecting a withheld capability is half a product. `librarian assess` says in
# its own help that it "measures and reports; never lifts anything", which is
# the right rule for a machine's thermals and the wrong one for a limit this
# process is wearing itself.
#
# Three things are asked, and the third is the one that matters.
#
#   it lifts what is ours          the row reads unrestricted afterwards
#   it refuses what is not        and names the owner instead of pretending
#   the lift reaches the build     a child inherits it
#
# THE MEASUREMENT IS NOT A FLOURISH. A lift that moves a row and not the
# machine's behaviour is not a lift, and BENCHMARKING.md's gate 3 is that every
# change is measured on both axes. The figure is throughput: as many threads as
# the MACHINE has processors - which is what a build scheduled against
# `cpu.logical` starts - doing dependent integer arithmetic, before and after.
#
# THE SAME TEN QUESTIONS ON WINDOWS AND ON LINUX, and two of them have
# different right answers:
#
#   the priority lift   Windows raises its own class back to normal. On Linux
#                       lowering a positive nice value is privileged -
#                       RLIMIT_NICE is 0 on an ordinary account - so the kernel
#                       REFUSES, and the right behaviour is to report the
#                       refusal with the owner named. Measured before it was
#                       written here, not assumed.
#   the throttle        Windows has a per-process execution-speed throttle to
#                       clear. Linux has no such mechanism, so it must never
#                       appear among the things withheld.
#
# Neither of those is a question this gate skips on a platform. They are
# different answers to the same question, and both are checked.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN"; exit 1; }
WORK=${WORK:-$SRC/tools/freed-work}

mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

# THE RATIO A LIFT HAS TO CLEAR, AND WHY IT IS NOT TIGHTER.
#
# Widening from two processors to eight measured 3.51x and 2.77x on Windows and
# 3.23x on Linux. The bar is far below all three on purpose: BENCHMARKING.md's
# own note is that a loaded machine cannot measure a ratio to ten per cent, and
# this runs inside a suite that has been working the machine for minutes. 1.3
# cannot be reached by noise and cannot be missed by a real fourfold widening,
# and the figure is printed either way so a reader sees the measurement rather
# than the verdict alone.
BAR=1.3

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

# As in tools/hostages.sh, and for the reasons given there: a batch file rather
# than a command line, and not under MSYS_NO_PATHCONV.
start_under() {
  local opts=$1
  shift
  printf '@echo off\r\nstart %s /b /wait "" "%s" %s\r\n' "$opts" "$WINBIN" "$*" \
    > "$WORK/run.cmd"
  cmd //c "$(cygpath -w "$WORK/run.cmd")" 2>/dev/null
}

sd_under() {
  local prop=$1
  shift
  systemd-run --user -q --pipe --wait --collect -p "$prop" "$BIN" "$@" 2>/dev/null
}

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

state_of() { awk -F'\t' -v r="$2" '$1 == r { print $2 }' <<< "$1"; }
note_of() { awk -F'\t' -v r="$2" '$1 == r { print $3 }' <<< "$1"; }

# ---------------------------------------------------------------------------
echo
echo "NOTHING WITHHELD - the lift must have nothing to say."
echo
out=$("$BIN" free --tsv 2>/dev/null)
if [ "$(state_of "$out" withheld)" = "0" ]; then
  ok "free reports nothing withheld on an unrestricted process"
else
  no "free claims something is withheld on an unrestricted process: $(printf '%s' "$out" | tr '\n' ';')"
fi

# ---------------------------------------------------------------------------
echo
echo "WHAT IS OURS - a two-processor restriction, lifted."
echo
named=$(restricted affinity free --tsv)
if [ "$(state_of "$named" access.cpu)" = ours ]; then
  ok "free names the withheld processors and marks them ours to lift"
else
  no "free did not mark access.cpu as ours under a restriction: $(printf '%s' "$named" | tr '\n' ';')"
fi

lifted=$(restricted affinity free --apply --tsv)
if [ "$(state_of "$lifted" access.cpu)" = lifted ]; then
  ok "free --apply reports access.cpu lifted"
else
  no "FREE --APPLY DID NOT LIFT ACCESS.CPU: $(printf '%s' "$lifted" | tr '\n' ';')"
fi

# `lifted` on its own is a claim; the two numbers are the evidence.
if grep -qE 'from 2 to [0-9]+ reachable processors' <<< "$lifted"; then
  ok "the outcome names the widening: $(note_of "$lifted" access.cpu | sed 's/, and every child.*//')"
else
  no "free --apply reported a lift without naming what moved"
fi

# BOTH AXES. The row moving is not the machine moving.
ratio=$(awk -F'\t' '$1 == "throughput" { print $4 }' <<< "$lifted")
before=$(awk -F'\t' '$1 == "throughput" { print $2 }' <<< "$lifted")
after=$(awk -F'\t' '$1 == "throughput" { print $3 }' <<< "$lifted")
if [ -z "$ratio" ]; then
  no "free --apply printed no throughput figures, so the lift is unmeasured"
elif awk -v r="$ratio" -v b="$BAR" 'BEGIN { exit !(r >= b) }'; then
  ok "the lift is worth ${ratio}x measured ($before before, $after after, bar ${BAR}x)"
else
  no "THE LIFT MEASURED ${ratio}x, UNDER THE ${BAR}x BAR ($before before, $after after) - the row moved and the machine did not"
fi

# AND IT REACHES THE BUILD, which is the only reason lifting is worth doing:
# the compiler that runs next gets the whole machine.
child=$(restricted affinity free --apply --tsv -- "$WINBIN" access --tsv)
if grep -qE '^access\.cpu	[0-9]+ of [0-9]+ logical processors reachable	unrestricted' <<< "$child"; then
  ok "a child started after the lift sees the whole machine"
else
  no "A CHILD STARTED AFTER THE LIFT STILL SEES A RESTRICTED MACHINE, so the lift does not reach the build: $(grep '^access.cpu' <<< "$child" | tr '\n' ';')"
fi

# ---------------------------------------------------------------------------
echo
echo "THE PRIORITY LIFT - which one platform allows and the other refuses."
echo
low=$(restricted priority free --apply --tsv)
case "$PLATFORM" in
  windows)
    if [ "$(state_of "$low" access.priority)" = lifted ]; then
      ok "free --apply raises a lowest-class process back to normal"
    else
      no "free --apply did not raise the priority class: $(printf '%s' "$low" | tr '\n' ';')"
    fi
    ;;
  linux)
    # RLIMIT_NICE is 0 on an ordinary account, so decreasing a nice value is
    # privileged. The right behaviour is to try, fail, and say whose it is.
    if [ "$(state_of "$low" access.priority)" = not-lifted ] \
      && grep -q 'CAP_SYS_NICE' <<< "$low"; then
      ok "free --apply reports the kernel's refusal and names CAP_SYS_NICE as the owner"
    else
      no "the priority lift neither succeeded nor reported a named refusal: $(printf '%s' "$low" | tr '\n' ';')"
    fi
    ;;
  *) skip "the priority lift on an unknown platform" ;;
esac

# ---------------------------------------------------------------------------
echo
echo "WHAT IS NOT OURS - and must be named rather than pretended at."
echo
# A job object's or a cgroup's caps cannot be relaxed from inside. A product
# that reported those as lifted would be lying about the machine it is on,
# which is worse than not lifting them.
for which in rate memory; do
  case $which in
    rate) row=access.cpu_rate ;;
    memory) row=access.memory ;;
  esac
  out=$(restricted "$which" free --tsv)
  if [ "$(state_of "$out" "$row")" = theirs ]; then
    ok "$row is reported as not ours to lift"
  else
    no "$row was not reported as theirs: $(printf '%s' "$out" | tr '\n' ';')"
  fi
done

out=$(restricted throttle free --apply --tsv)
if [ $? -eq 3 ]; then
  # No such mechanism here, so it must never appear among what is withheld -
  # not on an unrestricted process and not under some other restriction.
  if ! grep -q 'access.throttle' <<< "$named$lifted"; then
    ok "access.throttle is absent from what is withheld, because this platform has no such mechanism"
  else
    no "access.throttle appears among the withheld on a platform with no such mechanism"
  fi
elif [ "$(state_of "$out" access.throttle)" = lifted ]; then
  ok "free --apply clears the execution-speed throttle"
else
  no "free --apply did not clear the throttle: $(printf '%s' "$out" | tr '\n' ';')"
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

printf 'tally %s asked=%d failed=%d\n' freed "$((pass + fail))" "$fail"
[ "$fail" -eq 0 ] && [ "$unasked" -eq 0 ]
