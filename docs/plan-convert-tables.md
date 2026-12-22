# Part BH: `zeno convert` writes C's `const` arrays as tables

Written on 2026-12-23, after the code was read. Version 0.70.0,
decisions chapter 131, branch `next-0.70.0` on top of `next-0.69.0`.

**Why this part, and why now.** Every firmware file has its lists that
never change: a CRC table, a sensor's curve, a font. C keeps them
`static const`, which puts them in flash. `zeno convert` wrote each as
a `let` list, which on a board is a block of memory that can change,
filled at start-up: a 256-byte CRC table cost 256 bytes of RAM and a
copy. Zeno has had `const name: table[u8]` since 0.23 (chapter 83) for
exactly this, and [`tables.md`](tables.md) and `missing.md` list this
step as left. It is one decision in the C converter.

## Settled

1. **An array is a table when C says `const`, its items are numbers
   (or `bool`) written out as literals in `{ }`, and the program names
   it only as `name[i]` and inside `sizeof`.** *Why each:* `const` is
   C's own word for "nobody changes this", and what puts it in flash in
   C; a table's items are worked out when the program is built, which a
   literal always can be and another variable cannot; and a table can go
   only where a table is asked for, so one handed to a function that
   takes a pointer stays a list, as before, rather than changing the
   function's parameter.
2. **Items C leaves out are written as 0**, item by item, since a table
   is written out and `[...] + [0] * n` is not a table's form.
3. **An array that C kept in the `inline c` block reads stays a list**,
   so that what crosses between Zeno and the block is as before.
4. **`int a[] = {1, 2, 3}` at the top of a file has three items for
   `sizeof a`**, as C says. The converter knew this only for arrays
   inside a function; a global with no size written kept the function
   that measured it as C. This comes with the part because the first
   table tried, `const int16_t offsets[]`, met it.
5. **Not now:** a table inside a function (`static const` in a body),
   which Zeno writes only at the top of a file; a table passed to a
   function, which would mean the function takes `table[T]`; items
   that are `#define`s or enum values, which the converter writes as
   `let`s.

## Builds and checks

- `tools/convert/tables.c`: a CRC table read by index, a table of
  `int` measured with `sizeof`, a table of `double` with items left out,
  and a `const` array handed to a function, which stays a list. It is
  converted, run, and compared with the C program; the converted file
  in every engine and build.
- A test of the converter, and every other program in `tools/convert`
  written as before (each converted by 0.69 and 0.70: only `tables.c`
  differs).
