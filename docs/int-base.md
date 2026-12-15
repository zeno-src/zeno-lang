# A number from text in another base: `int(text, base = 16)`

Zeno writes a number in hexadecimal and binary (`f"{n:02x}"`,
`f"{n:08b}"`), and from 0.31 it reads one back (decision 92.6):

```zeno
print(int("ff", base = 16))        # 255
print(int("0x1F", base = 16))      # 31
print(int("-0x1F", base = 16))     # -31
print(int("101", base = 2))        # 5
print(int(" 1_000 ", base = 10))   # 1000, as int(" 1_000 ")
```

A console that is typed `poke 0x4000 1F`, a line of an Intel HEX file,
the check at the end of an NMEA sentence (`*4F`) and a MAC address
typed in all need it.

## What it takes

- `base` is given by name, and is 2, 10 or 16: the bases Zeno writes.
  `int("ff", 16)` is refused, with a message that says `base = 16`.
- The text is what `int(text)` takes: blanks round it, a sign, every
  `_` taken out, and then that base's digits, in either case.
- With `base = 16` a `0x` after the sign is taken, with `base = 2` a
  `0b`, in either case, as Zeno's own numbers are written.
- `int(text, base = 10)` is `int(text)`, message and all.
- Anything else is a `ValueError` that names the base: `cannot turn
  "fg" into an int in base 16`. A number past the largest int is one
  too, as it is in base 10.
- A base written out that is not 2, 10 or 16 is refused when the
  program is built. One that only comes when the program runs is a
  `ValueError`: ``the base of `int` is 2, 10 or 16, not 8``.

`int(text)` with no base does what it always did: `int("0x1F")` still
raises. `int.read(text, base = 16)` gives the number or `none` and
raises nothing ([`read.md`](read.md)). `base` is not a word of the language: a program may still have a
variable called `base`.

## In every build

`zeno run`, the VM, C, LLVM and the fifteen target languages read it
the same. The checker turns `int(text, base = 16)` into a call of
`int..base`, a name no program can write, and each runtime has it: the
interpreter and the VM in `builtins.rs`, a piece of `runtime.c` that
only a program with a base gets (`ZENO_INT_BASE`), which LLVM calls too,
and a function of each target's runtime. A firmware build says the
`ValueError` as it says one of `int(text)`.

## How it is tested

- `cargo test`: `a_base_is_given_to_int_by_name` (every message) and
  `a_number_in_a_base_is_read_the_same_in_every_build`.
- `tools/targets.py`: `tools/targets/edge-int-base.zeno` in all fifteen
  languages.
