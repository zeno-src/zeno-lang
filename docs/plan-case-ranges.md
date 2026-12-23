# Part BL: ranges of floats and of text in a `case`

Written on 2026-12-23, after the code was read. Version 0.74.0,
decisions chapter 135, branch `next-0.74.0` on top of `next-0.73.0`.

**Why this part, and why now.** A reading is sorted into bands more
often than it is matched to one number: a cell's voltage is flat, low or
good, a temperature cold or hot. Chapter 117 gave `case` ranges of whole
numbers and left floats and text; `match.md` sends a reader to a guard
(`case v if v >= 2.5 and v <= 3.0`) instead. Every engine already
compares a range's ends with `>=` and `<=`, which work on floats and
text, so the part is in the parser and the checker.

The part first chosen, a `list[bool]` at one byte an item, was set
aside after reading: a table of `bool` shares a list's layout, so it
reaches tables, JSON, fixed lists and generic copies at once, which is
more than one part.

## Settled

1. **`case 0.0 to 2.5` on a float or an f32, and `case "a" to "m"` on
   text, both ends taken**, as for whole numbers (117). Text is ordered
   as `<` orders it, by character. *Why both ends taken, for floats too:*
   it is what the whole-number range says, and a band written
   `2.5 to 3.0` after `0.0 to 2.5` takes 2.5 in the first, as the
   first case that matches always does.
2. **The ends are written out, or a `const`**, as for whole numbers.
   A whole number end on a float is that float (`0` is `0.0`), as
   `float( )` makes it. On an f32 a float written out is the f32 nearest
   it, as wherever an f32 is wanted (41); a whole number end there is
   refused, saying to write the float.
3. **A float or text end on whole numbers, and a number end on text,
   are refused**; so is a range whose first end is past its last, in the
   same words as for numbers.
4. **`none` takes no range**, as before, and a float that is not a
   number takes none, since `>=` is false for it.
5. **Not now:** a range open at one end, and quantities in a pattern
   (`case 3.3 V`), which the parser takes nowhere in a pattern.

## Builds and checks

- `tools/targets/edge-case-ranges.zeno` (bands of floats with a `const`
  end and a negative end, a whole number end on a float, an f32 against
  floats, text bands, a value that may be `none`) in every engine and
  build, with no collector too, the 14 targets and both QEMU boards; a C
  test of it.
- Parser and checker tests of what is taken and what is refused.
- `tools/same.py` against 0.73: only the new program.
