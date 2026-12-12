# A control loop: `examples/loop/`

[`examples/loop/`](../examples/loop/) is the control loop of a buck
converter, as on a chip with no float unit: a beat of 100 µs, kept by
a [ticker](ticker.md), and the regulator in whole numbers. It is new
in 0.34 (decision 95).

```text
zeno run examples/loop/main.zeno                                  # on a computer
zeno test examples/loop                                           # the regulator's sums
zeno build --board boards/lm3s6965evb examples/loop/main.zeno
python3 tools/board.py --only examples/loop --board lm3s6965evb   # on QEMU
```

## The files

| file | what it is |
|---|---|
| `regulator.zeno` | the module: a filter of what was measured and a PI controller, one `pass()` a tick |
| `main.zeno` | the firmware: a `ticker(100 us)`, a model of the converter, and a line each 10,000 ticks |
| `tests.zeno` | the regulator's sums, held to the same sums done outside Zeno |
| `zeno.package` | `package loop` |

## Why whole numbers

A chip with no float unit, such as the Cortex-M3 of `lm3s6965evb`,
does each sum on a double in a routine of the C library, many times
the work of the same sum on whole numbers. A loop of 100 µs does not
have that time to spare. So in `regulator.zeno` a voltage is in
millivolts, and the numbers of the filter and of the controller are
fractions of 32768, which stands for 1.0:

```zeno
function pass(measured: int, setpoint: int) -> int {
    let y = (2212 * measured + 4420 * x1 + 2212 * x2 + 37454 * y1 - 13527 * y2) >> 15
    x2 = x1
    x1 = measured
    y2 = y1
    y1 = y
    let error = setpoint - y
    integral = clamp(integral + error * 13, 0, most << 10)
    return clamp((error * 671 >> 10) + (integral >> 10), 0, most)
}
```

The filter is a second-order low pass with its corner at a tenth of
the rate of the loop. The controller gives the duty of the switch, held
below 0.95 of 32768. The integral is kept 1024 times finer than a duty,
so that a small error still adds to it. `examples/supply/` is the same
kind of loop in doubles, with `tasks` and the bench
([`bench.md`](bench.md)), as a computer or a chip with a float unit
does it best.

## Why a ticker

```zeno
let beat = ticker(100 us)
for second in range(3) {
    for i in range(10000) {
        if beat.wait() != 1 {
            late += 1
        }
        let duty = regulator.pass(output, setpoint)
        output += ((duty * input >> 15) - output) >> 7
    }
    print(f"{output} mV, {late} late")
    beat.restart()
}
```

The ticks are 100 µs apart whatever a pass costs, and `wait()` says
when one came while the last pass was still going on: the loop knows
it was late. A task of `every` runs as late as the loop of `tasks` let
it, and is not told ([`tasks.md`](tasks.md)). On a board whose clock is
whole a ticker counts in whole microseconds and its wait does no sums
on doubles ([`ticker.md`](ticker.md)).

Nothing is wired to the board, so a model of the converter stands in
for it: 24 V in, and an output that moves 1/128 of the way to where the
duty sends it at each pass. Every 10,000 ticks the program prints the
voltage and how many ticks came late; it stops after three lines.
Printing takes longer than a tick, so the beat starts again after each
line.

## What it prints

On `lm3s6965evb` under QEMU, at the chip's speed:

```text
11999 mV, 0 late
11996 mV, 0 late
11998 mV, 0 late
```

The voltages are the sums', the same on every machine. On a computer
the late count shows how the computer kept the beat, and is not a fault
of the program. So `tools/board.py` holds only the voltages to another
build's, and wants none late on the board; `tools/release-check.sh`
and the tests of every example leave this one out.

## The tests

`tests.zeno` runs the regulator alone. The values it wants come from
the same sums done in Python, written in the file: the first five
passes from a cold start, the filter and the duty once it has settled
at 12 V, and a measured voltage far too high, which drives the duty to
0.

```text
zeno test examples/loop
zeno test --build --no-collector --memory examples/loop
```
