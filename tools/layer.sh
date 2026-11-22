#!/usr/bin/env bash
#
# The bottom layer, as one gate: for each of the ten languages, does OUR
# final step produce something the real runtime accepts?
#
# ONE GATE PER PRODUCT CLAIM. A suite total over the parts can be green while
# the subject of the claim is broken, so this asks the layer's own question
# ten times and tallies only that. Each row is PASS or FAIL and nothing else:
# a runtime that is not installed is a FAIL for this machine, not a third
# colour, because the row's claim is "our output runs here".
#
# Every row runs the real thing. Nothing here inspects our own bytes.
set -u

L=${L:-$HOME/librarian-target/release/librarian}
W=${W:-$HOME/layer-gate}
PASSED=0
FAILED=0

say() { printf '  %-8s %-6s %s\n' "$1" "$2" "$3"; }

pass() { PASSED=$((PASSED + 1)); say "$1" PASS "$2"; }
fail() { FAILED=$((FAILED + 1)); say "$1" FAIL "$2"; }

rm -rf "$W" && mkdir -p "$W" && cd "$W" || exit 1

echo "######## the bottom layer: our last step, ten languages ########"
echo

# ---------------------------------------------------------------- the linker
CRT="$(gcc -print-file-name=crt1.o) $(gcc -print-file-name=crti.o) $(gcc -print-file-name=crtbeginT.o)"
END="$(gcc -print-file-name=crtend.o) $(gcc -print-file-name=crtn.o)"
GLIBC="$(gcc -print-file-name=libc.a) $(gcc -print-file-name=libm.a) $(gcc -print-file-name=libgcc.a) $(gcc -print-file-name=libgcc_eh.a)"

# --- c: our compiler and our linker, end to end
printf 'int main(void){return 7;}\n' > c.c
if "$L" cc -c c.c -o c.o >/dev/null 2>&1 &&
   "$L" link $CRT c.o $GLIBC $END -o c.out >/dev/null 2>&1 &&
   ./c.out; [ $? -eq 7 ]; then
  pass c "our compiler and linker, exits 7"
else
  fail c "did not compile, link and exit 7"
fi

# --- c++: the same linker, a C++ object
printf 'struct T{int v;T():v(7){}};int main(){T t;return t.v;}\n' > x.cpp
if g++ -c -O2 x.cpp -o x.o >/dev/null 2>&1 &&
   "$L" link $CRT x.o $(gcc -print-file-name=libstdc++.a) $GLIBC $END -o x.out >/dev/null 2>&1 &&
   ./x.out; [ $? -eq 7 ]; then
  pass c++ "our linker, exits 7"
else
  fail c++ "did not link and exit 7"
fi

# --- rust: rustc hands our linker its own link line, with the standard library
printf 'fn main(){println!("librarian {}", 3+4);}\n' > r.rs
cat > shim.sh <<'SHIM'
#!/usr/bin/env bash
OUT=a.out; INPUTS=()
while [ $# -gt 0 ]; do
  case "$1" in
    -o) OUT="$2"; shift 2;;
    *.o|*.rlib|*.a) INPUTS+=("$1"); shift;;
    *) shift;;
  esac
done
C="$(gcc -print-file-name=crt1.o) $(gcc -print-file-name=crti.o) $(gcc -print-file-name=crtbeginT.o)"
E="$(gcc -print-file-name=crtend.o) $(gcc -print-file-name=crtn.o)"
G="$(gcc -print-file-name=libc.a) $(gcc -print-file-name=libgcc.a) $(gcc -print-file-name=libgcc_eh.a)"
exec "${LIBRARIAN:-librarian}" link $C "${INPUTS[@]}" $G $E -o "$OUT"
SHIM
chmod +x shim.sh
if LIBRARIAN="$L" rustc -O -C target-feature=+crt-static -C linker=./shim.sh -o r.out r.rs >/dev/null 2>&1 &&
   [ "$(./r.out 2>/dev/null)" = "librarian 7" ]; then
  pass rust "our linker, standard library, prints"
else
  fail rust "did not link with std and print"
fi

# --- swift: our linker, the static standard library
SD=$HOME/swift/usr/lib/swift_static/linux
printf 'print("librarian \\(3 + 4)")\n' > s.swift
if [ -x "$HOME/swift/usr/bin/swiftc" ]; then
  LIBS=""
  for n in libswiftCore.a libswiftSwiftOnoneSupport.a; do
    [ -f "$SD/$n" ] && LIBS="$LIBS $SD/$n"
  done
  for f in "$SD"/*.a; do case " $LIBS " in *" $f "*) ;; *) LIBS="$LIBS $f";; esac; done
  if "$HOME/swift/usr/bin/swiftc" -O -static-stdlib -c -o s.o s.swift >/dev/null 2>&1 &&
     "$L" link $CRT "$SD/x86_64/swiftrt.o" s.o $LIBS $(gcc -print-file-name=libstdc++.a) $GLIBC $END -o s.out >/dev/null 2>&1 &&
     [ "$(./s.out 2>/dev/null)" = "librarian 7" ]; then
    pass swift "our linker, static stdlib, prints"
  else
    fail swift "did not link with the stdlib and print"
  fi
else
  fail swift "no swiftc on this machine"
fi

# --- go: our linker, the whole runtime
printf 'package main\nfunc main(){println(7)}\n' > hello.go
if command -v go >/dev/null 2>&1; then
  go mod init gate >/dev/null 2>&1
  WORK=$(go build -work -o /dev/null hello.go 2>&1 | sed -n 's/^WORK=//p')
  CFG=$(find "$WORK" -name importcfg.link 2>/dev/null | head -1)
  if [ -n "$CFG" ] && go tool compile -o hello.o hello.go >/dev/null 2>&1; then
    cp "$CFG" icfg.link
    # RELATIVE, BECAUSE THIS FILE CAN CROSS A HOST BOUNDARY. Every other path
    # in an importcfg is go's own, absolute, into its build cache - the linker
    # resolves those. This line is OUR object, and it sits in the directory
    # the linker is run from. Spelled absolutely it read `/mnt/c/...`, which
    # is this machine's name for a file on the Windows side: a name the binary
    # doing the link cannot open and no root can supply, because the file is
    # not on the machine the root describes. Relative is true on either host.
    echo "packagefile main=hello.o" >> icfg.link
    # GO'S BUILTIN `println` WRITES TO STANDARD ERROR, not standard output.
    # It is the only way to print without importing anything, which is why
    # this program uses it - and the first version of this row threw stderr
    # away and reported a linked, working program as a failure for two days.
    if LIBRARIAN_GO_OUT=$W/go.out "$L" golink ./icfg.link >/dev/null 2>&1 &&
       [ "$(./go.out 2>&1)" = "7" ]; then
      pass go "our linker, the runtime, prints"
    else
      fail go "did not link the runtime and print"
    fi
  else
    fail go "could not produce the inputs"
  fi
else
  fail go "no go on this machine"
fi

# -------------------------------------------------------------- the packager
# --- c#: our own container and our own emitter
#
# AN ASSEMBLY NEEDS A runtimeconfig.json BESIDE IT. Without one `dotnet`
# decides the program is self-contained, looks for `libhostpolicy.so` next to
# it and fails - which is what the first version of this row reported as the
# assembly not exiting 7. The file is the host's, not the assembly's: it says
# which framework to load, and the compiler that writes the assembly does not
# write it.
printf 'class P{static int Main(){return 7;}}\n' > p.cs
if ! command -v dotnet >/dev/null 2>&1; then
  fail c# "no dotnet on this machine"
elif ! "$L" cs p.cs -o p.exe >/dev/null 2>&1; then
  fail c# "did not build an assembly"
else
  V=$(dotnet --list-runtimes 2>/dev/null | awk '/Microsoft.NETCore.App/{print $2}' | tail -1)
  cat > p.runtimeconfig.json <<JSON
{
  "runtimeOptions": {
    "framework": { "name": "Microsoft.NETCore.App", "version": "${V:-10.0.0}" },
    "rollForward": "latestMinor"
  }
}
JSON
  dotnet p.exe >/dev/null 2>&1
  if [ $? -eq 7 ]; then
    pass c# "our assembly runs on .NET ${V:-?}, exits 7"
  else
    fail c# "the assembly did not exit 7"
  fi
fi

# --- java: the JVM executes a class we wrote
if "$L" class Demo "librarian 7" >/dev/null 2>&1 &&
   [ "$(java -cp . Demo 2>/dev/null)" = "librarian 7" ]; then
  pass java "the JVM runs our class"
else
  fail java "the JVM did not run our class"
fi

# --- kotlin: the same container, so the same question answered again
if [ "$(java -cp . Demo 2>/dev/null)" = "librarian 7" ]; then
  pass kotlin "the same .class container the JVM just ran"
else
  fail kotlin "the container did not run"
fi

# --- python: CPython imports a sourceless module we wrote and runs it
if "$L" pyc m.pyc >/dev/null 2>&1 &&
   [ "$(python3 -c 'import m' 2>/dev/null)" = "librarian 7" ]; then
  pass python "CPython runs our .pyc"
else
  fail python "CPython did not run our .pyc"
fi

# --- arkts: the Ark runtime executes our container
#
# THE SDK SHIPS NO PROGRAM THAT RUNS AN .abc. `ark_disasm` reads one back,
# `es2abc` writes one, the Previewer is a windowed application - and the first
# version of this row looked for `ark_js_vm`, which exists in the runtime's
# source repository and in no released package. The runtime itself IS here,
# as libark_jsruntime.so inside the previewer package, with its entry points
# exported; tools/arkhost.sh builds the twenty-line host that drives it. That
# host is somebody else's runtime being asked about our output, the same as
# `java` or `dotnet` on the rows above.
ARK_BIN=${ARK_BIN:-/opt/ohos-sdk/unpacked/previewer/common/bin}
ARK_DEP=${ARK_DEP:-$HOME/arkdeps}
ARK_HOST=${ARK_HOST:-$HOME/arkhost/arkhost}
if [ ! -x "$ARK_HOST" ]; then
  fail arkts "no Ark host on this machine - build it with tools/arkhost.sh"
elif ! "$L" abc a.abc >/dev/null 2>&1; then
  fail arkts "did not write an .abc"
elif [ "$(LD_LIBRARY_PATH="$ARK_BIN:$ARK_DEP" "$ARK_HOST" a.abc 2>/dev/null)" = "librarian 7" ]; then
  pass arkts "the Ark runtime runs our .abc"
else
  fail arkts "the Ark runtime did not run our .abc"
fi

echo
echo "######## $PASSED passed, $FAILED failed ########"
printf 'tally %s asked=%d failed=%d
' layer "$((PASSED + FAILED))" "$FAILED"
[ "$FAILED" -eq 0 ]
