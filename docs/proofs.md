# The proved core: `proofs/`

A small part of Zeno, its core, is written down in Lean 4 as definitions
that also run, and Lean has checked proofs about it. A script then holds
every engine to that core: the interpreter, the VM, the builds and the
targets run random programs, and each has to give the answer the proved
rules give.

None of this is part of the compiler. Zeno builds, runs and behaves as it
did before; `proofs/` is only read by someone who goes there.

```text
cd proofs && lake build                              # checks every proof (Lean 4.37.1, nothing else)
.lake/build/bin/zcore run ../examples/hello.zeno     # runs a file by the proved rules
cargo build --release                                # in the folder above, for the engines
python3 compare.py --seeds 0-99 --engines run,vm,c,llvm,js
python3 compare.py one.zeno --engines c --refused    # one program
python3 compare.py --shrink one.zeno --engines c     # the smallest part that still differs
```

## What is proved

All of it is about the core's own syntax, rules and evaluator, in
`proofs/ZenoCore/`.

| proved | name | in |
|---|---|---|
| A program the checker accepts never gets stuck: no value of a wrong type, no missing name, no `match` without a case for a value, for any program and any length of run. | `checked_never_stuck` | `ZenoCore.lean` |
| What the checker accepts follows the type rules. | `Program.check_ok` | `Check.lean` |
| A program that follows the type rules never gets stuck. Every variable, list and object keeps the type it was given, and every `int` stays in 64 bits. | `soundness`, `never_stuck` | `Sound.lean` |
| A `match` that the rules call complete has a case for every value. | part of `soundness` | `Values.lean`, `Sound.lean` |
| A program has one answer. Running it longer never changes an answer it has given. | `fuel_enough`, `one_answer` | `Fuel.lean` |

There is no `sorry` and no axiom of our own. `#print axioms` names the
three that Lean itself comes with: `propext`, `Classical.choice` and
`Quot.sound`.

A program may still end with an error it raises (an index past the end, a
division by zero, a number past 64 bits), or never end. Those are answers
of the language, not of a program that went wrong.

## What is not proved

These are trusted, or only tested:

- **That the core's rules are Zeno's.** They were written from
  [`decisions.md`](decisions.md), the book and what `zeno run` does. The
  comparison is the evidence, and it is a test and not a proof.
- **The way from text to core.** `Parse.lean` reads the file, and
  `Elab.lean` finds which variable each name means, what a test for
  `none` has settled and what type an empty list has. A mistake there
  could give a correct run of another program. The checker runs on what
  they hand over, so it cannot give a stuck one.
- **The compiler and what it writes:** the checker in `src/`, the
  interpreter, the VM, the C and LLVM builds, the collector, the targets,
  the converters, the C compiler, and the hardware.
- **Termination,** how much memory a program takes, and the limit of 1000
  calls inside each other. The core has no such limit.
- **That a tested variable is still there.** Where a variable was tested
  with `is not none` and could have been set back since, the core looks
  again and stops (decision 3.12). It is not proved that a variable
  nothing else can reach never stops there.
- **Lean's own checker,** and the compiler that turns the evaluator into
  `zcore`.

## What the core covers

`int`, `bool`, `str`, `none` and `t or none`; lists, shared as in Zeno;
classes with fields; enums that carry values; `match` as a statement and
as a value, with tests, ranges and several patterns in a case; functions,
functions inside functions, function values, and the variables they keep;
`let`, `var`, `const` and blocks; `if`, `while`, `for` over a range and a
list; `break`, `continue`, `return`; `raise`, `try` and `except` for the
built-in kinds; `print`, `str`, `len`, `append`, `pop`; f-strings with no
format.

These were chosen because everything else stands on them, and because it
is where the engines have disagreed: which variable a name means, what is
shared, in which order things run, and what an error leaves behind.

Outside: floats, sized numbers, dicts, imports and the library, methods,
interfaces, generics, operators of a class, comprehensions, several values
at once, `defer`, ownership (`take`, `lend`, one owner), tasks, `unsafe`,
interrupts and everything a board has. `zcore` says "outside the core" for
a program that uses one, and never guesses. Measured on this repository,
11 of its 463 `.zeno` files are wholly inside the core, since most use a
float, an import or a method. That is why the comparison writes its own
programs.

The core is also stricter than Zeno in three places, on purpose: a list of
`int` is not a list of `int or none` (it is shared, so a `none` could be
put into it through the other name); a name cannot be bound twice in one
pattern; and `while true` does not count as the end of a function that
promises a value.

## The comparison

`generate.py` writes a program from a number, always the same one for the
same number. It reuses names on purpose, keeps functions inside functions,
shares lists, tests for `none`, raises and catches, and prints what it
holds. `compare.py` runs it by `zcore` and by each engine, and compares
what is printed and how it ends, with the kind and the words of an error.

| option | the programs |
|---|---|
| (none) | all of the core |
| `--past` | without the shapes of faults that are already written down, so that new ones are not hidden behind them |
| `--safe` | in which nothing raises: `--minimal` and `--fast` leave checks out |
| `--bare` | with nothing caught and nothing shared: firmware, and builds with no collector |

What it found on 0.93.0:

- `zeno run` and the VM gave the proved answer on every random program but
  for one known case: a tested variable that a function sets back to
  `none` before it is used goes on as `none`, where decision 3.12 says it
  stops.
- Every build and every target tried gives a function inside a function
  the wrong variable when its block declares the same name again further
  down. It is silent. This was known for C and LLVM, and is new for the
  targets.
- C builds drop the test of `if f() { none } else { none }`, so `f` is not
  called; lose a function written inside a `case`; and refuse some
  arguments of a function that keeps variables.
- A tested variable cannot be declared again inside its own `if`, in any
  engine, though a block may declare a name that an outer one has.
- With those shapes left out (`--past`), the last runs had no other
  difference: 107 programs for `run` and the VM, 104 for C, 95 for LLVM,
  and 39 to 94 for each of JavaScript, TypeScript, Python, PHP, Ruby, Go, Java, Rust
  and C++. For firmware it was 42, and for a build with no collector 26,
  since most random programs share something and are refused there.
- Lua was not tried: there was no Lua on the machine.

## Open points of the language

Where the written rules are silent, or the engines do not follow them.
None is settled here; what the core does is said each time.

1. A `list[int]` is accepted where a `list[int or none]` is wanted, and
   the two are the same list, so a `none` can turn up in a `list[int]`.
   Decision 10.7 refuses the like of it for a list of classes, and the
   core refuses it here too. The compiler does not yet.
2. A tested variable that is set back before use: decision 3.12 says the
   program stops. The interpreter and the VM go on. The core stops.
3. Declaring a function that assigns a tested variable takes the test away
   in Zeno, before anything is called. No rule says so. The core keeps it
   and looks again.
4. After `x = none` in the first branch of an `if`, the `else` branch has
   lost what was known of `x` too. The core keeps it.
5. A `while true` with no `break` counts as an end of a function that
   promises a value. The core does not take it as one.

## How an audit uses it

1. For a report on the core, run it with `zcore` first. That is the
   expected answer; no need to argue which engine is right. If it says
   "outside the core", the book and the decisions decide, as before.
2. Run each change to an engine through `compare.py` with a few hundred
   numbers, once plain and once with `--past`, on the engines it touches.
3. A difference is shrunk with `--shrink` and reported with the smallest
   program. If the core turns out to be wrong, the fix is in `proofs/`,
   and Lean has to accept the proofs again.
4. Everything listed as outside still needs its own checks: the library,
   floats, ownership, tasks, the boards, the converters, and the compiler
   itself. Agreement on the core says nothing about them.
