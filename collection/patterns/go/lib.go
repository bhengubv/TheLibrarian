package patterns

const Limit int = 10

func helper(a int) int {
	return a
}

func Add(a int, b int) int {
	return helper(a) + b
}

func Scaled(n int) int {
	return n * Limit
}
