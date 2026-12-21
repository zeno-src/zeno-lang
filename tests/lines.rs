//! A text over several lines, between `"""` (decisions chapter 119): what
//! the checker says about one, where an error inside an `f"""` is told,
//! `zeno format` on one, texts joined before the program runs, long texts
//! in C and Java, and the converters writing one.
//!
//! These tests run the `zeno` that cargo built, in a folder of their own.
//! A build that needs a tool this machine does not have (a C compiler,
//! javac, Node, Python) is left out, and says so.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ZENO: &str = env!("CARGO_BIN_EXE_zeno");

/// A folder for one test, with this program in it as `main.zeno`.
fn folder(name: &str, source: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("zeno-lines-{}-{name}", std::process::id()));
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

/// What a built program printed and said, and whether it ended well.
fn ran(dir: &Path, name: &str) -> (bool, String) {
    let path = if cfg!(windows) { dir.join(format!("{name}.exe")) } else { dir.join(name) };
    let done = Command::new(path).current_dir(dir).output().expect("the program runs");
    (done.status.success(), format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
}

fn no_compiler(said: &str) -> bool {
    said.contains("no C compiler found") || said.contains("no clang found")
}

fn programs() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("lines");
    let mut found: Vec<(String, String)> = fs::read_dir(&dir)
        .expect("tests/lines")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|end| end == "zeno"))
        .map(|path| (path.file_stem().unwrap().to_string_lossy().into_owned(), fs::read_to_string(&path).unwrap()))
        .collect();
    found.sort();
    found
}

#[test]
fn a_name_is_written_on_one_line() {
    // 119.2: where a text names something, a text over lines is refused.
    for (source, said, line) in [
        ("test \"\"\"\n    a\n    \"\"\" {\n    assert true\n}\n", "the name of a test is written on one line, between `\"`", 1),
        (
            "const page: table[u8] from \"\"\"\n    page.html\n    \"\"\"\n",
            "the file of a table is written on one line, between `\"`, as in `from \"page.html\"`",
            1,
        ),
    ] {
        let dir = folder("names", source);
        let (ok, told) = zeno(&dir, &["check", "main.zeno"]);
        assert!(!ok && told.contains(said) && told.contains(&format!("main.zeno:{line}:")), "{told}");
    }
}

#[test]
fn a_mistake_inside_the_braces_of_an_f_string_over_lines_names_its_line() {
    // 119.4: the checker's words name the brace's line and column, and so
    // does a failure as the program runs, in every engine.
    for (inside, said) in [
        ("{nope}", "`nope` is not defined"),
        ("{count:zz}", "`zz` is not a format Zeno understands"),
        ("{count + \"a\"}", "`+`"),
    ] {
        let source = format!("let count = 3\nlet t = f\"\"\"\n    one\n      two {inside}\n    \"\"\"\nprint(t)\n");
        let dir = folder("checked", &source);
        let (ok, told) = zeno(&dir, &["check", "main.zeno"]);
        assert!(!ok && told.contains(said) && told.contains("main.zeno:4:11"), "{inside}: {told}");
    }
    let source = "let xs = [1, 2]\nlet t = f\"\"\"\n    one\n    {xs[0]} {xs[9]}\n    \"\"\"\nprint(t)\n";
    let dir = folder("running", source);
    for words in [&["run", "main.zeno"][..], &["run", "--vm", "main.zeno"]] {
        let (ok, told) = zeno(&dir, words);
        assert!(!ok && told.contains("IndexError") && told.contains("main.zeno:4:13"), "{words:?}: {told}");
    }
    for (words, name) in [(&["build", "-o", "c", "main.zeno"][..], "c"), (&["build", "--llvm", "-o", "ll", "main.zeno"], "ll")] {
        let (built, said) = zeno(&dir, words);
        if no_compiler(&said) {
            eprintln!("no compiler for {words:?}: left out");
            continue;
        }
        assert!(built, "{said}");
        let (ok, told) = ran(&dir, name);
        assert!(!ok && told.contains("IndexError") && told.contains("main.zeno:4:13"), "{words:?}: {told}");
    }
}

#[test]
fn zeno_format_moves_a_text_over_lines_and_never_changes_it() {
    // 119.7: what a program prints is the same; formatting twice is
    // formatting once; a text moved into a block and out moves with it.
    for (name, source) in programs() {
        let dir = folder(&format!("format-{name}"), &source);
        let (_, before) = zeno(&dir, &["run", "main.zeno"]);
        let (ok, said) = zeno(&dir, &["format", "main.zeno"]);
        assert!(ok, "{name}: {said}");
        let once = fs::read_to_string(dir.join("main.zeno")).unwrap();
        let (_, after) = zeno(&dir, &["run", "main.zeno"]);
        assert_eq!(before, after, "{name}");
        zeno(&dir, &["format", "main.zeno"]);
        assert_eq!(fs::read_to_string(dir.join("main.zeno")).unwrap(), once, "{name}: twice is once");
    }
    let flat = "let t = \"\"\"\n    one\n      two\n    \"\"\".upper()  # a note\nprint(t)\n";
    let deep = "if true {\n            let t = \"\"\"\n            one\n              two\n            \"\"\".upper()  # a note\n    print(t)\n}\n";
    let dir = folder("format-moved", deep);
    zeno(&dir, &["format", "main.zeno"]);
    assert_eq!(
        fs::read_to_string(dir.join("main.zeno")).unwrap(),
        "if true {\n    let t = \"\"\"\n    one\n      two\n    \"\"\".upper()  # a note\n    print(t)\n}\n",
        "moved out, never past the margin's first column"
    );
    let dir = folder("format-in", &format!("if true {{\n{flat}}}\n"));
    zeno(&dir, &["format", "main.zeno"]);
    assert_eq!(
        fs::read_to_string(dir.join("main.zeno")).unwrap(),
        "if true {\n    let t = \"\"\"\n        one\n          two\n        \"\"\".upper()  # a note\n    print(t)\n}\n"
    );
}

/// The built C of a program, by `zeno build --c-only` or the file the
/// build wrote beside the program.
fn c_of(dir: &Path, words: &[&str]) -> Option<String> {
    let (ok, said) = zeno(dir, words);
    if no_compiler(&said) {
        return None;
    }
    assert!(ok, "{said}");
    fs::read_to_string(dir.join("b.c")).ok()
}

#[test]
fn texts_known_before_running_are_one_text_in_the_program() {
    // 119.5: a chain of 2 to 12 texts takes no more text room than one
    // text, in a build with no collector, and prints the same.
    for count in 2..=12 {
        let pieces: Vec<String> = (0..count).map(|n| format!("\"line {n}\\n\"")).collect();
        let joined = format!("import memory\nconst HEAD = \"head\\n\"\nlet t = HEAD + {}\nprint(t)\nprint(memory.text_most())\n", pieces.join(" + "));
        let whole: String = (0..count).map(|n| format!("line {n}\\n")).collect();
        let one = format!("import memory\nlet t = \"head\\n{whole}\"\nprint(t)\nprint(memory.text_most())\n");
        let mut printed = Vec::new();
        for (name, source) in [("joined", &joined), ("one", &one)] {
            let dir = folder(&format!("join-{count}-{name}"), source);
            let (built, said) = zeno(&dir, &["build", "--no-collector", "-o", "b", "main.zeno"]);
            if no_compiler(&said) {
                eprintln!("no C compiler: left out");
                return;
            }
            assert!(built, "{said}");
            printed.push(ran(&dir, "b").1);
        }
        assert_eq!(printed[0], printed[1], "{count} texts");
    }
    // At most 65,535 bytes are joined; a longer join is left to the
    // running program, which makes the same text.
    for (left, joins) in [(32_767, true), (32_768, false)] {
        let source = format!(
            "const A = \"{}\"\nconst B = \"{}\"\nlet t = A + B\nprint(len(t), t[0], t[len(t) - 1])\n",
            "a".repeat(left),
            "b".repeat(32_768)
        );
        let dir = folder(&format!("bound-{left}"), &source);
        let (_, printed) = zeno(&dir, &["run", "main.zeno"]);
        assert_eq!(printed, format!("{} a b\n", left + 32_768));
        let Some(c) = c_of(&dir, &["build", "-o", "b", "main.zeno"]) else { return };
        let joined = c.lines().any(|line| line.trim_start().starts_with("z_t = zeno_join("));
        assert_eq!(!joined, joins, "{left}");
        assert_eq!(ran(&dir, "b").1, printed);
    }
}

#[test]
fn a_long_text_is_written_so_that_c_and_java_take_it() {
    // 119.9: C99 asks a compiler to take a literal of 4,095 bytes; javac
    // takes a constant of 65,534. Longer ones are written another way.
    for (size, array) in [(4_095, false), (4_096, true)] {
        let source = format!("let t = \"{}\"\nprint(len(t))\n", "ab".repeat(size / 2) + if size % 2 == 1 { "c" } else { "" });
        let dir = folder(&format!("c-{size}"), &source);
        let Some(c) = c_of(&dir, &["build", "-o", "b", "main.zeno"]) else { return };
        assert_eq!(c.contains("zeno_long_text_0"), array, "{size}");
        assert_eq!(ran(&dir, "b").1, format!("{size}\n"));
        let strict = Command::new("cc").args(["-std=c99", "-pedantic-errors", "-D_DEFAULT_SOURCE", "-fsyntax-only", "b.c"]).current_dir(&dir).output();
        if let Ok(strict) = strict {
            assert!(strict.status.success(), "{size}: {}", String::from_utf8_lossy(&strict.stderr));
        }
    }
    for size in [65_534, 65_535] {
        let source = format!("let t = \"{}\"\nprint(len(t))\nprint(len(t + \"!\"))\n", "ab".repeat(size / 2) + if size % 2 == 1 { "c" } else { "" });
        let dir = folder(&format!("java-{size}"), &source);
        let (ok, said) = zeno(&dir, &["build", "--target", "java", "main.zeno", "-o", "Main.java"]);
        assert!(ok, "{said}");
        let java = fs::read_to_string(dir.join("Main.java")).unwrap();
        assert_eq!(java.contains("LONG_0"), size > 65_534, "{size}");
        let Ok(compiled) = Command::new("javac").args(["-d", ".", "Main.java"]).current_dir(&dir).output() else {
            eprintln!("no javac: left out");
            return;
        };
        assert!(compiled.status.success(), "{size}: {}", String::from_utf8_lossy(&compiled.stderr));
        let run = Command::new("java").args(["-cp", ".", "ZenoProgram"]).current_dir(&dir).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout), format!("{size}\n{}\n", size + 1));
    }
}

#[test]
fn the_converters_write_a_text_over_lines_as_one() {
    // AV4: Python's `"""`, a JavaScript template over lines, C's texts side
    // by side each ending a line, and Java's text block.
    let page = "Commands\n  help   this page\nend\n";
    // Each prints the text and a line end.
    for (file, source) in [
        ("page.py", "page = \"\"\"Commands\n  help   this page\nend\"\"\"\nprint(page)\n"),
        ("page.js", "const page = `Commands\n  help   this page\nend`;\nconsole.log(page);\n"),
        ("Page.java", "public class Page {\n    public static void main(String[] args) {\n        String page = \"\"\"\n            Commands\n              help   this page\n            end\"\"\";\n        System.out.println(page);\n    }\n}\n"),
    ] {
        let dir = folder(&format!("convert-{file}"), "");
        fs::write(dir.join(file), source).unwrap();
        let (ok, said) = zeno(&dir, &["convert", "--to", "out.zeno", file]);
        assert!(ok, "{file}: {said}");
        let written = fs::read_to_string(dir.join("out.zeno")).unwrap();
        assert!(written.contains("\"\"\"\n") && !written.contains("inline"), "{file}: {written}");
        let (ran, printed) = zeno(&dir, &["run", "out.zeno"]);
        assert!(ran && printed == page, "{file}: {printed}");
    }
    let dir = folder("convert-c", "");
    fs::write(dir.join("page.c"), "const char *page = \"Commands\\n\"\n                   \"  help   this page\\n\"\n                   \"end\\n\";\n").unwrap();
    let (ok, said) = zeno(&dir, &["convert", "--to", "out.zeno", "page.c"]);
    assert!(ok, "{said}");
    let written = fs::read_to_string(dir.join("out.zeno")).unwrap();
    assert!(written.contains("let page = \"\"\"\n    Commands\n      help   this page\n    end\n\n    \"\"\""), "{written}");
}
