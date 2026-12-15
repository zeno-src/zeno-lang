# Tasks that take turns: the module `tasks`

Firmware does several jobs at once by taking turns: a loop looks at
each job, does the ones that are due, and sleeps when none is.
`import tasks` is that loop, written once. A task is a function of the
program and what it waits for: a time, a queue with something in it,
or edges that a pin's interrupt counted. `tasks.run()` calls each task
that is due, one at a time.

**One thing runs at a time, and it runs until it returns.** Nothing
starts in the middle of anything else, so nothing is shared at the
same moment: there is no lock, no `volatile`, and no rule to learn
about them. The price: a task that never returns, or sleeps, keeps
every other task waiting. A task does a little and returns.

The reasons for each choice are in chapter 68 of
[`decisions.md`](decisions.md).

## The firmware way

```zeno
import tasks
from board import analog_pin, input_pin, pull_up, falling

let probe = analog_pin(0)
let button = input_pin(2, pull_up).interrupt(falling)
let readings: tasks.Queue[int] = tasks.queue(8)

function sample() {
    readings.put(probe.count())
}

function show() {
    let reading = readings.get()
    if reading is not none {
        print(reading)
    }
}

function pressed(edges: int) {
    tasks.stop()
}

tasks.every(10 ms, sample)          # a time
tasks.every(50 ms, show)            # takes what the queue holds
tasks.when_edge(button, pressed)    # edges the board counted
tasks.run()                         # until tasks.stop(), or nothing is left to wait for
```

This form works in every build, with no collector too, on a board and
on a computer. The queue is a `let` at the top of the file: the tasks
that put and the task that gets both reach it there. A task that
polls a queue takes its items up to one period late; that is the price
of this form.

A task's function may change what a `let` at the top of the file holds,
itself or through the functions it calls: take a job out of a list,
finish it, put one back ([`examples/worklist/`](../examples/worklist/),
[`worklist.md`](worklist.md)). With no collector each call of such a
function is held where it is written, as the change would be there: not
inside a loop that walks that `let` ([`one-owner.md`](one-owner.md)).

## A task that waits: `task function` (0.12.0)

A job that is a sequence in time (on, wait, off, wait; or read, wait
for the button, act) is easier to read in one function than split
over several tasks. Write `task` before `function`, and `wait` where
the job waits:

```zeno
import tasks
from board import led, input_pin, either

let button = input_pin(2).interrupt(either)

task function blink(period: ms, times: int) {
    for turn in range(times) {
        led.on()
        wait period
        led.off()
        wait period
    }
}

task function presses() {
    var seen = 0
    while seen < 5 {
        wait until button.edges() > 0
        seen += 1
    }
    print("pressed", seen, "times")
    tasks.stop()
}

blink(250 ms, 1000)
presses()
tasks.run()
```

- A call of a task function runs none of it: it makes the task, a
  `tasks.Task` (stop and start it as any other), and the loop of
  `tasks.run()` runs it.
- `wait 500 ms` gives the other tasks their turns, and the task goes
  on after the wait, counted from the clock at the `wait`. The time is
  in any unit of time: `wait 1 s`, `wait 250 us` (new in 0.16).
  `wait until condition` gives turns until the condition is true; the
  loop works it out once in each pass. Each `wait` gives the others a
  turn, even `wait 0 ms` and a condition that is true already.
- A task function ends at its last line or at `return`. It gives
  nothing back.
- `wait` stands in the task function's own lines: not in a function it
  calls, not in a function written inside it, not inside `try` or
  `unsafe`, and in a `for` only over `range(stop)` or
  `range(start, stop)` (use a `while` for anything else).
- **What a task keeps across a `wait`:** its parameters, and numbers,
  sized ints, quantities, `bool`, `str`, lists, dicts and `or none` of
  these. An object, a pin, a function or a `Resource` declared inside
  is refused: make it a parameter, or a `let` at the top of the file
  (with a collector, also `var p: Point or none = none`, tested after
  each `wait`).
  **With no collector** a task keeps only numbers, texts, `bool` and
  `or none` of these (a list is a top-level `let`, or a `tasks.queue`),
  and a task function cannot make a task of itself.
- While a `wait until` waits, `tasks.run()` does not return: it ends
  when `tasks.stop()` is called, or when every task has ended.
- **A test for `none` holds until the next `wait`.** After
  `if reading is not none {`, the lines of the block up to its first
  `wait` use `reading` as there; after the `wait` the task does not
  carry the test, and a use of it as if it were there is refused with
  that reason. Copy it into a `let` before the `wait`, or test it again
  after it. A variable declared `var last: int or none = none` and
  kept from turn to turn is tested in each turn as any variable is.
- A name declared twice (two loops `for i`, a `let x` in each branch
  of an `if`) is two variables, as in any function.
- A function written inside a task function cannot use a variable the
  task keeps across a `wait`: copy it into a `let` on the line before
  the function, and use that.
- In `zeno repl` a task function runs as in a file, if it is typed
  before any name is declared again (the REPL keeps what follows such
  a name in a block of its own).
- `task`, `wait` and `until` are not taken: a program's own variables
  of those names mean what they meant.

The compiler makes each task function into steps on the same loop
before any engine or build sees it, so it runs alike in `zeno run`,
every build, a board with no collector, and every `--target` but the
page (decisions chapter 71).

## `tasks.when`: the shorter form, where there is a collector

```zeno
import tasks

let readings: tasks.Queue[int] = tasks.queue(8)

function show(reading: int) {
    print(reading)
}

tasks.when(readings, show)          # called with each item, oldest first
readings.put(3)
readings.put(4)
tasks.run()
```

`tasks.when` hands each item to its function as soon as the loop gets
to it. A build with no collector refuses it, at the call: the program
holds its queue to put into it, and the loop would hold the same queue
to take from it, and with no collector a value has one owner (68.9).
Write the firmware way there.

## What there is

| Written | Does |
|---|---|
| `tasks.every(period, do)` | calls `do` that often, the first time one period from now. The time is in any unit of time, `1 s` or `500 us` as well as `20 ms`, and comes first, as in `web.every` |
| `tasks.after(delay, do)` | calls `do` once, that much later. `0 ms` is due at once |
| `tasks.queue(size)` | a `tasks.Queue[T]` that holds at most `size` items. Its type is the one the `let` declares |
| `queue.put(item)` | puts the item last and answers `true`; on a full queue it puts nothing and answers `false`. Nothing grows |
| `queue.get()` | the oldest item, taken out of the queue, or `none` when it is empty |
| `queue.count()` | how many items it holds now |
| `tasks.when(queue, do)` | calls `do` with each item, in the order they were put (not with no collector) |
| `tasks.when_edge(interrupt, do)` | calls `do` with the number of edges that came, in the loop and never in the interrupt ([`interrupts.md`](interrupts.md)) |
| what each of those gives | a `tasks.Task` |
| `task.stop()` | the task is not called again until it is started |
| `task.start()` | the task waits again from now, whether it had run, was stopped or was still waiting |
| `tasks.current()` | the task whose function is running now |
| `tasks.run()` | the loop. It returns when `tasks.stop()` is called or no task is left that can ever be due |
| `tasks.stop()` | ends the run once the task that is running returns |

Any unit of time goes where the call is written: `tasks.every(1 s,
blink)`, `tasks.after(delay = 2 min, f)`. A time that is not one is
refused: `` `period` of `tasks.every` should be a time, such as `500
ms`, but this is a quantity in V ``. `tasks.every` kept in a variable
and called through it takes any time too; called through a parameter
whose type is written, `function(ms, take function()) -> tasks.Task`,
it wants what that type says, as any function does.

A function given to a task declares no error: `function()` for
`every` and `after`, `function(T)` for `when`, `function(int)` for
`when_edge`. In a firmware build and with no collector one that says
`raises` is refused by its type, so an error is caught inside the task
that can have it. An ordinary build and `zeno run` take it, and an
error that leaves the task ends the program at the line that raised
it. An error that no function declares, such as an item past the end
of a list, ends the program with its message, as it does anywhere.

## Make tasks once, and start them again

A task made is never given back, in any build. When it stops, or a
task of `after` has run, its place in the loop's list stays, and the
loop passes over it. A program that makes a task for every press of a
button grows until its memory is out. So make the tasks once, at the
top, and start them again:

```zeno
import tasks
from board import input_pin, pull_up, falling

let button = input_pin(2, pull_up).interrupt(falling)

function settled() {
    print("pressed")
}

let quiet = tasks.after(20 ms, settled)
quiet.stop()

function bounced(edges: int) {
    quiet.start()                    # 20 ms from now, again at each edge
}

tasks.when_edge(button, bounced)
tasks.run()
```

A button bounces: one press is several edges within a few
milliseconds. Each edge starts `quiet` again, so it runs once, 20 ms
after the last edge.

A task's place cannot be given back because with no collector a
function cannot take an item out of a list at the top of its file: the
loop may be inside that very task when it stops (68.10). `start()`
changes only numbers, so it works everywhere.

## A task that stops itself

```zeno
import tasks

var count = 0

function blink() {
    count += 1
    print("blink", count)
    if count == 3 {
        tasks.current().stop()
    }
}

tasks.every(100 ms, blink)
tasks.run()
```

`tasks.current()` is the task that is running. The task's own handle
cannot be named there: `let blinking = tasks.every(100 ms, blink)` is
the line that first uses `blink`, so `blink` cannot use `blinking`,
which is declared on that line. Outside a task, `tasks.current()` ends
the program with its message.

## The order, and a task that is late

- Tasks that are due together run in the order they were made.
- A pass of the loop looks at the tasks that were there when it
  began. A task made during a pass is first looked at in the next, so
  an `after(0 ms)` that makes another starves nobody.
- A task of `when` takes one item a pass: the other tasks that are
  due get their turn between two items.
- **A task that is late runs once.** `every` is due again one period
  after it was last due. When that moment has already passed, it is due
  at the next such moment still to come. A loop that was held up does
  not run a task five times in a row to catch up. The task is not told
  that it was late, or how many periods it missed: a loop that must
  know keeps a [ticker](ticker.md), whose `wait()` says so.
- When nothing is due, `tasks.run()` sleeps until the next time
  something is, and at most `1 ms` while a task waits for edges.
- **Tasks count in whole microseconds.** A time is rounded up to the
  next whole microsecond where it comes in, so `1.1 ms` may be 1101 µs
  (its double is a hair above 1100), and a time below one, such as
  `0.0004 ms`, is one: never early, and no period is zero. A time
  written in another unit reaches the loop in `ms` and may gain a
  microsecond the same way (`4001 us` waits 4002 µs), never early. A time too long to count (from about 146,000
  years, infinity and not-a-number among them) is never due. The loop
  itself does no arithmetic on doubles (decision 73).
- `tasks.run()` can be called again after it returned, and goes on
  with the tasks that are there. `tasks.stop()` with no run going does
  nothing.

## What ends the program

These have no meaning, and no caller could mend them, so the program
ends with a message that says what was asked:

```
error: `tasks.every` was given a period of 0 ms, and a task can only be due again after a time above 0 ms
```

A period of `0 ms` or less for `every`, a delay below `0 ms` for
`after`, `tasks.current()` outside a task, and `tasks.run()` inside
one. The message names no line of the program: it is written by the
library, which ends the program at once.

In `zeno repl` these end the session, where a mistake does not.

## Where it runs

Everywhere a program runs: `zeno run`, every build of `zeno build`, a
board, and every target of `--target` but one. A page (`--web`,
`--target html`) cannot have `tasks`: the loop sleeps until the next
task is due, and a page that sleeps stands still. A page has a loop of
its own, `web.every` and `web.after` ([`web.md`](web.md)).

`tasks` is written in Zeno, in `library/tasks.zeno`, and only what a
program uses is put into it: a program without `when_edge` has nothing
of the board in it. It uses `time` and `program`, so a program that
imports `tasks` cannot have a variable called `time` or `program`. A
program's own `tasks.zeno`, or a package called `tasks`, still wins
over the one that comes with Zeno.

## Left for later

`wait` inside `try`; a task function that keeps an object;
`tasks.when` with no collector, which
needs a value two may hold; a task's place used again; a task due on
every pass; sleeping with the processor stopped until the next
interrupt; `tasks` on a page; two processors at once.
