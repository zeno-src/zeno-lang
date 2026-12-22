# Numbers with three decimals: `examples/fixed/`

[`examples/fixed/`](../examples/fixed/) keeps a shunt's readings in
amps as whole thousandths: a processor with no float unit adds and
compares them as fast as ints, and they never round where a float
would. The class `Milli` says which operators it has, so the readings
are added, scaled, shared out and compared as numbers are. It is new
in 0.63 (decision 124).

```text
zeno run examples/fixed/main.zeno                                      # on a computer
zeno test examples/fixed
zeno build --board boards/lm3s6965evb examples/fixed/main.zeno
python3 tools/board.py --only examples/fixed --board lm3s6965evb       # on QEMU
```

## The files

| file | what it is |
|---|---|
| `fixed.zeno` | the module: the class `Milli` and its operators, `of`, which reads `"1.250"` with no float, and `summary` |
| `main.zeno` | five readings, their mean, lowest and highest, the charge drawn over four seconds held to a limit |
| `tests.zeno` | text read and written, each operator, a share rounded to the nearest thousandth, a summary |
| `zeno.package` | `package fixed` |

## What it uses

- **Operators for a class.** `class Milli is Addable, Subtractable,
  Multipliable, Divisible, Negatable, Ordered`, with the six methods
  they call. `total += reading`, `total / len(readings)`, `high - low`,
  `mean * 4`, `-drawn` and `reading < low` are calls of them.
- **What `*` and `/` take is the method's.** `multiply(self, by: int)`
  and `divide(self, by: int)` scale by a whole number; adding takes
  another `Milli`.
- **Several results.** `summary` gives the mean, the lowest and the
  highest at once.

## On the board

`tools/board.py` builds it for QEMU's two boards, with no collector and
with `--minimal`, and holds it to what `zeno run` prints. Its tests also
pass with `zeno test examples/fixed --build --no-collector --memory`.
