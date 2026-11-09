#!/usr/bin/env bash
# Experiment 051, part A — does the toolchain fold the provider into the
# dependent?
#
# This is the half that decides soundness, and it cannot be answered by looking
# at a surface. The question is about the DEPENDENT: if a provider's edit
# changes what its dependent compiles to, then a scheme that leaves the
# dependent alone has produced a stale artifact, however reasonable the
# surface looked.
#
# 041's lesson is why this exists at all: enumerate the class of defect before
# re-running the measurement. The class is "a fact the compiler copies ACROSS
# the unit boundary" - an inlined body, a folded constant - and the project had
# already met it once, in Kotlin, where `javap -public` was rejected because an
# `inline` function's body is part of its contract. It was met again twice
# today, by accident, in Go and in Java.
#
# Each probe builds a provider and a dependent, changes ONLY the provider, and
# then asks what happened to the dependent WITHOUT recompiling it.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
# Overridable: a replay holds the binary open for hours, and a second arm
# cannot be built over it. `cargo build --target-dir <elsewhere>` and point
# BIN there.
BIN=${BIN:-"$ROOT/target/debug/librarian.exe"}
JBR=${JBR:-"/c/Program Files/Android/Android Studio/jbr/bin"}
GO=${GO:-go}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-051-folding"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
rm -rf "$WORK"; mkdir -p "$WORK"

echo
echo "Experiment 051A — what the compiler copies across the unit boundary"
echo

# ------------------------------------------------------------------- Go ----
# Go's export data carries the bodies of inlinable functions, which is how
# cross-package inlining works at all. `go doc` is documentation: it has never
# printed a body and was never meant to.
go_probe() {
  command -v "$GO" >/dev/null || { echo "  go is not on PATH - SKIPPED"; return; }
  local d="$WORK/go"; mkdir -p "$d/a"
  printf 'module probe\n\ngo 1.21\n' > "$d/go.mod"
  printf 'package main\n\nimport "probe/a"\n\nfunc main() {\n\tprintln(a.Add(3, 4))\n}\n' > "$d/main.go"

  local body surface_1 surface_2 out_1 out_2 hash_1 hash_2 inlined
  for body in 'x + y' 'x - y'; do
    # The doc comment and the signature are IDENTICAL in both. Only the body
    # moves, and it stays small enough for the inliner's budget.
    printf 'package a\n\n// Add returns the sum of x and y.\nfunc Add(x, y int) int {\n\treturn %s\n}\n' \
      "$body" > "$d/a/a.go"
    ( cd "$d" && "$GO" build -gcflags=-m -o prog.exe . ) 2>"$d/inline.log"
    if [ "$body" = 'x + y' ]; then
      inlined=$(grep -c 'inlining call to a.Add' "$d/inline.log")
      # 2>&1 because Go's `println` writes to STDERR. Without it the
      # program's own answer lands on the terminal instead of in the
      # comparison, and the verdict reads "inconclusive" while the proof
      # scrolls past.
      out_1=$( cd "$d" && ./prog.exe 2>&1 )
      hash_1=$(sha256sum "$d/prog.exe" | cut -c1-12)
      surface_1=$( cd "$d" && "$BIN" interface "$(cygpath -w "$d/a")" --language go \
          --module-name a --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d")" \
          --fresh -- "$GO" 2>/dev/null | grep -m1 '^surface' | awk '{print $2}' )
    else
      out_2=$( cd "$d" && ./prog.exe 2>&1 )
      hash_2=$(sha256sum "$d/prog.exe" | cut -c1-12)
      surface_2=$( cd "$d" && "$BIN" interface "$(cygpath -w "$d/a")" --language go \
          --module-name a --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d")" \
          --fresh -- "$GO" 2>/dev/null | grep -m1 '^surface' | awk '{print $2}' )
    fi
  done

  echo "go - an exported function's BODY, through go doc -all"
  printf '  %-34s %s\n' "the compiler inlined the call" \
    "$([ "$inlined" -gt 0 ] && echo yes || echo no)"
  printf '  %-34s %s -> %s\n' "the dependent's binary"   "$hash_1" "$hash_2"
  printf '  %-34s %s -> %s\n' "what the program answers" "$out_1"  "$out_2"
  printf '  %-34s %s -> %s\n' "the provider's SURFACE"   "$surface_1" "$surface_2"
  if [ "$surface_1" = "$surface_2" ] && [ "$out_1" != "$out_2" ]; then
    echo "  verdict                            UNSOUND - a missed change"
  elif [ "$surface_1" != "$surface_2" ]; then
    echo "  verdict                            sound - the surface moved"
  else
    echo "  verdict                            inconclusive - nothing moved"
  fi
  echo
}

# ----------------------------------------------------------------- Java ----
# `javac` folds a `public static final` of primitive or String type into every
# dependent that reads it. The dependent does not read a field at run time; it
# holds the value. JLS 13.1: a reference to a constant variable is resolved at
# compile time.
java_probe() {
  [ -x "$JBR/javac.exe" ] || { echo "  no JDK at $JBR - SKIPPED"; return; }
  local d="$WORK/java"; mkdir -p "$d/src/a" "$d/src/b" "$d/classes"
  printf 'package b;\n\nimport a.A;\n\npublic class B {\n    public static int get() { return A.LIMIT; }\n}\n' \
    > "$d/src/b/B.java"

  local v code_1 code_2 hash_1 hash_2 surface_1 surface_2
  for v in 1 2; do
    printf 'package a;\n\npublic class A {\n    /** The limit. */\n    public static final int LIMIT = %s;\n}\n' \
      "$v" > "$d/src/a/A.java"
    if [ "$v" = 1 ]; then
      # Both compiled together, once. This is the state a build leaves behind.
      "$JBR/javac.exe" -d "$d/classes" "$d/src/a/A.java" "$d/src/b/B.java" 2>/dev/null
      code_1=$("$JBR/javap.exe" -c -p -cp "$d/classes" b.B | grep -oE 'iconst_[0-9]' | head -1)
      hash_1=$(sha256sum "$d/classes/b/B.class" | cut -c1-12)
    else
      # ONLY the provider is recompiled - which is exactly what a scheme that
      # found the surface unmoved would do.
      "$JBR/javac.exe" -d "$d/classes" "$d/src/a/A.java" 2>/dev/null
      code_2=$("$JBR/javap.exe" -c -p -cp "$d/classes" b.B | grep -oE 'iconst_[0-9]' | head -1)
      hash_2=$(sha256sum "$d/classes/b/B.class" | cut -c1-12)
    fi
    local s
    s=$("$BIN" interface "$(cygpath -w "$d/src/a/A.java")" --language java \
        --module-name A --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d/src")" \
        --fresh -- "$(cygpath -w "$JBR/javac.exe")" -- "$(cygpath -w "$JBR/javap.exe")" \
        2>/dev/null | grep -m1 '^surface' | awk '{print $2}')
    [ "$v" = 1 ] && surface_1="$s" || surface_2="$s"
  done

  echo "java - a public static final's VALUE, through javap"
  printf '  %-34s %s\n' "LIMIT changed" "1 -> 2"
  printf '  %-34s %s -> %s\n' "the dependent's bytecode"  "$code_1" "$code_2"
  printf '  %-34s %s -> %s\n' "the dependent's class file" "$hash_1" "$hash_2"
  printf '  %-34s %s -> %s\n' "the provider's SURFACE"     "$surface_1" "$surface_2"
  if [ "$code_1" = "$code_2" ] && [ "$surface_1" = "$surface_2" ]; then
    echo "  verdict                            UNSOUND - a missed change"
  elif [ "$surface_1" != "$surface_2" ] && [ "$code_1" = "$code_2" ]; then
    echo "  verdict                            sound - the value is folded AND the surface moves"
  else
    echo "  verdict                            the value is not folded here"
  fi
  echo
  echo "  the dependent still holds $code_1 after the provider says 2. That is"
  echo "  the fold, and it is why the surface has to carry the value."
  echo
}

go_probe
java_probe

echo "What this does not show"
echo "  * Swift is not probed here. Its .swiftinterface carries @inlinable"
echo "    bodies by the toolchain's own contract, which is a reason to expect"
echo "    soundness and not a measurement of it."
echo "  * C# was probed by hand and its PUBLISHES moved on a const change,"
echo "    because assembly metadata carries constant values. It is not"
echo "    automated here because it needs a dotnet build of two projects."
echo "  * Nothing here prices anything. A missed change is not a cost"
echo "    question - it is the one failure the scheme cannot have."
