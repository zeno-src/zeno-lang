//! `zeno repl` (13.4): type a line of Zeno, and it runs.
//!
//! An entry is what is typed until its brackets are closed: one line,
//! or several when a `{`, a `(` or a `[` is still open. Each entry is
//! checked together with every entry kept before it, by the checker as
//! it is, and then only the new statements are run, by the one
//! interpreter that ran the others (`interpreter::Entries`). So a
//! session is a program that grows, and is held to every rule a file
//! is held to.
//!
//! **How the entries are put together.** Entry 2 is written in a block
//! after entry 1, entry 3 in a block inside that, and so on: the text
//! the checker reads is
//!
//! ```text
//! import math          <- every `import` of every entry, at the top
//! let a = 1            <- entry 1
//! if true {
//! let a = 2            <- entry 2: `a` declared again hides the first
//! if true {
//! print(a)             <- entry 3, the new one
//! }
//! }
//! ```
//!
//! A name declared again in a block hides the one outside it, which is
//! rule 3 of the plan: a name declared again is the new one for every
//! entry after it, and a function entered before goes on meaning the old
//! one, since that is what it was checked against. The interpreter does
//! the same: each entry runs in a scope inside the one before. An
//! `import` cannot be written inside a block, so every one goes to the
//! top; one that is there already is not written twice.
//!
//! **What an entry shows.** A mistake the checker finds is shown as
//! `zeno check` shows it, with the line counted in the entry, and the
//! entry leaves nothing behind. An error while it runs is shown as
//! `zeno run` shows one; what ran before it is done and stays, and the
//! statement that failed, with every statement after it, is taken out
//! of what the next entry is checked with (the functions, classes and
//! enums after it stay: they were declared before anything ran). An
//! entry whose last line is an expression shows its value, as a list
//! shows the items in it (`"a"` with its quotes); `none` shows nothing.
//!
//! See docs/repl.md.

use std::collections::HashSet;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::ast::{self, Stmt, StmtKind};
use crate::checker;
use crate::error::Error;
use crate::interpreter::{self, Entered, Entries};
use crate::lexer;
use crate::modules::{self, File};
use crate::token::{Span, TokenKind};
use crate::value::Outside;

/// The name the entries go by in a message: `--> repl:1:5`.
const NAME: &str = "repl";

/// `zeno repl`, with the words after it.
pub fn command(args: &[String]) -> ExitCode {
    if let Some(word) = args.first() {
        eprintln!("zeno: `zeno repl` takes no file and no option (it was given `{word}`). To run a file, use `zeno run {word}`");
        return ExitCode::FAILURE;
    }
    let folder = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let status = interpreter::on_big_stack(move || {
        let stdin = std::io::stdin();
        let prompts = stdin.is_terminal();
        let mut repl = Repl::new(&folder, false);
        loop {
            if prompts {
                print!("{}", if repl.pending.is_empty() { "> " } else { ". " });
                let _ = std::io::stdout().flush();
            }
            // One line at a time, through the store `input()` reads too:
            // `input()` in an entry takes the next line (audit TOOLS-2).
            let Some(line) = crate::value::typed_line() else { break };
            let line = String::from_utf8_lossy(&line).into_owned();
            let line = line.strip_suffix('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).unwrap_or(&line).to_string();
            // Ctrl-C while the entry runs stops the entry, not the REPL
            // (166.1); at the prompt it ends the REPL, as before.
            let listening = crate::interrupt::listen();
            let ended = repl.line(&line);
            drop(listening);
            if let Some(status) = ended {
                return status;
            }
        }
        // The end of what is typed: Ctrl-D (Ctrl-Z and Enter on Windows).
        if prompts {
            println!();
        }
        // An entry left open runs now, and Ctrl-C stops it too (166.1).
        let _listening = crate::interrupt::listen();
        repl.finish()
    });
    let _ = std::io::stdout().flush();
    ExitCode::from(status)
}

/// A session: the entries kept so far, and the interpreter that ran them.
pub struct Repl {
    /// Where `zeno repl` was started: modules are looked for from here.
    folder: PathBuf,
    kept: Vec<Entry>,
    session: Entries,
    /// The statements of modules that have run, by file and place: a
    /// module of the library brings each of its parts only when a line
    /// names it (`math.hypot`), so a file can bring more later.
    ran: HashSet<(String, usize, usize)>,
    /// The names `import` lines that ran have given.
    imported: HashSet<String>,
    /// The functions written for an enum's numbers that are declared:
    /// the name and the place.
    made: HashSet<(String, usize, usize)>,
    /// Does an entry that is a value show it? Only the test that holds a
    /// session to `zeno run` says no.
    shows: bool,
    /// The lines typed of an entry whose brackets are not closed yet.
    pending: String,
    /// In the tests, what is printed and what is shown on the error
    /// stream, in the order it came; `None` writes both out.
    transcript: Option<String>,
}

/// One entry, as it was typed and as it is kept.
#[derive(Clone)]
struct Entry {
    /// What was typed, for a message that points into it.
    written: String,
    /// Its `import` lines: the line in the entry, and the text.
    imports: Vec<(usize, String)>,
    /// Its text with those lines left empty, so that the lines keep
    /// their numbers; after an error, with what did not run taken out.
    body: String,
    /// The block it is checked in: 0 for the top, and one more each time
    /// an entry declares a name the block it would be in spells already.
    level: usize,
    /// Every name spelt in it, its `import` lines too.
    spelt: HashSet<String>,
    /// The names it declares at its top.
    declares: Vec<String>,
}

/// Where a line of the joined text came from.
#[derive(Clone, Copy)]
enum Origin {
    /// Line `line` (from 1) of entry `entry`.
    Entry { entry: usize, line: usize },
    /// An `if true {` or a `}` that nests the entries.
    Joint,
}

/// The text the checker reads: the entries put together.
struct Joined {
    text: String,
    origins: Vec<Origin>,
    /// The line of each `if true {`: the one that opens entry 2 first.
    opens: Vec<usize>,
}

impl Repl {
    pub fn new(folder: &Path, capture: bool) -> Repl {
        Repl::at(folder, capture, Outside::started_with(Vec::new()))
    }

    /// A session whose keyboard is `outside`'s: the tests give each one
    /// an empty input of its own, so that a port that asks for a byte
    /// is told there is none, whatever the test's own input is.
    fn at(folder: &Path, capture: bool, outside: Outside) -> Repl {
        crate::bridge::program_at(&modules::shown(&folder.join(NAME)));
        Repl {
            folder: folder.to_path_buf(),
            kept: Vec::new(),
            session: Entries::new(capture, outside),
            ran: HashSet::new(),
            imported: HashSet::new(),
            made: HashSet::new(),
            shows: true,
            pending: String::new(),
            transcript: capture.then(String::new),
        }
    }

    /// One line typed. `Some` with the number to end with when the
    /// entry it ends calls `program.exit`.
    ///
    /// A line that leaves no bracket open is an entry, and runs at once.
    /// A line that leaves one open begins an entry of several lines,
    /// which ends at an empty line once its brackets are closed: so two
    /// functions that call each other can be one entry.
    pub fn line(&mut self, line: &str) -> Option<u8> {
        let empty = line.trim().is_empty();
        if self.pending.is_empty() && empty {
            return None;
        }
        let ends = match self.pending.is_empty() {
            true => complete(&format!("{line}\n")),
            false => empty && complete(&self.pending),
        };
        self.pending.push_str(line);
        self.pending.push('\n');
        if !ends {
            return None;
        }
        let text = std::mem::take(&mut self.pending);
        self.enter(text.trim_end_matches('\n'))
    }

    /// The end of what is typed: an entry left open is taken as it is,
    /// and what the entries hold is released.
    pub fn finish(&mut self) -> u8 {
        let open = std::mem::take(&mut self.pending);
        if !open.trim().is_empty() {
            if let Some(status) = self.enter(&open) {
                return status;
            }
        }
        let status = match self.session.end() {
            Entered::Exited(status) => status,
            Entered::Failed { error, .. } => {
                // The error is in a class's `release`, which is in an
                // entry or a module.
                let joined = self.joined(None);
                let shown = self.shown(&joined, &[], &error, None);
                self.error(&shown);
                1
            }
            Entered::Done(_) => 0,
        };
        self.flush();
        status
    }

    /// What was printed and shown so far, in the tests.
    #[cfg(test)]
    fn printed(&mut self) -> String {
        let printed = self.session.printed();
        let transcript = self.transcript.as_mut().unwrap();
        transcript.push_str(&printed);
        std::mem::take(transcript)
    }

    /// Check an entry with those kept, and run it.
    fn enter(&mut self, written: &str) -> Option<u8> {
        let tokens = lexer::lex(written).unwrap_or_default();
        if !tokens.is_empty() && tokens.iter().all(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Eof)) {
            return None;
        }
        // A test is run by `zeno test`, from a file. (In a block, which
        // is where an entry is checked, it would be refused for that.)
        if let Some(test) = test_at(&tokens) {
            let files = [File { path: NAME.to_string(), source: written.to_string() }];
            let error = Error::new("a `test` is not run in the REPL: write it in a file, and run the file with `zeno test`", test);
            self.error(&format!("{}1 error found. Nothing was run.\n", crate::shown(&files, &error)));
            return None;
        }
        let mut entry = split(written);
        entry.level = self.level_for(&entry);
        // A task function is made into steps at the top of a file
        // (71.1), and an entry after a name declared again is checked in
        // a block of its own.
        if entry.level > 0 {
            if let Some(span) = task_function_at(&entry.body) {
                let opened = self.kept.iter().position(|kept| kept.level > 0).unwrap_or(self.kept.len());
                let before: HashSet<&str> = self.kept[..opened].iter().flat_map(|kept| kept.spelt.iter().map(String::as_str)).collect();
                let name = self.kept.get(opened).and_then(|kept| kept.declares.iter().find(|name| before.contains(name.as_str())));
                let again = name.map(|name| format!(" (`{name}`)")).unwrap_or_default();
                let files = [File { path: NAME.to_string(), source: entry.body.clone() }];
                let error = Error::new(
                    format!(
                        "in the REPL a task function is declared before any name is declared again: an entry that \
                         declares a name the session spelt already{again} is kept in a block of its own, and a task \
                         function stands at the top of a file. Write the program in a file, and run it with `zeno run`"
                    ),
                    span,
                );
                self.error(&format!("{}1 error found. Nothing was run.\n", crate::shown(&files, &error)));
                return None;
            }
        }
        let opens = self.kept.last().is_some_and(|last| entry.level > last.level);
        let joined = self.joined(Some(&entry));
        let read = |path: &str| std::fs::read_to_string(path).ok();
        let loaded = modules::load_in(&self.folder, NAME, joined.text.clone(), &read);
        let program = match loaded.program {
            Ok(program) => program,
            Err(errors) => return self.mistakes(&joined, &loaded.files, &errors, Some(&entry)),
        };
        let new = self.kept.len();
        let rules = checker::Rules { strict: false, one_owner: false, firmware: false };
        let (program, errors, _) = checker::checked(program, rules);
        if !errors.is_empty() {
            return self.mistakes(&joined, &loaded.files, &errors, Some(&entry));
        }

        // What runs: the statements of the modules no entry imported
        // before, the new `import` lines, and the new entry.
        let key = |statement: &Stmt| {
            let path = loaded.files.get(statement.span.file()).map(|file| file.path.clone()).unwrap_or_default();
            (path, statement.span.line_in_file(), statement.span.col)
        };
        let top = unfold(&program.statements);
        let modules: Vec<Stmt> = top
            .iter()
            .filter(|statement| statement.span.file() != 0 && !self.ran.contains(&key(statement)))
            .cloned()
            .collect();
        let is_new = |statement: &Stmt| {
            statement.span.file() == 0
                // A statement the checker wrote in has no line of its own (0).
                && matches!(
                    statement.span.line_in_file().checked_sub(1).and_then(|line| joined.origins.get(line)),
                    Some(Origin::Entry { entry, .. }) if *entry == new
                )
        };
        let mut statements: Vec<Stmt> = top.iter().filter(|statement| is_new(statement) && matches!(statement.kind, StmtKind::Import { .. })).cloned().collect();
        statements.extend(innermost(&program.statements, &joined.opens).into_iter().filter(|statement| is_new(statement) && !matches!(statement.kind, StmtKind::Import { .. })));
        let files: Vec<(String, usize, usize)> = modules.iter().map(key).collect();
        // A name an `import` gives is given once: the module `math` of the
        // library imports `math` too, and in a file the two are one.
        let fresh = |statement: &Stmt| match &statement.kind {
            StmtKind::Import { .. } => imports_of(statement).iter().any(|name| !self.imported.contains(name)),
            _ => true,
        };
        let modules: Vec<Stmt> = modules.into_iter().filter(|statement| fresh(statement)).collect();
        let statements: Vec<Stmt> = statements.into_iter().filter(|statement| fresh(statement)).collect();
        let given: Vec<String> = modules.iter().chain(&statements).flat_map(imports_of).collect();
        // The functions the checker writes for an enum whose numbers a
        // line asks for (`int(Ack)`, `Program::with_numbers`) are written
        // where the enum is, which may be an entry that ran before any
        // line asked; they are declared with the first entry that does.
        let made: Vec<Stmt> = ast::every_statement(&program.statements)
            .into_iter()
            .filter(|statement| match made_name(statement) {
                Some(name) => {
                    // One in a module's file runs with the module's other
                    // statements, as any of its lines not run yet; once
                    // they ran, it is declared here, as one of the first
                    // file's is (`int(hw.Mode.Fast)` typed after `import
                    // hw`, decision 121.8). It is written at its enum's
                    // place, which ran. So is the copy of a generic written
                    // as a function of its own (`total[Money]`, 125.2),
                    // at its generic's place.
                    let ran = match statement.span.file() {
                        0 => !is_new(statement),
                        _ => self.ran.contains(&key(statement)),
                    };
                    ran && !self.made.contains(&(name.to_string(), statement.span.line, statement.span.col))
                }
                None => false,
            })
            .cloned()
            .collect();
        // Those of an enum of this entry run with it, where it is written.
        let own: Vec<(String, usize, usize)> = statements
            .iter()
            .filter_map(|statement| made_name(statement).map(|name| (name.to_string(), statement.span.line, statement.span.col)))
            .collect();

        if opens {
            self.session.open();
        }
        if !modules.is_empty() {
            match self.session.enter(&modules, false) {
                Entered::Done(_) => {}
                Entered::Exited(status) => return Some(status),
                Entered::Failed { error, .. } => {
                    // A module stopped: the entry keeps nothing, and the
                    // module runs again when it is imported again.
                    let shown = self.shown(&joined, &loaded.files, &error, Some(&entry));
                    self.error(&shown);
                    self.kept.push(Entry { imports: Vec::new(), body: String::new(), ..entry });
                    return None;
                }
            }
        }
        self.ran.extend(files);
        // The functions written for a module's enums ran with it.
        for statement in &modules {
            if let Some(name) = made_name(statement) {
                self.made.insert((name.to_string(), statement.span.line, statement.span.col));
            }
        }
        self.imported.extend(given);
        self.made.extend(own);
        // The readers of JSON (97.1) and the copies (110) name their
        // classes, which this entry may declare: they are declared with its
        // statements, as in a file.
        let (readers, made): (Vec<Stmt>, Vec<Stmt>) = made.into_iter().partition(|statement| {
            matches!(&statement.kind, StmtKind::Function(function) if function.name.starts_with("json..") || function.name.starts_with("copy.."))
        });
        for statement in &readers {
            if let Some(name) = made_name(statement) {
                self.made.insert((name.to_string(), statement.span.line, statement.span.col));
            }
        }
        let statements: Vec<Stmt> = readers.into_iter().chain(statements).collect();
        if !made.is_empty() {
            for statement in &made {
                if let Some(name) = made_name(statement) {
                    self.made.insert((name.to_string(), statement.span.line, statement.span.col));
                }
            }
            if let Entered::Exited(status) = self.session.enter(&made, false) {
                return Some(status);
            }
        }
        let mut kept = entry.clone();
        match self.session.enter(&statements, true) {
            Entered::Done(value) => {
                if let Some(value) = value.filter(|_| self.shows) {
                    self.session.print(&value.repr());
                }
            }
            Entered::Exited(status) => return Some(status),
            Entered::Failed { at, error } => {
                let shown = self.shown(&joined, &loaded.files, &error, Some(&entry));
                self.error(&shown);
                kept = self.what_ran(&entry, &statements, at, &joined);
            }
        }
        self.kept.push(kept);
        self.flush();
        None
    }

    /// The entry, after the statement at `at` stopped it: the statements
    /// before it, and the functions, classes and enums after it, which
    /// were declared before anything ran. If that does not check (a
    /// function that uses a `let` that did not run), the statements
    /// before it alone.
    fn what_ran(&self, entry: &Entry, statements: &[Stmt], at: usize, joined: &Joined) -> Entry {
        // The order `Entries::enter` counted in, and where each statement
        // begins in the entry.
        let order: Vec<&Stmt> = statements.iter().filter(|statement| !matches!(statement.kind, StmtKind::Scoped { .. })).collect();
        let line_of = |statement: &Stmt| match statement.span.line_in_file().checked_sub(1).and_then(|line| joined.origins.get(line)) {
            Some(Origin::Entry { line, .. }) => *line,
            _ => 1,
        };
        let lines: Vec<&str> = entry.body.lines().collect();
        let cut = |keep_declared: bool| -> Entry {
            let mut keep = vec![true; lines.len()];
            for (index, statement) in order.iter().enumerate().skip(at) {
                let declared = matches!(statement.kind, StmtKind::Function(_) | StmtKind::Class(_) | StmtKind::Enum(_));
                if keep_declared && declared {
                    continue;
                }
                let from = line_of(statement);
                let to = order.get(index + 1).map_or(lines.len() + 1, |next| line_of(next));
                for line in from..to.max(from + 1) {
                    if let Some(keep) = keep.get_mut(line - 1) {
                        *keep = false;
                    }
                }
            }
            let body = lines.iter().zip(&keep).map(|(line, keep)| if *keep { format!("{line}\n") } else { "\n".to_string() }).collect();
            Entry { body, ..entry.clone() }
        };
        let whole = cut(true);
        match self.checks(&whole) {
            true => whole,
            false => cut(false),
        }
    }

    /// Does the program check with this entry after those kept?
    fn checks(&self, entry: &Entry) -> bool {
        let joined = self.joined(Some(entry));
        let read = |path: &str| std::fs::read_to_string(path).ok();
        let loaded = modules::load_in(&self.folder, NAME, joined.text, &read);
        let Ok(program) = loaded.program else { return false };
        checker::check_by(&program, checker::Rules { strict: false, one_owner: false, firmware: false }).0.is_empty()
    }

    /// The block an entry is checked in. A name declared again in the
    /// block it would be in is a mistake, and a function declared there is
    /// seen by the whole block (hoisted), also by an entry before it that
    /// meant another of that name. So an entry that declares a name the
    /// block spells already, in a declaration or a use, goes in a new
    /// block inside it. Every other entry goes in the block of the entry
    /// before, which keeps the blocks few (plan Changes 10, B).
    fn level_for(&self, entry: &Entry) -> usize {
        let Some(last) = self.kept.last() else { return 0 };
        let mut spelt: HashSet<&str> = HashSet::new();
        for kept in self.kept.iter().filter(|kept| kept.level == last.level) {
            spelt.extend(kept.spelt.iter().map(String::as_str));
        }
        // The `import` lines are at the top, in the first block.
        let imported: HashSet<String> = match last.level {
            0 => self.kept.iter().flat_map(|kept| kept.imports.iter()).flat_map(|(_, line)| idents(line)).collect(),
            _ => HashSet::new(),
        };
        let taken = |name: &String| spelt.contains(name.as_str()) || imported.contains(name);
        match entry.declares.iter().any(taken) {
            true => last.level + 1,
            false => last.level,
        }
    }

    /// The entries kept, and `new` after them, put together.
    fn joined(&self, new: Option<&Entry>) -> Joined {
        let entries: Vec<&Entry> = self.kept.iter().chain(new).collect();
        let mut text = String::new();
        let mut origins = Vec::new();
        let mut opens = Vec::new();
        let mut taken: HashSet<&str> = HashSet::new();
        for (index, entry) in entries.iter().enumerate() {
            for (line, import) in &entry.imports {
                if taken.insert(import.trim()) {
                    text += import;
                    text.push('\n');
                    origins.push(Origin::Entry { entry: index, line: *line });
                }
            }
        }
        let mut level = 0;
        for (index, entry) in entries.iter().enumerate() {
            while level < entry.level {
                text += "if true {\n";
                origins.push(Origin::Joint);
                opens.push(origins.len());
                level += 1;
            }
            for (line, written) in entry.body.lines().enumerate() {
                text += written;
                text.push('\n');
                origins.push(Origin::Entry { entry: index, line: line + 1 });
            }
        }
        for _ in 0..level {
            text += "}\n";
            origins.push(Origin::Joint);
        }
        Joined { text, origins, opens }
    }

    /// Show the checker's mistakes, as `zeno check` shows them.
    fn mistakes(&mut self, joined: &Joined, files: &[File], errors: &[Error], new: Option<&Entry>) -> Option<u8> {
        let mut shown = String::new();
        for error in errors {
            let error = self.told_apart(error, new);
            shown += &self.shown(joined, files, &error, new);
        }
        let s = if errors.len() == 1 { "" } else { "s" };
        shown += &format!("{} error{s} found. Nothing was run.\n", errors.len());
        self.error(&shown);
        None
    }

    /// "should be Point, but this is Point": in a file a class is
    /// declared once, but here an entry can declare it again, and a value
    /// keeps the class it was made with. When the two types are spelt the
    /// same and the name was declared again, the mistake says so.
    fn told_apart(&self, error: &Error, new: Option<&Entry>) -> Error {
        let Some((wanted, given)) = error.message.split_once(", but this is ") else { return error.clone() };
        let Some((_, wanted)) = wanted.rsplit_once("should be ") else { return error.clone() };
        let declared = self.kept.iter().chain(new).filter(|entry| entry.declares.iter().any(|name| name == wanted)).count();
        if given != wanted || declared < 2 {
            return error.clone();
        }
        let note = format!(
            "`{wanted}` was declared again in a later entry. This value was made with the `{wanted}` of an earlier \
             entry, and keeps it; it is not the `{wanted}` declared last"
        );
        let note = match &error.note {
            Some(before) => format!("{before}\n{note}"),
            None => note,
        };
        Error { note: Some(note), ..error.clone() }
    }

    fn shown(&self, joined: &Joined, files: &[File], error: &Error, new: Option<&Entry>) -> String {
        let new: Vec<&Entry> = new.into_iter().collect();
        self.shown_with(joined, files, error, &new)
    }

    /// An error as `zeno run` shows it, with a place in the joined text
    /// shown as the line of the entry it is in.
    fn shown_with(&self, joined: &Joined, files: &[File], error: &Error, new: &[&Entry]) -> String {
        let entries: Vec<&Entry> = self.kept.iter().chain(new.iter().copied()).collect();
        let at = error.span;
        let origin = match at.file() {
            0 => joined.origins.get(at.line_in_file().wrapping_sub(1)).copied(),
            _ => None,
        };
        let mut files: Vec<File> = files.to_vec();
        if files.is_empty() {
            files.push(File { path: NAME.to_string(), source: String::new() });
        }
        let (files, error) = match origin {
            Some(Origin::Entry { entry, line }) => {
                files[0] = File { path: NAME.to_string(), source: entries[entry].written.clone() };
                (files, Error { span: Span { line, col: at.col }, ..error.clone() })
            }
            // `if true {` and `}` hold nothing to show: the last entry.
            Some(Origin::Joint) | None if at.file() == 0 => {
                let written = entries.last().map(|entry| entry.written.clone()).unwrap_or_default();
                let line = written.lines().count().max(1);
                files[0] = File { path: NAME.to_string(), source: written };
                (files, Error { span: Span { line, col: 1 }, ..error.clone() })
            }
            _ => (files, error.clone()),
        };
        crate::shown(&files, &error)
    }

    /// Show text on the error stream, after what was printed before it.
    fn error(&mut self, text: &str) {
        match &mut self.transcript {
            Some(transcript) => {
                transcript.push_str(&self.session.printed());
                transcript.push_str(text);
            }
            None => {
                let _ = std::io::stdout().flush();
                eprint!("{text}");
            }
        }
    }

    fn flush(&mut self) {
        match &mut self.transcript {
            Some(transcript) => transcript.push_str(&self.session.printed()),
            None => {
                let _ = std::io::stdout().flush();
            }
        }
    }
}

/// Is this all of an entry? Not while a bracket is open, or a block of
/// another language (`inline c {`) has not reached its `}`.
fn complete(text: &str) -> bool {
    match lexer::lex(text) {
        // An `inline` block, or a text between `"""`, open at the end of
        // the entry leaves it open (119.6).
        // Only when that is all that is wrong: `let a = """hi"""` has a
        // mistake that more lines cannot mend, and held every later line
        // until the end of the input (audit TOOLS-3).
        Err(errors) => !errors.iter().all(|error| error.message.contains("block has no end") || error.message.contains("has no closing line")),
        Ok(tokens) => {
            let depth: isize = tokens
                .iter()
                .map(|token| match token.kind {
                    TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => 1,
                    TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => -1,
                    _ => 0,
                })
                .sum();
            depth <= 0
        }
    }
}

/// Where a `test "..."` begins at the top of an entry, if one does.
fn test_at(tokens: &[crate::token::Token]) -> Option<Span> {
    let mut depth = 0isize;
    let mut first = true;
    for (index, token) in tokens.iter().enumerate() {
        let is_test = matches!(&token.kind, TokenKind::Ident(word) if word == "test")
            && matches!(tokens.get(index + 1).map(|next| &next.kind), Some(TokenKind::Str { .. }));
        if first && depth == 0 && is_test {
            return Some(token.span);
        }
        match token.kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => depth -= 1,
            _ => {}
        }
        first = matches!(token.kind, TokenKind::Newline);
    }
    None
}

/// An entry, with its `import` and `from ... import` lines taken out to
/// go to the top.
fn split(written: &str) -> Entry {
    let mut imports: Vec<(usize, String)> = Vec::new();
    if let Ok(tokens) = lexer::lex(written) {
        let mut depth = 0isize;
        let mut first = true;
        let mut from: Option<usize> = None;
        for token in &tokens {
            match token.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => depth -= 1,
                _ => {}
            }
            if first && depth == 0 && matches!(token.kind, TokenKind::Import | TokenKind::From) {
                from = Some(token.span.line);
            }
            let ends = matches!(token.kind, TokenKind::Newline | TokenKind::Eof) && depth == 0;
            if let (true, Some(start)) = (ends, from) {
                for line in start..=token.span.line {
                    if let Some(text) = written.lines().nth(line - 1) {
                        imports.push((line, text.to_string()));
                    }
                }
                from = None;
            }
            first = matches!(token.kind, TokenKind::Newline);
        }
    }
    imports.dedup();
    let body: String = written
        .lines()
        .enumerate()
        .map(|(index, line)| match imports.iter().any(|(at, _)| *at == index + 1) {
            true => "\n".to_string(),
            false => format!("{line}\n"),
        })
        .collect();
    let spelt = idents(written).collect();
    // What it declares at its top, if it can be read alone.
    let mut declares = Vec::new();
    let program = lexer::lex(&body).ok().and_then(|tokens| crate::parser::parse(tokens).ok());
    for statement in program.iter().flat_map(|program| program.statements.iter()) {
        match &statement.kind {
            StmtKind::Let { name, .. } | StmtKind::Const { name, .. } => declares.push(name.clone()),
            StmtKind::Receive { places, .. } => declares.extend(places.iter().filter_map(|place| place.declared().cloned())),
            StmtKind::Function(function) => declares.push(function.name.clone()),
            StmtKind::Class(class) => declares.push(class.name.clone()),
            StmtKind::Enum(decl) => {
                declares.push(decl.name.clone());
                declares.extend(decl.variants.iter().map(|case| case.name.clone()));
            }
            _ => {}
        }
    }
    Entry { written: written.to_string(), imports, body, level: 0, spelt, declares }
}

/// Where an entry declares a task function, if it does.
fn task_function_at(body: &str) -> Option<crate::token::Span> {
    let program = crate::parser::parse(lexer::lex(body).ok()?).ok()?;
    program.statements.iter().find(|statement| matches!(&statement.kind, StmtKind::Function(function) if function.task)).map(|statement| statement.span)
}

/// The names an `import` line gives.
fn imports_of(statement: &Stmt) -> Vec<String> {
    match &statement.kind {
        StmtKind::Import { module, names, .. } if names.is_empty() => module.last().cloned().into_iter().collect(),
        StmtKind::Import { names, .. } => names.clone(),
        _ => Vec::new(),
    }
}

/// The names spelt in a text.
fn idents(text: &str) -> impl Iterator<Item = String> {
    let tokens = lexer::lex(text).unwrap_or_default();
    tokens.into_iter().filter_map(|token| match token.kind {
        TokenKind::Ident(name) => Some(name),
        _ => None,
    })
}

/// The statements of the innermost block: the block the newest entry is
/// in, found through each `if true {` that nests the entries.
/// The statements of a block, with what follows the `let` of a resource
/// (a `Scoped`, decision 59.1) read as more of the block, and the
/// `Scoped` itself, with nothing in it, left right after that `let`: the
/// list `Entries::enter` takes.
fn unfold(statements: &[Stmt]) -> Vec<Stmt> {
    let mut out = Vec::new();
    let mut rest = statements;
    loop {
        let mut next: Option<&[Stmt]> = None;
        for statement in rest {
            match &statement.kind {
                StmtKind::Scoped { name, body } => {
                    out.push(Stmt { kind: StmtKind::Scoped { name: name.clone(), body: Vec::new() }, span: statement.span });
                    next = Some(body);
                }
                _ => out.push(statement.clone()),
            }
        }
        match next {
            Some(body) => rest = body,
            None => return out,
        }
    }
}

fn innermost(statements: &[Stmt], opens: &[usize]) -> Vec<Stmt> {
    let mut level: &[Stmt] = statements;
    for open in opens {
        let found = ast::flat(level).into_iter().find_map(|statement| match &statement.kind {
            StmtKind::If { then_block, .. } if statement.span.file() == 0 && statement.span.line_in_file() == *open => {
                Some(then_block.as_slice())
            }
            _ => None,
        });
        match found {
            Some(block) => level = block,
            None => return Vec::new(),
        }
    }
    unfold(level)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a session of these entries prints and shows, one line at a
    /// time as if typed, and the number it ends with.
    fn session(lines: &str) -> (String, u8) {
        session_in(Path::new("."), lines)
    }

    fn session_in(folder: &Path, lines: &str) -> (String, u8) {
        typed_in(folder, lines, true)
    }

    /// With `shows` false, an entry that is a value does not show it, so
    /// that what is printed is what the program prints.
    fn typed_in(folder: &Path, lines: &str, shows: bool) -> (String, u8) {
        let folder = folder.to_path_buf();
        let lines = lines.to_string();
        interpreter::on_big_stack(move || {
            let mut repl = Repl::at(&folder, true, Outside::typing("", &[]));
            repl.shows = shows;
            for line in lines.lines() {
                if let Some(status) = repl.line(line) {
                    return (repl.printed(), status);
                }
            }
            let status = repl.finish();
            (repl.printed(), status)
        })
    }

    #[test]
    fn a_task_function_runs_in_a_session_and_is_refused_in_a_block() {
        let lines = "import tasks\ntask function f(n: int) {\n    for i in range(n) {\n        print(i)\n        wait 1 ms\n    }\n}\n\nf(2)\ntasks.run()\nf(1)\ntasks.run()\n";
        let (shown, status) = session(lines);
        assert_eq!(shown, "Task(number=1)\n0\n1\nTask(number=2)\n0\n");
        assert_eq!(status, 0);
        // After `n` is declared again the session goes on in a block of
        // its own, where a task function cannot stand.
        let (shown, _) = session("import tasks\nlet n = 1\nlet n = 2\ntask function g() {\n    wait 1 ms\n}\n\nn\n");
        assert!(shown.starts_with("error: in the REPL a task function is declared before any name is declared again"), "{shown}");
        assert!(shown.contains("(`n`)") && shown.ends_with("Nothing was run.\n2\n"), "{shown}");
    }

    #[test]
    fn an_entry_that_is_a_value_shows_it() {
        let (shown, status) = session("1 + 2\n\"a\" + \"b\"\nlet x = [1, 2]\nx\nprint(\"hi\")\nnone\nlet m = [\"a\": 1]\nm\n");
        assert_eq!(shown, "3\n\"ab\"\n[1, 2]\nhi\n[\"a\": 1]\n");
        assert_eq!(status, 0);
    }

    /// An entry is checked as the top of a file, so a table is made
    /// there, read, and kept from being changed (83.3).
    #[test]
    fn a_table_is_made_and_read_and_not_changed() {
        let (shown, _) = session("const t: table[u8] = [1, 2]\nt[1]\nlen(t)\nt.append(3)\nt.slice(0) + [3]\n");
        assert!(shown.starts_with("2\n2\nerror: `t` is a table"), "{shown}");
        assert!(shown.ends_with("[1, 2, 3]\n"), "{shown}");
    }

    #[test]
    fn an_entry_of_several_lines_ends_at_an_empty_line() {
        // Brackets open over three lines; an empty line inside a body
        // does not end it, and one after it does.
        let lines = "let xs = [\n    1,\n    2,\n]\n\nxs\nfunction f() -> int {\n    let a = 1\n\n    return a + 1\n}\n\nf()\n";
        assert_eq!(session(lines).0, "[1, 2]\n2\n");
        // Two functions that call each other are one entry.
        let lines = "\
function even(n: int) -> bool {
    if n == 0 {
        return true
    }
    return odd(n - 1)
}
function odd(n: int) -> bool {
    if n == 0 {
        return false
    }
    return even(n - 1)
}

even(10)
";
        assert_eq!(session(lines).0, "true\n");
        // Entered one at a time, the first cannot call the second.
        let (shown, _) = session("function first() -> int {\n    return second()\n}\n");
        assert!(shown.starts_with("error: `second` is not defined\n --> repl:2:12\n"), "{shown}");
        // What is still open at the end is taken as it is.
        let (shown, _) = session("print(\"a\"\n");
        assert!(shown.starts_with("error: "), "{shown}");
    }

    #[test]
    fn a_name_declared_again_is_the_new_one_for_what_comes_after() {
        let lines = "let a = 1\nfunction f() -> int {\n    return a\n}\n\nlet a = \"two\"\nf()\na\nfunction f() -> str {\n    return a + \"!\"\n}\n\nf()\n";
        assert_eq!(session(lines).0, "1\n\"two\"\n\"two!\"\n");
        // A `var` changed by a function entered after it.
        let lines = "var count = 0\nfunction bump() {\n    count += 1\n}\n\nbump()\nbump()\ncount\n";
        assert_eq!(session(lines).0, "2\n");
        // A class and an enum used by a function entered later; a const.
        let lines = "\
class Point {
    x: int
}

enum Light {
    red
    green
}

const LIMIT = 3
function show(p: Point, light: Light) -> str {
    return f\"{p.x} {light} {LIMIT}\"
}

show(Point(4), Light.green)
";
        assert_eq!(session(lines).0, "\"4 green 3\"\n");
        // A program may call its own variable `repl`.
        assert_eq!(session("let repl = 4\nrepl * 2\n").0, "8\n");
    }

    #[test]
    fn a_class_declared_again_is_told_apart_from_the_old_one() {
        let lines = "class Point {\n    x: int\n}\n\nlet pt = Point(1)\nclass Point {\n    x: int\n    y: int\n}\n\nfunction show(p: Point) {\n    print(p.x)\n}\n\nshow(pt)\nshow(Point(2, 3))\n";
        let (shown, _) = session(lines);
        assert!(shown.starts_with("error: `p` of `show` should be Point, but this is Point\n --> repl:1:6\n"), "{shown}");
        assert!(shown.contains("  = note: `Point` was declared again in a later entry. This value was made with the `Point` of an earlier entry, and keeps it; it is not the `Point` declared last\n"), "{shown}");
        assert!(shown.ends_with("Nothing was run.\n2\n"), "{shown}");
    }

    #[test]
    fn a_mistake_leaves_nothing_and_an_error_leaves_what_was_done() {
        let (shown, _) = session("let b = \"x\" + 1\nb\n");
        assert_eq!(
            shown,
            "error: `+` does not work between str and int\n --> repl:1:9\n  |\n1 | let b = \"x\" + 1\n  |         ^\n\n\
             1 error found. Nothing was run.\n\
             error: `b` is not defined\n --> repl:1:1\n  |\n1 | b\n  | ^\n\n1 error found. Nothing was run.\n"
        );
        // The line of a mistake is counted in its entry.
        let (shown, _) = session("let a = 1\nfunction f() {\n    let q = \"a\" * true\n}\n\na\n");
        assert!(shown.starts_with("error: `*` does not work between str and bool\n --> repl:2:13\n"), "{shown}");
        assert!(shown.ends_with("Nothing was run.\n1\n"), "{shown}");
        // What ran before the error is done; a `let` that got no value
        // declares nothing; the REPL goes on.
        let lines = "var n = 0\nfor i in [1, 2, 0, 4] {\n    n += 1\n    print(10 / i)\n}\n\nn\nlet z = [1][5]\nz\nprint(\"on\")\n";
        let (shown, status) = session(lines);
        assert_eq!(status, 0);
        assert!(shown.starts_with("10.0\n5.0\nerror: uncaught ZeroDivisionError: division by zero\n --> repl:3:11\n"), "{shown}");
        assert!(shown.contains("\n3\nerror: uncaught IndexError: "), "{shown}");
        assert!(shown.ends_with("error: `z` is not defined\n --> repl:1:1\n  |\n1 | z\n  | ^\n\n1 error found. Nothing was run.\non\n"), "{shown}");
    }

    #[test]
    fn a_test_is_refused_and_an_exit_ends_it() {
        let (shown, _) = session("test \"one\" {\n    assert 1 == 1\n}\n\nlet test = 2\ntest\n");
        assert!(shown.starts_with("error: a `test` is not run in the REPL: write it in a file, and run the file with `zeno test`\n"), "{shown}");
        assert!(shown.ends_with("Nothing was run.\n2\n"), "{shown}");
        let (shown, status) = session("import program\nprint(\"bye\")\nprogram.exit(3)\nprint(\"no\")\n");
        assert_eq!((shown.as_str(), status), ("bye\n", 3));
    }

    #[test]
    fn a_resource_lives_to_the_end() {
        let held = "\
owned class Held is Resource {
    name: str

    function release(self) {
        print(\"released\", self.name)
    }
}

let a = Held(\"a\")
let b = Held(\"b\")
print(\"still\")
";
        assert_eq!(session(held), ("still\nreleased b\nreleased a\n".to_string(), 0));
        // `program.exit` ends the program where it is, and releases nothing,
        // as in a file.
        let exits = format!("{held}import program\nprogram.exit(2)\n");
        assert_eq!(session(&exits), ("still\n".to_string(), 2));
    }

    #[test]
    fn an_import_is_what_it_is_in_a_file() {
        let folder = std::env::temp_dir().join(format!("zeno-repl-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("shapes.zeno"), "print(\"shapes is read\")\nfunction area(side: int) -> int {\n    return side * side\n}\n").unwrap();
        let lines = "import shapes\nshapes.area(3)\nimport shapes\nfrom shapes import area\narea(4)\nimport math\nmath.sqrt(16.0)\nimport nowhere\n";
        let (shown, _) = session_in(&folder, lines);
        // The module's lines run once, with the entry that first imports it.
        assert!(shown.starts_with("shapes is read\n9\n16\n4.0\nerror: "), "{shown}");
        assert!(shown.contains("nowhere"), "{shown}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_enum_s_numbers_and_a_module_the_library_imports_too() {
        // The numbers of an enum asked for after the enum ran.
        let lines = "enum Reply {\n    Ack = 6\n    Nak = 21\n}\n\nprint(int(Reply.Nak))\nReply(6)\n";
        assert_eq!(session(lines).0, "21\nAck\n");
        // `math` of the library imports `math` itself.
        let lines = "import math\nimport random\nfrom math import gcd\ngcd(12, 18)\nmath.sqrt(9.0)\n";
        assert_eq!(session(lines).0, "6\n3.0\n");
    }

    #[test]
    fn a_long_session_does_not_fall_over() {
        // 2,000 entries; one in four declares `v` again, and is checked in
        // a block inside the one before: 500 deep.
        let mut lines = String::new();
        for number in 0..2000 {
            lines += &match number % 4 {
                0 => format!("let v = {number}\n"),
                _ => format!("let w{number} = v + 1\n"),
            };
        }
        lines += "v\nw1999\n";
        assert_eq!(session(&lines).0, "1996\n1997\n");
    }

    #[test]
    fn an_entry_is_whole_when_its_brackets_are_closed() {
        assert!(complete("print(1)\n"));
        assert!(!complete("print(\n"));
        assert!(!complete("function f() {\n"));
        // A text between `"""` still open holds the entry, but one with a
        // mistake more lines cannot mend does not (audit TOOLS-3).
        assert!(!complete("let b = \"\"\"\nline\n"));
        assert!(complete("let a = \"\"\"hi\"\"\"\n"));
        assert!(complete("function f() {\n}\n"));
        assert!(complete("let s = \"{\"\n"));
        assert!(!complete("let lib = inline c {\n    int f(void) { return 1; }\n"));
        assert!(complete("let lib = inline c {\n    int f(void) { return 1; }\n}\n"));
        // A text between `"""` is open until its closing line (119.6).
        assert!(!complete("let page = \"\"\"\n    one\n"));
        assert!(!complete("let page = f\"\"\"\n"));
        assert!(complete("let page = \"\"\"\n    one\n    \"\"\"\n"));
        // A mistake is whole: it is shown at once.
        assert!(complete("let s = \"open\n"));
        assert!(complete(")\n"));
    }

    /// Point A of plan Changes 10: a session is the program. Every
    /// example and every program of `tools/targets` that reads nothing
    /// and declares no name twice is typed in, a statement at a time,
    /// and must print what `zeno run` prints. Functions, classes and
    /// enums written one after another are one entry, as two functions
    /// that call each other must be.
    #[test]
    fn a_session_prints_what_the_program_prints() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut programs: Vec<PathBuf> = Vec::new();
        for folder in ["examples", "tools/targets"] {
            let mut found: Vec<PathBuf> = std::fs::read_dir(root.join(folder)).unwrap().flatten().map(|entry| entry.path()).collect();
            found.sort();
            for path in found {
                if path.extension().is_some_and(|extension| extension == "zeno") {
                    programs.push(path);
                } else if path.join("main.zeno").exists() {
                    programs.push(path.join("main.zeno"));
                }
            }
        }
        let mut tried = 0;
        let mut differ = Vec::new();
        for path in programs {
            let source = std::fs::read_to_string(&path).unwrap();
            let reads = ["input(", "arguments()", "read_line", "stdin"].iter().any(|word| source.contains(word))
                || path.with_extension("stdin").exists()
                || path.with_extension("args").exists()
                // A board's loop, which never ends (`blink.zeno`), and the
                // panel's, the knob's, and the network's, Modbus's, DHCP's, the HTTP caller's
                // and the page's on it, which wait for the next key, turn or frame. The
                // control loop and the drive print how many beats this
                // computer was late for, the meter's sums how long a cycle
                // took, and the image how long its sums took, which is the
                // computer's and not the program's.
                || (source.contains("\nwhile true {") && !source.contains("break"))
                || path.ends_with("panel/main.zeno")
                || path.ends_with("knob/main.zeno")
                || path.ends_with("net/main.zeno")
                || path.ends_with("modbus_tcp/main.zeno")
                || path.ends_with("dhcp/main.zeno")
                || path.ends_with("http_get/main.zeno")
                || path.ends_with("mqtt/main.zeno")
                || path.ends_with("scpi/main.zeno")
                || path.ends_with("page/main.zeno")
                || path.ends_with("loop/main.zeno")
                || path.ends_with("drive/main.zeno")
                || path.ends_with("rms/main.zeno")
                || path.ends_with("image/main.zeno")
                // A watchdog counts the computer's time between feeds, and a
                // slow computer typing the lines in one by one can starve it
                // (seen on Windows): the program's time is not what is tested.
                || std::fs::read_dir(path.parent().unwrap()).into_iter().flatten().flatten().any(|entry| {
                    std::fs::read_to_string(entry.path()).is_ok_and(|text| entry.path().extension().is_some_and(|ext| ext == "zeno") && text.contains("watchdog"))
                });
            let Some(entries) = entries_of(&source) else { continue };
            if reads {
                continue;
            }
            let folder = path.parent().unwrap().to_path_buf();
            let shown = modules::shown(&path);
            let read = |path: &str| std::fs::read_to_string(path).ok();
            let Ok(program) = modules::load_in(&folder, &shown, source.clone(), &read).program else { continue };
            let rules = checker::Rules { strict: false, one_owner: false, firmware: false };
            let (program, errors, _) = checker::checked(program, rules);
            if !errors.is_empty() {
                continue;
            }
            let ran = interpreter::run_ending(&program, true, crate::value::testing::outside());
            let typed: String = entries.iter().map(|entry| format!("{entry}\n\n")).collect();
            let (got, status) = typed_in(&folder, &typed, false);
            let same = match &ran.result {
                Ok(()) => got == ran.output && status == ran.status,
                // Stopped by an error: what was printed before it, and
                // the error. (The REPL goes on after it; a file does not.)
                // The folder a `FileError` names is the one other tests,
                // running beside this one, may have set as the program's
                // last: it is left out of both.
                Err(error) => {
                    let unplaced = |text: &str| text.split(", from the folder `").next().unwrap_or(text).to_string();
                    unplaced(&got).starts_with(&unplaced(&format!("{}error: {}\n", ran.output, error.message)))
                }
            };
            tried += 1;
            // Rule C: a line that calls a function written further down
            // in the file. Typed in, the function is not there yet.
            let later = got.lines().find_map(|line| line.strip_prefix("error: `")?.strip_suffix("` is not defined")).is_some_and(|name| {
                source.find(&format!("\nfunction {name}")).is_some_and(|declared| source[..declared].contains(name))
            });
            if !same && later {
                continue;
            }
            if !same {
                differ.push(format!("{}:\n--- zeno run\n{}{:?}\n--- zeno repl\n{got}", path.display(), ran.output, ran.result.as_ref().err().map(|error| &error.message)));
            }
        }
        assert!(tried > 40, "only {tried} programs were tried");
        assert!(differ.is_empty(), "{} of {tried} differ:\n{}", differ.len(), differ.join("\n"));
    }

    /// The entries a program is typed in as: each statement at its top,
    /// with functions, classes and enums written one after another put
    /// together, and no empty line inside an entry. `None` for a program
    /// that does not parse, or declares a name twice at its top.
    fn entries_of(source: &str) -> Option<Vec<String>> {
        let tokens = lexer::lex(source).ok()?;
        // The lines inside a text between `"""`, whose blank lines are
        // the text's own (119.6).
        let written = lexer::lex_written(source).ok()?;
        let mut in_text = HashSet::new();
        for (token, text) in written.tokens.iter().zip(&written.texts) {
            if let TokenKind::Str { lines: true, .. } = token.kind {
                in_text.extend(token.span.line + 1..=token.span.line + text.matches('\n').count());
            }
        }
        let program = crate::parser::parse(tokens).ok()?;
        let lines: Vec<&str> = source.lines().collect();
        let mut names = HashSet::new();
        for statement in &program.statements {
            let name = match &statement.kind {
                StmtKind::Let { name, .. } | StmtKind::Const { name, .. } => name.clone(),
                StmtKind::Function(function) => function.name.clone(),
                StmtKind::Class(class) => class.name.clone(),
                StmtKind::Enum(decl) => decl.name.clone(),
                _ => continue,
            };
            if !names.insert(name) {
                return None;
            }
        }
        let statements: Vec<&Stmt> = program.statements.iter().filter(|statement| !matches!(statement.kind, StmtKind::Test { .. })).collect();
        let starts: Vec<usize> = program.statements.iter().map(|statement| statement.span.line).collect();
        let declares = |statement: &Stmt| matches!(statement.kind, StmtKind::Function(_) | StmtKind::Class(_) | StmtKind::Enum(_));
        let mut entries: Vec<String> = Vec::new();
        let mut last_declared = false;
        for statement in statements {
            let from = statement.span.line;
            let to = starts.iter().copied().find(|start| *start > from).unwrap_or(lines.len() + 1);
            let text: Vec<&str> = (from..to).filter(|at| !lines[at - 1].trim().is_empty() || in_text.contains(at)).map(|at| lines[at - 1]).collect();
            let text = text.join("\n");
            match (declares(statement) && last_declared, entries.last_mut()) {
                (true, Some(entry)) => {
                    entry.push('\n');
                    entry.push_str(&text);
                }
                _ => entries.push(text),
            }
            last_declared = declares(statement);
        }
        Some(entries)
    }
}

/// A function the checker writes, named as no program can name one: one
/// for an enum's numbers (`Mode..number`) or a copy of a generic written
/// as a function of its own (`total[Money]`, 125.2).
fn is_made(name: &str) -> bool {
    name.contains("..") || name.contains('[')
}

/// The name of a function, or of a copy of a generic class (129.4), that
/// the checker wrote, if the statement is one.
fn made_name(statement: &Stmt) -> Option<&str> {
    match &statement.kind {
        StmtKind::Function(function) if is_made(&function.name) => Some(&function.name),
        StmtKind::Class(class) if class.name.contains('[') => Some(&class.name),
        _ => None,
    }
}
