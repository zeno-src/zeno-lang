//! `zeno build --debug` (decisions chapter 67): the built program is
//! stepped through by gdb a line of the `.zeno` file at a time.
//!
//! These tests run the `zeno` that cargo built, in a folder of their own,
//! as a person would: from the folder above the program, so that the
//! names in the marks are paths from where the C compiler was started.
//! The sessions are run on Linux. Where there is no gdb they say so and
//! pass, except under a workflow (`CI` is set), where gdb is installed
//! and its absence is a failure. gdb is started with no setup file of its own, with nothing
//! fetched from the network, and is stopped after a minute.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ZENO: &str = env!("CARGO_BIN_EXE_zeno");

/// A folder for one test, with these files in it.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-debug-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }
    root
}

/// `zeno` with these words, in this folder: how it ended, and what it
/// printed and said.
fn zeno(dir: &Path, words: &[&str]) -> (bool, String) {
    let done = Command::new(ZENO).args(words).current_dir(dir).output().expect("zeno runs");
    (done.status.success(), format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
}

/// Whether gdb can be used here. On Linux under a workflow it must be.
/// The sessions are run on Linux only: on macOS the debugger is lldb, and
/// on Windows the C compiler may write debug information gdb cannot read.
fn have_gdb() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let there = Command::new("gdb").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if !there {
        assert!(
            !(cfg!(target_os = "linux") && std::env::var_os("CI").is_some()),
            "gdb is not installed, and the workflow is meant to install it"
        );
        eprintln!("no gdb here: the half of this test that steps through a program is left out");
    }
    there
}

/// gdb, given these commands, on this program, in this folder: what it
/// printed. It fails the test if gdb has not finished in a minute.
fn gdb(dir: &Path, program: &str, commands: &[&str]) -> String {
    let mut words: Vec<String> =
        ["-nx", "-batch", "-iex", "set debuginfod enabled off", "-iex", "set confirm off"].map(String::from).to_vec();
    for command in commands {
        words.push("-ex".to_string());
        words.push(command.to_string());
    }
    words.push(program.to_string());
    let mut child = Command::new("gdb")
        .args(&words)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("gdb starts");
    let started = Instant::now();
    while child.try_wait().expect("gdb can be waited for").is_none() {
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            panic!("gdb did not finish in a minute: {commands:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let done = child.wait_with_output().expect("gdb's output");
    format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr))
}

const BLINK: &str = "import shapes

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
";

const SHAPES: &str = "function area(w: int, h: int) -> int {
    let a = w * h
    return a
}
";

#[test]
fn gdb_steps_through_the_lines_of_a_program_of_two_files() {
    let dir = folder("two-files", &[("sub/blink.zeno", BLINK), ("sub/shapes.zeno", SHAPES)]);
    // Each kind of build that writes C, from the folder above the program.
    for words in [&[][..], &["--firmware"], &["--no-collector"], &["--owned"], &["--release"], &["--fast"], &["--minimal"]] {
        let mut asked = vec!["build", "--debug"];
        asked.extend(words);
        asked.push("sub/blink.zeno");
        let (built, said) = zeno(&dir, &asked);
        assert!(built, "{asked:?}: {said}");
        let c = fs::read_to_string(dir.join("blink.c")).expect("the C is written");
        // Each mark of a `.zeno` file names it as a path from here, and
        // each mark back to the C file names the line it is on.
        assert!(c.contains("#line 4 \"sub/blink.zeno\"\n"), "{asked:?}");
        assert!(c.contains("#line 2 \"sub/shapes.zeno\"\n"), "{asked:?}");
        for (at, line) in c.lines().enumerate() {
            if let Some(rest) = line.strip_prefix("#line ").and_then(|rest| rest.strip_suffix(" \"blink.c\"")) {
                assert_eq!(rest, (at + 2).to_string(), "{asked:?}: the C goes on at its own line");
            }
        }
        // The program does what it does without the flag.
        let ran = Command::new(dir.join(if cfg!(windows) { "blink.exe" } else { "blink" })).output().expect("it runs");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "6\n12\n", "{asked:?}");
        if !have_gdb() {
            return;
        }
        // `step` goes into a function of the program, on its lines.
        let said = gdb(&dir, "blink", &["break sub/blink.zeno:10", "run", "print z_i", "step"]);
        for line in ["Breakpoint 1, ", " at sub/blink.zeno:10\n", "10\t    count = count + twice(i)", "$1 = 0", "z_twice (z_n="] {
            assert!(said.contains(line), "{asked:?}: gdb did not say {line:?}:\n{said}");
        }
        assert!(said.contains("at sub/blink.zeno:3") || said.contains("at sub/blink.zeno:4"), "{asked:?}:\n{said}");
        // `next` moves one line of Zeno, `print` shows a variable under
        // its name in the C, and a module in a folder is listed from
        // where the build was run.
        let said = gdb(
            &dir,
            "blink",
            &["break sub/blink.zeno:4", "run", "continue", "print z_n", "next", "finish", "list sub/shapes.zeno:2,2"],
        );
        for line in ["at sub/blink.zeno:4", "$1 = 1", "5\t    return doubled", "Value returned is $2 = 2", "2\t    let a = w * h"] {
            assert!(said.contains(line), "{asked:?}: gdb did not say {line:?}:\n{said}");
        }
        // A function is stopped at by its name in the C, and by its line.
        let said = gdb(&dir, "blink", &["break z_twice", "break sub/shapes.zeno:2", "run", "delete 1", "continue"]);
        assert!(said.contains("z_twice (z_n=") && said.contains("sub/blink.zeno:"), "{asked:?}:\n{said}");
        assert!(said.contains("Breakpoint 2, z_shapes_area (") && said.contains("sub/shapes.zeno:2"), "{asked:?}:\n{said}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_tests_of_a_compiled_program_are_stepped_through_too() {
    let source = "function add(a: int, b: int) -> int {\n    return a + b\n}\n\ntest \"adds\" {\n    let got = add(2, 3)\n    assert got == 5\n}\n";
    let dir = folder("tests", &[("adder.zeno", source)]);
    let (ran, said) = zeno(&dir, &["test", "--build", "--debug", "adder.zeno"]);
    assert!(ran, "{said}");
    assert!(said.contains("1 test: 1 passed, 0 failed."), "{said}");
    let c = fs::read_to_string(dir.join("adder-tests.c")).expect("the C is written");
    assert!(c.contains("#line 6 \"adder.zeno\"\n"), "the line in the test is marked");
    if have_gdb() {
        let program = if cfg!(windows) { "adder-tests.exe" } else { "adder-tests" };
        let said = gdb(&dir, program, &["break adder.zeno:6", "run", "step", "next"]);
        assert!(said.contains("adder.zeno:6") && said.contains("2\t    return a + b"), "{said}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_block_of_c_keeps_its_own_lines_in_a_debug_build() {
    let source = "import c

let parts = inline c {
    struct pair { int a; int b; };

    static int sum(struct pair p) {
        return p.a + p.b;
    }

    int both(int a, int b) {
        struct pair p = { a, b };
        return sum(p);
    }
}

let total = parts.both(2, 3)
print(total)
";
    let dir = folder("block", &[("pairs.zeno", source)]);
    let (built, said) = zeno(&dir, &["build", "--debug", "pairs.zeno"]);
    if said.contains("no C compiler") {
        return;
    }
    assert!(built, "{said}");
    let c = fs::read_to_string(dir.join("pairs.c")).expect("the C is written");
    // Each line of the block is where the `.zeno` file has it: read the
    // marks as a C compiler does, line by line.
    let zeno_lines: Vec<&str> = source.lines().collect();
    let (mut file, mut line) = (String::new(), 0usize);
    let mut seen = 0;
    for text in c.lines() {
        if let Some(rest) = text.strip_prefix("#line ") {
            let (number, name) = rest.split_once(' ').expect("a number and a file");
            line = number.parse().expect("a number");
            file = name.trim_matches('"').to_string();
            continue;
        }
        // A line of the block, as it is written there (the block's own
        // indent taken off), that no other line of the file has.
        let twins = zeno_lines.iter().filter(|written| written.trim() == text.trim()).count();
        if file == "pairs.zeno" && text.trim().len() > 2 && twins == 1 && zeno_lines[2..14].iter().any(|written| written.trim() == text.trim()) {
            assert_eq!(zeno_lines[line - 1].trim(), text.trim(), "a line of the block is held to line {line}");
            seen += 1;
        }
        line += 1;
    }
    assert!(seen >= 6, "the lines of the block were found: {seen}");
    let ran = Command::new(dir.join(if cfg!(windows) { "pairs.exe" } else { "pairs" })).output().expect("it runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "5\n");
    if have_gdb() {
        // A function of the block is stopped at by its own name, on
        // its own lines, and the program around it on its line of Zeno.
        let said = gdb(&dir, "pairs", &["break both", "run", "next", "up"]);
        assert!(said.contains("Breakpoint 1, both (a=2, b=") && said.contains("pairs.zeno:10"), "{said}");
        assert!(said.contains("11\t        struct pair p = { a, b };"), "{said}");
        assert!(said.contains("16\tlet total = parts.both(2, 3)"), "{said}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn debug_is_refused_where_it_cannot_be_given() {
    let dir = folder("refused", &[("hello.zeno", "print(\"hello\")\n")]);
    for (words, said) in [
        (&["build", "--debug", "--llvm", "hello.zeno"][..], "`--llvm` writes LLVM IR in"),
        (&["build", "--debug", "--target", "js", "hello.zeno"], "`--web` and `--target`"),
        (&["build", "--debug", "--web", "hello.zeno"], "`--web` and `--target`"),
        (&["test", "--build", "--llvm", "--debug", "hello.zeno"], "`--llvm` writes LLVM IR in"),
        (&["run", "--debug", "hello.zeno"], "an option of `zeno build` and `zeno test --build`"),
        (&["check", "--debug", "hello.zeno"], "an option of `zeno build` and `zeno test --build`"),
        (&["test", "--debug", "hello.zeno"], "an option of `zeno build` and `zeno test --build`"),
    ] {
        let (done, told) = zeno(&dir, words);
        assert!(!done, "{words:?}");
        assert!(told.contains(said), "{words:?}: {told}");
    }
    // After the file of `zeno run`, the word is the program's own.
    let (done, told) = zeno(&dir, &["run", "hello.zeno", "--debug"]);
    assert!(done && told == "hello\n", "{told}");
    // And `debug` is a name a program may give its own things.
    let dir = folder("named", &[("debug.zeno", "let debug = 3\nfunction repl() -> int {\n    return debug\n}\nprint(repl())\n")]);
    let (done, told) = zeno(&dir, &["run", "debug.zeno"]);
    assert!(done && told == "3\n", "{told}");
    let _ = fs::remove_dir_all(&dir);
}
