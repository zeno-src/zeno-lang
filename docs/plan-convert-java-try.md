# Part CD: Java's `try` and `catch` (0.92.0)

Written on 2026-12-23, after the code was read. Decisions chapter 153,
branch `next-0.92.0` on top of `next-0.91.0`.

**Why this part.** Every Java `try` was kept, and `convert-java.md` put
it first among what is kept. Zeno has `try` and `except`, with kinds of
error raised where Java throws its common exceptions: `int(text)` of a
text that is not a number raises `ValueError` where `parseInt` throws
`NumberFormatException`, a whole-number division by zero raises
`ZeroDivisionError` where Java throws `ArithmeticException`, and an
index past the end raises `IndexError`.

## Settled

1. **The kinds:** `NumberFormatException` is `ValueError`,
   `ArithmeticException` is `ZeroDivisionError`,
   `IndexOutOfBoundsException` and its array and text kinds are
   `IndexError`, and `Exception`, `RuntimeException` and `Throwable` are
   a bare `except`. Any other kind keeps the `try`.
2. **`catch (A | B e)`** is one `except` for each, with the same body.
3. **The exception caught** may not be used in the `catch`: its message
   and kind are Java's.
4. **Kept:** `finally`, a `try` with resources, `throw`.

## Builds and checks

`tools/convert/Attempts.java` converts with nothing kept and prints what
`java` prints; a converter test; all programs of `tools/convert`; the
full test suite; `tools/same.py` against 0.91.0.
