# Operators for a class

A class can say that it has an operator, and write the method the
operator calls. It is new in 0.63.0 ([`decisions.md`](decisions.md),
chapter 124).

```zeno
class Vector is Addable, Subtractable, Multipliable, Negatable {
    x: float
    y: float

    function add(self, other: Vector) -> Vector {
        return Vector(x=self.x + other.x, y=self.y + other.y)
    }

    function subtract(self, other: Vector) -> Vector {
        return Vector(x=self.x - other.x, y=self.y - other.y)
    }

    function multiply(self, by: float) -> Vector {
        return Vector(x=self.x * by, y=self.y * by)
    }

    function negate(self) -> Vector {
        return Vector(x=-self.x, y=-self.y)
    }
}

let a = Vector(x=1.0, y=2.0)
let b = Vector(x=0.5, y=-1.0)
print(a + b * 2.0 - -a)        # Vector(x=3.0, y=2.0)
```

## The fourteen

| The class says it is | It has | Which calls |
|---|---|---|
| `Addable` | `a + b`, `a += b` | `a.add(b)` |
| `Subtractable` | `a - b`, `a -= b` | `a.subtract(b)` |
| `Multipliable` | `a * b`, `a *= b` | `a.multiply(b)` |
| `Divisible` | `a / b`, `a /= b` | `a.divide(b)` |
| `Remainderable` | `a % b`, `a %= b` | `a.remainder(b)` (since 0.71) |
| `BitAndable` | `a & b`, `a &= b` | `a.bit_and(b)` (since 0.75) |
| `BitOrable` | `a \| b`, `a \|= b` | `a.bit_or(b)` (since 0.75) |
| `BitXorable` | `a ^ b`, `a ^= b` | `a.bit_xor(b)` (since 0.75) |
| `Powerable` | `a ** b`, `a **= b` | `a.power(b)` (since 0.78) |
| `LeftShiftable` | `a << n`, `a <<= n` | `a.shift_left(n)` (since 0.78) |
| `RightShiftable` | `a >> n`, `a >>= n` | `a.shift_right(n)` (since 0.78) |
| `Invertible` | `~a` | `a.invert()` (since 0.78) |
| `Negatable` | `-a` | `a.negate()` |
| `Ordered` | `a < b`, `a <= b`, `a > b`, `a >= b` | `a.compare(b) < 0`, and so on |

- **The object is on the left.** What is on the right is whatever the
  method takes, and the operator gives what the method gives: a
  `multiply(self, by: float)` makes `v * 2.0`, and a point's
  `subtract(self, other: Point) -> Vector` makes `p - q` a vector.
  `2.0 * v` and `1.5 + v` are taken since 0.80, as `v * 2.0` and
  `v + 1.5`, where the number is written out, a name or a field (see
  below); any other operator with the object on the right is refused,
  saying to write the object first.
- **`compare` gives an int**: below 0 when `self` comes first, 0 when
  the two are level, above 0 when `self` comes after. One comparison
  of objects at a time: `a < b < c` is refused.
- **`==` and `!=` are what they were**: the fields, one by one.
- **`x += b` is `x = x.add(b)`**, and a call in the place is refused, as
  for any `+=`.

## Why a class says it

A class with a method called `add` that puts an item in a bag must not
find `bag + item` taking it. So nothing kicks in by itself: the class
says on its first line which operators it has, where a reader of the
class sees them, and the checker holds the method to what the operator
needs. A class that says it is `Addable` and has no `add` is told so:

```text
`Vector` says it is `Addable`, and an `Addable` class has `function
add(self, other: Vector) -> Vector`, which `+` calls. Give `Vector`
that function
```

A class that does not say it, and meets `+`, is told how:

```text
`+` does not work between Point and Point. `Point` has it if it says
so: `class Point is Addable`, with `function add(self, other: Point) ->
Point`
```

## How it is built

The checker writes each operator between objects as the call of its
method (`a + b` is `a.add(b)`), checks the program again, and gives it
to the engines. No engine, target or runtime learns anything, so it is
the same under `zeno run`, `--vm`, C, LLVM, `--firmware`,
`--no-collector`, `--minimal`, on a board and in every target language.
A program with no such operator is the same, byte for byte.

## In a generic function

Since 0.64 (decision 125) a generic function uses a class's operators
in its copy for that class, and its copy for numbers adds them. A type
parameter may ask for any of the six, as for `Ordered`:

```zeno
function total[T is Addable](items: list[T], start: take T) -> T {
    var sum = start
    for item in items {
        sum += item
    }
    return sum
}

print(total([Money(cents=250), Money(cents=75)], Money(cents=0)).cents)
print(total([1, 2, 3], 0))
```

A class meets a bound when it says it is it. Every kind of number meets
all six; a quantity meets `Addable`, `Subtractable`, `Negatable` and
`Ordered`; text meets `Addable` and `Ordered`. Given something else, the
call is refused and says what to write:

```text
`Volts` is not `Addable`, which `total` asks of `T`. It is one if it
says so: `class Volts is Addable`, with its `add`, which `+` calls
```

The copy for the class is written as a function of its own, named as
the copy is (`total[Money]`), with each operator written as its method's
call, and the call is made a call of it; a generic that calls such a
copy is written again too. So, as above, no engine learns anything.

## In a generic class

Since 0.68 (decision 129) a method of a generic class uses them too:

```zeno
class Pair[T] {
    a: T
    b: T

    function sum(self) -> T {
        return self.a + self.b
    }
}

let m: Pair[Money] = Pair(a=Money(cents=5), b=Money(cents=7))
print(m.sum().cents, Pair(a=3, b=4).sum())
```

The copy `Pair[Money]` is written as a generic class of its own beside
`Pair`, its operators written as the calls, and every call that builds
one and every type that names one (`let m: Pair[Money]`,
`list[Pair[Money]]`, a field or a parameter) names it. A generic that
holds or builds one is written again too. An object prints as `Pair(...)`
as before.

## `%`

Since 0.71 a class that says it is `Remainderable` has `%`, through its
`remainder` (chapter 132 of [`decisions.md`](decisions.md)): a counter
that goes round, an angle kept within a turn, a time of day.

```zeno
class Ticks is Remainderable, Addable {
    count: int

    function remainder(self, other: Ticks) -> Ticks {
        return Ticks(count=self.count % other.count)
    }

    function add(self, other: Ticks) -> Ticks {
        return Ticks(count=self.count + other.count)
    }
}

let at = (Ticks(count=350) + Ticks(count=25)) % Ticks(count=360)
print(at.count)                # 15
```

`Remainderable` is a bound too: `[T is Remainderable]` takes every kind
of number and a class that says it is. A quantity has no `%`.

## `&`, `|` and `^`

Since 0.75 a class that says it is `BitAndable`, `BitOrable` or
`BitXorable` has `&`, `|` or `^`, through its `bit_and`, `bit_or` or
`bit_xor` (chapter 136 of [`decisions.md`](decisions.md)): a set of
pins, of flags or of permissions, kept as one number.

```zeno
class Pins is BitAndable, BitOrable, BitXorable {
    mask: u16

    function bit_and(self, other: Pins) -> Pins {
        return Pins(mask=self.mask & other.mask)
    }

    function bit_or(self, other: Pins) -> Pins {
        return Pins(mask=self.mask | other.mask)
    }

    function bit_xor(self, other: Pins) -> Pins {
        return Pins(mask=self.mask ^ other.mask)
    }
}

let LED = Pins(mask=0x0001)
let FAN = Pins(mask=0x0004)
var on = LED | FAN
on ^= LED
print(on.mask, (on & FAN).mask)    # 4 4
```

Each is a bound too: `[T is BitOrable]` takes every whole number,
sized ones and `u64` with them, and a class that says it is. A float has
no bits to speak of, and is refused. Before 0.75 a generic function that
used a bit operator, given two sized types such as `u8` and `u16`, was
refused for the second; each copy now keeps its own type.

## `**`, the shifts and `~`

Since 0.78 a class that says it is `Powerable` has `**`, through its
`power`; `LeftShiftable` and `RightShiftable` have `<<` and `>>`,
through `shift_left` and `shift_right`, which take the count; and
`Invertible` has `~` before an object, through `invert` (chapter 139 of
[`decisions.md`](decisions.md)).

```zeno
class Mask is LeftShiftable, Invertible {
    bits: u16

    function shift_left(self, count: int) -> Mask {
        return Mask(bits=u16.wrap(int(self.bits) << count))
    }

    function invert(self) -> Mask {
        return Mask(bits=u16.wrap(~int(self.bits)))
    }
}

let mask = Mask(bits=0x0003) << 4
print(mask.bits, (~mask).bits)    # 48 65487
```

Each is a bound too: `[T is Powerable]` takes every kind of number and
a class that says it is; the shifts and `~` take every whole number and
such a class.

## A number on the left

Since 0.80 `2.0 * v` calls `v.multiply(2.0)` and `1.5 + v` calls
`v.add(1.5)`, when the method takes that number (chapter 141 of
[`decisions.md`](decisions.md)): a number times a thing, or plus it, is
the same either way round. The number is written out, a name or a field,
so that it is still worked out before the object; a call there is
refused, saying to keep it in a `let` first.

```zeno
class Vector is Multipliable {
    x: float
    y: float

    function multiply(self, k: float) -> Vector {
        return Vector(x=self.x * k, y=self.y * k)
    }
}

let v = Vector(x=1.0, y=-2.0)
print((2.0 * v).y)             # -4.0
```

## A number on the left of `-` and `/`

`1.0 - v` is not `v - 1.0`, so since 0.97 the class says what a number
on the left gives, with a method of its own beside the `-` or `/` it
says it has (chapter 159): `1.0 - v` calls `v.subtracted_from(1.0)` and
`8.0 / v` calls `v.divided_into(8.0)`. A class without the method keeps
the object on the left, and the message names the method to write. The
number is plain, as above.

```zeno
class Level is Subtractable {
    db: float

    function subtract(self, other: Level) -> Level {
        return Level(db=self.db - other.db)
    }

    function subtracted_from(self, number: float) -> Level {
        return Level(db=number - self.db)
    }
}

print((100.0 - Level(db=20.0)).db)    # 80.0
```

## A heap of objects

`order.heap()` holds the objects of a class that is `Ordered`, smallest
first by its `compare`, since a generic class takes a class's operators
(0.68). `order.place` and `order.has` search a list of them in order;
`has` asks for an item equal in every field, as `==` does
([`order.md`](order.md)). With no collector the heap of objects is
refused, since `smallest()` gives a look at an item the heap's list
owns. Since 0.72 the heap swaps its items with `items.swap(i, j)`,
which one owner may do.

## Not yet

- An object on the right of `%`, `**` and the bit operators.
- A heap of objects with no collector.
