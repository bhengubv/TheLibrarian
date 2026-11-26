# A basic arithmetic calculator, in Python.
#
# `//` AND NOT `/`, because Python's `/` is true division and 7/5 is 1.4. The
# gate wants 1, and saying so in Python's own idiom is the point: ten real
# programs in ten languages, not one program spelled ten ways.
#
# `str()` around each result, because Python refuses to add a number to a
# string - the opposite of what ArkTS does with the same characters, which is
# what makes these two separate questions rather than one.
print("librarian calculator")
print("7 + 5 = " + str(7 + 5))
print("7 - 5 = " + str(7 - 5))
print("7 * 5 = " + str(7 * 5))
print("7 / 5 = " + str(7 // 5))
