# A front panel: `examples/panel/`

[`examples/panel/`](../examples/panel/) is the front panel of a supply
on the LM3S6965 evaluation board: three settings on its display (U, I
and the light), changed with its five buttons. Up and down choose a
setting, left and right change it, and select keeps all three in the
board's storage, so the next start begins with them. A button held down
gives its key again after half a second, and then ten times a second.

```text
zeno test examples/panel                                           # the buttons on the bench
zeno build --board boards/lm3s6965evb examples/panel/main.zeno
python3 tools/board.py --only examples/panel --board lm3s6965evb   # on QEMU, its buttons pressed
```

## The files

| file | what it is |
|---|---|
| `keys.zeno` | the five buttons: their edges counted by the board, the bounces, the key held |
| `panel.zeno` | the three settings, their rows on the display, what a key does, the storage |
| `main.zeno` | the firmware: a look at the buttons every 10 ms as a task, and a line printed for each key |
| `tests.zeno` | the buttons and the panel on a computer, with the bench's pins and clock |
| `zeno.package` | `needs display in "../display"`: the display's driver is the one of [`examples/display/`](../examples/display/), not a copy |
| `screen.expected` | the screen after seven presses, as `tools/board.py` reads it back from QEMU |

On a computer `main.zeno` waits for ever for its first key, as firmware
does: nothing presses a button there. Its tests press them on the bench.

## Edges, not levels

A button joins its pin to ground while it is pressed. The first way to
read it is its level: each look asks whether the pin is low. That loses
a press that comes and goes between two looks, and a look is late
whenever the program has just drawn a row of the display, which takes
far longer than 10 ms on this board's bus. A quick tap, or a second
key while the first is still being drawn, was lost.

So the board counts the pin's falling edges, by the interrupt of its
port, and each look takes what was counted since the last
([`interrupts.md`](interrupts.md)):

```zeno
let pin = input_pin(number, pull_up)
let edges = pin.interrupt(falling)

let came = edges.edges()      # the presses since the last look, and none from now
```

Nothing of the program runs in the interrupt: the board's own C counts,
and the program looks when it is ready.

## Bounces

A button's contacts bounce: one press gives a few edges within a few
milliseconds. `keys.zeno` takes the edges of a button within 30 ms of
its last press for the same press. It needs nothing from the board for
this, only the time of the last press.

## A key held

While a button is still low after its press, the key comes again after
half a second, and then every 100 ms, until the pin reads high. That is
a level, read at each look; only the first press is an edge.

## On QEMU

QEMU's `lm3s6965evb` has the board's five buttons, on PE0 to PE3 and
PF1, and they are pressed with the keys up, down, left, right and ctrl
(for select): `tools/board.py` sends them over QMP
(`input-send-event`). Two things differ from the real board:

- QEMU's button lines read low until a button is first let go, and a
  real one reads high. So the tool presses and lets go each button once
  when the program says `ready`. The press changes nothing on a line
  that is already low, and the edge that rises is not counted.
- QEMU runs the processor as fast as the computer can, so a row is
  drawn in no time there. With `-icount shift=7,align=on` it runs at
  about the chip's own speed, and the lost keys of the levels show.

The tool presses seven keys, each once the line of the last has come,
and holds what the program prints and the screen it draws; then two
keys at once, which are both counted and taken in the order of the
buttons. It waits for printed lines, and for a time only so that one
press comes at least 50 ms after the one before, more than the 30 ms of
a bounce.
