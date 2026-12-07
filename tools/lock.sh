#!/usr/bin/env bash
# THE RUN LOCK, AND WHY IT IS A FILE OF ITS OWN.
#
# WHAT WENT WRONG. `tools/all.sh` took its lock with one line - a process id
# written under `noclobber` - and removed it from an EXIT trap. A trap does
# not run when the shell is killed outright, and on 2026-11-26 one was: the
# lock stayed on disk holding the number 72. From that day until 2026-12-07
# EVERY `bash tools/all.sh` in the default work directory refused in one line
# and exited 1. Nothing was broken, nothing was red, and the runner this tree
# keeps in order to answer "are all the tests green" could not be run at all.
# Ten days. The measurement that found it only measured anything because
# it had been pointed at another work directory for an unrelated reason.
#
# SO THE DEFECT IS NOT THE LEFTOVER FILE. It is that a bare process id cannot
# be checked: there is no way to ask whether 72 is the shell that took the
# lock, a different shell that was given the number afterwards, or nothing at
# all. The fix is to write an OWNER rather than a number, and to clear the
# lock only where the owner can be SHOWN to be gone.
#
# AND IT IS CONSERVATIVE IN ONE DIRECTION ON PURPOSE. Refusing a run that
# could have gone ahead costs one line of output and a `WORK=<dir>`. Clearing
# a lock a live run is holding costs two runs writing over each other's work
# directory, which is the shape of a failure nobody would read as one. So
# every proof below has to be a proof, and where there is none the run
# refuses - but it now says who holds it, how old that is, and the one
# command that clears it, rather than the dead end it used to print.
#
# WHY IT IS NOT INSIDE tools/all.sh. `tools/lock-check.sh` is a gate in the
# register that asks whether each of these proofs holds, and a gate that
# tested a second copy of this reasoning would be testing the copy. One
# definition, sourced by both, for the reason tools/patterns.sh is one table.

# WHERE THIS SHELL IS, so that a lock taken somewhere else is not judged by a
# process id that means nothing here. On this host a run can be started by
# Git Bash on the Windows side or by bash in the distro, and those two number
# their processes separately - pid 72 over there may be a live shell over
# here. The node name is in it because two distros both say `Linux` and have
# a process table each; it is not a perfect identity and it does not need to
# be, because the only thing it decides is whether a process id is OURS TO
# ASK ABOUT, and the answer when it is not is to refuse.
lock_env() { printf '%s-%s' "$(uname -s 2>/dev/null || echo unknown)" "$(uname -n 2>/dev/null || echo unknown)"; }

# WHEN THIS MACHINE LAST BOOTED, epoch seconds, or nothing where there is no
# /proc to ask - which is the case in Git Bash, and is why the proof that
# uses it is one of three and not the only one.
lock_boot() { awk '/^btime /{print $2}' /proc/stat 2>/dev/null; }

# WHEN A PROCESS STARTED, in clock ticks since boot: field 22 of
# /proc/<pid>/stat. Field 2 is the executable's name IN PARENTHESES and may
# hold spaces and parentheses of its own, so the fields are counted from
# after the LAST `) ` rather than from the start of the line - a greedy match
# is doing real work there and a tidier-looking one would read the wrong
# field for a process called `sh (old)`.
lock_start() {
  [ -r "/proc/$1/stat" ] || return 1
  sed -e 's/^[0-9]* (.*) //' "/proc/$1/stat" 2>/dev/null | cut -d ' ' -f 20
}

# One field out of a lock file.
lock_field() { sed -n "s/^$2=\\(.*\\)\$/\\1/p" "$1" 2>/dev/null | head -1; }

# The process id in a lock, in either spelling. THE OLD SPELLING WAS A BARE
# NUMBER and files in that form are on disk, so it is read rather than
# treated as corrupt - a lock nobody can parse is a lock nobody can report.
lock_pid() {
  local p
  p=$(lock_field "$1" pid)
  [ -n "$p" ] || p=$(sed -n '1{/^[0-9][0-9]*$/p;}' "$1" 2>/dev/null)
  printf '%s' "$p"
}

# TAKE IT, OR FAIL. `noclobber` is what makes this atomic: the shell refuses
# to open an existing file for writing, so two runs cannot both believe they
# took it. $$ inside a subshell is the PARENT's process id in bash, which is
# the shell that will hold the lock and whose EXIT trap removes it - the
# subshell exists only to scope the option.
lock_take() {
  ( set -o noclobber
    printf 'pid=%s\nenv=%s\nboot=%s\nstart=%s\n' \
      "$$" "$(lock_env)" "$(lock_boot)" "$(lock_start $$)" > "$1"
  ) 2>/dev/null
}

# WHETHER THE OWNER IS PROVABLY GONE. Prints the proof and returns 0 only
# when one holds; prints nothing and returns 1 otherwise, including every
# case it cannot decide.
lock_dead_reason() {
  local lock=$1 pid env boot start now_boot mtime cur
  [ -r "$lock" ] || return 1
  pid=$(lock_pid "$lock")
  [ -n "$pid" ] || return 1
  env=$(lock_field "$lock" env)
  boot=$(lock_field "$lock" boot)
  start=$(lock_field "$lock" start)
  now_boot=$(lock_boot)
  mtime=$(stat -c %Y "$lock" 2>/dev/null)

  # THE ENVIRONMENT GATE COMES FIRST, AND IT GATES THE BOOT PROOF TOO, which
  # is the part that is easy to get backwards. A lock written before THIS
  # machine booted looks dead from here - but if it was written by a run on
  # the other side of the boundary, that run's machine did not reboot when
  # ours did, and the process can be alive and working. The distro restarts
  # when it goes idle and the Windows session does not, so this is the common
  # case rather than a corner. An unknown environment - every lock written
  # before 2026-12-07 - is judged the same way: not by us.
  if [ -z "$env" ] || [ "$env" != "$(lock_env)" ]; then
    return 1
  fi

  # PROOF ONE: this machine booted after the lock was written, so whatever
  # took it did not survive. This is the one that clears a lock left by a
  # shell that was killed outright, which is how the ten-day lock happened.
  if [ -n "$now_boot" ] && [ -n "$mtime" ] && [ "$mtime" -lt "$now_boot" ]; then
    printf 'it was written before this machine last booted'
    return 0
  fi

  # PROOF TWO: nothing has that process id.
  if ! kill -0 "$pid" 2>/dev/null; then
    printf 'no process has id %s' "$pid"
    return 0
  fi

  # PROOF THREE: something has it and it is NOT the one that took the lock.
  # Process ids come round again, and a live stranger holding the number is
  # exactly the case a bare pid cannot tell apart from a live owner - so this
  # is the proof the old lock could not have had at any price.
  if [ -n "$start" ]; then
    cur=$(lock_start "$pid" 2>/dev/null)
    if [ -n "$cur" ] && [ "$cur" != "$start" ]; then
      printf 'process %s is not the one that took the lock' "$pid"
      return 0
    fi
  fi
  if [ -n "$boot" ] && [ -n "$now_boot" ] && [ "$boot" != "$now_boot" ]; then
    printf 'it was taken before this boot'
    return 0
  fi
  return 1
}

# WHO HOLDS IT, for the line a refusal prints. A refusal that names nothing
# is what sent ten days of runs to a dead end.
lock_held_by() {
  local lock=$1 pid mtime env mins
  pid=$(lock_pid "$lock")
  env=$(lock_field "$lock" env)
  mtime=$(stat -c %Y "$lock" 2>/dev/null)
  printf 'pid %s' "${pid:-unknown}"
  [ -z "$env" ] || printf ' on %s' "$env"
  if [ -n "$mtime" ]; then
    mins=$(( ( $(date -u +%s) - mtime ) / 60 ))
    if [ "$mins" -ge 1440 ]; then
      printf ', taken %d day(s) ago' "$(( mins / 1440 ))"
    else
      printf ', taken %d minute(s) ago' "$mins"
    fi
  fi
  [ -n "$env" ] || printf ', in the old form that carries no owner'
}

# TAKE IT, CLEARING A PROVABLY DEAD OWNER ONCE. Prints what it cleared and
# why; returns non-zero when the lock is held and the holder cannot be shown
# to be gone.
lock_acquire() {
  local lock=$1 why
  lock_take "$lock" && return 0
  if why=$(lock_dead_reason "$lock") && [ -n "$why" ]; then
    printf 'note: clearing a dead run lock at %s - %s\n' "$lock" "$why"
    rm -f "$lock"
    # AND TAKEN AGAIN RATHER THAN ASSUMED. Two runs can reach this line
    # together and one of them has to lose: whichever loses the second
    # `noclobber` loses the whole thing.
    lock_take "$lock" && return 0
  fi
  return 1
}
