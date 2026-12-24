# A file of JavaScript or TypeScript written again as Zeno: `zeno convert`

`zeno convert` reads JavaScript and TypeScript as well as Python
([`convert.md`](convert.md)), C ([`convert-c.md`](convert-c.md)) and
Java ([`convert-java.md`](convert-java.md)):

```sh
zeno convert tally.js
zeno convert shapes.ts
```

It writes `tally.zeno` beside it, and says what it did:

```
Wrote tally.zeno from tally.js.
  7 pieces: 6 written as Zeno, 1 kept as JavaScript.

  Where Zeno does otherwise than JavaScript (3 lines; each kind has a `# convert:` comment at its first):
    an array, an object, a `Map`, `undefined` or `Infinity` is shown as Zeno shows it: line 25
    a number halfway is rounded to the even one: line 18
    a division by zero stops the program: line 17

  Kept as JavaScript, in the `inline node` block:
    line 21, function `vowels`: a regular expression (line 22)

  Run it with `zeno run tally.zeno`. It prints what `node tally.js` prints,
  but for the notes above.
```

The promise is the one it makes for Python and C: **what is written is
never silently wrong**. What it can say in Zeno it says in Zeno. What it
cannot, it keeps as JavaScript, in an [`inline node`](inline.md) block
that the Zeno calls. So what it writes always runs, prints what `node
tally.js` printed but for the notes, and the work left is to make the
block smaller.

The decisions behind it are chapter 64 of [`decisions.md`](decisions.md).

## An example

`tally.js`, a program of 25 lines (it is in
[`tools/convert`](../tools/convert), and is checked on every push):

```js
// kept: 1
// Counts the words of a text, and the share of each.

const text = "the cat saw the dog and the dog saw the cat";

function count(words) {
    const counts = new Map();
    for (const word of words) {
        counts.set(word, (counts.get(word) || 0) + 1);
    }
    return counts;
}

const words = text.split(" ");
const counts = count(words);
for (const [word, n] of counts) {
    const share = (100 * n) / words.length;
    console.log(`${word.padEnd(4)} ${n} ${share.toFixed(1)}%`);
}

function vowels(of) {
    return of.match(/[aeiou]/g).length;
}

console.log("vowels:", vowels(text));
```

`zeno convert tally.js` writes:

```zeno
# kept: 1
# Counts the words of a text, and the share of each.

import node

let js = inline node {
    function vowels(of) {
        return of.match(/[aeiou]/g).length;
    }
    exports.vowels = vowels;
}

# `padEnd`: the text with the fill after it, to the width.
function pad_end(text: str, width: int, fill: str) -> str {
    if fill == "" or len(text) >= width {
        return text
    }
    var pad = ""
    while len(pad) < width - len(text) {
        pad += fill
    }
    return text + pad.slice(0, width - len(text))
}

let text = "the cat saw the dog and the dog saw the cat"

function count(words: list[str]) -> dict[str, int] {
    let counts: dict[str, int] = [:]
    for word in words {
        counts[word] = counts.get(word, 0) + 1
    }
    return counts
}

let words = text.split(" ")
let counts = count(words)
for word, n in counts {
    # convert: a division by zero stops the program with a ZeroDivisionError, where
    # JavaScript gives Infinity or NaN and goes on.
    let share = 100 * n / len(words)
    # convert: a number exactly halfway between two is rounded to the even one here,
    # where `toFixed` rounds it up: (0.125).toFixed(2) is 0.13 there and 0.12 here.
    print(f"{pad_end(word, 4, ' ')} {n} {share:.1f}%")
}

# function `vowels` is kept as JavaScript, in the block above.

# convert: Zeno shows an array, an object or a `Map` its own way: `[1, 2]` where
# `console.log` shows `[ 1, 2 ]`, a text inside it in double quotes, and a `Map`
# between `[` and `]`. `undefined` and `null` are shown as `none`, and `Infinity`
# as `inf`.
print("vowels:", js.vowels(text))
```

`count` gives back a `Map` of texts to whole numbers, so it is a
`dict[str, int]`; `counts.get(word) || 0` is `counts.get(word, 0)`;
`for (const [word, n] of counts)` is `for word, n in counts`, which
goes over the pairs in the order they were put in, as JavaScript does; `padEnd` is a small helper written
once; and `toFixed(1)` is `:.1f` in the f-string, with the one place
they can differ in a note. A regular expression has no Zeno, so
`vowels` is kept, and the Zeno calls it with a text.

## Pieces, and what becomes of each

The file is cut into its statements at the top: a function, a class, a
`const`, an `import`, a loop, a call. Each piece is one of these:

| Piece | Written as |
|---|---|
| `function f(a, b) { ... }` | `function f(a: int, b: str) -> float { ... }`, with the types learned from the calls (below) |
| `const f = (a) => ...` at the top | The same, a function |
| `class K { ... }` with a `constructor` that sets fields | `class K { ... }`, a field for each `this.x = ...`, a method for each method. `new K(1, 2)` is `K(1, 2)` |
| An object in braces, `{ x: 1, y: 2 }` | An object of a class written for it, named from its interface, the type it is given as, or the variable it is put in: `Point(x=1, y=2)` |
| `interface`, `type` | Nothing: they name a type, and the types are written where they are used |
| `const x = ...`, `let x = ...` | `let x = ...`, or `var` when it is given another value |
| `import x from "m"`, `const x = require("m")` | Kept: the module is loaded in the block, as JavaScript loads it, and the Zeno reaches it there |
| A loop, an `if`, a call at the top | The same, in Zeno |
| `"use strict"` | Nothing |

Comments are kept where they were. The comment at the top of the file
stays at the top.

## Types

JavaScript has one kind of number, and Zeno has two. A variable is an
`int` when every value it is ever given is whole for certain (a whole
number written out, a sum or product of whole numbers, `Math.floor`,
`.length`, `parseInt`), and a `float` when any may not be (`/`, a
number with a point, `Math.sqrt`). The converter learns this from the
whole file: what a function's parameters are is what it is called with,
and what it gives back is what its `return`s give. It goes round the
file until nothing new is learned, and writes each line from all of it.

| JavaScript or TypeScript | Zeno |
|---|---|
| A number that is whole for certain | `int` |
| Any other number | `float`, shown as JavaScript shows it, through a helper `number_text`: `2.5`, and `3` for 3.0 |
| A text | `str` |
| `true`, `false` | `bool` |
| An array | `list[...]`, of one type |
| A `Map` | `dict[...]`, keys texts or whole numbers (a `Map` with boolean keys is kept, since 0.88: a dict of Zeno does not take them) |
| An object of a class, an object in braces | An object of a class |
| `number` of TypeScript | `int` when it only ever holds whole numbers, `float` otherwise; inside `number[]`, `Map<K, number>` or `Set<number>` too, since 0.83 |
| A `Set`, since 0.82 | `sets.Set[...]`, of texts or whole numbers |
| `string`, `boolean`, `T[]`, `Array<T>`, `Map<K, V>`, `Set<T>`, an interface | The same as above |

A name that holds two types (a number and then a text) is kept: Zeno
gives each name one type.

### Sums

- **`/`** is `/`: it gives a float, as in JavaScript.
- **`%`** of whole numbers that may be below zero goes through a
  helper `remainder`, whose answer has the sign of the number divided,
  as JavaScript's does (`-7 % 3` is -1). When both are never below zero
  it is `%`.
- **`**`**, `Math.floor`, `Math.max` and the rest of `Math` are what
  Zeno has of each: `math.floor(x)`, `max(a, b)`, `math.sqrt(x)`.
  `Math.random` is kept.
- **`&`, `|`, `^`, `~`, `<<`, `>>`** work on 32 bits in JavaScript. The
  Zeno cuts each result to 32 bits with a helper `int32`, and `>>>`
  with `uint32`, so `-16 >> 2` is -4 and `-1 >>> 28` is 15 in both.
  `Math.imul` is the same.
- **`+` of a text and a number** is the text and `number_text(n)`.
- **`===` and `==`** are `==` between two numbers, two texts or two
  bools, and the same for `!==` and `!=`. Between two types, or two
  objects (which JavaScript compares by which one it is), they are kept.

### Texts

`length`, `toUpperCase`, `toLowerCase`, `trim`, `includes`,
`startsWith`, `endsWith`, `split` by a text that is not empty, `slice`
and `substring` (held to the ends, as JavaScript holds them),
`charAt`, `charCodeAt`, `indexOf` (a helper that gives -1),
`replace` of a text (the first time), `repeat`, `padStart` and
`padEnd`. A template literal is an f-string: `${x}` is `{x}`, and
`${x.toFixed(2)}` is `{x:.2f}`. `String(x)` and `x.toString()` are
`str(x)`, or `number_text(x)` of a float; `n.toString(16)` and
`n.toString(2)` are `{n:x}` and `{n:b}`.

### Arrays and `Map`s

| JavaScript | Zeno |
|---|---|
| `xs.length`, `xs[i]`, `xs.push(x)`, `xs.pop()`, `xs.shift()` | `len(xs)`, `xs[i]`, `xs.append(x)`, `xs.pop()`, `xs.pop(0)` |
| `xs.includes(x)`, `xs.indexOf(x)` | `x in xs`, `index_in(xs, x)` (a helper that gives -1) |
| `xs.map(x => ...)`, `xs.filter(x => ...)` | `xs.map(function(x: int) -> int { return ... })`, and the same for `filter` |
| `xs.reduce((a, b) => a + b, 0)` | `sum(xs)` |
| `xs.join(", ")`, `xs.slice(1)`, `xs.concat(ys)` | `", ".join(...)`, a slice held to the ends, `xs + ys` |
| `xs.sort()` of texts, `xs.sort((a, b) => a - b)` of numbers | `xs.sort()`, and `xs.reverse()` after it for `b - a` |
| `new Array(n).fill(v)` | `[v] * n` |
| `m.get(k)`, `m.set(k, v)`, `m.has(k)`, `m.delete(k)`, `m.size` | `m[k]`, `m[k] = v`, `k in m`, `if k in m { m.pop(k) }`, `len(m)` |
| `m.get(k) \|\| 0`, `m.get(k) ?? 0` | `m.get(k, 0)` |
| `for (const [k, v] of m)`, `of m.entries()` | `for k, v in m`, since 0.88 (`for k in m.keys() { let v = m[k] ... }` before) |
| `for (const [i, x] of xs.entries())` of an array, since 0.88 | `for i, x in xs` |
| `new Set()`, `new Set(xs)` of texts or whole numbers, since 0.82 | The module `sets` ([`sets.md`](sets.md)): `sets.empty()`, `sets.of(xs)` |
| `s.add(x)`, `s.delete(x)`, `s.has(x)`, `s.size`, `s.clear()` (since 0.86) | `s.add(x)`, `s.remove(x)`, `s.has(x)`, `s.size()`, `s.clear()` |
| `for (const x of s)`, `[...s]`, `Array.from(s)` | `for x in s.items()`, `s.items()`, `s.items()`, in the order added, as JavaScript's |

A `Set` printed whole is kept, as `console.log` shows `Set(2) { 1, 2 }`.
So are `s.forEach`, a `Set` of anything else (Zeno's holds
texts or whole numbers), and one made empty in a field of a class, as a
`Map` there is.

### Statements

| JavaScript | Zeno |
|---|---|
| `for (let i = 0; i < n; i++)`, with `i` and `n` not changed in it | `for i in range(0, n)` |
| Any other `for` with no variable of its own | `while`, with the step at the end and before each `continue` |
| `for (const x of xs)` | `for x in xs` |
| `while`, `do ... while`, `if`, `else if`, `break`, `continue`, `return` | The same, `do` as `while true` with a test at the end |
| `switch` | `if` and `else if`. A `case` that goes on to the next is kept |
| `c ? a : b` given to a variable | `if` and `else` |
| `x++`, `x += 2` | `x += 1`, `x += 2` |
| `throw new Error("...")`, `try { ... } catch (e) { ... }` | `raise Error("...")`, `try { ... } except Error as e { ... }`, and `e.message` |
| `console.log(a, b)`, `console.error(...)` | `print(a, b)`, `program.warn(...)` |
| `process.exit(n)`, `process.argv.slice(2)` | `program.exit(n)`, `program.arguments()` |
| A parameter given a new value | A copy of it in a variable, at the top of the function |

## What is kept, and why

A piece is kept when one thing in it cannot be written as Zeno. The
report gives the line of that thing and why. The kept pieces go into
one block, `let js = inline node { ... }` (or `kept` or `kept_js`, if
the file has a `js`), in the order of the file:

- A kept function or class is copied as it is, and `exports.f = f;`
  under it lets the Zeno call it: `js.f(1, 2)`, `node.new(js.K, 1)`.
- A kept `const` or statement is put in a function of its own,
  `exports.convert_line_12 = () => { ... }`, and the Zeno calls it
  where it was, so what is printed comes in the same order. Its
  variables are declared at the top of the block and read by the Zeno
  as `js.x`.
- An `import` is a `require` at the top of the block; the Zeno reaches
  what it gives as `js.path`.
- In TypeScript, the block is JavaScript: the types are taken out of the
  kept lines, letter for letter, so the lines stay where they were.

Things the converter keeps, most often:

- A regular expression, a closure, a function given as a value other
  than to `map`, `filter`, `forEach`, `reduce` and `sort`, a generator,
  `async` and `await`.
- `null` and `undefined`, `typeof`, `delete`, `?.`, `...`, a pattern
  `[a, b] = ...`, a getter, a `static` member, a class that `extends`
  another.
- An object in braces that the converter cannot name, an empty one, or
  one with methods in it.
- A value printed whose look Zeno does not copy: an array of texts, an
  object.
- `Math.random`, `%` of floats, `sort()` of numbers (JavaScript sorts
  them as texts), `for ... in`, `finally`, labels.

### What crosses between Zeno and the block

JavaScript can use only JavaScript, and a variable lives on one side:

- A function, class or variable that kept code uses is kept too.
- A Zeno line that gives a kept variable a new value is kept.
- The Zeno calls a kept function with numbers, texts, bools and arrays
  of them. What it gives back is a value of the other language, which
  the Zeno can print, call, ask for a field, or give back to the block,
  but not put in a Zeno variable that is given other values, an array
  or a `Map`.

### How a piece is chosen to be kept

The converter writes every piece it can. Each piece it cannot write is
kept, then what that drags in (above), until nothing changes. The
whole program is read by Zeno's own checker, in the same process; a
piece the checker turns down is kept, and it goes round again. If the
checker turns down a line that no piece owns, or the file cannot be
read, the whole file is kept, which still runs.

## The notes

Where Zeno does otherwise than JavaScript, the line has a `# convert:`
comment at its first place of each kind, and the report lists the
lines:

- **An array, an object, a `Map`, `undefined` or `Infinity` is shown as
  Zeno shows it**: `[1, 2]` where `console.log` shows `[ 1, 2 ]`;
  `undefined` and `null` are `none`, and `Infinity` is `inf`. A value of the block
  printed by the Zeno gets this note too, as the converter cannot tell
  what it is.
- **A number is shown as JavaScript shows it, but for a very large or
  very small one**: `1e+21` is `1e21`, and `0.000001` is `1e-6`.
- **`upper` and `lower` change a to z only**, where JavaScript changes
  every letter that has a capital.
- **A number exactly halfway is rounded to the even one** by `:.2f`,
  where `toFixed` rounds it up: `(0.125).toFixed(2)` is `0.13` there and
  `0.12` here.
- **A `catch` also catches the errors that only Zeno raises**: an item
  past the end of an array, a key not in a `Map`, a number divided by
  zero, where JavaScript gives `undefined` or `Infinity` and goes on.
- **A `%` whose answer is a negative zero is shown as 0**: a whole
  number has no -0, so `-3 % 3` prints 0 where `console.log` prints -0.
- **A division by zero stops the program** with a ZeroDivisionError,
  where JavaScript gives `Infinity` or `NaN` and goes on. Each `/` whose
  divisor is not a number written out is noted.

A `.expect` file beside a program in `tools/convert` holds what Zeno
prints where a note says it differs.

## Warnings

Two things are said under the report, as they need a hand:

- **TypeScript that Node does not run as it is**: an `enum`, a
  `namespace`, a parameter that is also a field. A kept piece with one
  of them stays TypeScript in the block, and the block will not start
  until it is written as JavaScript.
- **`await` at the top of the file**: a kept piece that waits is an
  `async` function in the block, and the Zeno goes on without waiting
  for it.

## What it does not promise

- **What a kept piece does with what it shares**: a kept function is
  JavaScript, and does what JavaScript does.
- **A whole number past 2\*\*53**: JavaScript loses its last digits;
  Zeno's `int` keeps them, and stops past 2\*\*63.
- **The order of a `Map`'s keys after `delete` and `set` of the same
  key**: both put it last, but this is not checked.
- **`.length` of a text with a letter past the first 65536**, such as
  an emoji: JavaScript counts two for it, Zeno one. Indexes into such a
  text differ the same way.
- **Code that reads `this` outside a class, `arguments`, `eval`, or
  changes a built-in**: it is kept if seen, but the converter does not
  look for every way.

## Checking it

```sh
python3 tools/convert.py              # every program in tools/convert
python3 tools/convert.py tally.js     # one
```

Each program of JavaScript and TypeScript in
[`tools/convert`](../tools/convert) is run with `node` (22.18 or later,
which runs TypeScript by taking its types out), converted and run with
`zeno run`, and what the two print and the status they end with are
compared. The first line of each says how many pieces are to be kept
(`// kept: 1`). They are grades and averages (`grades.js`), a shop with
a class, a `Map` and `map` and `filter` (`inventory.js`), `switch`,
`do`, `break` and errors (`steps.js`), bits and hex (`bits.js`), a
closure, a regular expression and `require` kept (`closures.js`), the
word count above (`tally.js`), interfaces and typed classes
(`shapes.ts`), and a class that extends another, kept, beside a typed
`Map` (`animals.ts`). The GitHub workflow `convert.yml` runs them on
every push that changes the converter, with `cargo test convert`.

## Where it is

| File | What it has |
|---|---|
| `src/convert.rs` | The command, the notes and the report, for every language |
| `src/convert_js.rs` | Reading JavaScript and TypeScript: the tokens, the pieces, the statements, the types that are taken out |
| `src/convert_js_lines.rs` | The types and what is learned; writing an expression, a statement, a function and a class as Zeno; the helpers |
| `src/convert_js_write.rs` | What each piece is and uses, which are kept, the block, the rounds, putting the program together, the checker |
| `tools/convert.py`, `tools/convert/*.js`, `*.ts` | The programs and the check |
