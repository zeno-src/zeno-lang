# Part BT: `zeno convert` writes JavaScript's `Set` (0.82.0)

Written on 2026-12-23, after the code was read. Decisions chapter 143,
branch `next-0.82.0` on top of `next-0.81.0`.

**Why this part.** 0.81 taught the converter Python's sets (142). A
JavaScript or TypeScript program with a `Set` was still kept as
JavaScript, piece after piece, though the module `sets` does what a
`Set` does, and keeps the order items were added in, as a `Set` does.

## Settled

1. **The same type as Python's**, `Ty::Set` of the converter of
   JavaScript, written `sets.Set[T]`; `Set<T>` of TypeScript is read as
   it. `import sets` is added when a set is made or a set's type is
   written.
2. **One for one:** `new Set()` (`sets.empty()`, its type found from
   what is added), `new Set(xs)` (`sets.of(xs)`), `add`, `delete`
   (Zeno's `remove`, which, as JavaScript's, does nothing when the item
   is not there), `has`, `size` (`size()`), `for ... of` (over
   `items()`), `[...s]` and `Array.from(s)` (`items()`).
3. **Kept:** a `Set` printed whole, `clear`, `forEach`, a set of
   anything but texts and whole numbers (Zeno's dict keys), and an empty
   one in a field of a class, as a `Map` there already is.
4. **The name `sets`** joins the names a JavaScript name is renamed
   from, so a program's own `sets` does not hide the module.

## Builds and checks

`tools/convert/visitors.js` converts with nothing kept and prints what
`node` prints; a converter test holds the lines of a TypeScript program
and a `Set` printed whole kept; all programs of `tools/convert`; the
full test suite; `tools/same.py` against 0.81.0. The compiler and its
engines do not change, so the boards and the targets are not run again.
