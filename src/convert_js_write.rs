//! `zeno convert program.js` and `program.ts`: the file as a whole
//! (docs/convert-js.md, decisions chapter 64). Which pieces are kept as
//! JavaScript, the `inline node` block that holds them, and the order of
//! what is written.
//!
//! A piece is a statement at the file's left margin. What one side may
//! ask of the other decides which pieces are kept:
//!
//! - JavaScript can use only JavaScript. A function, a class or a
//!   variable that a kept piece uses is kept.
//! - A variable lives on one side. A piece of Zeno that gives a kept
//!   variable a new value is kept.
//! - Zeno uses what is kept through the block: a kept function is called
//!   as `js.f(...)`, a kept class is made with `node.new(js.K, ...)`, a
//!   kept variable is read as `js.x`.
//!
//! The block is made once, where it is written, and a kept statement
//! runs when the Zeno gets to it: each is a function of the block,
//! `convert_line_12`, that the Zeno calls in its place. So what the
//! program prints comes in the order the file prints it.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::convert::{Converted, KeptPiece, Note, Report};
use crate::convert_js::*;
use crate::convert_js_lines::*;

/// The words of Zeno, and the names that what is written uses: a name of
/// JavaScript that is one of them is written with a `_` after it.
const ZENO_NAMES: &[&str] = &[
    "let", "var", "const", "function", "return", "if", "else", "for", "in", "while", "unsafe", "private", "interface", "owned", "take", "strict",
    "break", "continue", "match", "case", "class", "enum", "try", "except", "raise", "raises", "assert", "as", "from", "import", "and", "or", "not",
    "is", "true", "false", "none", "self", "test", "inline", "print", "len", "range", "int", "float", "str", "abs", "min", "max", "sum", "allocate",
    "free", "char", "input", "list", "dict", "bool", "math", "program", "node", "copy", "Error", "number_text", "remainder", "int32", "uint32",
    "index_of", "index_in", "replace_first", "repeat", "pad_start", "pad_end", "switch_value", "error", "sets",
];

/// What a piece is, for the file as a whole.
#[derive(Debug, Clone)]
enum Kind {
    /// `function f() {}`, or `const f = () => ...`, which says so.
    Function { name: String, func: Rc<Func>, from_const: bool },
    Class(Rc<Class>),
    /// `const a = 1, b = 2`: the names it declares.
    Vars(Vec<String>),
    /// `import ... from "m"`: the names it gives.
    Import(Vec<String>),
    /// An interface, a type, `"use strict"`: nothing to write.
    Nothing,
    /// Any other statement.
    Statement,
    /// A piece that could not be read: what its first words say it is.
    Unread { function: Option<String>, class: Option<String>, var: Option<String> },
}

struct Unit {
    piece: Piece,
    kind: Kind,
    kept: Option<(usize, String)>,
    label: String,
    /// The first line of the comments right above it, which go with it.
    lead: usize,
    /// The names it uses, and those it gives new values.
    mentions: HashSet<String>,
    assigns: HashSet<String>,
    /// How many pieces before it start on the same line: two kept
    /// statements on one line each need a name of their own (audit
    /// convert-js-java-3).
    same_line: usize,
}

/// What one round wrote for a piece.
struct Written {
    lines: Vec<String>,
    helpers: BTreeSet<Helper>,
    notes: Vec<(Note, usize)>,
    imports: BTreeSet<&'static str>,
}

fn language(ts: bool) -> &'static str {
    if ts {
        "TypeScript"
    } else {
        "JavaScript"
    }
}

/// A file that cannot be read at all: kept whole, as it was written.
fn whole(source: &str, ts: bool, why: String) -> Converted {
    let block = if source.contains("kept_js") { "kept_file" } else { "kept_js" };
    let mut lines = vec!["import node".to_string(), String::new(), format!("let {block} = inline node {{")];
    for line in source.lines() {
        let line = line.trim_end();
        if line.starts_with("#!") {
            continue;
        }
        lines.push(if line.is_empty() { String::new() } else { format!("    {line}") });
    }
    lines.push("}".to_string());
    let mut warnings = Vec::new();
    if ts {
        warnings.push("the block holds the TypeScript as it was written, and Node runs a block as JavaScript: its types must come out for it to run.".to_string());
    }
    let report = Report { pieces: 0, noted: Vec::new(), kept: Vec::new(), whole: Some(why), warnings, language: language(ts) };
    Converted { zeno: format!("{}\n", lines.join("\n")), report }
}

fn token_text(tok: &Tok) -> String {
    match &tok.kind {
        T::Name(name) => name.clone(),
        T::Punct(punct) => punct.to_string(),
        T::Private(name) => format!("#{name}"),
        T::Str(_) | T::Template(_) => "\"...\"".to_string(),
        T::Num(..) => "0".to_string(),
        _ => "...".to_string(),
    }
}

/// The first words of a piece, to name it by: `console.log`, `total`.
fn first_words(toks: &[Tok]) -> String {
    let mut out = String::new();
    for (at, tok) in toks.iter().take(6).enumerate() {
        if matches!(tok.kind, T::Punct("(") | T::Punct("=") | T::Punct("{") | T::Punct(";") | T::Punct("[")) {
            break;
        }
        let text = token_text(tok);
        let joined = matches!(tok.kind, T::Punct(".")) || at > 0 && matches!(toks[at - 1].kind, T::Punct("."));
        if !out.is_empty() && !joined {
            out.push(' ');
        }
        out.push_str(&text);
    }
    format!("`{}`", out.trim())
}

/// What a piece that could not be read begins with: `function f`,
/// `class K`, `const x`.
fn unread_kind(toks: &[Tok]) -> Kind {
    let mut at = 0;
    while toks.get(at).is_some_and(|tok| matches!(&tok.kind, T::Name(word) if word == "export" || word == "default" || word == "async" || word == "declare")) {
        at += 1;
    }
    let word = |at: usize| match toks.get(at).map(|tok| &tok.kind) {
        Some(T::Name(name)) => Some(name.clone()),
        _ => None,
    };
    let mut kind = Kind::Unread { function: None, class: None, var: None };
    match word(at).as_deref() {
        Some("function") => {
            let name = if toks.get(at + 1).is_some_and(|tok| tok.kind == T::Punct("*")) { word(at + 2) } else { word(at + 1) };
            kind = Kind::Unread { function: name, class: None, var: None };
        }
        // `class extends A {}` has no name: `extends` is not one.
        Some("class") => kind = Kind::Unread { function: None, class: word(at + 1).filter(|name| name != "extends" && name != "implements"), var: None },
        Some("const" | "let" | "var") => kind = Kind::Unread { function: None, class: None, var: word(at + 1) },
        _ => {}
    }
    kind
}

fn label(kind: &Kind, stmt: &Kept<Stmt>, toks: &[Tok]) -> String {
    match kind {
        Kind::Function { name, .. } => format!("function `{name}`"),
        Kind::Class(class) => format!("class `{}`", class.name),
        Kind::Vars(names) => format!("`{}`", names.join("`, `")),
        Kind::Import(_) => match stmt {
            Ok(Stmt { kind: S::Import(_, module), .. }) => format!("the `import` of \"{module}\""),
            _ => "an `import`".into(),
        },
        Kind::Unread { function: Some(name), .. } => format!("function `{name}`"),
        Kind::Unread { class: Some(name), .. } => format!("class `{name}`"),
        Kind::Unread { var: Some(name), .. } => format!("`{name}`"),
        _ => match stmt.as_ref().map(|stmt| &stmt.kind) {
            Ok(S::If(..)) => "an `if`".into(),
            Ok(S::For(..)) | Ok(S::ForOf(..)) | Ok(S::ForIn(..)) => "a `for` loop".into(),
            Ok(S::While(..)) | Ok(S::DoWhile(..)) => "a `while` loop".into(),
            Ok(S::Switch(..)) => "a `switch`".into(),
            Ok(S::Try(..)) => "a `try`".into(),
            Ok(S::Block(_)) => "a block".into(),
            _ => first_words(toks),
        },
    }
}

/// The names in a pattern: `[a, {b}]` declares `a` and `b`.
fn pattern_names(pattern: &Pattern, out: &mut Vec<String>) {
    match pattern {
        Pattern::Name(name) => out.push(name.clone()),
        Pattern::Array(items) => {
            for item in items.iter().flatten() {
                pattern_names(item, out);
            }
        }
        Pattern::Object(fields) => {
            for (_, item) in fields {
                pattern_names(item, out);
            }
        }
        Pattern::Other(_) => {}
    }
}

/// `const x = require("m")` and `const { a, b: c } = require("m")`: an
/// `import`, by the other way of writing one.
fn required(stmt: &Stmt) -> Option<Stmt> {
    let S::Var(Decl::Const, decls) = &stmt.kind else { return None };
    let [Declarator { target, ann: None, init: Some(init) }] = decls.as_slice() else { return None };
    let E::Call(callee, args) = &init.kind else { return None };
    let (E::Name(word), [Expr { kind: E::Str(module), .. }]) = (&callee.kind, args.as_slice()) else { return None };
    if word != "require" {
        return None;
    }
    let import = match target {
        Pattern::Name(name) => Import::All(name.clone()),
        Pattern::Object(fields) => {
            let mut pairs = Vec::new();
            for (field, item) in fields {
                let Pattern::Name(local) = item else { return None };
                pairs.push((field.clone(), local.clone()));
            }
            Import::Names(pairs)
        }
        _ => return None,
    };
    Some(Stmt { kind: S::Import(vec![import], module.clone()), line: stmt.line })
}

fn kind_of(stmt: &Stmt) -> Kind {
    match &stmt.kind {
        S::Function(func) => match &func.name {
            Some(name) => Kind::Function { name: name.clone(), func: func.clone(), from_const: false },
            None => Kind::Statement,
        },
        S::Class(class) => Kind::Class(class.clone()),
        S::Var(decl, decls) => {
            // `const f = (x) => ...`: a function.
            if let ([Declarator { target: Pattern::Name(name), ann: None, init: Some(Expr { kind: E::Func(func), .. }) }], Decl::Const) = (decls.as_slice(), decl) {
                let body = match &func.body {
                    Body::Expr(value) => Body::Block(vec![Stmt { kind: S::Return(Some((**value).clone())), line: value.line }]),
                    Body::Block(stmts) => Body::Block(stmts.clone()),
                };
                let func = Func { name: Some(name.clone()), body, ..(**func).clone() };
                return Kind::Function { name: name.clone(), func: Rc::new(func), from_const: true };
            }
            let mut names = Vec::new();
            for decl in decls {
                pattern_names(&decl.target, &mut names);
            }
            Kind::Vars(names)
        }
        S::Import(imports, _) => {
            let mut names = Vec::new();
            for import in imports {
                match import {
                    Import::Default(name) | Import::All(name) => names.push(name.clone()),
                    Import::Names(pairs) => names.extend(pairs.iter().map(|(_, local)| local.clone())),
                }
            }
            Kind::Import(names)
        }
        S::Interface(..) | S::TypeAlias(..) | S::Empty => Kind::Nothing,
        S::Expr(Expr { kind: E::Str(text), .. }) if text == "use strict" => Kind::Nothing,
        _ => Kind::Statement,
    }
}

/// The names a piece uses, from its tokens: not one after a `.`, and
/// not the name of a field in braces.
fn mentions(toks: &[Tok], out: &mut HashSet<String>) {
    for (at, tok) in toks.iter().enumerate() {
        match &tok.kind {
            T::Name(name) => {
                let after_dot = at > 0 && matches!(toks[at - 1].kind, T::Punct(".") | T::Punct("?."));
                let key = at > 0 && matches!(toks[at - 1].kind, T::Punct("{") | T::Punct(",")) && toks.get(at + 1).is_some_and(|next| next.kind == T::Punct(":"));
                if !after_dot && !key {
                    out.insert(name.clone());
                }
            }
            T::Template(parts) => {
                for part in parts {
                    if let TPart::Code(code) = part {
                        mentions(code, out);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The names declared inside statements: parameters, variables of
/// blocks and loops, the error of a `catch`. At the top, the names the
/// statement itself declares are not counted.
fn declared_inside(stmts: &[Stmt], out: &mut HashSet<String>, top: bool) {
    for stmt in stmts {
        let mut names = Vec::new();
        match &stmt.kind {
            S::Var(_, decls) if !top => {
                for decl in decls {
                    pattern_names(&decl.target, &mut names);
                }
            }
            S::ForOf(_, pattern, _, body) | S::ForIn(_, pattern, _, body) => {
                pattern_names(pattern, &mut names);
                declared_inside(body, out, false);
            }
            S::For(init, _, _, body) => {
                if let Some(init) = init {
                    declared_inside(std::slice::from_ref(&**init), out, false);
                }
                declared_inside(body, out, false);
            }
            S::If(_, a, b) => {
                declared_inside(a, out, false);
                if let Some(b) = b {
                    declared_inside(b, out, false);
                }
            }
            S::While(_, body) | S::DoWhile(body, _) | S::Block(body) => declared_inside(body, out, false),
            S::Try(body, catch, finally) => {
                declared_inside(body, out, false);
                if let Some((pattern, body)) = catch {
                    if let Some(pattern) = pattern {
                        pattern_names(pattern, &mut names);
                    }
                    declared_inside(body, out, false);
                }
                if let Some(body) = finally {
                    declared_inside(body, out, false);
                }
            }
            S::Switch(_, cases) => {
                for case in cases {
                    declared_inside(&case.body, out, false);
                }
            }
            S::Function(func) => {
                if !top {
                    names.extend(func.name.iter().cloned());
                }
                declared_in_func(func, out);
            }
            S::Class(class) => {
                for member in &class.members {
                    if let Member::Method { func, .. } | Member::Constructor(func) = member {
                        declared_in_func(func, out);
                    }
                }
            }
            _ => {}
        }
        out.extend(names);
        each_expr(std::slice::from_ref(stmt), &mut |e| {
            if let E::Func(func) = &e.kind {
                let mut inner = HashSet::new();
                declared_in_func(func, &mut inner);
                out.extend(inner);
            }
        });
    }
}

/// The names a function declares for all of its body: its parameters,
/// and the variables and functions at the top of its body.
fn top_of_func(func: &Func) -> HashSet<String> {
    let mut names = Vec::new();
    for param in &func.params {
        pattern_names(&param.pattern, &mut names);
    }
    if let Body::Block(body) = &func.body {
        for stmt in body {
            match &stmt.kind {
                S::Var(_, decls) => {
                    for decl in decls {
                        pattern_names(&decl.target, &mut names);
                    }
                }
                S::Function(inner) => names.extend(inner.name.iter().cloned()),
                _ => {}
            }
        }
    }
    names.into_iter().collect()
}

fn declared_in_func(func: &Func, out: &mut HashSet<String>) {
    let mut names = Vec::new();
    for param in &func.params {
        pattern_names(&param.pattern, &mut names);
    }
    out.extend(names);
    if let Body::Block(body) = &func.body {
        declared_inside(body, out, false);
    }
}

/// The names a piece that could not be read gives new values, from its
/// tokens.
fn assigned_by_tokens(toks: &[Tok], out: &mut HashSet<String>) {
    for (at, tok) in toks.iter().enumerate() {
        if let T::Name(name) = &tok.kind {
            let next = toks.get(at + 1).map(|tok| &tok.kind);
            let before = at.checked_sub(1).map(|at| &toks[at].kind);
            let assigned = matches!(next, Some(T::Punct(op)) if op.ends_with('=') && !matches!(*op, "==" | "===" | "!=" | "!==" | "<=" | ">=") || *op == "++" || *op == "--");
            if assigned || matches!(before, Some(T::Punct("++") | T::Punct("--"))) {
                out.insert(name.clone());
            }
        }
    }
}

/// Where each line of the source begins, in bytes.
fn line_starts(source: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (at, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(at + 1);
        }
    }
    starts
}

/// The text with each span made blanks, lines and places kept.
/// At each place in `values`, where the word `export` was, `0,` is
/// written.
fn blanked(source: &str, spans: &[(usize, usize)], values: &[usize]) -> String {
    let mut bytes = source.as_bytes().to_vec();
    for (start, end) in spans {
        for at in *start..(*end).min(bytes.len()) {
            if bytes[at] != b'\n' && bytes[at] != b'\r' {
                bytes[at] = b' ';
            }
        }
    }
    for &at in values {
        bytes[at..at + 2].copy_from_slice(b"0,");
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Whether the tokens begin a function or class with a name:
/// `function f`, `function* f`, `async function f`, `class A`.
fn names_a_function_or_class(toks: &[Tok]) -> bool {
    let word = |at: usize, words: &[&str]| matches!(toks.get(at).map(|tok| &tok.kind), Some(T::Name(word)) if words.contains(&word.as_str()));
    let named = |at: usize| matches!(toks.get(at).map(|tok| &tok.kind), Some(T::Name(word)) if word != "extends" && word != "implements");
    let at = if word(0, &["async"]) && word(1, &["function"]) { 1 } else { 0 };
    if word(at, &["function"]) {
        let at = if matches!(toks.get(at + 1).map(|tok| &tok.kind), Some(T::Punct("*"))) { at + 2 } else { at + 1 };
        return named(at);
    }
    word(at, &["class"]) && named(at + 1)
}

/// A text as JavaScript writes one, in double quotes.
fn js_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn convert(source: &str, file: &str, ts: bool) -> Converted {
    let _ = file;
    let lexed = match lex(source) {
        Ok(lexed) => lexed,
        Err(keep) => return whole(source, ts, format!("line {}: {}", keep.line, keep.why)),
    };
    let parsed = parse(&lexed, ts);
    let source_lines: Vec<&str> = source.lines().collect();
    let mut units: Vec<Unit> = Vec::new();
    // The words `export` and `export default` go: the block is a module
    // of its own, and the Zeno is what uses it.
    let mut spans = parsed.types.clone();
    let mut values = Vec::new();
    for mut piece in parsed.pieces {
        if let Ok(stmt) = &piece.stmt {
            if let Some(import) = required(stmt) {
                piece.stmt = Ok(import);
            }
        }
        let toks = &lexed.toks[piece.from..piece.to];
        if piece.exported {
            if let Some(first) = toks.first() {
                spans.push((first.start, first.end));
                if let Some(second) = toks.get(1).filter(|tok| matches!(&tok.kind, T::Name(word) if word == "default")) {
                    spans.push((second.start, second.end));
                    if !names_a_function_or_class(&toks[2..]) {
                        // `export default function () {}`, `export default
                        // { a: 1 }`: without the words it would read as a
                        // function with no name, or a block. `0,` before it
                        // makes it a value, worked out as before.
                        values.push(first.start);
                    }
                }
            }
        }
        let kind = match &piece.stmt {
            Ok(stmt) => kind_of(stmt),
            Err(_) => unread_kind(toks),
        };
        let label = label(&kind, &piece.stmt, toks);
        let mut mentioned = HashSet::new();
        mentions(toks, &mut mentioned);
        // A name the piece declares inside itself is its own: a parameter
        // `scores` is not the variable `scores` of the file.
        if let Ok(stmt) = &piece.stmt {
            let mut inside = HashSet::new();
            declared_inside(std::slice::from_ref(stmt), &mut inside, true);
            // In a function or a class, only the names its functions
            // declare at their own top are theirs throughout. One that a
            // block inside declares is the file's variable elsewhere in the
            // function: `mode = "on"` beside a loop with `let mode` changes
            // the file's `mode` (audit convert-js-java-29).
            let own = match &stmt.kind {
                S::Function(func) => Some(top_of_func(func)),
                S::Class(class) => Some(
                    class
                        .members
                        .iter()
                        .filter_map(|member| match member {
                            Member::Method { func, .. } | Member::Constructor(func) => Some(top_of_func(func)),
                            _ => None,
                        })
                        .flatten()
                        .collect(),
                ),
                _ => None,
            };
            for name in own.unwrap_or(inside) {
                mentioned.remove(&name);
            }
        }
        let mut assigns = HashSet::new();
        match &piece.stmt {
            Ok(stmt) => assigned_stmt(stmt, &mut assigns),
            Err(_) => assigned_by_tokens(toks, &mut assigns),
        }
        // A `var` inside a statement, not in a function, is the file's own
        // variable: `var best` in a loop gives the file's `best` its value
        // (audit convert-js-java-4).
        if let Ok(stmt) = &piece.stmt {
            if !matches!(stmt.kind, S::Var(..)) {
                let mut file_vars = Vec::new();
                nested_vars(stmt, &mut file_vars);
                for name in file_vars {
                    mentioned.insert(name.clone());
                    assigns.insert(name);
                }
            }
        }
        let same_line = units.iter().filter(|unit| unit.piece.line == piece.line).count();
        units.push(Unit { lead: piece.line, piece, kind, kept: None, label, mentions: mentioned, assigns, same_line });
    }
    if units.is_empty() {
        return whole(&blanked(source, &spans, &values), ts, "the file has no statements".to_string());
    }
    let text = blanked(source, &spans, &values);
    let starts = line_starts(source);

    // Comments: those right above a piece go with it.
    let mut previous_end = 0;
    for unit in units.iter_mut() {
        let above: Vec<&Comment> = lexed.comments.iter().filter(|comment| comment.alone && comment.line > previous_end && comment.line < unit.piece.line).collect();
        if let Some(first) = above.first() {
            unit.lead = first.line;
        }
        previous_end = unit.piece.end_line;
    }
    // The comment at the top of the file, before anything: it is the
    // file's, and stays at the top.
    let first_code = units[0].piece.line;
    let mut header_end = 0;
    for comment in &lexed.comments {
        let blanks = source_lines.iter().skip(header_end).take_while(|line| line.trim().is_empty() || line.starts_with("#!")).count();
        if comment.alone && comment.line < first_code && comment.line == header_end + 1 + blanks {
            header_end = comment.end_line;
        } else {
            break;
        }
    }
    // A header with no blank line under it goes with the first piece,
    // but for an `import`, which goes into the block.
    if header_end > 0 && header_end + 1 == first_code && !matches!(units[0].kind, Kind::Import(_)) {
        header_end = 0;
    }
    if units[0].lead <= header_end {
        units[0].lead = units[0].piece.line;
    }

    let mut world = World::default();
    let mut file_names: HashSet<String> = HashSet::new();
    for unit in &units {
        file_names.extend(unit.mentions.iter().cloned());
    }
    for tok in &lexed.toks {
        if let T::Name(name) = &tok.kind {
            file_names.insert(name.clone());
        }
    }
    world.block = ["js", "kept", "kept_js"].into_iter().find(|name| !file_names.contains(*name)).unwrap_or("js_kept").to_string();
    for name in &file_names {
        if ZENO_NAMES.contains(&name.as_str()) {
            let mut renamed = format!("{name}_");
            while file_names.contains(&renamed) {
                renamed.push('_');
            }
            world.renamed.insert(name.clone(), renamed);
        }
    }
    world.used = file_names.clone();
    world.used.extend(ZENO_NAMES.iter().map(|name| name.to_string()));
    world.used.insert(world.block.clone());

    // Interfaces first: the types of the rest are read with them.
    for unit in &units {
        if let Ok(Stmt { kind: S::Interface(name, fields), .. }) = &unit.piece.stmt {
            world.interfaces.insert(name.clone(), fields.clone());
            world.used.insert(name.clone());
        }
    }
    for unit in &units {
        if let Ok(stmt) = &unit.piece.stmt {
            each_expr(std::slice::from_ref(stmt), &mut |e| {
                if let E::Call(callee, _) = &e.kind {
                    if let E::Member(object, method) = &callee.kind {
                        if let E::Name(name) = &object.kind {
                            if matches!(method.as_str(), "push" | "pop" | "shift" | "unshift" | "splice" | "fill" | "copyWithin" | "sort" | "reverse") {
                                world.list_changed.insert(name.clone());
                            }
                        }
                    }
                }
                if let E::Assign(_, target, _) = &e.kind {
                    if let E::Member(object, field) = &target.kind {
                        if let (E::Name(name), "length") = (&object.kind, field.as_str()) {
                            world.list_changed.insert(name.clone());
                        }
                    }
                }
            });
        }
    }
    let mut changed: HashSet<String> = HashSet::new();
    for unit in &units {
        changed.extend(unit.assigns.iter().cloned());
    }
    for (at, unit) in units.iter_mut().enumerate() {
        match unit.kind.clone() {
            Kind::Function { name, func, .. } => {
                world.functions.insert(name.clone(), FnInfo { unit: at, func, key: name });
            }
            Kind::Class(class) => match class_info(&class, at, &world) {
                Ok(info) => {
                    world.classes.insert(class.name.clone(), info);
                }
                Err(keep) => {
                    world.unread_classes.insert(class.name.clone(), at);
                    unit.kept = Some((keep.line, keep.why));
                }
            },
            Kind::Vars(names) => {
                let ann = match &unit.piece.stmt {
                    Ok(Stmt { kind: S::Var(_, decls), .. }) => decls.iter().map(|decl| decl.ann.as_ref().map(|ann| from_annotation(ann, &world.interfaces))).collect::<Vec<_>>(),
                    _ => Vec::new(),
                };
                for (at_name, name) in names.iter().enumerate() {
                    let ann = ann.get(at_name).cloned().flatten();
                    world.globals.insert(name.clone(), GlobalInfo { unit: at, ann, changed: changed.contains(name) });
                }
            }
            Kind::Import(names) => {
                for name in names {
                    world.imported.insert(name, at);
                }
                unit.kept = Some((unit.piece.line, "an `import` lives in the block, as JavaScript loads it".to_string()));
            }
            Kind::Unread { function, class, var } => {
                if let Some(name) = function {
                    // A function that could not be read is still one: a
                    // call of it is a call into the block.
                    let func = Func { name: Some(name.clone()), params: Vec::new(), ret: None, body: Body::Block(Vec::new()), arrow: false, is_async: false, generator: false, generic: false, line: unit.piece.line };
                    world.functions.insert(name.clone(), FnInfo { unit: at, func: Rc::new(func), key: name });
                }
                if let Some(name) = class {
                    world.unread_classes.insert(name, at);
                }
                if let Some(name) = var {
                    world.globals.insert(name, GlobalInfo { unit: at, ann: None, changed: true });
                }
            }
            Kind::Nothing | Kind::Statement => {}
        }
        if let Err(keep) = &unit.piece.stmt {
            unit.kept = Some((keep.line, keep.why.clone()));
        }
    }

    let mut rounds = 0;
    loop {
        spread(&mut units, &world);
        world.kept = units.iter().enumerate().filter(|(_, unit)| unit.kept.is_some()).map(|(at, _)| at).collect();

        let mut round_learn = Learn::default();
        let mut written: Vec<Option<Written>> = Vec::new();
        let mut failed: Vec<(usize, Keep)> = Vec::new();
        let mut waiting: Vec<(usize, Keep)> = Vec::new();
        for (at, unit) in units.iter().enumerate() {
            if unit.kept.is_some() {
                written.push(None);
                continue;
            }
            let inside: Vec<Comment> = lexed.comments.iter().filter(|comment| comment.line >= unit.piece.line && comment.line <= unit.piece.end_line).cloned().collect();
            let (done, learned) = write_unit(&world, unit, inside);
            round_learn.merge(&learned);
            match done {
                Ok(done) => written.push(Some(done)),
                Err(keep) => {
                    if is_later(&keep) {
                        waiting.push((at, keep));
                    } else {
                        failed.push((at, keep));
                    }
                    written.push(None);
                }
            }
        }
        let learned = world.learn.merge(&round_learn);
        rounds += 1;
        if !failed.is_empty() {
            for (at, keep) in failed {
                units[at].kept = Some((keep.line, keep.why));
            }
            continue;
        }
        // What is written must be written from all that is known: a type
        // learned in this round may change a line written before it.
        if learned && rounds < 12 {
            continue;
        }
        if !waiting.is_empty() {
            if !world.final_round {
                world.final_round = true;
                continue;
            }
            for (at, keep) in waiting {
                let keep = without_later(keep);
                units[at].kept = Some((keep.line, keep.why));
            }
            continue;
        }
        let (zeno_lines, owners, notes, warnings) = match assemble(&units, &written, &world, &lexed, &source_lines, &text, &starts, header_end, ts, &parsed.not_erasable) {
            Ok(done) => done,
            Err((at, keep)) => {
                units[at].kept = Some((keep.line, keep.why));
                continue;
            }
        };
        let joined = crate::convert::margins(&format!("{}\n", zeno_lines.join("\n")));
        let found = mistakes(&joined);
        if !found.is_empty() {
            let mut failed: Vec<(usize, String)> = Vec::new();
            for (line, message) in &found {
                if let Some(Some(at)) = owners.get(line.saturating_sub(1)) {
                    if units[*at].kept.is_none() && !failed.iter().any(|(other, _)| other == at) {
                        failed.push((*at, format!("Zeno's checker does not take what the converter wrote for it: {message}")));
                    }
                }
            }
            if failed.is_empty() {
                let (line, message) = &found[0];
                let why = format!("what the converter wrote was not sound Zeno (line {line} of it: {message})");
                // Kept whole with its types blanked, as each piece is
                // (audit convert-js-java-11).
                if units.iter().all(|unit| unit.kept.is_some() || matches!(unit.kind, Kind::Nothing)) {
                    return whole(&text, ts, why);
                }
                for unit in units.iter_mut() {
                    if unit.kept.is_none() {
                        unit.kept = Some((unit.piece.line, why.clone()));
                    }
                }
                continue;
            }
            for (at, why) in failed {
                let line = units[at].piece.line;
                units[at].kept = Some((line, why));
            }
            continue;
        }
        let zeno = crate::format::format(&joined).unwrap_or(joined);
        let mut noted = notes;
        noted.sort_by_key(|(note, line)| (*line, *note));
        noted.dedup();
        let kept = units
            .iter()
            .filter(|unit| !matches!(unit.kind, Kind::Import(_)))
            .filter_map(|unit| unit.kept.as_ref().map(|(at, why)| KeptPiece { line: unit.piece.line, what: unit.label.clone(), at: *at, why: why.clone() }))
            .collect();
        let pieces = units.iter().filter(|unit| !matches!(unit.kind, Kind::Import(_) | Kind::Nothing)).count();
        let report = Report { pieces, noted, kept, whole: None, warnings, language: language(ts) };
        return Converted { zeno: crate::convert::with_raises(&zeno), report };
    }
}

/// What makes a class of Zeno from a class of JavaScript: fields given
/// their values by the constructor, or with values of their own.
fn class_info(class: &Class, unit: usize, world: &World) -> Kept<ClassInfo> {
    let line = class.line;
    if class.extends {
        return keep(line, "a class that extends another: a class of Zeno has its own fields and methods only");
    }
    if class.generic {
        return keep(line, "a generic class");
    }
    if !is_zeno_name(&class.name) || ZENO_NAMES.contains(&class.name.as_str()) {
        return keep(line, format!("the name `{}`, which Zeno has for itself", class.name));
    }
    let mut declared: Vec<FieldInfo> = Vec::new();
    let mut methods: HashMap<String, Rc<Func>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut constructor: Option<Rc<Func>> = None;
    for member in &class.members {
        match member {
            Member::Field { name, ann, init, is_static, optional, line } => {
                if *is_static {
                    return keep(*line, format!("the static field `{name}`"));
                }
                if *optional {
                    return keep(*line, format!("the field `{name}`, marked `?`: it may be missing"));
                }
                if !is_zeno_name(name) || ZENO_NAMES.contains(&name.as_str()) {
                    return keep(*line, format!("the field `{name}`, whose name Zeno cannot give a field"));
                }
                if declared.iter().any(|field| field.name == *name) {
                    return keep(*line, format!("the field `{name}` twice"));
                }
                declared.push(FieldInfo { name: name.clone(), default: init.clone(), ann: ann.as_ref().map(|ann| from_annotation(ann, &world.interfaces)) });
            }
            Member::Method { name, func, is_static, line } => {
                if *is_static {
                    return keep(*line, format!("the static method `{name}`"));
                }
                if !is_zeno_name(name) || ZENO_NAMES.contains(&name.as_str()) {
                    return keep(*line, format!("the method `{name}`, whose name Zeno cannot give a method"));
                }
                if methods.insert(name.clone(), func.clone()).is_some() {
                    return keep(*line, format!("two methods named `{name}`"));
                }
                order.push(name.clone());
            }
            Member::Constructor(func) => constructor = Some(func.clone()),
            Member::Other(what, line) => return keep(*line, what.clone()),
        }
    }
    if let Some(name) = methods.keys().find(|name| declared.iter().any(|field| field.name == **name)) {
        return keep(line, format!("a field and a method both named `{name}`"));
    }
    // The constructor: each parameter put in a field, and the other
    // fields given values that do not change.
    let mut ctor: Vec<String> = Vec::new();
    let mut set_values: Vec<FieldInfo> = Vec::new();
    if let Some(func) = &constructor {
        let line = func.line;
        let mut params: Vec<(String, Option<Ty>)> = Vec::new();
        for param in &func.params {
            let Pattern::Name(name) = &param.pattern else {
                return keep(line, "a constructor whose parameter is a pattern");
            };
            if param.default.is_some() || param.rest || param.optional || param.field {
                return keep(line, format!("the parameter `{name}` of the constructor, which has a default, `...`, `?` or a word that makes it a field"));
            }
            params.push((name.clone(), param.ann.as_ref().map(|ann| from_annotation(ann, &world.interfaces))));
        }
        let Body::Block(body) = &func.body else { return keep(line, "a constructor that is not a block") };
        let mut given: Vec<Option<String>> = vec![None; params.len()];
        for stmt in body {
            let S::Expr(Expr { kind: E::Assign("=", target, value), .. }) = &stmt.kind else {
                return keep(stmt.line, "a constructor that does more than give the fields their values");
            };
            let E::Member(object, field) = &target.kind else {
                return keep(stmt.line, "a constructor that does more than give the fields their values");
            };
            if !matches!(object.kind, E::This) {
                return keep(stmt.line, "a constructor that does more than give the fields their values");
            }
            if !is_zeno_name(field) || ZENO_NAMES.contains(&field.as_str()) {
                return keep(stmt.line, format!("the field `{field}`, whose name Zeno cannot give a field"));
            }
            if ctor.contains(field) || set_values.iter().any(|known| known.name == *field) || methods.contains_key(field) {
                return keep(stmt.line, format!("the field `{field}` given a value twice"));
            }
            if declared.iter().any(|known| known.name == *field && known.default.is_some()) {
                return keep(stmt.line, format!("the field `{field}`, which has a value of its own and is given another"));
            }
            match &value.kind {
                E::Name(name) if params.iter().any(|(param, _)| param == name) => {
                    let at = params.iter().position(|(param, _)| param == name).unwrap();
                    if given[at].is_some() {
                        return keep(stmt.line, format!("the parameter `{name}` put in two fields"));
                    }
                    given[at] = Some(field.clone());
                }
                _ => {
                    // A value that does not change: one that uses no
                    // parameter and not `this`.
                    let mut uses = false;
                    each_expr_in(value, &mut |e| match &e.kind {
                        E::This => uses = true,
                        E::Name(name) if params.iter().any(|(param, _)| param == name) => uses = true,
                        E::Func(_) => uses = true,
                        _ => {}
                    });
                    if uses {
                        return keep(stmt.line, format!("the field `{field}`, given a value worked out from the parameters"));
                    }
                    let ann = declared.iter().find(|known| known.name == *field).and_then(|known| known.ann.clone());
                    set_values.push(FieldInfo { name: field.clone(), default: Some((**value).clone()), ann });
                }
            }
        }
        for (at, field) in given.into_iter().enumerate() {
            let Some(field) = field else {
                return keep(line, format!("the parameter `{}` of the constructor, which is put in no field", params[at].0));
            };
            ctor.push(field);
        }
        // The fields made from the parameters come first, in the order of
        // the parameters: a class of Zeno is made with its fields in order.
        let mut fields: Vec<FieldInfo> = Vec::new();
        for (field, (_, ann)) in ctor.iter().zip(&params) {
            let declared_ann = declared.iter().find(|known| known.name == *field).and_then(|known| known.ann.clone());
            fields.push(FieldInfo { name: field.clone(), default: None, ann: ann.clone().or(declared_ann) });
        }
        for field in &declared {
            if ctor.contains(&field.name) {
                continue;
            }
            match set_values.iter().find(|known| known.name == field.name) {
                Some(set) => fields.push(set.clone()),
                None if field.default.is_some() => fields.push(field.clone()),
                None => return keep(line, format!("the field `{}`, which is given no value when an object is made", field.name)),
            }
        }
        for set in &set_values {
            if !fields.iter().any(|known| known.name == set.name) {
                fields.push(set.clone());
            }
        }
        return Ok(ClassInfo { unit, fields, ctor, methods, order });
    }
    for field in &declared {
        if field.default.is_none() {
            return keep(line, format!("the field `{}`, which is given no value when an object is made", field.name));
        }
    }
    Ok(ClassInfo { unit, fields: declared, ctor, methods, order })
}

/// Keep what a kept piece needs on its side, and a piece of Zeno that
/// gives a kept variable a new value.
fn spread(units: &mut [Unit], world: &World) {
    loop {
        let mut more: Vec<(usize, String)> = Vec::new();
        let add = |more: &mut Vec<(usize, String)>, at: usize, why: String| {
            if !more.iter().any(|(other, _)| *other == at) {
                more.push((at, why));
            }
        };
        for (at, unit) in units.iter().enumerate() {
            if unit.kept.is_some() {
                for name in &unit.mentions {
                    let target = world
                        .functions
                        .get(name)
                        .map(|info| info.unit)
                        .or_else(|| world.classes.get(name).map(|info| info.unit))
                        .or_else(|| world.globals.get(name).map(|info| info.unit));
                    if let Some(target) = target {
                        if target != at && units[target].kept.is_none() {
                            add(&mut more, target, format!("{}, which is kept as JavaScript, uses it, and JavaScript can use only JavaScript", unit.label));
                        }
                    }
                }
            } else {
                for name in &unit.assigns {
                    if let Some(global) = world.globals.get(name) {
                        if global.unit != at && units[global.unit].kept.is_some() {
                            add(&mut more, at, format!("it gives `{name}` a new value, and `{name}` is kept as JavaScript: a variable lives on one side"));
                        }
                    }
                    if world.imported.contains_key(name) {
                        add(&mut more, at, format!("it gives `{name}` a new value, and `{name}` comes from an `import`, which lives in the block"));
                    }
                }
            }
        }
        if more.is_empty() {
            return;
        }
        for (at, why) in more {
            let line = units[at].piece.line;
            units[at].kept = Some((line, why));
        }
    }
}

fn write_unit(world: &World, unit: &Unit, comments: Vec<Comment>) -> (Kept<Written>, Learn) {
    let mut w = W::new(world, comments);
    let done = write_into(&mut w, world, unit);
    let learn = std::mem::take(&mut w.learn);
    let done = match (done, w.pending.take()) {
        (Ok(()), Some(waits)) => Err(waits),
        (done, _) => done,
    };
    match done {
        Ok(()) => {
            w.rest_of_comments();
            (Ok(Written { lines: w.out, helpers: w.helpers, notes: w.notes, imports: w.imports }), learn)
        }
        Err(keep) => (Err(keep), learn),
    }
}

fn write_into(w: &mut W, world: &World, unit: &Unit) -> Kept<()> {
    let stmt = unit.piece.stmt.as_ref().map_err(|keep| keep.clone())?;
    match &unit.kind {
        Kind::Function { name, func, .. } => w.function(name, name, func, None),
        Kind::Class(class) => write_class(w, world, &class.name),
        Kind::Nothing => Ok(()),
        Kind::Vars(_) | Kind::Statement => {
            let mut assigned = HashSet::new();
            assigned_stmt(stmt, &mut assigned);
            w.assigned = assigned;
            w.stmt(stmt)
        }
        Kind::Import(_) | Kind::Unread { .. } => keep(unit.piece.line, "it lives in the block"),
    }
}

fn write_class(w: &mut W, world: &World, name: &str) -> Kept<()> {
    let info = &world.classes[name];
    let unit_line = info.fields.first().and_then(|field| field.default.as_ref().map(|value| value.line)).unwrap_or(0);
    let _ = unit_line;
    let zname = world.zeno_name(name);
    w.line(format!("class {zname} {{"));
    w.depth += 1;
    for field in &info.fields {
        let key = format!("f:{name}:{}", field.name);
        let line = field.default.as_ref().map(|value| value.line).unwrap_or(0);
        if let Some(ann) = &field.ann {
            if *ann != Ty::Unknown {
                w.give(&key, ann, &format!("the field `{}`", field.name), line)?;
            }
        }
        match &field.default {
            Some(value) => {
                let want = w.known_at(&key, value.line)?;
                let v = w.expr_to(value, &want)?;
                if v.ty == Ty::Foreign {
                    return keep(value.line, format!("the field `{}` holds a value of the JavaScript that is kept", field.name));
                }
                w.give(&key, &v.ty, &format!("the field `{}`", field.name), value.line)?;
                let ty = settled(&w.known_at(&key, value.line)?);
                if has_unknown_type(&ty) {
                    return field_unknown(world, &field.name, value.line);
                }
                let type_text = zeno_type(&ty).ok_or_else(|| Keep { line: value.line, why: format!("the field `{}` holds {}", field.name, described(&ty)) })?;
                let code = w.store(v, &ty, value.line)?;
                w.line(format!("{}: {type_text} = {code}", field.name));
            }
            None => {
                let ty = settled(&w.known_at(&key, line)?);
                if has_unknown_type(&ty) {
                    return field_unknown(world, &field.name, line);
                }
                let type_text = zeno_type(&ty).ok_or_else(|| Keep { line, why: format!("the field `{}` holds {}", field.name, described(&ty)) })?;
                w.line(format!("{}: {type_text}", field.name));
            }
        }
    }
    let class = world.classes.get(name).unwrap();
    let methods: Vec<(&String, &Rc<Func>)> = class.order.iter().filter_map(|name| class.methods.get_key_value(name)).collect();
    for (method, func) in methods {
        w.line("");
        w.function(method, &format!("{name}.{method}"), func, Some(name))?;
    }
    w.depth -= 1;
    w.line("}");
    Ok(())
}

fn field_unknown<T>(world: &World, field: &str, line: usize) -> Kept<T> {
    if world.final_round {
        return keep(line, format!("the field `{field}`: nothing in the Zeno gives it a value of a type the converter knows"));
    }
    later(line, format!("the type of the field `{field}`"))
}

fn has_unknown_type(ty: &Ty) -> bool {
    match ty {
        Ty::Unknown => true,
        Ty::List(item) => has_unknown_type(item),
        Ty::Dict(key, value) => has_unknown_type(key) || has_unknown_type(value),
        Ty::Set(item) => has_unknown_type(item),
        _ => false,
    }
}

type Assembled = (Vec<String>, Vec<Option<usize>>, Vec<(Note, usize)>, Vec<String>);

/// The text of a piece as it goes in the block: the blanked source from
/// the start of its line, or the end of the piece before it on that line,
/// to the end of its last token.
fn piece_source(units: &[Unit], at: usize, lexed: &Lexed, text: &str, starts: &[usize]) -> String {
    let piece = &units[at].piece;
    let mut from = starts[piece.line - 1];
    if at > 0 {
        let before = &units[at - 1].piece;
        from = from.max(lexed.toks[before.to - 1].end);
    }
    let to = lexed.toks[piece.to - 1].end.min(text.len());
    text[from.min(to)..to].to_string()
}

/// Where `piece_source` begins in the file.
fn piece_start(units: &[Unit], at: usize, lexed: &Lexed, starts: &[usize]) -> usize {
    let piece = &units[at].piece;
    let mut from = starts[piece.line - 1];
    if at > 0 {
        let before = &units[at - 1].piece;
        from = from.max(lexed.toks[before.to - 1].end);
    }
    from
}

/// The names a statement declares with `var` inside it, not in a function
/// written in it.
fn nested_vars(stmt: &Stmt, names: &mut Vec<String>) {
    let all = |stmts: &[Stmt], names: &mut Vec<String>| stmts.iter().for_each(|stmt| nested_vars(stmt, names));
    match &stmt.kind {
        S::Var(Decl::Var, decls) => {
            for decl in decls {
                pattern_names(&decl.target, names);
            }
        }
        S::If(_, yes, no) => {
            all(yes, names);
            if let Some(no) = no {
                all(no, names);
            }
        }
        S::While(_, body) | S::DoWhile(body, _) | S::Block(body) => all(body, names),
        S::For(init, _, _, body) => {
            if let Some(init) = init {
                nested_vars(init, names);
            }
            all(body, names);
        }
        S::ForOf(decl, pattern, _, body) | S::ForIn(decl, pattern, _, body) => {
            if *decl == Some(Decl::Var) {
                pattern_names(pattern, names);
            }
            all(body, names);
        }
        S::Try(body, catch, finally) => {
            all(body, names);
            if let Some((_, body)) = catch {
                all(body, names);
            }
            if let Some(body) = finally {
                all(body, names);
            }
        }
        S::Switch(_, cases) => cases.iter().for_each(|case| all(&case.body, names)),
        _ => {}
    }
}

/// The lines of a statement put inside the function the block makes for
/// it, a step further in than the block's own. A line that begins inside a
/// template literal is part of a text: it gets the block's step alone, which
/// the block takes off again, and keeps its spaces (audit
/// convert-js-java-15).
fn indented_inside(text: &str) -> Vec<String> {
    let inside = lines_in_templates(text);
    text.lines()
        .enumerate()
        .map(|(at, line)| match (inside.contains(&at), line.trim_end()) {
            (true, _) => format!("    {line}"),
            (false, "") => String::new(),
            (false, line) => format!("        {line}"),
        })
        .collect()
}

/// The numbers of the lines of `text`, from 0, that begin inside a
/// template literal: after a `` ` `` that is not yet closed, and not in a
/// `${ }` inside it. Texts in quotes and comments are passed over.
fn lines_in_templates(text: &str) -> HashSet<usize> {
    let chars: Vec<char> = text.chars().collect();
    let mut inside = HashSet::new();
    // What is open: true for a template literal, false for a `${`.
    let mut open: Vec<bool> = Vec::new();
    let (mut at, mut line) = (0, 0);
    while at < chars.len() {
        let c = chars[at];
        let in_text = open.last() == Some(&true);
        match c {
            '\n' => {
                line += 1;
                if in_text {
                    inside.insert(line);
                }
            }
            '\\' if in_text => at += 1,
            '`' if in_text => {
                open.pop();
            }
            '`' => open.push(true),
            '$' if in_text && chars.get(at + 1) == Some(&'{') => {
                open.push(false);
                at += 1;
            }
            '{' if !in_text && !open.is_empty() => open.push(false),
            '}' if !in_text && open.last() == Some(&false) => {
                open.pop();
            }
            '"' | '\'' if !in_text => {
                at += 1;
                while at < chars.len() && chars[at] != c && chars[at] != '\n' {
                    at += if chars[at] == '\\' { 2 } else { 1 };
                }
            }
            '/' if !in_text && chars.get(at + 1) == Some(&'/') => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
                continue;
            }
            '/' if !in_text && chars.get(at + 1) == Some(&'*') => {
                at += 2;
                while at + 1 < chars.len() && !(chars[at] == '*' && chars[at + 1] == '/') {
                    if chars[at] == '\n' {
                        line += 1;
                    }
                    at += 1;
                }
                at += 1;
            }
            _ => {}
        }
        at += 1;
    }
    inside
}

fn indented(text: &str) -> Vec<String> {
    text.lines().map(|line| line.trim_end()).map(|line| if line.is_empty() { String::new() } else { format!("    {line}") }).collect()
}

/// The comments right above a piece, in the block.
fn lead_comments(unit: &Unit, source_lines: &[&str], header_end: usize) -> Vec<String> {
    let mut out = Vec::new();
    let from = unit.lead.max(header_end + 1);
    for number in from..unit.piece.line {
        if let Some(line) = source_lines.get(number - 1) {
            out.push(line.to_string());
        }
    }
    out
}

/// The name of the function of the block that runs a kept statement.
fn step_name(unit: &Unit) -> String {
    match unit.same_line {
        0 => format!("convert_line_{}", unit.piece.line),
        n => format!("convert_line_{}_{}", unit.piece.line, n + 1),
    }
}

#[allow(clippy::too_many_arguments)]
fn assemble(
    units: &[Unit],
    written: &[Option<Written>],
    world: &World,
    lexed: &Lexed,
    source_lines: &[&str],
    text: &str,
    starts: &[usize],
    header_end: usize,
    ts: bool,
    not_erasable: &Option<(usize, String)>,
) -> Result<Assembled, (usize, Keep)> {
    let mut out: Vec<String> = Vec::new();
    let mut owners: Vec<Option<usize>> = Vec::new();
    // A text over several lines (119) is one entry of several lines: its
    // owner stands for each, so that a line of the joined file finds its own.
    let push = |out: &mut Vec<String>, owners: &mut Vec<Option<usize>>, line: String, owner: Option<usize>| {
        owners.extend(std::iter::repeat_n(owner, line.matches('\n').count() + 1));
        out.push(line);
    };
    let mut helpers: BTreeSet<Helper> = BTreeSet::new();
    let mut imports: BTreeSet<&'static str> = BTreeSet::new();
    let mut notes: Vec<(Note, usize)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for done in written.iter().flatten() {
        helpers.extend(done.helpers.iter().copied());
        imports.extend(done.imports.iter().copied());
        notes.extend(done.notes.iter().copied());
    }
    // A `Set` written only as a type, of a parameter or a field, needs the
    // module too.
    if written.iter().flatten().any(|done| done.lines.iter().any(|line| line.contains("sets.Set["))) {
        imports.insert("sets");
    }
    let block_needed = units.iter().any(|unit| unit.kept.is_some() && !matches!(unit.kind, Kind::Nothing));
    if block_needed {
        imports.insert("node");
    }
    // What the kept JavaScript reads of Node that Zeno has to hand it, or
    // wait for (156.21): the program's arguments, and work Node does after
    // the last line (a timer, a promise, an event).
    let kept_toks = || {
        units.iter().filter(|unit| unit.kept.is_some() && !matches!(unit.kind, Kind::Nothing)).flat_map(|unit| lexed.toks[unit.piece.from..unit.piece.to].iter())
    };
    let named = |tok: &Tok, word: &str| matches!(&tok.kind, T::Name(name) if name == word);
    let uses_argv = block_needed && kept_toks().any(|tok| named(tok, "argv"));
    let settles = block_needed
        && kept_toks().any(|tok| ["setTimeout", "setInterval", "setImmediate", "then", "on", "once", "nextTick", "queueMicrotask"].iter().any(|word| named(tok, word)));
    // `process.exitCode = 1` in kept code: Zeno ends with it, as Node
    // would (audit convert-js-java-20).
    let exit_code = block_needed && kept_toks().any(|tok| named(tok, "exitCode"));
    if uses_argv || exit_code {
        imports.insert("program");
    }

    // The comment at the top of the file.
    let header: Vec<&Comment> = lexed.comments.iter().filter(|comment| comment.line <= header_end).collect();
    for comment in &header {
        for line in &comment.lines {
            push(&mut out, &mut owners, format!("#{line}"), None);
        }
    }
    if !header.is_empty() {
        push(&mut out, &mut owners, String::new(), None);
    }
    for name in ["math", "node", "program", "sets"] {
        if imports.contains(name) {
            push(&mut out, &mut owners, format!("import {name}"), None);
        }
    }
    if !imports.is_empty() {
        push(&mut out, &mut owners, String::new(), None);
    }

    // The block: what is kept, in the order of the file.
    if block_needed {
        let block = &world.block;
        let mut lines: Vec<String> = Vec::new();
        // The variables of kept statements are declared at the top of the
        // block, and given their values when the Zeno gets to them.
        let mut hoisted: Vec<String> = Vec::new();
        let mut getters: Vec<String> = Vec::new();
        for (at, unit) in units.iter().enumerate() {
            if unit.kept.is_none() || matches!(unit.kind, Kind::Nothing) {
                continue;
            }
            let source = piece_source(units, at, lexed, text, starts);
            // The comments above an `import` stay in the Zeno, which has
            // nothing else there.
            let leading: Vec<String> = if matches!(unit.kind, Kind::Import(_)) {
                Vec::new()
            } else {
                lead_comments(unit, source_lines, header_end).iter().map(|line| format!("    {}", line.trim_end())).collect()
            };
            if !lines.is_empty() && lines.last().is_some_and(|line| !line.is_empty()) {
                lines.push(String::new());
            }
            lines.extend(leading);
            if ts && (unit.piece.stmt.is_err() || not_erasable.as_ref().is_some_and(|(line, _)| *line >= unit.piece.line && *line <= unit.piece.end_line)) {
                let what = match not_erasable {
                    Some((line, what)) if *line >= unit.piece.line && *line <= unit.piece.end_line => format!("it has {what}, which Node does not run without changing it"),
                    _ => "the converter could not read it, so its types are as they were written".to_string(),
                };
                warnings.push(format!("line {} is kept as TypeScript in the block, and {what}. Node runs a block as JavaScript: take its types out for it to run.", unit.piece.line));
            }
            if unit.piece.stmt.as_ref().is_ok_and(|stmt| has_await(stmt)) {
                warnings.push(format!("line {} waits with `await` at the top of the file. In the block it is a function of its own, and the Zeno goes on without waiting for it.", unit.piece.line));
            }
            match &unit.kind {
                Kind::Import(_) => {
                    let Ok(Stmt { kind: S::Import(items, module), .. }) = &unit.piece.stmt else { continue };
                    let module = js_string(module);
                    if items.is_empty() {
                        lines.push(format!("    require({module});"));
                    }
                    for item in items {
                        match item {
                            Import::Default(name) | Import::All(name) => {
                                lines.push(format!("    const {name} = require({module});"));
                                getters.push(format!("    exports.{name} = {name};"));
                            }
                            Import::Names(pairs) => {
                                let parts: Vec<String> = pairs.iter().map(|(name, local)| if name == local { name.clone() } else { format!("{name}: {local}") }).collect();
                                lines.push(format!("    const {{ {} }} = require({module});", parts.join(", ")));
                                for (_, local) in pairs {
                                    getters.push(format!("    exports.{local} = {local};"));
                                }
                            }
                        }
                    }
                }
                Kind::Function { name, from_const: false, .. } => {
                    lines.extend(indented(&source));
                    lines.push(format!("    exports.{name} = {name};"));
                }
                Kind::Class(class) => {
                    lines.extend(indented(&source));
                    lines.push(format!("    exports.{0} = {0};", class.name));
                }
                Kind::Unread { function: Some(name), .. } | Kind::Unread { class: Some(name), .. } => {
                    lines.extend(indented(&source));
                    lines.push(format!("    exports.{name} = {name};"));
                }
                Kind::Unread { var: Some(name), .. } => {
                    lines.extend(indented(&source));
                    getters.push(format!("    Object.defineProperty(exports, \"{name}\", {{ get: () => {name} }});"));
                }
                Kind::Vars(_) | Kind::Function { from_const: true, .. } => {
                    // `const a = 1, b = 2` is `let a, b` at the top, and
                    // `(a = 1, b = 2)` when the Zeno gets to it.
                    let Ok(Stmt { kind: S::Var(_, decls), .. }) = &unit.piece.stmt else { continue };
                    let mut names = Vec::new();
                    for decl in decls {
                        pattern_names(&decl.target, &mut names);
                    }
                    let toks = &lexed.toks[unit.piece.from..unit.piece.to];
                    let Some(word) = toks.iter().find(|tok| matches!(&tok.kind, T::Name(word) if word == "const" || word == "let" || word == "var")) else { continue };
                    let after = word.end;
                    let end = toks.last().map(|tok| tok.end).unwrap_or(after);
                    let mut rest = text[after..end].trim().to_string();
                    if rest.ends_with(';') {
                        rest.pop();
                    }
                    hoisted.extend(names.iter().cloned());
                    for name in &names {
                        getters.push(format!("    Object.defineProperty(exports, \"{name}\", {{ get: () => {name} }});"));
                    }
                    lines.push(format!("    exports.{} = () => {{", step_name(unit)));
                    let body = format!("({});", rest.trim());
                    lines.extend(indented_inside(&body));
                    lines.push("    };".to_string());
                }
                Kind::Statement | Kind::Unread { .. } => {
                    let asynchronous = if unit.piece.stmt.as_ref().is_ok_and(|stmt| has_await(stmt)) { "async " } else { "" };
                    lines.push(format!("    exports.{} = {asynchronous}() => {{", step_name(unit)));
                    // A `var` inside the statement is the file's in
                    // JavaScript: it is declared at the top of the block,
                    // and the statement only gives it its value (156.20).
                    let mut source = source.clone();
                    let toks = &lexed.toks[unit.piece.from..unit.piece.to];
                    let starts_at = piece_start(units, at, lexed, starts);
                    // What is put in the place of tokens: (where, to where, with what).
                    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
                    if let Ok(stmt) = &unit.piece.stmt {
                        let mut names = Vec::new();
                        nested_vars(stmt, &mut names);
                        let inner = toks.iter().any(|tok| matches!(&tok.kind, T::Name(word) if word == "function") || matches!(tok.kind, T::Punct("=>")));
                        if !names.is_empty() && !inner {
                            for tok in toks.iter().filter(|tok| matches!(&tok.kind, T::Name(word) if word == "var")) {
                                edits.push((tok.start, tok.end, ""));
                            }
                            for name in names {
                                if !hoisted.contains(&name) {
                                    hoisted.push(name);
                                }
                            }
                        }
                    }
                    // `require.main === module`: in the block `module` is the
                    // block, and the file being run is the program (156.22).
                    for window in toks.windows(5) {
                        let word = |at: usize, w: &str| matches!(&window[at].kind, T::Name(name) if name == w);
                        let punct = |at: usize, p: &[&str]| matches!(&window[at].kind, T::Punct(op) if p.contains(op));
                        let forward = word(0, "require") && punct(1, &["."]) && word(2, "main") && punct(3, &["===", "=="]) && word(4, "module");
                        let back = word(0, "module") && punct(1, &["===", "=="]) && word(2, "require") && punct(3, &["."]) && word(4, "main");
                        if forward || back {
                            edits.push((window[0].start, window[4].end, "true"));
                        }
                    }
                    edits.sort_by_key(|edit| std::cmp::Reverse(edit.0));
                    for (from, to, with) in edits {
                        if from < starts_at || to - starts_at > source.len() {
                            continue;
                        }
                        let (from, to) = (from - starts_at, to - starts_at);
                        let to = if with.is_empty() { to + source[to..].len() - source[to..].trim_start().len() } else { to };
                        source.replace_range(from..to, with);
                    }
                    lines.extend(indented_inside(&source));
                    lines.push("    };".to_string());
                }
                Kind::Nothing => {}
            }
        }
        push(&mut out, &mut owners, format!("let {block} = inline node {{"), None);
        if !hoisted.is_empty() {
            push(&mut out, &mut owners, format!("    let {};", hoisted.join(", ")), None);
            push(&mut out, &mut owners, String::new(), None);
        }
        for line in lines {
            push(&mut out, &mut owners, line, None);
        }
        if !getters.is_empty() {
            push(&mut out, &mut owners, String::new(), None);
            for line in getters {
                push(&mut out, &mut owners, line, None);
            }
        }
        if uses_argv || settles || exit_code {
            push(&mut out, &mut owners, String::new(), None);
        }
        if uses_argv {
            push(&mut out, &mut owners, "    // convert: `process.argv` is the program's own, as in Node.".to_string(), None);
            push(&mut out, &mut owners, "    exports.zeno_arguments = (args) => { process.argv = [process.argv[0], \"program\", ...args]; };".to_string(), None);
        }
        if settles {
            push(&mut out, &mut owners, "    // convert: what Node still has to do at the end is done first, as in Node.".to_string(), None);
            push(&mut out, &mut owners, "    exports.zeno_settle = () => __zeno_settle();".to_string(), None);
        }
        if exit_code {
            push(&mut out, &mut owners, "    // convert: the program ends with `process.exitCode`, as in Node.".to_string(), None);
            push(&mut out, &mut owners, "    exports.zeno_exit_code = () => Number(process.exitCode ?? 0) & 255;".to_string(), None);
        }
        while out.last().is_some_and(|line| line.is_empty()) {
            out.pop();
            owners.pop();
        }
        push(&mut out, &mut owners, "}".to_string(), None);
        push(&mut out, &mut owners, String::new(), None);
    }

    for helper in &helpers {
        for line in helper.lines() {
            push(&mut out, &mut owners, line.to_string(), None);
        }
        push(&mut out, &mut owners, String::new(), None);
    }

    // The classes made from objects in braces.
    for (name, fields) in &world.learn.records {
        if !used_record(written, name) {
            continue;
        }
        let owner = record_owner(written, name);
        let mut lines = vec![format!("class {name} {{")];
        for (field, ty) in fields {
            let ty = settled(ty);
            let Some(type_text) = zeno_type(&ty).filter(|_| !has_unknown_type(&ty)) else {
                let at = owner.unwrap_or(0);
                return Err((at, Keep { line: units[at].piece.line, why: format!("the field `{field}` of the objects of `{name}`, whose type is not known") }));
            };
            lines.push(format!("    {field}: {type_text}"));
        }
        lines.push("}".to_string());
        for line in lines {
            push(&mut out, &mut owners, line, owner);
        }
        push(&mut out, &mut owners, String::new(), None);
    }

    // The pieces, in the order of the file; a function after the globals
    // of Zeno it uses, as Zeno has a global declared above its every use.
    let zeno_globals: HashMap<&String, usize> = world.globals.iter().filter(|(_, info)| units[info.unit].kept.is_none()).map(|(name, info)| (name, info.unit)).collect();
    let mut placed: HashSet<usize> = HashSet::new();
    let mut waiting: Vec<usize> = Vec::new();
    let mut previous_blank = true;
    let mut order: Vec<usize> = Vec::new();
    for at in 0..units.len() {
        let needs_later = matches!(units[at].kind, Kind::Function { .. } | Kind::Class(_))
            && units[at].kept.is_none()
            && units[at].mentions.iter().any(|name| zeno_globals.get(name).is_some_and(|unit| *unit > at && !placed.contains(unit)));
        if needs_later {
            waiting.push(at);
        } else {
            order.push(at);
            placed.insert(at);
        }
        waiting.retain(|waiting_at| {
            let ready = !units[*waiting_at].mentions.iter().any(|name| zeno_globals.get(name).is_some_and(|unit| !placed.contains(unit)));
            if ready {
                order.push(*waiting_at);
                placed.insert(*waiting_at);
            }
            !ready
        });
    }
    order.extend(waiting);

    if uses_argv {
        push(&mut out, &mut owners, "# convert: the program's arguments, for `process.argv` in the block.".to_string(), None);
        push(&mut out, &mut owners, format!("{}.zeno_arguments(program.arguments())", world.block), None);
    }
    for at in order {
        let unit = &units[at];
        let mut lines: Vec<String> = Vec::new();
        if unit.kept.is_none() || matches!(unit.kind, Kind::Import(_)) {
            for comment in lexed.comments.iter().filter(|comment| comment.line >= unit.lead && comment.line < unit.piece.line && comment.line > header_end) {
                for line in &comment.lines {
                    lines.push(format!("#{line}"));
                }
            }
        }
        if unit.kept.is_some() {
            match &unit.kind {
                Kind::Function { from_const: false, .. } | Kind::Class(_) | Kind::Unread { function: Some(_), .. } | Kind::Unread { class: Some(_), .. } | Kind::Unread { var: Some(_), .. } => {
                    lines.push(format!("# {} is kept as {}, in the block above.", unit.label, language(ts)));
                }
                Kind::Vars(_) | Kind::Function { from_const: true, .. } | Kind::Statement | Kind::Unread { .. } => {
                    lines.push(format!("# {} is kept as {}, in the block above.", unit.label, language(ts)));
                    lines.push(format!("{}.{}()", world.block, step_name(unit)));
                }
                Kind::Import(_) | Kind::Nothing => {}
            }
        }
        if let Some(Some(done)) = written.get(at) {
            lines.extend(done.lines.iter().cloned());
        }
        if lines.is_empty() {
            continue;
        }
        let is_block = unit.kept.is_none() && matches!(unit.kind, Kind::Function { .. } | Kind::Class(_));
        if (is_block || unit.lead < unit.piece.line || gap_before(units, at, source_lines)) && !previous_blank {
            push(&mut out, &mut owners, String::new(), None);
        }
        for line in lines {
            push(&mut out, &mut owners, line, Some(at));
        }
        previous_blank = false;
        if is_block {
            push(&mut out, &mut owners, String::new(), None);
            previous_blank = true;
        }
    }
    if settles {
        push(&mut out, &mut owners, String::new(), None);
        push(&mut out, &mut owners, "# convert: Node's timers, promises and events are done before the program ends.".to_string(), None);
        push(&mut out, &mut owners, format!("{}.zeno_settle()", world.block), None);
    }
    if exit_code {
        push(&mut out, &mut owners, String::new(), None);
        push(&mut out, &mut owners, "# convert: the program ends with the status the JavaScript set in `process.exitCode`.".to_string(), None);
        push(&mut out, &mut owners, format!("let convert_exit_code: int = {}.zeno_exit_code()", world.block), None);
        push(&mut out, &mut owners, "if convert_exit_code != 0 {".to_string(), None);
        push(&mut out, &mut owners, "    program.exit(convert_exit_code)".to_string(), None);
        push(&mut out, &mut owners, "}".to_string(), None);
    }
    let last_line = units.last().map(|unit| unit.piece.end_line).unwrap_or(0);
    let tail: Vec<&Comment> = lexed.comments.iter().filter(|comment| comment.line > last_line).collect();
    if !tail.is_empty() {
        push(&mut out, &mut owners, String::new(), None);
        for comment in tail {
            for line in &comment.lines {
                push(&mut out, &mut owners, format!("#{line}"), None);
            }
        }
    }
    while out.last().is_some_and(|line| line.is_empty()) {
        out.pop();
        owners.pop();
    }
    // The first mark of each note becomes its comment; the rest go.
    let mut seen: HashSet<Note> = HashSet::new();
    let mut out_text = Vec::new();
    let mut out_owners = Vec::new();
    for (line, owner) in out.into_iter().zip(owners) {
        let trimmed = line.trim_start();
        let Some(kind) = trimmed.strip_prefix(NOTE_MARK) else {
            out_text.push(line);
            out_owners.push(owner);
            continue;
        };
        let indent = &line[..line.len() - trimmed.len()];
        let Some(note) = Note::ALL.iter().find(|note| (**note as u8).to_string() == kind) else { continue };
        if seen.insert(*note) {
            for comment in note.lines("") {
                out_text.push(format!("{indent}# {comment}"));
                out_owners.push(owner);
            }
        }
    }
    Ok((out_text, out_owners, notes, warnings))
}

/// Whether what was written makes an object of this class.
fn used_record(written: &[Option<Written>], name: &str) -> bool {
    record_owner(written, name).is_some()
}

fn record_owner(written: &[Option<Written>], name: &str) -> Option<usize> {
    let made = format!("{name}(");
    written.iter().position(|done| done.as_ref().is_some_and(|done| done.lines.iter().any(|line| line.contains(&made))))
}

fn has_await(stmt: &Stmt) -> bool {
    let mut found = false;
    assigned_or_await(stmt, &mut found);
    found
}

fn assigned_or_await(stmt: &Stmt, found: &mut bool) {
    each_expr(std::slice::from_ref(stmt), &mut |e| {
        if matches!(e.kind, E::Unary("await", _)) {
            *found = true;
        }
    });
}

/// Whether the source had a blank line in front of this piece.
fn gap_before(units: &[Unit], at: usize, lines: &[&str]) -> bool {
    if at == 0 {
        return false;
    }
    let start = units[at].lead;
    start >= 2 && lines.get(start - 2).is_some_and(|line| line.trim().is_empty())
}

/// What Zeno's own checker says of what was written: the line and the
/// message of each mistake.
fn mistakes(text: &str) -> Vec<(usize, String)> {
    let loaded = crate::modules::load("converted.zeno", text.to_string(), &|_| None);
    let program = match loaded.program {
        Ok(program) => program,
        Err(errors) => return errors.iter().map(|error| (error.span.line, error.message.clone())).collect(),
    };
    let (_, errors, _) = crate::checker::checked(program, crate::checker::Rules::default());
    errors.iter().map(|error| (error.span.line, error.message.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(source: &str, ts: bool) -> Converted {
        let done = convert(source, if ts { "test.ts" } else { "test.js" }, ts);
        assert!(done.report.whole.is_none(), "the whole file was kept: {:?}\n{}", done.report.whole, done.zeno);
        assert!(mistakes(&done.zeno).is_empty(), "the converter wrote what Zeno's checker refuses:\n{}", done.zeno);
        done
    }

    fn kept_lines(done: &Converted) -> Vec<usize> {
        done.report.kept.iter().map(|piece| piece.line).collect()
    }

    /// The text with each run of blanks and line ends made one blank.
    fn squeezed(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn convert_js_a_default_export_kept_is_still_javascript() {
        // Without `export default`, a function with no name or an object
        // in braces would not read as JavaScript: `0,` makes it a value.
        let done = converted("console.log(1)\nexport default function () {\n  return 1\n}\n", false);
        assert!(squeezed(&done.zeno).contains("0, function () {"), "{}", done.zeno);
        let done = converted("console.log(1)\nexport default { one: 1, two: 2 }\n", false);
        assert!(squeezed(&done.zeno).contains("0, { one: 1, two: 2 }"), "{}", done.zeno);
        // A function with a name stays a function, with both words gone.
        let done = converted("export default async function go() { return 2 }\nconsole.log(1)\n", false);
        assert!(squeezed(&done.zeno).contains("{ async function go()"), "{}", done.zeno);
        assert!(!done.zeno.contains("default"), "{}", done.zeno);
        // A class with no name that extends another is a value too, and
        // `extends` is not taken for its name.
        let done = converted("console.log(1)\nexport default class extends Array {}\n", false);
        assert!(squeezed(&done.zeno).contains("0, class extends Array {}"), "{}", done.zeno);
        assert!(!done.zeno.contains("exports.extends"), "{}", done.zeno);
    }

    #[test]
    fn convert_js_a_plain_program_is_zeno() {
        let done = converted("function twice(n) {\n  return n * 2\n}\nlet total = 0\nfor (let i = 0; i < 4; i++) {\n  total += twice(i)\n}\nconsole.log(total)\n", false);
        assert!(done.report.kept.is_empty(), "{:?}\n{}", done.report.kept, done.zeno);
        assert!(done.zeno.contains("function twice(n: int) -> int {"), "{}", done.zeno);
        assert!(done.zeno.contains("for i in range(0, 4) {"), "{}", done.zeno);
        assert!(done.zeno.contains("print(total)"), "{}", done.zeno);
    }

    #[test]
    fn convert_js_types_of_typescript_are_read() {
        let done = converted("function area(w: number, h: number): number {\n  return w * h\n}\nconsole.log(area(2.5, 4))\n", true);
        assert!(done.zeno.contains("function area(w: float, h: int) -> float {"), "{}", done.zeno);
        assert!(done.zeno.contains("number_text(area(2.5, 4))"), "{}", done.zeno);
    }

    #[test]
    fn convert_js_what_cannot_be_written_is_kept_and_called() {
        let done = converted("function pick(xs) {\n  return xs.find(x => x > 2)\n}\nconst got = pick([1, 2, 3])\nconsole.log(got)\n", false);
        assert_eq!(kept_lines(&done), vec![1], "{}", done.zeno);
        assert!(done.zeno.contains("let js = inline node {"), "{}", done.zeno);
        assert!(done.zeno.contains("exports.pick = pick;"), "{}", done.zeno);
        assert!(done.zeno.contains("let got = js.pick([1, 2, 3])"), "{}", done.zeno);
    }

    #[test]
    fn convert_js_a_class_is_a_class() {
        let done = converted("class Counter {\n  constructor(name) {\n    this.name = name\n    this.count = 0\n  }\n  bump() {\n    this.count += 1\n    return this.count\n  }\n}\nconst c = new Counter(\"a\")\nc.bump()\nconsole.log(c.name, c.bump())\n", false);
        assert!(done.report.kept.is_empty(), "{:?}\n{}", done.report.kept, done.zeno);
        assert!(done.zeno.contains("class Counter {"), "{}", done.zeno);
        assert!(done.zeno.contains("count: int = 0"), "{}", done.zeno);
        assert!(done.zeno.contains("function bump(self) -> int {"), "{}", done.zeno);
    }

    #[test]
    fn convert_js_a_map_is_a_dict() {
        let done = converted("const counts = new Map()\nfor (const w of \"a b a\".split(\" \")) {\n  counts.set(w, (counts.get(w) || 0) + 1)\n}\nfor (const [k, v] of counts) {\n  console.log(k, v)\n}\n", false);
        assert!(done.report.kept.is_empty(), "{:?}\n{}", done.report.kept, done.zeno);
        assert!(done.zeno.contains("counts.get(w, 0)"), "{}", done.zeno);
    }

    #[test]
    fn convert_js_a_set_is_written_with_the_module_sets() {
        let done = converted("function tags(text: string): Set<string> {\n  const seen = new Set<string>()\n  for (const w of text.split(\" \")) {\n    seen.add(w)\n  }\n  return seen\n}\nconst t = tags(\"a b a\")\nt.delete(\"b\")\nconsole.log(t.size, t.has(\"a\"), [...t].length)\nfor (const w of t) {\n  console.log(w)\n}\n", true);
        assert!(done.report.kept.is_empty(), "{:?}\n{}", done.report.kept, done.zeno);
        assert!(done.zeno.contains("import sets"), "{}", done.zeno);
        assert!(done.zeno.contains("-> sets.Set[str] {"), "{}", done.zeno);
        assert!(done.zeno.contains("t.remove(\"b\")"), "{}", done.zeno);
        assert!(done.zeno.contains("t.size(), t.has(\"a\"), len(t.items())"), "{}", done.zeno);
        assert!(done.zeno.contains("for w in t.items() {"), "{}", done.zeno);
        // A `Set` printed whole is kept: Zeno shows it otherwise.
        let done = converted("const s = new Set([1, 2])\nconsole.log(s)\n", false);
        assert!(!done.report.kept.is_empty(), "{}", done.zeno);
    }

    #[test]
    fn convert_js_an_array_of_typescript_numbers_is_written() {
        let done = converted("function evens(xs: number[]): number[] {\n  const out: number[] = []\n  for (const x of xs) {\n    if (x % 2 === 0) {\n      out.push(x)\n    }\n  }\n  return out\n}\nfunction scale(xs: number[], k: number): number[] {\n  return xs.map((x) => x * k)\n}\nconsole.log(evens([1, 2, 4]).length, scale([1, 2], 0.5).length)\n", true);
        assert!(done.report.kept.is_empty(), "{:?}\n{}", done.report.kept, done.zeno);
        assert!(done.zeno.contains("function evens(xs: list[int]) -> list[int] {"), "{}", done.zeno);
        assert!(done.zeno.contains("function scale(xs: list[int], k: float) -> list[float] {"), "{}", done.zeno);
    }

    #[test]
    fn a_function_that_throws_says_raises() {
        // Audit convert-js-java-23: `zeno run` took it and `zeno build`
        // asked for the `raises`.
        let done = converted("function half(s) {\n    if (s === \"\") throw new Error(\"empty\");\n    return s.length / 2;\n}\ntry {\n    console.log(half(\"abc\"));\n} catch (e) {\n    console.log(e.message);\n}\n", false);
        assert!(done.zeno.contains("function half(s: str) -> float raises Error {"), "{}", done.zeno);
    }

    #[test]
    fn methods_on_one_line_come_out_in_their_order() {
        // Audit regress-4: they came out of a map, so two runs could
        // write two programs.
        let source = "class Q { a() { return 1; } b() { return 2; } c() { return 3; } d() { return 4; } }\nconst q = new Q();\nconsole.log(q.a() + q.b() + q.c() + q.d());\n";
        let first = converted(source, false).zeno;
        for _ in 0..20 {
            assert_eq!(converted(source, false).zeno, first);
        }
        let at = |name: &str| first.find(&format!("function {name}(")).unwrap_or(usize::MAX);
        assert!(at("a") < at("b") && at("b") < at("c") && at("c") < at("d"), "{first}");
    }

    #[test]
    fn convert_js_two_names_go_through_entries_and_a_map() {
        // Decision 149: `entries()` of an array and a `Map` gone through
        // with `[k, v]` are Zeno's `for` with two names.
        let done = converted("const xs = [\"a\", \"b\"]\nfor (const [i, x] of xs.entries()) {\n  console.log(i, x)\n}\nconst m = new Map()\nm.set(\"k\", 2)\nfor (const [k, v] of m) {\n  console.log(k, v)\n}\n", false);
        assert!(done.report.kept.is_empty(), "{:?}\n{}", done.report.kept, done.zeno);
        assert!(done.zeno.contains("for i, x in xs {"), "{}", done.zeno);
        assert!(done.zeno.contains("for k, v in m {"), "{}", done.zeno);
        // A `Map` with boolean keys is kept, with the reason.
        let done = converted("const b = new Map()\nb.set(true, 1)\nconsole.log(b.size)\n", false);
        assert!(done.report.kept.iter().any(|piece| piece.why.contains("texts or whole numbers for keys")), "{:?}", done.report.kept);
    }
}
