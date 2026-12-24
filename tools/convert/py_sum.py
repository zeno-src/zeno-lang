# kept: 0
# `sum` of floats as Python 3.12 and later work it out (audit convert-py-c-20).
prices = [0.1, 0.2, 0.3]
print(sum(prices))
big = [1e16, 1.0, -1e16]
print(sum(big))
print(sum([float("inf"), 1.0]))
print(sum([1.5, 2.5]))
