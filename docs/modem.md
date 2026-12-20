# A cellular modem: `examples/modem/`

[`examples/modem/`](../examples/modem/) talks to a cellular modem on
serial port 1 of the LM3S6965 board, as firmware that reports a fault
by text message does. It asks how good the signal is (`AT+CSQ`) and
what time the network says it is (`AT+CCLK?`), sends a text message,
and prints what it found in columns.

```text
zeno build --board boards/lm3s6965evb examples/modem/main.zeno
python3 tools/board.py --only examples/modem --board lm3s6965evb    # on QEMU, with a modem
zeno test examples/modem                                             # the modem on the bench
zeno run examples/modem/main.zeno                                    # port 1 is the terminal
```

On the board, with the modem that `tools/board.py` plays on UART1, it
prints:

```text
what        value  note
signal         23  excellent, -67 dBm
clock    13:05:22  2026-12-20, zone +330 min
message         7  sent
done
```

On a computer port 1 is the terminal, which answers nothing, so the
report says `no answer` and the message has no number: `none`, `not
sent`.

## The files

| file | what it is |
|---|---|
| `modem.zeno` | `Line`, the lines a modem answers with; `read`, a line into its case; `ask`, a command and its answer; `send_text`; `report` |
| `main.zeno` | asks, sends, reports |
| `tests.zeno` | the lines read on a computer, and the modem played by the bench (`bench.serial_function`) |

## What a modem says

A command is sent with `\r` after it. The modem says it back (its
echo), then the lines of its answer, each ended by `\r\n`, and a last
line: `OK`, `ERROR`, or `+CME ERROR: 30` with the reason as a number.

```text
AT+CSQ
+CSQ: 23,99
OK
```

`read` takes the name before the `:` and the fields after it. A field
in quotes may hold a comma, as the sender `"Müller, Jürgen"` of a
message does, so `fields` keeps track of the quotes. The bytes of a
line are read into a `list[u8]` and made a text with `str.from_bytes`,
so that a name outside ASCII arrives as it was sent.

## A text message ends with Ctrl-Z

Every modem takes a text message the same way:

1. `AT+CMGS="+4912345678"` and `\r`;
2. the modem answers `> `: it waits for the text;
3. the text, and the character 0x1A, Ctrl-Z, which ends it;
4. the modem answers `+CMGS: 7` (the number the network gave the
   message) and `OK`.

The character 0x1A is written in the text by its number:

```zeno
const END_OF_TEXT = "\x1A"
port.write(text + END_OF_TEXT)
```

A text has `\n`, `\t`, `\r`, `\\`, `\"` and `\'`, and any other
character by its number: `\x1A` (two hex digits, 01 to 7F) or
`\u{E9}` (one to six hex digits in braces). [`escapes-and-formats.md`](escapes-and-formats.md)
says more.

## The report in columns

`report` lines up a name, a value and what it means:

```zeno
print(f"{'signal':<8} {rssi:>8}  {quality(rssi)}, {-113 + 2 * rssi} dBm")
let note = if sent is none { "not sent" } else { "sent" }
print(f"{'message':<8} {sent:8}  {note}")
```

`sent` is an `int or none`. With a width alone, a number lines up to
the right and `none` to the left, as a text does, in `zeno run` and in
every build. A format that asks for a number, such as `{sent:x}`, is
refused when the program is checked: `sent` may be none, and the check
for `none` comes first, as it does for `sent + 1`.

## The modem on the bench

`tests.zeno` gives port 1 to a function that answers what a modem
answers (`bench.serial_function(1, answering)`). Each `write` reaches
it with its bytes, and the bytes it gives back arrive on the port. The
message the modem was given is kept, and a test holds that its last
byte is 26.

## On QEMU

`tools/board.py --only examples/modem` builds `main.zeno` for the
board, starts QEMU with UART1 on a socket, and answers there as a modem
does: each command up to its `\r`, the prompt after `AT+CMGS`, and the
text up to its Ctrl-Z. It holds that the commands came as written, that
the message came as its UTF-8 bytes and 0x1A, and that the board
printed the lines above.
