# A page on the board: `examples/page/`

[`examples/page/`](../examples/page/) is a supply on a network that says
how it is: the board of [`examples/net`](net.md) answers HTTP on port 80,
and the answers are JSON, written by `json.write` and read by
`json.parse(text, Class)` ([`json.md`](json.md)) in the firmware itself.
It is new in 0.36 (decision 97); since 0.37 it serves its own page too,
from a table made from `page.html` (decision 98), since 0.38 it
says how full its memory is (`import memory`, decision 99), and since
0.40 it sends the page from that table where it lies, so its size costs
the memory pool nothing (decision 101).

```text
zeno test examples/page                                              # requests and segments by hand
zeno build --board boards/lm3s6965evb --stack 8192 examples/page/main.zeno   # the stack in a room of its own
python3 tools/board.py --only examples/page --board lm3s6965evb      # on QEMU, called by HTTP
```

| asked | answered |
|---|---|
| `GET /` | 200, `text/html; charset=utf-8`: `page.html`, which shows the readings, asks `/status` each second, and has buttons that post to `/wanted` |
| `GET /status` | 200 and the readings: `{"name":"bench \"A\"","voltage":11999,"setpoint":12000,"on":true,"warmth":36.5,"late":0,"last":[11999,12000,11999],"pool":14200,"pool_size":32768,"stack":1600,"stack_size":8192}`. The last four are the board's memory ([`memory-readings.md`](memory-readings.md)): the pool taken and its size, the stack's deepest and its room (8,192 bytes with `--stack 8192`; the deepest measured under callers that make TCP hard was 1,892), each `null` where nothing is counted, as on a computer |
| `POST /wanted` with `{"setpoint": 11500}` or `{"on": false}` | 200 and the readings, the change kept; a member it leaves out stays as it is, and one it does not know is passed over |
| `POST /wanted` with `{"setpoint": "x"}` | 400: ``{"error":"`setpoint` of http.Wanted should be an int, and the JSON has text"}`` |
| `POST /wanted` with `{"setpoint": 99500}` | 422: `{"error":"the setpoint is 0 to 20000 mV"}` |
| anything else | 404 |

## The files

| file | what it is |
|---|---|
| `zeno.package` | `needs net in "../net"`: the frames, the Ethernet and the TCP of `examples/net` |
| `http.zeno` | the request read from its bytes, the answer made: `whole`, `answer` (which writes the answer, or the page's head, onto the end of the list it is given, and gives the table whose bytes follow: `page`, or `net.serve.nothing`), `wrong`, the classes `Status`, `Wanted`, `Problem`, and `page`, the table made from `page.html` |
| `page.html` | the page, 1,831 bytes, which shows the memory under the readings ("Memory: 14,200 of 32,768 bytes; stack 1,600 of 8,192" in Chromium) and nothing for a `null`: kept in flash as `const page: table[u8] from "page.html"` ([`tables.md`](tables.md)) |
| `main.zeno` | the firmware: each frame is answered by `net` (ARP, ping) or by `net.serve`, the TCP, given HTTP's three functions |
| `tests.zeno` | requests on a computer, and segments of TCP made by hand |

## The JSON

What a caller may ask for is a class, and the text is read into it:

```zeno
class Wanted {
    setpoint: int or none
    on: bool or none
}

let wanted = json.parse(text_of(request, end, len(request), largest), Wanted)
```

A member that is not there is `none`, so the board changes only what
was asked. A text that does not fit raises a `ValueError`, whose
message is the body of the 400: the caller is told which member and
why, in the words every build of Zeno uses. The readings are a
`Status`, written whole by `json.write(status)`.

## HTTP, as little as a board needs

- A request is whole when its head has ended (an empty line) and as
  many bytes as `Content-Length` says have come after it. Only a short
  line of it is ever made text (the first line, a `Content-Length`
  line): a caller cannot fill the board's room for text with a long
  head.
- A request is at most 768 bytes (`largest`), head and body: one
  longer can never be whole, and the caller is reset and forgotten.
- Every answer says `Connection: close` and goes with the board's
  close, so a caller that stays cannot hold one of the two places.
- The page is its head and the table's bytes: no text is made of it,
  and no list. The TCP keeps the head, and each segment's part of the
  page is put into the frame from the table, in flash.
  An answer of JSON is at most 1460 bytes: `reply` makes a longer one
  a 500. The readings are a few hundred bytes; an answer near that
  needs a room for text of twice that (`--text-room 4096`, as the
  tests are run with no collector).

## The page, and the memory pool

With no collector (every board build) each list is a block of the
memory pool, and blocks come in sizes of 16 bytes, 32, 64 and so on: a
block given back is taken again only by a list of its own size, and
blocks are never joined ([`pool.md`](pool.md)). So what a board needs
is, for each size, the most blocks of that size alive at once. The
example is written so that this is known from the program, whatever
the callers do and whatever the page:

- the page is never in the pool: `http.answer` writes its head into
  what the TCP keeps for the caller (`last`) and gives the table, and
  each segment takes its part of the page from the table where it
  lies;
- a caller has one answer kept at a time; what it sends meanwhile
  waits, at most 768 bytes of it (`largest`), and the board's window
  says the room left;
- the answer, a head or one answer of JSON, is written straight into
  `last`, and that list keeps its room once grown: one block for each
  of the two places;
- an acknowledgement makes no list (what it takes is counted);
- a segment is one list, made at its size and filled where it is.

The blocks alive at once are, by size:

| size | blocks | what they are |
|---|---|---|
| 2,048 | 1 | the frame that came (up to 1,514 bytes) |
| 1,024 | 3 | what waits of each place; the request taken from it |
| 64 to 2,048 | 4 in each size | the frames to send: `arrive` gives at most two, `tick` at most two for each place, four, and they are sent before the next are made. Each is made at its segment's size, so the callers' largest segments choose the sizes, and over time four blocks may be cut in every size from 64 up (4,032 bytes for each, 16,128 for four) |
| 512 | 2 | the answer kept for each place: the page's head (about 100 bytes), or one answer of JSON (the readings, at their widest, are under 512 bytes) |
| 512 and less | a few dozen | the JSON's text and its bytes, the headers of a segment, what is read from a frame |

at most 24 KB (24,576 bytes) of the 32,768, whatever the callers do and
however long the page. Measured on the board, with callers that make
TCP hard (`tools/page_callers.py`: odd largest segments, small and shut
windows, lost segments, half acknowledgements, requests in two parts
or with the caller's own close), two at a time, 1,200 calls over six
seeds: every page right, and at most 11,312 bytes of the pool cut
(0.39.0, which kept the page in `last`, cut up to 14,184 on the same
calls). `tools/board.py` runs 100 of them with a fixed seed, says how
much was cut and holds it to 24,576 bytes, and then asks `/status`: the
board's own reading of its pool (`memory.pool_taken()`) must be what
QEMU's monitor reads in its RAM, and its stack within its room. Then it
does the same with a page of 8,000 bytes.

What limits a page now is the flash, and the two places for callers:

| page | pool cut, most measured | |
|---|---|---|
| 1,831 bytes, the example | 11,312 | 1,200 hard calls over six seeds |
| 8,000 bytes | 14,640 | the same calls, in the same default pool: every caller right but those that take the page in small pieces through a window that shuts, which are slow (until 0.40 this page needed `--pool 57344`) |
| 60,000 and 200,000 bytes | 7,624 | a plain caller, three times each. Callers that make TCP hard, through small windows and lost segments, hold the two places for long with a page this long, and the next callers are reset |
| about 205,000 bytes | | the most the LM3S6965's 256 KB of flash hold beside the program: a longer page is refused by the build, "the program is N bytes more than the flash of this board holds" |

## The TCP's close

The TCP is `examples/net/serve.zeno`, the one Modbus over TCP uses
([`modbus-tcp.md`](modbus-tcp.md)), told to close with its answer. It
gives the frames to send, at most two:

```zeno
for segment in net.serve.arrive(frame, my_mac, my_ip, 80, http.whole, http.answer, http.wrong, true) {
    net.mac.send(segment)
}
```

An answer goes in segments no longer than the caller's largest, which
its opening says (536 bytes where it says none, at most 1460): two at
once, two more for each acknowledgement that takes some, and never
more on their way than the caller's window. An acknowledgement of half
a segment takes half. The board's close goes on the segment that ends
the answer, and the caller's place is kept until both closes are
taken: the board's (the caller acknowledges it) and the caller's (the
board acknowledges it).

- What is not acknowledged after a second goes again from its first
  byte not taken, two segments, and the rest as they are taken. A
  window that had no room and opens lets what waits go at once.
- An acknowledgement of all of the answer but not the board's close
  takes all but its last byte, which goes again with the close.

- If the caller closes without having had all of the answer (it was
  lost, or the two closes crossed), its close is acknowledged and the
  answer goes again with the board's, and again at each try after.
- Once the board's close is taken nothing goes again; the caller's
  close is awaited as long as eight tries would take, and then the
  caller is reset and forgotten.
- A caller whose whole request has not come five seconds after its
  opening is reset and forgotten. Two callers that opened and said
  nothing would otherwise hold both places for as long as they stayed,
  and the page would answer nobody. `tick` is told so, as `arrive` is:

```zeno
for again in net.serve.tick(my_mac, my_ip, 80, true) {
```

One thing this TCP does not do, and says here:

- A caller that sends its request with its own close (it closes
  first) gets the answer with the board's close, kept as any answer is
  until it is taken.
- There is no waiting after the last acknowledgement (TIME_WAIT): the
  place is free at once, so a caller whose last segment was lost gets
  a reset to its close sent again. It was closing anyway.

## What a firmware build does with an infinity

`json.write` of a float that is an infinity or a NaN raises a
`ValueError` in `zeno run`; a firmware build stops there, as at
`int(x)` of one. A board whose readings may be NaN, a sensor that
answers nothing, asks before it writes:

```zeno
if reading - reading == 0.0 {
    status.warmth = reading
}
```

## On QEMU

`tools/board.py` starts QEMU's `lm3s6965evb` behind QEMU's own network
(`-nic user,hostfwd=tcp:127.0.0.1:N-10.0.2.15:80`), so the computer's
own HTTP, Python's `http.client`, calls the board: the page, whose
bytes are `page.html`'s, the status as JSON,
a change wanted and kept, a member the class has not passed over, the
400 above word for word, a 422, a 404, a head sent in two segments, a
request longer than the board takes refused and the next one answered,
and 200 calls one after another, as fast as QEMU goes and at the chip's
speed (`-icount shift=5,align=on`). A QEMU with no user network leaves
this check out and says so. curl answers alike, and a browser shows
the page: headless Chromium loads it, reads the voltage from
`/status`, and "Off" and "Set" post and show what the board kept, as
fast as QEMU goes and at the chip's speed, with the two places for
callers there are.

```text
curl http://127.0.0.1:N/
curl http://127.0.0.1:N/status
curl -d '{"setpoint": 11000}' http://127.0.0.1:N/wanted
```

## Things to try

- A second file served, `/style.css`, from a table of its own.
- `POST /wanted` with `{"on": "yes"}`, and read the 400.
- A third caller: one more `Caller` in the table of `serve.zeno`.
