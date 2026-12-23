# Part BX: `clear` of the module `sets` (0.86.0)

Written on 2026-12-23, after the code was read. Decisions chapter 147,
branch `next-0.86.0` on top of `next-0.85.0`.

**Why this part.** 0.82 kept a JavaScript `Set`'s `clear()` because the
module `sets` had none (143.1, B). A set emptied and filled again each
round of a loop is a common use, in all three languages the converter
reads, and a dict and a list of Zeno have `clear()` already.

## Settled

1. **`clear(self)` on `Set`**, written in Zeno as `self.held.clear()`,
   after the other methods, so that nothing above it moves.
2. **The three converters** write a set's `clear()` as `s.clear()`.

## Builds and checks

`tools/targets/sets-clear.zeno` under run, the VM, C, LLVM, no collector
and the 14 targets, and on both QEMU boards; the library's C test runs
it; `seen.py`, `visitors.js` and `Tags.java` each clear a set; the full
test suite; `tools/same.py` against 0.85.0.
