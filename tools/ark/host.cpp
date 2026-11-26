// A host for the Ark runtime: start the virtual machine, give it a reader,
// run a `.abc`, stop.
//
// WHY THIS EXISTS. The layer gate's claim for ArkTS is "the real runtime
// executes our container", and the SDK installed here ships no program that
// runs one: `ark_disasm` reads a file back, `es2abc` writes one, the Previewer
// is a windowed application. The runtime itself is here as a shared library -
// libark_jsruntime.so, 33 MB of it - with its entry points exported. So this
// is the twenty lines of host program the SDK leaves out.
//
// WHY IT NOW PROVIDES `readInt`. A calculator that takes no input cannot be
// told from one that prints constants, and the standalone virtual machine has
// no standard input at all - `print`, the only way these programs produce
// output, is the VM's own builtin for exactly this standalone case. Putting
// functions in the global object is what a host IS for: a browser puts
// `prompt` there, Node puts `process` there, and this puts `readInt` there.
//
// It is NOT a claim that ArkTS has a reader. An ArkTS file calling `readInt`
// says in its own comment that the environment provides it, the same way it
// would have to about `print`.
//
// It is NOT part of the chain. It stands beside `java`, `dotnet`, `python3`
// and `swiftc` as somebody else's runtime being asked whether our output is
// acceptable to it. See tools/arkhost.sh for how it is built.
#include "ecmascript/napi/include/jsnapi.h"
#include <cstdio>

// One integer from standard input.
//
// A FAILED READ IS ZERO AND NOT THE LAST VALUE. If the text is not a number,
// `scanf` leaves its argument untouched, so the variable is initialised here:
// zero is wrong too, but it is the same wrong every time, which is the
// difference between a bug you can see and one you cannot.
static panda::Local<panda::JSValueRef> ReadInt(panda::JsiRuntimeCallInfo *info) {
    panda::EcmaVM *vm = info->GetVM();
    long long value = 0;
    if (std::scanf("%lld", &value) != 1) {
        value = 0;
    }
    return panda::IntegerRef::New(vm, static_cast<int32_t>(value));
}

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
        panda::Local<panda::ObjectRef> global = panda::JSNApi::GetGlobalObject(vm);
        global->Set(vm,
                    panda::StringRef::NewFromUtf8(vm, "readInt"),
                    panda::FunctionRef::New(vm, ReadInt));
        ok = panda::JSNApi::Execute(vm, argv[1], entry);
    }
    panda::JSNApi::DestroyJSVM(vm);
    return ok ? 0 : 1;
}
