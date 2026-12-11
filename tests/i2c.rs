//! The I2C bus (decisions chapter 81): `from board import i2c`, the
//! bench's devices, and a real bus on the emulated LM3S6965 with QEMU's
//! TMP105 sensor and AT24C EEPROM on it.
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

/// A folder for one test, with the thermometer of examples/ in it.
fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-i2c-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder can be made");
    for (file, text) in [
        ("main.zeno", include_str!("../examples/thermometer/main.zeno")),
        ("tmp105.zeno", include_str!("../examples/thermometer/tmp105.zeno")),
        ("tests.zeno", include_str!("../examples/thermometer/tests.zeno")),
    ] {
        fs::write(root.join(file), text).expect("the file can be written");
    }
    root
}

fn said(done: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)).replace("\r\n", "\n")
}

/// What the simulated board prints for the thermometer: nothing is on
/// its bus.
fn unanswered() -> String {
    let mut lines = String::from("i2c 0 to 0x48: 01 60, no answer\nthe sensor does not answer\n");
    for _ in 0..5 {
        lines += "i2c 0 to 0x48: 00, then from 0x48, no answer\nthe sensor does not answer\n";
    }
    lines
}

#[test]
fn the_thermometer_passes_its_bench_tests_every_way() {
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
fn the_thermometer_on_the_simulated_board_is_not_answered() {
    let dir = folder("simulated");
    for words in [vec!["run"], vec!["run", "--vm"]] {
        let done = Command::new(ZENO).args(&words).arg("main.zeno").current_dir(&dir).output().expect("zeno runs");
        assert!(done.status.success(), "{}", said(&done));
        assert_eq!(String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n"), unanswered(), "zeno {words:?}");
    }
    let done = Command::new(ZENO).args(["build", "-o", "thermometer", "main.zeno"]).current_dir(&dir).output().expect("zeno runs");
    if done.status.success() {
        let program = dir.join(if cfg!(windows) { "thermometer.exe" } else { "thermometer" });
        let ran = Command::new(program).current_dir(&dir).output().expect("the program runs");
        assert!(ran.status.success());
        assert_eq!(String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n"), unanswered());
    } else {
        eprintln!("left out, zeno build: {}", said(&done));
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

#[test]
fn the_thermometer_reads_the_emulated_sensor() {
    if !qemu_is_there() {
        return;
    }
    let dir = folder("board");
    let elf = built_for_the_board(&dir, "main.zeno");
    // QEMU's sensor starts at 0 degrees.
    assert_eq!(printed(qemu(&elf, &["-device", "tmp105,address=0x48"])), "0.0000 C\n".repeat(5));
    // With nothing on the bus nothing answers, and the board says so.
    assert_eq!(printed(qemu(&elf, &[])), "the sensor does not answer\n".repeat(6));
    let _ = fs::remove_dir_all(&dir);
}

/// A sensor and an EEPROM on one bus: the settings written to the sensor
/// read back, an address with no device does not answer, and the bytes
/// written to the EEPROM are in its file once the board has stopped.
#[test]
fn a_sensor_and_an_eeprom_on_the_emulated_bus() {
    if !qemu_is_there() {
        return;
    }
    let dir = folder("eeprom");
    fs::write(
        dir.join("bus.zeno"),
        "from board import i2c\n\nlet bus = i2c(0, 100 kHz)\nprint(bus.write(0x48, [1, 0x60]))\n\
         print(bus.write_read(0x48, [1], 1))\nprint(bus.answers(0x48), bus.answers(0x49))\nprint(bus.read(0x49, 1))\n\
         print(bus.write(0x50, [0, 0, 1, 2, 3, 4]))\nprint(bus.write_read(0x50, [0, 1], 3))\n",
    )
    .expect("the file can be written");
    let elf = built_for_the_board(&dir, "bus.zeno");
    // Two address bytes: a memory of more than 256 bytes.
    let memory = dir.join("eeprom.bin");
    fs::write(&memory, vec![0u8; 4096]).expect("the memory's file can be written");
    let drive = format!("if=none,id=memory,format=raw,file={}", memory.display());
    let words = ["-device", "tmp105,address=0x48", "-drive", &drive, "-device", "at24c-eeprom,address=0x50,drive=memory,rom-size=4096"];
    assert_eq!(printed(qemu(&elf, &words)), "true\n[96]\ntrue false\nnone\ntrue\n[2, 3, 4]\n");
    assert_eq!(&fs::read(&memory).expect("the memory's file")[..6], &[1, 2, 3, 4, 0, 0]);
    let _ = fs::remove_dir_all(&dir);
}

/// The sensor's temperature, set over QEMU's machine protocol before the
/// board starts (it is lost at a reset, so not on the command line).
#[cfg(unix)]
#[test]
fn the_temperature_set_on_the_emulated_sensor_is_read() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    if !qemu_is_there() {
        return;
    }
    let dir = folder("qmp");
    fs::write(dir.join("once.zeno"), "from board import i2c\nimport tmp105\n\nprint(tmp105.read(i2c(0, 100 kHz)))\n").expect("written");
    let elf = built_for_the_board(&dir, "once.zeno");
    let socket = dir.join("qmp.sock");
    let qmp = format!("unix:{},server=on,wait=off", socket.display());
    let child = qemu(&elf, &["-S", "-qmp", &qmp, "-device", "tmp105,id=sensor,address=0x48"]);
    let deadline = Instant::now() + Duration::from_secs(20);
    let stream = loop {
        if let Ok(stream) = UnixStream::connect(&socket) {
            break stream;
        }
        assert!(Instant::now() < deadline, "QEMU's machine protocol did not open");
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut lines = BufReader::new(stream.try_clone().expect("the socket"));
    let mut writer = stream;
    let mut line = String::new();
    lines.read_line(&mut line).expect("QEMU greets");
    for command in [
        r#"{"execute": "qmp_capabilities"}"#,
        r#"{"execute": "qom-set", "arguments": {"path": "sensor", "property": "temperature", "value": 25500}}"#,
    ] {
        writeln!(writer, "{command}").expect("sent");
        line.clear();
        lines.read_line(&mut line).expect("answered");
        assert!(line.contains("\"return\""), "{command}: {line}");
    }
    writeln!(writer, r#"{{"execute": "cont"}}"#).expect("sent");
    assert_eq!(printed(child), "25.5\n");
    let _ = fs::remove_dir_all(&dir);
}

/// The compiler's warnings about a file of the board in `board`: a
/// warning there is a fault of the board's files, which another
/// compiler may call an error. The program's own C is not looked at.
fn board_warnings(board: &Path, said: &[u8]) -> Vec<String> {
    let board = board.to_string_lossy();
    String::from_utf8_lossy(said).lines().filter(|line| line.contains("warning:") && line.starts_with(board.as_ref())).map(str::to_string).collect()
}
