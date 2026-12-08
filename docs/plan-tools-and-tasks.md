# The plan after the converters: 0.9.0 made ready, the tools, then tasks

This page builds nothing. It says what is built next, in what order,
and how each part is to be built and tested. The reasons for the
choice itself, why the tools and not one more converter, are chapter
66 of [`decisions.md`](decisions.md).

It was written on 2026-12-08, against `main` at `9a26da8` (0.9.0, not
released). Every "today" below was tried on that compiler, or read in
its code; the list is near the end.

| | Part | What a program or a person asks for it with | Version | Chapter |
|---|---|---|---|---|
| 0 | 0.9.0 made ready to release | nothing new | 0.9.0 | 66 |
| 13.3 | Stepping through a `.zeno` file | `zeno build --debug` | 0.10.0 | 67 |
| 13.5 | Completion in the editor | the editor's request to `zeno lsp` | 0.10.0 | 67 |
| 13.6 | Every use of a name, renaming, where a field is declared | the same | 0.10.0 | 67 |
| 13.4 | A REPL | `zeno repl` | 0.10.0 | 67 |
| 14.1 | Tasks that take turns | `import tasks` | 0.11.0 | 68 |

The numbers are those of [`missing.md`](missing.md) and of
[`plan-9-14.md`](plan-9-14.md), where each of these parts was designed
on 2026-11-19 and then put off. Those designs stand. This page does
not copy them: under each part it says where the design is, what
today's code says about it, and what is settled here that the design
left open. Where the two pages differ, this one is the later.

The order is by what a board needs first (a debugger), then by what
stands on what: renaming stands on the places that completion and the
definition of a field add, and tasks stand on nothing here but are the
largest, so they come last and get a release of their own.

## How the work is done

One builder builds. The writer of this page, the planner, writes no
compiler code: it rules on questions and reads what is built.

- **Before a part is begun**, the builder reads its design against the
  code as it is, and sends the planner what the code says differently
  and what the design does not say. The planner rules, and the ruling
  is written into "Changes to this plan" at the end of this page, in
  the same commit series as the part.
- **Whenever the builder is not sure**, it asks before it builds. A
  question costs minutes. A rule of the language built on a guess is
  in every program afterwards.
- **When a part is whole**, the builder sends its range of commits.
  The builder goes on with the next part and does not wait. What the
  reading finds is mended before the next part is sent. A release is
  the gate: nothing goes out with a finding open.
- A design question is never kept for the owner of the language: the
  planner takes the choice it would recommend and writes the reason
  down. Two things are his alone: a release, and anything that needs a
  board on a desk. Neither is waited for; the work goes on beside it.

### The rules every part keeps

They are the rules of `plan-9-14.md` ("Rules for every part"), as its
section 6 changed them. In short:

1. **Nothing that is accepted today comes to mean something else.**
   Each part below says how it passes.
2. **No word is taken.** `debug`, `repl` and `tasks` stay names a
   program may give its own things, and a program's own `tasks.zeno`
   wins over the module that comes with Zeno. Each has a test.
3. **Everything new is asked for**, by a flag, a command, an `import`,
   or a request the editor sends. Nothing starts by itself.
4. **A program that asks for nothing new is the program it was.**
   `tools/same.py` compares the C, the IR, `zeno join` and `zeno
   bytecode` with the last release, byte for byte, for every example,
   every program of the targets, every sample of the book and the
   benchmarks. The last release is 0.8.0 until 0.9.0 is out. What it
   found goes in the commit message or the chapter.
5. **No benchmarks.** No counts, no timings, no tables of sizes. They
   are run only if the owner asks.
6. **Where a build cannot do a thing, it refuses with a message that
   says what to write instead.** Every refusal has a test of its
   words.
7. **The five questions of the audit** ([`audit.md`](audit.md)) are
   asked of every new rule.

### What "done" means for a part

- Tests in the place the feature lives, the awkward paths and not
  only the plain one.
- `cargo test` passes in a release build at every commit, and in a
  debug build at the end of the part.
- The workflows the change starts are green on the part's last commit.
  They are read after the push, by their jobs and not by the list of
  runs, and not waited for at each commit. `board`, `minimal` and
  `plain` after any change to `emit_c.rs`, `minimal.rs` or
  `runtime.c`; `targets` after any change a target can see.
- Windows and macOS are tried with the `trial` workflow at the end of
  the part. Nothing is called working there without such a run.
- It is written down: its numbered decisions in the chapter, a page in
  `docs/` that walks through how it is built and ends in "Things to
  try", the rows of `missing.md` and of the README struck or changed,
  the page it changes ([`lsp.md`](lsp.md), [`compiler.md`](compiler.md))
  brought up to date, a paragraph in the notes of its release, and a
  line for each commit in `tools/history-notes.txt`.
- What is left is listed under "Left for later" in the chapter.

The book and the website are brought up to date once for each
release, at its end, and not at each part.

### Commits

Small commits, each of which passes `cargo test`, pushed to `main`.
No merge commits. Every commit is the owner's, with his name and
address and no other name in the message, the files or the trailers;
[`release.md`](release.md) and the notes of the project say how that
is checked before each commit.

---

## 0. Zeno 0.9.0 made ready to release

0.9.0 is the release for code that is already written in another
language: `inline` blocks, and `zeno convert` for Python, C,
JavaScript, TypeScript and Java. All of it is on `main`. No further
language is added to it (66.1), so what is left is to show that it can
go out.

**Today.** `docs/releases/0.9.0.md` has paragraphs for the blocks and
for Python and C. It has none for JavaScript and TypeScript (chapter
64), for Java (chapter 65), or for the block of Java (65.1), and its
first paragraph on blocks still names three languages. The book has
its chapters (22g, 22h). The last commits, of 2026-12-01, are not in
`tools/history-notes.txt`.

**What is done.**

1. Every workflow is read on the head of `main`: `targets`, `convert`,
   `board`, `minimal`, `plain`, `refused`, and `trial` on Windows and
   macOS, started by hand where the last commit did not start it. What
   is red is mended first.
2. `cargo test` in a debug build.
3. `tools/same.py` against 0.8.0, for a program with no block.
4. The notes of 0.9.0 are finished: JavaScript and TypeScript, Java,
   the block of Java, and what each converter keeps. The README's
   lines on `zeno convert` and the row of `missing.md` are read
   against them.
5. The book is built and its pages put in `book/dist`, and the
   website's pages for the two newer converters and its roadmap are
   brought up to date and pushed. The website is not deployed before
   the release.
6. The release workflow is started by hand **without** "publish",
   which builds and checks all ten and releases nothing.
7. The builder reports the commit that is ready. Call it R.

**The release itself is the owner's**, as every release is. It is
asked of him when this plan is sent to him, and again with R if he
has not answered. Nobody waits for it: 13.3 is begun the moment R is
reported.

- If 0.9.0 is approved before the first commit of 13.3, the tag goes
  on the head of `main`, and the first commit after it sets 0.10.0
  (`Cargo.toml`, `Cargo.lock`, `tools/install.sh`) and begins
  `docs/releases/0.10.0.md`.
- If it is not, the first commit of 13.3 sets 0.10.0 all the same,
  and the tag `v0.9.0`, when it is approved, goes on R: R says 0.9.0
  in `Cargo.toml`, the release workflow builds what the tag names, and
  nothing of 0.10.0 is in it. The history of 0.9.0 and the recipes of
  the stores are then committed on `main` as after every release.

## 13.3 Stepping through a `.zeno` file: `zeno build --debug`

**The design** is section 13.3 of `plan-9-14.md`: a `#line` mark in
front of each statement, the C compiler asked for `-g`, the runtime
marked back to the C file, refused with `--llvm`.

**Today.** `zeno build --debug a.zeno` says "cannot read `--debug`",
so the flag is free. In `emit_c.rs` every statement of a program goes
through one function, `stmt`, and every `Stmt` has a `span` that knows
its file and its line in that file. `with_blocks_placed` already
writes pairs of `#line` for an `inline c` block (61.10): a mark that
names the `.zeno` file, and a mark that goes back to the C file, whose
line is only known when the whole file is put together. A test holds
every `#line` that names the C file to its true line. `main.rs`
chooses `-O3`, `-Os` or `-O2`; a board's own flags come after them.

**Settled here.**

1. **One mark for each statement**, at the line it starts on, written
   by `stmt`. A statement that holds a block (`if`, `while`, `for`,
   `match`, `try`) has its mark on its first line, and each statement
   inside has its own. The first line of a function has one too, so
   that `break z_twice` stops on a line of Zeno (Changes 3).
2. **C that comes from no statement is the C file's.** The types, the
   helpers the compiler writes, and the runtime are marked back to the
   C file, in the two steps a block uses. The test that holds those
   marks to their true lines covers them. A function the compiler
   writes out of the program's own statements (a method, a function
   written as a value, a kept function, each use of a generic) carries
   the marks of those statements.
3. **A block of C keeps its own marks** in a `--debug` build, and the
   two kinds do not undo each other: a step from a statement into a
   function of a block shows the block's line in the `.zeno` file.
4. **`--debug` chooses how the C is compiled, and nothing else.** It
   adds `-g`, and the level becomes `-Og`, in every build, since a
   program being stepped through must run its lines in order. Which
   checks the C has is still chosen by `--release`, `--fast` and
   `--minimal`, each of which goes with it: the mistake that shows only
   in a build with no checks is the one a probe is for. A board's
   flags still come last, so a board that says `-Os` gets `-Os`; its
   flash is its own business.
5. **Where it goes.** With `zeno build` in every build that writes C:
   ordinary, `--firmware`, `--no-collector`, `--owned`, `--board`. With
   `zeno test --build`, so that a compiled test that fails can be
   stepped through. It is refused, each with its own message, with
   `--llvm` (debug information in IR is a tree of its own), with
   `--target` and `--web` (they write no C), and with `zeno run` and
   `zeno check`.
6. **A variable is shown under the name the C gives it.** The page
   has the table: how a name of Zeno is spelt in the C, and how a
   number, a text, a list and an object are looked at in gdb. Nothing
   is installed into gdb.
7. **Nothing else changes.** An error's message, what the program
   prints and what it ends with are those of the build without the
   flag.

**Tests.** Without the flag, the C is the C of the last release
(`tools/same.py`), and a unit test already says a program with no
block has no `#line`. With it: each mark names the right file and
line, in a program of several files (7.12), in each kind of build of
point 5, with and without a block of C; every mark that names the C
file names its true line; each refusal's words. **gdb is driven by a
test**, on the computer and on the emulated Cortex-M3 (QEMU's gdb
stub): a breakpoint at `file.zeno:line` is reached, `next` moves one
line of Zeno, `step` enters a function of the program, `print` shows a
variable. The workflow installs gdb, and the test fails there if gdb
is missing; it is skipped, and says so, only on a machine of a person
that has none.

**The page** is `docs/debugging.md`: a session on the computer, one on
the emulated board, the table of point 6, and the few lines of a
`launch.json` with which VS Code's own debugger steps through the
`.zeno` file by way of gdb.

**Left for later.** Debug information through LLVM; a variable shown
as Zeno writes it (a printer for gdb); loading and starting the
program on a board in the same step.

## 13.5 Completion in the editor

**The design** is section 13.5 of `plan-9-14.md`: the server mends the
line being typed so that the file parses, puts a name no program can
write where the cursor is, and the checker notes what can stand there.
An answer comes from the checker or is empty (9.11).

**Today.** `lsp.rs` answers `hover` and `definition` in `meaning`: it
lexes the editor's text (`lexer::lex_written`), loads the program the
file belongs to (`modules::load_in`), checks it, and looks the place
up in `Types::uses()`. It offers three abilities: formatting,
definition and hover.

**Settled here.**

1. **The name at the cursor is put among the tokens, not into the
   text.** Its spelling is one the lexer refuses, as the names the
   compiler makes for itself are. Then no text a program can hold sets
   completion off, and no file is ever changed by it.
2. **A word half typed** (`port.wr` with the cursor after `wr`) is
   taken out and the name of point 1 stands in its place. The answer
   is everything that can stand there; the editor narrows it to what
   begins with `wr`, as editors do.
3. **What the server says it can do:** `completionProvider`, set off
   by `.` as well as by the editor's own key. Nothing is worked out
   later for one item (`resolveProvider` is off).
4. **After a dot:** on an object, its fields and methods, and those
   that are private only in the file that declares the class
   ([`private.md`](private.md); Changes 5);
   on a list, a text and a dict, the methods the checker itself would
   take, read from the checker's own table and not from a second list;
   on the name of a number with a size (`u8.`), `max`, `min` and
   `wrap`, and on such a number itself nothing (Changes 5); on a module, what it gives, for a file of
   the program, a package, a module that comes with Zeno and its part
   written in Zeno; on an enum, its cases. On a value that may be
   `none` the answer is empty, as the checker refuses the dot there;
   inside an `if` that has ruled `none` out it is the type's.
5. **Anywhere else:** every name that can be seen from the place, the
   nearest first where one hides another, each with its type. The
   words of the language are not offered: an editor offers the words
   of the file already.
6. **Each item** has its name, its kind as the protocol names kinds
   (field, method, function, variable, class, module, enum member),
   and its type, as `hover` shows it.
7. **The mended text is used for the answer and for nothing else.**
   The mistakes the editor is shown come from the text as it is.

**Tests.** Those of the design, and: a half-typed word; a private
field inside and outside its class; a module that comes with Zeno and
one written in Zeno; a value that may be `none`, before and inside the
`if`; the mistakes shown are the same before and after a request.
`editors/talk.py` asks for a completion and prints both sides.

**Left for later.** Completion in a file that cannot be mended; the
words of the language; the parameters of a call shown as it is typed;
the parameters and result of a built-in method, in hover and
completion alike (both change together when they do).

## 13.6 Every use of a name, renaming, and where a field is declared

**The design** is section 13.6 of `plan-9-14.md`: the checker's `Use`
says for each use which declaration it means, so every use of a name
is the uses with one declaration, and a rename writes the new name at
each. A field and a method gain the place they are written.

**Today.** `checker::Use` has `at`, `name`, `ty` and `declared`.
`ast::Field` has no span, and a test in `lsp.rs` says that
`definition` on `.x` answers nothing and that `textDocument/rename` is
not known. `meaning` loads the program **from the open file**: a file
that imports the open file is never read. So for a function of
`shapes.zeno`, asked about in `shapes.zeno`, its uses in `main.zeno`
are not seen today. The design did not say which program "every file
of the program" is.

**Settled here.**

1. **Which program.** The uses are those of the program that starts
   at the `main` of the folder the file belongs to (`zeno.package`'s
   `main`, or `main.zeno`), read with the editor's text for every
   open file. Where the open file is not reached from that `main`, or
   the folder has none, the open file is the start as well. In a
   package, which has no `main`, every `.zeno` file of the folder is a
   start, and what each finds is put together.
2. **What the server says it can do:** `referencesProvider`;
   `renameProvider` with `prepareProvider`, so that a refusal is shown
   before a new name is typed; and `definition` and `hover` on a
   field and on a method.
3. **A rename is whole or it is refused.** It is refused, with a
   reason the editor shows, when the new name is not a name; is a
   word of the language; is declared already where it would hide or
   be hidden; when the declaration is in a package, comes with Zeno,
   or is a function of an `inline` block; and **when the program has a
   mistake**, since the checker's record is then not whole and a
   rename from half a record is wrong in silence.
4. **Every kind of place a name stands is in the record, or names of
   that kind are not renamed.** A name inside an f-string, in a `from
   ... import` line, in a type (`let p: Point`), in a `match`, in a
   `test`, after `is` in a class's first line; the last part of
   `shapes.area`, where only `area` changes. The builder lists the
   kinds the checker records today before it builds. A kind it does
   not record is added to the record, or renaming a name of that kind
   is refused with a message. A rename never changes some of the
   places.
5. **The answer is the edits, and the editor makes them**, also in
   files that are not open. The server writes no file.

**Tests.** Those of the design, and: a function of a module asked
about from the module's own file, with uses in two other files; each
kind of place of point 4; a program with a mistake; a package. After
each rename the program must check, and print what it printed.

**Left for later.** Renaming a file with its module; a list of what a
file declares, for the editor's outline.

## 13.4 A REPL: `zeno repl`

**The design** is section 13.4 of `plan-9-14.md`: an entry is checked
and then run by the interpreter, in one program that grows; an entry
that is a value shows it; a name can be declared again; plain lines,
the same from a file as from a keyboard.

**Today.** `zeno repl` says "unknown command `repl`". `let repl = 4`
is a program. `interpreter::run_tests` shows the interpreter going on
after a program's last statement.

**Settled here.**

1. **Checked as a whole, run a piece at a time.** Each entry is
   checked together with every entry that was taken before it, by the
   checker as it is. Only the new statements are run, in the
   interpreter that ran the others. `zeno repl` is checked as `zeno
   run` checks: not strict.
2. **A mistake the checker finds** shows as `zeno check` shows it, and
   the entry leaves nothing behind. **An error while an entry runs**
   shows as `zeno run` shows an error nobody caught, and the REPL goes
   on: what the entry did before the error is done, and a `let` that
   did not get its value declares nothing.
3. **A name declared again takes the place of the old one for every
   entry after it.** A function entered before it goes on meaning the
   old one, since that is what it was checked against. The page says
   so in its first lines, with the example, beside the one rule that
   differs from a file.
4. **The prompts** (`> `, and `. ` for a line that goes on) are
   written only to a terminal. What an entry prints is the same either
   way, so a file of entries is a test.
5. **It ends at the end of its input** (Ctrl-D; Ctrl-Z and Enter on
   Windows) and where `program.exit` says. There is no word that ends
   it and no commands of its own: a name such as `exit` is a
   program's.
6. **`import` is what it is in a file**, read from the folder `zeno
   repl` was started in. A `test` is refused, with a message that
   names `zeno test`.
7. **It takes no flag and no file.** `zeno repl x` is refused with a
   message that names `zeno run`.

**Tests.** Files of entries with what they must print: a value, a
`none`, a text with its quotes, an open bracket over three lines, a
function, a class, a name declared again and an older function that
still means the old one, a mistake that leaves nothing, an error that
leaves what was done, an `import` of a module of the folder and of
one that comes with Zeno, a `test`. A program that calls its own
variable `repl`.

**Left for later.** Editing the line, and the lines before it; a
module read again after its file changed; a REPL in the playground.

## 14.1 The module `tasks`

**The design** is item 14 of `plan-9-14.md`, "The model" and 14.1: one
thing runs at a time and runs until it returns; `tasks.every`,
`after`, `queue`, `when`, `when_edge`, `run`, `stop`; written in Zeno,
in `library/tasks.zeno`. 14.2, a task that waits in the middle, is
**not** built: it needs new words, and is put to the owner with the
programs of 14.1 beside it (66.4).

**Today.** `import tasks` says there is no such module. `let tasks =
3` is a program. Of the three things the design said the library must
learn, two are there: a part written in Zeno holds classes
(`library/files.zeno`, `Reader` and `Writer`) and a `var` at its top
(`library/random.zeno`). The third is not shown yet: `math.zeno` and
`files.zeno` import only their own module, and `tasks` needs `time`
and, for `when_edge`, `board`.

**Settled here.**

1. **`tasks` is written in Zeno and nothing else**, as `random` is.
2. **A program that does not call `when_edge` does not get `board`.**
   Of a part's functions only those a program reaches are kept; the
   builder shows first that the same holds for what a part imports. If
   it does not, that is mended in `modules.rs` before `tasks` is
   written, or the planner is asked.
3. **What a task is given is a function that declares no error**
   (`function()`, `function(T)`, `function(int)`). One that says
   `raises` is refused by its type in a firmware build and with no
   collector (56.1, 56.4), with the message a wrong function type gets,
   so an error is caught inside the task that can have it; an ordinary
   build and `zeno run` take it, and its error ends the program at its
   own line (corrected in Changes 16). An error no function declares, such as an item past the
   end, ends the program with its message, as it does anywhere.
4. **The order.** Tasks that are due together run in the order they
   were made. A queue's task is called once for each item, oldest
   first, and the other tasks that are due get their turn between two
   items.
5. **A task that is late runs once.** `every` is due again one period
   after it was last due; when that is already past, it is due at the
   next such moment still to come. A loop that was held up does not
   run a task five times in a row to catch up.
6. **`tasks.run()` sleeps until the next thing is due** when nothing
   is, with `sleep`. It returns when `tasks.stop()` was called, or no
   task is left that can ever be due.
7. **With no collector** a queue owns what is put in it and gives it
   up when it is taken (56.11, `take T`). The loop makes nothing new on
   each turn.
8. **On a page** (`--web`, `--target html`) `import tasks` is refused,
   with a message that names `web.every`. A target that has no clock
   or no sleep refuses it by name too; the builder lists them first.

**Tests.** Those of the design: `tools/targets/edge-tasks.zeno`, time
driven by the simulated board's clock so that the test waits for
nothing, and the same program on the emulated Cortex-M3 with
`when_edge`, no collector, and a pool that does not grow over ten
thousand turns. And: a late task (point 5); a function that says
`raises` handed to `every`; a program with its own `tasks.zeno`; a
program without `when_edge` whose C has nothing of `board` in it.

**The page** is `docs/tasks.md`. The README's row "`async` /
`await`" is changed to say what Zeno has. The row "Threads or tasks"
of `missing.md` becomes "tasks that take turns".

**Left for later.** 14.2; sleeping with the processor stopped until
the next interrupt, which needs one more function of the board;
`tasks` on a page; two processors at once.

---

## What was tried for this page

On the `zeno` built from `9a26da8`: `zeno build --debug a.zeno`
("cannot read `--debug`"); `zeno repl` ("unknown command `repl`");
`import tasks` ("there is no module `tasks`"); a program whose
variables are called `tasks`, `repl` and `debug`, which runs and
prints their sum.

Read in the code and not run: `stmt` in `emit_c.rs` as the one way a
statement is written; `with_blocks_placed` and its test of the marks;
the flags `main.rs` gives the C compiler, and where a board's flags
go; `meaning` in `lsp.rs`, the three abilities the server names, and
its tests that say rename is unknown and `.x` has no definition;
`checker::Use`; `ast::Field`; the parts of `library.rs`, and the
`var` at the top of `library/random.zeno`.

Not read: the list of issues and the runs of the workflows on GitHub,
which the place this page was written in could not reach. Part 0
begins by reading them.

## Changes to this plan

Each ruling made while the parts are built is written here, with its
date and its reason, as in `plan-9-14.md`.

### 1. 2026-12-08: the release of 0.9.0 is approved, once it is green

The owner of the language was asked, the day this page was written,
whether 0.9.0 is released once its checks pass, and answered yes. So
part 0 does not end with a report and a wait. It ends with the
release: when steps 1 to 6 are done and every workflow is green on the
head of `main`, the builder tags that commit `v0.9.0` and pushes the
tag, reads the release run to its end, and then does what follows
every release ([`release.md`](release.md)): the history, the recipes
of the stores, and the website deployed. The first commit of 13.3 sets
0.10.0, after the tag. The second of the two cases at the end of part
0, a tag put on R later, no longer comes up.

The approval is for 0.9.0 as part 0 describes it, and for nothing
after it. 0.10.0 and 0.11.0 are each asked for when they are ready.

### 2. 13.3, 2026-12-08: six things the code asked

The builder read 13.3 against the code and sent six points. Each is
taken as sent, three with something added.

1. **The mark of a function stands between its first line of C and
   its `{`**, and not in front of the first line. `minimal.rs` cuts
   the top of the C into items, and a line that begins with `#` at the
   top is an item of its own, so a mark in front of a function would
   be parted from it in a `--minimal` build. What point 1 of 13.3 asks
   for is unchanged and is what the test holds: `break` on a function
   stops on a line of the `.zeno` file, with gdb on the computer and
   on the emulated chip. The function is still said to be declared in
   the C file, so `break twice` finds it and `break blink.zeno:twice`
   does not; the page says so beside the table of names.
2. **The marks back to the C file are written by the last pass**, the
   one that places a block's marks today, after the `}` at the start
   of a line that ends a function made of statements. It runs after a
   `--minimal` build is put together. **Added:** inside a block of C
   the pass writes nothing. A block is the programmer's own C and has
   a `}` at the start of a line after each of its functions; a mark
   back to the C file there would give the rest of the block to the
   wrong file. A block's two marks are its own, and a test builds a
   block of two functions and a struct with `--debug` and holds each
   of its lines to its line in the `.zeno` file.
3. **`--fast --debug` is `-g -Og -fno-math-errno`.** `-fno-math-errno`
   is not a level: it is part of what `--fast` means for the C, and
   point 4 of 13.3 changes the level and nothing else.
4. **A file is named in a mark as errors name it**, with `/` for `\`.
   **Added, three things.** A debugger opens the file a mark names,
   from the folder the C compiler was started in. So where the name
   an error uses does not lead to the file from that folder (`zeno
   build --debug sub/blink.zeno`, a module in a folder of the
   program), the mark has the path that does, and a test builds from
   another folder and has gdb `list` the lines of the program and of a
   module. A block's marks spell a file as the statements' marks do,
   so that the debugger sees one file and not two. And **the part of
   the library that is written in Zeno is marked as the runtime is,
   back to the C file**: its `.zeno` files are inside the `zeno`
   program and not on the person's disk, and a debugger must not name
   a file it cannot show. An error's message still names
   `library/files.zeno`, as before (33.2). Left for later: stepping
   through the library's own Zeno.
5. **gdb is driven by a `cargo test` on the computer**, skipped with a
   line where there is no gdb, and failing where `CI` is set on Linux
   and there is none. `trial.yml` and `release.yml` install gdb, as no
   workflow runs `cargo test` on a push. The emulated chip is driven
   by `tools/debug.py`, run by `board.yml` with `gdb-multiarch`.
   **Added:** gdb is started with `-nx -batch`, with debuginfod off,
   and with a limit of time after which the test fails, since the
   test is now in the way of every release and must not hang one.
6. **The refusals** are as sent: with `--llvm`, `--target` and
   `--web`, and with `zeno run`, `zeno check` and `zeno test` without
   `--build`. `zeno run a.zeno --debug` is not one of them: a word
   after the file is the program's own, as it was (rule 1).

**Part 0 and the tag.** The builder's session cannot start a workflow
by hand until the project names the repository where it now lives.
`trial` on Windows and macOS and the release workflow without
"publish" are both started by hand, and 0.9.0 is not tagged without
them: nothing is called working on a system without such a run. Until
they have run, `main` stays at the commit part 0 ends on, and 13.3 is
built and not pushed.

### 3. 13.3, 2026-12-08: two things the building showed

The builder sent two more points while 13.3 was built. Both are
taken, with conditions.

1. **A statement's mark is written again before each line of C it
   gives, inside a function of statements, in a `--debug` build
   only.** A `#line` counts the lines after it, so a statement that
   gives three lines of C gave its second and third to the next lines
   of the `.zeno` file, and `next` stopped on lines that hold nothing.
   Three conditions. (a) The last pass never writes a mark where a
   directive cannot stand: after a line that ends in a backslash,
   inside a comment or a text that runs over lines, inside a block of
   C. (b) It is proved by building, not by reading: every example and
   every program of `tools/targets`, built with `--debug` in each kind
   of build 13.3 names, compiles and prints what it prints without
   the flag (`tools/debug.py`). (c) The lines that close a statement
   holding a block (its `}`, what it frees, a loop's step) may carry
   the mark of the last statement inside; the page says so in one
   line, since `next` on the last line of a loop's body then goes
   straight to the loop's first line.
2. **`break twice` does not work; `break z_twice` and
   `break blink.zeno:3` do.** No second name is given: it would change
   the C beyond marks, and a plain name can meet C's own (`main`,
   `printf`), which is what the prefix is for. Point 1 of 13.3 now
   says `break z_twice`, and the test holds `break z_twice` and
   `break file.zeno:line` with both gdbs. The page has the table of C
   names: a function, a method, a module's function, a variable at the
   top, a field. Left for later: a breakpoint on a function by its
   Zeno name.

Also: **a statement that writes no C has no mark**, and the page says
in one line that gdb moves a breakpoint on such a line to the next
line that has code.

### 4. 2026-12-08: where 13.3 and what follows wait for the tag

`main` stays at the last commit of part 0, with documents only on top,
until 0.9.0 is tagged: that part of Changes 2 holds. What changes is
where the parts wait. 13.3 and every part after it are no longer kept
only on the builder's machine: they are pushed to a holding branch,
`next-0.10.0` (that name, no pull request), rebased on `main`, in
small commits as always, and the ranges sent for review are on that
branch. When `v0.9.0` is tagged, the branch is rebased on `main`,
pushed to `main` as a fast-forward (no merge commit) and deleted, and
only then are `board`, `minimal`, `plain` and `targets` read for 13.3.
A part on the branch is built; it is done when those are green on
`main`. No tag before `trial` on Windows and macOS and the release
workflow without "publish" have run on `main`'s head.

Two other ways were turned down. Tagging the commit of part 0 later,
from under a `main` that had moved on, would leave the trials' counts
in the notes on a commit outside the tag. Teaching `trial` to start on
a push would change the workflows for good for a problem that passes.

### 5. 13.5, 2026-12-08: six things the code asked

The builder read 13.5 against the code and sent six points. All are
taken, with these conditions.

1. **`modules::load_mended`, beside `load_in`,** edits the tokens of
   the open file before it is parsed; `load_in` is unchanged. The name
   at the cursor is spelt with `..`, as the checker's own `u64..of`.
   A test: a program's text that holds those letters cannot make that
   token, since the lexer never gives it.
2. **A module of the program after a dot is the loader's.** The loader
   turns `shapes.area` into the name `shapes.area` and refuses a name
   the module does not have, so the whole load would fail. It lets
   `shapes.<the name at the cursor>` through, and the checker answers
   with the names in scope that begin `shapes.`, with its own types.
   Only (a) where the open file itself imports `shapes` as a module
   (not after `from shapes import area`, and not because another file
   imports it); (b) names with nothing dotted after the prefix; (c)
   never a private name, never a test's. A module the file does not
   import answers nothing, as the checker would refuse the line.
3. **The modules that come with Zeno.** The checker's
   `module_member` is a `match` of 88 arms, and the only list of the
   names is `lower::module_members`, which lacks `board`, `web`, the
   bridges and `program.run`. The match becomes a table that
   `module_member` reads, in a commit of its own before any completion
   code, changing no type and no word of any message (the whole
   `cargo test`, `tools/same.py`), so that it can be taken back alone.
   An arm that works a type out and cannot be a row stays code, and
   the table holds its name with a mark; a test says every name of the
   table is taken by `module_member` and nothing else is.
   `lower::module_members` keeps its meaning, what the targets have:
   it becomes a flag of the table only if that is exactly what it is;
   otherwise it stays, and the chapter says why.
4. **`private` keeps a name to the file**, not to the inside of its
   class (10.1, `kept_private`). Completion offers a private name in
   that file and nowhere else; point 4 of 13.5 is corrected.
5. **A number with a size has no methods.** `u8.` offers `max`, `min`
   and `wrap`; a value of type `u8` offers nothing.
6. **A built-in method's type is "a function"**, as hover shows it.
   Items keep hover's words for now; "the parameters and result of a
   built-in method, in hover and completion alike" is left for later,
   and both change together when they do.

### 6. 13.3, 2026-12-08: accepted, with one fault mended

13.3 was read and tried with gdb: two files built from another folder
(`break`, `next`, `finish`, `print`, `bt`, `list`), a block of two
functions and a struct, every kind of build, the refusals, and
`zeno run w.zeno --debug` giving the word to the program. All held,
but for one fault, mended before 13.5 is sent.

**The fault.** A `/*` inside a text (`print(f"looking in {pattern}
/* today")`, `"logs/*.txt"`) was taken by the last pass for a comment
that stays open. From there on no mark back was written after any
function, no mark was written again, `zeno_roots` and `main` were
given to the `.zeno` file, and once a real `*/` came (`/* the stack
starts here */` in `main`) a stale mark was written before every line
of `main`. A debugger then shows wrong lines and says nothing. Two
causes, both mended: (1) the pass reads a line as C does, passing over
`"..."` and `'...'` with their escapes and stopping at `//`; (2) while
marks are held, a statement's own mark still becomes the mark, so
nothing stale is written after.

**The test that should have caught it** checked that the marks there
were right, not that they were all there. It now also holds: one mark
back for each function made of statements; every mark of the `.zeno`
file inside such a function; every line of C inside one with its own
mark just before it; with texts that hold `/*`, `*/`, `//`, a quote
and a `\` at the end. Taking the passing over texts out makes it fail.

### 7. 13.6, 2026-12-08: what the record holds, and how a rename stays whole

The builder listed the places the checker records today, as point 4 of
13.6 asks. Recorded at their exact place: a name read or assigned as
an expression; what `declare` declares (`let`, `var`, a function, a
class, an enum), the names a `match` binds, `except ... as`, a loop's
variable; a field or a method read, called or assigned; `shapes.area`,
once, at `shapes`. Not recorded, since the tree has no place for them:
a name inside an f-string (each token there has the string's place, so
that a mistake points at the string), a type (`p: Point`, `-> Point`,
`list[Point]`, `is Shape`), a field's and a parameter's declaration, a
named argument's name, a pattern's names, the names of an import.

1. **The tree gets a place for each of those but the f-string**:
   `Type::Named`, a field, a parameter, a named argument's name, a
   pattern and the names of an import, each in a field that compares
   equal whatever it holds, so that no comparison of trees or types
   changes. What `zeno parse` or any printed tree shows stays as it
   was. Three commits: the places alone (the whole `cargo test` and
   `tools/same.py`), then the record, then the server.
2. **A name inside an f-string** is done from the written text, with
   no guess, and the tree and its places stay as they are. For one
   f-string, take the uses the record has at the string's place with
   the spelling N, and the names spelt N inside its `{ }` parts, lexed
   from the written text with their true places. If every such use
   means the declaration being renamed, and there are as many as there
   are such names, every name spelt N in that string is that name: a
   rename changes them all, and `references` lists each at its true
   place. If not (a field `.N` of another class, a named argument, a
   name bound inside the string that hides it), the rename is refused
   with the line named, and `references` lists the use at the string's
   place. So the record keeps one entry for each use inside a string,
   not one for each place and name. If the lexer cannot give the true
   places inside a part without changing the places the tree gets, the
   planner is told before falling back to refusing.
3. **A function of an interface** (`area` asked for by `interface
   Shape`, given by `Circle` and `Square`) is one name with several
   declarations: a use through a `Shape` means the interface's, a use
   through a `Circle` the class's. A rename changes it in the
   interface, in every class that is that interface, and at every use
   through any of them, or it is refused with a message that names the
   interface. A function a class gives for an interface that comes
   with Zeno (`release` of `Resource`, what `Ordered` asks) is refused.
4. **A type parameter** (`T` of `function first[T]`): its uses in
   types are recorded, or renaming it is refused by name.
5. **A name used inside a `test` block** is in the record whichever
   way the file is loaded, or `zeno test` breaks after a rename. A test
   holds it.
6. **One guard over everything**, so that "whole or refused" holds for
   what nobody listed: before the server answers a rename, it makes the
   edits in memory, and loads and checks the program again from every
   start it used, tests included. If that finds a mistake, the rename
   is refused with that mistake's first line. The refusal for a name
   that would hide or be hidden stays a rule of its own, since a rename
   that captures a name can still check.

### 8. 13.5, 2026-12-08: accepted, with one fault and two things mended

13.5 was read and asked at forty places through `zeno lsp`. It held
for objects, lists, texts, dicts, `u8.`, enums, a module of the
program (private names left out), `math` with its part in Zeno, a
block of C, a `Reader`, `e.` in an `except`, `self.`, a parameter that
hides a name at the top, `is not none`, a value that may be `none`, a
module not imported, a place inside a text or a comment, a mistake of
types elsewhere, and the mistakes shown left untouched.

**The fault.** A cursor on a line that holds nothing before it was
answered with nothing, at the top and inside a function: `mended`
took off every line break at the end of the lines up to the cursor,
the one that ends the statement before too, so the name landed on
that statement's line. That line break is kept now, and the cursor's
line gets one of its own. Tested at the top, at the end of a file, in
a function and after a `}`.

**Mended, 1.** A bracket closed on a line below (`print(` with `name.`
on the next line and `)` after it, a list over several lines) was
closed at the cursor's line and then again below. The file is now
tried first as it is, with only the name put in, and only if that does
not parse with the brackets closed at the cursor's line.

**Mended, 2.** After a dot on a pin, a ticker, a serial port or
another value of the board, nothing was offered (choice (d) of the
builder). Zeno is for a board first, and these are the values a
firmware programmer types a dot after. Their names are now one table,
`VALUE_MEMBERS`, which `field` reads, in a commit of its own with a
test like the one for the modules, and completion offers them.

### 9. 13.6, 2026-12-08: accepted, with one fault and one thing mended

13.6 was tried with 45 renames through `zeno lsp`, each applied and
the program run and tested again. It held for a function from its own
file and from `main`, a field from its declaration and from a use in
an f-string, a method, a class through `from ... import`, an
interface's function from all four places, an enum, its cases, a
case's field, a pattern's binding, a parameter with its named
arguments, loop and `except` variables, a rename that would be
captured though it still checks (refused both ways), taken names,
words, `print`, a block's function, a module, a type parameter, a
program with a mistake, and columns after wide characters.

**The builder's choices, kept.**
(a) The place of a name is put in the tree where it costs no size:
`Function.at` (an interface's function too), `TypeParam.at`,
`Variant.at`, `Handler.at`. A class, an enum and an interface are
placed by the tokens, as `let` is, since they sit in `StmtKind`.
(b) The starts: `main.zeno`; in a package every file; the open file;
every file of the program that holds a top-level `test`.
(c) The guard is exact: the record after the edits, its places moved,
must equal the record before, use for use. That is the rule for a
name that would hide or be hidden; there is no rule of scopes beside
it, and it is better than one.
(d) Refused: a type parameter, a module, `release` of `Resource`, a
name of a Zeno module, a part of the library, a declaration in a
package the program needs. A name after `except`, `raises` and
`assert raises` is not in the record; a rename of such a class is
refused by the guard's mistake (67.24).
(e) Going to a declaration lands on a field, a method, and the name
of a function, a parameter, a case and an `except` binding.

**The fault.** A name used twice in one f-string was refused, and
listed once: the record kept one entry for a place and a name, so two
uses at the string's place counted as one against two names in the
text. The record keeps each use now; when two starts reach a file, a
use is kept as many times as one start found it (67.20). Tested with
two and three uses, and with two beside a `.total` of another class,
which is still refused.

**Mended.** Another program of the folder: `main.zeno` and
`lonely.zeno` both import `helpers`, and `lonely` is not reached from
`main`; a rename in `helpers.zeno` left `lonely.zeno` broken. Every
`.zeno` file of the folder, not under `packages/`, that no start
before it reaches is a start too, for the uses and for the guard. A
start that cannot be read as far as its imports, or that reaches the
file asked about or the declaration's file and has a mistake, refuses
the rename and is named; one with a mistake that reaches neither is
left out (67.18, 67.21).

### 10. 13.4, 2026-12-08: seven things the code asked, and what building showed

All seven points the builder read against the code were accepted: each
entry checked with those before it as a block inside them; `import`
lines at the top; a loader call for the joined text; a value shown
with `Value::repr`, nothing for `none`; mistakes shown by `shown` with
the line in the entry; run errors leave what ran; prompts only to a
terminal, `test` and `zeno repl x` refused by name. With three
conditions:

**A. A session is the program.** A test types every example and every
program of `tools/targets` that reads no input and declares no name
twice into the REPL a statement at a time and holds what it prints to
what `zeno run` prints. What differed is mended (67.28, 59.24) or is
rule 3 (a call to a function further down), by name (67.31).

**B. A long session must not fall over.** 2,000 entries. One block for
each entry held on the 256 MB thread but took minutes: a new block now
opens only where an entry declares a name the block already spells, and
`Checker::hoist` no longer copies a block's names for each line (67.30).
2,000 entries, 500 blocks deep, run in 8 seconds.

**C.** The page says, beside rule 3, that a function can call only what
was entered before it, so two functions that call each other go in one
entry.

What building showed, accepted:
1. An entry of several lines ends at an empty line once its brackets
   are closed (67.26); the `. ` prompt shows until then, the page's
   first example has it, and the end of the input ends an entry, one
   with a bracket open as a mistake that is shown.
2. A class that `is Resource` declared in a block was refused in a
   file too. It is a mend of the language with its own commit and
   decision (59.24), held by `tools/targets/edge-resource-block.zeno`.
3. One level for each entry was kept only while it was fast enough;
   it was not, so B's levels are what is built.

### 11. 13.4, 2026-12-08: accepted, with one thing mended

13.4 was tried in five sessions, piped and on a terminal: values with
units, texts in quotes, `none` silent; a name declared again, with an
older function and a closure keeping the old one; a mistake that
leaves nothing; run errors (an overflow, a division by zero, a raised
error) that keep what ran; a module of the folder and `math`; a class
and an enum shown; `test` and `zeno repl x` refused with the command
named; two functions that call each other in one entry; resources
released last first at the end and not at `program.exit(3)`; the
output and the error stream apart; the end of the input with a bracket
open; no last line break; prompts only on a terminal. 59.24 was read and
agreed, in its own commit.

**Mended.** After `class Point` is declared again, an object of the old
class handed to a function that takes the new one was told "`p` of
`show` should be Point, but this is Point". The REPL now adds a note
when the two types are spelt the same and the name was declared again
in an entry: the value was made with the `Point` of an earlier entry,
and keeps it. Only the REPL can make two classes of one name, so the
words are added on its path (`Repl::told_apart`); a file's messages do
not change (67.27).

**Rulings.** The fault of `edge-bounds` (a generic class that is never
made, whose method hands a list of its own `T` to a generic function)
is not mended in 0.10.0: it is written in `missing.md` with the smallest
program that shows it, to be mended later in a commit of its own. 13.4
is built once the 2,000-entry test passes in a debug build (it does, in
33 seconds) and `targets.yml` on the branch is green for
`edge-resource-block`.

### 12. 14.1, 2026-12-08: what the code asked of `tasks`

- **No simulated clock.** The plan's tests leaned on one, and there is
  none: `time.now()` is the real clock in every engine. The loop uses
  it. No expected line may depend on the machine being on time: tasks
  are made due by sleeping before `tasks.run()`, the program checks
  what depends on time one way only, and turns driven by a queue or by
  a task that starts itself need no time (68.3).
- **`when_edge` needs no `import board`**: `Interrupt` is a type the
  checker knows, and `edges()` a method. `tasks.zeno` imports `time`
  and `program`.
- **`let q: tasks.Queue[int] = tasks.queue(8)`** works: `T` comes from
  the declared type.
- **A `Task` is a handle** with a number never used again; the loop
  keeps the task. A function given to a task is `take function()`.
  `stop()` on a task that stopped does nothing; a `stop()` inside its
  own run holds after it returns. A pass looks only at the tasks there
  when it began. `after(0 ms)` is due at once. A period of `0 ms` or
  less, or a delay below `0 ms`, ends the program with its message.
- **No target refuses `tasks` but the page.**
- **`take` is a word of the language**, so the queue gives with
  `get()`, the oldest item or `none` (68.14).
- **14.1 does not ride into 0.10.0**: its commits are on `next-0.11.0`,
  on top of `next-0.10.0`, until v0.10.0 is tagged. 68.1 stays in
  0.10.0.

### 13. 14.1, 2026-12-08: `tasks.when` with no collector

The program puts into its queue and the loop's task takes from the
same queue: two owners, and no way without a new rule of the language
(68.9). With no collector the call of `tasks.when` is refused by name,
at the call. Queue, put, get, every, after, when_edge, stop and run all
work there. `docs/tasks.md` shows the form that works everywhere first
(a queue at the top, and a task given to `every` that takes with
`get()`), and `when` after it as the shorter form where a collector is.
`no-collector.md` gets a row for it. `missing.md`: "`tasks.when` with
no collector: needs a value two may hold", beside 14.2, put to the
owner with it.

### 14. 14.1, 2026-12-08: a task keeps its place; `start()`

With no collector a function cannot take an item out of a list at the
top of its file, nor replace one or what its fields hold. So a task
made is never given back, in every build (the library is one text).
The page says so, and that a program which makes tasks without end
grows until memory is out. What makes it livable: `task.start()`,
which makes the same task wait again from now with only numbers
changed (68.13). Make tasks once, and start them again. A pass costs one
look for each place that is done. The pool test: tasks made once, ten
thousand turns with no time, and the same memory at once after a
hundred turns and after ten thousand, with one `after` task started
again by itself each turn. `missing.md`: "a task's place used again".

### 15. 14.1, 2026-12-08: `tasks.current()`

A task cannot name its own handle inside its function (it is declared
on the line that first uses the function), so `tasks.current()` gives
the running task, as a `Task`. Outside a task it ends the program with
its message; so does `tasks.run()` inside a task. `tasks.run()` may be
called again after it returned; `tasks.stop()` with no run going does
nothing.

### 16. 14.1, 2026-12-08: accepted, with one thing mended and two corrections of words

**Mended.** A task that is late because another task held the loop in
the same pass could run twice in a row: `Every.call` worked out the
missed periods from the time the pass began. It now reads the clock
when it is called (68.5). `edge-tasks.zeno` holds it: a task made after
one that holds the loop for 110 ms runs no more often than the periods
that passed allow; before the mend it printed `false`.

**Words.** A function that says `raises` handed to a task is refused by
its type only in a firmware build and with no collector (56.1, 56.4);
an ordinary build and `zeno run` take it, and its error ends the
program at its own line. Point 3 above, `tasks.md` and the notes say
both. The page says that the endings of 68.7 name no line of the
program, and that in `zeno repl` they end the session, where a
mistake does not.

### 17. Beyond the plan, 2026-12-08: `Reply.cases`

Partha asked that the work go on past the plan with the next items of
`docs/missing.md`. The first is the list of an enum's cases (decisions
69.1, 69.2), on `next-0.11.0` and in the notes of 0.11.0. It reads as
`u8.max` does, so it is no method. Refused for an enum whose cases
carry values and for a generic enum. Writing its test showed that the
editor could not rename a case written after its enum; that is mended
in 69.2.

### 18. 2026-12-08: releases are not asked for; what comes next

The owner said to do all of it without asking. A release is made when
it is green (70.1), the planner told before each tag. No decision
cards go to him for design, order or releases; a step only his hands
can do is written down and passed by. What is built after this plan is
[`plan-after-tasks.md`](plan-after-tasks.md), chapter 70.

### 19. 2026-12-08: a release that only Partha can make; A2 struck

Neither session can make a tag or a release: the builder's dispatch of
`release.yml` with publish on, and the planner's push of the tag, were
both refused. So a release is "ready" when all its checks are green and
the planner has said go; it is then written in one line for Partha
with the workflow's link, and the work goes on without waiting. Until
v0.9.0 is tagged, `main` stays at `032c44b`, and the parts of the next
versions are held on `next-0.10.0` and `next-0.11.0`.

A2 of [`plan-after-tasks.md`](plan-after-tasks.md), an enum case as a
key, is struck from 0.11.0: it is a third kind of key in sixteen
runtimes, not a change of the tree, and a list indexed by `int(case)`
does its work today. 70.4 now says two rows.

### 20. 2026-12-08: A3 struck; 0.11.0 is whole

`time.ticks()` (A3 of [`plan-after-tasks.md`](plan-after-tasks.md)) is
not built: over `time.now()` it gives a board nothing, and natively it
is a line in sixteen runtimes that on a board still goes through a
double. The whole clock is a change of the board's contract, beside
part C. 0.11.0 is whole: `tasks`, `Reply.cases`, 68.1 and 68.15. Part
B (14.2) begins on a holding branch, `next-0.12.0`, on top of
`next-0.11.0`, with the five answers the page asks for before any code.
