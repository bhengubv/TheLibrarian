// A calculator you can actually use, in Go.
//
// Reads two numbers, one per line, and prints all four results.
//
// `fmt.Scan(&a)` IS HOW GO READS A NUMBER, and the `&` is not decoration:
// `Scan` writes through a pointer, exactly as C's `scanf` does - which is
// what this lowers to. The `import "fmt"` is required for the same reason it
// is required in Go: a file calling `fmt.Scan` without it does not compile
// there, so one that leaves it out does not compile here either.
//
// `var a int` AND NO INITIALISER, because Go's zero value is 0 and that is
// what the variable holds until `Scan` writes it.
//
// THE BUILTIN `print` for output, not `fmt.Println`, because nothing here
// resolves a function out of the standard library - `fmt.Scan` is recognised
// by name and lowered. Our `print` ends the line, which real Go's builtin
// does not; that divergence is recorded rather than worked around.
//
// No separator between its arguments: Go's `print` writes them touching,
// which is what tells this row from Swift's on the same arguments.
package main

import "fmt"

func main() {
	var a int
	var b int
	fmt.Scan(&a)
	fmt.Scan(&b)
	print(a, " + ", b, " = ", a+b)
	print(a, " - ", b, " = ", a-b)
	print(a, " * ", b, " = ", a*b)
	print(a, " / ", b, " = ", a/b)
}
