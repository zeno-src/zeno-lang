# Stepping through a `.zeno` file: `zeno build --debug`

A program built with `--debug` is stepped through by a debugger a line
of the `.zeno` file at a time: gdb on a computer, and gdb with a probe,
or with QEMU, on a board.

```sh
zeno build --debug blink.zeno
gdb ./blink
```

It is asked for: a build without the flag writes the C it always
wrote, to the byte. The decisions behind it are chapter 67 of
[`decisions.md`](decisions.md).

## What it changes

Two things, and nothing else:

- **The C carries the lines of the `.zeno` file.** In front of each
  statement there is a `#line` mark that names the `.zeno` file and the
  line the statement starts on, and the first line of each function has
  one too. The C compiler writes those lines into the program's debug
  information in place of the lines of the C file, so a debugger shows
  the Zeno.
- **The C compiler is asked for `-g -Og`.** `-g` writes the debug
  information. `-Og` takes the place of `-O2`, `-O3` or `-Os`: it
  optimises only as far as keeps the lines in the order they are
  written, so that a debugger can stop on each.

What the program prints, the messages of its errors and the number it
ends with are those of the build without the flag. Which checks the C
has is still chosen by `--release`, `--fast` and `--minimal`, and each
goes with `--debug`: the mistake that shows only in a build with no
checks is the one a debugger is for.

## A session on the computer

Two files, `sub/blink.zeno`:

```zeno
import shapes

function twice(n: int) -> int {
    let doubled = n * 2
    return doubled
}

var count = 0
for i in range(3) {
    count = count + twice(i)
}
print(count)
print(shapes.area(3, 4))
```

and `sub/shapes.zeno`:

```zeno
function area(w: int, h: int) -> int {
    let a = w * h
    return a
}
```

Built from the folder above them, and stepped through with gdb (what
gdb says between the lines, such as "Run till exit", is left out):

```
$ zeno build --debug sub/blink.zeno
Wrote blink.c
Built blink. Run it with ./blink
$ gdb -q ./blink
(gdb) break sub/blink.zeno:10
Breakpoint 1 at 0x28de: file sub/blink.zeno, line 10.
(gdb) run
Breakpoint 1, zeno_program () at sub/blink.zeno:10
10	    count = count + twice(i)
(gdb) print z_i
$1 = 0
(gdb) step
z_twice (z_n=z_n@entry=0) at sub/blink.zeno:3
3	function twice(n: int) -> int {
(gdb) next
4	    let doubled = n * 2
(gdb) next
5	    return doubled
(gdb) print z_doubled
$2 = 0
(gdb) finish
0x00005555555568ed in zeno_program () at sub/blink.zeno:10
10	    count = count + twice(i)
Value returned is $3 = 0
(gdb) break z_shapes_area
Breakpoint 2 at 0x555555556730: file sub/shapes.zeno, line 1.
(gdb) delete 1
(gdb) continue
Breakpoint 2, z_shapes_area (z_w=z_w@entry=3, z_h=z_h@entry=4) at sub/shapes.zeno:1
1	function area(w: int, h: int) -> int {
(gdb) backtrace
#0  z_shapes_area (z_w=z_w@entry=3, z_h=z_h@entry=4) at sub/shapes.zeno:1
#1  0x0000555555556940 in zeno_program () at sub/blink.zeno:13
#2  0x00005555555569ac in main () at blink.c:4537
```

The names in the marks are paths from the folder the build was run in,
which is where the C compiler was started, so gdb finds both files from
there: start gdb in that folder. The statements at the top of a file
are in a C function called `zeno_program`, and `main` is the C file's.

## A session on the emulated board

The board in [`boards/qemu-cortex-m3`](../boards/qemu-cortex-m3) is an
ARM Cortex-M3 that QEMU emulates. QEMU is started with the program
stopped and its gdb stub open (`-S -gdb tcp::3333`), and gdb for ARM
(`gdb-multiarch`, or `arm-none-eabi-gdb`) is joined to it, as it would
be to a probe on a real board:

```
$ zeno build --board boards/qemu-cortex-m3 --debug sub/blink.zeno
Wrote blink.c
Built blink.elf for the board in `boards/qemu-cortex-m3`.
$ qemu-system-arm -M lm3s6965evb -nographic -semihosting -kernel blink.elf -S -gdb tcp::3333 &
$ gdb-multiarch -q blink.elf
(gdb) target remote :3333
reset () at boards/qemu-cortex-m3/startup.c:54
54	static void reset(void) {
(gdb) break sub/blink.zeno:10
Breakpoint 1 at 0x6e6: file sub/blink.zeno, line 10.
(gdb) continue
Breakpoint 1, zeno_program () at sub/blink.zeno:10
10	    count = count + twice(i)
(gdb) print z_i
$1 = 0
(gdb) step
z_twice (z_n=0) at sub/blink.zeno:3
3	function twice(n: int) -> int {
(gdb) next
4	    let doubled = n * 2
```

The board's own flags come after `-g -Og`, so a board whose `zeno.board`
says `-Os` gets `-Os`: its flash is its own business. The board's
files (`startup.c` here) are shown as the C they are.

**Nothing of this has been tried on a real board.** It is what a probe
and gdb do with the same `.elf`, and QEMU stands in for them.

## Names in the C

A debugger knows the C, so a name is written as the C has it:

| In Zeno | In the C | In gdb |
|---|---|---|
| a variable `count`, at the top or in a function | `z_count` | `print z_count` |
| a second variable `count` in the same function | `z2_count` | `print z2_count` |
| a function `twice` | `z_twice` | `break z_twice` |
| a method `sum` of a class `Point` | `z_Point_sum` | `break z_Point_sum` |
| a function `area` of the module `shapes` | `z_shapes_area` | `break z_shapes_area` |
| a field `x` of an object `p` | `z_p->z_x` | `print z_p->z_x` |

`break twice` does not stop: gdb knows no function of that name. Stop
at a function by its C name, or at its line, `break blink.zeno:3`;
`break blink.zeno:twice` does not work either, since the function is
declared in the C file.

How values look:

| Value | `print` shows | To see more |
|---|---|---|
| a whole number, a float, a bool | the number: `$1 = 16` | |
| a text | the address and the text: `0x55555555702a "blink"` | |
| a list | `{len = 3, room = 3, items = 0x7ffff7f70450}` | `print z_readings->items[0].i@3` gives `{3, 5, 8}` (`.f` for floats, `.s` for texts, `.b` for bools) |
| an object | its address | `print *z_p` gives `{z_x = 1, z_y = 2}` |

Nothing is installed into gdb to show a value as Zeno writes it.

### Inside a task function

A task function is made into the method `step` of an object (decision
71.3), so gdb stops in `z_count_task_step` for a task function
`count`, on the lines of `count` as written. What the task keeps across
a `wait` (its parameters, and each variable used after a `wait`) is a
field of that object, not a local: `info locals` says "No locals".
Look at the object instead:

```
(gdb) break counting.zeno:5
(gdb) run
(gdb) print *z_self
$1 = {z_times = 3, z_i = 0, z_total = 0, z_i_stop = 3, z_at = 1}
(gdb) print z_self->z_total
$2 = 0
```

`z_at` is the step the task is at, and a name such as `z_i_stop` is
where a `for` with a `wait` in it stops. A variable used only between
two `wait`s is a local, and `print z_name` shows it as anywhere else.

## What to expect

- **A line with no code.** A line that writes no C (a `function` or a
  `class` line at the top, an `import`) has no mark. A breakpoint on it
  is moved by gdb to the next line that has code.
- **The end of a loop.** The lines of C that close a statement holding
  a block (its `}`, what it frees, a loop's step) carry the mark of the
  last statement inside it. So `next` on the last line of a loop's
  body goes straight to the loop's first line.
- **A function's first line.** `step` into a function stops first on
  the line it is written on (`function twice(...)`), where its
  parameters are taken in, and `next` goes to its first statement. In a
  build where it has nothing to take in, it stops on the first
  statement.
- **A variable "optimized out".** `-Og` keeps most variables, but a
  value that is used once may live only in a register and be gone a
  line later. Print it on the line that makes it.
- **The runtime is C.** `step` into what Zeno does for a line (printing,
  a list growing, an error) goes into the C file, as do the parts of
  the library written in Zeno (`math.clamp`, `random`), which are not
  files on your disk. Their error messages still name them.
- **A block of C keeps its own lines.** A function of an `inline c`
  block is on the lines of the `.zeno` file it is written on, by its own
  name (`break both`).

## Tests of a compiled program

`zeno test --build --debug` builds the tests as `zeno build` would,
runs them, and keeps the program and its C in the folder it was run
in, so that a test that fails can be stepped through:

```
$ zeno test --build --debug adder.zeno
adder.zeno
  ok      adds
Kept adder-tests and adder-tests.c for a debugger: gdb ./adder-tests

1 test: 1 passed, 0 failed.
$ gdb -q ./adder-tests
(gdb) break adder.zeno:6
```

## In Visual Studio Code

VS Code's C/C++ extension steps through the `.zeno` file by way of gdb.
Build with `--debug`, then in `.vscode/launch.json`:

```json
{
    "version": "0.2.0",
    "configurations": [
        {
            "name": "blink",
            "type": "cppdbg",
            "request": "launch",
            "program": "${workspaceFolder}/blink",
            "cwd": "${workspaceFolder}",
            "MIMode": "gdb"
        }
    ]
}
```

A breakpoint set in the `.zeno` file in the editor is a breakpoint of
gdb at that line. (The editor may need `"debug.allowBreakpointsEverywhere":
true` in its settings to let a breakpoint be set in a file that is not
C.)

## Where it cannot be given

`--debug` goes with every build that writes C: an ordinary one,
`--firmware`, `--no-collector`, `--owned`, `--release`, `--fast`,
`--minimal` and `--board`, and with `zeno test --build`. It is refused,
each with a message that says why:

- with `--llvm`: debug information in LLVM IR is a tree of its own, not
  yet written;
- with `--target` and `--web`: they write the program in another
  language, which is stepped through with that language's tools;
- with `zeno run`, `zeno check` and `zeno test` without `--build`: they
  build nothing. (`zeno run blink.zeno --debug` gives `--debug` to the
  program, as every word after the file is.)

`debug` is not a word of the language: a program may call its own
things `debug`.

## How it is built

- [`src/main.rs`](../src/main.rs): `--debug` is read with the other
  options, `debug_refused` says where it cannot go, and `optimise`
  gives `-g -Og`. `test_built` keeps the program of a `zeno test
  --build --debug`.
- [`src/emit_c.rs`](../src/emit_c.rs): `Emitter::mark` writes a mark
  from a statement's place; `stmt` puts one in front of each statement
  that writes C, and `function` one after the first line of each
  function and before its `{` (decision 67.2). `marked_files` says what
  each file of the program is called in a mark. `with_marks_placed`,
  the last pass, writes the mark again before each line of C a
  statement is written as (a `#line` counts the lines after it), and a
  mark back to the C file after each function made of statements.
- [`src/minimal.rs`](../src/minimal.rs): a minimal build finds a
  function's first line before its mark.
- [`tests/debug.rs`](../tests/debug.rs): gdb on the computer, driven by
  a test. [`tools/debug.py`](../tools/debug.py): every example and every
  program of `tools/targets` built eight ways with and without the flag,
  and gdb on the emulated board. The workflow `board` runs both.

## Left for later

- Debug information through LLVM (`--llvm`).
- A value shown as Zeno writes it: a printer for gdb.
- Stopping at a function by its Zeno name.
- Loading the program onto a board and starting it in the same step.

## Things to try

1. Build `examples/blink.zeno` with `--debug` and without, and compare
   the two C files with `diff`. What is in one and not the other?

2. In the session above, `break sub/blink.zeno:3`. Where does gdb put
   the breakpoint, and why that line?

3. Step through the loop with `next` only. On which line does gdb go
   back to line 9?

4. Build with `--debug --fast` and print a variable on the line after
   the one that makes it. Then build with `--debug` alone. Which one
   says "optimized out" more often?

5. Write a test that fails, run `zeno test --build --debug`, and stop
   gdb at the line of the `assert`.

6. Open the C of a `--debug` build and find the line `#line 4500
   "blink.c"` (its number will be another). Which line of the file is
   it on, and what follows it?
