# Part BE: `float.max`, `float.min`, `f32.max` and `f32.min`

Written on 2026-12-22, after the code was read. Version 0.67.0,
decisions chapter 128, branch `next-0.67.0` on top of `next-0.66.0`.

**Why this part, and why now.** Every whole type has `.max` and `.min`
since 42.7, and 42.10 left the floats' for later. A search for the
smallest reading starts at `float.max` in every language that has it
(`f64::MAX`, `Double.MAX_VALUE`, `FLT_MAX`); in Zeno it starts at a
number written by hand, 1.7976931348623157e308, a digit of which is
easy to get wrong. It is a few lines in the place that writes `u8.max`.

## Settled

1. **`float.max` is the largest finite float, and `float.min` the same
   below 0**; `f32.max` and `f32.min` the same in 32 bits. *Why `min` is
   the most negative:* that is what `int.min` and `i8.min` are, and
   Rust's `f64::MIN`. C's `DBL_MIN` and Python's `sys.float_info.min` are
   the smallest number above 0, which a reader of `float.min` beside
   `int.min` would not expect; that one is not given a name here.
2. **Written by the checker as the number**, as `u8.max` is (42.7):
   `float.max` becomes the float written out, `f32.max` becomes
   `f32(3.4028234663852886e38)`, which is exactly the f32. No engine,
   target or runtime learns anything.
3. **Not now:** an infinity, a NaN, the smallest above 0 and the
   difference between 1 and the next float. `math` and the formats can
   already make the first two where a program needs them.

## Builds and checks

- `tools/targets/edge-float-limits.zeno` in run, VM, C, LLVM,
  `--no-collector`, `--firmware`, `--minimal`, the 14 targets and both
  QEMU boards; a C test holds it to the interpreter.
- `tools/same.py` against 0.66: only the new program.
