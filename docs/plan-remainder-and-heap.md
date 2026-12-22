# Part BI: `%` for a class, and a heap of objects

Written on 2026-12-23, after the code was read. Version 0.71.0,
decisions chapter 132, branch `next-0.71.0` on top of `next-0.70.0`.

**Why this part, and why now.** Chapter 124 gave a class six operators
and left `%`; `operators.md` and `missing.md` list it. A counter that
goes round, an angle kept within a turn and a time of day are what `%`
is for, and a class that holds one (`Ticks`, `Angle`) wants it as much
as `+`. It is one row more in the checker's table of operators. While
reading `order.md` for the bounds, its "not yet" said a heap cannot
hold objects because a class cannot be `Ordered`; since 0.63 one can,
and since 0.68 a generic class calls its `compare`. The heap was tried:
it holds objects with a collector, and that is written down and tested.

## Settled

1. **`class Ticks is Remainderable` has `%` and `%=`, through its
   `remainder`.** *Why the names:* each operator's method is the word
   for what it gives (`add`, `subtract`, `multiply`, `divide`), and what
   `%` gives is the remainder; the name a class says is that word made
   an adjective, as `Divisible` and `Multipliable` are. Rust's trait is
   `Rem` and its method `rem`, the same word. Not `Modular` or `mod`:
   Zeno's `%` takes the sign of the right side, which some languages call
   the modulo and others not, and the remainder is what Zeno's own
   docs call it.
2. **`Remainderable` is a bound**, met by every kind of number and a
   class that says it. A quantity has no `%` (43), so it does not meet
   it, and text does not.
3. **The Python converter writes `__mod__` as `remainder`**, as it
   writes `__truediv__` as `divide` (126.1).
4. **A heap of objects is written down, not built**: it already works
   with a collector. With no collector it stays refused, since the heap
   swaps items its list owns, and swapping two items a list owns is
   itself left (57). The comments of `library/order.zeno` and
   `order.md` say so.
5. **`order.has` on objects asks for an item equal in every field**, as
   `==` does (the fields, one by one, as `operators.md` says), and
   `place` goes by the order alone. *Why not change `has` to go by
   `compare`:* it has used `==` for every type since chapter 90, and a
   float that is not a number would then be found.
6. **Not now:** `**` and the bit operators of a class; an object on the
   right of an operator.

## Builds and checks

- `tools/targets/edge-class-remainder.zeno` (`%` and `%=` of a class,
  in a generic function for a class, an `int` and a `float`, in a
  generic class) in every engine and build, with no collector too, in
  the 14 targets and on both QEMU boards.
- `tools/targets/edge-order-objects.zeno` (a heap of `Job`s, `place`
  and `has` on a list of them) in every engine and build with a
  collector and in the 14 targets.
- Checker tests of the bound and its messages; `tools/convert/operators.py`
  with a `__mod__`.
- `tools/same.py` against 0.70: only `edge-class-remainder` differs.
