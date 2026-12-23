# Part BZ: JavaScript's `[a, b]` loops as two names (0.88.0)

Written on 2026-12-23, after the code was read. Decisions chapter 149,
branch `next-0.88.0` on top of `next-0.87.0`.

**Why this part.** Zeno has `for i, x in xs` and `for k, v in d` (148).
The converter of JavaScript kept `for (const [i, x] of xs.entries())`,
and wrote a `Map`'s `[k, v]` loop as a loop over its keys with a look
inside. Trying it also showed that a `Map` with boolean keys was
written as a dict Zeno refuses, while `convert-js.md` said such keys
were taken.

## Settled

1. **`xs.entries()` of an array** with `[i, x]` is `for i, x in xs`.
2. **A `Map` with `[k, v]`**, with or without `.entries()`, is
   `for k, v in m`.
3. **A `Map` with boolean keys** is kept with its own reason, and the
   page says so.

## Builds and checks

`tools/convert/entries.js` converts with nothing kept and prints what
`node` prints; a converter test; all programs of `tools/convert`; the
full test suite; `tools/same.py` against 0.87.0.
