# A board that calls out: `examples/http_get/`

[`examples/http_get/`](../examples/http_get/) is the caller's side of
TCP, on the board of [`examples/net`](net.md). Five times a second the
board sends a reading to a server in an HTTP GET, and prints what the
server says of it. It is new in 0.33 (decision 94.2). Since 0.41 its
call is `examples/net/call.zeno` (`import net.call`), which
[`examples/mqtt`](mqtt.md) uses too (decision 102.1).

```text
zeno test examples/http_get                                            # segments by hand
zeno build --board boards/lm3s6965evb examples/http_get/main.zeno
python3 tools/board.py --only examples/http_get --board lm3s6965evb    # on QEMU, calling this computer
```

## The files

| file | what it is |
|---|---|
| `zeno.package` | `needs net in "../net"`: the frames, the TCP header and its check, and the call (`net.call`) |
| `http.zeno` | an answer read from its bytes: the status, where the body begins, its length |
| `main.zeno` | the firmware: a call, a GET, the answer printed, the close |
| `tests.zeno` | segments made outside Zeno, written out in hexadecimal |

## A call

`net.call.start(my_mac, my_ip, to, by, port, stays, now)` asks who has
`by` on the wire (ARP) and then opens: `by` is the server's address, or
the router to it where it is on another network (`net.near`), and
`stays` false gives a call that ends. `net.call.write` adds what it is
given to what waits to be acknowledged (at most 1,000 bytes together;
`net.call.writable()` says how many more it takes) and sends at once
what the server's window and its largest segment let. An
acknowledgement of a part lets that part go, and what is still not
acknowledged after a second goes again. `net.call.arrive` takes what
comes in order, and `net.call.close` closes this side once all is
acknowledged. Each step that is not answered is sent again every
second, and after five tries the call is given up. A call that waits
five seconds with nothing new is reset.

Either side may close first. When this side's FIN is acknowledged,
the call waits for the server's FIN and sends nothing again.

## The answer, read from its bytes

The answer is never made into text whole, so the program builds with
the text room as it is. `http.status` reads the three digits after
`HTTP/1.x`. `http.body_at` finds the blank line, and
`http.content_length` reads `Content-Length` in either case; more than
nine digits is no length, since a board could not hold such a body. The
answer
is whole when as many bytes of body have come as `Content-Length` says,
or when the server has closed. Only the first 200 bytes of the body
are made into text and printed, cut back to where a character of
UTF-8 begins:

```text
1: 200 ok 1 74
2: 200 ok 2 148
```

A call that is reset or given up prints `n: no call`.

## What it does not do

- One call at a time, and at most 1,000 bytes waiting to be
  acknowledged.
- It takes no more than its window of 1024 bytes: an answer that is
  longer is not taken, and the call is reset.
- This example finds the server by its address alone, on the board's
  own network; [`examples/mqtt`](mqtt.md) asks for a name (DNS) and
  goes through the router. No TLS.
- Its first sequence number comes from its port, so anyone can guess
  it.
- Of the server's options it reads only its largest segment, and it
  sends none.

## On QEMU

`tools/board.py` listens on this computer at the port that `main.zeno`
names (8080). It starts QEMU's `lm3s6965evb` behind QEMU's own network
(`-nic user`), where the board's 10.0.2.2 is this computer. The board
calls 25 times, and every fifth answer is 600 bytes longer. Each line
it prints must be the status and the first 200 bytes of the body that
was sent. The thirteenth call is taken and never answered, and the
board must print `13: no call` for it. The check runs as fast as QEMU goes and at the chip's speed.
When the port is taken, or QEMU has no user network, the check is left
out and says so.

## Things to try

- Send a reading in a POST, with its body.
- Keep the call open for a second question (HTTP/1.1 and keep-alive).
- Take the board's address from [`examples/dhcp`](dhcp.md) and not
  from a line in `main.zeno`.
