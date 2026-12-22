# One set of generic functions for ints and a class: `examples/tally/`

[`examples/tally/`](../examples/tally/) sums, ranks and bands a
charging station's day with one set of generic functions: the minutes
of each session as ints, and the energy each gave as a class, `Energy`,
kept in whole watt-hours. `Energy` says it is `Addable`, `Subtractable`
and `Ordered`, so `total`, `peak_at`, `outside` and `spread` take it as
they take an int. It is new in 0.64 (decision 125).

```text
zeno run examples/tally/main.zeno                                      # on a computer
zeno test examples/tally
zeno build --board boards/lm3s6965evb examples/tally/main.zeno
python3 tools/board.py --only examples/tally --board lm3s6965evb       # on QEMU
```

## The files

| file | what it is |
|---|---|
| `tally.zeno` | `total[T is Addable]`, `peak_at` and `low_at[T is Ordered]`, `outside` (how many lie past a band), and `spread`, which calls `peak_at` and `low_at` |
| `main.zeno` | the day: five sessions, their energy and their minutes |
| `tests.zeno` | each function for ints, text and a class of millivolts |

## What it prints

```text
sessions: 5
energy: 50.065 kWh
minutes charging: 218
largest: session 3, 30.500 kWh in 95 min
longest: session 3
spread: 30.405 kWh, 92 min
unusual: 3
```

## What to look at

- **One function, two kinds of copy.** `total(minutes, 0)` adds ints;
  `total(given, Energy(wh=0))` calls `Energy`'s `add`. The build writes
  the copy for `Energy` as a function of its own, `total[Energy]`,
  whose `+=` is the call, and the call in `main.zeno` calls it.
- **A generic that calls a generic.** `spread` calls `peak_at` and
  `low_at`, so its copy for `Energy` is written again too, and calls
  their copies for `Energy`.
- **`start: take T`.** With no collector the sum is the function's own,
  so the first value is given over, as `Energy(wh=0)` is.
- **Indexes, not items.** `peak_at` gives where the largest item is,
  which a build with no collector can return; returning the item would
  give away what the list owns.
