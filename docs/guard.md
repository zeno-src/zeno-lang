# A guard that must not hang: `examples/guard/`

[`examples/guard/`](../examples/guard/) is a pump's controller that
must not hang. The work runs every 10 ms and says that it ran. A guard
runs every 100 ms and feeds the board's watchdog, but only when the
work has run since the last feed. If the work stops, the watchdog
starts the board again within 400 ms. Each life leaves a mark in the
board's storage and takes it away when it stops in order, so the next
life knows whether the watchdog ended the last one, and then keeps the
pump off.

```text
zeno build --board boards/lm3s6965evb examples/guard/main.zeno
python3 tools/board.py --only examples/guard --board lm3s6965evb   # on QEMU, four lives
zeno test examples/guard                                           # the guard on the bench
```

## The files

| file | what it is |
|---|---|
| `guard.zeno` | the watchdog, the work and the guard as two tasks, the notes kept in storage (`begin` when a life starts, `leave` before it stops or restarts in order) |
| `main.zeno` | the firmware: commands on UART1 (`h` makes the work hang, `r` restarts in order, `s` stops in order), and a report of the work four times a second |
| `tests.zeno` | the guard on a computer, with the bench's clock and its count of bites |

## The watchdog

```zeno
from board import watchdog

let dog = watchdog(400 ms)

function guard() {
    if worked {
        worked = false
        dog.feed()
    }
}
```

`watchdog(400 ms)` starts the board's watchdog: from then on the board
starts again, as from its reset pin, when 400 ms pass with no feed.
Nothing stops it. After a restart it is off until the program starts it
again, which this one does where it starts ([`board.md`](board.md#the-watchdog)).

The guard feeds it only when the work has run since the last feed, so
a guard that keeps running while the work has stopped does not keep
the board alive. Feed well inside the time: a guard that fed a 400 ms
watchdog every 400 ms would be bitten, as on a chip.

What a life knows of the one before is what it left in the storage,
which outlasts a restart ([`storage.md`](storage.md#on-a-board)): a
mark while it runs, taken away when it stops or restarts in order. A
life that finds the mark was ended by the watchdog.

On a chip that runs alone, a program that ends, or stops at an error,
with its watchdog started is started again after the time. Under QEMU
or a debugger the end is the end.

## On QEMU

`tools/board.py` runs the firmware on QEMU's LM3S6965 with UART1 on a
socket, and sends each life its command once it has reported its work
twice: `h`, `r`, `h`, `s`. It prints:

```text
life 1: started in order
the work hangs
life 2: the watchdog started me, 1 so far; the pump stays off
restarting in order
life 3: started in order
the work hangs
life 4: the watchdog started me, 2 so far; the pump stays off
stopped in order
done
```

with `1 quarter seconds of work` and the like between. Four lives, two
of them begun by the watchdog. The check holds that each bite came at
least 300 ms after the work hung: the last feed was at most 100 ms
before it.

## On a computer

On a computer the commands are what is typed, and the program stops
when they end. The simulated board has a watchdog too, and looks at it
when the program sleeps or waits: a work that sleeps and never says it
ran is caught. A work that hangs in a loop that never sleeps, as `h`
makes it, is not: only a chip's watchdog catches that.

## On the bench

With the bench in use a bite does not end the program: the bench
counts it, and the time begins again ([`bench.md`](bench.md#the-watchdog)).
`tests.zeno` runs the tasks for two seconds of the bench's clock at a
time:

- while the work runs, the guard feeds it: 200 passes of the work, no
  bite;
- with the work stopped, a bite every 400 ms from the last feed: 5 in
  two seconds; with the work started again, the guard's next pass
  feeds it in time: 0, and 0 after;
- with the guard stopped, 5, and 0 once it runs again;
- the first life starts the pump, a life after a bite does not, and one
  after a stop in order does.

## Exercises

1. Make the guard feed only when the work has run at least five times
   since the last feed. How many bites does the first test see?
2. Have `begin` count the lives the watchdog began in a row, and keep
   the pump off for good after three.
3. Give the work a time of its own: if one pass takes more than 2 ms,
   it says so, and the guard does not feed. Try it on the bench with
   `bench.advance` inside the work.
