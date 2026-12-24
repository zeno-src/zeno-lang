//! `import memory` (decisions chapter 99): what a program reads of its
//! own memory. With no collector the pool and the text room are counted
//! and their sizes known; elsewhere nothing is counted, and every
//! reading is none. A board that is left too little stack is refused
//! with one line.
//!
//! These tests run the `zeno` that cargo built, in a folder of their
//! own. A build that needs a tool this machine does not have (a C
//! compiler, Node, Python, the ARM compiler) says so and is left out.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ZENO: &str = env!("CARGO_BIN_EXE_zeno");

/// A folder for one test, with this program in it as `main.zeno`.
fn folder(name: &str, source: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-memory-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder can be made");
    fs::write(root.join("main.zeno"), source).expect("the file can be written");
    root
}

/// `zeno` with these words, in this folder: whether it ended well, and
/// what it printed and said.
fn zeno(dir: &Path, words: &[&str]) -> (bool, String) {
    let done = Command::new(ZENO).args(words).current_dir(dir).output().expect("zeno runs");
    (done.status.success(), format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
}

/// What a program that was built prints, and what it says on the error stream.
fn ran(command: &mut Command) -> Option<(String, String)> {
    let done = command.output().ok()?;
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    Some((String::from_utf8_lossy(&done.stdout).into_owned(), String::from_utf8_lossy(&done.stderr).into_owned()))
}

/// The program `name` in the test's folder. Windows looks for a program
/// named without its folder in the folder `cargo test` runs in, not in
/// the one it is started in, so it is always named with its folder.
fn program(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { format!("./{name}") }
}

fn no_compiler(said: &str) -> bool {
    said.contains("no C compiler found") || said.contains("no clang found")
}

/// Every reading, a line each.
const READINGS: &str = "import memory

print(f\"pool_taken {memory.pool_taken()}\")
print(f\"pool_size {memory.pool_size()}\")
print(f\"text_most {memory.text_most()}\")
print(f\"text_size {memory.text_size()}\")
print(f\"stack_most {memory.stack_most()}\")
print(f\"stack_size {memory.stack_size()}\")
";

const ALL_NONE: &str = "pool_taken none\npool_size none\ntext_most none\ntext_size none\nstack_most none\nstack_size none\n";

#[test]
fn where_nothing_is_counted_every_reading_is_none() {
    let dir = folder("none", READINGS);
    for words in [&["run", "main.zeno"][..], &["run", "--vm", "main.zeno"]] {
        let (ok, printed) = zeno(&dir, words);
        assert!(ok && printed == ALL_NONE, "{words:?}: {printed}");
    }
    // A build with the collector, and one that has the system's own memory.
    for (words, name) in [(&["build", "-o", "kept", "main.zeno"][..], "kept"), (&["build", "--owned", "-o", "owned", "main.zeno"], "owned")] {
        let (ok, said) = zeno(&dir, words);
        if no_compiler(&said) {
            eprintln!("no C compiler here: the C builds are left out");
            return;
        }
        assert!(ok, "{said}");
        let (printed, _) = ran(Command::new(dir.join(program(name))).current_dir(&dir)).expect("the program runs");
        if name == "kept" {
            assert_eq!(printed, ALL_NONE);
        } else {
            // With --owned what is taken is what was asked of the system; there are no sizes.
            let lines: Vec<&str> = printed.lines().collect();
            assert!(lines.len() == 6 && lines[0] != "pool_taken none" && lines[2] != "text_most none", "{printed}");
            assert_eq!([lines[1], lines[3], lines[4], lines[5]], ["pool_size none", "text_size none", "stack_most none", "stack_size none"]);
        }
    }
    // Two other languages.
    let (ok, said) = zeno(&dir, &["build", "--target", "js", "main.zeno", "-o", "main.js"]);
    assert!(ok, "{said}");
    if let Some((printed, _)) = ran(Command::new("node").arg("main.js").current_dir(&dir)) {
        assert_eq!(printed, ALL_NONE);
    }
    let (ok, said) = zeno(&dir, &["build", "--target", "py", "main.zeno", "-o", "main.py"]);
    assert!(ok, "{said}");
    if let Some((printed, _)) = ran(Command::new("python3").arg("main.py").current_dir(&dir)) {
        assert_eq!(printed, ALL_NONE);
    }
}

/// With no collector: what is taken of the pool never goes down, rises
/// when a list of a size not made before is made, and the sizes are
/// what `--pool` and `--text-room` say; the most text is what
/// `--memory` reports.
const COUNTED: &str = "import memory

function made(n: int) -> int {
    var xs: list[int] = []
    for i in range(0, n) {
        xs.append(i)
    }
    return len(xs)
}

function words(n: int) -> int {
    var s = \"\"
    for i in range(0, n) {
        s += \"ab\"
    }
    return len(s)
}

print(f\"start {memory.pool_taken()}\")
print(made(4))
print(f\"small {memory.pool_taken()}\")
print(made(4))
print(f\"again {memory.pool_taken()}\")
print(made(500))
print(f\"large {memory.pool_taken()}\")
print(words(40))
print(f\"sizes {memory.pool_size()} {memory.text_size()}\")
print(f\"text {memory.text_most()}\")
print(f\"stack {memory.stack_most()} {memory.stack_size()}\")
print(f\"end {memory.pool_taken()}\")
";

#[test]
fn with_no_collector_the_pool_and_the_text_room_are_counted() {
    let dir = folder("counted", COUNTED);
    let builds: [&[&str]; 2] = [&["build", "--no-collector", "--memory", "--pool", "20000", "--text-room", "2048", "-o", "c", "main.zeno"],
                                &["build", "--llvm", "--no-collector", "--memory", "--pool", "20000", "--text-room", "2048", "-o", "ll", "main.zeno"]];
    for words in builds {
        let (ok, said) = zeno(&dir, words);
        if no_compiler(&said) {
            eprintln!("no compiler here for {words:?}: left out");
            continue;
        }
        assert!(ok, "{said}");
        let name = words[words.iter().position(|w| *w == "-o").expect("-o") + 1];
        let (printed, report) = ran(Command::new(dir.join(program(name))).current_dir(&dir)).expect("the program runs");
        let number = |label: &str| -> i64 {
            let line = printed.lines().find(|line| line.starts_with(label)).unwrap_or_else(|| panic!("{label}: {printed}"));
            line[label.len() + 1..].split(' ').next().expect("a number").parse().unwrap_or_else(|_| panic!("{line}"))
        };
        let (start, small, again, large) = (number("start"), number("small"), number("again"), number("large"));
        assert!(start <= small && small == again && again < large, "{words:?}: {printed}");
        assert!(printed.contains("sizes 20000 2048\n"), "{printed}");
        assert!(printed.contains("stack none none\n"), "{printed}");
        let most = report.lines().find_map(|line| line.strip_prefix("text: at most ")).expect("the report");
        let most = most.split(' ').next().expect("a number");
        assert_eq!(format!("text {most}"), printed.lines().find(|l| l.starts_with("text ")).expect("text").to_string(), "{report}");
        let taken = report.lines().find_map(|line| line.strip_prefix("pool: ")).expect("the report");
        assert_eq!(taken.split(' ').next().expect("a number").parse::<i64>().expect("a number"), number("end"), "{report}");
    }
}

/// A board whose variables and pool leave the stack less than its least
/// is refused with one line, as a program too big for its flash is.
#[test]
fn a_board_left_too_little_stack_is_refused_with_one_line() {
    if Command::new("arm-none-eabi-gcc").arg("--version").output().is_err() {
        eprintln!("no arm-none-eabi-gcc here: the board build is left out");
        return;
    }
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards").join("lm3s6965evb");
    let board = board.to_string_lossy().into_owned();
    let dir = folder("board", "var xs: list[int] = []\nxs.append(4)\nprint(len(xs))\n");
    let (ok, said) = zeno(&dir, &["build", "--board", &board, "--pool", "57344", "main.zeno"]);
    assert!(ok, "{said}");
    for pool in ["61440", "70000"] {
        let (ok, said) = zeno(&dir, &["build", "--board", &board, "--pool", pool, "main.zeno"]);
        assert!(!ok);
        assert_eq!(said.trim_end().strip_prefix("Wrote main.c\n").unwrap_or(&said), "zeno: the program's variables and its pool leave the stack less than 4096 bytes on this board: a smaller `--pool`", "{pool}");
    }
}

/// A program that does not import memory gets none of its C: the
/// readings and the stack's fill are pieces of the runtime.
#[test]
fn a_program_that_does_not_ask_gets_none_of_it() {
    let dir = folder("pieces", READINGS);
    fs::write(dir.join("plain.zeno"), "var xs: list[int] = []\nxs.append(4)\nprint(len(xs))\n").expect("written");
    for (file, asks) in [("main", true), ("plain", false)] {
        let (_, said) = zeno(&dir, &["build", "--no-collector", "-o", file, &format!("{file}.zeno")]);
        let c = fs::read_to_string(dir.join(format!("{file}.c"))).unwrap_or_else(|_| panic!("{said}"));
        for name in ["zeno_memory_reading(", "zeno_stack_reading(", "zeno_stack_start(", "zeno_text_most_read", "ZENO_BOARD_READS_STACK"] {
            assert_eq!(c.contains(name), asks, "{file}: {name}");
        }
    }
}

/// `--stack N` (decision 99.8): the stack's room first in the RAM of a
/// board that can place it, a number of the right kind, and one line
/// for everything that cannot be.
#[test]
fn the_stack_has_a_room_of_its_own_on_a_board_that_takes_it() {
    let dir = folder("stack", "var xs: list[int] = []\nxs.append(4)\nprint(len(xs))\n");
    let board = |name: &str| Path::new(env!("CARGO_MANIFEST_DIR")).join("boards").join(name).to_string_lossy().into_owned();
    // Only with a board, and a multiple of 8 of at least 256.
    let (ok, said) = zeno(&dir, &["build", "--stack", "8192", "main.zeno"]);
    assert!(!ok && said.starts_with("zeno: `--stack` is an option of `zeno build --board`"), "{said}");
    for given in ["100", "1001", "abc"] {
        let (ok, said) = zeno(&dir, &["build", "--board", &board("lm3s6965evb"), "--stack", given, "main.zeno"]);
        assert!(!ok && said.contains("a multiple of 8 and at least") && said.contains(&format!("(`{given}` is not one)")), "{said}");
    }
    if Command::new("arm-none-eabi-gcc").arg("--version").output().is_err() {
        eprintln!("no arm-none-eabi-gcc here: the board builds are left out");
        return;
    }
    // A board that does not say how refuses it in one line.
    let (ok, said) = zeno(&dir, &["build", "--board", &board("qemu-cortex-m3"), "--stack", "8192", "main.zeno"]);
    assert!(!ok && said.trim_end().ends_with("cannot take `--stack`: its link.ld and its header do not place the stack"), "{said}");
    // The first word of the image, the stack pointer the processor
    // starts with, is the end of the room, at the start of the RAM.
    for (name, ram) in [("lm3s6965evb", 0x2000_0000u32), ("arduino-uno-q", 0x2000_0000)] {
        let (ok, said) = zeno(&dir, &["build", "--board", &board(name), "--stack", "8192", "-o", "stacked.elf", "main.zeno"]);
        assert!(ok, "{name}: {said}");
        let copied = Command::new("arm-none-eabi-objcopy").args(["-O", "binary", "stacked.elf", "stacked.bin"]).current_dir(&dir).status();
        assert!(copied.is_ok_and(|status| status.success()));
        let image = fs::read(dir.join("stacked.bin")).expect("the image");
        assert_eq!(u32::from_le_bytes([image[0], image[1], image[2], image[3]]), ram + 8192, "{name}");
    }
    // The variables, the pool and the room together more than the RAM.
    let (ok, said) = zeno(&dir, &["build", "--board", &board("lm3s6965evb"), "--stack", "8192", "--pool", "57344", "main.zeno"]);
    assert!(!ok);
    assert_eq!(
        said.trim_end().strip_prefix("Wrote main.c\n").unwrap_or(&said),
        "zeno: the program's variables, its pool and its stack of 8192 bytes are more than the RAM of this board: a smaller `--pool` or `--stack`"
    );
}

/// With one owner, a chain of a million objects is let go link by link
/// in a loop. Freed by a call inside the call, it ran out of stack
/// (audit memory-15).
#[test]
fn a_chain_of_a_million_links_is_freed_without_running_out_of_stack() {
    let dir = folder(
        "chain",
        "class Link {\n    value: int\n    name: str\n    next: Link or none\n}\n\nfunction chain(count: int) -> Link or none {\n    var head: Link or none = none\n    for i in range(count) {\n        head = Link(i, \"n\", head)\n    }\n    return head\n}\n\nlet first = chain(1000000)\nprint(first is none)\n",
    );
    for (words, name) in [(&["build", "--owned", "-o", "owned", "main.zeno"][..], "owned"), (&["build", "--owned", "--llvm", "-o", "ir", "main.zeno"], "ir")] {
        let (ok, said) = zeno(&dir, words);
        if no_compiler(&said) {
            eprintln!("no C compiler here: the builds are left out");
            return;
        }
        assert!(ok, "{said}");
        let (printed, _) = ran(Command::new(dir.join(program(name))).current_dir(&dir)).expect("the program runs");
        assert_eq!(printed, "false\n", "{name}");
    }
}
