# When a loop walks its list where it lies

`for x in xs` walks the list as it was when the loop began, whatever
the body does to `xs` (decision 3.10a). `zeno run` does that by
walking the list it was given. A C or LLVM build may walk the list
where it lies only if nothing in the body can change it; otherwise it
walks a copy, made before the first trip and freed after the last.
A comprehension (`[e for x in xs]`), `xs.map(f)`, `xs.filter(f)` and
`xs.reduce(f, start)` walk their list too, and follow the same rule:
their element and test, or the call of `f`, are their body.

On a computer the copy is a little work. On a board it is a block of
the [pool](pool.md) as big as the list's own: a frame of 7,000 bytes
takes a block of 8,192, and its copy another. Since 0.54
(decision 115) the build follows the functions the body calls, so that
most loops of a firmware walk where they lie; since 0.55
(decision 116) the comprehensions, `map`, `filter` and `reduce` too.
Nothing a program prints changes; no word asks for it.

## What makes a loop copy its list

The body is read at any depth, and so is every function of the
program it calls, and every function those call, each with the
defaults of its parameters, which run at a call that leaves them out.
A name is asked what it means where it is written: a `let` that takes
the spelling of a parameter on a later line is another variable, and a
`case` or `for` name spelled `abs` that holds a function of the
program's is that function's value, not the built-in.

| In the body, or in a function it calls | Why |
|---|---|
| the walked name given a value, or a `let`, `for` or `except` name of its spelling | the loop would read another list |
| a change to a list of the walked list's type: an item given a value (by `=`, `+=` or as a place of `a, b = ..`), `append`, `pop`, `put`, `extend`, `cut`, `clear`, `sort`, ... | it may be the walked list under another name |
| with no collector, anything that frees an owned value: a name or a field that holds a list or an object given another, a change to a list of owned items, a parameter with `take` | it may free the walked list, or what owns it |
| a call that cannot be read: a function given as a value (also to `map`, `filter`, `reduce`), a method of an interface that some class changes such a list in, `wait`, a task's run, an `inline` block, a member of a module of C, code given to a built-in or a module (`json.parse(text, P)` is given the reader of `P`, which works out the defaults of its fields) | it may do any of the above |
| making an object of a class that is a [resource](resource.md), or of a class whose fields' defaults do one of the above | a resource's `release` runs when its owner ends, and no line names that call; the defaults of the fields a call leaves out run there |
| `copy()` of a value that holds a class with a `copy` of its own that does one of the above | `copy()` calls it |
| with the [bench](bench.md) answering a bus or a port by a function of the program, a call of that bus or port | the function given runs |

A list of another type is no reason: walking a `list[u8]` while a
function appends to a `list[str]` walks where it lies. Neither is
reading the list (`xs[i]`, `len(xs)`, `xs` printed), working out a
number by a function, a built-in that works out a value (`char`, `sum`,
`str`, ...), `print`, a method that changes a number field, `math`,
the clock, a pin, a bus, a port, an interrupt's count or a ticker off
the bench, a value `match`, a list made by `[y * 2 for y in ys]`,
making an object whose defaults do none of the above, or a named
function or such a built-in given straight to `map`, `filter`,
`reduce` or `sort` that does none of the above. The list a walk is
given, and `reduce`'s start, are worked out before the walk begins, so
a function there that grows the list is no reason: the walk sees the
longer list, as `zeno run` does.

## With one owner: a list that cannot be the walked one

With no collector one owner holds each list, so two more lists of the
walked list's type are known to be others:

- **A list of the function's own.** `var out: list[u8] = []` and then
  `out.append(byte)` in `for byte in frame`: `out` was made here and
  nobody else names it. The same when the loop walks a list of its own
  and the body changes a parameter's.
- **Another field.** `for v in box.xs { box.ys.append(v) }`: two fields
  never own one list.

A parameter with `take`, a look, two objects with one field name
(`a.xs` and `b.xs`), an item of a list (`rows[0]`) still copy: each
may be the walked list. With a collector these copy too, since two
names may hold one list.

With one owner, an add to a list known to be another, or to one of
another type, is no reason even when its items have an owner:
`append`, `insert`, and `sort()` and `reverse()` with no key, free
nothing that was there, and nothing a walk points at moves when
another list grows, since a list holds pointers to its lists and
objects, never their blocks. `pop`, `clear`, `cut`, `put` and an item
given a value free what was there, and with owned items stay a reason.
So does giving a field another object while the loop walks a fixed
list of that field's (`for v in h.sub.buf { h.sub = Sub(..) }`): a
fixed list lies inside its object's block.

## On the board

[`examples/slip/`](../examples/slip/) checks a frame of 7,000 bytes
with a CRC-16, escapes it for a serial line, takes it back byte by byte
as a receiver would and checks it again. Each list is made at its
length, a block of 8,192 bytes: the frame, the line and the frame
received take 24,576 of the board's pool of 32,768. 0.53 copied the
line for the receiver's loop, a fourth block, and the pool was full
before the frame came back. `tools/board.py --only examples/slip`
runs it on QEMU's LM3S6965.

```text
zeno run examples/slip/main.zeno
zeno test examples/slip
zeno build --board boards/lm3s6965evb examples/slip/main.zeno
python3 tools/board.py --only examples/slip
```

[`examples/base64/`](../examples/base64/) turns a log of 3,000
readings into Base64 text in lines of 76, for a link that carries only
text, and back, and checks it is the same. Its lookups are
comprehensions, `[value(code) for code in letters]`, and the line
breaks go by `filter`. The log, its letters and the text take a block
each. On QEMU's LM3S6965 the most the pool holds is 25,496 bytes on
0.54, which copied the letters for the comprehension, and 21,312 on
0.55. A log of 3,500 bytes or more fills the pool on both.

```text
zeno run examples/base64/main.zeno
zeno test examples/base64
python3 tools/board.py --only examples/base64
```

## How it is held

A test in each emitter writes a loop for each reason in the table,
with a function that really changes the walked list, and a loop for
each thing that is no reason, as a `for`, a comprehension, `map`,
`filter` and `reduce`. The C and the LLVM of each must copy or not as
the table says, with a collector and with one owner, and print
what `zeno run` prints, with no block left.
