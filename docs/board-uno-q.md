# Zeno on the Arduino UNO Q

```sh
zeno build --board boards/arduino-uno-q examples/uno-q/hello.zeno
```

The Arduino UNO Q has two halves: a Linux computer (a Qualcomm
QRB2210, with Debian on it) and a microcontroller (an STM32U585: an
ARM Cortex-M33 at 4 MHz here, 2 MB of flash, 768 KB of RAM).
[`boards/arduino-uno-q`](../boards/arduino-uno-q) is the
microcontroller. The Linux half writes the program into it and reads
what it prints, so the board needs nothing else: no probe, no USB
serial adapter. The reasons for each choice are chapter 76 of
[`decisions.md`](decisions.md).

## What a program has on this board

| In Zeno | On the UNO Q |
|---|---|
| `led` (pin 13) | the green of RGB LED 3 (PH11); `led.on()` lights it |
| `pin(n)`, `input_pin(n)` | the chip's pins, 16 × port + bit: PA0 is 0, PB0 is 16, PH11 is 123 |
| `print`, `input` | port 0, to the Linux side, at 115200 baud |
| `serial(0, ...)` | LPUART1 (PG7, PG8), `/dev/ttyHS1` on the Linux side |
| `serial(1, ...)` | USART1, on the header's D1 (sends) and D0 (receives) |
| `serial(2, ...)` | USART3, on D21 (sends) and D20 (receives) |
| `sleep`, `now`, `tasks`, `wait` | SysTick, in whole microseconds |
| `register(u32, address)` | any register of the chip |
| an error, `program.exit(n)` | the message on port 0, and the red of RGB LED 3 lights |

The header's pins in Zeno's numbers:

| Header | Pin | Header | Pin | Header | Pin |
|---|---|---|---|---|---|
| D0 | 23 (PB7) | D8 | 20 (PB4) | A0 | 4 (PA4) |
| D1 | 22 (PB6) | D9 | 24 (PB8) | A1 | 5 (PA5) |
| D2 | 19 (PB3) | D10 | 25 (PB9) | A2 | 6 (PA6) |
| D3 | 16 (PB0) | D11 | 31 (PB15) | A3 | 7 (PA7) |
| D4 | 12 (PA12) | D12 | 30 (PB14) | A4 | 33 (PC1) |
| D5 | 11 (PA11) | D13 | 29 (PB13) | A5 | 32 (PC0) |
| D6 | 17 (PB1) | D20 | 27 (PB11) | | |
| D7 | 18 (PB2) | D21 | 26 (PB10) | | |

The six colours of the two RGB LEDs are pins 122 to 127 (LED 3 red,
green, blue, then LED 4), each lit by a low pin: as plain pins,
`off()` lights them. Pins 13 and 14 (PA13, PA14) are the wires the
Linux side programs the chip through: a program leaves them alone.
There are no analog pins, PWM or counted edges on this board yet. Its
`zeno.board` says so (`lacks "analog_pin" "pwm_pin" "interrupt"`), so a
program that makes such a pin, or counts a pin's edges, stops at the C
compiler or the linker, and the build says which line of `zeno.board`
is why, as in `this board cannot count a pin's edges, which is why the
build stopped`.

What the lm3s6965evb board has since and this board does not have yet:
its header has no lines for the storage, an I2C bus, an SPI bus,
`restart()` or the watchdog. A program that asks for one of them
checks (`zeno check --board boards/arduino-uno-q` finds no mistake in
it), and its build stops with one error that names the lines the
header lacks, as in `this program starts a watchdog, and the board's
header does not say how`. The serial ports are asked for a byte when
the program reads one: their bytes are not kept by an interrupt as on
the lm3s6965evb, so while the program is busy elsewhere a port holds
what the chip's receive FIFO holds, eight bytes, and a byte that comes
when it is full is lost.

## Building

On any computer with Zeno and the compiler for ARM chips
(`sudo apt-get install gcc-arm-none-eabi libnewlib-arm-none-eabi` on
Debian and Ubuntu, and on the UNO Q's own Linux side too):

```sh
zeno build --board boards/arduino-uno-q examples/blink.zeno
zeno build --board boards/arduino-uno-q examples/uno-q/hello.zeno
```

Each makes a `.elf`: `blink.elf` is about 1 KB of flash, `hello.elf`
about 3 KB.

## Writing it into the chip

This writes over Arduino's sketch loader, the program that runs
Arduino sketches on the microcontroller. To have it back, upload any
sketch from Arduino App Lab: its upload writes the loader again when
it finds it gone.

From a computer joined to the board by USB, with `adb` (it comes with
Arduino App Lab; on Windows it is in
`%LOCALAPPDATA%\Arduino15\packages\arduino\tools\adb\`):

```sh
adb push hello.elf boards/arduino-uno-q/flash.sh /tmp/
adb shell
sh /tmp/flash.sh /tmp/hello.elf
```

[`flash.sh`](../boards/arduino-uno-q/flash.sh) stops Arduino's router
(which holds the serial wire), writes the program with the OpenOCD that
comes on the board, starts it, and shows what it prints until Ctrl-C.
It asks for the board's password once, for `sudo`. Over ssh, or in a
terminal on the board itself, only the last line is needed.

`hello.elf` turns the green LED on and off and prints a line once a
second:

```
What the program prints (Ctrl-C to stop):
Hello from Zeno on the UNO Q, 4
Hello from Zeno on the UNO Q, 5
```

When done, `sudo systemctl start arduino-router` (or a restart of the
board) gives the wire back to Arduino.

## The programs of `examples/uno-q`

| Program | Does |
|---|---|
| [`hello.zeno`](../examples/uno-q/hello.zeno) | a line and a blink, once a second |
| [`together.zeno`](../examples/uno-q/together.zeno) | two task functions: the LED at 4 Hz, a line each second |
| [`chip.zeno`](../examples/uno-q/chip.zeno) | reads the chip's own name from its debug unit with a `packed class` |
| [`console.zeno`](../examples/uno-q/console.zeno) | `on`, `off`, `status` typed on the Linux side drive the LED |

To type at `console.zeno`, run `flash.sh` in one `adb shell` and, in a
second, `echo on > /dev/ttyHS1`.

## How it was checked

There is no emulator with this chip in it. Two checks stand in, and
neither is the board:

- every address and bit in `startup.c` and `board.h` was compiled
  against ST's own header of the chip as assertions, and each pin's
  alternate function checked against ST's pin table;
- [`tools/uno-q.py`](../tools/uno-q.py) builds the programs above and
  runs each on a stand-in for the chip: the Cortex-M33 emulated, and
  the registers the board uses answering as the manual says. What each
  prints and when each LED lights must be what it should.

What has run on a real UNO Q is listed here, as it is tried.

| Program | On the board |
|---|---|
| `blink` | not tried yet |
| `hello` | not tried yet |
| `together` | not tried yet |
| `chip` | not tried yet |
| `console` | not tried yet |
