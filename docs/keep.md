# The module `keep`: settings that outlast a power cut in a save

A board's storage keeps its bytes when the power goes
([`storage.md`](storage.md)). But a write of twenty bytes takes time,
and the power may go after the seventh: what is left is half the old
settings and half the new, and nothing in the bytes says so. `keep`
saves a record so that a cut at any byte leaves the settings before
the save or the ones after it, never a mix.

```zeno
import keep
from board import storage

packed class Settings low first {
    target_mV: u16
    limit_mA: u16
    address: u8
}

let memory = storage(keep.room(Settings.size))

var settings = Settings(target_mV = 12000, limit_mA = 8000, address = 1)
let saved = keep.load(memory, Settings.size)
if saved is not none {
    let read = Settings.from_bytes(saved)
    if read is not none {
        settings = read
    }
}
settings.target_mV = 13250
print(keep.save(memory, settings.bytes()), keep.turn(memory, Settings.size), keep.room(Settings.size))
```

Run twice with `ZENO_STORAGE=supply.bin`, so that the storage lasts
from one run to the next ([`storage.md`](storage.md)):

```
storage 0 = 01 00 00 00 ee be ac be c2 33 40 1f 01
true 1 26
storage 13 = 02 00 00 00 2b 82 21 87 c2 33 40 1f 01
true 2 26
```

The second run found the first one's settings, and saved into the
other place, at byte 13.

It is written in Zeno over `hash.crc32`, as `hash` itself is
([`library-in-zeno.md`](library-in-zeno.md)), so it runs the same in
`zeno run`, with the bench, and on every board with a storage. The
reasons for each choice are in chapter 109 of
[`decisions.md`](decisions.md).

| Name | What it does |
|---|---|
| `keep.room(size)` | the bytes of storage a record of `size` bytes takes: two places |
| `keep.load(memory, size)` | the bytes of the newest good record, a `list[u8]`, or none |
| `keep.save(memory, record)` | saves the bytes, reads them back: true when they are good |
| `keep.turn(memory, size)` | how many saves there have been, a `u32`, or none before the first |

Each also takes `at = n`, where the two places begin, so that one
storage keeps several records side by side:

```zeno
let memory = storage(keep.room(Settings.size) + keep.room(4))
keep.save(memory, settings.bytes())
keep.save(memory, [0, 0, 0, 0], at = keep.room(Settings.size))
```

`keep` works over bytes, so it takes any record: a packed class's
`bytes()`, a text's `bytes()`, the bytes of a JSON. Only the size of
the record must be the same at the load as at the save.

## Two places and a turn

The record is kept twice over, one place after the other. Each place
is a head of eight bytes and the record:

| Bytes | What |
|---|---|
| 0 to 3 | the turn: 1 at the first save, one more at each, low byte first |
| 4 to 7 | a CRC-32 of the record's size, the turn and the record |
| 8 on | the record |

A place is good when its CRC-32 is right. A load takes the good place
with the later turn. A save writes the other place, the one that does
NOT hold the newest good record, with the next turn: the newest good
record is never touched while the new one is written. So:

- A cut before the save's last byte leaves its place spoiled, and the
  load takes the other one: the settings before the save.
- A cut after it leaves both good, and the load takes the later turn:
  the new settings.
- A storage never written (255s), one of zeros, and a record of
  another size are no good place, and `load` gives none: the program
  starts with its first settings.

Turns go round after 4,294,967,295 saves: the later of two turns is
the one less than half the circle ahead, so the save after turn
0xFFFFFFFF is turn 0, and it is the newer.

`save` reads its place back and gives whether it is the good record
just written. A false is a storage that did not take the bytes: a
worn cell, a chip that is not there. The old record is still there.

## Wear

A cell of flash or an EEPROM lasts a counted number of writes. Each
save writes one of the two places, so each place takes half the saves;
and `storage.write` writes only the bytes that differ. `keep.turn` is
the count of saves, for a program that wants to say how worn its
storage is. Spreading saves over more than two places is not in
`keep` ([`missing.md`](missing.md)). For the newest records of a log,
each kept, the module `journal` writes a ring of slots of the same
shape as keep's places ([`journal.md`](journal.md)).

## A storage too small

A storage smaller than `keep.room(size)` (with `at`, smaller than
`at + keep.room(size)`) stops at the first read past its end with the
storage's own error:

```
error: uncaught IndexError: 11 bytes at position 11 are not all inside the storage, which has 20 bytes: 0 to 19
```

## On a board

`import keep` takes `hash.crc32` with it, and with no collector gives
back to the pool all it takes: a save makes the eight bytes of its head
and the place it reads back. On the LM3S6965 board the storage lasts
through `restart()` and not through the power; `python3 tools/board.py
--only examples/saved` saves, restarts the board and loads.

[`examples/saved/`](../examples/saved/) is a bench supply's settings
kept this way. Its `tests.zeno` cuts the power after every byte of a
save, spoils both places, fills the storage with zeros and with 255s,
gives a record of another size, starts the turn at 0xFFFFFFFE, and
keeps two records side by side.

## Things to try

1. Save the settings, change a byte of the newer place by hand with
   `memory.write`, and load. Which settings come back? Then change a
   byte of the other place too.
2. Keep a count of hours run beside the settings, with `at`, and save
   it once a minute. How many years would a cell of 100,000 writes
   last?
3. Make a record of a text: `keep.save(memory, name.bytes())`. What
   happens when the name is saved again a letter longer?
