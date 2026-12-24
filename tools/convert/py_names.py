# kept: 4
# Names in brackets on the left of `=`, and a loop inside another of
# the same name (audit convert-py-c-18, -19).
lo = 0
hi = 0
[lo, hi] = [3, 9]
(a, b), c = (1, 2), 3
print(lo, hi, a, b, c)
for i in range(2):
    for i in range(3):
        pass
    print("row", i)
