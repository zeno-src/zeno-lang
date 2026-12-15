# `match`

`match` looks at one value and runs the case that fits it. It is the
way to get at what an enum's case carries, and the plain way to say
"one thing for each of these values". Since 0.50.0 it also gives a
value where a value is written, and a case may take several patterns
([`decisions.md`](decisions.md), chapters 13 and 111).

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
| `Idle` | that case of an enum |
| `Circle(r)`, `Rect(w, _)` | that case, giving its fields names (`_` for one not wanted) |
| `Circle(1.0)` | that case with that field, and no other |
| `_` | every value |
| a new name, as `n` | every value, under that name |
| `Idle, Fault(_)`, `1, 2, 3` | any one of them (below) |

A name in a pattern is the enum's case when the enum has one of that
name, and otherwise a new name for what fits there. A number, a text or
a plain enum value that a name stands for is a copy; a list, an object,
or an enum value that has one owner is a look at what the matched value
holds ([`enums-and-none.md`](enums-and-none.md), "`match` looks").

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
statement. A case of several patterns is one test with `or`.

## The converters

`zeno convert` writes Python's `match` on written numbers, texts,
`True`, `False`, `None`, `_` and `a | b` as Zeno's `match` (`|` as `,`),
with a `case _` where Python has none. A pattern with anything else (a
name taken, a list, a class, an `if` after it) keeps the whole function
as Python. Java's `switch` that gives a value, with `case a, b ->` and
one value each and a `default`, is written as a `match` that gives a
value; one with a block, `yield` or no `default` is kept as Java. C's
and JavaScript's `switch` stay `if` chains.
