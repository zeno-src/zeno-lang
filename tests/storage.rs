//! The board's storage (decisions chapter 80): bytes that outlast a
//! reset. On a computer they last for the run, or, with a file named in
//! the environment as `ZENO_STORAGE`, from one run to the next.
//!
//! These tests run the `zeno` that cargo built, and the programs it
//! builds, as child processes in a folder of their own, with the
//! variable in the child's environment only: never in this process,
//! where every other test would see it. A build that needs a tool this
//! machine does not have (a C compiler, clang, QEMU) is left out.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ZENO: &str = env!("CARGO_BIN_EXE_zeno");

/// A folder for one test, with the example in it.
fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-storage-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder can be made");
    fs::write(root.join("supply_settings.zeno"), include_str!("../examples/supply_settings.zeno")).expect("the file can be written");
    root
}

/// What the command printed, with `typed` piped in, and `kept` named in
/// its environment as the storage's file when there is one.
fn ran(command: &mut Command, dir: &Path, typed: &str, kept: Option<&str>) -> String {
    command.current_dir(dir).env_remove("ZENO_STORAGE").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(kept) = kept {
        command.env("ZENO_STORAGE", kept);
    }
    let mut child = command.spawn().expect("the command starts");
    child.stdin.take().expect("its input").write_all(typed.as_bytes()).expect("the lines are typed");
    let done = child.wait_with_output().expect("the command ends");
    let printed = String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n");
    assert!(done.status.success(), "{printed}{}", String::from_utf8_lossy(&done.stderr));
    printed
}

/// Build the example in `dir` with these words, and give the program's
/// path; `None` when this machine has no compiler for that kind of build.
fn built(dir: &Path, words: &[&str], name: &str) -> Option<PathBuf> {
    let done = Command::new(ZENO).arg("build").args(words).args(["-o", name, "supply_settings.zeno"]).current_dir(dir).output().expect("zeno runs");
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

/// One way the example is run: its name, the program, and its words.
struct Way {
    name: String,
    program: PathBuf,
    words: Vec<&'static str>,
}

impl Way {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.words);
        command
    }
}

/// Every way the example is run: the two engines, and each build. A
/// minimal build keeps the bytes for the run only, so it is left out
/// where a file is.
fn every_way(dir: &Path, minimal: bool) -> Vec<Way> {
    let engine = |name: &str, words: Vec<&'static str>| Way { name: name.to_string(), program: PathBuf::from(ZENO), words };
    let mut ways = vec![engine("run", vec!["run", "supply_settings.zeno"]), engine("run --vm", vec!["run", "--vm", "supply_settings.zeno"])];
    let builds: [(&[&str], &str); 5] =
        [(&[], "plain"), (&["--llvm"], "ir"), (&["--no-collector"], "owned"), (&["--firmware"], "firmware"), (&["--minimal"], "minimal")];
    for (words, name) in builds {
        if name == "minimal" && !minimal {
            continue;
        }
        if let Some(program) = built(dir, words, name) {
            ways.push(Way { name: format!("build {words:?}"), program, words: Vec::new() });
        }
    }
    ways
}

/// The settings saved for 13.25 V, 8 A, soft start off and address 1,
/// worked out by hand: 13250 is 0x33C2 and 8000 is 0x1F40, low byte
/// first; then the bool and its seven spare bits, the address, and the
/// byte that makes the sum of all seven 0 mod 256.
const SAVED: [u8; 7] = [0xc2, 0x33, 0x40, 0x1f, 0x00, 0x01, 0xab];

#[test]
fn the_settings_outlast_the_run_in_the_named_file() {
    let dir = folder("file");
    for way in every_way(&dir, false) {
        let name = &way.name;
        let kept = format!("kept-{}.bin", name.replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
        let _ = fs::remove_file(dir.join(&kept));
        // No file yet: nothing saved, then the settings saved.
        let printed = ran(&mut way.command(), &dir, "load\nset target 13.25\nset soft off\nsave\n", Some(&kept));
        assert!(printed.contains("nothing saved\n"), "{name}: {printed}");
        assert!(printed.contains("storage 0 = c2 33 40 1f 00 01 ab\nsaved 7 bytes\n"), "{name}: {printed}");
        let bytes = fs::read(dir.join(&kept)).expect("the file was made");
        assert_eq!(bytes[..7], SAVED, "{name}");
        // A second run finds them.
        let printed = ran(&mut way.command(), &dir, "load\nget target\nget soft\n", Some(&kept));
        assert!(printed.ends_with("loaded\ntarget = 13.250 V\nsoft = false\n"), "{name}: {printed}");
        // One byte changed: the checksum says nothing was saved.
        let mut broken = bytes.clone();
        broken[2] ^= 1;
        fs::write(dir.join(&kept), &broken).expect("the file is changed");
        let printed = ran(&mut way.command(), &dir, "load\nget target\n", Some(&kept));
        assert!(printed.ends_with("nothing saved\ntarget = 12.000 V\n"), "{name}: {printed}");
        // No file named: the storage lasts for the run only.
        let printed = ran(&mut way.command(), &dir, "load\n", None);
        assert!(printed.ends_with("nothing saved\n"), "{name}: {printed}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A file shorter than what is written is made longer with 255, and the
/// bytes past what the program opened are left as they were.
#[test]
fn a_short_file_grows_with_255_and_the_rest_is_kept() {
    let dir = folder("short");
    fs::write(dir.join("keep.zeno"), "from board import storage\nlet memory = storage(8)\nmemory.write(4, [1, 2])\n").expect("written");
    let mut ways = vec![Way { name: "run".to_string(), program: PathBuf::from(ZENO), words: vec!["run", "keep.zeno"] }];
    let done = Command::new(ZENO).args(["build", "-o", "keep", "keep.zeno"]).current_dir(&dir).output().expect("zeno runs");
    if done.status.success() {
        ways.push(Way { name: "build".to_string(), program: dir.join(if cfg!(windows) { "keep.exe" } else { "keep" }), words: Vec::new() });
    }
    for way in ways {
        fs::write(dir.join("short.bin"), [7u8, 7]).expect("written");
        ran(&mut way.command(), &dir, "", Some("short.bin"));
        assert_eq!(fs::read(dir.join("short.bin")).expect("read"), [7, 7, 255, 255, 1, 2], "{}", way.name);
        let mut long = vec![9u8; 12];
        long[4] = 0;
        fs::write(dir.join("long.bin"), &long).expect("written");
        ran(&mut way.command(), &dir, "", Some("long.bin"));
        assert_eq!(fs::read(dir.join("long.bin")).expect("read"), [9, 9, 9, 9, 1, 2, 9, 9, 9, 9, 9, 9], "{}", way.name);
    }
    let _ = fs::remove_dir_all(&dir);
}

/// What the example prints with no file named is the same in every way
/// it runs, and saves before it loads.
#[test]
fn the_example_prints_the_same_every_way() {
    let dir = folder("every-way");
    let typed = "list\nset target 13.25\nset limit abc\nGET soft\nset soft off\nsave\nset target 5\nload\nget target\nerase\nload\nbogus";
    let mut first = None;
    for way in every_way(&dir, true) {
        let printed = ran(&mut way.command(), &dir, typed, None);
        match &first {
            None => {
                assert!(printed.contains("loaded\ntarget = 13.250 V\nstorage 0 to 6 erased\nerased\nnothing saved\nwhat is bogus?\n"), "{printed}");
                first = Some(printed);
            }
            Some(first) => assert_eq!(&printed, first, "{}", way.name),
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

/// On the emulated LM3S6965 the storage is 256 bytes the board's header
/// keeps in memory: saved and loaded in one run.
#[test]
fn the_settings_are_saved_and_loaded_on_the_emulated_board() {
    let there = |tool: &str| Command::new(tool).arg("--version").output().is_ok();
    if !there("arm-none-eabi-gcc") || !there("qemu-system-arm") {
        eprintln!("left out: this machine has no arm-none-eabi-gcc or no qemu-system-arm");
        return;
    }
    let dir = folder("board");
    let board = Path::new(env!("CARGO_MANIFEST_DIR")).join("boards").join("lm3s6965evb");
    let done = Command::new(ZENO).args(["build", "--board"]).arg(&board).arg("supply_settings.zeno").current_dir(&dir).output().expect("zeno runs");
    assert!(done.status.success(), "{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    let warned = board_warnings(&board, &done.stderr);
    assert!(warned.is_empty(), "the board's own files warn:\n{}", warned.join("\n"));
    let mut qemu = Command::new("qemu-system-arm")
        .args(["-M", "lm3s6965evb", "-nographic", "-semihosting", "-monitor", "none", "-serial", "stdio", "-kernel"])
        .arg(dir.join("supply_settings.elf"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("qemu starts");
    let typed = "load\nset target 13.25\nsave\nset target 5\nload\nget target\nquit\n";
    qemu.stdin.as_mut().expect("its input").write_all(typed.as_bytes()).expect("typed");
    let mut out = qemu.stdout.take().expect("its output");
    let (send, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 256];
        while let Ok(n) = out.read(&mut buffer) {
            if n == 0 || send.send(buffer[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let wanted = "nothing saved\r\ntarget = 13.250 V\r\nsaved 7 bytes\r\ntarget = 5.000 V\r\nloaded\r\ntarget = 13.250 V\r\n";
    let mut got = Vec::new();
    let began = Instant::now();
    while !String::from_utf8_lossy(&got).contains(wanted) && began.elapsed() < Duration::from_secs(30) {
        if let Ok(bytes) = received.recv_timeout(Duration::from_secs(1)) {
            got.extend(bytes);
        }
    }
    let _ = qemu.kill();
    let _ = qemu.wait();
    assert!(String::from_utf8_lossy(&got).contains(wanted), "{}", String::from_utf8_lossy(&got));
    let _ = fs::remove_dir_all(&dir);
}

/// The compiler's warnings about a file of the board in `board`: a
/// warning there is a fault of the board's files, which another
/// compiler may call an error. The program's own C is not looked at.
fn board_warnings(board: &Path, said: &[u8]) -> Vec<String> {
    let board = board.to_string_lossy();
    String::from_utf8_lossy(said).lines().filter(|line| line.contains("warning:") && line.starts_with(board.as_ref())).map(str::to_string).collect()
}
