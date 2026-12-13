# A board on a network: `examples/net/`

[`examples/net/`](../examples/net/) is the least of a network a board
needs to be found and asked, on the LM3S6965 board's Ethernet: it
answers ARP for its address, 10.0.0.2, answers a ping, echoes UDP sent
to port 7, and says by UDP broadcast to port 5000 how many frames it
has answered. It is new in 0.31 (decision 92.7).

```text
zeno test examples/net                                            # the frames by hand
zeno build --board boards/lm3s6965evb examples/net/main.zeno
python3 tools/board.py --only examples/net --board lm3s6965evb    # on QEMU, on a network
```

## The files

| file | what it is |
|---|---|
| `mac.zeno` | the chip's Ethernet controller, by its registers: `open`, `receive` and `send` |
| `net.zeno` | each frame as a packed class (Ethernet, ARP, IP, ICMP, UDP, TCP), the Internet checksum, the check of a TCP segment, `answer` and `beacon`; who has an address on the wire (`who_has`, `has`), the address to ask for to reach another (`near`), and the other side's largest segment (`largest`) |
| `serve.zeno` | a TCP that waits to be called, on one port, for two callers at once; what a request is and what answers it are given to its `arrive` ([`modbus-tcp.md`](modbus-tcp.md), [`page.md`](page.md), [`scpi.md`](scpi.md)) |
| `call.zeno` | the caller's side of TCP: one connection that the board opens, through the router where the address is on another network, that may stay ([`http-get.md`](http-get.md), [`mqtt.md`](mqtt.md)) |
| `dns.zeno` | a name asked of a name server, and its answer read ([`mqtt.md`](mqtt.md)) |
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

## The checksum in pieces

`net.checksum(bytes, start, count)` is two functions:
`net.word_sum(bytes, start, count)` adds the bytes as 16-bit numbers,
high byte first, and keeps the carries; `net.folded(sum)` folds the
carries in and gives the ones' complement. Sums of pieces add up to the
sum of the whole when every piece but the last has an even count, so a
check over bytes that are not side by side needs no list of them.
`net.tcp_check(source, target, bytes, start, count)` is the check of a
TCP segment: the two addresses, the protocol and the length as if they
stood in front of it, and the segment summed where it is in the frame.
A segment that came is whole when its check is 0:

```zeno
if net.tcp_check(ip.source, ip.target, frame, start, end - start) != 0 {
    return none
}
```

`examples/modbus_tcp` and `examples/http_get` take `net.Tcp` and
`net.tcp_check` from here.

## On QEMU

`tools/board.py` joins QEMU's `lm3s6965evb` to itself by QEMU's socket
network (`-nic socket,connect=`), each frame after four bytes of its
length, and plays the other end: ARP, pings of 0, 1, 33, 56, 600 and
1472 bytes, 200 UDP echoes, and the broadcast that counts them, as fast
as QEMU goes and at the chip's speed (`-icount shift=5,align=on`). The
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
