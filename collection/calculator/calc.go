// A basic arithmetic calculator, in Go.
//
// THE BUILTIN `print`, not `fmt.Println`, because this program is compiled by
// our own Go front end and nothing here resolves an import of the standard
// library yet.
//
// AND IT ENDS THE LINE. Our front end builds the format from the argument
// types and appends the newline, which real Go's builtin `print` does not do -
// `println` is the one that does. That is a divergence in this subset and it
// is written down rather than worked around, because a program carrying its
// own "\n" would print a blank line between every answer here.
//
// No separator between the arguments: Go's `print` writes them touching, which
// is exactly what tells this row from Swift's on the same two arguments.
package main

func main() {
	print("librarian calculator")
	print("7 + 5 = ", 7+5)
	print("7 - 5 = ", 7-5)
	print("7 * 5 = ", 7*5)
	print("7 / 5 = ", 7/5)
}
