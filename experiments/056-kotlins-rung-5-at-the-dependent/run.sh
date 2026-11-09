#!/usr/bin/env bash
# Experiment 056 — Kotlin's rung 5, decided by the DEPENDENT instead of by me.
#
# [046](../046-kotlin-abi-and-rust-metadata/RESULT.md) gave Kotlin a sound
# route — `jvm-abi-gen.jar`, the plugin Gradle itself uses — and then withheld
# rung 5, because the route wasted one rebuild of five exactly as the text
# scanner does. The wasted one was a COMMENT, and 046 wrote down why: the ABI
# keeps line numbers so a debugger can follow inlined code.
#
# **That column was asserted, not measured.** "A comment no interface should
# carry" is a claim about the dependent, and
# [051](../051-the-inlining-class/RESULT.md) and
# [052](../052-go-export-data/RESULT.md) had already established that
# soundness can only be checked at the dependent. The discipline was applied
# to the MISSED column in those two and never to the WASTED column here.
#
# So this harness has a third column, and it is the authority: the dependent
# is compiled against each variant of the library and its class file digested.
# Route and scanner are then scored against what the dependent actually did,
# rather than against what the variant was named.
#
#   a0  baseline
#   a1  a comment ABOVE the inline function, which shifts its line numbers
#   a2  a comment at the END of the file, which shifts nothing
#   a3  a PUBLIC non-inline function's body rewritten
#   a4  a PRIVATE function's body rewritten
#   a5  a statement inside the INLINE function's body changed
#
# Writes only under WORK. Reads the toolchain and nothing else.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-056"}

KDIR=${KDIR:-"/c/Program Files/Android/Android Studio/plugins/Kotlin/kotlinc"}
JAVA=${JAVA:-"/c/Program Files/Android/Android Studio/jbr/bin/java.exe"}
JAVAP=${JAVAP:-"/c/Program Files/Android/Android Studio/jbr/bin/javap.exe"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
[ -f "$KDIR/lib/kotlin-compiler.jar" ] || { echo "no kotlin-compiler.jar under $KDIR"; exit 1; }
[ -x "$JAVA" ] || { echo "no java at $JAVA"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK/src"
CAT="$WORK/catalogue"

# ------------------------------------------------------------- the compiler --
# The compiler's own entry point, not kotlinc.bat: 046 measured the wrapper
# re-splitting any argument that holds whitespace, `=`, `;` or `,`.
kc() {  # kc <outdir> <classpath-or-empty> <src...>
  local out=$1 cp=$2; shift 2
  local args=(-cp "$(cygpath -w "$KDIR/lib/kotlin-compiler.jar")"
              org.jetbrains.kotlin.cli.jvm.K2JVMCompiler
              -kotlin-home "$(cygpath -w "$KDIR")"
              -d "$(cygpath -w "$out")" -nowarn)
  [ -n "$cp" ] && args+=(-classpath "$(cygpath -w "$cp")")
  local f
  for f in "$@"; do args+=("$(cygpath -w "$f")"); done
  "$JAVA" "${args[@]}" 2>&1 | grep -i '^error\|error:' | head -1
}

dig() { sha256sum "$1" 2>/dev/null | cut -c1-12; }

# ------------------------------------------------------------- the fixtures --
cat > "$WORK/src/a0.kt" <<'EOF'
package lib

fun add(a: Int, b: Int): Int {
    val x = helper(a)
    return x + b
}

private fun helper(a: Int): Int = a

inline fun twice(f: () -> Int): Int {
    val once = f()
    return once + once
}
EOF

# a1 - a comment above everything. The inline function moves down two lines
# and not one character of any declaration changes.
sed 's|^package lib$|package lib\n\n// A comment, and the question is whether it reaches a dependent.|' \
  "$WORK/src/a0.kt" > "$WORK/src/a1.kt"
# a2 - the same comment at the end of the file, where it shifts nothing.
{ cat "$WORK/src/a0.kt"; printf '\n// A comment, and the question is whether it reaches a dependent.\n'; } \
  > "$WORK/src/a2.kt"
# a3 - a public non-inline body. A caller cannot see inside it.
sed 's|    return x + b|    return b + x|'                   "$WORK/src/a0.kt" > "$WORK/src/a3.kt"
# a4 - a private body, on one line, so nothing shifts.
sed 's|private fun helper(a: Int): Int = a|private fun helper(a: Int): Int = a + 0|' \
                                                              "$WORK/src/a0.kt" > "$WORK/src/a4.kt"
# a5 - one statement inside the inline body. Every caller inlines this.
sed 's|    return once + once|    return once * 2|'           "$WORK/src/a0.kt" > "$WORK/src/a5.kt"

# The dependent. Byte-identical in every arm, and it both CALLS the ordinary
# function and INLINES the inline one.
cat > "$WORK/src/app.kt" <<'EOF'
package app

import lib.add
import lib.twice

fun main() {
    println(add(1, 2) + twice { 21 })
}
EOF

# A SECOND dependent that uses the same unit and never touches the inline
# function. It is not part of the tally and it is measured anyway, because it
# is what the unit grain costs: a surface is published per unit, so a
# dependent that uses less of the unit than another still rebuilds.
cat > "$WORK/src/plain.kt" <<'EOF'
package plain

import lib.add

fun main() {
    println(add(1, 2))
}
EOF

VS="a0 a1 a2 a3 a4 a5"

# ---------------------------------------------------------------- the routes --
route() {  # the declared route, through the product
  local v=$1 d="$WORK/$v"
  "$BIN" interface "$d/src/lib.kt" --language kotlin --module-name Demo \
      --out "$d/out" --root "$d/src" --catalogue "$CAT" --fresh \
      -- "$JAVA" -cp "$(cygpath -w "$KDIR/lib/kotlin-compiler.jar")" \
         org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
         -kotlin-home "$(cygpath -w "$KDIR")" \
         "-Xplugin=$(cygpath -w "$KDIR/lib/jvm-abi-gen.jar")" >"$d/route.log" 2>&1
  grep -m1 '^surface' "$d/route.log" | awk '{print $2}' | tr -d '\r'
}

scanner() { "$BIN" surface "$1" 2>/dev/null | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'; }

echo
echo "056 - Kotlin's rung 5, scored against the dependent"
echo

for v in $VS; do
  d="$WORK/$v"
  mkdir -p "$d/src" "$d/lib" "$d/app" "$d/appabi" "$d/plain"
  cp "$WORK/src/$v.kt"    "$d/src/lib.kt"
  cp "$WORK/src/app.kt"   "$d/src/app.kt"
  cp "$WORK/src/plain.kt" "$d/src/plain.kt"

  # the library, compiled for real, and the dependent compiled against it.
  # THIS is the ground truth: if the dependent's bytes differ, a rebuild was
  # owed, whatever any surface says.
  e=$(kc "$d/lib" "" "$d/src/lib.kt")
  [ -n "$e" ] && { echo "  $v library REFUSED: $e"; continue; }
  e=$(kc "$d/app" "$d/lib" "$d/src/app.kt")
  [ -n "$e" ] && { echo "  $v dependent REFUSED: $e"; continue; }

  R=$(route "$v"); S=$(scanner "$d/src/lib.kt"); D=$(dig "$d/app/app/AppKt.class")
  printf '%s\t%s\t%s\t%s\n' "$v" "${D:--}" "${R:--}" "${S:--}" >> "$WORK/table.tsv"

  # and the same dependent compiled against the ABI, for the control below
  kc "$d/appabi" "$d/out/abi" "$d/src/app.kt" >/dev/null
  # and the dependent that never inlines anything
  kc "$d/plain" "$d/lib" "$d/src/plain.kt" >/dev/null
done

[ -f "$WORK/table.tsv" ] || { echo "nothing ran"; exit 1; }

WHAT_a0="baseline"
WHAT_a1="a comment ABOVE the inline fn"
WHAT_a2="a comment at the END of the file"
WHAT_a3="a PUBLIC non-inline body"
WHAT_a4="a PRIVATE body"
WHAT_a5="the INLINE body's statement"

b_d=$(awk -F'\t' '$1=="a0"{print $2}' "$WORK/table.tsv")
b_r=$(awk -F'\t' '$1=="a0"{print $3}' "$WORK/table.tsv")
b_s=$(awk -F'\t' '$1=="a0"{print $4}' "$WORK/table.tsv")

vd() { [ "$1" = "$2" ] && echo same || echo CHANGED; }

printf '  %-4s %-34s %-10s %-10s %-10s\n' variant "what changed" dependent route scanner
printf '  %-4s %-34s %-10s %-10s %-10s\n' ---- ------------ --------- ----- -------
missed_r=0; wasted_r=0; missed_s=0; wasted_s=0
while IFS=$(printf '\t') read -r v D R S; do
  eval "w=\$WHAT_$v"
  dv=$(vd "$b_d" "$D"); rv=$(vd "$b_r" "$R"); sv=$(vd "$b_s" "$S")
  printf '  %-4s %-34s %-10s %-10s %-10s\n' "$v" "$w" "$dv" "$rv" "$sv"
  [ "$v" = a0 ] && continue
  if [ "$dv" = CHANGED ]; then
    [ "$rv" = same ] && missed_r=$((missed_r + 1))
    [ "$sv" = same ] && missed_s=$((missed_s + 1))
  else
    [ "$rv" = CHANGED ] && wasted_r=$((wasted_r + 1))
    [ "$sv" = CHANGED ] && wasted_s=$((wasted_s + 1))
  fi
done < "$WORK/table.tsv"

n=$(( $(grep -c . "$WORK/table.tsv") - 1 ))
echo
echo "  scored against the dependent, over $n variants"
printf '  %-10s %s missed, %s wasted\n' route   "$missed_r" "$wasted_r"
printf '  %-10s %s missed, %s wasted\n' scanner "$missed_s" "$wasted_s"
echo
echo "  a MISSED change is a dependent left holding bytes a rebuild would not"
echo "  have produced. A WASTED rebuild is only money."

# -------------------------------------------------------------- the controls --
echo
echo "the dependent against the ABI instead of the full classes"
echo "  (if these disagree the ground truth above is measuring the wrong thing)"
for v in $VS; do
  d="$WORK/$v"
  a=$(dig "$d/app/app/AppKt.class"); b=$(dig "$d/appabi/app/AppKt.class")
  printf '  %-4s full %-12s abi %-12s %s\n' "$v" "${a:--}" "${b:--}" \
    "$([ "$a" = "$b" ] && echo agree || echo DISAGREE)"
done

echo
echo "a SECOND dependent, which never inlines anything"
echo "  (not in the tally - this is what publishing per UNIT costs)"
pb=$(dig "$WORK/a0/plain/plain/PlainKt.class")
for v in $VS; do
  p=$(dig "$WORK/$v/plain/plain/PlainKt.class")
  printf '  %-4s %-12s %s\n' "$v" "${p:--}" "$(vd "$pb" "$p")"
done

echo
echo "what moved in the dependent, a1 against a0"
for v in a0 a1; do
  "$JAVAP" -p -v -c "$WORK/$v/app/app/AppKt.class" 2>/dev/null \
    | grep -v '^Classfile\|Last modified\|SHA-256' > "$WORK/$v.app.javap"
done
# javap expands the SourceDebugExtension over its own lines at the bottom, so
# the line mapping is greppable without reading a 200-character constant.
diff -u "$WORK/a0.app.javap" "$WORK/a1.app.javap" \
  | grep -E '^[-+] +[0-9]+#[0-9]+' | sed 's/^/  /'
echo "  in the SMAP: which line of lib.kt the inlined body came from."

echo
echo "and in the library's own ABI class file"
for v in a0 a1; do
  printf '  %-4s %6s bytes  %s\n' "$v" \
    "$(stat -c%s "$WORK/$v/out/abi/lib/LibKt.class" 2>/dev/null)" \
    "$(dig "$WORK/$v/out/abi/lib/LibKt.class")"
done
printf '  bytes differing: %s\n' \
  "$(cmp -l "$WORK/a0/out/abi/lib/LibKt.class" "$WORK/a1/out/abi/lib/LibKt.class" 2>/dev/null | wc -l)"
for v in a0 a1; do
  "$JAVAP" -p -v -c "$WORK/$v/out/abi/lib/LibKt.class" 2>/dev/null \
    | grep -v '^Classfile\|Last modified\|SHA-256' > "$WORK/$v.abi.javap"
done
diff -u "$WORK/a0.abi.javap" "$WORK/a1.abi.javap" \
  | grep -E '^[-+] *line' | sed 's/^/  /'

echo
echo "everything written under $WORK"
