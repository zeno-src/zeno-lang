//! `zeno convert program.py`: a file of another language, written again
//! as Zeno (docs/convert.md, decisions chapter 62).
//!
//! The one promise is that what is written is never silently wrong. A
//! file is cut into pieces, the statements that begin at its left
//! margin, and each piece ends in one of three states:
//!
//! - **Zeno**: lines of Zeno that mean what the piece meant.
//! - **Zeno with a note**: the same, with a `# convert:` comment where
//!   Zeno does something a reader of the other language would not
//!   expect.
//! - **Kept**: the piece as it was written, in an `inline` block that
//!   the lines of Zeno call (docs/inline.md). So what is written always
//!   runs, and the work left is to make the block smaller.
//!
//! This file is the command and the report. Reading Python is
//! `convert_python.rs`, and writing Zeno from it `convert_python_write.rs`;
//! reading C is `convert_c.rs`, and writing Zeno from it
//! `convert_c_write.rs` and `convert_c_lines.rs`; reading JavaScript and
//! TypeScript is `convert_js.rs`, and writing Zeno from it
//! `convert_js_write.rs` and `convert_js_lines.rs`.

use std::path::Path;
use std::process::ExitCode;

/// A place where Zeno does otherwise than the other language, said in
/// the file once and counted in the report every time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Note {
    /// A value that `print` or an f-string shows Zeno's way.
    Shown,
    /// A float that is shown: a very large or a very small one is
    /// written otherwise.
    Exponent,
    /// The message of an error that Zeno raised itself.
    ErrorWords,
    /// An `except` that catches a kind of error that Zeno raises in
    /// places where Python raises none.
    Catches,
    /// `upper` and `lower` know a to z only.
    Letters,
    /// `math.round` and a half.
    Half,
    /// A variable that began as a whole number and holds a float later.
    FloatStart,
    /// C: a whole number stored in a smaller type is checked, not cut.
    Narrow,
    /// C: the last line written in parts gets a line end.
    LastLine,
    /// C: `argv[0]` is the name of the file, not the path it was run by.
    ProgramName,
    /// JavaScript: an array, an object or a `Map` that `console.log`
    /// shows, which Zeno shows its own way.
    JsShown,
    /// JavaScript: a number that is shown, and a very large or a very
    /// small one is written otherwise.
    JsNumber,
    /// JavaScript: `toUpperCase` and `toLowerCase` know a to z only.
    JsLetters,
    /// JavaScript: `toFixed` and a number exactly halfway.
    JsFixed,
    /// JavaScript: a `catch` that catches the errors Zeno raises where
    /// JavaScript raises none.
    JsCatches,
    /// Java: a `double` that is shown, and a very large or a very small
    /// one is written otherwise.
    JavaDouble,
    /// Java: a list that is shown, with its texts and letters in quotes.
    JavaShown,
    /// Java: the tests and changes of letters know a to z only.
    JavaLetters,
    /// Java: `%f` and a number exactly halfway.
    JavaFixed,
    /// Java: the last line written in parts gets a line end.
    JavaLastLine,
    /// JavaScript: a division by a number that may be 0 stops the program
    /// where JavaScript gives Infinity or NaN (audit convert-js-java-18).
    JsDivide,
    /// Java: the same for a division of doubles.
    JavaDivide,
    /// JavaScript: a `%` whose answer may be a negative zero, which
    /// `console.log` shows as -0 (audit convert-js-java-17).
    JsNegativeZero,
    /// C: `putchar` or `%c` of a byte past 127, which C writes and Zeno
    /// cannot write as one byte (audit convert-py-c-15).
    CByte,
    /// C: `log`, `sqrt` and the like out of their range, and a division
    /// of doubles by zero, stop the program where C gives inf or NaN.
    CFloatStops,
    /// Python: a whole number past 2**53 beside a float is made a float
    /// first, so two that differ can be called equal (audit
    /// convert-py-c-22).
    PyIntFloat,
}

impl Note {
    /// Every note, in the order of the enum.
    pub const ALL: [Note; 26] = [
        Note::Shown,
        Note::Exponent,
        Note::ErrorWords,
        Note::Catches,
        Note::Letters,
        Note::Half,
        Note::FloatStart,
        Note::Narrow,
        Note::LastLine,
        Note::ProgramName,
        Note::JsShown,
        Note::JsNumber,
        Note::JsLetters,
        Note::JsFixed,
        Note::JsCatches,
        Note::JavaDouble,
        Note::JavaShown,
        Note::JavaLetters,
        Note::JavaFixed,
        Note::JavaLastLine,
        Note::JsDivide,
        Note::JavaDivide,
        Note::JsNegativeZero,
        Note::CByte,
        Note::CFloatStops,
        Note::PyIntFloat,
    ];

    /// What the `# convert:` comment says, one line of it an item.
    pub fn lines(self, name: &str) -> Vec<String> {
        match self {
            Note::Shown => vec![
                "convert: Zeno shows a value its own way: `true`, `false` and `none` in small".to_string(),
                "letters, a text inside a list, a dict or an object in double quotes, and a".to_string(),
                "dict between `[` and `]`.".to_string(),
            ],
            Note::Exponent => vec![
                "convert: a float is shown as Python shows it, but for a very large or a very".to_string(),
                "small one: Python's 1e+16 is 1e16 here, and its 1e-07 is 1e-7. Python's nan is".to_string(),
                "NaN here.".to_string(),
            ],
            Note::ErrorWords => vec![
                "convert: the message of an error is in Zeno's words where Zeno raised the".to_string(),
                "error itself. An error that came out of the Python that was kept has its".to_string(),
                "kind in front of its message, and a `KeyError` shows its key without quotes.".to_string(),
            ],
            Note::Catches => vec![
                "convert: this `except` also catches the errors that Zeno raises where Python".to_string(),
                "raises none: a whole number past 64 bits (`OverflowError`), an item at a".to_string(),
                "place below zero that a variable holds (`IndexError`), a whole number raised".to_string(),
                "to a power below zero (`ValueError`).".to_string(),
            ],
            Note::Letters => vec![
                "convert: `upper` and `lower` change a to z only. Python changes every letter".to_string(),
                "that has a capital.".to_string(),
            ],
            Note::Half => vec![
                "convert: `math.round` takes a half away from zero: 2.5 to 3. Python's `round`".to_string(),
                "takes a half to the even number: 2.5 to 2.".to_string(),
            ],
            Note::FloatStart => vec![
                format!("convert: `{name}` is a float from its first value, since it holds a float"),
                "later. In Python it is a whole number until then, and is printed as one.".to_string(),
            ],
            Note::Narrow => vec![
                "convert: a whole number stored in a `char`, a `short` or an `int` that it does".to_string(),
                "not fit stops the program with `OverflowError` here, where C would keep the bits".to_string(),
                "that fit.".to_string(),
            ],
            Note::LastLine => vec![
                "convert: what the program writes in parts of lines waits in `line_so_far` until".to_string(),
                "its line ends. A last line the C left without its end is given one.".to_string(),
            ],
            Note::ProgramName => vec![
                format!("convert: `argv[0]` is \"{name}\", the name of the C file without `.c`, where C"),
                "gives the path the program was started by. The words after it are the ones the".to_string(),
                "program is given.".to_string(),
            ],
            Note::JsShown => vec![
                "convert: Zeno shows an array, an object or a `Map` its own way: `[1, 2]` where".to_string(),
                "`console.log` shows `[ 1, 2 ]`, a text inside it in double quotes, and a `Map`".to_string(),
                "between `[` and `]`. `undefined` and `null` are shown as `none`, and `Infinity`".to_string(),
                "as `inf`.".to_string(),
            ],
            Note::JsNumber => vec![
                "convert: a number is shown as JavaScript shows it, but for a very large or a very".to_string(),
                "small one: JavaScript's 1e+21 is 1e21 here, its 0.000001 is 1e-6, and a whole".to_string(),
                "number from 1e15 up is written with `.0`.".to_string(),
            ],
            Note::JsLetters => vec![
                "convert: `upper` and `lower` change a to z only. JavaScript changes every letter".to_string(),
                "that has a capital.".to_string(),
            ],
            Note::JsDivide => vec![
                "convert: a division by zero stops the program with a ZeroDivisionError, where".to_string(),
                "JavaScript gives Infinity or NaN and goes on.".to_string(),
            ],
            Note::JsNegativeZero => vec![
                "convert: a whole number has no negative zero, so `-3 % 3` is shown as 0 here".to_string(),
                "where `console.log` shows -0.".to_string(),
            ],
            Note::CByte => vec![
                "convert: a byte past 127 written by `putchar` or `%c` stops the program with a".to_string(),
                "ValueError: C writes the byte, and Zeno writes letters, not bytes.".to_string(),
            ],
            Note::CFloatStops => vec![
                "convert: `log` or `sqrt` out of its range, and a division of doubles by zero, stop".to_string(),
                "the program with an error, where C gives inf or NaN and goes on.".to_string(),
            ],
            Note::PyIntFloat => vec![
                "convert: a whole number past 2**53 compared with a float is made a float first,".to_string(),
                "so two numbers that differ in the last places can be called equal.".to_string(),
            ],
            Note::JavaDivide => vec![
                "convert: a division of doubles by zero stops the program with a".to_string(),
                "ZeroDivisionError, where Java gives Infinity or NaN and goes on.".to_string(),
            ],
            Note::JsFixed => vec![
                "convert: a number exactly halfway between two is rounded to the even one here,".to_string(),
                "where `toFixed` rounds it up: (0.125).toFixed(2) is 0.13 there and 0.12 here.".to_string(),
            ],
            Note::JsCatches => vec![
                "convert: this `except` catches the errors Zeno raises where JavaScript raises".to_string(),
                "none and goes on: an item past the end of an array or a text, a key that is not".to_string(),
                "in a `Map`, a number divided by zero.".to_string(),
            ],
            Note::JavaDouble => vec![
                "convert: a `double` is shown as Java shows it, but for a very large or a very".to_string(),
                "small one: Java's 1.0E7 is 10000000.0 here, and its 1.0E-4 is 0.0001.".to_string(),
            ],
            Note::JavaShown => vec![
                "convert: Zeno shows a list its own way: a text or a letter inside it is in".to_string(),
                "double quotes, where Java shows `[a, b]` without them.".to_string(),
            ],
            Note::JavaLetters => vec![
                "convert: the tests and changes of letters know a to z only. Java's know every".to_string(),
                "letter of Unicode.".to_string(),
            ],
            Note::JavaFixed => vec![
                "convert: a number whose decimal text ends in 5 at the place cut off can be".to_string(),
                "rounded otherwise here: Java's `%.2f` rounds that text up, and Zeno rounds the".to_string(),
                "number itself, to the even one when it is exactly halfway: 1.005 is 1.01 there".to_string(),
                "and 1.00 here, 0.125 is 0.13 there and 0.12 here.".to_string(),
            ],
            Note::JavaLastLine => vec![
                "convert: what the program writes in parts of lines waits in `line_so_far` until".to_string(),
                "its line ends. A last line the Java left without its end is given one.".to_string(),
            ],
        }
    }

    /// The note in the few words the report lists it by.
    pub fn title(self) -> &'static str {
        match self {
            Note::Shown => "a value is shown as Zeno shows it",
            Note::Exponent => "a float is shown, and a very large or very small one is written otherwise",
            Note::ErrorWords => "the message of an error is Zeno's own",
            Note::Catches => "an `except` also catches errors that only Zeno raises",
            Note::Letters => "`upper` and `lower` change a to z only",
            Note::Half => "`math.round` takes a half away from zero",
            Note::FloatStart => "a variable is a float from its first value",
            Note::Narrow => "a number that does not fit a smaller type stops the program",
            Note::LastLine => "the last line written in parts is ended",
            Note::ProgramName => "`argv[0]` is the name of the file",
            Note::JsShown => "an array, an object, a `Map`, `undefined` or `Infinity` is shown as Zeno shows it",
            Note::JsNumber => "a number is shown, and a very large or very small one is written otherwise",
            Note::JsLetters => "`upper` and `lower` change a to z only",
            Note::JsFixed => "a number halfway is rounded to the even one",
            Note::JsCatches => "a `catch` also catches errors that only Zeno raises",
            Note::JavaDouble => "a `double` is shown, and a very large or very small one is written otherwise",
            Note::JavaShown => "a list is shown as Zeno shows it",
            Note::JavaLetters => "the tests and changes of letters know a to z only",
            Note::JavaFixed => "a number whose text ends in 5 may be rounded otherwise",
            Note::JavaLastLine => "the last line written in parts is ended",
            Note::JsDivide => "a division by zero stops the program",
            Note::JavaDivide => "a division of doubles by zero stops the program",
            Note::JsNegativeZero => "a `%` whose answer is a negative zero is shown as 0",
            Note::CByte => "a byte past 127 written as a letter stops the program",
            Note::CFloatStops => "`log`, `sqrt` or a division by zero stops the program",
            Note::PyIntFloat => "a whole number past 2**53 beside a float is made a float",
        }
    }
}

/// A piece that was kept as it was written.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptPiece {
    /// The line the piece begins on.
    pub line: usize,
    /// What it is: `def load`, `class Meter`, or the first words of it.
    pub what: String,
    /// The line the reason is on.
    pub at: usize,
    pub why: String,
}

/// What was done with a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// How many pieces the file has: the statements at its left margin.
    pub pieces: usize,
    /// Every place a note applies, by the line of the source.
    pub noted: Vec<(Note, usize)>,
    pub kept: Vec<KeptPiece>,
    /// Why the whole file was kept as one block, if it was.
    pub whole: Option<String>,
    /// Things the kept pieces do that a block does otherwise.
    pub warnings: Vec<String>,
    /// The language the file was in: `Python`, `C`.
    pub language: &'static str,
}

pub struct Converted {
    pub zeno: String,
    pub report: Report,
}

impl Report {
    /// The report as `zeno convert` prints it.
    pub fn text(&self, from: &str, to: &str) -> String {
        let mut out = format!("Wrote {to} from {from}.\n");
        let language = if self.language.is_empty() { "Python" } else { self.language };
        let block = match language {
            "JavaScript" | "TypeScript" => "node".to_string(),
            other => other.to_ascii_lowercase(),
        };
        if let Some(why) = &self.whole {
            out.push_str(&format!("  The whole file is kept as {language}, in one `inline {block}` block: {why}.\n"));
            // What may stop the block is said here too (audit
            // convert-js-java-11).
            for warning in &self.warnings {
                out.push_str(&format!("\n  {warning}\n"));
            }
            return out;
        }
        let kept = self.kept.len();
        let zeno = self.pieces.saturating_sub(kept);
        let noted_lines: std::collections::BTreeSet<usize> = self.noted.iter().map(|(_, line)| *line).collect();
        let pieces = if self.pieces == 1 { "1 piece".to_string() } else { format!("{} pieces", self.pieces) };
        out.push_str(&format!("  {pieces}: {zeno} written as Zeno, {kept} kept as {language}.\n"));
        if !self.noted.is_empty() {
            let places = if noted_lines.len() == 1 { "1 line".to_string() } else { format!("{} lines", noted_lines.len()) };
            out.push_str(&format!("\n  Where Zeno does otherwise than {language} ({places}; each kind has a `# convert:` comment at its first):\n"));
            let mut kinds: Vec<Note> = self.noted.iter().map(|(note, _)| *note).collect();
            kinds.sort();
            kinds.dedup();
            for kind in kinds {
                let lines: Vec<String> = self.noted.iter().filter(|(note, _)| *note == kind).map(|(_, line)| line.to_string()).collect();
                let word = if lines.len() == 1 { "line" } else { "lines" };
                out.push_str(&format!("    {}: {word} {}\n", kind.title(), lines.join(", ")));
            }
        }
        if !self.kept.is_empty() {
            out.push_str(&format!("\n  Kept as {language}, in the `inline {block}` block:\n"));
            for piece in &self.kept {
                let at = if piece.at == piece.line { String::new() } else { format!(" (line {})", piece.at) };
                out.push_str(&format!("    line {}, {}: {}{at}\n", piece.line, piece.what, piece.why));
            }
        }
        for warning in &self.warnings {
            out.push_str(&format!("\n  Take care: {warning}\n"));
        }
        out
    }
}

/// A text as Zeno writes one, between the quotes asked for. A control
/// character is written by its number, `\x1B` (118.11). `None` if it
/// holds a zero, which no text of Zeno holds (98.1).
pub fn zeno_text(value: &str, quote: char) -> Option<String> {
    let mut out = String::new();
    out.push(quote);
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            '\0' => return None,
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(quote);
    Some(out)
}

/// Where the margin of a text over several lines goes, in what a
/// converter writes: each line of such a text begins with it, and
/// `margins` puts the margin there once the lines are joined (119, AV4).
pub const MARGIN: char = '\u{1}';

/// A text written on one line by `zeno_text`, `"..."` or `f"..."`, as a
/// text over several lines between `"""` (119, AV4), when the source
/// had one over several lines and it can be written so: it holds a line
/// end, no `\r`, and no line of it ends in a space, which is not text
/// at a line's end. `None` otherwise, and it stays on one line.
pub fn long_text(code: &str) -> Option<String> {
    let (front, body) = match code.strip_prefix("f\"") {
        Some(body) => ("f\"\"\"", body),
        None => ("\"\"\"", code.strip_prefix('"')?),
    };
    let body = body.strip_suffix('"')?;
    let mut lines = vec![String::new()];
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                'n' => lines.push(String::new()),
                'r' => return None,
                other => {
                    let line = lines.last_mut()?;
                    line.push('\\');
                    line.push(other);
                }
            },
            // Three quotes in a row are written `\"""`; `zeno_text`
            // writes every quote of a `"` text with its backslash.
            c => lines.last_mut()?.push(c),
        }
    }
    if lines.len() < 2 || lines.iter().any(|line| line.ends_with([' ', '\t'])) {
        return None;
    }
    let mut out = format!("{front}\n");
    for line in &lines {
        if !line.is_empty() {
            out.push(MARGIN);
        }
        out.push_str(line);
        out.push('\n');
    }
    out.push(MARGIN);
    out.push_str("\"\"\"");
    Some(out)
}

/// The Zeno a converter wrote, with `raises` added to each function that
/// `zeno build` says can raise a kind it does not say: a converted program
/// that throws ran with `zeno run` and was refused by `zeno build` (audit
/// convert-js-java-23, convert-py-c-9). A function is found from the line
/// the checker names, by its first line above it.
pub fn with_raises(zeno: &str) -> String {
    let mut lines: Vec<String> = zeno.lines().map(str::to_string).collect();
    for _ in 0..32 {
        let text = format!("{}\n", lines.join("\n"));
        let loaded = crate::modules::load("converted.zeno", text, &|_| None);
        let Ok(program) = loaded.program else { break };
        let rules = crate::checker::Rules { strict: true, ..Default::default() };
        let (_, errors, _) = crate::checker::checked(program, rules);
        let mut changed = false;
        for error in &errors {
            let Some((name, kind)) = says_raises(&error.message) else { continue };
            let at = error.span.line.saturating_sub(1).min(lines.len().saturating_sub(1));
            let head = format!("function {name}(");
            let Some(first) = (0..=at).rev().find(|k| lines[*k].trim_start().starts_with(&head)) else { continue };
            let line = &lines[first];
            let Some(open) = line.rfind(" {") else { continue };
            let (sig, rest) = line.split_at(open);
            let sig = match sig.find(" raises ") {
                Some(_) if sig.split(" raises ").nth(1).is_some_and(|said| said.split(", ").any(|one| one == kind)) => continue,
                Some(_) => format!("{sig}, {kind}"),
                None => format!("{sig} raises {kind}"),
            };
            lines[first] = format!("{sig}{rest}");
            changed = true;
        }
        if !changed {
            break;
        }
    }
    let mut out = lines.join("\n");
    if zeno.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// The function and the kind in "`f` can raise ValueError here but does
/// not say so".
fn says_raises(message: &str) -> Option<(&str, &str)> {
    let rest = message.strip_prefix('`')?;
    let (name, rest) = rest.split_once("` can raise ")?;
    let (kind, _) = rest.split_once(" here but does not say so")?;
    Some((name, kind))
}

/// The margin of each text over several lines, put in: one step further
/// in than the line where the text opens.
pub fn margins(joined: &str) -> String {
    if !joined.contains(MARGIN) {
        return joined.to_string();
    }
    let mut out = String::new();
    let mut margin = String::new();
    for line in joined.split_inclusive('\n') {
        match line.strip_prefix(MARGIN) {
            Some(rest) => {
                out.push_str(&margin);
                out.push_str(rest);
            }
            None if line.trim().is_empty() => out.push_str(line),
            None => {
                margin = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect::<String>() + "    ";
                out.push_str(line);
            }
        }
    }
    out
}

fn usage() {
    eprintln!("zeno: `convert` needs a file of Python, C, JavaScript, TypeScript or Java, e.g. `zeno convert report.py`");
    eprintln!("      It writes `report.zeno` beside it, and says what it did with each piece.");
    eprintln!("        --to <file.zeno>   write this file in place of that one");
    eprintln!("        --replace          write the file though it is there already");
}

/// `zeno convert file.py [--to out.zeno] [--replace]`.
pub fn command(args: &[String]) -> ExitCode {
    let mut file = None;
    let mut to = None;
    let mut replace = false;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--replace" => replace = true,
            "--to" => match words.next() {
                Some(path) => to = Some(path.clone()),
                None => {
                    eprintln!("zeno: `--to` needs the file to write, e.g. `--to report.zeno`");
                    return ExitCode::FAILURE;
                }
            },
            option if option.starts_with("--") => {
                eprintln!("zeno: `convert` has no option `{option}`");
                usage();
                return ExitCode::FAILURE;
            }
            path if file.is_none() => file = Some(path.to_string()),
            path => {
                eprintln!("zeno: `convert` takes one file at a time, and `{path}` is a second");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(file) = file else {
        usage();
        return ExitCode::FAILURE;
    };
    let path = Path::new(&file);
    let kind = path.extension().and_then(|kind| kind.to_str()).unwrap_or("");
    if !matches!(kind, "py" | "c" | "js" | "ts" | "java") {
        let hint = match kind {
            "h" => " A header has no program in it: convert the `.c` file that includes it",
            "mjs" | "cjs" => " Give the file a name that ends in `.js`",
            "mts" | "cts" | "tsx" | "jsx" => " A file of JSX, or a module of TypeScript of another kind, is not read; give a plain `.ts` or `.js`",
            "zeno" => " This file is Zeno already",
            _ => "",
        };
        eprintln!("zeno: `convert` reads a file of Python, C, JavaScript, TypeScript or Java, whose name ends in `.py`, `.c`, `.js`, `.ts` or `.java`, and `{file}` is not one.{hint}");
        return ExitCode::FAILURE;
    }
    let source = match std::fs::read_to_string(path) {
        // A byte order mark at the start is not part of the program: a
        // kept block with it would not start (audit convert-py-c-32).
        Ok(source) => source.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(source),
        Err(error) => {
            eprintln!("zeno: cannot read `{file}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let to = to.unwrap_or_else(|| path.with_extension("zeno").to_string_lossy().into_owned());
    if Path::new(&to).exists() && !replace {
        eprintln!("zeno: `{to}` is there already, and `convert` does not write over a file unasked.");
        eprintln!("      Give another name with `--to`, or say `--replace`.");
        return ExitCode::FAILURE;
    }
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| file.clone());
    let converted = match kind {
        "c" => crate::convert_c_write::convert(&source, &name),
        "js" | "ts" => crate::convert_js_write::convert(&source, &name, kind == "ts"),
        "java" => crate::convert_java_write::convert(&source, &name),
        _ => crate::convert_python_write::convert(&source, &name),
    };
    if let Err(error) = std::fs::write(&to, &converted.zeno) {
        eprintln!("zeno: cannot write `{to}`: {error}");
        return ExitCode::FAILURE;
    }
    print!("{}", converted.report.text(&file, &to));
    println!();
    if kind == "c" {
        println!("  Run it with `zeno run {to}`. It prints what the C program prints,");
    } else if kind == "js" || kind == "ts" {
        println!("  Run it with `zeno run {to}`. It prints what `node {file}` prints,");
    } else if kind == "java" {
        println!("  Run it with `zeno run {to}`. It prints what `java {file}` prints,");
    } else {
        println!("  Run it with `zeno run {to}`. It prints what `python3 {file}` prints,");
    }
    println!("  but for the notes above.");
    ExitCode::SUCCESS
}
