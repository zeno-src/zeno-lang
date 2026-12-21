# A text over several lines

A text that takes several lines is written as it looks, between `"""`,
and is one text in the program that is built (decisions chapter 119).

```zeno
let help = """
    Commands
      help            this page
      set v <volts>   0.00 to 30.00

    A line ends with Enter. "quit" leaves.
    """
print(help)
```

```
Commands
  help            this page
  set v <volts>   0.00 to 30.00

A line ends with Enter. "quit" leaves.
```

## The rules

- The opening `"""` ends its line. The text begins on the next one.
- A line that holds only spaces and `"""` closes the text, and the
  statement goes on after it: `""".upper()`, `""")`, `""" + name`.
- The spaces before the closing `"""` are the **margin**. They are taken
  off every line, so the text can sit indented in its block. Every line
  that is not blank begins with the margin, character for character: a
  tab is not four spaces.
- One `\n` stands between two lines, whatever the file's own line ends
  are. The last line has none after it; leave an empty line before the
  closing `"""` for one.
- Spaces and tabs at the end of a line are not part of the text. Write
  `\x20` or `\t` for one that is wanted.
- Every escape of a text is read: `\n`, `\t`, `\"`, `\x1B`, `\u{E9}`.
  `"` and `""` are written as they are; three in a row inside a line are
  written `\"""`.
- A `\` at the end of a line joins the next line to it: no line end
  there. `\\` at the end is a backslash, and the line ends.
- `#`, `{` and `}` are characters of the text.

It is a text like any other, wherever a text goes: a `const`, an
argument, a default, a field's default, a `case`, an item of a list. A
test's name and the file of a table are written on one line.

## `f"""`

```zeno
function status(s: Supply) -> str {
    return f"""
        {s.name}
          voltage  {s.volts:>8.2f} V
          current  {s.amps:>8.3f} A
        {{"on": {s.on}}}
        """
}
```

The braces are an f-string's (`escapes-and-formats.md`), and:

- inside them a text is written with `"`: `{names["a"]}`;
- a brace closes on the line it opens on. Give a long expression a name
  with `let` before the text;
- `{{` and `}}` are braces of the text;
- what is said about an expression in the braces, when the program is
  checked or when it runs, names that brace's line and column.

## Texts joined before the program runs

A sum of texts the build knows (written texts, `const` texts, and sums of
them) is one text in the program, and an f-string beside such a text or
another f-string is one f-string. What runs in the sum still runs once,
in its order:

```zeno
const HEAD = "PSU-3005 "
print(HEAD + "ready\n" + "type help\n" + name() + "\n")
```

is built as `"PSU-3005 ready\ntype help\n" + name() + "\n"`. Nothing a
program prints changes; it takes less text room, which on a board with no
collector is the room for one statement's texts (`memory.md`). A join
is made while the text is at most 65,535 bytes.

## `zeno format`

`zeno format` moves the lines of a `"""` text with the line that opens
it, never past the margin's first column, and takes away spaces at the
ends of its lines. It never changes the text.

## Long texts in a build

A C build writes a text over 4,095 bytes as an array of its bytes (C99
asks a compiler to take a literal of 4,095), and a Java build writes one
over 65,534 bytes as pieces joined once when the program starts (javac's
limit).

## From another language

`zeno convert` writes `"""` where the source had a text over several
lines: Python's `"""`, a JavaScript template over lines, a Java text
block, and C's texts side by side, each ending in `\n`.

## An example

`examples/supply_console`: a bench supply's console, its help page,
status and JSON written as they look, on a computer and on the lm3s
board over UART1.
