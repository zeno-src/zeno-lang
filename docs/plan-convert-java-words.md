# Part CE: `split`, `merge` and a stream's `sum` (0.93.0)

Written on 2026-12-23, after the code was read. Decisions chapter 154,
branch `next-0.93.0` on top of `next-0.92.0`.

**Why this part.** After 0.92 the kept pieces of the Java programs of
`tools/convert` came from three things a word count or a ledger writes:
`line.split(" ")` (the converter had no `split`), `seen.merge(word, 1,
Integer::sum)` and `entries.stream().mapToLong(Long::longValue).sum()`,
both of which the reader refused at `::`.

## Settled

1. **`split`** by a text written out with none of `.$|()[]{}^?*+\`
   in it is `java_split(s, by)`: Zeno's `split`, then the empty texts
   at the end dropped, as Java's does (an empty text gives itself). A
   pattern is kept.
2. **`Class::method`** is read as a value of its own, taken only by the
   two calls below; anywhere else it is kept with its name.
3. **`merge(k, v, Integer::sum)`** (or `Long::sum`) of a map of whole
   numbers is `m[k] = m.get(k, 0) + v`, through `i32.wrap` for an `int`.
4. **`stream().mapToInt(Integer::intValue).sum()`** is `sum(xs)`,
   through `i32.wrap`; `mapToLong(Long::longValue)` and
   `(Integer::longValue)` are `sum(xs)`.

## Builds and checks

`tools/convert/Wordcount.java` converts with nothing kept and prints
what `java` prints; `Ledger.java` now keeps nothing; a converter test;
all programs of `tools/convert`; the full test suite; `tools/same.py`
against 0.92.0.
