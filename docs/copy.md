# Copies: `x.copy()`

`x.copy()` is the same value again, all the way down, and yours to
change. Nothing in it is shared with `x`: a change to the copy, or to
anything inside it, never shows in `x`, and the other way round.

```zeno
class Step {
    name: str
    at_mV: int
}

class Profile {
    name: str
    steps: list[Step]
}

let kept = Profile("burn-in", [Step("warm", 5000), Step("full", 12000)])
var draft = kept.copy()
draft.steps[0].at_mV = 4000
draft.steps.append(Step("soak", 9000))
print(len(kept.steps), kept.steps[0].at_mV)      # 2 5000
print(len(draft.steps), draft.steps[0].at_mV)    # 3 4000
```

It is new in 0.49 (decision 110). Before it, a copy of an object was
written by hand, field by field and again for each class inside, and
`xs.copy()` of a list took only values.

## What `=` does

`=` never copies an object, a list or a dict:

- With a collector (`zeno run`, an ordinary build), `var draft = kept`
  is a second name for the one object. A change through either name is
  seen through both ([`ownership.md`](ownership.md)).
- With one owner (`--no-collector`, a board), `var draft = kept` gives
  the object to `draft`, and `kept` holds nothing after it. Where that
  cannot be, the build says so, and the message says to take a copy
  when one can be made:

```
error: `p` is only looked at here: its owner still has it. So it cannot
be kept, returned or given away. If it is a parameter, write `take` in
front of its type to take the value over, or take a copy: `p.copy()`
```

```
error: `at` holds an owned value, which cannot be taken out of the
object it is in. Use it where it is, or pass it to a parameter that
looks, or take a copy: `reading.at.copy()`
```

An item of a list or a value of a dict says so too: "take it out with
`pop()`, or take a copy: `steps[0].copy()`".

So `copy()` is how a draft, an undo, a reading kept past the next one,
or a value out of a field is made, in every build the same way.

## What it copies

| `x` is | `x.copy()` is |
|---|---|
| a number, `bool`, `str`, a quantity, an enum of plain cases | `x` itself: it cannot be changed, so there is nothing to share |
| a table | the table itself, for the same reason |
| `list[T]` | a new list, each item copied |
| `list[T, N]` | a new `list[T, N]`, each item copied |
| `dict[K, V]` | a new dict, each value copied |
| an object of a class | a new object, each field copied |
| a packed class | a new one, every field copied, spare ones too: `x.copy().bytes() == x.bytes()` |
| an enum value that carries values | the same case, what it carries copied |
| a field written `T or none` | `none`, or a copy of what it holds |

A copy of a generic class (`Stack[int]`) is a `Stack[int]`, made by
`Stack(...)`. A class of another module (`date.Stamp`) is copied the
same way. `copy()` takes nothing; `x.copy(1)` is refused, and `x.copy`
with no `( )` says it is a method.

`x.copy()` of a value that may be `none` is refused, as any method is:
test it with `is not none` first ([`enums-and-none.md`](enums-and-none.md)).

## A class's own `copy`

A class that has a member called `copy` keeps it: `x.copy()` calls the
class's own method, as before 0.49. Inside a copied class, a field whose
class has its own method `copy(self) -> ThatClass`, which raises nothing
and does not wait, is copied by calling it: a class that writes its own
copy says what its copy is. Any other `copy` there (a field, a method
that takes more, gives back another type, raises or waits) refuses the
copy of what holds it, and says which and why:

```
error: a copy of an Outer cannot be made: `b` of Outer is a Bad, and Bad
has a `copy` of its own that takes more than the object, so it is not
its copy
```

## What is refused

What cannot be copied is refused where `copy()` is written, before
anything runs, naming the field and the class it is in:

| A field that holds | Why |
|---|---|
| a `Resource` | it is had once: a copy would release it twice ([`resource.md`](resource.md)) |
| a part of the board (a pin, a port, a bus, storage, a watchdog) or of the page | there is one of it |
| anything of `tasks` (a queue) | the tasks that share it would never see a copy |
| a function value | what it reached would be shared |
| a value of `import c` | it points at memory that C keeps |
| a value of Python or JavaScript | Zeno does not know what it is: `python.copy(value)` or `node.copy(value)` makes a list or dict of theirs one of Zeno |
| a value of an interface | which class it is is not known where `copy()` is written |
| an error | it is raised, caught and told where it is |
| the class itself, through a field, a list or an enum | a copy of a chain or a ring would never end; the message names the path |

```
error: a copy of a Node cannot be made: `next` of Node is a Node or
none, and Node can hold a Node (`next` of Node), so a copy all the way
down of a chain or a ring of them would not end
```

A generic that copies its `T` (`return x.copy()`) works for every type
it is made for when they are copied the same way: numbers and texts,
or lists of values. When it is made for two types that are copied
differently (an `int` and a list, a list of numbers and a list of
objects, two classes), it is refused for now, in every build: copy
where the type is known.

```
error: this `copy()` copies a list[int] where the generic is made for
one type, and a list[P] where it is made for another, and a copy that
differs by the type is not made yet. Copy where the type is known
```

## With one owner

A copy is a new value, made where `copy()` is written, so it may be
kept, returned or given away from anywhere: from a parameter that only
looks, from a field, from an item of a list, from a name a `for` or a
`case` gives. With `--memory` every block of a copy is given back like
any other:

```zeno
function moved(shape: Shape) -> Shape {
    var other = shape.copy()
    other.name = "moved"
    return other
}
```

## How it is made

The checker writes the copy in Zeno: for each class a `copy()` reaches,
one function that makes the object again with one constructor call
naming every field, in the class's own file; for each list, dict,
`or none` and enum of what has owners, a function that makes it again.
They are put in the program only when a written `copy()` needs them,
and every engine and target runs them as any other function, so a
program that copies nothing is the same as before. A list of values is
copied the way `xs.copy()` always was.

## How it was tried

- `cargo test`: `a_copy_of_an_object_is_made_all_the_way_down_or_refused`,
  `a_copy_of_a_list_is_of_values`, `a_copy_of_an_object_is_the_same_in_every_build`
  and `none_before_a_made_list_in_a_constructor_builds_with_no_collector`.
- `tools/targets/edge-copy-object.zeno` in the interpreter, the VM, C,
  LLVM, `--fast`, `--minimal`, with no collector (0 blocks left) and in
  every target.
- [`examples/menu`](../examples/menu): a settings menu whose draft is a
  copy, kept with `keep` on `ok`; `tools/board.py --only examples/menu`
  runs it on the LM3S6965 board in QEMU across a restart.
