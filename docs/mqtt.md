# A board that tells a broker: `examples/mqtt/`

[`examples/mqtt/`](../examples/mqtt/) is what a supply or an inverter
on a plant's network does most: it tells. The board asks the network
for its address ([`examples/dhcp`](dhcp.md)) and for the name server,
asks the name server for the broker's address, opens one TCP
connection that stays, through the router where the broker is on
another network, and speaks MQTT 3.1.1 over it. A reading goes five
times a second, every tenth to be acknowledged, and what the broker
publishes on `bench/a/set` becomes its setpoint. It is new in 0.41
(decision 102).

```text
zeno test examples/mqtt                                            # its packets, made and read
zeno test examples/net                                             # the call and the name, segment by segment
zeno build --board boards/lm3s6965evb examples/mqtt/main.zeno
python3 tools/board.py --only examples/mqtt --board lm3s6965evb    # on QEMU, with its whole network made by frames
```

## The files

| file | what it is |
|---|---|
| `zeno.package` | `needs net in "../net"` and `needs dhcp in "../dhcp"` |
| `mqtt.zeno` | MQTT's packets as the client writes and reads them: CONNECT, SUBSCRIBE, PUBLISH, PUBACK, PINGREQ, DISCONNECT; how long a packet says it is, and whether all of it has come |
| `main.zeno` | the firmware: the lease, the name, the call, the readings, what is set |
| `tests.zeno` | the packets, byte for byte |

It stands on three files of [`examples/net`](net.md):

| file | what it is |
|---|---|
| `call.zeno` | the caller's side of TCP (`import net.call`), the one [`examples/http_get`](http-get.md) uses too |
| `dns.zeno` | a name asked of a name server, and its answer read (`import net.dns`) |
| `net.zeno` | `near`: the address to ask the wire for; `who_has` and `has`: the question and its answer |

## The steps

```text
address -> neighbour -> name -> calling -> greeting -> listening -> telling
```

- **address.** Once the lease is bound, the board prints what it is
  and who its name server is: `I am 10.0.2.15, names by 192.0.2.53`.
- **neighbour.** It asks the wire who has the name server, or the
  router to it: `net.near(to, my_ip, mask, router)` gives `to` where
  `to` is on the board's network, and the router where it is not.
- **name.** It asks the name server for `broker.bench.test` (an A
  record) and reads the answer: an address, no such name, or bytes
  that are no answer to the question (another number, cut short, from
  another port), which are passed over. Names the answer gives first
  (an alias) are passed over to the address. Only the name server the
  lease named is listened to.
- **calling.** `net.call.start(my_mac, my_ip, to, by, 1883, true, now)`:
  `by` is `net.near(to, ...)`, and `true` says the call stays.
- **greeting, listening.** CONNECT (a clean session, kept alive every
  ten seconds), then SUBSCRIBE to `bench/a/set`.
- **telling.** A reading, `{"n":1,"mv":11999}`, on `bench/a/mv`. Every
  tenth asks for a PUBACK (QoS 1); not acknowledged in two seconds, it
  goes again, marked so (DUP). With nothing heard or said for half the
  keep-alive, a PINGREQ goes; with nothing heard for twice it, the
  board says `the broker is silent` and gives the call up.
- A packet is written whole or not at all (`net.call.writable()`): a
  reading that does not fit what waits to be acknowledged is not sent,
  and the next one tries again.

When the call fails or the broker closes, the board waits and goes
back to the name. When the name server says nothing five times, it
says so and does the same. When the lease is lost (a renewal refused),
the call is given up without a word on the wire, since the address is
no longer the board's, and all begins again with the next lease.

## The call, and what it learned to do

`call.zeno` was `examples/http_get/caller.zeno` until 0.40, a call that
asks one question and closes. A call that stays needed more:

- `stays`: an open call with nothing to say is not given up. The
  program's own keep-alive finds a dead broker.
- `write` adds to what waits to be acknowledged (at most 1,000 bytes;
  `writable()` says how many more fit) and sends at once what the
  broker's window and largest segment let; the rest goes with the
  acknowledgement that makes room. Into a shut window what waits goes
  again after a second, and a window that stays shut through five
  tries gives the call up, as any step not answered does. An acknowledgement of a part lets
  that part go. A real TCP acknowledges a small segment late, so a
  reading and a PUBACK must be able to go one after the other.
- The broker's largest segment is read from its opening answer: 536
  bytes where it says none.
- What came is taken by the program with `taken(count)`, which cuts it
  from the front of `came`; when the room said last was under half and
  is no longer, the acknowledgement that says so is the frame it gives.
- Every number that is added to wraps at 2^32: a call that stays for
  days passes it.
- A segment that begins with bytes the board has and goes on past them,
  as a TCP sends one again joined with the next, has only its new part
  read.

## What MQTT it takes, and what not

It takes MQTT 3.1.1 as a client: CONNECT with a clean session and a
name, SUBSCRIBE to one topic at QoS 0, PUBLISH at QoS 0 and 1, PUBACK
both ways, PINGREQ, and DISCONNECT. A packet whose length says more
than the call's room of 1,024 bytes can never be whole there: it is
passed over as it comes, and the board says
`a packet of N bytes is longer than the room: passed over`.

Not taken: QoS 2, a will, a name and password, TLS, several
subscriptions or wildcards, a session kept across calls.

## The memory pool

With no collector (every board build) each list is a block of the
memory pool, and blocks come in sizes of 16 bytes, 32, 64 and so on: a
block given back is taken again only by a list of its own size, and
blocks are never joined ([`pool.md`](pool.md)). The program is written
so that the most blocks alive at once in each size is known:

- one call, and `came` held to its room of 1,024 bytes;
- what waits to be acknowledged held to 1,000 bytes;
- one frame made at a time, sent before the next is made;
- a packet longer than the room is never cut out of `came`.

| size | blocks | what they are |
|---|---|---|
| 2,048 | 1 | the frame that came (up to 1,514 bytes) |
| 1,024 | 3 | `came`; the packet cut from it; `last`, what waits to be acknowledged |
| 64 to 2,048 | 1 in each size | the frame to send, made at its segment's size (4,032) |
| 64 to 1,024 | 2 in each size | the segment inside it, and the part of `last` it carries (3,968) |
| 512 and less | a few dozen | a reading's text and its packet, the topic, DHCP's and DNS's messages, what is read from a frame |

at most 16 KB (16,384 bytes) of the 32,768. Measured on the board with
`tools/board.py`'s broker, through all its checks, at most 12,552
bytes cut, and 12,976 with a reading every 20 ms; with a broker on
this computer, a reading every 20 ms, 6,208, and a broker that
publishes as fast as the window lets it, 7,376.

## On QEMU

QEMU's user network puts everything on the board's own network, so it
cannot show a router. `tools/board.py` runs the board behind QEMU's
socket network instead, and `tools/broker.py` makes all of its network
by frames: the DHCP server and the router (10.0.2.1), a name server
(192.0.2.53) and the broker (198.51.100.7), both on other networks.
Every frame the board sends them must go to the router's wire address,
and the board must never ask the wire who has them. The name is
answered after four answers that are none, one of them from a stranger
with the right number. The readings must come
each once and in order through acknowledgements late and in parts, and
through windows small and shut that the broker says only with its next
acknowledgement, and never past the window said. The
broker sends a setpoint in two pieces, setpoints as fast as the window
lets, and a packet longer than the room; it closes, closes in the
middle of a packet, and goes silent; the name server goes silent; a
lease is renewed and one is refused. After each the board must tell
on. It runs as fast as QEMU goes and at the chip's speed, and says how
much of the pool was cut, which must be no more than the 16,384 above.

## Things to try

- A second subscription, or a topic with a wildcard.
- A reading kept while the call is down, and sent when it is back.
- The name kept for as long as the answer says it holds.
