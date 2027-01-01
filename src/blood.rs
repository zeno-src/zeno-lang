//! Blood in a program of Zeno (docs/blood.md, decisions chapter 170).
//!
//! Blood (blood-lang.org) is a language with its own compiler, and its
//! files mean what that compiler says they mean. So Zeno never reads
//! Blood itself: it hands each file to Blood's compiler, held to one
//! version, and builds a bridge between the two.
//!
//! - `zeno run app.blood`, and `check`, `test` and `build`, are Blood's
//!   own commands on that file (`command`).
//! - `import top3`, in a file that says `import blood`, reads
//!   `top3.blood`, and `let words = inline blood { }` is a file of Blood
//!   written in the `.zeno` file. For each, Zeno asks Blood's compiler
//!   what the file declares, and writes a module of Zeno with a function
//!   for each function, a class for each struct and an enum for each
//!   enum (`module`). `modules.rs` joins that module as it joins any
//!   file. To the checker, the interpreter, the VM and `zeno build` it
//!   is a module that calls a library of C (`c.library`).
//! - That library is Blood's too: a file of Blood with a C function for
//!   each call, which `library` builds when the program first needs it.
//! - Blood that says `needs { zeno.App }` calls functions of the `.zeno`
//!   file that imports it (`Asked`). Such a call runs Blood on a thread
//!   of its own, which waits while Zeno answers.
//!
//! What is made is kept in the folder for what can be made again
//! (`registry::cache`), under a number worked out from everything it was
//! made from.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::ast;
use crate::blood_write::{self, Decl, Fields, Form, Function, Given, Mode, Param, Ty, Variant, APP, APP_ERROR};
use crate::json::Json;

/// The version of Blood that Zeno speaks to. Blood changes with every
/// release, so "compatible" means with this one (decision 170.2).
pub const VERSION: &str = "0.0.30";

/// How the name of a library that Blood builds ends, among the words
/// `c.library` is given. Only a module written here has one.
const LIBRARY: &str = ".blood-library";

// ------------------------------------------------------------ The compiler

/// Blood's compiler: the program, and whether it has to be told the
/// version, because it is another one that can start it.
#[derive(Clone)]
struct Compiler {
    program: String,
    told: bool,
}

impl Compiler {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        if self.told {
            command.env("BLOOD_TOOLCHAIN", VERSION);
        }
        command
    }

    /// Run it in `folder`, quietly: whether it did, and what it printed.
    fn ask(&self, folder: &Path, words: &[&str]) -> Result<(bool, String, String), String> {
        let output = self
            .command()
            .args(words)
            .current_dir(folder)
            .stdin(Stdio::null())
            .output()
            .map_err(|err| format!("Blood's compiler `{}` could not be started: {err}", self.program))?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Ok((output.status.success(), text(&output.stdout), text(&output.stderr)))
    }
}

/// What `blood --version` says: `blood 0.0.30 (#b47e811c, ...)`.
fn version_of(compiler: &Compiler) -> Option<String> {
    let output = compiler.command().arg("--version").stdin(Stdio::null()).output().ok().filter(|output| output.status.success())?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    said.strip_prefix("blood ")?.split_whitespace().next().map(str::to_string)
}

/// Blood's compiler, of the version Zeno speaks to. `ZENO_BLOOD` names
/// one; then the one on the path, and the ones Blood's installer puts in
/// a folder of the user's own.
fn compiler() -> Result<Compiler, String> {
    static FOUND: Mutex<Option<Result<Compiler, String>>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap_or_else(|held| held.into_inner());
    if let Some(known) = &*found {
        return known.clone();
    }
    let answer = find_compiler();
    *found = Some(answer.clone());
    answer
}

fn find_compiler() -> Result<Compiler, String> {
    if cfg!(target_arch = "wasm32") {
        return Err("Blood is compiled by its own compiler, and a page has none".to_string());
    }
    let file = if cfg!(windows) { "blood.exe" } else { "blood" };
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let mut programs = Vec::new();
    if let Some(named) = set("ZENO_BLOOD") {
        programs.push(named.to_string_lossy().into_owned());
    } else {
        programs.push("blood".to_string());
        if let Some(home) = set(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
            programs.push(home.join(format!(".blood/toolchains/v{VERSION}")).join(file).to_string_lossy().into_owned());
            programs.push(home.join(".blood/bin").join(file).to_string_lossy().into_owned());
        }
        if let Some(local) = set("LOCALAPPDATA").filter(|_| cfg!(windows)) {
            programs.push(local.join("Programs/Blood/bin").join(file).to_string_lossy().into_owned());
        }
    }
    let mut other = None;
    for program in programs {
        let compiler = Compiler { program, told: false };
        match version_of(&compiler) {
            Some(version) if version == VERSION => return Ok(compiler),
            // Another version can start the one Zeno needs, where Blood
            // has it: it never fetches one without being asked.
            Some(version) => {
                let told = Compiler { told: true, ..compiler };
                if version_of(&told).is_some_and(|version| version == VERSION) {
                    return Ok(told);
                }
                other.get_or_insert(version);
            }
            None => {}
        }
    }
    Err(match other {
        Some(version) => format!(
            "this Zeno speaks to Blood {VERSION}, and the Blood on this computer is {version}. Blood changes with each \
             release, so Zeno holds to one. `blood toolchain install {VERSION}` puts it beside the other, and `ZENO_BLOOD` can name its `blood`"
        ),
        None => format!(
            "there is no Blood on this computer. A file of Blood is compiled by Blood's own compiler, version {VERSION}, \
             from blood-lang.org. Zeno looked for `blood` on the path and in `~/.blood`, and `ZENO_BLOOD` can name it"
        ),
    })
}

// --------------------------------------------------------- Folders and files

fn cache() -> PathBuf {
    crate::registry::cache().unwrap_or_else(|_| std::env::temp_dir().join("zeno-cache"))
}

/// A number worked out from `parts`, which names what is made from them.
fn number_of(parts: &[&[u8]]) -> u64 {
    let mut number: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in (part.len() as u64).to_le_bytes().iter().chain(part.iter()) {
            number = (number ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    number
}

/// The folder of the package of Blood that the file at `path` is in: the
/// nearest `package.blood` above it, and the `workspace.blood` above
/// that. `None` for a file that is in no package.
fn package_of(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let path = path.canonicalize().map(crate::bridge_c::plain).ok()?;
    let package = path.ancestors().skip(1).find(|folder| folder.join("package.blood").is_file())?.to_path_buf();
    let workspace = package.ancestors().find(|folder| folder.join("workspace.blood").is_file()).unwrap_or(&package).to_path_buf();
    Some((package, workspace))
}

/// The namespaces a file of Blood opens, each with the line it does on.
fn namespaces(source: &str) -> Vec<(String, usize)> {
    source
        .lines()
        .enumerate()
        .filter_map(|(at, line)| {
            let name = line.trim_start().strip_prefix("namespace ")?;
            let name: String = name.trim().chars().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '.')).collect();
            (!name.is_empty()).then_some((name, at))
        })
        .collect()
}

/// The name of the program in a file of Blood: the `main` it declares,
/// with the namespace that is open there.
fn entry(source: &str) -> Option<String> {
    let at = source.lines().position(|line| {
        let mut words = line.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|word| !word.is_empty());
        let first = words.next();
        let first = if matches!(first, Some("pub" | "priv")) { words.next() } else { first };
        first == Some("fn") && words.next() == Some("main") && !line.trim_start().starts_with("//")
    })?;
    let space = namespaces(source).into_iter().filter(|(_, line)| *line <= at).next_back();
    Some(space.map_or("main".to_string(), |(name, _)| format!("{name}.main")))
}

// ------------------------------------------------------------- The commands

/// What the command line asked of a file of Blood.
struct Asks<'a> {
    command: &'a str,
    path: &'a str,
    /// The program's own words, after the file of a `run`.
    arguments: &'a [String],
    /// `-o`, of a `build`.
    output: Option<&'a str>,
    /// `--only`, of a `test`.
    only: Option<&'a str>,
    release: bool,
    /// Nothing is done after it.
    last: bool,
}

/// Whether `path` names a file of Blood.
pub fn is_blood(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".blood")
}

/// The command line, when it names a file of Blood: the command is
/// Blood's then, and this is its exit code. `None` when it names none,
/// and every word is Zeno's, as before. `words` begins with the command,
/// and `arguments` are the words after the file of a `run`.
pub fn asked(words: &[String], arguments: &[String]) -> Option<Result<u8, String>> {
    let (command, rest) = words.split_first()?;
    let (mut files, mut output, mut only, mut release, mut other) = (Vec::new(), None, None, false, None);
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        match word.as_str() {
            "-o" => output = rest.next(),
            "--only" => only = rest.next(),
            "--release" => release = true,
            // Blood is always as strict as it is.
            "--strict" => {}
            word if word.starts_with('-') => other = other.or(Some(word)),
            _ => files.push(word),
        }
    }
    let first = files.iter().find(|file| is_blood(file))?;
    if !matches!(command.as_str(), "run" | "check" | "test" | "build") {
        return Some(Err(format!(
            "`{first}` is a file of Blood, which Blood's own compiler reads and Zeno does not. \
             `zeno run`, `check`, `test` and `build` take one"
        )));
    }
    if let Some(option) = other {
        return Some(Err(format!(
            "`{option}` says how Zeno does its own part, and `{first}` is a file of Blood, which Blood's own compiler \
             {command}s. With one, `build` takes `-o` and `--release`, and `test` takes `--only`"
        )));
    }
    if let Some(file) = files.iter().find(|file| !is_blood(file)) {
        return Some(Err(format!("`{first}` is a file of Blood and `{file}` is not. Test them in two commands")));
    }
    // Every file is tried, so that one run says everything.
    let mut code = 0;
    for path in &files {
        let asks = Asks { command, path, arguments, output: output.map(String::as_str), only: only.map(String::as_str), release, last: files.len() == 1 };
        match self::command(&asks) {
            Ok(0) => {}
            Ok(ended) => code = ended,
            Err(why) => return Some(Err(why)),
        }
    }
    Some(Ok(code))
}

/// `zeno run app.blood`, `check`, `test`, `build`: Blood's own command
/// of that name, whose output and exit code are the command's. Blood is
/// not read by Zeno here at all, which is why a file that is right for
/// Blood is right here, with what it means unchanged (decision 170.3).
fn command(asks: &Asks) -> Result<u8, String> {
    let source = std::fs::read_to_string(asks.path).map_err(|err| format!("cannot read `{}`: {err}", asks.path))?;
    let blood = compiler()?;
    let package = package_of(Path::new(asks.path));
    let code = |mut command: Command| -> Result<u8, String> {
        // The program takes this one's place where it can, so that what
        // stops `zeno` stops it.
        #[cfg(unix)]
        if asks.last {
            use std::os::unix::process::CommandExt;
            let why = command.exec();
            return Err(format!("`{}` could not be started: {why}", command.get_program().to_string_lossy()));
        }
        let status = command.status().map_err(|err| format!("`{}` could not be started: {err}", command.get_program().to_string_lossy()))?;
        Ok(ended(status))
    };

    if asks.command == "run" && package.is_none() {
        // Blood runs one file by itself, in the folder this is run in.
        let mut command = blood.command();
        command.arg("run").arg(asks.path);
        if !asks.arguments.is_empty() {
            command.arg("--").args(asks.arguments);
        }
        return code(command);
    }
    // `zeno test shop/package.blood` is the whole package: every file of
    // it, and the program its manifest names.
    let whole = Path::new(asks.path).file_name().is_some_and(|name| name == "package.blood");
    let entry = || match whole {
        true => field_of(&source, "entry").ok_or_else(|| {
            format!("`{}` names no `entry`, which is where a program of Blood starts. It is a package for others to use", asks.path)
        }),
        false => entry(&source).ok_or_else(|| format!("`{}` has no `fn main`, which is where a program of Blood starts", asks.path)),
    };
    // The other commands want a package. A file in none is put in one of
    // its own, which asks for nothing, as `blood run` takes such a file.
    let (folder, file) = match &package {
        Some((package, _)) => {
            let path = Path::new(asks.path).canonicalize().map(crate::bridge_c::plain).map_err(|err| format!("cannot read `{}`: {err}", asks.path))?;
            (package.clone(), path.strip_prefix(package).unwrap_or(&path).to_string_lossy().into_owned())
        }
        None => {
            let name = Path::new(asks.path).file_name().map_or("main.blood".to_string(), |name| name.to_string_lossy().into_owned());
            let whole = Path::new(asks.path).canonicalize().unwrap_or_else(|_| PathBuf::from(asks.path));
            let folder = cache().join(format!("blood-file-{:016x}", number_of(&[whole.to_string_lossy().as_bytes()])));
            let wrote = std::fs::create_dir_all(&folder)
                .and_then(|_| std::fs::write(folder.join("package.blood"), "Package { name: \"one_file\" }\n"))
                .and_then(|_| std::fs::write(folder.join(&name), &source));
            wrote.map_err(|err| format!("cannot write in `{}`: {err}", folder.display()))?;
            (folder, name)
        }
    };
    let mut command = blood.command();
    command.current_dir(&folder);
    match asks.command {
        "check" | "test" if whole => {
            // With no folder named, Blood takes every package of the
            // workspace.
            command.arg(asks.command).arg(".");
            match asks.only {
                Some(only) => command.arg("-k").arg(only),
                None => &mut command,
            }
        }
        "check" => command.arg("check").arg(&file),
        "test" => {
            command.arg("test").arg(&file);
            match asks.only {
                Some(only) => command.arg("-k").arg(only),
                None => &mut command,
            }
        }
        "build" => {
            let entry = entry()?;
            let here = std::env::current_dir().map_err(|err| err.to_string())?;
            let stem = Path::new(asks.path).file_stem().map_or("main".to_string(), |stem| stem.to_string_lossy().into_owned());
            let mut output = here.join(asks.output.unwrap_or(&stem));
            if cfg!(windows) && output.extension().is_none() {
                output.set_extension("exe");
            }
            command.arg("build").arg(entry);
            if asks.release {
                command.arg("--release");
            }
            command.arg("-o").arg(output)
        }
        _ => {
            // A program of a package is built, and run from here: run by
            // Blood it would start in the package's folder, and not find
            // the files its arguments name.
            let entry = entry()?;
            let kept = cache().join(format!("blood-program-{:016x}", number_of(&[folder.to_string_lossy().as_bytes(), entry.as_bytes()])));
            std::fs::create_dir_all(&kept).map_err(|err| format!("cannot write in `{}`: {err}", kept.display()))?;
            let program = kept.join(if cfg!(windows) { "program.exe" } else { "program" });
            let (done, said, wrong) = blood.ask(&folder, &["build", "--dev", &entry, "-o", &program.to_string_lossy()])?;
            if !done {
                eprint!("{said}{wrong}");
                return Ok(1);
            }
            command = Command::new(program);
            command.args(asks.arguments)
        }
    };
    code(command)
}

/// The exit code of a program that ended, as a shell gives it.
fn ended(status: std::process::ExitStatus) -> u8 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128u8.wrapping_add(signal as u8);
        }
    }
    status.code().map_or(1, |code| code as u8)
}

// --------------------------------------------------------- Reading a first line

/// The words and marks of a piece of Blood that is all declaration: a
/// name with its dots is one word. Comments and texts are passed over.
fn words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c == '/' && chars.get(at + 1) == Some(&'/') {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
        } else if c == '\n' {
            out.push("\n".to_string());
            at += 1;
        } else if c.is_whitespace() {
            at += 1;
        } else if c.is_alphanumeric() || c == '_' {
            let start = at;
            while at < chars.len() && (chars[at].is_alphanumeric() || chars[at] == '_' || (chars[at] == '.' && chars.get(at + 1).is_some_and(|next| next.is_alphabetic() || *next == '_'))) {
                at += 1;
            }
            out.push(chars[start..at].iter().collect());
        } else if c == '"' {
            let start = at;
            at += 1;
            while at < chars.len() && chars[at] != '"' {
                at += if chars[at] == '\\' { 2 } else { 1 };
            }
            at += 1;
            out.push(chars[start..at.min(chars.len())].iter().collect());
        } else if c == '\'' && (chars.get(at + 1) == Some(&'\\') || chars.get(at + 2) == Some(&'\'')) {
            // `','`: one letter, which may be a mark.
            let start = at;
            at += if chars[at + 1] == '\\' { 3 } else { 2 };
            while at < chars.len() && chars[at] != '\'' {
                at += 1;
            }
            at += 1;
            out.push(chars[start..at.min(chars.len())].iter().collect());
        } else if c == '-' && chars.get(at + 1) == Some(&'>') {
            out.push("->".to_string());
            at += 2;
        } else {
            out.push(c.to_string());
            at += 1;
        }
    }
    out
}

struct Reader {
    words: Vec<String>,
    at: usize,
}

impl Reader {
    fn new(text: &str) -> Reader {
        Reader { words: words(text), at: 0 }
    }

    fn lines(&mut self) {
        while self.words.get(self.at).is_some_and(|word| word == "\n") {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> &str {
        self.lines();
        self.words.get(self.at).map_or("", String::as_str)
    }

    fn next(&mut self) -> String {
        self.lines();
        let word = self.words.get(self.at).cloned().unwrap_or_default();
        self.at += 1;
        word
    }

    fn eat(&mut self, word: &str) -> bool {
        let is = self.peek() == word;
        if is {
            self.at += 1;
        }
        is
    }

    fn want(&mut self, word: &str) -> Result<(), String> {
        match self.eat(word) {
            true => Ok(()),
            false => Err(format!("`{}` where `{word}` was expected", self.peek())),
        }
    }

    /// Pass over what is in brackets, from the one that opens them.
    fn brackets(&mut self) {
        let mut depth = 0;
        while self.at < self.words.len() {
            match self.next().as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return;
            }
        }
    }

    /// `@derive(Copy, Eq)`, `@repr(C)`, `@inline`.
    fn attributes(&mut self) -> Vec<String> {
        let mut found = Vec::new();
        while self.eat("@") {
            found.push(self.next());
            if self.words.get(self.at).is_some_and(|word| word == "(") {
                self.brackets();
            }
        }
        found
    }

    /// Pass over a value (`= 1`, `= Vec.new()`), to the `,`, the end of
    /// the line or the bracket that closes what it is in.
    fn value(&mut self) {
        while self.at < self.words.len() {
            match self.words[self.at].as_str() {
                "," | "\n" | "}" | ")" => return,
                "(" | "[" | "{" => self.brackets(),
                _ => self.at += 1,
            }
        }
    }

    /// A type. The names of structs and enums are left as they are
    /// written, to be found by `Bridge::found`.
    fn ty(&mut self) -> Result<Ty, String> {
        let ty = self.one_type()?;
        if self.peek() == "->" {
            return Err("a function".to_string());
        }
        Ok(ty)
    }

    fn one_type(&mut self) -> Result<Ty, String> {
        if self.eat("view") {
            return self.one_type();
        }
        if self.eat("(") {
            let mut types = Vec::new();
            while !self.eat(")") {
                types.push(self.ty()?);
                if !self.eat(",") {
                    self.want(")")?;
                    break;
                }
            }
            return Ok(match types.len() {
                0 => Ty::Unit,
                1 => types.remove(0),
                _ => Ty::Tuple(types),
            });
        }
        if self.eat("[") {
            let item = self.ty()?;
            if self.eat(";") {
                return Err("an array of a fixed length".to_string());
            }
            self.want("]")?;
            return Ok(Ty::List(Form::Slice, Box::new(item)));
        }
        if self.eat("|") {
            return Err("a function".to_string());
        }
        let name = self.next();
        if !name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') {
            return Err(format!("`{name}`, which is no type Zeno knows"));
        }
        if name == "fn" || name == "dyn" {
            return Err("a function".to_string());
        }
        let mut given = Vec::new();
        if self.eat("<") {
            while !self.eat(">") {
                given.push(self.ty()?);
                if !self.eat(",") {
                    self.want(">")?;
                    break;
                }
            }
        }
        let mut given = given.into_iter().map(Box::new);
        let mut next = || given.next().ok_or_else(|| format!("`{name}` with no type in it"));
        Ok(match name.as_str() {
            "bool" => Ty::Bool,
            "u8" => Ty::Int(false, 8),
            "u16" => Ty::Int(false, 16),
            "u32" => Ty::Int(false, 32),
            "u64" => Ty::Int(false, 64),
            "i8" => Ty::Int(true, 8),
            "i16" => Ty::Int(true, 16),
            "i32" => Ty::Int(true, 32),
            "i64" => Ty::Int(true, 64),
            "f32" => Ty::F32,
            "f64" => Ty::F64,
            "str" => Ty::Str,
            "Vec" | "std.Vec" => Ty::List(Form::Vec, next()?),
            "Set" | "std.Set" => Ty::List(Form::Set, next()?),
            "std.bytes.Bytes" => Ty::List(Form::Bytes, Box::new(Ty::Int(false, 8))),
            "Option" | "std.Option" => Ty::Option(next()?),
            "Box" | "std.Box" | "std.mem.Box" => Ty::Boxed(next()?),
            "Map" | "std.Map" => Ty::Map("Map", next()?, next()?),
            "std.OrderedMap" => Ty::Map("std.OrderedMap", next()?, next()?),
            _ if given.next().is_some() => return Err(format!("`{name}<...>`, a generic type")),
            _ => Ty::Named(name),
        })
    }
}

/// Read `pub fn top3.report(v: Vec<Entry>, n: u64) -> str fails { E }`.
/// The reason, if the function is one that cannot be called from Zeno.
fn function(full: &str, line: &str) -> Result<Function, String> {
    let mut r = Reader::new(line);
    r.attributes();
    while matches!(r.peek(), "pub" | "priv" | "extern") {
        r.next();
    }
    r.want("fn")?;
    r.next();
    if r.peek() == "<" {
        return Err("it is generic, and what is built is built for types that are known. A function of Blood that calls it with its types can be used".to_string());
    }
    r.want("(")?;
    let mut params = Vec::new();
    while !r.eat(")") {
        r.attributes();
        let mode = match r.peek() {
            "mut" => Mode::Mut,
            "move" => Mode::Move,
            _ => Mode::Read,
        };
        if mode != Mode::Read {
            r.next();
        }
        let name = r.next();
        r.want(":")?;
        let ty = r.ty().map_err(|why| format!("its `{name}` is {why}, which does not go across"))?;
        if r.eat("=") {
            r.value();
        }
        params.push(Param { name, mode, ty });
        if !r.eat(",") {
            r.want(")")?;
            break;
        }
    }
    let (mut gives, mut result) = (Ty::Unit, None);
    if r.eat("->") {
        if matches!(r.peek(), "Result" | "std.Result") {
            r.next();
            r.want("<")?;
            gives = r.ty().map_err(|why| format!("it gives {why}, which does not go across"))?;
            r.want(",")?;
            let Ok(Ty::Named(error)) = r.ty() else {
                return Err("the error in the `Result` it gives is no struct or enum".to_string());
            };
            result = Some(error);
            r.want(">")?;
        } else {
            gives = r.ty().map_err(|why| format!("it gives {why}, which does not go across"))?;
        }
    }
    let (mut needs, mut fails) = (Vec::new(), Vec::new());
    loop {
        match r.peek() {
            "from" => {
                r.next();
                match r.peek() == "{" {
                    true => r.brackets(),
                    false => drop(r.next()),
                }
            }
            word @ ("needs" | "fails") => {
                let list = if word == "needs" { &mut needs } else { &mut fails };
                r.next();
                r.want("{").map_err(|_| "what it fails with is a type each caller fills in".to_string())?;
                while !r.eat("}") {
                    list.push(r.next());
                    if r.peek() == "<" {
                        return Err(format!("`{}` has types in `< >`", list.last().map_or("", String::as_str)));
                    }
                    if r.at > r.words.len() {
                        return Err("its first line does not end".to_string());
                    }
                    r.eat(",");
                }
            }
            // `requires` and `ensures` are Blood's to check.
            _ => break,
        }
    }
    Ok(Function { full: full.to_string(), constant: false, params, gives, result, needs, fails, provides: Vec::new() })
}

/// Read what `blood show` prints for a struct, an enum or a type.
fn declaration(text: &str) -> Result<Decl, String> {
    let mut r = Reader::new(text);
    if r.eat("namespace") {
        r.next();
        r.eat(";");
    }
    r.attributes();
    while matches!(r.peek(), "pub" | "priv") {
        r.next();
        r.attributes();
    }
    let word = r.next();
    if word == "linear" {
        return Err("`linear`: Blood counts its uses, and Zeno does not".to_string());
    }
    let name = r.next();
    if r.peek() == "<" {
        return Err("generic".to_string());
    }
    match word.as_str() {
        "struct" => {
            if r.peek() == "(" {
                return Err("a struct with no names for its fields".to_string());
            }
            r.want("{")?;
            Ok(Decl::Struct(fields(&mut r)?))
        }
        "enum" => {
            r.want("{")?;
            let mut variants = Vec::new();
            while !r.eat("}") {
                r.attributes();
                let name = r.next();
                if name.is_empty() {
                    return Err("an enum that does not end".to_string());
                }
                let fields = match r.peek() {
                    "{" => {
                        r.next();
                        let fields = fields(&mut r)?;
                        if fields.is_empty() { Fields::None } else { Fields::Names(fields) }
                    }
                    "(" => {
                        r.next();
                        let mut types = Vec::new();
                        while !r.eat(")") {
                            types.push(r.ty()?);
                            if !r.eat(",") {
                                r.want(")")?;
                                break;
                            }
                        }
                        Fields::Places(types)
                    }
                    _ => Fields::None,
                };
                if r.eat("=") {
                    r.value();
                }
                variants.push(Variant { name, fields });
                r.eat(",");
            }
            Ok(Decl::Enum(variants))
        }
        "type" => {
            r.want("=")?;
            let base = r.ty()?;
            Ok(Decl::Refined(base, r.peek() == "where"))
        }
        _ => Err(format!("`{name}`, a {word}")),
    }
}

/// The fields of a struct or of a case of an enum, past their `{`.
fn fields(r: &mut Reader) -> Result<Vec<(String, Ty)>, String> {
    let mut out = Vec::new();
    while !r.eat("}") {
        r.attributes();
        if r.peek() == "priv" {
            return Err("a struct with a private field, which only its own file can make".to_string());
        }
        r.eat("pub");
        let name = r.next();
        if name.is_empty() {
            return Err("a struct that does not end".to_string());
        }
        r.want(":")?;
        let ty = r.ty().map_err(|why| format!("a struct whose `{name}` is {why}"))?;
        if r.eat("=") || r.peek() == "where" {
            r.value();
        }
        out.push((name, ty));
        r.eat(",");
    }
    Ok(out)
}

// ----------------------------------------------------------- A module of Zeno

/// A file of Blood that a file of Zeno uses.
pub struct Source<'a> {
    /// The file that is named in a message: `top3.blood`, or the `.zeno`
    /// file that a block is written in.
    pub path: &'a str,
    /// Its text: the whole `.blood` file, or the block alone.
    pub text: &'a str,
    /// For a block: the line of the `.zeno` file that opens it.
    pub block: Option<usize>,
}

/// What is wrong with a file of Blood, as its compiler says it, and where:
/// line 0 is no line of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

impl Problem {
    fn whole(message: impl Into<String>) -> Vec<Problem> {
        vec![Problem { line: 0, col: 1, message: message.into() }]
    }
}

/// The module of Zeno made for a file of Blood.
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    pub source: String,
    /// For each line of `source`: the line of the file of Blood it is for,
    /// and whether it raises an error, which is then shown there.
    places: Vec<(usize, bool)>,
}

impl Module {
    /// The words of the module, each at the line of Blood that it is for.
    /// An error is shown at the name of the function of Blood that gave
    /// it, and every other word is past the end of that line: no two
    /// words are at one place, because the checker knows a word by where
    /// it is.
    pub fn tokens(&self, number: usize) -> Result<Vec<crate::token::Token>, Vec<crate::error::Error>> {
        let mut tokens = crate::lexer::lex_in(&self.source, number)?;
        let base = number * crate::token::LINES_A_FILE;
        let mut raised: BTreeMap<usize, usize> = BTreeMap::new();
        let mut others: BTreeMap<usize, usize> = BTreeMap::new();
        for token in &mut tokens {
            let (line, raises) = self.places.get(token.span.line.saturating_sub(base + 1)).copied().unwrap_or((1, false));
            let next = raised.entry(line).or_insert(1);
            let col = match raises && *next < 12 && matches!(token.kind, crate::token::TokenKind::Raise) {
                true => next,
                false => others.entry(line).or_insert(crate::packed::PAST_ANY_LINE),
            };
            token.span = crate::token::Span { line: base + line, col: *col };
            *col += 1;
        }
        Ok(tokens)
    }
}

/// What a module made here leaves out, with why: a function of Blood that
/// Zeno cannot call. It is said where a program names one.
static LEFT_OUT: Mutex<BTreeMap<(String, String), String>> = Mutex::new(BTreeMap::new());

/// Why `name` of the file of Blood that is the module `module` cannot be
/// used, if it is there and cannot.
pub fn why_not(module: &str, name: &str) -> Option<String> {
    LEFT_OUT.lock().ok()?.get(&(module.to_string(), name.to_string())).cloned()
}

/// The module `c`, as a module made here names it. A program may have a
/// variable called `c`, and the two would meet once the files are
/// joined, so this is a name that no program can write.
pub const C: &str = "zeno..c";

pub const NO_TARGET: &str = "a program built for another language cannot use Blood: its code is built into a library of the computer's \
     own. `zeno run` takes it, and so does `zeno build`, which writes C";
pub const NO_PAGE: &str = "a page cannot use Blood: its code is built into a library of a computer's own, and a page has none";
pub const NO_FIRMWARE: &str = "a program built for firmware, with no collector or with `memory owned` cannot use Blood: Blood's library \
     brings threads and a heap of its own. Blood builds for a chip by itself, as C can call, and `import c` takes what it builds";
pub const NO_LLVM: &str = "`zeno build --llvm` does not take Blood yet. `zeno build` without `--llvm` writes C, and takes it";

/// The mistake of a program that uses Blood and is asked to be what it
/// cannot be with it: `why`, at the line that imports the first of it.
pub fn refused(program: &ast::Program, why: &str) -> Option<crate::error::Error> {
    program.modules.iter().find_map(|file| file.blood).map(|span| crate::error::Error::new(why, span))
}

/// Make the `c` of a module made here `C`.
pub fn own_c(program: &mut ast::Program) {
    for statement in &mut program.statements {
        match &mut statement.kind {
            ast::StmtKind::Import { module, .. } if module.len() == 1 && module[0] == "c" => module[0] = C.to_string(),
            ast::StmtKind::Let { value, .. } => {
                let ast::ExprKind::Call { callee, .. } = &mut value.kind else { continue };
                let ast::ExprKind::Field { object, .. } = &mut callee.kind else { continue };
                if matches!(&object.kind, ast::ExprKind::Name(name) if name == "c") {
                    object.kind = ast::ExprKind::Name(C.to_string());
                }
            }
            _ => {}
        }
    }
}

/// The functions of the program that a file of Blood calls: the names in
/// `zeno.App.scale(...)`.
pub fn called(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for word in words(text) {
        let Some(name) = word.strip_prefix("zeno.App.") else { continue };
        if name != "Live" && !name.contains('.') && !names.iter().any(|known| known == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// A function of Zeno as Blood is told of it, or why it cannot be.
pub fn given(function: &ast::Function) -> Result<Given, String> {
    let name = &function.name;
    if !function.type_params.is_empty() {
        return Err(format!("`{name}` is generic, and Blood is told of one function with the types it has"));
    }
    if function.task {
        return Err(format!("`{name}` is a task, which gives its work to a loop of Zeno's"));
    }
    let mut params = Vec::new();
    for param in &function.params {
        let Some(ty) = &param.ty else {
            return Err(format!("`{}` of `{name}` has no type. Blood calls `{name}`, so give it one, as in `{}: int`", param.name, param.name));
        };
        params.push((param.name.clone(), of_zeno(ty, Form::Slice).map_err(|why| format!("`{}` of `{name}` is {why}", param.name))?));
    }
    let gives = match &function.return_type {
        Some(ty) => of_zeno(ty, Form::Vec).map_err(|why| format!("what `{name}` gives is {why}"))?,
        None => Ty::Unit,
    };
    Ok(Given { name: name.clone(), params, gives, raises: !function.raises.is_empty() })
}

/// The type of Blood for one of Zeno.
fn of_zeno(ty: &ast::Type, form: Form) -> Result<Ty, String> {
    const TAKEN: &str = "of a type that Blood is not given. Numbers, `bool`, `str`, and lists, dicts and `or none` of those are";
    match ty {
        ast::Type::Named { name, args, .. } => Ok(match (name.as_str(), &args[..]) {
            ("int", []) => blood_write::I64,
            ("float", []) => Ty::F64,
            ("list", [item]) => Ty::List(form, Box::new(of_zeno(item, Form::Vec)?)),
            ("dict", [key, held]) => Ty::Map("Map", Box::new(of_zeno(key, form)?), Box::new(of_zeno(held, Form::Vec)?)),
            (name, []) => match Reader::new(name).one_type() {
                Ok(ty @ (Ty::Bool | Ty::Int(..) | Ty::F32 | Ty::Str)) => ty,
                _ => return Err(TAKEN.to_string()),
            },
            _ => return Err(TAKEN.to_string()),
        }),
        ast::Type::Optional(inner) => Ok(Ty::Option(Box::new(of_zeno(inner, Form::Vec)?))),
        _ => Err(TAKEN.to_string()),
    }
}

/// Where the bridge of one module is made.
struct Place {
    /// The folder of the package, where Blood's compiler is run.
    root: PathBuf,
    /// The folder its files of Blood are in.
    bridge: PathBuf,
    /// The user's file, from `root`.
    file: String,
    /// It is a package of the user's, and not one made for the file.
    package: bool,
}

/// The module of Zeno for a file of Blood, as `module` in the program.
/// What is made is kept, so a file that has not changed is not asked
/// about again.
pub fn module(module: &str, source: &Source, given: &[Given]) -> Result<Module, Vec<Problem>> {
    let blood = compiler().map_err(Problem::whole)?;
    let package = match source.block {
        Some(_) => None,
        None => package_of(Path::new(source.path)),
    };
    let files = match &package {
        Some((_, workspace)) => files_under(workspace).map_err(Problem::whole)?,
        None => Vec::new(),
    };
    let mut parts: Vec<Vec<u8>> = vec![
        env!("CARGO_PKG_VERSION").as_bytes().to_vec(),
        include_str!("blood.rs").as_bytes().to_vec(),
        include_str!("blood_write.rs").as_bytes().to_vec(),
        blood_write::THREADS.as_bytes().to_vec(),
        module.as_bytes().to_vec(),
        source.path.as_bytes().to_vec(),
        format!("{:?}", source.block).into_bytes(),
        source.text.as_bytes().to_vec(),
        format!("{given:?}").into_bytes(),
    ];
    for (path, bytes) in &files {
        parts.push(path.to_string_lossy().into_owned().into_bytes());
        parts.push(bytes.clone());
    }
    let id = format!("{:016x}", number_of(&parts.iter().map(Vec::as_slice).collect::<Vec<_>>()));
    // It is made in a folder of this run's own, and then given its name,
    // so that two runs at once do not write over each other.
    let last = cache().join(format!("blood-{id}"));
    if let Some(made) = kept(&last, module) {
        return Ok(made);
    }
    let making = Making(crate::bridge_c::making(&cache(), &format!("blood-{id}")));
    let folder = making.0.clone();
    let unwritten = |err: std::io::Error| Problem::whole(format!("cannot write in `{}`: {err}", folder.display()));

    // The file by itself is checked first, so that what is said is about
    // the user's own lines.
    let stem = match source.block {
        Some(_) => "block_".to_string(),
        None => Path::new(source.path).file_stem().map_or("file".to_string(), |stem| stem.to_string_lossy().into_owned()),
    };
    let text = as_a_file(module, source);
    let place = lay_out(&folder, &stem, &text, package.as_ref(), &files, source.path).map_err(unwritten)?;
    let asked: BTreeSet<String> = if given.is_empty() { BTreeSet::new() } else { BTreeSet::from([APP.to_string(), APP_ERROR.to_string()]) };
    let app = |functions: &[Function], decls: &BTreeMap<String, Decl>| {
        blood_write::write(&blood_write::Ask { id: &id, words: ["", ""], functions, decls, spaces: &[], given })
    };
    if let Some(text) = app(&[], &BTreeMap::new()).app {
        // The user's file names the service, so it is there to be checked
        // against, with a layer that is not written yet.
        let service = text.split("pub layer").next().unwrap_or_default();
        std::fs::write(place.bridge.join("zeno.blood"), service).map_err(unwritten)?;
    }
    checked(&blood, &place, source)?;

    let spaces: Vec<String> = namespaces(&text).into_iter().map(|(name, _)| name).collect();
    let (mut functions, mut left) = declared(&blood, &place).map_err(Problem::whole)?;
    let decls = known(&blood, &place, &spaces, &mut functions, &mut left, &asked).map_err(Problem::whole)?;
    let words = [last.join("outer.c").to_string_lossy().into_owned(), last.join(format!("{id}{LIBRARY}")).to_string_lossy().into_owned()];
    // A function that Blood will not have called from C after all is left
    // out, with what Blood says, and the others are written again.
    for _ in 0..8 {
        let used = reached(&functions, &decls);
        let ask = blood_write::Ask { id: &id, words: [&words[0], &words[1]], functions: &functions, decls: &used, spaces: &spaces, given };
        let written = blood_write::write(&ask);
        let put = |name: &str, text: &str| std::fs::write(place.bridge.join(name), text).map_err(unwritten);
        put("zeno_bridge.blood", &written.bridge)?;
        std::fs::write(place.root.join("zeno_glue.c"), &written.glue).map_err(unwritten)?;
        if let Some(app) = &written.app {
            put("zeno.blood", app)?;
        }
        std::fs::write(folder.join("outer.c"), &written.outer).map_err(unwritten)?;
        let said = diagnostics(&blood, &place, true).map_err(Problem::whole)?;
        if said.is_empty() {
            let made = finished(&written.zeno, &text);
            std::fs::write(folder.join("for.txt"), format!("{module}\n{}\n", whole_path(source.path))).map_err(unwritten)?;
            keep(&folder, &made, &left).map_err(unwritten)?;
            let _ = std::fs::rename(&folder, &last);
            forget_older(&last);
            return kept(&last, module).ok_or_else(|| Problem::whole(format!("what was written in `{}` cannot be read", last.display())));
        }
        let mut refused: BTreeMap<usize, String> = BTreeMap::new();
        for line in &said {
            let at = line.split("zeno_bridge.call_").nth(1).map(|rest| rest.chars().take_while(char::is_ascii_digit).collect::<String>());
            if let Some(at) = at.and_then(|at| at.parse().ok()) {
                refused.entry(at).or_insert_with(|| message_of(line));
            }
        }
        if refused.is_empty() {
            return Err(Problem::whole(format!(
                "Zeno wrote a bridge to this file of Blood that Blood does not take, which is a mistake in Zeno. Blood said:\n{}",
                said.iter().take(3).map(String::as_str).collect::<Vec<_>>().join("\n")
            )));
        }
        let mut at = 0;
        functions.retain(|function| {
            at += 1;
            let Some(why) = refused.get(&(at - 1)) else { return true };
            left.insert(function.full.clone(), format!("Blood does not let it be called from outside: {why}"));
            false
        });
    }
    Err(Problem::whole("Blood takes none of the ways in which Zeno can call this file"))
}

fn whole_path(path: &str) -> String {
    Path::new(path).canonicalize().map_or(path.to_string(), |path| path.to_string_lossy().into_owned())
}

/// A folder that is taken away again, unless it was given its name.
struct Making(PathBuf);

impl Drop for Making {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Take away what was made for this same file before it was changed.
fn forget_older(made: &Path) {
    let Ok(whose) = std::fs::read(made.join("for.txt")) else { return };
    let Ok(others) = std::fs::read_dir(cache()) else { return };
    for other in others.flatten().map(|entry| entry.path()) {
        let ours = other.file_name().is_some_and(|name| name.to_string_lossy().starts_with("blood-"));
        if ours && other != made && std::fs::read(other.join("for.txt")).is_ok_and(|other| other == whose) {
            let _ = std::fs::remove_dir_all(other);
        }
    }
}

/// The user's file as Blood is given it. A block has its own lines at the
/// numbers they have in the `.zeno` file, and a namespace, which is the
/// name of its `let` when it does not give one.
fn as_a_file(module: &str, source: &Source) -> String {
    let Some(line) = source.block else { return source.text.to_string() };
    let name = module.rsplit('.').next().unwrap_or(module);
    let space = if namespaces(source.text).is_empty() { format!("namespace {name}") } else { String::new() };
    format!("{}{space}{}{}", "\n".repeat(line.saturating_sub(1)), if source.text.starts_with('\n') { "" } else { "\n" }, source.text)
}

/// Every file of a workspace of Blood, but those whose names begin with a
/// `.` and what Blood keeps for itself.
fn files_under(root: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    const MOST: u64 = 64 << 20;
    let (mut found, mut left, mut size) = (Vec::new(), vec![root.to_path_buf()], 0);
    while let Some(folder) = left.pop() {
        let entries = std::fs::read_dir(&folder).map_err(|err| format!("cannot read the folder `{}`: {err}", folder.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
            let Ok(data) = std::fs::metadata(&path) else { continue };
            if data.is_dir() {
                left.push(path);
                continue;
            }
            // What a package is built from is text. A program built beside
            // it is no part of it.
            let text = path.extension().and_then(|end| end.to_str()).is_some_and(|end| {
                matches!(end, "blood" | "c" | "h" | "s" | "S" | "m" | "json" | "txt" | "html" | "css" | "js" | "csv" | "sql" | "md" | "toml")
            });
            if !text {
                continue;
            }
            size += data.len();
            if size > MOST {
                return Err(format!("the workspace of Blood in `{}` has more than 64 MB of files", root.display()));
            }
            let bytes = std::fs::read(&path).map_err(|err| format!("cannot read `{}`: {err}", path.display()))?;
            found.push((path.strip_prefix(root).unwrap_or(&path).to_path_buf(), bytes));
        }
    }
    found.sort();
    Ok(found)
}

/// The manifest of a package that has only the user's file in it.
const MANIFEST: &str = "Package {\n    name: \"zeno_bridge\"\n    ffi: Ffi {\n        symbols: [\"*\"]\n        common: Link { c_sources: [\"zeno_glue.c\"] }\n    }\n}\n";

/// The manifest of the user's package with the bridge in it: the C of the
/// bridge among its own, any function of C allowed, and no limit on what
/// the package may ask of the system, because the program of Zeno that
/// calls it is what allows that.
fn with_bridge(manifest: &str) -> String {
    let (mut text, _) = without_fields(manifest, &["caps"]);
    // Where a word is, and not the end of another: `ffi:` in `allow_ffi:`.
    let find = |text: &str, word: &str| -> Option<usize> {
        text.match_indices(word).map(|(at, _)| at).find(|at| !text[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
    };
    let insert = |text: &mut String, after: &str, open: char, what: &str| -> bool {
        let Some(at) = find(text, after).and_then(|at| text[at..].find(open).map(|open| at + open + 1)) else { return false };
        text.insert_str(at, what);
        true
    };
    if find(&text, "ffi:").is_none() {
        insert(&mut text, "Package", '{', "\n    ffi: Ffi {\n        symbols: [\"*\"]\n        common: Link { c_sources: [\"zeno_glue.c\"] }\n    }");
        return text;
    }
    if !insert(&mut text, "symbols:", '[', "\"*\", ") {
        insert(&mut text, "ffi:", '{', " symbols: [\"*\"]\n");
    }
    let common = text.find("common:").is_some();
    let sources = text.find("common:").is_some_and(|at| text[at..].split_once('}').is_some_and(|(link, _)| link.contains("c_sources:")));
    match (common, sources) {
        (true, true) => {
            let at = text.find("common:").unwrap_or(0);
            let mut rest = text.split_off(at);
            insert(&mut rest, "c_sources:", '[', "\"zeno_glue.c\", ");
            text.push_str(&rest);
        }
        (true, false) => drop(insert(&mut text, "common:", '{', " c_sources: [\"zeno_glue.c\"] ")),
        _ => drop(insert(&mut text, "ffi:", '{', "\n        common: Link { c_sources: [\"zeno_glue.c\"] }\n")),
    }
    text
}

/// Write the folder Blood's compiler is run in: the user's file in a
/// package of its own, or a copy of the workspace it is in. Either way
/// the bridge is one more file of the user's package, because some of
/// what a package declares only it can use (decision 170.7).
fn lay_out(
    folder: &Path,
    stem: &str,
    text: &str,
    package: Option<&(PathBuf, PathBuf)>,
    files: &[(PathBuf, Vec<u8>)],
    path: &str,
) -> std::io::Result<Place> {
    std::fs::create_dir_all(folder)?;
    let Some((package, workspace)) = package else {
        // What a run that was stopped left is not part of the user's file.
        for left in BRIDGE {
            if folder.join(left).is_file() {
                std::fs::remove_file(folder.join(left))?;
            }
        }
        // Blood has a use of its own for these names.
        let taken = ["package", "workspace", "zeno", "zeno_bridge"].contains(&stem);
        let file = format!("{stem}{}.blood", if taken { "_" } else { "" });
        std::fs::write(folder.join("package.blood"), MANIFEST)?;
        std::fs::write(folder.join("zeno_glue.c"), "")?;
        std::fs::write(folder.join(&file), text)?;
        return Ok(Place { root: folder.to_path_buf(), bridge: folder.to_path_buf(), file, package: false });
    };
    let tree = folder.join("tree");
    for (file, bytes) in files {
        let to = tree.join(file);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(to, bytes)?;
    }
    let root = tree.join(package.strip_prefix(workspace).unwrap_or(Path::new("")));
    let manifest = std::fs::read_to_string(package.join("package.blood"))?;
    std::fs::write(root.join("package.blood"), with_bridge(&manifest))?;
    std::fs::write(root.join("zeno_glue.c"), "")?;
    let list = workspace.join("workspace.blood");
    if list.is_file() {
        let within = package.strip_prefix(workspace).unwrap_or(Path::new(""));
        std::fs::write(tree.join("workspace.blood"), only_members(&std::fs::read_to_string(list)?, within, files))?;
    }
    let bridge = match field_of(&manifest, "src") {
        Some(source) => root.join(source),
        None => root.clone(),
    };
    for left in BRIDGE {
        if bridge.join(left).is_file() {
            std::fs::remove_file(bridge.join(left))?;
        }
    }
    std::fs::write(folder.join("root.txt"), root.strip_prefix(folder).unwrap_or(&root).to_string_lossy().as_bytes())?;
    let whole = Path::new(path).canonicalize().map(crate::bridge_c::plain)?;
    let file = whole.strip_prefix(package).unwrap_or(&whole).to_string_lossy().replace('\\', "/");
    Ok(Place { root, bridge, file, package: true })
}

/// A `workspace.blood` with only the package in `within` and the ones it
/// is built with as members. What uses that package is left out: it has
/// its own say in what a package it depends on may do.
fn only_members(list: &str, within: &Path, files: &[(PathBuf, Vec<u8>)]) -> String {
    // Each package: its name, its folder, and the packages it names.
    let mut packages: Vec<(String, PathBuf, Vec<String>)> = Vec::new();
    for (path, bytes) in files.iter().filter(|(path, _)| path.file_name().is_some_and(|name| name == "package.blood")) {
        let words: Vec<String> = words(&String::from_utf8_lossy(bytes)).into_iter().filter(|word| word != "\n").collect();
        let mut names = words.windows(3).filter(|three| three[0] == "name" && three[1] == ":").map(|three| three[2].trim_matches('"').to_string());
        let Some(name) = names.next() else { continue };
        packages.push((name, path.parent().unwrap_or(Path::new("")).to_path_buf(), names.collect()));
    }
    let mut members: Vec<&PathBuf> = Vec::new();
    let mut next: Vec<&(String, PathBuf, Vec<String>)> = packages.iter().filter(|(name, folder, _)| folder == within || name == "std").collect();
    while let Some((_, folder, names)) = next.pop() {
        if !members.contains(&folder) {
            members.push(folder);
            next.extend(packages.iter().filter(|(name, ..)| names.contains(name)));
        }
    }
    let members: Vec<String> = members
        .iter()
        .map(|folder| match folder.as_os_str().is_empty() {
            true => "\".\"".to_string(),
            false => format!("\"{}\"", folder.to_string_lossy().replace('\\', "/")),
        })
        .collect();
    let (mut text, _) = without_fields(list, &["members"]);
    // One written on one line with the rest has no field of its own line.
    if let Some(at) = text.find("members") {
        let end = text[at..].find(']').map_or(text.len(), |end| at + end + 1);
        text.replace_range(at..end, "");
    }
    match text.find('{') {
        Some(at) => text.insert_str(at + 1, &format!("\n    members: [{}]\n", members.join(", "))),
        None => text = format!("Workspace {{ members: [{}] }}\n", members.join(", ")),
    }
    text
}

/// The files of Blood that are written beside the user's.
const BRIDGE: [&str; 2] = ["zeno_bridge.blood", "zeno.blood"];

/// The text of a field of a manifest: `name: "shop"`.
fn field_of(manifest: &str, field: &str) -> Option<String> {
    let mut words = words(manifest).into_iter().skip_while(|word| word != field).skip(1).filter(|word| word != ":" && word != "\n");
    words.next().map(|word| word.trim_matches('"').to_string())
}

/// A manifest without some of its fields, and those fields.
fn without_fields(text: &str, names: &[&str]) -> (String, String) {
    let (mut kept, mut moved) = (String::new(), String::new());
    let mut depth = 0i32;
    let mut moving = false;
    for line in text.lines() {
        let begins = depth == 1 && names.iter().any(|name| line.trim_start().strip_prefix(name).is_some_and(|rest| rest.trim_start().starts_with(':')));
        if depth == 1 {
            moving = begins;
        }
        let change: i32 = line.chars().map(|c| match c {
            '{' | '[' | '(' => 1,
            '}' | ']' | ')' => -1,
            _ => 0,
        }).sum();
        let to = if moving { &mut moved } else { &mut kept };
        to.push_str(line);
        to.push('\n');
        depth += change;
        if moving && depth <= 1 {
            moving = false;
        }
    }
    (kept, moved)
}

/// What Blood's compiler says is wrong in `place`, or in one file of it.
fn diagnostics(blood: &Compiler, place: &Place, bridge: bool) -> Result<Vec<String>, String> {
    let bridged = place.bridge.join(BRIDGE[0]).strip_prefix(&place.root).map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    let words = ["--json", "check", if bridge { &bridged } else { &place.file }];
    let (done, said, wrong) = blood.ask(&place.root, &words)?;
    let Some(answer) = said.lines().rev().find_map(|line| Json::parse(line).filter(|json| json.get("ok").is_some())) else {
        return match done {
            true => Ok(Vec::new()),
            false => Err(format!("Blood could not check this file. It said: {}", if wrong.trim().is_empty() { said.trim() } else { wrong.trim() })),
        };
    };
    if answer.get("ok") == Some(&Json::Bool(true)) {
        return Ok(Vec::new());
    }
    let lines: Vec<String> = answer.get("diagnostics").and_then(Json::as_list).unwrap_or_default().iter().filter_map(Json::as_str).map(str::to_string).collect();
    match lines.is_empty() {
        true => Err(format!(
            "Blood could not check this file. It said: {}",
            answer.get("message").and_then(Json::as_str).unwrap_or_else(|| wrong.trim())
        )),
        false => Ok(lines),
    }
}

/// A diagnostic of Blood without where it is and the lines that show it:
/// `mismatched types: ...`.
fn message_of(said: &str) -> String {
    let first = said.lines().next().unwrap_or(said);
    let first = first.split_once("] ").filter(|(stage, _)| stage.starts_with('[')).map_or(first, |(_, rest)| rest);
    let first = first.strip_prefix("rejected ").unwrap_or(first);
    let first = match first.rfind(" at ").filter(|at| first[*at..].contains(".blood:")) {
        Some(at) => &first[..at],
        None => first,
    };
    // `unbound_name: c (words.blood)`: the file is said beside it.
    let first = match first.rfind(" (").filter(|at| first.ends_with(".blood)") && !first[*at + 2..].contains(' ')) {
        Some(at) => &first[..at],
        None => first,
    };
    let hint = said.lines().find_map(|line| line.trim_start().strip_prefix("hint: "));
    match hint {
        Some(hint) => format!("{first}. {hint}"),
        None => first.to_string(),
    }
}

/// Check the user's file, and say what is wrong with it where it is.
fn checked(blood: &Compiler, place: &Place, source: &Source) -> Result<(), Vec<Problem>> {
    let said = diagnostics(blood, place, false).map_err(Problem::whole)?;
    if said.is_empty() {
        return Ok(());
    }
    let name = Path::new(&place.file).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let problems: Vec<Problem> = said
        .iter()
        .map(|said| {
            let at = said.lines().find_map(|line| line.trim_start().strip_prefix("--> "));
            let place = at.and_then(|at| {
                let mut parts = at.trim().rsplitn(3, ':');
                let (col, line) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
                Some((parts.next()?.to_string(), line, col))
            });
            match place {
                Some((file, line, col)) if file.ends_with(&name) => Problem { line, col, message: format!("Blood: {}", message_of(said)) },
                Some((file, line, _)) => Problem { line: 0, col: 1, message: format!("Blood, at line {line} of `{file}`: {}", message_of(said)) },
                None => Problem { line: 0, col: 1, message: format!("Blood: {}", message_of(said)) },
            }
        })
        .collect();
    let _ = source;
    Err(problems)
}

/// The functions and constants the user's file declares, and those that
/// cannot be called, with why.
fn declared(blood: &Compiler, place: &Place) -> Result<(Vec<Function>, BTreeMap<String, String>), String> {
    let (_, said, wrong) = blood.ask(&place.root, &["--json", "map", "--sig", "--file", &place.file])?;
    let answer = said.lines().find_map(|line| Json::parse(line).filter(|json| json.get("sigs").is_some()));
    let Some(answer) = answer else {
        return Err(format!("Blood could not say what this file declares. It said: {}", wrong.trim()));
    };
    let (mut functions, mut left) = (Vec::new(), BTreeMap::new());
    for sig in answer.get("sigs").and_then(Json::as_list).unwrap_or_default() {
        let text = |name: &str| sig.get(name).and_then(Json::as_str).unwrap_or_default();
        let (name, kind, line) = (text("name"), text("kind"), text("sig"));
        // What a package does not say is `pub` is its own business. A file
        // in no package has nobody else to say it to.
        if text("visibility") == "priv" || (place.package && !line.trim_start().starts_with("pub")) {
            if kind == "fn" {
                left.insert(name.to_string(), "it is not `pub`".to_string());
            }
            continue;
        }
        let read = match kind {
            "fn" => function(name, line),
            "const" => constant(name, line),
            _ => continue,
        };
        match read {
            Ok(function) => functions.push(function),
            Err(why) => drop(left.insert(name.to_string(), why)),
        }
    }
    Ok((functions, left))
}

/// Read `pub const top3.LIMIT: u64`: a function that gives its value.
fn constant(full: &str, line: &str) -> Result<Function, String> {
    let gives = line.split_once(": ").map(|(_, ty)| ty).unwrap_or_default();
    let gives = Reader::new(gives).ty().map_err(|why| format!("it is {why}, which does not go across"))?;
    Ok(Function {
        full: full.to_string(),
        constant: true,
        params: Vec::new(),
        gives,
        result: None,
        needs: Vec::new(),
        fails: Vec::new(),
        provides: Vec::new(),
    })
}

/// What Blood has declared, by whole names, as it is found out.
struct Known<'a> {
    blood: &'a Compiler,
    place: &'a Place,
    /// The text of each name that is there, and `None` for one that is not.
    texts: BTreeMap<String, Option<String>>,
    decls: BTreeMap<String, Result<Decl, String>>,
}

impl Known<'_> {
    /// Ask Blood for the declarations of these names, all at once.
    fn ask(&mut self, names: &BTreeSet<String>) -> Result<(), String> {
        let new: Vec<&String> = names.iter().filter(|name| !self.texts.contains_key(*name)).collect();
        for some in new.chunks(60) {
            let mut words = vec!["--json", "show"];
            words.extend(some.iter().map(|name| name.as_str()));
            let (_, said, _) = self.blood.ask(&self.place.root, &words)?;
            let answer = said.lines().find_map(|line| Json::parse(line).filter(|json| json.get("items").is_some()));
            for item in answer.as_ref().and_then(|answer| answer.get("items")).and_then(Json::as_list).unwrap_or_default() {
                if let (Some(name), Some(text)) = (item.get("name").and_then(Json::as_str), item.get("text").and_then(Json::as_str)) {
                    self.texts.insert(name.to_string(), Some(text.to_string()));
                }
            }
            for name in some {
                self.texts.entry((*name).clone()).or_insert(None);
            }
        }
        Ok(())
    }

    /// The whole name of `name`, written in the namespace `space`.
    fn whole(&self, name: &str, space: &str) -> Option<String> {
        candidates(name, space).into_iter().find(|name| matches!(self.texts.get(name), Some(Some(_))))
    }
}

/// What `name` may be, written in `space`: a name of that namespace or one
/// around it, a whole name, or one of Blood's library.
fn candidates(name: &str, space: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut around = space;
    while !around.is_empty() {
        out.push(format!("{around}.{name}"));
        around = around.rsplit_once('.').map_or("", |(around, _)| around);
    }
    out.push(name.to_string());
    out.push(format!("std.{name}"));
    out
}

/// The names of structs and enums in a type.
fn names_in(ty: &Ty, out: &mut Vec<String>) {
    match ty {
        Ty::Named(name) => out.push(name.clone()),
        Ty::List(_, inner) | Ty::Option(inner) | Ty::Boxed(inner) => names_in(inner, out),
        Ty::Map(_, key, held) => {
            names_in(key, out);
            names_in(held, out);
        }
        Ty::Tuple(types) => types.iter().for_each(|ty| names_in(ty, out)),
        _ => {}
    }
}

fn rename(ty: &mut Ty, to: &dyn Fn(&str) -> Option<String>) {
    match ty {
        Ty::Named(name) => {
            if let Some(whole) = to(name) {
                *name = whole;
            }
        }
        Ty::List(_, inner) | Ty::Option(inner) | Ty::Boxed(inner) => rename(inner, to),
        Ty::Map(_, key, held) => {
            rename(key, to);
            rename(held, to);
        }
        Ty::Tuple(types) => types.iter_mut().for_each(|ty| rename(ty, to)),
        _ => {}
    }
}

fn types_of(decl: &mut Decl) -> Vec<&mut Ty> {
    match decl {
        Decl::Struct(fields) => fields.iter_mut().map(|(_, ty)| ty).collect(),
        Decl::Refined(base, _) => vec![base],
        Decl::Enum(variants) => variants
            .iter_mut()
            .flat_map(|variant| match &mut variant.fields {
                Fields::None => Vec::new(),
                Fields::Places(types) => types.iter_mut().collect(),
                Fields::Names(fields) => fields.iter_mut().map(|(_, ty)| ty).collect(),
            })
            .collect(),
    }
}

/// Find out what every name in the functions is, and in what those are
/// made of, and give each its whole name. A function with a type that
/// does not go across is left out, with why.
fn known(
    blood: &Compiler,
    place: &Place,
    spaces: &[String],
    functions: &mut Vec<Function>,
    left: &mut BTreeMap<String, String>,
    asked: &BTreeSet<String>,
) -> Result<BTreeMap<String, Decl>, String> {
    let mut known = Known { blood, place, texts: BTreeMap::new(), decls: BTreeMap::new() };
    for name in asked {
        known.texts.insert(name.clone(), Some(String::new()));
    }
    let space_of = |full: &str| -> String {
        let inside = spaces.iter().filter(|space| full.starts_with(&format!("{space}."))).max_by_key(|space| space.len());
        inside.cloned().unwrap_or_else(|| full.rsplit_once('.').map_or(String::new(), |(space, _)| space.to_string()))
    };
    // First the names in the functions, and then, until there are no new
    // ones, the names in what those names are.
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    for function in functions.iter() {
        let space = space_of(&function.full);
        let mut names: Vec<String> = function.needs.iter().chain(&function.fails).chain(&function.result).cloned().collect();
        function.params.iter().map(|param| &param.ty).chain([&function.gives]).for_each(|ty| names_in(ty, &mut names));
        names.iter().for_each(|name| wanted.extend(candidates(name, &space)));
    }
    known.ask(&wanted)?;
    for function in functions.iter_mut() {
        let space = space_of(&function.full);
        let to = |name: &str| known.whole(name, &space);
        function.params.iter_mut().for_each(|param| rename(&mut param.ty, &to));
        rename(&mut function.gives, &to);
        for name in function.needs.iter_mut().chain(&mut function.fails).chain(&mut function.result) {
            if let Some(whole) = to(name) {
                *name = whole;
            }
        }
    }
    let mut next: Vec<String> = Vec::new();
    for function in functions.iter() {
        function.params.iter().map(|param| &param.ty).chain([&function.gives]).for_each(|ty| names_in(ty, &mut next));
        next.extend(function.fails.iter().chain(&function.result).filter(|name| *name != APP_ERROR).cloned());
    }
    while !next.is_empty() {
        let mut read: Vec<(String, Decl)> = Vec::new();
        let mut wanted: BTreeSet<String> = BTreeSet::new();
        for name in std::mem::take(&mut next) {
            if known.decls.contains_key(&name) || read.iter().any(|(other, _)| *other == name) {
                continue;
            }
            let text = known.texts.get(&name).cloned().flatten();
            match text.map_or(Err("which Zeno could not find".to_string()), |text| declaration(&text)) {
                Ok(mut decl) => {
                    let mut names = Vec::new();
                    types_of(&mut decl).iter().for_each(|ty| names_in(ty, &mut names));
                    let space = space_of(&name);
                    names.iter().for_each(|name| wanted.extend(candidates(name, &space)));
                    read.push((name, decl));
                }
                Err(why) => drop(known.decls.insert(name, Err(why))),
            }
        }
        known.ask(&wanted)?;
        for (name, mut decl) in read {
            let space = space_of(&name);
            for ty in types_of(&mut decl) {
                rename(ty, &|name| known.whole(name, &space));
                names_in(ty, &mut next);
            }
            known.decls.insert(name, Ok(decl));
        }
    }
    let mut kept = Vec::new();
    for mut function in std::mem::take(functions) {
        let checks = across(&function, &known.decls).and_then(|_| provides(&mut known, &function.needs));
        match checks {
            Ok(layers) => {
                function.provides = layers;
                kept.push(function);
            }
            Err(why) => drop(left.insert(function.full.clone(), why)),
        }
    }
    *functions = kept;
    Ok(known.decls.into_iter().filter_map(|(name, decl)| Some((name, decl.ok()?))).collect())
}

/// Can every value of this function go across? Why not, if one cannot.
fn across(function: &Function, decls: &BTreeMap<String, Result<Decl, String>>) -> Result<(), String> {
    for param in &function.params {
        goes(&param.ty, decls, &mut BTreeSet::new()).map_err(|why| format!("its `{}` is {why}", param.name))?;
        let changes = match base(&param.ty, decls) {
            Ty::List(Form::Slice | Form::Vec | Form::Bytes | Form::Set, _) | Ty::Map(..) => true,
            Ty::Named(name) => matches!(decls.get(name), Some(Ok(Decl::Struct(_)))),
            _ => false,
        };
        if param.mode == Mode::Mut && !changes {
            return Err(format!(
                "it changes its `{}`, and a number, a text or an enum of Zeno is not changed in place. \
                 A function of Blood that gives the new value can be used",
                param.name
            ));
        }
    }
    match &function.gives {
        Ty::Unit => {}
        Ty::Tuple(types) => {
            for ty in types {
                goes(ty, decls, &mut BTreeSet::new()).map_err(|why| format!("it gives {why}"))?;
            }
        }
        ty => goes(ty, decls, &mut BTreeSet::new()).map_err(|why| format!("it gives {why}"))?,
    }
    for error in function.fails.iter().chain(&function.result).filter(|error| *error != APP_ERROR) {
        goes(&Ty::Named(error.clone()), decls, &mut BTreeSet::new()).map_err(|why| format!("it fails with {why}"))?;
    }
    Ok(())
}

fn base<'t>(ty: &'t Ty, decls: &'t BTreeMap<String, Result<Decl, String>>) -> &'t Ty {
    match ty {
        Ty::Boxed(inner) => base(inner, decls),
        Ty::Named(name) => match decls.get(name) {
            Some(Ok(Decl::Refined(inner, _))) => base(inner, decls),
            _ => ty,
        },
        _ => ty,
    }
}

fn goes(ty: &Ty, decls: &BTreeMap<String, Result<Decl, String>>, seen: &mut BTreeSet<String>) -> Result<(), String> {
    match ty {
        Ty::Unit => Err("`()`, a value that is nothing".to_string()),
        Ty::Bool | Ty::Int(..) | Ty::F32 | Ty::F64 | Ty::Str => Ok(()),
        Ty::List(_, item) | Ty::Boxed(item) => goes(item, decls, seen),
        Ty::Option(inner) => match base(inner, decls) {
            Ty::Option(_) => Err("an `Option` of an `Option`, and Zeno has one `none`".to_string()),
            _ => goes(inner, decls, seen),
        },
        Ty::Map(_, key, held) => {
            if !matches!(base(key, decls), Ty::Str | Ty::Int(..)) {
                return Err("a `Map` whose keys are no texts or whole numbers, as the keys of a dict of Zeno are".to_string());
            }
            goes(held, decls, seen)
        }
        Ty::Tuple(_) => Err("two values together. A struct can be used".to_string()),
        Ty::Named(name) => {
            if !seen.insert(name.clone()) {
                return Ok(());
            }
            match decls.get(name) {
                None => Err(format!("`{name}`, which Zeno could not find")),
                Some(Err(why)) => Err(format!("`{name}`, {why}")),
                Some(Ok(Decl::Struct(fields))) => fields.iter().try_for_each(|(_, ty)| goes(ty, decls, seen)),
                Some(Ok(Decl::Refined(inner, _))) => goes(inner, decls, seen),
                Some(Ok(Decl::Enum(variants))) if variants.is_empty() => Err(format!("`{name}`, an enum with no case")),
                Some(Ok(Decl::Enum(variants))) => variants.iter().flat_map(Variant::types).try_for_each(|ty| goes(ty, decls, seen)),
            }
        }
    }
}

/// The layers a function is called inside of, for what it `needs`.
fn provides(known: &mut Known, needs: &[String]) -> Result<Vec<String>, String> {
    let mut layers: Vec<String> = Vec::new();
    for need in needs {
        let layer = match need.as_str() {
            APP => format!("{APP}.Live"),
            "std.tasks.Tasks" => "std.tasks.PoolTasks".to_string(),
            need if need.starts_with("std.sys.") && need != "std.sys.HostTelemetry" && need != "std.sys.Caps" => "std.sys.Host".to_string(),
            need => {
                known.ask(&BTreeSet::from([need.to_string()]))?;
                let text = known.texts.get(need).cloned().flatten().unwrap_or_default();
                let words = words(&text);
                let at = words.iter().position(|word| word == "service");
                let outside = at.is_some_and(|at| at > 0 && words[at - 1] == "extern");
                let default = at.and_then(|at| words[at..].iter().take_while(|word| *word != "{").skip_while(|word| *word != "default").nth(1).cloned());
                match (outside, default) {
                    (true, _) => need.to_string(),
                    (false, Some(layer)) => {
                        let space = need.rsplit_once('.').map_or("", |(space, _)| space).to_string();
                        known.ask(&candidates(&layer, &space).into_iter().collect())?;
                        known.whole(&layer, &space).unwrap_or(layer)
                    }
                    (false, None) => {
                        return Err(format!(
                            "it needs `{need}`, and nothing says which layer that is. Give the service a `default`, \
                             as in `service S default S.Live {{`"
                        ));
                    }
                }
            }
        };
        if !layers.contains(&layer) {
            layers.push(layer);
        }
    }
    Ok(layers)
}

/// The declarations that these functions use, and no others: what is
/// shown to a program is what its file of Blood can give it.
fn reached(functions: &[Function], decls: &BTreeMap<String, Decl>) -> BTreeMap<String, Decl> {
    let mut next = Vec::new();
    for function in functions {
        function.params.iter().map(|param| &param.ty).chain([&function.gives]).for_each(|ty| names_in(ty, &mut next));
        next.extend(function.fails.iter().chain(&function.result).cloned());
    }
    let mut found: BTreeMap<String, Decl> = BTreeMap::new();
    while let Some(name) = next.pop() {
        let Some(decl) = decls.get(&name).filter(|_| !found.contains_key(&name)) else { continue };
        let mut decl = decl.clone();
        types_of(&mut decl).iter().for_each(|ty| names_in(ty, &mut next));
        found.insert(name, decl);
    }
    found
}

/// The module's text, with the line of Blood each of its lines is for.
fn finished(lines: &[blood_write::Line], text: &str) -> Module {
    let spaces = namespaces(text);
    let mut known: BTreeMap<&str, usize> = BTreeMap::new();
    let mut source = String::new();
    let mut places = Vec::new();
    for line in lines {
        let at = *known.entry(&line.of).or_insert_with(|| line_of(&line.of, text, &spaces));
        source.push_str(&line.text);
        source.push('\n');
        places.push((at, line.raises));
    }
    Module { source, places }
}

/// The line on which a file of Blood declares `full`, or the first line
/// that is not empty.
fn line_of(full: &str, text: &str, spaces: &[(String, usize)]) -> usize {
    let begins = text.lines().position(|line| !line.trim().is_empty()).map_or(1, |at| at + 1);
    if full.is_empty() {
        return begins;
    }
    let mut shorts: Vec<&str> = vec![full];
    shorts.extend(spaces.iter().filter_map(|(space, _)| full.strip_prefix(space.as_str())?.strip_prefix('.')));
    for (at, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace().skip_while(|word| matches!(*word, "pub" | "priv" | "linear" | "extern") || word.starts_with('@'));
        if !matches!(words.next(), Some("fn" | "struct" | "enum" | "type" | "const")) {
            continue;
        }
        let name: String = words.next().unwrap_or_default().chars().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '.')).collect();
        if shorts.contains(&name.trim_end_matches('.')) {
            return at + 1;
        }
    }
    begins
}

/// Keep what was made, the module last: where it is, the rest is whole.
fn keep(folder: &Path, made: &Module, left: &BTreeMap<String, String>) -> std::io::Result<()> {
    let left: String = left.iter().map(|(name, why)| format!("{name}\t{}\n", why.replace('\n', " "))).collect();
    std::fs::write(folder.join("left-out.txt"), left)?;
    let mut text = String::new();
    for ((line, raises), words) in made.places.iter().zip(made.source.lines()) {
        text.push_str(&format!("{line}{}\t{words}\n", if *raises { "!" } else { "" }));
    }
    let new = folder.join(format!("module.{}", std::process::id()));
    std::fs::write(&new, text)?;
    std::fs::rename(new, folder.join("module.txt"))
}

/// What an earlier run made, and what it left out, told to `why_not`.
fn kept(folder: &Path, module: &str) -> Option<Module> {
    let text = std::fs::read_to_string(folder.join("module.txt")).ok()?;
    let (mut source, mut places) = (String::new(), Vec::new());
    for line in text.lines() {
        let (at, words) = line.split_once('\t')?;
        places.push((at.trim_end_matches('!').parse().ok()?, at.ends_with('!')));
        source.push_str(words);
        source.push('\n');
    }
    let left = std::fs::read_to_string(folder.join("left-out.txt")).unwrap_or_default();
    if let Ok(mut all) = LEFT_OUT.lock() {
        for (full, why) in left.lines().filter_map(|line| line.split_once('\t')) {
            // `tour.Line.add` is looked for as `add`, `Line_add` and so on.
            let parts: Vec<&str> = full.split('.').collect();
            for from in 0..parts.len() {
                all.entry((module.to_string(), parts[from..].join("_"))).or_insert_with(|| why.to_string());
            }
        }
    }
    Some(Module { source, places })
}

// --------------------------------------------------------------- The library

/// How the name of a library of Blood begins on Windows.
const DLL: &str = "zeno-blood-";

/// On Windows a program finds a library it is linked with beside itself:
/// put those of Blood among `args` in `folder`.
pub fn put_beside(args: &[String], folder: &Path) -> std::io::Result<()> {
    for path in args.iter().map(Path::new) {
        let Some(name) = path.file_name().map(|name| name.to_string_lossy()) else { continue };
        if name.starts_with(DLL) && name.ends_with(".dll") {
            std::fs::copy(path, folder.join(&*name))?;
        }
    }
    Ok(())
}

/// Is this word of `c.library` a library that Blood builds?
pub fn is_library(word: &str) -> bool {
    word.ends_with(LIBRARY)
}

/// Build the library that `word` names, if an earlier run has not: what
/// the C compiler is given to link it. A program that is built has it
/// inside (`whole`), and one that is run loads it.
pub fn library(word: &str, whole: bool) -> Result<Vec<String>, String> {
    let blood = compiler()?;
    let word = Path::new(word);
    let folder = word.parent().ok_or("a library of Blood is in a folder")?;
    let id = word.file_name().map(|name| name.to_string_lossy().replace(LIBRARY, "")).unwrap_or_default();
    // On Windows a library of Blood is a file of its own in both.
    let whole = whole && !cfg!(windows);
    let (kind, file) = match (whole, cfg!(windows), cfg!(target_os = "macos")) {
        (true, ..) => ("staticlib", "libblood.a".to_string()),
        (_, true, _) => ("cdylib", format!("{DLL}{id}.dll")),
        (_, _, true) => ("cdylib", format!("libblood-{id}.dylib")),
        _ => ("cdylib", format!("libblood-{id}.so")),
    };
    // A library knows its own name, and a program finds it by that: two
    // of one name are one to macOS. So each has its own, is built under
    // the name it keeps, and a mark says when it is whole.
    let built = folder.join(&file);
    let whole_mark = folder.join(format!("{file}.whole"));
    if !whole_mark.is_file() {
        let root = std::fs::read_to_string(folder.join("root.txt")).map_or(folder.to_path_buf(), |root| folder.join(root));
        let header = folder.join("blood.h");
        let (done, said, wrong) = blood.ask(
            &root,
            &["build", "zeno_bridge", "--emit", kind, "--emit-header", &header.to_string_lossy(), "--rt-prefix", &format!("zr_{id}"), "-o", &built.to_string_lossy()],
        )?;
        if !done {
            return Err(format!("Blood could not build the library of this file. It said:\n{}{}", said.trim(), wrong.trim()));
        }
        std::fs::write(&whole_mark, "").map_err(|err| format!("cannot write `{}`: {err}", whole_mark.display()))?;
    }
    let mut args = vec![built.to_string_lossy().into_owned()];
    if whole {
        args.extend(["-lm", "-lpthread"].map(str::to_string));
        if cfg!(target_os = "linux") {
            args.push("-ldl".to_string());
        }
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blood_write::{blood_type, U64};

    #[test]
    fn a_first_line_is_read() {
        let read = function("shop.total", "pub fn shop.total(move lines: Vec<Line>, mut seen: Map<str, u64>, rate: f64 = 1.5) -> (u64, str) needs { std.sys.Fs, Prices } fails { Bad }")
            .expect("it is a function");
        assert_eq!(read.full, "shop.total");
        assert_eq!(read.params.iter().map(|param| (param.name.as_str(), param.mode, blood_type(&param.ty))).collect::<Vec<_>>(), [
            ("lines", Mode::Move, "Vec<Line>".to_string()),
            ("seen", Mode::Mut, "Map<str, u64>".to_string()),
            ("rate", Mode::Read, "f64".to_string()),
        ]);
        assert_eq!(read.gives, Ty::Tuple(vec![U64, Ty::Str]));
        assert_eq!((read.needs.len(), &read.fails[..]), (2, &["Bad".to_string()][..]));
        let read = function("a.f", "pub fn a.f(o: Option<[u8]>) -> Result<(), E>").expect("it is a function");
        assert_eq!((read.gives, read.result), (Ty::Unit, Some("E".to_string())));
    }

    #[test]
    fn what_cannot_be_called_says_why() {
        let why = |line: &str| function("a.f", line).expect_err("it cannot be called");
        assert!(why("pub fn a.f<T>(x: T)").starts_with("it is generic"));
        assert_eq!(why("pub fn a.f(x: u64 -> u64)"), "its `x` is a function, which does not go across");
        assert_eq!(why("pub fn a.f(x: [u8; 4])"), "its `x` is an array of a fixed length, which does not go across");
        assert_eq!(why("pub fn a.f() -> fn(u64) -> u64"), "it gives a function, which does not go across");
        assert_eq!(why("pub fn a.f(x: Cell<u64>)"), "its `x` is `Cell<...>`, a generic type, which does not go across");
    }

    #[test]
    fn a_declaration_is_read() {
        let text = "namespace csv;\n/// A, b { c\n@derive(Eq, Copy)\npub struct Options {\n    pub delimiter: u8 = ','\n    pub quote: u8 = '\\''\n    last: Option<str>\n}";
        assert_eq!(
            declaration(text),
            Ok(Decl::Struct(vec![
                ("delimiter".to_string(), blood_write::U8),
                ("quote".to_string(), blood_write::U8),
                ("last".to_string(), Ty::Option(Box::new(Ty::Str))),
            ]))
        );
        let Ok(Decl::Enum(variants)) = declaration("namespace a;\npub enum Bad { Empty, Code { n: i64 }, Pair(u64, str) }") else {
            panic!("it is an enum");
        };
        assert_eq!(variants.iter().map(|variant| variant.types().len()).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(declaration("pub type Percent = u64 where self <= 100"), Ok(Decl::Refined(U64, true)));
        assert_eq!(declaration("pub type Id = u64"), Ok(Decl::Refined(U64, false)));
        assert!(declaration("pub struct Cursor { priv at: u64 }").is_err_and(|why| why.contains("private field")));
        assert!(declaration("pub linear struct Handle { n: u64 }").is_err_and(|why| why.contains("linear")));
    }

    #[test]
    fn the_program_of_a_file_is_found() {
        assert_eq!(entry("/// x\nnamespace shop\n\nfn helper() {}\npub fn main() needs { std.sys.Stdio } {}\n"), Some("shop.main".to_string()));
        assert_eq!(entry("namespace a\n// fn main()\nnamespace b\nfn main() {}\nnamespace c\n"), Some("b.main".to_string()));
        assert_eq!(entry("namespace a\nfn mainly() {}\n"), None);
    }

    #[test]
    fn what_blood_says_is_said_plainly() {
        assert_eq!(
            message_of("[check] rejected type_mismatch: expected `u64`, found `str` (a.f) at src/a.blood:3:5 (expr 2)\n  --> src/a.blood:3:5\n  hint: write a number"),
            "type_mismatch: expected `u64`, found `str` (a.f). write a number"
        );
        assert_eq!(message_of("[load] rejected unbound_name: c (words.blood) at words.blood:4:39"), "unbound_name: c");
    }

    #[test]
    fn the_bridge_is_put_in_a_manifest() {
        let plain = with_bridge("Package {\n    name: \"a\"\n    caps: []\n    deps: [Dep { name: \"b\", allow_ffi: true }]\n}\n");
        assert!(plain.contains("ffi: Ffi {\n        symbols: [\"*\"]") && !plain.contains("caps") && plain.contains("allow_ffi: true"), "{plain}");
        let own = with_bridge("Package {\n    name: \"a\"\n    ffi: Ffi { symbols: [\"a_*\"], common: Link { c_sources: [\"a.c\"] } }\n}\n");
        assert!(own.contains("symbols: [\"*\", \"a_*\"]") && own.contains("c_sources: [\"zeno_glue.c\", \"a.c\"]"), "{own}");
        let bare = with_bridge("Package {\n    name: \"a\"\n    ffi: Ffi { symbols: [\"a_*\"] }\n}\n");
        assert!(bare.contains("common: Link { c_sources: [\"zeno_glue.c\"] }"), "{bare}");
    }

    #[test]
    fn a_workspace_keeps_what_the_package_is_built_with() {
        let file = |path: &str, text: &str| (PathBuf::from(path), text.as_bytes().to_vec());
        let files = [
            file("app/package.blood", "Package { name: \"app\", deps: [Dep { name: \"csv\" }] }"),
            file("pkg/csv/package.blood", "Package { name: \"csv\", deps: [Dep { name: \"text\" }] }"),
            file("pkg/text/package.blood", "Package { name: \"text\" }"),
            file("other/package.blood", "Package { name: \"other\", deps: [Dep { name: \"csv\" }] }"),
        ];
        let text = only_members("Workspace { members: [\"app\", \"pkg/*\", \"other\"] }\n", Path::new("pkg/csv"), &files);
        assert!(text.contains("members: [\"pkg/csv\", \"pkg/text\"]") && !text.contains("other") && !text.contains("app"), "{text}");
    }

    #[test]
    fn a_command_line_that_names_no_file_of_blood_is_zeno_s() {
        let words = |line: &str| line.split(' ').map(str::to_string).collect::<Vec<_>>();
        assert!(asked(&words("run a.zeno"), &words("b.blood")).is_none());
        assert!(asked(&words("test"), &[]).is_none());
        assert!(asked(&words("format a.blood"), &[]).is_some_and(|said| said.is_err_and(|why| why.contains("Zeno does not"))));
        assert!(asked(&words("run --vm a.blood"), &[]).is_some_and(|said| said.is_err_and(|why| why.starts_with("`--vm` says how Zeno"))));
        assert!(asked(&words("test a.blood b.zeno"), &[]).is_some_and(|said| said.is_err_and(|why| why.contains("two commands"))));
    }

    #[test]
    fn the_functions_blood_calls_are_found() {
        assert_eq!(called("pub fn f() needs { zeno.App } { zeno.App.one(1) + zeno.App.two() // zeno.App.three\n zeno.App.one(2) }"), ["one", "two"]);
    }
}
