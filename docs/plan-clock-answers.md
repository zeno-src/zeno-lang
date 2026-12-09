# Part D: four answers, from the code (2026-12-09, builder)

No code was written. Built from next-0.13.0 b5e9e2f. Two programs:
`tools/targets/edge-tasks-board.zeno`, and a tasks-only program
(`every(10 ms)` blinks the LED six times, `after(25 ms)` prints, nothing
else) because edge-tasks-board needs an interrupt, which lm3s6965evb
does not have.

## 1. One function in Zeno everywhere, native in runtime.c alone

**Today no library function can do that.** `Part.built_in_too`
(library.rs) only says a module has names of two kinds: `math` has
`hypot` written in `library/math.zeno` and `sqrt` built in. Each name
is one kind or the other in every build. Nothing picks a C body for a
Zeno-written function when the build is C. `inline c` in a library
file would cut off every target that is not C.

**The pattern that does exist is 72.2's.** A builtin is known to the
checker. The interpreter and the VM have it in Rust (one function
shared by both). C and LLVM have it in runtime.c (LLVM links
`*_runtime.c`). `lower.rs`, which only the `--target` printers use,
writes it out of what every target already has. So no target runtime
learns it. A part of `time` could work this way: two builtins kept for
the library, say a whole clock and a whole sleep in µs.
- Interpreter and VM: Rust (`Instant`).
- C and LLVM: runtime.c, from the board's whole clock if its header
  gives one (Q3), else from the clocks below `zeno_board_now`.
- Targets: lower.rs writes `int(time.now() * 1000)` and
  `time.sleep(n * 1 us)`.

What is missing: such a builtin must be hidden from programs, which
needs a rule of its own. No module offers a hidden name today.
`tasks.over` and `tasks.waited` are Zeno functions of tasks.zeno, not
builtins.

## 2. What forces a double in a program that only uses `tasks`

Every quantity is a `double` in C (emit_c.rs: `Kind::Float |
Kind::Quantity(_) => "double "`). That is not a choice of `tasks`.
Decision 1.15 makes a quantity a number with a unit and a fraction:
`1.5 ms`, `1 h / 1 min` is `60.0`, and a sum is in the finer unit. In
the C of the tasks-only program:
- `10 ms` is `10.0`: `z_tasks_every(10.0, &zeno_value_blink)`.
- `time.now()` is `zeno_now()`, which is `zeno_board_now()`, a
  `double` of ms.
- `time.sleep(pause)` is `zeno_sleep(z_pause / 1000.0)`, which calls
  `zeno_board_sleep(double seconds)`. On lm3s6965evb that is a loop of
  double compares around `wfi`.
- `now >= self.next` is `__aeabi_dcmpge`.
- `self.next + self.period` is `__aeabi_dadd`.
- `Every.call` also does `zeno_int((clock - next) / period)`, which
  needs `ddiv` and `d2lz`, then `period * (double)missed`, which needs
  `l2d` and `dmul`.

**A quantity cannot be whole in C without every unit changing.**
`0.5 ms` and the division rules of 1.15 would change meaning in every
engine, and the 16 builds would disagree. The way out is inside
`tasks`. Its private fields (`next`, `period`, `delay`, and the steps'
deadlines) become whole µs. A program's `10 ms` is cut to µs once, at
`every`/`after`/`wait`. That cut is double arithmetic. After inlining
with a written quantity GCC folds it (here `z_tasks_every` is static
and called once, so it is inlined into `main`), but that is not
promised. A `wait 0.4 us`, or `every(0.4 us)`, becomes 0. Period 0 ends
the program today, so it must round up or be refused.

## 3. What a board's header gives today for the clock and sleeping

The contract (runtime.c, docs/board.md) is
`double zeno_board_now(void)` in ms, which only goes forward, and
`void zeno_board_sleep(double seconds)`.
- **lm3s6965evb (with header):** `board_time(&whole, &millionths)` in
  startup.c gives a `uint32_t` of whole ms, counted by SysTick, plus
  the ns inside the ms, from `SYSTICK_CURRENT`. The header makes
  `(double)whole + (double)millionths / 1e6`. Sleep is `until = now() +
  seconds * 1000.0`, then `while (now() < until) board_doze()`.
- **qemu-cortex-m3 (no header, the simulated board):** the same
  `board_time` integers become a POSIX `timespec` in system.c
  (`clock_gettime`, `nanosleep`, all whole). runtime.c's POSIX branch
  then makes the double `tv_sec * 1000.0 + tv_nsec / 1e6`, and
  `nanosleep` gets `seconds` split back into whole parts.
- **docs/board.md's HAL example:** `(double)HAL_GetTick()`, a
  `uint32_t` of ms that wraps after 49.7 days.

So every clock under `zeno_board_now` is whole, on both emulated boards,
in the HAL, and in POSIX and Windows (`QueryPerformanceCounter`). Zeno
makes the double itself.

**An optional whole clock in that contract:**
```c
#define ZENO_BOARD_MICROS
static uint64_t zeno_board_micros(void);            /* µs since reset, only forward */
static void zeno_board_sleep_micros(uint64_t us);   /* at least that long */
```
- A board that defines it need not write `zeno_board_now` and
  `zeno_board_sleep`: runtime.c makes them from it
  (`micros / 1000.0`), so the board still writes one clock, not two.
- A board without it is unchanged: runtime.c makes micros from
  `zeno_board_now()` as a double, as today.
- runtime.c's POSIX and Windows branches can give micros straight from
  their integers. Then the board with no header (qemu-cortex-m3) gains
  too, since it goes through `clock_gettime`.
- lm3s6965evb's header: `whole * 1000 + millionths / 1000`, a constant
  divide, so no library call. 64 bits of µs do not wrap in practice; a
  board on `HAL_GetTick` must widen it.

## 4. Soft-float routines the linker pulls in (Cortex-M3, --minimal)

From `arm-none-eabi-nm` and the callers found in `objdump -d`. This is a
list, not a measurement.

**edge-tasks-board, qemu-cortex-m3, --minimal:**
`__adddf3/__aeabi_dadd, __aeabi_dsub, __aeabi_drsub, __aeabi_dmul,
__aeabi_ddiv, __aeabi_dcmpeq/lt/le/ge/gt/un, __cmpdf2 (__eqdf2,
__nedf2, __ltdf2, __ledf2, __gtdf2, __gedf2), __aeabi_d2iz, __aeabi_d2lz,
__aeabi_d2ulz, __aeabi_d2uiz, __aeabi_i2d, __aeabi_ui2d, __aeabi_l2d,
__aeabi_f2d (and __floatundidf, __extendsfdf2 from the same objects)`.

Callers:
- `main`, where the static `tasks` functions are inlined:
  dadd, dsub, dmul, ddiv, dcmpge, dcmpgt, d2iz, d2lz, l2d.
- `zeno_board_now`: dadd, ddiv, dmul, i2d, l2d.
- newlib's `_vfprintf_r` and `_dtoa_r`: the rest.

The printf with float in it is there because the simulated board
prints `led on` / `pin 2 off` with `printf`. **It is not from `tasks`,
and it stays whatever `tasks` does.**

**tasks-only program, lm3s6965evb (with header), --minimal:** the same
double routines and no printf. Callers are only `main` (the tasks loop,
Every, After) and `zeno_board_now`, plus each other: d2lz uses dcmplt,
and d2ulz uses dmul, dsub and ui2d. f2d, i2d and ul2d come in only
because they share object files with l2d and ui2d. `__aeabi_uldivmod`
and `__udivmoddi4` are already there for other reasons: `board_time`'s
ns sum and `zeno_sayf`'s ints. So the 64-bit integer divide that
`Every.call` would need costs nothing new.

**What would no longer be needed** if `tasks` counted whole µs and the
board gave the whole clock and sleep: in this program, every one of the
double routines above. Their only callers are the tasks loop and the
clock. That holds only if GCC folds the cut of `10 ms` and `25 ms` into
µs, which it does when inlined. Otherwise `dmul` and `d2lz` stay for
that one cut. nm puts the double routines at about 2.6 KB of this
program's 6.5 KB of text; that comes from nm, not from a measured build
without them.

## What I see

- **The gain is real but narrow.** It is the whole soft-double library
  and a double compare and add on every pass of the loop. Only a
  program that has no other double gets it: no `float`, no other
  quantity sums, no float printing. A program that reads an analog pin
  as volts, or prints a float, pulls the same routines back, and keeps
  only the cycles per pass.
- **Cortex-M4F and M7 parts have a single-precision FPU, so a double is
  software there too.** The narrow gain covers most hardware, not only
  the M0 and M3.
- **The cost:**
  - tasks.zeno's private fields and the steps' deadlines in whole µs;
  - the cut at the boundary, with a rule for what rounds to 0;
  - two hidden `time` builtins in the 72.2 pattern, which needs a rule
    for a hidden name;
  - the optional `ZENO_BOARD_MICROS` in the contract, with runtime.c
    making the old pair from it;
  - tests that `tasks` gives the same lines in every build (its tests
    already never depend on the clock).
- **Something seen on the way, apart from part D:** every idle pass of
  `tasks.run()` copies the list of entries (`zeno_list_copy` in the C)
  to find the soonest. That is an allocation from the pool on each
  idle pass of a firmware loop. A pass by index would not need it.
  Worth a look whatever is decided about part D.
