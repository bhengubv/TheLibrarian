#!/usr/bin/env bash
# THE SIX DECLARED TOOLCHAINS AND HOW TO INVOKE EACH ONE, IN ONE PLACE.
#
# Sourced by `tools/declared.sh`, which asks whether each route's verdicts are
# right, and by `tools/efficiency.sh`, which asks what each route COSTS. Two
# harnesses, one table, for the reason `tools/patterns.sh` exists: a row where
# two callers disagree is a finding and not a typo, and two copies of a
# toolchain invocation would drift the day one of them was fixed.
#
# Nothing here runs anything on being sourced. It sets paths and defines two
# functions.
#
# EVERY TOOL IS DECLARED BY PATH RATHER THAN LOOKED FOR ON PATH, which is this
# project's own rule about the toolchain being a fact in the key rather than
# ambient state - and it is the rule that would have saved a wasted download.
# `declared.sh` reported six missing toolchains in the distro; every one was
# installed and four were simply not on `PATH`, which `command -v` reports
# identically to absent. docs/TOOLCHAINS.md had listed all six since October.

# WHICH HOST THIS IS, because every tool is named differently on the two.
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN* | Windows_NT) HOST=windows; EXE=.exe ;;
  *) HOST=linux; EXE= ;;
esac

# A path as the TOOL will read it.
#
# On Windows our binary and these toolchains are Windows programs reached from
# a POSIX shell, so every path argument has to be translated. On Linux there is
# nothing to translate and `cygpath` IS NOT THERE - calling it returns an empty
# string, so every translated argument becomes an argument that names nothing,
# which is a harness failing in a way that looks like a toolchain failing.
winpath() {
  if [ "$HOST" = windows ]; then cygpath -w "$1"; else printf '%s' "$1"; fi
}

if [ "$HOST" = windows ]; then
  JBR=${JBR:-/c/Program Files/Android/Android Studio/jbr/bin}
  KDIR=${KDIR:-/c/Program Files/Android/Android Studio/plugins/Kotlin/kotlinc}
  GO=${GO:-/c/Development/toolchains/go/bin/go.exe}
  SWIFTC=${SWIFTC:-swiftc}
  ETSC=${ETSC:-/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/node_modules/typescript/lib/tsc.js}
  SDK_TSCONFIG=${SDK_TSCONFIG:-/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/tsconfig.json}
else
  JBR=${JBR:-/usr/bin}
  KDIR=${KDIR:-/usr/local/kotlinc}
  GO=${GO:-/usr/local/go/bin/go}
  SWIFTC=${SWIFTC:-/usr/local/swift/usr/bin/swiftc}
  ETSC=${ETSC:-/opt/ohos-sdk/unpacked/ets/build-tools/ets-loader/node_modules/typescript/lib/tsc.js}
  SDK_TSCONFIG=${SDK_TSCONFIG:-/opt/ohos-sdk/unpacked/ets/build-tools/ets-loader/tsconfig.json}
fi
JAVA_EXE=${JAVA_EXE:-$JBR/java$EXE}
PY=${PY:-$(command -v python 2>/dev/null || command -v python3 2>/dev/null)}
# Only Windows needs the MSVC environment loaded for swiftc's clang headers.
MSVC=${MSVC:-$SRC/experiments/044-swift-interface-in-the-product/with-msvc.cmd}

# What each route needs, so a missing one is named before anything runs.
missing_tool() {
  case $1 in
    swift)  if [ "$HOST" = windows ]; then
              [ -f "$MSVC" ] || { echo "$MSVC"; return; }
            fi
            [ -x "$SWIFTC" ] || command -v "$SWIFTC" >/dev/null 2>&1 \
              || echo "$SWIFTC" ;;
    java)   [ -x "$JBR/javac$EXE" ] || { echo "$JBR/javac$EXE"; return; }
            [ -x "$JBR/javap$EXE" ] || echo "$JBR/javap$EXE" ;;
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

# Ask one language's own compiler about one unit, with whatever extra
# arguments the caller wants on the end.
#
# `declared.sh` passes `--fresh`, because asking whether a verdict is right
# means asking the COMPILER on every variant rather than answering from a
# fingerprint recorded for a sibling. `efficiency.sh` passes `--cost --runs N`,
# because asking what the route costs means timing both arms. The invocation
# itself is identical, which is the point of this file.
#
# Uses $BIN, $CAT and $SRC from the caller. Writes the log to $4.
declared_invoke() {
  local lang=$1 dir=$2 file=$3 log=$4
  shift 4
  case $lang in
    swift)
      # Windows needs the MSVC environment loaded before swiftc can find its
      # own clang headers, which is what the .cmd is for. On Linux swiftc
      # needs nothing around it, so going through a shell wrapper there would
      # be inventing a dependency.
      if [ "$HOST" = windows ]; then
        MSYS_NO_PATHCONV=1 cmd.exe /c "$(winpath "$MSVC")" "$(winpath "$BIN")" \
          interface "$(winpath "$dir/$file")" \
          --language swift --module-name Demo --out "$(winpath "$dir/out")" \
          --root "$(winpath "$dir")" --catalogue "$(winpath "$CAT")" \
          "$@" -- "$SWIFTC" > "$log" 2>&1
      else
        "$BIN" interface "$dir/$file" \
          --language swift --module-name Demo --out "$dir/out" \
          --root "$dir" --catalogue "$CAT" "$@" -- "$SWIFTC" > "$log" 2>&1
      fi
      ;;
    java)
      # Two stages, two declared tools: javac writes class files that hold the
      # bodies, and javap prints the signatures and the folded constants.
      "$BIN" interface "$dir/$file" \
        --language java --module-name Demo --out "$dir/out" \
        --root "$dir" --catalogue "$CAT" "$@" \
        -- "$JBR/javac$EXE" -- "$JBR/javap$EXE" > "$log" 2>&1
      ;;
    kotlin)
      # The compiler's own entry point rather than kotlinc.bat: the batch
      # wrapper re-splits any argument holding whitespace or `=`, and the
      # plugin option holds both.
      "$BIN" interface "$dir/$file" \
        --language kotlin --module-name Demo --out "$dir/out" \
        --root "$dir" --catalogue "$CAT" "$@" \
        -- "$JAVA_EXE" -cp "$(winpath "$KDIR/lib/kotlin-compiler.jar")" \
           org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
           -kotlin-home "$(winpath "$KDIR")" \
           "-Xplugin=$(winpath "$KDIR/lib/jvm-abi-gen.jar")" > "$log" 2>&1
      ;;
    go)
      # Go's unit is the package, so the route is pointed at the directory.
      ( cd "$dir" && "$BIN" interface "$(winpath "$dir")" --language go \
          --module-name patterns --out "$(winpath "$dir/out")" \
          --root "$(winpath "$dir")" --catalogue "$(winpath "$CAT")" \
          "$@" -- "$GO" -- "$GO" tool pack ) > "$log" 2>&1
      ;;
    python)
      "$BIN" interface "$dir/$file" --language python --module-name lib \
        --out "$dir/out" --root "$dir" --catalogue "$CAT" "$@" \
        -- "$PY" -I "$SRC/tools/py-surface.py" > "$log" 2>&1
      ;;
    arkts)
      # The SDK's own tsconfig: three of its settings have no flag, above all
      # compilerOptions.ets, which is how the patched compiler learns ArkUI
      # has a declarative grammar.
      "$BIN" interface "$dir/$file" \
        --language arkts --module-name Demo --out "$dir/out" \
        --root "$dir" --catalogue "$CAT" "$@" \
        -- node "$ETSC" --base-config "$SDK_TSCONFIG" > "$log" 2>&1
      ;;
    *)
      echo "no declared route for $lang" > "$log"
      return 2
      ;;
  esac
}
