//! `zeno lsp`: the language server. An editor starts it, and from then
//! on the editor shows the mistakes in a Zeno file as it is typed, and
//! lays the file out on request.
//!
//! The Language Server Protocol is how an editor and a language talk.
//! The editor starts `zeno lsp` and writes messages to its input: "this
//! file was opened", "this file now reads so", "format this file". The
//! server writes messages back: "these are the mistakes in that file".
//! Every editor that speaks the protocol (VS Code, Neovim, Helix, Zed,
//! Emacs and others) can then work with Zeno, with no code written for
//! any one of them.
//!
//! A message is JSON (`json.rs`), with one header line ahead of it that
//! says how many bytes it is. This file has three parts:
//!
//! 1. **The server**: what it knows (the files that are open) and what
//!    it does with each message. It reads no input and writes no
//!    output itself, so the tests can hand it messages directly.
//! 2. **Checking**: an open file is checked as `zeno check` checks it,
//!    from the text in the editor and not the text on disk.
//! 3. **The wire**: reading a message from the input, and writing one.
//!
//! See docs/lsp.md for a walk through this file.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::checker;
use crate::error::Error;
use crate::format;
use crate::json::Json;
use crate::lexer;
use crate::modules;
use crate::package;
use crate::token::{Span, Token, TokenKind};
use crate::uses;

// ---------------------------------------------------------------- The server

/// One mistake, as an editor shows it.
#[derive(Debug, Clone, PartialEq)]
struct Diagnostic {
    /// Lines and characters, counted from 0 as the protocol counts them.
    line: usize,
    from: usize,
    to: usize,
    message: String,
}

#[derive(Default)]
pub struct Server {
    /// The text of each file that is open in the editor, by its path.
    open: BTreeMap<String, String>,
    /// The address the editor knows each open file by.
    uris: HashMap<String, String>,
    /// The mistakes the editor was last told of, by the file's path.
    /// A file is told of again only when its mistakes have changed.
    shown: BTreeMap<String, Vec<Diagnostic>>,
    /// The folder the editor has open, if it said. A program's folder
    /// is not looked for above it.
    workspace: Option<PathBuf>,
    /// The editor has asked the server to stop.
    stopping: bool,
}

impl Server {
    /// Take one message from the editor, and give the messages to send
    /// back.
    pub fn handle(&mut self, message: &Json) -> Vec<Json> {
        let method = message.get("method").and_then(Json::as_str).unwrap_or("");
        // A request has an `id` and wants an answer. A notification has none.
        let id = message.get("id");
        let params = message.get("params").unwrap_or(&Json::Null);
        let answer = |result: Json| match id {
            Some(id) => vec![Json::object([("jsonrpc", Json::text("2.0")), ("id", id.clone()), ("result", result)])],
            None => Vec::new(),
        };
        let uri = params.at(&["textDocument", "uri"]).and_then(Json::as_str);

        match method {
            "initialize" => {
                self.workspace = params.get("rootUri").and_then(Json::as_str).and_then(path_of).map(PathBuf::from);
                answer(Json::object([
                    (
                        "capabilities",
                        Json::object([
                            // The editor says when a file is opened and
                            // closed, and sends its whole text at every change.
                            ("textDocumentSync", Json::object([("openClose", Json::Bool(true)), ("change", Json::number(1))])),
                            ("documentFormattingProvider", Json::Bool(true)),
                            ("definitionProvider", Json::Bool(true)),
                            ("hoverProvider", Json::Bool(true)),
                            // Every use of a name, and renaming it, with
                            // a refusal shown before a new name is typed
                            // (13.6).
                            ("referencesProvider", Json::Bool(true)),
                            ("renameProvider", Json::object([("prepareProvider", Json::Bool(true))])),
                            // Asked for after a dot as well as by the
                            // editor's own key; nothing is left to work
                            // out later for one item.
                            (
                                "completionProvider",
                                Json::object([
                                    ("triggerCharacters", Json::List(vec![Json::text(".")])),
                                    ("resolveProvider", Json::Bool(false)),
                                ]),
                            ),
                        ]),
                    ),
                    ("serverInfo", Json::object([("name", Json::text("zeno")), ("version", Json::text(env!("CARGO_PKG_VERSION")))])),
                ]))
            }
            "shutdown" => {
                self.stopping = true;
                answer(Json::Null)
            }
            "textDocument/didOpen" | "textDocument/didChange" => {
                let text = match method {
                    "textDocument/didOpen" => params.at(&["textDocument", "text"]),
                    // The whole text is sent, as the last change of the list.
                    _ => params.get("contentChanges").and_then(Json::as_list).and_then(|changes| changes.last()?.get("text")),
                };
                if let (Some(uri), Some(text)) = (uri, text.and_then(Json::as_str)) {
                    // Only programs are checked: a `zeno.package` that
                    // is open in the editor is not one.
                    if let Some(path) = path_of(uri).filter(|path| path.ends_with(".zeno")) {
                        self.uris.insert(path.clone(), uri.to_string());
                        self.open.insert(path, text.to_string());
                    }
                }
                self.publish()
            }
            "textDocument/didClose" => {
                if let Some(path) = uri.and_then(path_of) {
                    self.open.remove(&path);
                }
                self.publish()
            }
            // A file was saved: one that is not open may have changed too.
            "textDocument/didSave" => self.publish(),
            "textDocument/formatting" => {
                let source = uri.and_then(path_of).and_then(|path| self.open.get(&path));
                let edits = match source.map(|source| (source, format::format(source))) {
                    // One edit: the whole file, laid out.
                    Some((source, Ok(formatted))) if formatted != *source => vec![Json::object([
                        ("range", range(0, 0, source.lines().count() + 1, 0)),
                        ("newText", Json::text(formatted)),
                    ])],
                    // Laid out already, or it has a mistake, which the
                    // editor is showing.
                    _ => Vec::new(),
                };
                answer(Json::List(edits))
            }
            // "What is the name under the cursor?" and "where is it declared?"
            "textDocument/definition" | "textDocument/hover" => {
                let place = |name: &str| params.at(&["position", name]).and_then(Json::as_usize);
                let meaning = match (uri.and_then(path_of), place("line"), place("character")) {
                    (Some(path), Some(line), Some(character)) => self.meaning(&path, line, character),
                    _ => None,
                };
                answer(match (method, meaning) {
                    ("textDocument/hover", Some(meaning)) => Json::object([(
                        "contents",
                        Json::object([("kind", Json::text("plaintext")), ("value", Json::text(format!("{}: {}", meaning.written, meaning.ty)))]),
                    )]),
                    // A name of the library that is written in Zeno was
                    // declared in a file that is inside `zeno`, and an
                    // editor has no such file to open.
                    ("textDocument/definition", Some(Meaning { declared: Some((path, ..)), .. }))
                        if crate::library::PARTS.iter().any(|part| part.path == path) =>
                    {
                        Json::Null
                    }
                    ("textDocument/definition", Some(Meaning { declared: Some((path, line, character)), .. })) => {
                        let uri = self.uris.get(&path).cloned().unwrap_or_else(|| uri_of(&path));
                        Json::object([("uri", Json::text(uri)), ("range", range(line, character, line, character))])
                    }
                    // Not a name, or one that comes with Zeno.
                    _ => Json::Null,
                })
            }
            // "Where is this name used?" (13.6)
            "textDocument/references" => {
                let with_declaration = params.at(&["context", "includeDeclaration"]) != Some(&Json::Bool(false));
                let found = self.at_position(params).and_then(|(starts, place)| uses::Record::of(&starts.borrow()).at(&place));
                let places: Vec<Json> = match found {
                    Some(Ok(thing)) => {
                        let declared = thing.declarations.iter().filter(|_| with_declaration);
                        declared.chain(&thing.uses).filter_map(|place| self.location(place, &thing.name)).collect()
                    }
                    _ => Vec::new(),
                };
                answer(Json::List(places))
            }
            // "May this be renamed?", before a new name is typed, and then
            // "rename it". A refusal is an error the editor shows.
            "textDocument/prepareRename" | "textDocument/rename" => {
                let Some((starts, place)) = self.at_position(params) else { return answer(Json::Null) };
                let starts = starts.borrow();
                let new = params.get("newName").and_then(Json::as_str);
                let result = match (method, new) {
                    ("textDocument/rename", Some(new)) => uses::rename(&starts, &place, new).map(|edits| self.workspace_edit(&edits)),
                    ("textDocument/rename", None) => Err("a rename needs a new name".to_string()),
                    _ => uses::prepare(&uses::Record::of(&starts), &place).map(|thing| {
                        let covers = |at: &&uses::Place| at.path == place.path && at.line == place.line && at.col <= place.col;
                        let at = thing.places().filter(covers).max_by_key(|at| at.col).cloned().unwrap_or(place.clone());
                        Json::object([("range", self.range_of(&at, &thing.name)), ("placeholder", Json::text(thing.name.clone()))])
                    }),
                };
                match (result, id) {
                    (Ok(result), _) => answer(result),
                    (Err(why), Some(id)) => vec![refusal(id, &why)],
                    (Err(_), None) => Vec::new(),
                }
            }
            // "What can stand here?" (13.5)
            "textDocument/completion" => {
                let place = |name: &str| params.at(&["position", name]).and_then(Json::as_usize);
                let items = match (uri.and_then(path_of), place("line"), place("character")) {
                    (Some(path), Some(line), Some(character)) => self.completion(&path, line, character),
                    _ => Vec::new(),
                };
                let items = items
                    .into_iter()
                    .enumerate()
                    .map(|(place, item)| {
                        Json::object([
                            ("label", Json::text(item.name)),
                            ("kind", Json::number(protocol_kind(item.kind))),
                            ("detail", Json::text(item.ty)),
                            // The nearest first, as the checker gave them.
                            ("sortText", Json::text(format!("{place:05}"))),
                        ])
                    })
                    .collect();
                answer(Json::object([("isIncomplete", Json::Bool(false)), ("items", Json::List(items))]))
            }
            _ => match id {
                // A request this server has no answer to gets told so.
                // Anything else the editor mentions in passing is let go.
                Some(id) if !method.is_empty() => vec![Json::object([
                    ("jsonrpc", Json::text("2.0")),
                    ("id", id.clone()),
                    (
                        "error",
                        Json::object([
                            ("code", Json::Number(-32601.0)),
                            ("message", Json::text(format!("`zeno lsp` has no answer to `{method}`"))),
                        ]),
                    ),
                ])],
                _ => Vec::new(),
            },
        }
    }

    /// Check every open file, and tell the editor of each file whose
    /// mistakes are not the ones it was last told of.
    fn publish(&mut self) -> Vec<Json> {
        let mut now: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();
        for path in self.open.keys() {
            now.entry(path.clone()).or_default();
            for (file, diagnostic) in self.check(path) {
                let found = now.entry(file).or_default();
                // Two open files can lead to one mistake in a third.
                if !found.contains(&diagnostic) {
                    found.push(diagnostic);
                }
            }
        }
        // A file that had mistakes and has none now is told so.
        for path in self.shown.keys() {
            now.entry(path.clone()).or_default();
        }

        let mut messages = Vec::new();
        for (path, diagnostics) in &now {
            if self.shown.get(path) == Some(diagnostics) {
                continue;
            }
            let uri = self.uris.get(path).cloned().unwrap_or_else(|| uri_of(path));
            let list = diagnostics
                .iter()
                .map(|found| {
                    Json::object([
                        ("range", range(found.line, found.from, found.line, found.to)),
                        ("severity", Json::number(1)), // an error
                        ("source", Json::text("zeno")),
                        ("message", Json::text(found.message.clone())),
                    ])
                })
                .collect();
            messages.push(Json::object([
                ("jsonrpc", Json::text("2.0")),
                ("method", Json::text("textDocument/publishDiagnostics")),
                ("params", Json::object([("uri", Json::text(uri)), ("diagnostics", Json::List(list))])),
            ]));
        }
        now.retain(|path, diagnostics| !diagnostics.is_empty() || self.open.contains_key(path));
        self.shown = now;
        messages
    }

    // ------------------------------------------------------------- Checking

    /// The text of a file: what the editor has, or else what the disk has.
    fn read(&self, path: &str) -> Option<String> {
        self.open.get(path).cloned().or_else(|| std::fs::read_to_string(path).ok())
    }

    /// The folder of the program a file belongs to: the nearest folder,
    /// from the file's own upward, that has a `zeno.package` or a
    /// `main.zeno` in it. With neither anywhere, the file's own folder.
    ///
    /// `zeno run` is given the file a program starts in, and takes that
    /// file's folder. An editor opens any file of a program, so the
    /// server has to work the folder out.
    fn folder_of(&self, path: &str) -> PathBuf {
        let own = Path::new(path).parent().unwrap_or(Path::new("")).to_path_buf();
        let mut folder = own.clone();
        loop {
            let has = |name: &str| self.read(&crate::modules::shown(&folder.join(name))).is_some();
            if has(package::FILE) || has("main.zeno") {
                return folder;
            }
            if self.workspace.as_ref() == Some(&folder) || !folder.pop() || folder.as_os_str().is_empty() {
                return own;
            }
        }
    }

    /// The mistakes in the program that the open file `path` is a file
    /// of, each with the file it is in.
    fn check(&self, path: &str) -> Vec<(String, Diagnostic)> {
        let source = self.open[path].clone();
        let read = |path: &str| self.read(path);
        let loaded = modules::load_in(&self.folder_of(path), path, source, &read);
        let errors = match &loaded.program {
            Ok(program) => checker::check_by(program, checker::Rules { strict: false, one_owner: false, firmware: false }).0,
            Err(errors) => errors.clone(),
        };
        errors
            .iter()
            .filter_map(|error| {
                let file = loaded.files.get(error.span.file())?;
                Some((file.path.clone(), diagnostic(error, &file.source)))
            })
            .collect()
    }
}

/// What a name in an open file means: how it is written there, its
/// type, and where it was declared (the file, and the line and character
/// as the protocol counts them).
struct Meaning {
    written: String,
    ty: String,
    declared: Option<(String, usize, usize)>,
}

impl Server {
    /// The meaning of the name at a place in the open file `path`, if a
    /// name stands there and the checker knows what it is.
    ///
    /// The checker does the work: it notes every place a name is used,
    /// with what the name means there (`checker::Use`). This looks up
    /// the place the editor asked about. Nothing is guessed from how a
    /// name is spelled, so a name a function declares for itself is never
    /// taken for one at the top of the file.
    fn meaning(&self, path: &str, line: usize, character: usize) -> Option<Meaning> {
        let source = self.open.get(path)?;
        // The name under the cursor, and the name its line of dots
        // begins with: `shapes` for the `area` of `shapes.area`.
        let written = lexer::lex_written(source).ok()?;
        let text: Vec<char> = source.lines().nth(line)?.chars().collect();
        let col = 1 + chars_in(&text, character);
        let on = |place: usize| {
            let token = &written.tokens[place];
            let width = written.texts[place].chars().count();
            token.span.line == line + 1 && token.span.col <= col && col < token.span.col + width.max(1)
        };
        let here = (0..written.tokens.len()).find(|&place| on(place))?;
        let TokenKind::Ident(word) = &written.tokens[here].kind else { return None };
        let mut first = here;
        while first >= 2 && written.tokens[first - 1].kind == TokenKind::Dot && matches!(written.tokens[first - 2].kind, TokenKind::Ident(_)) {
            first -= 2;
        }

        let read = |path: &str| self.read(path);
        let loaded = modules::load_in(&self.folder_of(path), path, source.clone(), &read);
        let program = loaded.program.as_ref().ok()?;
        let uses = checker::check_by(program, checker::Rules { strict: false, one_owner: false, firmware: false }).1.uses();
        // The open file is the first file, so its positions are as written.
        // A name of a module is one name in the joined program, and it
        // stands where its line of dots begins.
        let found = [here, first].into_iter().find_map(|place| {
            let at = written.tokens[place].span;
            uses.iter().find(|used| used.at.shown() == at && crate::ast::shown_name(&used.name) == word)
        })?;
        let declared = found.declared.map(crate::token::Span::shown).and_then(|span| {
            let file = loaded.files.get(span.file())?;
            let line = span.line_in_file().checked_sub(1)?;
            let text: Vec<char> = file.source.lines().nth(line)?.chars().collect();
            let character = text.iter().take(span.col.saturating_sub(1)).map(|c| c.len_utf16()).sum();
            Some((file.path.clone(), line, character))
        });
        Some(Meaning { written: word.clone(), ty: found.ty.clone(), declared })
    }
}

/// What `uses.rs` is given to load a program from: its folder, its
/// starts, and how a file is read. Built by `Server::at_position`.
struct Loading<'a> {
    folder: PathBuf,
    starts: Vec<String>,
    others: Vec<String>,
    read: Box<dyn Fn(&str) -> Option<String> + 'a>,
}

impl<'a> Loading<'a> {
    fn borrow(&self) -> uses::Starts<'_> {
        uses::Starts { folder: &self.folder, starts: self.starts.clone(), others: self.others.clone(), read: &*self.read }
    }
}

impl Server {
    /// The program a file belongs to, and the place an editor's request
    /// names in it: `position` in the file `textDocument`.
    fn at_position(&self, params: &Json) -> Option<(Loading<'_>, uses::Place)> {
        let path = params.at(&["textDocument", "uri"]).and_then(Json::as_str).and_then(path_of)?;
        let line = params.at(&["position", "line"]).and_then(Json::as_usize)?;
        let character = params.at(&["position", "character"]).and_then(Json::as_usize)?;
        let text: Vec<char> = self.read(&path)?.lines().nth(line)?.chars().collect();
        let place = uses::Place { path: path.clone(), line: line + 1, col: 1 + chars_in(&text, character) };
        let folder = self.folder_of(&path);
        let starts = self.starts(&folder, &path);
        // Every other file of the folder, which may be a program of its
        // own that uses the same module (`examples/` is laid out so).
        let others = self.files_in(&folder);
        Some((Loading { folder, starts, others, read: Box::new(move |path: &str| self.read(path)) }, place))
    }

    /// The files a program is loaded from, to find every use of a name
    /// (13.6, point 1): the `main.zeno` of its folder; in a package, which
    /// has none, every file of the folder; the file the editor asks
    /// about; and every file of the program that holds a test, so that a
    /// name used in a test is seen (plan Changes 7.5).
    fn starts(&self, folder: &Path, path: &str) -> Vec<String> {
        let mut starts = Vec::new();
        let files = self.files_in(folder);
        let main = modules::shown(&folder.join("main.zeno"));
        if self.read(&main).is_some() {
            starts.push(main);
        } else if self.read(&modules::shown(&folder.join(package::FILE))).is_some() {
            starts.extend(files.iter().cloned());
        }
        starts.push(path.to_string());
        for file in &files {
            let tests = self.read(file).and_then(|text| lexer::lex(&text).ok()).is_some_and(|tokens| {
                tokens.windows(2).any(|pair| {
                    matches!(&pair[0].kind, TokenKind::Ident(word) if word == "test")
                        && pair[0].span.col == 1
                        && matches!(pair[1].kind, TokenKind::Str { .. })
                })
            });
            if tests {
                starts.push(file.clone());
            }
        }
        let mut seen = std::collections::HashSet::new();
        starts.retain(|start| seen.insert(start.clone()));
        starts
    }

    /// Every `.zeno` file of a program's folder and the folders inside it,
    /// open or on the disk, but for the packages it needs.
    fn files_in(&self, folder: &Path) -> Vec<String> {
        let mut files: Vec<String> = Vec::new();
        let mut folders = vec![folder.to_path_buf()];
        while let Some(here) = folders.pop() {
            let Ok(entries) = std::fs::read_dir(&here) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if path.is_dir() && !name.starts_with('.') && !(here == folder && name == package::FOLDER) {
                    folders.push(path);
                } else if name.ends_with(".zeno") {
                    files.push(modules::shown(&path));
                }
            }
        }
        let inside = modules::shown(folder);
        let packages = modules::shown(&folder.join(package::FOLDER));
        for path in self.open.keys() {
            let below = path.strip_prefix(&inside).is_some_and(|rest| rest.starts_with('/'));
            if below && !path.starts_with(&format!("{packages}/")) && !files.contains(path) {
                files.push(path.clone());
            }
        }
        files.sort();
        files
    }

    /// A place as the protocol gives one: the line and character counted
    /// from 0, and a character in UTF-16.
    fn range_of(&self, place: &uses::Place, name: &str) -> Json {
        let text: Vec<char> = self.read(&place.path).and_then(|text| text.lines().nth(place.line - 1).map(|line| line.chars().collect())).unwrap_or_default();
        let utf16 = |upto: usize| text.iter().take(upto).map(|c| c.len_utf16()).sum::<usize>();
        let from = place.col - 1;
        let to = from + name.chars().count();
        range(place.line - 1, utf16(from), place.line - 1, utf16(to))
    }

    fn location(&self, place: &uses::Place, name: &str) -> Option<Json> {
        // A file of the library written in Zeno is inside `zeno`, and an
        // editor has no such file to open.
        if crate::library::PARTS.iter().any(|part| part.path == place.path) {
            return None;
        }
        let uri = self.uris.get(&place.path).cloned().unwrap_or_else(|| uri_of(&place.path));
        Some(Json::object([("uri", Json::text(uri)), ("range", self.range_of(place, name))]))
    }

    /// The edits of a rename, file by file, as the editor makes them.
    fn workspace_edit(&self, edits: &[uses::Edit]) -> Json {
        let mut by_file: BTreeMap<String, Vec<Json>> = BTreeMap::new();
        for edit in edits {
            let uri = self.uris.get(&edit.at.path).cloned().unwrap_or_else(|| uri_of(&edit.at.path));
            let old: String = std::iter::repeat('x').take(edit.old).collect();
            by_file
                .entry(uri)
                .or_default()
                .push(Json::object([("range", self.range_of(&edit.at, &old)), ("newText", Json::text(edit.new.clone()))]));
        }
        Json::object([("changes", Json::Object(by_file.into_iter().map(|(uri, edits)| (uri, Json::List(edits))).collect()))])
    }
}

/// The answer to a request that is refused, with the reason, which the
/// editor shows.
fn refusal(id: &Json, why: &str) -> Json {
    Json::object([
        ("jsonrpc", Json::text("2.0")),
        ("id", id.clone()),
        ("error", Json::object([("code", Json::Number(-32803.0)), ("message", Json::text(why))])),
    ])
}

impl Server {
    /// What can stand at a place in the open file `path` (13.5). The
    /// name `modules::HERE` is put among the tokens where the cursor is,
    /// in place of the word being typed, and the brackets the line left
    /// open are closed. The program is loaded and checked from those
    /// tokens, and the checker says what it found where it met the name.
    /// If the file still does not parse, there is no answer: nothing is
    /// guessed (9.11). The mistakes the editor is shown come from the
    /// text as it is, and not from this.
    fn completion(&self, path: &str, line: usize, character: usize) -> Vec<checker::Item> {
        let Some(source) = self.open.get(path) else { return Vec::new() };
        let Some(text) = source.lines().nth(line).or(if line == source.lines().count() { Some("") } else { None }) else {
            return Vec::new();
        };
        let col = 1 + chars_in(&text.chars().collect::<Vec<_>>(), character);
        // After the name of a packed class comes its order (decision 72),
        // which is no name a scope holds.
        let before: String = text.chars().take(col - 1).collect();
        let words: Vec<&str> = before.split_whitespace().collect();
        let typing = !before.ends_with(char::is_whitespace);
        let order_next = match (words.as_slice(), typing) {
            (["packed", "class", _], false) | (["packed", "class", _, "low" | "high"], true) => true,
            (["packed", "class", _, word], true) => "low".starts_with(word) || "high".starts_with(word),
            _ => false,
        };
        if order_next {
            return [
                ("low first", "the first field in the lowest bits, the lowest byte first: a register"),
                ("high first", "the first field in the highest bits, the highest byte first: a frame"),
            ]
            .into_iter()
            .map(|(name, ty)| checker::Item { name: name.to_string(), kind: checker::ItemKind::Keyword, ty: ty.to_string() })
            .collect();
        }
        let read = |path: &str| self.read(path);
        // First the file as it is, with only the name put in: a bracket
        // the line leaves open may be closed on a line below. Only if that
        // does not parse, the brackets are closed at the cursor's line.
        let load = |tokens: Vec<Token>| modules::load_mended(&self.folder_of(path), path, source.clone(), tokens, &read);
        let as_it_is = lexer::lex(source).ok().map(|tokens| load(with_here(tokens, line + 1, col)));
        let loaded = match as_it_is {
            Some(loaded) if loaded.program.is_ok() => loaded,
            _ => match mended(source, line + 1, col) {
                Some(tokens) => load(tokens),
                None => return Vec::new(),
            },
        };
        let Ok(program) = &loaded.program else { return Vec::new() };
        let types = checker::check_by(program, checker::Rules { strict: false, one_owner: false, firmware: false }).1;
        let Some(found) = types.completion else { return Vec::new() };
        let reached = &loaded.reached;
        let mut items = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut offer = |items: &mut Vec<checker::Item>, item: checker::Item| {
            if seen.insert(item.name.clone()) {
                items.push(item);
            }
        };
        // After a dot: what the value in front of it has, and for a
        // module of the program, what it gives (the checker knows each
        // by its full name).
        if found.members.is_some() || reached.members.is_some() {
            for item in found.members.unwrap_or_default() {
                offer(&mut items, item);
            }
            for full in reached.members.iter().flatten() {
                if let Some(item) = found.scope.iter().find(|item| item.name == *full) {
                    let name = full.rsplit('.').next().unwrap_or(full).to_string();
                    offer(&mut items, checker::Item { name, ..item.clone() });
                }
            }
            return items;
        }
        // Anywhere else: what the scopes have, as the file writes it. A
        // name of another module is written so only if the file imports
        // it with `from`; the modules the file imports whole come after.
        for item in found.scope {
            let written = match item.name.contains('.') {
                false => Some(item.name.clone()),
                true => reached.names.iter().find(|(_, full)| *full == item.name).map(|(written, _)| written.clone()),
            };
            if let Some(name) = written {
                offer(&mut items, checker::Item { name, ..item });
            }
        }
        for (written, _) in &reached.modules {
            let first = written.split('.').next().unwrap_or(written).to_string();
            let ty = format!("the module {written}");
            offer(&mut items, checker::Item { name: first, kind: checker::ItemKind::Module, ty });
        }
        items
    }
}

/// `tokens` with `modules::HERE` at line `line` and column `col`
/// (counted from 1), in place of the word the cursor touches: `port.wr`
/// with the cursor after `wr`, inside it or in front of it, as an editor
/// replaces that word.
fn with_here(mut tokens: Vec<Token>, line: usize, col: usize) -> Vec<Token> {
    let here = Token { kind: TokenKind::Ident(modules::HERE.to_string()), span: Span { line, col } };
    let at = tokens.iter().position(|token| token.span.line > line || (token.span.line == line && token.span.col >= col));
    let at = at.unwrap_or(tokens.len());
    let touches = |place: usize, ends_at: bool| {
        tokens.get(place).is_some_and(|token| match &token.kind {
            TokenKind::Ident(word) if token.span.line == line => match ends_at {
                true => token.span.col < col && col <= token.span.col + word.chars().count(),
                false => token.span.col == col,
            },
            _ => false,
        })
    };
    match at.checked_sub(1).filter(|&before| touches(before, true)) {
        Some(before) => tokens[before] = here,
        None if touches(at, false) => tokens[at] = here,
        None => tokens.insert(at, here),
    }
    tokens
}

/// The tokens of an open file, with `modules::HERE` at the cursor (see
/// `with_here`) and the brackets left open by the lines up to there
/// closed at the end of the cursor's line. The lines up to the cursor's
/// and the lines after it are read apart, so that a bracket left open
/// stops at the end of that line: inside a bracket the lexer writes no
/// line breaks. `None` if either cannot be read.
fn mended(source: &str, line: usize, col: usize) -> Option<Vec<Token>> {
    let lines: Vec<&str> = source.lines().collect();
    let head = lines.iter().take(line).map(|line| format!("{line}\n")).collect::<String>();
    let tail = lines.iter().skip(line).map(|line| format!("{line}\n")).collect::<String>();
    let mut tokens = lexer::lex(&head).ok()?;
    tokens.pop_if(|token| token.kind == TokenKind::Eof);
    let mut tokens = with_here(tokens, line, col);
    // What the lines up to the cursor left open, closed in turn, before
    // the line break that ends the cursor's line.
    let mut open = Vec::new();
    for token in &tokens {
        match token.kind {
            TokenKind::LParen => open.push(TokenKind::RParen),
            TokenKind::LBracket => open.push(TokenKind::RBracket),
            TokenKind::RParen | TokenKind::RBracket => drop(open.pop()),
            _ => {}
        }
    }
    let end = Span { line, col: col + 1 };
    let ends_line = tokens.last().is_some_and(|token| token.kind == TokenKind::Newline);
    let newline = if ends_line && !open.is_empty() { tokens.pop() } else { None };
    while let Some(close) = open.pop() {
        tokens.push(Token { kind: close, span: end });
    }
    // The cursor's line ends with a line break: the one the lexer wrote,
    // or one put in where it wrote none (a line that holds only the
    // cursor, or a bracket left open). The line break that ends the line
    // before is the line before's.
    match newline {
        Some(newline) => tokens.push(newline),
        None if !tokens.last().is_some_and(|token| token.kind == TokenKind::Newline && token.span.line >= line) => {
            tokens.push(Token { kind: TokenKind::Newline, span: end })
        }
        None => {}
    }
    tokens.extend(lexer::lex_after(&tail, line).ok()?);
    Some(tokens)
}

/// The number the Language Server Protocol gives each kind of item.
fn protocol_kind(kind: checker::ItemKind) -> usize {
    use checker::ItemKind::*;
    match kind {
        Method => 2,
        Function => 3,
        Field => 5,
        Variable => 6,
        Class => 7,
        Interface => 8,
        Module => 9,
        Enum => 13,
        EnumMember => 20,
        Keyword => 14,
    }
}

/// How many characters of a line come before the place an editor calls
/// `character`. The editor counts as UTF-16 does, where a character
/// outside the first 65,536 is two.
fn chars_in(line: &[char], character: usize) -> usize {
    let mut units = 0;
    line.iter().take_while(|c| {
        units += c.len_utf16();
        units <= character
    }).count()
}

/// A mistake as an editor shows it: from where it is to the end of the
/// word there.
fn diagnostic(error: &Error, source: &str) -> Diagnostic {
    let line = error.span.line_in_file().saturating_sub(1);
    let text: Vec<char> = source.lines().nth(line).unwrap_or("").chars().collect();
    let from = error.span.col.saturating_sub(1).min(text.len());
    let word = text[from..].iter().take_while(|c| c.is_alphanumeric() || **c == '_').count();
    let to = (from + word.max(1)).min(text.len().max(from + 1));
    // The protocol counts a character as a text in UTF-16 would: most
    // are one, and those outside the first 65,536 are two.
    let utf16 = |upto: usize| text.iter().take(upto).map(|c| c.len_utf16()).sum();
    let message = match &error.note {
        Some(note) => format!("{}\n{note}", error.message),
        None => error.message.clone(),
    };
    Diagnostic { line, from: utf16(from), to: utf16(to), message }
}

fn range(from_line: usize, from: usize, to_line: usize, to: usize) -> Json {
    let place = |line: usize, character: usize| Json::object([("line", Json::number(line)), ("character", Json::number(character))]);
    Json::object([("start", place(from_line, from)), ("end", place(to_line, to))])
}

/// The path of the file an address names: `file:///home/me/a%20b.zeno`
/// is `/home/me/a b.zeno`. `None` for an address that is not a file's.
fn path_of(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut path = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        match (bytes[at], bytes.get(at + 1).copied().and_then(hex), bytes.get(at + 2).copied().and_then(hex)) {
            (b'%', Some(high), Some(low)) => {
                path.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, _, _) => {
                path.push(byte);
                at += 1;
            }
        }
    }
    let path = String::from_utf8(path).ok()?;
    // On Windows the address is `file:///C:/work/a.zeno`.
    let drive = path.as_bytes().get(2) == Some(&b':') && path.starts_with('/');
    Some(if drive { path[1..].to_string() } else { path })
}

/// The address of a file, from its path.
fn uri_of(path: &str) -> String {
    let mut uri = String::from("file://");
    if !path.starts_with('/') {
        uri.push('/');
    }
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => uri.push(byte as char),
            b'\\' => uri.push('/'),
            byte => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

// ------------------------------------------------------------------ The wire

/// Read one message: header lines, an empty line, and then as many
/// bytes of JSON as the `Content-Length` header said. `None` when the
/// input has ended.
fn read_message(input: &mut impl BufRead) -> Option<Json> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") {
                length = value.trim().parse::<usize>().ok();
            }
        }
    }
    // A message with no length, or one past 64 MB, is passed over: an
    // editor that sends one is wrong, and the server stays (audit TOOLS-8).
    const LONGEST: usize = 64 << 20;
    let Some(length) = length else {
        return Some(Json::Null);
    };
    if length > LONGEST {
        io::copy(&mut (&mut *input).take(length as u64), &mut io::sink()).ok()?;
        return Some(Json::Null);
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body).ok()?;
    // A message that is not JSON is passed over, not the end of the talk.
    Some(Json::parse(&String::from_utf8_lossy(&body)).unwrap_or(Json::Null))
}

fn write_message(output: &mut impl Write, message: &Json) -> io::Result<()> {
    let body = message.write();
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()
}

/// `zeno lsp`: answer the editor until it says `exit`.
pub fn run() -> ExitCode {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut server = Server::default();
    while let Some(message) = read_message(&mut input) {
        if message.get("method").and_then(Json::as_str) == Some("exit") {
            break;
        }
        for reply in server.handle(&message) {
            if write_message(&mut output, &reply).is_err() {
                return ExitCode::FAILURE;
            }
        }
    }
    // The protocol: leaving without having been asked to stop is a failure.
    match server.stopping {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> Json {
        Json::parse(text).expect("the test's message is JSON")
    }

    /// The editor opens a file, or changes one that is open.
    fn open(server: &mut Server, name: &str, text: &str) -> Vec<Json> {
        server.handle(&Json::object([
            ("jsonrpc", Json::text("2.0")),
            ("method", Json::text("textDocument/didOpen")),
            ("params", Json::object([("textDocument", Json::object([("uri", Json::text(format!("file:///work/{name}"))), ("text", Json::text(text))]))])),
        ]))
    }

    /// What the server told the editor: each file, and its mistakes as
    /// `line:from-to message`.
    fn told(messages: &[Json]) -> Vec<(String, Vec<String>)> {
        messages
            .iter()
            .map(|message| {
                assert_eq!(message.get("method").and_then(Json::as_str), Some("textDocument/publishDiagnostics"));
                let uri = message.at(&["params", "uri"]).and_then(Json::as_str).unwrap().to_string();
                let found = message.at(&["params", "diagnostics"]).and_then(Json::as_list).unwrap();
                let lines = found
                    .iter()
                    .map(|found| {
                        let number = |path: &[&str]| found.at(path).and_then(Json::as_usize).unwrap();
                        format!(
                            "{}:{}-{} {}",
                            number(&["range", "start", "line"]),
                            number(&["range", "start", "character"]),
                            number(&["range", "end", "character"]),
                            found.get("message").and_then(Json::as_str).unwrap()
                        )
                    })
                    .collect();
                (uri, lines)
            })
            .collect()
    }

    #[test]
    fn the_server_says_what_it_can_do() {
        let mut server = Server::default();
        let reply = server.handle(&message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"rootUri":"file:///work"}}"#));
        assert_eq!(reply.len(), 1);
        assert_eq!(reply[0].get("id").and_then(Json::as_usize), Some(1));
        let can = reply[0].at(&["result", "capabilities"]).unwrap();
        assert_eq!(can.at(&["textDocumentSync", "change"]).and_then(Json::as_usize), Some(1));
        assert_eq!(can.get("documentFormattingProvider"), Some(&Json::Bool(true)));
        assert_eq!(can.get("referencesProvider"), Some(&Json::Bool(true)));
        assert_eq!(can.at(&["renameProvider", "prepareProvider"]), Some(&Json::Bool(true)));
        assert_eq!(server.workspace, Some(PathBuf::from("/work")));
        // A notification gets no answer. A request it does not know gets told so.
        assert_eq!(server.handle(&message(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#)), []);
        let unknown = server.handle(&message(r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/codeLens","params":{}}"#));
        assert_eq!(unknown[0].at(&["error", "code"]), Some(&Json::Number(-32601.0)));
        let stop = server.handle(&message(r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#));
        assert_eq!(stop[0].get("result"), Some(&Json::Null));
        assert!(server.stopping);
    }

    #[test]
    fn mistakes_are_shown_as_the_file_is_typed() {
        let mut server = Server::default();
        // A mistake the type checker finds, with where the word is.
        let said = told(&open(&mut server, "main.zeno", "let count = 3\nprint(cuont + 1)\n"));
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].0, "file:///work/main.zeno");
        assert_eq!(said[0].1.len(), 1);
        assert!(said[0].1[0].starts_with("1:6-11 "), "{said:?}");
        assert!(said[0].1[0].contains("cuont"), "{said:?}");
        // The same text again changes nothing, so nothing is said.
        assert_eq!(open(&mut server, "main.zeno", "let count = 3\nprint(cuont + 1)\n"), []);
        // Fixed: the editor is told the file has no mistakes now.
        let change = Json::parse(
            r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///work/main.zeno","version":2},"contentChanges":[{"text":"let count = 3\nprint(count + 1)\n"}]}}"#,
        )
        .unwrap();
        assert_eq!(told(&server.handle(&change)), [("file:///work/main.zeno".to_string(), Vec::new())]);
        // A mistake of syntax is found before the checker runs.
        let said = told(&open(&mut server, "main.zeno", "let a = = 1\n"));
        assert_eq!(said[0].1, ["0:8-9 expected an expression, found `=`"]);
        // A character outside the first 65,536 counts as two.
        let said = told(&open(&mut server, "main.zeno", "print(\"\u{1F600}\", nope)\n"));
        assert!(said[0].1[0].starts_with("0:12-16 "), "{said:?}");
    }

    #[test]
    fn a_program_in_several_files_is_checked_from_the_editor_s_text() {
        let mut server = Server::default();
        // `shapes.zeno` is not on any disk. It is open in the editor.
        assert_eq!(told(&open(&mut server, "shapes.zeno", "function area(side: int) -> int {\n    return side * side\n}\n")).len(), 1);
        let said = told(&open(&mut server, "main.zeno", "import shapes\nprint(shapes.area(\"two\"))\n"));
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].1[0].starts_with("1:18-19 "), "{said:?}");
        // A mistake in the imported file is shown in that file, once,
        // though both open files lead to it.
        let said = told(&open(&mut server, "shapes.zeno", "function area(side: int) -> int {\n    return side * sid\n}\n"));
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0].0, "file:///work/shapes.zeno");
        assert_eq!(said[0].1.len(), 1, "{said:?}");
        assert!(said[0].1[0].starts_with("1:18-21 "), "{said:?}");

        // A file in a folder below is a file of the program above it:
        // the folder that has `main.zeno` is the program's.
        let mut server = Server::default();
        open(&mut server, "main.zeno", "print(\"the program starts here\")\n");
        open(&mut server, "drivers/pins.zeno", "let tx = 4\n");
        let said = told(&open(&mut server, "drivers/uart.zeno", "import drivers.pins\nprint(drivers.pins.tx)\n"));
        assert_eq!(said, [("file:///work/drivers/uart.zeno".to_string(), Vec::new())]);
        // A file that is not a Zeno program is not checked as one.
        assert_eq!(open(&mut server, "zeno.package", "package work\n"), []);
        // When the file is closed the editor is told nothing more of it.
        let close = message(r#"{"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///work/drivers/uart.zeno"}}}"#);
        assert_eq!(server.handle(&close), []);
        assert!(!server.open.contains_key("/work/drivers/uart.zeno"));
    }

    /// Ask about the place one character into the first `word` on a line
    /// of an open file: `"(p"` asks about the `p` after a bracket.
    fn ask(server: &mut Server, method: &str, name: &str, line: usize, word: &str) -> Json {
        let path = format!("/work/{name}");
        let text: Vec<char> = server.open[&path].lines().nth(line).unwrap().chars().collect();
        let col = text.iter().collect::<String>().find(word).unwrap_or_else(|| panic!("`{word}` is not on line {line}"));
        let character: usize = text.iter().collect::<String>()[..col].chars().map(char::len_utf16).sum();
        let reply = server.handle(&Json::object([
            ("jsonrpc", Json::text("2.0")),
            ("id", Json::number(9)),
            ("method", Json::text(method)),
            (
                "params",
                Json::object([
                    ("textDocument", Json::object([("uri", Json::text(format!("file:///work/{name}")))])),
                    ("position", Json::object([("line", Json::number(line)), ("character", Json::number(character + 1))])),
                ]),
            ),
        ]));
        reply[0].get("result").cloned().unwrap()
    }

    /// Where a "go to declaration" answer points: the file, line and character.
    fn points_to(answer: &Json) -> (String, usize, usize) {
        let number = |name: &str| answer.at(&["range", "start", name]).and_then(Json::as_usize).unwrap();
        (answer.get("uri").and_then(Json::as_str).unwrap().to_string(), number("line"), number("character"))
    }

    #[test]
    fn a_name_of_the_library_written_in_zeno_says_what_it_is() {
        let mut server = Server::default();
        open(&mut server, "main.zeno", "import math\nlet far = math.hypot(3.0, 4.0)\nprint(far)\n");
        let hover = ask(&mut server, "textDocument/hover", "main.zeno", 1, "hypot");
        let said = hover.at(&["contents", "value"]).and_then(Json::as_str).map(str::to_string);
        assert_eq!(said.as_deref(), Some("hypot: function(x: float, y: float) -> float"));
        // It is declared in a file that is inside `zeno`.
        assert_eq!(ask(&mut server, "textDocument/definition", "main.zeno", 1, "hypot"), Json::Null);
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 2, "far")).1, 1);
    }

    #[test]
    fn a_const_in_a_case_is_a_use_of_it() {
        // Decision 117.1: `case ACK` and a range's end name the `const`.
        let mut server = Server::default();
        let text = "const ACK: u8 = 6\nconst NINE: u8 = 0x39\nfunction kind(b: u8) -> str {\n    return match b {\n        case ACK { \"ack\" }\n        case 0x30 to NINE { \"digit\" }\n        case _ { \"other\" }\n    }\n}\nprint(kind(ACK))\n";
        open(&mut server, "main.zeno", text);
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 4, "ACK")).1, 0);
        let renamed = rename(&mut server, "main.zeno", 0, "ACK", "YES").expect("renamed");
        assert_eq!(renamed["main.zeno"], text.replace("ACK", "YES"));
        // The first rename is now the open text.
        let text = text.replace("ACK", "YES");
        let renamed = rename(&mut server, "main.zeno", 5, "NINE", "LAST").expect("renamed");
        assert_eq!(renamed["main.zeno"], text.replace("NINE", "LAST"));
    }

    #[test]
    fn the_cases_of_an_enum_are_a_use_of_the_enum_and_of_no_case() {
        // Decision 69.1: `Reply.cases` names the enum, not each case.
        let mut server = Server::default();
        let text = "enum Reply {\n    Ack\n    Nak\n}\nfor reply in Reply.cases {\n    print(reply)\n}\nprint(Reply.Ack)\n";
        open(&mut server, "main.zeno", text);
        let hover = |server: &mut Server, line: usize, word: &str| {
            ask(server, "textDocument/hover", "main.zeno", line, word).at(&["contents", "value"]).and_then(Json::as_str).map(str::to_string)
        };
        assert_eq!(hover(&mut server, 4, ".cases").as_deref(), Some("cases: list[Reply]"));
        // Renaming a case edits nothing where `cases` is written.
        let renamed = rename(&mut server, "main.zeno", 1, "Ack", "Yes").expect("renamed");
        assert_eq!(renamed["main.zeno"], text.replace("Ack", "Yes"));
        // Renaming the enum edits it there too.
        let text = text.replace("Ack", "Yes");
        let renamed = rename(&mut server, "main.zeno", 0, "Reply", "Answer").expect("renamed");
        assert_eq!(renamed["main.zeno"], text.replace("Reply", "Answer"));
    }

    #[test]
    fn a_function_that_gives_several_values_says_so() {
        // Decision 57: the first line shows what it gives, and each name
        // that receives one shows its own type.
        let mut server = Server::default();
        open(
            &mut server,
            "main.zeno",
            "function divide(a: int, b: int) -> (int, str) {\n    return a // b, str(a % b)\n}\nlet quot, rest = divide(7, 2)\nprint(quot, rest)\n",
        );
        let hover = |server: &mut Server, line: usize, word: &str| {
            ask(server, "textDocument/hover", "main.zeno", line, word).at(&["contents", "value"]).and_then(Json::as_str).map(str::to_string)
        };
        assert_eq!(hover(&mut server, 3, "divide").as_deref(), Some("divide: function(a: int, b: int) -> (int, str)"));
        assert_eq!(hover(&mut server, 4, "quot").as_deref(), Some("quot: int"));
        assert_eq!(hover(&mut server, 4, "rest").as_deref(), Some("rest: str"));
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 4, "rest")).1, 3);
    }

    /// A name a case of a value chosen by `match` gives (111) says what
    /// it is and where it was given.
    #[test]
    fn a_name_a_case_of_a_value_gives_is_known() {
        let mut server = Server::default();
        open(
            &mut server,
            "main.zeno",
            "enum Light {\n    Off\n    Blink(times: int)\n}\nlet light: Light = Blink(3)\nlet said = match light {\n    case Blink(times) { times * 2 }\n    case Off { 0 }\n}\nprint(said)\n",
        );
        let hover = |server: &mut Server, line: usize, word: &str| {
            ask(server, "textDocument/hover", "main.zeno", line, word).at(&["contents", "value"]).and_then(Json::as_str).map(str::to_string)
        };
        assert_eq!(hover(&mut server, 6, "times *").as_deref(), Some("times: int"));
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 6, "times *")).1, 6);
        assert_eq!(hover(&mut server, 9, "said").as_deref(), Some("said: int"));
    }

    #[test]
    fn a_name_says_what_it_is_and_where_it_was_declared() {
        let mut server = Server::default();
        open(&mut server, "shapes.zeno", "class Point {\n    x: int\n}\n\nfunction area(side: int) -> int {\n    return side * side\n}\n");
        open(
            &mut server,
            "main.zeno",
            "import shapes\n\
             let count = 3\n\
             function twice(count: int) -> int {\n    return count * 2\n}\n\
             print(twice(count) + shapes.area(count))\n\
             for step in [1, 2] {\n    print(step)\n}\n\
             let p = shapes.Point(1)\nprint(p.x, \"\u{1F600}\", count)\n",
        );
        let main = "file:///work/main.zeno".to_string();
        // A variable, and a function: each goes to its own line, a
        // function and a parameter to where the name is written (13.6).
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 5, "count")), (main.clone(), 1, 0));
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 5, "twice")), (main.clone(), 2, 9));
        // Inside `twice`, `count` is the parameter and not the variable
        // above it: the checker knows, and nothing is guessed.
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 3, "count")), (main.clone(), 2, 15));
        // The variable of a loop.
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 7, "step")), (main.clone(), 6, 0));
        // A name of a module goes to the module's file.
        assert_eq!(
            points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 5, "area")),
            ("file:///work/shapes.zeno".to_string(), 4, 9)
        );
        assert_eq!(
            points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 9, "Point")),
            ("file:///work/shapes.zeno".to_string(), 0, 0)
        );
        // After a character that counts as two, the place is still found.
        assert_eq!(points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 10, "count")), (main.clone(), 1, 0));

        // What a name is.
        let says = |server: &mut Server, line: usize, word: &str| {
            ask(server, "textDocument/hover", "main.zeno", line, word).at(&["contents", "value"]).and_then(Json::as_str).map(str::to_string)
        };
        assert_eq!(says(&mut server, 5, "count").as_deref(), Some("count: int"));
        assert_eq!(says(&mut server, 10, "(p").as_deref(), Some("p: shapes.Point"));
        assert_eq!(says(&mut server, 5, "twice").as_deref(), Some("twice: function(count: int) -> int"));
        assert_eq!(says(&mut server, 5, "print").as_deref(), Some("print: a function"));
        // A field says what it holds, and a method what it takes.
        assert_eq!(says(&mut server, 10, ".x").as_deref(), Some("x: int"));
        // A field goes to where it is declared (13.6).
        assert_eq!(
            points_to(&ask(&mut server, "textDocument/definition", "main.zeno", 10, ".x")),
            ("file:///work/shapes.zeno".to_string(), 1, 4)
        );
        // No answer where the server would have to guess: a word of the
        // language, a name that comes with Zeno, a module.
        assert_eq!(ask(&mut server, "textDocument/definition", "main.zeno", 1, "let"), Json::Null);
        assert_eq!(ask(&mut server, "textDocument/definition", "main.zeno", 5, "print"), Json::Null);
        assert_eq!(ask(&mut server, "textDocument/definition", "main.zeno", 5, "shapes"), Json::Null);
    }

    /// Rename the name at `word` on line `line` of the open file `name`
    /// to `new` (13.6): the texts of the files after the edits the
    /// server answered with, made as an editor makes them, or the
    /// refusal. The server's open files are changed too.
    fn rename(server: &mut Server, name: &str, line: usize, word: &str, new: &str) -> Result<BTreeMap<String, String>, String> {
        let at = |server: &mut Server, method: &str| {
            let path = format!("/work/{name}");
            let text = server.open[&path].lines().nth(line).unwrap().to_string();
            let col = text.find(word).unwrap_or_else(|| panic!("`{word}` is not on line {line}"));
            let character: usize = text[..col].chars().map(char::len_utf16).sum::<usize>() + 1;
            let mut params = vec![
                ("textDocument".to_string(), Json::object([("uri", Json::text(format!("file:///work/{name}")))])),
                ("position".to_string(), Json::object([("line", Json::number(line)), ("character", Json::number(character))])),
            ];
            if method == "textDocument/rename" {
                params.push(("newName".to_string(), Json::text(new)));
            }
            let reply = server.handle(&Json::object([
                ("jsonrpc", Json::text("2.0")),
                ("id", Json::number(4)),
                ("method", Json::text(method)),
                ("params", Json::Object(params)),
            ]));
            match reply[0].get("error") {
                Some(error) => Err(error.get("message").and_then(Json::as_str).unwrap().to_string()),
                None => Ok(reply[0].get("result").cloned().unwrap()),
            }
        };
        // The refusal is the same before the new name is typed, but for
        // what depends on the new name.
        let prepared = at(server, "textDocument/prepareRename");
        let answer = at(server, "textDocument/rename");
        if let (Err(first), Err(why)) = (&prepared, &answer) {
            assert_eq!(first, why);
        }
        let Json::Object(changes) = answer?.get("changes").cloned().unwrap() else { panic!("no changes") };
        assert!(prepared.is_ok());
        let mut texts = BTreeMap::new();
        for (uri, edits) in changes {
            let path = path_of(&uri).unwrap();
            let mut lines: Vec<Vec<char>> = server.read(&path).unwrap().split('\n').map(|line| line.chars().collect()).collect();
            let mut edits: Vec<(usize, usize, usize, String)> = edits
                .as_list()
                .unwrap()
                .iter()
                .map(|edit| {
                    let number = |end: &str, what: &str| edit.at(&["range", end, what]).and_then(Json::as_usize).unwrap();
                    assert_eq!(number("start", "line"), number("end", "line"));
                    let text = edit.get("newText").and_then(Json::as_str).unwrap().to_string();
                    (number("start", "line"), number("start", "character"), number("end", "character"), text)
                })
                .collect();
            edits.sort_by_key(|(line, from, ..)| std::cmp::Reverse((*line, *from)));
            for (line, from, to, text) in edits {
                // The texts of these tests have no character that counts
                // as two.
                lines[line].splice(from..to, text.chars());
            }
            let text = lines.iter().map(|line| line.iter().collect::<String>()).collect::<Vec<_>>().join("\n");
            server.open.insert(path.clone(), text.clone());
            texts.insert(path.trim_start_matches("/work/").to_string(), text);
        }
        Ok(texts)
    }

    /// What the program of the open `main.zeno` prints.
    fn printed(server: &Server) -> String {
        let read = |path: &str| server.read(path);
        let loaded = modules::load_in(Path::new("/work"), "/work/main.zeno", server.open["/work/main.zeno"].clone(), &read);
        let program = loaded.program.unwrap_or_else(|errors| panic!("{errors:?}"));
        // As `zeno run` runs it: checked, so a task function is steps.
        let (program, errors, _) = crate::checker::checked(program, crate::checker::Rules::default());
        assert!(errors.is_empty(), "{:?}", errors[0].message);
        let (output, result) = crate::interpreter::run_with(&program, true, crate::value::testing::outside());
        result.unwrap();
        output
    }

    /// Every use of a name, from the name or from a use (13.6).
    fn uses_of(server: &mut Server, name: &str, line: usize, word: &str) -> Vec<(String, usize, usize)> {
        let path = format!("/work/{name}");
        let text = server.open[&path].lines().nth(line).unwrap().to_string();
        let character = text.find(word).unwrap_or_else(|| panic!("`{word}` is not on line {line}")) + 1;
        let reply = server.handle(&message(&format!(
            r#"{{"jsonrpc":"2.0","id":5,"method":"textDocument/references","params":{{"textDocument":{{"uri":"file:///work/{name}"}},"position":{{"line":{line},"character":{character}}},"context":{{"includeDeclaration":true}}}}}}"#
        )));
        let mut found: Vec<(String, usize, usize)> =
            reply[0].get("result").and_then(Json::as_list).unwrap().iter().map(points_to).map(|(uri, line, at)| (uri.trim_start_matches("file:///work/").to_string(), line, at)).collect();
        found.sort();
        found
    }

    #[test]
    fn a_function_of_a_module_is_renamed_in_every_file_that_uses_it() {
        let mut server = Server::default();
        open(&mut server, "shapes.zeno", "function area(side: int) -> int {\n    return side * side\n}\n");
        open(&mut server, "report.zeno", "from shapes import area\nfunction show() {\n    print(area(3), f\"{area(4)} big\")\n}\n");
        open(&mut server, "main.zeno", "import shapes\nimport report\nprint(shapes.area(2))\nreport.show()\n");
        let before = printed(&server);
        // Asked from the module's own file, which nothing would load.
        let uses = uses_of(&mut server, "shapes.zeno", 0, "area");
        let want = |list: &[(&str, usize, usize)]| list.iter().map(|(file, line, at)| (file.to_string(), *line, *at)).collect::<Vec<_>>();
        assert_eq!(uses, want(&[("main.zeno", 2, 13), ("report.zeno", 0, 19), ("report.zeno", 2, 10), ("report.zeno", 2, 22), ("shapes.zeno", 0, 9)]));
        let texts = rename(&mut server, "shapes.zeno", 0, "area", "surface").unwrap();
        assert_eq!(texts["shapes.zeno"], "function surface(side: int) -> int {\n    return side * side\n}\n");
        assert_eq!(texts["report.zeno"], "from shapes import surface\nfunction show() {\n    print(surface(3), f\"{surface(4)} big\")\n}\n");
        assert_eq!(texts["main.zeno"], "import shapes\nimport report\nprint(shapes.surface(2))\nreport.show()\n");
        assert_eq!(printed(&server), before);
    }

    /// A task function is found and renamed where it is written, not
    /// in the steps it is made into (decision 71.3).
    #[test]
    fn a_task_function_and_what_it_keeps_are_renamed_as_written() {
        let mut server = Server::default();
        let text = "import tasks\ntask function blink(times: int) {\n    var count = 0\n    while count < times {\n        count += 1\n        wait 1 ms\n    }\n    print(count)\n}\nblink(2)\ntasks.run()\n";
        open(&mut server, "main.zeno", text);
        let before = printed(&server);
        let uses = uses_of(&mut server, "main.zeno", 1, "blink");
        assert_eq!(uses, vec![("main.zeno".to_string(), 1, 14), ("main.zeno".to_string(), 9, 0)]);
        let renamed = rename(&mut server, "main.zeno", 9, "blink", "flash").unwrap();
        assert_eq!(renamed["main.zeno"], text.replace("blink", "flash"));
        let renamed = rename(&mut server, "main.zeno", 2, "count", "seen").unwrap();
        assert_eq!(renamed["main.zeno"], text.replace("blink", "flash").replace("count", "seen"));
        assert_eq!(printed(&server), before);
    }

    #[test]
    fn a_packed_class_and_a_comprehensions_name_are_renamed() {
        // Audit TOOLS-7 and TOOLS-6.
        let mut server = Server::default();
        let text = "packed class Reg low first {\n    a: u8\n    b: u8\n}\nprint(Reg(1, 2))\n";
        open(&mut server, "main.zeno", text);
        let renamed = rename(&mut server, "main.zeno", 4, "Reg", "Register").unwrap();
        assert_eq!(renamed["main.zeno"], text.replace("Reg", "Register"));
        let text = "let xs = [1, 2]\nprint([x * 2 for x in xs if x > 1])\n";
        open(&mut server, "main.zeno", text);
        let renamed = rename(&mut server, "main.zeno", 1, " x in", "n").unwrap();
        assert_eq!(renamed["main.zeno"], "let xs = [1, 2]\nprint([n * 2 for n in xs if n > 1])\n");
    }

    #[test]
    fn a_field_of_a_packed_class_is_renamed_as_written_and_what_it_is_given_is_shown() {
        let mut server = Server::default();
        let text = "packed class Request high first {\n    station: u8\n    count: u16\n}\nlet ask = Request(station = 1, count = 10)\nprint(ask.count, ask.bytes(), Request.size)\nlet back = Request.from_bytes(ask.bytes())\nprint(back is not none)\n";
        open(&mut server, "main.zeno", text);
        let before = printed(&server);
        let renamed = rename(&mut server, "main.zeno", 2, "count", "many").unwrap();
        assert_eq!(renamed["main.zeno"], text.replace("count", "many"));
        assert_eq!(printed(&server), before);
        let hover = |server: &mut Server, line: usize, word: &str| {
            ask(server, "textDocument/hover", "main.zeno", line, word).at(&["contents", "value"]).and_then(Json::as_str).map(str::to_string)
        };
        assert_eq!(hover(&mut server, 5, "bytes").as_deref(), Some("bytes: a function"));
        assert_eq!(hover(&mut server, 7, "back").as_deref(), Some("back: Request or none"));
        // `set_bytes` is offered with the five, before any line calls it,
        // and shown where one does (79.3).
        let offered = complete(&mut server, "main.zeno", &format!("{text}ask.|\n"));
        assert!(offered.contains(&("set_bytes".to_string(), 2, "a function".to_string())), "{offered:?}");
        assert!(names(&offered).contains(&"bytes"));
        let calls = format!("{text}var copy = Request(station = 0, count = 0)\nprint(copy.set_bytes(ask.bytes()))\n");
        open(&mut server, "main.zeno", &calls);
        assert_eq!(hover(&mut server, 9, "set_bytes").as_deref(), Some("set_bytes: a function"));
    }

    #[test]
    fn every_kind_of_place_a_name_stands_is_renamed() {
        let mut server = Server::default();
        let source = "\
interface Shape {
    function area(self) -> float
}
class Box is Shape {
    side: float
    function area(self) -> float {
        return self.side * self.side
    }
}
class Disc is Shape {
    radius: float
    function area(self) -> float {
        return 3.0 * self.radius * self.radius
    }
}
enum Light {
    Red
    Blink(times: int)
}
function make(side: float, light: Light) -> Shape {
    match light {
        case Red {
            print(\"red\")
        }
        case Blink(n) {
            print(f\"{n} times\")
        }
    }
    return Box(side=side)
}
let shapes: list[Shape] = [make(side=2.0, light=Blink(times=3)), Disc(1.0)]
for shape in shapes {
    print(shape.area())
}
let b = Box(1.0)
print(b.area(), b.side, f\"{b.side} wide\")
try {
    print([1][3])
} except IndexError as problem {
    print(problem)
}
test \"a box\" {
    assert Box(side=2.0).side == 2.0
}
";
        open(&mut server, "main.zeno", source);
        let before = printed(&server);
        let renamed = |server: &mut Server, line: usize, word: &str, new: &str| {
            let texts = rename(server, "main.zeno", line, word, new).unwrap_or_else(|why| panic!("{word}: {why}"));
            texts["main.zeno"].clone()
        };
        // An interface: its type in `is`, `-> Shape` and `list[Shape]`.
        let text = renamed(&mut server, 0, "Shape", "Figure");
        assert_eq!(text.matches("Figure").count(), 5);
        assert!(!text.contains("Shape"));
        // The function of the interface, from a class's: in the
        // interface, both classes and every use through either.
        let text = renamed(&mut server, 5, "area", "size");
        assert_eq!(text.matches("size(").count(), 5);
        assert!(!text.contains("area"));
        // A field: its declaration, `self.side`, a named argument, an
        // f-string and a test.
        let text = renamed(&mut server, 4, "side", "edge");
        assert!(text.contains("    edge: float\n") && text.contains("self.edge * self.edge"));
        assert!(text.contains("Box(edge=side)") && text.contains("b.edge, f\"{b.edge} wide\"") && text.contains("Box(edge=2.0).edge"));
        // A parameter, by its value and by its name in a call.
        let text = renamed(&mut server, 19, "side", "length");
        assert!(text.contains("make(length: float") && text.contains("Box(edge=length)") && text.contains("make(length=2.0"));
        // An enum, a case in a `match`, what a case carries, and what a
        // pattern binds, also in an f-string.
        let text = renamed(&mut server, 15, "Light", "Lamp");
        assert!(text.contains("enum Lamp {") && text.contains("light: Lamp)"));
        let text = renamed(&mut server, 17, "Blink", "Flash");
        assert!(text.contains("    Flash(times: int)") && text.contains("case Flash(n)") && text.contains("light=Flash(times=3)"));
        let text = renamed(&mut server, 17, "times", "count");
        assert!(text.contains("Flash(count: int)") && text.contains("Flash(count=3)"));
        let text = renamed(&mut server, 24, "(n", "how_many");
        assert!(text.contains("case Flash(how_many)") && text.contains("f\"{how_many} times\""));
        // The variable of a loop, `except ... as`, a `let`.
        let text = renamed(&mut server, 31, "shape", "each");
        assert!(text.contains("for each in shapes {\n    print(each.size())"));
        let text = renamed(&mut server, 38, "problem", "what");
        assert!(text.contains("as what {\n    print(what)"));
        let text = renamed(&mut server, 34, " b ", "box");
        assert!(text.contains("let box = Box(1.0)\nprint(box.size(), box.edge, f\"{box.edge} wide\")"));
        assert_eq!(printed(&server), before);
    }

    #[test]
    fn a_rename_that_cannot_be_whole_is_refused() {
        let mut server = Server::default();
        let source = "\
import math
function first[T](items: list[T]) -> T {
    return items[0]
}
let count = 3
function twice(n: int) -> int {
    let doubled = n * 2
    return doubled
}
let total = count + twice(count)
print(f\"{total} {count}\", math.sqrt(4.0), first([1]))
";
        open(&mut server, "main.zeno", source);
        let refused = |server: &mut Server, line: usize, word: &str, new: &str| rename(server, "main.zeno", line, word, new).unwrap_err();
        assert_eq!(refused(&mut server, 1, "[T", "Item"), "this is a type parameter, and renaming one is left for later");
        assert!(refused(&mut server, 4, "count", "let").contains("is not a name"));
        assert!(refused(&mut server, 4, "count", "two words").contains("is not a name"));
        // `doubled` becomes `n`: the parameter is hidden.
        let why = refused(&mut server, 6, "doubled", "n");
        assert!(why.contains("would"), "{why}");
        // `count` becomes `total`: declared already at the top.
        let why = refused(&mut server, 4, "count", "total");
        assert!(why.contains("would"), "{why}");
        assert!(refused(&mut server, 10, "sqrt", "root").contains("comes with Zeno"));
        assert!(refused(&mut server, 10, "print", "show").contains("comes with Zeno"));
        // A program with a mistake is not renamed.
        open(&mut server, "main.zeno", "let count = 3\nprint(count + \"a\")\n");
        assert!(refused(&mut server, 0, "count", "number").starts_with("the program has a mistake"));
    }

    /// `let count = count_of(count)` inside a function whose parameter
    /// `count` is hidden: only the name the `let` declares moves, and the
    /// uses of what it hides stay.
    #[test]
    fn only_the_name_that_is_renamed_moves() {
        let mut server = Server::default();
        let source = "\
function count_of(count: int) -> int {
    return count + 1
}
function run(count: int) -> int {
    let total = count_of(count)
    return total
}
print(run(2))
";
        open(&mut server, "main.zeno", source);
        let texts = rename(&mut server, "main.zeno", 4, "total", "count_now").unwrap();
        assert_eq!(texts["main.zeno"], source.replace("total", "count_now"));
        let texts = rename(&mut server, "main.zeno", 3, "count", "n").unwrap();
        assert!(texts["main.zeno"].contains("function run(n: int) -> int {\n    let count_now = count_of(n)\n"));
        assert!(texts["main.zeno"].starts_with("function count_of(count: int) -> int {\n    return count + 1\n"));
        let texts = rename(&mut server, "main.zeno", 0, "count_of", "plus_one").unwrap();
        assert!(texts["main.zeno"].contains("let count_now = plus_one(n)"));
        assert_eq!(printed(&server), "3\n");
    }

    /// A package has no `main`: each of its files is a start, and a name
    /// used only in another file's test is found and renamed. A name a
    /// program takes from a package it needs is the package's to rename.
    #[test]
    fn a_package_and_a_test_in_another_file() {
        let folder = std::env::temp_dir().join(format!("zeno-rename-{}", std::process::id()));
        let tools = folder.join("tools");
        let program = folder.join("program");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::create_dir_all(&program).unwrap();
        std::fs::write(tools.join("zeno.package"), "package tools\n").unwrap();
        std::fs::write(tools.join("numbers.zeno"), "function twice(n: int) -> int {\n    return n * 2\n}\n").unwrap();
        std::fs::write(tools.join("more.zeno"), "from numbers import twice\n\ntest \"twice\" {\n    assert twice(2) == 4\n}\n").unwrap();
        std::fs::write(program.join("zeno.package"), "package app\n\nneeds tools in \"../tools\"\n").unwrap();
        std::fs::write(program.join("main.zeno"), "import tools.numbers\nprint(tools.numbers.twice(3))\n").unwrap();
        let path = |file: &std::path::Path| modules::shown(file);
        let mut server = Server::default();
        let open_file = |server: &mut Server, file: &std::path::Path| {
            let text = std::fs::read_to_string(file).unwrap();
            server.handle(&Json::object([
                ("jsonrpc", Json::text("2.0")),
                ("method", Json::text("textDocument/didOpen")),
                ("params", Json::object([("textDocument", Json::object([("uri", Json::text(uri_of(&path(file)))), ("text", Json::text(text))]))])),
            ]));
        };
        let ask = |server: &mut Server, file: &std::path::Path, line: usize, character: usize, new: &str| {
            server.handle(&Json::object([
                ("jsonrpc", Json::text("2.0")),
                ("id", Json::number(6)),
                ("method", Json::text("textDocument/rename")),
                (
                    "params",
                    Json::object([
                        ("textDocument", Json::object([("uri", Json::text(uri_of(&path(file))))])),
                        ("position", Json::object([("line", Json::number(line)), ("character", Json::number(character))])),
                        ("newName", Json::text(new)),
                    ]),
                ),
            ]))
            .remove(0)
        };
        open_file(&mut server, &tools.join("numbers.zeno"));
        let answer = ask(&mut server, &tools.join("numbers.zeno"), 0, 10, "double");
        let changes = answer.at(&["result", "changes"]).cloned().unwrap_or_else(|| panic!("{answer:?}"));
        let Json::Object(files) = changes else { panic!() };
        let mut changed: Vec<(String, usize)> = files.iter().map(|(uri, edits)| (path_of(uri).unwrap(), edits.as_list().unwrap().len())).collect();
        changed.sort();
        assert_eq!(changed, [(path(&tools.join("more.zeno")), 2), (path(&tools.join("numbers.zeno")), 1)]);
        // From the program that needs the package: the package's own.
        open_file(&mut server, &program.join("main.zeno"));
        let answer = ask(&mut server, &program.join("main.zeno"), 1, 22, "double");
        let why = answer.at(&["error", "message"]).and_then(Json::as_str).unwrap_or_else(|| panic!("{answer:?}"));
        assert!(why.contains("a package this program needs"), "{why}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn what_cannot_be_told_apart_or_comes_with_zeno_is_refused() {
        let mut server = Server::default();
        let source = "\
owned class Lock is Resource {
    function release(self) {
        print(\"open\")
    }
}
class Point {
    x: int
}
let x = 3
let p = Point(4)
print(f\"{x} and {p.x}\")
";
        open(&mut server, "main.zeno", source);
        let why = rename(&mut server, "main.zeno", 1, "release", "free").unwrap_err();
        assert!(why.contains("`Resource`"), "{why}");
        // `x` and the field `.x` stand in one f-string.
        let why = rename(&mut server, "main.zeno", 8, " x", "y").unwrap_err();
        assert!(why.contains("f-string on line 11"), "{why}");
        let why = rename(&mut server, "main.zeno", 6, " x:", "y").unwrap_err();
        assert!(why.contains("f-string on line 11"), "{why}");
        // Every use is still listed, the string's by the string.
        assert_eq!(uses_of(&mut server, "main.zeno", 8, " x").len(), 2);
    }

    #[test]
    fn a_name_used_twice_in_one_f_string_is_two_uses() {
        let mut server = Server::default();
        open(&mut server, "main.zeno", "let total = 1\nprint(f\"{total} of {total}\")\nprint(f\"{total}{total + 1}{total}\")\n");
        let before = printed(&server);
        // The declaration, two places in one string and three in another.
        let uses = uses_of(&mut server, "main.zeno", 0, "total");
        let want = |list: &[(usize, usize)]| list.iter().map(|(line, at)| ("main.zeno".to_string(), *line, *at)).collect::<Vec<_>>();
        assert_eq!(uses, want(&[(0, 4), (1, 9), (1, 20), (2, 9), (2, 16), (2, 27)]));
        let texts = rename(&mut server, "main.zeno", 1, "total", "sum").unwrap();
        assert_eq!(texts["main.zeno"], "let sum = 1\nprint(f\"{sum} of {sum}\")\nprint(f\"{sum}{sum + 1}{sum}\")\n");
        assert_eq!(printed(&server), before);
        // Two uses beside a field of that name are still not told apart.
        open(&mut server, "main.zeno", "class Box {\n    total: int\n}\nlet total = 1\nlet b = Box(total = 2)\nprint(f\"{total} {b.total} {total}\")\n");
        let why = rename(&mut server, "main.zeno", 3, "total", "sum").unwrap_err();
        assert!(why.contains("f-string on line 6"), "{why}");
    }

    #[test]
    fn another_program_of_the_folder_is_renamed_too() {
        let mut server = Server::default();
        open(&mut server, "helpers.zeno", "function for_tests(n: int) -> int {\n    return n + 1\n}\n");
        open(&mut server, "main.zeno", "import helpers\nprint(helpers.for_tests(1))\n");
        // Not reached from `main.zeno`: a program of its own.
        open(&mut server, "lonely.zeno", "import helpers\nprint(helpers.for_tests(5))\n");
        // A program with a mistake that does not reach `helpers.zeno` is
        // left out.
        open(&mut server, "broken.zeno", "print(missing)\n");
        let texts = rename(&mut server, "helpers.zeno", 0, "for_tests", "next").unwrap();
        assert_eq!(texts["lonely.zeno"], "import helpers\nprint(helpers.next(5))\n");
        assert_eq!(texts["main.zeno"], "import helpers\nprint(helpers.next(1))\n");
        assert!(!texts.contains_key("broken.zeno"));
        // One that reaches it refuses, and is named.
        open(&mut server, "lonely.zeno", "import helpers\nprint(helpers.next(5) + \"a\")\n");
        let why = rename(&mut server, "helpers.zeno", 0, "next", "after").unwrap_err();
        assert!(why.starts_with("the program has a mistake") && why.contains("lonely.zeno"), "{why}");
        // So does one that cannot be read as far as its imports.
        open(&mut server, "lonely.zeno", "import helpers\nprint(helpers.next(5)\n");
        let why = rename(&mut server, "helpers.zeno", 0, "next", "after").unwrap_err();
        assert!(why.starts_with("the program has a mistake") && why.contains("lonely.zeno"), "{why}");
    }

    #[test]
    fn a_file_is_laid_out_on_request() {
        let mut server = Server::default();
        open(&mut server, "main.zeno", "let  a=1\nprint( a )\n");
        let ask = message(r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///work/main.zeno"},"options":{"tabSize":4,"insertSpaces":true}}}"#);
        let reply = server.handle(&ask);
        let edits = reply[0].get("result").and_then(Json::as_list).unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].get("newText").and_then(Json::as_str), Some("let a = 1\nprint(a)\n"));
        assert_eq!(edits[0].at(&["range", "start", "line"]).and_then(Json::as_usize), Some(0));
        assert_eq!(edits[0].at(&["range", "end", "line"]).and_then(Json::as_usize), Some(3));
        // A file that is laid out already, or has a mistake, gets no edit.
        open(&mut server, "main.zeno", "let a = 1\nprint(a)\n");
        assert_eq!(server.handle(&ask)[0].get("result"), Some(&Json::List(Vec::new())));
        open(&mut server, "main.zeno", "let a = = 1\n");
        assert_eq!(server.handle(&ask)[0].get("result"), Some(&Json::List(Vec::new())));
    }

    #[test]
    fn an_address_is_a_path_and_back() {
        assert_eq!(path_of("file:///home/me/a%20b.zeno").as_deref(), Some("/home/me/a b.zeno"));
        assert_eq!(path_of("file:///C:/work/a.zeno").as_deref(), Some("C:/work/a.zeno"));
        assert_eq!(path_of("untitled:Untitled-1"), None);
        assert_eq!(uri_of("/home/me/a b.zeno"), "file:///home/me/a%20b.zeno");
        assert_eq!(uri_of("C:\\work\\a.zeno"), "file:///C:/work/a.zeno");
        assert_eq!(path_of(&uri_of("/tmp/caf\u{e9}/x.zeno")).as_deref(), Some("/tmp/caf\u{e9}/x.zeno"));
    }

    #[test]
    fn a_message_goes_over_the_wire_and_comes_back() {
        let mut wire = Vec::new();
        let sent = Json::object([("jsonrpc", Json::text("2.0")), ("method", Json::text("caf\u{e9}"))]);
        write_message(&mut wire, &sent).unwrap();
        write_message(&mut wire, &Json::Null).unwrap();
        let text = String::from_utf8(wire.clone()).unwrap();
        // The length is in bytes, and `é` is two.
        assert!(text.starts_with("Content-Length: 34\r\n\r\n{\"jsonrpc\""), "{text}");
        let mut input = io::Cursor::new(wire);
        assert_eq!(read_message(&mut input), Some(sent));
        assert_eq!(read_message(&mut input), Some(Json::Null));
        assert_eq!(read_message(&mut input), None);
        // Other headers are allowed, and the name is not case sensitive.
        let mut input = io::Cursor::new(b"Content-Type: x\r\ncontent-length: 2\r\n\r\n{}".to_vec());
        assert_eq!(read_message(&mut input), Some(Json::Object(Vec::new())));
    }

    /// Open `text` with a `|` where the cursor is, ask what can stand
    /// there, and give each item's name, kind and type.
    fn complete(server: &mut Server, name: &str, text: &str) -> Vec<(String, usize, String)> {
        let (line, before) = text.lines().enumerate().find_map(|(line, words)| Some((line, words.split_once('|')?.0))).expect("a cursor");
        open(server, name, &text.replacen('|', "", 1));
        let character = before.chars().map(char::len_utf16).sum::<usize>();
        let reply = server.handle(&Json::object([
            ("jsonrpc", Json::text("2.0")),
            ("id", Json::number(7)),
            ("method", Json::text("textDocument/completion")),
            (
                "params",
                Json::object([
                    ("textDocument", Json::object([("uri", Json::text(format!("file:///work/{name}")))])),
                    ("position", Json::object([("line", Json::number(line)), ("character", Json::number(character))])),
                ]),
            ),
        ]));
        assert_eq!(reply.len(), 1, "one answer, and nothing else: {reply:?}");
        let items = reply[0].at(&["result", "items"]).and_then(Json::as_list).expect("a list of items").to_vec();
        items
            .iter()
            .map(|item| {
                let text = |key: &str| item.get(key).and_then(Json::as_str).unwrap().to_string();
                (text("label"), item.get("kind").and_then(Json::as_usize).unwrap(), text("detail"))
            })
            .collect()
    }

    /// Asking what can stand at a field's name of a packed class, as it is
    /// typed, gives an answer and does not stop the server (audit TOOLS-5).
    #[test]
    fn completion_in_a_packed_class_answers() {
        let mut server = Server::default();
        let _ = complete(&mut server, "m.zeno", "packed class Frame high first {\n    kind: u8\n    len|: u16\n}\n");
    }

    fn names(items: &[(String, usize, String)]) -> Vec<&str> {
        items.iter().map(|(name, ..)| name.as_str()).collect()
    }

    #[test]
    fn after_a_dot_the_fields_and_methods_of_an_object_are_offered() {
        let mut server = Server::default();
        let class = "class Point {\n    x: int\n    y: int\n\n    function sum(self) -> int {\n        return self.x + self.y\n    }\n}\nlet p = Point(x = 1, y = 2)\n";
        let items = complete(&mut server, "main.zeno", &format!("{class}print(p.|\n"));
        assert_eq!(
            items,
            [("x".to_string(), 5, "int".to_string()), ("y".to_string(), 5, "int".to_string()), ("sum".to_string(), 2, "a function".to_string())]
        );
        // A word half typed is taken out: the editor narrows the answer
        // to what begins with it.
        assert_eq!(names(&complete(&mut server, "main.zeno", &format!("{class}let s = p.su|\n"))), ["x", "y", "sum"]);
        // On a line of its own, with lines after it, and inside a line.
        assert_eq!(names(&complete(&mut server, "main.zeno", &format!("{class}p.|\nprint(1)\n"))), ["x", "y", "sum"]);
        assert_eq!(names(&complete(&mut server, "main.zeno", &format!("{class}print(p.|x + 1)\n"))), ["x", "y", "sum"]);
        // The server says it can, and that a dot asks.
        let reply = server.handle(&message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#));
        let can = reply[0].at(&["result", "capabilities", "completionProvider"]).unwrap();
        assert_eq!(can.get("triggerCharacters"), Some(&Json::List(vec![Json::text(".")])));
        assert_eq!(can.get("resolveProvider"), Some(&Json::Bool(false)));
    }

    #[test]
    fn after_a_dot_on_a_list_a_text_a_dict_a_number_type_and_an_enum() {
        let mut server = Server::default();
        let methods = |server: &mut Server, text: &str| names(&complete(server, "main.zeno", text)).join(" ");
        assert_eq!(methods(&mut server, "let xs = [1, 2]\nxs.|\n"), "append extend pop map filter reduce insert reverse swap sort clear find slice join put cut copy");
        assert_eq!(methods(&mut server, "let word = \"zeno\"\nprint(word.|)\n"), "upper lower strip split lines replace starts_with ends_with find slice code bytes");
        assert_eq!(methods(&mut server, "let ages = [\"Ada\": 36]\nages.|\n"), "get pop keys values clear");
        assert_eq!(methods(&mut server, "let top = u8.|\n"), "max min wrap");
        assert_eq!(methods(&mut server, "let said = str.|\n"), "from_bytes");
        // A table offers what reads a list, and nothing that changes it (83.3).
        assert_eq!(methods(&mut server, "const t: table[u8] = [1, 2]\nt.|\n"), "map filter reduce find slice join");
        // A value of a sized type has no methods.
        assert_eq!(methods(&mut server, "let small: u8 = 3\nsmall.|\n"), "");
        assert_eq!(methods(&mut server, "enum State {\n    Idle\n    Running(speed: int)\n}\nlet s = State.|\n"), "Idle Running");
        // An enum whose cases carry nothing has `cases` too (69.1).
        let kinds: Vec<usize> = complete(&mut server, "main.zeno", "enum State {\n    Idle\n}\nlet s = State.|\n").iter().map(|item| item.1).collect();
        assert_eq!(kinds, [20, 6]);
        assert_eq!(methods(&mut server, "enum State {\n    Idle\n    Off\n}\nlet s = State.|\n"), "Idle Off cases");
        assert_eq!(methods(&mut server, "enum State {\n    Idle\n    cases\n}\nlet s = State.|\n"), "Idle cases");
    }

    #[test]
    fn a_packed_class_offers_its_order_its_size_and_what_it_is_given() {
        let mut server = Server::default();
        let methods = |server: &mut Server, text: &str| names(&complete(server, "main.zeno", text)).join(" ");
        assert_eq!(methods(&mut server, "packed class Frame |\n"), "low first high first");
        assert_eq!(methods(&mut server, "packed class Frame hi|\n"), "low first high first");
        let kinds: Vec<usize> = complete(&mut server, "main.zeno", "packed class Frame |\n").iter().map(|item| item.1).collect();
        assert_eq!(kinds, [14, 14]);
        // Not after a class that is not packed, nor after the order.
        assert_eq!(methods(&mut server, "class Frame |\n"), "");
        let class = "packed class Frame high first {\n    kind: u8\n    count: u8\n}\n";
        assert_eq!(methods(&mut server, &format!("{class}let n = Frame.|\n")), "size from_bytes from_number");
        assert_eq!(methods(&mut server, &format!("{class}let f = Frame(kind = 1, count = 2)\nf.|\n")), "kind count bytes number set_bytes");
        // Three bytes: no `number`, no `from_number`.
        let odd = "packed class Odd low first {\n    a: u8\n    b: u16\n}\n";
        assert_eq!(methods(&mut server, &format!("{odd}let n = Odd.|\n")), "size from_bytes");
        assert_eq!(methods(&mut server, &format!("{odd}let o = Odd(a = 1, b = 2)\no.|\n")), "a b bytes set_bytes");
    }

    #[test]
    fn a_value_that_may_be_none_has_nothing_until_an_if_rules_none_out() {
        let mut server = Server::default();
        let start = "function first(words: list[str]) -> str or none {\n    return none\n}\nlet word = first([])\n";
        assert_eq!(complete(&mut server, "main.zeno", &format!("{start}word.|\n")), []);
        let inside = complete(&mut server, "main.zeno", &format!("{start}if word is not none {{\n    print(word.|)\n}}\n"));
        assert_eq!(names(&inside)[..2], ["upper", "lower"]);
    }

    #[test]
    fn a_module_that_comes_with_zeno_offers_what_it_has_and_its_part_written_in_zeno() {
        let mut server = Server::default();
        let items = complete(&mut server, "main.zeno", "import math\nlet r = math.|\n");
        let found = |name: &str| items.iter().find(|item| item.0 == name).cloned();
        assert_eq!(found("pi"), Some(("pi".to_string(), 6, "float".to_string())));
        assert_eq!(found("sqrt").map(|item| item.1), Some(3));
        // `hypot` is written in Zeno (library/math.zeno), and is offered
        // before the file spells it.
        assert_eq!(found("hypot"), Some(("hypot".to_string(), 3, "function(x: float, y: float) -> float".to_string())));
        // What only library/files.zeno may call is not offered.
        let items = complete(&mut server, "main.zeno", "import files\nfiles.|\n");
        assert!(names(&items).contains(&"read") && !names(&items).iter().any(|name| name.starts_with("handle_")), "{items:?}");
    }

    #[test]
    fn a_module_of_the_program_offers_what_it_gives_and_keeps_its_private_names() {
        let mut server = Server::default();
        open(
            &mut server,
            "shapes.zeno",
            "let side = 2\n\nfunction area(n: int) -> int {\n    return helper(n)\n}\n\nprivate function helper(n: int) -> int {\n    return n * n\n}\n\nclass Ring {\n    private count: int\n    size: int\n}\n\nlet ring = Ring(count = 0, size = 4)\nprint(ring.size)\n",
        );
        let items = complete(&mut server, "main.zeno", "import shapes\nprint(shapes.|)\n");
        // In the order the module declares them; the private function
        // is kept to its file.
        assert_eq!(names(&items), ["side", "area", "Ring", "ring"]);
        assert_eq!(items.iter().find(|item| item.0 == "area").map(|item| item.2.as_str()), Some("function(n: int) -> int"));
        // A private field is offered in the file that declares the class,
        // and in no other.
        let shapes = server.open["/work/shapes.zeno"].replace("print(ring.size)", "print(ring.|size)");
        let in_its_file = complete(&mut server, "shapes.zeno", &shapes);
        assert_eq!(names(&in_its_file), ["count", "size"]);
        assert_eq!(names(&complete(&mut server, "main.zeno", "import shapes\nprint(shapes.ring.|)\n")), ["size"]);
        // After `from shapes import area`, `shapes.` means nothing, and
        // `area` is a name the file can write.
        assert_eq!(complete(&mut server, "main.zeno", "from shapes import area\nprint(shapes.|)\n"), []);
        let items = complete(&mut server, "main.zeno", "from shapes import area\nprint(|)\n");
        assert_eq!(items.iter().find(|item| item.0 == "area").map(|item| item.2.as_str()), Some("function(n: int) -> int"));
        assert!(!names(&items).iter().any(|name| name.contains('.')), "{items:?}");
        // A module imported whole is offered as a module.
        let items = complete(&mut server, "main.zeno", "import shapes\nlet a = |\n");
        assert_eq!(items.iter().find(|item| item.0 == "shapes").map(|item| item.1), Some(9));
    }

    #[test]
    fn anywhere_else_every_name_that_can_be_seen_the_nearest_first() {
        let mut server = Server::default();
        let items = complete(&mut server, "main.zeno", "let count = 1\nlet total = 2\n\nfunction show(count: str) {\n    let shown = 3\n    print(|)\n}\n");
        let place = |name: &str| names(&items).iter().position(|item| *item == name);
        // The parameter hides the variable at the top, and is nearer.
        assert_eq!(items.iter().filter(|item| item.0 == "count").map(|item| item.2.as_str()).collect::<Vec<_>>(), ["str"]);
        // The function's names come before those at the top.
        assert!(place("count") < place("total") && place("shown") < place("total"), "{items:?}");
        assert!(place("show").is_some() && place("print").is_some(), "{items:?}");
        assert_eq!(items.iter().find(|item| item.0 == "show").map(|item| (item.1, item.2.as_str())), Some((3, "function(count: str)")));
        // What only the compiler writes is never offered.
        assert!(!names(&items).iter().any(|name| name.contains('.')), "{items:?}");
    }

    #[test]
    fn a_file_that_cannot_be_mended_has_no_answer_and_its_mistakes_are_as_they_were() {
        let mut server = Server::default();
        let text = "let p = 3\nlet = p.\nprint(p)\n";
        let shown = told(&open(&mut server, "main.zeno", text));
        assert_eq!(complete(&mut server, "main.zeno", "let p = 3\nlet = p.|\nprint(p)\n"), []);
        // The mistakes are the text's own, before and after the request:
        // the request tells the editor nothing.
        let before = server.shown.clone();
        assert_eq!(before, told_again(&mut server));
        assert_eq!(shown.len(), 1);
    }

    fn told_again(server: &mut Server) -> BTreeMap<String, Vec<Diagnostic>> {
        server.publish();
        server.shown.clone()
    }

    #[test]
    fn a_line_that_holds_only_the_cursor_is_answered() {
        let mut server = Server::default();
        let has = |items: &[(String, usize, String)], name: &str| items.iter().any(|item| item.0 == name);
        // At the top, after a statement.
        let items = complete(&mut server, "main.zeno", "let name = \"abc\"\n|\nprint(name)\n");
        assert!(has(&items, "name") && has(&items, "print"), "{items:?}");
        // At the end of the file.
        assert!(has(&complete(&mut server, "main.zeno", "let name = \"abc\"\n|"), "name"));
        // Inside a function, and after a `}`.
        let items = complete(&mut server, "main.zeno", "function show(count: int) {\n    let twice = count * 2\n    |\n}\n");
        assert!(has(&items, "twice") && has(&items, "count"), "{items:?}");
        let items = complete(&mut server, "main.zeno", "function show(count: int) {\n    print(count)\n}\n|\n");
        assert!(has(&items, "show") && !has(&items, "count"), "{items:?}");
    }

    #[test]
    fn a_bracket_closed_on_a_line_below_is_left_as_it_is() {
        let mut server = Server::default();
        let start = "let name = \"abc\"\n";
        assert_eq!(names(&complete(&mut server, "main.zeno", &format!("{start}print(\n    name.|\n)\n")))[..2], ["upper", "lower"]);
        assert_eq!(names(&complete(&mut server, "main.zeno", &format!("{start}let words = [\n    name,\n    name.|\n]\n")))[..2], ["upper", "lower"]);
        // Not closed anywhere: closed at the cursor's line.
        assert_eq!(names(&complete(&mut server, "main.zeno", &format!("{start}print(\n    name.|\n")))[..2], ["upper", "lower"]);
    }

    #[test]
    fn after_a_dot_on_a_value_of_the_board_its_methods_and_fields() {
        let mut server = Server::default();
        let offered = |server: &mut Server, text: &str| {
            complete(server, "main.zeno", text).into_iter().map(|(name, kind, _)| format!("{name}:{kind}")).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(offered(&mut server, "from board import pin\nlet led = pin(13)\nled.|\n"), "on:2 off:2 toggle:2 is_on:2 number:5");
        assert_eq!(offered(&mut server, "from board import ticker\nlet beat = ticker(10 ms)\nbeat.|\n"), "wait:2 ticks:2 restart:2 period:5");
        assert_eq!(offered(&mut server, "from board import serial\nlet port = serial(1, 115200 baud)\nport.|\n"), "write:2 write_bytes:2 read_byte:2 has_byte:2 ended:2 number:5");
        assert_eq!(offered(&mut server, "from board import i2c\nlet bus = i2c(0, 100 kHz)\nbus.|\n"), "write:2 read:2 write_read:2 answers:2 number:5");
        assert_eq!(offered(&mut server, "from board import spi\nlet bus = spi(0, 1 MHz)\nbus.|\n"), "transfer:2 write:2 read:2 number:5");
        assert_eq!(offered(&mut server, "from board import watchdog\nlet dog = watchdog(400 ms)\ndog.|\n"), "feed:2");
        assert_eq!(offered(&mut server, "from board import encoder, input_pin\nlet knob = encoder(input_pin(32), input_pin(33))\nknob.|\n"), "steps:2");
        let period = complete(&mut server, "main.zeno", "from board import ticker\nlet beat = ticker(10 ms)\nbeat.|\n").into_iter().find(|item| item.0 == "period");
        assert_eq!(period.map(|item| item.2), Some("a quantity in ms".to_string()));
    }

    #[test]
    fn no_text_of_a_program_makes_the_name_put_at_the_cursor() {
        for text in ["zeno..here", "zeno.here", "let zeno..here = 1", "print(\"zeno..here\")"] {
            let made = lexer::lex(text).map(|tokens| tokens.iter().any(|token| token.kind == TokenKind::Ident(modules::HERE.to_string())));
            assert_ne!(made, Ok(true), "{text}");
        }
    }

    #[test]
    fn a_name_inside_an_f_string_over_lines_is_renamed_where_it_stands() {
        // 119.6: a name in the braces of an `f"""`, on its third line, is
        // found and renamed there, and the text keeps its lines.
        let mut server = Server::default();
        open(&mut server, "main.zeno", "let total = 3\nlet page = f\"\"\"\n    first\n    {total} and {total + 1}\n    \"\"\"\nprint(page, total)\n");
        let before = printed(&server);
        let uses = uses_of(&mut server, "main.zeno", 0, "total");
        assert_eq!(uses, [("main.zeno".to_string(), 0, 4), ("main.zeno".to_string(), 3, 5), ("main.zeno".to_string(), 3, 17), ("main.zeno".to_string(), 5, 12)]);
        let texts = rename(&mut server, "main.zeno", 3, "total", "sum").unwrap();
        assert_eq!(texts["main.zeno"], "let sum = 3\nlet page = f\"\"\"\n    first\n    {sum} and {sum + 1}\n    \"\"\"\nprint(page, sum)\n");
        assert_eq!(printed(&server), before);
    }

    #[test]
    fn what_can_stand_after_a_text_over_lines_is_offered() {
        // 119.6: the lines after the cursor are read as they are, and a
        // text between `"""` above or below the cursor is one token.
        let mut server = Server::default();
        let class = "class Point {\n    x: int\n}\nlet p = Point(x = 1)\n";
        let text = "let page = \"\"\"\n    one\n    two\n    \"\"\"\n";
        assert_eq!(names(&complete(&mut server, "main.zeno", &format!("{class}{text}print(p.|\n{text}"))), ["x"]);
        assert_eq!(names(&complete(&mut server, "main.zeno", &format!("{class}{text}let q = \"\"\"\n    {{\n    \"\"\"\nprint(p.|\n"))), ["x"]);
        // Inside the text there is no Zeno to offer anything for, and
        // the server still answers.
        let inside = complete(&mut server, "main.zeno", &format!("{class}let page = \"\"\"\n    one p.|\n    \"\"\"\n"));
        assert!(!names(&inside).contains(&"x"), "{inside:?}");
    }
}
