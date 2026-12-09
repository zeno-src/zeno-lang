# Part F: six answers, from the code (2026-12-09, builder)

Read on next-0.15.0 (5deb5b4) and tried.

## 1. `has_byte` on a computer today, and the least that does not wait

**Interpreter and VM** (one code: `builtins.rs` calls `Outside::has_byte`
in `value.rs`): `std::io::stdin().lock().fill_buf()` and "is it not
empty". `fill_buf` returns what Rust's stdin buffer (8 KiB) holds, and
when that is empty it blocks in `read` until bytes or the end come.
`read_byte` is `fill_buf` + `consume(1)`; `input()` is `read_until(b'\n')`
on the same lock. In the playground (wasm) there is no stdin:
`has_byte` is `false`.

**C and LLVM** (`runtime.c`, the computer branch, the same on POSIX and
Windows): `zeno_board_serial_ready` is `fflush(stdout); getchar();
ungetc()`: it blocks in the C library's `read` for the next line.
`read` is `getchar()`. `input()` reads with `fgetc(stdin)`.

**The buffer trap, both sides.** A poll of the descriptor alone is
wrong: after one `read_byte`, Rust's 8 KiB buffer and the C `FILE`
buffer hold the rest of a frame that came in one write (all eight
bytes of a Modbus request), the descriptor has nothing, and a poll
would say "no byte" in the middle of the frame. So a byte already in a
buffer must count.

**The least, proposed:**
- Rust: `Outside` keeps its own `pending` bytes (one static, since there
  is one stdin), and `byte()`, `has_byte()` and `line()` all take from
  it first. When it is empty, `has_byte` asks the system whether a read
  would wait: POSIX `poll(fd 0, POLLIN, timeout 0)` (POLLHUP counts as
  ready: the end is then read as today); Windows: `GetFileType` of the
  input handle: a pipe -> `PeekNamedPipe` (bytes available, or the
  pipe closed); a disk file -> ready (a file never waits; its end is
  read as today). Only when ready is stdin read, with `fill_buf`, and
  ALL it returns is moved into `pending` and consumed, so Rust's own
  buffer is always empty after one of our reads and the poll is never
  fooled. `extern "C"` / `extern "system"` declarations of `poll`,
  `GetStdHandle`, `GetFileType`, `PeekNamedPipe` (libc and kernel32 are
  already linked by std): no new crate, about 40 lines with both
  systems.
- C: in a program with serial ports (`ZENO_SERIAL_PORTS`), `stdin` is
  made unbuffered at the start of `main` (`setvbuf(stdin, NULL, _IONBF,
  0)`), so the `FILE` buffer holds nothing but an `ungetc`. A static
  flag notes a byte pushed back by `has_byte`. `ready`: the flag ->
  true; else ask the system as above (`poll`; `GetFileType` +
  `PeekNamedPipe` with `_get_osfhandle(0)`), and if a read would not
  wait, do today's `getchar` + `ungetc` and set the flag. `read`:
  `getchar`, clear the flag. `zeno_input` clears it too (it reads the
  pushed-back byte with `fgetc`). The cost of `_IONBF` is a system call
  per byte read, only in a program that has a serial port.
- A console on Windows (`FILE_TYPE_CHAR`): see 4.

## 2. Who relies on the waiting

- `examples/console.zeno`: `read_byte` only (it waits, as it will).
- Tests: the engines' tests type with `Outside::typing` (all there at
  the start): unchanged. **Built programs in tests get their input
  through a pipe written by a thread after the program starts**
  (`value::testing::run`), and `tools/targets.py` and the book's
  `build.py` use `subprocess.run(input=...)`, the same race. Three
  tests read `has_byte` in a built program (`emit_c.rs` around 22636,
  22655, 22707: `while port.has_byte()` at the start). With a
  `has_byte` that does not wait they could see `false` before the
  writer has written. Proposal: `value::testing::run` gives the typed
  text as a file (`Stdio::from(File)`), which is always ready, so every
  test that types reads what it read before, whatever the machine's
  speed. `targets.py` runs no board program (targets refuse `board`);
  `board.py` runs examples on the board and on the computer, and only
  `console.zeno` reads (with `read_byte`). The book: one sample reads
  a port (27-board, `read_byte` only, stdin piped): unchanged.
- The slow writer exists only in the new test of the plan (bytes 100 ms
  apart) and in `feed.py`.
- The book already says "No waiting" for `has_byte` (27-board table,
  a3); docs/serial.md says it waits on a computer (the sentence to go).

## 3. The thirteen targets

None has `board.serial`: `zeno build --target X` of a program that
imports `board` is refused ("a program built for another language
cannot use `board`"). Nothing to change, no line needed beyond what
targets.md says of `board`.

## 4. A terminal in line mode

POSIX: in canonical mode the descriptor is not readable until Enter,
so `poll` says no byte until the line comes, then every byte of the
line is ready (they are in `pending` / read one by one from the
descriptor): "does not wait" holds, `false` until the line.

Windows console: it is not true there. Key events are in the console's
input queue before Enter, but no byte can be read until Enter, and after
Enter the rest of the line sits in the console's own line buffer, which
neither `PeekConsoleInput` nor `PeekNamedPipe` shows. Getting it right
means reading the whole line into our own buffer at the first byte, and
knowing when a line is complete from the key events. Proposal: on a
Windows console only, `has_byte` waits as today (one line in
serial.md); pipes and files on Windows are exact, and a firmware
engineer feeds a slave from a pipe or a script, as `feed.py` does.

## 5. Any time for `tasks` and `wait`

**Today.** `time.sleep`, `ticker`, `pulse`, `web.every/after` are
builtins: the checker takes any quantity that `units::convert` turns
into `s` (or `ms`) and refuses the rest with "a time with a unit, such
as `500 ms`"; each emitter converts with the scale (`emit_c`:
`zeno_sleep(scaled(code, convert(unit, "s")))`, and so in every
runtime). `tasks.every/after` are Zeno functions with `period: ms`:
the ordinary rule of 1.15 (a quantity is not converted in silence, the
"Convert it with `.unit`" hint of `checker.rs` ~3534). `wait` is checked
in `checker.rs` ~6979: `ms` only, "This is a quantity in s: convert it
with `.ms`".

Messages today:
- `tasks.every(1 s, f)`: "`period` of `tasks.every` should be a
  quantity in ms, but this is a quantity in s. Convert it with `.ms`".
- `tasks.every(3 V, f)`: "... but this is a quantity in V. Convert it
  with `.ms`" (the hint is wrong already: `.ms` of volts is refused).
- `wait 1 s`: "after `wait` comes a time, as in `wait 500 ms`, or
  `until` ... This is a quantity in s: convert it with `.ms`".

**Proposal: (a) + a rewrite of the call, no new runtime row.**
- `wait`: the first check takes any quantity that converts to `ms`, and
  refuses any other in its own words ("after `wait` comes a time ...
  This is a quantity in V"). `steps.rs` already writes `wait d` as a
  call of `waited(d)`; it writes `waited(d.ms)` instead. `.ms` of a
  time is a conversion every engine, build and target already has
  (`checker.rs` ~9519, a field on a quantity), and of a value already
  in `ms` it is the value. Since the first check refused all but
  times, the second check cannot speak.
- `tasks.every`, `tasks.after`: the checker, at a call of a function
  of `library/tasks.zeno` (as `tasks_part` knows the file), takes for a
  parameter of type `ms` any time, refuses a non-time with "`period`
  of `tasks.every` should be a time, such as `500 ms`, but this is a
  quantity in V", and notes the argument's place; the argument is
  written as `(arg).ms` after checking, keyed by place as the packed
  rewrite is (`types.*` map + the visitor in `ast.rs`), before any
  engine or emitter sees the tree. No emitter changes.
- No decision refused `1 s` for `ms` in so many words: it is 1.15
  (quantities are not converted in silence) applied to an ordinary
  parameter; the first `tasks` chapter (68) took `ms` because the
  library is plain Zeno. A program's own `function f(t: ms)` keeps 1.15.

## 6. The firmware cost

None in the loop: the conversion is at the call (`every`, `after`) or
at the `wait`, before the cut (73.3), which runs once per time given.
A time written out (`1 s`, `500 us`) is folded by the C compiler.
One thing to know: `us` -> `ms` -> `us` is a division and a
multiplication on doubles; 456 of the whole numbers of µs below
100,000 come back a hair above themselves (the first is `4001 us`) and
are cut UP a microsecond (never early, a microsecond late). If that
matters, the rewrite could hand the cut microseconds directly (a second
private `cut_micros(us)`); I would leave it, and say it in 75.x.
