# A knob: `examples/knob/`

[`examples/knob/`](../examples/knob/) is the front panel of
[`examples/panel/`](../examples/panel/) with a knob: a rotary encoder
on two pins. A click to the right does what the key right does, and a
click to the left what the key left does, to the chosen setting. It is
new in 0.30 (decision 91).

```text
zeno test examples/knob                                           # the knob on the bench
zeno build --board boards/lm3s6965evb examples/knob/main.zeno
python3 tools/board.py --only examples/knob --board lm3s6965evb   # on QEMU, the knob turned
```

## The files

| file | what it is |
|---|---|
| `knob.zeno` | the knob on pins 32 and 33, and `steps()`, what it turned since the last look |
| `main.zeno` | the firmware: a look at the knob every millisecond as a task, four steps a click, and a line printed for each click |
| `tests.zeno` | the knob on a computer, turned on the bench's pins |
| `zeno.package` | `needs panel in "../panel"` and `needs display in "../display"`: the panel and the display's driver are those of the other examples, not copies |
| `screen.expected` | the screen after three clicks right and two left, as `tools/board.py` reads it back from QEMU |

`main.zeno` takes `Key` from the panel (`from panel.key import Key`),
and makes no button: the knob is on the pins of the buttons up and
down. On a computer it waits for ever for its first turn, as firmware
does. Its tests turn the knob on the bench.

## Two pins, a turn

An encoder has two contacts, A and B, each joining its pin to ground
for half of a step. Turned to the right, A changes before B; turned to
the left, B changes before A. Four changes make one click of the knob
this example has in mind:

| | A | B |
|---|---|---|
| at rest | high | high |
| one step right | low | high |
| two | low | low |
| three | high | low |
| a click | high | high |

Neither way of reading one pin will do. The levels, read at each look,
lose every change that comes and goes between two looks, and a look is
late whenever the panel draws a row. The edges counted on one pin
([`interrupts.md`](interrupts.md)) keep how many changes came, but not
which way the knob went: that is in which pin changed first, and in
the level of the other one at that moment.

So the board follows the two pins itself:

```zeno
from board import encoder, input_pin, pull_up

let turns = encoder(input_pin(32, pull_up), input_pin(33, pull_up))

let steps = turns.steps()     # since the last look: above 0 to the right, below to the left
```

At each change of either pin the board's own C reads both levels and
takes one step on or one back. `steps()` gives what was taken since
the last time, and none from now. Nothing of the program runs in the
interrupt (decision 50): the board counts, and the program looks when
it is ready.

- Both pins changed between two looks of the board is no step, and the
  board takes the place they are at. A turn that fast is lost, not
  turned the wrong way.
- A bounce of a contact is a step and its undoing, so it adds nothing.
- `encoder(a, b)` takes two input pins, so their pulls are the
  program's (`pull_up` here). Each pin is one encoder's: the same pin
  twice, a pin of another encoder, or a pin whose edges are counted
  with `interrupt()` is a ValueError, and so is `interrupt()` on an
  encoder's pin. A board follows a few encoders, 4 on both of Zeno's;
  one more is a ValueError. Make each encoder once, outside any loop.
- `print(turns)` shows `Encoder(32, 33)`. `encoder` and `Encoder` are
  not words Zeno keeps: a program's own of that name is used.

## On the bench

The bench's pins drive the knob in a test, a change at a time:

```zeno
test "three clicks right while the program is away" {
    bench.high(32)
    bench.high(33)
    knob.steps()
    right()
    right()
    right()
    assert knob.steps() == 12
}
```

`bench.reset()` leaves an encoder as it is, as it leaves a pin's
interrupt.

## On QEMU

QEMU's `lm3s6965evb` has no knob, but it has the board's buttons, and
the buttons up and down are on pins 32 and 33 (PE0 and PE1). So
`tools/board.py` turns the knob with the keys up (A) and down (B),
sent over QMP (`input-send-event`).

QEMU's button lines read low until a button is first let go, and the
board finds them so when it makes the knob. So on QEMU the knob rests
with both lines low (a real one at rest commonly reads high; the board
counts the same from either). QEMU lets a button go only once it was
pressed, so when the program says `ready` the tool presses up and
down, which leaves both lines low. Then, to the right, up is let go,
then down, then up is pressed, then down; to the left, the other way.
The tool never changes both lines in one message, which could reach
the board as two steps or as none.

The tool turns three clicks right and two left, a change at a time,
each once the program has said the step it took (`turned 1`): two
changes that reach QEMU with nothing between could be one change to the
board, which is no step. It does so as fast as QEMU goes and at the
chip's speed, and holds what the program prints and the screen it draws.

## Not yet

- The chip's own quadrature encoder (QEI) is not used: QEMU has none,
  so it could not be tried. The board follows the pins by the
  interrupts of their ports.
- A knob that gives one change a click, or two, is read with four steps
  a click here; such a knob divides by its own number.
- `boards/arduino-uno-q` has no encoder yet: a program that makes one
  stops at its build with one error that says what the header lacks.
