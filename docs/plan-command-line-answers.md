# Part E: five answers, from the code (2026-12-09, builder)

The answers to the questions of [`plan-command-line.md`](plan-command-line.md).

Read on next-0.14.0 (9f0906b), `src/main.rs` `main()` (lines 1687-2135), and tried.

## 1. What each command takes today, and where words fall through

**How it is read.** After `repl` (which refuses every word itself) and the
`run` split (the words after the first word that does not start with
`--` are the program's), ONE chain in `main()` pulls Zeno's options out
of the words for EVERY command, with `any(...)` + `retain(...)`:
`--strict --memory --firmware --no-collector --vm --llvm --web --owned
--collector --release --fast --minimal --debug`, and with a value
`--target X|--target=X`, `--board F|--board=F`, `--pool N`,
`--text-room N`. Then it matches the command. So a known option is taken
by every command, whether or not it uses it, and what is left is read by
position.

| command | uses | leftovers |
|---|---|---|
| `tokens` `parse` `join` `bytecode` | nothing | `args[1]` is the file, `args[2..]` ignored |
| `check` | `--strict`, `--no-collector`, `--owned`/`--collector` (memory) | `args[2..]` ignored: `check t.zeno --frob` and `check a.zeno b.zeno` say "No errors found." |
| `run` | `--strict`, `--vm`, `--owned`/`--collector` | words after the file are the program's (kept); an unknown word before the file is taken AS the file: `run --frob t.zeno` -> "cannot read `--frob`" |
| `build` | all the build options, `--target`, `--board`, `--web`, `--pool`, `--text-room`, `--debug`, `--memory` | `args[2..]` ignored (`-o name` lost here); `build -o y x.zeno` -> "cannot read `-o`" |
| `test` | `--only T`, `--build`, `--strict`; with `--build`: `--firmware --no-collector --llvm --release --board --memory --pool --text-room --owned --collector --debug` | every leftover is a file or folder: `test --frob t.zeno` -> "cannot read `--frob`", then runs t.zeno, exit 1 |
| `format` | `--check` | every leftover is a file: same as `test` |
| `new` | `--package` | already refuses any `-word` and a second name |
| `fetch` | `--update` | `args[1]` is the folder: `fetch --frob` -> "no file `--frob/zeno.package`" |
| `search` | words | already refuses `-word` |
| `publish` | one version | already refuses `-word` and a second |
| `registry` | `accept F A V --owner W`, `index F` | own grammar, refuses the rest |
| `convert` | its own (`convert::command`) | already refuses an unknown option |
| `lsp` | nothing | all ignored |
| `playground` | nothing | all ignored (`playground --frob` writes the page) |
| `repl` | nothing | already refuses all |
| `help`, `version` | nothing | ignored |

Already refused across commands: `--board` and `--pool`/`--text-room`
outside build/test --build; `--owned` with `--collector`; the
incompatible pairs of `build` (`--web` with compile options, `--target`
with compile options, `--minimal` with `--llvm`, `--board` with
`--llvm/--web/--target/--collector`); `test --build` with
`--fast/--minimal/--web/--target`; `--debug` per `debug_refused`.

**One place.** Yes: one check right after the `run` split and before the
chain, from a table `command -> (flags, options with a value, how many
files)`, naming the nearest option of THAT command (edit distance 1-2).
`new`, `search`, `publish`, `convert`, `registry`, `repl` keep their own
refusals (already right); the table only adds `-o` to `build`.

**Point 4 of the plan, known options that do nothing for a command
today (silently):**
- `check`: `--firmware` (checks WITHOUT firmware rules: `Rules{firmware:false}`), `--memory --vm --llvm --web --target --release --fast --minimal --debug`.
- `run`: `--memory --firmware --no-collector --llvm --web --target --release --fast --minimal --debug` (before the file).
- `tokens/parse/join/bytecode`: every option, `--strict` included.
- `format`: every option but `--check`.
- `test` without `--build`: every build option (`--firmware`, `--llvm`, `--release`, `--memory`, `--no-collector`, `--owned`, `--debug`...).
- `build`: `--strict` (a build is always strict) and `--vm`.
- `lsp`, `playground`, `fetch`, `help`, `version`: any.
Proposal: the per-command table lists what a command USES, so all of
these are refused by the same check ("`zeno check` has no option
`--firmware`: it is an option of `zeno build`"). `check --firmware` is
the one that misleads most. `build --strict`: accept (harmless, the
docs say `--strict` "may appear anywhere after the command")? I'd keep
`--strict` for build and test --build as a no-op, refuse `--vm` there.

## 2. What each kind of build writes, by name (all in the folder `zeno` is run in, from the file's stem)

- C (ordinary, `--firmware`, `--no-collector`, `--owned`, `--release`, `--fast`, `--minimal`, `--memory`, `--debug`): `stem.c` and the program `stem` (`stem.exe` on Windows, `emit_c::program_file`). With no C compiler: only `stem.c`.
- `--llvm`: `stem.ll`, `stem_runtime.c`, the program.
- `--board F`: `stem.c`, `stem.elf` (`build_for_board`). Nothing else.
- `--web`: `stem.web.html`.
- `--target T`: `stem.EXT` (js, ts, html, py, php, lua, rb, dart, kt, go, java, cs, cpp, rs, wasm). Go only: a stem starting with `_` or `.` becomes `program_x`, one ending `_test` becomes `x_test_program` (`go run` would refuse or not see it). wasm: Rust in a temp folder, kept file `stem.wasm`. html: refuses to write over the program's own page.
- A program of several files (imports): same names, from the main file; nothing per module.
- Does a target need the name to be the program's? No: Java's class is `ZenoProgram` (not public) and the run line is `java file.java` (source launcher, any name); Kotlin's run line makes `{name}.jar` from the stem; Go only by the two name rules above; `dotnet run file.cs`, `dart run`, `kotlinc` and `go run` need their extension.

**Proposal for `-o P`:**
- `P` is the file the build says it built, exactly as written (relative to where `zeno` runs). Its folder must exist, else refused before anything (as `cc` does), naming the folder.
- The others go beside it, named from `P` with the build's own extension taken off if it has it: C `P.c` (+ `P.exe` on Windows, as `cc -o` does on MinGW: `program_file` as today); LLVM `P.ll`, `P_runtime.c`; board `-o out/app.elf` -> `out/app.c` (and `-o out/app` -> `out/app` + `out/app.c`: the ELF named exactly); `--web` P is the page.
- `--target`: `P` must end in the target's extension, else refused (go, cs, dart, kotlin, java need it; one rule for all); for go the two name rules are refused in words, not renamed. Kotlin's run line uses `P`'s stem for the jar.
- Refused: `-o` twice; `-o` with nothing or a `-word` after it; `-o` naming the `.zeno` file itself, or (existing checks, extended) a file `c.library` names or the program's own page.
- "Built P. Run it with ./P" says the name as given.

## 3. Where a name comes from besides the file

Nowhere for `zeno build`: it takes a file, never a folder, and does not read the package's `package` name. `zeno test --build` names `stem-tests` (on a computer in a temp folder, thrown away; kept in the working folder with `--debug`, and for `--board` as `stem-tests.c/.elf`). Proposal: `-o` is refused for `zeno test` ("`-o` names what `zeno build` writes; `zeno test --build` may build several files"), so nothing to win over.

## 4. Who passes a word that would now be refused

None found, if `check --no-collector`, `test --build --firmware --no-collector` and `build --memory` stay. Checked: VS Code extension (`["lsp"]`, no transport, so no `--stdio`), the vim/neovim/helix/emacs lines in editors/README (`zeno lsp`), `editors/talk.py`, `tools/same.py` WAYS, `tools/targets.py`, `board.py`, `plain.py`, `minimal.py`, `convert.py`, `release-check.sh`, `install.sh` (`--version`), every `cmd=` of the book's samples (`check --strict`, `check --no-collector`, `build --memory/--minimal/--llvm/--firmware/--web/--target X`, `test --only/--build ...`, `playground`, `repl < file`), the site's `tools/build.py` (`run`, `build --web`, `build --target js`, `playground`). One risk outside the repo: some LSP clients append `--stdio` by habit. Proposal: `zeno lsp` takes `--stdio` as its one word (what it does anyway), refuses the rest.

## 5. A command besides `run` that passes words on

None. `zeno test` takes files and folders (no words passed to tests); `zeno repl` takes nothing; `convert` takes the file(s) it converts. Only `run`.

Note on `run`: the split takes the first word not starting with `--` as the file, so `zeno run -o t.zeno` takes `-o` as the file. With the new check, a word before the file that starts with `-` is an option (refused if unknown), and the file is the first word that does not start with `-`.
