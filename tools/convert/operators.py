# kept: 0
# Classes whose operators Python calls by themselves: written as the
# methods of a class that says it has them.


class Vector:
    def __init__(self, x, y):
        self.x = x
        self.y = y

    def __add__(self, other):
        return Vector(self.x + other.x, self.y + other.y)

    def __sub__(self, other):
        return Vector(self.x - other.x, self.y - other.y)

    def __mul__(self, k):
        return Vector(self.x * k, self.y * k)

    def __truediv__(self, k):
        return Vector(self.x / k, self.y / k)

    def __neg__(self):
        return Vector(-self.x, -self.y)

    def text(self):
        return f"({self.x:.1f}, {self.y:.1f})"


class Money:
    def __init__(self, cents):
        self.cents = cents

    def __add__(self, other):
        return Money(self.cents + other.cents)

    def __lt__(self, other):
        return self.cents < other.cents

    def __mod__(self, other):
        return Money(self.cents % other.cents)


class Flags:
    def __init__(self, bits):
        self.bits = bits

    def __and__(self, other):
        return Flags(self.bits & other.bits)

    def __or__(self, other):
        return Flags(self.bits | other.bits)

    def __xor__(self, other):
        return Flags(self.bits ^ other.bits)


class Bits:
    def __init__(self, value):
        self.value = value

    def __lshift__(self, count):
        return Bits(self.value << count)

    def __rshift__(self, count):
        return Bits(self.value >> count)

    def __invert__(self):
        return Bits(~self.value)

    def __pow__(self, other):
        return Bits(self.value ** other.value)


a = Vector(1.0, 2.0)
b = Vector(0.5, -1.0)
print((a + b).text(), (a - b).text(), (a * 3.0).text(), (a / 2.0).text(), (-a).text())
c = a
c += b
print(c.text(), a.text())
pay = [Money(250), Money(1000), Money(75)]
total = Money(0)
for m in pay:
    total = total + m
print(total.cents)
print((total % Money(100)).cents)
print(pay[0] < pay[1], pay[1] > pay[2], pay[0] < pay[2])
first = sorted(pay)
print([m.cents for m in first])


def band(n, busy):
    match n:
        case 0 | 1 if busy:
            return "low and busy"
        case 0 | 1:
            return "low"
        case _ if n > 100:
            return "high"
        case 5:
            return "five"
        case _:
            return "other"


for n in [0, 1, 5, 200, 7]:
    print(n, band(n, n == 1))


ready = Flags(1) | Flags(4)
print(ready.bits, (ready & Flags(5)).bits, (ready ^ Flags(1)).bits)
bits = Bits(3)
print((bits << 4).value, (bits >> 1).value, (~bits).value, (bits ** Bits(3)).value)
