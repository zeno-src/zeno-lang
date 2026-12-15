# kept: 1
# A charger's states with Python's `match`: written values become Zeno's
# `match`, a capture keeps the function as Python.


def limit(mode):
    match mode:
        case 0 | 1:
            return 500
        case 2:
            return 1500
        case 3:
            return 3000
        case _:
            return 0


def name(word):
    text = "rest"
    match word:
        case "cc":
            text = "constant current"
        case "cv":
            text = "constant voltage"
    return text


def told(value):
    match value:
        case [a, b]:
            return a + b
        case _:
            return -1


total = 0
for mode in range(5):
    total += limit(mode)
    print(mode, limit(mode))
print(name("cc") + ", " + name("cv") + ", " + name("x"))
print("total", total, told([2, 3]), told(4))
