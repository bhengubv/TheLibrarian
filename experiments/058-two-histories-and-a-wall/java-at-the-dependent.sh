#!/usr/bin/env bash
# Java's route could miss a change, and this is the measurement that says so.
#
# The route was `javap -public -constants`. `-public` prints public members
# only, and TWO kinds of edit therefore left the surface byte-identical while
# the dependent's bytes moved:
#
#   PROTECTED    `protected int f(int)` -> `protected long f(int)`. A subclass
#                in another package compiles against it. A protected member is
#                API: that is what subclassing means.
#   PACKAGE      `int h(int)` -> `long h(int)`. A second file in the SAME
#                package compiles against it. Java's unit here is the FILE, so
#                a sibling is a dependent like any other - and `-protected`
#                misses this one too.
#
# The authority is the dependent's class file, which is 051 and 052's standard
# and the only one there is: if those bytes differ, a rebuild was owed.
#
# `-private` is the other mistake and is measured here as well: it moves on
# both, and it would also move on an edit nobody outside the unit can see.
#
# Writes only under WORK. Reads the JDK read-only.
set -u

JBR=${JBR:-"/c/Program Files/Android/Android Studio/jbr/bin"}
JAVAC=${JAVAC:-"$JBR/javac.exe"}
JAVAP=${JAVAP:-"$JBR/javap.exe"}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-058-java-visibility"}

command -v "$JAVAC" >/dev/null || { echo "no javac at $JAVAC"; exit 1; }
command -v "$JAVAP" >/dev/null || { echo "no javap at $JAVAP"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK"
echo
echo "compiler  $("$JAVAC" -version 2>&1 | head -1)"
echo "javap     $("$JAVAP" -version 2>&1 | head -1)"
echo

# case <name> <member v1> <member v2> <body v1> <body v2> <dep file> <dep src>
#
# The dependent's FILE NAME is a parameter because javac insists a public class
# live in a file of its own name - which is how the first run of this script
# failed, three times with the same message.
case_run() {
  local name=$1 m1=$2 m2=$3 b1=$4 b2=$5 depfile=$6 dep=$7
  local d="$WORK/$name"
  for v in v1 v2; do
    mkdir -p "$d/$v/lib" "$d/$v/out" "$d/$v/appout"
  done
  printf 'package lib;\npublic class A {\n  %s\n  public int g() { return %s; }\n}\n' \
    "$m1" "$b1" > "$d/v1/lib/A.java"
  printf 'package lib;\npublic class A {\n  %s\n  public int g() { return %s; }\n}\n' \
    "$m2" "$b2" > "$d/v2/lib/A.java"

  for v in v1 v2; do
    # The dependent goes in whichever package the case needs; it is written
    # into the tree so the compile is real rather than described.
    printf '%s' "$dep" > "$d/$v/$depfile"
    "$JAVAC" -g:none -nowarn -d "$(cygpath -w "$d/$v/out")" \
        "$(cygpath -w "$d/$v/lib/A.java")" "$(cygpath -w "$d/$v/$depfile")" \
      >"$d/$v.log" 2>&1 || { echo "  $name: $v did not compile"; head -2 "$d/$v.log"; return; }
    for f in public protected package private; do
      "$JAVAP" "-$f" -constants -classpath "$(cygpath -w "$d/$v/out")" lib.A \
        > "$d/$v.$f.txt" 2>&1
    done
  done

  # The dependent's own class file, whatever it was called.
  local dcls v1cls v2cls
  dcls=$(cd "$d/v1/out" && find . -name "*.class" ! -name "A.class" | head -1)
  v1cls="$d/v1/out/$dcls"
  v2cls="$d/v2/out/$dcls"
  local verdict
  if cmp -s "$v1cls" "$v2cls"; then verdict="held"; else verdict="CHANGED"; fi
  printf '  %-18s dependent %-8s' "$name" "$verdict"
  for f in public protected package private; do
    if cmp -s "$d/v1.$f.txt" "$d/v2.$f.txt"; then
      printf '  -%s held' "$f"
    else
      printf '  -%s MOVED' "$f"
    fi
  done
  echo
}

echo "what each javap visibility says, against what the dependent did"
echo

case_run "protected" \
  'protected int f(int x) { return x; }' \
  'protected long f(int x) { return x; }' \
  'f(1)' '(int) f(1)' B.java \
  'package app;
import lib.A;
public class B extends A {
  public long use() { return f(2); }
}
'

case_run "package-private" \
  'int h(int x) { return x; }' \
  'long h(int x) { return x; }' \
  'h(1)' '(int) h(1)' C.java \
  'package lib;
public class C {
  public long use(A a) { return a.h(2); }
}
'

case_run "private" \
  'private int p(int x) { return x; }' \
  'private long p(int x) { return x; }' \
  'p(1)' '(int) p(1)' D.java \
  'package app;
import lib.A;
public class D {
  public int use(A a) { return a.g(); }
}
'

echo
echo "PASS is: the dependent CHANGED on the first two and held on the third,"
echo "and -package is the only visibility that matches it on all three."
echo "-public misses the first two; -protected misses the second; -private"
echo "moves on the third, where no dependent can see anything."
echo
echo "everything written under $WORK"
