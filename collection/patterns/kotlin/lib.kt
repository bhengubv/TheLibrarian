package patterns

const val LIMIT: Int = 10

private fun helper(a: Int): Int = a

fun add(a: Int, b: Int): Int = helper(a) + b

fun scaled(n: Int): Int = n * LIMIT
