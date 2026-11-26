// A calculator you can actually use, in Swift.
//
// Reads a number, an operator and a number, one per line, and applies THAT
// operator.
//
// THE `!` MARKS ARE REQUIRED AND NEITHER IS DECORATION. `readLine()` returns
// `String?` because standard input can end, and `Int(_:)` returns `Int?`
// because the text may not be a number - so reading a NUMBER unwraps twice
// and reading the OPERATOR unwraps once, which is the difference between the
// first line here and the second. A Swift program that left either out would
// not compile.
//
// WHAT HAPPENS ON BAD INPUT IS NOT WHAT SWIFT DOES. Swift traps on unwrapping
// nil; this lowers to a `scanf` that leaves the value zero. Stated rather
// than discovered.
//
// `print` PUTS A SPACE BETWEEN ITS ARGUMENTS, which is why there are no
// spaces inside the strings here and why the Go file beside this one, whose
// `print` does not, has to write them. The same arguments, two languages,
// two outputs.
//
// WHAT IT CHECKS BEFORE IT DIVIDES. A divisor of zero is a hardware fault on
// the machine side and an exception on the virtual machines - not a wrong
// answer - so it is caught before it happens, which is what the C file beside
// this one has always done. The seven files that could not do this until now
// had no way to ask whether a number is zero: the only comparison the two
// lowered forms had was on TEXT. They compare numbers too now.
let a = Int(readLine()!)!
let op = readLine()!
let b = Int(readLine()!)!
if op == "+" {
    print(a, "+", b, "=", a + b)
} else if op == "-" {
    print(a, "-", b, "=", a - b)
} else if op == "*" {
    print(a, "*", b, "=", a * b)
} else if op == "/" {
    if b == 0 {
        print("cannot divide by zero")
    } else {
        print(a, "/", b, "=", a / b)
    }
} else {
    print(op, "is not an operator I know")
}
