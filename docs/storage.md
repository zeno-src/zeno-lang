# Bytes that outlast a reset

A board keeps a few bytes when its power goes: in flash, or in an
EEPROM. Settings go there, a count of hours run, the last fault.

```zeno
from board import storage

let kept = storage(7)

kept.write(0, [0xC2, 0x33, 0x40, 0x1F, 0x00, 0x01, 0xAB])
print(kept.read(0, 2))   # [194, 51]
```

The reasons for each choice are in chapter 80 of
[`decisions.md`](decisions.md). The example
[`examples/supply_settings.zeno`](../examples/supply_settings.zeno) is a
console of a power supply that saves its settings, with a checksum, and
loads them again.

## Opening it

`storage(n)` is the board's storage, of which the program uses the
first `n` bytes. It gives a `Storage`.

- A board has one storage. `storage(n)` twice gives the same bytes.
- A byte never written reads 255, as erased flash and a new EEPROM do.
- More bytes than the board keeps, or 0 or fewer, is a `ValueError`:

  ```
  ValueError: this board keeps 65536 bytes, so `storage` opens 1 to that many, and was asked for 70000
  ```

  The simulated board keeps 65,536.

## Using it

| Write | Does |
|---|---|
| `kept.read(at, count)` | `count` bytes from position `at`: a `list[u8]` |
| `kept.write(at, bytes)` | writes a `list[u8]` from position `at` on |
| `kept.erase()` | every byte of it is 255 again |
| `kept.size` | how many bytes it was opened with |

A read or a write that is not wholly inside is an `IndexError`, as an
index outside a list is:

```
IndexError: 4 bytes at position 6 are not all inside the storage, which has 8 bytes: 0 to 7
IndexError: 1 byte at position 8 is not inside the storage, which has 8 bytes: 0 to 7
IndexError: a count of bytes is 0 or more, and this one is -1
```

`write` reads first and writes only the bytes that differ. A cell of
flash or an EEPROM lasts a counted number of writes, and saving
settings that did not change costs none. `erase()` is writes of 255,
and the same holds: only the bytes that are not 255 already are
written.

A storage has no checksum, no wear levelling, and no promise about
power lost in the middle of a write. The module `keep` adds the first
and the last: a record saved so that a cut at any byte leaves the old
one or the new ([`keep.md`](keep.md)). The module `journal` keeps the
newest records of one size in a ring, so that a cut loses only the
oldest ([`journal.md`](journal.md)).

## On a computer

The simulated board keeps the bytes for the run, all 255 at the start.
It prints a line for each run of bytes a write changes, and one for an
erase that changed something, as it does for a pin that changes:

```
storage 2 = 01 02 03
storage 0 to 7 erased
```

With a bench ([`bench.md`](bench.md)) it prints none.

To keep the bytes from one run to the next, name a file in the
environment:

```sh
ZENO_STORAGE=supply.bin zeno run examples/supply_settings.zeno
ZENO_STORAGE=supply.bin ./supply_settings
```

- The file is the storage's bytes, raw, from position 0. A file that
  is not there is all 255, and is made at the first write. A shorter
  one is 255 past its end. Bytes past what the program opened are
  left as they are.
- A write goes to the file at once, at its position, so a program that
  is stopped has kept what a chip would have kept.
- A file that cannot be read or written is a `FileError`, at
  `storage(n)` or at the write.
- The environment, not an option of `zeno run`: a built program has no
  options of Zeno's, and there should be one way. Nothing is written
  anywhere unless it is asked for.

`zeno build --minimal` and the playground keep the bytes for the run
only: they never read `ZENO_STORAGE`.

## On a board

A compiled program with storage calls two more functions of the board
layer ([`board.md`](board.md)), and needs `ZENO_STORAGE_BYTES`, the
number of bytes the board keeps:

```c
#define ZENO_STORAGE_BYTES 256
static void zeno_board_storage_read(size_t at, uint8_t *bytes, size_t count);
static void zeno_board_storage_write(size_t at, const uint8_t *bytes, size_t count);
```

What `write` was given must read back the same. Erasing a page first,
where the chip needs it, is the header's business.

Only a program with storage calls them, so a header written without
them still builds every program that has none. A program with storage
over a header without `ZENO_STORAGE_BYTES` stops at the build, with this
one error and none of the C compiler's after it:

```
#error "this program keeps bytes with `storage`, and the board's header does not say how many it keeps: #define ZENO_STORAGE_BYTES and write zeno_board_storage_read and zeno_board_storage_write (docs/storage.md)"
```

`boards/lm3s6965evb/board.h` keeps 256 bytes in memory, since QEMU
does not emulate that chip's flash controller. They outlast a restart,
and not the power: they sit in a part of the RAM that `startup.c` does
not clear (`.kept` in `link.ld`), with a mark beside them that says
they were begun, so the second life of a program that called
`restart()` reads what the first wrote (new in 0.27; decision 87.3).
`boards/qemu-cortex-m3` keeps 1,024 in memory, which do not outlast a
reset.

With ST's HAL, on a chip that has an EEPROM emulated in flash or a real
one on I2C, they could be (a sketch, not tried on hardware):

```c
#define ZENO_STORAGE_BYTES 256
#define ZENO_EEPROM_ADDRESS 0xA0
extern I2C_HandleTypeDef hi2c1;

static void zeno_board_storage_read(size_t at, uint8_t *bytes, size_t count) {
    HAL_I2C_Mem_Read(&hi2c1, ZENO_EEPROM_ADDRESS, (uint16_t)at,
                     I2C_MEMADD_SIZE_8BIT, bytes, (uint16_t)count, HAL_MAX_DELAY);
}
static void zeno_board_storage_write(size_t at, const uint8_t *bytes, size_t count) {
    /* An EEPROM of this kind writes at most a page of 8 bytes at a time,
       and needs a few milliseconds after each. */
    while (count > 0) {
        size_t piece = 8 - (at % 8);
        if (piece > count) piece = count;
        HAL_I2C_Mem_Write(&hi2c1, ZENO_EEPROM_ADDRESS, (uint16_t)at,
                          I2C_MEMADD_SIZE_8BIT, (uint8_t *)bytes, (uint16_t)piece,
                          HAL_MAX_DELAY);
        HAL_Delay(5);
        at += piece;
        bytes += piece;
        count -= piece;
    }
}
```

The test `the_storage_of_a_board_of_its_own` builds a program over a
header of its own, and
`the_settings_are_saved_and_loaded_on_the_emulated_board` runs the
example on the lm3s6965 under QEMU.

## Not yet

More than one area of storage; wear levelling. A promise about power
lost in the middle of a save is the module `keep` ([`keep.md`](keep.md)),
and for a ring of the newest records the module `journal`
([`journal.md`](journal.md)).
