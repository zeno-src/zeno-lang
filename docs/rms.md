# A meter's sums: `examples/rms/`

[`examples/rms/`](../examples/rms/) is what a mains meter works out
from one cycle of its wave, on a chip with no float unit: the RMS, and
the size of the first, third, fifth and seventh harmonics. Each sum is
done two ways, in whole numbers and in f32, and the tests hold both to
the same sums in float. It is new in 0.43 (decision 104).

```text
zeno run examples/rms/main.zeno                                  # on a computer
zeno test examples/rms                                           # both ways, against float
zeno build --board boards/lm3s6965evb examples/rms/main.zeno
python3 tools/board.py --only examples/rms --board lm3s6965evb   # on QEMU
```

## The files

| file | what it is |
|---|---|
| `meter.zeno` | the module: one cycle of 64 samples and a sine of 64 steps, as tables, and the sums |
| `main.zeno` | the firmware: the RMS and four harmonics both ways, then how long the sums of a cycle take each way |
| `tests.zeno` | the same sums in float, which the board's way is held to |
| `zeno.package` | `package rms` |

## What it uses

Four things came with it, and each is written only where a program
asks for it:

- **A named number is the number.** `const samples = 64` at the top of
  a file, or a `let` that is not `var`, whose value is known when the
  program is built, is that number in a C or LLVM build: no variable in
  memory. So `at % samples` is a mask and `sum // samples` a shift, and
  not a division of 64 bits in software.
- **`math.isqrt(n)`**, the whole root of a whole number: the largest
  int whose square is not above `n`, exact for every int, with no float
  in it ([`math.md`](math.md)). The RMS in whole numbers is
  `math.isqrt(sum // samples)`.
- **The root of an f32 in 32 bits.** `f32(math.sqrt(x))` of an f32 is
  the root in 32 bits, which is the same number as the root in 64
  rounded once, and it asks no `raises` ([`f32.md`](f32.md)).
- **A sum of known numbers is one number.** `const scale: f32 = 1.0 /
  32767.0` is worked out when the program is built, from the double
  sum rounded once, as a written number is ([`f32.md`](f32.md)).

## The sums

The RMS is the root of the mean of the squares. In whole numbers the
sum of 64 squares of counts up to 1,395 fits an int many times over,
and the whole root of the floored mean is 1066; in f32 it is 1066.81.

A harmonic's size is the cycle summed against a sine and a cosine of
that many turns: one bin of a discrete Fourier sum. The sine is a
table of whole numbers of 1/32768 (Q15), and the cosine is the same
table a quarter of a cycle on, so the angle is a whole number of steps:
`(at * order) % samples`. In whole numbers `// 32768` takes the Q15
out and floors, so a sum below zero comes out up to a count lower; for
a size that is less than a count. Each harmonic to the 15th is within
two counts of float, and the f32 way within a tenth.

## Why whole numbers, and f32 before float

The chip of `lm3s6965evb`, a Cortex-M3, has no float unit: each sum
on a float or an f32 is a routine of the C library. A sum on an f32 is
less work than one on a float, and a sum on whole numbers less again.
`main.zeno` prints how long the sums of a cycle take in whole numbers
and in f32 on the board it runs on; `tools/board.py` holds the whole
numbers to well under the time of f32. The float way is in the tests
only: it reads `math.cos` and `math.sin` for every sample, and is the
slowest of the three by far (decision 104 has the figures).
