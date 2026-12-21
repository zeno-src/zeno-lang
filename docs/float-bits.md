# A float as its bits

*New in 0.59.0 (decisions chapter 120).*

A meter on a Modbus line, a CAN signal and a calibration kept in flash
carry a number as the four bytes of an IEEE 754 single, or the eight of
a double. Four functions turn a float into those bits and back:

```zeno
let x = f32(229.8)
let n = f32.bits(x)                   # a u32
print(f"{n:08x}")                     # 4365cccd
print(f32.from_bits(0x4365cccd))      # 229.8

let d = float.bits(0.1)               # a u64
print(d)                              # 4591870180066957722
print(float.from_bits(d) == 0.1)      # true
```

```
4365cccd
229.8
4591870180066957722
true
```

| | gives |
|---|---|
| `f32.bits(x)` | the 32 bits of an `f32`, as a `u32` |
| `f32.from_bits(n)` | the `f32` a `u32`'s bits are |
| `float.bits(x)` | the 64 bits of a `float`, as a `u64` |
| `float.from_bits(n)` | the `float` a `u64`'s bits are |

Each takes exactly its type. `f32.bits` of a `float` is refused, and so
is `f32.from_bits` of an `int`: rounding a double to a single, or
dropping the bits above 32, is a step the program writes,
`f32.bits(f32(x))` or `f32.from_bits(u32(n))`. A number written out is
made the type when it fits.

Every pattern of bits is a number and every number has bits, so the
four raise nothing, in every build and on a board. They copy bits: a
board with no float unit links no soft-float routine for them. `const
ONE = f32.bits(1.0)` is worked out when the program is checked.

## A NaN

Every NaN's bits are the one quiet NaN, `0x7fc00000` for an `f32` and
`0x7ff8000000000000` for a `float`, and `from_bits` of any NaN pattern
is a NaN. JavaScript, Lua and PHP keep no NaN's sign or payload, so
this is the one answer every engine and target can give. Every other
pattern, `-0.0`, the infinities and the smallest numbers included, goes
there and back exact.

## In a packed class

A [packed class](packed.md) holds an `f32` as 32 bits and a `float` as
64, in its own order, like a `u32` and a `u64`:

```zeno
packed class Readings high first {     # "ABCD" on a meter's data sheet
    volts: f32
    amps: f32
}

let now = Readings.from_bytes([0x43, 0x65, 0xCC, 0xCD, 0x40, 0x8B, 0x33, 0x33])
if now is not none {
    print(now.volts, now.amps)         # 229.8 4.35
}
```

A meter that sends a float's low word first ("CDAB") is read as its two
words, and put back together:

```zeno
packed class Swapped high first {
    low: u16
    high: u16
}

function unswapped(words: Swapped) -> f32 {
    return f32.from_bits(u32.wrap(words.high << 16 | words.low))
}
```

`examples/power_meter` reads a meter's whole reply this way, checks its
CRC, and keeps a calibration as two doubles.

## Left for later

An `f16`; a NaN's payload; an enum as a field of a packed class.
