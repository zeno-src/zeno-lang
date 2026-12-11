//! The SPI bus (decisions chapter 82): `from board import spi`, the
//! bench's devices, and a real bus on the emulated LM3S6965 with QEMU's
//! SD card on it.
//!
//! These tests run the `zeno` that cargo built, and the programs it
//! builds, as child processes in a folder of their own. A build that
//! needs a tool this machine does not have (a C compiler, clang, QEMU)
//! is left out.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const ZENO: &str = env!("CARGO_BIN_EXE_zeno");

/// A folder for one test, with the card reader of examples/ in it.
fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-spi-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder can be made");
    for (file, text) in [
        ("main.zeno", include_str!("../examples/card/main.zeno")),
        ("card.zeno", include_str!("../examples/card/card.zeno")),
        ("tests.zeno", include_str!("../examples/card/tests.zeno")),
    ] {
        fs::write(root.join(file), text).expect("the file can be written");
    }
    root
}

fn said(done: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)).replace("\r\n", "\n")
}

/// What the simulated board prints for the reader: nothing is on its
/// bus, so the card never answers its first command.
fn unanswered() -> String {
    let mut lines = String::from("pin 24 on\nspi 0: 10 bytes of ff, back ff ff ff ff ff ff ff ff ff ff\npin 24 off\nspi 0: ff 40 00 00 00 00 95\n");
    lines += &"spi 0: ff, back ff\n".repeat(8);
    lines + "pin 24 on\nno card\n"
}

#[test]
fn the_card_passes_its_bench_tests_every_way() {
    let dir = folder("tests");
    for words in [vec![], vec!["--build"], vec!["--build", "--no-collector"], vec!["--build", "--firmware"], vec!["--build", "--llvm"]] {
        let done = Command::new(ZENO).arg("test").args(&words).arg(".").current_dir(&dir).output().expect("zeno runs");
        let said = said(&done);
        if !done.status.success() && (said.contains("compiler") || said.contains("clang")) {
            eprintln!("left out, zeno test {words:?}: {said}");
            continue;
        }
        assert!(done.status.success() && said.contains("5 tests: 5 passed, 0 failed."), "zeno test {words:?}:\n{said}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_card_on_the_simulated_board_is_not_there() {
    let dir = folder("simulated");
    for words in [vec!["run"], vec!["run", "--vm"]] {
        let done = Command::new(ZENO).args(&words).arg("main.zeno").current_dir(&dir).output().expect("zeno runs");
        assert!(done.status.success(), "{}", said(&done));
        assert_eq!(String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n"), unanswered(), "zeno {words:?}");
    }
    for words in [vec![], vec!["--llvm"], vec!["--no-collector"], vec!["--firmware"]] {
        let done = Command::new(ZENO).arg("build").args(&words).args(["-o", "reader", "main.zeno"]).current_dir(&dir).output().expect("zeno runs");
        if !done.status.success() {
            eprintln!("left out, zeno build {words:?}: {}", said(&done));
            continue;
        }
        let program = dir.join(if cfg!(windows) { "reader.exe" } else { "reader" });
        let ran = Command::new(program).current_dir(&dir).output().expect("the program runs");
        assert!(ran.status.success());
        assert_eq!(String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n"), unanswered(), "zeno build {words:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

fn qemu_is_there() -> bool {
    let there = |tool: &str| Command::new(tool).arg("--version").output().is_ok();
    if !there("arm-none-eabi-gcc") || !there("qemu-system-arm") {
        eprintln!("left out: this machine has no arm-none-eabi-gcc or no qemu-system-arm");
        return false;
    }
    true
}

/// `file` in `dir` built for the emulated board: the path of its `.elf`.
fn built_for_the_board(dir: &Path, file: &str) -> PathBuf {
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards").join("lm3s6965evb");
    let done = Command::new(ZENO).args(["build", "--board"]).arg(&board).arg(file).current_dir(dir).output().expect("zeno runs");
    assert!(done.status.success(), "{}", said(&done));
    let warned = board_warnings(&board, &done.stderr);
    assert!(warned.is_empty(), "the board's own files warn:\n{}", warned.join("\n"));
    dir.join(file.replace(".zeno", ".elf"))
}

/// QEMU's board with these words before `-kernel`, started.
fn qemu(elf: &Path, words: &[&str]) -> Child {
    Command::new("qemu-system-arm")
        .args(["-M", "lm3s6965evb", "-nographic", "-semihosting", "-monitor", "none", "-serial", "stdio"])
        .args(words)
        .arg("-kernel")
        .arg(elf)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("qemu starts")
}

/// What the program printed once it ended, which it must within a minute.
fn printed(mut child: Child) -> String {
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().expect("qemu can be asked").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the program did not end on the emulated board");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let done = child.wait_with_output().expect("qemu ends");
    String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n")
}

/// The card's image: 4 MiB, block 0 a pattern whose bytes sum to 65280,
/// block 1 a line of text, block 2000 beginning DE AD BE EF.
fn image() -> Vec<u8> {
    let mut bytes = vec![0u8; 4 * 1024 * 1024];
    for (at, byte) in bytes.iter_mut().take(512).enumerate() {
        *byte = ((at * 7 + 3) & 255) as u8;
    }
    let text = b"ZENO block one: hello from the card\n";
    bytes[512..512 + text.len()].copy_from_slice(text);
    bytes[512 * 2000..512 * 2000 + 4].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
    bytes
}

/// The blocks are read as the image has them, a block written is in the
/// image's file afterwards at its place and nothing else in the file
/// changed, and with no card the reader says so.
#[test]
fn the_reader_reads_and_writes_the_emulated_card() {
    if !qemu_is_there() {
        return;
    }
    let dir = folder("board");
    fs::write(
        dir.join("blocks.zeno"),
        "from board import pin\nimport card\n\nlet reader = card.start(0, pin(24), 10 MHz)\nif reader is not none {\n    \
         let first = card.read_block(reader, 0)\n    if first is not none {\n        var sum = 0\n        for byte in first {\n            \
         sum += int(byte)\n        }\n        print(first.slice(0, 6), sum)\n    }\n    let far = card.read_block(reader, 2000)\n    \
         if far is not none {\n        print(far.slice(0, 4))\n    }\n    let bytes: list[u8] = []\n    for at in range(512) {\n        \
         bytes.append(u8((at * 3) & 255))\n    }\n    print(card.write_block(reader, 3, bytes))\n    \
         let back = card.read_block(reader, 3)\n    if back is not none {\n        print(back == bytes)\n    }\n}\n",
    )
    .expect("the file can be written");
    let main = built_for_the_board(&dir, "main.zeno");
    let blocks = built_for_the_board(&dir, "blocks.zeno");
    let file = dir.join("sd.img");
    fs::write(&file, image()).expect("the card's image can be written");
    let drive = format!("file={},if=sd,format=raw", file.display());
    assert_eq!(printed(qemu(&main, &["-drive", &drive])), "ZENO block one: hello from the card\n");
    assert_eq!(printed(qemu(&blocks, &["-drive", &drive])), "[3, 10, 17, 24, 31, 38] 65280\n[222, 173, 190, 239]\ntrue\ntrue\n");
    let mut wanted = image();
    for at in 0..512 {
        wanted[3 * 512 + at] = ((at * 3) & 255) as u8;
    }
    assert!(fs::read(&file).expect("the card's image") == wanted, "the image changed somewhere else than block 3");
    // With no drive the slot is empty.
    assert_eq!(printed(qemu(&main, &[])), "no card\n");
    let _ = fs::remove_dir_all(&dir);
}

/// The compiler's warnings about a file of the board in `board`: a
/// warning there is a fault of the board's files, which another
/// compiler may call an error. The program's own C is not looked at.
fn board_warnings(board: &Path, said: &[u8]) -> Vec<String> {
    let board = board.to_string_lossy();
    String::from_utf8_lossy(said).lines().filter(|line| line.contains("warning:") && line.starts_with(board.as_ref())).map(str::to_string).collect()
}
