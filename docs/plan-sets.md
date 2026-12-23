# Part BQ: the module `sets` (0.79.0)

Written on 2026-12-23, after the code was read. Decisions chapter 140,
branch `next-0.79.0` on top of `next-0.78.0`.

**Why this part.** `missing.md` has listed a set since the start, with
"a dict of `true` does the work; write it in Zeno once the library can
be written in Zeno". It can (68), and generic classes take any type
(58), so a set is a page of Zeno, and every engine, build, board and
target has it at once.

## Settled

1. **A module, `sets`, not a type of the language.** *Why:* a set is a
   dict whose values say nothing; written in Zeno it needs nothing new
   of sixteen runtimes, and `came_later` keeps a program's own
   `sets.zeno` first.
2. **`Set[T]` over a private `dict[T, bool]`**, so an item is what a
   dict's key may be, text or a whole number, and the order is the
   order added, as a dict's.
3. **Names:** `of`, `empty`, `add`, `remove`, `has`, `size`, `items`,
   `within`, `union`, `common`, `without`. *Why `common` and `without`:*
   plain words for intersection and difference.
4. **`remove` of an item not there does nothing**, as a set is asked
   what it holds, not told what it held.
5. **Not now:** a set of anything else; set literals.

## Builds and checks

`tools/targets/library-sets.zeno` in every engine and build, with no
collector too, the 14 targets and both QEMU boards; the C test of the
library; `same.py` against 0.78.
