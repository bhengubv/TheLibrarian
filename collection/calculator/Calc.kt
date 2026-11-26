// A basic arithmetic calculator, in Kotlin.
//
// NO CLASS DECLARED HERE. Kotlin puts top-level functions in a class the
// compiler names after the file, and our front end takes that name from the
// output path - so the gate asks for `CalcK.class` and the JVM is handed a
// class called CalcK. The two JVM rows need two names: one output deleting the
// other's reads as "reported success and wrote nothing" about a compiler that
// had just written it.
//
// NO `val` DECLARATIONS, for the same reason the Java calculator has no local
// variables: `=` is not in this subset yet. A gap, recorded here.
//
// Kotlin's `/` on two Ints is integer division, so 7 / 5 is 1 without saying
// anything further - unlike Python and ArkTS beside it, which both need to ask
// for the integer explicitly.
fun main() {
    println("librarian calculator")
    println("7 + 5 = " + (7 + 5))
    println("7 - 5 = " + (7 - 5))
    println("7 * 5 = " + (7 * 5))
    println("7 / 5 = " + (7 / 5))
}
