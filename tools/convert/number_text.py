# kept: 0
# int and float of a text by Python's rule for _ (audit convert-py-c-27).
def ok(s):
    try:
        int(s)
        return "number"
    except ValueError:
        return "text"
print(ok("12_"), ok("__7"), ok("1_000"), int("1_000") + 1, float("1_0.5"))
