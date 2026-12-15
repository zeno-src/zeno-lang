# A value chosen by a test

Since 0.47.0 a value can be chosen by a test where a value is written,
with the `if` and `else` that the statement uses
([`decisions.md`](decisions.md), chapter 108):

```zeno
let days = if leap(year) { 366 } else { 365 }
port.write(if on { "ON" } else { "OFF" })
return if count is none { 0 } else { count }
let level = if x < low { low } else if x > high { high } else { x }
```

The test comes first, as in the statement, and is worked out first.
Then only the value chosen is worked out: a function called in the
other brace is not called, and what the other brace would make is never
made.

## The rule

- `if` test `{` one value `}` `else` `{` one value `}`. The `else` is
  always there: a value is a value whichever way the test goes. `else
  if` makes a chain.
- Each brace holds one value and no statement. For more, write the
  statement `if` and a `var`.
- It is taken wherever a value is written, but never as the first thing
  of a statement: there `if` is the statement it always was.
- It ends at its last `}`. To go on with `+`, `.`, `==` or anything else,
  put it in `( )`: `(if c { a } else { b }) + 1`. The same where it would
  come after an operator: `1 + (if c { a } else { b })`.
- It may be laid over lines, as the statement is, and `zeno format`
  keeps the lines as they are written, with one space inside each `{ }`.
- Inside an f-string's `{ }` it is taken, with text inside it in single
  quotes, as any text there: `f"{if on { 'ON' } else { 'OFF' }} now"`.

## Its type

The two values are of one type, by the rule two items of a list written
out follow: `none` and an `int` give `int or none`, two functions of one
type give that function type. Two values of other types are refused:

```text
a value chosen by `if` is of one type whichever way the test goes, but
this value is an `int` and the other is a `str`
```

Where the place says what it wants (a `let` with its type, an argument,
a field, an item, an assignment, a `return`), each value is held to it
on its own, so `let x: u8 = if c { 1 } else { 200 }` is taken, and a
number too big is refused where it is written.

A test for `none` holds inside its brace, as in the statement:
`if found is none { 0 } else { found + 1 }`.

## With one owner for each value

With `--no-collector` and `--owned`, two values that are both made where
they are written (`[1, 2]`, a call that gives a new list) make a value
that is made there, and two names of what is somewhere already make a
look, or a value given away, as either would be. One of each is refused,
because the statement would not know whether it owns what it was given:

```text
with one owner for each value, the two values chosen by `if` are both
made here or both somewhere already: the second is made here and `xs`
is somewhere already. Write `xs.copy()` to make it here too
```

`none` owns nothing, so it goes with either: `return if c { made(3) }
else { none }` is taken. A list written out and a list a call gives are
both made there, and are of one type, as in `len(if c { [1, 2] } else {
made(0) })`. Text is taken either way.

The test is over before either brace runs, so a name the test looks at
may be given away in a brace: `return if ok(b) { b } else { none }`,
`let zs = if len(xs) > 1 { xs } else { ys }`, and one brace may give
away what the other gives away or looks at. What the statement does
with the name before the choice, or after it, still counts:
`two(len(xs), if c { xs } else { ys })` is refused, as `two(len(xs),
xs)` is.

## Builds

Every engine works out the test and then the one value. A C build writes
C's own `c ? a : b` where neither value needs lines of its own, and
otherwise an `if` with each value's lines inside its own branch; LLVM
two blocks; each of the thirteen targets an `if` in front of the
statement, so that what is written before the choice in the same
statement runs before its test: `f(a(), if c { b() } else { d() })`
calls `a`, then works out `c`, then calls one of `b` and `d`.

## Named numbers

With the same part, a name at the top of a file that the checker knows
for a number (a `const`, or a `let` that is not a `var`, with no type
written and worked out before the program runs) is that number where a
sized number, a `u64` or an `f32` is wanted, alone or in a sum: `let
mark: u16 = MARK + 1`, `[SMALL, 2]` for a `list[u8]`, `let half: f32 =
HALF`, `gain * HALF` with `gain` an f32, `f32(HALF)` and `u64(KIND)`
(which then cannot fail, when the number fits). A name given a type, as `const MARK: int = 5`,
is of that type, as every name is. It fits or it is refused
with the line a written number gets, which names it:

```text
`BIG` is 300: 300 does not fit in a u8 (0 to 255)
```

Everywhere else the name is an `int` or a `float`, as before.

## The converters

`zeno convert` writes Python's `a if c else b` and the `c ? a : b` of
C, JavaScript and Java in place as `if c { a } else { b }`. A choice
whose two values the language gives one type that Zeno would not (a
whole number and a float in Python, two types C makes one of its own)
stays kept.

## `match`

Since 0.50.0 `match` gives a value too, one value a case, with every
value handled and the same rules for types and owners:
[`match.md`](match.md).

## Not yet

`wait` inside a value.
