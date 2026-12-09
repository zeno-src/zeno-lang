# Part C: the layout of a class, `packed class`

This page builds nothing. It is part C of
[`plan-after-tasks.md`](plan-after-tasks.md), designed on 2026-12-09
when part B was accepted (70.5). Version 0.13.0, decisions chapter 72.
The rules, "how the work is done" and "what done means" are those of
the pages before it.

It answers the row of `missing.md` part 2: *the layout of an object:
no promise of the order or the gaps between fields, and no fields of a
few bits.* A frame of a protocol and the bits of a register are
written today with shifts and masks by hand, which is the part of
firmware where one wrong digit costs a day.

```zeno
packed class Request high first {      # a Modbus request, as its page draws it
    station: u8
    code: u8
    start: u16
    count: u16
}

packed class Control low first {       # a register, bit 0 first
    enable: bool
    mode: u3
    spare: u28 = 0
}

let ask = Request(station = 1, code = 3, start = 0, count = 10)
print(ask.bytes())                     # [1, 3, 0, 0, 0, 10]

let back = Request.from_bytes([1, 3, 0, 0, 0, 10])
if back is not none {
    print(back.count)                  # 10
}

let control = register(u32, 0x4000_4400)
unsafe {
    var now = Control.from_number(control.read())
    now.enable = true
    now.mode = 5
    control.write(now.number())        # register 0x40004400 = 0x0000000b
}
```

## Settled here

1. **No word is taken.** `packed` is read as this only straight before
   `class`; `low first` and `high first` only between the class's name
   and its `{` or `is`. Each is a mistake there today.
2. **What it promises is the bytes, not the memory.** A packed class
   is a class as any other: made, read, changed, printed and compared
   as one. `packed` says what `bytes()` and `number()` give. How the
   object lies in memory is promised nowhere, as before. So nothing of
   it depends on a processor, and it means the same in every engine
   and target.
3. **The fields follow each other in the order written, with no gaps,
   the first at the start of the first byte.** Nothing is added
   between them or after them. A class whose bits are not a whole
   number of bytes is refused, with the number of bits it has and the
   advice to add a `spare` field. Padding is written, never guessed.
4. **The order is always said, and one word says it for bits and
   bytes alike.** The class is one long number:
   - `low first`: the first field is its lowest bits, and the bytes
     go out lowest first. A register's bit 0 is the first field; a
     `u16` has its low byte first.
   - `high first`: the first field is its highest bits, and the bytes
     go out highest first. This is how a protocol's page draws a
     frame; a `u16` has its high byte first.
   There is no default: half the world's frames are one and half the
   other, and a default would be a silent mistake for one half. A
   class with no order said is refused, showing both.
5. **What a field may be:**
   - a whole number of any size, `u1` to `u64` (point 6), `i8`, `i16`,
     `i32`: that many bits;
   - `bool`: one bit;
   - `list[u8, N]`: N bytes, in the order of the list, in both orders;
   - another packed class: its bytes, in **its own** order. That is
     how a frame of one order carries a check of the other (Modbus:
     the frame high first, its CRC low first).
   A list and a class inside must begin at a whole byte; otherwise
   refused, saying how many bits come before it.
   Anything else is refused in words of its own: `int` (say how many
   bits), a `float`, a text, a list that can grow, an object that is
   not packed, `or none`. An enum is not a field in this version: the
   field is its number, and `Reply(frame.kind)` makes the case.
6. **A whole number of any size.** `u3` is to three bits what `u8` is
   to eight: `u3(n)` looks and raises `OverflowError`, `u3.wrap(n)`
   keeps the low bits, `u3.max` is 7, a number written out is checked
   when the program is built, and a sum gives an `int` (the rules of
   `sized-ints.md`, unchanged). `u1` to `u64`. A program's own name of
   that spelling wins, as everywhere. It is a type anywhere a `u8` is,
   not only in a packed class: a second kind of number that lives only
   in some classes would be a second set of rules.
7. **What a packed class is given:**
   - `x.bytes()`: its bytes, a list of `u8` of exactly `X.size` items;
   - `X.from_bytes(bytes)`: an `X or none`, `none` when the list does
     not hold exactly `X.size` bytes. Every pattern of bits is a
     value, so nothing else can be wrong;
   - `X.size`: how many bytes, a number known when the program is
     built;
   - for a class of 8, 16, 32 or 64 bits: `x.number()`, a `u8`, `u16`,
     `u32` or `u64`, and `X.from_number(n)`, an `X`. They are what a
     register reads and writes. For any other size they are refused,
     saying the size.
   A packed class that declares a method of one of these names is
   refused.
8. **Not generic, and a field has no default but a number written
   out** (so `spare: u28 = 0` need not be said when one is made).
9. **How it is built.** A change of the tree after checking, as
   `Reply.cases` and a task function are: the class gets functions
   that shift and mask, written in what every engine already has. No
   engine, target or runtime learns the word. `register(Control, ...)`
   reading a class directly is left for later: it would teach the
   board a type.
10. **With no collector** `bytes()` gives a list the caller owns, and
    `from_bytes` an object the caller owns; nothing else is made.

## The builder says first, before any code

1. **What `u1` to `u64` cost.** `ints.rs` says a size is a line in a
   table for the checker, the interpreter and both compilers. Say what
   each of the twelve target runtimes does for `u8( )`, `u8.wrap( )`
   and `.max` today, and whether sixty sizes are sixty lines or none.
   If it is a function per size in every runtime, stop and say so: the
   lesson of the two rows struck from 0.11.0 is that this page was
   written from reading, and point 6 is the place it may be wrong.
2. **By hand first, as for part B.** Write by hand the plain Zeno that
   `Request`, `Control` and a class of 64 bits become (`bytes`,
   `from_bytes`, `number`, `from_number`), and run it in `zeno run`,
   C, LLVM, `--firmware`, `--no-collector`, `--minimal`, both boards
   and three targets. A class of 64 bits is where `u64` and `int`
   meet (chapter 42): show what the shifts are written in.
3. How a name after a class's name is known to the checker (`X.size`,
   `X.from_bytes`), as `Reply.cases` is, and how the rewrite gives a
   class a method.
4. Whether what `bytes()` gives goes where `files.write_bytes` and a
   serial write want a `list[u8]`, and whether a `list[u8, N]` field
   is copied in and out or shared.
5. The parser, `zeno format`, completion (the four names, and `low
   first` / `high first` after a packed class's name), hover, and a
   rename of a field.
6. `tools/same.py`: a program with no `packed class` and no `uN` is
   the same byte for byte.

## Tests

- **Bytes known from outside the compiler.** A Modbus request, read
  ten registers from station 1: `01 03 00 00 00 0A`, and with its CRC
  in a class of the other order, `C5 CD`. The first byte of an IPv4
  header, `version: u4` then `length: u4`, `high first`: `0x45`. A
  register `low first` with `enable` and `mode = 5`: `0x0000000b`.
- Each of them there and back, in every engine and build, with no
  collector, on both boards, and as a targets program.
- `uN`: `u3(8)` raises, `u3.wrap(9)` is 1, `u3.max`, a written 8
  refused when built, `u64` unchanged, a program's own `u12`.
- Every refusal of points 3, 4, 5, 7 and 8, in its own words, in an
  ordinary build and with no collector.
- A wrong length gives `none`. A class of 24 bits has no `number()`.
- The rule of part B holds here too: no message comes from the second
  check of the changed tree.

**The page** is `docs/packed.md`, with a frame and a register as its
two examples; `unsafe.md`'s driver is written a second time with a
packed class beside the one with masks. `missing.md`'s row is struck.

## Left for later

A register that reads and writes a class directly; an enum as a field,
with its size said; `f32` and `float` as their bits; a field that is
there only when another says so; a check or a length that is worked
out; signed numbers of any size; reading a class out of the middle of
a longer list without a slice.

## After part C: the clock of a board (part D)

Ruled with the row struck from 0.11.0: a board gives an optional whole
clock in its header, the C runtime counts in it, and `tasks` counts in
it, so that the loop of a board with no float unit does no float
arithmetic. It is designed when part C's answers are in, from the
table of what each runtime has (kept in `plan-after-tasks.md`).
