#!/usr/bin/env bash
# THE DECLARED ROUTES, AGAINST THEIR REAL TOOLCHAINS, OVER THE SAME PATTERNS.
#
# Closes the gap that nothing fast ever RAN swiftc, kotlinc, javac, go, the
# SDK's tsc or py-surface.py. `cargo test` asserts each route's
# configuration - which flags it passes, which artifact it keys, which unit it
# claims - and that is a static check on a table. This asks the language's own
# compiler what a unit publishes, changes the unit, and asks again.
#
# The patterns, and why each expects what it expects, are in patterns.sh. The
# same table drives tools/scanner.sh, which is the point: the two harnesses
# differ in exactly one thing - who answers "what does this unit publish" -
# so a row where they disagree is rung 5's word *better* with a pattern
# behind it. `PATTERN_DECLARED` holds those rows.
#
# WHAT A MISSING TOOLCHAIN DOES. It is reported as UNASKED, by name and path,
# and the run FAILS. Six routes and a silent skip would mean a green run on a
# machine with none of them, which is worse than no harness at all.
#
# The toolchain paths are the ones the experiments that built each route
# declared: 045 (swift, java, arkts), 046 (kotlin, python), 052 (go). Every
# one is overridable from the environment.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
. "$HERE/patterns.sh"
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN"; exit 1; }
COLL=$SRC/collection
WORK=${WORK:-$SRC/tools/declared-work}
ONLY=${ONLY:-}

# ---------------------------------------------------------- the toolchains
JBR=${JBR:-/c/Program Files/Android/Android Studio/jbr/bin}
KDIR=${KDIR:-/c/Program Files/Android/Android Studio/plugins/Kotlin/kotlinc}
JAVA_EXE=${JAVA_EXE:-$JBR/java.exe}
GO=${GO:-/c/Development/toolchains/go/bin/go.exe}
PY=${PY:-python}
ETSC=${ETSC:-/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/node_modules/typescript/lib/tsc.js}
SDK_TSCONFIG=${SDK_TSCONFIG:-/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/tsconfig.json}
MSVC=${MSVC:-$SRC/experiments/044-swift-interface-in-the-product/with-msvc.cmd}

mkdir -p "$WORK" || exit 1
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT
CAT=$WORK/catalogue
rm -rf "$CAT"

# What each route needs, so a missing one is named before anything runs.
missing_tool() {
  case $1 in
    swift)  [ -f "$MSVC" ] || { echo "$MSVC"; return; }
            command -v swiftc >/dev/null 2>&1 || echo "swiftc (not on PATH)" ;;
    java)   [ -x "$JBR/javac.exe" ] || { echo "$JBR/javac.exe"; return; }
            [ -x "$JBR/javap.exe" ] || echo "$JBR/javap.exe" ;;
    kotlin) [ -f "$KDIR/lib/kotlin-compiler.jar" ] || { echo "$KDIR/lib/kotlin-compiler.jar"; return; }
            [ -f "$KDIR/lib/jvm-abi-gen.jar" ] || { echo "$KDIR/lib/jvm-abi-gen.jar"; return; }
            [ -x "$JAVA_EXE" ] || echo "$JAVA_EXE" ;;
    go)     [ -x "$GO" ] || command -v "$GO" >/dev/null 2>&1 || echo "$GO" ;;
    python) command -v "$PY" >/dev/null 2>&1 || { echo "$PY (not on PATH)"; return; }
            [ -f "$SRC/tools/py-surface.py" ] || echo "$SRC/tools/py-surface.py" ;;
    arkts)  [ -f "$ETSC" ] || { echo "$ETSC"; return; }
            [ -f "$SDK_TSCONFIG" ] || { echo "$SDK_TSCONFIG"; return; }
            command -v node >/dev/null 2>&1 || echo "node (not on PATH)" ;;
  esac
}

# Ask the language's own compiler what one unit publishes. Prints the surface
# digest, or nothing at all when the route refused - and the log is kept.
#
# --fresh every time: this asks the COMPILER on each variant rather than
# answering from a fingerprint recorded for a sibling, which is the whole
# question here.
declared_surface() {
  local lang=$1 dir=$2 file=$3 log=$4
  case $lang in
    swift)
      MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$MSVC")" "$(cygpath -w "$BIN")" \
        interface "$(cygpath -w "$dir/$file")" \
        --language swift --module-name Demo --out "$(cygpath -w "$dir/out")" \
        --root "$(cygpath -w "$dir")" --catalogue "$(cygpath -w "$CAT")" \
        --fresh -- swiftc > "$log" 2>&1
      ;;
    java)
      # Two stages, two declared tools: javac writes class files that hold the
      # bodies, and javap prints the signatures and the folded constants.
      "$BIN" interface "$dir/$file" \
        --language java --module-name Demo --out "$dir/out" \
        --root "$dir" --catalogue "$CAT" --fresh \
        -- "$JBR/javac.exe" -- "$JBR/javap.exe" > "$log" 2>&1
      ;;
    kotlin)
      # The compiler's own entry point rather than kotlinc.bat: the batch
      # wrapper re-splits any argument holding whitespace or `=`, and the
      # plugin option holds both.
      "$BIN" interface "$dir/$file" \
        --language kotlin --module-name Demo --out "$dir/out" \
        --root "$dir" --catalogue "$CAT" --fresh \
        -- "$JAVA_EXE" -cp "$(cygpath -w "$KDIR/lib/kotlin-compiler.jar")" \
           org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
           -kotlin-home "$(cygpath -w "$KDIR")" \
           "-Xplugin=$(cygpath -w "$KDIR/lib/jvm-abi-gen.jar")" > "$log" 2>&1
      ;;
    go)
      # Go's unit is the package, so the route is pointed at the directory.
      ( cd "$dir" && "$BIN" interface "$(cygpath -w "$dir")" --language go \
          --module-name patterns --out "$(cygpath -w "$dir/out")" \
          --root "$(cygpath -w "$dir")" --catalogue "$(cygpath -w "$CAT")" \
          --fresh -- "$GO" -- "$GO" tool pack ) > "$log" 2>&1
      ;;
    python)
      "$BIN" interface "$dir/$file" --language python --module-name lib \
        --out "$dir/out" --root "$dir" --catalogue "$CAT" --fresh \
        -- "$PY" -I "$SRC/tools/py-surface.py" > "$log" 2>&1
      ;;
    arkts)
      # The SDK's own tsconfig: three of its settings have no flag, above all
      # compilerOptions.ets, which is how the patched compiler learns ArkUI
      # has a declarative grammar.
      "$BIN" interface "$dir/$file" \
        --language arkts --module-name Demo --out "$dir/out" \
        --root "$dir" --catalogue "$CAT" --fresh \
        -- node "$ETSC" --base-config "$SDK_TSCONFIG" > "$log" 2>&1
      ;;
  esac
  [ $? -eq 0 ] || return 1
  grep -m1 '^surface' "$log" | awk '{print $2}' | tr -d '\r'
}

declared_expectation() {
  local want
  want=$(printf '%s\n' "$PATTERN_DECLARED" |
    awk -F'|' -v l="$1" -v p="$2" '$1 == l && $2 == p { print $3 }')
  [ -n "$want" ] && { echo "$want"; return; }
  echo "$3"
}

pass=0; fail=0; unasked=0
FAILED=""; UNASKED=""
ROUTES="swift java kotlin go python arkts"

printf '\n%-8s %-11s %-9s %-7s %s\n' ROUTE PATTERN EXPECTED GOT ''
printf '%-8s %-11s %-9s %-7s %s\n' -------- ----------- --------- ------- ''

for lang in $ROUTES; do
  [ -z "$ONLY" ] || [ "$ONLY" = "$lang" ] || continue
  rel=$(pattern_path "$lang")
  src=$COLL/$rel
  base=$(basename "$rel")

  gone=$(missing_tool "$lang")
  if [ -n "$gone" ]; then
    printf '%-8s %s\n' "$lang" "NO TOOLCHAIN: $gone"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: not found - $gone"$'\n'
    continue
  fi
  if [ ! -f "$src" ]; then
    printf '%-8s %s\n' "$lang" "NO FIXTURE at collection/$rel"
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: collection/$rel is not there"$'\n'
    continue
  fi

  d=$WORK/$lang/baseline
  rm -rf "$WORK/$lang"; mkdir -p "$d" || exit 1
  cp "$(dirname "$src")"/* "$d/" 2>/dev/null || exit 1
  if ! baseline=$(declared_surface "$lang" "$d" "$base" "$d/log") || [ -z "$baseline" ]; then
    printf '%-8s %s\n' "$lang" "ROUTE REFUSED THE BASELINE"
    grep -m1 -i error "$d/log" | tr -d '\r' | cut -c1-80 | sed 's/^/           /'
    unasked=$((unasked + 1))
    UNASKED="$UNASKED  $lang: the route refused its own baseline, see $d/log"$'\n'
    continue
  fi
  printf '%-8s %-11s %-9s %-7s %s\n' "$lang" "baseline" "-" "ok" "$baseline"

  while IFS='|' read -r l pattern expect before after; do
    [ -n "${pattern:-}" ] || continue
    expect=$(declared_expectation "$lang" "$pattern" "$expect")
    v=$WORK/$lang/$pattern
    rm -rf "$v"; mkdir -p "$v" || exit 1
    # The whole fixture DIRECTORY, because a language whose unit is a
    # package needs its module file beside the source. Go without a
    # go.mod is `go: cannot find main module`, which reads as a path
    # problem and is a fixture one.
    cp "$(dirname "$src")"/* "$v/" 2>/dev/null || exit 1
    if ! pattern_apply "$v/$base" "$before" "$after" 2>"$v/err"; then
      printf '%-8s %-11s %-9s %-7s %s\n' "$lang" "$pattern" "$expect" UNASKED \
        "$(tr -d '\n' < "$v/err")"
      unasked=$((unasked + 1))
      UNASKED="$UNASKED  $lang $pattern: $(tr -d '\n' < "$v/err")"$'\n'
      continue
    fi
    if ! got_id=$(declared_surface "$lang" "$v" "$base" "$v/log") || [ -z "$got_id" ]; then
      printf '%-8s %-11s %-9s %-7s %s\n' "$lang" "$pattern" "$expect" REFUSED \
        "$(grep -m1 -i error "$v/log" | tr -d '\r' | cut -c1-50)"
      unasked=$((unasked + 1))
      UNASKED="$UNASKED  $lang $pattern: the route refused the variant, see $v/log"$'\n'
      continue
    fi
    if [ "$got_id" = "$baseline" ]; then got=held; else got=moved; fi

    case $expect in
      record)
        printf '%-8s %-11s %-9s %-7s %s\n' "$lang" "$pattern" "$expect" "$got" \
          "reported, not gated"
        ;;
      hold)
        if [ "$got" = held ]; then pass=$((pass + 1)); else
          fail=$((fail + 1))
          FAILED="$FAILED  $lang $pattern: the declared surface moved on a change no dependent can see"$'\n'
        fi
        printf '%-8s %-11s %-9s %-7s\n' "$lang" "$pattern" "$expect" "$got"
        ;;
      move)
        if [ "$got" = moved ]; then pass=$((pass + 1)); else
          fail=$((fail + 1))
          FAILED="$FAILED  $lang $pattern: A REAL CHANGE DID NOT MOVE THE DECLARED SURFACE"$'\n'
        fi
        printf '%-8s %-11s %-9s %-7s\n' "$lang" "$pattern" "$expect" "$got"
        ;;
    esac
  done <<< "$(pattern_rows_for "$lang")"
done

echo
if [ -n "$UNASKED" ]; then
  echo "unasked - a route that could not be asked is not a pass:"
  printf '%s' "$UNASKED"
fi
if [ -n "$FAILED" ]; then
  echo "failed:"
  printf '%s' "$FAILED"
fi
printf '%d pass, %d fail, %d unasked\n' "$pass" "$fail" "$unasked"

# The one line tools/all.sh reads. `asked` leaves out every route whose
# toolchain was missing, which is the whole reason this suite refuses to be
# green on a machine that has none of them: six absences would otherwise read
# as six passes. src/harnesses.rs declares the number.
printf 'tally %s asked=%d failed=%d\n' declared "$((pass + fail))" "$fail"
[ "$fail" -eq 0 ] && [ "$unasked" -eq 0 ]
