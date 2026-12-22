# Packed classes: a class whose bytes are promised

*New in 0.13.0 (decisions chapter 72).*

A frame of a protocol and the bits of a register are drawn on their
data sheet as fields, one after another, each of a few bits or bytes.
Written by hand they become shifts and masks, and one wrong digit costs
a day. A packed class is written as the page draws it, and Zeno does
the shifts:

```zeno
packed class Request high first {      # a Modbus request, as its page draws it
    station: u8
    code: u8
    start: u16
    count: u16
}

let ask = Request(station = 1, code = 3, start = 0, count = 10)
print(ask.bytes())                     # [1, 3, 0, 0, 0, 10]
print(Request.size)                    # 6

let back = Request.from_bytes([1, 3, 0, 0, 0, 10])
if back is not none {
    print(back.count)                  # 10
}
print(Request.from_bytes([1, 3]))      # none
```

A packed class is a class like any other: it is made, read, changed,
printed and compared as one. `packed` says only what its `bytes()` and
`number()` give. How the object lies in memory is promised nowhere, as
for every class, so a packed class means the same on every processor,
in every engine and every target.

`packed` is not a reserved word. It means this only straight before
`class`, and `low first` and `high first` only between the class's
name and its `{`. A variable called `packed` or `low` is still a
variable.

## The order, said once for bits and bytes

The fields follow each other in the order written, with no gaps. The
class is one long number, and the class says which end of it comes
first:

- **`low first`**: the first field is the lowest bits, and the bytes
  go out lowest first. This is how a register is drawn, bit 0 first;
  a `u16` has its low byte first.
- **`high first`**: the first field is the highest bits, and the bytes
  go out highest first. This is how a protocol's page draws a frame;
  a `u16` has its high byte first.

There is no default. Half the world's frames are one and half the
other, so a default would be a silent mistake for one half. A class
with no order is refused, and the message shows both.

## An enum as a field

A field whose values have names on the sheet, a mode, a state, a
function code, is an enum whose cases stand for numbers
([`enum-numbers.md`](enum-numbers.md)), with the bits the sheet gives it
said after `as`:

```zeno
enum Mode {
    Off = 0
    Slow = 1
    Fast = 3
}

packed class Control low first {
    enable: bool
    mode: Mode as u2 = Off
    spare: u5 = 0
}

print(Control(enable = true, mode = Fast).bytes())   # [7]
print(Control.from_bytes([7]))       # Control(enable=true, mode=Fast, spare=0)
print(Control.from_bytes([5]))       # none: no case of Mode stands for 2
print(Control.from_number(3))        # Control(enable=true, mode=Slow, spare=0)
```

The case goes out as its number, in the bits after `as`: `u1` to `u32`,
or `i8`, `i16` or `i32` for a table with numbers below zero. Every
case's number must fit them, or the case is named in the message. The
size is said at the field, as for every other field, so that the class
alone says its bytes, and a case added to the enum moves nothing.

A byte that came over a wire can be anything, and a number no case
stands for is no object of the class: `X.from_bytes` gives `none` for
it, `x.set_bytes` gives `false` and changes nothing, and
`X.from_number` of a class with an enum field, or with a class inside
that has one, is an `X or none`, even when the cases fill every pattern
of the bits. A class with no enum field is given what it always was.

A field's default may be a case written out, `= Off` or `= Mode.Off`.
The enum may be another file's: `mode: hw.Mode as u2`.

## A register

```zeno
from board import register

packed class Control low first {       # bit 0 first, as the data sheet draws it
    enable: bool
    mode: u3
    spare: u28 = 0
}

let control = register(u32, 0x4000_4400)
unsafe {
    var now = Control.from_number(control.read())
    now.enable = true
    now.mode = 5
    control.write(now.number())
}
```

```
register 0x40004400 = 0x0000000b
```

`enable` is bit 0, `mode` bits 1 to 3, and the 28 bits above are
`spare`. A class of 8, 16, 32 or 64 bits has `number()`, a `u8`,
`u16`, `u32` or `u64`, and `X.from_number(n)`: what a register reads
and writes. `mode = 8` is refused when the program is built, as for
any `u3`.

## What a field may be

| Field | Bits |
|---|---|
| `u1` to `u64`, `i8`, `i16`, `i32` | that many |
| `bool` | one |
| `f32` | 32, as `f32.bits` gives them ([`float-bits.md`](float-bits.md), 0.59.0) |
| `float` | 64, as `float.bits` gives them |
| a case of an enum, `mode: Mode as u2` | as many as the type after `as` says (0.60.0) |
| `list[u8, N]` | N bytes, in the order of the list, in both orders |
| `list[T, N]` of `i8`, `u16`, `i16`, `u32`, `i32`, `u64`, `f32` or `float` | N items of T's size, item 0 first, each in the class's order (0.62.0) |
| another packed class | its own bytes, in **its own** order |

`u3` is to three bits what `u8` is to eight, and it is a type anywhere,
not only in a packed class ([`sized-ints.md`](sized-ints.md)): `u3(n)`
checks, `u3.wrap(n)` keeps the low three bits, `u3.max` is 7.

A class inside keeps its own order. That is how a frame of one order
carries a check of the other, as Modbus does:

```zeno
packed class Crc low first {
    value: u16
}

packed class Frame high first {
    ask: Request
    check: Crc
}

let frame = Frame(ask = Request(station = 1, code = 3, start = 0, count = 10), check = Crc(value = 0xCDC5))
print(frame.bytes())                   # [1, 3, 0, 0, 0, 10, 197, 205]
```

## A list of numbers

A run of numbers of one size, as a meter's registers or a monitor's
cells, is a list of that size, `cells: list[u16, 6]`. Its items go out
in the order of the list, item 0 first, and each item's bytes in the
class's order: a `low first` class writes each `u16` lowest byte first,
a `high first` class highest first, as it writes a `u16` field:

```zeno
packed class Block low first {
    cells: list[u16, 6]
    temperatures: list[i16, 2]
    status: u8
    spare: u8 = 0
}

packed class Reply high first {
    address: u8
    code: u8
    count: u8
    registers: list[u16, 6]
}

let block = Block(cells = [4200, 4218, 4180, 4254, 4200, 4190], temperatures = [245, -30], status = 1)
print(block.bytes().slice(0, 4))       # [104, 16, 122, 16]
```

The items are numbers of whole bytes: `u8`, `i8`, `u16`, `i16`, `u32`,
`i32`, `u64`, `f32` (its bits, as `f32.bits` gives them) and `float`.
A list of `u12` would cut its items across bytes, and is refused, as is
a list of `bool`. A sheet that keeps some numbers lowest byte first and
others highest first is written with a class inside for each order. A
list of bytes, `list[u8, N]`, is made as it always was
([`cells.md`](cells.md), decisions chapter 123).

A list or a class inside begins at a whole byte. A field may have a
default only if it is a number written out, as `spare: u28 = 0` or
`scale: f32 = 1.0`, or a case of an enum field's enum, so that the
padding need not be said where an object is made.

## What a packed class is given

| | |
|---|---|
| `x.bytes()` | its bytes, a `list[u8]` of exactly `X.size` items |
| `X.from_bytes(bytes)` | an `X or none`: `none` when the list is not exactly `X.size` long, or when an enum field holds a number no case stands for. In a class with no enum field every pattern of bits is a value, so nothing else can be wrong |
| `X.size` | how many bytes, known when the program is built |
| `x.number()` | for a class of 8, 16, 32 or 64 bits: a `u8`, `u16`, `u32` or `u64` |
| `X.from_number(n)` | for the same sizes: an `X`, or an `X or none` for a class with an enum field |
| `x.set_bytes(bytes)` | writes the bytes into `x`, where it is: `true`, or `false` and nothing changed when the list is not exactly `X.size` long (0.19.0) |
| `X.from_bytes(bytes, at = n)` | an `X` read from the `X.size` bytes at position `n` of a longer list, or `none` when they are not all there (0.25.0) |
| `x.set_bytes(bytes, at = n)` | the same bytes written into `x`: `true`, or `false` and nothing changed when they are not all there (0.25.0) |

`X.from_bytes(frame)` wants exactly `X.size` bytes, and is `none` for a
longer list. To read the front of a longer one, such as the header of a
frame that came, write `X.from_bytes(frame, at = 0)`.

`from_bytes` and `set_bytes` read the bytes and never change them, so
they take a `table[u8]` too ([`tables.md`](tables.md)), and a list of a
fixed length given to a function's `list[u8]` may go on to them
([`fixed-lists.md`](fixed-lists.md)).

A sector of a disk holds one record after another. With `at =` a class
is read from the middle of the list, with no slice and no copy:

```zeno
let entry = Entry.from_bytes(sector, at = 32 * k)
if entry is not none {
    print(entry.name)
}
```

Where it begins is given by name: `Entry.from_bytes(sector, 64)` is
refused, because a second number alone would not say what it is. A
negative `at`, or one where fewer than `X.size` bytes are left, gives
`none` (or `false`), as a list of the wrong length does. A program that
writes no `at` is built as it was, byte for byte. A class with a
`set_bytes` of its own has no `set_bytes` with `at`.

What `bytes()` gives is a `list[u8]` like any other, so it goes
straight to `files.write_bytes` or a serial port. A `list[u8, N]`
field is copied in and out, never shared. With no collector the list
and the object `from_bytes` makes belong to the caller.

`set_bytes` changes the object where it is, so a `let` at the top of
the file takes new settings whole, in every build, where a function
could not give it a new object with no collector:

```zeno
let settings = Settings(target = 12000, limit = 8000, address = 1)

function load(saved: list[u8]) -> bool {
    return settings.set_bytes(saved)
}
```

After `x.set_bytes(b)` gives `true`, `x.bytes() == b`: a field such as
`spare` takes what the bytes say, as `from_bytes` does, and a packed
class or a list inside is written item by item, where it is.
It is written into the program only when the program calls it, so a
program that does not is what it was, byte for byte. A class that has
a method of its own called `set_bytes` keeps it, and is given none.

## What is refused, and what to write instead

Each in words of its own, in every build:

- a class whose bits are not a whole number of bytes: `` `Status` has
  4 bits, and a packed class is a whole number of bytes. Write the 4
  bits that are left as a field of their own, as `spare: u4 = 0` at
  the end``. Padding is written, never guessed;
- an `int` (say how many bits), a quantity (keep the number, as
  `volts: f32`), a `str`, a list that can grow, a `list` of anything
  but numbers of whole bytes (`list[u12, 2]`, `list[bool, 8]`), `or
  none`, a class that is not packed;
- an enum with no `as` (say its bits, as `mode: Mode as u8`), an enum
  whose cases have no numbers, a case whose number does not fit the
  bits, and `as` with anything but `u1` to `u32`, `i8`, `i16` or `i32`;
- `as` on a field that is not an enum, on a field of a class that is
  not packed, and on a field of an enum's case;
- a list or class inside that does not begin at a whole byte;
- a method called `bytes`, `number`, `from_bytes`, `from_number` or
  `size`;
- `number()` and `from_number` on a class that is not 8, 16, 32 or 64
  bits long, saying its size;
- a generic packed class, one with no fields, one that holds itself,
  and a packed class inside a function or a block.

## How it is built

After checking, the compiler writes the functions of each packed class
in plain Zeno (shifts, masks and `u8.wrap`) and puts them into the
program, which is then checked again. No engine, target or runtime
learns the word, so a packed class runs the same under `zeno run`,
`--vm`, C, LLVM, `--firmware`, `--no-collector`, `--minimal`, on a
board and in every target language. A program with no packed class is
the same, byte for byte, as before. A list of three hundred bytes is a
loop, not three hundred lines. `zeno format` keeps the order where it
is written; the editor offers `low first` and `high first` after a
packed class's name, shows the type of what `X.from_bytes` gives, and
renames a field where it is written. It offers `set_bytes` after the
dot with the other five, before a line calls it.

## Left for later

A register that reads and writes a class directly; a case that stands
for every number the others do not, so that an unknown code may be
kept; an enum of 64 bits; a field that is there only when another says
so; a check or a length worked out by the class; signed numbers of any
size; an `f16`; a list of numbers that are not whole bytes, of enum
cases or of packed classes. (`f32` and `float` fields came in 0.59.0,
enum fields in 0.60.0, lists of numbers of a size in 0.62.0.)
