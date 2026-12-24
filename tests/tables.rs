//! A table made from a file (decisions chapter 98):
//! `const page: table[u8] from "page.html"` holds the bytes of the file,
//! read when the program is checked, as if they were written out.
//!
//! These tests run the `zeno` that cargo built, in a folder of their
//! own. A build that needs a C compiler this machine does not have is
//! left out.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ZENO: &str = env!("CARGO_BIN_EXE_zeno");

/// A folder for one test, with these files in it.
fn folder(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-tables-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder can be made");
    for (path, bytes) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("the folder can be made");
        fs::write(path, bytes).expect("the file can be written");
    }
    root
}

/// `zeno` with these words, in this folder: whether it ended well, and
/// what it printed and said.
fn zeno(dir: &Path, words: &[&str]) -> (bool, String) {
    let done = Command::new(ZENO).args(words).current_dir(dir).output().expect("zeno runs");
    (done.status.success(), format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
}

/// The first line of what `zeno check` says about the program in
/// `main.zeno`, with `error: ` taken off.
fn refused(dir: &Path) -> String {
    let (fine, said) = zeno(dir, &["check", "main.zeno"]);
    assert!(!fine, "the program is refused:\n{said}");
    said.lines().next().unwrap_or("").trim_start_matches("error: ").to_string()
}

fn has_c_compiler() -> bool {
    ["cc", "gcc", "clang"].iter().any(|tool| Command::new(tool).arg("--version").output().is_ok_and(|done| done.status.success()))
}

const READ: &str = "\nprint(len(raw), raw[0], raw[1], raw[2], raw[len(raw) - 1], sum(raw))\n";

#[test]
fn a_table_from_a_file_holds_its_bytes_in_every_engine() {
    let bytes: &[u8] = &[0, 1, 13, 10, 200, 255, b'\\', b'"'];
    let dir = folder("bytes", &[("main.zeno", format!("const raw: table[u8] from \"data/raw.bin\"{READ}").as_bytes()), ("data/raw.bin", bytes)]);
    let wanted = "8 0 1 13 34 605\n";
    assert_eq!(zeno(&dir, &["run", "main.zeno"]), (true, wanted.to_string()));
    assert_eq!(zeno(&dir, &["run", "--vm", "main.zeno"]), (true, wanted.to_string()));
    let (fine, said) = zeno(&dir, &["build", "main.zeno", "--target", "js"]);
    assert!(fine, "{said}");
    // What a build is given is the table written out: the same C, item
    // for item, as from a program that writes the bytes itself.
    if has_c_compiler() {
        let written = bytes.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
        let other = folder("written", &[("main.zeno", format!("const raw: table[u8] = [{written}]{READ}").as_bytes())]);
        for dir in [&dir, &other] {
            let (fine, said) = zeno(dir, &["build", "main.zeno"]);
            assert!(fine, "{said}");
        }
        let c = |dir: &Path| fs::read_to_string(dir.join("main.c")).expect("the build wrote C");
        assert_eq!(c(&dir), c(&other));
        let run = Command::new(dir.join("main")).output().expect("the build runs");
        assert_eq!(String::from_utf8_lossy(&run.stdout), wanted);
        let _ = fs::remove_dir_all(&other);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_package_brings_the_files_its_tables_read() {
    let dir = folder(
        "package",
        &[
            ("prog/main.zeno", b"import shapes\nprint(shapes.first(), len(shapes.glyphs))\n"),
            ("prog/zeno.package", b"package prog\nneeds shapes in \"../lib\"\n"),
            ("lib/zeno.package", b"package shapes\n"),
            ("lib/shapes.zeno", b"const glyphs: table[u8] from \"font/glyphs.bin\"\nfunction first() -> int {\n    return glyphs[0]\n}\n"),
            ("lib/font/glyphs.bin", &[7, 8, 9]),
        ],
    );
    let prog = dir.join("prog");
    assert_eq!(zeno(&prog, &["run", "main.zeno"]), (true, "7 3\n".to_string()));
    fs::write(dir.join("lib/shapes.zeno"), "const glyphs: table[u8] from \"../prog/main.zeno\"\nfunction first() -> int {\n    return glyphs[0]\n}\n")
        .expect("written");
    let (fine, said) = zeno(&prog, &["check", "main.zeno"]);
    assert!(!fine);
    assert!(
        said.starts_with(
            "error: `../prog/main.zeno` is outside the folder of the package `shapes` (`../lib`): a table is made only \
             from a file of its own folder, so that a package brings what it reads"
        ),
        "{said}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn what_is_wrong_with_a_table_from_a_file_is_said_once() {
    let dir = folder("wrong", &[("empty.bin", b""), ("sub/one.bin", &[1]), ("big.bin", &vec![0u8; 1_048_577])]);
    let says = |line: &str| {
        fs::write(dir.join("main.zeno"), format!("{line}\nprint(1)\n")).expect("written");
        refused(&dir)
    };
    assert_eq!(says("const t: table[u8] from \"sub\\\\one.bin\""), "write `/` between the parts of a path, on every system");
    assert_eq!(
        says("const t: table[u8] from \"/etc/hostname\""),
        "`/etc/hostname` is not a path in the folder of this program: write it from that folder, as in `\"page.html\"`"
    );
    assert_eq!(
        says("const t: table[u8] from \"../x.bin\""),
        "`../x.bin` is outside the folder of this program (`.`): a table is made only from a file of its own folder, \
         so that a package brings what it reads"
    );
    assert_eq!(says("const t: table[u8] from \"empty.bin\""), "`empty.bin` is empty, and a table holds at least one item");
    assert_eq!(says("const t: table[u8] from \"big.bin\""), "`big.bin` is 1,048,577 bytes, and a table from a file holds at most 1,048,576");
    assert_eq!(
        says("const t: table[u8] from \"none.bin\""),
        "there is no file `none.bin` in `.`: a table `from` a file is read when the program is checked"
    );
    assert_eq!(says("const t: table[u8] from \"sub\""), "`sub` is a folder, and a table is made from the bytes of a file");
    assert_eq!(
        says("const t: table[u16] from \"sub/one.bin\""),
        "a table made from a file is a `table[u8]`: a file is bytes. This is a `table[u16]`, whose items would need an order of bytes"
    );
    assert_eq!(says("const t: list[u8] from \"sub/one.bin\""), "`from` a file makes a `table[u8]`, and this is `list[u8]`");
    assert_eq!(
        says("function f() {\n    const t: table[u8] from \"sub/one.bin\"\n}"),
        "a table is written at the top of a file, where it is made once, when the program is built: `const t: table[u8] = [...]`"
    );
    assert_eq!(says("let t: table[u8] from \"sub/one.bin\""), "a table from a file is a `const`: it is read once, when the program is checked");
    assert_eq!(says("const t from \"sub/one.bin\""), "a table made from a file says its type: `const page: table[u8] from \"page.html\"`");
    assert_eq!(
        says("let n = \"one\"\nconst t: table[u8] from f\"sub/{n}.bin\""),
        "the file of a table is written there as a plain text, as in `from \"page.html\"`: it is read before the program runs"
    );
    assert_eq!(says("const t: table[u8] from \"\""), "a table from a file names the file, as in `from \"page.html\"`");
    // A link inside the folder that leads out of it is outside.
    #[cfg(unix)]
    {
        let outside = folder("wrong-outside", &[("secret.bin", &[9])]);
        std::os::unix::fs::symlink(&outside, dir.join("away")).expect("a link");
        assert_eq!(
            says("const t: table[u8] from \"away/secret.bin\""),
            "`away/secret.bin` is outside the folder of this program (`.`): a table is made only from a file of its own \
             folder, so that a package brings what it reads"
        );
        // A program whose own folder is reached through a link reads as before.
        let link = std::env::temp_dir().join(format!("zeno-tables-{}-linked", std::process::id()));
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&outside, &link).expect("a link");
        fs::write(outside.join("main.zeno"), "const t: table[u8] from \"secret.bin\"\nprint(t)\n").expect("written");
        assert_eq!(zeno(&link, &["run", "main.zeno"]), (true, "[9]\n".to_string()));
        let (fine, said) = zeno(&dir, &["run", &format!("{}/main.zeno", link.display())]);
        assert_eq!((fine, said.as_str()), (true, "[9]\n"));
        let _ = fs::remove_file(&link);
        let _ = fs::remove_dir_all(&outside);
    }
    // A file a step below is read from there.
    fs::write(dir.join("main.zeno"), "const t: table[u8] from \"sub/one.bin\"\nprint(t)\n").expect("written");
    assert_eq!(zeno(&dir, &["run", "main.zeno"]), (true, "[1]\n".to_string()));
    let _ = fs::remove_dir_all(&dir);
}

/// A table of numbers below 0 written out is built for Rust with each
/// number as it is: a `-5` that is worked out, with a `?`, in each of a
/// few hundred items took rustc minutes to build.
#[test]
fn numbers_below_0_written_out_are_numbers_in_rust() {
    let items: Vec<String> = (1..=300).map(|n| format!("-{n}")).collect();
    let program = format!("const steps: table[i16] = [{}]\nprint(steps[299])\n", items.join(", "));
    let dir = folder("rust-numbers", &[("steps.zeno", program.as_bytes())]);
    let (ok, said) = zeno(&dir, &["build", "--target", "rust", "steps.zeno"]);
    assert!(ok, "{said}");
    let rust = fs::read_to_string(dir.join("steps.rs")).expect("the build wrote steps.rs");
    assert!(rust.contains("V::Int(-300)"), "-300 is a number");
    assert!(!rust.contains("z::neg(V::Int("), "no number written out is worked out");
}

/// The same for floats below 0, and a long list whose items can fail is
/// pushed one item at a time, not built in one `vec![..]` where each `?`
/// drops every item before it (audit STDLIB-17, targets-compiled-3).
#[test]
fn floats_below_0_and_long_lists_build_fast_in_rust() {
    let items: Vec<String> = (1..=300).map(|n| format!("-{n}.5")).collect();
    let points: Vec<String> = (0..200).map(|n| format!("P({n}, {n}.5)")).collect();
    let program = format!(
        "class P {{\n    x: int\n    y: float\n}}\nlet t = [{}]\nlet ps = [{}]\nprint(t[299], ps[199])\n",
        items.join(", "),
        points.join(", ")
    );
    let dir = folder("rust-floats", &[("floats.zeno", program.as_bytes())]);
    let (ok, said) = zeno(&dir, &["build", "--target", "rust", "floats.zeno"]);
    assert!(ok, "{said}");
    let rust = fs::read_to_string(dir.join("floats.rs")).expect("the build wrote floats.rs");
    assert!(rust.contains("V::Float(-300.5)"), "-300.5 is a number");
    assert!(!rust.contains("z::neg(V::Float("), "no float written out is worked out");
    assert!(rust.contains("items.push("), "the list of objects is pushed one item at a time");
}
