# A bench for the simulated board: the module `bench`

A control loop is tried on a bench: a supply on its inputs, a scope on
its outputs, a switch to turn it on. `import bench` is that bench for
the simulated board of `zeno run` and `zeno test`. A program, or more
often a test, says what each analog pin reads and holds input pins
high or low; it asks what each PWM pin was set to; and it owns the
clock. The program itself is not changed: it reads its pins and sets
its duty as it would on a real board, and the same file is built for
one.

The reasons for each choice are in chapter 78 of
[`decisions.md`](decisions.md).

## What there is

| Write | Does |
|---|---|
| `bench.voltage(0, 1.09 V)` | analog pin 0 reads this from now on: the converter of the simulated board (12 bits, 0 V to 3.3 V) gives the nearest step, so `voltage()` reads back `1.0903296703296703 V` |
| `bench.high(2)`, `bench.low(2)` | the outside holds pin 2 at that level; an interrupt that watches it counts the edge, as when the program drives it |
| `bench.is_high(13)` | the level of a pin now: what the program last drove it to, or what the bench holds |
| `bench.duty(9)` | the share of the time PWM pin 9 is on, as the program last set it, a `float`; `0.0` for one made and never set |
| `bench.frequency(9)` | the frequency it was made with, in `Hz` |
| `bench.advance(1 ms)` | moves the clock on by that much, rounded up to a whole microsecond |
| `bench.reset()` | undoes what the bench set: analog pins read by their level again, held levels are let go (a pulled input goes back to its pull, any other pin stays where it is), I2C and SPI devices are taken off, every serial port is its own again. Never the clock, and never what the program set |
| `bench.i2c_device(0, 0x48, [0x19, 0x80])` | a device on I2C bus 0 at that address, which holds these bytes in a row; with the bench in use it is the whole bus ([`i2c.md`](i2c.md)) |
| `bench.i2c_function(0, 0x48, respond)` | a device that is a function of the test |
| `bench.i2c_registers(0, 0x48)` | a copy of the bytes a device holds now |
| `bench.spi_function(0, 24, respond)` | a device on SPI bus 0 that listens while pin 24 is low; with the bench in use it is the whole bus ([`spi.md`](spi.md)) |
| `bench.serial_function(1, respond)` | the other end of serial port 1 is a function of the test: it is called once for each `write` or `write_bytes` on the port, with the bytes written, and the bytes it gives back arrive on the port ([below](#the-other-end-of-a-serial-port)) |
| `bench.serial_receive(1, bytes)` | these bytes arrive on serial port 1 now, after any that arrived before and are not read yet |
| `bench.watchdog_bites()` | how many times the board's watchdog bit since this was last asked: `0` when it was fed in time, or never started ([below](#the-watchdog)) |

Pins are named by their number, as `analog_pin(0)` and `pwm_pin(9, ..)`
name them. A time and a voltage may be in any unit of their kind:
`bench.voltage(0, 1090 mV)`, `bench.advance(50 us)`. (That holds for
every quantity a module of Zeno's own library takes; a function of the
program's own still wants the unit it says.)

A `table[u8]` ([`tables.md`](tables.md)) goes to a bus with the bench
in use as it goes to the board's: the bench's device is given a copy
of it, a `list[u8]` it may keep or change. So is every list a device
of the bench is sent, on a bus or a port: a list of a fixed length
goes to `write`, `write_read`, `transfer` or `write_bytes` in a test as
it does in the program ([`fixed-lists.md`](fixed-lists.md)).

What it cannot take is a `ValueError`, as with `pin()` and `serial`: a
voltage outside 0 V to 3.3 V, a pin the board does not have, `duty` or
`frequency` of a pin that is not a PWM pin, a time below zero.

```
error: uncaught ValueError: pin 8 is not a PWM pin: make it one with `pwm_pin(8, ...)` first
```

## The clock is the bench's

In a program that imports `bench`, time begins at 0 on its first line
and moves only when the program sleeps or waits, and by
`bench.advance`. A sleep, a ticker's wait, the pause of `tasks.run()`
and a `wait` in a task function move the clock and return at once.
So 200 ms of a loop that runs every 100 us take a moment of the
computer's, and every run is the same, to the microsecond.

```zeno
import bench
import time

print(time.now())        # 0 ms
time.sleep(1.5 ms)
bench.advance(50 us)
print(time.now())        # 1.55 ms
```

The clock only goes forward: `bench.reset()` does not touch it, since
the tasks hold times of it. A loop that spins until `time.now()` passes
a mark, and never sleeps, never ends: nothing moves the clock.

The bench reads the pins, so the board prints no line for them (`pin 9
pwm 0.25 at 1000 Hz`, `led on`): a loop that sets its duty every pass
would print thousands. Ask `bench.duty(9)` and `bench.is_high(13)`
instead.

## The watchdog

With the bench in use a bite of the board's watchdog does not end the
program. The bench counts it, and the watchdog begins its time again at
that moment, as it would in a board that started again (new in 0.28;
decision 88.3). `bench.watchdog_bites()` takes the count:

```zeno
import bench
from board import watchdog

let dog = watchdog(400 ms)
bench.advance(2 s)
print(bench.watchdog_bites())   # 5: at 0.4, 0.8, 1.2, 1.6 and 2 s
print(bench.watchdog_bites())   # 0: taken
```

A bite is when the time without a feed reaches the watchdog's time, so
the clock moving past five of them in one step is five bites. A guard
that feeds a 400 ms watchdog every 400 ms is bitten, as on a chip: feed
it well inside its time. `bench.reset()` leaves the watchdog as it is,
since the program started it. [`examples/guard/`](../examples/guard/)
tests a guard this way ([`guard.md`](guard.md)).

## A test with a model of the plant

`examples/supply/` is a buck converter's control loop:

- `supply.zeno`, the module: the state machine (`Off`, `SoftStart`,
  `Running`, `Fault`), `control()` with its PI controller, `clear()`
  and `report()`;
- `main.zeno`, the firmware: the loop every 100 us and a report every
  half second;
- `tests.zeno`, the bench: a model of the converter, 24 V in and a
  first-order output with a time constant of 10 ms into 2 ohm, run as
  a task every 100 us beside the loop.

```zeno
import supply
import bench
import tasks

let input = 24 V
let tau = 10 ms
let load = 2 ohm
let step_time = 100 us

var output = 0 V

function step() {
    output = output + (bench.duty(9) * input - output) * (step_time / tau)
    bench.voltage(0, output / supply.divider)
    bench.voltage(1, output / load * supply.shunt * supply.gain)
}

let plant = tasks.every(step_time, step)
let control = tasks.every(supply.period, supply.control)
let long = tasks.after(200 ms, tasks.stop)
```

A task is made once and started again (see [`tasks.md`](tasks.md)), so
the file makes them at the top, stops them, and each test starts the
ones it needs and calls `tasks.run()`, which returns when `long` stops
it. The four tests say what the numbers of the model say:

- with the duty held at 0.5 for 10 ms, the output is 12 V × (1 −
  0.99¹⁰⁰) = 7.6076 V, and the pin reads the nearest step under it;
- turned on, the supply passes SoftStart to Running and holds within
  1 % of 12 V after 200 ms;
- 9 A trips `Fault(TooMuch, ..)` at the next pass, with the duty 0.0;
- 14.6 V trips `TooHigh`.

```sh
zeno test examples/supply
zeno test --build examples/supply             # in C, with the collector
zeno test --build --llvm --no-collector examples/supply
```

Each takes well under a second, whatever it simulates.

This loop counts in doubles, as a computer or a chip with a float unit
does it best. On a chip with none, the same loop in whole numbers on a
ticker is [`loop.md`](loop.md).

The tasks are made in the order the world runs: the model moves, then
the loop reads it. In one pass of `tasks.run()` the tasks that are due
run in the order they were made.

## The other end of a serial port

On a computer every serial port is the terminal
([`serial.md`](serial.md)). That serves a slave: pipe the requests in,
read the replies. It does not serve a master, whose requests must be
answered, or not, or late. The bench plays the other end:

```zeno
import bench
from board import serial

let port = serial(1, 19200 baud)

function meter(sent: list[u8]) -> list[u8] {
    return [7, 3, 2, 0x09, 0x01]
}

bench.serial_function(1, meter)
port.write_bytes([7, 3, 0, 0, 0, 1])
while port.has_byte() {
    print(port.read_byte())
}
```

`respond` is a `function(list[u8]) -> list[u8]`; `[]` is silence. A
port the bench has given a function or bytes is the bench's from then
on, and not the terminal:

- `has_byte()` is `true` while bytes that arrived are unread;
  `read_byte()` gives them in the order they arrived; `ended()` is
  `false`, since a wire has no end. What is written goes to the
  function, or to nobody when the port has none.
- `read_byte()` with nothing to read would wait for ever: only the
  test could send more, and the test is the one waiting. It is a
  `ValueError`: `read_byte() on serial port 1 would wait for ever: the
  bench has no byte for it. Ask `has_byte()` first, or send bytes with
  `bench.serial_receive``. In a task, `wait until port.has_byte()`.
- A write to the same port from inside `respond` would answer itself
  for ever: a `ValueError` that says to give the bytes back instead.
  `bench.serial_receive` from inside `respond` is taken: its bytes
  arrive at once, so they come before the bytes `respond` gives back.
- Bytes arrive at once: the time a byte takes at a baud rate is not
  modelled. A reply that comes late is sent from a task of the test,
  `tasks.after(30 ms, late)`, where `late` calls
  `bench.serial_receive`.
- `tasks.run()` with only `wait until` tasks and nothing due moves the
  bench's clock 1 ms each pass, and goes round again: a test that waits
  for a byte that never comes runs for ever, as it would on the board.
  Stop it with a task of its own (`tasks.stop()`), as
  [`examples/meter`](../examples/meter) does.
- `bench.reset()` takes every function and every unread byte off: each
  port is the terminal again. A port number the board does not have is
  the `ValueError` that `serial` gives.

A port the bench has not touched is what it was, and a program that
imports `bench` and pipes bytes to a port reads them as before. Each
call of a port is the bench's where it is written, as a bus's is, so a
port's method cannot be taken as a value with the bench in use
(`let send = port.write` is refused): call it.

## Where it runs

`zeno run`, `zeno test`, `zeno build` for the computer (C or
`--llvm`, with or without a collector, `--firmware`, `--minimal`), and
`zeno test --build`. The playground takes it too: there a sleep moves
the clock instead of waiting.

A build for a board, `--board` (with or without a header of its own),
refuses it at the `import` line: a real board has real pins and a real
clock. Keep the bench in a test file, as `examples/supply/tests.zeno`
does, and build the firmware's own `main.zeno`. A build for another
language (`--target`) refuses it too.

A program that does not import `bench` is what it was, byte for byte:
its C has not a line of the bench.

## Left for later

- Registers and tickers get nothing from the bench: a test can read a
  register itself. Parity, stop bits and the time a byte takes are not
  modelled on a serial port.
- An error inside the bench names the line in `library/bench.zeno`,
  not the line of the program that called it.
- With `--minimal` a pin is not checked, as everywhere in that build.

## Exercises

1. Run `zeno test examples/supply`. Then make `ki` in `supply.zeno`
   ten times larger and run it again: which test fails, and what does
   the output do?
2. Add a test that turns the supply off (`bench.high(2)`) after it is
   Running, and checks that the duty is 0.0 at the next pass.
3. Put a step of load in the model: from 2 ohm to 1.5 ohm after
   100 ms. Does the supply ride through it, or trip? Work out the
   current first.
