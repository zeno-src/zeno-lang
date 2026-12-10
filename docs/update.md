# An update over a serial port: `examples/update/`

[`examples/update/`](../examples/update/) receives a new image of the
program on the LM3S6965 board, over UART1 with XMODEM, and keeps it in
a 24C256 EEPROM on I2C bus 0. When the image is whole and its check is
right, the board's storage notes which update waits, and the board
starts again, as it would to let a boot loader put the image in place.
Its second life reads the note and says what it holds.

```text
zeno build --board boards/lm3s6965evb examples/update/main.zeno
python3 tools/board.py --only examples/update --board lm3s6965evb   # on QEMU, two lives
zeno test examples/update/tests.zeno                                # the sender and the chip on the bench
zeno check --board boards/lm3s6965evb examples/update/main.zeno     # no ARM tools needed
```

## The files

| file | what it is |
|---|---|
| `crc.zeno` | the two checks: CRC-16 of XMODEM for each block, CRC-32 for the whole image, each from a `table` in flash |
| `eeprom.zeno` | the 24C256: `ready`, `write_page` (64 bytes at most, inside one page), `read` |
| `xmodem.zeno` | the receiving end of XMODEM with CRC: the tasks `listen` and `receive`, and what it hands to the keeper (`has_block`, `block`, `taken`) |
| `update.zeno` | the keeper (each block into the chip, a page at a time), the header of the image, its check read back from the chip, the note, and `restart()` |
| `main.zeno` | the firmware: the three tasks |
| `tests.zeno` | the receiver on a computer, with the sender and the chip played by the bench |

## The receiver

The sender is asked with `C` and sends blocks of 128 bytes (or 1024),
each with its number, the number turned over, and a CRC-16. The
receiver answers ACK once a block is kept, and NAK when a block comes
broken, stops half way, or carries the wrong number; the block before,
sent again because an ACK was lost, gets an ACK and is not kept twice.
Ten asks with no good answer and it gives up, with CAN.

As in [`meter.md`](meter.md), two tasks do the waiting: `listen` gathers
every byte that comes, and `receive` waits for a whole block, or two
seconds, and judges it. The keeper is a third task: it writes the block
into the chip a page at a time, waiting for the chip to answer after
each write, and says `taken`.

The board keeps the bytes that come while the keeper writes: its UART's
receive interrupt fills a ring of 256 for each port
([`serial.md`](serial.md#on-a-board)). Before 0.27 the board held one
byte, and the program took one each time its loop came round, whatever
the baud asked: on QEMU a transfer crawled, and a real chip would have
lost most of the bytes.

## The image, and the note

The image begins with a header, a `packed class` read with
`Header.from_bytes`: a magic number, the version, a kind, the length of
what follows, and its CRC-32. When the transfer is whole the image is
read back from the chip a page at a time and its CRC-32 is worked out
again; only if it is the header's does the board's storage get the
header as its note:

```zeno
notes.write(0, head.bytes())
print(f"version {head.version >> 8}.{head.version & 0xFF} waits, {head.length} bytes, check {head.check:08X}")
restart()
```

`restart()` never returns ([`board.md`](board.md#starting-again)). The
storage of the LM3S6965 board outlasts it, so the second life reads the
note ([`storage.md`](storage.md#on-a-board)), prints `holds version 1.2,
5000 bytes`, and asks for another update.

## On QEMU

`tools/board.py` runs the firmware on QEMU's `lm3s6965evb` with UART1
on a socket, an `at24c-eeprom` kept in a file, and a sender in Python
that breaks a block, sends half of one, loses an ACK, sends a wrong
number, and is late once. The first life prints what the transfer was
and restarts; the second prints what it holds, asks again, and is told
with CAN that there is nothing more:

```text
holds no update
Complete: 40 blocks, 7 asked again
version 1.2 waits, 5000 bytes, check 11E608BA
holds version 1.2, 5000 bytes
Cancelled: 0 blocks, 0 asked again
done
```

The check holds those lines, and the chip's file: the image byte for
byte, and nothing after it touched. On QEMU 10.2.1 the check is left out,
with the reason: that build puts the chip on the bus of a second I2C
controller, which the program does not use. Another check, which needs
no chip, restarts a program twice there and reads its storage back.

## On the bench

On a computer the simulated board has one life, so `tests.zeno` tests
the parts and not the restart: the bench plays the sender on serial
port 1 (`bench.serial_function`) and the chip on I2C bus 0
(`bench.i2c_function`). The five tests: an image of 5,000 bytes arrives
and is kept; a broken block is asked for again; a lost ACK, where the
block comes twice and is kept once; a sender that stops, with ten asks
of two seconds each at most, then given up; and a wrong check, seen
when the chip is read back. They pass in `zeno test` and in every
`zeno test --build`; with no collector they need `--pool 200000`.
