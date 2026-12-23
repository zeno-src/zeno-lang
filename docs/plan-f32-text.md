# Part BK: `f32("0.5")` from text

Written on 2026-12-23, after the code was read. Version 0.73.0,
decisions chapter 134, branch `next-0.73.0` on top of `next-0.72.0`.

**Why this part, and why now.** A line read from a serial port, a file
or a setting is text, and a board that keeps its numbers as `f32` has
to write `f32(float(word))` today; `f32(word)` is refused with "needs a
number". `f32.md` lists it as not yet, beside `json.write` of an f32,
which works since 1059790 and is still listed. It is one case in the
checker.

## Settled

1. **`f32(text)` is the f32 nearest the float that `float(text)`
   reads.** *Why through the float, and not the f32 nearest the
   decimal:* every engine and target already reads a float the same
   way, and Python, JavaScript, PHP, Ruby and Lua have no reader of 32
   bits; reading twice rounds twice, which can differ from C's
   `strtof` in the last bit for a number written with more digits than
   an f32 keeps, as `f32(x)` of any float already does. The sums of
   0.43 made the same choice (104.4).
2. **The checker writes it as `f32(float(text))`**, as it writes an f32
   that goes where a float is wanted (41), so no engine, runtime or
   target learns anything, and a firmware build catches its
   `ValueError` as it catches `float`'s.
3. **Text that is no number raises what `float` raises**, with its
   words; too big for an f32 raises what `f32(x)` raises.
4. **`f32.md` stops listing `json.write` of an f32** as missing.
5. **Not now:** `f32.read` at a place in text, and `math` in 32 bits.

## Builds and checks

- `tools/targets/edge-f32-text.zeno`: a written text, words from a
  split, a sum, and a `ValueError` caught, in every engine and build,
  with no collector too, the 14 targets and both QEMU boards.
- A checker test of the call and its message, a C test.
- `tools/same.py` against 0.72: only the new program.
