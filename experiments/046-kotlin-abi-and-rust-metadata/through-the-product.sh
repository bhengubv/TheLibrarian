#!/usr/bin/env bash
# The three routes written for 046, run through `librarian interface` rather
# than by driving the compilers directly — and with the text scanner in the
# next column, which is what rung 5 actually asks.
#
# [045](../045-declared-interfaces/RESULT.md) does this for Swift, ArkTS and
# Java off the frozen Collection. These three fixtures live in the harness
# instead, because they are new and the Collection is frozen: one more reason
# to keep them here is that Go's unit is a PACKAGE, so its fixture is a module
# with a go.mod in it rather than a file.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-046-product"}

GO="/c/Development/toolchains/go/bin/go.exe"
KDIR="/c/Program Files/Android/Android Studio/plugins/Kotlin/kotlinc"
JAVA="/c/Program Files/Android/Android Studio/jbr/bin/java.exe"

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }

mkdir -p "$WORK"
LOCK="$WORK/.lock"
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK. Set WORK to run two at once."
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

CAT="$WORK/catalogue"
rm -rf "$CAT"

# ------------------------------------------------------------- the fixtures --
# One baseline per language, and the variants derived from it by substitution,
# so a variant differs in exactly the one thing it is named after.
SRC="$WORK/src"; rm -rf "$SRC"; mkdir -p "$SRC"

cat > "$SRC/go.v0" <<'EOF'
package pkg

func Add(a int, b int) int {
	return helper(a) + b
}

func helper(a int) int {
	return a
}
EOF
sed 's|^package pkg$|package pkg\n\n// A comment no interface should carry.|' "$SRC/go.v0" > "$SRC/go.v1"
sed 's|^\treturn a$|\treturn a + 0|'                                          "$SRC/go.v0" > "$SRC/go.v2"
printf '%s\n\nfunc other(n int) int {\n\treturn n\n}\n' "$(cat "$SRC/go.v0")"  > "$SRC/go.v3"
printf '%s\n\nfunc Other(n int) int {\n\treturn n\n}\n' "$(cat "$SRC/go.v0")"  > "$SRC/go.v4"

cat > "$SRC/python.v0" <<'EOF'
def add(a, b):
    return _helper(a) + b


def _helper(a):
    return a
EOF
sed 's|^def add|# A comment no interface should carry.\ndef add|' "$SRC/python.v0" > "$SRC/python.v1"
sed 's|^    return a$|    return a + 0|'                          "$SRC/python.v0" > "$SRC/python.v2"
printf '%s\n\n\ndef _other(n):\n    return n\n' "$(cat "$SRC/python.v0")"      > "$SRC/python.v3"
printf '%s\n\n\ndef other(n):\n    return n\n' "$(cat "$SRC/python.v0")"       > "$SRC/python.v4"

cat > "$SRC/kotlin.v0" <<'EOF'
package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int = a

inline fun twice(f: () -> Int): Int = f() + f()
EOF
sed 's|^package collection$|package collection\n\n// A comment no interface should carry.|' "$SRC/kotlin.v0" > "$SRC/kotlin.v1"
sed 's|private fun helper(a: Int): Int = a|private fun helper(a: Int): Int = a + 0|'        "$SRC/kotlin.v0" > "$SRC/kotlin.v2"
printf '%s\n\nprivate fun other(n: Int): Int = n\n' "$(cat "$SRC/kotlin.v0")"               > "$SRC/kotlin.v3"
printf '%s\n\nfun other(n: Int): Int = n\n'         "$(cat "$SRC/kotlin.v0")"               > "$SRC/kotlin.v4"
# Kotlin alone gets a sixth: an inline function's body IS its contract, and
# this is the variant that rules out the javap route.
sed 's|inline fun twice(f: () -> Int): Int = f() + f()|inline fun twice(f: () -> Int): Int = f() * 2|' \
    "$SRC/kotlin.v0" > "$SRC/kotlin.v5"
# And a seventh, which is the decisive one. v5 moves the SCANNER too, but only
# because an expression-bodied function keeps its body on the declaration line
# — an accident of formatting, not a property. v6 gives the inline function a
# BLOCK body and changes only a statement inside it. A scanner that folds
# bodies cannot see that; a dependent inlining it can.
cat > "$SRC/kotlin.v6" <<'EOF'
package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int = a

inline fun twice(f: () -> Int): Int {
    val once = f()
    return once + once
}
EOF
# v8 and v9 are the control for v6/v7: a PRIVATE function with a block body,
# one statement changed. Nothing a dependent can see. If the scanner moves on
# this it is folding bodies into the published surface, and its apparent win on
# v2 was an accident of that fixture using an expression body.
cat > "$SRC/kotlin.v8" <<'EOF'
package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int {
    val once = a
    return once + 0
}
EOF
cat > "$SRC/kotlin.v9" <<'EOF'
package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int {
    val once = a
    return once * 1
}
EOF
cat > "$SRC/kotlin.v7" <<'EOF'
package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int = a

inline fun twice(f: () -> Int): Int {
    val once = f()
    return once * 2
}
EOF

# ----------------------------------------------------- the deciding pair ----
# A PUBLIC function whose body changes and whose signature does not.
#
# This is the case rung 5 turns on, and none of v0..v9 reached it. A dependent
# calls the function and cannot see inside it, so the only answer worth having
# is "same" — unless the language inlines it, which is why Kotlin's pair uses
# a plain function and not the inline one.
cat > "$SRC/go.p0" <<'EOF'
package pkg

func Add(a int, b int) int {
	return helper(a) + b
}

func helper(a int) int {
	return a
}
EOF
sed 's|\treturn helper(a) + b|\treturn b + helper(a)|' "$SRC/go.p0" > "$SRC/go.p1"

cat > "$SRC/python.p0" <<'EOF'
def add(a, b):
    return _helper(a) + b


def _helper(a):
    return a
EOF
sed 's|    return _helper(a) + b|    return b + _helper(a)|' "$SRC/python.p0" > "$SRC/python.p1"

cat > "$SRC/kotlin.p0" <<'EOF'
package collection

fun add(a: Int, b: Int): Int {
    val x = helper(a)
    return x + b
}

private fun helper(a: Int): Int = a
EOF
sed 's|    return x + b|    return b + x|' "$SRC/kotlin.p0" > "$SRC/kotlin.p1"

ext() { case $1 in go) echo go ;; python) echo py ;; kotlin) echo kt ;; esac; }

# Lay out one variant's tree and return the path the SCANNER should read.
lay() {
  local lang=$1 v=$2 d="$WORK/$1/$2"
  rm -rf "$d"; mkdir -p "$d"
  case $lang in
    go)
      mkdir -p "$d/mod/pkg"
      printf 'module example.com/fixture\n\ngo 1.27\n' > "$d/mod/go.mod"
      cp "$SRC/go.$v" "$d/mod/pkg/lib.go"
      echo "$d/mod/pkg/lib.go"
      ;;
    python)
      mkdir -p "$d/src"
      cp "$SRC/python.$v" "$d/src/lib.py"
      echo "$d/src/lib.py"
      ;;
    kotlin)
      mkdir -p "$d/src"
      cp "$SRC/kotlin.$v" "$d/src/lib.kt"
      echo "$d/src/lib.kt"
      ;;
  esac
}

# One variant through `librarian interface`.
declared() {
  local lang=$1 v=$2 d="$WORK/$1/$2"
  case $lang in
    go)
      # `go doc` resolves a package against the module it is run in, so the
      # command's working directory is part of the invocation. The unit here
      # is the PACKAGE, which is why the source argument is a directory.
      # TWO tools after two `--`, since 052 replaced `go doc -all` with the
      # compiler's own export data: `go list -export` names the archive and
      # `go tool pack x` takes `__.PKGDEF` out of it. With one tool this arm
      # refused, and the refusal sat in the harness until 056 re-ran it.
      (cd "$d/mod" && "$BIN" interface ./pkg --language go --module-name pkg \
          --out "$d/out" --root . --catalogue "$CAT" --fresh \
          -- "$GO" -- "$GO" tool pack) >"$d/log" 2>&1
      ;;
    python)
      "$BIN" interface "$d/src/lib.py" --language python --module-name lib \
          --out "$d/out" --root "$d/src" --catalogue "$CAT" --fresh \
          -- python -I "$ROOT/tools/py-surface.py" >"$d/log" 2>&1
      ;;
    kotlin)
      # The compiler's own entry point, not kotlinc.bat: the wrapper re-splits
      # any argument holding whitespace, `=`, `;` or `,`, and the plugin option
      # holds two of them.
      "$BIN" interface "$d/src/lib.kt" --language kotlin --module-name Demo \
          --out "$d/out" --root "$d/src" --catalogue "$CAT" --fresh \
          -- "$JAVA" -cp "$(cygpath -w "$KDIR/lib/kotlin-compiler.jar")" \
             org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
             -kotlin-home "$(cygpath -w "$KDIR")" \
             "-Xplugin=$(cygpath -w "$KDIR/lib/jvm-abi-gen.jar")" >"$d/log" 2>&1
      ;;
  esac
  if [ $? -ne 0 ]; then
    grep -m1 -i error "$d/log" | tr -d '\r' | cut -c1-58 | sed 's/^/REFUSED: /'
    return
  fi
  grep -m1 '^surface' "$d/log" | awk '{print $2}' | tr -d '\r'
}

scanned() {
  "$BIN" surface "$1" 2>/dev/null | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
}

verdict() {
  if [ -z "$2" ]; then echo "-"
  elif [ "$2" = "$1" ]; then echo same
  else echo CHANGED
  fi
}

echo
echo "046 — the three new routes, through the product, against the scanner"
echo

for lang in go python kotlin; do
  echo "$lang"
  printf "  %-16s %-14s %-9s %-14s %s\n" variant interface verdict scanner verdict
  printf "  %-16s %-14s %-9s %-14s %s\n" ------- --------- ------- ------- -------
  vs="v0 v1 v2 v3 v4"
  [ "$lang" = kotlin ] && vs="$vs v5"
  ibase=""; sbase=""
  for v in $vs; do
    f=$(lay "$lang" "$v")
    idig=$(declared "$lang" "$v")
    case "$idig" in
      REFUSED*) printf "  %-16s %s\n" "$v" "$idig"; continue ;;
    esac
    sdig=$(scanned "$f")
    [ -z "$ibase" ] && ibase="$idig"
    [ -z "$sbase" ] && sbase="$sdig"
    printf "  %-16s %-14s %-9s %-14s %s\n" \
      "$v" "$idig" "$(verdict "$ibase" "$idig")" \
      "${sdig:--}" "$(verdict "$sbase" "$sdig")"
  done
  echo
done

# ------------------------------------- a public body, in all three routes ---
echo "a PUBLIC function's body rewritten, signature untouched"
printf "  %-10s %-14s %-14s %-9s %s\n" language interface scanner iface scanner
printf "  %-10s %-14s %-14s %-9s %s\n" -------- --------- ------- ----- -------
for lang in go python kotlin; do
  fa=$(lay "$lang" p0); ia=$(declared "$lang" p0); sa=$(scanned "$fa")
  fb=$(lay "$lang" p1); ib=$(declared "$lang" p1); sb=$(scanned "$fb")
  printf "  %-10s %-14s %-14s %-9s %s\n" \
    "$lang" "$ib" "$sb" "$(verdict "$ia" "$ib")" "$(verdict "$sa" "$sb")"
done
echo "  a caller cannot see inside, so 'same' is the only answer worth having."
echo

# ------------------------------------------- the decisive pair, for kotlin --
# v6 and v7 differ in one statement inside an inline function with a BLOCK
# body. Compared against each other rather than against v0, because that is
# the only question being asked.
echo "kotlin, an inline function with a block body — one statement changed"
printf "  %-16s %-14s %-14s\n" variant interface scanner
f6=$(lay kotlin v6); i6=$(declared kotlin v6); s6=$(scanned "$f6")
f7=$(lay kotlin v7); i7=$(declared kotlin v7); s7=$(scanned "$f7")
printf "  %-16s %-14s %-14s\n" v6 "$i6" "$s6"
printf "  %-16s %-14s %-14s\n" v7 "$i7" "$s7"
printf "  %-16s %-14s %-14s\n" verdict \
  "$(verdict "$i6" "$i7")" "$(verdict "$s6" "$s7")"
echo "  a dependent inlines this body, so CHANGED is the only sound answer."
echo
echo "kotlin, a PRIVATE function with a block body — one statement changed"
printf "  %-16s %-14s %-14s\n" variant interface scanner
f8=$(lay kotlin v8); i8=$(declared kotlin v8); s8=$(scanned "$f8")
f9=$(lay kotlin v9); i9=$(declared kotlin v9); s9=$(scanned "$f9")
printf "  %-16s %-14s %-14s\n" v8 "$i8" "$s8"
printf "  %-16s %-14s %-14s\n" v9 "$i9" "$s9"
printf "  %-16s %-14s %-14s\n" verdict \
  "$(verdict "$i8" "$i9")" "$(verdict "$s8" "$s9")"
echo "  no dependent can see this, so 'same' is the answer worth having."
echo

echo "what each variant is"
echo "  v0 baseline   v1 a comment   v2 a private body rewritten"
echo "  v3 a new private declaration   v4 a new public declaration"
echo "  v5 an inline body rewritten (kotlin only)"
echo
echo "only v4 is a change a dependent can see. For kotlin, v5 is too."
echo
echo "asking twice about an unchanged unit:"
for lang in go python kotlin; do
  d="$WORK/$lang/v0"
  case $lang in
    go)     out=$( (cd "$d/mod" && "$BIN" interface ./pkg --language go --module-name pkg \
                --out "$d/out" --root . --catalogue "$CAT" \
                -- "$GO" -- "$GO" tool pack) 2>&1 ) ;;
    python) out=$("$BIN" interface "$d/src/lib.py" --language python --module-name lib \
                --out "$d/out" --root "$d/src" --catalogue "$CAT" \
                -- python -I "$ROOT/tools/py-surface.py" 2>&1) ;;
    kotlin) out=$("$BIN" interface "$d/src/lib.kt" --language kotlin --module-name Demo \
                --out "$d/out" --root "$d/src" --catalogue "$CAT" \
                -- "$JAVA" -cp "$(cygpath -w "$KDIR/lib/kotlin-compiler.jar")" \
                   org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
                   -kotlin-home "$(cygpath -w "$KDIR")" \
                   "-Xplugin=$(cygpath -w "$KDIR/lib/jvm-abi-gen.jar")" 2>&1) ;;
  esac
  printf "  %-8s %s\n" "$lang" "$(echo "$out" | grep -m1 '^verdict' | tr -d '\r' | awk '{$1=""; print substr($0,2)}')"
done

echo
echo "lifted out of the artifacts before hashing:"
grep -h '^lifted' "$WORK"/*/v0/log 2>/dev/null | tr -d '\r' | sort -u | sed 's/^/  /'
