# How the board and the clock work

`examples/blink.zeno` was written on the first day, before there was a
lexer. It is the program Zeno is for:

```
from board import led
from time import sleep

while true {
    led.toggle()
    sleep(500 ms)
}
```

It runs now.

```sh
cargo run -- run examples/blink.zeno                           # stop it with Ctrl-C
cargo run -- build --firmware --no-collector examples/blink.zeno   # blink.c, and ./blink
```

```
led on
led off
led on
...
```

A computer has no LED on pin 13, so the board is a **simulated** one.
It prints a line each time a pin changes level, which is what a logic
analyser clipped to the pin would show. The same program, compiled,
can have a real board put underneath it without changing a line of
Zeno. This page is about how both of those work.

## Two modules

| | | |
|---|---|---|
| `board` | `led` | the pin the LED is on |
| | `pin(7)` | the pin with that number. A `ValueError` if the board has none |
| | `register(u32, 0x4002_0014)` | the register at that address, read and written inside `unsafe { }` ([`unsafe.md`](unsafe.md)) |
| | `input_pin(2, pull_up)` | the pin with that number, as an input the program reads ([`inputs.md`](inputs.md)) |
| | `serial(1, 115200 baud)` | the serial port with that number, at that speed ([`serial.md`](serial.md)) |
| | `analog_pin(0)` | the pin with that number, as one whose voltage is read ([`analog.md`](analog.md)) |
| | `pwm_pin(9, 1 kHz)` | the pin with that number, switched at that frequency and on for a share of the time ([`pwm.md`](pwm.md)) |
| | `ticker(10 ms)` | a steady beat a loop waits for, which says when the loop was late ([`ticker.md`](ticker.md)) |
| | `storage(64)` | the first bytes of the board's storage, which outlast a reset ([`storage.md`](storage.md)) |
| | `i2c(0, 100 kHz)` | the I2C bus with that number, at that speed: the sensors and memories on its two wires ([`i2c.md`](i2c.md)) |
| | `spi(0, 1 MHz)` | the SPI bus with that number, at that speed, in mode 0; `mode = 3` by name for another: cards, displays and flash memories ([`spi.md`](spi.md)) |
| | `button.interrupt(falling)` | the edges of an input pin, counted by the board; `rising`, `falling` and `either` say which ([`interrupts.md`](interrupts.md)) |
| `time` | `sleep(500 ms)` | wait. The time must have a unit |
| | `now()` | the reading of a clock that only goes forward, in `ms` |

And what a pin can do:

| | |
|---|---|
| `p.on()`, `p.off()` | drive it high or low |
| `p.toggle()` | the other level from the one it has |
| `p.is_on()` | is it high? A `bool` |
| `p.number` | which pin it is. An `int` |

`Pin` is a type, so a function can ask for one:

```
function flash(light: Pin, times: int) {
    for i in range(times) {
        light.toggle()
        sleep(100 ms)
    }
}
```

`sleep(500)` does not compile, and neither does `sleep(3 V)`. Nobody
can tell whether 500 is seconds or milliseconds, and firmware has been
lost to exactly that. The unit is in the type, so the mistake is found
by the checker and not on the bench.

`now()` counts from some fixed moment: on a microcontroller, from when
it was switched on. Only the difference between two readings means
anything:

```
let start = now()
do_the_work()
if now() - start > 20 ms { print("too slow") }
```

## A pin is a number

The first question was what a pin *is* inside the compiler. There were
three candidates:

1. **An object of a class `Pin`**, with its level in a field. Every
   stage already knows objects. But an object lives in memory from the
   collector, and `blink` would then need a collector to switch an LED.
2. **A plain `int`**, with `on(13)` and `off(13)` as functions. Free at
   run time, but then `on(count)` compiles, and so does `led + 1`.
3. **A kind of its own, which is a number underneath.** The checker
   keeps pins and ints apart. After the checker, a pin is its number,
   and costs what an `int` costs.

Zeno takes the third (decision 3.15). It is what units already do:
`500 ms` is a `double` by the time it is compiled, and the checker has
long since made sure nobody added it to a voltage.

So `Pin` went through the stages like this:

| Stage | What was added |
|---|---|
| Checker | `Ty::Pin`, its four methods and `.number`, and `Pin` as a type name |
| Interpreter and VM | `Value::Pin(i64)`. Both use `builtins.rs`, so the methods are written once |
| C backend | `Kind::Pin` is an `int64_t`. `led.on()` is `zeno_pin_on(13)` |
| LLVM backend | `Kind::Pin` is an `i64`. `led.on()` is `call void @zeno_pin_on(i64 13)` |

In both backends nearly every place that handles a kind needed one
word added: where it says `Kind::Int`, it now says
`Kind::Int | Kind::Pin`. The one place a pin differs from an int is how
it is shown: `print(led)` is `Pin(13)`.

That is why a list of pins, a pin in a class, and `Pin or none` all
work without anything written for them. They work for ints.

## The simulated board

`src/board.rs`, sixty lines. It is the whole board for `zeno run`:

```rust
pub struct Board {
    levels: [bool; PINS as usize],
}

pub fn write(&mut self, pin: i64, level: bool) -> Option<String> {
    if self.levels[pin as usize] == level {
        return None;
    }
    self.levels[pin as usize] = level;
    Some(format!("{} {}", name(pin), if level { "on" } else { "off" }))
}
```

Sixty-four pins, all low to begin with, and the LED on pin 13 (where
an Arduino Uno has it, which makes it the number most people have met).

A line is printed only when a level **changes**. `led.on()` twice
prints `led on` once. A pin that is already high does not move, and an
analyser would show nothing.

The interpreter and the VM each hold a `Board`, and reach it through
the `Machine` trait they already share, which gained one function:

```rust
fn board(&mut self) -> &mut crate::board::Board;
```

A board that belonged to the whole process would be simpler still. But
the tests run every program on the interpreter and then on the VM, and
the second run must start with every pin low again.

## Four functions

A compiled program meets the board at the end of `runtime.c`, and this
is the part worth reading slowly:

```c
/*   zeno_board_write(pin, level)   drive a pin high or low
 *   zeno_board_read(pin)           is the pin high?
 *   zeno_board_sleep(seconds)      wait
 *   zeno_board_now()               a clock that only goes forward, in ms
 */
```

Those four, and `ZENO_PINS`, the number of pins, are everything Zeno
knows about hardware. A program that reads a pin needs a fifth,
`zeno_board_input(pin, pull)`, and only such a program calls it
([`inputs.md`](inputs.md), decision 45.4). One with a serial port
needs four more, one that reads a voltage two, one that makes a
PWM signal one, one that counts a pin's edges three, and one that keeps
bytes two and `ZENO_STORAGE_BYTES`, one with an I2C bus two and
`ZENO_I2C_BUSES`, one with an SPI bus two and `ZENO_SPI_BUSES`, by the same
rule ([`serial.md`](serial.md), [`analog.md`](analog.md),
[`pwm.md`](pwm.md), [`interrupts.md`](interrupts.md), [`storage.md`](storage.md),
[`i2c.md`](i2c.md), [`spi.md`](spi.md)), and one that calls `restart()`
one, `zeno_board_restart`, with the line `#define ZENO_BOARD_RESTARTS`
([below](#starting-again)), one with a watchdog two, with the line
`#define ZENO_BOARD_WATCHDOG_LONGEST` ([below](#the-watchdog)), and one
that follows a knob two, with the line `#define ZENO_ENCODERS`
([below](#a-knob)). A board
whose header has no analog pin, no PWM pin or no counted edges says so
in its `zeno.board` (`lacks "analog_pin" "pwm_pin" "interrupt"`), and
a build that stops for it says that line is why
([`board-build.md`](board-build.md)). A port that receives owes the
program one thing more: to keep the bytes that come while the program
is busy, in a ring that the UART's receive interrupt fills
([`serial.md`](serial.md#on-a-board)). What the program calls is written on top of them
once, for every board:

```c
static void zeno_pin_on(int64_t pin) { zeno_board_write((int)pin, true); }
static void zeno_pin_off(int64_t pin) { zeno_board_write((int)pin, false); }
static void zeno_pin_toggle(int64_t pin) { zeno_board_write((int)pin, !zeno_board_read((int)pin)); }
static bool zeno_pin_is_on(int64_t pin) { return zeno_board_read((int)pin); }
```

`pin(n)` checks `n` against `ZENO_PINS` and raises the `ValueError`.
`zeno_sleep` throws away a time that is zero or negative. So a board
never sees a pin it does not have or a wait that makes no sense, and
the four functions can be four lines each.

The simulated board is the same board as the Rust one, in C, and it is
there unless something else is asked for:

```c
#ifdef ZENO_BOARD
#include ZENO_BOARD
#else
/* ... the simulated board ... */
#endif
```

Before it sleeps, the simulated board flushes what has been printed.
Without that, `./blink | cat` shows nothing for a long time and then
everything at once, because C saves up output that is not going to a
terminal.

## A clock in whole microseconds

A clock under a chip is a whole number: ticks, milliseconds, a count
of a timer. `zeno_board_now()` turns it into a double, and on a chip
with no float unit every sum on that double is a routine of the C
library. A board may give its clock whole instead (decision 73):

```c
#define ZENO_BOARD_MICROS
static uint64_t zeno_board_micros(void);            /* µs since the reset, only forward */
static void zeno_board_sleep_micros(uint64_t us);   /* at least that long */
```

A header that says `ZENO_BOARD_MICROS` gives **these two and not**
`zeno_board_now` and `zeno_board_sleep`: the runtime makes those two
from it, and a header that gave both pairs would define them twice.
A header without it is read as before. The loop of `tasks` counts in
the whole microseconds on such a board, and does no arithmetic on
doubles ([`tasks.md`](tasks.md)); `now()` and `sleep()` still work, on
a double made from the whole clock. On a computer the runtime makes
the whole clock from the system's own whole numbers
(`clock_gettime`, `QueryPerformanceCounter`). `boards/lm3s6965evb`
gives the whole pair, from the milliseconds SysTick counts and the
part of one it has counted. `boards/qemu-cortex-m3` has no header, so
its clock comes from the C library under it, whole too; its image
keeps the doubles of its `printf`, which are not the clock's.

**A sleep ends where it was asked to, not at the next tick.**
`zeno_board_sleep_micros(us)` may doze the chip until an interrupt
(`wfi`), and the next interrupt may be the clock's own tick, a
millisecond on. So it dozes only while a whole tick is left, and reads
the clock for the rest:

```c
static void zeno_board_sleep_micros(uint64_t us) {
    uint64_t until = zeno_board_micros() + us;
    for (;;) {
        uint64_t now = zeno_board_micros();
        if (now >= until) break;
        if (until - now >= BOARD_TICK_MICROS) board_doze();
    }
}
```

`BOARD_TICK_MICROS` is the period of the board's tick, written beside
the line that sets it, so `sleep(100 us)`, a ticker's wait and a task
of `every(300 us)` last what they say and not a millisecond. The boards
of Zeno all do this; a header of your own should too. With a header
the runtime asks the sleep for a microsecond more than the time, so a
program's own `now()` never finds it short; a board with no header,
whose `nanosleep` ends at the very nanosecond asked, should sleep two
more itself, as `boards/qemu-cortex-m3` does.

## Printing, reading and stopping

Pins are one way a program reaches outside itself. There are four
more, and on a computer the C library does them: `print` is a write
to a stream, a warning and the message of an error go to the error
stream, `input` reads a stream, and a program that stops calls `exit`.
A chip has no streams. A board's header may bring the four itself,
with one line that says so (decision 52):

```c
#define ZENO_BOARD_PRINTS

static void zeno_board_print(const char *bytes, size_t count);  /* what the program prints */
static void zeno_board_warn(const char *bytes, size_t count);   /* a warning, an error's message */
static int  zeno_board_typed(void);    /* the next byte typed, waiting for it; -1 if none can come */
static void zeno_board_stop(int status);   /* the program is over: 0, its own number, 1 after an error */
```

With that line nothing in `runtime.c` writes, reads or stops through
the C library: every such place goes through five small functions at
the top of the file (`zeno_out`, `zeno_out_now`, `zeno_say`,
`zeno_typed`, `zeno_stop`), and they are written once, below the
board, as the board's four or as the C library's. Without the line a
header builds as it always did.

Three things to know when writing the four:

- **All four must be there**, also for a program that never reads.
  A board with nothing to read from answers -1, and `input` gives
  `none`. A board with one wire writes `zeno_board_warn` as a call to
  `zeno_board_print`.
- **A program that reaches its last line is not stopped.** `main`
  returns 0 to the board's start-up file, which says what comes next.
  `zeno_board_stop` is for `program.exit` and for an error.
- **A header may count on** `<stdint.h>`, `<stdbool.h>`, `<stddef.h>`
  and `ZENO_LED`. Anything else it includes itself.

What is left of the C library on such a board is `memcpy`, `memset`,
`strlen` and their like, and the functions of `math` a program calls.
A number with a fraction is made into text, and read out of text, by
the runtime itself, with whole numbers and no `snprintf` or `strtod`
(decision 53). `--memory` does not go with such a board yet: the C
says so when it is compiled.

[`boards/lm3s6965evb`](../boards/lm3s6965evb) is a whole board written
this way, and [`board-build.md`](board-build.md) walks through it.

## Starting again

Firmware that has kept an update, or that has found itself in a state
it cannot leave, starts the chip again, as its reset pin would
(new in 0.27; decision 87.2):

```zeno
from board import restart

restart()   # never returns
```

`restart()` takes nothing and never returns. The program starts again
from its first line, with fresh variables; what the board's storage
holds is what survives ([`storage.md`](storage.md)). `restart` is not a
word Zeno keeps: a program's own `restart` is its own, and a ticker's
`restart()` is the ticker's.

The simulated board has one life. It prints a line, as it does for a
pin, and the program ends there with 0, as `program.exit(0)` ends it:

```
restart: the simulated board has one life, so the program ends here
```

What a second life would read is in the file `ZENO_STORAGE` names. With
the bench reading the board there is no line. In a test, the test fails
where `restart()` was called, as it does at `program.exit`:

```
error: the program ended here, with `restart()`
```

On a board of its own the header does it, with one function and the
line that says it has it:

```c
#define ZENO_BOARD_RESTARTS
static void zeno_board_restart(void);   /* start the chip again: never returns */
```

Only a program that calls `restart` calls it, so a header without it
builds every other program, and that program stops at the build with
one error:

```
#error "this program calls `restart()`, and the board's header does not say how to start the board again: #define ZENO_BOARD_RESTARTS and write zeno_board_restart (docs/board.md)"
```

What the program printed is sent before the function is called.
`boards/lm3s6965evb` waits until every UART whose clock is on has sent
its last byte (on the chip, reading a UART whose clock is off is a bus
fault), then asks the processor for a reset (the register at
`0xE000ED0C`). A board
without a header of its own, such as `boards/qemu-cortex-m3`, runs the
simulated board on the chip, and has one life there too.
[`examples/update/`](../examples/update/) restarts once it has kept an
update ([`update.md`](update.md)).

## The watchdog

Firmware that must not hang has the chip's watchdog start it again
when it stops feeding it (new in 0.28; decision 88.1):

```zeno
from board import watchdog

let dog = watchdog(400 ms)   # started: 400 ms with no feed starts the board again
dog.feed()                   # the time begins again
```

The time is in any unit. 0 or less, or longer than the board's
watchdog counts, is a ValueError that names the longest. Nothing stops
a watchdog, as nothing stops a chip's. A board has one: `watchdog(t)`
again sets its time, feeds it, and gives the same, and `print` shows it
as `Watchdog(400 ms)`. After a restart it is off until the program
starts it again. `watchdog` and `Watchdog` are not words Zeno keeps.

On a board of its own the header does it, with two functions and the
line that says it has one and the longest time it counts:

```c
#define ZENO_BOARD_WATCHDOG_LONGEST 171798691u              /* microseconds */
static void zeno_board_watchdog_start(uint64_t microseconds);  /* start it, or set its time again; feed it */
static void zeno_board_watchdog_feed(void);                   /* the time begins again */
```

Only a program with a watchdog calls them, so a header without them
builds every other program, and that program stops at the build with
one error:

```
#error "this program starts a watchdog, and the board's header does not say how: #define ZENO_BOARD_WATCHDOG_LONGEST and write zeno_board_watchdog_start and zeno_board_watchdog_feed (docs/board.md)"
```

`boards/lm3s6965evb` uses the chip's Watchdog Timer 0. It counts the
processor's clock and resets the chip at its second time-out, so it is
loaded with half the time, rounded up; its longest is 171.798691 s,
twice 2^32 - 1 ticks of 50 MHz.

On a chip that runs alone, a program that ends, or stops at an error,
with its watchdog started is started again after the time. Under QEMU
or a debugger the end is the end. [`examples/guard/`](../examples/guard/)
is a guard that feeds it only while its work runs ([`guard.md`](guard.md)).

The simulated board has a watchdog too, which counts to the end of its
clock (decision 88.2). It looks at it when the program feeds it, and
when it sleeps or waits: `sleep`, a ticker's `wait()`, and the pause of
`tasks.run()`, so every `wait` and task. A read that waits, `input()`
or `read_byte()`, is looked at when it returns. If the time has passed,
the board sleeps up to that moment and bites:

```
watchdog: not fed for 400 ms, so the board would start again. The simulated board has one life, so the program ends here
```

and the program ends there with 1. In a test, the test fails there:

```
error: the program ended here: the watchdog was not fed for 400 ms
```

A loop that never sleeps, waits or feeds is not caught on a computer.
Only a chip's watchdog catches that.

## A knob

A rotary encoder is followed by the board itself, at each change of
either of its two pins, so that a turn made while the program is busy
is counted, and counted the right way (new in 0.30; decision 91;
[`knob.md`](knob.md)):

```zeno
from board import encoder, input_pin, pull_up

let knob = encoder(input_pin(32, pull_up), input_pin(33, pull_up))
let steps = knob.steps()     # since the last look: above 0 to the right, below to the left
```

On a board of its own the header does it, with the line that says how
many encoders it follows and two functions:

```c
#define ZENO_ENCODERS 4
static bool zeno_board_encoder(int which, int a, int b);  /* follow pins a and b from now; false if they cannot be one */
static int zeno_board_encoder_steps(int which);           /* the steps since the last time, and none from now */
```

`which` counts from 0 in the order the program makes them. The runtime
has checked the pins already: each is an input pin, each is one
encoder's, and no pin's edges are counted with `interrupt()` too. A
header whose encoder shares code with its counted edges builds that
code only when the runtime says `#define ZENO_BOARD_FOLLOWS_ENCODERS`
before it reads the header, which it does only in a program that makes
an encoder. So every other program is the bytes it was.

Only a program with an encoder calls them, so a header without them
builds every other program, and that program stops at the build with
one error:

```
#error "this program follows a knob with `encoder`, and the board's header does not say how: #define ZENO_ENCODERS and write zeno_board_encoder and zeno_board_encoder_steps (docs/board.md)"
```

`boards/lm3s6965evb` follows 4. Both pins ask on both edges by the
interrupt of their port, the handler of which answers first and then
reads both levels; one place on in the order of a turn to the right
(both high, A low, both low, B low) is +1, one back is -1, and two
places or none are no step. The chip's quadrature encoder is not used:
QEMU has none. The simulated board follows 4 the same way, and a
test turns the knob with `bench.low` and `bench.high`.

## What `blink` compiles to

All of `zeno_program` in `blink.c`:

```c
while (true) {
    zeno_pin_toggle(ZENO_LED);
    zeno_sleep((500.0 / 1000.0));
}
```

And in `blink.ll`, from `zeno build --llvm`:

```llvm
do1:
  call void @zeno_pin_toggle(i64 13)
  %t1 = sitofp i64 500 to double
  %t2 = fdiv double %t1, 1000.0
  call void @zeno_sleep(double %t2)
  br label %while1
```

The board counts in seconds whatever unit the program wrote, so the
compiler turns `500 ms` into seconds on the way, and the C compiler
folds the division to `0.5`.

Nothing in it allocates, so `--no-collector` accepts it, and nothing
in it can raise, so `--firmware` has nothing to add. A pin being a
number is what makes this true.

## Putting a real board underneath

Write the four functions for the board in a header, and tell the C
compiler where it is:

```sh
cargo run -- build --firmware --no-collector examples/blink.zeno
cc -O2 -DZENO_BOARD='"my_board.h"' -o blink blink.c -lm
```

The test `a_board_of_its_own_can_be_put_underneath` does exactly this
with a board of two pins that writes down every call, and whose clock
moves only when the program sleeps:

```c
#define ZENO_PINS 2
static bool my_levels[ZENO_PINS];
static double my_clock = 0.0;
static int my_pin(int pin) { return pin == ZENO_LED ? 0 : pin; }
static bool zeno_board_read(int pin) { return my_levels[my_pin(pin)]; }
static void zeno_board_write(int pin, bool level) {
    my_levels[my_pin(pin)] = level;
    printf("write %d %d\n", my_pin(pin), (int)level);
}
static void zeno_board_sleep(double seconds) { my_clock += seconds * 1000.0; }
static double zeno_board_now(void) { return my_clock; }
```

The same flag works for an LLVM build: add it to the `clang` line.

Two things to see in it. To the Zeno program the LED is always pin 13,
and the board is free to wire that number to whichever pin its LED is
really on (`my_pin`). And a clock that only moves when asked makes a
program that waits run in no time, which is how firmware is tested on a
desk.

For a real microcontroller the four functions become calls to the
vendor's library. With ST's HAL for an STM32, where the LED of a Nucleo
board is on port A pin 5, they would look like this. **This is a
sketch. It has not been run on hardware.**

```c
#define ZENO_PINS 16

static void zeno_board_write(int pin, bool level) {
    if (pin == ZENO_LED) pin = 5;
    HAL_GPIO_WritePin(GPIOA, (uint16_t)(1u << pin), level ? GPIO_PIN_SET : GPIO_PIN_RESET);
}
static bool zeno_board_read(int pin) {
    if (pin == ZENO_LED) pin = 5;
    return HAL_GPIO_ReadPin(GPIOA, (uint16_t)(1u << pin)) == GPIO_PIN_SET;
}
static void zeno_board_sleep(double seconds) { HAL_Delay((uint32_t)(seconds * 1000.0)); }
static double zeno_board_now(void) { return (double)HAL_GetTick(); }
```

The `cc` line above is for a computer. For a chip the line is longer:
the chip's own compiler, its flags, a start-up file and a linker
script. They are the same for every program on one board, so they are
written once, in a folder, and `zeno build --board <folder>` types the
line ([`board-build.md`](board-build.md), chapter 51 of the
decisions). The folder names the header too:

```sh
zeno build --board boards/qemu-cortex-m3 examples/blink.zeno
```

That board is an ARM Cortex-M3 that QEMU emulates. It has no header of
its own, so its pins are the simulated ones, on a real processor's
instructions. Beside it is the same chip with a header,
[`boards/lm3s6965evb`](../boards/lm3s6965evb): there a pin is a bit of
one of the chip's ports, the clock is its SysTick timer, a pin's edges
are counted by the interrupt of its port (new in 0.29), and `print`
goes out of its UART with no `printf` under it. QEMU emulates those
registers, and that is the only place the header has run. The reasons
for the four functions are in 5.12.

## The tests

- `pins_and_the_clock_match` runs one program through everything: the
  interpreter, the VM, C, firmware C and LLVM. It puts pins in a list,
  in a class and in a `Pin or none`.
- `a_pin_the_board_does_not_have_is_an_error` checks the `ValueError`,
  caught and uncaught, at the same line and column everywhere.
- `a_board_of_its_own_can_be_put_underneath` is the header above, on
  all three kinds of C build.
- `a_board_can_print_read_and_stop_by_itself` is a header with
  `ZENO_BOARD_PRINTS` that crosses the two streams, so that anything
  which still went through the C library would come out of the wrong
  one. Every kind of build, and the minimal ones.
- `a_program_prints_through_the_registers_of_a_cortex_m3` runs a
  program on `boards/lm3s6965evb` in QEMU: pins driven and read back,
  the clock, a serial port, a line typed to `input`, and an error.
- `blink_is_three_lines_of_c_and_needs_no_collector` holds the C for
  `blink` to exactly the three lines shown.
- `examples/signal.zeno`, a traffic light as a state machine, is built
  every way, including with no collector.

No test can run `blink` itself, because it never ends. The test that
runs every example steps over it.

A clock is hard to test: two runs never read the same time. So the
programs in the tests print only what must be true of any clock, such
as `now() - start >= 200 ms` after sleeping that long.

## What it does not do yet

- **Pressing a button under `zeno run`.** Inputs can be made and read
  ([`inputs.md`](inputs.md)), and a board header can press them, but
  the simulated board has no way to: the only edges it counts are the
  ones the program drives itself ([`interrupts.md`](interrupts.md)).
- **Everything else on a microcontroller**: a function of the program
  run by an interrupt, the time of an edge.
  (A serial port, reading a voltage, a PWM signal, a steady beat,
  counted edges, bytes that outlast a reset, an I2C bus and an SPI bus
  are there: [`serial.md`](serial.md), [`analog.md`](analog.md), [`pwm.md`](pwm.md),
  [`ticker.md`](ticker.md), [`interrupts.md`](interrupts.md),
  [`storage.md`](storage.md), [`i2c.md`](i2c.md), [`spi.md`](spi.md).) Each would be a few more functions in the board
  layer. Until then a program can reach the hardware itself, through
  registers at the addresses the data sheet gives
  ([`unsafe.md`](unsafe.md)).
- **A float costs flash on a chip with no floating point.** A
  firmware build with no collector has no `setjmp`, no garbage
  collector and no `malloc` ([`pool.md`](pool.md)), on a board that
  prints itself it has no `printf` and no `exit` either (above), and
  a float is made into text by the runtime itself, in 1 to 4 KB
  (decision 53; it was 28 KB of the C library). The sums on floats
  are the compiler's own functions there, some 3 KB, and they are
  slow.
- **`now()` is a `double`** of milliseconds. That is exact for
  thousands of years, and slow on a processor with no floating point.
  Whole numbers with a size, such as `u32`, came in the stage after
  this one ([`sized-ints.md`](sized-ints.md)). The clock has not been
  moved onto them yet.

## Things to try

1. Run `examples/signal.zeno`, then change one `hold` to return
   `40` with no unit. Read the message. Now try `40 V`.
2. `led.on()` twice prints one line. Find the two places that decide
   that, one in Rust and one in C. Change both to print every write.
   Which tests fail, and is the new output more useful or less?
3. Add `button` to the `board` module, as `led` is: an input pin with
   a pull-up, on a pin the board chooses. On the simulated board, let
   it be pressed every third time it is read. Compare what you did
   with `input_pin` ([`inputs.md`](inputs.md)), which needed a fifth
   function in the board layer.
4. Write `my_board.h` for a board with eight pins where every write
   prints all eight levels as one byte in binary, such as `00100000`.
   Build `signal.zeno` on it by hand with `-DZENO_BOARD`.
5. `sleep` takes any unit of time. Find where `500 ms` becomes seconds
   in `emit_c.rs` (`device`). What does `sleep(2 min)` compile to?
   Where is the multiplication done: in Zeno's compiler, in the C
   compiler, or when the program runs?
6. Add `p.pulse(10 ms)`: on, wait, off. It can be written in the
   runtime on top of the four functions, with nothing new in the board
   layer. Do it in the interpreter first, then C, then LLVM. The test
   `pins_and_the_clock_match` will hold all five to the same answer.
7. `now() - start` is a `float` subtraction. On a small processor
   `HAL_GetTick()` is a `uint32_t` that wraps round after 49 days. What
   does `now() - start` give across the wrap if `zeno_board_now` just
   returns it as a `double`? How would you fix it inside the board
   layer, so that Zeno programs never see it?
8. A big one: an interrupt. `on_rising(pin(2), function() { ... })`
   would run a Zeno function when a pin goes high. What may that
   function not do? (Think about the collector, and about `print`.)
   How could the checker enforce it?
