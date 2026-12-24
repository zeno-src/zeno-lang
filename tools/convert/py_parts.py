# kept: 0
# A part from the end, and one whose end is before its start (audit
# convert-py-c-23, -24).
def last(xs, k):
    return xs[-k:]
def mid(s, a, b):
    return s[a:b]
print(last([1, 2, 3], 2), last([1, 2, 3], 5))
print("[" + mid("hello", 3, 2) + "]", mid("hello", -4, -1))
