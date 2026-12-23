# Part CA: Java's `entrySet()` and `values()` (0.89.0)

Written on 2026-12-23, after the code was read. Decisions chapter 150,
branch `next-0.89.0` on top of `next-0.88.0`.

**Why this part.** After 0.88 wrote JavaScript's `[k, v]` loops with
Zeno's two names, Java's way of the same, a loop over `entrySet()`, was
still kept: the converter did not read the type `Map.Entry`. It is the
usual way to go through a map in Java, with `values()` after it.

## Settled

1. **`Map.Entry<K, V>`** is a type of the converter's own that is taken
   only as the variable of a loop over `entrySet()`; anywhere else it
   is kept, with the reason.
2. **The loop** is `for e_key, e_value in m`, the names made from the
   variable's and kept clear of the file's own, and `e.getKey()` and
   `e.getValue()` are those names.
3. **`values()`** is `for v in m.values()`.
4. **Order:** both only of a `LinkedHashMap`, as `keySet()` (65).

## Builds and checks

`tools/convert/Entries.java` converts with nothing kept and prints what
`java` prints; a converter test holds the lines written and a
`HashMap`'s entries kept; all programs of `tools/convert`; the full test
suite; `tools/same.py` against 0.88.0.
