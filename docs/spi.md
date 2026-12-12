# The SPI bus

A clock, a wire out, a wire in, and a select line for each device: SD
cards, displays, flash memories, converters and radios. The master
sends a byte and takes the byte the device sends back at the same
time, so every transfer goes both ways.

```zeno
from board import spi, pin

let bus = spi(0, 1 MHz)
let select = pin(24)

select.off()                             # the device listens
let back = bus.transfer([0x9F, 0, 0, 0]) # a flash memory's id
select.on()
print(back)
```

The reasons for each choice are in chapter 82 of
[`decisions.md`](decisions.md). The example
[`examples/card/`](../examples/card/) reads and writes blocks of an SD
card, and its `tests.zeno` tries the driver against a card of the
bench.

## Opening one

`spi(bus, speed)` is bus `bus` of the board, run at `speed`: a
frequency in any unit (`400 kHz`, `10 MHz`). It gives an `SPI` in mode
0. `spi(bus, speed, mode = 3)` gives another mode.

- The mode is 0, 1, 2 or 3, as data sheets number them: whether the
  clock rests low (0, 1) or high (2, 3), and whether data is taken on
  its first edge (0, 2) or its second (1, 3). Bytes are eight bits,
  the highest first.
- The mode is given by name and only so: `spi(0, 1 MHz, 3)` is
  refused, because a third number alone would not say what it is.
- A bus the board does not have, a speed of 0 or less, or another
  mode is a `ValueError`:

  ```
  ValueError: this board has no SPI bus 4. Its buses are 0 to 3
  ValueError: the mode of an SPI bus is 0, 1, 2 or 3, as data sheets number them, and this one is 4
  ```

  The simulated board has four buses.
- **An `SPI` keeps its speed and mode.** Each value is the bus as it
  was opened, and a call through it uses the bus that way: if the bus
  was last set otherwise, by another value, it is set again first. So
  an SD card and a display share bus 0, each at its own speed and in
  its own mode:

  ```zeno
  let card = spi(0, 400 kHz)
  let screen = spi(0, 1 MHz, mode = 3)
  screen.write([0xAF])         # mode 3
  card.write([0xFF])           # set again: 400 kHz, mode 0
  ```

  An SD card is started at 400 kHz and then read fast: `spi(0, 400
  kHz)`, then `spi(0, 10 MHz)`, each used in its turn (decision 84.2).
- `SPI` is a type, so a function can take a bus (`function read(bus:
  SPI)`), and buses go in lists and fields. `bus.number` is which bus
  it is. Two values are `==` when they are the same bus set the same
  way.

## Using one

| Write | Does |
|---|---|
| `bus.transfer(bytes)` | sends a `list[u8]` (or a `table[u8]`, [`tables.md`](tables.md)), and gives the bytes that came back, as many |
| `bus.write(bytes)` | sends them, and lets what came back go |
| `bus.read(count)` | sends `count` bytes of 255 and gives what came back |

Nothing is ever `none` or `false`: SPI has no answer, and a bus with
nothing on it gives back whatever the line holds. A count below 0 or
above 65,535 is the `IndexError` I2C's `read` gives.

**The select line is a pin of the program**, driven by the program:
`select.off()` before the bytes, `select.on()` after. A card must be
clocked with its select high before it is started, a flash memory
wants it held low across several transfers, and every board wires the
lines its own way, so the bus does not own them.

## On a computer

Nothing is on the simulated board's buses: every byte that comes back
is 255, as a line pulled high reads. It prints a line for each call,
cut short after 16 bytes:

```
spi 0: 40 00 00 00 00 95, back ff ff ff ff ff ff
spi 0: 01 02
spi 0: 3 bytes of ff, back ff ff ff
```

A call that sends nothing (`transfer([])`, `read(0)`) prints
`spi 0: nothing, back nothing`. When a call sets its bus again, as
another value of it last set it otherwise, a line says how first:

```
spi 0: now 400 kHz, mode 0
```

Opening a bus is no line of its own.

## A device on the bench

A test puts devices on the bus with the bench ([`bench.md`](bench.md)).
With the bench in use it is the whole bus, in every file of the
program: each call of a bus is made the bench's where it is written,
and the simulated board prints no lines.

| Write | Does |
|---|---|
| `bench.spi_function(bus, select, respond)` | a device on that bus that listens while pin `select` is low |
| `bench.reset()` | takes every device off, with the rest the bench set |

`respond` is a `function(list[u8], bool) -> list[u8]`. It is called
once for each call of the bus made while the select pin is low, with
the bytes sent (for `read`, that many of 255) and whether this is the
first call since the pin went low. It gives the bytes that come back,
exactly as many as were sent. While no device's pin is low the bytes
back are 255 and no function is called.

```zeno
function plus_one(sent: list[u8], first: bool) -> list[u8] {
    let back: list[u8] = []
    for byte in sent {
        back.append(u8.wrap(int(byte) + 1))
    }
    return back
}

bench.spi_function(0, 24, plus_one)
select.off()
print(bus.transfer([1, 2]))       # [2, 3]
```

The same bus and pin again gives the new function. What the bench
cannot do is a `ValueError`: a function that gives another count than
was sent, and two devices selected at once, which on a board is two
chips driving one wire:

```
ValueError: the bench's device on pin 25 of SPI bus 0 gave 1 byte back, and 2 were sent
ValueError: the bench's devices on pins 25 and 24 of SPI bus 0 are both selected: on a board that is two chips driving one wire
```

There is no device of bytes in a row, as I2C has: SPI devices share
no such custom. As with I2C, a method of a bus cannot be taken as a
value with the bench in use, and an error the bench raises is said at
the line of `library/bench.zeno` that raised it.

## On a board

A compiled program with a bus calls two more functions of the board
layer ([`board.md`](board.md)), and needs `ZENO_SPI_BUSES`, how many
buses the board has:

```c
#define ZENO_SPI_BUSES 1
static void zeno_board_spi_open(int bus, double hertz, int mode);
/* Sends `count` bytes and takes as many. `send` NULL: send 255 for
   each. `back` NULL: let them go. */
static void zeno_board_spi_transfer(int bus, const uint8_t *send,
                                    uint8_t *back, size_t count);
```

A transfer of no bytes is not asked of the board. A transfer must come
back: a bus that does not move must not hang the program, so give each
byte a deadline on the board's clock, as the LM3S6965's header does,
and give 255 past it.

Only a program with a bus calls them, so a header written without them
still builds every program that has none. A program with a bus over a
header without `ZENO_SPI_BUSES` stops at the build, with this one
error and none of the C compiler's after it:

```
#error "this program uses an SPI bus, and the board's header does not say how many it has: #define ZENO_SPI_BUSES and write zeno_board_spi_open and zeno_board_spi_transfer (docs/spi.md)"
```

### The LM3S6965 under QEMU

`boards/lm3s6965evb/board.h` drives SSI0 as a master, from the chip's
registers: the clock on PA2, data in on PA4, data out on PA5. The
speed is the nearest the chip makes that is not faster than asked
(25 MHz at most, 769 Hz at least: a speed asked below that runs at
769 Hz), and each byte has a deadline of
1 ms or 32 bit-times, whichever is longer. Its pins are listed in
[`board-build.md`](board-build.md).

QEMU's board has an SD card on that bus, whose select is pin 24 (port
D, bit 0), and takes its blocks from a file:

```sh
zeno build --board boards/lm3s6965evb examples/card/main.zeno
qemu-system-arm -M lm3s6965evb -nographic -semihosting \
    -drive file=sd.img,if=sd,format=raw -kernel main.elf
```

A block the program writes is in the file afterwards. With no drive
the slot is empty and the card never answers. The board's display (an
SSD0323) is on the same bus.

### With ST's HAL

A sketch, not tried on hardware:

```c
#define ZENO_SPI_BUSES 1
extern SPI_HandleTypeDef hspi1;   /* set up by CubeMX */

static void zeno_board_spi_open(int bus, double hertz, int mode) {
    (void)bus;
    /* The nearest prescaler that is not faster than asked. */
    uint32_t clock = HAL_RCC_GetPCLK2Freq();
    static const uint32_t scales[] = {SPI_BAUDRATEPRESCALER_2, SPI_BAUDRATEPRESCALER_4, SPI_BAUDRATEPRESCALER_8,
                                      SPI_BAUDRATEPRESCALER_16, SPI_BAUDRATEPRESCALER_32, SPI_BAUDRATEPRESCALER_64,
                                      SPI_BAUDRATEPRESCALER_128, SPI_BAUDRATEPRESCALER_256};
    int at = 0;
    while (at < 7 && (double)clock / (double)(2u << at) > hertz) at++;
    HAL_SPI_DeInit(&hspi1);
    hspi1.Init.BaudRatePrescaler = scales[at];
    hspi1.Init.CLKPolarity = mode >= 2 ? SPI_POLARITY_HIGH : SPI_POLARITY_LOW;
    hspi1.Init.CLKPhase = mode % 2 ? SPI_PHASE_2EDGE : SPI_PHASE_1EDGE;
    HAL_SPI_Init(&hspi1);
}

static void zeno_board_spi_transfer(int bus, const uint8_t *send, uint8_t *back, size_t count) {
    (void)bus;
    uint8_t out, in;
    for (size_t i = 0; i < count; i++) {
        out = send != NULL ? send[i] : 255;
        if (HAL_SPI_TransmitReceive(&hspi1, &out, &in, 1, 1) != HAL_OK) in = 255;
        if (back != NULL) back[i] = in;
    }
}
```

(One byte a call keeps it short; a block at a time is faster.)

## Left for later

- The board's display: QEMU's SSD0323 on this bus, its pixels readable
  from QEMU.
- Bits other than eight, the lowest bit first, a select the bus drives
  itself, a device answering as a slave, transfers by DMA.

## Exercises

1. Add `card.size(reader)` to `card.zeno`: CMD9 gives the card's CSD
   register, and its fields say how many blocks it has. Try it under
   QEMU with images of 4 MiB and 64 MiB.
2. Write a driver for a W25Q flash memory (read id 0x9F, read 0x03,
   page program 0x02, erase 0x20) and a bench function that holds 4 KB
   for it.
3. Make the bench's card of `tests.zeno` refuse a write when a pin of
   the program, its write-protect switch, is high, and test that
   `write_block` says false then.
