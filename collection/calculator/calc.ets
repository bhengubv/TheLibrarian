// A calculator you can actually use, in ArkTS.
//
// Reads a number, an operator and a number, one per line, and applies THAT
// operator.
//
// `readInt()`, `readStr()` AND `print()` ARE ALL GIVEN BY THE ENVIRONMENT,
// NOT BY THE LANGUAGE, and that is said here rather than left for somebody
// to discover. `print` is the Ark virtual machine's own builtin for running a
// file standalone; the two readers are put in the global object by
// `tools/ark/host.cpp`, which is our host - the way a browser puts `prompt`
// there. The standalone machine has no standard input of its own, and the
// real ArkTS way to get something from a person is a UI field or an `@ohos`
// API, neither of which exists without the application framework.
//
// `===` AND NOT `==`. ArkTS inherits JavaScript's loose equality, where
// `1 == "1"` is true - so a program that means "the same" uses the strict
// operator. Both operands here are strings and the two would agree, which is
// exactly why using the loose one would be a habit rather than a decision.
// Our compiler reads the strict one only.
//
// INTEGER DIVISION WITHOUT A LIBRARY CALL. ArkTS divides like TypeScript, so
// `100 / 7` is 14.285714285714286 and a calculator over integers wants 14.
// Taking the remainder off first divides exactly, so the result is the
// integer with no `Math.trunc` and no rounding mode to argue about.
//
// `+` COERCES THE NUMBER INTO THE STRING, which is what the Python file
// beside this one refuses on the same characters, and the reason those two
// are two questions rather than one.
//
// `b === 0` IS WHY THE STRICT OPERATOR MATTERS HERE. With `==`, ArkTS would
// convert before comparing, so `"" == 0` and `"0" == 0` are both true - and
// the divisor check would fire on input that is not zero at all. `===` does
// not convert, which makes this line say what it means.
//
// AND THE CHECK HAPPENS BEFORE THE DIVISION, because dividing by zero here
// gives Infinity rather than an error, and the remainder trick above would
// then produce NaN - an answer that prints and is nonsense.
const a = readInt();
const op = readStr();
const b = readInt();
if (op === "+") {
    print("" + a + " + " + b + " = " + (a + b));
} else if (op === "-") {
    print("" + a + " - " + b + " = " + (a - b));
} else if (op === "*") {
    print("" + a + " * " + b + " = " + (a * b));
} else if (op === "/") {
    if (b === 0) {
        print("cannot divide by zero");
    } else {
        print("" + a + " / " + b + " = " + ((a - a % b) / b));
    }
} else {
    print(op + " is not an operator I know");
}
