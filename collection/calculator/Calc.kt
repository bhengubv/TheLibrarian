// A calculator you can actually use, in Kotlin.
//
// Reads two numbers, one per line, and prints all four results.
//
// `readLine()!!.toInt()` IS HOW KOTLIN READS A NUMBER, and the `!!` is not
// decoration: `readLine()` returns `String?` because standard input can end,
// and Kotlin will not let you call `toInt` on it until you have said what
// should happen if it is null. `!!` says "throw", which is the choice a short
// program makes.
//
// NO CLASS DECLARED HERE. Kotlin puts top-level functions in a class the
// compiler names after the file, and ours takes that name from the output
// path - so the gate asks for `CalcK.class` and the JVM is handed a class
// called CalcK. The two JVM rows need two names: one output deleting the
// other's reads as "reported success and wrote nothing" about a compiler that
// had just written it.
//
// Kotlin's `/` on two Ints is integer division, like Java's, so 7 / 5 is 1
// without saying anything further - unlike Python beside it, which has to ask
// for the integer explicitly.
fun main() {
    val a = readLine()!!.toInt()
    val b = readLine()!!.toInt()
    println("" + a + " + " + b + " = " + (a + b))
    println("" + a + " - " + b + " = " + (a - b))
    println("" + a + " * " + b + " = " + (a * b))
    println("" + a + " / " + b + " = " + (a / b))
}
