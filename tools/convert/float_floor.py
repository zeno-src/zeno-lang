# kept: 0
# Python's // and % of floats, from the exact remainder (decisions 156.17; audit convert-py-c-21).
def cells(width, w):
    return int(width // w)
print(cells(1.0, 0.1), 1.0 % 0.1)
for a, b in [(7.5, 2.0), (-7.5, 2.0), (7.5, -2.0), (-7.5, -2.0), (5.0, 3.0), (0.0, -2.0), (1e300, 1e-300), (6.0, 2.0), (-6.0, 2.0)]:
    print(a // b, a % b)
x = 10.5
x %= 4
print(x)
