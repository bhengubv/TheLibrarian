"""The library half. A leading underscore is as far as visibility goes."""

TABLE = {"one": 1, "two": 2, "three": 3}


def add(a, b):
    return _helper(a) + b


def _helper(a):
    return a
