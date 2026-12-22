# Part AZ: a list of sized numbers in a packed class

Written on 2026-12-22, after the code was read. Version 0.62.0,
decisions chapter 123, branch `next-0.62.0` on top of `next-0.61.0`.

**Why this part, and why now.** A frame or a register map very often
holds a run of numbers of one size: a meter's sixteen registers of 16
bits, the four channels of an ADC frame, the cell voltages of a battery
pack, a table of `f32` set points. A packed class holds a `list[u8, N]`
(chapter 72) and since 0.52 a list of any sized number keeps its items
at their size (chapter 113), but a packed class refuses a `list[u16,
N]`: a program keeps the bytes and writes `u16.wrap(raw[2 * i] | raw[2
* i + 1] << 8)` for each item, and the order of the bytes, which the
class says once for every other field, is said again at each read. It
is the row left in [`missing.md`](missing.md) ("`list[i16, N]` in a
packed class") and in chapter 113. It needs no board, no new function
in any runtime and no change of what any program means today: the made
code of a packed class (72.6) does it, with `wrap`, shifts and
`f32.bits`, which every engine and target has.

## Settled

1. **A `list[T, N]` whose items are whole bytes**: `i8`, `u16`, `i16`,
   `u32`, `i32`, `u64`, `f32` and `float`, beside the `list[u8, N]` it
   holds already. *Why whole bytes:* a list of `u12` would cut items
   across bytes, which no sheet Zeno has met asks for, and a run of
   whole items is what C's arrays and every protocol's tables are.
   A list of `bool` or of a sized number that is not whole bytes is
   refused, in words that say which lists are taken.
2. **Each item in the class's order.** In a `low first` class each item
   is lowest byte first, in a `high first` class highest first, and the
   items go out in the order of the list, item 0 first. *Why:* the
   class says its order once, for every field of more than a byte; a
   list is many such fields in a row, as a C array of `uint16_t` in a
   struct is. A sheet that mixes orders is written with two classes.
3. **It begins at a whole byte**, as a list of bytes does (72), and is
   part of `bytes()`, `from_bytes`, `set_bytes`, `at =`, and of
   `number()` when the class is 8 to 64 bits.
4. **Nothing reads differently.** A `list[u8, N]` is made as it was,
   byte for byte, so every program of 0.61 is the same (`same.py`).
5. **No engine learns anything**: the made code writes each item with
   shifts and `u8.wrap`, reads it with `T.wrap`, `f32.from_bits` or
   `float.from_bits`, in a loop over the items.

## Tests

- `tools/targets/edge-packed-lists.zeno` in every engine, build and
  language that is installed: each item type in both orders, a list
  between bit fields, a list in a class inside, `at =`, `set_bytes`,
  `number()` of a class of 32 bits with a list, negative items, an
  `f32` and a `float` list.
- Checker tests: a list of `u12`, of `bool`, a list that begins inside
  a byte.
- `tools/board.py`: the new programs on QEMU's two boards.
- An example: a power meter's block of registers read at once.

## Left for later

A list of numbers that are not whole bytes; a list of enum cases; a
list of packed classes.
