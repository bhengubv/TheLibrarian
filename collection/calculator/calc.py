# A calculator you can actually use, in Python.
#
# Reads a number, an operator and a number, one per line, and applies THAT
# operator.
#
# `int(input())` AND `input()` ALONE, which is the whole difference between
# reading a number and reading a word in Python: `input()` gives a line and
# `int()` makes it a number. Neither is a statement of its own - Python has no
# reading instruction, it has builtins - so this compiles to the same two
# calls the interpreter would make.
#
# BOTH OF PYTHON'S BLOCK FORMS ARE HERE, and that is the point of the shape
# below. The first three branches take a body on the same line as the colon;
# the division branch cannot, because `if op == "/": if b == 0: ...` is a
# syntax error in Python - a compound statement needs a block. So it is
# indented, and our lexer now counts columns and emits the INDENT and DEDENT
# that no other language in this tree has.
#
# `//` AND NOT `/`, and the printed line says `//` for the same reason it
# computes with it: Python's `/` is true division, so `100 / 7` is
# 14.285714285714286 and a calculator over integers wants 14. Our compiler
# refuses a bare `/` by name rather than truncating it quietly. So asking this
# one for `/` gets you `//` in the answer, which is the operator it used.
#
# `+` DOES NOT COERCE, which is why `str(...)` is written round every number
# here and nowhere in the ArkTS file beside this one. That pair is the
# sharpest contrast in the ten: the same characters, a string there and a
# TypeError here.
#
# WHAT IT CHECKS BEFORE IT DIVIDES. `100 // 0` is ZeroDivisionError - not a
# wrong answer somebody could read - so it is caught first, which is what the
# C file beside this one has always done. Until the two lowered forms could
# compare numbers, the seven non-C files had no way to ask this at all.
a = int(input())
op = input()
b = int(input())
if op == "+": print(str(a) + " + " + str(b) + " = " + str(a + b))
elif op == "-": print(str(a) + " - " + str(b) + " = " + str(a - b))
elif op == "*": print(str(a) + " * " + str(b) + " = " + str(a * b))
elif op == "/":
    if b == 0: print("cannot divide by zero")
    else: print(str(a) + " // " + str(b) + " = " + str(a // b))
else: print(op + " is not an operator I know")
