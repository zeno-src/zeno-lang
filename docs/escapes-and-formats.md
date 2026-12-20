# What is written in a text: escapes and formats

What is written inside the quotes of a text is read before the program
runs: each escape after a backslash, and in an f-string the format after
the `:` of each `{value:format}`. A mistake in either is said by `zeno
check`, the editor and every build at the same time, and never by a
running program at the line, which may be the line of a fault that
seldom comes. The reasons are in chapter 118 of
[`decisions.md`](decisions.md).

## Escapes

| Escape | Means |
|---|---|
| `\n` | a line end |
| `\t` | a tab |
| `\r` | a carriage return |
| `\"`, `\'` | a quote |
| `\\` | a backslash |
| `\x1A` | the character 0x1A, by its number: two hex digits, `01` to `7F` |
| `\u{E9}` | the character U+00E9, `é`: one to six hex digits in braces |

```zeno
const END_OF_TEXT = "\x1A"
const RESET = "\x1B[0m"
print("caf\u{E9} \u{1F600}", len("\u{1F600}"), "\x41" == "A")
```

```
café 😀 1 true
```

`\x` takes exactly two digits, and `\u` its digits in braces, so a hex
digit after one is a character of its own: `"\x1Bb"` is two characters,
and `"\u{41}1"` is `A1`. A fixed count of four, `\u1F60`, would make
`\u1F600` two characters without a word.

These are refused, each with what is wrong:

| Written | Why |
|---|---|
| `\x00`, `\u{0}`, `\0` | a text holds no zero byte: a text of a built program ends at one. Bytes with a zero among them are a `list[u8]` |
| `\x80` to `\xFF` | `\xE9` could be a byte or the character é. The character is `\u{E9}`; bytes are a `list[u8]` |
| `\xG1`, `\x4` | `\x` is followed by two hex digits |
| `\u{}`, `\u{1234567}` | one to six digits |
| `\u{D800}` to `\u{DFFF}` | half of a pair that UTF-16 uses, not a character |
| `\u{110000}` and above | past the last character, `\u{10FFFF}` |
| `\u1234` | the digits go in braces |
| `\e`, any other | unknown escape; the message lists what there is |

The same holds in a plain text, an f-string and a text in single
quotes. An `inline c { }` block is the other language's text, and its
escapes are that language's.

### In an f-string

An f-string is read with an eye on where each character is:

- **Outside the braces,** an escape is a character of the text, a brace
  too: `f"\x7B{n}\u{7D}"` is `{5}`, as `f"{{{n}}}"` is.
- **In a text inside the braces,** the escape is that text's own, and
  is read once: `f"{'a\nb'}"` is `a`, a line end, `b`.
- **Inside the braces, in no text,** the escapes `\"`, `\'`, `\n` and
  `\t` are read as they always were: `f"{d[\"a\"]}"` is `d["a"]`. An
  escape by number is refused there, since it would be a piece of the
  code: an escape stands in a text, and inside the braces the character
  itself is written.

Until 0.56 a text inside the braces was read twice, so `\\n` there gave
a line end. Read once it would be a backslash and an `n`, so each such
form is refused, with both readings, rather than print otherwise without
a word:

| Written in a text inside the braces | Until 0.56 | Write now |
|---|---|---|
| `\\n`, `\\t`, `\\r` | a line end, a tab, a carriage return | `\n`, `\t`, `\r` |
| `\\\\` | one backslash | `\\` |
| `\\"`, `\\'`, `\\\"`, `\\\'` | a quote | `\"` or `\'` |

For the other reading, a backslash and an `n`, write the backslash by
its number, `\x5C`: `f"{f('a\x5Cnb')}"`. So is a text that ends in a
backslash written there: `f"{dir + '\x5C'}"`.

A `"` inside the braces of an f-string written with `"` ends the
f-string. A text there is written in single quotes, and the message
says so:

```
error: a `"` inside the braces of an f-string ends the f-string. Write `'a'` there
 --> main.zeno:2:12
  |
2 | print(f"{d["a"]}")
  |            ^
```

### What `zeno convert` writes

A control character in a text of C, Python, JavaScript or Java is
written by its number, `"\x1B[0m"`, and the text is Zeno's. Only a text
with a zero in it is kept in the other language.

## Formats

After the expression, a `:` and a format say how to lay the value out.
Its parts come in one order:

```text
[align][+][0][width][.digits][kind]

align    <  left    >  right    ^  centre
+        a `+` in front of a number that is not negative
0        zeros in front of a number, after its sign
width    the least number of characters
.digits  digits after the point
kind     f  fixed digits after the point    e E  a power of ten
         d  a whole number    x X  hexadecimal    b  binary
```

Which values take which formats:

| Format | Taken by |
|---|---|
| `[< > ^][0][width]` and nothing else | every value: a number lines up to the right, anything else to the left; the `0` fills numbers only |
| `+` | every number: `int`, a sized whole number, `u64`, `float`, `f32`, a number with a unit |
| `f`, `e`, `E`, with or without `.digits` | every number |
| `.digits` alone | `float`, `f32`, a number with a unit |
| `d`, `x`, `X`, `b`, no `.digits` | `int`, a sized whole number, `u64` |
| anything else | nothing: `#x`, `o`, `c`, `,`, `%`, `{x:{w}}` are not formats of Zeno |

A format that does not fit the value is refused when the program is
checked:

```
error: `x` needs an int, but this is str
error: `.2` needs a float, but this is int. `.2f` writes any number with its decimals
error: `#x` is not a format Zeno understands
```

An enum with numbers is a value of the enum, not its number:
`{code:x}` says "Its number is `int(code)`".

A width, and the digits after the point, are at most 65535: more is
refused for every value, as no line holds it.

### Each making of a generic

A generic function is checked for each type it is made for, and so is
its format:

```
error: `x` needs an int, but this is str
 --> main.zeno:2:11
  = note: this is inside `show[str]`: `show` with T = str, which line 5 asks for
```

A parameter with no type takes the type its calls give it. When the
calls give it two types, it is `any`, which is known only when the
program runs, and so is its format: give the parameter a type to have
the format judged when the program is checked. So is a value read
from JSON, or from another language's library: the running program
judges its format by the same rule, at the line. A format that no
value takes (`{v:o}`, `{v:.2d}`) is refused when checked all the same.
A parameter given only `f32`s or only `u64`s is `any` too, for now.

### A value that may be `none`

With a width alone, the value is laid out as its type is: a number to
the right, with zeros in front if asked, and `none` to the left, as a
text is. `zeno run`, the VM, every build and every target print the
same:

```zeno
let xs = [3, 7]
print(f"[{xs.find(7):5}] [{xs.find(9):5}] [{xs.find(7):05}]")
```

```
[    1] [none ] [00001]
```

A format that asks for a number (`+`, `.2`, `f`, `e`, `d`, `x`, `b`)
is refused, as `v + 1` is: the check for `none` comes first, and after
it the value is a number.

```
error: `.2f` needs a number, but this is float or none. Check for `none` first
```

### An f32

`{gain:.2}` writes the float the f32 is exactly with two digits after
the point, as `{gain:.2f}` does.

## Not yet

A width from a value (`{x:{w}}`); `#x`, `o`, `c`, `,` and `%`; a text
cut by `.digits`; `{n:<05}` fills with zeros in front, where Python
fills behind; an `i16` below zero in hexadecimal is `-5`, not `fffb`
(`u16.wrap` says which is meant); a plain text with `{name}` in it,
where the `f` was forgotten, prints the braces, as Python does; text
over several lines.
