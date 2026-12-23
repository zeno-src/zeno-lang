# Part BW: Python's sets written out (0.85.0)

Written on 2026-12-23, after the code was read. Decisions chapter 146,
branch `next-0.85.0` on top of `next-0.84.0`.

**Why this part.** 0.81 left one thing of Python's sets kept: a set
written out, `{1, 2}`, which the converter's reader refused (142.1, D).
Programs write fixed sets that way more than with `set([...])`, as
`VOWELS = {"a", "e", ...}`.

## Settled

1. **Read as Python's own `set` of a list:** `{1, 2}` is read as
   `set([1, 2])` and `{x for x in xs}` as `set([x for x in xs])`, so all
   that 0.81 does for `set(xs)` holds, with nothing new to write.
2. **The name called is `{set}`**, which no program has, and the
   converter takes it as the built-in `set`; a program's own function
   named `set` is not called.
3. **`{}` is still a dict**, as in Python, and a set among a dict's
   pairs is still refused.

## Builds and checks

`tools/convert/vowels.py` converts with nothing kept and prints what
`vowels.expect` holds (Zeno's `true` for Python's `True`); a converter
test; all programs of `tools/convert`; the full test suite;
`tools/same.py` against 0.84.0.
