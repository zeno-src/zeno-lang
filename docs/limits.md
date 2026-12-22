# A charger's limits: `examples/limits/`

[`examples/limits/`](../examples/limits/) takes the readings a charger
makes (a cell's voltage, a temperature, the current, a fault code) and
says what each asks for: carry on, slow down, balance a cell, or stop,
and why. Each `case` says what a reading is, and the test after it which
limit it is past; the first case that fits, with its test true, says
what to do. It is new in 0.61 (decision 122).

```text
zeno run examples/limits/main.zeno                                      # on a computer
zeno test examples/limits
zeno build --board boards/lm3s6965evb examples/limits/main.zeno
python3 tools/board.py --only examples/limits --board lm3s6965evb       # on QEMU
```

## The files

| file | what it is |
|---|---|
| `limits.zeno` | the module: the limits as `const`s, the enums `Reading`, `Cause` and `Action`, and `act`, `rank`, `say` and `round` |
| `main.zeno` | four rounds of readings: charging, hot, resting and failed, and what the charger does in each |
| `tests.zeno` | each limit on both sides of it, charging and not, and a round that does the worst of what it read |
| `zeno.package` | `package limits` |

## What it uses

- **A test after the pattern.** `case Cell(index, mv) if mv >=
  CELL_STOP` is taken for a cell over its limit, and a cell under it
  goes on to the next case, `case Cell(index, mv) if charging and mv >=
  CELL_BALANCE`, and from there to `case Cell(_, _)`. The test reads
  the names the pattern gave (`mv`) and the parameters of the function
  (`charging`). Without the test each kind of reading would be one case
  with a chain of `if`s inside it, and the last `else` of each chain
  would say again what the case below says.
- **The cases still cover the enum.** Each kind of reading ends with a
  case that has no test (`case Cell(_, _)`, `case Fault(code)`): a case
  with a test covers nothing, and without them the checker says which
  reading is not handled.
- **A pattern inside a pattern.** `say` writes a fault by its own case,
  `case Stop(Failed, code)`, which needs no test.

## On the board

`tools/board.py` builds it for QEMU's two boards, with no collector and
with `--minimal`, and holds it to what `zeno run` prints. Its tests also
pass with `zeno test examples/limits --build --no-collector --memory`.
