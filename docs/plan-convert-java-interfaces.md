# Part CB: Java's interfaces (0.90.0)

Written on 2026-12-23, after the code was read. Decisions chapter 151,
branch `next-0.90.0` on top of `next-0.89.0`.

**Why this part.** Of the Java programs of `tools/convert`, `Grid.java`
kept a method and three types because of one interface: the converter
kept every `interface` and every class that `implements` one, though
Zeno has interfaces and `is` (10.4).

## Settled

1. **An interface of the file** with methods and nothing else is an
   interface of Zeno; one with a constant, a `default`, `static` or
   `private` method, types of its own or `extends` is kept.
2. **`implements`** of the file's interfaces is `is`, with `Ordered`
   first where the class is `Comparable` of itself; each method the
   interface says must be there with its types. An interface of Java's
   library (`Runnable`) keeps the class.
3. **An object where its interface is said** is stored as it is.
4. **`? :` between two classes** is kept with its own reason: Zeno's
   `if` gives one type whichever way it goes. This is what still keeps
   `Grid.java`'s `area`.
5. **The version in `tools/install.sh`**, missed from 0.82, is fixed on
   every branch since, and a test of the suite holds it.

## Builds and checks

`tools/convert/Figures.java` converts with nothing kept and prints what
`java` prints; a converter test; all programs of `tools/convert`; the
full test suite; `tools/same.py` against 0.89.0; the `trial` and
`installer` workflows on macOS, Ubuntu and Windows.
