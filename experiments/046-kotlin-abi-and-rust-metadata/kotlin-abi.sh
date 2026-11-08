#!/usr/bin/env bash
# Does Kotlin's own ABI generator make a sound surface?
#
# Four questions, and the fourth is the one that matters most: an inline
# function's BODY is part of its contract, because callers inline it. A surface
# that drops it would miss a change, which is the one failure this project
# cannot have.
set -u
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-046"}
SP="$WORK/kotlin-abi"
KDIR="/c/Program Files/Android/Android Studio/plugins/Kotlin/kotlinc"
JAVA="/c/Program Files/Android/Android Studio/jbr/bin/java.exe"
rm -rf "$SP"; mkdir -p "$SP"

abi() {  # abi <case> <lib-source-file>
  local case=$1 src=$2
  mkdir -p "$SP/$case/src" "$SP/$case/classes" "$SP/$case/abi"
  cp "$src" "$SP/$case/src/lib.kt"
  "$JAVA" -cp "$(cygpath -w "$KDIR/lib/kotlin-compiler.jar")" \
      org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
      -kotlin-home "$(cygpath -w "$KDIR")" \
      "-Xplugin=$(cygpath -w "$KDIR/lib/jvm-abi-gen.jar")" \
      -P "plugin:org.jetbrains.kotlin.jvm.abi:outputDir=$(cygpath -w "$SP/$case/abi")" \
      -d "$(cygpath -w "$SP/$case/classes")" \
      "$SP/$case/src/lib.kt" >"$SP/$case/log" 2>&1
  if [ $? -ne 0 ]; then
    echo "COMPILE FAILED"
    grep -i error "$SP/$case/log" | head -2
    return 1
  fi
  # The surface is the set of ABI class files, sorted, hashed as one.
  find "$SP/$case/abi" -type f | sed "s|$SP/$case/abi/||" | sort | while read -r f; do
    printf '%s ' "$f"
    sha256sum "$SP/$case/abi/$f" | awk '{print $1}'
  done | sha256sum | awk '{print substr($1,1,12)}'
}

# ---------------------------------------------------------------- fixtures --
cat > "$SP/v0.kt" <<'EOF'
package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int = a

inline fun twice(f: () -> Int): Int = f() + f()
EOF

# A private body rewritten. Same signature, nothing a dependent can see.
cat > "$SP/v1-private-body.kt" <<'EOF'
package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int = a + 0

inline fun twice(f: () -> Int): Int = f() + f()
EOF

# A public signature. A dependent can see this and must rebuild.
cat > "$SP/v2-public.kt" <<'EOF'
package collection

fun add(a: Int, b: Int, c: Int): Int = helper(a) + b + c

private fun helper(a: Int): Int = a

inline fun twice(f: () -> Int): Int = f() + f()
EOF

# An INLINE function's body. The signature is identical. Callers inline the
# body, so this IS a change they can see - and a surface that misses it is
# unsound.
cat > "$SP/v3-inline-body.kt" <<'EOF'
package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int = a

inline fun twice(f: () -> Int): Int = f() * 2
EOF

echo
echo "Kotlin, through its own ABI generator"
echo
b1=$(abi run1 "$SP/v0.kt")
b2=$(abi run2 "$SP/v0.kt")
printf "  %-28s %s\n" "same bytes, twice" "$b1 / $b2"
if [ "$b1" = "$b2" ]; then echo "  determinism                 PASS"; else echo "  determinism                 FAIL"; fi
echo
printf "  %-28s %-14s %s\n" variant surface verdict
for pair in "v1-private-body private body rewritten" "v2-public public signature changed" "v3-inline-body inline body rewritten"; do
  set -- $pair
  name=$1; shift
  d=$(abi "$name" "$SP/$name.kt")
  if [ "$d" = "$b1" ]; then v="same"; else v="CHANGED"; fi
  printf "  %-28s %-14s %s\n" "$name" "$d" "$v"
done
echo
echo "wanted: private body same, public signature CHANGED, inline body CHANGED"
