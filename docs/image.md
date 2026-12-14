# An image checked before it is trusted: `examples/image/`

[`examples/image/`](../examples/image/) is what a board does with an
update before it lets it run: it works out the image's length, CRC-32
and SHA-256 as the image arrives, a piece of 256 bytes at a time, and
holds them to what the sender said. It is new in 0.44, with the module
`hash` ([`hash.md`](hash.md), decision 105); since 0.46 the image is one
file with what the sender says at its end, and its sums are worked out
where it lies (decision 107).

```text
zeno run examples/image/main.zeno                                  # on a computer
zeno test examples/image                                           # the sums, against known ones
zeno build --board boards/lm3s6965evb examples/image/main.zeno
python3 tools/board.py --only examples/image --board lm3s6965evb   # on QEMU
```

## The files

| file | what it is |
|---|---|
| `image.bin` | the image, 4,136 bytes: a body of 4,096 bytes that stands for an update that came over a wire, and at its end what the sender says of it, 40 bytes: the body's length and CRC-32, each 4 bytes low byte first, and its SHA-256 |
| `check.zeno` | the module: the image as a table, its last 40 bytes read by a `packed class`, the body worked out as it arrives, and what is wrong with it |
| `main.zeno` | the firmware: the image as it came, with one bit turned over, and with its last 256 bytes missing, then that the sums of the whole body take no memory, and how long each takes |
| `tests.zeno` | the sums held to the ones `tools/image.py` wrote, any bit turned over, pieces of any size, and sums known from outside |
| `zeno.package` | `package image` |

`tools/image.py` writes `image.bin` (the body is a xorshift of 32 bits
from a fixed seed, so it is the same every time), and
`tools/image.py --check` says whether it is as it writes it.

## What it prints

```text
image: 4096 bytes, crc32 e362dd00, sha256 decb5595687a9a19fa8d0616a973bdb0bd9b3ee42ec09713ba7a4dd2d8c0cde1
as it came: right
one bit turned over at 1000: crc32 0167c44d, not e362dd00; sha256 wrong
the last 256 bytes missing: 3840 bytes, not 4096; crc32 0642eca5, not e362dd00; sha256 wrong
no memory taken by the sums: true
crc32: ... us (true)
sha256: ... us (true)
```

The last two lines are how long the CRC-32 and the SHA-256 of the
whole body take: on a board, by the board's clock. They
are the computer's own on a computer, so `tools/release-check.sh` and
the tests that run every example leave the program out, and
`tools/targets.py` holds every line but the times to `zeno run`'s.

## Why both sums

A CRC-32 is quick and finds what a wire spoils: any one bit turned
over, any burst of 32 bits or fewer. It is no use against a change made
on purpose, because anybody can make bytes with a CRC-32 they choose. A
SHA-256 takes several times as long and finds both. A board that takes
an update from a wire it does not trust checks the SHA-256; the CRC-32
is what a board can check of each piece as it comes, before it writes
the piece to flash.

## The image where it lies

The image is a table, kept in flash on a board. Every function of
`hash` only reads what it is given, so `check.arrived` gives
`hash.crc32(bytes, so_far=crc)` and `sum.add(bytes)` slices of the
table straight, a piece of up to 256 bytes at a time as it would come
over a wire, and each slice is read where it lies, not copied
([`tables.md`](tables.md)). The tail is read by
`Tail.from_bytes(image, at=body)`, a `packed class` of the length, the
CRC-32 and the SHA-256. With no collector the pool holds only the sum's
own object; `main.zeno` prints that the pool holds as much after the
sums of the whole body as before them.

## On QEMU

`tools/board.py` builds it for `lm3s6965evb`, runs it under
`-icount shift=5,sleep=off` (an instruction takes 32 ns, on every
computer), and holds it to this: the five lines of sums as `zeno run`
prints them, and each of the two times below a bound that
`tools/board.py` argues from the instructions of each step. Decision
105 has the figures.
