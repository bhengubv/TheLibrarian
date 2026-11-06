# Experiment 042, the Windows arm.
#
# THE QUESTION
#
# The libclang scheme - 026's standalone extractor, measured at parity with the
# JSON scheme on precision - had only ever run on Linux, against the AOSP
# prebuilt clang's `libclang.so`. Plan 6 lists "a complete libclang for
# Windows" as a 610 MB download, and item 13, putting the extractor in `src/`,
# cannot be taken seriously while the scheme runs on one of this project's two
# platforms.
#
# THE ANSWER, AND IT COST NO DOWNLOAD
#
# This machine already has a complete libclang. The Swift toolchain that this
# project already uses for `clang-cl`, `llvm-lib` and `lld-link` ships
# `libclang.dll` (96 MB), `libclang.lib`, and clang 21.1.6 behind them.
#
# What it does NOT ship is the full set of public headers. Nine of the
# thirteen `clang-c` headers are there; four are missing - ExternC.h,
# CXDiagnostic.h, CXFile.h and CXSourceLocation.h, 27 KB in all - and
# `Index.h` includes every one of them, so nothing that uses the C API
# compiles. That is a packaging gap in one toolchain, not a missing libclang,
# and completing it is 27 KB from a clang of the same major version.
#
# So this script needs to be told where a COMPLETE clang-c lives. It defaults
# to the AOSP prebuilt inside WSL, which is the one this project already reads
# on Linux, and copies only the headers that are missing.
#
# WHAT IT PROVES
#
#   1. The extractor builds on Windows from what is on this machine.
#   2. It parses a real libuv unit and publishes a plausible surface.
#   3. Two runs over one unit produce byte-identical output.
#   4. `librarian build-c --derive libclang` keys a unit with it, when the
#      release binary is there to ask.
#
# WHAT IT DOES NOT PROVE
#
# Precision. The patterns that decide whether a scheme catches a change are
# 026d's and they are bash; they run in the Linux arm (`run.sh`), over the
# same source file this builds. This arm is about the platform.

param(
    [string]$Swift = "C:\Users\user\AppData\Local\Programs\Swift\Toolchains\6.4.1+Asserts\usr",
    [string]$BuildTools = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools",
    [string]$Msvc = "14.51.36231",
    [string]$WinSdk = "C:\Program Files (x86)\Windows Kits\10",
    [string]$SdkVer = "10.0.26100.0",
    [string]$Libuv = "C:\Development\repos\reference\libuv",
    [string]$Repo = "C:\Development\repos\TheLibrarian",
    [string]$Out = "$env:TEMP\librarian-042",
    # A directory holding a COMPLETE clang-c, of the same clang major version
    # as the libclang.dll above. The default is the AOSP prebuilt in WSL.
    [string]$ClangC = "",
    [string]$WslClangC = "/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/include/clang-c"
)

$ErrorActionPreference = "Stop"

function Die($m) { Write-Error "ABORTED: $m"; exit 1 }

if (-not (Test-Path "$Swift\bin\libclang.dll")) { Die "no libclang.dll under $Swift" }
if (-not (Test-Path "$Swift\lib\libclang.lib")) { Die "no libclang.lib under $Swift" }
if (-not (Test-Path "$Libuv\src\uv-common.c")) { Die "no libuv checkout at $Libuv" }

New-Item -ItemType Directory -Force "$Out\shim\clang-c" | Out-Null

Write-Output "######## 042, Windows arm ########"
Write-Output "libclang.dll  $((Get-Item "$Swift\bin\libclang.dll").Length) bytes"
& "$Swift\bin\clang.exe" --version | Select-Object -First 1

# ---- the four headers the toolchain does not ship -------------------------
$need = @("ExternC.h", "CXDiagnostic.h", "CXFile.h", "CXSourceLocation.h")
$have = Get-ChildItem "$Swift\include\clang-c" -Name
Write-Output ""
Write-Output "clang-c in the toolchain: $($have.Count) headers"
$missing = @($need | Where-Object { $have -notcontains $_ })
Write-Output "missing: $(if ($missing.Count) { $missing -join ', ' } else { 'none' })"

foreach ($h in $missing) {
    if ($ClangC -and (Test-Path "$ClangC\$h")) {
        Copy-Item "$ClangC\$h" "$Out\shim\clang-c\$h" -Force
    } else {
        # From WSL, which is where this project's Linux toolchain lives.
        $text = & wsl.exe -- cat "$WslClangC/$h"
        if ($LASTEXITCODE -ne 0) { Die "cannot read $h; pass -ClangC <dir>" }
        Set-Content -Path "$Out\shim\clang-c\$h" -Value $text -Encoding ascii
    }
    Write-Output "  supplied $h ($((Get-Item "$Out\shim\clang-c\$h").Length) bytes)"
}

# ---- build ----------------------------------------------------------------
$env:INCLUDE = "$BuildTools\VC\Tools\MSVC\$Msvc\include;$WinSdk\Include\$SdkVer\ucrt;$WinSdk\Include\$SdkVer\um;$WinSdk\Include\$SdkVer\shared"
$env:LIB = "$BuildTools\VC\Tools\MSVC\$Msvc\lib\x64;$WinSdk\Lib\$SdkVer\ucrt\x64;$WinSdk\Lib\$SdkVer\um\x64"

Write-Output ""
foreach ($p in @("publish", "extract")) {
    # -fuse-ld=lld because clang cannot execute MSVC's link.exe from here, and
    # the Swift toolchain ships lld-link beside it.
    & "$Swift\bin\clang.exe" -O2 -Wall -D_CRT_SECURE_NO_WARNINGS `
        -Wno-msvc-not-found -fuse-ld=lld `
        -I "$Out\shim" -I "$Swift\include" `
        "$Repo\experiments\026-native-extractor\$p.c" `
        "$Swift\lib\libclang.lib" -o "$Out\$p.exe" 2>&1 |
        Select-String -Pattern "error" | Select-Object -First 6
    if (-not (Test-Path "$Out\$p.exe")) { Die "$p.c did not build" }
    Write-Output "built $p.exe  $((Get-Item "$Out\$p.exe").Length) bytes"
}

# ---- run, twice, on two units --------------------------------------------
$inc = @(
    "-isystem", "$BuildTools\VC\Tools\MSVC\$Msvc\include",
    "-isystem", "$WinSdk\Include\$SdkVer\ucrt",
    "-isystem", "$WinSdk\Include\$SdkVer\um",
    "-isystem", "$WinSdk\Include\$SdkVer\shared")

Write-Output ""
& "$Out\extract.exe" $Libuv "$Libuv\src\uv-common.c" -I "$Libuv\include" -I "$Libuv\src" @inc
if ($LASTEXITCODE -ne 0) { Die "extract.exe failed" }

Write-Output ""
$fail = 0
foreach ($u in @("src\uv-common.c", "src\win\fs.c")) {
    $stem = (Split-Path $u -Leaf) -replace '\.c$', ''
    foreach ($r in 1, 2) {
        & "$Out\publish.exe" $Libuv "$Libuv\$u" "$Out\win-$stem-$r.txt" `
            -I "$Libuv\include" -I "$Libuv\src" @inc | Out-Null
        if ($LASTEXITCODE -ne 0) { Write-Output "$u run $r FAILED"; $fail = 1 }
    }
    if (Test-Path "$Out\win-$stem-2.txt") {
        $a = (Get-FileHash "$Out\win-$stem-1.txt" -Algorithm SHA256).Hash
        $b = (Get-FileHash "$Out\win-$stem-2.txt" -Algorithm SHA256).Hash
        $rows = (Get-Content "$Out\win-$stem-1.txt" | Measure-Object -Line).Lines
        Write-Output ("{0,-18} rows={1,-5} bytes={2,-9} identical={3} sha={4}" -f `
            $u, $rows, (Get-Item "$Out\win-$stem-1.txt").Length, ($a -eq $b), $a.Substring(0, 12))
        if ($a -ne $b) { $fail = 1 }
    }
}

# ---- the product, if it has been built -----------------------------------
$bin = "$Repo\target\release\librarian.exe"
Write-Output ""
if (Test-Path $bin) {
    $env:LIBRARIAN_LIBCLANG = "$Swift\bin\libclang.dll"
    Write-Output "librarian build-c --derive libclang, against $env:LIBRARIAN_LIBCLANG"
    # TWICE, INTO THE SAME CATALOGUE, AND THE SECOND RUN MUST RECOGNISE.
    #
    # One run proves the route does not crash. It does not prove the key means
    # anything: a walk that attributed every declaration to the toolchain
    # would hash nothing, produce the same identity for every unit, and print
    # exactly the same line. The second run is the gate - it can only
    # recognise the unit if the first run computed a key over this unit's own
    # declarations and wrote a note the fingerprint still matches.
    $cat = "$Out\catalogue"
    Remove-Item -Recurse -Force $cat -ErrorAction SilentlyContinue
    $recognised = @()
    foreach ($r in 1, 2) {
        $out = & $bin build-c "$Libuv\src\uv-common.c" --root $Libuv --catalogue $cat `
            --per-unit --derive libclang `
            -- "$Swift\bin\clang.exe" -I "$Libuv\include" -I "$Libuv\src" @inc 2>&1
        if ($LASTEXITCODE -ne 0) {
            Write-Output "build-c --derive libclang run $r FAILED"
            $out | Select-Object -Last 4
            $fail = 1
        }
        $out | Where-Object { $_ -match "^(deferred|unit\t|route)" }
        $recognised += ($out | Where-Object { $_ -match "^unit\t.*\trecognised" }).Count
    }
    if ($recognised[1] -lt 1) {
        Write-Output "the second run recognised nothing: the key is not over this unit"
        $fail = 1
    } else {
        Write-Output "the second run recognised the unit: the key is over its own declarations"
    }
} else {
    Write-Output "no release binary at $bin, so the product arm is not run"
}

Write-Output ""
if ($fail) { Write-Output "042 Windows arm: FAIL" ; exit 1 }
Write-Output "042 Windows arm: PASS"
