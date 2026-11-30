//! The parser of JavaScript for `zeno convert`: the tokens of one piece
//! read into a tree (docs/plan-convert-js.md, section 3 and step 4).
//!
//! `pieces` cut the file where a statement ends, by the rules for the `;`
//! that JavaScript puts in. The parser reads each piece by the same rules
//! from the other side: it reads as far as an expression can go, then
//! asks for `;`, `}`, the end of the piece, or a line end. **A piece whose
//! tokens the parser does not use up exactly is a disagreement between
//! the two**, and `read` says so apart from any other answer, since the
//! whole file is then kept.
//!
//! What Zeno has not (section 1 of the plan: `extends`, `static`, getters
//! and setters, `#private`, generators, `finally`, labels, patterns,
//! tagged templates, `typeof`, `instanceof`, `?.`, the bitwise operators,
//! `async` and `await`) is not read into the tree: the piece is kept, with
//! the line and the words of the report. What Zeno would do otherwise
//! (`==` of two objects, `sort()` with no function, ...) is read into the
//! tree, and the writer keeps it, since only the writer knows the types.

// The writer reads the tree from step 5 of the plan on.
#![allow(dead_code)]

use super::{keep, Keep, Kept, Part, T, Tok};

// -------------------------------------------------------------------- Tree

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: E,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum E {
    /// A name, `undefined` and `NaN` among them.
    Name(String),
    /// A number as it was written.
    Number(String),
    Str(String),
    /// A text between back quotes.
    Template(Vec<TPart>),
    True,
    False,
    Null,
    This,
    /// `[1, , ...xs]`: an item may be `Spread` or `Hole`.
    Array(Vec<Expr>),
    /// The empty place in `[1, , 3]`.
    Hole,
    Object(Vec<Prop>),
    /// `...xs`, in a list, an object or the arguments of a call.
    Spread(Box<Expr>),
    /// `function () {}` or `(a) => a + 1`.
    Function(Box<Func>),
    /// `class {}` as a value.
    Class(Box<Class>),
    /// `!`, `-`, `+`, `void` or `delete`.
    Unary(&'static str, Box<Expr>),
    /// `++` or `--`, before the target or after it.
    Update { op: &'static str, prefix: bool, target: Box<Expr> },
    /// An operator between two values, `in` among them.
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `&&`, `||` or `??`.
    Logic(&'static str, Box<Expr>, Box<Expr>),
    /// `=` and the operators with `=`: `+=`, `&&=`, ...
    Assign { op: &'static str, target: Box<Pattern>, value: Box<Expr> },
    Conditional { condition: Box<Expr>, then: Box<Expr>, otherwise: Box<Expr> },
    Call { function: Box<Expr>, args: Vec<Expr> },
    New { class: Box<Expr>, args: Vec<Expr> },
    /// `a.b`.
    Member(Box<Expr>, String),
    /// `a[b]`.
    Index(Box<Expr>, Box<Expr>),
    /// `a, b`: each is worked out, and the last is the value.
    Sequence(Vec<Expr>),
}

/// A part of a text between back quotes.
#[derive(Debug, Clone, PartialEq)]
pub enum TPart {
    Text(String),
    Code(Expr),
}

/// The name of a field in an object or a class.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Name(String),
    Str(String),
    Number(String),
    /// `[k]: v`.
    Computed(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prop {
    /// `key: value`.
    Pair(Key, Expr),
    /// `name`, standing for `name: name`. With a value, `name = 1`, it
    /// is only right in a pattern: `({ name = 1 } = o)`.
    Short(String, Option<Expr>),
    /// `name() { ... }`.
    Method(Key, Func),
    Spread(Expr),
}

/// Where a value goes: a name, a field (`a.b`, `a[i]`), or the parts of a
/// list or an object taken apart.
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Name(String),
    Field(Expr),
    /// `[a, , b = 2]`: `None` is an empty place.
    Array(Vec<Option<Bind>>),
    /// `{ name, age: years = 0 }`.
    Object(Vec<(Key, Bind)>),
}

/// A pattern and the value it is given or starts with: a parameter
/// (`b = 2`), a declaration (`x = 1`), or a part of a pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct Bind {
    pub pattern: Pattern,
    pub value: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Func {
    pub name: Option<String>,
    pub params: Vec<Bind>,
    pub body: Body,
    /// Written with `=>`: `this` is the one around it.
    pub arrow: bool,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// `(a) => a + 1`.
    Expr(Box<Expr>),
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub name: Option<String>,
    pub members: Vec<Member>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub name: Key,
    pub kind: MemberKind,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MemberKind {
    /// `count = 0;` or `count;`.
    Field(Option<Expr>),
    /// A method; the `constructor` is the one of that name.
    Method(Func),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: S,
    pub line: usize,
    /// Where it is in the source, in bytes: `from` up to `to`.
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// `None` for `default`.
    pub test: Option<Expr>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum S {
    Expr(Expr),
    /// `const`, `let` or `var`, and each name with its value.
    Declare { kind: &'static str, items: Vec<Bind> },
    Function(Func),
    Class(Class),
    /// `else if` is an `If` alone in `otherwise`. A body that is one
    /// statement with no `{ }` is that one statement.
    If { condition: Expr, then: Vec<Stmt>, otherwise: Option<Vec<Stmt>> },
    /// `for (init; condition; step)`.
    For { init: Option<Box<Stmt>>, condition: Option<Expr>, step: Option<Expr>, body: Vec<Stmt> },
    /// `for (const x of xs)`: the kind is `None` for `for (x of xs)`.
    ForOf { kind: Option<&'static str>, target: Pattern, items: Expr, body: Vec<Stmt> },
    ForIn { kind: Option<&'static str>, target: Pattern, of: Expr, body: Vec<Stmt> },
    While { condition: Expr, body: Vec<Stmt> },
    DoWhile { body: Vec<Stmt>, condition: Expr },
    Break,
    Continue,
    Return(Option<Expr>),
    Throw(Expr),
    /// `try { } catch (e) { }`; the name is `None` for `catch { }`.
    Try { body: Vec<Stmt>, name: Option<Pattern>, handler: Vec<Stmt> },
    Switch { of: Expr, cases: Vec<Case> },
    Block(Vec<Stmt>),
    /// `;` alone.
    Empty,
    /// `import a, { b as c } from "m"`, or `import * as all from "m"`, or
    /// `import "m"`.
    Import { first: Option<String>, all: Option<String>, names: Vec<(String, String)>, from: String },
    /// `export` in front of a declaration.
    Export(Box<Stmt>),
    /// `export { a, b as c }`, each name and the name it is given as.
    ExportNames(Vec<(String, String)>),
    ExportDefault(Expr),
}

// ------------------------------------------------------------------ Parser

/// Words that cannot be a name.
const RESERVED: &[&str] = &[
    "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "export", "extends", "false", "finally", "for",
    "function", "if", "import", "in", "instanceof", "new", "null", "return", "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void",
    "while", "with",
];

const ASSIGNMENTS: &[&str] = &["=", "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=", "&&=", "||=", "??="];

/// How closely an operator between two values binds; higher binds closer.
fn binding(op: &str) -> Option<u8> {
    Some(match op {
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
    })
}

/// What the report says of a token the parser did not expect.
fn describe(tok: Option<&Tok>) -> String {
    match tok.map(|tok| &tok.kind) {
        None => "the end of the statement".to_string(),
        Some(T::Name(word)) => format!("`{word}`"),
        Some(T::Number(number)) => format!("the number `{number}`"),
        Some(T::Str(_)) => "a text".to_string(),
        Some(T::Template(_)) => "a text between back quotes".to_string(),
        Some(T::Regex(pattern)) => format!("the pattern `{pattern}`"),
        Some(T::Op(op)) => format!("`{op}`"),
    }
}

pub struct Parser<'a> {
    toks: &'a [Tok],
    at: usize,
}

/// Read the tokens of one piece as one statement.
///
/// `Ok(Ok(statement))`: the piece is read, every token of it used.
/// `Ok(Err(keep))`: the piece holds what is kept as JavaScript, and why.
/// `Err(keep)`: the parser and `pieces` do not agree where the statement
/// ends; the whole file is kept, for the reason in it.
pub fn read(toks: &[Tok]) -> Result<Kept<Stmt>, Keep> {
    let mut parser = Parser { toks, at: 0 };
    match parser.statement() {
        Ok(statement) if parser.at == toks.len() => Ok(Ok(statement)),
        Ok(_) => Err(Keep {
            line: toks[parser.at].line,
            why: format!("the statement ends before {}, but the file was cut after it", describe(toks.get(parser.at))),
        }),
        Err(kept) if parser.at >= toks.len() => Err(Keep {
            line: kept.line,
            why: format!("the statement goes on past where the file was cut ({})", kept.why),
        }),
        Err(kept) => Ok(Err(kept)),
    }
}

impl<'a> Parser<'a> {
    fn tok(&self) -> Option<&'a Tok> {
        self.toks.get(self.at)
    }

    fn ahead(&self, n: usize) -> Option<&'a Tok> {
        self.toks.get(self.at + n)
    }

    fn line(&self) -> usize {
        self.tok().or(self.toks.last()).map_or(1, |tok| tok.line)
    }

    fn at_end(&self) -> bool {
        self.at >= self.toks.len()
    }

    fn is_op(&self, op: &str) -> bool {
        self.tok().is_some_and(|tok| tok.is_op(op))
    }

    fn is_word(&self, word: &str) -> bool {
        self.tok().is_some_and(|tok| tok.is_word(word))
    }

    /// A line ends before the token the parser is at.
    fn newline(&self) -> bool {
        self.tok().is_some_and(|tok| tok.newline_before)
    }

    fn take_op(&mut self, op: &str) -> bool {
        let found = self.is_op(op);
        if found {
            self.at += 1;
        }
        found
    }

    fn take_word(&mut self, word: &str) -> bool {
        let found = self.is_word(word);
        if found {
            self.at += 1;
        }
        found
    }

    /// What was found where something else was wanted.
    fn wanted<V>(&self, what: &str) -> Kept<V> {
        keep(self.line(), format!("{} where {what} was expected", describe(self.tok())))
    }

    fn expect_op(&mut self, op: &str) -> Kept<()> {
        if self.take_op(op) {
            return Ok(());
        }
        self.wanted(&format!("`{op}`"))
    }

    fn expect_word(&mut self, word: &str) -> Kept<()> {
        if self.take_word(word) {
            return Ok(());
        }
        self.wanted(&format!("`{word}`"))
    }

    fn name(&mut self) -> Kept<String> {
        match self.tok().map(|tok| &tok.kind) {
            Some(T::Name(name)) if name.starts_with('#') => keep(self.line(), format!("a private field (`{name}`), which Zeno has not")),
            Some(T::Name(name)) if !RESERVED.contains(&name.as_str()) => {
                self.at += 1;
                Ok(name.clone())
            }
            _ => self.wanted("a name"),
        }
    }

    /// The end of a statement: `;`, or before `}`, the end of the piece,
    /// or a line end.
    fn end(&mut self) -> Kept<()> {
        if self.take_op(";") || self.at_end() || self.is_op("}") || self.newline() {
            return Ok(());
        }
        self.wanted("the end of the statement")
    }

    /// Where the `)`, `]` or `}` is that closes the bracket at `at`.
    fn closing(&self, at: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (i, tok) in self.toks.iter().enumerate().skip(at) {
            match tok.kind {
                T::Op("(") | T::Op("[") | T::Op("{") => depth += 1,
                T::Op(")") | T::Op("]") | T::Op("}") => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        None
    }

    // -------------------------------------------------------- Statements

    fn statement(&mut self) -> Kept<Stmt> {
        let start = self.at;
        let line = self.line();
        let kind = self.statement_kind()?;
        let from = self.toks[start].from;
        let to = self.toks[self.at.max(start + 1) - 1].to;
        Ok(Stmt { kind, line, from, to })
    }

    fn statement_kind(&mut self) -> Kept<S> {
        let Some(tok) = self.tok() else {
            return self.wanted("a statement");
        };
        let line = tok.line;
        if tok.is_op("{") {
            return Ok(S::Block(self.block()?));
        }
        if tok.is_op(";") {
            self.at += 1;
            return Ok(S::Empty);
        }
        let T::Name(word) = &tok.kind else {
            return self.expression_statement();
        };
        let next = self.ahead(1);
        match word.as_str() {
            "var" | "const" => {
                self.at += 1;
                let kind = if word == "var" { "var" } else { "const" };
                let items = self.declarations(false)?;
                self.end()?;
                Ok(S::Declare { kind, items })
            }
            // `let` is a name, but for a name, `[` or `{` after it.
            "let" if next.is_some_and(|next| matches!(&next.kind, T::Name(_)) || next.is_op("[") || next.is_op("{")) => {
                self.at += 1;
                let items = self.declarations(false)?;
                self.end()?;
                Ok(S::Declare { kind: "let", items })
            }
            "function" => {
                self.at += 1;
                let func = self.function(line, true)?;
                Ok(S::Function(func))
            }
            "async" if next.is_some_and(|next| next.is_word("function") && !next.newline_before) => keep(line, "`async`, which Zeno has not: it waits for no promise"),
            "class" => {
                self.at += 1;
                Ok(S::Class(self.class(line, true)?))
            }
            "if" => {
                self.at += 1;
                let condition = self.head()?;
                let then = self.body()?;
                let otherwise = if self.take_word("else") { Some(self.body()?) } else { None };
                Ok(S::If { condition, then, otherwise })
            }
            "for" => {
                self.at += 1;
                self.for_loop(line)
            }
            "while" => {
                self.at += 1;
                let condition = self.head()?;
                let body = self.body()?;
                Ok(S::While { condition, body })
            }
            "do" => {
                self.at += 1;
                let body = self.body()?;
                self.expect_word("while")?;
                let condition = self.head()?;
                // A `;` is put in after `do ... while ( )`, whatever comes
                // next.
                self.take_op(";");
                Ok(S::DoWhile { body, condition })
            }
            "break" | "continue" => {
                self.at += 1;
                if !self.newline() && self.tok().is_some_and(|tok| matches!(&tok.kind, T::Name(name) if !RESERVED.contains(&name.as_str()))) {
                    return keep(line, format!("`{word}` with a label, which Zeno has not"));
                }
                let kind = if word == "break" { S::Break } else { S::Continue };
                self.end()?;
                Ok(kind)
            }
            "return" => {
                self.at += 1;
                let value = if self.is_op(";") || self.is_op("}") || self.at_end() || self.newline() { None } else { Some(self.expression(false)?) };
                self.end()?;
                Ok(S::Return(value))
            }
            "throw" => {
                self.at += 1;
                let value = self.expression(false)?;
                self.end()?;
                Ok(S::Throw(value))
            }
            "try" => {
                self.at += 1;
                self.try_statement(line)
            }
            "switch" => {
                self.at += 1;
                self.switch()
            }
            "import" if next.is_some_and(|next| !next.is_op("(") && !next.is_op(".")) => {
                self.at += 1;
                self.import()
            }
            "export" => {
                self.at += 1;
                self.export(line)
            }
            "with" => keep(line, "`with`, which Zeno has not"),
            "debugger" => keep(line, "`debugger`, which Zeno has not"),
            _ if next.is_some_and(|next| next.is_op(":")) && !RESERVED.contains(&word.as_str()) => keep(line, format!("a label (`{word}:`), which Zeno has not")),
            _ => self.expression_statement(),
        }
    }

    fn expression_statement(&mut self) -> Kept<S> {
        let value = self.expression(false)?;
        self.end()?;
        Ok(S::Expr(value))
    }

    /// `{ ... }`: the statements inside.
    fn block(&mut self) -> Kept<Vec<Stmt>> {
        self.expect_op("{")?;
        let mut statements = Vec::new();
        while !self.is_op("}") {
            if self.at_end() {
                return self.wanted("`}`");
            }
            statements.push(self.statement()?);
        }
        self.at += 1;
        Ok(statements)
    }

    /// The body of `if`, `for`, `while` or `do`: a block, or one statement.
    fn body(&mut self) -> Kept<Vec<Stmt>> {
        if self.is_op("{") {
            return self.block();
        }
        Ok(vec![self.statement()?])
    }

    /// `( condition )` after `if`, `while` or `switch`.
    fn head(&mut self) -> Kept<Expr> {
        self.expect_op("(")?;
        let value = self.expression(false)?;
        self.expect_op(")")?;
        Ok(value)
    }

    /// The names after `const`, `let` or `var`, each with its value.
    fn declarations(&mut self, no_in: bool) -> Kept<Vec<Bind>> {
        let mut items = Vec::new();
        loop {
            let pattern = self.pattern()?;
            let value = if self.take_op("=") { Some(self.assignment(no_in)?) } else { None };
            items.push(Bind { pattern, value });
            if !self.take_op(",") {
                return Ok(items);
            }
        }
    }

    fn for_loop(&mut self, line: usize) -> Kept<S> {
        if self.is_word("await") {
            return keep(line, "`for await`, which Zeno has not: it waits for no promise");
        }
        self.expect_op("(")?;
        let mut init = None;
        if !self.is_op(";") {
            let start = self.at;
            let kind = match self.tok().map(|tok| &tok.kind) {
                Some(T::Name(word)) if word == "var" || word == "const" => Some(if word == "var" { "var" } else { "const" }),
                Some(T::Name(word)) if word == "let" && self.ahead(1).is_some_and(|next| matches!(&next.kind, T::Name(name) if name != "in" && name != "of") || next.is_op("[") || next.is_op("{")) => {
                    Some("let")
                }
                _ => None,
            };
            if let Some(kind) = kind {
                self.at += 1;
                let pattern = self.pattern()?;
                if let Some(of) = self.for_each(Some(kind), pattern.clone())? {
                    return Ok(of);
                }
                let value = if self.take_op("=") { Some(self.assignment(true)?) } else { None };
                let mut items = vec![Bind { pattern, value }];
                if self.take_op(",") {
                    items.extend(self.declarations(true)?);
                }
                init = Some(Box::new(self.made(start, line, S::Declare { kind, items })));
            } else {
                let value = self.expression(true)?;
                if self.is_word("of") || self.is_word("in") {
                    let target = self.pattern_of(value)?;
                    return Ok(self.for_each(None, target)?.expect("`of` or `in` comes next"));
                }
                init = Some(Box::new(self.made(start, line, S::Expr(value))));
            }
        }
        self.expect_op(";")?;
        let condition = if self.is_op(";") { None } else { Some(self.expression(false)?) };
        self.expect_op(";")?;
        let step = if self.is_op(")") { None } else { Some(self.expression(false)?) };
        self.expect_op(")")?;
        let body = self.body()?;
        Ok(S::For { init, condition, step, body })
    }

    /// The rest of `for (x of xs)` or `for (k in o)`, if `of` or `in`
    /// comes next.
    fn for_each(&mut self, kind: Option<&'static str>, target: Pattern) -> Kept<Option<S>> {
        if self.take_word("of") {
            let items = self.assignment(false)?;
            self.expect_op(")")?;
            let body = self.body()?;
            return Ok(Some(S::ForOf { kind, target, items, body }));
        }
        if self.take_word("in") {
            let of = self.expression(false)?;
            self.expect_op(")")?;
            let body = self.body()?;
            return Ok(Some(S::ForIn { kind, target, of, body }));
        }
        Ok(None)
    }

    /// A statement made of what was read since `start`.
    fn made(&self, start: usize, line: usize, kind: S) -> Stmt {
        let from = self.toks[start].from;
        let to = self.toks[self.at.max(start + 1) - 1].to;
        Stmt { kind, line, from, to }
    }

    fn try_statement(&mut self, line: usize) -> Kept<S> {
        let body = self.block()?;
        if !self.take_word("catch") {
            if self.is_word("finally") {
                return keep(line, "`finally`, which Zeno has not");
            }
            return self.wanted("`catch`");
        }
        let name = if self.take_op("(") {
            let pattern = self.pattern()?;
            self.expect_op(")")?;
            Some(pattern)
        } else {
            None
        };
        let handler = self.block()?;
        if self.is_word("finally") {
            return keep(self.line(), "`finally`, which Zeno has not");
        }
        Ok(S::Try { body, name, handler })
    }

    fn switch(&mut self) -> Kept<S> {
        let of = self.head()?;
        self.expect_op("{")?;
        let mut cases = Vec::new();
        while !self.take_op("}") {
            let line = self.line();
            let test = if self.take_word("case") {
                Some(self.expression(false)?)
            } else if self.take_word("default") {
                None
            } else {
                return self.wanted("`case`, `default` or `}`");
            };
            self.expect_op(":")?;
            let mut body = Vec::new();
            while !(self.is_word("case") || self.is_word("default") || self.is_op("}")) {
                if self.at_end() {
                    return self.wanted("`}`");
                }
                body.push(self.statement()?);
            }
            cases.push(Case { test, body, line });
        }
        Ok(S::Switch { of, cases })
    }

    fn text(&mut self) -> Kept<String> {
        match self.tok().map(|tok| &tok.kind) {
            Some(T::Str(text)) => {
                self.at += 1;
                Ok(text.clone())
            }
            _ => self.wanted("the name of a module, between quotes"),
        }
    }

    /// A name after `import { ` or `export { `: any word, or a text.
    fn exported_name(&mut self) -> Kept<String> {
        match self.tok().map(|tok| &tok.kind) {
            Some(T::Name(name) | T::Str(name)) => {
                self.at += 1;
                Ok(name.clone())
            }
            _ => self.wanted("a name"),
        }
    }

    /// `{ a, b as c }` after `import` or `export`.
    fn names(&mut self) -> Kept<Vec<(String, String)>> {
        self.expect_op("{")?;
        let mut names = Vec::new();
        while !self.take_op("}") {
            let name = self.exported_name()?;
            let given = if self.take_word("as") { self.exported_name()? } else { name.clone() };
            names.push((name, given));
            if !self.is_op("}") {
                self.expect_op(",")?;
            }
        }
        Ok(names)
    }

    fn import(&mut self) -> Kept<S> {
        let (mut first, mut all, mut names) = (None, None, Vec::new());
        if !matches!(self.tok().map(|tok| &tok.kind), Some(T::Str(_))) {
            if !self.is_op("{") && !self.is_op("*") {
                first = Some(self.name()?);
                if !self.take_op(",") {
                    self.expect_word("from")?;
                    return self.import_end(first, all, names);
                }
            }
            if self.take_op("*") {
                self.expect_word("as")?;
                all = Some(self.name()?);
            } else {
                names = self.names()?;
            }
            self.expect_word("from")?;
        }
        self.import_end(first, all, names)
    }

    fn import_end(&mut self, first: Option<String>, all: Option<String>, names: Vec<(String, String)>) -> Kept<S> {
        let from = self.text()?;
        if (self.is_word("with") || self.is_word("assert")) && !self.newline() {
            return keep(self.line(), "an import with attributes (`with { ... }`), which Zeno has not");
        }
        self.end()?;
        Ok(S::Import { first, all, names, from })
    }

    fn export(&mut self, line: usize) -> Kept<S> {
        if self.take_word("default") {
            if self.take_word("function") {
                let func = self.function(line, false)?;
                return Ok(S::ExportDefault(Expr { kind: E::Function(Box::new(func)), line }));
            }
            if self.take_word("class") {
                let class = self.class(line, false)?;
                return Ok(S::ExportDefault(Expr { kind: E::Class(Box::new(class)), line }));
            }
            let value = self.assignment(false)?;
            self.end()?;
            return Ok(S::ExportDefault(value));
        }
        if self.is_op("*") {
            return keep(line, "`export *`, which gives the names of another module");
        }
        if self.is_op("{") {
            let names = self.names()?;
            if self.is_word("from") {
                return keep(line, "`export { } from`, which gives the names of another module");
            }
            self.end()?;
            return Ok(S::ExportNames(names));
        }
        Ok(S::Export(Box::new(self.statement()?)))
    }

    // --------------------------------------------- Functions and classes

    /// What comes after `function`: the name, the parameters, the body.
    /// A declaration has a name; a function as a value may have one.
    fn function(&mut self, line: usize, named: bool) -> Kept<Func> {
        if self.is_op("*") {
            return keep(line, "a generator (`function*`), which Zeno has not");
        }
        let name = if named || !self.is_op("(") { Some(self.name()?) } else { None };
        let params = self.params()?;
        let body = Body::Block(self.block()?);
        Ok(Func { name, params, body, arrow: false, line })
    }

    /// `(a, b = 2, { c })`.
    fn params(&mut self) -> Kept<Vec<Bind>> {
        self.expect_op("(")?;
        let mut params = Vec::new();
        while !self.take_op(")") {
            if self.is_op("...") {
                return keep(self.line(), "`...` in front of a parameter (a rest parameter), which Zeno has not");
            }
            let pattern = self.pattern()?;
            let value = if self.take_op("=") { Some(self.assignment(false)?) } else { None };
            params.push(Bind { pattern, value });
            if !self.is_op(")") {
                self.expect_op(",")?;
            }
        }
        Ok(params)
    }

    /// What comes after `class`.
    fn class(&mut self, line: usize, named: bool) -> Kept<Class> {
        let name = if named || !self.is_op("{") && !self.is_word("extends") { Some(self.name()?) } else { None };
        if self.is_word("extends") {
            return keep(line, "`extends`, which Zeno has not: a class of Zeno has no class above it");
        }
        self.expect_op("{")?;
        let mut members = Vec::new();
        while !self.take_op("}") {
            if self.take_op(";") {
                continue;
            }
            if self.at_end() {
                return self.wanted("`}`");
            }
            members.push(self.member()?);
        }
        Ok(Class { name, members, line })
    }

    /// Whether the token after the one the parser is at begins a key, as
    /// `name` after `static`, `get` or `async`.
    fn key_follows(&self) -> bool {
        self.ahead(1).is_some_and(|next| {
            !next.newline_before && (matches!(&next.kind, T::Name(_) | T::Str(_) | T::Number(_)) || next.is_op("[") || next.is_op("*"))
        })
    }

    fn member(&mut self) -> Kept<Member> {
        let line = self.line();
        if self.is_word("static") && (self.key_follows() || self.ahead(1).is_some_and(|next| next.is_op("{"))) {
            return keep(line, "`static`, which Zeno has not");
        }
        if (self.is_word("get") || self.is_word("set")) && self.key_follows() {
            return keep(line, "a getter or a setter (`get` or `set`), which Zeno has not");
        }
        if self.is_word("async") && self.key_follows() {
            return keep(line, "`async`, which Zeno has not: it waits for no promise");
        }
        if self.is_op("*") {
            return keep(line, "a generator (`*`), which Zeno has not");
        }
        if self.is_op("[") {
            return keep(line, "a field whose name is worked out (`[ ]`), which a class of Zeno has not");
        }
        let name = self.key()?;
        if let Key::Name(name) = &name {
            if name.starts_with('#') {
                return keep(line, format!("a private field (`{name}`), which Zeno has not"));
            }
        }
        if self.is_op("(") {
            let params = self.params()?;
            let body = Body::Block(self.block()?);
            let func_name = match &name {
                Key::Name(name) | Key::Str(name) | Key::Number(name) => Some(name.clone()),
                Key::Computed(_) => None,
            };
            return Ok(Member { name, kind: MemberKind::Method(Func { name: func_name, params, body, arrow: false, line }), line });
        }
        let value = if self.take_op("=") { Some(self.assignment(false)?) } else { None };
        self.end()?;
        Ok(Member { name, kind: MemberKind::Field(value), line })
    }

    /// The name of a field: a word (any word), a text, a number, or `[ ]`.
    fn key(&mut self) -> Kept<Key> {
        let key = match self.tok().map(|tok| &tok.kind) {
            Some(T::Name(name)) => Key::Name(name.clone()),
            Some(T::Str(text)) => Key::Str(text.clone()),
            Some(T::Number(number)) => Key::Number(number.clone()),
            Some(T::Op("[")) => {
                self.at += 1;
                let value = self.assignment(false)?;
                self.expect_op("]")?;
                return Ok(Key::Computed(value));
            }
            _ => return self.wanted("the name of a field"),
        };
        self.at += 1;
        Ok(key)
    }

    // ---------------------------------------------------------- Patterns

    /// Where a declaration or a parameter puts its value: a name, `[ ]`
    /// or `{ }`.
    fn pattern(&mut self) -> Kept<Pattern> {
        if self.take_op("[") {
            let mut items = Vec::new();
            while !self.take_op("]") {
                if self.take_op(",") {
                    items.push(None);
                    continue;
                }
                if self.is_op("...") {
                    return keep(self.line(), "`...` in a pattern (the rest of a list), which Zeno has not");
                }
                let pattern = self.pattern()?;
                let value = if self.take_op("=") { Some(self.assignment(false)?) } else { None };
                items.push(Some(Bind { pattern, value }));
                if !self.is_op("]") {
                    self.expect_op(",")?;
                }
            }
            return Ok(Pattern::Array(items));
        }
        if self.take_op("{") {
            let mut items = Vec::new();
            while !self.take_op("}") {
                if self.is_op("...") {
                    return keep(self.line(), "`...` in a pattern (the rest of an object), which Zeno has not");
                }
                let short = matches!(self.tok().map(|tok| &tok.kind), Some(T::Name(_))) && !self.ahead(1).is_some_and(|next| next.is_op(":"));
                let (key, pattern) = if short {
                    let name = self.name()?;
                    (Key::Name(name.clone()), Pattern::Name(name))
                } else {
                    let key = self.key()?;
                    self.expect_op(":")?;
                    (key, self.pattern()?)
                };
                let value = if self.take_op("=") { Some(self.assignment(false)?) } else { None };
                items.push((key, Bind { pattern, value }));
                if !self.is_op("}") {
                    self.expect_op(",")?;
                }
            }
            return Ok(Pattern::Object(items));
        }
        Ok(Pattern::Name(self.name()?))
    }

    /// The left of `=` read as a value, made into the pattern it stands
    /// for: `[a, b] = [b, a]`.
    fn pattern_of(&self, value: Expr) -> Kept<Pattern> {
        let line = value.line;
        match value.kind {
            E::Name(name) => Ok(Pattern::Name(name)),
            E::Member(..) | E::Index(..) => Ok(Pattern::Field(value)),
            E::Array(items) => {
                let mut out = Vec::new();
                for item in items {
                    match item.kind {
                        E::Hole => out.push(None),
                        E::Spread(_) => return keep(item.line, "`...` in a pattern (the rest of a list), which Zeno has not"),
                        _ => out.push(Some(self.bind_of(item)?)),
                    }
                }
                Ok(Pattern::Array(out))
            }
            E::Object(props) => {
                let mut out = Vec::new();
                for prop in props {
                    match prop {
                        Prop::Short(name, value) => out.push((Key::Name(name.clone()), Bind { pattern: Pattern::Name(name), value })),
                        Prop::Pair(key, value) => out.push((key, self.bind_of(value)?)),
                        Prop::Spread(_) => return keep(line, "`...` in a pattern (the rest of an object), which Zeno has not"),
                        Prop::Method(..) => return keep(line, "a method where a pattern was expected"),
                    }
                }
                Ok(Pattern::Object(out))
            }
            _ => keep(line, "a value that cannot be given a value, on the left of `=`"),
        }
    }

    /// An item of a list read as a pattern: `a`, or `a = 1`.
    fn bind_of(&self, value: Expr) -> Kept<Bind> {
        if let E::Assign { op: "=", target, value } = value.kind {
            return Ok(Bind { pattern: *target, value: Some(*value) });
        }
        Ok(Bind { pattern: self.pattern_of(value)?, value: None })
    }

    // ------------------------------------------------------- Expressions

    /// Values with `,` between them. `no_in`: `in` is not an operator
    /// here, as in the first part of `for ( ; ; )`.
    fn expression(&mut self, no_in: bool) -> Kept<Expr> {
        let first = self.assignment(no_in)?;
        if !self.is_op(",") {
            return Ok(first);
        }
        let line = first.line;
        let mut values = vec![first];
        while self.take_op(",") {
            values.push(self.assignment(no_in)?);
        }
        Ok(Expr { kind: E::Sequence(values), line })
    }

    /// Whether an arrow function begins here: `x =>` or `( ... ) =>`.
    fn arrow_ahead(&self) -> bool {
        match self.tok().map(|tok| &tok.kind) {
            Some(T::Name(name)) if !RESERVED.contains(&name.as_str()) => self.ahead(1).is_some_and(|next| next.is_op("=>")),
            Some(T::Op("(")) => self.closing(self.at).and_then(|close| self.toks.get(close + 1)).is_some_and(|next| next.is_op("=>")),
            _ => false,
        }
    }

    fn assignment(&mut self, no_in: bool) -> Kept<Expr> {
        let line = self.line();
        if self.is_word("async") && !self.ahead(1).is_some_and(|next| next.newline_before) && {
            let probe = Parser { toks: self.toks, at: self.at + 1 };
            probe.arrow_ahead() || probe.is_word("function")
        } {
            return keep(line, "`async`, which Zeno has not: it waits for no promise");
        }
        if self.is_word("yield") {
            return keep(line, "`yield`, which Zeno has not");
        }
        if self.arrow_ahead() {
            return self.arrow(no_in);
        }
        let left = self.conditional(no_in)?;
        let op = match self.tok().map(|tok| &tok.kind) {
            Some(T::Op(op)) if ASSIGNMENTS.contains(op) => *op,
            _ => return Ok(left),
        };
        if matches!(op, "<<=" | ">>=" | ">>>=" | "&=" | "|=" | "^=") {
            return keep(line, format!("`{op}`, which works on 32 bits in JavaScript"));
        }
        self.at += 1;
        let target = if op == "=" {
            self.pattern_of(left)?
        } else {
            match left.kind {
                E::Name(name) => Pattern::Name(name),
                E::Member(..) | E::Index(..) => Pattern::Field(left),
                _ => return keep(line, format!("a value that cannot be given a value, on the left of `{op}`")),
            }
        };
        let value = self.assignment(no_in)?;
        Ok(Expr { kind: E::Assign { op, target: Box::new(target), value: Box::new(value) }, line })
    }

    fn arrow(&mut self, no_in: bool) -> Kept<Expr> {
        let line = self.line();
        let params = if self.is_op("(") { self.params()? } else { vec![Bind { pattern: Pattern::Name(self.name()?), value: None }] };
        self.expect_op("=>")?;
        let body = if self.is_op("{") { Body::Block(self.block()?) } else { Body::Expr(Box::new(self.assignment(no_in)?)) };
        Ok(Expr { kind: E::Function(Box::new(Func { name: None, params, body, arrow: true, line })), line })
    }

    fn conditional(&mut self, no_in: bool) -> Kept<Expr> {
        let condition = self.binary(1, no_in)?;
        if !self.take_op("?") {
            return Ok(condition);
        }
        let line = condition.line;
        let then = self.assignment(false)?;
        self.expect_op(":")?;
        let otherwise = self.assignment(no_in)?;
        Ok(Expr { kind: E::Conditional { condition: Box::new(condition), then: Box::new(then), otherwise: Box::new(otherwise) }, line })
    }

    /// The operator between two values at the token the parser is at.
    fn operator(&self, no_in: bool) -> Option<(&'static str, u8)> {
        let op: &'static str = match self.tok().map(|tok| &tok.kind) {
            Some(T::Op(op)) => op,
            Some(T::Name(word)) if word == "instanceof" => "instanceof",
            Some(T::Name(word)) if word == "in" && !no_in => "in",
            _ => return None,
        };
        binding(op).map(|binds| (op, binds))
    }

    /// Values with operators between them, each binding as closely as it
    /// does in JavaScript; `**` from the right.
    fn binary(&mut self, least: u8, no_in: bool) -> Kept<Expr> {
        let mut left = self.unary()?;
        while let Some((op, binds)) = self.operator(no_in) {
            if binds < least {
                break;
            }
            let line = self.line();
            match op {
                "|" | "^" | "&" | "<<" | ">>" | ">>>" => return keep(line, format!("`{op}`, which works on 32 bits in JavaScript")),
                "instanceof" => return keep(line, "`instanceof`, which Zeno has not"),
                _ => {}
            }
            self.at += 1;
            let right = if op == "**" { self.binary(binds, no_in)? } else { self.binary(binds + 1, no_in)? };
            let line = left.line;
            let kind = if matches!(op, "&&" | "||" | "??") {
                E::Logic(op, Box::new(left), Box::new(right))
            } else {
                E::Binary(op, Box::new(left), Box::new(right))
            };
            left = Expr { kind, line };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Kept<Expr> {
        let line = self.line();
        let op: &'static str = match self.tok().map(|tok| &tok.kind) {
            Some(T::Op(op @ ("!" | "-" | "+" | "~" | "++" | "--"))) => op,
            Some(T::Name(word)) if matches!(word.as_str(), "typeof" | "void" | "delete" | "await") => match word.as_str() {
                "typeof" => "typeof",
                "void" => "void",
                "delete" => "delete",
                _ => "await",
            },
            _ => return self.postfix(),
        };
        match op {
            "~" => return keep(line, "`~`, which works on 32 bits in JavaScript"),
            "typeof" => return keep(line, "`typeof`, which Zeno has not"),
            "await" => return keep(line, "`await`, which Zeno has not: it waits for no promise"),
            _ => {}
        }
        self.at += 1;
        let value = self.unary()?;
        if op == "++" || op == "--" {
            return Ok(Expr { kind: E::Update { op, prefix: true, target: Box::new(value) }, line });
        }
        Ok(Expr { kind: E::Unary(op, Box::new(value)), line })
    }

    fn postfix(&mut self) -> Kept<Expr> {
        let value = self.call()?;
        // `a\n++b` is `a; ++b`.
        if (self.is_op("++") || self.is_op("--")) && !self.newline() {
            let op = if self.is_op("++") { "++" } else { "--" };
            self.at += 1;
            let line = value.line;
            return Ok(Expr { kind: E::Update { op, prefix: false, target: Box::new(value) }, line });
        }
        Ok(value)
    }

    /// A value, then each `.name`, `[ ]` and `( )` after it.
    fn call(&mut self) -> Kept<Expr> {
        let mut value = if self.is_word("new") { self.new_value()? } else { self.primary()? };
        loop {
            let line = value.line;
            if self.take_op(".") {
                let name = self.member_name()?;
                value = Expr { kind: E::Member(Box::new(value), name), line };
            } else if self.is_op("?.") {
                return keep(self.line(), "`?.`, which Zeno has not");
            } else if self.take_op("[") {
                let index = self.expression(false)?;
                self.expect_op("]")?;
                value = Expr { kind: E::Index(Box::new(value), Box::new(index)), line };
            } else if self.is_op("(") {
                let args = self.args()?;
                value = Expr { kind: E::Call { function: Box::new(value), args }, line };
            } else if matches!(self.tok().map(|tok| &tok.kind), Some(T::Template(_))) {
                return keep(self.line(), "a text between back quotes given to a function (a tagged template), which Zeno has not");
            } else {
                return Ok(value);
            }
        }
    }

    /// The name after `.`: any word, but not `#private`.
    fn member_name(&mut self) -> Kept<String> {
        match self.tok().map(|tok| &tok.kind) {
            Some(T::Name(name)) if name.starts_with('#') => keep(self.line(), format!("a private field (`{name}`), which Zeno has not")),
            Some(T::Name(name)) => {
                self.at += 1;
                Ok(name.clone())
            }
            _ => self.wanted("the name of a field"),
        }
    }

    /// `new A(1)`: the class is a name and its fields, with no call.
    fn new_value(&mut self) -> Kept<Expr> {
        let line = self.line();
        self.at += 1;
        if self.is_op(".") {
            return keep(line, "`new.target`, which Zeno has not");
        }
        let mut class = if self.is_word("new") { self.new_value()? } else { self.primary()? };
        loop {
            if self.take_op(".") {
                let name = self.member_name()?;
                class = Expr { kind: E::Member(Box::new(class), name), line };
            } else if self.take_op("[") {
                let index = self.expression(false)?;
                self.expect_op("]")?;
                class = Expr { kind: E::Index(Box::new(class), Box::new(index)), line };
            } else {
                break;
            }
        }
        let args = if self.is_op("(") { self.args()? } else { Vec::new() };
        Ok(Expr { kind: E::New { class: Box::new(class), args }, line })
    }

    /// `(a, ...b)`: the values given to a call.
    fn args(&mut self) -> Kept<Vec<Expr>> {
        self.expect_op("(")?;
        let mut args = Vec::new();
        while !self.take_op(")") {
            let line = self.line();
            if self.take_op("...") {
                let value = self.assignment(false)?;
                args.push(Expr { kind: E::Spread(Box::new(value)), line });
            } else {
                args.push(self.assignment(false)?);
            }
            if !self.is_op(")") {
                self.expect_op(",")?;
            }
        }
        Ok(args)
    }

    fn primary(&mut self) -> Kept<Expr> {
        let Some(tok) = self.tok() else {
            return self.wanted("a value");
        };
        let line = tok.line;
        let kind = match &tok.kind {
            T::Name(word) => match word.as_str() {
                "this" => E::This,
                "true" => E::True,
                "false" => E::False,
                "null" => E::Null,
                "function" => {
                    self.at += 1;
                    return Ok(Expr { kind: E::Function(Box::new(self.function(line, false)?)), line });
                }
                "class" => {
                    self.at += 1;
                    return Ok(Expr { kind: E::Class(Box::new(self.class(line, false)?)), line });
                }
                "super" => return keep(line, "`super`, which Zeno has not: a class of Zeno has no class above it"),
                "import" => return keep(line, "`import( )` or `import.meta`, which Zeno has not"),
                _ if word.starts_with('#') => return keep(line, format!("a private field (`{word}`), which Zeno has not")),
                _ if RESERVED.contains(&word.as_str()) => return self.wanted("a value"),
                _ => E::Name(word.clone()),
            },
            T::Number(number) if number.ends_with('n') => return keep(line, format!("a BigInt (`{number}`), which Zeno has not")),
            T::Number(number) => E::Number(number.clone()),
            T::Str(text) => E::Str(text.clone()),
            T::Regex(pattern) => return keep(line, format!("a pattern (`{pattern}`, a regular expression), which Zeno has not")),
            T::Template(parts) => {
                let mut out = Vec::new();
                for part in parts {
                    match part {
                        Part::Text(text) => out.push(TPart::Text(text.clone())),
                        Part::Code(toks) => out.push(TPart::Code(inside(toks, line)?)),
                    }
                }
                E::Template(out)
            }
            T::Op("(") => {
                self.at += 1;
                let value = self.expression(false)?;
                self.expect_op(")")?;
                return Ok(value);
            }
            T::Op("[") => {
                self.at += 1;
                return self.array(line);
            }
            T::Op("{") => {
                self.at += 1;
                return self.object(line);
            }
            T::Op(_) => return self.wanted("a value"),
        };
        self.at += 1;
        Ok(Expr { kind, line })
    }

    fn array(&mut self, line: usize) -> Kept<Expr> {
        let mut items = Vec::new();
        while !self.take_op("]") {
            let at = self.line();
            if self.take_op(",") {
                items.push(Expr { kind: E::Hole, line: at });
                continue;
            }
            if self.take_op("...") {
                let value = self.assignment(false)?;
                items.push(Expr { kind: E::Spread(Box::new(value)), line: at });
            } else {
                items.push(self.assignment(false)?);
            }
            if !self.is_op("]") {
                self.expect_op(",")?;
            }
        }
        Ok(Expr { kind: E::Array(items), line })
    }

    fn object(&mut self, line: usize) -> Kept<Expr> {
        let mut props = Vec::new();
        while !self.take_op("}") {
            let at = self.line();
            if self.take_op("...") {
                props.push(Prop::Spread(self.assignment(false)?));
            } else if (self.is_word("get") || self.is_word("set")) && self.key_follows() {
                return keep(at, "a getter or a setter (`get` or `set`), which Zeno has not");
            } else if self.is_word("async") && self.key_follows() {
                return keep(at, "`async`, which Zeno has not: it waits for no promise");
            } else if self.is_op("*") {
                return keep(at, "a generator (`*`), which Zeno has not");
            } else {
                let key = self.key()?;
                if self.take_op(":") {
                    props.push(Prop::Pair(key, self.assignment(false)?));
                } else if self.is_op("(") {
                    let params = self.params()?;
                    let body = Body::Block(self.block()?);
                    let name = match &key {
                        Key::Name(name) | Key::Str(name) | Key::Number(name) => Some(name.clone()),
                        Key::Computed(_) => None,
                    };
                    props.push(Prop::Method(key, Func { name, params, body, arrow: false, line: at }));
                } else {
                    let Key::Name(name) = key else {
                        return self.wanted("`:`");
                    };
                    if RESERVED.contains(&name.as_str()) {
                        return self.wanted("`:`");
                    }
                    let value = if self.take_op("=") { Some(self.assignment(false)?) } else { None };
                    props.push(Prop::Short(name, value));
                }
            }
            if !self.is_op("}") {
                self.expect_op(",")?;
            }
        }
        Ok(Expr { kind: E::Object(props), line })
    }
}

/// The tokens of a `${ }` read as one value, every token used.
fn inside(toks: &[Tok], line: usize) -> Kept<Expr> {
    let mut parser = Parser { toks, at: 0 };
    let value = parser.expression(false)?;
    if !parser.at_end() {
        return keep(line, format!("{} inside `${{ }}`, after its value", describe(parser.tok())));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::super::{lex, pieces};
    use super::*;

    /// Each piece of the source, read.
    fn read_all(source: &str) -> Vec<Result<Kept<Stmt>, Keep>> {
        let lexed = lex(source).unwrap();
        pieces(&lexed).iter().map(|piece| read(&lexed.toks[piece.from..piece.to])).collect()
    }

    /// The one piece of the source, read into the tree.
    fn one(source: &str) -> S {
        let read = read_all(source);
        assert_eq!(read.len(), 1, "{source}: {read:?}");
        match read.into_iter().next().unwrap() {
            Ok(Ok(statement)) => statement.kind,
            other => panic!("{source}: {other:?}"),
        }
    }

    /// Why the one piece of the source is kept.
    fn kept(source: &str) -> Keep {
        match read_all(source).into_iter().next().unwrap() {
            Ok(Err(keep)) => keep,
            other => panic!("{source}: {other:?}"),
        }
    }

    fn name(word: &str) -> Expr {
        Expr { kind: E::Name(word.to_string()), line: 1 }
    }

    fn number(digits: &str) -> Expr {
        Expr { kind: E::Number(digits.to_string()), line: 1 }
    }

    #[test]
    fn every_construct_zeno_has_is_read_into_the_tree() {
        // Each form of section 1 of the plan reads, every token used.
        let sources = [
            "const x = 1",
            "let a = 1, b",
            "var total = 0;",
            "let x;",
            "function f(a, b = 2) { return a + b }",
            "const f = (a) => a * 2",
            "const g = function () { return 1 }",
            "const h = x => { return x }",
            "const ys = xs.map(x => x * 2).filter(x => x > 0)",
            "xs.forEach(x => { console.log(x) })",
            "const s = xs.reduce((a, x) => a + x, 0)",
            "xs.sort((a, b) => a.f - b.f)",
            "xs.push(1); ",
            "const ys = [...xs, y]",
            "const zs = new Array(n).fill(0)",
            "const [a, b] = xs",
            "const {name, age: years = 0} = user",
            "console.log(`a is ${a + 1} and ${`b ${b}`}`)",
            "const t = \"a\" + n",
            "if (a === b && c !== null || !d) { f() } else if (x == null) g(); else { h() }",
            "const v = c ? a : b",
            "for (let i = 0; i < n; i++) { total += i }",
            "for (;;) break",
            "for (const x of xs) console.log(x)",
            "for (const [i, x] of xs.entries()) {}",
            "for (x of xs) {}",
            "for (const k in o) {}",
            "while (n > 0) { n -= 1; continue }",
            "do { n-- } while (n > 0)",
            "switch (x) { case 1: case 2: f(); break; default: g() }",
            "class Meter { count = 0; constructor(start) { this.count = start } add(n) { this.count += n; return this } }",
            "const point = {x: 1, y: 2, 'z': 3, 4: 'four', [k]: v, x, f() { return 1 }, ...rest}",
            "const m = new Map()",
            "throw new Error(m)",
            "try { f() } catch (e) { console.log(e.message) }",
            "try { f() } catch { }",
            "const n = parseInt(s, 10) + parseFloat(t) ** 2 ** 3",
            "process.exit(1)",
            "\"use strict\"",
            "if (require.main === module) { main() }",
            "delete o[k]",
            "const r = (a, b)",
            "x = y = 0",
            "[a, b] = [b, a]",
            "({ a, b = 2 } = o)",
            "o.count ??= 0",
            "label = { a: 1 }",
            "const big = Math.max(...xs)",
            "let elements = [1, , 3]",
            "a\n++b",
            "import fs from \"fs\"",
            "import * as path from \"node:path\"",
            "import { readFileSync as read, writeFileSync } from \"fs\";",
            "import def, { a } from \"m\"",
            "import \"./side.js\"",
            "export const a = 1",
            "export function f() {}",
            "export default function () {}",
            "export default class {}",
            "export default 42",
            "export { a, b as c }",
            ";",
            "{ let x = 1 }",
        ];
        for source in sources {
            for (i, piece) in read_all(source).into_iter().enumerate() {
                assert!(matches!(piece, Ok(Ok(_))), "{source}, piece {i}: {piece:?}");
            }
        }
    }

    #[test]
    fn the_tree_holds_what_was_written() {
        assert_eq!(
            one("const x = 1 + 2 * 3"),
            S::Declare {
                kind: "const",
                items: vec![Bind {
                    pattern: Pattern::Name("x".to_string()),
                    value: Some(Expr {
                        kind: E::Binary("+", Box::new(number("1")), Box::new(Expr { kind: E::Binary("*", Box::new(number("2")), Box::new(number("3"))), line: 1 })),
                        line: 1
                    }),
                }],
            }
        );
        // `**` binds from the right; `-` from the left.
        let S::Expr(Expr { kind: E::Binary("**", left, _), .. }) = one("2 ** 3 ** 2") else { panic!() };
        assert_eq!(*left, number("2"));
        let S::Expr(Expr { kind: E::Binary("-", left, _), .. }) = one("a - b - c") else { panic!() };
        assert!(matches!(left.kind, E::Binary("-", ..)));
        // `a || b && c` is `a || (b && c)`.
        let S::Expr(Expr { kind: E::Logic("||", left, right), .. }) = one("a || b && c") else { panic!() };
        assert_eq!(*left, name("a"));
        assert!(matches!(right.kind, E::Logic("&&", ..)));
        // `new A(1).f()` calls `f` of the new `A`.
        let S::Expr(Expr { kind: E::Call { function, .. }, .. }) = one("new A(1).f()") else { panic!() };
        let E::Member(of, field) = function.kind else { panic!() };
        assert_eq!(field, "f");
        assert!(matches!(of.kind, E::New { .. }));
        // `else if` is an `if` alone in `otherwise`.
        let S::If { otherwise: Some(otherwise), .. } = one("if (a) f()\nelse if (b) g()") else { panic!() };
        assert!(matches!(otherwise[..], [Stmt { kind: S::If { .. }, .. }]));
        // A text between back quotes keeps its parts.
        let S::Expr(Expr { kind: E::Template(parts), .. }) = one("`a${b}c`") else { panic!() };
        assert_eq!(parts, vec![TPart::Text("a".to_string()), TPart::Code(name("b")), TPart::Text("c".to_string())]);
        // `for (x in o)` is not read as `x in o`.
        assert!(matches!(one("for (k in o) f(k)"), S::ForIn { kind: None, .. }));
        // `return` ends at its line end.
        let lexed = lex("function f() {\n  return\n  1\n}").unwrap();
        let S::Function(func) = read(&lexed.toks).unwrap().unwrap().kind else { panic!() };
        let Body::Block(body) = func.body else { panic!() };
        assert_eq!(body.len(), 2);
        assert_eq!(body[0].kind, S::Return(None));
    }

    #[test]
    fn a_statement_knows_where_it_is_in_the_source() {
        let source = "let a = 1;\nconsole.log(a)";
        let lexed = lex(source).unwrap();
        let cut = pieces(&lexed);
        let second = read(&lexed.toks[cut[1].from..cut[1].to]).unwrap().unwrap();
        assert_eq!(second.line, 2);
        assert_eq!(&source[second.from..second.to], "console.log(a)");
        let first = read(&lexed.toks[cut[0].from..cut[0].to]).unwrap().unwrap();
        assert_eq!(&source[first.from..first.to], "let a = 1;");
    }

    #[test]
    fn each_kept_construct_gives_its_line_and_words() {
        let cases = [
            ("class A extends B {}", "`extends`"),
            ("class A { static n = 1 }", "`static`"),
            ("class A { get n() { return 1 } }", "a getter or a setter"),
            ("class A { #n = 1 }", "a private field (`#n`)"),
            ("function* f() {}", "a generator"),
            ("const o = { *f() {} }", "a generator"),
            ("try { f() } finally { g() }", "`finally`"),
            ("try { f() } catch (e) {} finally { g() }", "`finally`"),
            ("outer: for (;;) {}", "a label (`outer:`)"),
            ("for (;;) { break outer }", "`break` with a label"),
            ("const p = /ab+c/g", "a pattern (`/ab+c/g`"),
            ("const t = tag`a${b}`", "a tagged template"),
            ("const t = typeof x", "`typeof`"),
            ("const t = x instanceof A", "`instanceof`"),
            ("const n = a?.b", "`?.`"),
            ("const n = a | b", "`|`, which works on 32 bits"),
            ("const n = a >>> 0", "`>>>`, which works on 32 bits"),
            ("const n = ~a", "`~`, which works on 32 bits"),
            ("n <<= 1", "`<<=`, which works on 32 bits"),
            ("async function main() {}", "`async`"),
            ("const f = async () => 1", "`async`"),
            ("const f = async x => 1", "`async`"),
            ("const f = async function () {}", "`async`"),
            ("const n = await f()", "`await`"),
            ("for await (const x of xs) {}", "`for await`"),
            ("function f(...rest) {}", "a rest parameter"),
            ("const [a, ...rest] = xs", "the rest of a list"),
            ("const {a, ...rest} = o", "the rest of an object"),
            ("const n = 10n", "a BigInt (`10n`)"),
            ("with (o) {}", "`with`"),
            ("debugger", "`debugger`"),
            ("const m = import(\"m\")", "`import( )`"),
            ("const o = { get n() { return 1 } }", "a getter or a setter"),
            ("export * from \"m\"", "`export *`"),
        ];
        for (source, words) in cases {
            let keep = kept(source);
            assert_eq!(keep.line, 1, "{source}");
            assert!(keep.why.contains(words), "{source}: {}", keep.why);
        }
        // The line is the line of what is kept.
        let keep = kept("function f() {\n  const t = 1\n  return typeof t\n}");
        assert_eq!(keep.line, 3);
    }

    #[test]
    fn a_piece_the_parser_does_not_use_up_keeps_the_whole_file() {
        // `pieces` and the parser are made to agree on every piece the
        // tests of `pieces` cut; a disagreement can only be made by hand.
        let lexed = lex("a\nb").unwrap();
        let disagreement = read(&lexed.toks).unwrap_err();
        assert!(disagreement.why.contains("ends before `b`"), "{}", disagreement.why);
        let lexed = lex("a +").unwrap();
        let disagreement = read(&lexed.toks).unwrap_err();
        assert!(disagreement.why.contains("goes on past where the file was cut"), "{}", disagreement.why);
    }

    #[test]
    fn the_parser_and_pieces_agree_on_a_file_with_no_semicolons() {
        let source = "const a = 1\nconst b = a\n(function () {})()\nlet c = b\n++c\nconst d = `x`\n[1, 2].forEach(f)\nreturn_ = 1\nif (a) b\nelse c\ndo x++\nwhile (x < 3)\nconsole.log(a)";
        for (i, piece) in read_all(source).into_iter().enumerate() {
            assert!(matches!(piece, Ok(Ok(_))), "piece {i}: {piece:?}");
        }
    }

    /// Reads every file listed in the file `ZENO_JS_PROBE` names, and
    /// prints each disagreement and a count of what was kept. A check by
    /// hand on real JavaScript: `cargo test probe_files -- --ignored`.
    #[test]
    #[ignore]
    fn probe_files() {
        let Ok(list) = std::env::var("ZENO_JS_PROBE") else { return };
        let list = std::fs::read_to_string(list).unwrap();
        let (mut files, mut read_files, mut disagree) = (0, 0, 0);
        let mut reasons: std::collections::BTreeMap<String, usize> = Default::default();
        for path in list.lines() {
            let Ok(source) = std::fs::read_to_string(path) else { continue };
            let Ok(lexed) = lex(&source) else { continue };
            files += 1;
            let mut all_read = true;
            for piece in pieces(&lexed) {
                match read(&lexed.toks[piece.from..piece.to]) {
                    Ok(Ok(_)) => {}
                    Ok(Err(keep)) => {
                        all_read = false;
                        if keep.why.contains("expected") && std::env::var("ZENO_JS_SHOW").is_ok() {
                            println!("EXPECTED {path}:{}: {}", keep.line, keep.why);
                        }
                        let words: String = keep.why.split(", which").next().unwrap().chars().take(70).collect();
                        *reasons.entry(words).or_default() += 1;
                    }
                    Err(keep) => {
                        disagree += 1;
                        println!("DISAGREE {path}:{}: {}", keep.line, keep.why);
                        break;
                    }
                }
            }
            if all_read {
                read_files += 1;
            }
        }
        let mut reasons: Vec<_> = reasons.into_iter().collect();
        reasons.sort_by(|a, b| b.1.cmp(&a.1));
        for (why, count) in reasons.iter().take(40) {
            println!("{count:6} {why}");
        }
        println!("files {files}, every piece read {read_files}, disagreements {disagree}");
    }
}
