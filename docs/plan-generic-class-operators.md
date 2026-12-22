# Part BF: operators of a class in a generic class

Written on 2026-12-22, after the code was read. Version 0.68.0,
decisions chapter 129, branch `next-0.68.0` on top of `next-0.67.0`.

**Why this part, and why now.** Part BB (125) let a generic function use
a class's operators, and refused them in a method of a generic class
(125.4). A `Pair[T]`, a `Range[T]` or a `Ledger[T]` whose methods add or
compare their items is the same program as a generic function that
does; Paartha asked for it on 2026-12-22 after BE.

## What was found

As for a generic function, every build but C and LLVM runs a generic
class's own methods for every type. A copy of a class is named in more
places than a copy of a function is called: by a call that builds an
object (`Pair(a=x, b=y)`), and by every type that names it (`let m:
Pair[Money]`, `list[Pair[Money]]`, a field, a parameter, what a function
gives), in the program's own code and inside other copies.

## Settled

1. **A copy of a generic class that has an operator between objects of
   a class is written as a generic class of its own**, beside its
   generic, named as the copy is (`Pair[Money]`), its methods' operators
   written as the calls (125.2). A name with `[` is one no program can
   write, and an object prints as it did, `Pair(...)`, since a printed
   name stops at `[` already.
2. **Every place that names the copy names it.** The checker notes each
   call that builds an object of a copy, and each type written in a
   `let`, a parameter, what a function gives or a field that names one,
   with the copy it is written in, if any; the place is the name's own,
   which the parser keeps. `Pair[Money]` becomes `Pair[Money][Money]`,
   the generic of its own given the same types.
3. **What names such a copy is written again too**: a generic function
   that builds one or takes one, and a generic class with a field of
   one, as in 125.2, to the end of the chain.
4. **`zeno repl`** declares such a class with the entry that asks for
   it, as it does a function written for a copy (125.5).

## Builds and checks

- `tools/targets/edge-generic-class-operators.zeno` (`+`, `-`, `>` in a
  generic class, a method whose types name the copy itself, a class that
  holds a list of copies, a generic function that builds one, ints
  beside) and `edge-generic-class-operators-modules` (the generic class
  in another file, named both ways) in every engine and build, the 14
  targets and both QEMU boards; C tests hold them to the interpreter.
- `tools/same.py` against 0.67: only the new programs.
