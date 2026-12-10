# A FAT16 volume: `examples/fat/`

[`examples/fat/`](../examples/fat/) reads and writes the files of a
FAT16 volume: the first folder listed, a file read along its chain of
clusters, a new file made and added to. It is the volume of an SD card
on the LM3S6965 board, and of an image file on a computer, with the
same `fat.zeno` under both.

```text
zeno run examples/fat/image.zeno card.img    # an image file, on a computer
zeno run examples/fat/main.zeno              # the SD card of the board
zeno test examples/fat                       # a disk held in memory
python3 tools/board.py --only examples/fat --board lm3s6965evb
```

An image to try `image.zeno` on, on Linux with dosfstools and mtools:

```text
mkfs.vfat -F 16 -s 1 -C card.img 4096
mcopy -i card.img README.TXT ::
zeno run examples/fat/image.zeno card.img
fsck.vfat -n card.img
```

It prints the clusters and the files of the first folder, README.TXT's
text, and adds 40 lines to LOG.CSV (made where there is none). fsck
finds nothing wrong after it, and mtools reads LOG.CSV back.

## The files

| file | what it is |
|---|---|
| `fat.zeno` | the volume, over `interface Disk`: `mount`, `files_of`, `find`, `read`, `make`, `add` |
| `main.zeno` | the SD card of the board as a `Disk`, through the driver of [`examples/card/`](../examples/card/) (`needs card in "../card"`) |
| `image.zeno` | an image file as a `Disk`, read whole and written back by `finish` |
| `tests.zeno` | a `MemoryDisk` (a dict of the blocks written) and a `format`, and the tests over them |

## The disk is an interface

```zeno
interface Disk {
    function read(self, block: int) -> list[u8] or none
    function write(self, block: int, bytes: list[u8]) -> bool
    function finish(self) -> bool
}
```

The volume knows only blocks of 512 bytes. So a card, an image file and
a dict are each a `Disk`, and `fat.zeno` is the same for all three; the
tests run it with no card and no file.

`mount(disk: take Disk)` takes its disk: the `Volume` it gives back
holds the disk from then on, and nothing else uses it. Two owners of one
card could each believe they know what a block holds. With no collector
that is also what lets the volume keep it: a parameter that only looks
could not be put in a field.

`find` gives a new `File`, made from the fields of the one it found,
not the one in the list `files_of` made: that list is gone when `find`
ends, and with no collector a look at one of its items cannot be
returned. A `File` is four plain values, so the copy costs nothing worth
saying, and the message for `return file` says to write it.

## What it uses

- `X.from_bytes(sector, at = n)` reads the boot sector's fields, and one
  directory entry of sixteen from the middle of its sector, with no
  slice ([`packed.md`](packed.md)).
- `xs.put(at, ys)` writes an entry into its sector, the bytes of a line
  into a block, a name into a fixed list of a packed object, and a
  sector of the table into the one the volume holds
  ([`library.md`](library.md)).
- `entry.bytes()`, `str.from_bytes`, `text.bytes()` for names and
  lines.

## What is checked

`tools/board.py` makes a FAT16 image itself, in Python (no program of
the machine is needed): the layout of `mkfs.vfat -F 16 -s 1` for 4 MB,
with README.TXT on it. It runs `main.zeno` on QEMU with the image as
the SD card and holds what it prints; then it reads the image back and
holds that both tables are the same, every chain ends, README.TXT is
as it was, and LOG.CSV is the 40 lines. Where the machine has
`fsck.vfat`, it must find nothing; where it has not, the check says so
and still passes. On QEMU 10.2.1, whose card gives no data after CMD17,
the check is left out, with the reason ([`logger.md`](logger.md)).

## Not here

One folder only, short names (8.3) only, no long names, no
subfolders, no deleting; FAT12 and FAT32 are refused by `mount`. Each
is more of the same, and none was in the way of the logger's files.
It has run on QEMU and on a computer, never on a card in a chip.
