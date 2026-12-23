# Part BR: a number on the left of an object's `*` or `+` (0.80.0)

Written on 2026-12-23, after the code was read. Decisions chapter 141,
branch `next-0.80.0` on top of `next-0.79.0`.

**Why this part.** A formula is written with the number first: `2.0 * v`,
`0.5 * g * t * t`, `count * price`. Since 0.63 (124) the object had to
come first, and `2.0 * v` was refused. It was the last thing
`operators.md` listed as not yet for a class's operators that needs no
new method.

## Settled

1. **`k * v` is `v.multiply(k)` and `k + v` is `v.add(k)`, when the
   method takes that number.** *Why only these two:* a number times a
   thing, or plus it, is the same either way round; `1.0 - v` is not
   `v - 1.0`, and would need a method of its own.
2. **The number is written out, a name, a field, or one of these with
   `-` in front.** *Why:* Zeno works out the left of an operator first;
   `v.multiply(k)` reaches `v` first, which changes nothing only when
   reading `k` changes nothing. A call there is refused, saying to keep
   it in a `let`.
3. **Not now:** an object on the right of `-`, `/` and the rest.

## Builds and checks

`tools/targets/edge-class-number-first.zeno` in every engine and build,
the 14 targets and both QEMU boards; checker and C tests; `same.py`
against 0.79.
