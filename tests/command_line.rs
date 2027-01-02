//! The command line of `zeno` (decisions chapter 74): a word a command
//! does not take is refused before anything is written, and
//! `zeno build -o <name>` names what the build writes.
//!
//! These tests run the `zeno` that cargo built, in a folder of their
//! own, and list the folder before and after. A build that needs a tool
//! this machine does not have (a C compiler, clang, Python, the ARM
//! compiler) says so and is left out.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ZENO: &str = env!("CARGO_BIN_EXE_zeno");

/// A folder for one test, with these files in it.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-command-line-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder can be made");
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }
    root
}

/// The compiler's warnings about a file of the board in `board`: a
/// warning there is a fault of the board's files, which another
/// compiler may call an error. The program's own C is not looked at.
fn board_warnings(board: &str, said: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(said).lines().filter(|line| line.contains("warning:") && line.starts_with(board)).map(str::to_string).collect()
}

/// `zeno` with these words, in this folder: whether it ended well, and
/// what it printed and said.
fn zeno(dir: &Path, words: &[&str]) -> (bool, String) {
    let done = Command::new(ZENO).args(words).current_dir(dir).output().expect("zeno runs");
    if done.status.success() && words.len() > 2 && words[0] == "build" && words[1] == "--board" {
        let warned = board_warnings(words[2], &done.stderr);
        assert!(warned.is_empty(), "the board's own files warn:\n{}", warned.join("\n"));
    }
    (done.status.success(), format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
}

/// Every file under `dir`, with its text, as a set of lines.
fn listed(dir: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(here) = folders.pop() {
        for entry in fs::read_dir(&here).expect("the folder is read").flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let text = fs::read(&path).map(|bytes| bytes.len()).unwrap_or(0);
                found.insert(format!("{} {text}", path.strip_prefix(dir).expect("inside").display()));
            }
        }
    }
    found
}

/// The program a C build makes, as this system names it.
fn program(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

const PLAIN: &str = "print(\"hi\")\n";
const UNTIDY: &str = "print( \"hi\" )\n";

#[test]
fn a_word_a_command_does_not_take_is_refused_and_nothing_is_written() {
    let dir = folder(
        "unknown",
        &[
            ("plain.zeno", PLAIN),
            ("untidy.zeno", UNTIDY),
            ("zeno.package", "package app\n"),
            ("keep.zeno", "print(\"kept\")\n"),
            ("main.zeno", "import parts\nparts.hello()\n"),
            ("parts.zeno", "function hello() {\n    print(\"hello\")\n}\n"),
            ("refused.zeno", "import tasks\nfunction f() {\n    wait 5 ms\n}\n"),
        ],
    );
    let before = listed(&dir);
    let refused: &[(&[&str], &str)] = &[
        (&["build", "plain.zeno", "--frobnicate"], "zeno: `zeno build` has no option `--frobnicate`. Its options are"),
        (&["build", "plain.zeno", "--no-colector"], "zeno: `zeno build` has no option `--no-colector`. Did you mean `--no-collector`?"),
        (&["build", "--minimla", "plain.zeno"], "zeno: `zeno build` has no option `--minimla`. Did you mean `--minimal`?"),
        (&["build", "plain.zeno", "untidy.zeno"], "zeno: `zeno build` takes one file"),
        (&["build", "--vm", "plain.zeno"], "zeno: `zeno build` has no option `--vm`: it is an option of `zeno run`"),
        (&["check", "plain.zeno", "--frobnicate"], "zeno: `zeno check` has no option `--frobnicate`"),
        (&["check", "--llvm", "plain.zeno"], "zeno: `zeno check` has no option `--llvm`: it is an option of `zeno build` and `zeno test --build`"),
        (&["run", "--frobnicate", "plain.zeno"], "zeno: `zeno run` has no option `--frobnicate`"),
        (&["run", "--firmware", "plain.zeno"], "zeno: `zeno run` has no option `--firmware`: it is an option of `zeno check`, `zeno build` and `zeno test --build`"),
        (&["run", "-o", "x", "plain.zeno"], "zeno: `zeno run` has no option `-o`: it is an option of `zeno build`"),
        (&["tokens", "plain.zeno", "--llvm"], "zeno: `zeno tokens` has no option `--llvm`"),
        (&["parse", "--strict", "plain.zeno"], "zeno: `zeno parse` has no option `--strict`"),
        (&["join", "plain.zeno", "--frob"], "zeno: `zeno join` has no option `--frob`: it takes none"),
        (&["bytecode", "plain.zeno", "--frob"], "zeno: `zeno bytecode` has no option `--frob`"),
        (&["test", "--frob", "plain.zeno"], "zeno: `zeno test` has no option `--frob`"),
        (&["test", "--release", "plain.zeno"], "zeno: `zeno test` takes `--release` only with `--build`"),
        (&["test", "--build", "-o", "x", "plain.zeno"], "zeno: `-o` names what `zeno build` writes"),
        (&["format", "--llvm", "untidy.zeno"], "zeno: `zeno format` has no option `--llvm`: it is an option of `zeno build` and `zeno test --build`"),
        (&["fetch", "--frob"], "zeno: `zeno fetch` has no option `--frob`"),
        (&["playground", "--frob"], "zeno: `zeno playground` has no option `--frob`: it takes none"),
        (&["lsp", "--frob"], "zeno: `zeno lsp` has no option `--frob`. Its option is `--stdio`"),
        (&["format", "--frob", "untidy.zeno"], "zeno: `zeno format` has no option `--frob`. Its option is `--check`"),
        (&["build", "-o", "keep.zeno", "plain.zeno"], "zeno: `-o keep.zeno` names a file of Zeno, which a build never writes"),
        (&["build", "-o", "parts.zeno", "main.zeno"], "zeno: `-o parts.zeno` names a file of Zeno, which a build never writes"),
        (&["build", "-o", "new.zeno", "plain.zeno"], "zeno: `-o new.zeno` names a file of Zeno, which a build never writes"),
        (&["build", "-o", "KEEP.ZENO", "plain.zeno"], "zeno: `-o KEEP.ZENO` names a file of Zeno, which a build never writes"),
        (&["build", "--target", "js", "-o", "New.Zeno", "plain.zeno"], "zeno: `-o New.Zeno` names a file of Zeno, which a build never writes"),
        (&["build", "--target", "cobol", "plain.zeno"], "zeno: there is no target `cobol`. The targets are `js`, `ts`"),
        (&["build", "plain.zeno", "--target"], "zeno: `--target` is followed by the language to write the program in"),
        (&["build", "--target", "--llvm", "plain.zeno"], "zeno: `--target` is followed by the language to write the program in"),
        (&["bytecode", "refused.zeno"], "error: `wait` stands only in a task function"),
        (&["build", "-o", "a", "-o", "b", "plain.zeno"], "zeno: `-o` names the one file a build writes, so it is given once"),
        (&["build", "plain.zeno", "-o"], "zeno: `-o` is followed by the name of the file to build"),
        (&["build", "-o", "missing/app", "plain.zeno"], "zeno: `-o missing/app` names a file in the folder `missing`, which is not there"),
        (&["build", "-o", "plain.zeno", "plain.zeno"], "zeno: `-o plain.zeno` is the program's own file"),
        (&["build", "--target", "py", "-o", "app.txt", "plain.zeno"], "zeno: `--target py` writes a `.py` file"),
        (&["build", "--target", "go", "-o", "app_test.go", "plain.zeno"], "zeno: `go run` does not run a file named `app_test.go`"),
        (&["build", "--web", "-o", "page.htm", "plain.zeno"], "zeno: `build --web` writes a page"),
    ];
    for (words, said) in refused {
        let (ok, printed) = zeno(&dir, words);
        assert!(!ok, "{words:?} ended well:\n{printed}");
        assert!(printed.starts_with(said), "{words:?}:\n{printed}");
        assert_eq!(listed(&dir), before, "{words:?} wrote something");
    }
}

#[test]
fn what_follows_the_file_of_run_is_the_programs() {
    let dir = folder("run", &[("words.zeno", "import program\nprint(program.arguments())\n")]);
    let (ok, printed) = zeno(&dir, &["run", "--vm", "words.zeno", "--frobnicate", "-o", "x"]);
    assert!(ok, "{printed}");
    assert_eq!(printed, "[\"--frobnicate\", \"-o\", \"x\"]\n");
    // `zeno lsp --stdio`, as some editors start it, ends with its input.
    let lsp = Command::new(ZENO).args(["lsp", "--stdio"]).stdin(std::process::Stdio::null()).output().expect("zeno runs");
    assert!(String::from_utf8_lossy(&lsp.stderr).is_empty(), "{}", String::from_utf8_lossy(&lsp.stderr));
}

#[test]
fn check_firmware_says_what_build_firmware_says() {
    let dir = folder("firmware", &[("home.zeno", "import program\nprint(program.environment(\"HOME\"))\n")]);
    let (ok, printed) = zeno(&dir, &["check", "home.zeno"]);
    assert!(ok, "{printed}");
    let (ok, printed) = zeno(&dir, &["check", "--firmware", "home.zeno"]);
    assert!(!ok);
    assert!(printed.contains("a firmware build cannot use `program.environment`"), "{printed}");
    assert!(printed.ends_with("\n1 error found.\n"), "{printed}");
    let (ok, built) = zeno(&dir, &["build", "--firmware", "home.zeno"]);
    assert!(!ok);
    assert!(built.contains("a firmware build cannot use `program.environment`"), "{built}");
}

/// `-o` names the program, and the C goes beside it; without `-o` the
/// names are the ones every earlier version wrote.
#[test]
fn o_names_what_a_build_writes() {
    let dir = folder("o", &[("plain.zeno", PLAIN), ("out/.keep", "")]);
    let no_compiler = |printed: &str| printed.contains("no C compiler found") || printed.contains("no clang found");
    // A C build, and one with no collector.
    for (words, name) in [(&["build", "-o", "out/app", "plain.zeno"][..], "out/app"), (&["build", "plain.zeno", "--no-collector", "-o", "out/small"][..], "out/small")] {
        let (ok, printed) = zeno(&dir, words);
        if no_compiler(&printed) {
            eprintln!("no C compiler here: the C builds are left out");
            return;
        }
        assert!(ok, "{printed}");
        assert!(dir.join(format!("{name}.c")).exists() && dir.join(program(name)).exists(), "{words:?}: {:?}", listed(&dir));
        let ran = Command::new(dir.join(program(name))).output().expect("the program runs");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "hi\n");
    }
    assert!(!dir.join("plain.c").exists() && !dir.join(program("plain")).exists(), "{:?}", listed(&dir));
    // Without `-o`: `plain.c` and `plain`, where `zeno` is run.
    let (ok, printed) = zeno(&dir, &["build", "plain.zeno"]);
    assert!(ok, "{printed}");
    assert!(dir.join("plain.c").exists() && dir.join(program("plain")).exists(), "{:?}", listed(&dir));
    // Through LLVM: the IR and the runtime beside the program.
    let (ok, printed) = zeno(&dir, &["build", "--llvm", "-o", "out/ll", "plain.zeno"]);
    if no_compiler(&printed) {
        eprintln!("no clang here: the LLVM build is left out");
    } else {
        assert!(ok, "{printed}");
        for file in ["out/ll.ll", "out/ll_runtime.c", &program("out/ll")] {
            assert!(dir.join(file).exists(), "{file}: {:?}", listed(&dir));
        }
    }
    // A page, and a file of another language.
    let (ok, printed) = zeno(&dir, &["build", "--web", "-o", "out/page.html", "plain.zeno"]);
    if !printed.contains("zeno.wasm") {
        assert!(ok, "{printed}");
        assert!(dir.join("out/page.html").exists() && !dir.join("plain.web.html").exists(), "{:?}", listed(&dir));
    }
    let (ok, printed) = zeno(&dir, &["build", "--target", "js", "plain.zeno", "-o", "out/app.js"]);
    assert!(ok, "{printed}");
    assert!(printed.starts_with("Wrote out/app.js. Run it with `node out/app.js`"), "{printed}");
    assert!(dir.join("out/app.js").exists() && !dir.join("plain.js").exists(), "{:?}", listed(&dir));
    let (ok, printed) = zeno(&dir, &["build", "--target", "kotlin", "plain.zeno", "-o", "out/k.kt"]);
    assert!(ok, "{printed}");
    assert!(printed.contains("kotlinc out/k.kt -include-runtime -d out/k.jar && java -jar out/k.jar"), "{printed}");
}

/// For a board `-o` names the `.elf`, and the C goes beside it.
#[test]
fn o_names_the_elf_of_a_board() {
    let there = Command::new("arm-none-eabi-gcc").arg("--version").output().is_ok();
    if !there {
        eprintln!("no arm-none-eabi-gcc here: the board build is left out");
        return;
    }
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards").join("lm3s6965evb");
    let dir = folder("board", &[("plain.zeno", PLAIN), ("out/.keep", "")]);
    let board = board.to_string_lossy().into_owned();
    let (ok, printed) = zeno(&dir, &["build", "--board", &board, "-o", "out/fw.elf", "plain.zeno"]);
    assert!(ok, "{printed}");
    assert!(dir.join("out/fw.elf").exists() && dir.join("out/fw.c").exists(), "{:?}", listed(&dir));
    assert!(!dir.join("plain.elf").exists() && !dir.join("plain.c").exists());
    // A name without `.elf` is the name of the file, as `cc -o` takes it.
    let (ok, printed) = zeno(&dir, &["build", "--board", &board, "-o", "out/image", "plain.zeno"]);
    assert!(ok, "{printed}");
    assert!(dir.join("out/image").exists() && dir.join("out/image.c").exists(), "{:?}", listed(&dir));
}

/// `zeno check` was never going to run anything, so it ends with the
/// count alone; `zeno run` says that nothing was run (79.5).
#[test]
fn check_ends_with_the_count_and_run_says_nothing_was_run() {
    let dir = folder("count", &[("wrong.zeno", "print(missing)\n")]);
    let (ok, checked) = zeno(&dir, &["check", "wrong.zeno"]);
    assert!(!ok);
    assert!(checked.ends_with("\n1 error found.\n"), "{checked}");
    let (ok, built) = zeno(&dir, &["check", "--no-collector", "wrong.zeno"]);
    assert!(!ok);
    assert!(built.ends_with("\n1 error found.\n"), "{built}");
    let (ok, ran) = zeno(&dir, &["run", "wrong.zeno"]);
    assert!(!ok);
    assert!(ran.ends_with("\n1 error found. Nothing was run.\n"), "{ran}");
}

/// `zeno bytecode` of a program the checker refuses says why, as `zeno
/// run --vm` does, and fails (decision 74.5). It used to stop on the
/// `wait` the checker had refused, as an error inside Zeno.
#[test]
fn bytecode_of_a_refused_program_says_why() {
    let dir = folder("bytecode", &[("refused.zeno", "import tasks\nfunction f() {\n    wait 5 ms\n}\n")]);
    let (ok, printed) = zeno(&dir, &["bytecode", "refused.zeno"]);
    let (_, vm) = zeno(&dir, &["run", "--vm", "refused.zeno"]);
    assert!(!ok);
    assert_eq!(printed, vm);
    assert!(printed.ends_with("1 error found. Nothing was run.\n") && !printed.contains("panicked"), "{printed}");
}


/// A board whose file says it lacks a part of `board` (decision 89.2):
/// when the build stops, it says which line of the board's file is why,
/// and not that it is a bug in Zeno. Under the rule of gcc 14, where a
/// function nobody declared stops the C compiler and not the linker,
/// too. A program that asks for nothing lacked builds, and `zeno check
/// --board` says nothing of it.
#[test]
fn a_board_says_which_part_it_lacks_when_the_build_stops() {
    if Command::new("arm-none-eabi-gcc").arg("--version").output().is_err() {
        return;
    }
    let dir = folder(
        "lacked-parts",
        &[
            ("analog.zeno", "from board import analog_pin\nlet sensor = analog_pin(0)\nprint(sensor.voltage())\n"),
            ("pwm.zeno", "from board import led, pwm_pin\nled.on()\nlet fan = pwm_pin(3, 1000 Hz)\nfan.duty(0.5)\n"),
            ("edges.zeno", "import board\nlet press = board.input_pin(2).interrupt(board.either)\nprint(press.edges())\n"),
            ("files.zeno", "import files\nprint(files.exists(\"a.txt\"))\n"),
            ("plain.zeno", "from board import led, input_pin\nled.on()\nprint(input_pin(2).is_high())\n"),
        ],
    );
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards");
    for (board, cases) in [
        ("lm3s6965evb", &[("analog.zeno", "this board has no analog pin", "analog_pin"), ("pwm.zeno", "this board has no PWM pin", "pwm_pin")][..]),
        ("arduino-uno-q", &[("edges.zeno", "this board cannot count a pin's edges", "interrupt")][..]),
    ] {
        for strict in [false, true] {
            // A copy of the board, with gcc 14's rule when `strict`.
            let copy = dir.join(format!("{board}-{strict}"));
            fs::create_dir_all(&copy).expect("a folder");
            for entry in fs::read_dir(boards.join(board)).expect("the board's folder").flatten() {
                fs::copy(entry.path(), copy.join(entry.file_name())).expect("a file copied");
            }
            let file = copy.join("zeno.board");
            let mut text = fs::read_to_string(&file).expect("zeno.board");
            if strict {
                text += "flags \"-Werror=implicit-function-declaration\"\n";
            }
            if board == "lm3s6965evb" {
                text = text.replace("lacks \"files\" \"analog_pin\" \"pwm_pin\"", "lacks \"files\" \"analog_pin\" \"pwm_pin\" \"interrupt\"");
            }
            fs::write(&file, &text).expect("zeno.board written");
            let line = text.lines().position(|line| line.starts_with("lacks")).expect("a lacks line") + 1;
            let copy = copy.to_string_lossy().into_owned();
            for (program, what, word) in cases {
                let (ok, built) = zeno(&dir, &["build", "--board", &copy, program]);
                let wanted = format!("{what}, which is why the build stopped: line {line} of `");
                assert!(!ok && built.contains(&wanted), "{board} {strict} {program}: {built}");
                assert!(built.contains(&format!("says the board lacks `{word}`\n --> {program}:1:1")), "{board} {strict} {program}: {built}");
                assert!(!built.contains("a bug in Zeno") && built.matches("which is why the build stopped").count() == 1, "{built}");
                let (ok, checked) = zeno(&dir, &["check", "--board", &copy, program]);
                assert!(ok && checked == "No errors found.\n", "{program}: {checked}");
            }
            let (ok, built) = zeno(&dir, &["build", "--board", &copy, "plain.zeno"]);
            assert!(ok, "{board} {strict}: {built}");
            if board == "lm3s6965evb" {
                // Counted edges are there now: the board's own lines say
                // nothing of a part it has.
                let (ok, built) = zeno(&dir, &["build", "--board", &copy, "edges.zeno"]);
                assert!(ok, "{strict}: {built}");
                let (ok, built) = zeno(&dir, &["build", "--board", &copy, "files.zeno"]);
                assert!(!ok && built.contains("this board has nothing under `files`, which is why the build stopped: line "), "{built}");
                assert!(!built.contains("a bug in Zeno") && built.matches("which is why the build stopped").count() == 1, "{built}");
            }
        }
    }
}

/// A board whose header lacks a part the program uses stops at the one
/// `#error` of the runtime that names what to write, and the build says
/// the board has no such part, not "a bug in Zeno" (decision 91.6):
/// storage, an I2C bus, an SPI bus, `restart()`, a watchdog and an
/// encoder, on a copy of the UNO Q, whose header has none of them, with
/// gcc 13's rule and gcc 14's.
#[test]
fn a_header_that_lacks_a_part_is_not_a_bug_in_zeno() {
    if Command::new("arm-none-eabi-gcc").arg("--version").output().is_err() {
        return;
    }
    let cases = [
        ("storage.zeno", "from board import storage\nlet kept = storage(4)\nprint(kept.read(0, 4))\n", "keeps bytes with `storage`"),
        ("i2c.zeno", "from board import i2c\nlet bus = i2c(0, 100 kHz)\nprint(bus.answers(0x48))\n", "uses an I2C bus"),
        ("spi.zeno", "from board import spi\nlet bus = spi(0, 1 MHz)\nprint(bus.transfer([1, 2]))\n", "uses an SPI bus"),
        ("restart.zeno", "from board import restart\nprint(\"again\")\nrestart()\n", "calls `restart()`"),
        ("watchdog.zeno", "from board import watchdog\nlet dog = watchdog(400 ms)\ndog.feed()\n", "starts a watchdog"),
        ("encoder.zeno", "from board import encoder, input_pin\nlet knob = encoder(input_pin(2), input_pin(3))\nprint(knob.steps())\n", "follows a knob with `encoder`"),
    ];
    let dir = folder("header-lacks", &cases.map(|(file, source, _)| (file, source)));
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards").join("arduino-uno-q");
    for strict in [false, true] {
        let copy = dir.join(format!("uno-q-{strict}"));
        fs::create_dir_all(&copy).expect("a folder");
        for entry in fs::read_dir(&board).expect("the board's folder").flatten() {
            fs::copy(entry.path(), copy.join(entry.file_name())).expect("a file copied");
        }
        if strict {
            let file = copy.join("zeno.board");
            let text = fs::read_to_string(&file).expect("zeno.board") + "flags \"-Werror=implicit-function-declaration\"\n";
            fs::write(&file, text).expect("zeno.board written");
        }
        let copy = copy.to_string_lossy().into_owned();
        for (file, _, what) in cases {
            let (ok, built) = zeno(&dir, &["build", "--board", &copy, file]);
            assert!(!ok && built.contains(&format!("this program {what}, and the board's header does not say ")), "{strict} {file}: {built}");
            assert_eq!(built.matches("error:").count(), 1, "{strict} {file}: {built}");
            assert!(built.contains(&format!("The board in `{copy}` has no such part: the error above says what its header would\n      have to give\n")), "{strict} {file}: {built}");
            assert!(!built.contains("a bug in Zeno"), "{strict} {file}: {built}");
            let (ok, checked) = zeno(&dir, &["check", "--board", &copy, file]);
            assert!(ok && checked == "No errors found.\n", "{file}: {checked}");
        }
    }
}

/// `zeno check --board` says what `zeno build --board` would say before
/// the board's C compiler starts, and needs no compiler for the board
/// (decision 86.3): the checker with no collector, and what the C writer
/// refuses. A module the board's file says it lacks is the linker's to
/// find, and only then said.
#[test]
fn check_with_a_board_says_what_the_build_would() {
    let keep = "import tasks\nclass Thing {\n    n: int\n}\ntask function t() {\n    let x = Thing(n=1)\n    wait 1 ms\n    print(x.n)\n}\nt()\ntasks.run()\n";
    let dir = folder(
        "check-board",
        &[
            ("keep.zeno", keep),
            ("files.zeno", "import files\nprint(\"x\")\n"),
            ("unused.zeno", "import files\nfunction save() raises FileError {\n    files.write(\"a.txt\", \"x\")\n}\nprint(\"x\")\n"),
            ("reached.zeno", "import files\nprint(files.exists(\"a.txt\"))\n"),
            ("bridge.zeno", "import python\nprint(1)\n"),
            ("odd/zeno.board", "compiler \"gcc\"\nlacks \"filez\"\n"),
        ],
    );
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards");
    let lm3s = boards.join("lm3s6965evb").to_string_lossy().into_owned();
    let plain = boards.join("qemu-cortex-m3").to_string_lossy().into_owned();
    for file in ["keep.zeno", "bridge.zeno"] {
        let (ok, checked) = zeno(&dir, &["check", "--board", &lm3s, file]);
        let (built_ok, built) = zeno(&dir, &["build", "--board", &lm3s, file]);
        assert!(!ok && !built_ok, "{file}: {checked}");
        assert!(checked.ends_with("\n1 error found.\n"), "{file}: {checked}");
        let said = |printed: &str| printed.split("\n1 error found.").next().unwrap_or_default().trim_end().to_string();
        assert_eq!(said(&checked), said(&built), "{file}");
    }
    // A board's build has no collector, and says so as `--no-collector` does.
    let (_, checked) = zeno(&dir, &["check", "--board", &lm3s, "keep.zeno"]);
    let (_, no_collector) = zeno(&dir, &["check", "--no-collector", "keep.zeno"]);
    assert_eq!(checked, no_collector);
    for board in [&lm3s, &plain] {
        for file in ["files.zeno", "unused.zeno", "reached.zeno"] {
            let (ok, checked) = zeno(&dir, &["check", "--board", board, file]);
            assert!(ok && checked == "No errors found.\n", "{file}: {checked}");
        }
    }
    // With the board's compiler, the two that never reach `files` build
    // as before; the third stops at the linker, and the board's file says
    // why, in place of a bug of Zeno's.
    if Command::new("arm-none-eabi-gcc").arg("--version").output().is_ok() {
        for file in ["files.zeno", "unused.zeno"] {
            let (ok, built) = zeno(&dir, &["build", "--board", &lm3s, file]);
            assert!(ok, "{file}: {built}");
            let elf = dir.join(file.replace(".zeno", ".elf"));
            let ran = Command::new("qemu-system-arm").args(["-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel"]).arg(&elf).output();
            if let Ok(ran) = ran {
                assert_eq!(String::from_utf8_lossy(&ran.stdout).replace('\r', "").trim(), "x", "{file}");
            }
        }
        let (ok, built) = zeno(&dir, &["build", "--board", &lm3s, "reached.zeno"]);
        assert!(!ok, "{built}");
        assert!(built.contains("this board has nothing under `files`, which is why the build stopped: line "), "{built}");
        assert!(built.contains("says the board lacks it") && !built.contains("a bug in Zeno"), "{built}");
        assert!(built.contains("reached.zeno:1:1"), "{built}");
    }
    let (ok, checked) = zeno(&dir, &["check", "--board", "odd", "files.zeno"]);
    assert!(!ok && checked.contains("`lacks` names modules of Zeno's library") && checked.contains("`filez` is not one"), "{checked}");
    let (ok, said) = zeno(&dir, &["run", "--board", &plain, "files.zeno"]);
    assert!(!ok && said.contains("it is an option of `zeno check`, `zeno build` and `zeno test --build`"), "{said}");
}

/// `tools/install.sh` installs the version Cargo.toml says, as
/// `tools/release-check.sh` holds before a release and the `trial` and
/// `installer` workflows run it (decision 151.4): a part that bumps the
/// version and not the script fails them.
#[test]
fn install_sh_installs_the_version_of_cargo_toml() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo = fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml can be read");
    let version = cargo.lines().find_map(|line| line.strip_prefix("version = \"")).and_then(|rest| rest.strip_suffix('"')).expect("Cargo.toml says a version");
    let script = fs::read_to_string(root.join("tools/install.sh")).expect("tools/install.sh can be read");
    let installs = script.lines().find_map(|line| line.strip_prefix("version=")).expect("tools/install.sh says a version");
    assert_eq!(installs, version, "tools/install.sh installs {installs}, and Cargo.toml says {version}");
    let (ran, said) = zeno(root, &["--version"]);
    assert!(ran && said.trim() == format!("zeno {version}"), "{said}");
}

/// A build never writes over a file it did not write: the user's own C
/// or Python of the program's name (what `zeno convert` read), a file of
/// the program's name that is not a program, or the program's own file
/// when it has no extension (decisions 156.1; audit convert-py-c-35,
/// TOOLS-10, TOOLS-1).
#[test]
fn a_build_never_writes_over_a_file_of_the_users() {
    // The program a build makes is `stats.exe` on Windows, `stats` elsewhere.
    let stats = format!("stats{}", std::env::consts::EXE_SUFFIX);
    let dir = folder("theirs", &[("prog.c", "int main(void) { return 0; }\n"), ("prog.zeno", "print(1)\n"), ("stats.zeno", "print(2)\n"), (stats.as_str(), "text\n"), ("stats.py", "print(3)\n"), ("tool", "print(4)\n")]);
    let (ran, said) = zeno(&dir, &["build", "prog.zeno"]);
    assert!(!ran && said.contains("was not written by a build"), "{said}");
    assert_eq!(fs::read_to_string(dir.join("prog.c")).unwrap(), "int main(void) { return 0; }\n");
    let (ran, said) = zeno(&dir, &["build", "stats.zeno"]);
    assert!(!ran && said.contains("is not a program"), "{said}");
    assert_eq!(fs::read_to_string(dir.join(&stats)).unwrap(), "text\n");
    let (ran, said) = zeno(&dir, &["build", "--target", "py", "stats.zeno"]);
    assert!(!ran && said.contains("was not written by a build"), "{said}");
    assert_eq!(fs::read_to_string(dir.join("stats.py")).unwrap(), "print(3)\n");
    // On Windows the program is `tool.exe`, beside the file, not over it.
    let (ran, said) = zeno(&dir, &["build", "tool"]);
    assert!(if cfg!(windows) { ran } else { !ran && said.contains("which is the file it builds") }, "{said}");
    assert_eq!(fs::read_to_string(dir.join("tool")).unwrap(), "print(4)\n");
    // What a build wrote, it writes again.
    fs::remove_file(dir.join("stats.py")).unwrap();
    assert!(zeno(&dir, &["build", "--target", "py", "stats.zeno"]).0);
    assert!(zeno(&dir, &["build", "--target", "py", "stats.zeno"]).0);
    // A page of the user's that only names the output element is theirs; a
    // page a build wrote is built again, on the plain page; a file of
    // theirs is never a program for the web (audit SECOND-6, -7, -17).
    fs::write(dir.join("page.zeno"), "print(5)\n").unwrap();
    fs::write(dir.join("page.js"), "// my notes on `zeno build --target js`\n").unwrap();
    let (ran, said) = zeno(&dir, &["build", "--target", "js", "page.zeno"]);
    assert!(!ran && said.contains("was not written by a build"), "{said}");
    assert!(zeno(&dir, &["build", "--target", "html", "page.zeno"]).0);
    assert!(zeno(&dir, &["build", "--target", "html", "page.zeno"]).0);
    fs::write(dir.join("web.zeno"), "print(6)\n").unwrap();
    fs::write(dir.join("web.wasm"), "notes\n").unwrap();
    let (ran, said) = zeno(&dir, &["build", "--target", "wasm", "web.zeno"]);
    assert!(!ran && said.contains("was not written by a build"), "{said}");
    assert_eq!(fs::read_to_string(dir.join("web.wasm")).unwrap(), "notes\n");
}

/// The installer never empties a home folder, or any folder with more in
/// it than Zeno: with `ZENO_HOME` set to the home, both an install and
/// `--uninstall` leave it as it was (decisions 156.12; audit TOOLS-22).
/// Run in a made-up home only.
#[cfg(unix)]
#[test]
fn the_installer_never_empties_a_home() {
    let have = |tool: &str| Command::new("sh").args(["-c", &format!("command -v {tool}")]).output().is_ok_and(|done| done.status.success());
    if !have("tar") || !(have("sha256sum") || have("shasum")) {
        eprintln!("left out: this machine has no tar or sha256sum");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = root.join("tools/install.sh");
    let text = fs::read_to_string(&script).expect("tools/install.sh can be read");
    let version = text.lines().find_map(|line| line.strip_prefix("version=")).expect("a version");
    let system = if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let processor = match std::env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        _ => return,
    };
    let name = format!("zeno-{version}-{system}-{processor}");
    let dir = folder("installer", &[("home/Documents/a.txt", "text\n"), (&format!("pack/{name}/LICENSE"), "L\n")]);
    fs::create_dir_all(dir.join("home/bin")).unwrap();
    fs::copy(ZENO, dir.join("home/bin/zeno")).unwrap();
    fs::copy(ZENO, dir.join(format!("pack/{name}/zeno"))).unwrap();
    fs::create_dir_all(dir.join("release")).unwrap();
    let packed = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "tar -czf release/{name}.tar.gz -C pack {name} && cd release && (sha256sum {name}.tar.gz 2>/dev/null || shasum -a 256 {name}.tar.gz) > SHA256SUMS.txt"
        ))
        .current_dir(&dir)
        .status()
        .unwrap();
    assert!(packed.success());
    let install = |words: &[&str], zeno_home: Option<&Path>| {
        let mut command = Command::new("sh");
        command.arg(&script).args(words).env_clear().env("PATH", "/usr/bin:/bin").env("HOME", dir.join("home")).env("SHELL", "/bin/sh");
        command.env("ZENO_FROM", dir.join("release")).stdin(std::process::Stdio::null());
        if let Some(home) = zeno_home {
            command.env("ZENO_HOME", home);
        }
        command.output().unwrap()
    };
    let home = dir.join("home");
    let whole = |what: &str| {
        assert_eq!(fs::read_to_string(home.join("Documents/a.txt")).ok().as_deref(), Some("text\n"), "{what} emptied the home");
        assert!(home.join("bin/zeno").exists(), "{what} took the home's bin/zeno");
    };
    let _ = install(&["--uninstall"], Some(&home));
    whole("--uninstall with ZENO_HOME as the home");
    let done = install(&["--yes", "--no-tools"], Some(&home));
    assert!(!done.status.success(), "{}", String::from_utf8_lossy(&done.stdout));
    whole("an install with ZENO_HOME as the home");
    // The ordinary install, twice, then out again, leaving the home whole.
    for _ in 0..2 {
        let done = install(&["--yes", "--no-tools"], None);
        assert!(done.status.success(), "{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    }
    assert!(home.join(".zeno/bin/zeno").exists());
    assert!(install(&["--uninstall"], None).status.success());
    assert!(!home.join(".zeno").exists());
    whole("an install and an uninstall");
}

/// `input()` typed in `zeno repl` takes the next line, and the session goes
/// on (audit TOOLS-2).
#[test]
fn input_in_the_repl_takes_the_next_line() {
    use std::io::Write;
    let dir = folder("repl-input", &[]);
    let mut child = Command::new(ZENO)
        .arg("repl")
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("zeno runs");
    child.stdin.take().expect("stdin").write_all(b"let name = input(\"Name: \")\nAda\nname\nprint(2 + 1)\n").expect("written");
    let done = child.wait_with_output().expect("the session ends");
    let said = String::from_utf8_lossy(&done.stdout).replace('\r', "");
    assert!(done.status.success(), "{said}");
    assert_eq!(said, "Name: \"Ada\"\n3\n");
}

/// A bound like `[S is Shape]` and a `copy()` of an enum with fields work
/// when they come from a module (audit PARSER-1, PARSER-2).
#[test]
fn bounds_and_copies_of_a_modules_types() {
    let lib = "interface Shape {\n    function area(self) -> int\n}\nclass Dot is Shape {\n    function area(self) -> int { return 1 }\n}\nfunction total[S is Shape](shapes: list[S]) -> int { return shapes[0].area() }\nenum Step {\n    Path(points: list[int])\n    Stop\n}\nclass Box[T is Shape] {\n    item: T\n}\n";
    let main = "import lib\nprint(lib.total([lib.Dot()]))\nlet p: lib.Step = lib.Step.Path([1])\nprint(p.copy())\nlet s: lib.Step = lib.Step.Stop\nprint(s.copy())\nlet b = lib.Box(lib.Dot())\nprint(b.item.area())\n";
    let dir = folder("module-types", &[("lib.zeno", lib), ("main.zeno", main)]);
    let (ran, said) = zeno(&dir, &["run", "main.zeno"]);
    assert!(ran, "{said}");
    assert_eq!(said.replace('\r', ""), "1\nPath([1])\nStop\n1\n");
}

/// A Ruby helper that writes `has` or `get` at its top leaves the bridge's
/// own as they are (audit TOOLS-15).
#[test]
fn a_ruby_helper_keeps_the_bridge_as_it_is() {
    if !Command::new("ruby").args(["-e", "exit 0"]).output().is_ok_and(|done| done.status.success()) {
        eprintln!("left out: this machine has no ruby");
        return;
    }
    let helper = "def has(thing, item)\n  thing != item\nend\ndef get(name)\n  1\nend\n";
    let main = "import ruby\nlet words = ruby.constant(\"Array\").new(2, \"a\")\nprint(\"a\" in words, \"z\" in words)\nruby.require(\"helper\")\nprint(\"a\" in words, \"z\" in words, ruby.constant(\"Math\").PI > 3.0)\n";
    let dir = folder("ruby-helper", &[("helper.rb", helper), ("main.zeno", main)]);
    let (ran, said) = zeno(&dir, &["run", "main.zeno"]);
    assert!(ran, "{said}");
    assert_eq!(said.replace('\r', ""), "true false\ntrue false true\n");
}

/// A `size_t` above the top of an `int`, given by C, is an OverflowError in
/// run and in a built program alike (decisions 156.25; audit TOOLS-19).
#[test]
fn a_size_t_too_big_for_an_int_is_an_overflow_error() {
    let program = "import c\nlet k = inline c {\n    #include <stddef.h>\n    size_t find(void) { return (size_t)-1; }\n    size_t small(void) { return 5; }\n}\nprint(k.small())\nprint(k.find() > 100)\n";
    let dir = folder("size-t", &[("main.zeno", program)]);
    let (ran, said) = zeno(&dir, &["run", "main.zeno"]);
    assert!(!ran && said.starts_with("5\n") && said.contains("OverflowError: `find` gave 18446744073709551615"), "{said}");
    let (built, said) = zeno(&dir, &["build", "main.zeno"]);
    assert!(built, "{said}");
    let done = Command::new(dir.join("main")).output().expect("the program runs");
    let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    assert!(!done.status.success() && said.starts_with("5\n") && said.contains("OverflowError: `find` gave 18446744073709551615"), "{said}");
}

/// On a board of 32 bits, a list of more items than 32 bits count is too
/// big for the pool, not a short list that its length runs past (audit
/// boards-6).
#[test]
fn a_list_past_32_bits_fills_a_boards_pool() {
    if Command::new("arm-none-eabi-gcc").arg("--version").output().is_err() || Command::new("qemu-system-arm").arg("--version").output().is_err() {
        eprintln!("left out: no arm-none-eabi-gcc or qemu-system-arm here");
        return;
    }
    let lm3s = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards/lm3s6965evb").display().to_string();
    let program = "let count = 4294967297\nvar room: list[u8] = [0] * count\nvar other = [\"one\", \"two\"]\nother.append(\"three\")\nprint(len(room), other)\n";
    let dir = folder("wide-count", &[("main.zeno", program)]);
    let (ok, built) = zeno(&dir, &["build", "--board", &lm3s, "main.zeno"]);
    assert!(ok, "{built}");
    let ran = Command::new("qemu-system-arm").args(["-M", "lm3s6965evb", "-nographic", "-semihosting", "-kernel"]).arg(dir.join("main.elf")).output().expect("qemu runs");
    let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr)).replace('\r', "");
    assert!(said.contains("the memory pool is full") && !said.contains("three"), "{said}");
}

/// `sys.exit(2)` in Python and `exit(3)` in C, called from Zeno, end the
/// program with that status (audit convert-py-c-26, convert-py-c-33).
#[test]
fn an_exit_on_the_other_side_ends_the_program_with_its_status() {
    let python = Command::new("python3").arg("--version").output().is_ok_and(|done| done.status.success());
    let c = "import c\nlet k = inline c {\n    #include <stdio.h>\n    #include <stdlib.h>\n    void fail(int code) { printf(\"fail %d\\n\", code); fflush(stdout); exit(code); }\n}\nprint(\"a\")\nk.fail(3)\nprint(\"b\")\n";
    let py = "import python\nlet py = inline python {\n    import sys\n    def stop(code):\n        sys.exit(code)\n}\nprint(\"a\")\npy.stop(2)\nprint(\"b\")\n";
    let dir = folder("exits", &[("c.zeno", c), ("py.zeno", py)]);
    let done = Command::new(ZENO).args(["run", "c.zeno"]).current_dir(&dir).output().expect("zeno runs");
    assert_eq!((done.status.code(), String::from_utf8_lossy(&done.stdout).replace('\r', "")), (Some(3), "a\nfail 3\n".to_string()));
    if python {
        let done = Command::new(ZENO).args(["run", "py.zeno"]).current_dir(&dir).output().expect("zeno runs");
        assert_eq!((done.status.code(), String::from_utf8_lossy(&done.stdout).replace('\r', "")), (Some(2), "a\n".to_string()));
    }
}

/// `files.read` of a pipe keeps its first byte (audit STDLIB-16), and an
/// `allocate` whose bytes pass what a size_t holds stops, with no
/// collector, in place of a block too small (memory-7).
#[test]
fn a_pipe_is_read_whole_and_a_huge_allocate_stops() {
    use std::io::Write;
    let dir = folder("pipe-and-allocate", &[
        ("pipe.zeno", "import files\nprint(files.read(\"/dev/stdin\"))\n"),
        ("big.zeno", "let count = 2305843009213693954\nlet numbers = allocate(int, count)\nlet after = [7, 7, 7]\nunsafe {\n    for i in range(12) {\n        numbers[i] = 1\n    }\n}\nprint(after)\n"),
    ]);
    if cfg!(unix) {
        let mut child = Command::new(ZENO).args(["run", "pipe.zeno"]).current_dir(&dir)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().expect("zeno runs");
        child.stdin.take().expect("stdin").write_all(b"hello\n").expect("written");
        let done = child.wait_with_output().expect("it ends");
        assert_eq!(String::from_utf8_lossy(&done.stdout), "hello\n\n");
    }
    let (built, said) = zeno(&dir, &["build", "--no-collector", "big.zeno"]);
    assert!(built, "{said}");
    let done = Command::new(dir.join("big")).output().expect("the program runs");
    let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    assert!(!done.status.success() && said.contains("the memory pool is full"), "{said}");
}

/// A C function that reads into a list[u8] with a system call, after a
/// collection: the rows of a list of sized numbers are on plain pages,
/// which nothing guards, so `read` can write there (audit memory-9).
#[test]
#[cfg(target_os = "linux")]
fn a_system_call_writes_into_a_list_of_bytes_after_a_collection() {
    let dir = folder("rows-of-bytes", &[
        ("main.zeno", "import c\n\nlet lib = c.library(\"fill.c\", [\"int fill(uint8_t *bytes, int count);\"])\n\nlet buffer: list[u8] = [u8(7) for i in range(60000)]\nvar junk = 0\nfor i in range(300000) {\n    let t = [i, i]\n    junk += len(t)\n}\nprint(junk, lib.fill(buffer, 60000), buffer[0], buffer[59999])\n"),
        ("fill.c", "#include <fcntl.h>\n#include <unistd.h>\n#include <stdint.h>\nint fill(uint8_t *bytes, int count) {\n    int fd = open(\"/dev/zero\", O_RDONLY);\n    int got = (int)read(fd, bytes, (size_t)count);\n    close(fd);\n    return got;\n}\n"),
    ]);
    for how in [&["build", "main.zeno"][..], &["build", "--minimal", "main.zeno"][..]] {
        let (built, said) = zeno(&dir, how);
        assert!(built, "{said}");
        let done = Command::new(dir.join("main")).output().expect("the program runs");
        assert_eq!(String::from_utf8_lossy(&done.stdout), "600000 60000 0 0\n", "{how:?}");
    }
}

/// With no collector, the `release` of a resource is a call of the function
/// whose block owns it: one that empties a list a loop is walking is
/// refused, as the same change written there is (audit memory-11).
#[test]
fn a_release_that_changes_what_a_loop_walks_is_refused() {
    let dir = folder("release-is-a-call", &[("main.zeno", r##"class Job {
    name: str
}

let jobs: list[Job] = [Job(f"job{1}"), Job(f"job{2}")]

owned class Shift is Resource {
    who: str

    function release(self) {
        jobs.clear()
        jobs.append(Job(f"other{9}"))
        jobs.append(Job(f"other{8}"))
    }
}

function work() -> int {
    let shift = Shift("ann")
    return 1
}

for job in jobs {
    print(job.name, work())
    print(job.name)
}
"##)]);
    let (ok, said) = zeno(&dir, &["check", "--no-collector", "main.zeno"]);
    assert!(!ok && said.contains("`work` changes what `jobs` owns (line 11, through `release` on line 18)"), "{said}");
    let (ok, said) = zeno(&dir, &["check", "main.zeno"]);
    assert!(ok, "{said}");
}

/// Is this program on the machine? A test of another language's bridge
/// runs only where that language is.
fn here(program: &str, args: &[&str]) -> bool {
    Command::new(program).args(args).output().is_ok_and(|done| done.status.success())
}

/// A u64 past 2^63 arrives as the number it is where the language has
/// one, and an OverflowError where its whole numbers stop at 2^63; one
/// past 2^53 arrives in Node as a BigInt (audit TOOLS-14).
#[test]
fn a_u64_past_2_to_the_63_crosses_to_another_language() {
    let id = "let id: u64 = 12345678901234567890\n";
    let cases: [(&str, &[&str], String, &str); 5] = [
        ("python3", &["-c", "pass"], format!("import python\n{id}print(python.module(\"builtins\").str(id))\n"), "12345678901234567890\n"),
        (
            "node",
            &["-e", "0"],
            format!("import node\n{id}let mid: u64 = 9007199254740993\nprint(node.global(\"String\")(id), node.global(\"String\")(mid))\n"),
            "12345678901234567890 9007199254740993\n",
        ),
        ("ruby", &["-e", "0"], format!("import ruby\n{id}print(ruby.constant(\"Integer\").sqrt(id))\n"), "3513641828\n"),
        (
            "lua",
            &["-e", "os.exit(0)"],
            format!("import lua\n{id}try {{\n    print(lua.global(\"tostring\")(id))\n}} except OverflowError {{\n    print(\"OverflowError\")\n}}\n"),
            "OverflowError\n",
        ),
        (
            "php",
            &["-r", "exit(0);"],
            format!("import php\n{id}try {{\n    print(php.callable(\"strval\")(id))\n}} except OverflowError {{\n    print(\"OverflowError\")\n}}\n"),
            "OverflowError\n",
        ),
    ];
    for (program, probe, source, printed) in cases {
        if !here(program, probe) {
            continue;
        }
        let dir = folder(&format!("u64-to-{program}"), &[("main.zeno", source.as_str())]);
        let done = Command::new(ZENO).args(["run", "main.zeno"]).current_dir(&dir).output().expect("zeno runs");
        assert_eq!(String::from_utf8_lossy(&done.stdout), printed, "{program}: {}", String::from_utf8_lossy(&done.stderr));
    }
}

/// A build whose made-up name is a folder beside it, and a Java file
/// named after a class of Java's own, are refused before anything is
/// built (audit TOOLS-9, targets-new-1).
#[test]
fn a_name_the_build_cannot_write_is_refused_first() {
    let dir = folder("made-name", &[("filters.zeno", "print(1)\n"), ("String.zeno", "print(1)\n")]);
    let filters = format!("filters{}", std::env::consts::EXE_SUFFIX);
    std::fs::create_dir_all(dir.join(&filters)).expect("the folder can be made");
    let (ok, said) = zeno(&dir, &["build", "filters.zeno"]);
    assert!(!ok && said.contains(&format!("the build would write `{filters}`, and that is a folder here")), "{said}");
    let (ok, said) = zeno(&dir, &["build", "--target", "java", "String.zeno"]);
    assert!(!ok && said.contains("a Java file named `String.java` does not start"), "{said}");
    let (ok, said) = zeno(&dir, &["build", "--target", "java", "-o", "strings.java", "String.zeno"]);
    assert!(ok, "{said}");
}

/// `zeno test --cover` says how many lines of a file its tests ran, and
/// which did not (decision 161.1).
#[test]
fn a_test_run_can_say_which_lines_it_ran() {
    let source = "function sign(n: int) -> str {\n    if n > 0 {\n        return \"plus\"\n    } else if n < 0 {\n        return \"minus\"\n    }\n    return \"zero\"\n}\n\ntest \"plus\" {\n    assert sign(3) == \"plus\"\n}\n";
    let dir = folder("cover", &[("sign.zeno", source)]);
    let (ran, said) = zeno(&dir, &["test", "--cover", "sign.zeno"]);
    assert!(ran && said.contains("sign.zeno: the tests ran 2 of its 5 lines (40%). Not run: lines 4-5, 7"), "{said}");
    let (ran, said) = zeno(&dir, &["test", "sign.zeno"]);
    assert!(ran && !said.contains("lines"), "{said}");
    // The built program notes the same lines, with C and with LLVM
    // (165.1); the `else if` too, which C writes on the `else`.
    for how in [&["test", "--build", "--cover", "sign.zeno"][..], &["test", "--build", "--llvm", "--cover", "sign.zeno"]] {
        let (ran, said) = zeno(&dir, how);
        if said.contains("no compiler found") || said.contains("no clang found") || said.contains("no C compiler found") {
            eprintln!("no compiler for {how:?} here: left out");
            continue;
        }
        assert!(ran && said.contains("sign.zeno: the tests ran 2 of its 5 lines (40%). Not run: lines 4-5, 7"), "{how:?}: {said}");
    }
}

/// `zeno test --time` puts how long each test took on its line, and
/// `--cover` and `--time` are refused beside `--build` (decision 162.1).
#[test]
fn a_test_run_can_say_how_long_each_test_took() {
    let dir = folder("timed", &[("one.zeno", "test \"one\" {\n    assert 1 + 1 == 2\n}\n")]);
    let (ran, said) = zeno(&dir, &["test", "--time", "one.zeno"]);
    let line = said.lines().find(|line| line.contains("ok      one")).unwrap_or_default().to_string();
    assert!(ran && line.ends_with(')') && (line.contains(" µs)") || line.contains(" ms)") || line.contains(" s)")), "{said}");
    // Under `--build` the program times each test itself (164.1).
    let (ran, said) = zeno(&dir, &["test", "--build", "--time", "one.zeno"]);
    let line = said.lines().find(|line| line.contains("ok      one")).unwrap_or_default().to_string();
    assert!(ran && line.ends_with(')') && (line.contains(" µs)") || line.contains(" ms)") || line.contains(" s)")), "{said}");
    let (ran, said) = zeno(&dir, &["test", "--build", "one.zeno"]);
    assert!(ran && said.contains("ok      one\n"), "{said}");
    let (ran, said) = zeno(&dir, &["test", "--build", "--board", "nowhere", "--time", "one.zeno"]);
    assert!(!ran && said.contains("Leave out `--board`"), "{said}");
}

#[test]
fn after_each_test_runs_even_when_the_test_failed() {
    // The first test fails before its end; `after each test` still
    // empties the list, so the second test finds it empty (163.1).
    let source = "let seen = []\n\
                  after each test {\n    seen.clear()\n}\n\
                  test \"fails half way\" {\n    seen.append(1)\n    assert false\n}\n\
                  test \"starts clean\" {\n    assert len(seen) == 0\n    seen.append(2)\n}\n";
    let dir = folder("tidied", &[("one.zeno", source)]);
    let (ran, said) = zeno(&dir, &["test", "one.zeno"]);
    assert!(!ran && said.contains("FAILED  fails half way") && said.contains("ok      starts clean"), "{said}");
    let (ran, said) = zeno(&dir, &["test", "--build", "one.zeno"]);
    assert!(!ran && said.contains("Leave out `--build`"), "{said}");
}

/// Ctrl-C while an entry of `zeno repl` runs stops the entry, and the
/// REPL goes on with what the entry had done (decision 166.1).
#[cfg(unix)]
#[test]
fn ctrl_c_stops_an_entry_and_the_repl_goes_on() {
    use std::io::Write;
    use std::process::Stdio;
    let mut repl = Command::new(ZENO).arg("repl").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("zeno runs");
    let mut input = repl.stdin.take().expect("its input");
    input.write_all(b"var n = 0\nwhile true {\n    n += 1\n}\n\n").expect("typed");
    input.flush().expect("sent");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let sent = Command::new("kill").args(["-INT", &repl.id().to_string()]).status().expect("kill runs");
    assert!(sent.success());
    std::thread::sleep(std::time::Duration::from_millis(300));
    input.write_all(b"print(n > 0)\n").expect("typed after");
    drop(input);
    let done = repl.wait_with_output().expect("the REPL ends");
    let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    assert!(done.status.success() && said.contains("stopped: Ctrl-C was pressed while this ran") && said.contains("true"), "{said}");
}
