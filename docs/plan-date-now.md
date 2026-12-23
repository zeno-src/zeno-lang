# Part BO: `date.now()` (0.77.0)

Written on 2026-12-23, after the code was read. Decisions chapter 138,
branch `next-0.77.0` on top of `next-0.76.0`.

**Why this part.** The module `date` (109) works out days, seconds and
texts, but a program on a computer could not ask what day it is: a log
line, a file named by the date, a report that says when it was made.
`missing.md` has listed it since 0.48. `time.now()` is a clock that
only goes forward, from when the program started, and knows no date.

## Settled

1. **`date.now() -> Stamp or none`**: the stamp of this second by the
   computer's clock, in UTC. *Why `or none`:* a board keeps no date
   unless a clock chip tells it, and a stamp of 1970 would be a lie a
   program could not see.
2. **Built on one built-in, `time.wall()`, the whole seconds since
   1970**, which only library/date.zeno may call, as only
   library/tasks.zeno may call `time.micros` (73). *Why a built-in of
   seconds:* each runtime has the seconds since 1970 in one call, and
   the rest is the Zeno that `date.from_seconds` already is.
3. **On a board, none**, unless its header gives `zeno_board_wall()`
   and `ZENO_BOARD_WALL`; and on a chip with no system under it that
   runs the simulated board (QEMU's), none, as no system keeps a date.
4. **Not now:** time zones and summer time; parts of a second.

## Builds and checks

`tools/targets/edge-date-now.zeno` (whether the stamp, where there is
one, is real, of this century, and the same as its own count of
seconds made a stamp again) in every engine and build, the 14 targets
and both QEMU boards; a C test; the piece test of `ZENO_WALL`; a test
that no program but library/date.zeno can call `time.wall`; `same.py`
against 0.76.
