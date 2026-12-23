# Part CF: Python's `%` into a text (0.94.0)

Written on 2026-12-23. Decisions chapter 155, branch `next-0.94.0` on
top of `next-0.93.0`.

**Why this part.** `"x=%d" % total` kept a piece of
`tools/convert/mixed.py`, and with it every piece that the kept one
uses. Old Python code formats with `%` more than with f-strings.

## Settled

1. Only a text written out, so that what each `%` asks for is known.
2. Each `%` becomes the braces of an f-string, its format written as
   Zeno's: `%5d` is `{n:>5d}`, `%-8s` `{s:<8}`, `%05d` `{n:05d}`,
   `%.2f` `{x:.2f}`, `%f` `{x:.6f}`, `%%` a `%`. The side is written out,
   as `%5s` lines up to the right and `{s:5}` to the left.
3. What each value is, is checked as for an f-string: `%d` of a float is
   kept, because Python cuts it to a whole number.
4. One value, or a tuple of as many values as the text asks for.

## Builds and checks

`tools/convert/percent.py` converts with nothing kept and prints what
`python3` prints; `mixed.py` keeps three pieces fewer; a converter test;
all programs of `tools/convert`; the full test suite; `tools/same.py`
against 0.93.0.
