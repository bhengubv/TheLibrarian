package main

func add(a, b int) int { return helper(a) + b }

func helper(a int) int { return a }

func table() map[string]int {
	return map[string]int{"one": 1, "two": 2, "three": 3}
}
