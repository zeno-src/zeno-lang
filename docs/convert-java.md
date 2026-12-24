# A file of Java written again as Zeno: `zeno convert`

`zeno convert` reads Java as well as Python ([`convert.md`](convert.md)),
C ([`convert-c.md`](convert-c.md)) and JavaScript
([`convert-js.md`](convert-js.md)):

```sh
zeno convert Words.java
```

It writes `Words.zeno` beside it, and says what it did:

```
Wrote Words.zeno from Words.java.
  8 pieces: 7 written as Zeno, 1 kept as Java.

  Where Zeno does otherwise than Java (3 lines; each kind has a `# convert:` comment at its first):
    the tests and changes of letters know a to z only: lines 24, 53, 55

  Kept as Java, in the `inline java` block:
    line 27, method `counts`: a reference to a method (`::`) (line 30)

  Run it with `zeno run Words.zeno`. It prints what `java Words.java` prints,
  but for the notes above.
```

The promise is the one it makes for the other three: **what is written
is never silently wrong**. What it can say in Zeno it says in Zeno.
What it cannot, it keeps as Java, in an [`inline java`](inline.md)
block that the Zeno calls. So what it writes always runs, prints what
`java Words.java` printed but for the notes, and the work left is to
make the block smaller.

The decisions behind it are chapter 65 of [`decisions.md`](decisions.md).

## An example

`Words.java` (it is in [`tools/convert`](../tools/convert), and is
checked on every push):

```java
// kept: 1
import java.util.HashMap;
import java.util.Map;

// Counting words and letters. A `HashMap` gone through keeps the order of
// its hashes, which Zeno's dict does not, so that part is kept.
public class Words {
    static String text = "the quick brown fox jumps over the lazy dog the end";

    static int vowels(String word) {
        int found = 0;
        for (char c : word.toCharArray()) {
            if ("aeiou".indexOf(c) >= 0) {
                found++;
            }
        }
        return found;
    }

    static String capitalized(String word) {
        if (word.isEmpty()) {
            return word;
        }
        return Character.toUpperCase(word.charAt(0)) + word.substring(1);
    }

    static void counts(String line) {
        Map<String, Integer> seen = new HashMap<>();
        for (String word : line.split(" ")) {
            seen.merge(word, 1, Integer::sum);
        }
        for (Map.Entry<String, Integer> entry : seen.entrySet()) {
            if (entry.getValue() > 1) {
                System.out.println(entry.getKey() + " " + entry.getValue());
            }
        }
    }

    static String reversed(String word) {
        String out = "";
        for (int i = word.length() - 1; i >= 0; i--) {
            out += word.charAt(i);
        }
        return out;
    }

    public static void main(String[] args) {
        System.out.println(capitalized("hello") + " " + reversed("stressed"));
        System.out.println("vowels: " + vowels(text));
        int digits = 0;
        int upper = 0;
        for (char c : "Route 66 to LA".toCharArray()) {
            if (Character.isDigit(c)) {
                digits++;
            } else if (Character.isUpperCase(c)) {
                upper++;
            }
        }
        System.out.println(digits + " digits, " + upper + " capitals");
        counts(text);
        System.out.println(text.contains("fox") + " " + text.startsWith("the") + " " + text.indexOf("lazy"));
        System.out.println(text.replace("the", "a").trim());
    }
}
```

`zeno convert Words.java` writes (the helpers for letters cut short
here):

```zeno
# kept: 1

import java

let java_part = inline java {
    import java.util.HashMap;
    import java.util.Map;

    static void counts(String line) {
        Map<String, Integer> seen = new HashMap<>();
        for (String word : line.split(" ")) {
            seen.merge(word, 1, Integer::sum);
        }
        for (Map.Entry<String, Integer> entry : seen.entrySet()) {
            if (entry.getValue() > 1) {
                System.out.println(entry.getKey() + " " + entry.getValue());
            }
        }
    }
}

# `indexOf`: where the part is in the text, or -1.
function index_of(text: str, part: str) -> int {
    let at = text.find(part)
    if at is none {
        return -1
    }
    return at
}

# The tests of `Character`, on the letters of ASCII.
function is_digit(letter: str) -> bool {
    return letter >= "0" and letter <= "9"
}

...

# Counting words and letters. A `HashMap` gone through keeps the order of
# its hashes, which Zeno's dict does not, so that part is kept.
var text = "the quick brown fox jumps over the lazy dog the end"

function vowels(word: str) -> int {
    var found = 0
    for c in word {
        if index_of("aeiou", c) >= 0 {
            found += 1
        }
    }
    return found
}

function capitalized(word: str) -> str {
    if len(word) == 0 {
        return word
    }
    # convert: the tests and changes of letters know a to z only. Java's know every
    # letter of Unicode.
    return f"{to_upper(word[0])}{word.slice(1, len(word))}"
}

# Method `counts` is kept as Java, in the block above.

function reversed(word: str) -> str {
    var out = ""
    for i in range(len(word) - 1, -1, -1) {
        out += word[i]
    }
    return out
}

function main() {
    print(f"{capitalized('hello')} {reversed('stressed')}")
    print(f"vowels: {vowels(text)}")
    var digits = 0
    var upper = 0
    for c in "Route 66 to LA" {
        if is_digit(c) {
            digits += 1
        } else if is_upper(c) {
            upper += 1
        }
    }
    print(f"{digits} digits, {upper} capitals")
    java_part.counts(text)
    print(f"{'fox' in text} {text.starts_with('the')} {index_of(text, 'lazy')}")
    print(text.replace("the", "a").strip())
}

main()
```

Both print the same six lines. The one kept method is the one that
goes through a `HashMap`: Java gives its keys in the order of their
hashes, and Zeno's dict in the order they were put in, so writing it
as Zeno would print the same counts in another order.

## Pieces, and what becomes of each

A program of Java is one class with a `main`, and its members are the
pieces: each method, each field, each class or interface beside it.

| Piece | Written as |
|---|---|
| `static int f(int a, String b) { ... }` | `function f(a: int, b: str) -> int { ... }` |
| `static final int N = 10;` | `let N = 10` |
| `static int count = 0;` | `var count = 0` |
| `public static void main(String[] args)` | `function main(args: list[str])`, called at the end with `program.arguments()`; `function main()` when it does not read `args` |
| A class with fields and a constructor that sets them | `class K { ... }`, a field for each field, a method for each method. `new K(1, 2)` is `K(x=1, y=2)`, the fields named from the constructor |
| `class V implements Comparable<V>` with `int compareTo(V other)` | `class V is Ordered`, its `compareTo` written `compare` ([`operators.md`](operators.md)), and every call of it too; `Collections.sort(list)` of such objects is `sort_objects(list)`, written in the file |
| `interface`, `enum`, `record`, a class that extends another, any other `implements` | Kept |
| `import java.util.*;` | Nothing in the Zeno; it goes to the top of the block, where kept code needs it |
| `package` | Nothing |

`Main.f(x)`, the main class naming its own member, is `f(x)`. A method
whose name is a word of Zeno (`sum`, `print`, `in`) gets a `_` at its
end. Comments are kept where they were; the comment at the top of the
file stays at the top.

When the file is not one class with a `main` that is `static` all
through, nothing is cut: the whole file is kept, in one block, and the
Zeno calls its `main` (below).

## Types

| Java | Zeno |
|---|---|
| `int`, `long` | `int` |
| `double` | `float` |
| `boolean` | `bool` |
| `char` | `str`, of one letter |
| `String` | `str` |
| `int[]`, `String[][]` | `list[int]`, `list[list[str]]` |
| `List<T>`, `ArrayList<T>` | `list[...]` |
| `Map<K, V>` as `HashMap`, `LinkedHashMap`, `TreeMap` | `dict[...]` |
| `Set<T>` as `HashSet`, `LinkedHashSet`, `TreeSet`, of texts, letters or whole numbers, since 0.84 | `sets.Set[...]`, of the module `sets` ([`sets.md`](sets.md)) |
| `StringBuilder` | `str`, in a `var` |
| An `interface` of the file with methods and nothing else, since 0.90 | An `interface` of Zeno |
| `class C implements Shape` of an interface of the file, since 0.90 | `class C is Shape` |
| `Shape s = c ? new Circle(r) : new Square(n)`, where both implement `Shape`, since 0.91 | `let s: Shape = if c { Circle(...) } else { Square(...) }` |
| `try { } catch (NumberFormatException e) { }`, since 0.92 | `try { } except ValueError { }` |
| `s.split(",")` by a text written out that is no pattern, since 0.93 | `java_split(s, ",")`, a helper that drops the empty texts at the end, as Java does |
| `m.merge(k, 1, Integer::sum)`, also `Long::sum`, since 0.93 | `m[k] = m.get(k, 0) + 1` (through `i32.wrap` for an `int`) |
| `xs.stream().mapToInt(Integer::intValue).sum()`, `mapToLong(Long::longValue)`, since 0.93 | `sum(xs)` (through `i32.wrap` for `mapToInt`) |
| `catch` of `ArithmeticException`, of `IndexOutOfBoundsException` and its kinds, of `Exception`, `RuntimeException` or `Throwable` | `except ZeroDivisionError`, `except IndexError`, `except` with no kind |
| `Integer`, `Double` and the other boxes | What they box |
| `byte`, `short`, `float` | Kept: Zeno has no number of their size |

### Sums

- **An `int` goes round at 32 bits** in Java, and Zeno's `int` holds 64.
  So the converter knows of each value whether it is the one Java has,
  or only one with the same low 32 bits (after a `*` or a `<<`). Where a
  value of the second kind is stored, compared, divided or printed, it
  is put through `i32.wrap( )`, which goes round as Java does. A `+` or
  `-` is taken to stay inside 32 bits (below).
- **A `long`** is Zeno's `int`, which stops the program where Java's
  would go round.
- **`/` and `%` of whole numbers** take the quotient toward zero in
  Java, and down in Zeno: `-7 / 2` is -3 there and -4 here. When neither
  side can be below zero they are `//` and `%`; otherwise the helpers
  `java_divide` and `java_remainder` are written, which do what Java
  does.
- **`<<`, `>>`, `>>>`**: the count is cut to 5 bits for an `int` and 6
  for a `long`, as Java cuts it. `x >>> c` of an `int` is
  `(x & 0xFFFFFFFF) >> c`.
- **A `char` in a sum** is its number, `c.code()`; `(char) n` is
  `char(n)`.
- **`Math.max`, `min`, `abs`, `sqrt`, `pow`, `floor`, `ceil`, `round`**
  are what Zeno has of each. `Math.random` is kept.
- **A cast** between `int`, `long`, `double` and `char` is what Java
  does: `(int) 2.7` is 2, `(int) someLong` goes round.

### Texts

`length`, `charAt`, `isEmpty`, `substring`, `indexOf` (a helper that
gives -1, and takes a `char` as well as a text), `contains`,
`startsWith`, `endsWith`, `toUpperCase`, `toLowerCase`, `trim`,
`replace` (every time, as Java's does), `split` by a text, `equals`,
`String.join`, `String.valueOf`, `Integer.parseInt`,
`toCharArray` in a `for`. `+` of a text and anything is an f-string.
`Character.isDigit`, `isLetter`, `isUpperCase` and the rest are helpers
that know the letters of ASCII (a note says so).

A `StringBuilder` is a text in a `var`: `append` is `+=`, `toString()`
is the text, `setLength(0)` is `""`. One given to another method, kept
in a field, or given another builder is kept, as Java would change the
one the caller holds.

`System.out.printf` and `String.format` are f-strings: `%d`, `%s`, `%x`,
`%c`, `%b`, `%n`, `%.2f`, with widths and `-`. A format that is not a
text written out, or that names its values by number, is kept.

### Lists and maps

| Java | Zeno |
|---|---|
| `new int[n]`, `new int[n][m]` | `[0] * n`, `[[0] * m for row in range(0, n)]`. An array of texts or objects starts as `null` in Java, and is kept |
| `{1, 2, 3}`, `xs.length`, `xs[i]` | `[1, 2, 3]`, `len(xs)`, `xs[i]` |
| `Arrays.toString(xs)` of numbers, `Arrays.sort(xs)` | `f"{xs}"`, which Zeno shows as Java does, `xs.sort()` |
| `list.add(x)`, `get(i)`, `set(i, x)`, `size()`, `remove(i)`, `contains(x)` | `xs.append(x)`, `xs[i]`, `xs[i] = x`, `len(xs)`, `xs.pop(i)`, `x in xs` |
| `map.put(k, v)`, `get(k)`, `getOrDefault(k, d)`, `containsKey(k)`, `size()` | `m[k] = v`, `m[k]`, `m.get(k, d)`, `k in m`, `len(m)` |
| `for (String k : map.keySet())` of a `LinkedHashMap` | `for k in m.keys()` |
| `for (Map.Entry<K, V> e : map.entrySet())` of a `LinkedHashMap`, with `e.getKey()` and `e.getValue()`, since 0.89 | `for e_key, e_value in m`, with `e_key` and `e_value` |
| `for (int v : map.values())` of a `LinkedHashMap`, since 0.89 | `for v in m.values()` |
| `new HashSet<>()`, `new HashSet<>(list)`, `set.add(x)`, `remove(x)`, `contains(x)`, `size()`, `isEmpty()`, `clear()` (since 0.86) | `sets.empty()`, `sets.of(xs)`, `s.add(x)`, `s.remove(x)`, `s.has(x)`, `s.size()`, `s.size() == 0`, `s.clear()` |
| `for (String x : set)` of a `LinkedHashSet` | `for x in s.items()` |

A `HashMap` or `TreeMap` gone through is kept: its order is the order
of the hashes, or of the keys, and Zeno's dict keeps the order things
were put in. Asking one for a key, putting one in and its size are
written as Zeno, as the order does not show there. A `HashSet` or
`TreeSet` gone through is kept for the same reason, and so is a set
whose type says `Set` while its value is a `LinkedHashSet` made
elsewhere: the converter goes by the type said. A set printed whole,
and `add` or `remove` used for what it gives back, are kept too.

### Statements

| Java | Zeno |
|---|---|
| `for (int i = 0; i < n; i++)`, with `i` and `n` not changed in it | `for i in range(0, n)`, and the same with `--` and `>=` |
| Any other `for` | `while`, with the step at the end and before each `continue` |
| `for (T x : xs)` | `for x in xs` |
| `while`, `do ... while`, `if`, `else if`, `break`, `continue`, `return` | The same, `do` as `while true` with a test at the end |
| `switch` with `case` and `break`, or `->` | `if` and `else if`. A `case` that runs on into the next is kept |
| `switch` that gives a value, with `case a, b -> x` of one value each and a `default` | `match` that gives a value ([`match.md`](match.md)): `case a, b { x }`, `case _ { default }`. One with a block, `yield`, `throw`, `:` cases or no `default` is kept |
| `c ? a : b` | `if` and `else` around the statement, when `a`, `b` and `c` only read local variables; kept when one calls a method |
| `x++`, `x += 2` | `x += 1`, `x += 2` |
| `System.out.println(x)`, `System.err.println(x)` | `print(x)`, `program.warn(x)` |
| `System.out.print(x)` | `write_text(x)`, a helper that holds a line until it ends, and `finish_text()` at the end |
| `System.exit(n)` | `program.exit(n)` |

## What is kept, and why

A piece is kept when one thing in it cannot be written as Zeno. The
report gives the line of that thing and why. The kept pieces go into
one block, `let java_part = inline java { ... }` (or `kept` or
`kept_java`, if the file has a `java_part`), in the order of the file:

- A kept method is copied as it is. The block is the body of a class,
  so the Zeno calls it as `java_part.f(1, 2)`.
- A kept field is copied as it is, and read by the Zeno as
  `java_part.count`.
- A kept class, interface, enum or record is a class inside the block,
  and what uses it is kept with it, as its objects stay on the side of
  Java.
- The `import` lines of the file are at the top of the block.

Things the converter keeps, most often:

- `throw`, `finally`, a `try` with resources, a `catch` of a kind of
  its own or that uses the exception caught, a lambda, a reference to a
  method (`::`) other than the three above, any other stream, `split` by
  a pattern, `instanceof`, a generic method, `null`.
- A `char` that starts as zero (a field or a variable with no value,
  or `'\0'`): a text of Zeno cannot hold a zero byte
  (`tools/convert/Letters.java`).
- `enum`, `record`, an interface with more than methods, a class that
  extends another or implements an interface of Java's library, a class
  declared inside a method.
- A `HashMap` or `TreeMap` gone through, an object or an array printed
  as it is (Java prints its place in memory), `==` of two objects.
- `byte`, `short`, `float`, `Math.random`, a `case` that runs on, a
  label.
- Two methods of one name (overloads): both are kept, as Zeno has one
  function to a name.

### What crosses between Zeno and the block

Java can use only Java, and a member lives on one side:

- A method, field or class that kept code uses is kept too.
- A Zeno line that gives a kept field a new value is kept.
- The Zeno calls a kept method with numbers, texts, bools and lists of
  them. What it gives back is a value of Java, which the Zeno can print,
  call, ask for a field, or give back to the block.

### The whole file kept

When the file is not one class with a `main` and `static` members (a
main class that extends or implements, has a member that is not
`static`, or cannot be read), the whole file goes into the block as it is, and the
Zeno is one line under it, which calls the `main`:

```zeno
import java
import program

let java_part = inline java {
    ...the file...

    static void convert_main(String[] args) {
        Counter.main(args);
    }
}

java_part.convert_main(program.arguments())
```

It still runs, and prints what the Java printed.

## The notes

Where Zeno does otherwise than Java, the line has a `# convert:`
comment at its first place of each kind, and the report lists the
lines:

- **A `double` is shown as Java shows it, but for a very large or very
  small one**: Java's `1.0E7` is `10000000.0` here, and its `1.0E-4` is
  `0.0001`.
- **A list is shown as Zeno shows it**: with its texts and letters in
  double quotes, where Java's `List` shows `[a, b]` without them.
- **The tests and changes of letters know a to z only**: Java's
  `Character.isLetter` and `toUpperCase` know every letter of Unicode.
- **A number whose text ends in 5 may be rounded otherwise** by `:.2f`:
  Java's `%.2f` rounds the decimal text up, and Zeno rounds the number
  itself, to the even one when it is exactly halfway. 1.005 is 1.01
  there and 1.00 here; 0.125 is 0.13 there and 0.12 here.
- **The last line written in parts gets a line end**: a program that
  ends with `System.out.print` and no line end has one in Zeno.

A `.expect` file beside a program in `tools/convert` holds what Zeno
prints where a note says it differs.

## What it does not promise

- **An `int` past 32 bits from `+` or `-`**: Java goes round; Zeno goes
  on to 64 bits. A `*` and a `<<` go round as Java's do.
- **A `long` past 64 bits**: Zeno stops the program with an error,
  where Java goes round.
- **`Integer.MIN_VALUE / -1`**, which Java leaves as it is.
- **`Integer.parseInt(" 5")`**: Java refuses a space, Zeno's `int( )`
  takes it.
- **`trim`**: Java takes off every character at or below a space, Zeno's
  `strip` the spaces of Unicode.
- **A letter past a to z** in the tests of `Character` (the note above).
- **`(char) n` of a number that is not a letter**, and `new int[-1]`,
  which stop in both, with other messages.
- **A whole number divided by zero, a number read from a map by a key
  not in it, an item past the end**: both stop, with other messages and
  statuses. `get` of a map of texts or objects gives `null` for a key
  that is not there, so it is kept as Java. A `double` divided by zero
  is Infinity or NaN in Java and stops a Zeno program: the report notes
  each such division.
- **What a kept piece does with what it shares**: a kept method is
  Java, and does what Java does.

## Checking it

```sh
python3 tools/convert.py              # every program in tools/convert
python3 tools/convert.py Words.java   # one
```

Each program of Java in [`tools/convert`](../tools/convert) is run with
`java` (21 or later, which runs one file as it is), converted and run
with `zeno run`, and what the two print and the status they end with are
compared. The first line of each says how many pieces are to be kept
(`// kept: 1`). They are sums, a hash, `switch`, `printf`, a
`StringBuilder` and letters (`Totals.java`), a class, an `ArrayList`, a
`LinkedHashMap` and `String.join` (`Inventory.java`), the word count
above (`Words.java`), `try`, a stream's sum and a field (`Ledger.java`, nothing kept since 0.93),
output written in parts (`Gauge.java`), a file kept whole
(`Counter.java`), and arrays of arrays, `do`, a `switch` on letters and
an interface with its classes, one chosen by `? :` (`Grid.java`, nothing kept since 0.91), and a `switch` that gives
a value, on numbers and on texts, with one kept (`Modes.java`), and a
`Comparable` class sorted with `Collections.sort` (`Versions.java`). The GitHub workflow
`convert.yml` sets up Java for them and runs them on every push that
changes the converter.

## Where it is

| File | What it has |
|---|---|
| `src/convert.rs` | The command, the notes and the report, for every language |
| `src/convert_java.rs` | Reading Java: the tokens, the pieces, the statements and the types |
| `src/convert_java_lines.rs` | Writing an expression, a statement, a method and a class as Zeno; the helpers |
| `src/convert_java_write.rs` | What each piece is and uses, which are kept, the block, putting the program together, the checker |
| `tools/convert.py`, `tools/convert/*.java` | The programs and the check |
