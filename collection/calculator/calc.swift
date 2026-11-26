// A calculator you can actually use, in Swift.
//
// Reads two numbers, one per line, and prints all four results.
//
// `Int(readLine()!)!` IS HOW SWIFT READS A NUMBER, and both `!` marks are
// required rather than decoration: `readLine()` returns `String?` because
// standard input can end, and `Int(_:)` returns `Int?` because the text may
// not be a number. A Swift programmer unwraps both.
//
// WHY IT DOES NOT ASK WHICH OPERATOR, where the C, C++ and C# calculators
// beside it do: choosing after reading needs a comparison and a branch, and
// the form this compiles to has neither. A gap in the compiler, written down.
//
// Swift's `print` puts a space between its arguments - its own default
// separator - which is why these lines need no spaces of their own, and what
// tells this row from Go's on the same arguments.
let a = Int(readLine()!)!
let b = Int(readLine()!)!
print(a, "+", b, "=", a + b)
print(a, "-", b, "=", a - b)
print(a, "*", b, "=", a * b)
print(a, "/", b, "=", a / b)
