# A Modbus slave

[`examples/modbus_slave.zeno`](../examples/modbus_slave.zeno) is the
firmware of a small Modbus RTU slave: station 1, sixteen holding
registers, the functions that read them (3) and write one (6) or
several (16), and the two refusals a master meets most, a function the
slave does not have (1) and a register it does not have (2). It is the
commonest program of its kind there is: bytes come in on a serial port,
a frame is cut out of them, worked on, and answered. The master that asks
such a slave is [`meter.md`](meter.md).

The same file runs on a board and on a computer, and gives the same
bytes on both.

## On a computer

The serial port is the terminal ([`serial.md`](serial.md)). A file of
frames piped in is answered on the standard output:

```sh
zeno run examples/modbus_slave.zeno < frames.bin | od -An -tx1
```

With the eight frames of `tests/serial.rs` (write 3 to register 1, read
two registers, write two, read four, function 7, register 16, a frame
for station 2 and one with a wrong check) it answers 48 bytes:

```
01 06 00 01 00 03 98 0b                        register 1 is 3
01 03 04 00 00 00 03 ba 32                     registers 0 and 1
01 10 00 02 00 02 e0 08                        two written from 2
01 03 08 00 00 00 03 ab cd 12 34 6d 7b         registers 0 to 3
01 87 01 82 30                                 no function 7
01 83 02 c0 f1                                 no register 16
```

and nothing for the frame to station 2 or for the broken one, as a
slave on a shared line must. The first two frames are the two that
every page on Modbus prints, so the check is known from outside Zeno.
`zeno build` makes the same program in C; `--no-collector`,
`--firmware` and `--llvm` answer the same.

## On a board

```sh
zeno build --board boards/lm3s6965evb examples/modbus_slave.zeno
qemu-system-arm -M lm3s6965evb -nographic -semihosting -monitor none \
    -serial null -serial stdio -kernel modbus_slave.elf < frames.bin
```

`serial(1, 19200 baud)` is UART1, QEMU's second serial port. About
12 KB of flash. The task `over()` ends the program once the port has
ended (`port.ended()`, [`serial.md`](serial.md)) and the last frame is
served: a file piped in on a computer ends. A board's port never ends,
so there the slave serves for as long as it has power.

## How it is made

Two task functions share the frame being received
([`tasks.md`](tasks.md)):

- `listen` waits until `port.has_byte()`, takes the byte and notes the
  time. `has_byte()` does not wait, so the other task has its turns
  between the bytes.
- `frames` waits until all of a request has come (8 bytes, or for
  function 16 nine and the count of bytes in its seventh), or until the
  line has been silent for longer than three and a half bytes take at
  19200 baud (2 ms), and serves what came. The silence alone would do
  on a wire; the length is what lets a file of frames, which come with
  no silence between them, be served one by one, and it answers a full
  request without waiting out the silence. A byte the port already
  holds is no silence, however long `listen` waits for its turn: on a
  slow or busy machine the time between two reads can pass 2 ms while
  the rest of the frame is there.

A request's first six bytes are a `packed class Request high first`
([`packed.md`](packed.md)): `Request.from_bytes` reads the station, the
function and two numbers high byte first, and a refusal is
`Refusal(...).bytes()`. The function is an enum with numbers,
`Code(request.code)`, which is `none` for one the slave does not have.
The check is CRC-16 with the polynomial `0xA001`, written in Zeno.

## Tried

`tests/serial.rs` feeds the frames to `zeno run`, the VM, the C build
with and without a collector, `--firmware` and `--llvm`, and to the
emulated board through UART1 (where QEMU is there, as in the `board`
workflow), and holds each to the 48 bytes above.
