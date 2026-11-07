package collection

fun add(a: Int, b: Int): Int = helper(a) + b

private fun helper(a: Int): Int = a

fun table(): Map<String, Int> = mapOf("one" to 1, "two" to 2, "three" to 3)
