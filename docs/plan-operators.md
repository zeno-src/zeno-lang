# Part BA: operators for a class

Written on 2026-12-22, after the code was read. Version 0.63.0,
decisions chapter 124, branch `next-0.63.0` on top of `next-0.62.0`.

**Why this part, and why now.** The README promises operators for a
class for numeric work, and `missing.md` recommends them "as an
interface the class says it is: `class Vector is Addable`". Chapter 58.3
held `class X is Ordered` back until a class could say what `<` means
for its objects. A program of vectors, money, complex numbers, versions
or fixed-point readings writes `a.add(b.multiply(2.0))` where it means
`a + b * 2.0`, and `old.compare(new) < 0` where it means `old < new`.
It needs no runtime function and no engine learns anything: the checker
writes each operator as the call of the method it stands for, as it
writes a `const` in a `case` (117) or `xs.copy()` (92.4).

## Settled

1. **A class says it has an operator, and writes its method.**
   `class Vector is Addable` with `function add(self, other: Vector) ->
   Vector` has `+`. Six words, each the operator it gives and the method
   it calls: `Addable` `+` `add`, `Subtractable` `-` `subtract`,
   `Multipliable` `*` `multiply`, `Divisible` `/` `divide`, `Negatable`
   `-a` `negate`, `Ordered` `<`, `<=`, `>`, `>=` `compare`. *Why say it:*
   a class with a method called `add` that puts an item in a bag must
   not find `bag + item` taking it; nothing kicks in by itself, and a
   reader of the class line sees every operator it has. *Why these
   names:* `Addable` is the one `missing.md` wrote, and `Ordered` the one
   58.3 kept for this; the rest are said the same way.
2. **The object is on the left**, and the right is whatever the method
   takes: `v * 2.0` calls `multiply(self, by: float)`, and gives what
   the method gives (`Point - Point` may be a `Vector`). `2.0 * v` is
   refused, saying to write the object first.
3. **`compare` gives an int**: below 0, 0 or above 0. `a < b` is
   `a.compare(b) < 0`, and so on. `==` and `!=` stay what they are, the
   fields compared one by one. One comparison of objects at a time: `a
   < b < c` is refused, since `b` would be worked out twice.
4. **`x += b` is `x = x.add(b)`**, and `-=`, `*=`, `/=` the same; a call
   in the place is refused as for any `+=`.
5. **Not in a generic yet.** A generic is checked once for each type it
   is given and written once; an operator of a class there, and a class
   given for `[T is Ordered]`, are refused in words that say so.
6. **No engine learns anything.** The checker writes the calls, checks
   the program again, and every engine, build and target runs methods.

## Tests

- `tools/targets/edge-operators.zeno` and `edge-operators-modules` in
  every engine, build and language that is installed.
- Checker tests: each refusal.
- `tools/board.py`: the new programs on QEMU's two boards.
- An example: fixed-point readings that add and compare.

## Left for later

An operator in a generic, and a class given for `[T is Ordered]`; `%`,
`**` and the bit operators; an object on the right.
