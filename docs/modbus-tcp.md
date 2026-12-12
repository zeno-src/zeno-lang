# Modbus over TCP on the board: `examples/modbus_tcp/`

[`examples/modbus_tcp/`](../examples/modbus_tcp/) is a meter on a
network: the board of [`examples/net`](net.md) answers Modbus over TCP
on port 502, its holding registers read (function 3) and one written
(function 6). The TCP is written in Zeno. It is new in 0.32 (decision
93.3).

```text
zeno test examples/modbus_tcp                                            # segments by hand
zeno build --board boards/lm3s6965evb examples/modbus_tcp/main.zeno
python3 tools/board.py --only examples/modbus_tcp --board lm3s6965evb    # on QEMU, called by TCP
```

## The files

| file | what it is |
|---|---|
| `zeno.package` | `needs net in "../net"`: the frames, the Ethernet and the TCP of `examples/net` |
| `modbus.zeno` | the seven bytes of header (MBAP), the registers, the answers and the refusals |
| `main.zeno` | the firmware: each frame is answered by `net` (ARP, ping) or by `net.serve`, the TCP, given Modbus's `whole`, `answer` and `wrong` |
| `tests.zeno` | segments on a computer, written out in hexadecimal |

`examples/net` is a package (its `zeno.package` says `package net`), so
nothing of it is copied: `import net` is its `net.zeno`, `import
net.mac` its `mac.zeno`, written `net.mac.receive()` where it is used
([`using-packages.md`](using-packages.md)), and `import net.serve` its
`serve.zeno`, a TCP that waits to be called: two callers in a table.

Until 0.36 the TCP was this example's own `tcp.zeno`, which called
`modbus` by name. It moved to `examples/net` so that another protocol
can be served by it ([`page.md`](page.md)): `arrive` is given three
functions, and whether the board closes after an answer. Since 0.37
`answer` writes its answer onto the end of the list it is given, what
the TCP keeps until the caller has it, so that no copy is made of it.

```zeno
net.serve.arrive(frame, my_mac, my_ip, 502, modbus.whole, modbus.answer, modbus.wrong, false)
```

`tick` is told the same `false`: a master that stays open and asks now
and then keeps its place, as Modbus masters do. A board told `true`
resets a caller whose whole request has not come five seconds after
its opening.

## Bytes that come as a stream

TCP gives bytes in order, not requests: two requests may come in one
segment, and one in two. What came waits in the caller's list until a
whole request is there, and then the request is taken off the front:

```zeno
callers[who].waiting.extend(frame.slice(data_at, end))
var size = whole(callers[who].waiting)
while size is not none {
    back.extend(answer(callers[who].waiting.cut(0, size)))
    size = whole(callers[who].waiting)
}
```

`callers` is a `let` at the top of `serve.zeno`, so with no collector a
function changes the lists in it where they are and gives none of them
a new one. `extend` adds to the field of an item of it, and `cut` takes
the request off the front ([`library.md`](library.md)).

A request whose header says a length no request has (below 2, or above
254: the unit and at most 253 bytes of Modbus) can never be read, nor
anything after it. What waits is dropped, and the caller is reset and
forgotten.

## What this TCP is not

It is the least a board needs to be called, and no more:

- of the options only the caller's largest segment is read, from its
  opening (536 bytes where it says none, at most 1460); none is sent,
  and this side's window is always 1024;
- two callers at once; a third is reset;
- an answer is kept until it is acknowledged, and goes in segments:
  two at once, two more for each acknowledgement that takes some,
  never more on their way than the caller's window. What is not taken
  goes again from its first byte not taken when the caller repeats
  itself or stays silent for a second, and the caller is given up
  after eight tries. A Modbus answer is one segment;
- it waits to be called, and never calls.

`arrive` gives the frames to send (at most two), as `tick` does:

```zeno
for segment in net.serve.arrive(frame, my_mac, my_ip, 502, modbus.whole, modbus.answer, modbus.wrong, false) {
    net.mac.send(segment)
}
```

The chip's own PHY, its link and its address filter are not tried: QEMU
has none of them.

## On QEMU

`tools/board.py` starts QEMU's `lm3s6965evb` behind QEMU's own network
(`-nic user,hostfwd=tcp:127.0.0.1:N-10.0.2.15:502`), so the computer's
own TCP calls the board with an ordinary socket: a register written and
read back, refusals, two requests in one send, a request in two parts,
two callers at once 500 times, and 30 callers one after another, as
fast as QEMU goes and at the chip's speed (`-icount shift=5,align=on`).
A QEMU with no user network leaves this check out and says so.

## Things to try

- Read the registers from another Modbus tool on the computer, at the
  port `tools/board.py` forwards.
- Answer function 16, several registers written at once.
- A third caller: one more `Caller` in the table.
