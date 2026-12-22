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

## The six

| The class says it is | It has | Which calls |
|---|---|---|
| `Addable` | `a + b`, `a += b` | `a.add(b)` |
| `Subtractable` | `a - b`, `a -= b` | `a.subtract(b)` |
| `Multipliable` | `a * b`, `a *= b` | `a.multiply(b)` |
| `Divisible` | `a / b`, `a /= b` | `a.divide(b)` |
| `Negatable` | `-a` | `a.negate()` |
| `Ordered` | `a < b`, `a <= b`, `a > b`, `a >= b` | `a.compare(b) < 0`, and so on |

- **The object is on the left.** What is on the right is whatever the
  method takes, and the operator gives what the method gives: a
  `multiply(self, by: float)` makes `v * 2.0`, and a point's
  `subtract(self, other: Point) -> Vector` makes `p - q` a vector.
  `2.0 * v` is refused, saying to write the object first.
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

## Not yet

- **In a generic.** A generic is checked once for every type it is
  given, and written once: `x + x` in `function twice[T]` cannot be
  `x.add(x)` for a `Vector` and `x + x` for an int. It is refused there,
  and a class that is `Ordered` cannot be given for `[T is Ordered]`.
- `%`, `**` and the bit operators; an object on the right.
