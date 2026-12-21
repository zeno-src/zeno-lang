# Part AX: an enum as a field of a packed class

Written on 2026-12-21, after the code was read. Version 0.60.0,
decisions chapter 121, branch `next-0.60.0` on top of `next-0.59.0`.

**Why this part, and why now.** A field of a register or a frame is
very often a code with a name for each value: the mode bits of a
control register, the state of a charger, the function code of a
Modbus request, a CAN signal's value table. Zeno has the names (an
enum whose cases stand for numbers, chapter 35) and the bits (a packed
class, chapter 72), but not the two together: a packed class refuses an
enum, so a program keeps `mode: u2` and writes `Mode(frame.mode)` and
`u2(int(Fast))` at every read and every write, and a number no case
stands for passes in silence until something far away goes wrong. It
is the row left for later in 72.8, in [`packed.md`](packed.md), in
120.11 and in [`missing.md`](missing.md) ("the layout of an object"),
and now that a float is a field (0.59) it is the one kind of value a
data sheet draws in a frame that a packed class still refuses. It
needs no board, no new function in any runtime and no change of what
any program means today: the made code of a packed class (72.6) does
the whole of it, with `int(case)` and `Mode(n)`, which every engine
and target already has.

## Settled

1. **The size is said at the field, with `as`**: `mode: Mode as u2`.
   *Why at the field and not on the enum:* the class alone says its
   bytes, as it does for every other field (a packed class is not
   generic for the same reason, 72.4); a data sheet draws the width
   beside the field; and one table of values can lie in two bits of a
   register and in a whole byte of a frame. *Why it must be said:*
   padding is never guessed, and a case added to the enum must not
   move the bits of every field after it. *Why `as`:* it is a word
   already, read as "Mode, kept as a u2", and no new word is reserved.
2. **The width is a whole type of a size, `u1` to `u32`, `i8`, `i16`,
   `i32`**, and every case's number fits in it, or the case is named
   in the message with its number and the range. Not `u64`: a case's
   number is an `int` written in the program, and no case can need
   more than 32 bits of a register. A signed width for a table with
   negative numbers (`Low = -40`).
3. **Only an enum whose cases stand for numbers**, every case, as 35.1
   asks; so no case carries values and the enum is not generic. An
   enum with no numbers is refused, saying to give each case the
   number the data sheet gives it.
4. **Bytes that hold a number no case stands for are not an object of
   the class.** `X.from_bytes` gives `none` for them (also with `at =`),
   `x.set_bytes` gives `false` and changes nothing, and `X.from_number`
   of a class with an enum field, or with a class inside that has one,
   gives `X or none`. *Why:* a byte that came over a wire can be
   anything, which is why `Reply(n)` is a `Reply or none` (35.3), and
   `none` is already what `from_bytes` says for "these bytes are not
   an `X`". *Why `from_number` is `X or none` even when the cases fill
   every pattern of the bits:* its type is then read off the class, not
   counted from the cases, and stays the same when a case is taken
   out. A class with no enum field is given what it was given.
5. **Writing cannot fail**: `bytes()` and `number()` put `int(case)`
   into the field's bits, and every number fits, checked when the
   program is.
6. **A default may be a case written out**: `mode: Mode as u2 = Off`
   or `= Mode.Off`, as a number is the default of a number.
7. **`as` anywhere else is refused**, each in words of its own: on a
   field of a class that is not packed, on a field of an enum's case,
   on a field that is not an enum (a `u8`'s size is its type).
8. **No engine learns anything.** The made code reads a field with
   `Mode(u2.wrap(bits))` and a test for `none`, and writes it with
   `int(x.mode)`, so it is the same under `zeno run`, `--vm`, C, LLVM,
   `--firmware`, `--no-collector`, `--minimal`, on a board and in
   every target. A program with no enum field is the same byte for
   byte.
9. `zeno format` keeps `as u2` where it is written.

## Tests

- `tools/targets/edge-packed-enum.zeno` in every engine, build and
  language that is installed: an enum of two bits in a register, both
  orders, a signed table, an enum of another file, a number no case
  stands for read from bytes, from a number and set into an object, a
  class inside that has an enum field, a default case.
- Checker tests: each refusal, at its line and column.
- `tools/board.py`: the new programs on QEMU's two boards.
- An example: a battery charger's status and control registers.

## Left for later

A case that stands for every number the others do not (`Other`), so
that a reader may keep an unknown code; an enum of 64 bits; an enum
whose cases carry values; `as` for a list of enum cases.
