# Part BC: `zeno convert` writes a class's operators and a case's test

Written on 2026-12-22, after the code was read. Version 0.65.0,
decisions chapter 126, branch `next-0.65.0` on top of `next-0.64.0`.

**Why this part, and why now.** Parts AY, BA and BB gave Zeno a test
after a pattern (`case n if n > 5`) and a class's operators, in generic
functions too. `zeno convert` still keeps a Python class with `__add__`
or `__lt__` as Python ("a method that Python calls by itself, which Zeno
has no match for") and a `match` with `case 1 | 2 if busy:` as Python
("a `case` with an `if`"). Both are now things Zeno has words for, and a
converter is where a program written in Python meets them first. Only
the converter changes; no engine, checker rule or runtime does, so a
program written in Zeno is the same byte for byte.

## Settled

1. **`__add__`, `__sub__`, `__mul__`, `__truediv__` and `__neg__`
   become `add`, `subtract`, `multiply`, `divide` and `negate`**, and
   the class says it is `Addable`, `Subtractable`, `Multipliable`,
   `Divisible` and `Negatable` on its first line. `a + b` between its
   objects is written `a + b`, and the type of `other` is worked out
   from what `+` is given, as a call's is. *Why these five:* each means
   in Python what its word means in Zeno (124): the object on the left,
   one value on the right, a value given back.
2. **`__lt__` becomes `before`, and a `compare` written from it**: `-1`
   when `self.before(other)`, `1` when `other.before(self)`, else `0`.
   *Why:* Python's `a > b` with only `__lt__` asks `b.__lt__(a)`, which
   is what `compare` gives `>`. A class with `__le__`, `__gt__`, `__ge__`
   or `__eq__` too is kept: its own answers could differ from those
   `compare` gives, and `==` in Zeno compares the fields.
3. **Kept, as before:** `__radd__` and the other right-hand ones (Zeno
   calls the method of the object on the left), `__iadd__` and the
   other in-place ones, `__floordiv__`, `__mod__`, `__pow__` and the
   bit operators (Zeno's classes have none), `__lt__` whose `other` is
   not of the class, and a class that has its own `add`, `before` or
   `compare` beside the one it would get.
4. **`case 1 | 2 if busy:` becomes `case 1, 2 if busy {`**, and `case _
   if busy:` becomes `case _ if busy {`, which, unlike `case _:`, lets
   the cases after it be tried. The test is written as any `if`'s is.
   A case that takes a name (`case n if n > 5:`) is still kept: Python
   keeps `n` after the `match`, and Zeno's ends with the case.

## Builds and checks

- `tools/convert.py` on `tools/convert/operators.py` (a vector, money
  with `__lt__`, sorting with `sorted`) and `matching.py` (guards), each
  printing what Python prints; the converter's own tests for each rule
  and each refusal; every program of `tools/convert` as before.
- The written Zeno checked by Zeno's checker in the tests, and run in
  `zeno run`, the VM, a C build and LLVM. A build with no collector is
  no promise of the converter's (`sorted_objects` keeps what its list
  gives it), as before.
