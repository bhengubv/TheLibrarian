"""One of each construct the change patterns need. See ../README.md.

A leading underscore is as far as Python's visibility goes.
"""

LIMIT = 10


def _helper(a):
    return a


def add(a, b):
    return _helper(a) + b


def scaled(n):
    return n * LIMIT
