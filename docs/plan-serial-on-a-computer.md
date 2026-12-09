# Part F: a serial program with tasks, tried on a computer

Planned 2026-12-09 from a program, not from the list: a Modbus RTU
slave (station 1, sixteen holding registers, functions 3, 6 and 16,
refusals 1 and 2), written as a firmware engineer would write it on
next-0.14.0 (fb031ed). The program, its no-collector version and the
feeder are in `/mnt/project-files/zeno-plan/modbus/` (`slave.zeno`,
`slave2.zeno`, `feed.py`). Decisions chapter 75. Branch `next-0.16.0`
on top of part E.

## What the program showed

It checked at the first try, built for `boards/lm3s6965evb` after four
small changes its messages asked for, and on the emulated board's
UART1 answered eight frames byte for byte as worked out outside Zeno
(Python, and the two frames every Modbus page prints:
`01 06 00 01 00 03 98 0B`, `01 03 00 00 00 02 C4 0B`). 12 KB of flash.
Packed classes, `wait until`, enums with numbers and `u16` did their
work with nothing in the way. Four things were in the way:

1. **On a computer it cannot be tried at all.** `port.has_byte()`
   waits there (46.6: "a terminal hands over a line at a time, so on a
   computer `has_byte` waits for the next line"). Measured: with a
   byte piped in after 100 ms and one after 200 ms, a loop that asks
   `has_byte()` for 300 ms asks three times, in `zeno run` and in a C
   build alike. 46.6 was decided before `tasks`. With tasks, one task
   that says `wait until port.has_byte()` holds every other task: the
   slave never sees the silence that ends a frame, and takes all
   frames as one of 69 bytes. The page says to try a program under
   `zeno run` first; this kind of program, the commonest firmware
   there is, cannot be.
2. **`zeno run` sends byte 255 as three bytes.**
   `port.write_bytes([1, 2, 255])` writes `01 02 EF BF BD` under
   `zeno run`, and `01 02 FF` built. A fault: "sends a `list[u8]` as it
   is".
3. **`tasks.every(1 s, blink)` is refused**, and `wait 1 s`,
   `wait 500 us`, `tasks.after(250 us, f)`: "should be a quantity in
   ms ... Convert it with `.ms`". `time.sleep(1 s)`, `ticker(1 s)`,
   `web.every(1 s, f)` and `pulse(1500 us)` take any time. A blink
   once a second is the first program anybody writes with tasks.
4. Small: a list has no way to say "a copy of it" but
   `xs.slice(0, len(xs))`, and the message for `var out = body` with
   no collector names only `take`.

## Settled

1. **The fault (2) is mended first**, by itself, with a test that
   pipes the output of `zeno run` (both engines) and of a build
   through a byte count: all 256 bytes come out as they are.
2. **On a computer `has_byte()` does not wait**, as on a board. It
   answers whether a byte can be read now; at the end of what was
   piped or typed it is `false` and `read_byte()` is `none`, as
   today. `read_byte()` waits, as today. 46.6 changes, with this
   program as its reason; the sentence in serial.md goes.
3. This is the simulated board made like a board, not a new feature:
   no flag. A program whose input is all there when it starts (a file
   piped in, `printf ... |`) reads the same bytes in the same order
   as today.
4. **Every time `tasks` takes is a time in any unit** (`s`, `ms`,
   `us`, `min`, whatever `time.sleep` takes), and so is the time of
   `wait`. Nothing about quantities elsewhere changes: a program's own
   `function f(t: ms)` still wants `ms` (1.15 and its decision stand).
5. `xs.copy()` is NOT built (a row in sixteen runtimes for what
   `slice` does). The message of point 4 above names `slice` when the
   value is a list. One line.
6. Nothing of this may come from a second check of a rewritten tree.

## Questions for the builder, before building

1. `has_byte` on a computer, in each engine: what does the
   interpreter and the VM do today (`board.rs`), what does the
   computer branch of `runtime.c` do on POSIX and on Windows? What is
   the least that answers "can a byte be read now" for a terminal, a
   pipe and a file on each (poll/select; `PeekNamedPipe`,
   `WaitForSingleObject`, `_kbhit`), and for Rust without a new crate?
   Is `input()` or `read_byte` buffered in a way that a byte already
   in the buffer would be missed by a poll?
2. Who relies on the waiting: `examples/console.zeno`, the tests,
   `tools/board.py` (it compares a computer and the board),
   `tools/targets.py`, the book's samples, the site. Which of them
   feed a slow writer?
3. Do the thirteen targets have `board.serial` at all? If some do,
   what does `has_byte` do there, and can it be left as it is with one
   line in the page?
4. A terminal in line mode gives nothing until Enter. Is that still
   "does not wait" (yes: `false` until the line comes)? Anything on
   Windows consoles that makes this untrue?
5. For point 4 of Settled: how do `time.sleep`, `ticker` and
   `web.every` take any time today (the checker's "a time with a
   unit"), and what is the smallest way to give `tasks.every`,
   `tasks.after` and `wait` the same: (a) the checker treats a
   parameter of the library's own `tasks` functions as "a time" and
   converts at the call; (b) `steps.rs` and the call are rewritten to
   `.ms`; (c) something that already exists for library parts. Which
   decision refused `1 s` where `ms` is wanted, and in what words?
   What does the message say today for `tasks.every(3 V, f)` and what
   will it say?
6. The firmware cost of point 4: the cut (73.3) takes `ms`; does a
   time in `us` reach it without a second multiplication on doubles
   in the loop (it is at the cut, so it should not matter)?

## Tests (values from outside)

- All 256 bytes through `write_bytes`, each engine and build.
- The measurement above: two bytes 100 ms apart, a loop asking for
  300 ms: `has_byte()` is asked many times (more than 10), and each
  byte is seen within 20 ms of when it was sent. `zeno run`, the VM,
  a C build, `--llvm`.
- `modbus/slave.zeno` fed by `feed.py` under `zeno run` and built on
  a computer gives the 48 bytes it gives on the emulated board:
  `010600010003980b01030400000003ba32011000020002e00801030800000003abcd12346d7b0187018230018302c0f1`.
  It becomes an example (`examples/modbus.zeno`) and a page of the
  book.
- A program whose input is piped whole reads what it read before
  (`examples/console.zeno` and every test that pipes).
- `tasks.every(1 s, f)`, `wait 1 s`, `wait 500 us`,
  `tasks.after(1 min, f)`: built and run, never early; `wait 3 V`
  refused in words that say a time.
- `tools/same.py`: nothing differs for a program without a serial
  port and without tasks.

## Not in this part

`read_line`, a timeout on `read_byte`, many bytes at once (46.7);
`xs.copy()`; a second serial port on a computer that is not the
terminal; a quantity kind for a program's own functions.
