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
stack: at most 712 of 30784 bytes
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
| `memory.stack_size()` | the stack's room: from the top of the RAM down to the end of the variables, the pool and what C's `malloc` took | as `stack_most` |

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
stack. `stack_most()` against `stack_size()` says what a larger pool
would cost: what the stack never used is what the pool may take.

`examples/page/` answers `GET /status` with its four, and its page
shows them under the readings: after ten callers that make TCP hard,
"Memory: 12,336 of 32,768 bytes; stack 1,600 of 30,784".

## The stack on a board

**How it is read.** In a program that reads its stack, the board,
before the program's first line, fills the room between the floor and
the stack pointer with a pattern (a word of `0x5A5A5A5A`), and
`stack_most()` looks from the floor up for the first word that is not
the pattern. The floor is where C's `malloc` ends (`_sbrk(0)`), not
the end of the variables: a program with `import c` may have `malloc`ed
above them. The fill is a loop over words that the C compiler cannot
make into a call to `memset`, which would write below its own stack
pointer. A start after `restart()` fills the room again, so the second
life reads its own depth and not the first's (QEMU keeps the RAM over
a restart; `tools/board.py` checks it).

The look goes through all the room never used, every time: its cost
is the room the stack never reached, not the depth. Ask it once in a
while, not in a loop that is timed.

**What stops a stack that goes too deep.** Below the stack are the
variables and the pool, and without a guard a stack that goes past its
room writes over them in silence. In a program that reads its stack:

- **`lm3s6965evb`**: the processor's memory protection unit guards the
  floor. One region of 32 bytes at the floor, which nothing may read or
  write, and the rest of the memory as it always is; the push that
  reaches it is a fault, and the board's own handler puts the stack
  pointer back at the top of the RAM, says one line, and stops as a
  firmware error does:

  ```
  error: the stack went past its room: it is 30784 bytes
  ```

  A recursion with no end, which reads nothing and calls nothing, is
  stopped there. When C's `malloc` grows into the guard (a program with
  `import c` that takes memory after its start), the handler moves the
  guard to the new floor and the program goes on.
- **`arduino-uno-q`**: the board looks at a word 32 bytes above the
  floor each time the program reads the clock (every `sleep`,
  `time.now()`, task's pause) and at each reading; when it is no longer
  the pattern, the same line and the same stop. A recursion that never
  reads the clock is not caught there. Its processor has a protection
  unit of another kind, which nothing here can try.

**The least room.** Each board's `link.ld` says the least room the
stack must keep (`_stack_least`): 4,096 bytes on `lm3s6965evb` and
`qemu-cortex-m3`, and 8,192 on `arduino-uno-q`, whose processor saves
its float registers too when an interrupt comes. The deepest of the
programs `tools/board.py` runs goes 2,632 bytes. A build whose
variables and pool leave less is refused with one line:

```sh
zeno build --board boards/lm3s6965evb --pool 61440 main.zeno
```

```
zeno: the program's variables and its pool leave the stack less than 4096 bytes on this board: a smaller `--pool`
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
  `zeno_board_stack_start()` (the fill, and the guard; the runtime
  calls it first in `main`), `zeno_board_stack_most()` and
  `zeno_board_stack_size()` ([`board-build.md`](board-build.md)).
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
- `tools/board.py` "the stack": on the emulated LM3S6965 a first life
  that goes deep, `restart()`, a second life that reads only its own
  depth, and then a recursion that reads nothing stopped with the line.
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
  LM3S6965 with `import memory` and without, and run both in QEMU.
