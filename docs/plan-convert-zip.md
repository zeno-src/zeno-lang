# Part BY: `zip` and `enumerate` from a number (0.87.0)

Written on 2026-12-23, after the code was read. Decisions chapter 148,
branch `next-0.87.0` on top of `next-0.86.0`.

**Why this part.** `missing.md` lists "several names in a `for`" as
left of item 10, but Zeno has had `for i, x in xs` and `for k, v in d`
for some time: the line is out of date. What the converter of Python
still keeps is a `for` over `zip(...)` and over `enumerate(xs, 1)`,
both common in Python programs.

## Settled

1. **`enumerate(xs, start)`** (or `start=`) is `for at_N, x in xs`,
   with `let i = at_N + start` first in the loop: Zeno's place counts
   from 0, and the name the program gave is kept for the number it saw.
2. **`zip(a, b, ...)`** with one name for each list is a loop over
   `range(0, min(len(a), len(b), ...))` with `let x = a[at_N]` for each,
   as far as the shortest, as Python's `zip` goes. A list that is not a
   name or a field is held in a `let` before the loop, as Python works
   out `zip`'s arguments once.
3. **Names of the converter's own** (`at_N`, `zip_N_k`) are refused if
   the file has them already, as `row_N` is.
4. **`missing.md`** is corrected: several names in a `for` are there.

## Builds and checks

`tools/convert/zipped.py` converts with nothing kept and prints what
Python prints; a converter test; all programs of `tools/convert`; the
full test suite; `tools/same.py` against 0.86.0.
