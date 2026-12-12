# An inverter: `examples/drive/`

[`examples/drive/`](../examples/drive/) is the modulator of a
three-phase inverter for a motor: two measured currents in, the duty
of each of the three legs out, once a pass on a beat of 100 µs. It is
written in whole numbers, as [`examples/loop/`](loop.md) is, for a chip
with no float unit. It is new in 0.35 (decision 96).

```text
zeno run examples/drive/main.zeno                                 # on a computer
zeno test examples/drive                                          # the sums, held to Python's
zeno build --board boards/lm3s6965evb examples/drive/main.zeno
python3 tools/board.py --only examples/drive --board lm3s6965evb  # on QEMU
```

## The files

| file | what it is |
|---|---|
| `drive.zeno` | the module: the table of sines, `sin()`, `pass()`, the three duties, `reset()` |
| `main.zeno` | the firmware: a `ticker(100 us)`, currents made from a turning angle, and a line each 10,000 ticks |
| `tests.zeno` | the sums, held to the same sums done in Python |
| `zeno.package` | `package drive` |

## Numbers

A current is a fraction of the full scale, and 32768 stands for 1.0.
An angle is a fraction of a turn, and 65536 is one turn, so an angle
that runs over wraps with `& 65535`. A duty runs from 0 to 32767. Why
whole numbers and not doubles on such a chip is in
[`loop.md`](loop.md#why-whole-numbers).

## A table of sines

```zeno
const sine: table[i16] = [
    0, 804, 1608, 2410, 3212, 4011, 4808, 5602,
    ...
]
```

The sine of each 256th of a turn, kept in flash ([`tables.md`](tables.md)).
A `const` is written out, not worked out, so the table was written by
one line of Python, which the file keeps in a comment.
`sin(a)` takes the item below the angle and goes the part of the way
to the next that the angle's last eight bits say.

## One pass

`pass(ia, ib, speed, want)` takes the currents of two legs (the three
add up to nothing, so the third is known), adds `speed` to the angle,
and then:

- **Clarke** turns the three currents into two at right angles,
  `alpha` and `beta`.
- **Park** turns those two as the rotor sees them, by its angle: `d`
  along its field and `q` across it, which stand still while the rotor
  turns.
- **Two regulators**, each a PI controller as in `examples/loop`, hold
  `d` at nothing and `q` at `want`: the current that turns the motor.
- **The way back**: what the regulators ask is turned by the angle
  again, into a voltage for each of the three legs.
- **The middle**: the middle of the highest and the lowest of the three
  is taken off all three, so the legs use the whole of the supply.
  Then each becomes a duty around half.

`duty_a()`, `duty_b()` and `duty_c()` give what the last pass left.

## On a beat

```zeno
let beat = ticker(100 us)
for second in range(3) {
    for i in range(10000) {
        if beat.wait() != 1 {
            late += 1
        }
        where = where + speed & 65535
        let ia = drive.sin(where) * 3 >> 3
        let ib = drive.sin(where + 43691 & 65535) * 3 >> 3
        drive.pass(ia, ib, speed, want)
    }
    print(f"{drive.duty_a()} {drive.duty_b()} {drive.duty_c()}, {late} late")
    beat.restart()
}
```

Nothing is wired to the board, so the currents are made from an angle
that turns as the rotor does. On `lm3s6965evb` under QEMU, at the
chip's speed, it prints:

```text
28829 25346 3939, 0 late
29412 10401 3356, 0 late
29741 3027 13247, 0 late
```

The duties are the sums', the same on every machine and the same as
Python's. On a computer the late count shows how the computer kept
the beat, and is not a fault of the program, so `tools/board.py` holds
only the duties to another build's, and `tools/release-check.sh` and
the tests of every example leave this one out.

## The tests

`tests.zeno` holds the sums to Python's: the sine at the table's items
and between two; the first five passes; the highest and lowest duty
adding up to a whole (the middle stays at half) over 1000 passes; and
currents that already are what is wanted, which the regulators hold
with the duties near half.

```text
zeno test examples/drive
zeno test --build --no-collector --memory examples/drive
```
