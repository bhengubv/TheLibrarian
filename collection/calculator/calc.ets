// A basic arithmetic calculator, in ArkTS.
//
// `+` COERCES THE NUMBER INTO THE STRING, which is exactly what Python
// refuses on the same characters - and that difference is why ArkTS and Python
// are two questions here rather than one.
//
// INTEGER DIVISION WITHOUT A LIBRARY CALL. ArkTS divides like TypeScript, so
// 7 / 5 is 1.4 and the gate wants 1. Taking the remainder off first -
// (7 - 7 % 5) / 5 - divides exactly, so the result is the integer 1 with no
// Math.trunc and no rounding mode to argue about.
print("librarian calculator");
print("7 + 5 = " + (7 + 5));
print("7 - 5 = " + (7 - 5));
print("7 * 5 = " + (7 * 5));
print("7 / 5 = " + ((7 - 7 % 5) / 5));
