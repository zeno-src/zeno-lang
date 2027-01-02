# What Zeno does not have yet, and what to do about each

This page builds nothing. It is the whole list of what Zeno is still
missing, in the order it should be built, with a recommendation for
each item. It was written on 2026-11-18, against `main` after 0.5.1.

The list comes from three places:

1. **The limits Zeno wrote down itself.** Chapter 11 of
   [`decisions.md`](decisions.md) and appendix G of the book, "What
   Zeno Does Not Have Yet". Each one was tried again on today's
   compiler for this page.
2. **What the README promises and has not delivered.** The table "One
   language, every job" names C in both directions, `async` and
   `await`, fast arrays, operator overloading, and mobile.
3. **What C, C++, Python, JavaScript, Java, Rust and Go have** that
   neither of the first two mentions. Each was tried as a small
   program, to see what Zeno says today.

Zeno is for firmware first, so what a board needs is weighed above
what a server needs.

## Will adding these change what works today?

No. Every item below is refused today with a message, or is a name
that does not exist yet. No program that is accepted now uses any of
them, so allowing one later changes the meaning of no program. That
was the test for putting a limit on the list in the first place
(11.6).

What each one costs is work, and the work is wide. A new built-in
function is written for the interpreter, the VM, the C runtime, the
LLVM build and fifteen targets. That is why the first item below is
the one that makes the others cheap. And nothing may make a program
that does not use it slower or larger: speed is compared before every
release ([`release.md`](release.md)).

## The order to build them in

| | What | Size | Why here |
|---|---|---|---|
| 1 | A library written in Zeno. **Done** ([`library-in-zeno.md`](library-in-zeno.md)) | medium | Every later library function is then written once, and not once for each engine and each target |
| 2 | The small library gaps. **Done:** `hypot`, `sinh`, `cosh`, `tanh`, `gcd`, `clamp`, random numbers, and `program.exit`, `program.environment` and `program.warn` ([`ending-a-program.md`](ending-a-program.md)) | small | First use of 1. Every one is asked for by ordinary programs |
| 3 | An enum case with a number: `Ack = 6`. **Done** ([`enum-numbers.md`](enum-numbers.md)); a loop over the cases (**done** for 0.11.0, `Reply.cases`, decision 69.1) | medium | Every protocol and every register field is a number with a name |
| 4 | Bytes: bytes from and to a file (**done**, [`bytes.md`](bytes.md)), a packed `list[u8]` (**done**, decision 36.2), a list of a fixed length (**done**, [`fixed-lists.md`](fixed-lists.md), decision 36.4; kept off the pool is left) | large | "The first thing a real driver will ask for" (5.13a) |
| 5 | `u64` and `f32`. **Done** ([`f32.md`](f32.md), chapter 41; [`u64.md`](u64.md), chapter 42) | medium | Counters and timestamps; a board whose float unit is 32 bits |
| 6 | Units made of units: `V * A` is `W`. **Done** ([`units-made.md`](units-made.md), chapter 43) | medium | Units are what Zeno has that C does not. Power, resistance and frequency are the firmware's daily sums |
| 7 | Inputs on a board (**done**, [`inputs.md`](inputs.md), chapter 45), a serial port (**done**, [`serial.md`](serial.md), chapter 46), an ADC (**done**, [`analog.md`](analog.md), chapter 47), PWM (**done**, [`pwm.md`](pwm.md), chapter 48), a timer (**done** as a ticker, [`ticker.md`](ticker.md), chapter 49), interrupts (**done** as edges the board counts, [`interrupts.md`](interrupts.md), chapter 50), bytes that outlast a reset (**done**, [`storage.md`](storage.md), chapter 80), an I2C bus (**done**, [`i2c.md`](i2c.md), chapter 81), an SPI bus (**done**, [`spi.md`](spi.md), chapter 82). No done part has been tried on a real board | large, wants a board | The one thing that keeps Zeno off real hardware |
| 8 | One step from a `.zeno` file to a board: the board's compiler run by `zeno build --board` (**done**, [`board-build.md`](board-build.md), chapter 51), a runtime with no `printf` and no `exit` (**done** for a board that brings four functions, chapter 52), a float made into text and read with no `snprintf` and no `strtod` (**done**, chapter 53), checks without GCC built-ins (**done**, [`plain-c.md`](plain-c.md), chapter 55). No part has been tried on a real board, or with a compiler that is neither GCC nor Clang but tcc | large | The same |
| 9 | What a build with no collector still refuses, and `raises` in a function type. Parts 9.1 to 9.9 **done** (chapter 56): `raises` in a function type ([`raises-in-types.md`](raises-in-types.md)), a function that is kept ([`kept-functions.md`](kept-functions.md)), a method as a value ([`method-values.md`](method-values.md)), `take` in front of a place ([`take.md`](take.md)), a value with one owner in a generic ([`generic-owned.md`](generic-owned.md)), a dict that owns its values ([`dict-owned.md`](dict-owned.md)), a list of numbers that may be `none` ([`none-list.md`](none-list.md)), the size of the pool on the command line ([`pool-size.md`](pool-size.md)), a function inside a function and a default that is worked out, in every build ([`inner-functions.md`](inner-functions.md)), and what a build still refuses, in one table for a build with no collector ([`no-collector.md`](no-collector.md)) and one for every build ([`compiler.md`](compiler.md)), all held by a test. Left: what those tables list, each with its reason, and 56.18 | medium | Firmware builds should take every program `zeno run` takes |
| 10 | Several values from one function. **Done** ([`several-values.md`](several-values.md), chapter 57): `-> (int, str)`, `let q, r = f()`, `a, b = b, a`, in every engine, build and target. Swapping two items a list owns with no collector: **done** in 0.72 as `xs.swap(i, j)` (chapter 133). Several names in a `for` (`for i, x in xs`, `for k, v in d`) are there too (chapter 148). Left: a default for one of several results | medium | Go, Python and Rust all have it, and a driver's `read` wants a value and a status |
| 11 | Generic enums, generic interfaces, and bounds. **Done** (chapter 58, [`generics.md`](generics.md)) | large | A `Maybe[T]` and a `sort` that asks for an order |
| 12 | Cleaning up when a block ends (**done**, [`resource.md`](resource.md), decisions 59.1 to 59.5: `owned class X is Resource`, in a `let` or a parameter), folders (**done**, [`folders.md`](folders.md), 59.20 to 59.23), and files read and written in pieces (**done**, [`files-in-pieces.md`](files-in-pieces.md), 59.6 and 59.7) | medium | An open file, a lock and an interrupt mask all need "and put it back" |
| 13 | Tools: tests of a compiled program (**done**, `zeno test --build`, [`testing.md`](testing.md), decision 60.2) and a message on `assert` (**done**, decision 60.1); step through a `.zeno` file in gdb (**done**, `zeno build --debug`, [`debugging.md`](debugging.md), decisions 67.1 to 67.10); completion in the editor (**done**, [`lsp.md`](lsp.md), decisions 67.11 to 67.16); every use of a name and renaming it in the editor (**done**, [`lsp.md`](lsp.md), decisions 67.17 to 67.24); a REPL (**done**, `zeno repl`, [`repl.md`](repl.md), decisions 67.25 to 67.31) | medium, in pieces | Each is small by itself |
| 14 | More than one thing at a time: tasks that take turns (**done** for 0.11.0, the module `tasks`, [`tasks.md`](tasks.md), decisions 68.2 to 68.14); a task that waits in the middle (**done** for 0.12.0, `task function` and `wait`, chapter 71), threads, `async` | very large | Threads and `async` are not planned ([`plan-after-tasks.md`](plan-after-tasks.md), 70.3) |

Items 1 to 8 are built, and went out in 0.7.0. How items 9 to 14 are
to be built, part by part, with the ways of writing each that were
weighed, is in [`plan-9-14.md`](plan-9-14.md). Items 9 to 12 were
built in full and went out in 0.8.0, and of item 13 the tests of a
compiled program and the message on `assert`. The other tools of item
13 and the whole of item 14 were put off then. They were taken up on
2026-12-08: the four tools, and after them the first half of item 14,
the module `tasks`, are planned in
[`plan-tools-and-tasks.md`](plan-tools-and-tasks.md), and chapter 66
of the decisions says why they come next.
What comes after them (one small row for 0.11.0, a task that waits
in the middle as 0.12.0, then the layout of an object) is planned in
[`plan-after-tasks.md`](plan-after-tasks.md), with its reasons in
chapter 70.

Calling C from Zeno belongs between 7 and 8. It is being built
elsewhere, as the third version of the bridges to other languages, so
it is not on this list. What matters for firmware is that it works in
`zeno build --firmware`, and not only in `zeno run`: a vendor's HAL is
C.

Another language's code written in a `.zeno` file was not on this
list either. It was asked for on 2026-11-23, in place of making Zeno
a superset of the big languages, and is built for 0.9.0: an `inline
c`, `inline python`, `inline node` or `inline java` block ([`inline.md`](inline.md),
chapter 61). A block of C is part of the program's C in every build
that writes C, firmware included. What it leaves for later is at the
end of that page. `zeno convert` rewrites a file of Python, C,
JavaScript, TypeScript or Java as Zeno and keeps what it cannot read in
a block ([`convert.md`](convert.md), chapter 62;
[`convert-c.md`](convert-c.md), chapter 63;
[`convert-js.md`](convert-js.md), chapter 64;
[`convert-java.md`](convert-java.md), chapter 65). It stops at those
five for now: a converter keeps what it cannot write in a block, and
there is no block of C++ or of Rust (decision 66.1).

Blood was asked for on 2027-01-01, as "a subset of Zeno", and is built:
a `.blood` file runs, a program imports one, a block of it stands in a
`.zeno` file, and it calls the functions of that file ([`blood.md`](blood.md),
chapter 170). What is left is at the end of the chapter.

## 1. On a board

| Missing | What the others have | Recommendation |
|---|---|---|
| ~~**Inputs**: reading a pin, saying a pin is an input, a pull-up (3.15b)~~ | C through the vendor's header. Rust: `embedded-hal` | **Done** (chapter 45, [`inputs.md`](inputs.md)): `input_pin(2, pull_up)`, `is_high()`, `is_low()`, a fifth board function. Left: pressing a button under `zeno run`, and trying it on one real board |
| **A serial port, an ADC, PWM, a hardware timer** | The same | The serial port is **done** (chapter 46, [`serial.md`](serial.md)): `serial(1, 115200 baud)`, `write`, `write_bytes`, `read_byte`, `has_byte`. The ADC is **done** (chapter 47, [`analog.md`](analog.md)): `analog_pin(0)`, `voltage()` in volts, `count()`. PWM is **done** (chapter 48, [`pwm.md`](pwm.md)): `pwm_pin(9, 1 kHz)`, `duty(0.25)`, `pulse(1500 us)`. The timer is **done** as a ticker (chapter 49, [`ticker.md`](ticker.md)): `ticker(10 ms)`, `wait()`, `ticks()`, `restart()`. Left: a function a tick runs, which is an interrupt |
| ~~**I2C**: the sensors and memories on two wires~~ | C through the vendor's HAL. Rust: `embedded-hal`'s `I2c` | **Done** (chapter 81, [`i2c.md`](i2c.md)): `i2c(0, 100 kHz)`, `write`, `read`, `write_read`, `answers`; no answer is `false` or `none`; the bench's devices for tests; QEMU's TMP105 and EEPROM on the LM3S6965. Left: a ten-bit address, a bus on two pins of the program's own |
| ~~**SPI**: cards, displays and flash memories~~ | C through the vendor's HAL. Rust: `embedded-hal`'s `SpiBus` | **Done** (chapter 82, [`spi.md`](spi.md)): `spi(0, 1 MHz, mode = 3)`, `transfer`, `write`, `read`; the select is a pin of the program; the bench's devices for tests; QEMU's SD card on the LM3S6965, read and written. Left: the board's display, bits other than eight, DMA |
| **Interrupts**: a function that runs when a pin or a timer says so, and a safe way to share a variable with it | C: a vector table and `volatile`. Rust: `#[interrupt]` and a critical section | The safe half is **done** (chapter 50, [`interrupts.md`](interrupts.md)): `button.interrupt(falling)`, `wait()`, `edges()`. The rule is one sentence: the program's own code never runs inside an interrupt; the board counts, and the program asks. Left, with item 14: a function of the program run at each edge |
| ~~**A runtime for a board**: the firmware C still calls `printf` and `exit`~~ | C and Rust build with no library at all | **Done** (chapter 52, [`board.md`](board.md)): a board's header says `#define ZENO_BOARD_PRINTS` and brings four functions, and `print`, `input`, a warning, an error's message and the end of the program go through them. `hello` takes 948 bytes of flash on a Cortex-M3. A number with a fraction is made into text, written with decimals and read by the runtime itself, with whole numbers (chapter 53): 4 KB where `snprintf` and `strtod` were 28. Left: `--memory` on such a board |
| ~~**Another processor in one step**: a build writes C, and compiling it for a board is a second command (5.12c)~~ | Rust: `--target thumbv7em-none-eabihf`. Go: `GOARCH` | **Done** (chapter 51, [`board-build.md`](board-build.md)): `zeno build --board <folder>`. The folder's `zeno.board` names the compiler, the flags, the start-up files and the linker script, because they are the board's and not the program's. Left: a board by name, loading the program in the same step, a collector for a chip |
| ~~**Checks without GCC and Clang built-ins** (5.5e)~~ | | **Done** (chapter 55, [`plain-c.md`](plain-c.md)): each thing asked of GCC and Clang by name is written a second time in plain C, behind one mark, `ZENO_PLAIN_C`. tcc builds every example and each does what it does built by gcc. Left: a trial with IAR's, Keil's or a chip maker's compiler, none of which can be run where Zeno is made, and Microsoft's compiler |
| **MISRA**: variable argument lists in the runtime, `printf`, a forward `goto` ([`firmware.md`](firmware.md)) | | Take them one rule at a time after the board runtime, which removes two of them |
| **`time.now()` is a float of milliseconds** | C: a `uint32_t` of ticks | A change of the board's contract, not a function beside `now()`: an optional whole clock a board header may give, the C runtime using it, and `tasks` counting in it, so that the loop of a board needs no float. Over `time.now()` it would still pay for the float; on a computer `int(time.now() / 1 ms)` is one line. What each runtime has is in [`plan-after-tasks.md`](plan-after-tasks.md) (A3). Beside the layout of an object |
| **Never run on hardware.** The STM32 header in [`board.md`](board.md) was written and not tried. Since chapter 51 every example runs on an ARM Cortex-M3 that QEMU emulates, which tries the C on a real processor's instructions, and since chapter 52 a second board folder drives that chip's own pin, timer and UART registers as far as QEMU emulates them. Neither is a real board | | This needs a board on a desk. It is the only item on this page that needs hands |

## 2. Numbers and memory

| Missing | What the others have | Recommendation |
|---|---|---|
| ~~**A packed `list[u8]`**: an item takes eight bytes (5.13a)~~ | C: `uint8_t buf[64]`. Rust: `Vec<u8>`, `[u8; 64]`. Go: `[]byte` | **Done** (36.2): a `list[u8]` takes one byte an item. A list of any other sized number but `u64` takes its own size an item since 0.52 (chapter 113, [`sized-ints.md`](sized-ints.md#lists-of-sized-numbers)): two bytes for `i16` and `u16`, four for `i32`, `u32` and `f32`, one for `i8`. A list of `bool` at one byte an item: **done** in 0.76 (chapter 137). `list[i16, N]` in a packed class: **done** in 0.62 (chapter 123) |
| ~~**A list of a fixed length**~~, whose size is known when the program is built | C, C++, Rust and Go arrays | **Done** (36.4): `list[u8, 64]`, with `[0] * 64` to fill one (36.3). Left: keeping its items in the object or on the stack, with no block from the pool (36.5) |
| ~~Bytes from and to a file~~ (6.16) | All seven | **Done** (chapter 36): `files.read_bytes` gives a `list[u8]`, `files.write_bytes` takes one |
| ~~**`u64`**~~ (2.8d), and `i64` as a name | All but JavaScript and Python, which have big numbers | **Done** (chapter 42): an operator between two `u64`s gives a `u64`, checked, and it meets an `int` only when the number is written. `i64` is not added: it would be a second name for `int` (42.1) |
| ~~**`f32`**~~ | C, C++, Java, Rust, Go | **Done** (chapter 41): sums in 32 bits, an f32 goes where a float is wanted, and an f32 beside a float is refused. `f32("0.5")` from text: **done** in 0.73 (chapter 134). Left: `math` in 32 bits (41.9) |
| ~~**`u8.max` and `u8.min`**~~ | Rust: `u8::MAX` | **Done** (42.7): `.max` and `.min` on every whole type, from `u8` to `u64`; `float.max`, `float.min`, `f32.max` and `f32.min` **done** in 0.67 (chapter 128) |
| ~~**A list written into the program that nobody may change**: a font, a CRC table, a picture~~ | C: `static const uint8_t font[]`. Rust: `static FONT: [u8; N]` | **Done** for 0.23.0 (chapter 83, [`tables.md`](tables.md)): `const font: table[u8] = [...]`, in flash on a board, owned by nobody. Left: ~~a `table[u16]` at two bytes an item~~ (done in 0.52, chapter 113: a table of a sized number takes its size an item); a table inside another type (`table[u8] or none`, `list[table[u8]]`, a dict, a type argument, an enum case, a field of a packed class); `zeno convert` writing C's `static const` arrays as tables (**done** in 0.70, chapter 131, for one read item by item) |
| ~~**A float as its bits**: the four bytes of an IEEE 754 single a meter or a CAN frame sends~~ | C: `memcpy` or a union. Rust: `f32::to_bits`. Java: `floatToRawIntBits` | **Done** for 0.59.0 (chapter 120, [`float-bits.md`](float-bits.md)): `f32.bits`, `f32.from_bits`, `float.bits`, `float.from_bits`, and `f32` and `float` fields of a packed class. Left: an `f16`, a NaN's payload |
| **A part of a list given without a copy**: `bus.write(frame.slice(a, b))` copies the part first | C: a pointer and a length. Rust: `&frame[a..b]` | Leave until a program finds the copy too slow. It works, and a copy of 4 KB is the largest any example makes |
| ~~**A loop that calls a function walks a copy of its list**: a frame of 7,000 bytes walked by `for byte in frame` needs a second block of 8,192 on a board~~ | C walks where the list lies, and leaves a change to the writer. Rust refuses the change | **Done** in 0.54 (chapter 115, [`walk.md`](walk.md)): the build follows every function the body calls, and copies only when one can change a list of the walked list's type, free an owned value, or run what it cannot read; with one owner a list of the function's own, or another field, is known to be another list. In 0.55 (chapter 116) a comprehension, `map`, `filter` and `reduce` follow the same rule, a constructor is read, and with one owner an add to another list is no reason. Left: a list a function changes through one parameter and not another, a function held as a value, a loop over a dict, the same with a collector |
| ~~**A `const` in a `case`, a range of numbers**: `case ACK` was a new name that took every value, and a misspelt case too~~ | C: `case ACK:`, GCC's `case '0' ... '9'`. Rust: `ACK =>`, `b'0'..=b'9'` | **Done** in 0.56 (chapter 117, [`match.md`](match.md)): a `const` in a `case` is its value, `case 0x30 to 0x39` takes both ends, a case of another file's enum by its bare name, two meanings refused, a case that can never be taken refused. A test after a pattern (`case n if n > 5`): **done** in 0.61 (chapter 122). Ranges of floats and of text: **done** in 0.74 (chapter 135). Left: open ranges |
| ~~**A format or an escape judged only when the line runs**: `{x:#x}`, `{name:x}` on a text, `\x1B` unknown~~ | C: `-Wformat`, `"\x1b"`. Rust: `format!` checked when compiled, `"\u{e9}"` | **Done** in 0.57 (chapter 118, [`escapes-and-formats.md`](escapes-and-formats.md)): every format is judged when checked by one table, a number format on a value that may be `none` is refused, builds lay such a value out as `run` does, `\x1B` and `\u{E9}`, a field or parameter with no type may not be spelled like a type. Left: a format judged for each call of a parameter with no type (text over several lines: done in 0.58) |
| **Small variables and parameters**: only a field of a class is stored at its size | C | Leave. The C compiler keeps them in registers either way |
| ~~**The layout of an object**: no promise of the order or the gaps between fields, and no fields of a few bits~~ | C: structs and bit fields. Rust: `repr(C)` | **Done, for 0.13.0** (chapter 72): `packed class Request high first { ... }` gives `bytes()`, `X.from_bytes`, `X.size`, and `number()` for 8 to 64 bits; fields `u1` to `u64`, `bool`, `list[u8, N]`, another packed class ([`packed.md`](packed.md)). An enum as a field: **done** for 0.60.0 (chapter 121), `mode: Mode as u2`, `none` for a number no case stands for. Left: a register of a class, a case for every other number (121.8) |
| **Pointers to more than numbers**, the address of a variable, `p - q`, a 64-bit register ([`unsafe.md`](unsafe.md)) | C, C++, Rust | Build as drivers ask. A pointer to an object first, since that is what a C library hands back |
| ~~**Units made of units**~~, and a unit a program names itself (1.15) | None of the seven have units at all. F# does | **Done** (chapter 43): `V * A` is `W`, `V / A` is `ohm`, `W * h` is `J`, `1 / s` is `Hz`, from a closed list. Charge (`mAh`, `Ah`): **done** in 0.69 (chapter 130). Left: speed, and a program's own units |
| **Numbers of a fixed number of decimals**, for a processor with no float unit | None as part of the language | Leave for a package. Since 0.63 such a class has the operators ([`examples/fixed`](../examples/fixed/), [`fixed.md`](fixed.md)) |
| **Code that is built only for one board** | C: `#if`. Rust: `cfg`. Go: build tags | A `const` and an `if` that the compiler drops when it can never be true. No second language inside the language |

## 3. The language

| Missing | What the others have | Recommendation |
|---|---|---|
| ~~An enum case with a number, an enum from a number, a loop over the cases~~ | C, C++, Java, Rust, Go (`iota`) | **Done** (chapter 35): `Ack = 6`, `int(Ack)`, `Reply(6)` gives a `Reply or none`; for 0.11.0 `Reply.cases`, every case as a list (69.1) |
| ~~**Several values from one function**, and `a, b = b, a`~~ | Python, Go, Rust, C++ | **Done** in 0.8.0 as two or more results and not as a new kind of value: `-> (int, str)`, taken apart where it is received ([`several-values.md`](several-values.md), chapter 57). A tuple that is kept in a list is a class |
| ~~**Generic enums**~~ (3.16e) | Rust, Java, C++ | **Done** (58.1): `enum Maybe[T]`, `Result[T, E]` |
| ~~**Bounds**~~ (3.16d) | Rust traits, Java, Go, C++ concepts | **Done** (58.3): `function largest[T is Ordered]` moves the error from inside the generic to the call. `Ordered` comes with Zeno, and since 0.64 `Addable` and the four others (chapter 125), which a class meets by saying it |
| ~~**A fault of the checker:** a generic class that is never made, whose method passes a list of its own `T` to a generic function, was refused~~ | | **Mended** for 0.11.0 (68.15): a generic that nothing uses is checked once with its types standing for anything, and a `list` of that now says nothing of the other generic's `T`, as the thing itself already did. |
| ~~**Generic interfaces**~~ (10.10) | Rust traits, Java, Go | **Done** (58.6): `interface Source[T]`, `class Countdown is Source[int]` |
| **A method with a type parameter of its own**, type arguments written at a call | Rust, Java, C++, Go | Left for later after item 11 (58.7): a function of the file that takes the object first does the same work, and the message says so. Types at a call stay unwritten (3.16b) |
| ~~**Something that runs when a block ends**~~ | C++ destructors, Rust `Drop`, Go `defer`, Python `with`, Java `try` with resources | **Done** in 0.8.0 (59.1): `owned class X is Resource`, whose `release` the owner's end calls. Left: a resource in a field or a list |
| **`finally`** | Python, Java, JavaScript | Leave. The item above does its work, and one way is the rule |
| ~~**A value chosen by a condition** in one line (`x if c else y`)~~ | All but Go | **Done** in 0.47.0 (108): `if c { a } else { b }` where a value is written ([`choice.md`](choice.md)) |
| ~~**Operators for a class** (`a + b` for two vectors)~~ | C++, Python, Rust | **Done** in 0.63 (chapter 124, [`operators.md`](operators.md)): `class Vector is Addable` with its `add`, and `Subtractable`, `Multipliable`, `Divisible`, `Negatable`, `Ordered`. An operator in a generic function, and a class given for `[T is Ordered]`: **done** in 0.64 (chapter 125). In a generic class: **done** in 0.68 (chapter 129). `%`: **done** in 0.71 (chapter 132). `&`, `|` and `^`: **done** in 0.75 (chapter 136). `**`, `<<`, `>>` and `~`: **done** in 0.78 (chapter 139). A number on the left of `*` and `+`: **done** in 0.80 (chapter 141). A number on the left of `-` and `/` since 0.97 (159), through `subtracted_from` and `divided_into`. Left: an object on the right of `%`, `**` and the bit operators |
| **Unions** other than `or none` (1.13) | Python, TypeScript | Leave. An enum that carries data is the one way |
| ~~**Text over several lines**~~; text that repeats (`"-" * 20`), an item counted from the end (`xs[-1]`) | Python, mostly | Text over several lines: **Done** in 0.58 (chapter 119, [`long-text.md`](long-text.md)): `"""` and `f"""`, the margin the closing line's, texts known before running joined into one. The other two have a way already (`slice`, `len`) |
| ~~**A set**~~ | Python, Java, Rust, C++, JavaScript | **Done** in 0.79 (chapter 140, [`sets.md`](sets.md)): the module `sets`, written in Zeno, of text or whole numbers. Left: a set of anything else, as a dict's keys |
| **A key of a dict that is not a str or an int**: an enum case, a float | All | Enum cases: later, with the next change that touches every runtime's dict. It is a third kind of key in sixteen runtimes (the interpreter, the VM, the C runtime, twelve targets), since each prints a dict and gives its keys from the value; the design is kept in [`plan-after-tasks.md`](plan-after-tasks.md) (A2). Today a list indexed by `int(case)`, made from `Reply.cases`, does the work ([`enum-numbers.md`](enum-numbers.md)). Floats: leave |
| **A second name for a type** (`type Volts = float`) | C, C++, Rust, Go | Leave. Units do this job better |
| ~~**A named function inside a function, in a build**; a method as a value; a default that is not written out~~ | | **Done** in 0.8.0: [`inner-functions.md`](inner-functions.md), [`method-values.md`](method-values.md). Two functions inside that call each other and use variables around them are left (56.18) |
| ~~**More than one thing at a time**: tasks that take turns~~; threads, `async` and `await`, channels | All seven, each its own way | **Done** for 0.11.0 as the one model a board can run: tasks that take turns, with a queue between them (`import tasks`, [`tasks.md`](tasks.md), chapter 68). A task that waits in the middle (14.2) is **done** for 0.12.0: `task function` and `wait` (chapter 71). Left, and not built (70.3): **`tasks.when` with no collector**, which needs a value two may hold (68.9); **a task's place used again**, which needs a function to give up an item of a list at the top of its file (68.10); a task due on every pass; sleeping with the processor stopped until the next interrupt; `tasks` on a page; two processors at once |
| **Something that gives its values one at a time** (`yield`) | Python, JavaScript, Rust, Go | Leave until a program asks |
| **Code that writes code**: macros, reflection, running at build time | C, C++, Rust | Leave. It is the hardest thing to keep unambiguous |
| **Inheritance, a second way to write a function, `import x as y`** | | Decided, and not limits ([`version-0.1.md`](version-0.1.md)) |

## 4. The library

| Missing | Recommendation |
|---|---|
| ~~A library written in Zeno~~ (6.10) | **Done** (chapter 33). A module that comes with Zeno may have a part that is a `.zeno` file kept inside the `zeno` program, joined in only when a program names something from it |
| ~~`hypot`, `sinh`, `cosh`, `tanh`, `gcd`, `clamp`~~ (6.21) | **Done**, as the first functions written in Zeno |
| ~~Random numbers~~ (6.21) | **Done**: the module `random`. What is left is a seed from the machine, which waits for the time of day |
| **The methods of text and lists in Zeno** (6.10) | Leave. They are called as `xs.insert(...)` and take items out of a list they were lent, which a function written in Zeno may do since 0.53 only with no collector (chapter 114) |
| ~~`program.exit(code)` and the environment~~ (6.19) | **Done** (chapter 34): `program.exit` and `program.environment`, in every engine and target |
| ~~Writing to the error stream~~ | **Done**: `program.warn(text)` (34.3) |
| ~~**A file read in pieces**~~ (6.12, 6.20) | **Done** in 0.8.0 (59.6): `files.read_from`, `files.write_to`, `files.append_to`, closed when the owner ends ([`files-in-pieces.md`](files-in-pieces.md)) |
| **An uncaught error of a library function written in Zeno names the library's line** (59.6, 33.2) | Leave for now. `files.read_from` of a missing file, uncaught, points at `library/files.zeno:86`, not the program's line. Naming the caller's line too wants a line for each call a library makes, in every engine |
| **On Windows a program reading the console itself waits in a port's `has_byte()` for the line** (75.4) | Leave until a program needs it. Pipes and files are exact there, as everywhere; a console of Windows keeps the rest of a line where no call that does not wait can see it, and code for it could not be tried by any workflow. Feed a serial program from a pipe or a file ([`serial.md`](serial.md)) |
| **In a C or LLVM build on Windows a file name goes through the code page, not UTF-8** (59.20) | A later version. A build opens a file with `fopen`, which takes a name through the machine's code page, and `files.list` takes names the same way so that what it lists opens; a name the code page cannot hold, made by another program, comes back with question marks. Taking names as UTF-8 there changes how every file function opens a path, in the runtime of every program, so it waits for a version that decides it |
| ~~**Folders**: what is in one, making one, joining the parts of a path~~ | **Done** in 0.8.0 (59.20 to 59.22, [`folders.md`](folders.md)). Removing one is left |
| **The date and the time of day** | Half done in 0.48 (chapter 109): the module `date` works out days, seconds, weekdays and texts ([`date.md`](date.md)), and a board reads a clock chip ([`clock-chip.md`](clock-chip.md)). What day it is on a computer, `date.now()`: **done** in 0.77 (chapter 138). Left: time zones and summer time, parts of a second |
| **The network** outside a page: a socket, an HTTP request | After tasks, for a server. `web.fetch` in a page is there |
| **Patterns in text** (regular expressions) | Leave for a package, or use `import python` |
| **Capital letters outside plain English** (3.14) | Settled for the language. A package for programs with the room |
| **JSON in a compiled program, and straight into a class** (18.5) | Build the first once the library can be written in Zeno. The second waits for generic bounds |
| **`program.run` in a build** (25.6) | Build as programs ask |
| ~~**A queue, a heap, a search in a sorted list**~~ | **Done** (chapter 90, [`order.md`](order.md)): `order.heap()`, `order.place`, `order.has`. The queue is `tasks.Queue`. A heap of objects of an `Ordered` class: **done** with a collector (chapter 132). Left: the same with no collector |

## 5. Tools

| Missing | What the others have | Recommendation |
|---|---|---|
| ~~**A debugger.**~~ **Done** for 0.10.0: `zeno build --debug` marks each statement of the C with its line of Zeno, and gdb steps through the `.zeno` file, on a computer and on the emulated board ([`debugging.md`](debugging.md)). Left: debug information through LLVM, and a value shown as Zeno writes it | All seven | |
| ~~**A REPL.**~~ **Done** for 0.10.0: `zeno repl` checks each entry with those before it and runs only the new lines ([`repl.md`](repl.md)). Stopping an entry without ending the REPL: **done** in 0.106 (166, Ctrl-C). Left: editing the line, a REPL in the playground | Python, JavaScript, Java | |
| **Tests of a compiled program**, a message on `assert`, something run before each test (10.21) | Rust, Go | The first two are done (`zeno test --build`, 13.1). Before each test: **done** in 0.99 (160, [`testing.md`](testing.md)); after each test: **done** in 0.103 (163). Left: after each test under `--build` |
| **How much of a program its tests ran, and timing a function** | Go, Rust | How much: **done** in 0.100 (161, `zeno test --cover`); how long each test took: **done** in 0.101 (162, `--time`). `--time` under `--build`: **done** in 0.104 (164). `--cover` under `--build`: **done** in 0.105 (165). Left: a benchmark that runs a function many times |
| **In the editor: rename, every use of a name, going to a field** (9.11, 17.4): **done** for 0.10.0, with completion ([`lsp.md`](lsp.md), 67.11 to 67.24). Left: renaming a module with its file, and a type parameter | All | Done |
| **The VS Code extension is a folder to copy**, and not in the Marketplace | | Needs an account, like the stores in [`stores.md`](stores.md) |
| **Pages made from the comments of a program** | Rust, Go, Java, Python | Later, when packages exist that need them |
| **Compiling one file at a time** (7.11) | C, C++, Rust, Go, Java | Leave until a program is large enough to wait for |
| **The registry is empty**, and no package has been published through its form | | Publish the first one. `examples/filters` is ready-made |
| ~~**`zeno build x.zeno -o name` takes `-o name` in silence**~~ **Done** for 0.15.0: every command refuses a word it does not take, naming the nearest option, and `zeno build` takes `-o <name>` (decisions 74.1 to 74.4) | All | Done |

## 6. Where a program can run

| Missing | Recommendation |
|---|---|
| **A real board.** See part 1 | The first platform to add |
| **A page that is compiled and has `import web`.** `--web` carries the interpreter (14.1). `--target html` is compiled and small, and has no `web` module | Give the JavaScript target the `web` module. The book's line on this is half out of date: the compiled page exists since 0.5 |
| **Canvas images and curves, more than one finger, the address bar** (16.13) | As pages ask |
| **The playground**: one file, no colours, no Stop button (16.12) | Small. Build with the next change to the playground |
| **A window on a desktop, a phone** | Far off. The Kotlin and Dart targets are the way to a phone, and neither has a screen module |

## 7. Firmware builds and builds with no collector

Each of these runs under `zeno run` and is refused by one kind of
build. They are item 9 in the order. What a build with no collector
still refuses, all by design, is the table in
[`no-collector.md`](no-collector.md); what every build still refuses
is the table in [`compiler.md`](compiler.md).

| Refused | Recommendation |
|---|---|
| ~~A function that says `raises`, used as a value in a firmware build (5.5l)~~ | **Done** in 0.8.0: `function(str) -> int raises ValueError` ([`raises-in-types.md`](raises-in-types.md), chapter 56) |
| ~~`list[int or none]` with no collector (5.16h)~~ | **Done** in 0.8.0: the list owns a block of the pool for each number, as it owns its copy of each text ([`none-list.md`](none-list.md)). The number and a flag side by side, with no block, is left for later (56.18) |
| ~~A dict of lists or objects with no collector (10.14)~~ | **Done** in 0.8.0: the dict owns its values, as a list owns its items ([`dict-owned.md`](dict-owned.md)) |
| ~~A list or an object as what a type parameter stands for, with no collector (5.16i, 5.19f)~~ | **Done** in 0.8.0: `Stack[Frame]`, and `take T` ([`generic-owned.md`](generic-owned.md)) |
| ~~A few moves of an owned value (5.8i, 5.15e, 5.17d), and `raise e` (5.9d)~~ | **Done**, or kept by design: a function that is kept takes what it uses (5.17d, [`kept-functions.md`](kept-functions.md)); `take slot.task` moves out of a field (5.8i, [`take.md`](take.md)); `raise e` builds. Taking an item out of a list while a `for` walks it stays refused by design (5.15e): the loop is still looking at the items |
| ~~The pool's size on the compiler's line (5.9j); spare blocks not filled with a pattern (5.9k)~~ | **Done** in 0.8.0: `zeno build --pool 4096`, and with `--memory` a block given back is checked ([`pool-size.md`](pool-size.md)) |
| ~~A function of an interface with a default; an owned class as an interface (10.5, 10.10)~~ | **Done** in 0.8.0: a plain value that each class writes the same, a function that takes out standing for one of an interface, and `owned interface` ([`interfaces.md`](interfaces.md), 58.20 to 58.22) |
| ~~A function that takes an item out of a list it was lent, or gives a field of it a new value, with no collector (5.19k)~~ | **Done** in 0.53 (chapter 114): through a parameter or a `let` at the top of the file; each call is held where it is to what the change would be held to there ([`one-owner.md`](one-owner.md#only-the-owner-takes-an-item-out), [`worklist.md`](worklist.md)). Left: such a function given as a value, when it changes what its parameter owns |
| A function of an interface with a type of its own (10.5) | With generic interfaces |
| A board's built-in as a value (`let open = spi`, then `open(0, 1 MHz)`) in every build but `zeno run` | Leave until a program asks: the bus is opened by name in every example, and the message says `zeno run` takes it |

## How Zeno compares, feature by feature

"Yes" means the language has it as part of itself or of the library
that comes with it.

| | C | C++ | Python | JS | Java | Rust | Go | Zeno |
|---|---|---|---|---|---|---|---|---|
| Sized whole numbers to 64 bits | yes | yes | no | no | yes | yes | yes | yes |
| A 32-bit float | yes | yes | no | no | yes | yes | yes | yes |
| A list of a fixed length | yes | yes | no | no | yes | yes | yes | yes |
| Bytes packed one to a byte | yes | yes | yes | yes | yes | yes | yes | yes |
| Registers and raw pointers | yes | yes | no | no | no | yes | some | yes |
| Interrupts | yes | yes | no | no | no | yes | no | counted, no handler |
| Builds with no library under it | yes | yes | no | no | no | yes | no | nearly |
| Numbers with units | no | no | no | no | no | no | no | yes |
| Overflow checked | no | no | no need | no | no | in debug | no | yes |
| `none` checked before use | no | no | no | no | no | yes | no | yes |
| Errors a function must declare | no | no | no | no | yes | yes | no | yes |
| Enums that carry data | no | some | no | no | some | yes | no | yes |
| An enum case with a number | yes | yes | yes | no | yes | yes | yes | yes |
| Generics | no | yes | no | no | yes | yes | yes | yes, with bounds |
| Several results from a function | no | yes | yes | yes | no | yes | yes | yes |
| Cleaning up at the end of a block | no | yes | yes | yes | yes | yes | yes | freeing only |
| Operators for a class | no | yes | yes | no | no | yes | no | yes, said by the class (0.63.0) |
| Threads or tasks | yes | yes | yes | yes | yes | yes | yes | tasks that take turns (0.11.0) |
| Modules and packages | no | some | yes | yes | yes | yes | yes | yes |
| A formatter with the language | no | no | no | no | no | yes | yes | yes |
| A test runner with the language | no | no | yes | yes | no | yes | yes | yes |
| A language server | yes | yes | yes | yes | yes | yes | yes | yes, with completion, every use of a name and rename (0.10.0) |
| A debugger that shows the source | yes | yes | yes | yes | yes | yes | yes | yes, through C (0.10.0) |
| A REPL | no | no | yes | yes | yes | no | no | yes (0.10.0) |
| Calls C | is C | yes | yes | yes | yes | yes | yes | being built |

## What was tried for this page

These were run on the compiler built from `main` on 2026-11-18, and
each was refused as the list says: `u64`, `f32`, `int or str`, `3 V *
2 A`, `program.exit`, the environment, `math.hypot`, `math.sinh`,
`math.clamp`, `import random`, `assert` outside a test,
`files.read_bytes`, `enum Maybe[T]`, `interface Ordered[T]`, a named
function inside a function in a build, `import json` in a build,
`list[int or none]` and a dict of lists with `--no-collector`, a
tuple, `-> (int, str)`, `a, b = b, a`, an enum case with `= 1`,
`defer`, `finally`, `async`, a set, `u8.max`, the address of a
variable, an enum case as a key, `"ab" * 3`, `xs[-1]`, text between
three quotes, `x if c else y`.

Since this page was written, `math.hypot`, `math.sinh`, `math.clamp`
and `import random` are no longer refused: see part 4. With
`--no-collector`, a dict of lists and `list[int or none]` build since
0.8.0: see part 9.

Two lines of the book's appendix are no longer the whole story.
`sort` by a function came in 0.3. And a compiled page exists since
0.5 as `--target html`, without the `web` module.

The rest of the appendix was taken from the documents and not run
again: the moves of an owned value, `raise e` with no collector, the
functions of an interface, and the web items.
