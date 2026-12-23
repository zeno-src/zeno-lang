//! `zeno convert Program.java`: the part that reads Java (docs/convert.md,
//! decisions chapter 65).
//!
//! Three steps, each of which may give up on a piece without giving up
//! on the file, as for C:
//!
//! 1. `lex` makes tokens of the whole file, and keeps the comments
//!    beside them by line.
//! 2. `pieces` cuts a run of tokens into its declarations: at the top of
//!    the file an `import` or a class, and inside the class that has
//!    `main` each field, method and class it holds. A piece ends at a
//!    `;` or at the `}` of a body.
//! 3. `Parser` reads one piece into a tree, for the part of Java the
//!    converter knows. Anything else is `Err(Keep)`, with the line and
//!    what was met there, and the piece is kept as Java.

pub use crate::convert_python::{keep, Keep, Kept};

// ------------------------------------------------------------------ Tokens

#[derive(Debug, Clone, PartialEq)]
pub enum T {
    Name(String),
    /// A whole number: as written, its value, and whether it ends in `L`.
    Int { text: String, value: u64, long: bool },
    /// A number with a point or an exponent, as written without a `d`,
    /// and whether it ended in `f` (a `float`, not a `double`).
    Float { text: String, single: bool },
    Char(u32),
    Str(String),
    /// A text block between `"""`: the text it stands for.
    TextBlock(String),
    Punct(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tok {
    pub kind: T,
    pub line: usize,
    pub end_line: usize,
    /// Where it is in the file, in characters: `>` and `>` with nothing
    /// between them are `>>`, and with a space they close two lists of
    /// types.
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub line: usize,
    pub lines: Vec<String>,
    pub alone: bool,
}

pub struct Lexed {
    pub toks: Vec<Tok>,
    pub comments: Vec<Comment>,
}

/// `>` is always one token: `>>`, `>>>`, `>=` and `>>=` are made of it in
/// the parser, since `List<List<Integer>>` closes two lists with `>>`.
const PUNCTS: &[&str] = &[
    "<<=", "...", "->", "::", "++", "--", "<<", "<=", "==", "!=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "&=", "^=", "|=", "[", "]", "(", ")", "{",
    "}", ".", "&", "*", "+", "-", "~", "!", "/", "%", "<", ">", "^", "|", "?", ":", ";", "=", ",", "@",
];

pub fn lex(source: &str) -> Kept<Lexed> {
    let chars: Vec<char> = source.chars().collect();
    let mut toks = Vec::new();
    let mut comments: Vec<Comment> = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let mut fresh = true;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            fresh = true;
            i += 1;
            continue;
        }
        if c == ' ' || c == '\t' || c == '\r' || c == '\x0c' {
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            let start = i + 2;
            let mut end = start;
            while end < chars.len() && chars[end] != '\n' {
                end += 1;
            }
            let text: String = chars[start..end].iter().collect();
            comments.push(Comment { line, lines: vec![text.trim_end().to_string()], alone: fresh });
            i = end;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let start_line = line;
            let start = i + 2;
            let mut end = start;
            while end + 1 < chars.len() && !(chars[end] == '*' && chars[end + 1] == '/') {
                end += 1;
            }
            if end + 1 >= chars.len() {
                return keep(start_line, "a comment `/*` that is never closed");
            }
            let text: String = chars[start..end].iter().collect();
            line += text.matches('\n').count();
            // `/** ... */` is a comment for the documentation: its first
            // `*` goes too.
            let text = text.strip_prefix('*').map(|rest| rest.to_string()).unwrap_or(text);
            comments.push(Comment { line: start_line, lines: comment_lines(&text), alone: fresh });
            i = end + 2;
            continue;
        }
        fresh = false;
        let start = i;
        if c.is_alphabetic() || c == '_' || c == '$' {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if !word.is_ascii() || word.contains('$') {
                return keep(line, format!("the name `{word}`, with a letter Zeno does not take in a name"));
            }
            toks.push(Tok { kind: T::Name(word), line, end_line: line, start, end: i });
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let (kind, end) = number(&chars, i, line)?;
            toks.push(Tok { kind, line, end_line: line, start, end });
            i = end;
            continue;
        }
        if c == '"' && chars.get(i + 1) == Some(&'"') && chars.get(i + 2) == Some(&'"') {
            // A text block: to its closing `"""`.
            let start_line = line;
            let mut j = i + 3;
            while j + 2 < chars.len() && !(chars[j] == '"' && chars[j + 1] == '"' && chars[j + 2] == '"' && chars[j - 1] != '\\') {
                if chars[j] == '\n' {
                    line += 1;
                }
                j += 1;
            }
            if j + 2 >= chars.len() {
                return keep(start_line, "a text block `\"\"\"` that is never closed");
            }
            let value = text_block(&chars[i + 3..j], start_line)?;
            toks.push(Tok { kind: T::TextBlock(value), line: start_line, end_line: line, start, end: j + 3 });
            i = j + 3;
            continue;
        }
        if c == '"' {
            let (value, end) = quoted(&chars, i, '"', line)?;
            toks.push(Tok { kind: T::Str(value), line, end_line: line, start, end });
            i = end;
            continue;
        }
        if c == '\'' {
            let (value, end) = quoted(&chars, i, '\'', line)?;
            let mut letters = value.chars();
            let code = match (letters.next(), letters.next()) {
                (Some(letter), None) => letter as u32,
                _ => return keep(line, "a character between `'` that is not one character"),
            };
            toks.push(Tok { kind: T::Char(code), line, end_line: line, start, end });
            i = end;
            continue;
        }
        let rest: String = chars[i..(i + 3).min(chars.len())].iter().collect();
        match PUNCTS.iter().find(|punct| rest.starts_with(**punct)) {
            Some(punct) => {
                toks.push(Tok { kind: T::Punct(punct), line, end_line: line, start, end: i + punct.len() });
                i += punct.len();
            }
            None => return keep(line, format!("the character `{c}`, which Java has no use for")),
        }
    }
    Ok(Lexed { toks, comments })
}

fn comment_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            let trimmed = trimmed.strip_prefix('*').map(|rest| rest.strip_prefix(' ').unwrap_or(rest)).unwrap_or(line.trim());
            trimmed.trim_end().to_string()
        })
        .collect();
    while lines.first().is_some_and(|line| line.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines.iter_mut().for_each(|line| *line = format!(" {}", line.trim_start()));
    lines
}

fn number(chars: &[char], start: usize, line: usize) -> Kept<(T, usize)> {
    let hex = chars.get(start) == Some(&'0') && matches!(chars.get(start + 1), Some('x') | Some('X'));
    let mut i = start;
    while i < chars.len()
        && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_' || ((chars[i] == '+' || chars[i] == '-') && !hex && matches!(chars[i - 1], 'e' | 'E')))
    {
        // `1.toString` does not happen; `1..` is not Java.
        i += 1;
    }
    let text: String = chars[start..i].iter().collect();
    let plain: String = text.chars().filter(|c| *c != '_').collect();
    let lower = plain.to_ascii_lowercase();
    let is_float = if hex { lower.contains('p') || lower.contains('.') } else { lower.contains('.') || lower.contains('e') || lower.ends_with('f') || lower.ends_with('d') };
    if is_float {
        if hex {
            return keep(line, format!("the number `{text}`, a float written in hexadecimal"));
        }
        let (body, single) = if let Some(body) = lower.strip_suffix('f') {
            (body.to_string(), true)
        } else if let Some(body) = lower.strip_suffix('d') {
            (body.to_string(), false)
        } else {
            (lower.clone(), false)
        };
        if body.parse::<f64>().is_err() {
            return keep(line, format!("the number `{text}`"));
        }
        return Ok((T::Float { text: body, single }, i));
    }
    let (digits, long) = match lower.strip_suffix('l') {
        Some(digits) => (digits.to_string(), true),
        None => (lower.clone(), false),
    };
    let (radix, body) = if let Some(body) = digits.strip_prefix("0x") {
        (16, body.to_string())
    } else if let Some(body) = digits.strip_prefix("0b") {
        (2, body.to_string())
    } else if digits.len() > 1 && digits.starts_with('0') {
        (8, digits[1..].to_string())
    } else {
        (10, digits.clone())
    };
    let Ok(value) = u64::from_str_radix(&body, radix) else {
        return keep(line, format!("the number `{text}`"));
    };
    // A number in hexadecimal, octal or binary may be past the top: its
    // bits are the number's, so `0xFFFFFFFF` is -1.
    let top: u64 = if long { u64::MAX } else { u32::MAX as u64 };
    let signed_top: u64 = if long { i64::MAX as u64 + 1 } else { i32::MAX as u64 + 1 };
    if value > top || (radix == 10 && value > signed_top) {
        return keep(line, format!("the number `{text}`, too big for a `{}`", if long { "long" } else { "int" }));
    }
    Ok((T::Int { text: plain.trim_end_matches(['l', 'L']).to_string(), value, long }, i))
}

/// The text a text block stands for, from what is between its `"""`
/// (Java's rules): the line of the opening `"""` is not text; the
/// indentation all its lines share, the closing line's with them when the
/// `"""` stands alone there, is taken off; spaces at a line's end go;
/// then the escapes are read, and a `\` at a line's end joins it to the
/// next.
fn text_block(between: &[char], line: usize) -> Kept<String> {
    let text: String = between.iter().collect();
    let text = text.replace("\r\n", "\n");
    let Some((opening, rest)) = text.split_once('\n') else {
        return keep(line, "a text block whose text is on the line of its `\"\"\"`");
    };
    if !opening.trim().is_empty() {
        return keep(line, "a text block whose text is on the line of its `\"\"\"`");
    }
    let mut lines: Vec<&str> = rest.split('\n').collect();
    let closing = lines.pop().unwrap_or("");
    let alone = closing.trim().is_empty();
    if !alone {
        lines.push(closing);
    }
    let blank = |line: &&str| line.trim().is_empty();
    let lead = |line: &&str| line.chars().take_while(|c| c.is_whitespace()).count();
    let shared = lines.iter().filter(|line| !blank(line)).map(lead).chain(alone.then(|| closing.chars().count())).min().unwrap_or(0);
    let mut stripped: Vec<String> = lines
        .iter()
        .map(|line| if blank(line) { String::new() } else { line.chars().skip(shared).collect::<String>().trim_end().to_string() })
        .collect();
    if alone {
        stripped.push(String::new());
    }
    let chars: Vec<char> = stripped.join("\n").chars().collect();
    let mut out = String::new();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        at += 1;
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(&e) = chars.get(at) else { return keep(line, "a text block that ends in a `\\`") };
        at += 1;
        out.push(match e {
            '\n' => continue,
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\x08',
            'f' => '\x0c',
            's' => ' ',
            '\\' | '\'' | '"' => e,
            '0' if !chars.get(at).is_some_and(|d| d.is_digit(8)) => '\0',
            _ => return keep(line, "a text block with an escape the converter does not read"),
        });
    }
    Ok(out)
}

fn quoted(chars: &[char], start: usize, quote: char, line: usize) -> Kept<(String, usize)> {
    let mut i = start + 1;
    let mut out = String::new();
    loop {
        let Some(&c) = chars.get(i) else {
            return keep(line, "a text that is never closed");
        };
        if c == '\n' {
            return keep(line, "a text that is never closed on its line");
        }
        if c == quote {
            return Ok((out, i + 1));
        }
        if c != '\\' {
            out.push(c);
            i += 1;
            continue;
        }
        let Some(&e) = chars.get(i + 1) else {
            return keep(line, "a text that is never closed");
        };
        i += 2;
        let simple = match e {
            'n' => Some('\n'),
            't' => Some('\t'),
            'r' => Some('\r'),
            'b' => Some('\x08'),
            'f' => Some('\x0c'),
            's' => Some(' '),
            '0' if !chars.get(i).is_some_and(|d| d.is_digit(8)) => Some('\0'),
            '\\' => Some('\\'),
            '\'' => Some('\''),
            '"' => Some('"'),
            _ => None,
        };
        if let Some(letter) = simple {
            out.push(letter);
            continue;
        }
        if e == 'u' {
            while chars.get(i) == Some(&'u') {
                i += 1;
            }
            let digits: String = chars.get(i..i + 4).map(|d| d.iter().collect()).unwrap_or_default();
            match u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32) {
                Some(letter) => {
                    out.push(letter);
                    i += 4;
                    continue;
                }
                None => return keep(line, format!("the escape `\\u{digits}`")),
            }
        }
        return keep(line, format!("the escape `\\{e}`"));
    }
}

// ------------------------------------------------------------------ Pieces

#[derive(Debug, Clone)]
pub struct Piece {
    pub line: usize,
    pub end_line: usize,
    pub from: usize,
    pub to: usize,
}

/// Cut `toks[from..to]` into declarations. One ends at a `;` at its own
/// depth, or at the `}` that closes a body it opened: a `{` that comes
/// before any `=` of it, as a method's, a class's or a block's does. The
/// `{` of `int[] a = {1, 2};` comes after an `=`, and that one ends at
/// its `;`.
pub fn pieces(toks: &[Tok], from: usize, to: usize) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut start = from;
    let mut depth = 0usize;
    let mut assigned = false;
    let mut body = false;
    let mut i = from;
    while i < to {
        let tok = &toks[i];
        let mut end = false;
        match &tok.kind {
            T::Punct("{") => {
                if depth == 0 && !assigned {
                    body = true;
                }
                depth += 1;
            }
            T::Punct("(") | T::Punct("[") => depth += 1,
            T::Punct(")") | T::Punct("]") => depth = depth.saturating_sub(1),
            T::Punct("}") => {
                depth = depth.saturating_sub(1);
                if depth == 0 && body {
                    end = true;
                }
            }
            T::Punct("=") if depth == 0 => assigned = true,
            T::Punct(";") if depth == 0 => end = true,
            _ => {}
        }
        if end {
            // A `;` alone, after a body, is nothing.
            if !(i == start && tok.kind == T::Punct(";")) {
                out.push(Piece { line: toks[start].line, end_line: tok.end_line, from: start, to: i + 1 });
            }
            start = i + 1;
            assigned = false;
            body = false;
        }
        i += 1;
    }
    if start < to {
        out.push(Piece { line: toks[start].line, end_line: toks[to - 1].end_line, from: start, to });
    }
    out
}

/// Where a class's body is: the tokens between its `{` and `}`, when the
/// piece is a class (or an interface, an enum, a record).
pub fn class_body(toks: &[Tok], piece: &Piece) -> Option<(String, usize, usize)> {
    let mut at = piece.from;
    let mut name = None;
    while at < piece.to {
        match &toks[at].kind {
            T::Name(word) if matches!(word.as_str(), "class" | "interface" | "enum" | "record") => {
                if let Some(Tok { kind: T::Name(found), .. }) = toks.get(at + 1) {
                    name = Some(found.clone());
                }
            }
            T::Punct("{") => break,
            T::Punct("(") if name.is_none() => return None,
            T::Punct("=") | T::Punct(";") => return None,
            _ => {}
        }
        at += 1;
    }
    let name = name?;
    if at >= piece.to || toks[piece.to - 1].kind != T::Punct("}") {
        return None;
    }
    Some((name, at + 1, piece.to - 1))
}

// -------------------------------------------------------------------- Tree

/// How a map keeps its keys: in the order they came (`LinkedHashMap`),
/// sorted (`TreeMap`), or in the order of their hashes (`HashMap`), which
/// is not one Zeno has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapKind {
    Hash,
    Linked,
    Tree,
}

/// A type of Java, as far as the converter reads types.
#[derive(Debug, Clone, PartialEq)]
pub enum JTy {
    Void,
    Bool,
    Byte,
    Short,
    Int,
    Long,
    Char,
    Float,
    Double,
    Str,
    Array(Box<JTy>),
    /// `List`, `ArrayList`.
    List(Box<JTy>),
    Map(Box<JTy>, Box<JTy>, MapKind),
    /// `Set`, `HashSet`, `LinkedHashSet`, `TreeSet`, written with the module
    /// `sets` (145.1); the kind says the order, as a map's does.
    Set(Box<JTy>, MapKind),
    /// `Map.Entry<K, V>`, which the converter takes only as the variable
    /// of a loop over `entrySet()` (150.1).
    Entry(Box<JTy>, Box<JTy>),
    /// `StringBuilder`, which is a text that is changed in place.
    Builder,
    /// A class of the file.
    Class(String),
}

impl JTy {
    pub fn java_name(&self) -> String {
        match self {
            JTy::Void => "void".into(),
            JTy::Bool => "boolean".into(),
            JTy::Byte => "byte".into(),
            JTy::Short => "short".into(),
            JTy::Int => "int".into(),
            JTy::Long => "long".into(),
            JTy::Char => "char".into(),
            JTy::Float => "float".into(),
            JTy::Double => "double".into(),
            JTy::Str => "String".into(),
            JTy::Array(item) => format!("{}[]", item.java_name()),
            JTy::List(item) => format!("List<{}>", item.boxed_name()),
            JTy::Map(key, value, kind) => {
                let word = match kind {
                    MapKind::Hash => "HashMap",
                    MapKind::Linked => "LinkedHashMap",
                    MapKind::Tree => "TreeMap",
                };
                format!("{word}<{}, {}>", key.boxed_name(), value.boxed_name())
            }
            JTy::Set(item, kind) => {
                let word = match kind {
                    MapKind::Hash => "HashSet",
                    MapKind::Linked => "LinkedHashSet",
                    MapKind::Tree => "TreeSet",
                };
                format!("{word}<{}>", item.boxed_name())
            }
            JTy::Entry(key, value) => format!("Map.Entry<{}, {}>", key.boxed_name(), value.boxed_name()),
            JTy::Builder => "StringBuilder".into(),
            JTy::Class(name) => name.clone(),
        }
    }

    fn boxed_name(&self) -> String {
        match self {
            JTy::Int => "Integer".into(),
            JTy::Char => "Character".into(),
            JTy::Bool => "Boolean".into(),
            JTy::Long => "Long".into(),
            JTy::Double => "Double".into(),
            other => other.java_name(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: E,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum E {
    Int { text: String, value: u64, long: bool },
    Float { text: String, single: bool },
    Char(u32),
    /// A text, and whether it was a text block over several lines: one
    /// text over several lines in Zeno (119).
    Str(String, bool),
    Bool(bool),
    Null,
    Name(String),
    This,
    /// `a.b`: a field, or a name inside a class (`Math.PI`).
    Field(Box<Expr>, String),
    /// `name(args)` or `target.name(args)`.
    Call(Option<Box<Expr>>, String, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    /// `new Name(args)`: a class of the file, or a list, a map, a builder.
    New(JTy, Vec<Expr>),
    /// `Integer::sum`: a method of a class by name, which the converter
    /// takes only where it knows what it is given to (154.2).
    MethodRef(String, String),
    /// `new int[n]` and `new int[n][m]`: the type of an item, the sizes
    /// given, and how many `[]` follow them.
    NewArray(JTy, Vec<Expr>, usize),
    /// `{1, 2, 3}` and `new int[] {1, 2, 3}`: the type of the array if it
    /// was said.
    ArrayLit(Option<JTy>, Vec<Expr>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `a = b` and `a += b`: the operator without its `=`, or `=` itself.
    Assign(&'static str, Box<Expr>, Box<Expr>),
    Pre(bool, Box<Expr>),
    Post(bool, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Cast(JTy, Box<Expr>),
    /// `switch (v) { case a, b -> x; default -> y; }` where a value is
    /// written: the value, each case's labels and value, and `default`'s.
    Switch(Box<Expr>, Vec<(Vec<Expr>, Expr)>, Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Var {
    pub name: String,
    pub ty: JTy,
    pub init: Option<Expr>,
    pub constant: bool,
    pub line: usize,
    /// Declared with the type of an object that holds a number
    /// (`Integer`), which `==` compares by where it is.
    pub boxed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: S,
    pub line: usize,
}

/// The labels of one group of a `switch`, and its statements. No labels
/// is `default`.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub labels: Vec<Expr>,
    pub default: bool,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum S {
    Decl(Vec<Var>),
    Expr(Expr),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    Do(Box<Stmt>, Expr),
    For(Vec<Stmt>, Option<Expr>, Vec<Expr>, Box<Stmt>),
    /// `for (T name : values)`.
    ForEach(JTy, String, Expr, Box<Stmt>),
    /// The value, the groups, and whether they are written with `->`.
    Switch(Expr, Vec<Group>, bool),
    Break,
    Continue,
    Return(Option<Expr>),
    Block(Vec<Stmt>),
    /// `try { } catch (A | B e) { }`: the body, and for each `catch` the
    /// kinds it names, its variable and its body (153.1).
    Try(Vec<Stmt>, Vec<Catch>),
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Catch {
    pub kinds: Vec<String>,
    pub name: String,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: JTy,
    pub boxed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Method {
    pub name: String,
    pub ret: JTy,
    pub params: Vec<Param>,
    pub body: Vec<Stmt>,
    pub is_static: bool,
    pub line: usize,
    pub end_line: usize,
}

/// A class of the file that may be a class of Zeno: fields, a
/// constructor at most, and methods of its objects.
#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub name: String,
    pub fields: Vec<Var>,
    /// The constructor's parameters and body.
    pub ctor: Option<(Vec<Param>, Vec<Stmt>, usize)>,
    pub methods: Vec<Method>,
    pub line: usize,
    /// `implements Comparable<Version>`: a class of Zeno that is
    /// `Ordered`, whose `compareTo` is written `compare` (127).
    pub ordered: bool,
    /// An `interface` of the file: methods with no bodies (151.1).
    pub interface: bool,
    /// The interfaces of the file the class implements (151.2).
    pub implements: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Package,
    /// `import java.util.List;`, as written.
    Import(String),
    /// Fields of the class that has `main`: variables of the program.
    Fields(Vec<Var>),
    /// A method of the class that has `main`: a function.
    Method(Method),
    Class(Class),
}

// ------------------------------------------------------------------ Parser

pub struct Parser<'a> {
    toks: &'a [Tok],
    at: usize,
    last_line: usize,
}

const MODIFIERS: &[&str] = &["public", "private", "protected", "static", "final", "abstract", "native", "synchronized", "transient", "volatile", "strictfp", "default", "sealed"];

/// What Java has that the converter does not read, and how the reason
/// reads.
fn not_read(word: &str) -> Option<&'static str> {
    Some(match word {
        "try" | "catch" | "finally" => "`try`, which this converter keeps as Java",
        "throw" => "`throw`, which this converter keeps as Java",
        "instanceof" => "`instanceof`",
        "super" => "`super`, of a class that extends another",
        "synchronized" => "`synchronized`",
        "assert" => "`assert`, which Java checks only when it is asked to",
        "yield" => "a `switch` that gives a value",
        "goto" | "const" => "a word Java keeps and does not use",
        _ => return None,
    })
}

impl<'a> Parser<'a> {
    pub fn new(toks: &'a [Tok]) -> Parser<'a> {
        let last_line = toks.last().map(|tok| tok.line).unwrap_or(0);
        Parser { toks, at: 0, last_line }
    }

    fn peek(&self) -> Option<&T> {
        self.toks.get(self.at).map(|tok| &tok.kind)
    }

    fn peek_at(&self, ahead: usize) -> Option<&T> {
        self.toks.get(self.at + ahead).map(|tok| &tok.kind)
    }

    fn line(&self) -> usize {
        self.toks.get(self.at).map(|tok| tok.line).unwrap_or(self.last_line)
    }

    fn is(&self, punct: &str) -> bool {
        matches!(self.peek(), Some(T::Punct(found)) if *found == punct)
    }

    fn is_word(&self, word: &str) -> bool {
        matches!(self.peek(), Some(T::Name(found)) if found == word)
    }

    fn eat(&mut self, punct: &str) -> bool {
        if self.is(punct) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn eat_word(&mut self, word: &str) -> bool {
        if self.is_word(word) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, punct: &str) -> Kept<()> {
        if self.eat(punct) {
            Ok(())
        } else {
            let found = self.peek().map(describe).unwrap_or_else(|| "the end of the piece".to_string());
            keep(self.line(), format!("`{punct}` was expected, and {found} is there"))
        }
    }

    fn name(&mut self) -> Kept<String> {
        match self.peek() {
            Some(T::Name(name)) => {
                if let Some(why) = not_read(name) {
                    return keep(self.line(), why);
                }
                let name = name.clone();
                self.at += 1;
                Ok(name)
            }
            other => {
                let found = other.map(describe).unwrap_or_else(|| "the end of the piece".to_string());
                keep(self.line(), format!("a name was expected, and {found} is there"))
            }
        }
    }

    /// Whether the tokens at `at` are `>` and the ones in `rest`, with
    /// nothing between them: `>>`, `>=`.
    fn joined(&self, rest: &[&'static str]) -> bool {
        let mut at = self.at;
        if !matches!(self.toks.get(at).map(|tok| &tok.kind), Some(T::Punct(">"))) {
            return false;
        }
        for punct in rest {
            let (Some(this), Some(next)) = (self.toks.get(at), self.toks.get(at + 1)) else { return false };
            if next.kind != T::Punct(punct) || next.start != this.end {
                return false;
            }
            at += 1;
        }
        true
    }

    pub fn done(&self) -> bool {
        self.at >= self.toks.len()
    }

    /// The modifiers and annotations in front of a declaration.
    fn modifiers(&mut self) -> Kept<Vec<String>> {
        let mut found = Vec::new();
        loop {
            if self.is("@") {
                if matches!(self.peek_at(1), Some(T::Name(word)) if word == "interface") {
                    return keep(self.line(), "a type of annotation (`@interface`)");
                }
                self.at += 1;
                self.name()?;
                while self.eat(".") {
                    self.name()?;
                }
                if self.is("(") {
                    self.skip_brackets()?;
                }
                continue;
            }
            match self.peek() {
                Some(T::Name(word)) if MODIFIERS.contains(&word.as_str()) || word == "non" => {
                    if word == "non" {
                        return keep(self.line(), "`non-sealed`");
                    }
                    found.push(word.clone());
                    self.at += 1;
                }
                _ => return Ok(found),
            }
        }
    }

    /// From a `(` to its `)`.
    fn skip_brackets(&mut self) -> Kept<()> {
        let mut depth = 0;
        loop {
            match self.peek() {
                Some(T::Punct("(")) => depth += 1,
                Some(T::Punct(")")) => {
                    depth -= 1;
                    if depth == 0 {
                        self.at += 1;
                        return Ok(());
                    }
                }
                None => return keep(self.last_line, "a `(` that is never closed"),
                _ => {}
            }
            self.at += 1;
        }
    }

    // --------------------------------------------------------------- Types

    /// Whether a type begins here: a type's word, or a name followed by
    /// a name (`Point p`), `<` or `[]`.
    fn starts_type(&self) -> bool {
        match self.peek() {
            Some(T::Name(word)) => {
                if matches!(word.as_str(), "int" | "long" | "short" | "byte" | "char" | "boolean" | "double" | "float" | "var") {
                    return !matches!(self.peek_at(1), Some(T::Punct("(") | T::Punct(".")));
                }
                if not_read(word).is_some() || matches!(word.as_str(), "return" | "new" | "this" | "true" | "false" | "null") {
                    return false;
                }
                // `Map.Entry<K, V> e`, `java.util.List<T> l`.
                let mut ahead = 1;
                while matches!(self.peek_at(ahead), Some(T::Punct("."))) && matches!(self.peek_at(ahead + 1), Some(T::Name(_))) {
                    ahead += 2;
                }
                match self.peek_at(ahead) {
                    Some(T::Name(_)) => true,
                    Some(T::Punct("[")) => matches!(self.peek_at(ahead + 1), Some(T::Punct("]"))),
                    Some(T::Punct("<")) => self.generic_then_name(ahead),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Whether `<` at `ahead` opens a list of types that a name follows:
    /// `List<Integer> xs`, and not `a < b`.
    fn generic_then_name(&self, ahead: usize) -> bool {
        let mut depth = 0;
        let mut at = ahead;
        loop {
            match self.peek_at(at) {
                Some(T::Punct("<")) => depth += 1,
                Some(T::Punct(">")) => {
                    depth -= 1;
                    if depth == 0 {
                        let mut next = at + 1;
                        while matches!(self.peek_at(next), Some(T::Punct("["))) && matches!(self.peek_at(next + 1), Some(T::Punct("]"))) {
                            next += 2;
                        }
                        return matches!(self.peek_at(next), Some(T::Name(_)));
                    }
                }
                Some(T::Name(_)) | Some(T::Punct(",")) | Some(T::Punct(".")) | Some(T::Punct("?")) | Some(T::Punct("[")) | Some(T::Punct("]")) => {}
                _ => return false,
            }
            at += 1;
        }
    }

    /// A type: `int`, `String`, `int[]`, `List<Integer>`, `Map<String, Integer>`.
    /// `boxed` is set when the type was a class that holds a number.
    pub fn ty(&mut self) -> Kept<(JTy, bool)> {
        let line = self.line();
        let mut name = self.name()?;
        while self.is(".") && matches!(self.peek_at(1), Some(T::Name(_))) {
            self.at += 1;
            name = format!("{name}.{}", self.name()?);
        }
        let mut args = Vec::new();
        if self.eat("<") {
            if !self.is(">") {
                loop {
                    if self.is("?") {
                        return keep(line, "a type with `?` in it");
                    }
                    let (arg, _) = self.ty()?;
                    args.push(arg);
                    if !self.eat(",") {
                        break;
                    }
                }
            }
            self.expect(">")?;
        }
        let short = name.rsplit('.').next().unwrap_or(&name).to_string();
        let (base, boxed) = match (short.as_str(), args.as_slice()) {
            ("int", []) => (JTy::Int, false),
            ("long", []) => (JTy::Long, false),
            ("short", []) => (JTy::Short, false),
            ("byte", []) => (JTy::Byte, false),
            ("char", []) => (JTy::Char, false),
            ("boolean", []) => (JTy::Bool, false),
            ("double", []) => (JTy::Double, false),
            ("float", []) => (JTy::Float, false),
            ("void", []) => (JTy::Void, false),
            ("Integer", []) => (JTy::Int, true),
            ("Long", []) => (JTy::Long, true),
            ("Short", []) => (JTy::Short, true),
            ("Byte", []) => (JTy::Byte, true),
            ("Character", []) => (JTy::Char, true),
            ("Boolean", []) => (JTy::Bool, true),
            ("Double", []) => (JTy::Double, true),
            ("Float", []) => (JTy::Float, true),
            ("String", []) => (JTy::Str, false),
            ("StringBuilder", []) => (JTy::Builder, false),
            ("List" | "ArrayList", [item]) => (JTy::List(Box::new(item.clone())), false),
            ("List" | "ArrayList", []) => (JTy::List(Box::new(JTy::Void)), false),
            ("HashMap" | "Map", [key, value]) => (JTy::Map(Box::new(key.clone()), Box::new(value.clone()), MapKind::Hash), false),
            ("LinkedHashMap", [key, value]) => (JTy::Map(Box::new(key.clone()), Box::new(value.clone()), MapKind::Linked), false),
            ("TreeMap", [key, value]) => (JTy::Map(Box::new(key.clone()), Box::new(value.clone()), MapKind::Tree), false),
            ("HashMap" | "Map" | "LinkedHashMap" | "TreeMap", []) => (JTy::Map(Box::new(JTy::Void), Box::new(JTy::Void), map_kind(&short)), false),
            ("HashSet" | "Set" | "LinkedHashSet" | "TreeSet", [item]) => (JTy::Set(Box::new(item.clone()), map_kind(&short)), false),
            ("Entry", [key, value]) if name == "Map.Entry" || name == "Entry" => (JTy::Entry(Box::new(key.clone()), Box::new(value.clone())), false),
            ("HashSet" | "Set" | "LinkedHashSet" | "TreeSet", []) => (JTy::Set(Box::new(JTy::Void), map_kind(&short)), false),
            ("Object", _) => return keep(line, "a value of type `Object`, which may be anything"),
            (_, []) if short.starts_with(|c: char| c.is_ascii_uppercase()) && !is_library_type(&short) => (JTy::Class(short.clone()), false),
            _ => return keep(line, format!("the type `{name}`{}", if args.is_empty() { String::new() } else { "<...>".to_string() })),
        };
        let mut ty = base;
        while self.is("[") && matches!(self.peek_at(1), Some(T::Punct("]"))) {
            self.at += 2;
            ty = JTy::Array(Box::new(ty));
        }
        Ok((ty, boxed))
    }

    // -------------------------------------------------------- Declarations

    /// A member of the class that has `main`: a field, a method, or a
    /// class inside it.
    pub fn member(&mut self) -> Kept<Item> {
        let start = self.at;
        let line = self.line();
        let modifiers = self.modifiers()?;
        if self.is_word("class") || self.is_word("interface") || self.is_word("enum") || self.is_word("record") {
            self.at = start;
            return Ok(Item::Class(self.class()?));
        }
        if self.is("{") {
            return keep(line, "a block of code in a class, which Java runs when the class is first used");
        }
        let is_static = modifiers.iter().any(|word| word == "static");
        if self.is("<") {
            return keep(line, "a method with types of its own (`<T>`)");
        }
        // A constructor: the class's name, then `(`.
        if matches!(self.peek(), Some(T::Name(_))) && matches!(self.peek_at(1), Some(T::Punct("("))) {
            return keep(line, "a constructor of the class that has `main`, whose objects the converter does not make");
        }
        let (ty, boxed) = self.ty()?;
        let name = self.name()?;
        if self.is("(") {
            if !is_static {
                return keep(line, "a method of the objects of the class that has `main`");
            }
            let method = self.method_rest(name, ty, true, line)?;
            return Ok(Item::Method(method));
        }
        if !is_static {
            return keep(line, "a field of the objects of the class that has `main`");
        }
        let vars = self.vars_rest(ty, boxed, name, modifiers.iter().any(|word| word == "final"), line)?;
        self.expect(";")?;
        if !self.done() {
            return keep(self.line(), "more after the end of the declaration");
        }
        Ok(Item::Fields(vars))
    }

    /// The rest of a method, from its `(`.
    fn method_rest(&mut self, name: String, ret: JTy, is_static: bool, line: usize) -> Kept<Method> {
        let params = self.params()?;
        if self.eat_word("throws") {
            self.name()?;
            while self.eat(".") || self.eat(",") {
                self.name()?;
            }
        }
        if self.is(";") {
            return keep(line, "a method without a body");
        }
        let body = self.block()?;
        let end_line = self.toks.get(self.at.saturating_sub(1)).map(|tok| tok.line).unwrap_or(line);
        if !self.done() {
            return keep(self.line(), "more after the end of the method");
        }
        Ok(Method { name, ret, params, body, is_static, line, end_line })
    }

    fn params(&mut self) -> Kept<Vec<Param>> {
        self.expect("(")?;
        let mut params = Vec::new();
        if self.eat(")") {
            return Ok(params);
        }
        loop {
            self.modifiers()?;
            let (ty, boxed) = self.ty()?;
            if self.is("...") {
                return keep(self.line(), "a parameter that takes any number of values (`...`)");
            }
            let name = self.name()?;
            if self.is("[") {
                return keep(self.line(), "`[]` after the name of a parameter");
            }
            params.push(Param { name, ty, boxed });
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        Ok(params)
    }

    /// The variables of one declaration, after its type and first name.
    fn vars_rest(&mut self, ty: JTy, boxed: bool, first: String, constant: bool, line: usize) -> Kept<Vec<Var>> {
        let mut vars = Vec::new();
        let mut name = first;
        loop {
            if self.is("[") {
                return keep(self.line(), "`[]` after the name of a variable, where Java also takes it after the type");
            }
            let init = if self.eat("=") { Some(self.initializer()?) } else { None };
            vars.push(Var { name, ty: ty.clone(), init, constant, line, boxed });
            if !self.eat(",") {
                break;
            }
            name = self.name()?;
        }
        Ok(vars)
    }

    fn initializer(&mut self) -> Kept<Expr> {
        if self.is("{") {
            return self.array_literal(None);
        }
        self.expression()
    }

    fn array_literal(&mut self, ty: Option<JTy>) -> Kept<Expr> {
        let line = self.line();
        self.expect("{")?;
        let mut items = Vec::new();
        while !self.is("}") {
            items.push(self.initializer()?);
            if !self.eat(",") {
                break;
            }
        }
        self.expect("}")?;
        Ok(Expr { kind: E::ArrayLit(ty, items), line })
    }

    /// A class, an interface, an enum or a record. Only a class of
    /// fields, one constructor and methods of its objects is read.
    pub fn class(&mut self) -> Kept<Class> {
        let line = self.line();
        let modifiers = self.modifiers()?;
        if modifiers.iter().any(|word| word == "abstract") {
            return keep(line, "an `abstract` class");
        }
        if self.eat_word("interface") {
            return self.interface(line);
        }
        for word in ["enum", "record"] {
            if self.is_word(word) {
                return keep(line, format!("{} `{word}`, which this converter keeps as Java", if word == "record" { "a" } else { "an" }));
            }
        }
        if !self.eat_word("class") {
            return keep(line, "a declaration the converter does not read");
        }
        let name = self.name()?;
        if self.is("<") {
            return keep(line, format!("the class `{name}` has types of its own (`<T>`)"));
        }
        // `implements Comparable<Version>` of the class itself: what
        // `Ordered` says in Zeno (127.1); and interfaces by name, which
        // must be the file's own (151.2).
        let mut ordered = false;
        let mut implements = Vec::new();
        if self.eat_word("implements") {
            loop {
                if matches!(self.peek(), Some(T::Name(word)) if word == "Comparable")
                    && matches!(self.peek_at(1), Some(T::Punct("<")))
                    && matches!(self.peek_at(2), Some(T::Name(of)) if *of == name)
                    && matches!(self.peek_at(3), Some(T::Punct(">")))
                {
                    self.at += 4;
                    ordered = true;
                } else {
                    let interface = self.name()?;
                    if self.is("<") || self.is(".") {
                        return keep(line, format!("the class `{name}` implements an interface with types of its own (`{interface}<...>`)"));
                    }
                    implements.push(interface);
                }
                if !self.eat(",") {
                    break;
                }
            }
        }
        if self.is_word("extends") || self.is_word("implements") || self.is_word("permits") {
            return keep(line, format!("the class `{name}` extends a class or implements an interface"));
        }
        self.expect("{")?;
        let mut fields = Vec::new();
        let mut ctor = None;
        let mut methods = Vec::new();
        while !self.is("}") {
            if self.done() {
                return keep(self.last_line, "a class that is never closed");
            }
            let member_line = self.line();
            let modifiers = self.modifiers()?;
            if modifiers.iter().any(|word| word == "static") {
                return keep(member_line, format!("a `static` member of the class `{name}`"));
            }
            if self.is_word("class") || self.is_word("interface") || self.is_word("enum") || self.is_word("record") || self.is("{") {
                return keep(member_line, format!("a class or a block inside the class `{name}`"));
            }
            if self.is("<") {
                return keep(member_line, "a method with types of its own (`<T>`)");
            }
            if self.is_word(&name) && matches!(self.peek_at(1), Some(T::Punct("("))) {
                if ctor.is_some() {
                    return keep(member_line, format!("the class `{name}` has more than one constructor"));
                }
                self.at += 1;
                let params = self.params()?;
                if self.eat_word("throws") {
                    return keep(member_line, "a constructor that says what it throws");
                }
                let body = self.block()?;
                ctor = Some((params, body, member_line));
                continue;
            }
            let (ty, boxed) = self.ty()?;
            let member = self.name()?;
            if self.is("(") {
                let params = self.params()?;
                if self.eat_word("throws") {
                    return keep(member_line, "a method that says what it throws");
                }
                if self.is(";") {
                    return keep(member_line, "a method without a body");
                }
                let body = self.block()?;
                let end_line = self.toks.get(self.at.saturating_sub(1)).map(|tok| tok.line).unwrap_or(member_line);
                if methods.iter().any(|method: &Method| method.name == member) {
                    return keep(member_line, format!("two methods named `{member}`, which Zeno does not have"));
                }
                methods.push(Method { name: member, ret: ty, params, body, is_static: false, line: member_line, end_line });
                continue;
            }
            let vars = self.vars_rest(ty, boxed, member, modifiers.iter().any(|word| word == "final"), member_line)?;
            self.expect(";")?;
            fields.extend(vars);
        }
        self.expect("}")?;
        if !self.done() {
            return keep(self.line(), "more after the end of the class");
        }
        if ordered {
            // `int compareTo(Version other)`, and no `compare` beside it.
            let Some(method) = methods.iter_mut().find(|method| method.name == "compareTo") else {
                return keep(line, format!("the class `{name}` is `Comparable` with no `compareTo`"));
            };
            if method.ret != JTy::Int || !matches!(method.params.as_slice(), [param] if param.ty == JTy::Class(name.clone())) {
                return keep(method.line, format!("`compareTo` of `{name}` does not take a `{name}` and give an `int`, as Zeno's `compare` does"));
            }
            method.name = "compare".to_string();
            if methods.iter().filter(|method| method.name == "compare").count() > 1 {
                return keep(line, format!("the class `{name}` has a method `compare` of its own, which its `compareTo` would be written as"));
            }
        }
        Ok(Class { name, fields, ctor, methods, line, ordered, interface: false, implements })
    }

    /// `interface Shape { double area(); }`: methods with no bodies, and
    /// nothing else (151.1).
    fn interface(&mut self, line: usize) -> Kept<Class> {
        let name = self.name()?;
        if self.is("<") {
            return keep(line, format!("the interface `{name}` has types of its own (`<T>`)"));
        }
        if self.is_word("extends") {
            return keep(line, format!("the interface `{name}` extends another"));
        }
        self.expect("{")?;
        let mut methods = Vec::new();
        while !self.is("}") {
            if self.done() {
                return keep(self.last_line, "an interface that is never closed");
            }
            let member_line = self.line();
            let modifiers = self.modifiers()?;
            if modifiers.iter().any(|word| word == "static" || word == "default" || word == "private") {
                return keep(member_line, format!("a `static`, `default` or `private` member of the interface `{name}`"));
            }
            if self.is("<") {
                return keep(member_line, "a method with types of its own (`<T>`)");
            }
            let (ty, _) = self.ty()?;
            let member = self.name()?;
            if !self.is("(") {
                return keep(member_line, format!("a constant in the interface `{name}`"));
            }
            let params = self.params()?;
            if self.eat_word("throws") {
                return keep(member_line, "a method that says what it throws");
            }
            if !self.eat(";") {
                return keep(member_line, format!("a method with a body in the interface `{name}`"));
            }
            if methods.iter().any(|method: &Method| method.name == member) {
                return keep(member_line, format!("two methods named `{member}`, which Zeno does not have"));
            }
            methods.push(Method { name: member, ret: ty, params, body: Vec::new(), is_static: false, line: member_line, end_line: member_line });
        }
        self.expect("}")?;
        if !self.done() {
            return keep(self.line(), "more after the end of the interface");
        }
        Ok(Class { name, fields: Vec::new(), ctor: None, methods, line, ordered: false, interface: true, implements: Vec::new() })
    }

    // ---------------------------------------------------------- Statements

    fn block(&mut self) -> Kept<Vec<Stmt>> {
        self.expect("{")?;
        let mut body = Vec::new();
        while !self.is("}") {
            if self.done() {
                return keep(self.last_line, "a block that is never closed");
            }
            body.push(self.statement()?);
        }
        self.expect("}")?;
        Ok(body)
    }

    fn statement(&mut self) -> Kept<Stmt> {
        let line = self.line();
        let kind = match self.peek() {
            Some(T::Punct("{")) => S::Block(self.block()?),
            Some(T::Punct(";")) => {
                self.at += 1;
                S::Empty
            }
            Some(T::Name(word)) => match word.as_str() {
                "if" => {
                    self.at += 1;
                    self.expect("(")?;
                    let test = self.expression()?;
                    self.expect(")")?;
                    let then = self.statement()?;
                    let other = if self.eat_word("else") { Some(Box::new(self.statement()?)) } else { None };
                    S::If(test, Box::new(then), other)
                }
                "while" => {
                    self.at += 1;
                    self.expect("(")?;
                    let test = self.expression()?;
                    self.expect(")")?;
                    S::While(test, Box::new(self.statement()?))
                }
                "do" => {
                    self.at += 1;
                    let body = self.statement()?;
                    if !self.eat_word("while") {
                        return keep(self.line(), "`do` without its `while`");
                    }
                    self.expect("(")?;
                    let test = self.expression()?;
                    self.expect(")")?;
                    self.expect(";")?;
                    S::Do(Box::new(body), test)
                }
                "for" => self.for_statement()?,
                "switch" => self.switch()?,
                "break" => {
                    self.at += 1;
                    if matches!(self.peek(), Some(T::Name(_))) {
                        return keep(line, "a `break` to a label");
                    }
                    self.expect(";")?;
                    S::Break
                }
                "continue" => {
                    self.at += 1;
                    if matches!(self.peek(), Some(T::Name(_))) {
                        return keep(line, "a `continue` to a label");
                    }
                    self.expect(";")?;
                    S::Continue
                }
                "try" => {
                    self.at += 1;
                    if self.is("(") {
                        return keep(line, "a `try` with resources, which this converter keeps as Java");
                    }
                    let body = self.block()?;
                    let mut catches = Vec::new();
                    while self.is_word("catch") {
                        let catch_line = self.line();
                        self.at += 1;
                        self.expect("(")?;
                        let _ = self.modifiers()?;
                        let mut kinds = Vec::new();
                        loop {
                            let mut kind = self.name()?;
                            while self.eat(".") {
                                kind = self.name()?;
                            }
                            kinds.push(kind);
                            if !self.eat("|") {
                                break;
                            }
                        }
                        let name = self.name()?;
                        self.expect(")")?;
                        let body = self.block()?;
                        catches.push(Catch { kinds, name, body, line: catch_line });
                    }
                    if self.is_word("finally") {
                        return keep(self.line(), "`finally`, which this converter keeps as Java");
                    }
                    if catches.is_empty() {
                        return keep(line, "a `try` with no `catch`");
                    }
                    S::Try(body, catches)
                }
                "return" => {
                    self.at += 1;
                    let value = if self.is(";") { None } else { Some(self.expression()?) };
                    self.expect(";")?;
                    S::Return(value)
                }
                "class" | "interface" | "enum" => return keep(line, "a class declared inside a method"),
                // `record` is a word of Java only in front of a name.
                "record" if matches!(self.peek_at(1), Some(T::Name(_))) => return keep(line, "a class declared inside a method"),
                _ if matches!(self.peek_at(1), Some(T::Punct(":"))) => return keep(line, "a label"),
                "final" => {
                    self.at += 1;
                    self.declaration(true)?
                }
                _ if self.starts_type() => self.declaration(false)?,
                _ => {
                    let expr = self.expression()?;
                    self.expect(";")?;
                    S::Expr(expr)
                }
            },
            _ => {
                let expr = self.expression()?;
                self.expect(";")?;
                S::Expr(expr)
            }
        };
        Ok(Stmt { kind, line })
    }

    fn declaration(&mut self, constant: bool) -> Kept<S> {
        let line = self.line();
        let (ty, boxed, inferred) = if self.is_word("var") && matches!(self.peek_at(1), Some(T::Name(_))) {
            self.at += 1;
            (JTy::Void, false, true)
        } else {
            let (ty, boxed) = self.ty()?;
            (ty, boxed, false)
        };
        let name = self.name()?;
        let mut vars = self.vars_rest(ty, boxed, name, constant, line)?;
        if inferred {
            if vars.len() != 1 || vars[0].init.is_none() {
                return keep(line, "`var` without a value");
            }
            vars[0].ty = JTy::Void;
        }
        self.expect(";")?;
        Ok(S::Decl(vars))
    }

    fn for_statement(&mut self) -> Kept<S> {
        let line = self.line();
        self.at += 1;
        self.expect("(")?;
        // `for (T name : values)`.
        let mark = self.at;
        if self.eat_word("final") || self.starts_type() || self.is_word("var") {
            let (ty, ok) = if self.is_word("var") && matches!(self.peek_at(1), Some(T::Name(_))) && matches!(self.peek_at(2), Some(T::Punct(":"))) {
                self.at += 1;
                (JTy::Void, true)
            } else if self.starts_type() {
                (self.ty()?.0, true)
            } else {
                (JTy::Void, false)
            };
            if ok && matches!(self.peek(), Some(T::Name(_))) && matches!(self.peek_at(1), Some(T::Punct(":"))) {
                let name = self.name()?;
                self.expect(":")?;
                let values = self.expression()?;
                self.expect(")")?;
                let body = self.statement()?;
                return Ok(S::ForEach(ty, name, values, Box::new(body)));
            }
            self.at = mark;
        }
        let mut init = Vec::new();
        if !self.is(";") {
            if self.is_word("final") || self.starts_type() || self.is_word("var") {
                let constant = self.eat_word("final");
                let decl = self.declaration(constant)?;
                init.push(Stmt { kind: decl, line });
            } else {
                loop {
                    let expr = self.expression()?;
                    init.push(Stmt { kind: S::Expr(expr), line });
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(";")?;
            }
        } else {
            self.expect(";")?;
        }
        let test = if self.is(";") { None } else { Some(self.expression()?) };
        self.expect(";")?;
        let mut steps = Vec::new();
        if !self.is(")") {
            loop {
                steps.push(self.expression()?);
                if !self.eat(",") {
                    break;
                }
            }
        }
        self.expect(")")?;
        let body = self.statement()?;
        Ok(S::For(init, test, steps, Box::new(body)))
    }

    fn switch(&mut self) -> Kept<S> {
        self.at += 1;
        self.expect("(")?;
        let value = self.expression()?;
        self.expect(")")?;
        self.expect("{")?;
        let mut groups: Vec<Group> = Vec::new();
        let mut arrow = None;
        while !self.is("}") {
            if self.done() {
                return keep(self.last_line, "a `switch` that is never closed");
            }
            let line = self.line();
            if self.is_word("case") || self.is_word("default") {
                let mut labels = Vec::new();
                let mut default = false;
                if self.eat_word("default") {
                    default = true;
                } else {
                    self.at += 1;
                    loop {
                        if matches!(self.peek(), Some(T::Name(_))) && matches!(self.peek_at(1), Some(T::Name(_)) | Some(T::Punct("("))) {
                            return keep(line, "a `case` that matches a pattern");
                        }
                        labels.push(self.conditional()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                }
                let is_arrow = if self.eat("->") {
                    true
                } else {
                    self.expect(":")?;
                    false
                };
                if arrow.is_some_and(|before| before != is_arrow) {
                    return keep(line, "a `switch` with both `:` and `->`");
                }
                arrow = Some(is_arrow);
                if is_arrow {
                    let body = if self.is("{") {
                        self.block()?
                    } else if self.is_word("throw") {
                        return keep(self.line(), "`throw`, which this converter keeps as Java");
                    } else {
                        let expr = self.expression()?;
                        self.expect(";")?;
                        vec![Stmt { kind: S::Expr(expr), line }]
                    };
                    groups.push(Group { labels, default, body, line });
                    continue;
                }
                // Labels in a row share the statements under them.
                match groups.last_mut() {
                    Some(group) if group.body.is_empty() && !group.default && !default => group.labels.extend(labels),
                    Some(group) if group.body.is_empty() => {
                        group.labels.extend(labels);
                        group.default |= default;
                    }
                    _ => groups.push(Group { labels, default, body: Vec::new(), line }),
                }
                continue;
            }
            if arrow != Some(false) {
                return keep(line, "a statement in a `switch` before its first `case`");
            }
            let stmt = self.statement()?;
            groups.last_mut().expect("a group").body.push(stmt);
        }
        self.expect("}")?;
        Ok(S::Switch(value, groups, arrow == Some(true)))
    }

    /// `switch (v) { case a, b -> x; ... default -> y; }` where a value is
    /// written (decision 111): arrows with one value each, and a
    /// `default`. A block, `yield` or `throw` keeps it.
    fn switch_value(&mut self, line: usize) -> Kept<Expr> {
        self.expect("(")?;
        let value = self.expression()?;
        self.expect(")")?;
        self.expect("{")?;
        let mut cases = Vec::new();
        let mut default = None;
        while !self.is("}") {
            if self.done() {
                return keep(self.last_line, "a `switch` that is never closed");
            }
            let at = self.line();
            let mut labels = Vec::new();
            if self.eat_word("default") {
                if default.is_some() {
                    return keep(at, "a `switch` with two `default`s");
                }
            } else if self.eat_word("case") {
                loop {
                    if matches!(self.peek(), Some(T::Name(_))) && matches!(self.peek_at(1), Some(T::Name(_)) | Some(T::Punct("("))) {
                        return keep(at, "a `case` that matches a pattern");
                    }
                    labels.push(self.conditional()?);
                    if !self.eat(",") {
                        break;
                    }
                }
            } else {
                return keep(at, "a `switch` that gives a value with something other than `case` and `default` in it");
            }
            if !self.eat("->") {
                return keep(at, "a `switch` that gives a value with `:`, which `yield`s it");
            }
            if self.is("{") || self.is_word("throw") {
                return keep(at, "a `case` of a `switch` that gives a value with more than one value");
            }
            let given = self.expression()?;
            self.expect(";")?;
            match labels.is_empty() {
                true => default = Some(given),
                false => cases.push((labels, given)),
            }
        }
        self.expect("}")?;
        let Some(default) = default else { return keep(line, "a `switch` that gives a value with no `default`") };
        if cases.is_empty() {
            return keep(line, "a `switch` with only `default`");
        }
        Ok(Expr { kind: E::Switch(Box::new(value), cases, Box::new(default)), line })
    }

    // --------------------------------------------------------- Expressions

    pub fn expression(&mut self) -> Kept<Expr> {
        let line = self.line();
        let target = self.conditional()?;
        let op = if self.joined(&[">", ">", "="]) {
            self.at += 4;
            return keep(line, "`>>>=`");
        } else if self.joined(&[">", "="]) {
            self.at += 3;
            Some(">>")
        } else {
            match self.peek() {
                Some(T::Punct(op @ ("=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<="))) => {
                    let op: &'static str = op;
                    self.at += 1;
                    Some(if op == "=" { "=" } else { &op[..op.len() - 1] })
                }
                _ => None,
            }
        };
        let Some(op) = op else { return Ok(target) };
        if !matches!(target.kind, E::Name(_) | E::Field(..) | E::Index(..)) {
            return keep(line, "a value given a value");
        }
        let value = if self.is("{") { return keep(line, "`{ }` given to a variable after it is declared") } else { self.expression()? };
        Ok(Expr { kind: E::Assign(op, Box::new(target), Box::new(value)), line })
    }

    fn conditional(&mut self) -> Kept<Expr> {
        let line = self.line();
        if self.lambda_ahead() {
            return keep(line, "a lambda (`->`), a function written where it is used");
        }
        let test = self.binary(0)?;
        if self.eat("?") {
            let yes = self.expression()?;
            self.expect(":")?;
            let no = self.conditional()?;
            return Ok(Expr { kind: E::Cond(Box::new(test), Box::new(yes), Box::new(no)), line });
        }
        Ok(test)
    }

    /// `x -> ...` and `(a, b) -> ...`.
    fn lambda_ahead(&self) -> bool {
        if matches!(self.peek(), Some(T::Name(_))) && matches!(self.peek_at(1), Some(T::Punct("->"))) {
            return true;
        }
        if !self.is("(") {
            return false;
        }
        let mut depth = 0;
        let mut at = 0;
        loop {
            match self.peek_at(at) {
                Some(T::Punct("(")) => depth += 1,
                Some(T::Punct(")")) => {
                    depth -= 1;
                    if depth == 0 {
                        return matches!(self.peek_at(at + 1), Some(T::Punct("->")));
                    }
                }
                None => return false,
                _ => {}
            }
            at += 1;
        }
    }

    /// The operators of two sides, loosest first, as Java ranks them.
    fn binary(&mut self, level: usize) -> Kept<Expr> {
        const LEVELS: &[&[&str]] = &[&["||"], &["&&"], &["|"], &["^"], &["&"], &["==", "!="], &["<", ">", "<=", ">="], &["<<", ">>", ">>>"], &["+", "-"], &["*", "/", "%"]];
        if level == LEVELS.len() {
            return self.unary();
        }
        let line = self.line();
        let mut left = self.binary(level + 1)?;
        loop {
            if level == 6 && self.is_word("instanceof") {
                return keep(self.line(), "`instanceof`");
            }
            let op: &'static str = if level == 7 && self.joined(&[">", ">"]) && !self.joined(&[">", ">", "="]) {
                ">>>"
            } else if level == 7 && self.joined(&[">"]) && !self.joined(&[">", "="]) {
                ">>"
            } else if level == 6 && self.joined(&["="]) {
                ">="
            } else if level == 6 && self.is(">") && !self.joined(&[">"]) {
                ">"
            } else {
                match self.peek() {
                    Some(T::Punct(op)) if *op != ">" && LEVELS[level].contains(op) => op,
                    _ => return Ok(left),
                }
            };
            self.at += match op {
                ">>>" => 3,
                ">>" | ">=" => 2,
                _ => 1,
            };
            let right = self.binary(level + 1)?;
            left = Expr { kind: E::Binary(op, Box::new(left), Box::new(right)), line };
        }
    }

    fn unary(&mut self) -> Kept<Expr> {
        let line = self.line();
        if let Some(T::Punct(op)) = self.peek() {
            let op: &'static str = op;
            match op {
                "-" | "+" | "!" | "~" => {
                    self.at += 1;
                    // `-2147483648` is a number of its own.
                    if op == "-" {
                        if let Some(T::Int { text, value, long }) = self.peek().cloned() {
                            let edge = if long { i64::MAX as u64 + 1 } else { i32::MAX as u64 + 1 };
                            if value == edge && text.chars().all(|c| c.is_ascii_digit()) {
                                self.at += 1;
                                let number = Expr { kind: E::Int { text, value, long }, line };
                                return self.postfix_of(Expr { kind: E::Unary("-", Box::new(number)), line });
                            }
                        }
                    }
                    let operand = self.unary()?;
                    return Ok(Expr { kind: E::Unary(op, Box::new(operand)), line });
                }
                "++" | "--" => {
                    self.at += 1;
                    let operand = self.unary()?;
                    return Ok(Expr { kind: E::Pre(op == "++", Box::new(operand)), line });
                }
                "(" => {
                    if let Some(cast) = self.cast()? {
                        return Ok(cast);
                    }
                }
                _ => {}
            }
        }
        self.postfix()
    }

    /// `(int) x` and `(Point) p`.
    fn cast(&mut self) -> Kept<Option<Expr>> {
        let line = self.line();
        let primitive = matches!(self.peek_at(1), Some(T::Name(word)) if matches!(word.as_str(), "int" | "long" | "short" | "byte" | "char" | "boolean" | "double" | "float"));
        let class = matches!(self.peek_at(1), Some(T::Name(word)) if word.starts_with(|c: char| c.is_ascii_uppercase()))
            && (matches!(self.peek_at(2), Some(T::Punct(")"))) && matches!(self.peek_at(3), Some(T::Name(_)) | Some(T::Punct("(")) | Some(T::Str(_)))
                || matches!(self.peek_at(2), Some(T::Punct("<"))));
        let array = matches!(self.peek_at(2), Some(T::Punct("[")));
        if !primitive && !class {
            return Ok(None);
        }
        if primitive && array || class {
            let mark = self.at;
            self.at += 1;
            let found = self.ty();
            if found.is_err() || !self.is(")") {
                self.at = mark;
                if class {
                    return Ok(None);
                }
                return keep(line, "a cast the converter does not read");
            }
            return keep(line, "a cast to a type that is not a number");
        }
        self.at += 1;
        let (ty, _) = self.ty()?;
        self.expect(")")?;
        let operand = self.unary()?;
        Ok(Some(Expr { kind: E::Cast(ty, Box::new(operand)), line }))
    }

    fn postfix(&mut self) -> Kept<Expr> {
        let primary = self.primary()?;
        self.postfix_of(primary)
    }

    fn postfix_of(&mut self, mut e: Expr) -> Kept<Expr> {
        loop {
            let line = self.line();
            if self.eat("[") {
                let index = self.expression()?;
                self.expect("]")?;
                e = Expr { kind: E::Index(Box::new(e), Box::new(index)), line };
            } else if self.eat(".") {
                if self.is("<") {
                    return keep(line, "a call that names its types (`.<T>`)");
                }
                let name = self.name()?;
                if self.is("(") {
                    let args = self.args()?;
                    e = Expr { kind: E::Call(Some(Box::new(e)), name, args), line };
                } else {
                    e = Expr { kind: E::Field(Box::new(e), name), line };
                }
            } else if self.is("::") {
                let E::Name(class) = &e.kind else {
                    return keep(line, "a reference to a method (`::`) of a value");
                };
                let class = class.clone();
                self.at += 1;
                let method = self.name()?;
                e = Expr { kind: E::MethodRef(class, method), line };
            } else if self.eat("++") {
                e = Expr { kind: E::Post(true, Box::new(e)), line };
            } else if self.eat("--") {
                e = Expr { kind: E::Post(false, Box::new(e)), line };
            } else {
                return Ok(e);
            }
        }
    }

    fn args(&mut self) -> Kept<Vec<Expr>> {
        self.expect("(")?;
        let mut args = Vec::new();
        if self.eat(")") {
            return Ok(args);
        }
        loop {
            args.push(self.expression()?);
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        Ok(args)
    }

    fn primary(&mut self) -> Kept<Expr> {
        let line = self.line();
        let Some(tok) = self.peek().cloned() else {
            return keep(self.last_line, "a value was expected, and the piece ends");
        };
        self.at += 1;
        let kind = match tok {
            T::Int { text, value, long } => {
                let edge = if long { i64::MAX as u64 } else { i32::MAX as u64 };
                if value > edge && text.chars().all(|c| c.is_ascii_digit()) {
                    return keep(line, format!("the number `{text}`, too big for its type"));
                }
                E::Int { text, value, long }
            }
            T::Float { text, single } => E::Float { text, single },
            T::Char(code) => E::Char(code),
            T::Str(text) => E::Str(text, false),
            T::TextBlock(text) => E::Str(text, true),
            T::Punct("(") => {
                let inner = self.expression()?;
                self.expect(")")?;
                return Ok(inner);
            }
            T::Name(word) => match word.as_str() {
                "true" => E::Bool(true),
                "false" => E::Bool(false),
                "null" => E::Null,
                "this" => {
                    if self.is("(") {
                        return keep(line, "a constructor that calls another (`this(...)`)");
                    }
                    E::This
                }
                "new" => return self.new_expression(line),
                "switch" => return self.switch_value(line),
                word if not_read(word).is_some() => return keep(line, not_read(word).unwrap_or_default()),
                _ => {
                    if self.is("(") {
                        let args = self.args()?;
                        E::Call(None, word, args)
                    } else {
                        E::Name(word)
                    }
                }
            },
            other => return keep(line, format!("{} where a value was expected", describe(&other))),
        };
        Ok(Expr { kind, line })
    }

    fn new_expression(&mut self, line: usize) -> Kept<Expr> {
        let mut name = self.name()?;
        while self.eat(".") {
            name = self.name()?;
        }
        let item = match name.as_str() {
            "int" => Some(JTy::Int),
            "long" => Some(JTy::Long),
            "short" => Some(JTy::Short),
            "byte" => Some(JTy::Byte),
            "char" => Some(JTy::Char),
            "boolean" => Some(JTy::Bool),
            "double" => Some(JTy::Double),
            "float" => Some(JTy::Float),
            _ => None,
        };
        if self.is("[") {
            let item = match item {
                Some(item) => item,
                None if name == "String" => JTy::Str,
                None if name.starts_with(|c: char| c.is_ascii_uppercase()) && !is_library_type(&name) => JTy::Class(name.clone()),
                None => return keep(line, format!("an array of `{name}`")),
            };
            let mut sizes = Vec::new();
            let mut more = 0;
            while self.eat("[") {
                if self.eat("]") {
                    more += 1;
                    continue;
                }
                if more > 0 {
                    return keep(line, "an array with sizes after an empty `[]`");
                }
                sizes.push(self.expression()?);
                self.expect("]")?;
            }
            if sizes.is_empty() {
                let mut ty = item;
                for _ in 0..more {
                    ty = JTy::Array(Box::new(ty));
                }
                return self.array_literal(Some(ty));
            }
            return Ok(Expr { kind: E::NewArray(item, sizes, more), line });
        }
        let mut args_ty = Vec::new();
        if self.eat("<") {
            if !self.is(">") {
                loop {
                    args_ty.push(self.ty()?.0);
                    if !self.eat(",") {
                        break;
                    }
                }
            }
            self.expect(">")?;
        }
        let args = self.args()?;
        if self.is("{") {
            return keep(line, "a class written where it is used (`new X() { ... }`)");
        }
        let ty = match (name.as_str(), args_ty.as_slice()) {
            ("ArrayList", [item]) => JTy::List(Box::new(item.clone())),
            ("ArrayList", []) => JTy::List(Box::new(JTy::Void)),
            ("HashMap" | "LinkedHashMap" | "TreeMap", [key, value]) => JTy::Map(Box::new(key.clone()), Box::new(value.clone()), map_kind(&name)),
            ("HashMap" | "LinkedHashMap" | "TreeMap", []) => JTy::Map(Box::new(JTy::Void), Box::new(JTy::Void), map_kind(&name)),
            ("HashSet" | "LinkedHashSet" | "TreeSet", [item]) => JTy::Set(Box::new(item.clone()), map_kind(&name)),
            ("HashSet" | "LinkedHashSet" | "TreeSet", []) => JTy::Set(Box::new(JTy::Void), map_kind(&name)),
            ("StringBuilder", []) => JTy::Builder,
            (_, []) if name.starts_with(|c: char| c.is_ascii_uppercase()) && !is_library_type(&name) => JTy::Class(name),
            _ => return keep(line, format!("`new {name}`")),
        };
        Ok(Expr { kind: E::New(ty, args), line })
    }
}

fn map_kind(name: &str) -> MapKind {
    match name {
        "LinkedHashMap" | "LinkedHashSet" => MapKind::Linked,
        "TreeMap" | "TreeSet" => MapKind::Tree,
        _ => MapKind::Hash,
    }
}

/// The classes of Java's library that a file uses by name, and that are
/// not read as a class of the file.
pub fn is_library_type(name: &str) -> bool {
    matches!(
        name,
        "String" | "Object" | "Integer" | "Long" | "Short" | "Byte" | "Character" | "Boolean" | "Double" | "Float" | "Math" | "System" | "List" | "ArrayList"
            | "LinkedList" | "Map" | "HashMap" | "LinkedHashMap" | "TreeMap" | "Set" | "HashSet" | "LinkedHashSet" | "TreeSet" | "Arrays" | "Collections"
            | "StringBuilder" | "Scanner" | "Random" | "Thread" | "Exception" | "RuntimeException" | "Iterator" | "Optional" | "Stream" | "Collectors"
            | "Deque" | "ArrayDeque" | "Queue" | "PriorityQueue" | "Stack" | "Vector" | "Number" | "Comparable" | "Comparator" | "Runnable" | "Function"
            | "BigInteger" | "BigDecimal" | "Files" | "Path" | "Paths" | "File" | "Objects" | "Iterable" | "Collection" | "CharSequence" | "Record" | "Enum"
            | "Character.UnicodeBlock" | "IntStream" | "LocalDate" | "Duration" | "Instant"
    )
}

pub fn describe(kind: &T) -> String {
    match kind {
        T::Name(name) => format!("`{name}`"),
        T::Int { text, .. } => format!("the number `{text}`"),
        T::Float { text, .. } => format!("the number `{text}`"),
        T::Char(_) => "a character".to_string(),
        T::Str(_) => "a text".to_string(),
        T::TextBlock(_) => "a text block".to_string(),
        T::Punct(punct) => format!("`{punct}`"),
    }
}

/// Whether a piece of the top of the file is `import` or `package`.
pub fn top_item(toks: &[Tok]) -> Option<Kept<Item>> {
    match toks.first().map(|tok| &tok.kind) {
        Some(T::Name(word)) if word == "package" => Some(Ok(Item::Package)),
        Some(T::Name(word)) if word == "import" => {
            let mut text = String::from("import ");
            for tok in &toks[1..] {
                match &tok.kind {
                    T::Name(name) => {
                        if !text.ends_with(' ') && !text.ends_with('.') {
                            text.push(' ');
                        }
                        text.push_str(name);
                    }
                    T::Punct(punct) => text.push_str(punct),
                    _ => {}
                }
            }
            Some(Ok(Item::Import(text)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(source: &str) -> Vec<Tok> {
        lex(source).map_err(|keep| keep.why).unwrap().toks
    }

    #[test]
    fn a_file_is_cut_into_its_classes_and_a_class_into_its_members() {
        let toks = tokens("import java.util.*;\npublic class Main {\n    static int[] a = {1, 2};\n    static int f() { return 1; }\n    public static void main(String[] args) { }\n}\nclass P { int x; }\n");
        let top = pieces(&toks, 0, toks.len());
        assert_eq!(top.len(), 3);
        let (name, from, to) = class_body(&toks, &top[1]).unwrap();
        assert_eq!(name, "Main");
        let members = pieces(&toks, from, to);
        assert_eq!(members.iter().map(|piece| piece.line).collect::<Vec<_>>(), vec![3, 4, 5]);
    }

    #[test]
    fn shifts_and_lists_of_types_are_told_apart() {
        let toks = tokens("static Map<String, List<Integer>> m = f(a >> 2, b >>> 1, c >= d);");
        let item = Parser::new(&toks).member().map_err(|keep| keep.why).unwrap();
        let Item::Fields(vars) = item else { panic!() };
        assert!(matches!(vars[0].ty, JTy::Map(_, _, MapKind::Hash)));
        let Some(Expr { kind: E::Call(None, name, args), .. }) = &vars[0].init else { panic!() };
        assert_eq!(name, "f");
        assert!(matches!(args[0].kind, E::Binary(">>", ..)));
        assert!(matches!(args[1].kind, E::Binary(">>>", ..)));
        assert!(matches!(args[2].kind, E::Binary(">=", ..)));
    }

    #[test]
    fn what_is_not_read_says_why() {
        let toks = tokens("static void f() { try { g(); } catch (Exception e) { } finally { } }");
        let found = Parser::new(&toks).member();
        assert!(found.unwrap_err().why.contains("`finally`"));
        let toks = tokens("static Runnable r = () -> {};");
        assert!(Parser::new(&toks).member().is_err());
    }

    #[test]
    fn a_class_of_fields_and_methods_is_read() {
        let toks = tokens("class Point {\n    int x;\n    int y = 0;\n    Point(int x) { this.x = x; }\n    int sum() { return x + y; }\n}");
        let class = Parser::new(&toks).class().map_err(|keep| keep.why).unwrap();
        assert_eq!(class.fields.len(), 2);
        assert!(class.ctor.is_some());
        assert_eq!(class.methods[0].name, "sum");
    }
}
