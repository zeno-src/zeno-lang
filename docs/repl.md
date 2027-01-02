# The REPL: `zeno repl`

`zeno repl` lets you type Zeno a line at a time, and each line runs as
soon as it is typed. It is for trying a function, seeing what a value
is, or finding out what a part of the library does, without writing a
file first. This page says how it behaves, the one rule where it
differs from a file, and walks through `src/repl.rs`.

The decisions are 67.25 to 67.31 in [`decisions.md`](decisions.md).

## A first session

```text
$ zeno repl
> 1 + 2
3
> let names = ["Ada", "Bo"]
> names
["Ada", "Bo"]
> function greet(name: str) -> str {
.     return f"Hi {name}"
. }
.
> greet("Ada")
"Hi Ada"
> import math
> math.sqrt(2.0)
1.4142135623730951
```

A line that leaves no bracket open is an **entry**, and runs at once. A
line that leaves a `{`, a `(` or a `[` open begins an entry of several
lines: the prompt becomes `. ` and stays so until the brackets are
closed **and an empty line** is typed. That empty line is what lets two
functions be one entry, and an `else` or an `except` begin on the line
after a `}`.

An entry that is an expression shows its value, as a list shows the
items in it, so a text has its quotes. `none` shows nothing, so
`print("hi")` shows only what it prints. The end of the input ends the
REPL: Ctrl-D, or Ctrl-Z and Enter on Windows. So does `program.exit(n)`,
with that number. There is no word that ends it and no commands of its
own: a name such as `exit` is a program's to declare.

Since 0.106, Ctrl-C while an entry runs stops that entry, at its next
round of a loop or its next call, and the REPL goes on (decisions 166):

```
> var n = 0
> while true {
.     n += 1
. }
.
^Cerror: stopped: Ctrl-C was pressed while this ran. The REPL goes on
 --> repl:1:1
> n > 0
true
```

What the entry did before it was stopped is kept, as for an entry that
stops with an error. At the prompt, Ctrl-C ends the REPL, as before.

## The one rule where it differs from a file

**A name declared again takes the place of the old one for every entry
after it.** A function entered before it goes on meaning the old one,
since that is what it was checked against:

```text
> let rate = 2
> function cost(n: int) -> int {
.     return n * rate
. }
.
> let rate = 3
> cost(10)
20
> rate
3
```

In a file, `rate` declared twice at the top is a mistake. In the REPL
the second `rate` is a new name, and `cost` still means the first.

**A function can call only what was entered before it.** In a file, a
function may call one written further down. In the REPL the one further
down has not been typed yet, so two functions that call each other go
in one entry:

```text
> function even(n: int) -> bool {
.     if n == 0 {
.         return true
.     }
.     return odd(n - 1)
. }
. function odd(n: int) -> bool {
.     if n == 0 {
.         return false
.     }
.     return even(n - 1)
. }
.
> even(10)
true
```

Everything else is what it is in a file. Each entry is checked
together with every entry kept before it, by the same checker `zeno
run` uses, so a mistake that a file would show the REPL shows too.

## Mistakes and errors

A **mistake the checker finds** is shown as `zeno check` shows it, with
the line counted in the entry, and the entry leaves nothing behind:

```text
> let b = "x" + 1
error: `+` does not work between str and int
 --> repl:1:9
  |
1 | let b = "x" + 1
  |         ^

1 error found. Nothing was run.
> b
error: `b` is not defined
...
```

An **error while an entry runs** is shown as `zeno run` shows one that
nobody caught, and the REPL goes on. What the entry did before the
error is done and stays; the statement that failed, and those after it,
are taken out, so a `let` that did not get its value declares nothing.
The functions, classes and enums of the entry stay, since they were
declared before anything ran.

```text
> for i in [1, 2, 0] {
.     print(10 / i)
. }
.
10.0
5.0
error: uncaught ZeroDivisionError: division by zero
 --> repl:2:11
...
```

What is printed goes to the standard output; mistakes and errors to the
error stream.

## `import`, tests and resources

`import` is what it is in a file, and a module is looked for in the
folder `zeno repl` was started in. A module's own lines run once, with
the entry that first imports it; an `import` typed again does nothing.

A `test` is refused, with a message that names `zeno test`: a test
belongs in a file.

A resource (an object of a class that `is Resource`, see
[`resource.md`](resource.md)) made by an entry lives to the end of the
REPL, as one made at the top of a file lives to the end of the file,
and is released then, the last made first. `program.exit` releases
nothing, as in a file.

## A file of entries

The prompts are written only when the input is a terminal, and what an
entry prints is the same either way, so a file of entries is a test:

```sh
zeno repl < session.txt
```

`zeno repl` takes no file and no option: `zeno repl session.zeno` is
refused with a message that names `zeno run`.

## How it works

`src/repl.rs` keeps the entries, and `interpreter::Entries` keeps the
interpreter that ran them.

**Checked as a whole.** The text the checker reads is every kept entry
put together, with every `import` line at the top (an `import` cannot
be written inside a block):

```text
import math          <- every import of every entry
let rate = 2         <- entries, in the first block
function cost(n: int) -> int {
    return n * rate
}
if true {            <- `rate` is declared again: a block inside
let rate = 3
cost(10)             <- the new entry
}
```

An entry goes in the block of the entry before it, unless it declares a
name that block already spells, in a declaration or a use; then it goes
in a new block inside. A name declared again in a block hides the one
outside, which is the rule above, and a function hoisted in the same
block cannot be seen by an entry that meant another of that name. So
the blocks are as deep as the names declared again, and a session of
2,000 entries is checked in a few seconds.

The checker gives a place in the joined text; `Joined::origins` says
which entry and which line of it each line came from, and the message
shows that line, as `repl:2:11`.

**Run a piece at a time.** Only the new statements run: those of the
new entry, the lines of a module no entry imported before, and the new
`import` lines. They run in the interpreter's scope for the entry's
block, which opens a scope inside the last one when the entry opens a
block inside the last one. `Entries::enter` declares the functions,
classes and enums first, as a block does, then runs each statement, and
works out the last one when it is an expression. A run error gives back
which statement stopped, and `what_ran` takes that statement and those
after it out of the entry's text.

**The whole REPL runs on the interpreter's own thread**, with its deep
stack, since the parser and the checker go one level deeper for each
block (`interpreter::on_big_stack`).

## Left for later

- Editing the line, and going back to the lines before it.
- A module read again after its file changed.
- A REPL in the playground.

## Things to try

1. Type `let xs = [3, 1, 2]`, then `xs.sort()`, then `xs`. Why does the
   second line show nothing?
2. Enter `function twice(n: int) -> int` with its body, then
   `let twice = 4`, then `twice`. Now call the function. What does the
   message say, and why?
3. Write three entries in a file, one with a mistake in its second line,
   and run `zeno repl < file`. Which line does the message point at?
