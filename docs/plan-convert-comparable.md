# Part BD: `zeno convert` writes Java's `Comparable` as `Ordered`

Written on 2026-12-22, after the code was read. Version 0.66.0,
decisions chapter 127, branch `next-0.66.0` on top of `next-0.65.0`.

**Why this part, and why now.** Part BC taught the Python converter the
operators of 0.63 and 0.64. Java's way to say a class has an order is
`implements Comparable<Version>` with `int compareTo(Version other)`:
the same shape as Zeno's `compare` (124.3), below 0, 0 or above 0. The
Java converter keeps every class that implements an interface, so a
class of versions, prices or readings that sorts itself stays Java, and
so does every line that uses it. Only the converter changes.

## Settled

1. **`class Version implements Comparable<Version>` is `class Version
   is Ordered`**, and its `compareTo` is written `compare`, as are the
   calls of it (`a.compareTo(b) > 0` is `a.compare(b) > 0`). *Why:* the
   method means what Zeno's `compare` means, so nothing else changes. A
   `Comparable` of another class, a second interface, a `compareTo` that
   does not take the class and give an `int`, or a `compare` of its own
   beside it keeps the class.
2. **`Collections.sort(list)` of such objects is `sort_objects(list)`**,
   a function written in the file that sorts in place by `<`, keeping
   equal objects in the order they came, as Java's sort does. A list of
   Zeno's `sort` takes numbers and texts only.

## Builds and checks

- `tools/convert.py` on `tools/convert/Versions.java` (a nested
  `Comparable` class, `Collections.sort`, `compareTo` called), and every
  program of `tools/convert` as before.
- The converter's tests for the rule and each refusal.
- The written Zeno in `zeno run`, the VM, a C build and LLVM.
