# The plan: `zeno convert` for JavaScript, built so TypeScript can follow

This page builds nothing by itself. It is the plan for the third
language `zeno convert` reads, after Python ([`convert.md`](convert.md),
chapter 62) and C ([`convert-c.md`](convert-c.md), chapter 63), as
[`missing.md`](missing.md) names it: "TypeScript and JavaScript are the
next languages it is to read." It was written on 2026-11-30, against
`main` at `b6c9ef7`, and is built in the order of its steps (section 6).

## Where it stands

| Step | What | State |
|---|---|---|
| 1 | The lexer (`src/convert_js.rs`) | **Done**, with its tests |
| 2 | `pieces`: where a statement ends, with and without `;` | **Done**, with its tests |
| 3 | The command, and every file kept whole in an `inline node` block | **Done**: `zeno convert x.js` writes a program that runs and prints what `node x.js` prints, and `tools/convert.py` holds it to that for five programs |
| 4 | The parser (`src/convert_js_parse.rs`): each piece read into a tree, or kept with its line and reason | **Done**, with its tests; over 4,925 files of JavaScript from `node_modules` the parser and `pieces` never disagree |
| 5 to 10 | Writing the pieces as Zeno, one kind at a time | To build |
| 11 | `docs/convert-js.md`, decisions chapter 64, the 0.9.0 notes | To write once a piece is written as Zeno; until then this page is the record |

What was measured for step 3, with `zeno run` and an `inline node` block:

- `require.main === module` is false in a block, which is not the file
  Node was started with. The converter writes it `true`, with a comment.
- `process.argv` in a block is Node's own (one item). A file that reads
  it is put inside a function, `convert_main`, that the Zeno calls with
  `program.arguments()`; `process.argv[1]` is then the file's name, and
  the note `ScriptPath` says so.
- A timer is never run: Node ends when the program ends. A promise
  that settles at once, as `await null`, is run before the block's
  answer goes back; one that waits longer is not. The report warns of
  `setTimeout`, `setInterval`, `setImmediate`, `then`, `async`, `await`
  and `Promise`.
- `process.exit(2)` in a block stops Node, and Zeno says "Node stopped
  while Zeno was waiting for its answer" and ends with 1. The report
  warns of it.
- An error the block does not catch ends the program with 1, as Node
  does; what is printed to the error stream is Zeno's words.
- A `.mjs` file, or a `.js` file with `import` or `export`, runs with
  `node.module("./x.mjs")` from a `.zeno` file in the same folder.

Three facts shape the rest of the design, and Python and C had none of
them:

1. **An `inline node` block gives only what it puts in `exports`**
   ([`inline.md`](inline.md)), and it is a module of the older kind:
   `import` and `export` are not read there. Python's block gives every
   name it defines.
2. **A number crossing from Node arrives as an `int` if it is whole,
   else a `float`** ([`node.md`](node.md)). A function of Zeno cannot be
   given to JavaScript. A promise that a call gives back is waited for.
3. **Every number of JavaScript is a double**, and `console.log(3.0)`
   prints `3`.

## 1. What is written as Zeno, and what is kept

All of chapter 62 that is not about Python holds unchanged: the one
promise (62.1), read by hand with no library (62.2), pieces are the
statements at the left margin (62.3), one block (62.4), types in rounds
(62.5), what crosses (62.6, 62.7), one piece kept at a time and the
checker last (62.9), notes once a kind (62.10), helpers written once
(62.11), names as 63.11 (a word of Zeno gets `_`; camelCase names stay
as written).

### Numbers (decision 64.2)

- **`int`** where the program shows the value is whole: a literal with
  no point or exponent, `.length`, `+ - *` of ints, `Math.floor`,
  `ceil`, `trunc` and `round` of a value, `parseInt`, a `for` counter.
  **`float`** for everything else: a literal with a point, any `/`,
  `Math.sqrt`, `parseFloat`, `Number(s)`. A name holding both is a
  float, and needs no note, since a whole float is shown without `.0`
  (section 2).
- `Math.floor(a / b)` of two ints is `a // b`. `Math.trunc(a / b)` goes
  through a helper `toward_zero(a, b)` (the words of `c_divide` in
  `convert_c_lines.rs`). `a / b` alone is a float.
- `%` of ints: `%` when both sides are never below zero (a literal,
  `len`, a counter from 0), else a helper `remainder(a, b)` (as
  `c_remainder`). `%` of floats is kept.
- **Past 2\*\*53.** JavaScript rounds without a word; Zeno's `int` is
  exact to 2\*\*63. An `int` has a mark, *grown*, set by: a product of two
  ints neither of which is a literal, any product or `**` with a grown
  side, `x *= ...` or `x = ... x * ...`, and what a function gives back
  if that is grown. A grown value is written `exact(...)` where it is
  stored, given back or shown (as C writes `u32.wrap` "where it is
  looked at", 63.2). `exact` is a helper that raises `OverflowError`
  past 2\*\*53, with a note, `Exact`, like C's `Narrow`: loud, never
  wrong.
- `**`: an int to a literal exponent not below zero is an int (grown);
  otherwise `float(a) ** b`.
- **Kept:** `| & ^ ~ << >> >>>` (they work in 32 bits; the way is
  `u32` and `i32` as the C converter writes them, left for later),
  `NaN`, `Infinity`, `isNaN`, `Number.MAX_SAFE_INTEGER`, `BigInt`,
  `Math.random`, `x++` used as a value.
- `Math.round(x)` goes through a helper `round_half_up` (floor, then
  add 1 if the rest is 0.5 or more), which is exact. Not `math.round`,
  which takes -2.5 to -3.
- `Math.abs`, `min`, `max`, `sqrt`, `sin`, ..., `PI`, `hypot`, `log`
  are `abs`, `min`, `max` and `math.*`. `Math.max(...xs)` is `max(xs)`.

### Written as Zeno

| JavaScript | Zeno |
|---|---|
| `const x = 1` | `let x = 1` |
| `let` or `var` given once, or given again | `let`, or `var` |
| `let x;` | Declared where it gets its first value, if every use is in that block or further in; else kept |
| `function f(a, b = 2) {}`, and `const f = (a) => ...` or `= function () {}` at the left margin | `function f(a: int, b: int = 2) -> int {`, its types from the calls. A parameter given a new value: 62.13 |
| An arrow in the call of `map` or `filter` | A list made from a loop: `[x * 2 for x in xs]`, `[x for x in xs if x > 0]`, when it has one parameter and its body is one expression |
| `xs.forEach(x => { ... })` | `for x in xs { ... }`; a `return` in it is `continue` |
| `xs.reduce((a, x) => a + x, 0)` | `sum(xs)` for that one form; else kept |
| `xs.sort((a, b) => a - b)`, `b - a`, `a.f - b.f` | `xs.sort()`, a sort and then `reverse()`, `xs.sort(function(a: T) -> int { return a.f })` |
| `push`, `pop`, `shift`, `unshift`, `includes`, `concat`, `reverse()` as a statement, `join`, `slice`, `xs.splice(i, 1)` as a statement, `[...xs, y]`, `[...xs]`, `new Array(n).fill(0)` | `append`, `pop()`, `pop(0)`, `insert(0, x)`, `x in xs`, `xs + ys`, `reverse()`, `join`, `slice`, `pop(i)`, `xs + [y]`, `xs.slice(0)`, `[0] * n` |
| `xs.indexOf(x)` | A helper `index_of` (-1 where `find` gives `none`) |
| `const [a, b] = xs`, `const {name, age} = user` | One `let` for each |
| A text between back quotes | An f-string; a float inside is `{shown(x)}` |
| `"a" + n`, `n + "a"` | `"a" + str(n)`, or `shown(x)` for a float |
| `===`, `!==` between two numbers, two texts, two bools | `==`, `!=` |
| `x === null`, `x == null`, `x === undefined` | `x is none` |
| `if (x)` | The question asked out (62.16): `x != 0`, `x != ""`, `x is not none`. Of a list or an object it is always true in JavaScript: kept |
| `&&`, `\|\|`, `!` between bools | `and`, `or`, `not` |
| `c ? a : b` | As the whole value of a declaration, an assignment or a `return`: `if` and `else`. Inside a larger expression, taken out in front as `var pick_1` only when its three parts are names, fields, literals and sums of them; else kept |
| `for (let i = 0; i < n; i++)` | `for i in range(0, n)` when `i` and `n` do not change in it; any other: `var` and `while`, a `continue` in it kept (the C rule) |
| `for (const x of xs)`, of `xs.entries()`, of a text | `for x in xs`, `for i, x in xs`; 62.17 holds |
| `while`, `do while`, `break`, `continue` | As the C converter writes them |
| `switch` | `if` and `else if`. `case 1: case 2:` together is `or`. Any other fall into the next, or a `default` not last, is kept |
| `class` with a `constructor` that only puts its parameters and fixed values into fields, field lines (`count = 0;`), methods | `class`; `this` is `self`, `new A(1)` is `A(1)` (the rule of Python's `shape_of` and `fields_of`) |
| `{x: 1, y: 2}` read with `.x` (a **record**) | A class, when the converter is sure of a name for it: `const point = {...}` gives `Point`; the items of `const users = [{...}, ...]` give `User`; any other literal with the same keys in the same order is that class. No sure name, a name taken, a spread, a method or a computed key: kept |
| `{}` used as a dict (`o[k]`, `k in o`, `for...in`, `Object.keys`, `delete`), every value of one type | `dict[str, T]` |
| `new Map()`: `get`, `get(k) \|\| 0`, `set`, `has`, `delete`, `size`, `for (const [k, v] of m)`, `keys()`, `values()` | A `dict`: `d.get(k)`, `d.get(k, 0)`, `d[k] = v`, `k in d`, `if k in d { d.pop(k) }`, `len(d)`, `for k, v in d`, `d.keys()`, `d.values()` |
| `throw new Error(m)`, `try` and `catch (e)`, `e.message` | `raise Error(m)`, `try { } except Error as e { }`, with the note `Catches` in JavaScript's words |
| `toUpperCase`, `toLowerCase`, `trim`, `split(sep)`, `startsWith`, `endsWith`, `includes`, `replaceAll`, `repeat`, `padStart`, `padEnd`, `charAt`, `s[i]`, `String.fromCharCode`, `charCodeAt` | `upper`, `lower` (note `Letters`), `strip`, `split`, `starts_with`, `ends_with`, `in`, `replace`, a helper `repeated`, helpers `pad_start` and `pad_end`, `s[i]`, `char`, `s[i].code()` |
| `x.toFixed(2)` | `f"{x:.2f}"`, with a note (section 2) |
| `n.toString(2)`, `(16)` of an int | `f"{n:b}"`, `f"{n:x}"` |
| `parseInt(s, 10)`, `parseFloat(s)`, `Number(s)` | `int(s)`, `float(s)`, with a note `Parse`: a text that is not a number stops with `ValueError`, where JavaScript gives `NaN` or reads the digits in front |
| `process.argv.slice(2)`, `process.exit(n)` | `program.arguments()`, `program.exit(n)` |
| `"use strict"`, `export` in front of a declaration, `module.exports = ...` at the end | Nothing: a program gives its names to nobody |
| `if (require.main === module) { ... }` | Its block, as `if __name__ == "__main__":` |
| Comments, `//` and `/* */` | Where they were, as `#` |

### Kept as JavaScript, each with its reason in the report

- **What Zeno has not:** `extends` (so `class X extends Error` too),
  `static`, `get` and `set`, `#private`, generators, `finally`, labels,
  patterns (regular expressions), tagged templates, `Set` (left for
  later as a dict of `true`), `Symbol`, `typeof`, `instanceof`, `?.`,
  `??` inside an expression, the bitwise operators, a spread in a call
  other than `Math.max` and `min`.
- **What Zeno would do otherwise:** `==` between two types or two
  objects, `sort()` of numbers with no function (JavaScript sorts them
  as texts), `for...in` over an array, `console.log` with `%s`,
  `process.stdout.write` (a part of a line; the C converter's
  `write_text` is the way, later), `JSON.stringify`, an object shown
  inside a text (`[object Object]`), `replace` with a text (the first
  one only), `substring` with ends not written out, a `throw` of what is
  not `new Error(...)`, `TypeError` and `RangeError`.
- **Functions as values:** a function that keeps a variable of the
  function that made it, a function put in a variable, a list or a
  field, `this` given another meaning (`bind`, `call`, a `function`
  callback in a method), `arguments`, `...rest`.
- **Time:** `async`, `await`, `Promise`, `.then`, `setTimeout`,
  `setInterval`, event listeners.
- **Modules:** `require(...)` of anything. The line stays in the block,
  and what uses it goes through the block: `js.fs.readFileSync(...)`.
- **A type that cannot be told**, and what the rest needs (62.7).

## 2. How printing is matched

`console.log(a, b)` is `print(a, b)`: both put one space between.
`console.log()` is `print()`. `console.info` and `console.debug` are
the same. `console.error` and `console.warn` of a whole line are
`program.warn(...)`, as `fprintf(stderr, ...)` is in C.

- **A text, a bool, an int:** shown the same. No note.
- **A float:** always through a helper, written once:
  ```zeno
  # convert: JavaScript shows a number that is whole without `.0`.
  function shown(x: float) -> str {
      if x == math.floor(x) and abs(x) < 1e15 {
          return str(int(x))
      }
      return str(x)
  }
  ```
  So `0.1 + 0.2` prints `0.30000000000000004` and `6 / 2` prints `3`,
  as in JavaScript. A note, `JsExponent`, where a float is shown: the
  very large and the very small are written otherwise (JavaScript's
  `1e+21`, and its `0.00001`). Zeno's own limits are measured, and
  their words go in the note.
- **`null` and `undefined`:** both are `none` in Zeno. Note `JsShown`.
- **A list, a dict, an object as `console.log` shows them** (`[ 1, 2,
  3 ]`, `[ 'a' ]`, `{ x: 1 }`, `Point { x: 1 }`, `Map(2) {...}`, and a
  long array over several lines): Zeno shows them its own way. Note
  `JsShown`, and the test has a `.expect` file. This is the rule of
  62.10; keeping every such `print` would keep most programs.
- **A list inside a text** (`` `${xs}` ``, `"" + xs`, `xs.join()`):
  JavaScript joins with `,`, which can be written exactly:
  `[str(x) for x in xs].join(",")`, with `shown(x)` for floats. No note.
- **`toFixed`:** `:.2f`, with a note `FixedHalf`: an exact half goes up
  in JavaScript (`0.125.toFixed(2)` is `0.13`) and to the even digit in
  Zeno.
- **A value from the block** (`print(js.total)`): the bridge brings a
  whole number as an `int`, so it prints as JavaScript prints it. Note
  `JsShown`, as Python notes a value of its own.
- **What Zeno printed is on the screen before a kept piece prints:** the
  bridge already flushes both ways. Nothing to build.

## 3. How it is built

New files, shaped as the ones for Python:

| File | What it has |
|---|---|
| `src/convert_js.rs` | Reading: `lex` and `pieces`. **Built** |
| `src/convert_js_parse.rs` | `read`: the `Parser` and its tree (`Stmt`, `Expr`, `Pattern`, `Func`, `Class`). **Built** |
| `src/convert_js_write.rs` | `convert`, the whole-file way, the block; later `Ty`, `join`, `Known`, `Unit`, `spread`, `round`, `Helper`, `assemble`. **Begun** |
| `src/convert_js_values.rs` | `expr`: an expression as Zeno, with its type |
| `src/convert_js_lines.rs` | `statement`, `for_loop`, `switch`, `function`, `class`, `record` |

`values` and `lines` are `#[path]` modules of the writer, as in
`convert_python_write.rs`.

**Shared with what is there:** `Keep`, `Kept` and `keep` from
`convert_python.rs`; `Note`, `Report`, `KeptPiece`, `Converted` and
`zeno_text` from `convert.rs`. The one function all three would copy,
`mistakes`, moves into `convert.rs` when the writer first needs it.

**The lexer** (built). Tokens are a name, a number as written, a text, a
text between back quotes (its parts: texts, and the tokens of each
`${ }`, read by the lexer again, since a `${ }` may hold another), a
pattern, and an operator. Each token has its line, whether a line ended
before it, and its place in the source in bytes, for editing kept text
now and for taking the types out of TypeScript later. A `/` is a
division after a name, a number, a text, `)`, `]` or `this`, and begins
a pattern anywhere else; after the `)` of `if`, `for`, `while` or `with`
it begins a pattern. After a `}` it cannot be told without the whole
statement, and the file is kept whole, with that line as the reason.

**Pieces, and the `;` JavaScript puts in** (built). At the left margin a
statement ends at `;`; at the `}` of a statement that began with
`function`, `class`, `if`, `for`, `while`, `do`, `switch`, `try` or `{`
(unless `else`, `catch`, `finally`, or the `while` of a `do` comes
next); and at a line end, by the rule of the language itself: the line
end ends the statement unless the token before it wants more (an
operator, `,`, `.`, `=>`, a word such as `const`, `new`, `else`, or the
`)` of `if (...)`), or the token after it can go on (`(`, `[`, `.`, `?.`,
`,`, a text between back quotes, a two-sided operator, `in`, `else`).
`return`, `throw`, `break` and `continue` end at their line end always,
and `++` or `--` at the start of a line belongs to the next statement.
The parser is to use the same rule from the other side: it reads as far
as an expression can go, then asks for `;`, `}`, the end, or a line
end. **A piece whose tokens the parser does not use up exactly is a
disagreement between the two, and the whole file is kept**, with that
line as the reason. The two are written apart on purpose, so that each
checks the other.

**Types.** As 62.5: `round` up to twelve times, `Known` holding what each
function is given and gives, each field, each name at the left margin,
the items of each list and dict, and the fields of each record. `Ty` is
Python's with `Int { grown: bool }` and `Record(String)`. Room is left
in `Param`, declarations and `Def` for a written type (always `None`
for JavaScript), which TypeScript fills.

**Where a name is declared.** `let` and `const` of JavaScript belong to
their block, as in Zeno, so Python's `Planner` is not needed. A `var`
used outside the block it is written in is kept. A name that a kept
piece and a piece of Zeno both give values keeps every piece that gives
or reads it (simpler than 62.8; to refine later).

**The block.** `let js = inline node { ... }` (`js`, else `kept`,
`node_part`, `kept_node_part`), with `import node`. Because a block
gives only its `exports`, the block ends with lines the converter
writes, under a comment `// convert: what the Zeno reaches.`:

- A kept function, class or `require` stays at the top as written, and
  gets `exports.name = name;`.
- A kept piece that does something becomes `exports.convert_step_N =
  function () { ... };`, called where it was. If the piece is one
  expression statement, the step gives it back with `return`, so that a
  promise it gives is waited for: `main();` with an `async main` then
  runs to its end before the next line of Zeno.
- A name a kept step declares at the left margin is declared once at
  the top of the block (`let total;`), the step loses its `const`, `let`
  or `var` (an edit by byte place; `({a, b} = f());` for a pattern), and
  the Zeno reads it as it is now through `Object.defineProperty(exports,
  "total", { get: () => total, enumerable: true });`.
- `"use strict";` is the first line of the block if it was the file's.
- `new Meter(3)` of a kept class is `node.new(js.Meter, 3)`.
- A function of Zeno is never given to the block; a list or dict only
  if written out in the call (62.6). A value from the block is foreign,
  and one used in a sum keeps the piece.

**`import` lines** (`.mjs`, or a `.js` that has them). Of a module that
comes with Node (`fs`, `node:fs`, `path`, `os`, ...): written into the
block as `const fs = require("fs");  // convert: this was an import`. Of
anything else, a dynamic `import()`, `import.meta`, or `await` at the
left margin: the whole file is kept and run with `node.module`, as step
3 already does for every such file.

## 4. Wiring

Done in step 3: `zeno convert` takes `.js`, `.mjs` and `.cjs`; the report
names the block `inline node` by `crate::inline::LANGUAGES`, and says
"It prints what `node x.js` prints"; a file kept whole and run with
`node.module` says so; `tools/convert.py` runs `node x.js` (or
`$ZENO_NODE`) and checks that no two programs share a name before the
dot; the workflow `convert.yml` sets up Node 22.

Still to come: the `Note` kinds `JsShown`, `JsExponent`, `Exact`,
`FixedHalf`, `Parse` and `JsCatches`, and `Letters` given the language's
name. `.ts` says "TypeScript is to come".

**Test programs** in `tools/convert/`, the first line `// kept: N`:

| File | What it holds | Kept |
|---|---|---|
| `till.js` | The walkthrough's example: prices in an object, a basket, a class, texts between back quotes, `toFixed` | all now; 1 at the end |
| `nosemicolons.js` | No `;` at all, lines beginning with `.`, `(`, `[` and `++`, `return` at a line end, `require.main === module` | all now; 0 at the end |
| `patterns.js` | A `/` that divides and one that begins a pattern, after a name, a `)` and the `)` of an `if` | all |
| `words.js` | `#!`, `process.argv` given the program's words | all now; 0 at the end |
| `modules.mjs` | `import ... from "node:path"`, `export function` | all now; 1 at the end |
| `counting.js` | `/`, `Math.floor(a / b)`, `%` below zero, `Math.round(-2.5)`, `0.1 + 0.2`, `6 / 2`, a factorial of 15 through `exact` | 0 |
| `strings.js` | Texts between back quotes, `+` with numbers, the text methods, `padStart`, `split` and `join` | 0 |
| `arrays.js` | `push` to `splice`, `map`, `filter`, `forEach`, `reduce`, the three `sort` forms, `slice`, spread, destructuring; one `console.log(xs)` (`.expect`) | 0 |
| `records.js` | Records named from a variable and from an array, an object as a dict, a `Map` with `get(k) \|\| 0`, `for...in`, `Object.keys` | 0 |
| `shapes.js` | Classes: a constructor, field lines, methods calling methods, a list of objects | 0 |
| `control.js` | Every `for`, `while`, `do while`, `switch` with cases together, `? :` both ways, `if (x)` of each type | 0 |
| `failures.js` | `throw new Error`, `try` and `catch`, `e.message`, an error raised through another function, `parseInt` | 0 |
| `kept_js.js` | A closure counter, a getter, a pattern, a bitwise hash, a kept name read from Zeno, an `async main()` called at the end | each counted |

## 5. The docs

In the project's own plain English, each rule as **The rule.** /
**Why.** / **Not chosen.**, test names that read as sentences, and
commit messages as the log has them.

- **`docs/convert-js.md`**, section by section as `convert-c.md`. *What
  it does not promise:* a sum that crosses 2\*\*53 inside one line and
  comes back; a division by zero (`Infinity` there, `ZeroDivisionError`
  here: loud); an item past the end of a list or a key not there
  (`undefined` there, an error here: loud); a key of an object that
  reads as a whole number, which JavaScript puts first; `length` and
  `charCodeAt` of letters past the first 65536; what is still waiting
  in Node when the last line has run; a name read before its `let`.
- **Decisions chapter 64**: 64.1 pieces and the line end; 64.2 a whole
  number is an `int`, and 2\*\*53 is loud (every number a float, every
  whole number an `int` unchecked, or `int` with `exact` where it can
  grow: the last chosen); 64.3 a float is shown as JavaScript shows it;
  64.4 `console.log` of a list is a note; 64.5 a record is a class only
  with a sure name; 64.6 `Map`, and an object used as one, are a dict;
  64.7 the block gives what it exports; 64.8 a promise is waited for, a
  timer is not; 64.9 `import` lines; 64.10 the 32-bit operators are
  kept for now; 64.11 notes; 64.12 not promised; 64.13 how it is
  checked; 64.14 left for later. 62.21 has "TypeScript and JavaScript"
  struck, as C was.
- **`docs/releases/0.9.0.md`**: a paragraph after the one for C.
- **`docs/missing.md`**: "...and of JavaScript (`convert-js.md`,
  chapter 64). TypeScript is the next language it is to read."
- **The book**: a chapter in a later commit, as for the two before
  (`aedd255`, `b666eb0`).

## 6. The steps, each built and tested alone

0. **Measure first**, in a scratch file: how `zeno run` shows `3.0`,
   `1e21`, `1e16`, `0.00001` and `1e-7`; `7 / 2` of two ints; `-7 % 2`;
   `{-255:x}`; whether `sort(by)` keeps equal items in order; `==` of two
   objects; the status an uncaught error ends with. What differs from
   this plan changes a rule, not the promise. *(The block's part is
   measured, above.)*
1. **The lexer.** **Done.**
2. **`pieces`.** **Done**: a file with no `;` is cut as the same file with
   every `;` written.
3. **The command and the whole-file way.** **Done**: every file of
   JavaScript is kept whole, and runs.
4. **The parser.** **Done**: each construct of section 1 reads into the
   tree; each kept construct gives its line and words; a piece not used
   up keeps the whole file. Building it mended four places where
   `pieces` cut wrongly: a keyword after a dot (`Symbol.for(k)`) is a
   field, not a head; an Allman `{` after `function f(a)` belongs to the
   function; `if (a) b(); else c()` and `do a++; while (a)` are one
   piece each; and `export { a } from './m.js'` is not a block.
5. **Units, the block and `spread`**, with nothing yet written as Zeno
   but `console.log` of a literal: the exports, the steps, the names
   read from Zeno, the `return` for a promise. *Check:* `kept_js.js`
   runs right with each piece kept one by one.
6. **Expressions and numbers**: `expr`, `Int { grown }`, `exact`,
   `shown`, the helpers. *Check:* `counting.js`.
7. **Statements, functions, the rounds, one piece kept at a time, the
   checker.** *Check:* `control.js`, `nosemicolons.js` with `// kept: 0`.
8. **Texts and lists.** *Check:* `strings.js`, `arrays.js`.
9. **Classes, records, dicts, `Map`.** *Check:* `shapes.js`,
   `records.js`.
10. **Errors, `require`, `import` and `export`, warnings.** *Check:*
    `failures.js`, `modules.mjs`, `till.js` with `// kept: 1`.
11. **The docs** of section 5. *Check:* `cargo test convert` and
    `python3 tools/convert.py` pass whole.

## 7. What TypeScript adds, after

- The same four files. The tokens and tree are the same; the parser
  learns `: T` on parameters, declarations and results, `interface`,
  `type`, `enum`, `<T>`, `as`, `!`, `?` on a parameter, `public`,
  `private`, `readonly`, and parameters that are fields.
- The written types fill the place left empty for JavaScript: `number`
  is still `int` or `float` by what the program does (the type does not
  say which), `string`, `boolean`, `T[]`, `Record<string, T>` and
  `Map<K, V>`, `T | null`, and **an `interface` or a `type` of an
  object gives a record its name**, which removes most of the "no sure
  name" keeps. `enum` is an enum of Zeno with numbers (chapter 35).
- A kept piece must be JavaScript for the block, so the converter takes
  the types out of kept text by the byte places the tokens carry,
  leaving blanks so the lines keep their numbers. What cannot be taken
  out so (`enum`, `namespace`, a parameter that is a field) keeps the
  whole file, run with `node.module("./x.ts")` where the Node there can
  read TypeScript.
- `tools/convert.py` runs `.ts` with a Node that takes types out (22.18
  or later), and the workflow pins it.
