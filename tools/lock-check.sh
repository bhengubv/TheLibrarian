#!/usr/bin/env bash
# THE RUN LOCK, ASKED RATHER THAN ASSERTED - the gate for tools/lock.sh.
#
# WHY THIS ROW EXISTS. The lock in tools/all.sh was one line for as long as
# the runner has existed, and on 2026-11-26 a killed run left it held. Every
# run in the default work directory refused for the next ten days, and
# nothing anywhere asked whether the runner could start. A fix with no gate
# is the same defect waiting: the three proofs in tools/lock.sh are each a
# claim about /proc and about process identity, and a claim nobody runs is a
# claim nobody can trust.
#
# IT ASKS BOTH DIRECTIONS, which is the point. Four cases are about clearing
# a lock whose owner is gone; four are about REFUSING to clear one that might
# not be - including the case that matters most on this host, a lock written
# on the other side of the WSL boundary where our process ids mean nothing.
# A gate that only asked whether dead locks clear would pass a version that
# cleared every lock it ever saw.
#
# IT RUNS NOTHING AND BUILDS NOTHING. No compiler, no assembler, no corpus:
# it sources tools/lock.sh and asks it questions, in a work directory of its
# own, in under a second.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/.." && pwd)

# BOTH WITH A DEFAULT, in the spelling the posix-toolchain branch of the
# runner hands a suite that runs in the distro. `L` is read because the
# runner hands it and a name a suite does not read is how a suite ends up
# testing its own default - check-aarch64 was declared the lighter
# requirement once and would have run with no binary at all. This gate asks
# about the runner's lock rather than about the compiler, so the one thing it
# does with `L` is the first case below: refuse the row when the runner did
# not hand it one, because a convention that holds by luck is not one.
L=${L:-$ROOT/target/release/librarian}
W=${W:-$ROOT/target/lock-check}
rm -rf "$W"; mkdir -p "$W" || exit 1

. "$HERE/lock.sh"

asked=0
failed=0
# ONE NAME PER CASE, and the name IS the question - the function's own name
# is what gets printed, so a case cannot be reported as something other than
# what it ran.
ask() {
  local name=$1
  asked=$((asked + 1))
  if "$name"; then
    printf '  ok   %s\n' "$name"
  else
    printf '  FAIL %s\n' "$name"
    failed=$((failed + 1))
  fi
}

# A process id that is certainly not in use: a child started, reaped, and its
# number read back. If the number is handed out again inside the next
# millisecond the case below FAILS rather than passing by luck, which is the
# right way round.
dead_pid() { ( exit 0 ) & local p=$!; wait "$p" 2>/dev/null; printf '%s' "$p"; }

# A lock file written by hand, field by field, so that a case can state the
# one thing it is about.
write_lock() { # $1 path, $2 pid, $3 env, $4 boot, $5 start
  printf 'pid=%s\nenv=%s\nboot=%s\nstart=%s\n' "$2" "$3" "$4" "$5" > "$1"
}

MYENV=$(lock_env)
MYBOOT=$(lock_boot)
MYSTART=$(lock_start $$)

# ---------------------------------------------- what the runner handed us
the_runner_handed_us_a_binary_and_a_work_directory() {
  [ -n "$L" ] && [ -n "$W" ] && [ -d "$W" ]
}

# ---------------------------------------------- taking it
a_free_lock_is_taken() {
  local f=$W/free.lock
  rm -f "$f"
  lock_take "$f" && [ -f "$f" ]
}

the_lock_names_an_owner_and_not_just_a_number() {
  local f=$W/owner.lock
  rm -f "$f"
  lock_take "$f" || return 1
  [ "$(lock_field "$f" pid)" = "$$" ] || return 1
  [ "$(lock_field "$f" env)" = "$MYENV" ] || return 1
  # Both of these come from /proc and this gate runs where /proc is, so empty
  # is a failure here rather than a platform difference.
  [ -n "$(lock_field "$f" boot)" ] && [ -n "$(lock_field "$f" start)" ]
}

a_held_lock_is_not_taken_twice() {
  local f=$W/twice.lock
  rm -f "$f"
  lock_take "$f" || return 1
  ! lock_take "$f"
}

# ---------------------------------------------- the three proofs
a_lock_whose_process_is_gone_is_proven_dead() {
  local f=$W/gone.lock p
  p=$(dead_pid)
  write_lock "$f" "$p" "$MYENV" "$MYBOOT" 1234
  lock_dead_reason "$f" | grep -q "no process has id $p"
}

a_lock_whose_process_id_came_round_again_is_proven_dead() {
  # Alive, in this environment, and started at a time that is not the one
  # recorded - the case a bare process id cannot tell from a live owner.
  local f=$W/reused.lock
  write_lock "$f" "$$" "$MYENV" "$MYBOOT" 1
  lock_dead_reason "$f" | grep -q "not the one that took the lock"
}

a_lock_written_before_this_boot_is_proven_dead() {
  # Alive process, matching start time, and a file older than the boot: the
  # shape the ten-day lock had, and the proof that clears it.
  local f=$W/old.lock
  write_lock "$f" "$$" "$MYENV" "$MYBOOT" "$MYSTART"
  touch -d "@$((MYBOOT - 60))" "$f" || return 1
  lock_dead_reason "$f" | grep -q 'before this machine last booted'
}

a_lock_taken_before_this_boot_is_proven_dead() {
  local f=$W/boot.lock
  write_lock "$f" "$$" "$MYENV" "$((MYBOOT - 999))" "$MYSTART"
  lock_dead_reason "$f" | grep -q 'before this boot'
}

# ---------------------------------------------- and what is NOT proven
a_live_owner_is_not_proven_dead() {
  local f=$W/live.lock
  rm -f "$f"
  lock_take "$f" || return 1
  ! lock_dead_reason "$f" > /dev/null
}

a_lock_from_another_environment_is_never_judged_here() {
  # Its process id is absent HERE, which is exactly the trap: on this host a
  # run can be started on either side of the WSL boundary, the two number
  # their processes separately, and the distro reboots when it goes idle
  # while the Windows session does not. So neither the process id nor the
  # boot time is ours to reason about, and the answer is to refuse.
  local f=$W/foreign.lock p
  p=$(dead_pid)
  write_lock "$f" "$p" "Elsewhere-somewhere" "$MYBOOT" 1234
  ! lock_dead_reason "$f" > /dev/null
}

a_lock_in_the_old_bare_number_form_is_never_judged_here() {
  # It carries no environment, so it could have been written anywhere, and
  # every lock on disk before 2026-12-07 is one of these. It is REPORTED -
  # the number is read back below - and it is not cleared.
  local f=$W/legacy.lock p
  p=$(dead_pid)
  printf '%s\n' "$p" > "$f"
  [ "$(lock_pid "$f")" = "$p" ] || return 1
  ! lock_dead_reason "$f" > /dev/null
}

# ---------------------------------------------- what the runner does with it
acquire_clears_a_dead_lock_and_takes_it() {
  local f=$W/acq.lock p
  p=$(dead_pid)
  write_lock "$f" "$p" "$MYENV" "$MYBOOT" 1234
  lock_acquire "$f" | grep -q 'clearing a dead run lock' || return 1
  [ "$(lock_field "$f" pid)" = "$$" ]
}

acquire_refuses_a_live_lock_and_leaves_it_alone() {
  local f=$W/acq2.lock before
  rm -f "$f"
  lock_take "$f" || return 1
  before=$(cat "$f")
  ! lock_acquire "$f" > /dev/null || return 1
  [ "$(cat "$f")" = "$before" ]
}

a_refusal_names_the_holder_and_how_old_it_is() {
  # The line the runner prints. The old one named nothing, which is why
  # ten days of refusals told nobody anything.
  local f=$W/report.lock out
  rm -f "$f"
  lock_take "$f" || return 1
  out=$(lock_held_by "$f")
  printf '%s' "$out" | grep -q "pid $$" || return 1
  printf '%s' "$out" | grep -q 'ago'
}

ask the_runner_handed_us_a_binary_and_a_work_directory
ask a_free_lock_is_taken
ask the_lock_names_an_owner_and_not_just_a_number
ask a_held_lock_is_not_taken_twice
ask a_lock_whose_process_is_gone_is_proven_dead
ask a_lock_whose_process_id_came_round_again_is_proven_dead
ask a_lock_written_before_this_boot_is_proven_dead
ask a_lock_taken_before_this_boot_is_proven_dead
ask a_live_owner_is_not_proven_dead
ask a_lock_from_another_environment_is_never_judged_here
ask a_lock_in_the_old_bare_number_form_is_never_judged_here
ask acquire_clears_a_dead_lock_and_takes_it
ask acquire_refuses_a_live_lock_and_leaves_it_alone
ask a_refusal_names_the_holder_and_how_old_it_is

printf '######## %d passed, %d failed ########\n' "$((asked - failed))" "$failed"
# THE NAME IS AN ARGUMENT AND NOT PART OF THE FORMAT, which is the register's
# convention and not a style: `every_gate_prints_the_one_line_the_runner_reads`
# looks for this exact format string in every gate, so a gate that folds its
# own name into it is a gate the runner cannot be shown to be able to read.
printf 'tally %s asked=%d failed=%d\n' lock-check "$asked" "$failed"
[ "$failed" -eq 0 ]
