# JSON: text that other programs read and write

A page asks a server for prices, and the server answers in JSON. A
program keeps its settings in a file, and the file is JSON. It is the
text that programs hand each other, and the `json` module reads it
and writes it.

```zeno
import json

let data = json.parse("{\"name\": \"Ada\", \"age\": 36, \"tags\": [\"a\", \"b\"]}")
let name: str = data["name"]
print(name, data["age"] + 1)
for tag in data["tags"] {
    print(tag.upper())
}
```

```
Ada 37
A
B
```

The module has two functions, and the first has two forms.

| | |
|---|---|
| `json.parse(text)` | the value the text describes. A `ValueError` if the text is not JSON |
| `json.parse(text, Class)` | a new object of the class, read from the text, each field held to its type. A `ValueError` if the text does not fit (0.36) |
| `json.write(value)` | the value as JSON text, on one line |

`json.write` and `json.parse(text, Class)` work in every build too:
C, LLVM, firmware, no collector, `--minimal`, and a board.

## What `json.parse` gives

JSON has six kinds of value, and each is a value Zeno already has:

| In the JSON | In Zeno |
|---|---|
| `{"name": "Ada", "age": 36}` | a dict |
| `[1, 2, 3]` | a list |
| `"text"` | a str |
| `12` | an int |
| `12.5` | a float |
| `true`, `false` | a bool |
| `null` | `none` |

Two of those rows need a second sentence.

**A number with nothing after the point is an int.** JSON has one
kind of number and Zeno has two. `12` is an int, and so is `12.0`,
because many programs write a whole price as `2` one day and `2.0`
the next and mean nothing by it. Where a float is wanted whatever
came, say so: `float(data["price"])` (18.3).

**A member that is `null` is left out of the dict.** A dict in Zeno
holds no `none` ([`dict.md`](dict.md)): `get` gives `none` for a key
that is not there, and that is already how a program asks "is there
one?". So `{"note": null}` is a dict with no `note`, and
`data.get("note")` is `none`, as it would be had the member not been
written (18.4). In a list, `null` is `none`: `[1, null]` has two
items.

## The type is known when the program runs

Zeno works out types before a program runs, and it cannot work out
what is in a text that arrives later. So what `json.parse` gives has
no type the checker knows, as a variable has when its type is left
out ([`checker.md`](checker.md)). Everything can be asked of it, and
what is wrong is found when the line runs:

```zeno
let data = json.parse("{\"age\": \"thirty\"}")
print(data["age"] + 1)
```

```
error: `+` does not work between a str and an int
```

Say the type where the value leaves the JSON, and the rest of the
program is checked as usual:

```zeno
let age: int = data["age"]
```

Two things follow from this.

**Strict mode refuses `json.parse(text)`.** A file that begins
`strict`, and every `zeno build`, wants each type before the program
runs. The message is the one for any value of unknown type. Read
into a class instead, below: its types are known.

**A dict from JSON can hold values of several types.** One written
in a program cannot: `["name": "Ada", "age": 36]` is refused,
because the checker gives the values of a dict one type. The dict
`json.parse` makes is not seen by the checker, and holds what the
text holds.

## Reading into a class

Say what the text should hold with a class, and give the class's
name as the second argument:

```zeno
import json

class Wanted {
    setpoint: int or none
    on: bool or none
}

class Reading {
    name: str
    volts: float
    last: list[int] = []
}

let wanted = json.parse("{\"setpoint\": 11500}", Wanted)
print(wanted.setpoint, wanted.on)
let reading = json.parse("{\"name\": \"A\", \"volts\": 12, \"colour\": \"red\"}", Reading)
print(reading.name, reading.volts, reading.last)
```

```
11500 none
A 12.0 []
```

What the checker knows of the class is what the text is held to,
field by field, in the order the class declares them:

- **A member the text has** is held to the field's type. A member
  that is `null` counts as not there (18.4).
- **A member the text has not** gives the field's default, worked out
  afresh for each object as the constructor does; else `none` for a
  field that is `T or none`; else the text does not fit.
- **A member the class has no field for** is passed over. A name
  written twice: the last one counts.
- **Numbers.** An `int` takes a whole number, a sized number one in
  its range (`u8` 0 to 255). A `float` takes any number but one so
  large that it reads as an infinity (`1e999`): that would be a
  float no JSON can be written from again. An `f32` takes any up to
  its largest, rounded as `f32(x)` rounds. `-0.0` is read as `0.0`, as
  `json.parse(text)` reads it. A `u64` is not read: the reader reads
  every number as a double, which does not hold one whole, and
  `json.write` refuses one too.
- **Text** is a `str`. A `str` of a build cannot hold a zero, so a
  text with `\u0000` in it is refused wherever it is taken: in a
  field, an item of a list, a name or a value of a `dict[str, T]`. Text
  that is passed over may hold one.
- **Lists, dicts and classes** are held the same way, item by item:
  a `list[T]` takes a list, a `list[T, N]` a list of exactly N, a
  `dict[str, T]` an object, and a field of another class an object
  read into that class.
- **No more than 32 lists and objects open at once**, the object at
  the top being the first. A text nested deeper is refused before
  any of it is read, so a text from outside cannot use up the stack.

Each way a text can fail to fit has its message, the same in every
build and every target:

```
this text is not JSON: `{"setpoint": 1`
a Wanted is read from an object, and the JSON is a list
`setpoint` of Wanted should be an int, and the JSON has text
`setpoint` of Wanted should be an int, and the JSON has 12.5
`address` of Settings should be a u8, and the JSON has 300
`gain` of Loop should be an f32, and the JSON has 1e300
`volts` of Reading should be a float, and the JSON has inf
`mac` of Settings should be a list of 6, and the JSON has a list of 5
an item of `last` of Status should be an int, and the JSON has true
the JSON has no `name`, which Reading needs
`name` of Reading should be text, and the JSON has text with a zero in it
the JSON is nested deeper than 32
```

What the JSON has is said by its kind (`text`, `a list`, `an
object`, `null`, `true`, `false`) or by the number as Zeno prints it;
text from outside is never quoted back but in the first message,
which cuts it at 30 characters. A class of another module is named
as the program would write it there (`http.Wanted`).

The call raises `ValueError` as a value, as `int(text)` does: the
text comes from outside, so a function that reads it says `raises
ValueError` or catches it, and in a firmware build it can be caught.
With no collector the object belongs where it is put, as a
constructor's, and a text refused half way leaves nothing behind. An
error nobody catches is told at the line of the `json.parse`, in
every build.

A field that owns what it holds is read as it says: `frames: owned
list[Frame]` of an `owned class Frame` takes a list of objects, each
read into a new `Frame` that the list owns. A build with a collector
keeps no dict of an `owned class`, so it refuses `owned dict[str,
Frame]` at the `json.parse` that would make one, as it refuses one the
program makes itself.

The second argument is a class's name, written there:
`json.parse(text, make)` with `let make = Wanted` is refused, since
the class is not known from a value. The checker refuses a class it
cannot fill, naming the field:

```
`speed` of Motor is a quantity in rpm, which JSON cannot fill
`keys` of Table is a `dict[int, str]`, and JSON fills a dict only when its keys are `str`
`Port` is a `Resource`, which is not read from JSON: its `release` would run for something nobody took
`Settings` has the private field `key`, which only the file that declares the class can fill
```

A dict whose keys are not `str` is written as JSON, with its keys as
text, and not read back: the key `"7"` of a `dict[int, str]` would be
a second rule of reading.

## What `json.write` takes

What `json.parse` gives, and objects:

```zeno
class Line {
    item: str
    count: int
}

class Order {
    who: str
    lines: list[Line]
    note: str or none
}

print(json.write(Order("Ada", [Line("tea", 2), Line("milk", 1)], none)))
```

```
{"who":"Ada","lines":[{"item":"tea","count":2},{"item":"milk","count":1}],"note":null}
```

An object is written as JSON calls an object: each field by its
name, in the order the class declares them. That is how a program
writes JSON with a str here and an int there. It declares a class
that says so, and the checker then holds every `Order` to it (18.2).

A dict is written with its keys as text (`[7: "seven"]` is
`{"7":"seven"}`). A float that is whole keeps its `.0`, and an `f32`
is written as `print` shows it. A quantity is refused, because JSON
has no units and the reader would not know whether `3.3` was volts:
write the number, and put the unit in the name. A function, a pin or
an element has no JSON to be.

In a build these are known before the program runs, so the build
refuses them, naming the field: "JSON has no units, and `speed` of
Motor is a quantity in rpm". `zeno run` says the same when the line
runs.

**An infinity or a NaN** has no JSON: "JSON has no way to write
inf". That is a mistake of the program, as `int(x)` of one is, so no
`raises` is asked: `zeno run` and an ordinary build raise a
`ValueError`, and a firmware build stops there. A board whose
readings may be NaN asks before it writes, with `x - x == 0.0`, which
holds for every float but an infinity and a NaN.

## With a page

```zeno
import web
import json

let list = web.element("#prices")

function show(status: int, body: str) {
    if status != 200 {
        list.text = f"could not get the prices ({status})"
        return
    }
    for name, price in json.parse(body)["prices"] {
        list.append(web.create("li", f"{name}: {price}"))
    }
}

web.fetch("prices.json", show)

test "a 404 says so" {
    show(404, "")
    assert list.text == "could not get the prices (404)"
}
```

`web.fetch` hands over text ([`web.md`](web.md)), and `json.parse`
makes values of it. To send, `web.post("/orders",
json.write(order), done)`.

## How it is built

Zeno had a JSON reader already. The language server talks JSON to
the editor ([`lsp.md`](lsp.md)), and `src/json.rs` is its reader and
writer: a hundred and fifty lines, since JSON is six kinds of value.

So the module is two functions in `src/builtins.rs`. `json_parse`
reads the text with `Json::parse` and walks the result
(`from_json`), making a Zeno value of each part. `json_write` goes
the other way (`to_json`), and writes whole numbers itself so that
an int too big for a float is still exact.

Both engines call the same two functions, as they do for every
built-in ([`library.md`](library.md)).

**Reading into a class** is one rewrite before any engine, as
`extend`'s is: the checker turns `json.parse(text, Wanted)` into a
hidden call, `json..fit(text, reader, SHAPE, Wanted, ...)`, and adds to
the program a reader for each class, written in Zeno, over a few
built-ins that read a piece of the text each (`src/json_fit.rs`). The
interpreter, the VM and the builds of C and LLVM call that reader, so
what they do is one program; in C its built-ins are a piece of the
runtime (`ZENO_JSON_READ`). The text is gone over twice, once to see
that it is JSON at all, with the depth counted, then to fit it, so
that a text that is not JSON is said to be so before a field is
looked at. The thirteen targets have the class as a value at run
time: they are given SHAPE, a line of words the checker writes from
the types (each class met, each of its fields, its type), and each
runtime has one function that parses the text with the limit of 32
and fits what it got to SHAPE, making each object with the class
value, which carries its defaults.

**Writing in a build** is a function for each type written, made by
the compiler, over a piece (`ZENO_JSON_WRITE`). Each goes over the
value twice: first counting the bytes, then writing them into a text
of that length, taken once. No text grows, so none is copied.

## What is left out

- **An enum**, either way, by its case's name.
- **A list or a number at the top.** `json.parse(text, list[int])`
  would need a type as an argument; a class with one field does it.
- **A generic class** as the second argument.
- **Where the mistake is.** "This text is not JSON" shows how the
  text begins, and not the place where it went wrong.
- **Layout.** `json.write` writes one line. There is no version
  with line breaks for people to read.
- **`json.parse(text)` alone in a build**, for the reason above: it
  needs every type first. Read into a class.
- **Very large whole numbers.** A whole number past 9 thousand
  million million is read as a float, because the reader reads
  every number as one. So a `u64` field is refused both ways.

## Things to try

1. Parse `{"a": 1, "a": 2}`. Which value does the dict have? Look
   at `from_json` and `Dict::set` and say why. What do other
   languages do?
2. `json.parse("[1, 2.0, 2.5]")` gives an int, an int and a float.
   Write a function `number(value) -> float` that takes any of them.
   Why does Zeno not turn all three into floats?
3. Write a class `Reading` with a `float` and a `str`, and write a
   list of them with `json.write`. Parse the text again. What do you
   get back, and what would you have to write to get `Reading`s?
4. Make `json.write` refuse a dict with an int key, with a message
   that says what to write. Is that better or worse than writing
   `"7"`? Decision 18.2 chose; write the case for the other side.
5. Find where `json.parse` says "this text is not JSON". `Reader`
   in `src/json.rs` knows how far it got (`at`). Hand that back and
   put it in the message.
6. Read the same text into a class with `json.parse(text, Order)`,
   and give it `"count": "two"`. Find the message in
   `src/builtins.rs`, in `src/runtime.c` and in `jsonFit` of
   `src/runtime.js`. Why must the three say the same words?
7. A member written twice, `{"on": true, "on": false}`: the last one
   counts. Why does that need the C reader to note where each member
   is, and fit the fields only after?
