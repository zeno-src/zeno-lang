//! A serial port of the simulated board on a computer (decisions
//! chapter 75): the port is the terminal, and it sends a `list[u8]` as
//! it is and answers `has_byte()` without waiting, as a board does.
//!
//! These tests run the `zeno` that cargo built, in a folder of their
//! own, and read what it writes as bytes. A build that needs a tool this
//! machine does not have (a C compiler, clang) says so and is left out.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ZENO: &str = env!("CARGO_BIN_EXE_zeno");

/// A folder for one test, with these files in it.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-serial-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder can be made");
    for (path, text) in files {
        fs::write(root.join(path), text).expect("the file can be written");
    }
    root
}

/// What a command wrote, as bytes, when it ended well; `None` with the
/// reason printed when it did not.
fn bytes_of(command: &mut Command) -> Option<Vec<u8>> {
    let done = command.stdin(Stdio::null()).output().expect("the command starts");
    if !done.status.success() {
        eprintln!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
        return None;
    }
    Some(done.stdout)
}

/// Build `file` in `dir` with these words, and give the program's path;
/// `None` when this machine has no compiler for that kind of build.
fn built(dir: &Path, words: &[&str], file: &str, name: &str) -> Option<PathBuf> {
    let done = Command::new(ZENO).arg("build").args(words).arg(file).current_dir(dir).output().expect("zeno runs");
    let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    if !done.status.success() {
        assert!(said.contains("compiler") || said.contains("clang"), "zeno build {words:?} failed:\n{said}");
        eprintln!("left out, zeno build {words:?}: {said}");
        return None;
    }
    let program = dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() });
    assert!(program.exists(), "zeno build {words:?} wrote no {}", program.display());
    Some(program)
}

const EVERY_BYTE: &str = "from board import serial\n\
    \n\
    let port = serial(1, 9600 baud)\n\
    var bytes: list[u8] = []\n\
    for byte in range(256) {\n\
    \x20   bytes.append(u8(byte))\n\
    }\n\
    port.write_bytes(bytes)\n";

#[test]
fn a_serial_port_sends_every_byte_as_it_is() {
    let dir = folder("every-byte", &[("every.zeno", EVERY_BYTE)]);
    let all: Vec<u8> = (0..=255).collect();
    let tree = bytes_of(Command::new(ZENO).args(["run", "every.zeno"]).current_dir(&dir));
    assert_eq!(tree.as_deref(), Some(&all[..]), "zeno run");
    let vm = bytes_of(Command::new(ZENO).args(["run", "--vm", "every.zeno"]).current_dir(&dir));
    assert_eq!(vm.as_deref(), Some(&all[..]), "zeno run --vm");
    for words in [&[][..], &["--llvm"][..]] {
        if let Some(program) = built(&dir, words, "every.zeno", "every") {
            assert_eq!(bytes_of(&mut Command::new(&program)).as_deref(), Some(&all[..]), "zeno build {words:?}");
            let _ = fs::remove_file(program);
        }
    }
}
