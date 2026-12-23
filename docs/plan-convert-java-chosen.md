# Part CC: `? :` between two classes of one interface (0.91.0)

Written on 2026-12-23, after the code was read. Decisions chapter 152,
branch `next-0.91.0` on top of `next-0.90.0`.

**Why this part.** 0.90 wrote Java's interfaces, and left one piece of
`Grid.java` kept: `Shape shape = c ? new Circle(s) : new Square(s)`,
which 151.2 kept because Zeno's `if` gives one type. Trying it showed
that Zeno takes such an `if` where the place says the interface:
`let s: Shape = if c { Circle(1.0) } else { Square(2.0) }` runs. What
was missing was the converter saying the interface.

## Settled

1. **`? :` between two classes** is written when the place says an
   interface both implement (or is one of them).
2. **A variable given one** is written with its interface, as Zeno's
   checker needs the type said there; a parameter and what a method
   gives have their type said already.

## Builds and checks

`tools/convert/Grid.java` converts with nothing kept (its first line is
now `// kept: 0`) and prints what `java` prints; a converter test; all
programs of `tools/convert`; the full test suite; `tools/same.py`
against 0.90.0.
