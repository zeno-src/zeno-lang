# Part E: the command line refuses what it does not know

Planned 2026-12-09, after part D (chapter 73) was accepted. Decisions
chapter 74. Branch `next-0.15.0`, on top of `next-0.14.0`. It goes out
with whatever version is the highest whole one when v0.9.0 is tagged
(the one-release rule).

## Why this, and why now

Found by trying, on fb031ed:

```
$ zeno build plain.zeno --frobnicate
Built plain. Run it with ./plain
$ zeno build plain.zeno --no-colector        # one letter missing
Built plain. Run it with ./plain             # WITH a collector, and no word said
$ zeno check plain.zeno --frobnicate
No errors found.
$ zeno build x.zeno -o name
Built x. Run it with ./x
```

A word Zeno does not know is taken in silence. For `--no-colector` or
`--minimla` that is a firmware image built another way than its writer
believes, and nothing on the screen says so. The principle of the
language (unambiguous) holds for its command line too. The row
"`zeno build x.zeno -o name`" of `missing.md` is one case of it.

It needs no runtime, no word, and changes no program: only what
`main.rs` does with its arguments.

## Settled

1. **Every command refuses a word it does not know**, before it does
   anything: nothing is built, checked, formatted or run. The message
   names the word, the command, and the options that command takes
   (or the nearest one, if one is a letter or two away: `--no-colector`
   -> "did you mean `--no-collector`"). Exit status as for a wrong
   command line today.
2. **`zeno run` keeps its rule** (words after the file are the
   program's own, whatever they look like). Words BEFORE the file are
   Zeno's, and an unknown one there is refused. `zeno repl`, `zeno
   test`, `zeno convert`, `zeno lsp` and the rest: each its own list.
3. **A second file where one is taken is refused too** (`zeno build
   a.zeno b.zeno`), unless the command takes several today.
4. **An option that a command knows but that does nothing for this
   kind of build** (as `--minimal` with `--target js`, if that is so
   today) is not in this part unless it is already refused; list what
   you find, I rule.
5. **`-o <name>` is taken by `zeno build`**, since every compiler a
   firmware engineer has used takes it, and a build folder needs it
   (`-o build/app`). It names the thing the build says it built: the
   program, the `.elf` of a board build, the file of `--target`. The
   other files a build writes go beside it with its name. Without
   `-o` every build writes exactly what it writes today, byte for
   byte and name for name.
6. No short forms beside `-o`, no `--output`: one way.
7. Nothing here touches `tools/same.py`'s programs.

## Questions for the builder, before building

1. The full list, per command, of the options it takes today, and of
   the places where words are read with `any(...)` / `retain(...)`
   so that anything else falls through. Is there one place where the
   leftover words can be refused, or one per command?
2. For each kind of build (C, `--llvm`, `--firmware`, `--board`,
   `--web`, each `--target`, `--debug`, a package with several
   files): which files are written, and with which names? Does any
   target need the file's name to be the program's (Java's class name,
   Go's package, Kotlin)? If so `-o` for that target is refused in
   words, or names only the folder: propose.
3. `zeno test --build`, `zeno build` of a package (`zeno.package`
   with `main`), `--board`: does a name come from somewhere else than
   the file (the package's `name`)? `-o` wins over it, or is refused
   there: propose.
4. Do the editor extension, the playground, the installers' checks,
   `tools/*.py` or the book pass any word that would now be refused?
5. Is there a command where words after the file are passed on by
   design, other than `run`?

## Tests

- Each command with an unknown word: refused, nothing written (the
  folder is listed before and after).
- `--no-colector` names `--no-collector`.
- `zeno run x.zeno --frobnicate` still gives the word to the program.
- `-o` in each kind of build: the named file is there and runs, the
  default name is not; without `-o` the folder holds what it held on
  next-0.14.0.
- `tools/same.py` against next-0.14.0: nothing differs.

## Not in this part

Reading options from a file, `--output-dir`, short forms, colours,
shell completion.

## Changes

**Changes 1 (2026-12-09, on the builder's answers in
[`plan-command-line-answers.md`](plan-command-line-answers.md)).**
1. One table per command, checked right after the `run` split, listing
   what the command uses. A known option the command does not use is
   refused in words that name the command it belongs to (`zeno run` has
   no option `--firmware`: it is an option of `zeno build`).
   `--strict` stays for `build` and `test --build`, doing nothing; the
   usage text says a build is always strict. `--vm` on `build` is
   refused. `zeno check --firmware` checks as `zeno build --firmware`
   would, if that is the checker's flag plus what the build refuses;
   otherwise it is refused naming `zeno build --firmware`. `test` and
   `format` refuse an unknown `-word` before any file is run or changed.
2. `-o P` names the built file exactly; the others go beside it, named
   from `P` without the build's extension; `.exe` as today; the folder
   must exist (none is made); for `--target`, `P` ends in the target's
   extension, and Go's name rules are refused in words; `-o` twice,
   with no value, naming the `.zeno`, a `c.library` file or the page
   itself is refused. `-o` may stand before or after the file. With
   `--web` it names the page, which ends `.html`.
3. `zeno test` refuses `-o`.
4. `zeno lsp` takes `--stdio` and nothing else.
5. For `run` the file is the first word that does not start with `-`;
   the words before it are Zeno's.
6. Every refusal exits before anything is written, with the status a
   wrong command line has today, and no message cites a decision.
