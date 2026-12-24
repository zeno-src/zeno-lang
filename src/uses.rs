//! Every use of a name, and renaming it (13.6): what `zeno lsp` answers
//! when an editor asks for the references of a name, or to rename one.
//!
//! The checker does the finding. For each place a name is used it notes
//! the place of the declaration the name means there (`checker::Use`),
//! and it lists every declaration (`checker::Declaration`), the
//! functions a class gives for those of an interface (`Types::links`)
//! and the places of type parameters. This file reads those notes for
//! a whole program, as places in files, and answers from them:
//!
//! 1. **Load.** A program is loaded from each of its starts (`Starts`,
//!    chosen by `lsp.rs`): the file its `main` is, the file the editor
//!    asks about, every file that holds a test, and every other file of
//!    the folder that none of those reaches, for it may be a program of
//!    its own that uses the same module. Each is checked, and the places
//!    of the record are turned into places in files. A start with a
//!    mistake is named and refuses a rename when it reaches the file of
//!    what is renamed, or cannot be read as far as its imports; one that
//!    does not reach that file is left out of it.
//! 2. **Place each name exactly.** Most places the checker notes are
//!    where the name is written. Three kinds are not, and are worked out
//!    from the written tokens, by a rule the grammar fixes: a `let`, a
//!    `var`, a `const`, a class, an enum, an interface and a loop's
//!    variable are placed where their statement starts, and the name is
//!    the first name written on that line from there; `shapes.area` is
//!    placed at `shapes`, and the name is the one after the dots; a name
//!    inside an f-string is placed at the string (see 4).
//! 3. **Group.** A name and its uses are one thing to rename. So is a
//!    function of an interface with the function each class gives for
//!    it: they are joined.
//! 4. **F-strings.** Every token inside a `{ }` of an f-string has the
//!    string's place, so a use there is known only as "one use, at this
//!    string, spelt N". The names spelt N inside the string are found in
//!    its written text, and if each use at the string spelt N means the
//!    one thing, and there are as many as there are such names, every
//!    name spelt N in the string is that thing. If not, the string's
//!    names are not renamed, and a rename that would need them is
//!    refused (plan Changes 7.2).
//! 5. **Rename, whole or refused.** The edits are made in memory, and the
//!    program is loaded and checked again from every start. It must have
//!    no mistake, and every name must mean what it meant: the record of
//!    the program after the edits, with the places moved by the edits,
//!    must be the record before (plan Changes 7.6). A name that would be
//!    hidden by the new one, or hide another, changes what a name means,
//!    and is refused by that.
//!
//! The answer is a list of edits; the editor makes them, also in files
//! that are not open. Nothing here writes a file.
//!
//! See docs/lsp.md, "Every use of a name, and renaming".

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use crate::checker;
use crate::lexer::{self, Written};
use crate::library;
use crate::modules;
use crate::token::{Span, TokenKind};

/// A place in a file: its path as the loader gives it, and the line and
/// the column, in characters, both counted from 1.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub path: String,
    pub line: usize,
    pub col: usize,
}

/// What a program says of its names, from every start, by place.
#[derive(Default)]
pub struct Record {
    /// Each declaration, by the place of its name, with the name as
    /// written there.
    declared: BTreeMap<Place, String>,
    /// Each use, by the place of its name: the name as written, and the
    /// declaration it means. `None` for what the program did not declare.
    uses: BTreeMap<Place, (String, Option<Place>)>,
    /// The uses inside f-strings: the string's place, the name as
    /// written, and the declaration. One for each use.
    in_strings: Vec<(Place, String, Option<Place>)>,
    /// Where `shapes` is written in `shapes.area`: a module, which is not
    /// renamed (renaming a file with its module is left for later).
    modules: BTreeSet<Place>,
    /// A class's function joined to the interface's, or `None` for an
    /// interface that comes with Zeno.
    links: Vec<(Place, Option<Place>)>,
    /// Where a type parameter is declared or used.
    type_params: BTreeSet<Place>,
    /// The first mistake found from each start that has one.
    mistakes: Vec<Mistake>,
    /// The tokens of each file that was read, as written.
    written: HashMap<String, Written>,
    /// The folder of the program, as the loader writes paths.
    folder: String,
}

/// The files a program is loaded from, and how a file is read.
pub struct Starts<'a> {
    /// The folder of the program: modules are looked for from here.
    pub folder: &'a Path,
    pub starts: Vec<String>,
    /// Files loaded after the starts, each only if no file loaded before
    /// it reached it: the other programs of the folder.
    pub others: Vec<String>,
    pub read: &'a dyn Fn(&str) -> Option<String>,
}

/// A start whose program has a mistake.
struct Mistake {
    start: String,
    /// The files it reaches; `None` when it cannot be read as far as its
    /// imports, so that what it reaches is not known.
    reached: Option<BTreeSet<String>>,
    path: String,
    line: usize,
    message: String,
}

impl Record {
    /// Load the program from each start, check it, and note what the
    /// checker found.
    pub fn of(starts: &Starts) -> Record {
        let mut record = Record { folder: modules::shown(starts.folder), ..Record::default() };
        let mut reached: BTreeSet<String> = BTreeSet::new();
        let others = starts.others.iter().map(|start| (start, true));
        for (start, other) in starts.starts.iter().map(|start| (start, false)).chain(others) {
            if other && reached.contains(start) {
                continue;
            }
            let Some(source) = (starts.read)(start) else { continue };
            let loaded = modules::load_in(starts.folder, start, source, starts.read);
            let files: BTreeSet<String> = loaded.files.iter().map(|file| file.path.clone()).collect();
            reached.extend(files.iter().cloned());
            let program = match &loaded.program {
                Ok(program) => program,
                Err(errors) => {
                    record.mistaken(start, None, &loaded, errors);
                    continue;
                }
            };
            let (errors, types) =
                checker::check_by(program, checker::Rules { strict: false, one_owner: false, firmware: false });
            record.mistaken(start, Some(files), &loaded, &errors);
            record.note(&loaded, &types);
        }
        record
    }

    fn mistaken(&mut self, start: &str, reached: Option<BTreeSet<String>>, loaded: &modules::Loaded, errors: &[crate::error::Error]) {
        if let Some(error) = errors.first() {
            let path = loaded.files.get(error.span.file()).map_or(String::new(), |file| file.path.clone());
            let (line, message) = (error.span.line_in_file(), error.message.clone());
            self.mistakes.push(Mistake { start: start.to_string(), reached, path, line, message });
        }
    }

    /// The first mistake of a start that reaches one of these files, or
    /// cannot be read far enough to say: why nothing there is renamed.
    fn mistake_reaching<'a>(&self, paths: impl Iterator<Item = &'a String> + Clone) -> Option<String> {
        let mistake = self.mistakes.iter().find(|mistake| match &mistake.reached {
            Some(reached) => paths.clone().any(|path| reached.contains(path)),
            None => true,
        })?;
        let Mistake { start, path, line, message, .. } = mistake;
        let from = match path == start {
            true => String::new(),
            false => format!(" (the program that starts at {start})"),
        };
        Some(format!("the program has a mistake, so nothing is renamed until it is mended: line {line} of {path}{from}: {message}"))
    }

    /// The place in a file of a place in the joined program.
    fn place(loaded: &modules::Loaded, span: Span) -> Option<Place> {
        let file = loaded.files.get(span.file())?;
        let span = span.shown();
        Some(Place { path: file.path.clone(), line: span.line_in_file(), col: span.col })
    }

    /// The tokens of a file of the program, lexed once.
    fn written(&mut self, loaded: &modules::Loaded, path: &str) -> Option<&Written> {
        if !self.written.contains_key(path) {
            let source = &loaded.files.iter().find(|file| file.path == path)?.source;
            self.written.insert(path.to_string(), lexer::lex_written(source).ok()?);
        }
        self.written.get(path)
    }

    fn note(&mut self, loaded: &modules::Loaded, types: &checker::Types) {
        // Declarations first: a use is turned into the place of the name
        // of what it means.
        let mut by_name: HashMap<String, Place> = HashMap::new();
        for declared in types.declarations() {
            let shown = crate::ast::shown_name(&declared.name).to_string();
            if let Some(Named::Name(place)) = self.named(loaded, declared.at, &declared.name) {
                by_name.insert(declared.name.clone(), place.clone());
                self.declared.insert(place, shown);
            }
        }
        // The uses inside f-strings of this start, one for each: two
        // `{total}` in one string are two uses at the string's place.
        let mut in_strings: Vec<(Place, String, Option<Place>)> = Vec::new();
        let declared_at = |this: &mut Record, span: Option<Span>, name: &str| -> Option<Place> {
            match this.named(loaded, span?, name)? {
                Named::Name(place) => Some(place),
                _ => None,
            }
        };
        for used in types.uses() {
            let shown = crate::ast::shown_name(&used.name).to_string();
            let declared = declared_at(self, used.declared, &used.name);
            match self.named(loaded, used.at, &used.name) {
                Some(Named::Name(place)) => drop(self.uses.insert(place, (shown, declared))),
                Some(Named::Dotted { head, name }) => {
                    self.modules.insert(head);
                    self.uses.insert(name, (shown, declared));
                }
                Some(Named::InString(string)) => in_strings.push((string, shown, declared)),
                None => {}
            }
        }
        // `from shapes import area`: a use of `shapes.area`, written
        // where the line names it.
        for (span, name) in &loaded.imported {
            if let (Some(place), Some(declared)) = (Self::place(loaded, *span), by_name.get(name)) {
                self.uses.insert(place, (crate::ast::shown_name(name).to_string(), Some(declared.clone())));
            }
        }
        for (given, asked) in types.links() {
            let given = Self::place(loaded, *given);
            let asked = asked.and_then(|asked| Self::place(loaded, asked));
            if let Some(given) = given {
                self.links.push((given, asked));
            }
        }
        for span in types.type_params() {
            if let Some(place) = Self::place(loaded, *span) {
                self.type_params.insert(place);
            }
        }
        // Another start that reaches the same file notes the same uses
        // again: each is kept as many times as one start found it.
        let mut found: BTreeMap<(Place, String, Option<Place>), usize> = BTreeMap::new();
        for used in self.in_strings.drain(..) {
            *found.entry(used).or_default() += 1;
        }
        let mut here: BTreeMap<(Place, String, Option<Place>), usize> = BTreeMap::new();
        for used in in_strings {
            *here.entry(used).or_default() += 1;
        }
        for (used, count) in here {
            let most = found.entry(used).or_default();
            *most = (*most).max(count);
        }
        for (used, count) in found {
            self.in_strings.extend(std::iter::repeat_n(used, count));
        }
    }

    /// Where the name `name` is written, from a place the checker noted.
    /// `name` is as the joined program knows it: `shapes.area`.
    fn named(&mut self, loaded: &modules::Loaded, span: Span, name: &str) -> Option<Named> {
        let shown = crate::ast::shown_name(name);
        let dotted = name.contains('.');
        let place = Self::place(loaded, span)?;
        let path = place.path.clone();
        let written = self.written(loaded, &path)?;
        let at = |index: usize| Place { path: path.clone(), line: written.tokens[index].span.line, col: written.tokens[index].span.col };
        let Some(here) = written.tokens.iter().position(|token| token.span.line == place.line && token.span.col == place.col) else {
            // A name inside an `f"""` is placed at its brace (119.4):
            // the uses are the text's, found by where it stands.
            let index = (0..written.tokens.len()).find(|&index| {
                let token = &written.tokens[index];
                let chars: Vec<char> = written.texts[index].chars().collect();
                let start = Place { path: path.clone(), line: token.span.line, col: token.span.col };
                matches!(token.kind, TokenKind::Str { formatted: true, lines: true, .. })
                    && (token.span.line, token.span.col) <= (place.line, place.col)
                    && (place.line, place.col) < place_in(&chars, &start, chars.len())
            })?;
            return Some(Named::InString(at(index)));
        };
        let is = |index: usize, name: &str| matches!(&written.tokens.get(index).map(|token| &token.kind), Some(TokenKind::Ident(word)) if word == name);
        let dot_after = |index: usize| written.tokens.get(index + 1).map(|token| &token.kind) == Some(&TokenKind::Dot);
        match &written.tokens[here].kind {
            // `shapes.area`, `drivers.uart.send`: a name of a module of the
            // program, placed where the module is written as the file
            // imports it. The name is after the dots.
            TokenKind::Ident(_) if dotted && dot_after(here) => {
                let mut index = here;
                while dot_after(index) && matches!(written.tokens.get(index + 2).map(|token| &token.kind), Some(TokenKind::Ident(_))) {
                    index += 2;
                    if is(index, shown) {
                        return Some(Named::Dotted { head: place, name: at(index) });
                    }
                }
                None
            }
            TokenKind::Ident(word) if word == shown => Some(Named::Name(place)),
            TokenKind::Str { formatted: true, .. } => Some(Named::InString(place)),
            // A statement placed where it starts: the first name written
            // on its line from there. `packed class Reg` starts with a
            // word that is no keyword, and is placed the same way (audit
            // TOOLS-7).
            TokenKind::Ident(word) if word != "packed" => None,
            _ => (here..written.tokens.len())
                .take_while(|&index| written.tokens[index].span.line == place.line)
                .find(|&index| is(index, shown))
                .map(|index| Named::Name(at(index))),
        }
    }
}

/// Where a name the checker noted is written.
enum Named {
    Name(Place),
    /// `shapes.area`: where the module is written, and the name.
    Dotted { head: Place, name: Place },
    /// Inside an f-string, at this place.
    InString(Place),
}

/// The names written inside the `{ }` parts of an f-string, each with
/// its place: `f"{count} of {total}"` has `count` and `total`. `None`
/// where a part cannot be placed exactly: a part with a `\` in it, whose
/// written text is not the text the parser reads.
fn names_in_string(written: &str, at: &Place) -> Option<Vec<(String, Place)>> {
    let chars: Vec<char> = written.chars().collect();
    // `f"` in front, and the closing quote; an `f"""` has three of each
    // (119.6), and its places count its lines.
    let long = written.starts_with("f\"\"\"");
    let start = chars.iter().position(|c| *c == '"' || *c == '\'')? + if long { 3 } else { 1 };
    let end = chars.len().checked_sub(if long { 3 } else { 1 })?;
    let mut names = Vec::new();
    let mut i = start;
    while i < end {
        let c = chars[i];
        if (c == '{' || c == '}') && chars.get(i + 1) == Some(&c) {
            i += 2;
            continue;
        }
        if c != '{' {
            i += 1;
            continue;
        }
        // As `parser::format_parts` finds the part's end.
        let from = i + 1;
        let (mut depth, mut colon, mut close, mut quote) = (0, None, None, None);
        for (j, &c) in chars.iter().enumerate().take(end).skip(from) {
            if let Some(open) = quote {
                if c == open {
                    quote = None;
                }
                continue;
            }
            match c {
                '"' | '\'' => quote = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' => depth -= 1,
                '}' if depth > 0 => depth -= 1,
                '}' => {
                    close = Some(j);
                    break;
                }
                ':' if depth == 0 && colon.is_none() => colon = Some(j),
                _ => {}
            }
        }
        let close = close?;
        let part: String = chars[from..colon.unwrap_or(close)].iter().collect();
        if part.contains('\\') {
            return None;
        }
        for token in lexer::lex(&part).ok()? {
            if let TokenKind::Ident(name) = token.kind {
                let (line, col) = place_in(&chars, at, from + token.span.col - 1);
                names.push((name, Place { path: at.path.clone(), line, col }));
            }
        }
        i = close + 1;
    }
    Some(names)
}

/// The line and column of the character `index` places into a token's
/// written text, which begins at `at`: a text between `"""` holds lines.
fn place_in(chars: &[char], at: &Place, index: usize) -> (usize, usize) {
    match chars[..index.min(chars.len())].iter().rposition(|&c| c == '\n') {
        None => (at.line, at.col + index),
        Some(line_end) => (at.line + chars[..line_end].iter().filter(|&&c| c == '\n').count() + 1, index - line_end),
    }
}

/// What a rename or a request for references is about: the declarations
/// that are renamed together, and every place their name is written.
pub struct Thing {
    /// The name as written.
    pub name: String,
    /// Where it is declared: one place, or one for an interface and for
    /// each class that gives its function.
    pub declarations: Vec<Place>,
    /// Every other place the name is written, each once.
    pub uses: Vec<Place>,
    /// Why it cannot be renamed, if it cannot.
    pub refused: Option<String>,
}

impl Thing {
    /// Every place the name is written, declarations first.
    pub fn places(&self) -> impl Iterator<Item = &Place> {
        self.declarations.iter().chain(&self.uses)
    }
}

impl Record {
    /// The name at a place, and what it is.
    pub fn at(&self, place: &Place) -> Option<Result<Thing, String>> {
        let covers = |at: &Place, name: &str| at.path == place.path && at.line == place.line && at.col <= place.col && place.col < at.col + name.chars().count();
        let on = |at: &Place| self.word(at).is_some_and(|word| covers(at, word));
        if self.type_params.iter().any(on) {
            return Some(Err("this is a type parameter, and renaming one is left for later".to_string()));
        }
        if self.modules.iter().any(on) {
            return Some(Err("this names a module, and renaming a module with its file is left for later".to_string()));
        }
        let meant = match self.declared.iter().find(|(at, name)| covers(at, name)) {
            Some((at, _)) => Some(at.clone()),
            None => match self.uses.iter().find(|(at, (name, _))| covers(at, name)) {
                Some((_, (name, None))) => {
                    return Some(Err(format!(
                        "`{name}` is not declared in a file of this program: it comes with Zeno, or from a block of \
                         another language, so it is not renamed here"
                    )))
                }
                Some((_, (_, declared))) => declared.clone(),
                None => self.in_string_at(place)?,
            },
        };
        let declared = meant?;
        Some(Ok(self.thing(&declared)))
    }

    /// The name written at a place a declaration or a use has.
    fn word(&self, at: &Place) -> Option<&str> {
        let written = self.written.get(&at.path)?;
        let index = written.tokens.iter().position(|token| token.span.line == at.line && token.span.col == at.col)?;
        match &written.tokens[index].kind {
            TokenKind::Ident(word) => Some(word),
            _ => None,
        }
    }

    /// The declaration the name at `place` inside an f-string means, if
    /// the string says it exactly (rule 4 at the top of this file).
    fn in_string_at(&self, place: &Place) -> Option<Option<Place>> {
        let (string, written) = self.string_at(place)?;
        let names = names_in_string(&written, &string)?;
        let (name, _) = names.iter().find(|(name, at)| at.line == place.line && at.col <= place.col && place.col < at.col + name.chars().count())?;
        Some(self.string_means(&string, name, &names))
    }

    /// The f-string that holds a place, and its written text.
    fn string_at(&self, place: &Place) -> Option<(Place, String)> {
        let written = self.written.get(&place.path)?;
        (0..written.tokens.len()).find_map(|index| {
            let token = &written.tokens[index];
            let text = &written.texts[index];
            let chars: Vec<char> = text.chars().collect();
            let start = Place { path: place.path.clone(), line: token.span.line, col: token.span.col };
            let ends = place_in(&chars, &start, chars.len());
            let inside = (token.span.line, token.span.col) <= (place.line, place.col) && (place.line, place.col) < ends;
            match (&token.kind, inside) {
                (TokenKind::Str { formatted: true, .. }, true) => {
                    Some((Place { path: place.path.clone(), line: token.span.line, col: token.span.col }, text.clone()))
                }
                _ => None,
            }
        })
    }

    /// What every name spelt `name` in one f-string means: the one
    /// declaration, when the record says so exactly; `None` if not.
    fn string_means(&self, string: &Place, name: &str, names: &[(String, Place)]) -> Option<Place> {
        let uses: Vec<&Option<Place>> =
            self.in_strings.iter().filter(|(at, shown, _)| at == string && shown == name).map(|(_, _, declared)| declared).collect();
        let spelt = names.iter().filter(|(written, _)| written == name).count();
        let first = uses.first().cloned().cloned().flatten()?;
        (uses.len() == spelt && uses.iter().all(|declared| declared.as_ref() == Some(&first))).then_some(first)
    }

    /// Everything that is renamed with the declaration at `declared`.
    fn thing(&self, declared: &Place) -> Thing {
        // A function of an interface and the functions classes give for
        // it are one name.
        let mut group: BTreeSet<Place> = BTreeSet::from([declared.clone()]);
        let mut refused = None;
        loop {
            let before = group.len();
            for (given, asked) in &self.links {
                match asked {
                    Some(asked) if group.contains(given) || group.contains(asked) => {
                        group.insert(given.clone());
                        group.insert(asked.clone());
                    }
                    None if group.contains(given) => {
                        refused = Some("this is a function an interface that comes with Zeno asks for (`release` of \
                                        `Resource`), so it is not renamed"
                            .to_string())
                    }
                    _ => {}
                }
            }
            if group.len() == before {
                break;
            }
        }
        let name = self.declared.get(declared).cloned().unwrap_or_default();
        let places: Vec<Place> = group.iter().cloned().collect();
        let mut uses: Vec<Place> =
            self.uses.iter().filter(|(_, (_, meant))| meant.as_ref().is_some_and(|meant| group.contains(meant))).map(|(at, _)| at.clone()).collect();
        // The names inside f-strings.
        let strings: BTreeSet<&Place> = self
            .in_strings
            .iter()
            .filter(|(_, _, meant)| meant.as_ref().is_some_and(|meant| group.contains(meant)))
            .map(|(string, ..)| string)
            .collect();
        for string in strings {
            let text = self.string_at(string).map(|(_, text)| text);
            let names = text.as_deref().and_then(|text| names_in_string(text, string));
            match names.as_ref().and_then(|names| self.string_means(string, &name, names).map(|meant| (names, meant))) {
                Some((names, meant)) if group.contains(&meant) => {
                    uses.extend(names.iter().filter(|(written, _)| *written == name).map(|(_, at)| at.clone()))
                }
                _ => {
                    uses.push(string.clone());
                    refused.get_or_insert(format!(
                        "`{name}` is written in an f-string on line {} of {}, beside something else of that name, \
                         so it cannot be told apart there. Rename it there by hand first, or take it out of the string",
                        string.line, string.path
                    ));
                }
            }
        }
        uses.sort();
        uses.dedup();
        uses.retain(|place| !places.contains(place));
        // A declaration that is not in a file of the program's own.
        let packages = format!("{}/{}/", self.folder, crate::package::FOLDER);
        for place in group.iter() {
            let own = place.path.starts_with(&format!("{}/", self.folder)) && !place.path.starts_with(&packages);
            if library::PARTS.iter().any(|part| part.path == place.path) {
                refused.get_or_insert(format!("`{name}` comes with Zeno, written in Zeno, so it is not renamed here"));
            } else if self.is_import_line(place) {
                refused.get_or_insert(format!("`{name}` comes with Zeno, so it is not renamed here"));
            } else if !own {
                refused.get_or_insert(format!(
                    "`{name}` is declared in {}, a package this program needs. Open the package and rename it there",
                    place.path
                ));
            }
        }
        Thing { name, declarations: places, uses, refused }
    }

    /// Is this place on an `import` line? A name a module that comes with
    /// Zeno gives is declared where it is imported.
    fn is_import_line(&self, place: &Place) -> bool {
        let Some(written) = self.written.get(&place.path) else { return false };
        let first = written.tokens.iter().find(|token| token.span.line == place.line && token.kind != TokenKind::Newline);
        matches!(first.map(|token| &token.kind), Some(TokenKind::From | TokenKind::Import))
    }

    /// Every use and declaration, with what it means, as places that
    /// edits move: what must stay the same after a rename.
    fn meanings(&self, moved: &dyn Fn(&Place) -> Place) -> BTreeSet<(Place, Option<Place>)> {
        let mut all: BTreeSet<(Place, Option<Place>)> = BTreeSet::new();
        for (at, (_, meant)) in &self.uses {
            all.insert((moved(at), meant.as_ref().map(moved)));
        }
        for at in self.declared.keys() {
            all.insert((moved(at), Some(moved(at))));
        }
        for (at, _, meant) in &self.in_strings {
            all.insert((moved(at), meant.as_ref().map(moved)));
        }
        all
    }
}

/// One edit: the name at a place becomes another.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub at: Place,
    /// How many characters the old name has.
    pub old: usize,
    pub new: String,
}

/// Rename the thing at `place` to `new`: the edits, or why not.
pub fn rename(starts: &Starts, place: &Place, new: &str) -> Result<Vec<Edit>, String> {
    let record = Record::of(starts);
    let thing = prepare(&record, place)?;
    // The new name must be one name, and no word of the language.
    let words: Option<Vec<TokenKind>> = lexer::lex(new)
        .ok()
        .map(|tokens| tokens.into_iter().map(|token| token.kind).filter(|kind| !matches!(kind, TokenKind::Newline | TokenKind::Eof)).collect());
    match words.as_deref() {
        Some([TokenKind::Ident(word)]) if word == new => {}
        _ => return Err(format!("`{new}` is not a name: a name is letters, digits and `_`, begins with a letter or `_`, and is no word of the language")),
    }
    if new.contains('.') || crate::ast::shown_name(new) != new {
        return Err(format!("`{new}` is not a name"));
    }
    let edits: Vec<Edit> = thing.places().map(|at| Edit { at: at.clone(), old: thing.name.chars().count(), new: new.to_string() }).collect();

    // The guard: the program after the edits checks, and every name in
    // it means what it meant.
    let mut texts: HashMap<String, String> = HashMap::new();
    for edit in &edits {
        if !texts.contains_key(&edit.at.path) {
            let text = (starts.read)(&edit.at.path).ok_or_else(|| format!("{} cannot be read", edit.at.path))?;
            texts.insert(edit.at.path.clone(), text);
        }
    }
    for (path, text) in texts.iter_mut() {
        *text = edited(text, edits.iter().filter(|edit| edit.at.path == *path));
    }
    let read = |path: &str| texts.get(path).cloned().or_else(|| (starts.read)(path));
    let after = Record::of(&Starts { folder: starts.folder, starts: starts.starts.clone(), others: starts.others.clone(), read: &read });
    // A start that had a mistake before had none that reaches what is
    // renamed (`prepare`), and is left out here too.
    let had = |start: &str| record.mistakes.iter().any(|mistake| mistake.start == start);
    if let Some(Mistake { path, line, message, .. }) = after.mistakes.iter().find(|mistake| !had(&mistake.start)) {
        return Err(format!("renaming `{}` to `{new}` would leave a mistake, on line {line} of {path}: {message}", thing.name));
    }
    let moved = |at: &Place| moved(at, &edits);
    let before = record.meanings(&moved);
    let now = after.meanings(&|at: &Place| at.clone());
    if let Some((at, _)) = before.symmetric_difference(&now).next() {
        return Err(format!(
            "renaming `{}` to `{new}` would change what a name means, on line {} of {}: `{new}` is declared already \
             where it would hide that name, or be hidden by it",
            thing.name, at.line, at.path
        ));
    }
    Ok(edits)
}

/// What a rename at `place` would change, or why it is refused, before a
/// new name is given.
pub fn prepare(record: &Record, place: &Place) -> Result<Thing, String> {
    if let Some(why) = record.mistake_reaching(std::iter::once(&place.path)) {
        return Err(why);
    }
    let thing = match record.at(place) {
        Some(Ok(thing)) => thing,
        Some(Err(why)) => return Err(why),
        None => return Err("there is no name here that this program declares".to_string()),
    };
    if let Some(why) = record.mistake_reaching(thing.declarations.iter().map(|place| &place.path)) {
        return Err(why);
    }
    match &thing.refused {
        Some(why) => Err(why.clone()),
        None => Ok(thing),
    }
}

/// Where a place is after the edits: further along its line by what
/// each edit before it on that line added.
fn moved(at: &Place, edits: &[Edit]) -> Place {
    let shift: isize = edits
        .iter()
        .filter(|edit| edit.at.path == at.path && edit.at.line == at.line && edit.at.col < at.col)
        .map(|edit| edit.new.chars().count() as isize - edit.old as isize)
        .sum();
    Place { path: at.path.clone(), line: at.line, col: (at.col as isize + shift) as usize }
}

/// A text with the edits made.
fn edited<'a>(text: &str, edits: impl Iterator<Item = &'a Edit>) -> String {
    let mut by_line: BTreeMap<usize, Vec<&Edit>> = BTreeMap::new();
    for edit in edits {
        by_line.entry(edit.at.line).or_default().push(edit);
    }
    let mut out = String::new();
    for (number, line) in text.split_inclusive('\n').enumerate() {
        let mut chars: Vec<char> = line.chars().collect();
        if let Some(edits) = by_line.get_mut(&(number + 1)) {
            // From the right, so that each column still holds.
            edits.sort_by_key(|edit| std::cmp::Reverse(edit.at.col));
            for edit in edits.iter() {
                let from = edit.at.col - 1;
                chars.splice(from..from + edit.old, edit.new.chars());
            }
        }
        out.extend(chars);
    }
    out
}
