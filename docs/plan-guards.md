# Part AY: a test after a pattern

Written on 2026-12-22, after the code was read. Version 0.61.0,
decisions chapter 122, branch `next-0.61.0` on top of `next-0.60.0`.

**Why this part, and why now.** A `case` says what a value looks like,
and nothing else. A program that has to ask one more thing of it (is
the reading over the limit, is the frame for this address, is the
count of a `Burst(n)` more than the buffer holds) splits the case in
two: a `case` that gives the name, and an `if` inside it with an `else`
that repeats what the cases below it do. Or it gives up the `match` for
a chain of `if`s that names the value again on every line. Rust, Python,
Swift, Scala, C# and Kotlin all have the test (`n if n > 5`, `when`).
It is the first row left in chapter 117 (117.10) and in
[`match.md`](match.md), and since 0.56 a `case` can be a range and a
`const`, so it is the one thing a reader of a protocol still writes
twice. It needs no board, no new built-in and no runtime function: each
engine already tests a pattern and goes on to the next case when it
fails, and a test after it fails the same way.

## Settled

1. **`case pattern if test { ... }`**, in the statement and where a
   value is chosen. *Why `if`:* it is a word already, read as it is
   read everywhere else, and it is what Python and Rust write. The test
   comes after every pattern of the case (`case 1, 2 if busy`), after
   a range (`case 0x30 to 0x39 if strict`) and after `_`.
2. **The test is a `bool`**, as the condition of an `if` is, and it
   sees the names the pattern gave. A test that says `x is not none`
   tells the case what an `if` would tell its block.
3. **The case is taken when the pattern fits and the test is true.**
   When the test is false the next case is tried, as if the pattern had
   not fitted. The cases are tried from the top, and a test is worked
   out only when its pattern fitted.
4. **A case with a test covers nothing.** It never counts as a case
   for every value, never as the case of an enum's case, of `true`, of
   `false` or of `none`: a `match` with such cases still needs what it
   needed without them. *Why:* whether a test is true is known only
   when the program runs. So `case n if n > 5` above `case _` is not a
   case that can never be taken, and `case none if x` does not tell the
   cases below it that the value is there.
5. **The test only looks.** It may not give a value away, and while it
   runs the matched value is looked at, whether or not the pattern
   gave a name: a test that takes from the matched list, or gives away
   the matched object, is refused. *Why:* when the test is false the
   next case reads the value, and every name around the `match`, as
   they were. A `pop()` in a test would change what the next case
   sees, and with no collector a value given away there would be read
   after it was given.
6. **Every engine and target, the same.** The interpreter, the VM, a
   C build, LLVM, `--firmware`, `--no-collector`, `--minimal`, a board
   and the thirteen languages. A program with no test after a pattern
   is the same byte for byte: the made code changes only for a `match`
   that has one.
7. `zeno format` keeps the test where it is written; `zeno convert`
   keeps doing what it did (a Python `case` with `if` keeps its
   function as Python); the editors colour it already, as `if`.

## Tests

- `tools/targets/edge-guards.zeno` in every engine, build and language
  that is installed: a number, a range, several patterns, an enum
  case with values, `none`, `_` with a test, a test false then true in
  the next case, a test that calls a function, a `match` that gives a
  value and one that is a statement, a test inside a loop with `break`
  and `continue` in the case.
- Checker tests: a test that is not a `bool`, a case after a `case _ if
  ...` that is taken, an enum not covered because its case has a test,
  a test that pops or gives away.
- `tools/board.py`: the new example on QEMU's two boards.
- An example: a charger's limits, read off a reading's state.

## Left for later

A test in a `case` of `zeno convert`'s Python; a test that changes what
it looks at in a build with a collector, where it would be safe.
