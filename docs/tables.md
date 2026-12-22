# Tables: a list written into the program

A font, a CRC table, a curve of a sensor, a picture for a display: in
firmware these are lists that are written out once and never change.
`table[T]` is such a list. It is written into the program when the
program is built, anybody may read it, and nobody may change it. In a
build for a board it lies in flash and takes no memory that can change.

```zeno
const crc_high: table[u8] = [0x00, 0xC1, 0x81, 0x40]
const steps: table[int] = [1, 10, 100, 1000]

class Font {
    columns: table[u8]
    wide: int
}

function total(t: table[int]) -> int {
    var sum = 0
    for x in t {
        sum += x
    }
    return sum
}

let f = Font(columns=crc_high, wide=2)
print(f.columns[1])                  # 193
print(len(crc_high), total(steps))   # 4 1111
print(crc_high.slice(1, 3))          # [193, 129]
var mine = crc_high.slice(0)         # a copy, which can change
mine.append(7)
```

[`examples/display/`](../examples/display/) keeps two fonts as tables
and draws with them on the display of the LM3S6965 evaluation board.
The reasons for each choice are in chapter 83 of
[`decisions.md`](decisions.md).

## Making one

A table is only ever made one way: a `const` at the top of a file, with
its type written, and its items written out.

```zeno
const levels: table[u16] = [0, 410, 819, 1229, 1638]
const half: table[float] = [0.5, 0.25, 0.125]
const on: table[bool] = [true, false, true]
const sizes: table[int] = [BLOCK, BLOCK * 2, BLOCK * 4]   # BLOCK is a const
```

Every item is worked out when the program is built, from what a
`const` may be written from: numbers, `true` and `false`, other
`const`s, `math.pi` and `math.e`, every operator, and the conversions
(`int( )`, `float( )`, `f32( )`, `u64( )`, `u8( )` and their kin, and
`u8.wrap( )`). Each comes to what `zeno run` makes of it: `7 // 2` is 3,
`-7 % 3` is 2, `7 / 2` is 3.5, `int(2.5)` is 2. Each item must fit in
the kind of the table. The items may be any kind of number, or `bool`;
not `str`.

```zeno
import math

const N = 4
const steps: table[int] = [N * N, 2 ** 10, 7 // 2, ~5]
const curve: table[float] = [0.5 * math.pi, 1.5 * 2.0, 7 / 2]
```

What would fail when the program runs fails when it is checked, in the
same words: `[1 // 0]` says "working this item out raises
ZeroDivisionError: division by zero". `//`, `%` and `**` with a float
on either side are refused: the languages Zeno builds to work them out
in other last bits, and a table is the same in every build.

Each of these is refused, with the way to write it:

- `let t: table[u8] = [...]`, or a `var`: a table is a `const`;
- a table made inside a function: it is written at the top of a file;
- `const t: table[u8] = xs`: a table is written out, item by item;
- an item only known when the program runs.

## From a file

A page, a picture or a font is often a file already. A `table[u8]`
can be made from the bytes of one:

```zeno
const page: table[u8] from "page.html"
```

The file is read when the program is checked, and the table is then
what it would be with every byte written out: the same in `zeno run`,
the VM, every C and LLVM build and the 13 targets, and on a board it
lies in flash. Nothing reads the file when the program runs, so a
program built for a board, or for another language, needs no file
beside it. `zeno join` writes the table out, byte by byte.

- The path is written from the folder of the file that names it, with
  `/` between its parts, and stays inside the folder of the program
  (or, in a package, the folder of its `zeno.package`): so a package
  brings the files its tables read, as it brings its `.zeno` files. A
  package in the registry commits the file beside its code.
- It is a plain text: an f-string is refused, since it is read before
  the program runs.
- A link inside the folder that leads out of it is outside: where the
  file really is must be inside where the folder really is.
- Only a `table[u8]`: a file is bytes, and a table of wider numbers
  would need an order for them.
- A file of one byte to 1,048,576 bytes. A bigger one is refused:
  "`big.bin` is 1,048,577 bytes, and a table from a file holds at most
  1,048,576".

Each mistake is told once, where the path is written:

```
error: there is no file `page.html` in `examples/page`: a table `from` a file is read when the program is checked
error: `../secret.bin` is outside the folder of this program (`.`): a table is made only from a file of its own folder, so that a package brings what it reads
error: `fonts` is a folder, and a table is made from the bytes of a file
error: a table made from a file is a `table[u8]`: a file is bytes. This is a `table[u16]`, whose items would need an order of bytes
error: a table from a file is a `const`: it is read once, when the program is checked
```

In the playground, which has no files beside the program, the line
says so. [`examples/page/`](../examples/page/) serves its
`page.html` from such a table.

## Reading one

Everything that reads a list reads a table: `t[i]` (an `IndexError`
outside it, as with a list), `len`, `for`, `in`, `find`, `==` and `!=`
with a table or a list of the same kind, `sum`, `min`, `max`, `map`,
`filter`, printing, and `t.slice(from, to)` and `+`, which make a new
list that can change. `t.slice(0)` is the whole of it as such a list.

What would change it is refused: `t[i] = v`, `t[i] += v`, `append`,
`extend`, `pop`, `insert`, `clear`, `sort`, `reverse`, `put`.

```
error: `t` is a table: it is written into the program, and nobody may change it. For a list that can change, take a copy: `var mine = t.slice(0)`
```

## Giving one

A table belongs to the program, so nobody owns it. It is a plain
value, like a number: it can be kept in a field or a `let`, given to a
parameter of type `table[T]` and returned from a function, in every
build, with no collector too, with no `take` and no copy.

It goes where a built-in reads a list of its kind: `bus.write`,
`bus.transfer`, `i2c.write` and `write_read`, `port.write_bytes`,
`storage.write`, `files.write_bytes`, `xs.extend(t)`, `xs.put(at, t)`, a packed class's
`from_bytes` and `set_bytes` ([`packed.md`](packed.md)), and the
devices of the bench ([`bench.md`](bench.md)), which copy it.

It goes where a function or a method of the program, or of the
library, takes a `list[T]` and only reads it (new in 0.46). The checker
reads the function to know, as it does for a list of a fixed length
([`fixed-lists.md`](fixed-lists.md)): the function must not change the
length, give an item a new value (`data[i] = v`, `data[i] += v`,
`sort`, `reverse`, `put`, `take data[i]`), keep the list (in a
variable, a field, a list, a list made by a rule, a dict, a
`return`), or hand it to anything that might: a function it cannot
read (one held in a `var`, a parameter or a loop's name; a `let`
written as a function's name is that function), a function of an
interface, or a task function, which keeps what it is given while it
runs. Handing it on to functions and methods that only read is fine,
however deep, the method of an object made in the function too. A
generic's `list[T]` takes a table too. A parameter written `take`
never takes a table: nobody takes one over.

```zeno
const image: table[u8] from "image.bin"

function ones(bytes: list[u8]) -> int {
    var count = 0
    for byte in bytes {
        count += byte & 1
    }
    return count
}

print(ones(image))                  # the table itself, no copy
print(ones(image.slice(0, 100)))    # these 100 bytes, where they lie
```

Otherwise the call is refused where the table is given, with the line
in the function:

```
error: `t` is a table, which nobody may change, and `fill` may change its `data`: it gives an item of `data` a new value (line 14). A function that only reads a list can be given a table. For a list that can change, give it a copy, `t.slice(0)`
```

In a build the function is given the table where it is: one function
serves lists and tables, and nothing is copied or taken from the pool.
A slice of a table written straight as the argument of such a function,
or of a built-in that reads, is lent where it lies too: the function
sees those items of the table, and an end out of range is the
`IndexError` of `slice`. Not to a function that writes a function
inside it that names the list, which could be called after the call is
over: that one is given a copy, which it keeps. A slice of a list given to a function of the
program is still a copy, as the list could change while it is read.

A `table[T]` parameter takes only a table, as it may keep it for good.
So the type to write for "items I only read" is `list[T]`: it takes a
list, a list of a fixed length and a table.

And a list never becomes a table: a table must stay as it was written,
and a list can change under the one who holds it.

### Where the type may be written

In this version: a top-of-file `const`, a parameter, a field of a
class, a `let` or `var` (of a function or of the file), and the result
of a function. Inside another type (`list[table[u8]]`,
`table[u8] or none`, a dict, a type argument, an enum case, a field of
a packed class) it is refused, with a message that says it is not
there yet ([`missing.md`](missing.md)).

## From C

`zeno convert` writes a `const` array of C as a table when its items
are numbers written out and the program only reads it item by item
(`crc[i]`, `sizeof crc`), since 0.70 (chapter 131 of
[`decisions.md`](decisions.md)):

```c
static const uint8_t crc_table[4] = {0x00, 0x07, 0x0E};
```

```zeno
const crc_table: table[u8] = [0x00, 0x07, 0x0E, 0]
```

One handed to a function stays a list, since the function would have to
take a table ([`convert-c.md`](convert-c.md#types)).

## Where it is, and what it takes

In a C build (`zeno build`, `--board`, `--firmware`, `--no-collector`,
`--minimal`) and in an LLVM build, a table is the program's read-only
data (`static const`): on a board, that is flash. It takes no memory
that can change, no code at start and nothing on the stack, and
`--memory` does not count it: it is not a block.

A table of a sized number takes that number's size an item: one byte
for `u8` and `i8`, two for `u16` and `i16`, four for `u32`, `i32` and
`f32` (from 0.52). A table of 256 `i16` is 512 bytes of flash. A table
of `int`, `float`, `bool` or `u64` takes 8 bytes an item, as every list
of them does ([`sized-ints.md`](sized-ints.md#lists-of-sized-numbers)).

A `const` that is a number is that number in a C or LLVM build, and
no variable (from 0.43): `wave[at % samples]` with `const samples = 64`
is a mask, as [`rms.md`](rms.md) uses it.

In `zeno run`, the VM and the 13 targets a table is a list, which the
checker has kept from being changed.

## A long list written out

Apart from tables, and with nothing to write: a list of more than 32
items, every one a number the compiler knows, is now built in C and
LLVM builds from constant data with one copy. It was built from one
argument an item, which cost about 13 bytes of flash an item and went
through the stack. The list is still a list: owned, and it can change.

A list or a table of more than 1000 whole numbers written out (`-5`
among them) goes to Java, Kotlin, Rust, C++ and C# as text that is
read when the program starts: written as code, a few thousand numbers
are more than Java and Kotlin take in one method, more than rustc and
g++ build in the memory and time of a machine, and a million are more
than C#'s compiler builds in the time a build is given. What the program prints
is the same.

## Only when it is written

Only a program that writes `table[` gets a table. A `const` list with
no type stays what it was, and can still be added to. A type of the
program's own named `table` wins over this one.
