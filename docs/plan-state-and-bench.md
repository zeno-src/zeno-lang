# Parts G and H: a state machine that functions share, and a bench for the simulated board

Planned 2026-12-09 from a second program, written on next-0.16.0
(e856c39): the control loop of a buck converter
(`/mnt/project-files/zeno-plan/supply/supply.zeno`). It reads the
output voltage and the inductor current, a PI controller sets the duty
of a PWM pin every 100 us, and a state machine (Off, SoftStart,
Running, Fault) watches the limits. Delta's daily bread.

Decisions chapters 77 (G) and 78 (H). Branches `next-0.17.0`, then
`next-0.18.0`. Nothing is built before the questions are answered.

## What the program showed

It checked after two slips of mine (`clamp` is `math.clamp`; there is
no `mohm`). The units did real work: `sense.voltage() / gain / shunt`
is an `A`, `(setpoint - v) / 1 V` a number, `period / 1 s` a number,
and none of it needed a word. Under `zeno run` and built with a
collector it runs. Then:

1. **With no collector the state machine cannot be written.**
   `var state = State.Off` at the top of the file, set by `control()`
   and `stop()`, is the shape of every firmware state machine. As soon
   as one case carries anything (`Fault(reason: str)`, but also
   `Ramp(step: int)`, `Fault(code: int, at: ms)`: `supply/m3.zeno`)
   the enum is a block with one owner, and no function may replace
   what a variable at the top of the file holds. A field of an object
   kept in a `let` is refused the same way (`supply/m.zeno`). Only an
   enum whose cases carry nothing works (`supply/m2.zeno`), with the
   data pushed out into loose variables beside it, which is what the
   enum was for.
2. **A fault in passing:** with no collector, for such an enum,
   `State.Off` is refused ("`Off` holds an owned value, which cannot
   be taken out of the object it is in") where the bare `Off` is
   taken. The case written with its enum's name is read as a field
   taken out of an object.
3. **On a computer the loop has nothing to control.** A simulated
   analog pin reads 0 V or 3.3 V, an input pin is never pressed
   (inputs.md: "nothing presses its buttons"), and what the PWM pin
   was set to goes nowhere. So the one kind of program that most
   needs trying before it meets hardware (a wrong sign in a control
   loop burns a board) cannot be tried under `zeno run` at all.
4. Small: `10 mohm` is not a unit, and a shunt is always milliohms.
   `clamp` "is not defined" could say that `math` has one.

## Part G: an enum that carries only plain values is a plain value

**The thought.** An enum whose cases carry nothing is "copied like a
number, in every build" (enums-and-none.md). The same can hold for an
enum whose cases carry only what is itself copied like a number: the
sized numbers, `int`, `float`, `f32`, `bool`, a quantity, and another
such enum. It is a tag and a few numbers: C's tagged union, passed by
value, with no block from the pool and no owner. Then `var state` at
the top of the file is set from any function, as an `int` is, and a
`match` on it copies the numbers out (as the page already says for
`case Wait(ms)`: "`ms` is a copy, not a look").

An enum with a case that carries a `str`, a list, an object or an
owned enum stays as it is: a block with one owner. `Fault(reason:
str)` becomes `Fault(code: Reason)` in a firmware program, which is
what a firmware program writes anyway.

**Settled.**
1. No word, no flag: it is what the type is, as for a bare enum. A
   program sees one change: what was refused with no collector builds.
   A program that built before prints what it printed.
2. Generic enums (`Maybe[T]`): plain exactly when what `T` stands for
   is plain, per use.
3. The mistake of point 2 above is mended first, by itself.
4. `mohm`, and the hint for a name that a module of Zeno's has
   (`clamp` -> `math.clamp`), go with this part if the answers to
   question 5 say they are as small as they look.

**Questions for the builder, before building.**
1. Where is "owned" decided for an enum (`EnumInfo.owned`), and what
   follows from it in the checker (moves, `lent`, top-of-file
   variables, fields, lists, `or none`, `take`, generics)? Does making
   it false for a plain-carrying enum make all of those fall out, or
   are there places that ask "carries something" instead of "owned"?
2. How is a data-carrying enum laid out in each of: the C of a build
   with a collector, with no collector, `--firmware`, `--llvm`? What
   would a by-value layout need (a struct with a tag and a union or
   one slot per carried number; how it is passed, returned, kept in a
   list, in a field, in `or none`, printed, compared)? Is there one
   place per backend, or is the block assumed all over?
3. Should the collector build change its layout too (one way in every
   build, and `tools/same.py` then differs for every program with
   such an enum), or only the builds with no collector (two layouts
   to keep)? Count the programs of same.py with such an enum.
4. The interpreter, the VM and the thirteen targets: is an enum value
   already something that cannot be changed in place there, so that
   by value and by reference cannot be told apart? Any place that can
   tell (identity, `is`)?
5. The size of `mohm` (is a unit only a row of `units.rs`, or does a
   runtime know the names?) and of the `math.clamp` hint.
6. What does a list of such enums cost with no collector today
   (`list[State]`: a block each), and does by-value change the list
   (items in place) or only stop the blocks? If the list is a second
   large piece, leave it out and say so.

**Tests.** `supply/m3.zeno` and `supply.zeno` with `Fault(code:
Reason)` build with no collector and for `boards/lm3s6965evb`, and
print what `zeno run` prints; the pool report (`--memory`) shows no
block for the state; every engine, build and target prints the same
for a program that copies, compares, prints, matches and keeps such
enums in lists, fields, `or none` and generics; `same.py` as ruled
in question 3.

## Part H: a bench for the simulated board (after G)

**The thought.** On a computer the board is simulated, and today
nobody can wire anything to it. A program's test should be able to:
say what an analog pin reads, hold an input pin low or high, and ask
what an output pin, a PWM pin or a register was last set to. With a
few lines of Zeno standing for the plant (duty in, voltage out), the
control loop above runs under `zeno test` against a model, and the
test asserts that the output settles at 12 V and that 9 A trips the
fault. The same source, without the bench, goes onto the board.

**Sketch, not settled** (names open):

```zeno
import bench                      # refused in a build for a board

bench.voltage(0, 1.09 V)          # analog pin 0 reads this from now on
bench.hold(2, low)                # input pin 2 is held low
let share = bench.duty(9)         # what the program last set, 0.0 to 1.0
bench.advance(1 ms)               # the clock, see question 3
```

**Questions for the builder.**
1. The simulated board in each engine that has one (`board.rs` for
   the interpreter and the VM; the computer branch of `runtime.c` for
   C and LLVM): what state does it keep per pin, and what would a
   setter and a getter need in each? Is it three runtimes and not
   sixteen (the targets refuse `board`)?
2. How do tests of board programs feed the board today (the engines'
   tests, `tools/board.py`, "a board of one's own" of 5.12b)? Could
   the bench be a module written in Zeno on two or three builtins
   that only it can call (the rule of 59.6 and 73.1)?
3. Time. A loop of 100 us cannot keep real time under `zeno run`,
   and a test that waits real seconds is slow and depends on the
   machine. What would a clock that the test moves cost: `time.now()`,
   `time.sleep`, `tasks` (its µs clock), `ticker`, in the three
   runtimes? Can `tasks.run()` be driven a pass at a time from a
   test, or does the bench need its own way in?
4. What `zeno test` gives already for this (a test's own top-level
   state, something run before each test), and what `zeno test
   --build` would do with a program that imports the bench.
5. What a build for a board must say when the program (not its test)
   imports the bench.

I rule on H after G is built; answer H's questions when G's are done.

## Changes

**Changes 1 (2026-12-09, the planner's rulings on the answers in
`answers-part-g.md`).**
1. Plain is decided in a second pass, as a fixed point; an enum that
   reaches itself stays a block. Whatever asks "is this a block" asks
   it of the type, a parameter of a plain enum is a copy, and a task
   keeps one as it keeps a number.
2. By value in C and LLVM; a field holds the struct itself; a list or
   dict item is boxed. The C for `supply/m3.zeno` was written by hand
   first.
3. One layout in every build; decision 77.3 names the programs of
   `tools/same.py` whose C and IR differ, and nothing printed does.
4. Nothing changes in the fifteen other runtimes; one program tries
   every engine, build and target.
5. `mohm` beside `Mohm`, ohm the base; the hint for the library's
   modules only; both in one commit of their own.
6. Lists stay boxed, and the page says so.

**Changes 2 (2026-12-09).** A plain enum that may be `none` is the
flag struct that `int or none` uses, not a tag that means `none`, and
a list's items use the same box helpers: the code for `is not none`
and the use after it is the code a number has, and no case's number
is taken. Building it showed three more things, done the same way: a
case that carries nothing is no box in a list (each points at the
value the program keeps for it), so a list costs no more than when
the enum was a block; a dict keeps its values in boxes of its own,
freed as a dict that owns its values frees them; and `State or none`
in a list is a box or NULL.
