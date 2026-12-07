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

# AND IT HAS TO BE NEWER THAN THE SOURCE IT WAS BUILT FROM.
#
# THIS IS A MEASUREMENT GATE AND IT IS HERE BECAUSE IT WAS MISSED. On
# 2026-12-06 the whole 61-row gap suite ran against a `librarian.exe` three
# hours old: `cargo build --release` inside the distro writes an ELF at
# `target/release/librarian` and leaves the `.exe` beside it untouched, so a
# regression script that rebuilt "the Windows binary" from in here rebuilt
# nothing of the kind. The suite then reported G-17 CLOSED and G-34 at 13,983
# lines - both true of the compiler that existed at midday and neither true
# of the tree. A stale measurement that looks like a result is worse than no
# measurement, because it is quoted.
#
# SO IT REFUSES RATHER THAN WARNS, and it names both times: a suite that
# printed a warning would still print a tally, and the tally is what gets
# read. Build it on the WINDOWS side - `cargo build --release` in PowerShell
# - or point WIN_BIN at one that is current.
# AND IT ASKS CARGO WHICH SOURCES THE BINARY IS MADE OF, rather than treating
# every `.rs` in the tree as one. NARROWED 2026-12-07, and it is a correctness
# fix rather than a relaxation:
#
# THE GATE HAD A STATE IT COULD NOT BE SATISFIED IN. `src/missing` is declared
# `#[cfg(test)] mod missing;`, so the binary does not read a byte of it -
# cargo's own dependency list names 95 `.rs` files and not one of them is in
# there. Editing a test under it made this gate refuse while
# `cargo build --release` correctly reported nothing to do, and deleting the
# binary did not help: cargo restored it from its cache with the same
# timestamp. The only way through was to touch the binary, which is the exact
# hole this gate exists to close. A safeguard whose only escape is forgery
# teaches people to forge.
#
# WHY NARROWING IT IS SOUND, and this is the whole argument. Rust has no
# implicit module discovery: a source file cannot become part of the binary
# without a `mod` line in a file that is ALREADY in the dependency list. So a
# brand-new file cargo has never seen - the one case the list cannot know
# about - can only reach the binary through an edit to a listed file, and that
# edit refuses on its own account. Nothing slips in behind the list.
#
# AND EVERY WAY OF NOT KNOWING FALLS BACK TO WHAT IT DID BEFORE. No dependency
# file, one that does not name this binary, or one holding a path with an
# escaped space in it, and this checks every `.rs` in the tree exactly as it
# used to. A suffix match that could mean two files counts as a dependency, so
# ambiguity refuses rather than passes.
#
# WHAT IT DOES NOT DO IS ANNOUNCE A SKIP, and that is a deliberate cost. This
# shim runs once per compiler invocation - hundreds of times in one suite -
# and `src/cc/check.sh` compares our STDERR with the control's, so a note on
# the success path would flood every log AND change what a refusal case reads.
# `WIN_BIN_EXPLAIN=1` prints it for a person who wants to see which files were
# set aside and why.
dep_list() {
  local d=${WIN_BIN%.*}.d line
  [ -r "$d" ] || return 1
  line=$(tr -d '\r' < "$d" | head -1)
  case $line in
    *".exe: "*) line=${line#*".exe: "} ;;
    *) return 1 ;;
  esac
  # A dependency path with an escaped space cannot be split on spaces, and a
  # half-parsed list is worse than none, so the whole file is refused instead.
  case $line in *'\ '*) return 1 ;; esac
  printf '%s\n' $line | tr '\\' '/'
}

DEPS=$(dep_list || true)
STALE=
SKIPPED=
while IFS= read -r cand; do
  [ -n "$cand" ] || continue
  rel=${cand#"$REPO"/}
  if [ -z "$DEPS" ] || printf '%s' "$DEPS" | grep -qF "/$rel"; then
    [ -n "$STALE" ] || STALE=$cand
  else
    SKIPPED="$SKIPPED $rel"
  fi
done <<EOF
$(find "$REPO/src" "$REPO/Cargo.toml" -newer "$WIN_BIN" \
       \( -name '*.rs' -o -name 'Cargo.toml' \) -print 2>/dev/null)
EOF

if [ -n "$STALE" ]; then
  {
    echo "$WIN_BIN is older than the source it is supposed to be built from."
    echo "  binary: $(date -r "$WIN_BIN" '+%Y-%m-%d %H:%M:%S')"
    echo "  source: $(date -r "$STALE" '+%Y-%m-%d %H:%M:%S')  $STALE"
    echo "Build it on the Windows side (cargo build --release in PowerShell),"
    echo "or set WIN_BIN to a binary that is current. Refusing rather than"
    echo "measuring a compiler that is not the one in the tree."
  } >&2
  exit 126
fi
if [ -n "$SKIPPED" ] && [ -n "${WIN_BIN_EXPLAIN:-}" ]; then
  {
    echo "note: newer than $WIN_BIN and NOT part of it, per ${WIN_BIN%.*}.d:"
    echo " $SKIPPED"
    echo "  a file the binary does not read cannot change what it does, and"
    echo "  nothing reaches the binary without a mod line in a file that IS in"
    echo "  that list - which would refuse on its own account."
  } >&2
fi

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

# TWO WAYS TO HAND A DISTRO PATH TO A WINDOWS PROGRAM, AND IT ONLY HAD ONE.
#
# A path this distro spells /mnt/c/x is C:/x to the binary: one file, two
# names. An absolute distro path is not on the Windows filesystem under any
# name, and the answer used to be the SYSROOT copy for anything under /usr and
# nothing for the rest. That was enough while every suite only compiled.
#
# It is not enough for a LINK. MEASURED: tools/layer.sh's five linking rows
# failed, the C row on `wsl-sysroot/usr/lib/gcc/x86_64-linux-gnu/13/
# crtbeginT.o: The system cannot find the file specified` - a file the sysroot
# deliberately does not carry, sitting in the distro all along. And three of
# those rows reach further out than /usr: rustc names rlibs under
# ~/.rustup, swiftc a static stdlib under ~/swift, and Go its packages under
# /usr/local/go.
#
# So the copy stays for what it is good at and the share takes the rest. WSL
# publishes this filesystem to Windows at \\wsl.localhost\<distro>, so every
# other absolute path is handed over where it lies. The copy is first because
# it is on a local disk and src/cc/check.sh opens thousands of headers through
# it; the share is slower and complete, which is the right way round.
winpath() {
  case "$1" in
    /mnt/[a-z]/*)
      printf '%s:%s' "$(printf '%s' "${1:5:1}" | tr 'a-z' 'A-Z')" "${1:6}"
      ;;
    /*)
      if [ -e "$SYSROOT$1" ]; then
        winpath "$SYSROOT$1"
      else
        printf '//wsl.localhost/%s%s' "$DISTRO" "$1"
      fi
      ;;
    *) printf '%s' "$1" ;;
  esac
}

# THE WRAPPERS, generated on first use. A .cmd because that is what
# CreateProcess will start for a Rust `Command`; it hands the arguments to a
# shell script in the distro, which turns the Windows paths back again.
#
# AND THERE WERE TWO OF THEM, WHICH LINKED C++ AGAINST NO C++ RUNTIME. `cc`
# and `c++` are different programs - the second puts libstdc++ in the link and
# the first does not - and this handed cc.cmd to both. crate::linker names
# three tools for exactly that reason, so this writes three.
mkdir -p "$SHIMS" || exit 1
# cxx.cmd is written LAST, which makes it the one to ask about: a work
# directory left over from a run before this file grew a third wrapper already
# has tool.sh, and asking about that one would have skipped the rest for good.
if [ ! -f "$SHIMS/cxx.cmd" ]; then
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
  printf '@wsl.exe -d %s -e bash %s c++ %%*\r\n' "$DISTRO" "$SHIMS/tool.sh" > "$SHIMS/cxx.cmd"
fi

# THE TOOLS ARE AMBIENT RATHER THAN ARGUMENTS TO TWO SUBCOMMANDS.
#
# This used to append `--assembler` and `--linker` when the first argument was
# `cc` or `cxx`, on the stated grounds that only the compiler driver spawns an
# assembler. `emit` spawns one too: with the layer and emitter suites routed
# through here, five of emitter's ten rows failed `could not run `as`: program
# not found` - c, c++, rust, swift and go - while the five that end in a
# container passed against their real runtimes.
#
# A list of subcommands cannot know about the next subcommand. crate::linker
# reads all three tool names out of the environment, for every subcommand
# there is, which is why these are exports and not flags.
export LIBRARIAN_AS=$(winpath "$SHIMS/as.cmd")
export LIBRARIAN_CC=$(winpath "$SHIMS/cc.cmd")
export LIBRARIAN_CXX=$(winpath "$SHIMS/cxx.cmd")
# AND AN EXPORT ALONE DOES NOT CROSS THE BOUNDARY. MEASURED here, in the
# distro: `export PROBE=reached; cmd.exe /c "echo %PROBE%"` prints `%PROBE%`.
# WSL hands a variable to a Windows process only when WSLENV names it, so the
# three names go there as well - and the first version of this exported them
# and stopped, which left the five machine-code rows failing exactly as they
# had before the export existed. No flag after a name: these values are
# already Windows paths and have to arrive unchanged.
# AND THE ROOT FOR PATHS THIS SCRIPT CANNOT SEE. Every absolute path on the
# command line is rewritten below, and the ones that stopped the last five
# linking rows were not on the command line: Ubuntu's libm.a is a linker
# script naming /usr/lib/x86_64-linux-gnu/libm-2.39.a, and nothing knows that
# name until crate::elf reads the script. So our linker resolves an input it
# cannot open against a declared root, and the root is this same share.
export LIBRARIAN_ROOT=//wsl.localhost/$DISTRO
export WSLENV=LIBRARIAN_AS:LIBRARIAN_CC:LIBRARIAN_CXX:LIBRARIAN_ROOT${WSLENV:+:$WSLENV}

args=()
for a in "$@"; do
  case "$a" in
    /*) args+=("$(winpath "$a")") ;;
    *)  args+=("$a") ;;
  esac
done

exec "$WIN_BIN" "${args[@]}"
