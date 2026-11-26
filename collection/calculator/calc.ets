// A calculator you can actually use, in ArkTS.
//
// Reads two numbers, one per line, and prints all four results.
//
// `readInt()` AND `print()` ARE BOTH GIVEN BY THE ENVIRONMENT, NOT BY THE
// LANGUAGE, and that is said here rather than left for somebody to discover.
// `print` is the Ark virtual machine's own builtin for running a file
// standalone; `readInt` is put in the global object by `tools/ark/host.cpp`,
// which is our host - the way a browser puts `prompt` there. The standalone
// machine has no standard input of its own, and the real ArkTS way to get a
// number from a person is a UI field or an `@ohos` API, neither of which
// exists without the application framework.
//
// `const` because nothing here is reassigned, which is what ArkTS wants.
//
// INTEGER DIVISION WITHOUT A LIBRARY CALL. ArkTS divides like TypeScript, so
// 100 / 7 is 14.285714285714286 and a calculator over integers wants 14.
// Taking the remainder off first divides exactly, so the result is the
// integer with no `Math.trunc` and no rounding mode to argue about.
//
// `+` COERCES THE NUMBER INTO THE STRING, which is what Python refuses on the
// same characters, and the reason ArkTS and Python are two questions here
// rather than one.
//
// WHY IT DOES NOT ASK WHICH OPERATOR, where the C, C++ and C# calculators
// beside it do: choosing after reading needs a comparison and a branch, and
// the form this compiles to has neither. A gap in the compiler, written down.
const a = readInt();
const b = readInt();
print("" + a + " + " + b + " = " + (a + b));
print("" + a + " - " + b + " = " + (a - b));
print("" + a + " * " + b + " = " + (a * b));
print("" + a + " / " + b + " = " + ((a - a % b) / b));
