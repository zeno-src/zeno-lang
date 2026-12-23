# The module `sets`: each item once

A program often wants to know only whether it has met something: the
ids already handled, the words already counted, the channels turned on.
A dict of `true` does that, and says how; `sets` says what is meant.

```zeno
import sets

let seen: sets.Set[str] = sets.empty()
for word in ["red", "green", "red", "blue"] {
    seen.add(word)
}
print(seen.size(), seen.has("red"), seen.items())

let ids = sets.of([3, 1, 3, 2])
let more = sets.of([2, 5])
print(ids.union(more).items(), ids.common(more).items(), ids.without(more).items())
```

```
3 true ["red", "green", "blue"]
[3, 1, 2, 5] [2] [3, 1]
```

It is written in Zeno, over a dict, as `order` and `date` are
([`library-in-zeno.md`](library-in-zeno.md)), so it runs the same in
`zeno run`, in every build, on a board, with no collector, and in every
language `zeno build --target` writes. The reasons are in chapter 140
of [`decisions.md`](decisions.md).

| Name | What it gives |
|---|---|
| `sets.of(items)` | a set of the items of a list, each once, in the order first met |
| `sets.empty()` | a set with nothing in it yet; its type says what it will hold: `let seen: sets.Set[int] = sets.empty()` |
| `s.add(item)` | puts it in; one already there stays where it was |
| `s.remove(item)` | takes it out, if it is there |
| `s.clear()` | takes every item out, since 0.86 |
| `s.has(item)` | whether it is there |
| `s.size()` | how many |
| `s.items()` | a new list of them, in the order they were added |
| `s.within(t)` | whether every item of `s` is in `t` too |
| `s.union(t)`, `s.common(t)`, `s.without(t)` | new sets: of the items of both, of those in both, of those of `s` not in `t` |
| `s == t` | whether the two hold the same items, in any order |

An item is what a dict may have as a key: text or a whole number. A set
of anything else is refused, with the words a dict's key would have.
`print(s)` shows the dict under it; `print(s.items())` shows the items.

`zeno convert` writes Python's sets with this module since 0.81
([`convert.md`](convert.md)), JavaScript's and TypeScript's `Set`
since 0.82 ([`convert-js.md`](convert-js.md)), and Java's `Set` since
0.84 ([`convert-java.md`](convert-java.md)). A Python file named `sets.py` becomes
`sets.zeno`, which `import sets` then reads in place of the module, as
a program's own file always wins: give it another name first.
