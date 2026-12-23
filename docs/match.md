# `match`

`match` looks at one value and runs the case that fits it. It is the
way to get at what an enum's case carries, and the plain way to say
"one thing for each of these values". Since 0.50.0 it also gives a
value where a value is written, and a case may take several patterns;
since 0.56.0 a `const` in a case is its value, and a case may be a range
of numbers; since 0.61.0 a case may ask one more thing of the value
after its pattern, `case n if n > 5` ([`decisions.md`](decisions.md),
chapters 13, 111, 117 and 122).

```zeno
match state {
    case Idle {
        start()
    }
    case Fault(code) {
        print(f"fault {code}")
    }
    case _ {
    }
}

let current = match state {
    case Idle, Fault(_) { 0 }
    case Bulk { limit }
    case _ { limit // 2 }
}
```

## The statement

`match` value `{`, then one `case` a line, each with its pattern and a
brace of statements, then `}`. The cases are tried in order, and the
first that fits runs; no other does. There is no falling through to the
next case and no `break`.

## Patterns

| Pattern | Fits |
|---|---|
| `0`, `"yes"`, `true`, `none` | that value |
| `ACK`, `proto.ACK`, a `const` | the value of the `const` |
| `0x30 to 0x39`, `0 to LIMIT` | a whole number from the first to the last, both taken |
| `Idle`, `State.Idle`, `proto.Busy` | that case of an enum |
| `Circle(r)`, `Rect(w, _)` | that case, giving its fields names (`_` for one not wanted) |
| `Circle(1.0)` | that case with that field, and no other |
| `_` | every value |
| a new name, as `n` | every value, under that name |
| `Idle, Fault(_)`, `1, 2, 3` | any one of them (below) |

A name in a pattern is what it names there (below), and a name that
names nothing there is a new name for what fits. A number, a text or
a plain enum value that a name stands for is a copy; a list, an object,
or an enum value that has one owner is a look at what the matched value
holds ([`enums-and-none.md`](enums-and-none.md), "`match` looks").

## A name in a case

A name in a pattern is read for what it means where the `match` is:

- **A `const`** is its value, and the case is taken when the value is
  equal to it: `case ACK` with `const ACK: u8 = 0x06` is `case 0x06`.
  So is `proto.ACK`, a `const` of a module, and one imported with
  `from proto import ACK`. The `const` is a whole number of any size,
  a `float`, an `f32`, a quantity, a text, a `bool` or a case of an
  enum that carries nothing; any other is refused by name. A `const`
  that holds a case counts for that case, and one that holds `true` or
  `false` for that value, when the checker asks that every value is
  handled. A `const` declared further down is refused there, as on any
  line: a line uses only what is declared above it. That is one at the
  top of the file, and one further down the function, in the `case`'s
  block or one around it; one in a block that has ended means nothing
  there.
- **A case of the matched enum** is that case, written alone (`Busy`)
  or with its enum (`Reply.Busy`, `proto.Reply.Busy`, `proto.Busy`).
  Written alone it is the case also when the enum is another file's:
  `from shapes import Reply` and `case Busy`.
- **Two meanings are refused.** A name spelled like a case of the
  matched enum that means something else there (a `const`, a `let`, a
  `var`, a parameter, a function) is not guessed at:

  ```text
  `Busy` is a case of Reply and the name declared on line 5: write
  `Reply.Busy` for the case, or give the other another name
  ```

  A name written with its enum is the case whatever its last word
  means. The cases of a generic enum (`Maybe[T]`) are read the same
  way.
- **Anything else** is a new name, for the value: `case n { n + 1 }`.
  A `let` or a parameter in a pattern is a new name too, as it always
  was; to compare with one, make it a `const`.

A name written with a dot is a case or a `const`, and is refused if it
is neither: `` `Runn` is no case of State ``.

## A range of numbers

`case 0x30 to 0x39` is taken by every whole number from the first to
the last, both of them. The ends are whole numbers written out, or the
names of `const`s that are; a `let`, a `var`, a parameter or a field is
refused there, since a case is known before the program runs:

```zeno
const ZERO: u8 = 0x30
const NINE: u8 = 0x39

function digit(c: u8) -> int {
    return match c {
        case ZERO to NINE { c - ZERO }
        case 0x41 to 0x46 { c - 0x41 + 10 }
        case _ { -1 }
    }
}
```

The smaller end comes first; `case 9 to 3` holds no number and is
refused. An end outside the matched type is refused, as `case 300` is on
a `u8`. A range is never every value: `case 0 to 255` on a `u8` still
needs a final `case _`. A range open at an end is not in Zeno; a test
after the pattern does what it would (below).

## A range of floats or of text

Since 0.74 a range takes floats and text too, both ends taken (chapter
135 of [`decisions.md`](decisions.md)):

```zeno
function band(volts: float) -> str {
    return match volts {
        case 0.0 to 2.5 { "flat" }
        case 2.5 to 3.0 { "low" }
        case 3.0 to 4.2 { "good" }
        case _ { "over" }
    }
}

function shelf(name: str) -> str {
    return match name {
        case "a" to "lz" { "first" }
        case "m" to "zz" { "second" }
        case _ { "other" }
    }
}
```

2.5 takes the first band whose range holds it, as the first case that
matches always does. Text is ordered as `<` orders it, character by
character, so `"Zebra"` comes before `"a"`. A whole number end on a
float is the float (`0 to 2.5` is `0.0 to 2.5`); on an f32 a float
written out is the f32 nearest it, and a whole number end is refused. A
float that is not a number, and `none`, take no range.

## A case that can never be taken

Three cases are refused, since they never run:

- a case after one that takes every value (`_`, or a new name);
- a number, a `const` or a range's end that the matched type never
  holds (`case 300` on a `u8`);
- a range with its ends the wrong way round.

The first is what a misspelt `const` or case looks like, so the message
says what the name above it was taken for:

```text
this case can never be taken: the case on line 10 takes every value
first. `AKC` there is a new name for the value: did you mean `ACK`?
```

A pattern written twice, `case _` after every case of an enum, and
`Fault(5)` after `Fault(code)` stay allowed, as before.

## Every value is handled

The checker asks that every value the matched value may be has a case:

- an enum: each of its cases, or a final `case _`;
- a `bool`: `case true` and `case false`, or `case _`; the one left out
  is said by name;
- `T or none`: a `case none` and the rest of `T`;
- a number or a text: a final `case _` (or a name), as there are too
  many values to write.

A case that is left out is said by name:

```text
this `match` does not handle Fault. Add a `case` for it, or a final `case _`
```

`Circle(r)` handles the whole of `Circle`; `Circle(1.0)` only one value
of it, so it does not count. After `case none` the later cases know the
value is there: `case n { n + 1 }`.

## A case of several patterns

`case Idle, Fault(_) { }` and `case 1, 2, 3 { }` are taken when any one
of the patterns fits. They count for every value they each handle, so
`case Absorb, Float` handles both states. Such a case gives no names,
since which of its patterns fitted is not known:

```text
a case of several patterns gives no names, since which of them was taken
is not known: write `_` in place of `code`, or give that pattern a case
of its own
```

A pattern written twice, in one case or in two, is taken by the first
case that has it, as two cases with one pattern always were.

## A test after the pattern

`if` and a test after the patterns of a case ask one more thing of the
value: the case is taken when its pattern fits and the test is true.
When the test is false the next case is tried, as if the pattern had
not fitted.

```zeno
function act(reading: Reading, charging: bool) -> Action {
    return match reading {
        case Cell(index, mv) if mv >= CELL_STOP { Stop(CellHigh, index) }
        case Cell(index, mv) if charging and mv >= CELL_BALANCE { Balance(index) }
        case Cell(_, _) { Carry }
        case Fault(code) if code < 0x80 { Carry }
        case Fault(code) { Stop(Failed, int(code)) }
        ...
    }
}
```

The test is a `bool`, as an `if`'s is, and it sees the names the
pattern gave, and every name around the `match`. It comes after every
pattern of the case (`case 1, 2 if busy`), after a range (`case 0x30
to 0x39 if strict`) and after `_`, which makes `case _ if ready` an
`else if` among the cases. The cases are tried from the top, and a test
is worked out only when its pattern fitted, so a test may call a
function that does something, which happens once for each case tried.
What a test says holds in its case, as an `if`'s does: after `case 1 if
m is not none` the case knows `m` is there.

**A case with a test covers nothing.** Whether a test is true is known
only when the program runs, so the case never counts as one for every
value, nor for an enum's case, `true`, `false` or `none`. A `match` with
such cases needs what it needed without them:

```zeno
return match level {
    case Low if warm { "low and warm" }
    case Low { "low" }
    case High { "high" }
}
```

Without `case Low` the checker says that `Low` is not handled. For the
same reason `case _ if ready` above other cases is no case that takes
every value, and a `case none if quiet` does not tell the cases below it
that the value is there.

**The test only looks.** It may not give a value away; a test that
does is refused, and the message says to give it away inside the case:

```text
a test after a pattern only looks, and this one gives `job` away: when
it is false, the next case would find `job` gone. Give it away inside
the case
```

With one owner, the matched value is looked at while the test runs,
whether or not the pattern gave it a name, so a test cannot take an
item out of the list that is matched or give the matched object away.
When the test is false, the next case reads the value as it was.

## `match` where a value is written

A `match` may stand where a value is written: after `=`, in `return`,
as an argument, an item, a field. Each case then holds one value and no
statement:

```zeno
function name(state: State) -> str {
    return match state {
        case Idle { "idle" }
        case Fault(code) { f"fault {code}" }
        case _ { "charging" }
    }
}
```

- The matched value is worked out first, then only the case taken; a
  function called in another case is not called.
- Every value is handled, by the rules above, as in the statement.
- The values of all the cases are of one type, by the rule the items of
  a list written out follow (`none` and an `int` give `int or none`).
  Where the place says what it wants (a `let` with its type, a
  parameter, a `return`), each value is held to it on its own. Two
  types are refused:

  ```text
  a value chosen by `match` is of one type whichever case is taken, but
  one case's value is an `int` and another's is a `str`
  ```

- Each case is on a line of its own, as in the statement. A `match` at
  the start of a line is the statement; as a value it comes after
  something, as `let`, `return` or `(`.
- It ends at its last `}`. To go on with `+`, `.` or anything else, put
  it in `( )`: `(match x { ... }) + 1`.
- It is not taken inside an f-string's `{ }`, which has no lines for
  its cases: give it a name with `let` on the line before.
- A case's value may be a choice by `if`, or another `match`.

For more than one value in a case, write the statement and a `var`:

```zeno
var limit = 0
match state {
    case Bulk {
        limit = c.bulk_ma
        log("bulk")
    }
    case _ {
    }
}
```

## With one owner for each value

With `--no-collector` and `--owned` the cases follow the rule of the
choice by `if` ([`choice.md`](choice.md)): values that are all made
where they are written make a value made there; names of what is
somewhere already make a look. One of each is refused:

```text
with one owner for each value, the values chosen by `match` are all made
here or all somewhere already: one is made here and `xs` is somewhere
already. Write `xs.copy()` to make it here too
```

A name a pattern gave, of a type with an owner, is a look at a part of
the matched value, so a `match` whose case gives it is a look too:
`return match c { case Blink(pins) { pins } ... }` is refused where a
look cannot be returned, and the message offers a copy:

```text
`pins` is a look at the value that the `match` is looking at, or at a
part of it. Its owner still has it, so it cannot be kept, returned or
given away. Use it here, or pass it to a parameter that looks, or take
a copy: `pins.copy()`
```

`none`, numbers and text go with either.

The matched value is over before a case runs, as the test of a choice
by `if` is: what working it out looked at may be given away, or taken
from, in a case (`match len(xs) { case 2 { xs } ... }`, `match ps[0].n
{ case 2 { ps.pop() } ... }`), and so may the matched name itself, in a
case whose pattern gave no look into it. While a name a pattern gave
looks into the value, its owner stays as it is, as in the statement.
After the `match` the matched value counts as looked at for the rest of
the statement, unless in every case whose pattern gives a name the
value is made there, taken, or a plain value that is copied (a number,
a `bool`, a text, a quantity, a plain enum, or one of those or `none`):
whatever else comes out of a pattern (a list, an object, a function, an
interface's value) may be held by the matched value.
`eat(match c { case Blink(pins) { pins } ... }, c)` is refused, and
with `pins.copy()` or `len(pins)` taken.

## Builds

Every engine works out the matched value once and then the case. A C
build gives a `match` as a value a name of its own before the
statement, set in the case taken, so that what the statement does
before the `match` still runs first; LLVM a block for each case; each
of the thirteen targets the statement's tests in front of the
statement. A test after a pattern is a second test inside the case,
whose `false` goes where a pattern that did not fit goes: in the VM and
LLVM the jump to the next case; in C and the targets, where the cases
are a chain of `else if`s, a `bool` set to `true` by the case taken,
and the cases after a case with a test inside `if (!taken)`. A `match`
with no test is made as it was, byte for byte. A case of several patterns is one test with `or`, and a
range two comparisons. The checker writes each `const` in a pattern as
the comparison it is, and each case of another file's enum by its full
name, before any engine sees the program, so that every engine reads a
name in a case as the checker does.

## The converters

`zeno convert` writes Python's `match` on written numbers, texts,
`True`, `False`, `None`, `_` and `a | b` as Zeno's `match` (`|` as `,`),
with a `case _` where Python has none. A pattern with anything else (a
name taken, a list, a class, an `if` after it) keeps the whole function
as Python, for now even an `if` after a pattern Zeno could write. Java's `switch` that gives a value, with `case a, b ->` and
one value each and a `default`, is written as a `match` that gives a
value; one with a block, `yield` or no `default` is kept as Java. C's
and JavaScript's `switch` stay `if` chains.
