# A clock chip: the date on a board

A board's own clock counts from when it started, and starts again at
every reset. A clock chip with a coin cell keeps
the date while the board is off. [`examples/clock_chip/`](../examples/clock_chip/)
reads and sets a DS1338 on I2C bus 0 (the DS1307's registers, at
address 0x68) with `date` ([`date.md`](date.md)):

```zeno
import ds1338
import date
import time
from board import i2c

let bus = i2c(0, 100 kHz)

function say(stamp: date.Stamp or none) {
    if stamp is none {
        print("the clock does not say")
    } else {
        print(stamp.text(), stamp.day_name())
    }
}

say(ds1338.now(bus))
let wanted = date.read("2027-02-28 23:59:58")
if wanted is not none {
    print("set", ds1338.set(bus, wanted))
}
for beat in range(3) {
    time.sleep(1 s)
    say(ds1338.now(bus))
}
print("done")
```

On QEMU's LM3S6965 board, started at 08:15:02 on 14 December 2026:

```
2026-12-14 08:15:02 Monday
set true
2027-02-28 23:59:59 Sunday
2027-03-01 00:00:00 Monday
2027-03-01 00:00:01 Monday
done
```

## The chip, by its data sheet

Registers 00h to 06h hold the seconds, minutes, hours, day of the
week, day, month and year, each number in two decimal digits of four
bits. 07h is the control byte. `ds1338.zeno` reads and writes them
as the data sheet says:

- `ds1338.now(bus)` reads eight bytes from 00h, the time and the
  control byte at once. It gives none when the chip does not answer;
  when bit 7 of the seconds (CH) is 1, the oscillator halted; when
  bit 5 of the control byte (OSF) is 1, the oscillator stopped since
  the time was set, as at the first power or when the cell ran down;
  when bit 6 of the hours says 12-hour mode; and when the digits are
  no real date, a digit above 9 among them. It never raises.
- `ds1338.set(bus, stamp)` takes a real stamp of the years 2000 to
  2099, and gives false for any other. It writes 00h to 06h with the
  oscillator running and 24-hour mode, then the control byte as it was
  with OSF cleared. It is true when the chip took every byte.

The chip's day of the week is never read. The data sheet leaves its
count to the program ("user-defined but must be sequential"), and a
chip set by another program may count from Sunday. `set` writes
`stamp.weekday()` there, 1 for Monday, for a program that reads it
anyway; `now` works the day out from the date.

## On a computer

`tests.zeno` makes the chip a device of the bench
([`bench.md`](bench.md)) with its registers as each test needs them: a
chip that is not there, halted, stopped, in 12-hour mode, digits that
are no date, every byte value in every register (none or a real date,
never an error), and every day of 2000 to 2099 set and read back.

```sh
cd examples/clock_chip
zeno test .
```

## On QEMU

QEMU has a DS1338 of its own:

```sh
zeno build --board ../../boards/lm3s6965evb main.zeno
qemu-system-arm -M lm3s6965evb -nographic -semihosting -kernel main.elf \
    -device ds1338,address=0x68 -icount shift=7,align=off -rtc base=2026-12-14T08:15:02,clock=vm
```

`-rtc base=` is the date the chip says at the start, and
`clock=vm` with `-icount` makes the chip's seconds the board's own, so
a second the program sleeps is a second of the chip. `python3
tools/board.py --only examples/clock_chip` runs it and holds the date
and the minute it began at, the set, and each read a second after the
one before.

QEMU's model forgets CH and 12-hour mode when they are written, and
counts its day of the week its own way: those are tried on the bench
only.

## Things to try

1. Read the chip once a second and print a line only when the minute
   changes.
2. Keep the time the board was last set in the storage with `keep`
   ([`keep.md`](keep.md)), and print how long ago that was at each
   start.
3. A DS3231 has the same registers from 00h to 06h and a temperature
   at 11h. What would `now` need to change for it?
