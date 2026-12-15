# A number from text, or none: `int.read` and `float.read`

`int(text)` and `float(text)` raise a `ValueError` when the text is not
a number, and a program that only wants to know asks for `raises
ValueError` or writes a `try` round each. From 0.52 (decision 113) it
can ask for the number or `none`:

```zeno
print(int.read("42"))                  # 42
print(int.read(" -7 "))                # -7
print(int.read("4x"))                  # none
print(int.read("ff", base = 16))       # 255
print(int.read("0b101", base = 2))     # 5
print(float.read("2.5e1"))             # 25.0
print(float.read("nine"))              # none

let gain = int.read(words[1])
if gain is none {
    print("not a number")
} else {
    set_gain(gain)
}
```

A console's line, a setting kept as text and a field of a file are
read this way: [`examples/wave/`](../examples/wave/) reads a gain so.

## What it takes

- `int.read(text)` is a number where `int(text)` gives one, the same
  number, and `none` where `int(text)` raises a `ValueError`. A number
  past the largest int is `none` too.
- `int.read(text, base = 16)` is the same for `int(text, base = 16)`
  ([`int-base.md`](int-base.md)): `base` by name, 2, 10 or 16, a `0x`
  or `0b` taken after the sign.
- A base written out that is not 2, 10 or 16 is refused when the
  program is built. One that only comes when the program runs, and is
  not one of them, gives `none`.
- `float.read(text)` is a number where `float(text)` gives one, and
  `none` where it raises: `nan`, `inf` and `-inf` are numbers, as for
  `float(text)`.
- Each gives `int or none` (`float or none`), which is used as any
  value that may be `none` is ([`enums-and-none.md`](enums-and-none.md)).
- Neither raises anything, so a function that uses one asks for no
  `raises`, in a firmware build too.

`read` is a name after `int.` and `float.` alone: it is not a word of
the language, and a program may still have a function called `read`.
`u16.read` and the other sized numbers' are not there: `u16(n)` after
`int.read` does it.

## In every build

`zeno run`, the VM, C, LLVM and the fifteen target languages read the
same text the same way. The checker turns `int.read` into a call of
`int..read` and `float.read` into one of `float..read`, names no
program can write, and each runtime has them: the interpreter and the
VM in `builtins.rs`, two pieces of `runtime.c` that only a program that
reads a number this way gets (`ZENO_INT_READ`, which reads a base with
`ZENO_INT_BASE`, and `ZENO_FLOAT_READ`), which LLVM calls too, and a
function of each target's runtime beside its `int( )` and `float( )`,
which now share their reading with it.

## How it is tested

- `cargo test`: `int_read_takes_its_base_by_name` (every message) and
  `a_number_read_or_none_is_the_same_in_every_build` (C, firmware,
  no collector, minimal and LLVM against `zeno run` and the VM).
- `tools/targets.py`: `tools/targets/edge-read.zeno` in all fifteen
  languages.
