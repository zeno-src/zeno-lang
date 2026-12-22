# The module `order`: a heap, and a search in a list in order

`order` is written in Zeno, as `random` and `tasks` are
([`library-in-zeno.md`](library-in-zeno.md)), so it runs the same in
`zeno run`, in every build, on a board and in every target language.

```zeno
import order

let due: order.Heap[int] = order.heap()
for x in [5, 3, 9, 1] {
    due.put(x)
}
print(due.get(), due.smallest(), due.count())

let xs = [1, 3, 3, 8]
print(order.place(xs, 3), order.has(xs, 8), order.has(xs, 2))
```

```
1 3 3
1 true false
```

| Name | What it does |
|---|---|
| `order.heap()` | an empty `order.Heap[T]`, of the type the `let` declares |
| `heap.put(item)` | puts the item in |
| `heap.get()` | the smallest item, taken out, or `none` when the heap is empty |
| `heap.smallest()` | the smallest item, left in, or `none` |
| `heap.count()` | how many items are in it |
| `order.place(items, item)` | in a list in order from the smallest: the place of the first item that is not smaller than `item`, or `len(items)`. `items.insert(order.place(items, x), x)` keeps the list in order |
| `order.has(items, item)` | true if a list in order holds `item` |

`T` is any type `<` compares: every kind of number, a quantity, text,
and a class that says it is `Ordered` (with a collector). Putting in and taking out each look at about as many items as
the count has binary digits, and so does `place`.

## What it does not do yet

- **A heap of objects with no collector.** Since 0.71 (chapter 132) a
  heap holds the objects of a class that says it is `Ordered`, smallest
  first by its `compare`, and `place` and `has` search a list of them
  (`has` asks for an item equal in every field, as `==` does). A build
  with no collector refuses such a heap, since `smallest()` gives a look at an item its
  list owns; there it holds the keys, and the objects are found from
  them in a list.
- **A queue** is `tasks.Queue` ([`tasks.md`](tasks.md)); `order` has
  none of its own.
- **`place` does not check that the list is in order.** On a list that
  is not, its answer means nothing, as in every language.
- **A float that is not a number (`nan`) has no place in an order.**
  `<` is false both ways for it, so a heap that holds one, or a list
  with one, gives items in no promised order. `has` never finds `nan`.
  Keep `nan` out, or test for it (`x != x`) before putting it in.
- **A program's own `order.zeno` and a package that imports Zeno's
  `order`.** The program's file wins in its own files (90.3), but if a
  package it needs imports Zeno's `order`, the build stops and asks for
  the file to be renamed (90.4).

The decisions are chapter 90 of [`decisions.md`](decisions.md).
