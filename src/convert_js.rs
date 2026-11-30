//! Reading JavaScript for `zeno convert` (docs/plan-convert-js.md).
//!
//! This is the first part of the converter for JavaScript: the file is
//! read into tokens and cut into its pieces, the statements at its left
//! margin, as the readers of Python (`convert_python.rs`) and of C
//! (`convert_c.rs`) do. It is read by hand, with no library, for the
//! reason in decision 62.2.
//!
//! Two things make JavaScript harder to cut than Python or C:
//!
//! - **A `/` is a division or the start of a pattern** (a regular
//!   expression), and only the token before it tells which.
//! - **A line end may end a statement or not.** JavaScript puts in the
//!   `;` that a program leaves out, by rules of its own. `pieces` follows
//!   those rules, and a later part, the parser, reads each piece by the
//!   same rules from the other side. Where the two do not agree, the
//!   whole file is kept.
//!
//! Every token keeps its place in the source in bytes, so that a kept
//! piece can be edited as it was written, and so that the types of
//! TypeScript can be taken out of it later.

pub use crate::convert_python::{keep, Keep, Kept};

#[path = "convert_js_parse.rs"]
mod parse;
pub use parse::*;

// ------------------------------------------------------------------ Tokens

/// A part of a text between back quotes.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// Characters, as they were written between the back quotes.
    Text(String),
    /// What is inside a `${ }`, read as tokens of its own.
    Code(Vec<Tok>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum T {
    /// A name or a word of the language: `total`, `const`, `#count`.
    Name(String),
    /// A number as it was written: `3`, `0xff`, `1_000`, `2.5e3`, `10n`.
    Number(String),
    /// A text between `'` or `"`, its escapes worked out.
    Str(String),
    /// A text between back quotes.
    Template(Vec<Part>),
    /// A pattern, `/ab+c/gi`, as it was written.
    Regex(String),
    /// An operator or a bracket.
    Op(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tok {
    pub kind: T,
    /// The line it begins on, counted from 1.
    pub line: usize,
    /// A line ends between this token and the one before it.
    pub newline_before: bool,
    /// Where it is in the source, in bytes: `from` up to `to`.
    pub from: usize,
    pub to: usize,
}

impl Tok {
    pub fn is_op(&self, op: &str) -> bool {
        matches!(self.kind, T::Op(found) if found == op)
    }

    pub fn is_word(&self, word: &str) -> bool {
        matches!(&self.kind, T::Name(found) if found == word)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub line: usize,
    /// Its words, without `//`, `/*` or `*/`.
    pub text: String,
    /// Nothing but space is before it on its line.
    pub alone: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lexed {
    pub toks: Vec<Tok>,
    pub comments: Vec<Comment>,
}

/// The operators, longest first, so that the first that fits is the
/// longest.
const OPS: &[&str] = &[
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "++", "--",
    "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "**", "<<", ">>", "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%", "&",
    "|", "^", "!", "~", "?", ":", "=", ".", "@",
];

/// Words after which a `/` begins a pattern: they want a value next.
const BEFORE_A_VALUE: &[&str] =
    &["return", "typeof", "case", "do", "else", "in", "of", "new", "delete", "void", "throw", "yield", "await", "instanceof", "extends"];

/// Words that open a statement whose `( )` is followed by its body:
/// after that `)`, a `/` begins a pattern, and a line end goes on.
const BEFORE_A_BODY: &[&str] = &["if", "for", "while", "with"];

/// Whether the token at `at` comes right after `.` or `?.`: then it is
/// the name of a field, as `for` in `Symbol.for`, and not a word of the
/// language.
fn after_a_dot(toks: &[Tok], at: usize) -> bool {
    at > 0 && (toks[at - 1].is_op(".") || toks[at - 1].is_op("?."))
}

/// Whether the `(` after the token at `at` holds the head of what has a
/// body after it, so that a line end after its `)` goes on: the `( )` of
/// `if`, `for`, `while`, `with`, `switch` and `catch`, and the parameters
/// of `function f`, `function`, `function*` and `function* f`.
fn is_head(toks: &[Tok], at: usize) -> bool {
    let word = |at: usize, words: &[&str]| matches!(&toks[at].kind, T::Name(word) if words.contains(&word.as_str())) && !after_a_dot(toks, at);
    if word(at, BEFORE_A_BODY) || word(at, &["switch", "catch", "function"]) {
        return true;
    }
    // `function f(` and `function* f(`, `function* (`.
    let star = |at: usize| toks[at].is_op("*") && at > 0 && word(at - 1, &["function"]);
    if star(at) {
        return true;
    }
    matches!(&toks[at].kind, T::Name(_)) && at > 0 && (word(at - 1, &["function"]) || star(at - 1))
}

fn starts_name(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$' || c == '\u{200c}' || c == '\u{200d}'
}

struct Lexer<'a> {
    source: &'a str,
    at: usize,
    line: usize,
    /// A line ended since the last token.
    newline: bool,
    /// Something other than space came before, on this line.
    line_used: bool,
    comments: Vec<Comment>,
    /// For each `(` still open: whether `if`, `for`, `while` or `with`
    /// came before it.
    parens: Vec<bool>,
    /// The `)` that came last closed the `( )` of `if`, `for`, `while`
    /// or `with`.
    closed_a_head: bool,
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> Option<char> {
        self.source[self.at..].chars().next()
    }

    fn peek_at(&self, ahead: usize) -> Option<char> {
        self.source[self.at..].chars().nth(ahead)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        // A line ends at `\n`, at `\r` with no `\n` after it, and at the
        // two line ends of Unicode.
        if matches!(c, '\n' | '\u{2028}' | '\u{2029}') || (c == '\r' && self.peek() != Some('\n')) {
            self.line += 1;
            self.newline = true;
            self.line_used = false;
        }
        Some(c)
    }

    fn rest(&self) -> &str {
        &self.source[self.at..]
    }

    /// Space and comments, up to the next token.
    fn skip(&mut self) -> Kept<()> {
        loop {
            match self.peek() {
                Some(c) if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') => {
                    self.bump();
                }
                Some(c) if c.is_whitespace() || c == '\u{feff}' => {
                    self.bump();
                }
                Some('/') if self.peek_at(1) == Some('/') => {
                    let line = self.line;
                    let alone = !self.line_used;
                    self.at += 2;
                    let start = self.at;
                    // A comment ends at every line end JavaScript knows.
                    while let Some(c) = self.peek() {
                        if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                            break;
                        }
                        self.bump();
                    }
                    let text = self.source[start..self.at].trim_end().to_string();
                    self.comments.push(Comment { line, text: text.strip_prefix(' ').unwrap_or(&text).to_string(), alone });
                }
                Some('/') if self.peek_at(1) == Some('*') => {
                    let line = self.line;
                    let alone = !self.line_used;
                    self.at += 2;
                    let start = self.at;
                    let Some(end) = self.rest().find("*/") else {
                        return keep(line, "a comment that begins with `/*` has no `*/`");
                    };
                    for _ in self.source[start..start + end].chars() {
                        self.bump();
                    }
                    let text = self.source[start..self.at].trim().to_string();
                    self.at += 2;
                    self.comments.push(Comment { line, text, alone });
                }
                _ => return Ok(()),
            }
        }
    }

    /// Whether a `/` here begins a pattern, from the tokens before it.
    fn pattern_here(&self, toks: &[Tok]) -> Kept<bool> {
        let Some(before) = toks.last() else { return Ok(true) };
        Ok(match &before.kind {
            // `x.return / 2`: a word after `.` is the name of a field.
            T::Name(word) => BEFORE_A_VALUE.contains(&word.as_str()) && !after_a_dot(toks, toks.len() - 1),
            T::Number(_) | T::Str(_) | T::Template(_) | T::Regex(_) => false,
            T::Op(")") => self.closed_a_head,
            T::Op("]") => false,
            // After a `}` it is a division if the `}` ended a value (an
            // object), and a pattern if it ended a block. Telling them
            // apart needs the whole statement, and a pattern there is
            // rare enough that the file is kept.
            T::Op("}") => return keep(before.line, "a `/` right after a `}` may be a division or the start of a pattern, which this version cannot tell"),
            T::Op(_) => true,
        })
    }

    /// The tokens up to the end, or, inside a `${ }`, up to its `}`.
    fn tokens(&mut self, inside_template: bool) -> Kept<Vec<Tok>> {
        let mut toks: Vec<Tok> = Vec::new();
        let mut braces = 0usize;
        loop {
            self.skip()?;
            let Some(c) = self.peek() else {
                if inside_template {
                    return keep(self.line, "a `${` inside a text between back quotes has no `}`");
                }
                return Ok(toks);
            };
            let from = self.at;
            let line = self.line;
            let newline_before = self.newline;
            self.newline = false;
            self.line_used = true;
            let kind = if starts_name(c) || c == '#' || (c == '\\' && self.peek_at(1) == Some('u')) {
                if c == '\\' {
                    return keep(line, "a name written with `\\u`");
                }
                self.bump();
                while self.peek().is_some_and(in_name) {
                    self.bump();
                }
                T::Name(self.source[from..self.at].to_string())
            } else if c.is_ascii_digit() || (c == '.' && self.peek_at(1).is_some_and(|d| d.is_ascii_digit())) {
                self.number()
            } else if c == '"' || c == '\'' {
                T::Str(self.text(c)?)
            } else if c == '`' {
                self.bump();
                T::Template(self.template()?)
            } else if c == '/' && self.pattern_here(&toks)? {
                self.pattern()?
            } else if c == '}' && inside_template && braces == 0 {
                self.bump();
                return Ok(toks);
            } else {
                let rest = self.rest();
                let Some(op) = OPS.iter().find(|op| rest.starts_with(**op)).copied() else {
                    return keep(line, format!("`{c}` is not a character of JavaScript"));
                };
                // `a?.5:0` is `a ? .5 : 0`.
                let op = if op == "?." && self.peek_at(2).is_some_and(|d| d.is_ascii_digit()) { "?" } else { op };
                self.at += op.len();
                match op {
                    "(" => {
                        let head = !toks.is_empty() && is_head(&toks, toks.len() - 1);
                        self.parens.push(head);
                    }
                    ")" => self.closed_a_head = self.parens.pop().unwrap_or(false),
                    "{" => braces += 1,
                    "}" => braces = braces.saturating_sub(1),
                    _ => {}
                }
                T::Op(op)
            };
            toks.push(Tok { kind, line, newline_before, from, to: self.at });
        }
    }

    fn number(&mut self) -> T {
        let from = self.at;
        let radix = self.peek() == Some('0') && self.peek_at(1).is_some_and(|c| matches!(c, 'x' | 'X' | 'o' | 'O' | 'b' | 'B'));
        if radix {
            self.at += 2;
            while self.peek().is_some_and(|c| c.is_ascii_hexdigit() || c == '_') {
                self.bump();
            }
        } else {
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
                self.bump();
            }
            if self.peek() == Some('.') {
                self.bump();
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
                    self.bump();
                }
            }
            if self.peek().is_some_and(|c| c == 'e' || c == 'E') {
                let sign = self.peek_at(1).is_some_and(|c| c == '+' || c == '-');
                let digit = self.peek_at(if sign { 2 } else { 1 }).is_some_and(|c| c.is_ascii_digit());
                if digit {
                    self.at += if sign { 2 } else { 1 };
                    while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
                        self.bump();
                    }
                }
            }
        }
        if self.peek() == Some('n') {
            self.bump();
        }
        T::Number(self.source[from..self.at].to_string())
    }

    /// An escape after `\`, in a text or between back quotes: what it
    /// stands for, or nothing for a line that goes on.
    fn escape(&mut self, line: usize) -> Kept<Option<char>> {
        let Some(c) = self.bump() else { return keep(line, "a text has no end") };
        Ok(Some(match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'v' => '\u{b}',
            '0' if !self.peek().is_some_and(|d| d.is_ascii_digit()) => '\0',
            '\n' => return Ok(None),
            '\r' => {
                if self.peek() == Some('\n') {
                    self.bump();
                }
                return Ok(None);
            }
            'x' => {
                let digits: String = self.rest().chars().take(2).collect();
                let Some(value) = u32::from_str_radix(&digits, 16).ok().filter(|_| digits.len() == 2) else {
                    return keep(line, "a `\\x` with no two digits after it");
                };
                self.at += 2;
                char::from_u32(value).unwrap_or('\u{fffd}')
            }
            'u' => {
                let braced = self.peek() == Some('{');
                let (digits, length) = if braced {
                    let Some(end) = self.rest().find('}') else { return keep(line, "a `\\u{` with no `}`") };
                    (self.rest()[1..end].to_string(), end + 1)
                } else {
                    (self.rest().chars().take(4).collect::<String>(), 4)
                };
                // Four digits, all of them there: a text that ends sooner
                // is kept, and nothing is read past its end.
                let hex = !digits.is_empty() && digits.chars().all(|d| d.is_ascii_hexdigit());
                let complete = hex && (braced || digits.len() == 4);
                let Some(value) = u32::from_str_radix(&digits, 16).ok().filter(|_| complete) else { return keep(line, "a `\\u` with no number after it") };
                self.at += length;
                // Half of a pair (a letter past the first 65536 written
                // as two) has no character of its own.
                let Some(c) = char::from_u32(value) else { return keep(line, "a letter written as two halves with `\\u`") };
                c
            }
            '1'..='9' | '0' => return keep(line, "a letter written by its number in eights, as `\\101`"),
            c => c,
        }))
    }

    fn text(&mut self, quote: char) -> Kept<String> {
        let line = self.line;
        self.bump();
        let mut value = String::new();
        loop {
            match self.bump() {
                None | Some('\n') => return keep(line, "a text has no end on its line"),
                Some(c) if c == quote => return Ok(value),
                Some('\\') => {
                    if let Some(c) = self.escape(line)? {
                        value.push(c);
                    }
                }
                Some(c) => value.push(c),
            }
        }
    }

    /// The parts of a text between back quotes, after the first one.
    fn template(&mut self) -> Kept<Vec<Part>> {
        let line = self.line;
        let mut parts = Vec::new();
        let mut text = String::new();
        loop {
            match self.peek() {
                None => return keep(line, "a text between back quotes has no end"),
                Some('`') => {
                    self.bump();
                    parts.push(Part::Text(text));
                    return Ok(parts);
                }
                Some('\\') => {
                    self.bump();
                    if let Some(c) = self.escape(line)? {
                        text.push(c);
                    }
                }
                Some('$') if self.peek_at(1) == Some('{') => {
                    self.at += 2;
                    parts.push(Part::Text(std::mem::take(&mut text)));
                    // A `${ }` has brackets of its own: what was open
                    // around the text is put aside while it is read.
                    let parens = std::mem::take(&mut self.parens);
                    let code = self.tokens(true)?;
                    self.parens = parens;
                    parts.push(Part::Code(code));
                }
                Some('\r') => {
                    // A line end inside the back quotes is `\n`, however
                    // the file ends its lines.
                    self.bump();
                    if self.peek() != Some('\n') {
                        text.push('\n');
                    }
                }
                Some(c) => {
                    self.bump();
                    text.push(c);
                }
            }
        }
    }

    fn pattern(&mut self) -> Kept<T> {
        let line = self.line;
        let from = self.at;
        self.bump();
        let mut in_class = false;
        loop {
            match self.bump() {
                None | Some('\n') => return keep(line, "a pattern that begins with `/` has no end on its line"),
                Some('\\') => {
                    if self.bump().is_none_or(|c| c == '\n') {
                        return keep(line, "a pattern that begins with `/` has no end on its line");
                    }
                }
                Some('[') => in_class = true,
                Some(']') => in_class = false,
                Some('/') if !in_class => break,
                Some(_) => {}
            }
        }
        while self.peek().is_some_and(in_name) {
            self.bump();
        }
        Ok(T::Regex(self.source[from..self.at].to_string()))
    }
}

/// Read a file of JavaScript into tokens. A first line `#!...` says how
/// to run the file, and is read as a comment.
pub fn lex(source: &str) -> Kept<Lexed> {
    let mut lexer = Lexer { source, at: 0, line: 1, newline: false, line_used: false, comments: Vec::new(), parens: Vec::new(), closed_a_head: false };
    if source.starts_with("#!") {
        let end = source.find(['\n', '\r', '\u{2028}', '\u{2029}']).unwrap_or(source.len());
        lexer.comments.push(Comment { line: 1, text: source[..end].to_string(), alone: true });
        lexer.at = end;
    }
    let toks = lexer.tokens(false)?;
    Ok(Lexed { toks, comments: lexer.comments })
}

// ------------------------------------------------------------------ Pieces

/// A statement at the left margin of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub line: usize,
    pub end_line: usize,
    /// Where its tokens are in `Lexed::toks`: `from` up to `to`.
    pub from: usize,
    pub to: usize,
}

/// Statements whose `{ }` ends them: a declaration of a function or a
/// class, and a statement with a body.
const ENDS_WITH_ITS_BODY: &[&str] = &["function", "class", "if", "for", "while", "do", "switch", "try"];

/// Words after which a statement cannot end: they want more.
const WANTS_MORE: &[&str] =
    &["const", "let", "var", "new", "typeof", "void", "delete", "in", "of", "instanceof", "else", "do", "case", "extends", "yield", "await", "export", "import", "function", "class", "from", "default", "if", "for", "while", "switch", "try", "catch", "finally", "with"];

/// Words after which a line end ends the statement, always.
const RESTRICTED: &[&str] = &["return", "throw", "break", "continue"];

/// Operators that a statement cannot end with.
fn op_wants_more(op: &str) -> bool {
    !matches!(op, ")" | "]" | "}" | "++" | "--" | ";")
}

/// Operators that, at the start of a line, go on with the line before.
fn op_goes_on(op: &str) -> bool {
    !matches!(op, "{" | "}" | ")" | "]" | ";" | "++" | "--" | "!" | "~" | "...")
}

/// The first word of the statement that begins at `start`, past
/// `export`, `default` and `async`.
fn opening_word(toks: &[Tok], start: usize) -> Option<&str> {
    let mut at = start;
    while toks.get(at).is_some_and(|tok| tok.is_word("export") || tok.is_word("default") || tok.is_word("async")) {
        at += 1;
    }
    match &toks.get(at)?.kind {
        T::Name(word) => Some(word.as_str()),
        // `export { a, b } from "m"` and `export default { }` are not a
        // block.
        T::Op("{") if at == start => Some("{"),
        _ => None,
    }
}

/// Whether the statement ends between `toks[i]` and `toks[i + 1]`,
/// which a line end parts, by JavaScript's rules for a `;` left out.
fn ends_at_line_end(toks: &[Tok], i: usize, head_closed: bool) -> bool {
    let before = &toks[i];
    let after = &toks[i + 1];
    // `x.return` and `obj.default` end with the name of a field.
    let field = after_a_dot(toks, i);
    if let T::Name(word) = &before.kind {
        if RESTRICTED.contains(&word.as_str()) && !field {
            return true;
        }
    }
    // `x` and then `++` on the next line: the `++` is the next
    // statement's.
    if after.is_op("++") || after.is_op("--") {
        return true;
    }
    let before_wants_more = match &before.kind {
        T::Name(word) => WANTS_MORE.contains(&word.as_str()) && !field,
        T::Op(")") => head_closed,
        T::Op(op) => op_wants_more(op),
        _ => false,
    };
    let after_goes_on = match &after.kind {
        T::Name(word) => matches!(word.as_str(), "in" | "instanceof" | "of" | "else" | "catch" | "finally"),
        T::Template(_) => true,
        T::Op(op) => op_goes_on(op),
        _ => false,
    };
    !(before_wants_more || after_goes_on)
}

/// Cut the file into its statements at the left margin. A `;` ends one;
/// so does the `}` of a function, a class or a statement with a body,
/// unless `else`, `catch`, `finally` or the `while` of a `do` comes
/// next; and so does a line end, where JavaScript would put a `;` in.
pub fn pieces(lexed: &Lexed) -> Vec<Piece> {
    let toks = &lexed.toks;
    let mut out = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    // For each `(` open at the left margin: whether it belongs to `if`,
    // `for`, `while` or `with`.
    let mut heads: Vec<bool> = Vec::new();
    let mut head_closed = false;
    // The `while` words at the left margin of the piece so far: a `do`
    // waits for its `while` while there are none.
    let mut whiles = 0usize;
    let mut i = 0;
    while i < toks.len() {
        let tok = &toks[i];
        let mut end = false;
        if depth == 0 && tok.is_word("while") {
            whiles += 1;
        }
        let do_waits = whiles == 0 && opening_word(toks, start) == Some("do") && toks.get(i + 1).is_some_and(|next| next.is_word("while"));
        match &tok.kind {
            T::Op("(") | T::Op("[") | T::Op("{") => {
                if depth == 0 && tok.is_op("(") {
                    heads.push(i > 0 && is_head(toks, i - 1));
                }
                depth += 1;
            }
            T::Op(")") | T::Op("]") | T::Op("}") => {
                depth = depth.saturating_sub(1);
                if depth == 0 && tok.is_op(")") {
                    head_closed = heads.pop().unwrap_or(false);
                }
                if depth == 0 && tok.is_op("}") {
                    let word = opening_word(toks, start);
                    let next = toks.get(i + 1);
                    let goes_on = next.is_some_and(|next| {
                        next.is_word("else") || next.is_word("catch") || next.is_word("finally") || (word == Some("do") && next.is_word("while"))
                    });
                    // `function f() {}` ends at its `}`; `const f =
                    // function () {}` does not, and ends at the line end.
                    let body_ends = word.is_some_and(|word| ENDS_WITH_ITS_BODY.contains(&word) || word == "{");
                    if body_ends && !goes_on {
                        end = true;
                    }
                }
            }
            // `if (a) f(); else g()` and `do f(); while (a)` go on.
            T::Op(";") if depth == 0 => end = !do_waits && !toks.get(i + 1).is_some_and(|next| next.is_word("else")),
            _ => {}
        }
        if !end && depth == 0 && toks.get(i + 1).is_some_and(|next| next.newline_before) {
            // `do { } while (x)` ends at its `)` though the `)` belongs to
            // a `while`.
            let is_do = opening_word(toks, start) == Some("do");
            let do_while_end = tok.is_op(")") && head_closed && is_do;
            let do_goes_on = do_waits;
            end = !do_goes_on && (do_while_end || ends_at_line_end(toks, i, head_closed && tok.is_op(")")));
        }
        if end || i + 1 == toks.len() {
            out.push(Piece { line: toks[start].line, end_line: tok.line, from: start, to: i + 1 });
            start = i + 1;
            heads.clear();
            head_closed = false;
            whiles = 0;
        }
        i += 1;
    }
    out
}

/// What a piece is, in a few words, for the report: `function main`,
/// `class Meter`, `const prices`, or its first words.
pub fn label(toks: &[Tok]) -> String {
    let words: Vec<&str> = toks.iter().take(4).filter_map(|tok| if let T::Name(word) = &tok.kind { Some(word.as_str()) } else { None }).collect();
    let mut at = 0;
    while words.get(at).is_some_and(|word| matches!(*word, "export" | "default" | "async")) {
        at += 1;
    }
    match (words.get(at).copied(), words.get(at + 1)) {
        (Some(kind @ ("function" | "class" | "const" | "let" | "var")), Some(name)) => format!("{kind} `{name}`"),
        _ => {
            let first: String = toks.iter().take_while(|tok| !matches!(tok.kind, T::Op("(") | T::Op("{") | T::Op("=") | T::Op(";"))).take(3).map(shown).collect::<Vec<_>>().join("");
            if first.is_empty() { "a statement".to_string() } else { format!("`{first}`") }
        }
    }
}

fn shown(tok: &Tok) -> String {
    match &tok.kind {
        T::Name(word) | T::Number(word) | T::Regex(word) => word.clone(),
        T::Str(_) => "\"...\"".to_string(),
        T::Template(_) => "`...`".to_string(),
        T::Op(op) => op.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<T> {
        lex(source).unwrap().toks.into_iter().map(|tok| tok.kind).collect()
    }

    /// The text of each piece, from its first token to its last.
    fn cut(source: &str) -> Vec<String> {
        let lexed = lex(source).unwrap();
        pieces(&lexed).iter().map(|piece| source[lexed.toks[piece.from].from..lexed.toks[piece.to - 1].to].to_string()).collect()
    }

    #[test]
    fn every_kind_of_token_is_read() {
        assert_eq!(
            kinds("const total = 0x1F + 2.5e3 + 10n; let name = 'a\\tb'; x?.y"),
            vec![
                T::Name("const".into()),
                T::Name("total".into()),
                T::Op("="),
                T::Number("0x1F".into()),
                T::Op("+"),
                T::Number("2.5e3".into()),
                T::Op("+"),
                T::Number("10n".into()),
                T::Op(";"),
                T::Name("let".into()),
                T::Name("name".into()),
                T::Op("="),
                T::Str("a\tb".into()),
                T::Op(";"),
                T::Name("x".into()),
                T::Op("?."),
                T::Name("y".into()),
            ]
        );
        assert_eq!(kinds("a ?.5 : 0"), vec![T::Name("a".into()), T::Op("?"), T::Number(".5".into()), T::Op(":"), T::Number("0".into())]);
        assert_eq!(kinds("x >>>= 1"), vec![T::Name("x".into()), T::Op(">>>="), T::Number("1".into())]);
    }

    #[test]
    fn a_slash_divides_after_a_value_and_begins_a_pattern_elsewhere() {
        assert_eq!(kinds("a / b / c").iter().filter(|kind| matches!(kind, T::Op("/"))).count(), 2);
        assert_eq!(kinds("x = /b+/g.test(s)")[2], T::Regex("/b+/g".into()));
        assert_eq!(kinds("return /[/]x/")[1], T::Regex("/[/]x/".into()));
        assert_eq!(kinds("(a) / 2")[3], T::Op("/"));
        // After the `)` of an `if`, a `/` begins a pattern.
        assert_eq!(kinds("if (ok) /a/.exec(s)")[4], T::Regex("/a/".into()));
        assert!(matches!(lex("if (x) {}\n/a/.test(s)"), Err(Keep { line: 1, .. })));
        // A keyword after a dot is a field name, so a `/` after it divides.
        assert_eq!(kinds("a.return / 2")[3], T::Op("/"));
        assert_eq!(kinds("Symbol.for('a') / 2")[6], T::Op("/"));
    }

    #[test]
    fn a_template_inside_a_template_is_read() {
        let toks = kinds("`a ${b ? `c${d}` : \"}\"} e`");
        let T::Template(parts) = &toks[0] else { panic!("{toks:?}") };
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], Part::Text("a ".into()));
        assert_eq!(parts[2], Part::Text(" e".into()));
        let Part::Code(inner) = &parts[1] else { panic!() };
        assert!(matches!(&inner[2].kind, T::Template(parts) if parts.len() == 3));
        assert_eq!(inner[4].kind, T::Str("}".into()));
    }

    #[test]
    fn each_token_knows_its_line_and_whether_a_line_ended_before_it() {
        let lexed = lex("a // one\n/* two\nthree */ b\nc").unwrap();
        let lines: Vec<(usize, bool)> = lexed.toks.iter().map(|tok| (tok.line, tok.newline_before)).collect();
        assert_eq!(lines, vec![(1, false), (3, true), (4, true)]);
        assert_eq!(lexed.comments.len(), 2);
        assert!(!lexed.comments[0].alone);
        assert_eq!(lexed.comments[1].text, "two\nthree");
    }

    #[test]
    fn a_lone_return_ends_a_line_and_a_braced_escape_is_read() {
        let lexed = lex("a // comment\rb\r\nc").unwrap();
        let lines: Vec<usize> = lexed.toks.iter().map(|tok| tok.line).collect();
        assert_eq!(lines, vec![1, 2, 3]);
        assert!(lexed.toks[1].newline_before);
        assert!(lex("x = '\\u{41}'").is_ok());
        assert!(lex("x = '\\u{}'").is_err());
        assert_eq!(lex("#!/usr/bin/env node\rexport const a = 1").unwrap().toks.len(), 5);
        assert!(lex("x = '\\u{4g}'").is_err());
    }

    #[test]
    fn a_comment_ends_at_every_line_end() {
        let lexed = lex("// one\u{2028}export const a = 1").unwrap();
        assert!(lexed.toks[0].is_word("export") && lexed.toks[0].newline_before);
        assert_eq!(lex("// one\r\nb").unwrap().toks[0].line, 2);
    }

    #[test]
    fn a_name_async_is_a_name() {
        // `async` with a line end after it is no `async function`.
        assert_eq!(cut("const async = 1\nconst result = async\nexport { result }"), vec!["const async = 1", "const result = async", "export { result }"]);
    }

    #[test]
    fn a_text_with_no_end_keeps_the_file() {
        assert!(matches!(lex("let a = '\\u1"), Err(Keep { line: 1, .. })));
        assert!(matches!(lex("let a = 1\nlet b = 'open\n"), Err(Keep { line: 2, .. })));
        assert!(matches!(lex("let a = `open"), Err(Keep { line: 1, .. })));
        assert!(matches!(lex("/* open"), Err(Keep { line: 1, .. })));
    }

    #[test]
    fn a_semicolon_and_a_body_end_a_piece() {
        assert_eq!(cut("let a = 1; let b = 2;"), vec!["let a = 1;", "let b = 2;"]);
        assert_eq!(cut("function f() { return 1 } f()"), vec!["function f() { return 1 }", "f()"]);
        assert_eq!(cut("if (a) { b() } else { c() } d()"), vec!["if (a) { b() } else { c() }", "d()"]);
        assert_eq!(cut("try { a() } catch (e) { b() } finally { c() }\nd()"), vec!["try { a() } catch (e) { b() } finally { c() }", "d()"]);
        assert_eq!(cut("do { a++ } while (a < 3)\nb()"), vec!["do { a++ } while (a < 3)", "b()"]);
        assert_eq!(cut("class A { m() { } }\nnew A()"), vec!["class A { m() { } }", "new A()"]);
        assert_eq!(cut("export async function f() { }\nf()"), vec!["export async function f() { }", "f()"]);
        // A `;` before `else`, or before the `while` of a `do`, does not
        // end the statement.
        assert_eq!(cut("if (a) b(); else c(); d()"), vec!["if (a) b(); else c();", "d()"]);
        assert_eq!(cut("do a++; while (a < 3); b()"), vec!["do a++; while (a < 3);", "b()"]);
        assert_eq!(cut("do a++\nwhile (a < 3)\nb()"), vec!["do a++\nwhile (a < 3)", "b()"]);
        assert_eq!(cut("do { } while (a)\nwhile (b) { }"), vec!["do { } while (a)", "while (b) { }"]);
        assert_eq!(cut("export {\n  a,\n} from './m.js'\nf()"), vec!["export {\n  a,\n} from './m.js'", "f()"]);
        assert_eq!(cut("function f(a)\n{\n  return a\n}\nconst k = Symbol.for('k')\nclass A {}"), vec!["function f(a)\n{\n  return a\n}", "const k = Symbol.for('k')", "class A {}"]);
    }

    #[test]
    fn a_line_end_ends_a_piece_where_javascript_puts_a_semicolon() {
        assert_eq!(cut("let a = 1\nlet b = 2"), vec!["let a = 1", "let b = 2"]);
        // A line that begins with `.`, `(`, `[`, an operator or a back
        // quote goes on with the line before.
        assert_eq!(cut("const xs = [1, 2]\n  .map(x => x * 2)\n  .filter(x => x > 2)\nlog(xs)"), vec!["const xs = [1, 2]\n  .map(x => x * 2)\n  .filter(x => x > 2)", "log(xs)"]);
        assert_eq!(cut("let a = b\n(c)"), vec!["let a = b\n(c)"]);
        assert_eq!(cut("let s = 1 +\n2\nlet t = 3\n- 1"), vec!["let s = 1 +\n2", "let t = 3\n- 1"]);
        // An arrow's `{ }` does not end the statement; its line end does.
        assert_eq!(cut("const f = () => {\n  return 1\n}\nf()"), vec!["const f = () => {\n  return 1\n}", "f()"]);
        // `if (x)` and a body on the next line are one statement.
        assert_eq!(cut("if (x)\n  go()\nelse\n  stop()\nend()"), vec!["if (x)\n  go()\nelse\n  stop()", "end()"]);
        // `++` on a line of its own is the next statement's.
        assert_eq!(cut("a\n++b"), vec!["a", "++b"]);
        assert_eq!(cut("for (const x of xs)\n  log(x)\ndone()"), vec!["for (const x of xs)\n  log(x)", "done()"]);
    }

    #[test]
    fn a_file_with_no_semicolons_is_cut_as_the_same_file_with_them() {
        let without = "const prices = { tea: 2, cake: 3.5 }\nlet total = 0\nfor (const name in prices) {\n  total += prices[name]\n}\nconsole.log(`total ${total}`)\n";
        let with = "const prices = { tea: 2, cake: 3.5 };\nlet total = 0;\nfor (const name in prices) {\n  total += prices[name];\n}\nconsole.log(`total ${total}`);\n";
        let a = cut(without);
        let b: Vec<String> = cut(with).into_iter().map(|piece| piece.trim_end_matches(';').to_string()).collect();
        assert_eq!(a.len(), 4);
        assert_eq!(a, b.iter().map(|piece| piece.replace(";\n", "\n")).collect::<Vec<_>>());
    }

    #[test]
    fn a_piece_is_named_for_the_report() {
        let lexed = lex("async function main() {}\nconst prices = {}\nconsole.log(1)").unwrap();
        let labels: Vec<String> = pieces(&lexed).iter().map(|piece| label(&lexed.toks[piece.from..piece.to])).collect();
        assert_eq!(labels, vec!["function `main`", "const `prices`", "`console.log`"]);
    }
}
