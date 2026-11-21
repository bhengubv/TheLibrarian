#!/usr/bin/env bash
# OUR COMPILER, FROM INSIDE WSL, WHEN THE BUILD OF IT IS ON THE WINDOWS SIDE.
#
# src/cc/check.sh compiles and RUNS every case against `cc`, so it needs an
# assembler, a linker and a real compiler as the control - all three in the
# distro, none of them on the Windows host. It also needs `$L`, a librarian
# binary, and there is no cargo in the distro to build one. So `$L` becomes
# this: check.sh runs natively in WSL and our compiler runs on Windows.
#
#   L=tools/librarian-via-windows.sh W=/mnt/c/<somewhere shared> \
#     bash src/cc/check.sh
#
# The work directory has to be on the Windows side, because /tmp inside the
# distro is not a path the Windows binary can open.
#
# THREE TRANSLATIONS, AND EACH ONE IS A RUN THAT FAILED WITHOUT IT.
#
# A path the distro spells /mnt/c/x is C:/x to the binary.
#
# A system header the distro spells /usr/include is not on the Windows
# filesystem at all, so an absolute /usr path is redirected into a copy of that
# include tree under SYSROOT. check.sh hands our compiler the real `cc`'s own
# search path - that is `sysinclude.sh`, and the point of it is that both
# compilers are given the same problem - so without this redirect every case
# with a header fails as "no such file".
#
# And the assembler and the linker are PROGRAMS OUR COMPILER SPAWNS, not
# arguments it passes on. On Windows there is no `as`, so the first run of the
# whole suite failed 365 cases with "could not run `as`: program not found" -
# the compiler worked and had nowhere to send its assembly. The driver takes
# `--assembler` and `--linker`, so this generates two batch wrappers that hand
# the work back to the distro, and injects them. They are written into the work
# directory rather than committed, because they carry absolute paths that are
# only true on the machine that generated them.
set -u

# Every path below is derived from where this script sits, so nothing here is
# true only on the machine that wrote it - and no committed file carries
# somebody's home directory.
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$HERE/.." && pwd)

WIN_BIN=${WIN_BIN:-$REPO/target/release/librarian.exe}
[ -x "$WIN_BIN" ] || { echo "no librarian.exe at $WIN_BIN" >&2; exit 127; }

# A copy of the distro's include trees, and of the objects and libraries a
# link opens, on a filesystem the Windows binary can read. `make_sysroot` in
# tools/all.sh is the one place that makes it and the one place that says what
# is in it. THE COMMAND USED TO BE REPEATED HERE, and it would have gone
# stale the day that copy grew the libraries: a reader following this comment
# would have built the include-only half and found the linker still short of
# Scrt1.o, with two files disagreeing about what a sysroot is.
SYSROOT=${SYSROOT:-$REPO/target/wsl-sysroot}
DISTRO=${WSL_DISTRO_NAME:-Ubuntu-24.04}
SHIMS=${SHIMS:-${W:-$REPO/target/wsl-check}/shims}

winpath() {
  case "$1" in
    /mnt/[a-z]/*)
      printf '%s:%s' "$(printf '%s' "${1:5:1}" | tr 'a-z' 'A-Z')" "${1:6}"
      ;;
    /usr/*) winpath "$SYSROOT$1" ;;
    *) printf '%s' "$1" ;;
  esac
}

# The two wrappers, generated on first use. A .cmd because that is what
# CreateProcess will start for a Rust `Command`; it hands the arguments to a
# shell script in the distro, which turns the Windows paths back again.
mkdir -p "$SHIMS" || exit 1
if [ ! -f "$SHIMS/tool.sh" ]; then
  cat > "$SHIMS/tool.sh" <<'TOOL'
#!/usr/bin/env bash
# Run a tool in the distro for a caller on the Windows side, rewriting every
# argument that is a Windows path.
set -u
tool=$1; shift
args=()
for a in "$@"; do
  a=${a//\\//}
  case "$a" in
    [A-Za-z]:/*)
      d=$(printf '%s' "${a:0:1}" | tr 'A-Z' 'a-z')
      args+=("/mnt/$d/${a:3}")
      ;;
    *) args+=("$a") ;;
  esac
done
exec "$tool" "${args[@]}"
TOOL
  chmod +x "$SHIMS/tool.sh"
  # The .cmd is started by Windows and the path inside it is read by the
  # distro, so that one stays a Linux path while the .cmd itself is named to
  # our compiler as a Windows one.
  printf '@wsl.exe -d %s -e bash %s as %%*\r\n' "$DISTRO" "$SHIMS/tool.sh" > "$SHIMS/as.cmd"
  printf '@wsl.exe -d %s -e bash %s cc %%*\r\n' "$DISTRO" "$SHIMS/tool.sh" > "$SHIMS/cc.cmd"
fi

args=()
for a in "$@"; do
  case "$a" in
    /*) args+=("$(winpath "$a")") ;;
    *)  args+=("$a") ;;
  esac
done

# Only the compiler driver spawns an assembler; `assess`, `scan` and the rest
# would reject the flags.
if [ "${1:-}" = "cc" ] || [ "${1:-}" = "cxx" ]; then
  args+=("--assembler" "$(winpath "$SHIMS/as.cmd")"
         "--linker" "$(winpath "$SHIMS/cc.cmd")")
fi

exec "$WIN_BIN" "${args[@]}"
