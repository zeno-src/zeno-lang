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
devices of the bench ([`bench.md`](bench.md)), which are given a copy.

It does not go where a function of the program takes a `list[T]`,
because that function may change it:

```
error: `t` is a table, which nobody may change, and `fill` takes a list[u8], which it may change. Give it a copy, `t.slice(0)`, or let `fill` take a `table[u8]`
```

And a list never becomes a table: a table must stay as it was written,
and a list can change under the one who holds it.

### Where the type may be written

In this version: a top-of-file `const`, a parameter, a field of a
class, a `let` or `var` (of a function or of the file), and the result
of a function. Inside another type (`list[table[u8]]`,
`table[u8] or none`, a dict, a type argument, an enum case, a field of
a packed class) it is refused, with a message that says it is not
there yet ([`missing.md`](missing.md)).

## Where it is, and what it takes

In a C build (`zeno build`, `--board`, `--firmware`, `--no-collector`,
`--minimal`) and in an LLVM build, a table is the program's read-only
data (`static const`): on a board, that is flash. It takes no memory
that can change, no code at start and nothing on the stack, and
`--memory` does not count it: it is not a block.

A `table[u8]` takes one byte an item. A table of any other kind takes
8 bytes an item, a `table[u16]` too: the items are kept as every list
keeps them. Two bytes an item for a `table[u16]` is listed in
[`missing.md`](missing.md).

In `zeno run`, the VM and the 13 targets a table is a list, which the
checker has kept from being changed.

## A long list written out

Apart from tables, and with nothing to write: a list of more than 32
items, every one a number the compiler knows, is now built in C and
LLVM builds from constant data with one copy. It was built from one
argument an item, which cost about 13 bytes of flash an item and went
through the stack. The list is still a list: owned, and it can change.

## Only when it is written

Only a program that writes `table[` gets a table. A `const` list with
no type stays what it was, and can still be added to. A type of the
program's own named `table` wins over this one.
