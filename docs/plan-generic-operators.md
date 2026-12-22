# Part BB: operators of a class in a generic function

Written on 2026-12-22, after the code was read. Version 0.64.0,
decisions chapter 125, branch `next-0.64.0` on top of `next-0.63.0`.

**Why this part, and why now.** Part BA gave a class its operators and
left two things out that every program of such classes meets next: a
generic function cannot use them (`function total[T](items: list[T])`
refuses `sum + item` for a `Money`), and a class that is `Ordered` cannot
be given for `[T is Ordered]`, the one bound Zeno has had since 58.3. A
library of sums, peaks and bands written once for ints, floats and a
program's own fixed-point or unit classes is what the operators were for.
It is the first row BA left in `missing.md`.

## What was found

Every build runs a generic's lines for every type it is given, except C
and LLVM, which write a copy for each set of types. The interpreter, the
VM and every target language call `Z.add(a, b)` or `ops::binary` on the
values. So `x + x` in `twice[T]` cannot be written as `x.add(x)` in the
generic: the copy for an int would call `add` on an int. Writing it in
each copy, as the checker keeps copies, reaches C and LLVM only.

## Settled

1. **A copy of a generic function that has an operator between objects
   of a class is written as a generic function of its own**, beside its
   generic, named as the copy is (`total[Money]`), with the operators
   written as the calls of the class's methods, and each call of that
   copy made a call of it. The copy for ints stays the generic's own
   lines. *Why:* every engine then runs ordinary code it already knows,
   as BA's do: no runtime, target or engine learns anything, and a
   program with no such copy is the same byte for byte. A name with `[`
   in it is one no program can write, so it meets no name of the
   program's.
2. **A generic that calls such a copy is one too**, so that its own copy
   for the class calls the written one and its copy for ints calls the
   generic. Worked out to the end: a chain of generics is written again
   as far as it reaches a class's operator.
3. **Which copy is known by its generic's place and its types**, not by
   where the generic sits in memory: the program is checked again after
   it is written, and the place stays where memory does not.
4. **`Addable`, `Subtractable`, `Multipliable`, `Divisible` and
   `Negatable` are bounds, as `Ordered` is**, and a class meets one when
   it says it is it. Every kind of number meets all six; a quantity meets
   `Addable`, `Subtractable`, `Negatable` and `Ordered` (a product of two
   is of another unit); text meets `Addable` and `Ordered`. A program
   that declares its own interface of one of the names has its own.
5. **Not in a generic class yet.** A method of a copy of a generic class
   that meets an operator between objects is refused, saying to call the
   method by name, and so is one that calls a written copy. A class would
   have to be written again too, with every type written `Box[Money]`
   made the new class; that is a part of its own.
6. **A bound does not limit the body.** As before 58.3, a generic is
   checked in each copy: `[T is Ordered]` that writes `a - b` works for
   any type that has `-`. The bound moves an error from inside to the
   call, and says what to write.

## Builds and checks

- Run, VM, C, LLVM, `--no-collector` (`--memory`: nothing left),
  `--firmware`, `--minimal`, the 14 target languages, both QEMU boards.
- `tools/targets/edge-generic-operators.zeno`: sums, ranks, bands,
  `+=`, unary `-`, a generic calling a generic, a lambda inside one, for
  a class, ints, floats and text. `edge-generic-operators-modules`: the
  generic in another file.
- `examples/tally`: one set of generic functions for a charging
  station's minutes as ints and its energy as a class.
- `tools/same.py` against 0.63: only the new programs, and the messages
  of a bound that changed.
