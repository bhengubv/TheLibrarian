// A calculator you can actually use, in Go.
//
// Reads a number, an operator and a number, and applies THAT operator.
//
// `var` THEN `fmt.Scan`, WITH NO INITIALISER, because Go gives every variable
// its zero value - 0 for an `int` and the empty string for a `string` - and
// `fmt.Scan` writes THROUGH A POINTER, which is why the `&` is required. What
// it reads follows the variable's type, which is what `fmt.Scan` itself does:
// it looks at what it was handed.
//
// `print` HAS NO SEPARATOR, which is why the spaces are written into the
// strings here and why the Swift file beside this one, whose `print` puts a
// space between its arguments, has none. The same arguments, two languages,
// two outputs - and that is what makes these two separate questions rather
// than one encoder under two names.
//
// ONE DIFFERENCE FROM REAL GO, RECORDED: Go's builtin `print` writes to
// standard error and does not end the line. This lowers to the C library's
// `printf` with a newline, because an object this tree hands to its own
// linker has no Go runtime behind it.
//
// `==` COMPARES BOTH KINDS HERE, and that is worth saying about Go in
// particular: Go refuses `+` between a string and a number - the Java file
// beside this one joins them on the same characters - and yet comparing two
// strings, or two numbers, is the ordinary operator. The strictness is about
// CONVERSION, not operators.
//
// WHAT IT CHECKS BEFORE IT DIVIDES. A divisor of zero is a hardware fault on
// the machine side and an exception on the virtual machines - not a wrong
// answer - so it is caught before it happens, which is what the C file beside
// this one has always done. The seven files that could not do this until now
// had no way to ask whether a number is zero: the only comparison the two
// lowered forms had was on TEXT. They compare numbers too now.
package main

import "fmt"

func main() {
	var a int
	fmt.Scan(&a)
	var op string
	fmt.Scan(&op)
	var b int
	fmt.Scan(&b)
	if op == "+" {
		print(a, " + ", b, " = ", a+b)
	} else if op == "-" {
		print(a, " - ", b, " = ", a-b)
	} else if op == "*" {
		print(a, " * ", b, " = ", a*b)
	} else if op == "/" {
		if b == 0 {
			print("cannot divide by zero")
		} else {
			print(a, " / ", b, " = ", a/b)
		}
	} else {
		print(op, " is not an operator I know")
	}
}
