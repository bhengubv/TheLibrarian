# Toolchains

Where each of the ten languages lives on the development machine, as of
2026-11-17. Recorded because finding them again is work, because two of them
took real effort to obtain, and because **this page being unread cost a
download**: `tools/declared.sh` reported six missing toolchains in the distro,
every one of them listed here, and a Swift install was already running before
anybody read the row that says Swift 6.4.1 is in `/usr/local/swift`.

| Language | Version | Location |
| --- | --- | --- |
| C | clang 21.1.6 · gcc 13.3.0 | Windows Swift toolchain `usr/bin/clang` · WSL `/usr/bin/gcc` · Windows MSVC `cl.exe` (BuildTools) |
| C++ | g++ 13.3.0 | WSL `/usr/bin/g++` · Windows MSVC (BuildTools) |
| C# | .NET SDK 10.0.401 · 10.0.404 and 8.0.428 | Windows `dotnet` · WSL `~/.dotnet`, linked into `/usr/local/bin`. **10 is the one that matters**: the Collection targets `net10.0`, and 8.0 alone refuses it with NETSDK1045 |
| Rust | 1.99.1 · 1.100.0 | Windows `~/.cargo/bin` (MSVC host) · WSL `~/.cargo/bin` |
| Swift | 6.4.1 | Windows `%LOCALAPPDATA%\Programs\Swift` · WSL `/usr/local/swift` |
| Java | OpenJDK 21.0.12 · JBR 25.0.3 | WSL `/usr/bin/java` · Windows `C:\Program Files\Android\Android Studio\jbr\bin` |
| Kotlin | 2.4.21 | WSL `/usr/local/kotlinc` |
| Go | 1.27.3 | WSL `/usr/local/go` |
| Python | 3.14 · 3.12 | Windows `C:\Python314` · WSL `/usr/bin/python3` |
| ArkTS | SDK 26.0.0.38-Beta · 5.1.0.107 | WSL `/opt/ohos-sdk/unpacked` — see below · Windows `C:\Development\toolchains\arkts\sdk` |

All ten verified by running them, on both hosts.

## What is on which host, and why it is not symmetrical

The suite runs on Windows and in the distro, and `tools/declared.sh` asks all
six of its declared routes on each. It needs nothing like six more toolchains
to do that:

| Route | Windows | WSL |
| --- | --- | --- |
| Swift | `%LOCALAPPDATA%\Programs\Swift`, through `vcvars64.bat` | `/usr/local/swift/usr/bin/swiftc`, nothing around it |
| Java | Android Studio's JBR | `/usr/bin/javac`, `/usr/bin/javap` |
| Kotlin | Android Studio's Kotlin plugin | `/usr/local/kotlinc` |
| Go | `C:\Development\toolchains\go` | `/usr/local/go` |
| Python | `C:\Python314` as `python` | `/usr/bin/python3` - **and the spelling matters** |
| ArkTS | `C:\Development\toolchains\arkts\sdk` | `/opt/ohos-sdk/unpacked` |

**Two of the six are the same bytes on both hosts.** The Kotlin compiler is a
jar and ArkTS's compiler is JavaScript, so either host's copy runs under either
host's JVM or node. They are installed twice here because they already were;
nothing would break if one copy served both.

**Three things cost time on the second host, and none of them was a toolchain.**
`python` on Windows is `python3` in the distro, and a hardcoded spelling lost
three suites every question they had. A default path of `/c/...` is `/mnt/c/...`
in the distro, and two suites aborted before printing anything. And the SDKs are
not the same release: OpenHarmony 26.0.0.38-Beta ships an `ets-loader`
`tsconfig.json` with a trailing comma where 5.1.0.107 has none, so a strict JSON
reader made the ArkTS route work on one machine and not the other over one byte.

**And one lesson about this page.** `command -v` answers what is on PATH, not
what is installed. Every one of the six was present in the distro and four of
them were simply not on PATH - which a probe written around `command -v`
reports identically to absent. The routes now DECLARE each tool's path, which is
this project's own rule about a toolchain being a fact rather than ambient
state, and it is the rule that would have prevented the whole detour.

## Notes that cost time

### Swift on Windows

- Needs the MSVC environment for its clang headers, or `swiftc` fails building
  `_Builtin_intrinsics`.
- The Visual Studio **Community** install on this machine has an incomplete
  `VC\Auxiliary\Build`: `vcvars64.bat` is there but the `vcvarsall.bat` it calls
  is not. Use **BuildTools** instead:
  `C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat`
- `SDKROOT` is set by the installer as a *user* environment variable, so a shell
  that does not inherit user variables will not find the standard library.
- `-emit-module-interface` requires an explicit `-language-mode`.

### C on Windows, without a developer prompt

The C measurements use the clang that ships with the Swift toolchain, targeting
`x86_64-pc-windows-msvc`, with every toolchain location declared on the command
line instead of set in the environment:

```
clang --target=x86_64-pc-windows-msvc -std=c17 -O2       -mno-incremental-linker-compatible       -isystem "<BuildTools>/VC/Tools/MSVC/14.51.36231/include"       -isystem "<WindowsKits>/Include/10.0.26100.0/{ucrt,um,shared}"       -L "<BuildTools>/VC/Tools/MSVC/14.51.36231/lib/x64"       -L "<WindowsKits>/Lib/10.0.26100.0/{ucrt,um}/x64" -fuse-ld=lld
```

Four things worth not rediscovering:

- `-vctoolsdir`, `-winsdkdir` and `-winsdkversion` are **clang-cl** options. In
  the gcc-style driver they are rejected as unknown arguments, and passing them
  to `clang-cl` on this install was accepted and then ignored. Explicit
  `-isystem` and `-L` work and are the thing we want anyway, because a declared
  path is a fact that can go into an identity.
- The Visual Studio **Community** install's MSVC toolset has no `include` or
  `crt` directory at all — only `bin` and `lib`. **BuildTools** and **Insiders**
  are complete. Same pattern as the `vcvarsall.bat` gap noted above, and the
  same answer: use BuildTools.
- `-mno-incremental-linker-compatible` is required for byte-identical output.
  Without it clang writes the wall clock into the COFF header's `TimeDateStamp`.
  See [experiment 008](../experiments/008-c-determinism/RESULT.md).
- With `-g` the object embeds its own absolute path **and the full command
  line**, so no flag can make debug builds reproducible across directories —
  adding `-ffile-prefix-map` makes it worse, because the flag appears in the
  embedded command line.

### Darwin / iOS, via xtool

Building iOS apps needs no Mac. On this machine:

- `xtool` 1.24.0 in WSL at `/usr/local/bin/xtool`
- Darwin SDK built from `Xcode_27.2_Release_Candidate.xip` →
  `~/.swiftpm/swift-sdks/darwin.artifactbundle`, giving iPhoneOS 27.2,
  iPhoneSimulator 27.2 and MacOSX 27.2
- Authenticated with an App Store Connect **Team Key**, App Manager role. The
  key is an ECDSA P-256 private key in a `.p8`; it signs short-lived JWTs, so no
  password is transmitted and the key can be revoked.
- `xtool sdk install` needs no credentials. `xtool new` and `xtool dev build` do.
- Build command is `xtool dev build`, not `xtool build`.
- A plain `swift build --swift-sdk darwin --triple arm64-apple-ios` fails with
  *unable to find platform for 'iphoneos'*; xtool's own build path works. Not
  yet investigated.

### ArkTS

Huawei's own command-line tools require a verified Huawei developer account.
The SDK here came instead from the open `openharmony-rs/ohos-sdk` mirror
(v7.0), the same source the Servo project uses, and its published SHA-256 was
verified before extraction.

- Archive: `ohos-sdk-windows_linux-public.tar.gz`, 3.2 GB in two parts
- Extracted to `/opt/ohos-sdk`; components unzipped to `/opt/ohos-sdk/unpacked`
- **ArkTS compiler:**
  `/opt/ohos-sdk/unpacked/ets/build-tools/ets-loader/bin/ark/build/bin/es2abc`
- **Disassembler:** `/opt/ohos-sdk/unpacked/toolchains/ark_disasm`
- API stubs: `/opt/ohos-sdk/unpacked/ets/api`

Verified: `es2abc --module --extension=ts --output X.abc X.ts` produces Ark
bytecode (version 24.0.0.0), and `ark_disasm` reads it back. The binary
identifies itself as **es2panda** — the current frontend name; `es2abc` is the
shipped filename.

Worth noting for the project: `es2abc --help` lists `--cache-file: cache file
for incremental compile`. The ArkTS frontend already carries a notion of
incremental state across invocations. That is one of the few places a shipping
toolchain does what principle 4 asks for, and it is worth reading before we
design our own.

Because this is a mirror of a vendor SDK rather than the vendor, treat ArkTS as
reference-only for anything that ships until a first-party path exists.

## PATH

WSL entries are installed as login-shell profile fragments, so they apply to
every user:

```
/etc/profile.d/swift.sh      → /usr/local/swift/usr/bin
/etc/profile.d/go.sh         → /usr/local/go/bin
/etc/profile.d/kotlin.sh     → /usr/local/kotlinc/bin
```

A non-login shell (`bash script.sh` rather than `bash -lc`) will not pick these
up. That is worth remembering before concluding a toolchain is missing.
