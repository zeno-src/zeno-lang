# Part BM: `&`, `|` and `^` for a class (0.75.0)

Written on 2026-12-23, after the code was read. Decisions chapter 136,
branch `next-0.75.0` on top of `next-0.74.0`.

**Why this part.** A set of pins, flags or permissions is one number
whose bits mean something, and a program that names it with a class
lost the operators the number had: `on = on.bit_or(FAN)` where C writes
`on |= FAN`. `operators.md` has listed the bit operators as not yet
since 0.63. `%` (132) showed the way: one name in the checker's table,
one mapping from the operator, and every engine already writes the call.

## Settled

1. **`BitAndable`, `BitOrable` and `BitXorable`**, with `bit_and`,
   `bit_or` and `bit_xor`. *Why these names:* one interface for each
   operator, as for the seven before; the names say the operator and
   nothing else. Set names (`intersect`, `union`) would read wrongly on
   a register, and `and`, `or` are words of the language.
2. **They are bounds too.** Every whole number is each of them (sized
   numbers and `u64` too); a float and an f32 are not, as `&` refuses
   them.
3. **`zeno convert` writes Python's `__and__`, `__or__` and `__xor__`**
   as these.
4. **A fault met on the way, fixed:** a generic function that uses a
   bit operator, given two sized types (`u8` and `u16`, or `u8` and
   `u64`), was refused for the second, since the `u8( )` put around the
   answer for the first copy was put there for every copy. A copy now
   puts none, and each engine keeps the copy's type.
5. **Not now:** `**`, `~` and the shifts, whose right side is a count.

## Builds and checks

`tools/targets/edge-class-bits.zeno` in every engine and build, with no
collector too, the 14 targets and both QEMU boards; checker and C tests;
the Python converter's operators program; `same.py` against 0.74.
