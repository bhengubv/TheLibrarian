// A host for the Ark runtime: start the virtual machine, run a `.abc`, stop.
//
// WHY THIS EXISTS. The layer gate's claim for ArkTS is "the real runtime
// executes our container", and the SDK installed here ships no program that
// runs one: `ark_disasm` reads a file back, `es2abc` writes one, the Previewer
// is a windowed application. The runtime itself is here as a shared library -
// libark_jsruntime.so, 33 MB of it - with its entry points exported. So this
// is the twenty lines of host program the SDK leaves out.
//
// It is NOT part of the chain. It stands beside `java`, `dotnet`, `python3`
// and `swiftc` as somebody else's runtime being asked whether our output is
// acceptable to it. See tools/arkhost.sh for how it is built.
#include "ecmascript/napi/include/jsnapi.h"
#include <cstdio>

int main(int argc, char **argv) {
    if (argc < 2) {
        std::fprintf(stderr, "usage: arkhost <file.abc> [entry]\n");
        return 2;
    }
    // `func_main_0` is what an ECMAScript module's entry point is called, and
    // what `es2abc` names it in its own output.
    const char *entry = argc > 2 ? argv[2] : "func_main_0";
    panda::RuntimeOption option;
    option.SetLogLevel(panda::RuntimeOption::LOG_LEVEL::ERROR);
    panda::EcmaVM *vm = panda::JSNApi::CreateJSVM(option);
    if (vm == nullptr) {
        std::fprintf(stderr, "the runtime would not start\n");
        return 1;
    }
    bool ok;
    {
        // Every handle the runtime hands out belongs to a scope, and
        // destroying the machine with one open is undefined.
        panda::LocalScope scope(vm);
        ok = panda::JSNApi::Execute(vm, argv[1], entry);
    }
    panda::JSNApi::DestroyJSVM(vm);
    return ok ? 0 : 1;
}
