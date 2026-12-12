# A serial port

A serial port is how a board talks: to a terminal on a desk, to a GPS
module, to a modem or to another board.

```zeno
from board import serial

let port = serial(1, 115200 baud)
port.write("ready\n")
var byte = port.read_byte()
var line = ""
while byte is not none and byte != 10 {
    line = line + char(byte)
    byte = port.read_byte()
}
port.write(f"got {line}\n")
```

The reasons for each choice are in chapter 46 of
[`decisions.md`](decisions.md). The example
[`examples/console.zeno`](../examples/console.zeno) is a small command
line over a serial port that drives the LED.

## Opening one

`serial(n, speed)` is the port with that number, at a speed in `baud`.
It gives a `Serial`. The speed must have its unit:

```
error: the speed of a serial port is in baud, as in `serial(1, 115200 baud)`, and this is int
```

A port the board does not have, or a speed of 0 or below, is a
`ValueError`. The simulated board has ports 0 to 3.

## Using one

| Write | Does |
|---|---|
| `port.write("hi\n")` | sends the bytes of the text, and no line end of its own |
| `port.write_bytes(frame)` | sends a `list[u8]` as it is |
| `port.read_byte()` | the next byte, waiting for it: a `u8 or none` |
| `port.has_byte()` | has a byte come that has not been read? It does not wait |
| `port.ended()` | can no more bytes ever come? It does not wait, and takes nothing |
| `port.number` | which port it is |

`read_byte` gives `none` only when no more bytes can ever come. On a
board that is never. A program that has other work to do asks
`has_byte()` first:

```zeno
from board import serial, led
from time import sleep

let port = serial(1, 115200 baud)
for turn in range(4) {
    if port.has_byte() {
        let byte = port.read_byte()
        if byte is not none {
            port.write_bytes([byte])
        }
    }
    led.toggle()
    sleep(5 ms)
}
```

`Serial` is a type, so a function can take a port, and ports go in
lists and fields.

## On a computer

Every serial port of the simulated board is the terminal, as a serial
monitor is. What is sent is written out as it is, and what is read is
what is typed, a byte at a time. The end of what was typed (Ctrl-D, or
the end of a file piped in) is the end of the port: `read_byte` gives
`none` and `has_byte` is `false`.

`ended()` says so: `true` once the end has come and every byte before
it was read, and on a board never. A program that serves a port with
tasks ends there, as the Modbus slave does:
`wait until port.ended()`. (`has_byte()` is `false` at the end too,
so a task waiting on it alone waits for ever.)

```sh
printf 'on\nstatus\n' | zeno run examples/console.zeno
```

`has_byte` does not wait there either (new in 0.16): it says whether
a byte can be read now. A program with tasks that serves a port, as a
board's firmware does, can so be tried on a computer before it goes on
the board: [`examples/modbus_slave.zeno`](../examples/modbus_slave.zeno)
answers a file of Modbus frames piped in ([`modbus.md`](modbus.md)). A
terminal hands over a line when Enter is pressed: until then
`has_byte` is `false`, and then every byte of the line is there.

On Windows, a program reading the console itself (no pipe, no file)
still waits in `has_byte` for the line: what the console holds of a
line is out of reach of any call that does not wait. Feed it from a
pipe or a file there, `type frames.bin | zeno run slave.zeno` or
`zeno run slave.zeno < frames.bin`, and `has_byte` is exact.

A program that asks a port, such as a Modbus master, needs the other
end to answer it. In a test, `bench.serial_function(1, respond)` makes
the other end of port 1 a function of the test, and
`bench.serial_receive(1, bytes)` sends bytes to it (new in 0.26;
[`bench.md`](bench.md#the-other-end-of-a-serial-port)). A port the
bench has not touched stays the terminal.

## On a board

A compiled program with a serial port calls four more functions of the
board layer ([`board.md`](board.md)), and needs `ZENO_SERIALS`, the
number of ports:

```c
#define ZENO_SERIALS 2
static void zeno_board_serial_open(int port, double baud);
static void zeno_board_serial_write(int port, const uint8_t *bytes, size_t count);
static bool zeno_board_serial_ready(int port);   /* has a byte come? no waiting */
static int zeno_board_serial_read(int port);     /* the next byte, waiting; -1 for no more */
```

With ST's HAL for an STM32 they could be, for one port (a sketch, not
tried on hardware):

```c
extern UART_HandleTypeDef huart2;

static void zeno_board_serial_open(int port, double baud) {
    (void)port;
    huart2.Init.BaudRate = (uint32_t)baud;
    HAL_UART_Init(&huart2);
}
static void zeno_board_serial_write(int port, const uint8_t *bytes, size_t count) {
    (void)port;
    HAL_UART_Transmit(&huart2, (uint8_t *)bytes, (uint16_t)count, HAL_MAX_DELAY);
}
static bool zeno_board_serial_ready(int port) {
    (void)port;
    return __HAL_UART_GET_FLAG(&huart2, UART_FLAG_RXNE);
}
static int zeno_board_serial_read(int port) {
    (void)port;
    uint8_t byte;
    HAL_UART_Receive(&huart2, &byte, 1, HAL_MAX_DELAY);
    return byte;
}
```

That sketch reads the UART itself, and the UART holds a byte or a
few. A program that waits a few milliseconds between reads (a task
asleep, a `print` of forty characters at 115,200 baud) loses what
comes meanwhile. What a header owes a port it receives on is to keep
the bytes that come: the UART's receive interrupt takes them into a
ring, and `ready` and `read` take them from the ring. No line of the
program runs in the interrupt. `boards/lm3s6965evb` does so, with a
ring of 256 for each port (new in 0.27; decision 87.1), at 47.7 to
3,125,000 baud. Its UARTs hold
one byte, and the interrupt comes for each: it must come within the
time of a byte, 87 µs at 115,200 baud, and nothing on that board turns
interrupts off for longer. When the ring is full, the interrupt leaves
the byte in the UART and turns itself off, and the read that makes room
turns it on again, so a byte is lost only when the ring is full and the
UART holds one. A board with more to do in its interrupts would turn
the chip's queue on, and take the bytes at a pause too. The header has
only run on QEMU, which never loses a byte and does not pace bytes at
the baud rate: what QEMU shows is the time. When that board read the
UART itself, a program took one byte each time its loop came round,
whatever the baud asked; now it takes all that came.

Only a program with a port calls them, so a header written without
them still builds every program that has none. The test
`a_serial_port_on_a_board_of_its_own` builds a program over a header
whose port is wired back to itself: what is sent comes back to be read.

## In a built program

A port is its number, an `int64_t`. `port.write("hi")` is one call,
`zeno_serial_write(1, "hi")`, over `zeno_board_serial_write`. Every
engine and every C and LLVM build print the same.

## Not yet

`read_line`, a timeout, reading many bytes at once, `1 / 9600 baud` as
the time of a bit, parity and stop bits, and a byte arriving by
interrupt. See 46.7 in [`decisions.md`](decisions.md).
