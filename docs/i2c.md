# The I2C bus

Two wires, clock and data, and on them the sensors, memories, clocks
and displays of a board, each at its own seven-bit address.

```zeno
from board import i2c

let bus = i2c(0, 100 kHz)

bus.write(0x48, [1, 0x60])               # register 1 of the sensor: 12 bits
let bytes = bus.write_read(0x48, [0], 2) # register 0: the temperature
print(bytes)                             # [25, 128] for 25.5 degrees
```

The reasons for each choice are in chapter 81 of
[`decisions.md`](decisions.md). The example
[`examples/thermometer/`](../examples/thermometer/) reads a TMP105
every second, and its `tests.zeno` tries the driver against a sensor of
the bench.

## Opening one

`i2c(bus, speed)` is bus `bus` of the board, run at `speed`: a
frequency in any unit (`100 kHz`, `0.4 MHz`). It gives an `I2C`.

- A bus the board does not have is a `ValueError`, and so is a speed
  of 0 or less:

  ```
  ValueError: this board has no I2C bus 4. Its buses are 0 to 3
  ```

  The simulated board has four.
- **An `I2C` keeps its speed**, as an `SPI` keeps its speed and mode
  ([`spi.md`](spi.md)): a call through it sets the bus again first if
  another value of it last set it otherwise, and the simulated board
  says so, `i2c 0: now 100 kHz` (decision 84.2).
- `I2C` is a type, so a function can take a bus (`function read(bus:
  I2C)`), and buses go in lists and fields. `bus.number` is which bus
  it is.

## Using one

| Write | Does |
|---|---|
| `bus.write(address, bytes)` | sends a `list[u8]` to the device: `true` if it took every byte |
| `bus.read(address, count)` | `count` bytes from the device: a `list[u8]`, or `none` if it did not answer |
| `bus.write_read(address, bytes, count)` | sends the bytes, then reads `count`, in one transfer, as a sensor's register is read: `list[u8] or none` |
| `bus.answers(address)` | is there a device at this address? |

A device that does not answer is `false` or `none`, never an error: a
sensor unplugged, or not yet awake, is something firmware expects and
handles. The address and the count are checked, as an index is:

```
ValueError: an I2C address is 0 to 127, seven bits as a data sheet gives it, and this one is 144
IndexError: a count of bytes read on an I2C bus is 0 to 65535, and this one is -1
```

The address is the seven bits a data sheet gives (`0x48`), not shifted
left with the read bit: `0x90` is refused. Bytes are written out as
`list[u8]`, `[]` included (`bus.write(0x50, [])`).

## On a computer

Nothing is on the simulated board's buses, so nothing answers. It
prints a line for each call, as it does for a pin that changes:

```
i2c 0 to 0x48: 01 60, no answer
i2c 0 from 0x48, no answer
i2c 0 to 0x48: 00, then from 0x48, no answer
i2c 0 at 0x49, no answer
```

## A device on the bench

A test puts devices on the bus with the bench ([`bench.md`](bench.md)).
With the bench in use it is the whole bus, in every file of the
program: each call of a bus is made the bench's where it is written,
and the simulated board prints no lines.

| Write | Does |
|---|---|
| `bench.i2c_device(bus, address, registers)` | a device that holds a copy of these bytes, in a row |
| `bench.i2c_function(bus, address, respond)` | a device that is a function of the test |
| `bench.i2c_registers(bus, address)` | a copy of what a device of bytes holds now |
| `bench.reset()` | takes every device off, with the rest the bench set |

A device of bytes is how most sensors and memories behave. The first
byte the program writes says where in the row it is; the bytes after
it are stored from there on. A read gives the bytes from where it is.
Each byte stored or read moves it one on, and past the last byte it
goes round to the first. A write of no bytes, and `answers`, change
nothing.

```zeno
bench.i2c_device(0, 0x48, [0x19, 0x80, 0, 0])
print(bus.write_read(0x48, [0], 2))          # [25, 128]
bus.write(0x48, [1, 0x60])
print(bench.i2c_registers(0, 0x48))          # [25, 96, 0, 0]
```

A function device is called once for each transfer, with the bytes
the program sent (`[]` when none) and how many it asks for. It gives
exactly that many, or `none` for no answer; a write and `answers` ask
for 0, so `[]` answers them:

```zeno
function respond(sent: list[u8], count: int) -> list[u8] or none {
    if count == 0 {
        return []
    }
    return [0x19, 0x80]
}

bench.i2c_function(0, 0x48, respond)
```

The same place again sets what the device there is. What the bench
cannot do is a `ValueError`: a function that gives another count than
was asked, `i2c_registers` of a function device or of a place with no
device, a device of no bytes:

```
ValueError: the bench's device at 0x48 on I2C bus 0 gave 2 bytes, and 3 were asked for
```

With the bench in use, a method of a bus cannot be taken as a value
(`let send = bus.write`): there is no bus to hold it, only the calls,
each made the bench's in its place. An error the bench raises, the
checks of the address and the count included, is said at the line of
`library/bench.zeno` that raised it.

## On a board

A compiled program with a bus calls two more functions of the board
layer ([`board.md`](board.md)), and needs `ZENO_I2C_BUSES`, how many
buses the board has:

```c
#define ZENO_I2C_BUSES 1
static void zeno_board_i2c_open(int bus, double hertz);
static bool zeno_board_i2c_transfer(int bus, int address,
                                    const uint8_t *send, size_t sent,
                                    uint8_t *read, size_t count);
```

One transfer: a START, the address, the `sent` bytes, then, if `count`
is above 0, a repeated START and `count` bytes read into `read`, then
a STOP. True if the device took the address and every byte. With
`sent` and `count` both 0 it asks only whether the device answers.

A transfer must come back. A device that holds the clock low must not
hang the program: give each wait a deadline on the board's clock, as
the LM3S6965's header does (25 ms), and say false past it.

Only a program with a bus calls them, so a header written without them
still builds every program that has none. A program with a bus over a
header without `ZENO_I2C_BUSES` stops at the build, with this one
error and none of the C compiler's after it:

```
#error "this program uses an I2C bus, and the board's header does not say how many it has: #define ZENO_I2C_BUSES and write zeno_board_i2c_open and zeno_board_i2c_transfer (docs/i2c.md)"
```

### The LM3S6965 under QEMU

`boards/lm3s6965evb/board.h` drives I2C0, its master, from the chip's
registers. Its speed is the nearest the chip makes that is not faster
than asked, and 19.5 kHz at least: a speed asked below that runs at
19.5 kHz. QEMU puts devices on it:

```sh
zeno build --board boards/lm3s6965evb examples/thermometer/main.zeno
qemu-system-arm -M lm3s6965evb -nographic -semihosting \
    -device tmp105,address=0x48 -kernel main.elf
```

`-device at24c-eeprom,address=0x50,drive=memory,rom-size=4096` with
`-drive if=none,id=memory,format=raw,file=eeprom.bin` adds a memory
that keeps its bytes in the file, and `-device ds1338,address=0x68` a
clock. The sensor's temperature is set over QEMU's machine protocol
(`qom-set`, property `temperature`, in thousandths of a degree) before
the board starts: on the command line it is lost at the reset.

Two things that header does in its own way, said in its comments:

- QEMU's model of this master makes no repeated start, so between the
  bytes sent and the bytes read the header sends a STOP and a fresh
  START. Most sensors keep their register across it.
- The chip cannot send an address alone, so `answers()` and a write of
  no bytes read one byte there. Most devices do not mind; an EEPROM's
  position moves on by one. On the bench they move nothing.

### With ST's HAL

A sketch, not tried on hardware:

```c
#define ZENO_I2C_BUSES 1
extern I2C_HandleTypeDef hi2c1;   /* set up by CubeMX, speed included */

static void zeno_board_i2c_open(int bus, double hertz) {
    (void)bus;
    (void)hertz;
}

static bool zeno_board_i2c_transfer(int bus, int address, const uint8_t *send, size_t sent,
                                    uint8_t *read, size_t count) {
    (void)bus;
    uint16_t at = (uint16_t)(address << 1);
    if (sent == 0 && count == 0) return HAL_I2C_IsDeviceReady(&hi2c1, at, 1, 25) == HAL_OK;
    if (count == 0)
        return HAL_I2C_Master_Transmit(&hi2c1, at, (uint8_t *)send, (uint16_t)sent, 25) == HAL_OK;
    if (sent == 0) return HAL_I2C_Master_Receive(&hi2c1, at, read, (uint16_t)count, 25) == HAL_OK;
    /* A register of one or two bytes, a repeated start, and the read. */
    if (sent <= 2) {
        uint16_t reg = sent == 1 ? send[0] : (uint16_t)(send[0] << 8 | send[1]);
        uint16_t size = sent == 1 ? I2C_MEMADD_SIZE_8BIT : I2C_MEMADD_SIZE_16BIT;
        return HAL_I2C_Mem_Read(&hi2c1, at, reg, size, read, (uint16_t)count, 25) == HAL_OK;
    }
    /* More bytes sent: the same, in two frames of one transfer. */
    if (HAL_I2C_Master_Seq_Transmit_IT(&hi2c1, at, (uint8_t *)send, (uint16_t)sent, I2C_FIRST_FRAME) != HAL_OK)
        return false;
    while (HAL_I2C_GetState(&hi2c1) != HAL_I2C_STATE_READY) {}
    if (HAL_I2C_GetError(&hi2c1) != HAL_I2C_ERROR_NONE) return false;
    if (HAL_I2C_Master_Seq_Receive_IT(&hi2c1, at, read, (uint16_t)count, I2C_LAST_FRAME) != HAL_OK)
        return false;
    while (HAL_I2C_GetState(&hi2c1) != HAL_I2C_STATE_READY) {}
    return HAL_I2C_GetError(&hi2c1) == HAL_I2C_ERROR_NONE;
}
```

(The two waits there want a deadline too.)

## Left for later

- SPI is done ([`spi.md`](spi.md)).
- A ten-bit address, clock stretching set by the program, a bus of the
  program's own on two pins (bit-banged), a device answering as a
  slave.

## Exercises

1. Add `celsius_alert(bus, high)` to `tmp105.zeno`, which writes the
   high limit to register 3, and a test on the bench that reads it back.
2. Write a driver for an AT24C32 (two address bytes, pages of 32) and
   try it on the bench and under QEMU with the drive file.
3. Make a function device that answers like a TMP105 whose temperature
   rises by a degree a second of the bench's clock, and test that the
   thermometer prints what it should after `bench.advance(3 s)`.
