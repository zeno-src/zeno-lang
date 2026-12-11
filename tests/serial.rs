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

const SLOW: &str = "import time\n\
    from board import serial\n\
    \n\
    let port = serial(1, 9600 baud)\n\
    var asked = 0\n\
    var seen = 0\n\
    while seen < 3 {\n\
    \x20   asked += 1\n\
    \x20   if port.has_byte() {\n\
    \x20       let byte = port.read_byte()\n\
    \x20       port.write(f\"seen {byte}\\n\")\n\
    \x20       seen += 1\n\
    \x20   }\n\
    \x20   time.sleep(1 ms)\n\
    }\n\
    print(f\"asked {asked}\")\n";

/// Feed `command` three bytes 300 ms apart, through a pipe that stays
/// open, and give what it printed. Each byte must have been seen before
/// the next is sent: `has_byte()` answered without waiting for more.
fn fed_slowly(command: &mut Command, how: &str) -> String {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().expect("it starts");
    let printed = Arc::new(Mutex::new(Vec::new()));
    let mut out = child.stdout.take().expect("a pipe");
    let reader = {
        let printed = Arc::clone(&printed);
        std::thread::spawn(move || {
            let mut chunk = [0u8; 256];
            while let Ok(count) = out.read(&mut chunk) {
                if count == 0 {
                    break;
                }
                printed.lock().unwrap().extend_from_slice(&chunk[..count]);
            }
        })
    };
    let mut pipe = child.stdin.take().expect("a pipe");
    for byte in [b'A', b'B', b'C'] {
        std::thread::sleep(Duration::from_millis(300));
        pipe.write_all(&[byte]).expect("the byte is sent");
        pipe.flush().expect("the byte is sent");
        let line = format!("seen {byte}\n");
        let started = Instant::now();
        while !String::from_utf8_lossy(&printed.lock().unwrap()).contains(&line) {
            if started.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                panic!("{how}: byte {byte} was not seen, and so `has_byte` waited:\n{}", String::from_utf8_lossy(&printed.lock().unwrap()));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let status = child.wait().expect("it ends");
    drop(pipe);
    reader.join().expect("the reader ends");
    let printed = String::from_utf8_lossy(&printed.lock().unwrap()).into_owned();
    assert!(status.success(), "{how}: {printed}");
    printed
}

#[test]
fn has_byte_does_not_wait_for_a_slow_writer() {
    let dir = folder("slow", &[("slow.zeno", SLOW)]);
    let mut kinds: Vec<(String, Command)> = Vec::new();
    for vm in [false, true] {
        let mut command = Command::new(ZENO);
        command.arg("run").args(if vm { &["--vm"][..] } else { &[][..] }).arg("slow.zeno").current_dir(&dir);
        kinds.push((format!("zeno run{}", if vm { " --vm" } else { "" }), command));
    }
    for (words, name) in [(&[][..], "slow"), (&["--llvm", "-o", "slow_ir"][..], "slow_ir")] {
        if let Some(program) = built(&dir, words, "slow.zeno", name) {
            kinds.push((format!("zeno build {words:?}"), Command::new(program)));
        }
    }
    for (how, mut command) in kinds {
        let printed = fed_slowly(&mut command, &how);
        assert!(printed.starts_with("seen 65\nseen 66\nseen 67\nasked "), "{how}: {printed}");
        let asked: u64 = printed.trim_end().rsplit(' ').next().and_then(|it| it.parse().ok()).expect("a count");
        assert!(asked > 10, "{how}: `has_byte` was asked only {asked} times in about a second, so it waited:\n{printed}");
    }
}

/// Eight requests to station 1 as a master sends them, one after the
/// other with no silence between (a file): write 3 to register 1, read
/// two from 0, write ABCD and 1234 to 2 and 3, read four from 0, a
/// function it does not have (7), a register it does not have (0x10), a
/// request for station 2, and one with a wrong check. Worked out
/// outside Zeno, with the two frames every page on Modbus shows.
const FRAMES: &str = "010600010003980b010300000002c40b01100002000204abcd1234ceda0103000000044409\
                      010700000000b40a01030010000185cf0203000000018439010300000001ffff";

/// What the slave answers: the five it serves and the two it refuses;
/// nothing for the other station or the broken frame.
const ANSWERS: &str = "010600010003980b01030400000003ba32011000020002e00801030800000003abcd12346d7b\
                       0187018230018302c0f1";

fn from_hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

/// Start `command` with `fed` on its standard input as a file, take what
/// it writes until `wanted` bytes have come or it ends, and stop it: a
/// slave on a board serves for ever. A minute with nothing written is
/// taken for a slave that answers no more; the answers depend on no
/// time, only on what the bytes say (the slave counts a byte the port
/// holds as no silence, however slowly it is read).
fn answers_of(command: &mut Command, dir: &Path, fed: &[u8], wanted: usize) -> Vec<u8> {
    use std::io::Read;
    use std::sync::mpsc;
    use std::time::Duration;
    let file = dir.join("frames.bin");
    fs::write(&file, fed).expect("the frames are written");
    let mut child = command
        .stdin(Stdio::from(fs::File::open(&file).expect("the frames are there")))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("it starts");
    let mut out = child.stdout.take().expect("a pipe");
    let (sender, received) = mpsc::channel();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 256];
        while let Ok(count) = out.read(&mut chunk) {
            if count == 0 || sender.send(chunk[..count].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut got = Vec::new();
    while got.len() < wanted {
        match received.recv_timeout(Duration::from_secs(60)) {
            Ok(bytes) => got.extend(bytes),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    got
}

fn modbus_folder(name: &str) -> PathBuf {
    folder(name, &[("modbus_slave.zeno", include_str!("../examples/modbus_slave.zeno"))])
}

#[test]
fn the_modbus_slave_answers_a_file_of_frames() {
    let dir = modbus_folder("modbus");
    let answers = from_hex(ANSWERS);
    for words in [&["run"][..], &["run", "--vm"][..]] {
        let got = answers_of(Command::new(ZENO).args(words).arg("modbus_slave.zeno").current_dir(&dir), &dir, &from_hex(FRAMES), answers.len());
        assert_eq!(got, answers, "zeno {words:?}");
    }
    for (words, name) in [
        (&["-o", "slave"][..], "slave"),
        (&["--no-collector", "-o", "slave_owned"][..], "slave_owned"),
        (&["--firmware", "-o", "slave_firmware"][..], "slave_firmware"),
        (&["--llvm", "-o", "slave_ir"][..], "slave_ir"),
    ] {
        if let Some(program) = built(&dir, words, "modbus_slave.zeno", name) {
            assert_eq!(answers_of(&mut Command::new(&program), &dir, &from_hex(FRAMES), answers.len()), answers, "zeno build {words:?}");
        }
    }
}

/// With `import bench` and no port given to the bench, a port is still
/// the terminal (86.2): the slave answers the same frames piped in.
#[test]
fn the_modbus_slave_answers_as_before_with_the_bench_imported() {
    let source = format!("import bench\n{}", include_str!("../examples/modbus_slave.zeno"));
    let dir = folder("modbus-bench", &[("modbus_slave.zeno", &source)]);
    let answers = from_hex(ANSWERS);
    for words in [&["run"][..], &["run", "--vm"][..]] {
        let got = answers_of(Command::new(ZENO).args(words).arg("modbus_slave.zeno").current_dir(&dir), &dir, &from_hex(FRAMES), answers.len());
        assert_eq!(got, answers, "zeno {words:?}");
    }
    for (words, name) in [(&["-o", "slave"][..], "slave"), (&["--no-collector", "-o", "slave_owned"][..], "slave_owned"), (&["--llvm", "-o", "slave_ir"][..], "slave_ir")] {
        if let Some(program) = built(&dir, words, "modbus_slave.zeno", name) {
            assert_eq!(answers_of(&mut Command::new(&program), &dir, &from_hex(FRAMES), answers.len()), answers, "zeno build {words:?}");
        }
    }
}

/// The same frames, to UART1 of the emulated board (QEMU's second
/// serial port), and the same answers back.
#[test]
fn the_modbus_slave_answers_on_the_emulated_board() {
    let there = |tool: &str| Command::new(tool).arg("--version").output().is_ok();
    if !there("arm-none-eabi-gcc") || !there("qemu-system-arm") {
        eprintln!("left out: this machine has no arm-none-eabi-gcc or no qemu-system-arm");
        return;
    }
    let dir = modbus_folder("modbus-board");
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards").join("lm3s6965evb");
    let done = Command::new(ZENO)
        .args(["build", "--board"])
        .arg(&board)
        .arg("modbus_slave.zeno")
        .current_dir(&dir)
        .output()
        .expect("zeno runs");
    assert!(done.status.success(), "{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    let warned = board_warnings(&board, &done.stderr);
    assert!(warned.is_empty(), "the board's own files warn:\n{}", warned.join("\n"));
    let answers = from_hex(ANSWERS);
    let mut qemu = Command::new("qemu-system-arm");
    qemu.args(["-M", "lm3s6965evb", "-nographic", "-semihosting", "-monitor", "none", "-serial", "null", "-serial", "stdio"])
        .arg("-kernel")
        .arg(dir.join("modbus_slave.elf"));
    assert_eq!(answers_of(&mut qemu, &dir, &from_hex(FRAMES), answers.len()), answers);
}

/// The compiler's warnings about a file of the board in `board`: a
/// warning there is a fault of the board's files, which another
/// compiler may call an error. The program's own C is not looked at.
fn board_warnings(board: &Path, said: &[u8]) -> Vec<String> {
    let board = board.to_string_lossy();
    String::from_utf8_lossy(said).lines().filter(|line| line.contains("warning:") && line.starts_with(board.as_ref())).map(str::to_string).collect()
}
