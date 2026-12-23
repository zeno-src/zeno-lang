# Part BU: TypeScript arrays of `number` (0.83.0)

Written on 2026-12-23, after the code was read. Decisions chapter 144,
branch `next-0.83.0` on top of `next-0.82.0`.

**Why this part.** Trying 0.82 with `Set<number>` showed that a
TypeScript function with a `number[]` parameter or result was kept as
TypeScript, with "an array where an array goes". `number` alone is
learned (whole or not, 64); inside an array it was settled as a float
too soon, so the list of whole numbers a call gave did not fit. Arrays
of `number` are common in TypeScript, so this is a fault worth a part.

## Settled

1. **A `number` inside a type waits as a `number` alone does:** while
   rounds of learning are left, an array, `Map` or `Set` that holds a
   `number` and is given one of whole numbers or floats waits a round
   in place of being kept; in the last round it is a float.
2. **An array of whole numbers where one of floats goes** waits a round
   too while rounds are left, as what made it may yet be learned to be
   floats; in the last round it is kept, as before.
3. **`%` of a `number`** waits a round, as `+` does, in place of being
   kept at once.

## Builds and checks

`tools/convert/readings.ts` converts with nothing kept and prints what
`node` prints; a converter test holds the types written; all programs of
`tools/convert`; the full test suite; `tools/same.py` against 0.82.0.
The compiler does not change, so the boards and targets are not run.
