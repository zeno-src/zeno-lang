# Blood in Zeno

[Blood](https://blood-lang.org) is a language with a compiler of its
own. Zeno takes its code as it is: a `.blood` file runs with
`zeno run`, a Zeno program imports one as it imports a file of Zeno, a
block of Blood can stand in a `.zeno` file, and Blood can call the
functions of the program it is in. It came in 0.102.

```zeno
import blood
import scores

print(scores.best("ann,5\nbob,3\nann,4\n", 1))
try {
    scores.best("ann,five\n", 1)
} except scores.Malformed as e {
    print("not a number, at", e.at)
}
```

```
ann 9

not a number, at 0
```

Here `scores` is the file `scores.blood`, and nothing in it was written
for Zeno. The whole of it is in [`tools/blood`](../tools/blood), with
the other programs of this page. The decisions behind it are chapter
170 of [`decisions.md`](decisions.md).

## What it needs

**Blood 0.0.30.** Blood changes with each release, so a version of Zeno
speaks to one version of Blood. Zeno looks for its compiler in this
order, and says so when there is none:

1. the one `ZENO_BLOOD` names,
2. `blood` on the path,
3. where Blood's installer puts it, in `~/.blood` (`%LOCALAPPDATA%` on
   Windows).

If the one it finds is of another version, and 0.0.30 is installed
beside it (`blood toolchain install 0.0.30`), Zeno has it start that one.

**A C compiler**, as for [`import c`](c.md) and `zeno build`. A `.blood`
file that is run by itself needs none.

A program with no Blood in it needs neither, and is what it was.

## A whole file of Blood

```sh
zeno run app.blood one two      # its `main`, with two words of its own
zeno check app.blood
zeno test app.blood             # --only TEXT picks tests by name
zeno build app.blood -o app     # --release too
zeno test shop/package.blood    # the whole package
```

Each is Blood's own command, so what is printed and the exit code are
Blood's. Zeno does not read the file. That is why every file that is
right for Blood is right here: seven kinds of line mean one thing in
Blood and another in Zeno (`7 / 2` is 3 there and 3.5 here), and no one
reader could be right about both.

`zeno test` with no file named goes through the `.zeno` files, as
before. Name a `.blood` file to test it.

## Importing a file of Blood

`import blood` at the top of a file is what asks for it. Then
`import scores` reads `scores.zeno` if there is one, and `scores.blood`
if there is not. `import shop.cart` reads `shop/cart.blood`.

Zeno asks Blood's compiler what the file declares, and the module has

| Blood | Zeno |
|---|---|
| `pub fn best(...)` | `scores.best(...)` |
| `pub struct Entry { name: str }` | a class, `scores.Entry("ann")` |
| `pub fn Entry.line(e: Entry)` | a method, `entry.line()` |
| `pub fn Entry.new()`, which takes no `Entry` | `scores.Entry_new()` |
| `pub enum Shape { Dot, Box { w: u64 } }` | an enum, for `match` |
| `pub const LIMIT: u64` | `scores.LIMIT` |
| `fails { std.Malformed }`, or a `Result` | `raises Malformed` |

The checker knows all of it before the program runs, so a wrong
argument is a mistake `zeno check` finds.

### Values

| Blood | Zeno |
|---|---|
| `i64` | `int` |
| `u8` to `u64`, `i8` to `i32` | the same |
| `f64`, `f32` | `float`, `f32` |
| `bool`, `str` | the same |
| `[T]`, `Vec<T>`, `Set<T>`, `std.bytes.Bytes` | `list[T]` |
| `Map<K, V>` | `dict[K, V]`, where a key that is a number is an `int` |
| `Option<T>` | `T or none` |
| `Box<T>` | `T` |
| `type Percent = u64 where self <= 100` | `u64`, and a number that is too big stops the call |
| a function that gives `(A, B)` | two values: `let a, b = ...` |

Values are copied as they go across. A parameter that Blood marks `mut`
is changed in place on both sides:

```zeno
let numbers: list[u64] = [7]
kinds.fill(numbers, 3)
print(numbers)          # [7, 0, 1, 2]
```

### Names

A name that is a word of Zeno has a `_` after it: `fn function` is
`function_`. An error of Blood named `Error` has its file's name in
front, `ScoresError`, because `except Error` already catches everything.
Two enums of one file that share a case have it as `Bad_Empty` and
`Tree_Empty`.

### Errors

An error that is a struct is raised as that class. One that is an enum
is raised as a class with the enum in it, since Zeno raises objects:

```zeno
try {
    kinds.fussy(0)
} except kinds.BadFailed as e {
    print(e.reason)     # Empty
}
```

Where Blood stops (it divides by zero, or asks for an item that is not
there), Zeno raises an `Error`, and the program goes on if it is caught:

```
error: uncaught Error: Blood stopped: division by zero, at line 90 of kinds.blood
```

Like a sum that is too big, this may come of any call, so a function
does not have to say `raises` for it.

### What a function needs

Blood says what a function uses of the system in `needs`. A call from
Zeno provides the real one for everything in `std.sys` and `std.tasks`,
and the `default` of any other service that has one.

## A block of Blood

```zeno
import blood

let words = inline blood {
    pub struct Word { text: str, count: u64 }

    pub fn counted(text: str) -> Vec<Word> {
        ...
    }
}

for word in words.counted("a b a") {
    print(word.text, word.count)
}
```

A block is a file of Blood written in the `.zeno` file, and `words` is
the module it is. So it stands at the top of the file, as the value of
a `let`. A mistake in it is shown at its own line. Its namespace is the
name of the `let`, unless it begins with a `namespace` line.

[`inline.md`](inline.md) says where a block begins and ends.

## Blood that calls Zeno

The functions of the `.zeno` file are a service, `zeno.App`. A function
of Blood that says it needs that service calls them:

```zeno
import blood

let shop = inline blood {
    pub fn total(prices: [f64]) -> f64 needs { zeno.App } {
        let sum = 0.0
        for price in prices { sum += zeno.App.taxed(price) }
        sum
    }
    pub fn safe(name: str) -> str needs { zeno.App } {
        zeno.App.label(name) catch { zeno.Error { kind, message } => "no label: $message" }
    }
}

function taxed(price: float) -> float { return price * 1.1 }

function label(name: str) -> str raises ValueError {
    if name == "" {
        raise ValueError("a label has a name")
    }
    return "<" + name + ">"
}

print(shop.total([1.0, 2.0]), shop.safe(""))
```

- The function is at the top of the file that imports the Blood, and
  says the type of each parameter. Numbers, `bool`, `str`, and lists,
  dicts and `or none` of those go across.
- A function that says `raises` can fail in Blood with `zeno.Error`,
  which has the `kind` and the `message`. If Blood passes it on, Zeno
  raises the error it was, and `except` finds it by its own class.
- A function that does not say `raises`, and raises all the same,
  stops the call of Blood, and the error goes on in Zeno.
- Either may call the other again from inside a call.

Such a call costs more than others, about a tenth of a millisecond,
because Blood runs on a thread of its own while Zeno answers.

## Packages of Blood

A file that is in a package (a folder with a `package.blood`) is built
as part of it, with its other files, the C it names, and the packages
of its workspace that it depends on. Nothing is written in the package:
Zeno works on a copy. What the package does not mark `pub` stays its
own.

A package can bring any Blood library there is. Where a function of it
cannot be called from Zeno, write one that can beside it, in Blood:

```blood
namespace report

pub fn rows(text: str) -> u64 fails { csv.Error } {
    csv.count_rows(std.bytes.of_str(text), csv.Options.rfc4180())?
}
```

## What does not go across

Zeno says why where a program names one of these:

- a generic function: what is built is built for types that are known;
- a parameter that is a function, or an array of a fixed length;
- a struct with a `priv` field, or one that is `linear`, such as an open
  file: only Blood may make or take apart a value of it;
- a number, a text or an enum that is `mut`: Zeno does not change those
  in place;
- an `Option` of an `Option`, and a pair inside a list.

A text of Zeno has no zero byte in it. A text of Blood that has one is
an error when it arrives: give it as a `Vec<u8>`.

## Where it works

`zeno run`, `zeno run --vm`, `zeno test` and `zeno build` on Linux, macOS
and Windows, where Blood has a compiler. On Windows a program that is
built has its Blood in a `.dll` beside it, and the two go together.

`--llvm`, `--target`, `--web`, `--firmware`, `--no-collector`,
`memory owned` and boards refuse it, and say so.

## How it is done

1. [`src/modules.rs`](../src/modules.rs) finds a `.blood` file, or a
   block, where a module should be, and asks
   [`src/blood.rs`](../src/blood.rs) for the module of Zeno it is.
2. `blood.rs` has Blood's compiler check the file (`blood check`), list
   what it declares (`blood map --sig`) and show each type (`blood show`).
3. [`src/blood_write.rs`](../src/blood_write.rs) writes a module of Zeno
   with a function for each function, and a file of Blood with a
   function of C for each, which calls it.
4. To everything after `modules.rs`, that module is a file of Zeno that
   calls a library with `c.library`. The library is built by Blood when
   the program first needs it: one that is loaded for `zeno run`, and
   one that is linked in for `zeno build`.
5. Plain numbers, and lists of them, are given as C has them. Anything
   else is written as bytes on one side and read on the other
   ([`library/blood.zeno`](../library/blood.zeno)).

What is made is kept in Zeno's cache under a number worked out from
everything it was made from, so a file that has not changed is not
compiled again. [`tools/blood.py`](../tools/blood.py) tries all of this,
with Blood's own examples and programs.
