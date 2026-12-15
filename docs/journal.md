# The module `journal`: the newest records, kept through a power cut

A board that logs its faults wants the last few of them after the
power comes back: which came first, and when. `keep`
([`keep.md`](keep.md)) keeps ONE record so that a cut at any byte
leaves the old one or the new. `journal` keeps the newest records of
one size in a ring of slots in a storage ([`storage.md`](storage.md)):
each `add` writes over the oldest, and a cut in the middle of an `add`
loses that oldest record and nothing else.

```zeno
import journal
from board import storage

packed class Fault low first {
    at: u32
    code: u16
}

let memory = storage(journal.room(Fault.size, 4))
let log = journal.open(memory, Fault.size, 4)
print(log.held, log.turn())
print(log.add(Fault(at=1765000000, code=3).bytes()))
print(log.add(Fault(at=1765000300, code=7).bytes()))
for bytes in log.last(4) {
    let fault = Fault.from_bytes(bytes)
    if fault is not none {
        print(fault.at, fault.code)
    }
}
print(log.held, log.turn(), journal.room(Fault.size, 4))
```

```
0 none
storage 0 = 01 00 00 00 0b 35 e3 e9 40 c3 33 69 03 00
true
storage 14 = 02 00 00 00 51 52 f6 a4 6c c4 33 69 07 00
true
1765000000 3
1765000300 7
2 2 56
```

Run it three times with `ZENO_STORAGE=faults.bin`, so that the
storage lasts from one run to the next: the third run opens a full
ring of four, writes over the two oldest, and reads back the newest
four, the oldest of them first, after six adds in all (`4 6 56`).

It is written in Zeno over `hash.crc32`, as `keep` is
([`library-in-zeno.md`](library-in-zeno.md)), so it runs the same in
`zeno run`, with the bench, and on every board with a storage. A
program built for another language (`--target`) has no `board`, so no
storage. The reasons for each choice are in chapter 112 of
[`decisions.md`](decisions.md).

| Name | What it does |
|---|---|
| `journal.room(size, slots)` | the bytes of storage a journal of `slots` records of `size` bytes takes |
| `journal.open(memory, size, slots)` | reads every slot once: the journal, a `journal.Journal` |
| `log.add(record)` | writes the record over the oldest, reads it back: true when it is good |
| `log.read(back=0)` | the newest record, or the one `back` slots before it, or none |
| `log.last(count)` | the good records among the newest `count` slots, the oldest first |
| `log.held` | how many slots hold a good record |
| `log.turn()` | how many records have been added, a `u32`, or none before the first |

`open` also takes `at = n`, where the slots begin, so that one storage
keeps a journal beside other records:

```zeno
let memory = storage(keep.room(Settings.size) + journal.room(Fault.size, 8))
let log = journal.open(memory, Fault.size, 8, at=keep.room(Settings.size))
```

`journal` works over bytes, so it takes any record of one size: a
packed class's `bytes()`, a text's `bytes()` of a fixed length. The
size is given to `open`, since an empty storage has no record to learn
it from.

## Slots and turns

Each slot is a place of `keep`, byte for byte: a head of eight bytes
and the record.

| Bytes | What |
|---|---|
| 0 to 3 | the turn: 1 at the first `add`, one more at each, low byte first |
| 4 to 7 | a CRC-32 of the record's size, the turn and the record |
| 8 on | the record |

A slot is good when its CRC-32 is right. `open` reads every slot once,
counts the good ones (`held`), and takes the newest: the good slot with
the latest turn. Turns go round after 4,294,967,295 adds, as keep's
do: the later of two turns is the one less than half the circle ahead,
so the add after turn 0xFFFFFFFF is turn 0, and it is the newer. Of two
slots with the same turn, which only a hand can write, the first is the
newest.

`add` writes the slot after the newest one (slot 0 when no slot is
good) with the next turn, then reads it back. That slot holds the
oldest record of a full ring.

- A cut before the add's last byte leaves that slot not good. The
  journal opens with one record fewer and the same newest, and the next
  `add` writes the same slot again.
- A cut after it leaves the new record whole, and it is the newest.
- A storage never written (255s), one of zeros, and the records of
  another size are no good slot: the journal opens empty, `held` 0 and
  `turn()` none.

`add` gives false when the slot does not read back as the good record
just written: a worn cell, a chip that is not there. Then nothing of
the journal changes (not even `held`, which counts what `open` and the
adds that worked found), and the next `add` writes the same slot.
Going on to the slot after a worn one is not in `journal`
([`missing.md`](missing.md)).

`read(back)` is the slot `back` places before the newest in the ring,
whatever its turn: none when `back` is below 0 or not below `slots`, or
when that slot is not good. `last(count)` takes the `count` slots up to
the newest and gives the good ones among them, the oldest first; a
count above `slots` is `slots`, and one below 1 gives none.

## The room, and the LM3S6965 board

`journal.room(size, slots)` is `slots * (8 + size)`. The LM3S6965
board keeps 256 bytes of storage: at most ten records of 16 bytes
(240 bytes), or six of 32. A board with a bigger storage takes more
slots; `open` reads each of them once, a CRC-32 of each.

## Mistakes that stop the program

These stop with a list's or the storage's own `IndexError`, said at
the line of `library/journal.zeno`, and never ask a `raises` of the
program:

- `open` with a room the storage does not have, from `at`: the first
  read past the storage's end.

  ```
  error: uncaught IndexError: 12 bytes at position 25 are not all inside the storage, which has 36 bytes: 0 to 35
  ```

- `open` with no slot, or a size below 0: "a count of bytes is 0 or
  more".
- `add` of a record shorter than the journal's size, at a slice ("slice
  0 to 4 is out of range for a list of length 3"), or longer, at a put
  ("put 0 to 5 is out of range for a list of length 4").

## A file of the program's own

A program with a `journal.zeno` of its own imports that one, as it
would its own `keep.zeno` or `date.zeno`: the library's part is only
read for a program that has no such file. So no program that ran
before 0.51.0 does anything else now.

## On a board

`import journal` takes `hash.crc32` with it, and with no collector
gives back to the pool all it takes. A journal is an object: in a task
function it is a `let` at the top of the file, and the task adds to it
between its waits. On the LM3S6965 board the storage lasts through
`restart()` and not through the power.

[`examples/charger/`](../examples/charger/) keeps each change of the
charger's state in a journal of four slots. Its first life charges,
keeps the six changes and restarts the board; its second reads the
newest four back. `python3 tools/board.py --only examples/charger` runs
both lives on QEMU.

## Things to try

1. Add five records to a journal of three slots, change a byte of the
   newest slot by hand with `memory.write`, and open it again. What
   are `held`, `turn()` and `read()` now?
2. Keep a fault journal of eight slots beside the settings of `keep`,
   with `at`. How much of the LM3S6965 board's 256 bytes is left?
3. Write the slots of a journal by hand with turns 0xFFFFFFFE,
   0xFFFFFFFF, 0 and 1, and open it. Which is the newest?
