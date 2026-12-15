# The module `sets`: a set of text or of numbers

`sets` is written in Zeno, as `order` and `tasks` are
([`library-in-zeno.md`](library-in-zeno.md)), so it runs the same in
`zeno run`, in every build, on a board and in every target language.

```zeno
import sets

let seen = sets.of([3, 1, 3, 2])
print(seen.count(), seen.items(), seen.has(1))
print(seen.put(5), seen.put(5), seen.remove(1), seen.remove(1))

let odd = sets.of([1, 3, 5])
print(seen.union(odd).items(), seen.common(odd).items(), seen.without(odd).items())
```

```
3 [3, 1, 2] true
true false true false
[3, 2, 5, 1] [3, 5] [2]
```

| Name | What it does |
|---|---|
| `sets.empty()` | an empty `sets.Set[T]`, of the type the `let` declares |
| `sets.of(items)` | a set of the items of a list, each once |
| `set.put(item)` | puts the item in; `true` if it was not in before |
| `set.remove(item)` | takes the item out; `true` if it was in |
| `set.has(item)` | whether the item is in |
| `set.count()` | how many items are in |
| `set.items()` | the items, as a new list, in the order they were put in |
| `set.union(other)` | a new set of the items of both |
| `set.common(other)` | a new set of the items in both |
| `set.without(other)` | a new set of the items not in `other` |

## Limits

- An item is `str` or `int`, as a key of a dict is. A set of another
  type is refused where it is made.
- Underneath it is a dict of `true`, so a set costs what a dict costs.
- `union`, `common` and `without` make a new set and leave both alone.

Decisions: chapter 95.
