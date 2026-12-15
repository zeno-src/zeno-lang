# A reference wave in a buffer: `examples/wave/`

[`examples/wave/`](../examples/wave/) keeps one cycle of a sine as a
table of 256 `i16`, fills two buffers of 512 samples from it at two
speeds and gains, mixes one into the other, and prints the peak and
the energy of each. A signal generator, a test of an ADC's path and an
audio buffer all keep their samples this way. It is new in 0.52
(decision 113).

```text
zeno run examples/wave/main.zeno                                  # on a computer
zeno test examples/wave
zeno build --board boards/lm3s6965evb examples/wave/main.zeno
python3 tools/board.py --only examples/wave --board lm3s6965evb   # on QEMU
```

## The files

| file | what it is |
|---|---|
| `wave.zeno` | the module: the table `SINE`, and `fill`, `mix`, `peak`, `energy` and `gain_from` |
| `main.zeno` | reads four gains, fills and mixes the buffers, prints their sums, and on a board how much of the pool they took |
| `tests.zeno` | the table against `math.sin`, a fill, a mix held at the ends of an `i16`, the energy, and the gains taken and not |
| `zeno.package` | `package wave` |

## What it uses

- **Sized numbers at their size.** `const SINE: table[i16]` is 512
  bytes of flash, and `var low: list[i16] = [0] * 512` is 1,024 bytes
  of the pool, with the list's own few bytes: two bytes a sample
  ([`sized-ints.md`](sized-ints.md#lists-of-sized-numbers)). As a list
  of `int` each buffer would take 4,096. The table is lent
  to `peak` and `energy`, which take a `list[i16]` and only read it, as
  a buffer is.
- **A number from text, or none.** `gain_from(text)` is
  `int.read(text)` with a range: a gain of `300` or `loud` is `none`,
  and the program goes on with the gain it had ([`read.md`](read.md)).
- **`i16.wrap`.** `fill` scales a step of the table by `gain / 256` and
  `mix` holds a sum at -32768 and 32767; each puts the result in the
  buffer with `i16.wrap`, which the checker takes because the number
  fits.

## On the board

`tools/board.py` builds it for QEMU's LM3S6965 board and holds it to
three things: it prints what `zeno run` prints; its two buffers take
below 2,304 bytes of the pool (it prints the number: 2,248 bytes, where
two lists of `int` would take more than 16,000); and its table is one
piece of data of 512 bytes in the program.
