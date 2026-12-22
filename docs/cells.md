# A cell monitor's readings: `examples/cells/`

[`examples/cells/`](../examples/cells/) reads the block a battery cell
monitor sends, six cell voltages and two temperatures in one frame,
lowest byte of each reading first; says which cells to drain a little
to balance them; and reads the same cells from a Modbus reply, where
each register is highest byte first. Each reading is an item of a list
of numbers of a size in a packed class, and each class says its order
once, for every item. It is new in 0.62 (decision 123).

```text
zeno run examples/cells/main.zeno                                      # on a computer
zeno test examples/cells
zeno build --board boards/lm3s6965evb examples/cells/main.zeno
python3 tools/board.py --only examples/cells --board lm3s6965evb       # on QEMU
```

## The files

| file | what it is |
|---|---|
| `cells.zeno` | the module: the packed classes `Block`, `Reply` and `Balance`, and `lowest`, `highest`, `balance` and `from_reply` |
| `main.zeno` | a block as it came, its cells balanced and written back, and the same cells from a Modbus reply |
| `tests.zeno` | a block read and written to the byte, a reply, a reply to another function, which cells are drained |
| `zeno.package` | `package cells` |

## What it uses

- **A list of sized numbers in a packed class.** `cells: list[u16, 6]`
  and `temperatures: list[i16, 2]` in a `low first` class are read
  lowest byte first, item by item, and a temperature below zero comes
  back below zero. In `Reply`, a `high first` class, `registers:
  list[u16, 6]` is read highest byte first, as Modbus sends it.
- **The list given away.** `from_reply` returns `reply.registers.copy()`:
  with no collector the list is the reply's, and the reply ends with
  the function.
- **A field of six bits.** `Balance` keeps one bit a cell in `drain:
  u6`, written as the one byte the chip takes.

## On the board

`tools/board.py` builds it for QEMU's two boards, with no collector and
with `--minimal`, and holds it to what `zeno run` prints. Its tests also
pass with `zeno test examples/cells --build --no-collector --memory`.
