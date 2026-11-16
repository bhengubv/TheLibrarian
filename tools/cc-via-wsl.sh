#!/usr/bin/env bash
# THE CONTROL COMPILER, ON A WINDOWS HOST.
#
# tools/compiler.sh attributes every refusal by putting the same file to a real
# compiler: what the control compiles and we do not is ours, and what it
# refuses as well belongs to the tree. On Windows there is no such compiler for
# a front end that emits System V - MSVC's own headers refuse on `__int64` in
# the first file they read - so the control is gcc inside WSL, reached through
# this shim.
#
#   CONTROL=tools/cc-via-wsl.sh bash tools/compiler.sh
#
# Guessing from the error text instead got two files of three wrong, so a shim
# that makes the attribution a measurement is worth its eight lines.
#
# Every path argument is rewritten for the other side of the mount: Windows
# sees C:\x, the distro sees /mnt/c/x, and a path left in the host's spelling
# arrives as a file that is not there.
set -u
DISTRO=${WSL_DISTRO:-Ubuntu-24.04}
CC_IN_WSL=${CC_IN_WSL:-cc}

args=()
for a in "$@"; do
  case "$a" in
    [A-Za-z]:[/\\]*) args+=("/mnt/$(printf '%s' "${a:0:1}" | tr 'A-Z' 'a-z')/$(printf '%s' "${a:3}" | tr '\\' '/')") ;;
    /[A-Za-z]/*)     args+=("/mnt$a") ;;
    *)               args+=("$a") ;;
  esac
done

MSYS_NO_PATHCONV=1 exec wsl.exe -d "$DISTRO" -e "$CC_IN_WSL" "${args[@]}" < /dev/null
