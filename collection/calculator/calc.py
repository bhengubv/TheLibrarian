# A calculator you can actually use, in Python.
#
# Reads two numbers, one per line, and prints all four results.
#
# WHY IT DOES NOT ASK FOR AN OPERATOR, where the C, C++ and C# calculators
# beside it do: choosing between `+` and `*` after reading one needs
# comparison and a branch, and the stack form this compiles to has neither -
# it says so itself, "no blocks and no jumps". So this reads what you give it
# and answers every way, which is a real calculator and not the whole one.
# That is a gap in the compiler, written down rather than papered over.
#
# `//` AND NOT `/`, because Python's `/` is true division and returns a float,
# which this form has no room for. Saying so in Python's own idiom is the
# point.
#
# A ZERO SECOND NUMBER WILL RAISE, and there is no guard because a guard is a
# branch. Python's own message is better than nothing, and nothing is the
# alternative here.
a = int(input())
b = int(input())
print(str(a) + " + " + str(b) + " = " + str(a + b))
print(str(a) + " - " + str(b) + " = " + str(a - b))
print(str(a) + " * " + str(b) + " = " + str(a * b))
print(str(a) + " // " + str(b) + " = " + str(a // b))
