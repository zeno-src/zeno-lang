//! `zeno convert program.js` and `program.ts`: the part that reads
//! JavaScript and TypeScript (docs/convert-js.md, decisions chapter 64).
//!
//! Three steps, each of which may give up on a piece without giving up
//! on the file:
//!
//! 1. `lex` makes tokens of the whole file. A template literal is one
//!    token that holds the tokens of each `${ }` in it, and a regular
//!    expression one token that is never read.
//! 2. `Parser::program` reads one statement at a time at the top of the
//!    file. Each is a piece. A statement it cannot read is a piece too:
//!    it ends where the next statement begins at the left margin.
//! 3. While it reads, the parser marks where TypeScript's types are, so
//!    that a piece kept for Node can be given to it without them, as
//!    Node itself would run the file: the types are made blanks, and
//!    every line stays where it was.
//!
//! What is done with the tree is in `convert_js_write.rs` and
//! `convert_js_lines.rs`.

use std::rc::Rc;

pub use crate::convert_python::{keep, Keep, Kept};

// ------------------------------------------------------------------ Tokens

#[derive(Debug, Clone, PartialEq)]
pub enum T {
    Name(String),
    /// A number: its value, and whether it was written as a whole number
    /// (no point, no exponent).
    Num(f64, bool),
    Str(String),
    Template(Vec<TPart>),
    /// A regular expression, which the converter does not read.
    Regex,
    /// `5n`, a `BigInt`: Zeno has none, so the piece is kept (audit
    /// convert-js-java-11, where the whole file was).
    BigInt,
    /// `#name`, a private field of a class.
    Private(String),
    Punct(&'static str),
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TPart {
    Text(String),
    Code(Vec<Tok>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tok {
    pub kind: T,
    pub line: usize,
    /// The column it begins at, from 0.
    pub col: usize,
    /// Where it begins and ends in the file, in bytes.
    pub start: usize,
    pub end: usize,
    /// Whether a line ends between it and the token before.
    pub nl: bool,
}

/// A comment: its lines, without `//` or `/*` and `*/`.
#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub line: usize,
    pub end_line: usize,
    pub lines: Vec<String>,
    /// Whether nothing but blanks is in front of it on its line.
    pub alone: bool,
}

pub struct Lexed {
    pub toks: Vec<Tok>,
    pub comments: Vec<Comment>,
}

const PUNCTS: &[&str] = &[
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=",
    "-=", "*=", "/=", "%=", "&=", "|=", "^=", "**", "<<", ">>", "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^",
    "!", "~", "?", ":", "=", ".", "@",
];

/// Words after which a `/` begins a regular expression and not a division.
const BEFORE_REGEX: &[&str] = &["return", "typeof", "case", "do", "else", "in", "of", "new", "delete", "void", "throw", "instanceof", "yield", "await"];

struct Lexer<'a> {
    chars: Vec<(usize, char)>,
    source: &'a str,
    i: usize,
    line: usize,
    line_start: usize,
    comments: Vec<Comment>,
}

pub fn lex(source: &str) -> Kept<Lexed> {
    let mut lexer = Lexer { chars: source.char_indices().collect(), source, i: 0, line: 1, line_start: 0, comments: Vec::new() };
    let (mut toks, closed) = lexer.tokens(false)?;
    if closed {
        return keep(lexer.line, "a `}` with no `{` before it");
    }
    let end = source.len();
    toks.push(Tok { kind: T::End, line: lexer.line, col: 0, start: end, end, nl: true });
    Ok(Lexed { toks, comments: lexer.comments })
}

impl Lexer<'_> {
    fn peek(&self, ahead: usize) -> char {
        self.chars.get(self.i + ahead).map(|(_, c)| *c).unwrap_or('\0')
    }

    fn offset(&self) -> usize {
        self.chars.get(self.i).map(|(at, _)| *at).unwrap_or(self.source.len())
    }

    fn newline(&mut self) {
        self.line += 1;
        self.line_start = self.i + 1;
    }

    /// Tokens up to the end of the file, or, inside `${ }`, up to the `}`
    /// that ends it. The bool says whether such a `}` ended it.
    fn tokens(&mut self, in_template: bool) -> Kept<(Vec<Tok>, bool)> {
        let mut toks: Vec<Tok> = Vec::new();
        let mut depth = 0usize;
        let mut nl = true;
        loop {
            let c = self.peek(0);
            if self.i >= self.chars.len() {
                return Ok((toks, false));
            }
            match c {
                '\n' => {
                    self.newline();
                    self.i += 1;
                    nl = true;
                    continue;
                }
                ' ' | '\t' | '\r' | '\u{feff}' | '\u{a0}' | '\u{c}' | '\u{b}' => {
                    self.i += 1;
                    continue;
                }
                '/' if self.peek(1) == '/' => {
                    let alone = toks.last().is_none_or(|tok| tok.line != self.line) && !in_template;
                    let line = self.line;
                    self.i += 2;
                    let mut text = String::new();
                    while self.i < self.chars.len() && self.peek(0) != '\n' {
                        text.push(self.peek(0));
                        self.i += 1;
                    }
                    if line == 1 && text.starts_with('!') && toks.is_empty() {
                        // `#!` is not a comment of JavaScript; `//!` is.
                    }
                    self.comments.push(Comment { line, end_line: line, lines: vec![text.trim_end().to_string()], alone });
                    continue;
                }
                '/' if self.peek(1) == '*' => {
                    let alone = toks.last().is_none_or(|tok| tok.line != self.line) && !in_template;
                    let line = self.line;
                    self.i += 2;
                    let mut text = String::new();
                    loop {
                        if self.i >= self.chars.len() {
                            return keep(line, "a comment `/*` with no `*/`");
                        }
                        if self.peek(0) == '*' && self.peek(1) == '/' {
                            self.i += 2;
                            break;
                        }
                        if self.peek(0) == '\n' {
                            // A line end inside a comment still ends the line, as it does
                            // between tokens.
                            self.newline();
                            nl = true;
                        }
                        text.push(self.peek(0));
                        self.i += 1;
                    }
                    let lines: Vec<String> = text
                        .lines()
                        .map(|line| {
                            let line = line.trim();
                            let line = line.strip_prefix('*').unwrap_or(line);
                            line.trim_end().to_string()
                        })
                        .collect();
                    let mut lines: Vec<String> = lines.into_iter().map(|line| if line.starts_with(' ') || line.is_empty() { line } else { format!(" {line}") }).collect();
                    while lines.first().is_some_and(|line| line.trim().is_empty()) {
                        lines.remove(0);
                    }
                    while lines.last().is_some_and(|line| line.trim().is_empty()) {
                        lines.pop();
                    }
                    if lines.is_empty() {
                        continue;
                    }
                    self.comments.push(Comment { line, end_line: self.line, lines, alone });
                    continue;
                }
                '#' if self.i == 0 && self.peek(1) == '!' => {
                    while self.i < self.chars.len() && self.peek(0) != '\n' {
                        self.i += 1;
                    }
                    continue;
                }
                _ => {}
            }
            let start = self.offset();
            let line = self.line;
            let col = self.i - self.line_start;
            let kind = if c == '`' {
                self.template()?
            } else if c == '"' || c == '\'' {
                T::Str(self.string(c)?)
            } else if c.is_ascii_digit() || (c == '.' && self.peek(1).is_ascii_digit()) {
                self.number()?
            } else if c == '#' && is_name_start(self.peek(1)) {
                self.i += 1;
                T::Private(self.word())
            } else if is_name_start(c) || c == '\\' {
                if c == '\\' {
                    return keep(line, "a name written with `\\u`");
                }
                T::Name(self.word())
            } else if c == '/' && regex_may_follow(&toks) {
                self.regex(line)?;
                T::Regex
            } else {
                let rest = &self.source[start..];
                let Some(punct) = PUNCTS.iter().find(|punct| rest.starts_with(**punct)) else {
                    return keep(line, format!("the character `{c}`, which is not JavaScript"));
                };
                // `a?.5:1` is a question and a number, not `?.`.
                let punct: &'static str = if *punct == "?." && self.peek(2).is_ascii_digit() { "?" } else { punct };
                self.i += punct.chars().count();
                match punct {
                    "{" | "(" | "[" => depth += 1,
                    "}" | ")" | "]" => {
                        if depth == 0 {
                            if punct == "}" && in_template {
                                return Ok((toks, true));
                            }
                            return keep(line, format!("a `{punct}` with nothing open before it"));
                        }
                        depth -= 1;
                    }
                    _ => {}
                }
                T::Punct(punct)
            };
            let end = self.offset();
            toks.push(Tok { kind, line, col, start, end, nl });
            nl = false;
        }
    }

    fn word(&mut self) -> String {
        let mut word = String::new();
        while is_name_part(self.peek(0)) {
            word.push(self.peek(0));
            self.i += 1;
        }
        word
    }

    fn number(&mut self) -> Kept<T> {
        let line = self.line;
        let mut text = String::new();
        let radix = if self.peek(0) == '0' && matches!(self.peek(1), 'x' | 'X' | 'b' | 'B' | 'o' | 'O') {
            let radix = match self.peek(1) {
                'x' | 'X' => 16,
                'b' | 'B' => 2,
                _ => 8,
            };
            self.i += 2;
            radix
        } else {
            10
        };
        let mut whole = true;
        loop {
            let c = self.peek(0);
            if c == '_' {
                self.i += 1;
                continue;
            }
            if radix == 10 && c == '.' && !text.contains('.') && !text.contains(['e', 'E']) {
                whole = false;
                text.push(c);
                self.i += 1;
                continue;
            }
            if radix == 10 && (c == 'e' || c == 'E') && !text.contains(['e', 'E']) {
                whole = false;
                text.push(c);
                self.i += 1;
                if self.peek(0) == '+' || self.peek(0) == '-' {
                    text.push(self.peek(0));
                    self.i += 1;
                }
                continue;
            }
            if c.is_digit(radix) {
                text.push(c);
                self.i += 1;
                continue;
            }
            break;
        }
        if self.peek(0) == 'n' {
            self.i += 1;
            return Ok(T::BigInt);
        }
        if is_name_part(self.peek(0)) {
            return keep(line, "a number with letters after it");
        }
        if radix != 10 {
            return match u64::from_str_radix(&text, radix) {
                Ok(value) if value < (1 << 53) => Ok(T::Num(value as f64, true)),
                _ => keep(line, "a number too large for JavaScript to hold exactly"),
            };
        }
        if radix == 10 && text.len() > 1 && text.starts_with('0') && text.chars().all(|c| c.is_ascii_digit()) {
            return keep(line, "a number written with a 0 in front, which old JavaScript reads as octal");
        }
        let value: f64 = text.parse().map_err(|_| Keep { line, why: format!("the number `{text}`") })?;
        Ok(T::Num(value, whole))
    }

    fn escape(&mut self, line: usize) -> Kept<Option<char>> {
        // At the character after the `\`.
        let c = self.peek(0);
        self.i += 1;
        Ok(Some(match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'v' => '\u{b}',
            '0' if !self.peek(0).is_ascii_digit() => '\0',
            '\n' => {
                self.newline();
                return Ok(None);
            }
            'x' => {
                let hex: String = (0..2).map(|at| self.peek(at)).collect();
                let code = u32::from_str_radix(&hex, 16).map_err(|_| Keep { line, why: "a `\\x` that is not two hex digits".into() })?;
                self.i += 2;
                char::from_u32(code).unwrap_or('?')
            }
            'u' => {
                let code = if self.peek(0) == '{' {
                    let mut hex = String::new();
                    self.i += 1;
                    while self.peek(0) != '}' && self.i < self.chars.len() {
                        hex.push(self.peek(0));
                        self.i += 1;
                    }
                    self.i += 1;
                    u32::from_str_radix(&hex, 16).ok()
                } else {
                    let hex: String = (0..4).map(|at| self.peek(at)).collect();
                    self.i += 4;
                    u32::from_str_radix(&hex, 16).ok()
                };
                match code.and_then(char::from_u32) {
                    Some(c) => c,
                    None => return keep(line, "a `\\u` that is half of a pair, or not a character"),
                }
            }
            c if c.is_ascii_digit() => return keep(line, "an octal escape in a text"),
            c => c,
        }))
    }

    fn string(&mut self, quote: char) -> Kept<String> {
        let line = self.line;
        self.i += 1;
        let mut text = String::new();
        loop {
            if self.i >= self.chars.len() || self.peek(0) == '\n' {
                return keep(line, "a text with no end");
            }
            let c = self.peek(0);
            self.i += 1;
            if c == quote {
                return Ok(text);
            }
            if c == '\\' {
                if let Some(c) = self.escape(line)? {
                    text.push(c);
                }
                continue;
            }
            text.push(c);
        }
    }

    fn template(&mut self) -> Kept<T> {
        let line = self.line;
        self.i += 1;
        let mut parts = Vec::new();
        let mut text = String::new();
        loop {
            if self.i >= self.chars.len() {
                return keep(line, "a template literal with no end");
            }
            let c = self.peek(0);
            if c == '`' {
                self.i += 1;
                break;
            }
            if c == '\\' {
                self.i += 1;
                if let Some(c) = self.escape(line)? {
                    text.push(c);
                }
                continue;
            }
            if c == '$' && self.peek(1) == '{' {
                self.i += 2;
                parts.push(TPart::Text(std::mem::take(&mut text)));
                let (toks, closed) = self.tokens(true)?;
                if !closed {
                    return keep(line, "a `${` in a template literal with no `}`");
                }
                parts.push(TPart::Code(toks));
                continue;
            }
            if c == '\n' {
                self.newline();
            }
            if c == '\r' {
                self.i += 1;
                continue;
            }
            text.push(c);
            self.i += 1;
        }
        parts.push(TPart::Text(text));
        Ok(T::Template(parts))
    }

    fn regex(&mut self, line: usize) -> Kept<()> {
        self.i += 1;
        let mut class = false;
        loop {
            if self.i >= self.chars.len() || self.peek(0) == '\n' {
                return keep(line, "a regular expression with no end");
            }
            let c = self.peek(0);
            self.i += 1;
            match c {
                '\\' => self.i += 1,
                '[' => class = true,
                ']' => class = false,
                '/' if !class => break,
                _ => {}
            }
        }
        while is_name_part(self.peek(0)) {
            self.i += 1;
        }
        Ok(())
    }
}

fn is_name_start(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphabetic()
}

fn is_name_part(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphanumeric()
}

fn regex_may_follow(toks: &[Tok]) -> bool {
    // A keyword after a dot is the name of a field (`o.return / 2`), so a
    // `/` after it divides.
    if let [.., Tok { kind: T::Punct(dot), .. }, Tok { kind: T::Name(_), .. }] = toks {
        if matches!(*dot, "." | "?.") {
            return false;
        }
    }
    match toks.last().map(|tok| &tok.kind) {
        None => true,
        Some(T::Num(..)) | Some(T::Str(_)) | Some(T::Template(_)) | Some(T::Regex) | Some(T::BigInt) | Some(T::Private(_)) => false,
        Some(T::Name(word)) => BEFORE_REGEX.contains(&word.as_str()),
        Some(T::Punct(punct)) => !matches!(*punct, ")" | "]" | "}" | "++" | "--"),
        Some(T::End) => true,
    }
}

// ------------------------------------------------------------------ The tree

/// A type written in TypeScript, as far as the converter reads it.
#[derive(Debug, Clone, PartialEq)]
pub enum TyAnn {
    /// `number`, `string`, `Point`, `Map<string, number>`.
    Name(String, Vec<TyAnn>),
    Array(Box<TyAnn>),
    Union(Vec<TyAnn>),
    /// `{ a: number; b?: string }`.
    Object(Vec<(String, TyAnn, bool)>),
    /// `null`, `undefined`.
    Nothing,
    /// Anything else: a function type, a tuple, a literal, `keyof`.
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: E,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum E {
    Num(f64, bool),
    Str(String),
    Template(Vec<TPartE>),
    Bool(bool),
    Null,
    Undefined,
    Name(String),
    This,
    Array(Vec<Expr>),
    Object(Vec<Prop>),
    Spread(Box<Expr>),
    Unary(&'static str, Box<Expr>),
    /// `++`, `--`: the operator, whether it comes first, and its place.
    Update(&'static str, bool, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Assign(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    New(Box<Expr>, Vec<Expr>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Func(Rc<Func>),
    /// `x as T`, `x satisfies T`: the value, with what was written.
    As(Box<Expr>, TyAnn),
    /// `x!`.
    NonNull(Box<Expr>),
    /// Something the converter reads past but does not write: a regular
    /// expression, `?.`, `super`, a class as a value. The words say what.
    Other(String, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TPartE {
    Text(String),
    Code(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prop {
    Field(String, Expr),
    Computed(Expr, Expr),
    Spread(Expr),
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Name(String),
    Array(Vec<Option<Pattern>>),
    Object(Vec<(String, Pattern)>),
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub pattern: Pattern,
    pub ann: Option<TyAnn>,
    pub default: Option<Expr>,
    pub rest: bool,
    pub optional: bool,
    /// `constructor(private x: number)`: a field made from the parameter.
    pub field: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Block(Vec<Stmt>),
    Expr(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Func {
    pub name: Option<String>,
    pub params: Vec<Param>,
    pub ret: Option<TyAnn>,
    pub body: Body,
    pub arrow: bool,
    pub is_async: bool,
    pub generator: bool,
    /// `<T>` after the name.
    pub generic: bool,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Member {
    Field { name: String, ann: Option<TyAnn>, init: Option<Expr>, is_static: bool, optional: bool, line: usize },
    Method { name: String, func: Rc<Func>, is_static: bool, line: usize },
    Constructor(Rc<Func>),
    /// A getter, a setter, a private field, a static block.
    Other(String, usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub name: String,
    pub extends: bool,
    pub implements: Vec<String>,
    pub generic: bool,
    pub members: Vec<Member>,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decl {
    Const,
    Let,
    Var,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Declarator {
    pub target: Pattern,
    pub ann: Option<TyAnn>,
    pub init: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// `None` for `default`.
    pub test: Option<Expr>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Import {
    /// `import x from "m"`.
    Default(String),
    /// `import * as x from "m"`.
    All(String),
    /// `import { a, b as c } from "m"`: each name, and what it is called here.
    Names(Vec<(String, String)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: S,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum S {
    Var(Decl, Vec<Declarator>),
    Expr(Expr),
    If(Expr, Vec<Stmt>, Option<Vec<Stmt>>),
    While(Expr, Vec<Stmt>),
    DoWhile(Vec<Stmt>, Expr),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Vec<Stmt>),
    /// `for (const x of xs)`: how it is declared, the pattern, the list.
    ForOf(Option<Decl>, Pattern, Expr, Vec<Stmt>),
    ForIn(Option<Decl>, Pattern, Expr, Vec<Stmt>),
    Return(Option<Expr>),
    Break(Option<String>),
    Continue(Option<String>),
    Throw(Expr),
    Try(Vec<Stmt>, Option<(Option<Pattern>, Vec<Stmt>)>, Option<Vec<Stmt>>),
    Switch(Expr, Vec<Case>),
    Block(Vec<Stmt>),
    Function(Rc<Func>),
    Class(Rc<Class>),
    Empty,
    /// The imports of one statement, and the module named.
    Import(Vec<Import>, String),
    /// `interface P { ... }` and `type P = { ... }`.
    Interface(String, Vec<(String, TyAnn, bool)>),
    /// `type Name = ...` that is not an object.
    TypeAlias(String, TyAnn),
    /// What the converter reads past and keeps: an enum, a label.
    Other(String),
}

// ------------------------------------------------------------------ The parser

/// What one piece of the file is.
#[derive(Debug, Clone)]
pub struct Piece {
    /// Its tokens, from and to (not included).
    pub from: usize,
    pub to: usize,
    pub line: usize,
    pub end_line: usize,
    pub stmt: Kept<Stmt>,
    /// Whether the piece was `export`ed.
    pub exported: bool,
}

pub struct Parsed {
    pub pieces: Vec<Piece>,
    /// Where the types are, in bytes, to be made blanks for Node.
    pub types: Vec<(usize, usize)>,
    /// A line of TypeScript that Node cannot run without changing it: an
    /// `enum`, a `namespace`, a parameter that is a field.
    pub not_erasable: Option<(usize, String)>,
}

pub struct Parser {
    toks: Vec<Tok>,
    at: usize,
    pub types: Vec<(usize, usize)>,
    pub not_erasable: Option<(usize, String)>,
    ts: bool,
}

const ASSIGN_OPS: &[&str] = &["=", "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=", "&&=", "||=", "??="];

const RESERVED: &[&str] = &[
    "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "export", "extends", "finally", "for", "function", "if",
    "import", "in", "instanceof", "new", "return", "super", "switch", "this", "throw", "try", "typeof", "var", "void", "while", "with", "yield", "let", "enum",
    "await", "null", "true", "false",
];

/// Reads a whole file into pieces. `ts` says whether it is TypeScript.
pub fn parse(lexed: &Lexed, ts: bool) -> Parsed {
    let mut parser = Parser { toks: lexed.toks.clone(), at: 0, types: Vec::new(), not_erasable: None, ts };
    let mut pieces = Vec::new();
    while !parser.is_end() {
        let from = parser.at;
        let line = parser.tok().line;
        let mut exported = false;
        let types_before = parser.types.len();
        if parser.is_word("export") {
            exported = true;
        }
        let stmt = parser.top_statement();
        let to = match &stmt {
            Ok(_) => parser.at,
            Err(_) => {
                parser.types.truncate(types_before);
                parser.at = from;
                parser.skip_piece();
                parser.at
            }
        };
        let to = to.max(from + 1);
        parser.at = to;
        let end_line = parser.toks[to - 1].line;
        let end_line = match &parser.toks[to - 1].kind {
            T::Template(_) => parser.toks[to].line.max(end_line),
            _ => end_line,
        };
        pieces.push(Piece { from, to, line, end_line, stmt, exported });
    }
    Parsed { pieces, types: parser.types, not_erasable: parser.not_erasable }
}

impl Parser {
    pub fn new(toks: Vec<Tok>, ts: bool) -> Parser {
        Parser { toks, at: 0, types: Vec::new(), not_erasable: None, ts }
    }

    fn tok(&self) -> &Tok {
        &self.toks[self.at.min(self.toks.len() - 1)]
    }

    fn kind(&self) -> &T {
        &self.tok().kind
    }

    fn ahead(&self, n: usize) -> &T {
        &self.toks[(self.at + n).min(self.toks.len() - 1)].kind
    }

    fn line(&self) -> usize {
        self.tok().line
    }

    fn is_end(&self) -> bool {
        matches!(self.kind(), T::End)
    }

    fn is(&self, punct: &str) -> bool {
        matches!(self.kind(), T::Punct(p) if *p == punct)
    }

    fn is_word(&self, word: &str) -> bool {
        matches!(self.kind(), T::Name(name) if name == word)
    }

    fn ahead_is(&self, n: usize, punct: &str) -> bool {
        matches!(self.ahead(n), T::Punct(p) if *p == punct)
    }

    fn ahead_word(&self, n: usize, word: &str) -> bool {
        matches!(self.ahead(n), T::Name(name) if name == word)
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
            keep(self.line(), format!("`{punct}` was expected here, and {} is here", describe(self.kind())))
        }
    }

    fn name(&mut self) -> Kept<String> {
        match self.kind().clone() {
            T::Name(name) => {
                self.at += 1;
                Ok(name)
            }
            other => keep(self.line(), format!("a name was expected here, and {} is here", describe(&other))),
        }
    }

    /// A name of a property, after `.` or in an object: any word will do.
    fn property_name(&mut self) -> Kept<String> {
        match self.kind().clone() {
            T::Name(name) => {
                self.at += 1;
                Ok(name)
            }
            T::Str(text) => {
                self.at += 1;
                Ok(text)
            }
            T::Num(value, true) => {
                self.at += 1;
                Ok(format!("{}", value as i64))
            }
            other => keep(self.line(), format!("a name was expected here, and {} is here", describe(&other))),
        }
    }

    /// The end of a statement: `;`, or a line end, or a `}`.
    fn semi(&mut self) -> Kept<()> {
        if self.eat(";") || self.tok().nl || self.is("}") || self.is_end() {
            return Ok(());
        }
        keep(self.line(), format!("the end of the statement was expected here, and {} is here", describe(self.kind())))
    }

    /// Past a piece that could not be read: to the next token that begins
    /// a line at the left margin, outside every bracket.
    fn skip_piece(&mut self) {
        let mut depth = 0i32;
        let start = self.at;
        while !self.is_end() {
            if self.at > start && depth <= 0 && self.tok().nl && self.tok().col == 0 && !matches!(self.kind(), T::Punct("}") | T::Punct(")") | T::Punct("]")) {
                return;
            }
            match self.kind() {
                T::Punct("{") | T::Punct("(") | T::Punct("[") => depth += 1,
                T::Punct("}") | T::Punct(")") | T::Punct("]") => depth -= 1,
                _ => {}
            }
            self.at += 1;
        }
    }

    /// Marks the tokens from `from` up to here as a type, to be blanked.
    fn mark(&mut self, from: usize) {
        if self.at > from {
            let start = self.toks[from].start;
            let end = self.toks[self.at - 1].end;
            self.types.push((start, end));
        }
    }

    fn mark_token(&mut self, at: usize) {
        let tok = &self.toks[at];
        self.types.push((tok.start, tok.end));
    }

    fn not_erasable(&mut self, line: usize, what: &str) {
        if self.not_erasable.is_none() {
            self.not_erasable = Some((line, what.to_string()));
        }
    }

    // -------------------------------------------------------------- Types

    /// `: T`, if there is one, marked to be blanked.
    fn annotation(&mut self) -> Kept<Option<TyAnn>> {
        if !self.is(":") {
            return Ok(None);
        }
        let from = self.at;
        self.at += 1;
        let ty = self.ty()?;
        self.mark(from);
        Ok(Some(ty))
    }

    pub fn ty(&mut self) -> Kept<TyAnn> {
        self.eat("|");
        let mut options = vec![self.ty_and()?];
        while self.eat("|") {
            options.push(self.ty_and()?);
        }
        if options.len() == 1 {
            return Ok(options.pop().unwrap());
        }
        Ok(TyAnn::Union(options))
    }

    fn ty_and(&mut self) -> Kept<TyAnn> {
        self.eat("&");
        let first = self.ty_postfix()?;
        if self.is("&") {
            while self.eat("&") {
                self.ty_postfix()?;
            }
            return Ok(TyAnn::Other("an intersection of types".into()));
        }
        Ok(first)
    }

    fn ty_postfix(&mut self) -> Kept<TyAnn> {
        let mut ty = self.ty_primary()?;
        while self.is("[") && !self.tok().nl {
            if self.ahead_is(1, "]") {
                self.at += 2;
                ty = TyAnn::Array(Box::new(ty));
            } else {
                self.at += 1;
                self.ty()?;
                self.expect("]")?;
                ty = TyAnn::Other("a type of a part of a type".into());
            }
        }
        Ok(ty)
    }

    /// A `>` that ends type arguments: `>>` and `>=` are cut in two.
    fn close_angle(&mut self) -> Kept<()> {
        let tok = self.tok().clone();
        let rest = match tok.kind {
            T::Punct(">") => {
                self.at += 1;
                return Ok(());
            }
            T::Punct(">>") => ">",
            T::Punct(">>>") => ">>",
            T::Punct(">=") => "=",
            T::Punct(">>=") => ">=",
            _ => return keep(tok.line, format!("`>` was expected here, and {} is here", describe(&tok.kind))),
        };
        let mut second = tok.clone();
        second.kind = T::Punct(rest);
        second.start += 1;
        second.col += 1;
        second.nl = false;
        self.toks[self.at].end = tok.start + 1;
        self.toks[self.at].kind = T::Punct(">");
        self.toks.insert(self.at + 1, second);
        self.at += 1;
        Ok(())
    }

    fn type_arguments(&mut self) -> Kept<Vec<TyAnn>> {
        let mut args = Vec::new();
        self.expect("<")?;
        loop {
            args.push(self.ty()?);
            if !self.eat(",") {
                break;
            }
        }
        self.close_angle()?;
        Ok(args)
    }

    fn ty_primary(&mut self) -> Kept<TyAnn> {
        let line = self.line();
        match self.kind().clone() {
            T::Name(word) => {
                self.at += 1;
                match word.as_str() {
                    "null" | "undefined" | "void" => return Ok(TyAnn::Nothing),
                    "typeof" => {
                        self.name()?;
                        while self.eat(".") {
                            self.property_name()?;
                        }
                        return Ok(TyAnn::Other("`typeof` in a type".into()));
                    }
                    "keyof" | "readonly" | "unique" => {
                        let inner = self.ty_postfix()?;
                        if word == "readonly" {
                            return Ok(inner);
                        }
                        return Ok(TyAnn::Other(format!("`{word}` in a type")));
                    }
                    "true" | "false" => return Ok(TyAnn::Other("a literal type".into())),
                    "infer" => return keep(line, "`infer` in a type"),
                    // `asserts x` and `asserts x is T`, what a function
                    // returns that checks (audit convert-js-java-27).
                    "asserts" if matches!(self.kind(), T::Name(_)) && !self.tok().nl => {
                        self.at += 1;
                        if self.is_word("is") {
                            self.at += 1;
                            self.ty()?;
                        }
                        return Ok(TyAnn::Other("an assertion".into()));
                    }
                    _ => {}
                }
                let mut name = word;
                while self.is(".") {
                    self.at += 1;
                    name.push('.');
                    name.push_str(&self.name()?);
                }
                let args = if self.is("<") && !self.tok().nl { self.type_arguments()? } else { Vec::new() };
                if self.is_word("is") {
                    self.at += 1;
                    self.ty()?;
                    return Ok(TyAnn::Other("a type guard".into()));
                }
                Ok(TyAnn::Name(name, args))
            }
            T::Str(_) | T::Num(..) | T::Template(_) => {
                self.at += 1;
                Ok(TyAnn::Other("a literal type".into()))
            }
            T::Punct("-") => {
                self.at += 2;
                Ok(TyAnn::Other("a literal type".into()))
            }
            T::Punct("(") => {
                // A type in brackets, or the parameters of a function type.
                let save = self.at;
                self.at += 1;
                if let Ok(inner) = self.ty() {
                    if self.eat(")") && !self.is("=>") {
                        return Ok(inner);
                    }
                }
                self.at = save;
                self.skip_brackets()?;
                self.expect("=>")?;
                self.ty()?;
                Ok(TyAnn::Other("a function type".into()))
            }
            T::Punct("<") => {
                self.skip_angles()?;
                self.skip_brackets()?;
                self.expect("=>")?;
                self.ty()?;
                Ok(TyAnn::Other("a function type".into()))
            }
            T::Punct("[") => {
                self.at += 1;
                while !self.is("]") {
                    self.eat("...");
                    if matches!(self.kind(), T::Name(_)) && (self.ahead_is(1, ":") || self.ahead_is(1, "?")) {
                        self.at += 1;
                        self.eat("?");
                        self.expect(":")?;
                    }
                    self.ty()?;
                    self.eat("?");
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("]")?;
                Ok(TyAnn::Other("a tuple".into()))
            }
            T::Punct("{") => self.object_type(),
            other => keep(line, format!("a type was expected here, and {} is here", describe(&other))),
        }
    }

    /// `{ a: T; b?: U }`, as in an interface.
    fn object_type(&mut self) -> Kept<TyAnn> {
        self.expect("{")?;
        let mut fields = Vec::new();
        let mut other = None;
        while !self.is("}") {
            if self.is_end() {
                return keep(self.line(), "a type `{` with no `}`");
            }
            self.eat_word("readonly");
            if self.is("[") {
                // `[key: string]: T`.
                self.at += 1;
                let _ = self.name()?;
                self.expect(":")?;
                let key = self.ty()?;
                self.expect("]")?;
                self.expect(":")?;
                let value = self.ty()?;
                fields.push(("[]".to_string(), TyAnn::Name("Record".into(), vec![key, value]), false));
            } else if self.is("(") || self.is("<") {
                self.skip_brackets_or_angles()?;
                other = Some("a call in an object type");
            } else {
                let name = self.property_name()?;
                let optional = self.eat("?");
                if self.is("(") || self.is("<") {
                    if self.is("<") {
                        self.skip_angles()?;
                    }
                    self.skip_brackets()?;
                    self.expect(":")?;
                    self.ty()?;
                    other = Some("a method in an object type");
                } else {
                    self.expect(":")?;
                    let ty = self.ty()?;
                    fields.push((name, ty, optional));
                }
            }
            if !self.eat(";") && !self.eat(",") && !self.is("}") && !self.tok().nl {
                return keep(self.line(), format!("`;` was expected here, and {} is here", describe(self.kind())));
            }
        }
        self.expect("}")?;
        if let Some(what) = other {
            return Ok(TyAnn::Other(what.into()));
        }
        if fields.len() == 1 && fields[0].0 == "[]" {
            return Ok(fields.pop().unwrap().1);
        }
        Ok(TyAnn::Object(fields))
    }

    fn skip_brackets(&mut self) -> Kept<()> {
        let line = self.line();
        let open = match self.kind() {
            T::Punct("(") => "(",
            T::Punct("{") => "{",
            T::Punct("[") => "[",
            other => return keep(line, format!("`(` was expected here, and {} is here", describe(other))),
        };
        let _ = open;
        let mut depth = 0;
        loop {
            match self.kind() {
                T::Punct("(") | T::Punct("{") | T::Punct("[") => depth += 1,
                T::Punct(")") | T::Punct("}") | T::Punct("]") => {
                    depth -= 1;
                    if depth == 0 {
                        self.at += 1;
                        return Ok(());
                    }
                }
                T::End => return keep(line, "a bracket with no end"),
                _ => {}
            }
            self.at += 1;
        }
    }

    fn skip_angles(&mut self) -> Kept<()> {
        self.expect("<")?;
        let mut depth = 1;
        loop {
            match self.kind() {
                T::Punct("<") => depth += 1,
                T::Punct(">") => depth -= 1,
                T::Punct(">>") => depth -= 2,
                T::Punct(">>>") => depth -= 3,
                T::End | T::Punct(";") | T::Punct("{") => return keep(self.line(), "a `<` with no `>`"),
                _ => {}
            }
            self.at += 1;
            if depth <= 0 {
                return if depth == 0 { Ok(()) } else { keep(self.line(), "`>>` that ends two lists of types") };
            }
        }
    }

    fn skip_brackets_or_angles(&mut self) -> Kept<()> {
        if self.is("<") {
            self.skip_angles()?;
        }
        self.skip_brackets()?;
        if self.is(":") {
            self.at += 1;
            self.ty()?;
        }
        Ok(())
    }

    /// `<T, U extends V>` after a name: marked to be blanked.
    fn type_parameters(&mut self) -> Kept<bool> {
        if !self.is("<") {
            return Ok(false);
        }
        let from = self.at;
        self.skip_angles()?;
        self.mark(from);
        Ok(true)
    }

    // -------------------------------------------------------------- Statements

    fn top_statement(&mut self) -> Kept<Stmt> {
        let line = self.line();
        if self.is_word("export") {
            let from = self.at;
            self.at += 1;
            if self.is_word("default") {
                self.at += 1;
                self.mark(from);
                if self.is_word("function") || self.is_word("class") || self.is_word("async") {
                    return self.statement();
                }
                let value = self.expression()?;
                self.semi()?;
                return Ok(Stmt { kind: S::Expr(value), line });
            }
            if self.is("{") || self.is("*") {
                // `export { a, b }` is nothing for Zeno; `export * from "m"`
                // runs the module, as `import "m"` does.
                // The braces may run over many lines, so the statement ends
                // at its `}`, not at a line end.
                if self.is("{") {
                    while !self.is_end() && !self.is("}") {
                        self.at += 1;
                    }
                    self.expect("}")?;
                } else {
                    self.at += 1;
                    if self.eat_word("as") {
                        self.property_name()?;
                    }
                }
                if self.eat_word("from") {
                    let T::Str(module) = self.kind().clone() else {
                        return keep(line, format!("the name of a module was expected, and {} is here", describe(self.kind())));
                    };
                    self.at += 1;
                    self.attributes()?;
                    self.semi()?;
                    // The module still runs, as it would for `import "m"`.
                    return Ok(Stmt { kind: S::Import(Vec::new(), module), line });
                }
                self.semi()?;
                self.mark(from);
                return Ok(Stmt { kind: S::Empty, line });
            }
            if self.is_word("type") && !self.ahead_is(1, "=") && matches!(self.ahead(1), T::Punct("{") | T::Punct("*")) {
                self.skip_piece();
                self.mark(from);
                return Ok(Stmt { kind: S::Empty, line });
            }
            self.mark_token(from);
            return self.statement();
        }
        if self.is_word("import") && !self.ahead_is(1, "(") && !self.ahead_is(1, ".") {
            return self.import();
        }
        self.statement()
    }

    /// Past `with { type: "json" }` after the module of an `import` or
    /// an `export ... from`. It begins with `{`. `with` may be on the next
    /// line, as a module has no `with` statement; the older `assert` must
    /// be on the module's line, so `assert(x)` below is a statement.
    fn attributes(&mut self) -> Kept<()> {
        let with = self.is_word("with") || (self.is_word("assert") && !self.tok().nl);
        if with && self.ahead_is(1, "{") {
            self.at += 1;
            self.skip_brackets()?;
        }
        Ok(())
    }

    fn import(&mut self) -> Kept<Stmt> {
        let line = self.line();
        let from = self.at;
        self.at += 1;
        if self.is_word("type") && !self.ahead_is(1, ",") && !self.ahead_word(1, "from") {
            self.skip_piece();
            self.mark(from);
            return Ok(Stmt { kind: S::Empty, line });
        }
        let mut imports = Vec::new();
        if let T::Str(module) = self.kind().clone() {
            self.at += 1;
            self.attributes()?;
            self.semi()?;
            return Ok(Stmt { kind: S::Import(imports, module), line });
        }
        loop {
            if self.eat("*") {
                if !self.eat_word("as") {
                    return keep(line, "`import *` with no `as`");
                }
                imports.push(Import::All(self.name()?));
            } else if self.eat("{") {
                let mut names = Vec::new();
                while !self.is("}") {
                    let type_only = self.is_word("type") && matches!(self.ahead(1), T::Name(_));
                    if type_only {
                        self.at += 1;
                    }
                    let name = self.property_name()?;
                    let local = if self.eat_word("as") { self.name()? } else { name.clone() };
                    if !type_only {
                        names.push((name, local));
                    }
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("}")?;
                imports.push(Import::Names(names));
            } else {
                imports.push(Import::Default(self.name()?));
            }
            if !self.eat(",") {
                break;
            }
        }
        if !self.eat_word("from") {
            return keep(line, "`import` with no `from`");
        }
        let module = match self.kind().clone() {
            T::Str(module) => module,
            other => return keep(line, format!("the name of a module was expected, and {} is here", describe(&other))),
        };
        self.at += 1;
        self.attributes()?;
        self.semi()?;
        Ok(Stmt { kind: S::Import(imports, module), line })
    }

    fn block(&mut self) -> Kept<Vec<Stmt>> {
        self.expect("{")?;
        let mut stmts = Vec::new();
        while !self.is("}") {
            if self.is_end() {
                return keep(self.line(), "a `{` with no `}`");
            }
            stmts.push(self.statement()?);
        }
        self.at += 1;
        Ok(stmts)
    }

    /// The body of `if`, `while`, `for`: a block, or one statement.
    fn body(&mut self) -> Kept<Vec<Stmt>> {
        if self.is("{") {
            return self.block();
        }
        Ok(vec![self.statement()?])
    }

    pub fn statement(&mut self) -> Kept<Stmt> {
        let line = self.line();
        let kind = match self.kind().clone() {
            T::Punct("{") => S::Block(self.block()?),
            T::Punct(";") => {
                self.at += 1;
                S::Empty
            }
            T::Name(word) => match word.as_str() {
                "const" if self.ahead_word(1, "enum") => {
                    self.not_erasable(line, "a `const enum`");
                    self.skip_piece();
                    S::Other("an `enum` of TypeScript".into())
                }
                "var" | "const" => {
                    self.at += 1;
                    let decl = if word == "var" { Decl::Var } else { Decl::Const };
                    let decls = self.declarators()?;
                    self.semi()?;
                    S::Var(decl, decls)
                }
                "let" if matches!(self.ahead(1), T::Name(_)) || self.ahead_is(1, "[") || self.ahead_is(1, "{") => {
                    self.at += 1;
                    let decls = self.declarators()?;
                    self.semi()?;
                    S::Var(Decl::Let, decls)
                }
                "if" => {
                    self.at += 1;
                    self.expect("(")?;
                    let test = self.expression()?;
                    self.expect(")")?;
                    let then = self.body()?;
                    let other = if self.eat_word("else") { Some(self.body()?) } else { None };
                    S::If(test, then, other)
                }
                "while" => {
                    self.at += 1;
                    self.expect("(")?;
                    let test = self.expression()?;
                    self.expect(")")?;
                    S::While(test, self.body()?)
                }
                "do" => {
                    self.at += 1;
                    let body = self.body()?;
                    if !self.eat_word("while") {
                        return keep(self.line(), "`do` with no `while`");
                    }
                    self.expect("(")?;
                    let test = self.expression()?;
                    self.expect(")")?;
                    self.eat(";");
                    S::DoWhile(body, test)
                }
                "for" => self.for_statement()?,
                "return" => {
                    self.at += 1;
                    let value = if self.is(";") || self.is("}") || self.tok().nl || self.is_end() { None } else { Some(self.expression()?) };
                    self.semi()?;
                    S::Return(value)
                }
                "break" | "continue" => {
                    self.at += 1;
                    let label = if !self.tok().nl && matches!(self.kind(), T::Name(_)) { Some(self.name()?) } else { None };
                    self.semi()?;
                    if word == "break" {
                        S::Break(label)
                    } else {
                        S::Continue(label)
                    }
                }
                "throw" => {
                    self.at += 1;
                    let value = self.expression()?;
                    self.semi()?;
                    S::Throw(value)
                }
                "try" => {
                    self.at += 1;
                    let body = self.block()?;
                    let mut catch = None;
                    if self.eat_word("catch") {
                        let binding = if self.eat("(") {
                            let pattern = self.pattern()?;
                            self.annotation()?;
                            self.expect(")")?;
                            Some(pattern)
                        } else {
                            None
                        };
                        catch = Some((binding, self.block()?));
                    }
                    let finally = if self.eat_word("finally") { Some(self.block()?) } else { None };
                    if catch.is_none() && finally.is_none() {
                        return keep(line, "`try` with neither `catch` nor `finally`");
                    }
                    S::Try(body, catch, finally)
                }
                "switch" => {
                    self.at += 1;
                    self.expect("(")?;
                    let value = self.expression()?;
                    self.expect(")")?;
                    self.expect("{")?;
                    let mut cases = Vec::new();
                    while !self.eat("}") {
                        let line = self.line();
                        let test = if self.eat_word("default") {
                            None
                        } else if self.eat_word("case") {
                            Some(self.expression()?)
                        } else {
                            return keep(line, format!("`case` was expected here, and {} is here", describe(self.kind())));
                        };
                        self.expect(":")?;
                        let mut body = Vec::new();
                        while !self.is_word("case") && !self.is_word("default") && !self.is("}") {
                            if self.is_end() {
                                return keep(line, "a `switch` with no `}`");
                            }
                            body.push(self.statement()?);
                        }
                        cases.push(Case { test, body, line });
                    }
                    S::Switch(value, cases)
                }
                "function" => S::Function(Rc::new(self.function(false, false)?)),
                "async" if self.ahead_word(1, "function") && !self.toks[self.at + 1].nl => {
                    self.at += 1;
                    S::Function(Rc::new(self.function(true, false)?))
                }
                "class" => S::Class(Rc::new(self.class()?)),
                "abstract" if self.ahead_word(1, "class") => {
                    let from = self.at;
                    self.at += 1;
                    self.mark(from);
                    // A class like any other, with the word blanked and
                    // its abstract members taken out (they are marked), so
                    // that a class that extends it finds it (audit
                    // convert-js-java-10).
                    S::Class(Rc::new(self.class()?))
                }
                "interface" if matches!(self.ahead(1), T::Name(_)) => {
                    let from = self.at;
                    self.at += 1;
                    let name = self.name()?;
                    let generic = self.is("<");
                    if generic {
                        self.skip_angles()?;
                    }
                    let mut extends = false;
                    if self.eat_word("extends") {
                        extends = true;
                        loop {
                            self.ty()?;
                            if !self.eat(",") {
                                break;
                            }
                        }
                    }
                    let body = self.object_type()?;
                    self.mark(from);
                    match body {
                        TyAnn::Object(fields) if !generic && !extends => S::Interface(name, fields),
                        _ => S::TypeAlias(name, TyAnn::Other("an interface that is generic, extends another, or has methods".into())),
                    }
                }
                "type" if matches!(self.ahead(1), T::Name(_)) && !self.toks[self.at + 1].nl => {
                    let from = self.at;
                    self.at += 1;
                    let name = self.name()?;
                    let generic = self.is("<");
                    if generic {
                        self.skip_angles()?;
                    }
                    self.expect("=")?;
                    let ty = self.ty()?;
                    self.eat(";");
                    self.mark(from);
                    match ty {
                        TyAnn::Object(fields) if !generic => S::Interface(name, fields),
                        other if !generic => S::TypeAlias(name, other),
                        _ => S::TypeAlias(name, TyAnn::Other("a generic type".into())),
                    }
                }
                "declare" if !self.toks[self.at + 1].nl && matches!(self.ahead(1), T::Name(_)) => {
                    let from = self.at;
                    self.skip_piece();
                    self.mark(from);
                    S::Empty
                }
                "enum" => {
                    self.not_erasable(line, "an `enum`");
                    self.at += 1;
                    self.name()?;
                    self.skip_brackets()?;
                    S::Other("an `enum` of TypeScript".into())
                }
                "namespace" | "module" if matches!(self.ahead(1), T::Name(_)) && !self.toks[self.at + 1].nl => {
                    self.not_erasable(line, "a `namespace`");
                    self.at += 2;
                    self.skip_brackets()?;
                    S::Other("a `namespace` of TypeScript".into())
                }
                "with" => return keep(line, "`with`, which Zeno does not have"),
                "debugger" => {
                    self.at += 1;
                    self.semi()?;
                    S::Other("`debugger`".into())
                }
                "import" if !self.ahead_is(1, "(") && !self.ahead_is(1, ".") => return keep(line, "an `import` inside a block"),
                _ if matches!(self.ahead(1), T::Punct(":")) && !RESERVED.contains(&word.as_str()) => {
                    self.at += 2;
                    let inner = self.statement()?;
                    let _ = inner;
                    S::Other(format!("the label `{word}`"))
                }
                _ => {
                    let value = self.expression()?;
                    self.semi()?;
                    S::Expr(value)
                }
            },
            T::Punct("@") => return keep(line, "a decorator"),
            _ => {
                let value = self.expression()?;
                self.semi()?;
                S::Expr(value)
            }
        };
        Ok(Stmt { kind, line })
    }

    fn declarators(&mut self) -> Kept<Vec<Declarator>> {
        let mut decls = Vec::new();
        loop {
            let target = self.pattern()?;
            if self.is("!") {
                let at = self.at;
                self.at += 1;
                self.mark_token(at);
            }
            let ann = self.annotation()?;
            let init = if self.eat("=") { Some(self.assignment(false)?) } else { None };
            decls.push(Declarator { target, ann, init });
            if !self.eat(",") {
                return Ok(decls);
            }
        }
    }

    /// The `for (...)` of each kind.
    fn for_statement(&mut self) -> Kept<S> {
        let line = self.line();
        self.at += 1;
        if self.is_word("await") {
            return keep(line, "`for await`");
        }
        self.expect("(")?;
        let decl = match self.kind() {
            T::Name(word) if word == "const" => Some(Decl::Const),
            T::Name(word) if word == "var" => Some(Decl::Var),
            T::Name(word) if word == "let" && (matches!(self.ahead(1), T::Name(_)) || self.ahead_is(1, "[") || self.ahead_is(1, "{")) => Some(Decl::Let),
            _ => None,
        };
        // `for (const x of xs)` and `for (const k in o)`.
        let save = self.at;
        if decl.is_some() {
            self.at += 1;
        }
        if let Ok(pattern) = self.pattern() {
            if self.eat_word("of") {
                let list = self.assignment(false)?;
                self.expect(")")?;
                return Ok(S::ForOf(decl, pattern, list, self.body()?));
            }
            if self.eat_word("in") {
                let object = self.expression()?;
                self.expect(")")?;
                return Ok(S::ForIn(decl, pattern, object, self.body()?));
            }
        }
        self.at = save;
        let init = if self.is(";") {
            None
        } else if let Some(decl) = decl {
            self.at += 1;
            let decls = self.declarators()?;
            Some(Box::new(Stmt { kind: S::Var(decl, decls), line }))
        } else {
            Some(Box::new(Stmt { kind: S::Expr(self.expression()?), line }))
        };
        self.expect(";")?;
        let test = if self.is(";") { None } else { Some(self.expression()?) };
        self.expect(";")?;
        let update = if self.is(")") { None } else { Some(self.expression()?) };
        self.expect(")")?;
        Ok(S::For(init, test, update, self.body()?))
    }

    fn pattern(&mut self) -> Kept<Pattern> {
        let line = self.line();
        match self.kind().clone() {
            T::Name(name) if !RESERVED.contains(&name.as_str()) || name == "let" => {
                self.at += 1;
                Ok(Pattern::Name(name))
            }
            T::Punct("[") => {
                self.at += 1;
                let mut items = Vec::new();
                while !self.is("]") {
                    if self.is(",") {
                        self.at += 1;
                        items.push(None);
                        continue;
                    }
                    if self.eat("...") {
                        self.pattern()?;
                        items.push(Some(Pattern::Other("`...` in a pattern".into())));
                    } else {
                        let mut item = self.pattern()?;
                        if self.eat("=") {
                            self.assignment(false)?;
                            item = Pattern::Other("a default in a pattern".into());
                        }
                        items.push(Some(item));
                    }
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("]")?;
                Ok(Pattern::Array(items))
            }
            T::Punct("{") => {
                self.at += 1;
                let mut fields = Vec::new();
                while !self.is("}") {
                    if self.eat("...") {
                        self.pattern()?;
                        fields.push(("...".to_string(), Pattern::Other("`...` in a pattern".into())));
                    } else {
                        let key = self.property_name()?;
                        let mut value = if self.eat(":") { self.pattern()? } else { Pattern::Name(key.clone()) };
                        if self.eat("=") {
                            self.assignment(false)?;
                            value = Pattern::Other("a default in a pattern".into());
                        }
                        fields.push((key, value));
                    }
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("}")?;
                Ok(Pattern::Object(fields))
            }
            other => keep(line, format!("a name was expected here, and {} is here", describe(&other))),
        }
    }

    fn params(&mut self, in_constructor: bool) -> Kept<Vec<Param>> {
        self.expect("(")?;
        let mut params = Vec::new();
        while !self.is(")") {
            let line = self.line();
            let mut field = false;
            while in_constructor && matches!(self.kind(), T::Name(word) if matches!(word.as_str(), "public" | "private" | "protected" | "readonly" | "override")) && matches!(self.ahead(1), T::Name(_) | T::Punct("{") | T::Punct("[")) {
                field = true;
                self.at += 1;
            }
            if field {
                self.not_erasable(line, "a parameter that is also a field");
            }
            if self.is_word("this") && self.ahead_is(1, ":") {
                return keep(line, "a `this` parameter");
            }
            let rest = self.eat("...");
            let pattern = self.pattern()?;
            let optional = if self.is("?") {
                let at = self.at;
                self.at += 1;
                self.mark_token(at);
                true
            } else {
                false
            };
            let ann = self.annotation()?;
            let default = if self.eat("=") { Some(self.assignment(false)?) } else { None };
            params.push(Param { pattern, ann, default, rest, optional, field });
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        Ok(params)
    }

    /// `function name(...) { }`, at `function`.
    fn function(&mut self, is_async: bool, expression: bool) -> Kept<Func> {
        let line = self.line();
        self.at += 1;
        let generator = self.eat("*");
        let name = if matches!(self.kind(), T::Name(_)) { Some(self.name()?) } else { None };
        if name.is_none() && !expression {
            return keep(line, "a function with no name");
        }
        let generic = self.type_parameters()?;
        let params = self.params(false)?;
        let ret = self.annotation()?;
        if !self.is("{") {
            // A declaration of an overload, in TypeScript: no body.
            let from = self.toks.iter().rposition(|tok| tok.line == line && matches!(&tok.kind, T::Name(word) if word == "function")).unwrap_or(self.at);
            self.semi()?;
            self.mark(from);
            return Ok(Func { name, params, ret, body: Body::Block(Vec::new()), arrow: false, is_async, generator, generic: true, line });
        }
        let body = self.block()?;
        Ok(Func { name, params, ret, body: Body::Block(body), arrow: false, is_async, generator, generic, line })
    }

    fn class(&mut self) -> Kept<Class> {
        let line = self.line();
        self.at += 1;
        let name = self.name()?;
        let generic = self.type_parameters()?;
        let mut extends = false;
        if self.eat_word("extends") {
            extends = true;
            self.call_or_member()?;
            if self.is("<") {
                let from = self.at;
                self.skip_angles()?;
                self.mark(from);
            }
        }
        let mut implements = Vec::new();
        if self.is_word("implements") {
            let from = self.at;
            self.at += 1;
            loop {
                if let TyAnn::Name(name, _) = self.ty()? {
                    implements.push(name);
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.mark(from);
        }
        self.expect("{")?;
        let mut members = Vec::new();
        while !self.eat("}") {
            if self.is_end() {
                return keep(line, "a class with no `}`");
            }
            if self.eat(";") {
                continue;
            }
            members.push(self.member()?);
        }
        Ok(Class { name, extends, implements, generic, members, line })
    }

    fn member(&mut self) -> Kept<Member> {
        let line = self.line();
        let mut is_static = false;
        // The words in front: `static`, and TypeScript's, which are blanked.
        loop {
            match self.kind().clone() {
                T::Name(word)
                    if matches!(word.as_str(), "static" | "public" | "private" | "protected" | "readonly" | "abstract" | "override" | "declare" | "async" | "accessor")
                        && !matches!(self.ahead(1), T::Punct("(") | T::Punct("=") | T::Punct(";") | T::Punct(":") | T::Punct("?") | T::Punct("<"))
                        && !(self.ahead(1) == &T::Punct("}")) =>
                {
                    if word == "static" {
                        is_static = true;
                        if self.ahead_is(1, "{") {
                            self.at += 1;
                            self.skip_brackets()?;
                            return Ok(Member::Other("a `static` block".into(), line));
                        }
                    } else if word == "async" {
                        self.at += 1;
                        let name = self.property_name()?;
                        self.skip_brackets_or_angles()?;
                        self.skip_brackets()?;
                        return Ok(Member::Other(format!("the `async` method `{name}`"), line));
                    } else if word == "declare" || word == "abstract" {
                        let at = self.at;
                        self.at += 1;
                        self.mark_token(at);
                        let rest = self.at;
                        while !self.is(";") && !self.tok().nl || self.at == rest {
                            if self.is_end() {
                                break;
                            }
                            self.at += 1;
                        }
                        self.eat(";");
                        self.mark(at);
                        return Ok(Member::Other(format!("`{word}` in a class"), line));
                    } else if word == "accessor" {
                        return keep(line, "an `accessor` field");
                    } else {
                        let at = self.at;
                        self.mark_token(at);
                    }
                    self.at += 1;
                }
                _ => break,
            }
        }
        // A generator method is kept, with its types marked so that the
        // block runs as JavaScript (audit convert-js-java-27).
        if self.eat("*") {
            if self.is("[") {
                self.skip_brackets()?;
            } else {
                self.property_name()?;
            }
            self.type_parameters()?;
            self.params(false)?;
            self.annotation()?;
            self.skip_brackets()?;
            return Ok(Member::Other("a generator method".to_string(), line));
        }
        if let T::Private(name) = self.kind().clone() {
            self.at += 1;
            if self.is("(") {
                self.skip_brackets()?;
                self.annotation()?;
                self.skip_brackets()?;
            } else {
                self.annotation()?;
                if self.eat("=") {
                    self.assignment(false)?;
                }
                self.semi()?;
            }
            return Ok(Member::Other(format!("the private member `#{name}`"), line));
        }
        if (self.is_word("get") || self.is_word("set")) && matches!(self.ahead(1), T::Name(_) | T::Str(_) | T::Private(_)) {
            let word = self.name()?;
            let name = match self.kind().clone() {
                T::Private(name) => {
                    self.at += 1;
                    format!("#{name}")
                }
                _ => self.property_name()?,
            };
            self.params(false)?;
            self.annotation()?;
            self.block()?;
            return Ok(Member::Other(format!("the {word}ter `{name}`"), line));
        }
        if self.is("[") {
            self.skip_brackets()?;
            if self.is("(") {
                self.skip_brackets()?;
                self.annotation()?;
                self.skip_brackets()?;
            } else {
                self.annotation()?;
                if self.eat("=") {
                    self.assignment(false)?;
                }
                self.semi()?;
            }
            return Ok(Member::Other("a member with a name worked out".into(), line));
        }
        let name = self.property_name()?;
        if name == "constructor" && self.is("(") {
            let params = self.params(true)?;
            let body = self.block()?;
            return Ok(Member::Constructor(Rc::new(Func {
                name: Some(name),
                params,
                ret: None,
                body: Body::Block(body),
                arrow: false,
                is_async: false,
                generator: false,
                generic: false,
                line,
            })));
        }
        let optional = if self.is("?") || self.is("!") {
            let at = self.at;
            self.at += 1;
            self.mark_token(at);
            true
        } else {
            false
        };
        if self.is("(") || self.is("<") {
            let generic = self.type_parameters()?;
            let params = self.params(false)?;
            let ret = self.annotation()?;
            if !self.is("{") {
                let from = self.toks[..self.at].iter().rposition(|tok| tok.line == line && tok.col <= self.toks[self.at].col).unwrap_or(self.at);
                self.semi()?;
                self.mark(from);
                return Ok(Member::Other(format!("the overload of `{name}`"), line));
            }
            let body = self.block()?;
            let func = Func { name: Some(name.clone()), params, ret, body: Body::Block(body), arrow: false, is_async: false, generator: false, generic, line };
            return Ok(Member::Method { name, func: Rc::new(func), is_static, line });
        }
        let ann = self.annotation()?;
        let init = if self.eat("=") { Some(self.assignment(false)?) } else { None };
        self.semi()?;
        Ok(Member::Field { name, ann, init, is_static, optional, line })
    }

    // -------------------------------------------------------------- Expressions

    pub fn expression(&mut self) -> Kept<Expr> {
        let first = self.assignment(false)?;
        if !self.is(",") {
            return Ok(first);
        }
        let line = first.line;
        let mut items = vec![first];
        while self.eat(",") {
            items.push(self.assignment(false)?);
        }
        Ok(Expr { kind: E::Other("the comma operator".into(), items), line })
    }

    /// Tries to read an arrow function here; `None`, and nothing read, if
    /// there is none.
    fn arrow(&mut self) -> Kept<Option<Expr>> {
        let line = self.line();
        let save = self.at;
        let types = self.types.len();
        let mut is_async = false;
        if self.is_word("async") && !self.toks[self.at + 1].nl && (matches!(self.ahead(1), T::Name(_)) || self.ahead_is(1, "(") || self.ahead_is(1, "<")) {
            is_async = true;
            self.at += 1;
        }
        let params = if matches!(self.kind(), T::Name(name) if !RESERVED.contains(&name.as_str())) && self.ahead_is(1, "=>") {
            let name = self.name()?;
            vec![Param { pattern: Pattern::Name(name), ann: None, default: None, rest: false, optional: false, field: false }]
        } else if self.is("(") || (self.is("<") && self.ts) {
            let tried = (|| -> Kept<(bool, Vec<Param>, Option<TyAnn>)> {
                let generic = self.type_parameters()?;
                let params = self.params(false)?;
                let ret = self.annotation()?;
                if !self.is("=>") || self.tok().nl {
                    return keep(line, "not an arrow");
                }
                Ok((generic, params, ret))
            })();
            match tried {
                Ok((generic, params, ret)) => {
                    self.expect("=>")?;
                    let body = if self.is("{") { Body::Block(self.block()?) } else { Body::Expr(Box::new(self.assignment(false)?)) };
                    let func = Func { name: None, params, ret, body, arrow: true, is_async, generator: false, generic, line };
                    return Ok(Some(Expr { kind: E::Func(Rc::new(func)), line }));
                }
                Err(_) => {
                    self.at = save;
                    self.types.truncate(types);
                    return Ok(None);
                }
            }
        } else {
            self.at = save;
            return Ok(None);
        };
        self.expect("=>")?;
        let body = if self.is("{") { Body::Block(self.block()?) } else { Body::Expr(Box::new(self.assignment(false)?)) };
        let func = Func { name: None, params, ret: None, body, arrow: true, is_async, generator: false, generic: false, line };
        Ok(Some(Expr { kind: E::Func(Rc::new(func)), line }))
    }

    /// An assignment, an arrow function or a conditional. `no_in` is for
    /// the first part of a `for`, where `in` ends the value.
    fn assignment(&mut self, no_in: bool) -> Kept<Expr> {
        if let Some(arrow) = self.arrow()? {
            return Ok(arrow);
        }
        if self.is_word("yield") {
            let line = self.line();
            self.at += 1;
            if !self.tok().nl && !self.is(")") && !self.is("]") && !self.is("}") && !self.is(",") && !self.is(";") {
                self.eat("*");
                self.assignment(no_in)?;
            }
            return Ok(Expr { kind: E::Other("`yield`".into(), Vec::new()), line });
        }
        let target = self.conditional(no_in)?;
        let op = match self.kind() {
            T::Punct(op) if ASSIGN_OPS.contains(op) => *op,
            _ => return Ok(target),
        };
        self.at += 1;
        let value = self.assignment(no_in)?;
        let line = target.line;
        Ok(Expr { kind: E::Assign(op, Box::new(target), Box::new(value)), line })
    }

    fn conditional(&mut self, no_in: bool) -> Kept<Expr> {
        let test = self.binary(0, no_in)?;
        if !self.is("?") {
            return Ok(test);
        }
        self.at += 1;
        let yes = self.assignment(false)?;
        self.expect(":")?;
        let no = self.assignment(no_in)?;
        let line = test.line;
        Ok(Expr { kind: E::Cond(Box::new(test), Box::new(yes), Box::new(no)), line })
    }

    fn binary_level(&self, no_in: bool) -> Option<(&'static str, u8)> {
        let op: &'static str = match self.kind() {
            T::Punct(op) => op,
            T::Name(word) if word == "instanceof" => "instanceof",
            T::Name(word) if word == "in" && !no_in => "in",
            T::Name(word) if (word == "as" || word == "satisfies") && !self.tok().nl => {
                return Some((if word == "as" { "as" } else { "satisfies" }, 8));
            }
            _ => return None,
        };
        let level = match op {
            "??" => 1,
            "||" => 2,
            "&&" => 3,
            "|" => 4,
            "^" => 5,
            "&" => 6,
            "==" | "!=" | "===" | "!==" => 7,
            "<" | ">" | "<=" | ">=" | "instanceof" | "in" => 8,
            "<<" | ">>" | ">>>" => 9,
            "+" | "-" => 10,
            "*" | "/" | "%" => 11,
            "**" => 12,
            _ => return None,
        };
        Some((op, level))
    }

    fn binary(&mut self, min: u8, no_in: bool) -> Kept<Expr> {
        let mut left = self.unary()?;
        while let Some((op, level)) = self.binary_level(no_in) {
            if level <= min && !(op == "**" && level == min && min == 12) {
                break;
            }
            if level < min + 1 {
                break;
            }
            let line = left.line;
            self.at += 1;
            if op == "as" || op == "satisfies" {
                let from = self.at - 1;
                let ty = if self.is_word("const") {
                    self.at += 1;
                    TyAnn::Other("`as const`".into())
                } else {
                    self.ty()?
                };
                self.mark(from);
                left = Expr { kind: E::As(Box::new(left), ty), line };
                continue;
            }
            // `**` goes from the right.
            let right = if op == "**" { self.binary(level - 1, no_in)? } else { self.binary(level, no_in)? };
            left = Expr { kind: E::Binary(op, Box::new(left), Box::new(right)), line };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Kept<Expr> {
        let line = self.line();
        let op: Option<&'static str> = match self.kind() {
            T::Punct(op @ ("!" | "-" | "+" | "~")) => Some(op),
            T::Name(word) if matches!(word.as_str(), "typeof" | "void" | "delete") => Some(match word.as_str() {
                "typeof" => "typeof",
                "void" => "void",
                _ => "delete",
            }),
            T::Name(word) if word == "await" => Some("await"),
            _ => None,
        };
        if let Some(op) = op {
            self.at += 1;
            let value = self.unary()?;
            if op == "-" {
                if let E::Num(number, whole) = value.kind {
                    return Ok(Expr { kind: E::Num(-number, whole), line });
                }
            }
            if self.is("**") {
                return keep(line, "`**` after a sign, which JavaScript does not allow");
            }
            return Ok(Expr { kind: E::Unary(op, Box::new(value)), line });
        }
        if self.is("++") || self.is("--") {
            let op = if self.is("++") { "++" } else { "--" };
            self.at += 1;
            let value = self.unary()?;
            return Ok(Expr { kind: E::Update(op, true, Box::new(value)), line });
        }
        if self.is("<") && self.ts {
            // `<T>x`, the old way of `x as T`.
            let from = self.at;
            self.skip_angles()?;
            self.mark(from);
            let value = self.unary()?;
            return Ok(Expr { kind: E::As(Box::new(value), TyAnn::Other("a cast".into())), line });
        }
        let value = self.postfix()?;
        Ok(value)
    }

    fn postfix(&mut self) -> Kept<Expr> {
        let value = self.call_or_member()?;
        if (self.is("++") || self.is("--")) && !self.tok().nl {
            let op = if self.is("++") { "++" } else { "--" };
            self.at += 1;
            let line = value.line;
            return Ok(Expr { kind: E::Update(op, false, Box::new(value)), line });
        }
        Ok(value)
    }

    fn arguments(&mut self) -> Kept<Vec<Expr>> {
        self.expect("(")?;
        let mut args = Vec::new();
        while !self.is(")") {
            if self.eat("...") {
                let line = self.line();
                let value = self.assignment(false)?;
                args.push(Expr { kind: E::Spread(Box::new(value)), line });
            } else {
                args.push(self.assignment(false)?);
            }
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        Ok(args)
    }

    fn call_or_member(&mut self) -> Kept<Expr> {
        let line = self.line();
        let mut value = if self.is_word("new") {
            self.at += 1;
            if self.eat(".") {
                self.name()?;
                Expr { kind: E::Other("`new.target`".into(), Vec::new()), line }
            } else {
                let callee = self.member_only()?;
                if self.is("<") && self.ts {
                    let from = self.at;
                    self.skip_angles()?;
                    self.mark(from);
                }
                let args = if self.is("(") { self.arguments()? } else { Vec::new() };
                Expr { kind: E::New(Box::new(callee), args), line }
            }
        } else {
            self.primary()?
        };
        loop {
            let line = value.line;
            if self.is(".") {
                self.at += 1;
                if let T::Private(name) = self.kind().clone() {
                    self.at += 1;
                    value = Expr { kind: E::Other(format!("the private field `#{name}`"), vec![value]), line };
                    continue;
                }
                let name = self.property_name()?;
                value = Expr { kind: E::Member(Box::new(value), name), line };
            } else if self.is("?.") {
                self.at += 1;
                if self.is("(") {
                    self.arguments()?;
                } else if self.eat("[") {
                    self.expression()?;
                    self.expect("]")?;
                } else {
                    self.property_name()?;
                }
                value = Expr { kind: E::Other("`?.`".into(), vec![value]), line };
            } else if self.is("[") {
                self.at += 1;
                let index = self.expression()?;
                self.expect("]")?;
                value = Expr { kind: E::Index(Box::new(value), Box::new(index)), line };
            } else if self.is("(") {
                let args = self.arguments()?;
                value = Expr { kind: E::Call(Box::new(value), args), line };
            } else if matches!(self.kind(), T::Template(_)) {
                self.at += 1;
                value = Expr { kind: E::Other("a tagged template".into(), vec![value]), line };
            } else if self.is("!") && self.ts && !self.tok().nl && !self.ahead_is(1, "=") && !self.ahead_is(1, "==") {
                let at = self.at;
                self.at += 1;
                self.mark_token(at);
                value = Expr { kind: E::NonNull(Box::new(value)), line };
            } else if self.is("<") && self.ts && self.generic_call_follows() {
                let from = self.at;
                self.skip_angles()?;
                self.mark(from);
            } else {
                return Ok(value);
            }
        }
    }

    /// Whether `<` here begins the types of a call, `f<number>(x)`.
    fn generic_call_follows(&self) -> bool {
        let mut depth = 0;
        let mut at = self.at;
        while at < self.toks.len() {
            match &self.toks[at].kind {
                T::Punct("<") => depth += 1,
                T::Punct(">") => {
                    depth -= 1;
                    if depth == 0 {
                        return matches!(self.toks.get(at + 1).map(|tok| &tok.kind), Some(T::Punct("(")));
                    }
                }
                T::Name(_) | T::Punct(",") | T::Punct("[") | T::Punct("]") | T::Punct("|") | T::Punct(".") => {}
                _ => return false,
            }
            at += 1;
        }
        false
    }

    /// What follows `new`: a name and its fields, without a call.
    fn member_only(&mut self) -> Kept<Expr> {
        let mut value = self.primary()?;
        while self.is(".") {
            self.at += 1;
            let line = value.line;
            let name = self.property_name()?;
            value = Expr { kind: E::Member(Box::new(value), name), line };
        }
        Ok(value)
    }

    fn primary(&mut self) -> Kept<Expr> {
        let line = self.line();
        let kind = match self.kind().clone() {
            T::Num(value, whole) => {
                self.at += 1;
                E::Num(value, whole)
            }
            T::Str(text) => {
                self.at += 1;
                E::Str(text)
            }
            T::Template(parts) => {
                self.at += 1;
                let mut out = Vec::new();
                for part in parts {
                    match part {
                        TPart::Text(text) => out.push(TPartE::Text(text)),
                        TPart::Code(mut toks) => {
                            let end = toks.last().map(|tok| tok.end).unwrap_or(0);
                            toks.push(Tok { kind: T::End, line, col: 0, start: end, end, nl: true });
                            let mut inner = Parser::new(toks, self.ts);
                            let value = inner.expression()?;
                            if !inner.is_end() {
                                return keep(line, "a `${ }` that holds more than one value");
                            }
                            self.types.extend(inner.types);
                            if let Some(found) = inner.not_erasable {
                                self.not_erasable.get_or_insert(found);
                            }
                            out.push(TPartE::Code(value));
                        }
                    }
                }
                E::Template(out)
            }
            T::Regex => {
                self.at += 1;
                E::Other("a regular expression".into(), Vec::new())
            }
            T::BigInt => {
                self.at += 1;
                E::Other("a `BigInt`, which Zeno does not have".into(), Vec::new())
            }
            T::Punct("(") => {
                self.at += 1;
                let value = self.expression()?;
                self.expect(")")?;
                return Ok(value);
            }
            T::Punct("[") => {
                self.at += 1;
                let mut items = Vec::new();
                while !self.is("]") {
                    if self.is(",") {
                        return keep(line, "a list with a hole in it");
                    }
                    if self.eat("...") {
                        let line = self.line();
                        let value = self.assignment(false)?;
                        items.push(Expr { kind: E::Spread(Box::new(value)), line });
                    } else {
                        items.push(self.assignment(false)?);
                    }
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("]")?;
                E::Array(items)
            }
            T::Punct("{") => {
                self.at += 1;
                let mut props = Vec::new();
                while !self.is("}") {
                    let line = self.line();
                    if self.eat("...") {
                        props.push(Prop::Spread(self.assignment(false)?));
                    } else if self.is("[") {
                        self.at += 1;
                        let key = self.assignment(false)?;
                        self.expect("]")?;
                        if self.is("(") {
                            self.params(false)?;
                            self.block()?;
                            props.push(Prop::Other("a method with a name worked out".into()));
                        } else {
                            self.expect(":")?;
                            props.push(Prop::Computed(key, self.assignment(false)?));
                        }
                    } else if (self.is_word("get") || self.is_word("set") || self.is_word("async")) && matches!(self.ahead(1), T::Name(_) | T::Str(_)) {
                        let word = self.name()?;
                        self.property_name()?;
                        self.params(false)?;
                        self.annotation()?;
                        self.block()?;
                        props.push(Prop::Other(format!("`{word}` in an object")));
                    } else if self.is("*") {
                        return keep(line, "a generator in an object");
                    } else {
                        let key = self.property_name()?;
                        if self.is("(") || self.is("<") {
                            self.type_parameters()?;
                            self.params(false)?;
                            self.annotation()?;
                            self.block()?;
                            props.push(Prop::Other(format!("the method `{key}` in an object")));
                        } else if self.eat(":") {
                            props.push(Prop::Field(key, self.assignment(false)?));
                        } else if self.eat("=") {
                            return keep(line, "`=` in an object");
                        } else {
                            props.push(Prop::Field(key.clone(), Expr { kind: E::Name(key), line }));
                        }
                    }
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("}")?;
                E::Object(props)
            }
            T::Name(word) => match word.as_str() {
                "function" => E::Func(Rc::new(self.function(false, true)?)),
                "async" if self.ahead_word(1, "function") => {
                    self.at += 1;
                    E::Func(Rc::new(self.function(true, true)?))
                }
                "class" => {
                    self.at += 1;
                    if matches!(self.kind(), T::Name(name) if name != "extends") {
                        self.at += 1;
                    }
                    if self.eat_word("extends") {
                        self.call_or_member()?;
                    }
                    self.skip_brackets()?;
                    E::Other("a class as a value".into(), Vec::new())
                }
                "true" | "false" => {
                    self.at += 1;
                    E::Bool(word == "true")
                }
                "null" => {
                    self.at += 1;
                    E::Null
                }
                "undefined" => {
                    self.at += 1;
                    E::Undefined
                }
                "this" => {
                    self.at += 1;
                    E::This
                }
                "super" => {
                    self.at += 1;
                    E::Other("`super`".into(), Vec::new())
                }
                "import" => {
                    self.at += 1;
                    E::Other("`import( )`".into(), Vec::new())
                }
                _ if RESERVED.contains(&word.as_str()) && !matches!(word.as_str(), "let" | "yield" | "await") => {
                    return keep(line, format!("`{word}` where a value was expected"));
                }
                _ => {
                    self.at += 1;
                    E::Name(word)
                }
            },
            T::Private(name) => return keep(line, format!("`#{name}` outside a class")),
            other => return keep(line, format!("a value was expected here, and {} is here", describe(&other))),
        };
        Ok(Expr { kind, line })
    }
}

pub fn describe(kind: &T) -> String {
    match kind {
        T::Name(name) => format!("`{name}`"),
        T::Num(..) => "a number".into(),
        T::Str(_) => "a text".into(),
        T::Template(_) => "a template literal".into(),
        T::Regex => "a regular expression".into(),
        T::BigInt => "a `BigInt`".into(),
        T::Private(name) => format!("`#{name}`"),
        T::Punct(punct) => format!("`{punct}`"),
        T::End => "the end of the file".into(),
    }
}

/// The file's text with TypeScript's types made blanks, as Node runs a
/// file of TypeScript: every line stays where it was.
#[cfg(test)]
pub fn stripped(source: &str, spans: &[(usize, usize)]) -> String {
    let mut bytes = source.as_bytes().to_vec();
    for (start, end) in spans {
        for at in *start..(*end).min(bytes.len()) {
            if bytes[at] != b'\n' && bytes[at] != b'\r' {
                bytes[at] = b' ';
            }
        }
    }
    // A blank never cuts a character: a span begins and ends at a token.
    let text = String::from_utf8_lossy(&bytes).into_owned();
    // What was `x: number` is `x        `: blanks at the end go.
    text.lines().map(|line| line.trim_end()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str, ts: bool) -> Parsed {
        let lexed = lex(source).expect("lexes");
        parse(&lexed, ts)
    }

    #[test]
    fn convert_js_reads_pieces() {
        let parsed = read("const a = 1\nfunction f(x) {\n  return x * 2\n}\nconsole.log(f(a))\n", false);
        assert_eq!(parsed.pieces.len(), 3);
        assert!(parsed.pieces.iter().all(|piece| piece.stmt.is_ok()));
        assert_eq!(parsed.pieces[1].end_line, 4);
    }

    #[test]
    fn convert_js_regex_and_division() {
        let lexed = lex("const a = b / c / d\nconst r = /a\\/b/g.test(s)\n").expect("lexes");
        assert!(lexed.toks.iter().any(|tok| tok.kind == T::Regex));
        assert_eq!(lexed.toks.iter().filter(|tok| tok.kind == T::Punct("/")).count(), 2);
        // A keyword after a dot is a field's name, so the `/` after it divides.
        let lexed = lex("const o = { for: 6, return: 4 }\nconsole.log(o.for / 2, o?.return / 2)\n").expect("lexes");
        assert!(!lexed.toks.iter().any(|tok| tok.kind == T::Regex));
        assert_eq!(lexed.toks.iter().filter(|tok| tok.kind == T::Punct("/")).count(), 2);
    }

    #[test]
    fn convert_js_an_export_list_over_many_lines_is_one_piece() {
        let parsed = read("const a = 1\nexport {\n  a as default,\n  a,\n}\nexport * as m from './m.js'\nexport { a as b } from './n.js'\nconsole.log(a)\n", false);
        assert_eq!(parsed.pieces.len(), 5);
        assert!(parsed.pieces.iter().all(|piece| piece.stmt.is_ok()));
        assert_eq!((parsed.pieces[1].line, parsed.pieces[1].end_line), (2, 5));
        let Ok(Stmt { kind: S::Import(items, module), .. }) = &parsed.pieces[2].stmt else { panic!("{:?}", parsed.pieces[2]) };
        assert!(items.is_empty() && module == "./m.js");
        // `assert(x)` on the next line is its own; `with { }` there is not.
        let parsed = read("export { a } from './m.js'\nassert(a)\nimport b from './b.json' with { type: 'json' }\nimport c from './c.js'\nassert(c)\nimport d from './d.json'\nwith { type: 'json' }\nimport './e.json' with { type: 'json' }\nimport './f.json'\nwith { type: 'json' }\n", false);
        assert_eq!(parsed.pieces.len(), 8);
        assert!(parsed.pieces.iter().all(|piece| piece.stmt.is_ok()));
        // A line end inside a `/* */` comment ends the line too.
        let parsed = read("export { a } from './m.js' /*\n*/ assert\n{ console.log(a) }\n", false);
        assert_eq!(parsed.pieces.len(), 3);
        assert!(parsed.pieces.iter().all(|piece| piece.stmt.is_ok()));
        // A template after a line end is still the tagged template's.
        let parsed = read("const v = tag /*\n*/ `x`\nconst w = tag\n`y`\n", false);
        assert_eq!(parsed.pieces.len(), 2);
        assert!(parsed.pieces.iter().all(|piece| piece.stmt.is_ok()));
    }

    #[test]
    fn convert_js_template() {
        let parsed = read("const s = `a ${b + 1} c ${`d${e}`}`\n", false);
        let Ok(Stmt { kind: S::Var(_, decls), .. }) = &parsed.pieces[0].stmt else { panic!() };
        let Some(Expr { kind: E::Template(parts), .. }) = &decls[0].init else { panic!() };
        assert_eq!(parts.len(), 5);
    }

    #[test]
    fn convert_js_types_are_blanked() {
        let source = "function f(a: number, b?: string): Map<string, number[]> {\n  return new Map<string, number[]>()\n}\ninterface P {\n  x: number\n}\nconst p = {} as P\n";
        let parsed = read(source, true);
        assert!(parsed.pieces.iter().all(|piece| piece.stmt.is_ok()), "{:?}", parsed.pieces);
        let text = stripped(source, &parsed.types);
        let squeezed: Vec<String> = text.lines().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        assert_eq!(squeezed.join("\n"), "function f(a , b ) {\nreturn new Map ()\n}\n\n\n\nconst p = {}");
    }

    #[test]
    fn convert_js_arrows() {
        let parsed = read("const f = (a, b) => a + b\nconst g = async x => { return x }\nconst h = (a) ? b : c\n", false);
        assert!(parsed.pieces.iter().all(|piece| piece.stmt.is_ok()));
        let Ok(Stmt { kind: S::Var(_, decls), .. }) = &parsed.pieces[2].stmt else { panic!() };
        assert!(matches!(decls[0].init.as_ref().unwrap().kind, E::Cond(..)));
    }

    #[test]
    fn convert_js_unread_piece_ends_at_the_margin() {
        let parsed = read("const a = 1\nconst b = @@\nconsole.log(a)\n", false);
        assert_eq!(parsed.pieces.len(), 3);
        assert!(parsed.pieces[1].stmt.is_err());
        assert!(parsed.pieces[2].stmt.is_ok());
    }
}
