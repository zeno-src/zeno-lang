# Part AW: a float as its bits

Written on 2026-12-21, after the code was read. Version 0.59.0,
decisions chapter 120, branch `next-0.59.0` on top of `next-0.58.0`.

**Why this part, and why now.** A meter on a Modbus line, a CAN
signal, a sensor's calibration in flash and a frame of almost any
modern instrument carry a number as the four bytes of an IEEE 754
single, or the eight of a double. Zeno can read those bytes, but it
cannot make a number of them: no function gives the bits of an `f32`
or a `float`, and none gives the number that bits are. A packed class
refuses a float field, and its message says "keep its bits in a
`u32`", bits that no program can then turn into the number. A
firmware program that talks to a power meter has no way out but
`inline c`. Of the rows left in [`missing.md`](missing.md) and the
"left for later" of [`packed.md`](packed.md), this is the one an
ordinary driver meets first, and it needs no board, no new word and
no change of what any program means today.

## Settled

1. **Four functions, each named after its type**: `f32.bits(x)` gives
   a `u32`, `f32.from_bits(n)` an `f32`, `float.bits(x)` a `u64`,
   `float.from_bits(n)` a `float`.
   *Why after the type, as `u8.wrap`, `int.read` and `str.from_bytes`:*
   the width is the whole point, and `x.bits()` on a written `1.5`
   would not say which. `bits` and `from_bits` are Rust's names without
   `to_`, and pair with `from_bytes`. No word is reserved: a program's
   own `bits` is not touched.
2. **The argument is exactly the type.** `f32.bits` of a `float` is
   refused, with `f32.bits(f32(x))` in the message; `f32.from_bits` of
   an `int` is refused, with `u32(n)`. A number written out is checked
   to fit, as anywhere.
   *Why:* rounding a double to a single, or dropping the bits above
   32, is a step a reader should see, and here it would be silent.
3. **A NaN's bits are the one quiet NaN**: `0x7fc00000` and
   `0x7ff8000000000000`. `from_bits` of any NaN pattern gives a NaN.
   *Why:* JavaScript, Lua and PHP do not keep a NaN's sign or payload,
   so the only answer that is the same in every engine and target is
   one NaN. Every other pattern, `-0.0`, the infinities and the
   numbers below the normal ones included, goes there and back exact.
4. **They raise nothing**, so they ask no `raises` and are the same in
   a firmware build, with no collector and with `--minimal`.
5. **Each runtime does it natively**: Rust `to_bits`, C `memcpy`, LLVM
   `bitcast`, Java `floatToRawIntBits`, Go `math.Float32bits`, Python
   and Ruby and PHP and Lua through pack, JavaScript through a
   `DataView`. *Why not in Zeno over `math`:* taking a float apart with
   `log2` and divisions is slow, wrong at the edges, and pays the soft
   float on a board.
6. **A packed class holds an `f32` (32 bits) and a `float` (64)**,
   made with the four functions in the code the class is given, so no
   engine learns more than the functions. A float field lies wherever
   a `u32` or `u64` could, and may have a default written out.
   *Why:* this is what the four functions are for, and the message
   that refused a float already promised it.
7. **Known before the program runs**: `const ONE = f32.bits(1.0)` is a
   number, worked out when the program is checked.
8. **Kept as a value** (`let f = f32.bits`) they are what `int.read`
   is: `zeno run` calls them, a build says it cannot (113.6).

## Tests

- `tools/targets/edge-bits.zeno` in every engine, build and language
  that is installed: zero, `-0.0`, one, the smallest number, the
  largest, infinities, a NaN, and a round trip of each.
- Checker tests: each refusal, the const, the packed field.
- A packed class with an `f32` and a `float` in both orders, `bytes()`,
  `from_bytes`, `number()`, `from_number`, in every engine.
- An example: a power meter's registers, read as floats.

## Left for later

An `f16`; a NaN's payload; `bits` of a quantity (`f32.bits(x / 1 V)`
does it); an enum as a field of a packed class.
