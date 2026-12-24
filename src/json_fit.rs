//! `json.parse(text, Class)`: JSON text read into an object of a class
//! (decision 97).
//!
//! What it gives is what `json.parse(text)` gives, fitted to the class.
//! The checker works out, for each such call, the shape of what is read:
//! each field of the class with the kind of value it takes, and each
//! class met inside it (`Read`). `checked` then writes the call as
//!
//! ```text
//! json..fit(text, reader, "shape", Wanted, Line, ...)
//! ```
//!
//! and adds to the program, for each class read, functions written in
//! Zeno that read it (`readers`), over a few things the runtime gives:
//! `json..scan`, `json..member`, `json..int` and the rest. The
//! interpreter, the VM and the two compilers of C call `reader`, so what
//! they do is one program, the same in each. The thirteen targets have
//! the class as a value at run time and no reader written in Zeno: they
//! are given the shape as text and the classes, and each has one `fit`
//! that walks them (`lower` leaves the reader out for them).
//!
//! Every runtime meets the mistakes in the same order: first the text
//! as JSON, read from left to right with the depth counted at each
//! bracket; then the fields in the order the class declares them, each
//! against the last member of its name that is not `null`; inside a
//! field, the items of a list and the members of an object in the order
//! they are written.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

use crate::ast::*;

/// The names of the built-ins a reader uses, and `json..fit` itself:
/// names no program can write.
pub const BUILT_INS: [&str; 15] = [
    "json..fit", "json..scan", "json..object", "json..member", "json..need", "json..int", "json..float", "json..f32", "json..bool",
    "json..str", "json..list", "json..first", "json..next", "json..value", "json..null",
];

/// How deep JSON may be nested for `json.parse(text, Class)`: the
/// object at the top is 1, and the 33rd bracket open at once is refused.
pub const DEEPEST: usize = 32;

/// The kind of value a field, or an item of one, takes.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Int,
    /// A whole number with a size: its name, and the least and most it
    /// holds.
    Sized(&'static str, i64, i64),
    Float,
    F32,
    Bool,
    Str,
    Optional(Box<Shape>),
    /// `owned list[...]`, `owned dict[...]`: a list or a dict with one
    /// owner, read as the one inside and written so in a reader.
    Owned(Box<Shape>),
    List(Box<Shape>),
    /// `list[u8, 6]`: a list of exactly this many.
    Fixed(Box<Shape>, u64),
    /// `dict[str, T]`.
    Dict(Box<Shape>),
    /// An object of the class at this place of `Read::classes`.
    Class(usize),
}

/// A class as it is read: its name, as the program names it everywhere
/// (`config.Settings`), and each field with its shape and whether it has
/// a default.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassShape {
    pub name: String,
    pub fields: Vec<(String, Shape, bool)>,
}

/// What one `json.parse(text, Class)` reads: the class, first, and each
/// class met inside it, each once.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub classes: Vec<ClassShape>,
}

impl Shape {
    /// What a message says a value of this shape should be.
    pub fn word(&self) -> String {
        match self {
            Shape::Int => "an int".to_string(),
            Shape::Sized(name, ..) => format!("{} {name}", if name.starts_with('i') { "an" } else { "a" }),
            Shape::Float => "a float".to_string(),
            Shape::F32 => "an f32".to_string(),
            Shape::Bool => "a bool".to_string(),
            Shape::Str => "text".to_string(),
            Shape::Optional(inner) | Shape::Owned(inner) => inner.word(),
            Shape::List(_) => "a list".to_string(),
            Shape::Fixed(_, n) => format!("a list of {n}"),
            Shape::Dict(_) | Shape::Class(_) => "an object".to_string(),
        }
    }

    /// The shape as the thirteen targets are told it: words parted by
    /// one space, a class by its place among the classes given.
    fn write_into(&self, out: &mut String) {
        match self {
            Shape::Int => out.push_str(" int"),
            Shape::Sized(name, least, most) => {
                let _ = write!(out, " sized {name} {least} {most}");
            }
            Shape::Float => out.push_str(" float"),
            Shape::F32 => out.push_str(" f32"),
            Shape::Bool => out.push_str(" bool"),
            Shape::Str => out.push_str(" str"),
            Shape::Optional(inner) => {
                out.push_str(" none");
                inner.write_into(out);
            }
            Shape::Owned(inner) => inner.write_into(out),
            Shape::List(inner) => {
                out.push_str(" list");
                inner.write_into(out);
            }
            Shape::Fixed(inner, n) => {
                let _ = write!(out, " fixed {n}");
                inner.write_into(out);
            }
            Shape::Dict(inner) => {
                out.push_str(" dict");
                inner.write_into(out);
            }
            Shape::Class(at) => {
                let _ = write!(out, " class {at}");
            }
        }
    }

    /// The type as a program writes it.
    fn written(&self, classes: &[ClassShape]) -> String {
        match self {
            Shape::Int => "int".to_string(),
            Shape::Sized(name, ..) => name.to_string(),
            Shape::Float => "float".to_string(),
            Shape::F32 => "f32".to_string(),
            Shape::Bool => "bool".to_string(),
            Shape::Str => "str".to_string(),
            Shape::Optional(inner) => format!("{} or none", inner.written(classes)),
            Shape::Owned(inner) => format!("owned {}", inner.written(classes)),
            Shape::List(inner) => format!("list[{}]", inner.written(classes)),
            Shape::Fixed(inner, n) => format!("list[{}, {n}]", inner.written(classes)),
            Shape::Dict(inner) => format!("dict[str, {}]", inner.written(classes)),
            Shape::Class(at) => classes[*at].name.clone(),
        }
    }
}

impl Read {
    /// The shape as the thirteen targets are told it: for each class its
    /// name, its number of fields, and each field as its name, `d` if it
    /// has a default or `-`, and its shape.
    ///
    /// ```text
    /// Status 2 voltage - f32 last d list none int
    /// ```
    pub fn shape_text(&self) -> String {
        let mut out = String::new();
        for class in &self.classes {
            let _ = write!(out, " {} {}", class.name, class.fields.len());
            for (name, shape, default) in &class.fields {
                let _ = write!(out, " {name} {}", if *default { "d" } else { "-" });
                shape.write_into(&mut out);
            }
        }
        out.trim_start().to_string()
    }
}

/// The name of the function that reads an object of `class` from the
/// top of a text: what `json..fit` calls.
pub fn reader_name(class: &str) -> String {
    format!("json..read..{class}")
}

/// The functions written in Zeno that read the classes of `reads`, each
/// class once, as source text. Names a program cannot write stand in it
/// as names it can, and `rename` gives each its own: `zeno__p_int` is
/// the runtime's `json..int`, `zeno__k3` the class `classes[3]`, and
/// `zeno__d3_1()` the default of that class's second field.
///
/// A class whose object is read at the top gets `json..read..C(text)`;
/// every class gets `json..object..C(text, at)`, which makes the object
/// from the members of the object at `at`.
pub struct Readers {
    /// The source of the readers of each class, by the class's name, in
    /// the order the classes were met.
    pub pieces: Vec<(String, String)>,
    /// Each name that stands in the source, and the name it is.
    pub names: HashMap<String, String>,
    /// Each class's place, as `zeno__k` and `zeno__d` number them, and
    /// its name.
    pub classes: Vec<String>,
}

pub fn readers(reads: &[&Read]) -> Readers {
    let mut out = Readers { pieces: Vec::new(), names: HashMap::new(), classes: Vec::new() };
    let mut tops: HashSet<String> = HashSet::new();
    for read in reads {
        tops.insert(read.classes[0].name.clone());
    }
    let mut done: HashSet<String> = HashSet::new();
    let mut helpers = 0;
    for read in reads {
        for class in &read.classes {
            if !done.insert(class.name.clone()) {
                continue;
            }
            let k = out.classes.len();
            out.classes.push(class.name.clone());
            out.pieces.push((class.name.clone(), String::new()));
            out.names.insert(format!("zeno__k{k}"), class.name.clone());
            let object = format!("zeno__o{k}");
            out.names.insert(object.clone(), format!("json..object..{}", class.name));
            // `object` of another class met inside this one.
            let other = |at: usize| format!("zeno__o_{}", read.classes[at].name.replace('.', "__"));
            for (at, inner) in read.classes.iter().enumerate() {
                out.names.insert(other(at), format!("json..object..{}", inner.name));
            }
            if tops.contains(&class.name) {
                let top = format!("zeno__t{k}");
                out.names.insert(top.clone(), reader_name(&class.name));
                let _ = write!(
                    out.pieces.last_mut().expect("a piece").1,
                    "function {top}(text: str) -> {} raises ValueError {{\n    return {object}(text, zeno__p_object(text, zeno__p_scan(text), \"\", {}))\n}}\n",
                    class.name,
                    quoted(&class.name)
                );
            }
            let mut body = String::new();
            let mut fields = Vec::new();
            for (i, (name, shape, default)) in class.fields.iter().enumerate() {
                let function = format!("zeno__f{k}_{i}");
                out.names.insert(function.clone(), format!("json..field..{}..{name}", class.name));
                let what = format!("`{name}` of {}", class.name);
                let member = format!("zeno__p_member(text, at, {})", quoted(name));
                let (member, absent) = if *default {
                    (member, format!("    if m < 0 {{\n        return zeno__d{k}_{i}()\n    }}\n"))
                } else if matches!(shape, Shape::Optional(_)) {
                    (member, "    if m < 0 {\n        return none\n    }\n".to_string())
                } else {
                    (format!("zeno__p_need({member}, {}, {})", quoted(name), quoted(&class.name)), String::new())
                };
                let present = match shape {
                    Shape::Optional(inner) => &**inner,
                    other => other,
                };
                let fit = fitting(present, "m", &what, &read.classes, &other, &mut helpers, &mut out, &class.name, name);
                let _ = write!(
                    out.pieces.last_mut().expect("a piece").1,
                    "function {function}(text: str, at: int) -> {} raises ValueError {{\n    let m = {member}\n{absent}    return {fit}\n}}\n",
                    shape.written(&read.classes),
                );
                let _ = writeln!(body, "    let a{i} = {function}(text, at)");
                fields.push(format!("a{i}"));
            }
            let _ = write!(
                out.pieces.last_mut().expect("a piece").1,
                "function {object}(text: str, at: int) -> {} raises ValueError {{\n{body}    return zeno__k{k}({})\n}}\n",
                class.name,
                fields.join(", ")
            );
        }
    }
    out
}

/// The expression that reads a value of `shape` at the place `at` names,
/// which is there and not `null`. A list, an object and a value that may
/// be `null` inside one are read by a function of their own, which this
/// adds to the source.
#[allow(clippy::too_many_arguments)]
fn fitting(
    shape: &Shape,
    at: &str,
    what: &str,
    classes: &[ClassShape],
    other: &dyn Fn(usize) -> String,
    helpers: &mut usize,
    out: &mut Readers,
    class: &str,
    field: &str,
) -> String {
    fitted(shape, at, what, classes, other, helpers, out, class, field, false)
}

/// `fitting`, with `owned` saying the list or dict read here is written
/// `owned` in its helper.
#[allow(clippy::too_many_arguments)]
fn fitted(
    shape: &Shape,
    at: &str,
    what: &str,
    classes: &[ClassShape],
    other: &dyn Fn(usize) -> String,
    helpers: &mut usize,
    out: &mut Readers,
    class: &str,
    field: &str,
    owned: bool,
) -> String {
    let said = quoted(what);
    let item_what = format!("an item of `{field}` of {class}");
    let helper = |out: &mut Readers, helpers: &mut usize, shape: &Shape, body: String| -> String {
        *helpers += 1;
        let name = format!("zeno__h{}", *helpers);
        out.names.insert(name.clone(), format!("json..part..{class}..{field}..{}", *helpers));
        let _ = write!(
            out.pieces.last_mut().expect("a piece").1,
            "function {name}(text: str, at: int) -> {}{} raises ValueError {{\n{body}}}\n",
            if owned { "owned " } else { "" },
            shape.written(classes)
        );
        name
    };
    match shape {
        Shape::Int => format!("zeno__p_int(text, {at}, {said}, \"an int\", 1, 0)"),
        Shape::Sized(name, least, most) => {
            format!("{name}.wrap(zeno__p_int(text, {at}, {said}, {}, {least}, {most}))", quoted(&shape.word()))
        }
        Shape::Float => format!("zeno__p_float(text, {at}, {said})"),
        Shape::F32 => format!("zeno__p_f32(text, {at}, {said})"),
        Shape::Bool => format!("zeno__p_bool(text, {at}, {said})"),
        Shape::Str => format!("zeno__p_str(text, {at}, {said})"),
        Shape::Class(k) => format!("{}(text, zeno__p_object(text, {at}, {said}, \"\"))", other(*k)),
        Shape::Owned(inner) => fitted(inner, at, what, classes, other, helpers, out, class, field, true),
        Shape::Optional(inner) => {
            let fit = fitting(inner, "at", what, classes, other, helpers, out, class, field);
            let body = format!("    if zeno__p_null(text, at) {{\n        return none\n    }}\n    return {fit}\n");
            let name = helper(out, helpers, shape, body);
            format!("{name}(text, {at})")
        }
        Shape::List(inner) => {
            let fit = fitting(inner, "item", &item_what, classes, other, helpers, out, class, field);
            let body = format!(
                "    var items: {}{} = []\n    var item = zeno__p_first(text, at)\n    while item >= 0 {{\n        items.append({fit})\n        item = zeno__p_next(text, item)\n    }}\n    return items\n",
                if owned { "owned " } else { "" },
                shape.written(classes)
            );
            let name = helper(out, helpers, shape, body);
            format!("{name}(text, zeno__p_list(text, {at}, {said}, -1))")
        }
        Shape::Fixed(inner, n) => {
            let fit = fitting(inner, "item", &item_what, classes, other, helpers, out, class, field);
            let zero = match &**inner {
                Shape::Float | Shape::F32 => "0.0",
                Shape::Bool => "false",
                Shape::Str => "\"\"",
                _ => "0",
            };
            let zeros = vec![zero; *n as usize].join(", ");
            let body = format!(
                "    var items: {}{} = [{zeros}]\n    var item = zeno__p_first(text, at)\n    var i = 0\n    while item >= 0 {{\n        items[i] = {fit}\n        i += 1\n        item = zeno__p_next(text, item)\n    }}\n    return items\n",
                if owned { "owned " } else { "" },
                shape.written(classes)
            );
            let name = helper(out, helpers, shape, body);
            format!("{name}(text, zeno__p_list(text, {at}, {said}, {n}))")
        }
        Shape::Dict(inner) => {
            let member_what = format!("a member of `{field}` of {class}");
            let name_what = format!("a name in `{field}` of {class}");
            let fit = fitting(inner, "value", &member_what, classes, other, helpers, out, class, field);
            let body = format!(
                "    var members: {}{} = [:]\n    var member = zeno__p_first(text, at)\n    while member >= 0 {{\n        let value = zeno__p_value(text, member)\n        if value >= 0 {{\n            let name = zeno__p_str(text, member, {})\n            members[name] = {fit}\n        }}\n        member = zeno__p_next(text, member)\n    }}\n    return members\n",
                if owned { "owned " } else { "" },
                shape.written(classes),
                quoted(&name_what)
            );
            let name = helper(out, helpers, shape, body);
            format!("{name}(text, zeno__p_object(text, {at}, {said}, \"\"))")
        }
    }
}

/// Text as a program writes it in quotes.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Give each name of the readers its own, and put the default of each
/// field where its stand-in is. `defaults` has each class's fields'
/// defaults, by the class's name.
pub fn settle(statements: &mut Block, names: &HashMap<String, String>, classes: &[String], defaults: &HashMap<String, Vec<Option<Arc<Expr>>>>) {
    let own = |name: &str| -> Option<String> {
        if let Some(primitive) = name.strip_prefix("zeno__p_") {
            return Some(format!("json..{primitive}"));
        }
        names.get(name).cloned()
    };
    let default = |name: &str| -> Option<Expr> {
        let rest = name.strip_prefix("zeno__d")?;
        let (k, i) = rest.split_once('_')?;
        let class = classes.get(k.parse::<usize>().ok()?)?;
        let value = defaults.get(class)?.get(i.parse::<usize>().ok()?)?.as_ref()?;
        Some((**value).clone())
    };
    let mut visit = |node: Node| match node {
        Node::Stmt(statement) => {
            if let StmtKind::Function(function) = &mut statement.kind {
                if let Some(name) = own(&function.name) {
                    Arc::make_mut(function).name = name;
                }
            }
        }
        Node::Expr(expr) => {
            if let ExprKind::Call { callee, args } = &expr.kind {
                if let (ExprKind::Name(name), true) = (&callee.kind, args.is_empty()) {
                    if let Some(value) = default(name) {
                        expr.kind = value.kind;
                        return;
                    }
                }
            }
            if let ExprKind::Name(name) = &mut expr.kind {
                if let Some(own) = own(name) {
                    *name = own;
                }
            }
        }
        Node::Block(_) => {}
    };
    crate::ast::fresh_statements(statements, &mut visit);
}

/// A build's message about a line of a reader, which no program shows,
/// told at the first `json.parse(text, Class)` that reads the class the
/// reader is for. Any other message is as it was.
pub fn at_the_call(program: &Program, mut error: crate::error::Error) -> crate::error::Error {
    let span = error.span;
    if span.line_in_file() < READERS_LINE {
        return error;
    }
    let mut statements = program.statements.clone();
    // The reader the line is in: the last one to begin at or before it.
    let mut reader: Option<(usize, String)> = None;
    let mut calls: Vec<(crate::token::Span, String)> = Vec::new();
    let mut visit = |node: Node| match node {
        Node::Stmt(statement) => {
            if let StmtKind::Function(function) = &statement.kind {
                let line = statement.span.line;
                if function.name.starts_with("json..")
                    && statement.span.file() == span.file()
                    && line <= span.line
                    && reader.as_ref().is_none_or(|(at, _)| *at < line)
                {
                    reader = Some((line, function.name.clone()));
                }
            }
        }
        Node::Expr(expr) => {
            if let ExprKind::Call { callee, args } = &expr.kind {
                if let (ExprKind::Name(name), Some(ExprKind::Str(shape))) = (&callee.kind, args.get(2).map(|arg| &arg.value.kind)) {
                    if name == "json..fit" {
                        calls.push((expr.span, shape.clone()));
                    }
                }
            }
        }
        Node::Block(_) => {}
    };
    crate::ast::fresh_statements(&mut statements, &mut visit);
    // `json..object..config.Settings`, `json..part..Settings..mode..3`.
    let Some(class) = reader.and_then(|(_, name)| name.split("..").nth(2).map(str::to_string)) else { return error };
    calls.sort_by_key(|(at, _)| (at.line, at.col));
    if let Some((at, _)) = calls.iter().find(|(_, shape)| shape.split(' ').any(|word| word == class)) {
        error.span = *at;
    }
    error
}

// ------------------------------------------------- The runtime's part, in Rust

/// What the interpreter and the VM give for the runtime's own part of a
/// reader. Places are counted in bytes of the text; JSON's own marks are
/// all one byte, so a place is the same number in C.
pub mod reading {
    /// The reader of `json.parse(text)` with the depth counted: `Err`
    /// says what is wrong, `Ok` is where the value at the top begins.
    /// It takes the same texts as `crate::json::Json::parse` and refuses
    /// the same, and stops at the first mistake from the left.
    pub fn scan(text: &str) -> Result<usize, String> {
        let bytes = text.as_bytes();
        let mut scanner = Scanner { bytes, at: 0, depth: 0, deep: false };
        let start = spaces(bytes, 0);
        let good = scanner.value() && {
            scanner.at = spaces(bytes, scanner.at);
            scanner.at == bytes.len()
        };
        if scanner.deep {
            return Err(format!("the JSON is nested deeper than {}", super::DEEPEST));
        }
        if !good {
            let seen = text.trim_start_matches([' ', '\t', '\n', '\r']);
            let first: String = seen.chars().take(30).collect();
            let more = if seen.chars().count() > 30 { "..." } else { "" };
            return Err(format!("this text is not JSON: `{first}{more}`"));
        }
        Ok(start)
    }

    pub fn spaces(bytes: &[u8], mut at: usize) -> usize {
        while matches!(bytes.get(at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            at += 1;
        }
        at
    }

    struct Scanner<'a> {
        bytes: &'a [u8],
        at: usize,
        depth: usize,
        deep: bool,
    }

    impl Scanner<'_> {
        fn word(&mut self, word: &[u8]) -> bool {
            let here = self.bytes[self.at..].starts_with(word);
            if here {
                self.at += word.len();
            }
            here
        }

        fn open(&mut self) -> bool {
            self.depth += 1;
            if self.depth > super::DEEPEST {
                self.deep = true;
                return false;
            }
            self.at += 1;
            true
        }

        fn value(&mut self) -> bool {
            self.at = spaces(self.bytes, self.at);
            let Some(&c) = self.bytes.get(self.at) else { return false };
            match c {
                b'n' => self.word(b"null"),
                b't' => self.word(b"true"),
                b'f' => self.word(b"false"),
                b'"' => match text_end(self.bytes, self.at) {
                    Some(end) => {
                        self.at = end;
                        true
                    }
                    None => false,
                },
                b'[' => {
                    if !self.open() {
                        return false;
                    }
                    let mut first = true;
                    loop {
                        self.at = spaces(self.bytes, self.at);
                        if self.word(b"]") {
                            self.depth -= 1;
                            return true;
                        }
                        if !first && !self.word(b",") {
                            return false;
                        }
                        first = false;
                        if !self.value() {
                            return false;
                        }
                    }
                }
                b'{' => {
                    if !self.open() {
                        return false;
                    }
                    let mut first = true;
                    loop {
                        self.at = spaces(self.bytes, self.at);
                        if self.word(b"}") {
                            self.depth -= 1;
                            return true;
                        }
                        if !first && !self.word(b",") {
                            return false;
                        }
                        first = false;
                        self.at = spaces(self.bytes, self.at);
                        if self.bytes.get(self.at) != Some(&b'"') {
                            return false;
                        }
                        match text_end(self.bytes, self.at) {
                            Some(end) => self.at = end,
                            None => return false,
                        }
                        self.at = spaces(self.bytes, self.at);
                        if !self.word(b":") || !self.value() {
                            return false;
                        }
                    }
                }
                _ => {
                    let end = number_end(self.bytes, self.at);
                    let good = is_number(&self.bytes[self.at..end]);
                    self.at = end;
                    good
                }
            }
        }
    }

    /// Where the number that begins at `at` ends: the reader takes every
    /// digit, sign, point and `e` there is, and then asks if they are one.
    pub fn number_end(bytes: &[u8], mut at: usize) -> usize {
        while matches!(bytes.get(at), Some(c) if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E')) {
            at += 1;
        }
        at
    }

    /// Whether these bytes are a number by the grammar of RFC 8259: `-`,
    /// then 0 or digits that do not start with 0, then a fraction and an
    /// exponent that each have a digit. `007`, `+1`, `1.` and `.5` are
    /// not JSON (audit STDLIB-7).
    pub fn is_number(written: &[u8]) -> bool {
        let mut at = usize::from(written.first() == Some(&b'-'));
        let digits = |at: &mut usize| {
            let from = *at;
            while written.get(*at).is_some_and(u8::is_ascii_digit) {
                *at += 1;
            }
            *at > from
        };
        match written.get(at) {
            Some(b'0') => at += 1,
            Some(b'1'..=b'9') => {
                digits(&mut at);
            }
            _ => return false,
        }
        if written.get(at) == Some(&b'.') {
            at += 1;
            if !digits(&mut at) {
                return false;
            }
        }
        if matches!(written.get(at), Some(b'e' | b'E')) {
            at += 1;
            if matches!(written.get(at), Some(b'+' | b'-')) {
                at += 1;
            }
            if !digits(&mut at) {
                return false;
            }
        }
        at == written.len()
    }

    pub fn number(written: &[u8]) -> Option<f64> {
        std::str::from_utf8(written).ok()?.parse().ok()
    }

    /// Where the text in quotes that begins at `at` ends, after its
    /// closing quote. `None` if it is not one the reader takes.
    pub fn text_end(bytes: &[u8], at: usize) -> Option<usize> {
        decode(bytes, at).map(|(_, end)| end)
    }

    /// The text in quotes that begins at `at`, as the text it stands
    /// for, and where it ends.
    pub fn decode(bytes: &[u8], at: usize) -> Option<(String, usize)> {
        let text = std::str::from_utf8(&bytes[at..]).ok()?;
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        if chars.first().map(|(_, c)| *c) != Some('"') {
            return None;
        }
        let mut out = String::new();
        let mut i = 1;
        let hex = |i: usize| -> Option<u32> {
            let mut code = 0;
            for k in 0..4 {
                code = code * 16 + chars.get(i + k)?.1.to_digit(16)?;
            }
            Some(code)
        };
        loop {
            let (_, c) = *chars.get(i)?;
            i += 1;
            match c {
                '"' => {
                    let end = chars.get(i).map_or(text.len(), |(at, _)| *at);
                    return Some((out, at + end));
                }
                '\\' => {
                    let (_, escaped) = *chars.get(i)?;
                    i += 1;
                    match escaped {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'u' => {
                            let mut code = hex(i)?;
                            i += 4;
                            if (0xD800..0xDC00).contains(&code)
                                && chars.get(i).map(|(_, c)| *c) == Some('\\')
                                && chars.get(i + 1).map(|(_, c)| *c) == Some('u')
                            {
                                i += 2;
                                let low = hex(i)?;
                                i += 4;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return None;
                                }
                                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            }
                            out.push(char::from_u32(code)?);
                        }
                        // Only JSON's own escapes (audit STDLIB-7).
                        '"' | '\\' | '/' => out.push(escaped),
                        _ => return None,
                    }
                }
                // A character below U+0020 is written escaped in JSON.
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }

    /// Where the value that begins at `at` ends. The text was scanned,
    /// so it is JSON.
    pub fn skip(bytes: &[u8], at: usize) -> usize {
        match bytes[at] {
            b'n' => at + 4,
            b't' => at + 4,
            b'f' => at + 5,
            b'"' => text_end(bytes, at).unwrap_or(bytes.len()),
            b'[' | b'{' => {
                let close = if bytes[at] == b'[' { b']' } else { b'}' };
                let mut at = spaces(bytes, at + 1);
                if bytes[at] == close {
                    return at + 1;
                }
                loop {
                    at = skip(bytes, at);
                    at = spaces(bytes, at);
                    if bytes[at] == b':' {
                        at = skip(bytes, spaces(bytes, at + 1));
                        at = spaces(bytes, at);
                    }
                    if bytes[at] == close {
                        return at + 1;
                    }
                    at = spaces(bytes, at + 1);
                }
            }
            _ => number_end(bytes, at),
        }
    }

    /// The first item of the list, or member of the object, at `at`: -1
    /// when there is none.
    pub fn first(bytes: &[u8], at: usize) -> i64 {
        let inside = spaces(bytes, at + 1);
        if matches!(bytes[inside], b']' | b'}') {
            -1
        } else {
            inside as i64
        }
    }

    /// The item or member after the one at `at`: -1 at the end.
    pub fn next(bytes: &[u8], at: usize) -> i64 {
        let mut at = spaces(bytes, skip(bytes, at));
        if bytes[at] == b':' {
            at = spaces(bytes, skip(bytes, spaces(bytes, at + 1)));
        }
        if bytes[at] == b',' {
            spaces(bytes, at + 1) as i64
        } else {
            -1
        }
    }

    /// The value of the member whose name is at `at`: -1 when it is `null`.
    pub fn value(bytes: &[u8], at: usize) -> i64 {
        let colon = spaces(bytes, text_end(bytes, at).unwrap_or(at));
        let value = spaces(bytes, colon + 1);
        if bytes[value] == b'n' {
            -1
        } else {
            value as i64
        }
    }

    /// The value of the last member called `name` that is not `null`, of
    /// the object at `at`: -1 when there is none.
    pub fn member(bytes: &[u8], at: usize, name: &str) -> i64 {
        let mut found = -1;
        let mut member = first(bytes, at);
        while member >= 0 {
            let value = value(bytes, member as usize);
            if value >= 0 && decode(bytes, member as usize).is_some_and(|(said, _)| said == name) {
                found = value;
            }
            member = next(bytes, member as usize);
        }
        found
    }

    /// What the JSON has at `at`, as a message says it.
    pub fn kind(bytes: &[u8], at: usize, show_int: &dyn Fn(i64) -> String, show_float: &dyn Fn(f64) -> String) -> String {
        match bytes[at] {
            b'"' => "text".to_string(),
            b'[' => "a list".to_string(),
            b'{' => "an object".to_string(),
            b't' => "true".to_string(),
            b'f' => "false".to_string(),
            b'n' => "null".to_string(),
            _ => match whole(bytes, at) {
                Ok(n) => show_int(n),
                Err(x) => show_float(x),
            },
        }
    }

    /// The number at `at` as `json.parse(text)` gives it: an int when it
    /// is whole and small enough to be exact, else a float.
    pub fn whole(bytes: &[u8], at: usize) -> Result<i64, f64> {
        let x = number(&bytes[at..number_end(bytes, at)]).unwrap_or(0.0);
        if x.fract() == 0.0 && x.abs() < 9.0e15 {
            Ok(x as i64)
        } else {
            Err(x)
        }
    }

    /// How many items the list at `at` has.
    pub fn count(bytes: &[u8], at: usize) -> u64 {
        let mut n = 0;
        let mut item = first(bytes, at);
        while item >= 0 {
            n += 1;
            item = next(bytes, item as usize);
        }
        n
    }
}
