//! `inline c { }`, `inline python { }`, `inline node { }`, `inline java
//! { }`: code of
//! another language, written in a `.zeno` file as that language writes
//! it (docs/inline.md, decisions chapter 61).
//!
//! ```zeno
//! import c
//!
//! let bits = inline c {
//!     int twice(int x) { return 2 * x; }
//! }
//! print(bits.twice(21))
//! ```
//!
//! A block gives one value. For C it is a library, as `c.library`
//! gives, whose functions are the ones the block writes out. For Python
//! and JavaScript it is a module, as `python.module` and `node.module`
//! give. For Java it is a class, as `java.type` gives, that holds what
//! the block writes (`java_source`). Nothing new runs a block: each goes through the bridge its
//! language already has (`bridge_c.rs`, `bridge.rs`), which is why a
//! block needs that language's `import`.
//!
//! The lexer reads a block (`Lexer::inline_block`), the parser makes it
//! the value of a `let`, the checker types it (`Checker::inline`), and
//! this file is what `zeno run` does when it gets there. `zeno build`
//! writes a block of C into the program's C (`emit_c::c_libraries`).

use std::sync::Mutex;

use crate::bridge::{self, Lang};
use crate::error::Error;
use crate::token::Span;
use crate::value::*;

/// The languages a block can be written in: the word after `inline`,
/// which is also the module the file imports, and what the language is
/// called in a message.
pub const LANGUAGES: &[(&str, &str)] = &[("c", "C"), ("python", "Python"), ("node", "JavaScript"), ("java", "Java")];

/// What to say of a word after `inline` that is no language of a block.
pub fn unknown(language: &str) -> String {
    let why = match language {
        "asm" | "assembly" | "s" => {
            " Assembly is written inside an `inline c` block, as the C compiler takes it (`__asm__`): \
             the C function around it is what says what the routine takes and gives"
        }
        "cpp" | "cxx" | "cc" => {
            " C++ has no block: a built program is one file of C. Functions of C++ marked `extern \"C\"`, \
             built into a library, are used with `c.library`"
        }
        "js" | "javascript" | "ts" | "typescript" => " JavaScript is `inline node`",
        "py" | "python3" => " Python is `inline python`",
        "rust" | "go" | "csharp" | "ruby" | "php" | "lua" => {
            " The libraries of this language are used through its `import`, or through `import c`"
        }
        // A block of Blood is a module, which `modules.rs` has read and
        // taken out of the program where it may be one.
        "blood" => {
            return "an `inline blood` block is a module, so it is the value of a `let` with no type, at the top of a file that says \
                    `import blood`, as in `let words = inline blood {`"
                .to_string();
        }
        _ => "",
    };
    format!("there is no `inline {language}`. A block is `inline c`, `inline python`, `inline node`, `inline java` or `inline blood`.{why}")
}

/// The files of the program that was last read, by their numbers
/// (`Span::file`): what a block is told its file is. A program is read
/// on one thread and run on another, so this is not kept by thread.
static FILES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// File `number` of the program is at `path` (`modules::Loader::file`).
pub fn file_is(number: usize, path: &str) {
    if let Ok(mut files) = FILES.lock() {
        files.truncate(number);
        files.push(path.to_string());
    }
}

/// The file a place is in, and its line there.
pub fn place(span: Span) -> (String, usize) {
    let file = FILES.lock().ok().and_then(|files| files.get(span.file()).cloned()).unwrap_or_else(|| "program.zeno".to_string());
    (file, span.line % crate::token::LINES_A_FILE)
}

/// The block of C at `span`, for the C bridge: its text, and where its
/// first line is.
pub fn c_block(text: &str, span: Span) -> crate::bridge_c::Block {
    let (file, line) = place(span);
    crate::bridge_c::Block { text: text.to_string(), file, line: line + 1 }
}

/// What a block gives, when `zeno run` gets to it.
///
/// A block that cannot be started is a mistake in the program, as a
/// misspelt word of Zeno is, and not something for a `try`: the program
/// stops, with what the other language said (decision 61.6).
#[cold]
#[inline(never)]
pub fn run(language: &str, text: &str, span: Span) -> Result<Value, Control> {
    let started = match language {
        "c" => crate::bridge_c::block(&c_block(text, span), span),
        "python" => python(text, span),
        "node" => node(text, span),
        "java" => java(text, span),
        _ => return fatal(unknown(language), span),
    };
    match started {
        Err(Control::Raise(Value::Error(error), _)) => {
            let said = match language {
                // What C says already begins with what could not be done.
                "c" => error.message.clone(),
                _ => {
                    let name = LANGUAGES.iter().find(|(word, _)| *word == language).map_or(language, |(_, name)| name);
                    // An error of the other language is an `Error` whose
                    // message begins with the name it has there.
                    let kind = if error.kind == "Error" { String::new() } else { format!("{}: ", error.kind) };
                    format!("this `inline {language}` block could not be started. {name} said: {kind}{}", error.message)
                }
            };
            Err(Control::Fatal(Error::new(said, span)))
        }
        other => other,
    }
}

/// A value of the other language, to ask more of.
fn foreign(value: &Value, span: Span) -> Result<std::rc::Rc<bridge::Foreign>, Control> {
    match value {
        Value::Foreign(foreign) => Ok(foreign.clone()),
        other => fatal(format!("an `inline` block was given {}, where a value of the other language was expected", other.type_name()), span),
    }
}

/// The file a block is in, with its whole path, for the other
/// language's own messages.
fn path_of(file: &str) -> String {
    let path = std::path::Path::new(file);
    let whole = std::fs::canonicalize(path).map(crate::bridge_c::plain).unwrap_or_else(|_| path.to_path_buf());
    whole.to_string_lossy().into_owned()
}

/// `inline python { }`: a module of Python made from the block's text.
/// It is compiled as part of the `.zeno` file, at the lines it is
/// written on, so that an error of Python names that file and line.
fn python(text: &str, span: Span) -> Result<Value, Control> {
    let (file, line) = place(span);
    let path = path_of(&file);
    let builtins = foreign(&bridge::module(Lang::Python, "builtins", span)?, span)?;
    let types = foreign(&bridge::module(Lang::Python, "types", span)?, span)?;
    let make = foreign(&bridge::field(&types, "ModuleType", span)?, span)?;
    let module = bridge::call(&make, &[Value::str(format!("inline_python_{line}"))], &[], span)?;
    let made = foreign(&module, span)?;
    bridge::set_field(&made, "__file__", &Value::str(&path), span)?;
    let compile = foreign(&bridge::field(&builtins, "compile", span)?, span)?;
    let source = format!("{}{text}", "\n".repeat(line));
    let code = bridge::call(&compile, &[Value::str(source), Value::str(&path), Value::str("exec")], &[], span)?;
    let exec = foreign(&bridge::field(&builtins, "exec", span)?, span)?;
    let names = bridge::field(&made, "__dict__", span)?;
    bridge::call(&exec, &[code, names], &[], span)?;
    Ok(module)
}

/// `inline node { }`: a module of JavaScript made from the block's
/// text, as Node makes one from a file: what the block puts in
/// `exports` (or `module.exports`) is what the block gives, and
/// `require` finds packages from the program's folder.
fn node(text: &str, span: Span) -> Result<Value, Control> {
    let (file, line) = place(span);
    let path = path_of(&file);
    let folder = std::path::Path::new(&path).parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_else(|| ".".to_string());
    let class = foreign(&bridge::module(Lang::Node, "module", span)?, span)?;
    let module = foreign(&bridge::new(&class, &[Value::str(&path)], span)?, span)?;
    bridge::set_field(&module, "filename", &Value::str(&path), span)?;
    let paths = foreign(&bridge::field(&class, "_nodeModulePaths", span)?, span)?;
    let found = bridge::call(&paths, &[Value::str(&folder)], &[], span)?;
    bridge::set_field(&module, "paths", &found, span)?;
    let compile = foreign(&bridge::field(&module, "_compile", span)?, span)?;
    let source = format!("{}{text}", "\n".repeat(line));
    bridge::call(&compile, &[Value::str(source), Value::str(&path)], &[], span)?;
    bridge::field(&module, "exports", span)
}

/// The blocks of Java compiled so far, which numbers the class of the
/// next.
static JAVA_BLOCKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `inline java { }`: a class of Java made from the block's text
/// (`java_source`), compiled by the Java that `import java` starts.
fn java(text: &str, span: Span) -> Result<Value, Control> {
    let (file, line) = place(span);
    let number = JAVA_BLOCKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let name = format!("ZenoInline{number}");
    let source = java_source(text, &name, line);
    bridge::compile(Lang::Java, &name, &source, &file, span)
}

/// The source of Java a block is: its `import` lines, then a class
/// named `name` around the rest, so that what the block writes at its
/// top (a method, a field, a class) is a member of that class.
///
/// Each of those is made `public static` where it does not say so, in
/// the words it begins with: a method is then called as a function is,
/// and a class is made without an object of the class around it, which
/// is how a block of C or Python is used (decision 61). Nothing moves to
/// another line, and the source begins with as many empty lines as come
/// before the block, so the compiler names the lines of the `.zeno` file.
pub fn java_source(text: &str, name: &str, line: usize) -> String {
    let toks = java_tokens(text);
    let mut inserts: Vec<(usize, String)> = Vec::new();
    // Past `package` and `import` lines, the class begins.
    let mut at = 0;
    while at < toks.len() && matches!(toks[at].1.as_str(), "import" | "package") {
        while at < toks.len() && toks[at].1 != ";" {
            at += 1;
        }
        at += 1;
    }
    let opened = toks.get(at).map_or(text.len(), |tok| tok.0);
    inserts.push((opened, format!("public class {name} {{ ")));
    let (mut depth, mut round, mut starts) = (0usize, 0usize, true);
    while at < toks.len() {
        let word = toks[at].1.as_str();
        if starts && depth == 0 && round == 0 && word != ";" {
            starts = false;
            // The words before what the member is: its modifiers, its
            // type and its name, with annotations passed over.
            let mut words = Vec::new();
            let mut j = at;
            while j < toks.len() && !matches!(toks[j].1.as_str(), "(" | "=" | "{" | ";") {
                if toks[j].1 == "@" {
                    j += 2;
                    if toks.get(j).is_some_and(|tok| tok.1 == "(") {
                        let mut inside = 0;
                        while j < toks.len() {
                            inside += match toks[j].1.as_str() {
                                "(" => 1,
                                ")" => -1,
                                _ => 0,
                            };
                            j += 1;
                            if inside == 0 {
                                break;
                            }
                        }
                    }
                    continue;
                }
                words.push(toks[j].1.as_str());
                j += 1;
            }
            let initializer = toks.get(j).is_some_and(|tok| tok.1 == "{") && words.iter().all(|word| *word == "static");
            let mut said = String::new();
            if !initializer && !words.iter().any(|word| matches!(*word, "public" | "private" | "protected")) {
                said.push_str("public ");
            }
            if !words.contains(&"static") {
                said.push_str("static ");
            }
            if !said.is_empty() {
                inserts.push((toks[at].0, said));
            }
        }
        match word {
            "{" => depth += 1,
            "}" => {
                depth = depth.saturating_sub(1);
                starts = depth == 0 && round == 0;
            }
            "(" => round += 1,
            ")" => round = round.saturating_sub(1),
            ";" => starts = depth == 0 && round == 0,
            _ => {}
        }
        at += 1;
    }
    let mut out = "\n".repeat(line);
    let mut from = 0;
    for (at, said) in inserts {
        out.push_str(&text[from..at]);
        out.push_str(&said);
        from = at;
    }
    out.push_str(&text[from..]);
    out.push_str("\n}\n");
    // The class of the block is named only when it is made, so a block
    // that has to name it (`zeno convert` of a `Main.x = x`) writes
    // `ZenoInlineSelf` (decisions 156.23).
    out.replace("ZenoInlineSelf", name)
}

/// The tokens of a text of Java that matter to `java_source`, each with
/// where it begins: words, and each mark alone. Comments, texts and
/// characters are passed over.
fn java_tokens(text: &str) -> Vec<(usize, String)> {
    let bytes = text.as_bytes();
    let mut toks = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let c = bytes[at];
        if c.is_ascii_whitespace() {
            at += 1;
        } else if text[at..].starts_with("//") {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
        } else if text[at..].starts_with("/*") {
            at = text[at + 2..].find("*/").map_or(bytes.len(), |end| at + 2 + end + 2);
        } else if text[at..].starts_with("\"\"\"") {
            at = text[at + 3..].find("\"\"\"").map_or(bytes.len(), |end| at + 3 + end + 3);
            toks.push((at, "\"\"".to_string()));
        } else if c == b'"' || c == b'\'' {
            let start = at;
            at += 1;
            while at < bytes.len() && bytes[at] != c && bytes[at] != b'\n' {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at += 1;
            toks.push((start, "\"\"".to_string()));
        } else if c == b'_' || c == b'$' || c.is_ascii_alphanumeric() || c >= 0x80 {
            let start = at;
            while at < bytes.len() && (bytes[at] == b'_' || bytes[at] == b'$' || bytes[at].is_ascii_alphanumeric() || bytes[at] >= 0x80) {
                at += 1;
            }
            toks.push((start, text[start..at].to_string()));
        } else {
            toks.push((at, (c as char).to_string()));
            at += 1;
        }
    }
    toks
}

#[cfg(test)]
mod tests {
    use super::java_source;

    #[test]
    fn a_block_of_java_is_a_class_with_its_lines_where_they_were() {
        let text = "import java.util.List;\n\nint twice(int x) { return 2 * x; }\nprivate static int count = 0;\nclass Point {\n    int x;\n    Point(int x) { this.x = x; }\n}\nstatic { count = 1; }\nint[] all = {1, 2};\n@Deprecated String said(String s) { return \"}\" + s; }\n";
        let source = java_source(text, "ZenoInline1", 2);
        assert_eq!(
            source,
            "\n\nimport java.util.List;\n\npublic class ZenoInline1 { public static int twice(int x) { return 2 * x; }\nprivate static int count = 0;\npublic static class Point {\n    int x;\n    Point(int x) { this.x = x; }\n}\nstatic { count = 1; }\npublic static int[] all = {1, 2};\npublic static @Deprecated String said(String s) { return \"}\" + s; }\n\n}\n"
        );
    }
}
