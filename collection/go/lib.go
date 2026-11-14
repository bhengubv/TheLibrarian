package main

// Add and Table are EXPORTED and helper is not, because Go's visibility is
// its capitalisation and the Collection's shape calls for something a
// dependent cannot see. Lowercase `add` published nothing at all, which made
// this fixture unable to answer the question it was written for - see
// ../README-determinism.md.
func Add(a, b int) int { return helper(a) + b }

func helper(a int) int { return a }

func Table() map[string]int {
	return map[string]int{"one": 1, "two": 2, "three": 3}
}
