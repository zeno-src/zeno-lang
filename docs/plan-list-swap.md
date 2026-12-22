# Part BJ: `xs.swap(i, j)`

Written on 2026-12-23, after the code was read. Version 0.72.0,
decisions chapter 133, branch `next-0.72.0` on top of `next-0.71.0`.

**Why this part, and why now.** Chapter 57 left swapping two items of a
list that owns them with no collector: `xs[i], xs[j] = xs[j], xs[i]`
reads each item as a look, and a list of objects refuses it. 57.6 named
the way in, a `swap(i, j)` method. Part BI found the same wall from the
other side: `order.heap()` of objects is refused with no collector
because the heap swaps its items through a variable. Every sort, heap
and ring of objects on a board needs this.

## Settled

1. **`xs.swap(i, j)` puts the item at `i` at `j` and the item at `j` at
   `i`, and gives nothing.** *Why a method and not the assignment of
   two values:* the list owns both items before and after, so nothing
   changes owner; a method says so in one call that each runtime does
   in place, where `a, b = b, a` of two items would need the checker to
   prove the two looks end before the two stores. *Why the name:*
   Python's `xs[i], xs[j] = ...`, C++'s `std::swap`, Rust's
   `slice::swap(a, b)` and Java's `Collections.swap(list, i, j)` all use
   the word, and Rust and Java with these two arguments.
2. **Both positions are checked first**, with the message an index out
   of range gives (`index 4 is out of range for a list of length 4`),
   and `i == j` changes nothing.
3. **With one owner it frees and copies nothing**, so the checker counts
   it as `reverse` is counted: a change of the list that only moves its
   items (116), which a loop over the list still must not see (115).
4. **`order.Heap` swaps with it**, two lines shorter. A heap of objects
   with no collector is still refused, now only by `smallest()`, which
   gives a look at an item the list owns; that is left.
5. **Not now:** `a, b = b, a` of two items with one owner; `smallest()`
   of a heap of objects with no collector.

## Builds and checks

- `tools/targets/edge-list-swap.zeno`: a list of `int`, of `u8`, of
  `i16`, of text and of objects, a sort that swaps objects in a
  function, in every engine and build, with no collector too, the 14
  targets and both QEMU boards; a C test of a position out of range.
- Checker tests of the method and its positions.
- `tools/same.py` against 0.71: every program prints the same; the C
  differs by the runtime's new functions, and the heap's joined program
  by its `swap`.
