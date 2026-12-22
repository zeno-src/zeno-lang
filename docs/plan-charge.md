# Part BG: charge, `mAh` and `Ah`

Written on 2026-12-22, after the code was read. Version 0.69.0,
decisions chapter 130, branch `next-0.69.0` on top of `next-0.68.0`.

**Why this part, and why now.** A battery is sized in `mAh`, and the
first sum about one is how long it lasts: `2000 mAh / 150 mA`. Zeno has
current, time and energy, and chapter 43 left charge out (43.6), so
today that sum is written with the units taken off by hand and put back
on, which is where a factor of 1000 or 3600 goes wrong. It is one kind
more in the list of units and six rows more in the list of what `*` and
`/` make, in the compiler and in each runtime that keeps those lists.

## Settled

1. **Charge is a kind of its own, in `uAh`, `mAh`, `Ah` and `C`.** *Why
   these:* `mAh` and `Ah` are what a battery's label and a charger's
   counter say; `uAh` is what a board asleep for a day uses; `C`, the
   coulomb, is the unit with no prefix, which a made quantity is in, as
   `J` is for energy. Not `mC` and `uC`: no part of a firmware program
   counts in them.
2. **Sizes are whole numbers of a microcoulomb**: `C` is 1,000,000,
   `uAh` 3,600, `mAh` 3,600,000, `Ah` 3,600,000,000. *Why:* every unit's
   size is a whole number of the finest of its kind, so that going to a
   finer unit loses nothing; a microcoulomb is the largest size that
   holds both the coulomb and `uAh` whole.
3. **What `*` and `/` make**: current `*` time is charge (both ways
   round), charge `/` time is current, charge `/` current is time,
   charge `*` voltage is energy (both ways round), energy `/` voltage
   is charge, energy `/` charge is voltage. *Why these six:* battery
   life, a coulomb counter's reading, and the energy a cell holds,
   which are the sums a battery's firmware does; any other pair stays
   refused, as in chapter 43.
4. **A unit's name stays a type of the program's own when it is one**:
   a `class C` keeps meaning the class, as `class K` does next to the
   kelvin since 118.12. Nothing about that rule changes; a test holds
   it for `C`.
5. **Not now:** speed (`m / s`), units a program names itself, and
   `sum` of quantities.

## Builds and checks

- `tools/targets/edge-charge.zeno` in run, VM, C, LLVM,
  `--no-collector`, `--firmware`, `--minimal`, the 14 targets and both
  QEMU boards; a C test holds it to the interpreter; checker tests for
  the new rows and a refused pair.
- `examples/battery`: how long a pack lasts at each draw, and the
  energy it holds.
- `tools/same.py` against 0.68: only the new programs.
