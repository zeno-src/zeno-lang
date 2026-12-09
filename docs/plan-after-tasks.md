# The plan after tasks: one small row, then a task that waits

This page builds nothing. It says what is built after
[`plan-tools-and-tasks.md`](plan-tools-and-tasks.md), in what order,
and how. The reasons for the choice are chapter 70 of
[`decisions.md`](decisions.md), whose text is at the end of this page
for the builder to put there.

It was written on 2026-12-08, against `next-0.11.0` at `236c22b`
(0.9.0 not yet tagged, 0.10.0 and `tasks` built and accepted on their
branches). "How the work is done", "The rules every part keeps" and
"What done means" of the page before this one stand, with one change
(70.1): a release is no longer asked of the owner.

| | Part | Asked for with | Version | Chapter |
|---|---|---|---|---|
| A1 | Every case of an enum | `Reply.cases` | 0.11.0 | 69 |
| ~~A2~~ | ~~An enum case as the key of a dict~~ (struck) | `dict[Reply, int]` | later | |
| ~~A3~~ | ~~The clock as a whole number~~ (struck) | `time.ticks()` | with the board's contract | |
| B | A task that waits in the middle (14.2) | `task function`, `wait` | 0.12.0 | 71 |
| C | The layout of an object | a word on the class | 0.13.0 | later |

## The order of the releases

1. `v0.9.0` is tagged at `032c44b`.
2. `next-0.10.0` goes onto `main`; green; **0.10.0 is released.**
3. `next-0.11.0` goes onto `main` with part A; green; **0.11.0 is
   released.**
4. Part B is built on `main`, or on a holding branch while a release
   is being checked; **0.12.0.**

Each release when: every part accepted by the planner, every finding
mended, board, minimal, plain, refused and targets green on the
commit, `trial.yml` green on Windows and macOS on that exact commit,
the notes with the counts, the book and the site up to date. The
builder tells the planner before each tag.

## Part A: rows of `missing.md` that need no word

**A1** is ruled (the eight points sent on 2026-12-08).

**A2. An enum case as a key: struck (Changes 19 of `plan-tools-and-tasks.md`).** The page took
it for a small row that needs no runtime. Building showed otherwise:
printing a dict, `keys()`, a `for` over it and the message for a key
that is not there are done by each runtime from the value, not from
the type, so it is a third kind of key in sixteen runtimes (the
interpreter, the VM, the C runtime that C and LLVM builds share, and
the twelve target runtimes), each held to the rule that a program
using nothing new has its runtime byte for byte. What it gives is
small: a list indexed by `int(case)`, made from `Reply.cases`, does the
work today, and is how a board would write it anyway. The design is
kept for the day it is built: the key is the enum and the case's
number; C and LLVM keep the pointer to the case's one fixed value,
hashed and compared by its number, with the enum's own function to
show it; `keys()` gives the case back. Later, with the next change
that touches every runtime's dict.

**A3. `time.ticks()`: struck (Changes 20 of `plan-tools-and-tasks.md`).** The row exists for one
reason: a board that counts whole ticks and has no float unit. What
each runtime has today, read before building:

| Runtime | `time.now()` today | A whole clock it has |
|---|---|---|
| interpreter (`builtins.rs`, `board::now`) | f64 | `Instant`, whole ms |
| VM, Rust and wasm targets (`runtime.rs`) | f64 from `Instant` | `Instant`, whole ms |
| C runtime (C, LLVM, firmware, no collector) | `zeno_board_now()`, a double: `clock_gettime`, `QueryPerformanceCounter`, or the board header's own | on a computer the same calls in whole numbers; **on a board none**: the contract has only a double |
| Go, Java, C#, C++, PHP, Ruby, Dart, Kotlin, Python | float | a whole monotonic clock each |
| JavaScript, TypeScript, a page | `performance.now()`, a float | none |
| Lua | a float | no monotonic clock at all |

Natively it is a line in sixteen runtimes, and on a board it would
still go through a double. Written in Zeno over `time.now()` it still
pays the soft-float divide, so it gives a board nothing, and on a
computer `int(time.now() / 1 ms)` is already one line: a second way to
write something. The real row is in the board's contract: an optional
whole clock a board header may give, the C runtime using it, and
`tasks` counting in it so that the loop of a board needs no float at
all. That is one piece of work with a design of its own, beside part C.

Nothing else joins 0.11.0. Text over several lines, a set, a queue and
a heap in Zeno, the date and the time of day are good rows, and wait
for 0.12.0 or after: a release that keeps growing is never checked.

## Part B: a task that waits in the middle (14.2)

**The design** is 14.2 of [`plan-9-14.md`](plan-9-14.md): a function
that can stop in the middle and go on later, made by the compiler into
an object with its variables as fields and a number for where it is,
before any engine sees it, running on `tasks` as it stands.

```zeno
import tasks
from board import pin

let led = pin(13)
let readings: tasks.Queue[int] = tasks.queue(8)

task function blink(period: ms) {
    while true {
        led.toggle()
        wait period                  # the others run meanwhile
    }
}

task function report() {
    var seen = 0
    while true {
        wait until readings.count() > 0
        let reading = readings.get()
        seen += 1
        print(seen, reading)
    }
}

blink(500 ms)                        # makes the task; nothing of it runs yet
report()
tasks.run()
```

**Settled here.**

1. **No word is taken.** `task` is read as this only straight before
   `function` at the top of a file; today that line is a mistake, so
   no program changes. `wait` is read as this only inside a task
   function, at the start of a statement, when what follows on the
   line cannot go on an expression statement: a number, a name, a
   text. `wait(x)`, `wait = 3` and `wait.x` are what they were, and a
   program's own `wait` wins. `until` is read only straight after such
   a `wait` with something after it on the line.
2. **What a task function is.** At the top of a file; not a method,
   not inside a function, not generic. It gives nothing back and
   declares no error. `return` alone ends it.
3. **A call makes the task.** `blink(500 ms)` works out its arguments,
   makes the task and gives a `tasks.Task`. No line of the body runs
   at the call: it first runs in `tasks.run()`, in the order made, as
   a task of `after(0 ms)` would. The task takes its arguments, by
   the rule of a function that is kept (56.8).
4. **`wait` a time.** The task goes on in the first pass at or after
   that time from now, never early.
5. **`wait until` a condition.** The condition is worked out once in
   each pass, in the task's turn, and the task goes on in the turn
   where it is true.
6. **Every `wait` gives the others their turn.** `wait 0 ms`, and a
   condition that is true already, still go on only in the next pass.
   So a loop with a `wait` in it starves nobody, and where a task can
   be left is seen in its text.
7. **Where `wait` may stand:** a statement of the task function's own
   body, also inside `while`, `if` and `else`, `case`, and a `for`
   over numbers. Not inside `try`, not inside a function written in
   it, not in an expression, not in a function it calls. Each refusal
   names what to write. A `for` over a list with a `wait` inside is
   refused in this version, with the loop over numbers as the advice,
   unless the builder shows it costs nothing new.
8. **A function that a task function calls cannot wait.** Only the
   text of a task function shows where it stops. A task function that
   calls a task function makes a second task (point 3); it does not
   wait for it.
9. **A variable used after a `wait` is kept by the task.** With no
   collector the task owns it, and one that only looks at something
   cannot be kept across a `wait`; the message is the one a kept
   function gets. A `Resource` cannot be kept across a `wait` in this
   version (59.2: a resource lives in a `let` or a parameter).
10. **`stop()` and `start()`.** A stopped task does not go on.
    Started, it goes on where it was, its `wait` beginning anew: a time
    from now, a condition from the next pass. A task function that has
    returned is over, and `start()` on it does nothing.
    `tasks.current()` works inside one.
11. **A place for each call, for good** (68.10). So a task function
    is called once and loops; the page says so beside its first
    example, with the loop that waits for an event as the way.
12. **The loop.** While a task waits for a condition the loop cannot
    know when it comes, so it sleeps at most `1 ms`, as with edges.
13. **How it is built.** A change of the tree after checking, as
    `Reply.cases` is: no engine, no target and no runtime learns
    anything, so it runs wherever `tasks` runs and is refused where
    `tasks` is. The record of uses and the marks of `--debug` are made
    from the program as written, so rename, hover and stepping keep
    their lines.

**The builder says first, before any code:**

- what the tree can hold for a variable that is kept and has no value
  until its line runs: an object has no empty value, and no engine
  may learn a new kind of field. If it cannot be held, the rule
  becomes: such a variable is a number, a bool, a text, a list, a
  dict or `T or none`, and an object comes in as a parameter. Say
  which, with the message;
- how a class the compiler makes can be what the loop of
  `library/tasks.zeno` holds, whose interface is private to that file;
- how a `while` with a `wait` in it is written as steps without a
  jump, and what `break`, `continue` and `return` become;
- what `zeno fmt`, the REPL's test for an entry that is whole, and
  completion do with `task function` and `wait`;
- whether `tools/same.py` holds: a program with no `task function` is
  the same byte for byte.

**Tests.** A targets program with the two tasks above and a third that
ends; the order of turns shown by tasks made due before `run`, and
time checked one way only (68.3). The same on the emulated Cortex-M3
with no collector: a task function that blinks, one that waits for
edges, ten thousand turns, the pool's high-water the same after 100
and after 10,000. Each refusal of points 1, 2, 7, 8 and 9 in every
build. A program with its own `task` and `wait` names, in targets.

**The page** is a section of `docs/tasks.md`, first after "The
firmware way". The README's row for `async` and `await` says what
Zeno has. The book's chapter on tasks is written with 0.12.0.

**Left for later.** Waiting for another task to end; a `wait` inside
`try`; a `Resource` across a `wait`; a `for` over a list across a
`wait`; a method as a task function; a value handed back.

## Part C: the layout of an object

`missing.md` part 2: a frame or a register block as a class whose
fields lie in a promised order, with no gaps, and fields of a few
bits. It is the next row a board asks for. It is designed when part B
is accepted, on its own page, and not before: it needs a word on the
class, and what bytes mean on fifteen targets.

Designed 2026-12-09 on [`plan-layout.md`](plan-layout.md): `packed
class`, version 0.13.0, decisions chapter 72.

## Changes to this plan

### 1. Part B, 2026-12-08: what the tree can hold, and how the loop holds a task function

The builder's five answers, ruled yes (decisions 71.2 to 71.4):

1. **A kept variable** (one used after a `wait`) is a field of the
   object the compiler makes, and starts as a value no line can read:
   zero of a number, a sized int or a quantity; `false`; `""`; `[]`,
   `[:]`, a list of a fixed length of its zeros; `none` for `T or
   none`; the first case of an enum whose cases carry nothing. An
   object, a pin or a value of the board, a function, an enum value
   whose case carries values and a `Resource` cannot be kept: refused,
   with "make it a parameter, or `T or none`". A parameter is always
   kept. The page says, beside its first example: a task keeps
   numbers, texts, lists and `or none`; anything else is a parameter
   or a `let` at the top of the file.
2. **The loop holds it** through `private class Steps is Waiting` and
   `private function steps(step: take function(ms, bool) -> ms)` in
   `library/tasks.zeno`, reached by the join when the program has a
   task function. One closure owns the object; `going = false` only
   works out a `wait until`'s condition, in `Steps.due`, so a condition
   that does not hold is not a turn. The numbers below zero (`asks()`,
   `over()`) and `holds()` are named in one place, at the top of the
   part, as functions, so a program with no task function has none.
3. **Steps without a jump:** one dispatcher loop over `self.at`; only a
   statement that holds a `wait` is cut.
4. `zeno fmt`, the REPL and completion learn nothing but the printing
   of the two forms; the editor and `--debug` work on the program as
   written.
5. `tools/same.py` must show that a program with no task function is
   unchanged.

Settled with them: (a) a `wait` of a time counts from the clock when
the `wait` is reached; (b) a time below zero ends the program as
`after` does, and what is not a time after `wait` or not a bool after
`until` is refused by its type, in words that show both forms; (c) the
condition of `wait until` cannot raise: a call in it that declares an
error is refused, with the advice to wait on a variable the task sets
inside a `try`; (d) a fault inside a step names the line as written;
(e) a condition is worked out in the task's turn, so a task made
earlier that makes it true is seen in the same pass, one made later in
the next.

Before the rewrite, the form it makes was written by hand
(`b-by-hand.zeno`: three task functions) and ran the same under `zeno
run`, the VM, C, firmware, LLVM, no collector, `--minimal`, the two
emulated boards and nine targets. Nothing was refused.

## Decisions chapter 70, for the builder to put in `decisions.md`

## 70. After tasks: releases that are not asked for, and a task that waits

On 2026-12-08 the tools of 0.10.0 and the module `tasks` were built
and accepted. This chapter is what is built next, and why. How is
[`plan-after-tasks.md`](plan-after-tasks.md).

### 70.1 A release is made when it is green

**The rule.** A release is no longer put to the owner. It is made when
every part is accepted, every finding is mended, and every workflow
and both trials are green on the commit.

**Why.** The owner said so on 2026-12-08, after the third time he was
asked for 0.9.0: do all of it, and do not ask. What he was asked each
time was already decided by the checks. What still needs his hands is
written down and passed by.

### 70.2 A task that waits is built, as 0.12.0

**The rule.** 14.2 is built: `task function` and `wait`.

**Why.** It was put off for three reasons (66.4), and each has an
answer now. *It needs new words:* both can be read only where today's
compiler finds a mistake, so no word is taken from any program.
*What a `wait` inside a called function means:* nothing; it is
refused, so that where a task stops is always seen in its own text.
*Whether it is needed is seen from programs written with 14.1:* they
are written. A blink with a long and a short pause is two functions or
a flag, a debounce is a task made stopped and started from another,
and a task cannot name its own handle. Each is correct and none reads as what it does. And 14.1 found
that a task's place is kept for good (68.10): a function that loops
and waits is one place for the life of the program, which is exactly
what that limit asks a program to be.

**Why it costs no engine anything.** It is a change of the tree into
what 14.1 already runs. Fifteen targets and four engines learn
nothing.

### 70.3 A place used again, and `tasks.when` with no collector, are not built

**The rule.** Both stay as 68.9 and 68.10 left them.

**Why.** Each needs a value that two may hold, or a function that
takes an item out of a list at the top of its file. Either is a new
rule of one owner, the part of the language that took longest to get
right (chapters 5 and 56). `start()`, a queue with a task that gets,
and now a task that waits cover what programs asked of them. They are
looked at again only if a program written with 0.12.0 cannot be
written without them.

### 70.4 One small row goes into 0.11.0, and no more

**The rule.** `Reply.cases` joins 0.11.0. Every other row waits.

**Why.** Three rows were chosen, as asked for by firmware, needing no
word, and small. Two of the three were not small once the runtimes
were read. An enum case as a key of a dict is a new kind of key in
sixteen runtimes, and a list indexed by `int(case)` does its work
today. `time.ticks()` over `time.now()` would give a board nothing,
since it still pays for the float; the whole clock a board needs is a
change of the board's contract, with a design of its own, beside the
layout of an object. Both were chosen from the rows of `missing.md`
and not from the code. A release that keeps taking rows is never checked;
0.9.0 stood open for two weeks.

### 70.5 The layout of an object comes after, on its own page

**The rule.** Part C is designed when part B is accepted.

**Why.** It is the largest thing a board still lacks, and it is not
small: a word on a class, bits, and what a byte order means on every
target. Designing it beside part B would give two half-read designs.
