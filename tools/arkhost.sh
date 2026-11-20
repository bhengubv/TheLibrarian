#!/usr/bin/env bash
#
# Build the Ark host: the program that asks the real Ark runtime to execute an
# `.abc`. The layer gate's ArkTS row needs it, and the SDK does not ship one.
#
# Three things have to come together, and each was a wall until it was looked
# at rather than assumed:
#
#  1. THE RUNTIME. libark_jsruntime.so is inside the previewer package of the
#     OpenHarmony SDK, which is a zip beside four others. Nothing had to be
#     downloaded: it was already on this machine, unextracted.
#
#  2. ITS ZLIB. The library imports eighteen symbols from a `shared_libz`, and
#     three of them - unzOpenFile, unzCloseFile, unzLocateFile2 - do not exist
#     in zlib. They are OpenHarmony's own additions to minizip, so the library
#     is built from Huawei's zlib rather than the system one. Guessing those
#     three signatures was the alternative and would have been wrong.
#
#  3. ITS HEADERS. jsnapi.h reaches into two repositories, and one header on
#     the way - ecmascript/base/aligned_struct.h - specialises a member
#     template in class scope, which Clang accepts and GCC refuses. The shim
#     beside this script moves those specialisations to namespace scope and
#     computes the same offsets; the fetched sources are not edited.
#
# Everything lands outside the repository, next to the other runtimes the gate
# borrows.
set -eu

SDK=${SDK:-/opt/ohos-sdk/unpacked}
BIN=$SDK/previewer/common/bin
DEP=${DEP:-$HOME/arkdeps}
SRC=${SRC:-$HOME/arkhost}
HERE=$(cd "$(dirname "$0")" && pwd)

[ -f "$BIN/libark_jsruntime.so" ] || {
  echo "no runtime at $BIN/libark_jsruntime.so"
  echo "extract previewer-linux-x64-*.zip from the SDK into $SDK/previewer"
  exit 1
}

# ---- 2. the runtime's own zlib
if [ ! -f "$DEP/libshared_libz.so" ]; then
  mkdir -p "$DEP"
  [ -d "$SRC/ohzlib/.git" ] || git clone --depth 1 --branch OpenHarmony-7.0-Release \
    https://github.com/eclipse-oniro-mirrors/third_party_zlib.git "$SRC/ohzlib"
  ( cd "$SRC/ohzlib" && gcc -O2 -fPIC -shared -o "$DEP/libshared_libz.so" \
      -I. -Icontrib/minizip -D_LARGEFILE64_SOURCE=1 -DHAVE_HIDDEN -w \
      adler32.c compress.c crc32.c deflate.c gzclose.c gzlib.c gzread.c \
      gzwrite.c infback.c inffast.c inflate.c inftrees.c trees.c uncompr.c \
      zutil.c contrib/minizip/ioapi.c contrib/minizip/unzip.c \
      contrib/minizip/zip.c )
  echo "built $DEP/libshared_libz.so"
fi

# ---- 3. the headers
mkdir -p "$SRC"
[ -d "$SRC/src/.git" ] || git clone --depth 1 --branch OpenHarmony-7.0-Release \
  https://github.com/eclipse-oniro-mirrors/arkcompiler_ets_runtime.git "$SRC/src"
[ -d "$SRC/core/.git" ] || git clone --depth 1 --branch OpenHarmony-7.0-Release \
  https://github.com/eclipse-oniro-mirrors/arkcompiler_runtime_core.git "$SRC/core"
mkdir -p "$SRC/shim/ecmascript/base"
cp "$HERE/ark/aligned_struct.h" "$SRC/shim/ecmascript/base/aligned_struct.h"

# ---- the host
#
# NDEBUG is not an optimisation choice here: two headers reach for
# libpandabase/utils/debug.h only when it is absent, and that file is not in
# either repository at this tag.
g++ -std=c++17 -O2 -w \
  -DNDEBUG -DPANDA_TARGET_UNIX -DPANDA_TARGET_LINUX \
  -o "$SRC/arkhost" "$HERE/ark/host.cpp" \
  -I"$SRC/shim" -I"$SRC/src" -I"$SRC/core" -I"$SRC/core/common_interfaces" \
  -I"$SRC/src/ecmascript" \
  -L"$BIN" -L"$DEP" -lark_jsruntime -lshared_libz \
  -Wl,-rpath,"$BIN" -Wl,-rpath,"$DEP"

echo "built $SRC/arkhost"
echo "run it:  LD_LIBRARY_PATH=$BIN:$DEP $SRC/arkhost file.abc"
