# The module `hash`: CRC-32 and SHA-256

`hash` works out the sums that tell whether bytes are the ones that
were meant. A CRC-32 finds a byte spoiled on the way; a SHA-256 also
finds a change somebody made on purpose. It is written in Zeno, as
`order` and `random` are ([`library-in-zeno.md`](library-in-zeno.md)),
so it runs the same in `zeno run`, in every build, on a board and in
every target language.

```zeno
import hash

let bytes = "abc".bytes()
print(hash.hex(hash.sha256(bytes)))
print(f"{hash.crc32(bytes):08x}")

# The same sums, of bytes that come in pieces.
let sum = hash.sha256_begin()
var crc: u32 = 0
for piece in [bytes.slice(0, 1), bytes.slice(1, 3)] {
    sum.add(piece)
    crc = hash.crc32(piece, so_far=crc)
}
print(hash.hex(sum.so_far()), f"{crc:08x}")
```

```
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
352441c2
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad 352441c2
```

| Name | What it gives |
|---|---|
| `hash.crc32(bytes)` | the CRC-32 of the bytes, a `u32`: the one of zip, PNG and Ethernet |
| `hash.crc32(bytes, so_far=crc)` | the CRC-32 of the bytes that gave `crc`, and these after them |
| `hash.sha256(bytes)` | the SHA-256 of the bytes: a `list[u8]` of 32 |
| `hash.sha256_begin()` | a `hash.Sha256` with nothing added yet |
| `sum.add(bytes)` | adds the bytes after the ones added before |
| `sum.so_far()` | the SHA-256 of all the bytes added so far: a `list[u8]` of 32 |
| `hash.hex(bytes)` | the bytes as text, two hex digits a byte: `[0xde, 0xad]` is `"dead"` |

`bytes` is a `list[u8]` or a list of a fixed length (`list[u8, 64]`).
Each function reads it where it is, and keeps none of it.

## `so_far()`, and no `done()`

`so_far()` works the SHA-256 out on a copy of what the sum holds, so
more bytes may be added after it, and it may be asked again: each
time it is the SHA-256 of everything added up to then, as Python's
`digest()` is. So a sum has no "done" state, a sum that is done cannot
be added to by mistake, and nothing in `hash` raises: no function of
it asks for `raises` in a build.

## Bytes in a table

A table (`const image: table[u8] from "image.bin"`) cannot be given to
a function written in Zeno yet: the function's parameter is a list,
which it might change, and nobody may change a table. So the bytes of
a table are added in pieces, each a slice of it, which is a list of
its own:

```zeno
let sum = hash.sha256_begin()
for at in range(0, len(image), 256) {
    sum.add(image.slice(at, min(at + 256, len(image))))
}
```

That is how an update arrives anyway, a piece at a time. A piece of
256 bytes is made and freed for each step; the pool holds one at a
time. [`image.md`](image.md) is a whole program that does it.

## On a board

With no collector `hash` takes nothing from the pool that it does not
give back: a sum is the object `sha256_begin()` makes (eight words, the
tail of up to 64 bytes and the 64 words of a block), and `so_far()`
makes the 32 bytes it gives. The CRC-32 takes each byte in two steps of
a table of 16 numbers, 128 bytes of flash (a `table[u32]` keeps 8
bytes an item), where a table of 256 would take 2,048 and be a little
faster.

The decisions are chapter 105 of [`decisions.md`](decisions.md).
