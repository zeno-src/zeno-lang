# A temperature logger

[`examples/logger/`](../examples/logger/) is a whole small firmware
program for the LM3S6965 evaluation board: four devices on two buses,
a task that runs every 200 ms, and drivers taken from three other
examples.

| Device | Bus | Driver |
|---|---|---|
| TMP105 thermometer | I2C 0, address 0x48 | [`examples/thermometer/`](../examples/thermometer/) |
| DS1338 clock | I2C 0, address 0x68 | `examples/logger/clock.zeno` |
| SD card | SPI 0 at 400 kHz, then 1 MHz, mode 0; selected by `pin(24)` low | [`examples/card/`](../examples/card/) |
| SSD0323 display | SPI 0 at 1 MHz, mode 3; listens while `pin(24)` is high | [`examples/display/`](../examples/display/) |

Each reading is a line of text, `2026-12-10 08:45:30,21.50`, kept in
a block of 512 bytes until the block is full; then the block goes to
the card and block 0 is told how many blocks of lines follow it
(`logbook.zeno`: a `packed class` header that starts with `ZLOG`). The
display shows the time, the temperature in the large font, the lowest
and highest, and the last readings as columns. After 24 lines it says
`done` and keeps its screen.

```
zeno run examples/logger/main.zeno       # on a computer: nothing answers
zeno test examples/logger                # the clock and the blocks, on the bench
python3 tools/board.py --only examples/logger --board lm3s6965evb checked
```

On a computer no device answers: it says `no card` and `no answer`,
and stops. `tools/board.py` runs it in QEMU with all four devices: a
TMP105 whose temperature it changes while the program runs, a DS1338,
an SD card image and the display. It holds the 24 lines the program
prints to the temperatures it set, reads the card image back and finds
the same lines in its blocks, and reads SSI0's settings register to
see that the display was written in its own mode after the card.

The board workflow runs this on two machines. On ubuntu-24.04, with
QEMU 8.2.2, it must pass. On ubuntu-latest, with QEMU 10.2.1, the check
says "left out on QEMU 10.2.1" with the reason: that build's SD card
answers ACMD41 and CMD58 with 0, as a ready card does, and then calls
CMD16, CMD17 and CMD13 illegal ("SPI: CMD17 in a wrong state: ready"
in its trace), where a card in SPI mode reads its blocks. There the
TMP105 and the DS1338 also land on the bus of the second I2C
controller (at 0x40021000), which that build has and 8.2.2 does not.

## What the logger needed

The logger is where four things of 0.24.0 came from (chapter 84 of
[`decisions.md`](decisions.md)):

- `clock.set` writes `bus.write(address, [0, digits(second), ...])`:
  a list written out for a built-in's bytes is a list of bytes.
- `decimal(bytes[2] & 0x3F)` and `digits` need no `u8( )` around a
  masked number: an int seen to fit goes where an unsigned number is
  wanted.
- The card and the display share SPI bus 0 in two modes: each bus value
  keeps its speed and mode, and the bus is set again when the other had
  it last.
- `line.bytes()` puts the text on the card as UTF-8, and
  `str.from_bytes(block)` reads it back, `none` for bytes that are not
  text.

## Examples as packages

The logger uses the drivers where they are. Its `zeno.package` says

```
package logger

needs card in "../card"
needs display in "../display"
needs thermometer in "../thermometer"
```

and each of those folders has a one-line `zeno.package` of its own
(`package card`). The program then writes `import card` and
`import thermometer.tmp105`, and every build, `--board` too, finds them.

It has never run on the chip itself, only in QEMU.
