# A board on a network: `examples/net/`

[`examples/net/`](../examples/net/) is the least of a network a board
needs to be found and asked, on the LM3S6965 board's Ethernet: it
answers ARP for its address, 10.0.0.2, answers a ping, echoes UDP sent
to port 7, and says by UDP broadcast to port 5000 how many frames it
has answered. It is new in 0.31 (decision 91.7).

```text
zeno test examples/net                                            # the frames by hand
zeno build --board boards/lm3s6965evb examples/net/main.zeno
python3 tools/board.py --only examples/net --board lm3s6965evb    # on QEMU, on a network
```

## The files

| file | what it is |
|---|---|
| `mac.zeno` | the chip's Ethernet controller, by its registers: `open`, `receive` and `send` |
| `net.zeno` | each frame as a packed class (Ethernet, ARP, IP, ICMP, UDP), the Internet checksum, `answer` and `beacon` |
| `main.zeno` | the firmware: a frame that comes is answered, and the count is said by broadcast |
| `tests.zeno` | the frames on a computer, written out in hexadecimal |

## Each frame as its page draws it

A frame's header is a packed class, high byte first, as the RFC draws
it ([`packed.md`](packed.md)). A field of a MAC address is a
`list[u8, 6]`, and an IP address a `list[u8, 4]`:

```zeno
packed class Ethernet high first {
    target: list[u8, 6]
    source: list[u8, 6]
    kind: u16
}
```

`Ethernet.from_bytes(frame, at = 0)` reads the front of a frame that
came, `Arp.from_bytes(frame, at = Ethernet.size)` the part after it,
and `.bytes()` makes the frame to send. The answer to a ping is sent to
where the ping came from, so `packet` takes that address as a
`list[u8, 6]` and puts a copy of it in the new frame:
`Ethernet(target=to.copy(), source=my_mac.copy(), kind=ip_kind)`
([`fixed-lists.md`](fixed-lists.md)). With no collector each list has
one owner, and the frame that came keeps its own.

The tests write each frame as the hexadecimal text a capture shows, and
read it back with `int(text, base = 16)` ([`int-base.md`](int-base.md)).
`assert back is not none` holds for the lines after it
([`testing.md`](testing.md)).

## The driver asks

Zeno's board has no part for Ethernet, so `mac.zeno` is `register` and
`unsafe`, read against the chip's data sheet ("Ethernet Controller").
It asks: `receive` looks at how many frames wait, and gives the oldest
or `none`. There is no interrupt, so a frame that comes while the
program is busy waits in the controller's queue until the next look.

The chip's own PHY, its link and its MAC address filter are not tried:
QEMU has none of them, and a frame for any address reaches the program:
`net.answer` looks at the IP address itself.

## On QEMU

`tools/board.py` joins QEMU's `lm3s6965evb` to itself by QEMU's socket
network (`-nic socket,connect=`), each frame after four bytes of its
length, and plays the other end: ARP, pings of 0, 1, 33, 56, 600 and
1472 bytes, 200 UDP echoes, and the broadcast that counts them, as fast
as QEMU goes and at the chip's speed (`-icount shift=7,align=on`). The
socket network needs no device of QEMU's, so it runs on both machines
of `board.yml`.

`main.zeno` waits for ever for its next frame, as firmware does, so
`tools/release-check.sh` and the tests that run every example leave it
out by name.

## Things to try

1. Ping the board with a frame whose IP checksum is wrong, and see that
   `answer` gives `none`.
2. Answer UDP on another port too.
3. Count the frames for other boards, and say that count in the
   broadcast.
