// A calculator you can actually use, in Kotlin.
//
// Reads a number, an operator and a number, one per line, and applies THAT
// operator.
//
// `!!` IS NOT DECORATION. `readLine()` returns `String?` because standard
// input can end, and Kotlin will not let you call anything on it until you
// have said what should happen when it is null - `!!` says "throw". What
// comes back is a `String`, so reading the OPERATOR stops there and reading a
// NUMBER adds `.toInt()`.
//
// `op == "+"` AND NOT `op.equals("+")`, AND THE JAVA FILE BESIDE THIS ONE IS
// THE OTHER WAY ROUND. Kotlin's `==` calls `equals`; Java's compares
// references, so the same two characters are correct here and a bug there.
// Those two files end in the same bytecode through the same encoder, which
// makes this the sharpest difference the pair has.
//
// NO CLASS AND NO `String[] args`. A Kotlin program's entry point is a
// top-level function, and the class the JVM requires is named after the FILE
// - which is why the compiler is told the name rather than reading one.
//
// `op == "+"` AND `b == 0` ARE THE SAME OPERATOR IN KOTLIN and two different
// instructions underneath: comparing text on the JVM is a call to
// `String.equals` and comparing ints is `if_icmpeq`, which reads them off the
// stack. One spelling, two encodings, and the compiler works out which from
// what it is given.
//
// THE CHECK HAPPENS BEFORE THE DIVISION, because the JVM's `idiv` throws on a
// zero divisor rather than returning a wrong answer somebody could read.
fun main() {
    val a = readLine()!!.toInt()
    val op = readLine()!!
    val b = readLine()!!.toInt()
    if (op == "+") {
        println("" + a + " + " + b + " = " + (a + b))
    } else if (op == "-") {
        println("" + a + " - " + b + " = " + (a - b))
    } else if (op == "*") {
        println("" + a + " * " + b + " = " + (a * b))
    } else if (op == "/") {
        if (b == 0) {
            println("cannot divide by zero")
        } else {
            println("" + a + " / " + b + " = " + (a / b))
        }
    } else {
        println(op + " is not an operator I know")
    }
}
