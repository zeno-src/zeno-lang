# Part BV: `zeno convert` writes Java's `Set` (0.84.0)

Written on 2026-12-23, after the code was read. Decisions chapter 145,
branch `next-0.84.0` on top of `next-0.83.0`.

**Why this part.** Python's sets (142) and JavaScript's (143) are
written with the module `sets`; Java was the one converter that kept
every `Set`, though its maps are written as dicts (65). With it the
three converters that have a map type also have a set type.

## Settled

1. **`JTy::Set(item, kind)`**, the kind of order a map has (`Hash`,
   `Linked`, `Tree`), read from `Set`, `HashSet`, `LinkedHashSet`,
   `TreeSet`, written `sets.Set[T]` of texts, letters or whole numbers.
2. **One for one:** `new ...Set<>()` (`sets.empty()`), `new
   HashSet<>(list)` (`sets.of(list)`), `add`, `remove`, `contains`,
   `size`, `isEmpty`.
3. **Order, as for maps:** a loop over a `LinkedHashSet` goes over
   `items()`; one over a `HashSet` or a `TreeSet` is kept, as a
   `HashMap`'s or `TreeMap`'s is. The type said decides, as for maps.
4. **Kept:** a set printed whole, `add` or `remove` used as a value, a
   set of anything else.

## Builds and checks

`tools/convert/Tags.java` converts with nothing kept and prints what
`java` prints; a converter test holds the lines written and a `HashSet`
loop kept; all programs of `tools/convert`; the full test suite;
`tools/same.py` against 0.83.0.
