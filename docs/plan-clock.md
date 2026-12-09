# Part D: `tasks` counts in whole microseconds

Written on 2026-12-09, after the code was read: the facts are the
builder's four answers ([`plan-clock-answers.md`](plan-clock-answers.md),
its "what was tried"). Version 0.14.0, decisions
chapter 73, holding branch `next-0.14.0` on top of `next-0.13.0`.

**What it is for.** A board with no float unit that only blinks and
waits should do no float arithmetic. Today every pass of
`tasks.run()` adds, compares and divides doubles, and the clock of
every board is a whole number that Zeno turns into a double first. On
the Cortex-M3 board with `--minimal` every soft-float routine in a
program that only uses `tasks` is there for the loop and the clock.

**What a program sees: nothing.** No name is added, no word, no flag.
`tasks.every(10 ms, blink)` is written as before and means the same.
This part changes what is under it.

## Settled

1. **The board's contract gains an optional whole clock**, as answer 3
   writes it: `ZENO_BOARD_MICROS`, with `zeno_board_micros()` (µs
   since reset, only forward, 64 bits) and
   `zeno_board_sleep_micros(us)` (at least that long). A board that
   gives them need not give the old pair: `runtime.c` makes
   `zeno_board_now` and `zeno_board_sleep` from them. A board without
   them is unchanged. The POSIX and Windows branches give micros from
   their own whole numbers. `docs/board.md` says it, and both emulated
   boards give it.
2. **Two builtins that only the library can call**: the whole clock
   and the whole sleep, in µs. The rule for a name that programs
   cannot see is not new: it is 59.6, by which only
   `library/files.zeno` may call the `handle_` builtins of `files`
   (`Checker::files_part`). The same rule, for `library/tasks.zeno`.
   Built as 72.2 was: Rust for the interpreter and the VM, `runtime.c`
   for C and LLVM as a named piece that only a program with `tasks`
   gets, and `lower.rs` writing them from `time.now()` and
   `time.sleep` for the targets. No target runtime learns them.
3. **`library/tasks.zeno` keeps its times as whole µs.** Every field
   that holds a time or a period is an `int`. A time a program gives
   (`every`, `after`, `wait`, a task function's `wait`) is cut to µs
   once, where it comes in. The checks that end the program (a period
   of zero or less, a time below zero) are made on what the program
   gave, before the cut, with the words they have today.
4. **The cut rounds up.** A time above zero and below one microsecond
   is one microsecond, and any time is the next whole microsecond at
   or after it. So "never early" still holds, and no period becomes
   zero. `tasks.md` says in one line that tasks count in whole
   microseconds.
5. **The cut is the only double arithmetic left**, and it is said
   plainly in the page that a C compiler folds it away for a time
   written out in a call it inlines, and that this is not promised.
   Nothing cleverer is built for it.
6. **Nothing of what `tasks` does changes**: the order of a pass, a
   late task run once, `start()`, `current()`, the 1 ms sleep while a
   task waits for edges or a condition (now 1000 µs). Every test of
   chapters 68 and 71 passes unchanged, with the same output, in every
   build and target.

## Tests

- The suites of `tasks` and of task functions, unchanged.
- A time of `0.4 us` waits, and is not zero; `every(0.4 us)` runs.
- A tasks-only program for the Cortex-M3 board that has a header,
  with `--minimal`: its image has **none** of the double routines of
  answer 4's list. The test reads the names with `nm`. It is a list
  of names that must be absent, not a size.
- A board that gives only the old pair still builds and runs (a third
  board folder, or one of the two built both ways).
- `tools/same.py`: a program without `tasks` is the same byte for
  byte, and its `runtime.c` too.

## Also, found while reading: an idle pass copies the list

Each idle pass of `tasks.run()` walks `for entry in entries`, which
takes a block from the pool and gives it back. Plan point 7 of 14.1
said the loop makes nothing new on a turn. Mend it on `next-0.11.0`
(a count over the places), in its own commit, and carry it up through
the three branches above. A test with no collector that the pool is
not asked for a block in ten thousand idle passes, if the runtime can
count that; else the builder says how it is shown.

## Left for later

A quantity as a whole number (1.15 stands); a timer interrupt that
wakes the loop instead of a sleep; `time.now()` for a program as a
whole number.

## Changes

**Changes 1 (2026-12-09, after the builder read the plan against the
code).**
1. The cut is a plain ceiling. A time is rounded up to the next whole
   microsecond, so `1.1 ms` may be 1101 µs, its double being a hair
   above 1100: never early. One line in `tasks.md`.
2. A time that is not below a limit (2^62 µs, about 146,000 years, so
   that `now + period` cannot overflow) is held at the limit at the
   cut, infinity and not-a-number included: one compare where the
   time comes in, nothing in the loop, and no message from `int( )`
   inside the library. A program with such a time and a second task
   that stops the run behaves as on `next-0.13.0`, in every build.
3. The promise is that **the loop** does whole-number arithmetic only;
   the cut where a time comes in may use doubles. The main test reads
   the C of `z_tasks_run` and of the `call` methods: no `double`, no
   float routine. The `nm` list stays as a second test of the
   one-call program, resting on GCC folding the cut, and may be
   dropped if it moves with the compiler. No page promises "no double
   routines in the image".
4. A header that defines `ZENO_BOARD_MICROS` gives only the micros
   pair, since the old pair would be defined twice; the board contract
   says so. The board with the old header text for the test lives
   under the tests, not under `boards/` (the archives carry `boards/`).
5. `qemu-cortex-m3` has no header: its micros come from the POSIX
   branch (its `system.c`), whole. Its image keeps a `printf` with
   floats, from the simulated board, not from `tasks`.
6. For the targets `lower.rs` writes the clock as
   `int(time.now() * 1000)`, which truncates. Any counter does; "never
   early" means in ticks of the clock the build has.
