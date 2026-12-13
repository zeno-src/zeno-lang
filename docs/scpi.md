# A bench supply told what to do: `examples/scpi/`

[`examples/scpi/`](../examples/scpi/) is the other side of what an
instrument on a bench does: it is told. A test program on a computer,
or a person at a terminal, sends it lines of SCPI, the language bench
instruments have spoken since 1990, over TCP on port 5025 or over a
serial port, and it sets its levels, measures, and answers. The
instrument here is a bench supply of 30 V and 3 A. It is new in 0.42
(decision 103).

```text
zeno test examples/scpi                                            # the language and the supply, line by line
zeno build --board boards/lm3s6965evb examples/scpi/main.zeno
python3 tools/board.py --only examples/scpi --board lm3s6965evb    # on QEMU, told by TCP and the serial port
```

It uses three things that came with it: a negative number as a
pattern (`case -101` in `scpi.meaning`), a number written with a power
of ten and its sign (`{volts:+.5E}` is `+1.25000E+01`; the formats
are in the book's chapter on text, and these two in
[decision 103.2](decisions.md#1032-a-power-of-ten-and-the-sign-always)), and `math.finite`, which turns `nan` and
`inf` away as levels ([`math.md`](math.md)).

## The files

| file | what it is |
|---|---|
| `zeno.package` | `needs net in "../net"` |
| `scpi.zeno` | the language: a line of commands, a header's words in their long or short form, numbers with their units, MIN and MAX, the error queue, the event bits, and the commands every instrument has (`*CLS`, `*ESR?`, `*OPC?`) |
| `supply.zeno` | the instrument: what it is set to, and the commands it takes |
| `main.zeno` | the firmware: TCP on port 5025 through [`examples/net`](net.md)'s `serve.zeno`, and serial port 1 at 9600 baud |
| `tests.zeno` | lines told, and what they must answer |

## The language in a page

A line is commands parted by `;`, and ends with a line feed (a
carriage return before it is passed over). A command is a header, then
a space and what it is given. A header is words parted by `:`; a `:`
at its start is allowed. Each word may be written whole or in its
short form, the capitals it begins with, in any case: `VOLTage` is
`VOLT`, `volt`, `Voltage` or `VOLTAGE`, but not `VOLTA`. A word in
`[ ]` may be left out: `[SOURce]:VOLTage:[LEVel]` is `VOLT`,
`SOUR:VOLT` and `SOURCE:VOLTAGE:LEVEL` alike. A header that ends in
`?` asks.

The answers to a line's questions come back on one line, parted by
`;`. A line that asks nothing is answered with nothing. A number is
answered as `+1.25000E+01`: six digits, the sign always, a power of
ten. A number is given as `12.5`, `1.25E1`, `500 mV` or `0.5A`, or as
`MIN` or `MAX` (`MINIMUM`, `MAXIMUM`).

What goes wrong is not answered: it waits in a queue of eight, oldest
first, for `SYSTem:ERRor?`, which answers `-113,"Undefined header"`
and the like, and `0,"No error"` when none waits. A ninth error makes
the last one `-350,"Queue overflow"`. `*ESR?` answers the event bits
the errors set since it was last asked (16 for an execution error, 32
for a command error, 8 for the rest), and clears them. `*CLS` clears
the queue and the bits.

| error | when |
|---|---|
| -101 Invalid character | bytes that are no text |
| -104 Data type error | a level that is no number, or a number that is not finite; `OUTP` given anything but ON, OFF, 1, 0 |
| -108 Parameter not allowed | a question given anything but MIN or MAX where those are taken (`VOLT?`, `CURR?`); any other question, or `*RST` or `*CLS`, given anything. The command is not done |
| -109 Missing parameter | a level set with nothing given |
| -113 Undefined header | a header the supply does not know |
| -222 Data out of range | a level below 0 or above the most |
| -350 Queue overflow | a ninth error |
| -363 Input buffer overrun | a line longer than 200 bytes on the serial port |

## The supply

| command | what it does |
|---|---|
| `*IDN?` | `ZENO,BENCH-A,0,0.42` |
| `*RST` | 0 V, 1 A, the output off |
| `[SOURce]:VOLTage:[LEVel] <volts>`, `VOLT?`, `VOLT? MIN`, `VOLT? MAX` | the voltage, 0 to 30 V |
| `[SOURce]:CURRent:[LIMit] <amps>`, `CURR?`, `CURR? MIN`, `CURR? MAX` | the most current it gives, 0 to 3 A |
| `OUTPut:[STATe] ON`, `OFF`, `1`, `0`, `OUTP?` | the output, answered as 1 or 0 |
| `MEASure:VOLTage:[DC]?` | the voltage at the terminals: 2 mV under what it is set to, when on |
| `MEASure:CURRent:[DC]?` | the current: a load of 10 Ω, held to the limit, when on |
| `SYSTem:ERRor:[NEXT]?` | the oldest error, taken off the queue |
| `*CLS`, `*ESR?`, `*OPC?` | as above; `*OPC?` answers 1 |
| `DIAG:POOL?` | not SCPI but the example's own: the memory pool cut, the most of the text room used, and the stack's deepest, in bytes (`memory`, [`memory-readings.md`](memory-readings.md)); `0,0,0` on a computer |

```text
VOLT 12.5;CURR 500 mA;OUTP ON
VOLT?;CURR?;OUTP?                    +1.25000E+01;+5.00000E-01;1
meas:volt?;:measure:current:dc?      +1.24980E+01;+5.00000E-01
VOLT 99;VOLT? 7;SYST:ERR?;SYST:ERR?  -222,"Data out of range";-108,"Parameter not allowed"
```

A line is at most 200 bytes. On TCP, a caller that sends more than
that with no end is reset, as [`serve.zeno`](net.md) resets any caller
whose request cannot be whole. On the serial port, where there is no
one to reset, the line is passed over to its end: one -363 is queued,
and nothing of the rest of that line is read as commands.

## Talking to it

To a board on the network, any program that opens a TCP connection
will do: `nc 10.0.2.15 5025`, then type lines. A test program writes a
line and reads one back when the line asks. On QEMU, the user network
brings a port of this computer to the board:

```text
qemu-system-arm -M lm3s6965evb -nographic -kernel main.elf \
    -nic user,hostfwd=tcp:127.0.0.1:5025-10.0.2.15:5025 -serial mon:stdio -serial pty
nc 127.0.0.1 5025
```

The serial port is UART1 at 9600 baud, eight bits, no parity; a
terminal that sends a line feed at the end of a line (or a carriage
return and a line feed) is all it needs. On QEMU above it is the
`/dev/pts/N` QEMU names, for `picocom -b 9600 --omap crlf /dev/pts/N`
or `screen`. Both ports are one instrument: what is set on one is
answered on the other, and the error queue is one.

## The memory pool

With no collector (every board build) each list is a block of the
memory pool, and blocks come in sizes of 16 bytes, 32, 64 and so on: a
block given back is taken again only by a list of its own size, and
blocks are never joined ([`pool.md`](pool.md)). What the supply needs
is, for each size, the most blocks of that size alive at once, and the
200 bytes a line may have bound them:

- a line of 200 bytes has at most 200 commands, and a command at most
  200 words, and the two together no more than 201: the list of a
  line's commands and the list of a header's words are the only lists
  that grow with the line;
- an answer is at most 430 bytes (33 `VOLT?` on a line), so no segment
  the board sends is above 512 bytes;
- the errors wait in a list of at most eight.

| size | blocks | what they are |
|---|---|---|
| 2,048 | 1 | the frame that came (up to 1,514 bytes) |
| 1,024 | 3 | what waits of each of the two callers; the line taken from it |
| 64 to 512 | 4 in each size | the frames to send, made at their segment's size (3,840) |
| 512 | 2 | the answer kept for each caller |
| 16 to 2,048 | 2 in each size | the list of a line's commands and the list of a header's words: 8 bytes an item, grown by doubling, so a line of 200 `;` or 200 `:` cuts one in every size up to 2,048 (8,160 for the two) |
| 16 to 256 | at most 201 of 16 bytes, and of each larger size no more than 400 bytes' worth | the commands and words cut from a line, which together hold no more than its 200 bytes (6,416) |
| 512 and less | a few dozen | the line as text, the answer and its bytes, what the serial port has typed, the errors, what is read from a frame |

at most 28 KB (28,672 bytes) of the 32,768. Measured on the board with
`tools/board.py`, through all its checks (a line of 199 colons is the
one that cuts most), at most 16,536 bytes cut, the most of the text
room used 430 bytes of 1,024, and the stack at its deepest 1,788
bytes. After the first line of five commands, 500 more leave the pool
as it was.

## On QEMU

`tools/board.py` builds the example for `lm3s6965evb` and tells it
what to do with `tools/supply.py`: a real TCP of this computer on port
5025 through QEMU's user network, and the board's serial port 1 as a
socket. Identity, levels set and asked in long and short forms, MIN
and MAX, measurements, six errors in order (-108 among them), the
event bits, a line that comes in three parts, bytes that are no text,
a line too long on the serial port and on TCP, a second caller, twenty
more callers that each leave a line unfinished, and lines made to be
hard (199 colons, 199 semicolons, a header of 199 letters, a number of
190 digits, 33 questions, `nan` and `inf` as levels). Then 500 lines
of five commands, each answer held to Python's own `'%+.5E'`. It runs
as fast as QEMU goes and at the chip's speed, reads the pool with
`DIAG:POOL?`, and holds it to the 28,672 above.

## Things to try

- A second instrument in `supply.zeno`'s place: `scpi.zeno` is the
  language alone, and `said(line, one)` takes any `one`.
- `*SRE`, `*STB?` and a service request; `*SAV` and `*RCL` into
  `storage`.
- Several numbers in one command (`APPL 12.5, 0.5`), and `DEF` beside
  MIN and MAX.
- A level that steps to its value over time, and `*OPC?` that answers
  when it is there.
