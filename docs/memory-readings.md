# What a program reads of its own memory: `import memory`

New in 0.38. A build with no collector keeps its lists and objects in
a pool of a fixed size, the text of a statement in a text room of a
fixed size ([`pool.md`](pool.md), [`pool-size.md`](pool-size.md)),
and on a board the stack has what the variables and the pool leave of
the RAM. `--memory` tells how much of the first two a program took,
once it has ended, and only on a computer. `import memory` lets the
program itself ask, while it runs, on a board too:

```zeno
import memory

function depth(n: int) -> int {
    if n == 0 {
        return 0
    }
    let below = depth(n - 1)
    return (below * below + n) % 1000
}

var readings: list[int] = []
for n in range(100) {
    readings.append(n * 3)
}
print(depth(50))
print(f"pool: {memory.pool_taken()} of {memory.pool_size()} bytes")
print(f"text: at most {memory.text_most()} of {memory.text_size()} bytes")
print(f"stack: at most {memory.stack_most()} of {memory.stack_size()} bytes")
```

On the emulated LM3S6965 (`zeno build --board boards/lm3s6965evb`):

```
275
pool: 2104 of 32768 bytes
text: at most 37 of 1024 bytes
stack: at most 704 of 31584 bytes
```

With `zeno run` every reading is `none`: nothing there has a fixed
size, and nothing is counted.

## The six readings

Each is a function of `library/memory.zeno` that takes nothing and
gives `int or none`: a number where the build counts it, `none` where
there is no such thing.

| reading | what it is | a number in |
|---|---|---|
| `memory.pool_taken()` | the bytes of the pool cut into blocks so far. With no collector a block given back is kept for a list of its size and never joined, so this never goes down: it is the most the program has needed at once, size by size | every build with no collector: `--no-collector`, `--firmware --no-collector`, `--minimal --no-collector`, every `--board`; and `--owned`, where it is what was asked of the system |
| `memory.pool_size()` | the pool's size, `--pool`'s | every build with no collector, but not `--owned` (its memory grows) |
| `memory.text_most()` | the most bytes of text in use at once in the text room, so far: what `--memory` reports | as `pool_taken` |
| `memory.text_size()` | the text room's size, `--text-room`'s | as `pool_size` |
| `memory.stack_most()` | the deepest the stack has been, in bytes, since the board started | a board whose header reads its stack: `lm3s6965evb` and `arduino-uno-q` |
| `memory.stack_size()` | the stack's room: from the top of the RAM down to the end of the variables, the pool and what C's `malloc` took; with `--stack N`, N | as `stack_most` |

`none` in `zeno run`, `zeno run --vm`, a build with the collector (its
memory grows as the program needs it, and nothing is counted), the 13
other languages of `--target`, and for the stack anywhere but on those
two boards. `qemu-cortex-m3` has no header of its own, so it has no
stack readings.

Since a reading may not be there, a sum on it needs the test first:

```zeno
let taken = memory.pool_taken()
if taken is not none and taken > 30000 {
    print("the pool is nearly full")
}
```

and JSON writes a reading that is `none` as `null` by itself.

## Choosing `--pool` and reading the stack

Run the program through its busiest work, then read `pool_taken()`:
that is the most of the pool it has needed, and what is left of
`pool_size()` is the margin. Since blocks are never joined, a program
whose lists are sized by what comes from outside (the length of a
request, the size of a caller's segments) can need more on another
day: argue it from the program, size by size, and use the reading to
see the argument hold ([`page.md`](page.md) does both).

On a board the pool and the variables come out of the same RAM as the
stack. `stack_most()` against `stack_size()` says how deep the stack
has gone; read it after the program's deepest work, then build with
`--stack` of that and a margin (below).

`examples/page/` answers `GET /status` with its four, and its page
shows them under the readings. Built with `--stack 8192`, in Chromium:
"Memory: 14,200 of 32,768 bytes; stack 1,600 of 8,192".

## The stack on a board

**How it is read.** In a program that reads its stack, the board,
before the program's first line, fills the room between the floor and
the stack pointer with a pattern (a word of `0x5A5A5A5A`), and
`stack_most()` looks from the floor up for the first word that is not
the pattern. The fill is a loop over words that the C compiler cannot
make into a call to `memset`, which would write below its own stack
pointer. A start after `restart()` fills the room again, so the second
life reads its own depth and not the first's (QEMU keeps the RAM over
a restart; `tools/board.py` checks it).

The look goes through all the room never used, every time: its cost
is the room the stack never reached, not the depth. Ask it once in a
while, not in a loop that is timed.

**Without `--stack` nothing stops a stack that goes too deep.** The
stack grows down from the top of the RAM, and below it are the
variables and the pool, and above them what C's `malloc` took (a
program with `import c`): that is the floor, `_sbrk(0)` (or the end of
the variables, where a large `--pool` leaves `malloc` nothing). A stack that
goes past it writes over them in silence, and the program goes on
wrong. A reading of `stack_most()` equal to `stack_size()` means the
stack has reached its floor.

**With `--stack N` the stack has a room of its own**, the first N
bytes of the RAM, under the variables:

```sh
zeno build --board boards/lm3s6965evb --stack 8192 main.zeno
```

Past the room is past the start of the RAM, so the first word the
stack reads or writes there is a fault, whatever the size of the frame
that crosses it, and the board's own handler of the hard fault puts the
stack pointer back at the top of the room, says one line, and stops as
a firmware error does:

```
error: the stack went past its room: it is 8192 bytes
```

It needs no `import memory`, and `stack_size()` is N. `--stack` is a
multiple of 8 and at least 256. It goes with `lm3s6965evb` and
`arduino-uno-q`; `qemu-cortex-m3`, which has no header of its own,
refuses it in one line. Without `--stack` a program is laid out as
before, byte for byte.

On the LM3S6965 a read or a write under the RAM is a bus fault on the
chip, but not on QEMU's model of it, which drops the write, gives the
read anything, and faults only the processor's own push of a frame.
So with `--stack` the board's startup forbids the 256 MB under the RAM
by the processor's memory protection unit (MPU) before anything else
runs, and any access there faults on both (decision 99.8). On the UNO
Q, whose MPU is another, the stop rests on the chip's own bus fault
under the RAM: untried, as the rest of that board is.

A guard at the floor, a region of the memory protection unit that
nothing may touch, was tried first and does not do it: a function
whose frame leaves the guard's bytes unwritten steps over it (decision
99.5).

**The least room.** Without `--stack`, each board's `link.ld` says the
least room the stack must keep (`_stack_least`): 4,096 bytes on
`lm3s6965evb` and `qemu-cortex-m3`, and 8,192 on `arduino-uno-q`, whose
processor saves its float registers too when an interrupt comes. The
deepest of the programs `tools/board.py` runs goes 2,632 bytes. A build
whose variables and pool leave less is refused with one line:

```sh
zeno build --board boards/lm3s6965evb --pool 61440 main.zeno
```

```
zeno: the program's variables and its pool leave the stack less than 4096 bytes on this board: a smaller `--pool`
```

With `--stack` the line names both:

```
zeno: the program's variables, its pool and its stack of 8192 bytes are more than the RAM of this board: a smaller `--pool` or `--stack`
```

and a program too big for the flash says so in one line too: "the
program is 813664 bytes more than the flash of this board holds".
Before 0.38 the first built and the board stopped in silence when the
stack reached the pool, and both said the linker's words and called
them a bug in Zeno.

## In the C

Nothing of this is in a program that does not import `memory`: the
same C, the same LLVM IR and the same flash, byte for byte.

- `library/memory.zeno` calls six built-ins, `program.pool_taken` to
  `program.stack_size`, which only that file may call.
- The C of a program that reads the pool or the text room has the
  piece `ZENO_MEMORY_READINGS`: `zeno_memory_reading(which)`, from the
  pool's top and `ZENO_POOL`, and the most text, counted from then on
  (one compare a text made).
- The C of a program that reads the stack has the piece
  `ZENO_STACK_PIECE`, which says `ZENO_BOARD_READS_STACK` before it
  reads the board's header. A header that reads its stack says
  `ZENO_BOARD_STACK` and gives three functions:
  `zeno_board_stack_start()` (the fill; the runtime calls it first in
  `main`), `zeno_board_stack_most()` and `zeno_board_stack_size()`
  ([`board-build.md`](board-build.md)).
- `--stack N` is not in the C: the compiler is told `-DZENO_STACK_ROOM=N`
  and the linker `--defsym=_zeno_stack=N`. The board's `link.ld` puts
  `.stack` first in the RAM, and its header gives `board_hard_fault`,
  which startup.c's table names weak. The lm3s's startup.c, told
  `ZENO_STACK_ROOM`, makes region 0 of the MPU the memory under the
  RAM, with no access.
- The 13 other languages write `none` for each.

## How it is tested

- `tests/memory.rs`: every reading `none` in `zeno run`, the VM, a C
  build with the collector, JavaScript and Python; with no collector,
  in C and in LLVM IR, `pool_taken()` is the same after a list of a
  size made before and rises after one of a new size, the sizes are
  `--pool`'s and `--text-room`'s, and `text_most()` and the pool are
  what `--memory` reports; with `--owned` the pool taken and no sizes;
  a board left too little stack refused with the one line; and the C
  of a program that does not ask has none of it.
- `tools/board.py` "the stack": on the emulated LM3S6965, built with
  `--stack 16384`, a first life that goes deep, `restart()`, a second
  life that reads only its own depth, and then a recursion that reads
  nothing stopped with the line; then a recursion of large frames (a
  float made into text at its deepest): the depth that just fits runs,
  and each of the twelve past it stops with the line; then a recursion
  of small frames that reads a float at its deepest, with `--stack
  3072`, 24 to 44 deep: each ends as it should or with the line. QEMU
  runs them with `-d guest_errors`, and any read or write where there
  is no memory fails the check.
- `tools/uno-q.py` "stack": on the stand-in for the UNO Q, a program
  built with `--stack 8192` starts with its stack pointer at the end of
  the room and reads its size and depth.
- `tools/board.py` "the page": after 100 callers that make TCP hard,
  `/status`'s own reading of its pool is what the board's RAM says
  through QEMU's monitor, its stack is within its room, and the pool
  is no more than [`page.md`](page.md) argues.

## Things to try

- Read `pool_taken()` before and after a function that makes a list
  of a size the program has not made before, and again after a list of
  a size it has.
- Build `examples/page/` for the LM3S6965 with `--pool 57344`, then
  with `--pool 61440`.
- Write a function that calls itself with no end, build it for the
  LM3S6965 with `--stack 8192` and without, and run both in QEMU.
