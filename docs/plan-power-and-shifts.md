# Part BP: `**`, `<<`, `>>` and `~` for a class (0.78.0)

Written on 2026-12-23, after the code was read. Decisions chapter 139,
branch `next-0.78.0` on top of `next-0.77.0`.

**Why this part.** 0.75 gave a class `&`, `|` and `^` (136); a set of
pins or flags also shifts and turns over, and a number of its own kind
(a fixed-point gain, a polynomial) raises to a power. These are the
last operators of a whole number that a class could not have.

## Settled

1. **`Powerable` / `power`, `LeftShiftable` / `shift_left`,
   `RightShiftable` / `shift_right`, `Invertible` / `invert`.** One
   interface for each operator, as for the ten before. *Why a shift
   takes the count, not an object:* `mask << 4` shifts a mask by four;
   the right side of a shift is a count wherever Zeno has one.
2. **`~` is unary, as `-` before an object is (`Negatable`).**
3. **Bounds:** every number is `Powerable`; every whole number is
   `LeftShiftable`, `RightShiftable` and `Invertible`.
4. **`zeno convert` writes Python's `__pow__`, `__lshift__`,
   `__rshift__` and `__invert__` as these.**
5. **Not now:** an object on the right of an operator.

## Builds and checks

`tools/targets/edge-class-power.zeno` in every engine and build, the 14
targets and both QEMU boards; checker and C tests; the Python
converter's operators program; `same.py` against 0.77.
