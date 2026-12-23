# Part BS: `zeno convert` writes Python's sets (0.81.0)

Written on 2026-12-23, after the code was read. Decisions chapter 142,
branch `next-0.81.0` on top of `next-0.80.0`.

**Why this part.** 0.79 gave Zeno the module `sets` (140). A Python
program that uses `set()` was kept as Python, piece by piece, by
`zeno convert`: the converter had no type for a set. Python programs use
sets often, for "have I seen this", so a set of texts or numbers is
worth writing as Zeno.

## Settled

1. **A set is a type of the converter's own**, `Ty::Set`, written
   `sets.Set[T]`, made by `set()` (`sets.empty()`, its type found from
   what is added, as an empty dict's is) and `set(xs)` (`sets.of(xs)`).
2. **What a set does maps one for one:** `add`, `discard` (Zeno's
   `remove`), `in` (`has`), `len` (`size()`), `if s:`, a loop (over
   `items()`), `|`, `&`, `-` and `union`, `intersection`, `difference`
   (`union`, `common`, `without`), `issubset` (`within`), `sorted(s)`
   and `list(s)`.
3. **Kept as Python:** a set printed whole (Python shows its items in an
   order of its own), `s.remove` (it raises when the item is not there,
   Zeno's does not), a set of anything but texts and whole numbers, a set
   whose items are never seen, `{1, 2}` written out (the converter's
   reader has no set literal yet).

## Builds and checks

`tools/convert/seen.py` converts with nothing kept and prints what
Zeno prints; a converter test; every program of `tools/convert`;
`same.py` against 0.80.
