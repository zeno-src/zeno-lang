//! The syntax tree: what a Zeno program looks like once the parser has
//! worked out its structure.
//!
//! Tokens are flat ("let", "x", "=", "1", "+", "2"). The tree is nested:
//! a `Let` statement that holds a `Binary` expression that holds two numbers.
//! Every later stage (interpreter, type checker, code generator) walks this tree.
//!
//! There are two main kinds of node:
//! - a **statement** does something: declare a variable, loop, return.
//! - an **expression** produces a value: `1 + 2`, `area(shape)`, `user.name`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::ints::Width;
use crate::token::Span;

/// Where a name is written that the tree keeps no other place for: in a
/// type, a field's or a parameter's declaration, a named argument, a
/// pattern, an import (13.6). An editor asks for it, to list every use
/// of a name and to rename it. It is never part of what a tree means:
/// two trees that differ only in their places are equal, it is never
/// printed, and nothing that runs or is compiled reads it. Lines and
/// columns as in a `Span`; 0 where the compiler made the name itself.
/// Two `u32`s, so that a type or a statement grows as little as it can.
#[derive(Clone, Copy, Default)]
pub struct At {
    line: u32,
    col: u32,
}

impl At {
    pub fn of(span: Span) -> At {
        At { line: span.line as u32, col: span.col as u32 }
    }

    /// The place, if the name was written in a file.
    pub fn span(self) -> Option<Span> {
        (self.line != 0).then(|| Span { line: self.line as usize, col: self.col as usize })
    }

    /// The place of a function that the compiler writes around one of
    /// the program's own, and calls itself: the function `steps` makes
    /// to step a task (audit memory-14). No place in a file, as with
    /// `At::default()`, so nothing shows it.
    pub fn compilers_own() -> At {
        At { line: 0, col: u32::MAX }
    }

    pub fn is_compilers_own(self) -> bool {
        self.line == 0 && self.col == u32::MAX
    }

    /// The line and column, as `Program::written_in_full` and
    /// `Types::patterns` keep them.
    pub fn key(self) -> (usize, usize) {
        (self.line as usize, self.col as usize)
    }
}

/// What the checker found a name in a pattern to mean where an engine,
/// which asks on its own, would read it otherwise (decision 117).
/// `Program::with_patterns` writes each so before the program is checked
/// again, and every engine then reads what the checker read.
#[derive(Debug, Clone, PartialEq)]
pub enum PatternMade {
    /// A `const`: compared with, as a value written out is.
    Const(String),
    /// A case of an enum of another file, by its full name (`shapes.Ok`),
    /// which no other name can have.
    Case(String),
    /// A case of an enum of the program's first file that a name of its
    /// spelling hides there (`case State.Idle` with a parameter `Idle`):
    /// compared with `State.Idle`.
    CaseValue(String, String),
}

impl PartialEq for At {
    fn eq(&self, _: &At) -> bool {
        true
    }
}

impl std::fmt::Debug for At {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("_")
    }
}

/// The places of the names of an import, one for each. Equal whatever
/// they hold, as `At` is.
#[derive(Clone, Default)]
pub struct Places(pub Vec<At>);

impl PartialEq for Places {
    fn eq(&self, _: &Places) -> bool {
        true
    }
}

impl std::fmt::Debug for Places {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("_")
    }
}

/// A whole source file.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// True when the file begins with the line `strict`, which asks for
    /// every type to be known before the program runs.
    pub strict: bool,
    pub statements: Vec<Stmt>,
    /// The names the file declares with `private` in front: what it
    /// declares at its top and keeps to itself.
    pub private: Vec<String>,
    /// The other files of the program, when it has several: the files it
    /// imports, and the files those import. `modules.rs` fills this in,
    /// and puts their statements in front of this file's.
    pub modules: Vec<ModuleFile>,
    /// What a line `memory owned` or `memory collector` at the top of the
    /// file says, if it has one (decision 22.9).
    pub memory: Option<Memory>,
    /// Where a name in a pattern was written with its enum or its module
    /// in front (`State.Idle`, `proto.ACK`), by line and column: it is the
    /// case or the `const` it names, whatever its last word means there
    /// (decision 117). `modules.rs` writes the case's own name in its
    /// place, so this is how the checker still knows.
    pub written_in_full: HashSet<(usize, usize)>,
    /// True once the checker's notes have been written into the program:
    /// its patterns (117) or a task function's steps (71.3). A range's
    /// end there may then be what the rewrite made of a `const`, a field
    /// or a name of its own, and is not held to what may be written.
    pub rewritten: bool,
}

/// How a file asks for its memory to be freed: `memory owned` or `memory
/// collector` at its top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    Collector,
    Owned,
}

impl Program {
    /// A build leaves the tests of a program out. They are not in what
    /// is built, and they are not held to the rules of the build: a
    /// test may share a list in a program that is built with no
    /// collector (decision 10.20).
    pub fn without_tests(mut self) -> Program {
        self.statements.retain(|statement| !matches!(statement.kind, StmtKind::Test { .. }));
        self
    }

    /// `count += 1` on a `u8` means `count = u8(count + 1)`: the sum is
    /// an int, and it is checked to fit where it is stored (decision
    /// 10.27). The checker finds each such statement and says where it
    /// is, with the size of what it stores into, and here each one is
    /// made the statement it means. Every engine then runs or compiles
    /// the long form, which it could do already, so there is nothing
    /// for the four of them to do alike.
    pub fn with_fits(mut self, fits: &HashMap<(usize, usize), Width>) -> Program {
        let mut visit = |node: Node| {
            let Node::Stmt(statement) = node else {
                return;
            };
            let span = statement.span;
            let StmtKind::Assign { target, op, value } = &mut statement.kind else {
                return;
            };
            let (Some(operator), Some(width)) = (*op, fits.get(&(span.line, span.col))) else {
                return;
            };
            let nothing = Expr { kind: ExprKind::None, span };
            let sum = ExprKind::Binary {
                op: operator,
                left: Box::new(target.clone()),
                right: Box::new(std::mem::replace(value, nothing)),
            };
            let convert = Expr { kind: ExprKind::Name(width.name.to_string()), span };
            let args = vec![Arg { name: None, value: Expr { kind: sum, span }, at: At::default() }];
            *value = Expr { kind: ExprKind::Call { callee: Box::new(convert), args }, span };
            *op = None;
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `put(x & 0xFF)` where a u8 is wanted means `put(u8(x & 0xFF))`
    /// (decision 84.4). The checker saw that it fits, and says where the
    /// right side of each such `&`, `|`, `^`, `>>` or `%` starts: a
    /// binary's own place is its left side's, which `(a & b) | c` shares
    /// with `a & b`. Every engine then meets only the conversion.
    pub fn with_cut_to_fit(mut self, mut cut: HashMap<(usize, usize), Width>) -> Program {
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let ExprKind::Binary { right, .. } = &expr.kind else { return };
            let Some(width) = cut.remove(&(right.span.line, right.span.col)) else { return };
            let span = expr.span;
            let value = std::mem::replace(expr, Expr { kind: ExprKind::None, span });
            let callee = Box::new(Expr { kind: ExprKind::Name(width.name.to_string()), span });
            expr.kind = ExprKind::Call { callee, args: vec![Arg { name: None, value, at: At::default() }] };
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `let mark: u16 = MARK`: a name the checker makes the number, or a
    /// sum of such, where a sized number or an f32 is wanted is that
    /// number written out (decision 108.2), which the passes after this
    /// one and every engine take as they take a written number. A sum
    /// starts where its left side does, so the outermost, met first, is
    /// the one.
    pub fn with_named_numbers(mut self, mut numbers: HashMap<(usize, usize), (crate::checker::Named, String)>) -> Program {
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            if !matches!(expr.kind, ExprKind::Name(_) | ExprKind::Binary { .. } | ExprKind::Unary { .. }) {
                return;
            }
            let span = expr.span;
            // `HALF + x` starts where `HALF` does: the text says which.
            let Some((_, text)) = numbers.get(&(span.line, span.col)) else { return };
            let printed = crate::printer::expr(expr);
            if printed != *text && printed != format!("({text})") {
                return;
            }
            let Some((number, _)) = numbers.remove(&(span.line, span.col)) else { return };
            expr.kind = match number {
                crate::checker::Named::Whole(n) if n < 0 => ExprKind::Unary {
                    op: UnaryOp::Neg,
                    operand: Box::new(Expr { kind: ExprKind::Int(n.unsigned_abs()), span }),
                },
                crate::checker::Named::Whole(n) => ExprKind::Int(n as u64),
                crate::checker::Named::Real(x) => ExprKind::Float(x),
            };
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `let gain: f32 = 0.5` means `let gain: f32 = f32(0.5)`, and an f32
    /// that goes where a float is wanted is `float( )` of it (decision
    /// 41). The checker says where each such float and f32 begins, and
    /// here each is put in its call. Every engine then meets only `f32( )`
    /// and `float( )`, which it can do already.
    pub fn with_f32s(
        mut self,
        mut f32s: HashSet<(usize, usize)>,
        mut sums: HashMap<(usize, usize), f64>,
        mut widened: HashSet<(usize, usize)>,
    ) -> Program {
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let span = expr.span;
            // A sum of known numbers where an f32 is wanted: `f32(<its
            // value>)`, a written float in `f32( )` as every engine meets it
            // (104.4). A sum starts where its left side does, so the
            // outermost, met first, is the one.
            if matches!(expr.kind, ExprKind::Binary { .. } | ExprKind::Unary { .. }) {
                if let Some(x) = sums.remove(&(span.line, span.col)) {
                    let value = Expr { kind: ExprKind::Float(x), span };
                    let callee = Box::new(Expr { kind: ExprKind::Name("f32".to_string()), span });
                    expr.kind = ExprKind::Call { callee, args: vec![Arg { name: None, value, at: At::default() }] };
                    return;
                }
            }
            let name = if matches!(expr.kind, ExprKind::Float(_)) && f32s.remove(&(span.line, span.col)) {
                "f32"
            } else if widened.remove(&(span.line, span.col)) {
                "float"
            } else {
                return;
            };
            let value = std::mem::replace(expr, Expr { kind: ExprKind::None, span });
            let callee = Box::new(Expr { kind: ExprKind::Name(name.to_string()), span });
            expr.kind = ExprKind::Call { callee, args: vec![Arg { name: None, value, at: At::default() }] };
        };
        // The ends of a range on an f32 are f32s too (135.1).
        visit_with_patterns(&mut self.statements, &mut visit);
        self
    }

    /// The places where a u64 is written or worked out in a way that
    /// every engine should meet as a plain call (decision 42):
    ///
    /// - a whole number written where a u64 is wanted becomes
    ///   `u64..of(n)`, and one past the largest int is written as the int
    ///   with the same 64 bits: `18446744073709551615` is `u64..of(-1)`;
    /// - `a * b` straight inside `u64.wrap( )` becomes `u64..mul(a, b)`,
    ///   and so do `+`, `-` and `<<`, found by where their right side is;
    /// - `u8.max` becomes `u8(255)`, `u64.wrap` becomes `u64..of`.
    ///
    /// No name a program writes has two dots in a row.
    pub fn with_u64s(
        mut self,
        mut wholes: HashSet<(usize, usize)>,
        mut wrapping: HashMap<(usize, usize), &'static str>,
        mut limits: HashMap<(usize, usize), Expr>,
    ) -> Program {
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let span = expr.span;
            let key = (span.line, span.col);
            match &mut expr.kind {
                ExprKind::Int(n) if wholes.remove(&key) => {
                    let n = *n;
                    let number = |n: u64| Expr { kind: ExprKind::Int(n), span };
                    let negative = |n: u64| Expr { kind: ExprKind::Unary { op: UnaryOp::Neg, operand: Box::new(number(n)) }, span };
                    let bits = if n <= i64::MAX as u64 {
                        number(n)
                    } else if n > 1 << 63 {
                        negative(n.wrapping_neg())
                    } else {
                        // 2 to the 63rd: the smallest int, written as the
                        // largest, negated, less one.
                        let left = Box::new(negative(i64::MAX as u64));
                        Expr { kind: ExprKind::Binary { op: BinaryOp::Sub, left, right: Box::new(number(1)) }, span }
                    };
                    let callee = Box::new(Expr { kind: ExprKind::Name("u64..of".to_string()), span });
                    expr.kind = ExprKind::Call { callee, args: vec![Arg { name: None, value: bits, at: At::default() }] };
                }
                ExprKind::Binary { right, .. } if wrapping.contains_key(&(right.span.line, right.span.col)) => {
                    let function = wrapping.remove(&(right.span.line, right.span.col)).unwrap_or("u64..add");
                    let ExprKind::Binary { left, right, .. } = std::mem::replace(&mut expr.kind, ExprKind::None) else {
                        return;
                    };
                    let callee = Box::new(Expr { kind: ExprKind::Name(function.to_string()), span });
                    let args = vec![Arg { name: None, value: *left, at: At::default() }, Arg { name: None, value: *right, at: At::default() }];
                    expr.kind = ExprKind::Call { callee, args };
                }
                ExprKind::Field { .. } => {
                    if let Some(value) = limits.remove(&key) {
                        *expr = value;
                    }
                }
                _ => {}
            }
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// The `Resource` that comes with Zeno (decision 59.1), joined in
    /// ahead of everything when a class of the program says it is one and
    /// the program has no `Resource` of its own. It is written at line 0,
    /// which no file has, and that is how the checker knows it. A program
    /// that does not say `is Resource` is left as it was.
    pub fn with_resource(mut self) -> Program {
        let mut says = false;
        let mut has_own = false;
        // A class declared in a block, in a function or an `if`, may be a
        // `Resource` too (decision 59.24).
        for statement in every_statement(&self.statements) {
            match &statement.kind {
                StmtKind::Class(class) => {
                    says |= class.is.iter().any(|is| matches!(is, Type::Named { name, args, .. } if name == "Resource" && args.is_empty()));
                    has_own |= class.name == "Resource";
                }
                StmtKind::Function(function) => has_own |= function.name == "Resource",
                StmtKind::Enum(decl) => has_own |= decl.name == "Resource",
                StmtKind::Let { name, .. } | StmtKind::Const { name, .. } => has_own |= name == "Resource",
                _ => {}
            }
        }
        if !says || has_own {
            return self;
        }
        let span = Span { line: 0, col: 0 };
        let release = Function {
            span,
            name: "release".to_string(),
            type_params: Vec::new(),
            params: vec![Param { name: "self".to_string(), ty: None, default: None, at: At::default() }],
            return_type: None,
            raises: Vec::new(),
            body: Vec::new(),
            task: false,
            at: At::default(),
        };
        let resource = Class {
            name: "Resource".to_string(),
            type_params: Vec::new(),
            owned: true,
            fields: Vec::new(),
            methods: vec![Arc::new(release)],
            private: Vec::new(),
            is: Vec::new(),
            interface: true,
            packed: None,
        };
        self.statements.insert(0, Stmt { kind: StmtKind::Class(resource), span });
        self
    }

    /// What the checker found of resources (decision 59.1), made into
    /// what it means. After the `let` of a resource, the rest of its block
    /// goes inside a `Scoped` that releases it; so does the body of a
    /// function that takes one as a parameter, the first such parameter
    /// outermost; and each name read to give one away becomes a `Give`.
    /// Places are told by where they are written.
    pub fn with_resources(
        mut self,
        lets: HashSet<(usize, usize)>,
        params: HashSet<(usize, usize, String)>,
        gives: HashSet<(usize, usize)>,
    ) -> Program {
        let taken = |function: &mut Arc<Function>| {
            let names: Vec<String> = function
                .params
                .iter()
                .filter(|param| params.contains(&(function.span.line, function.span.col, param.name.clone())))
                .map(|param| param.name.clone())
                .collect();
            if names.is_empty() {
                return;
            }
            let function = Arc::make_mut(function);
            for name in names.into_iter().rev() {
                let body = std::mem::take(&mut function.body);
                function.body = vec![Stmt { kind: StmtKind::Scoped { name, body }, span: function.span }];
            }
        };
        let mut visit = |node: Node| match node {
            Node::Block(block) => {
                let at = block.iter().position(|statement| {
                    matches!(statement.kind, StmtKind::Let { .. }) && lets.contains(&(statement.span.line, statement.span.col))
                });
                if let Some(at) = at {
                    let StmtKind::Let { name, .. } = &block[at].kind else { return };
                    let (name, span) = (name.clone(), block[at].span);
                    let body = block.split_off(at + 1);
                    block.push(Stmt { kind: StmtKind::Scoped { name, body }, span });
                }
            }
            Node::Stmt(Stmt { kind: StmtKind::Function(function), .. }) => taken(function),
            Node::Stmt(Stmt { kind: StmtKind::Class(class), .. }) => class.methods.iter_mut().for_each(|method| taken(method)),
            Node::Expr(Expr { kind: ExprKind::Function(function), .. }) => taken(function),
            Node::Expr(expr) => {
                if let ExprKind::Name(name) = &expr.kind {
                    if gives.contains(&(expr.span.line, expr.span.col)) {
                        expr.kind = ExprKind::Give(name.clone());
                    }
                }
            }
            Node::Stmt(_) => {}
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `for line in source` over a `files.Reader` (decision 59.7), at the
    /// places the checker found, made into the loop it means:
    ///
    /// ```text
    /// while true {
    ///     let line..next = source.read_line()
    ///     if line..next is none { break }
    ///     let line = line..next
    ///     ...
    /// }
    /// ```
    ///
    /// No name a program writes has two dots in a row, so `line..next`
    /// is no one else's. `break` and `continue` mean what they mean in
    /// any `for`, and every engine, build and target runs a `while`, a
    /// method call and an `if`, which they all could already.
    pub fn with_readers(mut self, readers: &HashSet<(usize, usize)>) -> Program {
        if readers.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Stmt(statement) = node else { return };
            if !matches!(statement.kind, StmtKind::For { .. }) || !readers.contains(&(statement.span.line, statement.span.col)) {
                return;
            }
            let span = statement.span;
            let StmtKind::For { variable, iterable, body, .. } = std::mem::replace(&mut statement.kind, StmtKind::Break) else {
                return;
            };
            let next = format!("{variable}..next");
            let at = |kind| Expr { kind, span };
            let method = at(ExprKind::Field { object: Box::new(iterable), name: "read_line".to_string(), at: span });
            let read = at(ExprKind::Call { callee: Box::new(method), args: Vec::new() });
            let ended = at(ExprKind::Binary {
                op: BinaryOp::Is,
                left: Box::new(at(ExprKind::Name(next.clone()))),
                right: Box::new(at(ExprKind::None)),
            });
            let mut statements = vec![
                Stmt { kind: StmtKind::Let { mutable: false, name: next.clone(), ty: None, value: read }, span },
                Stmt { kind: StmtKind::If { condition: ended, then_block: vec![Stmt { kind: StmtKind::Break, span }], else_block: None }, span },
                Stmt { kind: StmtKind::Let { mutable: false, name: variable, ty: None, value: at(ExprKind::Name(next)) }, span },
            ];
            statements.extend(body);
            statement.kind = StmtKind::While { condition: at(ExprKind::Bool(true)), body: statements };
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `int(Ack)` and `Reply(6)`, for an enum whose cases have numbers
    /// (decision 35.2). The checker says where each such call is, and
    /// which enums they use. Each of those enums gets two functions,
    /// written beside it in the same block:
    ///
    /// ```text
    /// function Reply..number(value: Reply) -> int {
    ///     match value { case Ack { return 6 }  case Nak { return 21 } }
    /// }
    /// function Reply..case(number: int) -> Reply or none {
    ///     if number == 6 { return Ack }
    ///     if number == 21 { return Nak }
    ///     return none
    /// }
    /// ```
    ///
    /// and `int(Ack)` becomes `int(Reply..number(Ack))`, `Reply(6)`
    /// becomes `Reply..case(6)`. No name a program writes has two dots in
    /// a row, so these can be no one else's. Every engine, build and
    /// target then runs plain functions, a `match` and an `if`, which
    /// they all could already.
    pub fn with_numbers(mut self, mut calls: HashMap<(usize, usize), Numbered>, enums: &HashSet<(usize, usize)>) -> Program {
        let mut visit = |node: Node| match node {
            Node::Block(block) => {
                let mut at = 0;
                while at < block.len() {
                    let statement = &block[at];
                    at += 1;
                    let StmtKind::Enum(decl) = &statement.kind else { continue };
                    if !enums.contains(&(statement.span.line, statement.span.col)) {
                        continue;
                    }
                    let written = number_functions(decl, statement.span);
                    let count = written.len();
                    block.splice(at..at, written);
                    at += count;
                }
            }
            Node::Expr(expr) => {
                let span = expr.span;
                let ExprKind::Call { callee, args } = &mut expr.kind else { return };
                match calls.remove(&(span.line, span.col)) {
                    Some(Numbered::Case(name)) => {
                        callee.kind = ExprKind::Name(format!("{name}..case"));
                    }
                    Some(Numbered::Number(name)) => {
                        let Some(arg) = args.first_mut() else { return };
                        let at = arg.value.span;
                        let value = std::mem::replace(&mut arg.value, Expr { kind: ExprKind::None, span: at });
                        let number = Box::new(Expr { kind: ExprKind::Name(format!("{name}..number")), span: at });
                        let args = vec![Arg { name: None, value, at: At::default() }];
                        arg.value = Expr { kind: ExprKind::Call { callee: number, args }, span: at };
                    }
                    None => {}
                }
            }
            Node::Stmt(_) => {}
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }
}

impl Program {
    /// `Reply.cases`, at each place the checker found one (decision
    /// 69.1), made a call of a function written beside the enum,
    /// `Reply..cases()`, that gives the list `[Reply.Ack, Reply.Nak]`.
    /// Every engine and target then meets a function that makes a list
    /// of cases, which it knows already, and each use is a new list. A
    /// function, and not the list in place, so that an enum with no
    /// cases gives a `list[Reply]` that is empty, with its type.
    /// Each task function, in the place it is written, made into the
    /// class and the function that the checker wrote for it
    /// (`steps.rs`, decision 71.3).
    pub fn with_steps(mut self, mut steps: HashMap<(usize, usize), Vec<Stmt>>) -> Program {
        self.rewritten = true;
        let statements = std::mem::take(&mut self.statements);
        for statement in statements {
            match &statement.kind {
                StmtKind::Function(function) if function.task => {
                    match steps.remove(&(function.span.line, function.span.col)) {
                        Some(made) => self.statements.extend(made),
                        None => self.statements.push(statement),
                    }
                }
                _ => self.statements.push(statement),
            }
        }
        self
    }

    /// What the checker made of each packed class (decision 72): its
    /// methods go into the class, which is a class as any other from
    /// then on, and its functions after it; `Request.size` becomes the
    /// number and `Request.from_bytes` the made function's name.
    pub fn with_packed(
        mut self,
        mut made: HashMap<(usize, usize), crate::packed::Made>,
        names: HashMap<(usize, usize), (String, ExprKind)>,
    ) -> Program {
        if made.is_empty() {
            return self;
        }
        let statements = std::mem::take(&mut self.statements);
        for mut statement in statements {
            let key = (statement.span.line, statement.span.col);
            match (&mut statement.kind, made.remove(&key)) {
                (StmtKind::Class(class), Some(made)) => {
                    class.packed = None;
                    class.methods.extend(made.methods);
                    self.statements.push(statement);
                    self.statements.extend(made.functions);
                }
                _ => self.statements.push(statement),
            }
        }
        if names.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            if let Node::Expr(expr) = node {
                // `W.from_number(5).all` begins where `W.from_number` does:
                // only the field of that name is the one the checker saw.
                if let Some((name, kind)) = names.get(&(expr.span.line, expr.span.col)) {
                    if matches!(&expr.kind, ExprKind::Field { name: field, .. } if field == name) {
                        expr.kind = kind.clone();
                    }
                }
            }
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `Boot.from_bytes(bytes, at = 4)` becomes `Boot..from_bytes_at(bytes, 4)`
    /// and `x.set_bytes(bytes, at = 4)` becomes
    /// `Boot..set_bytes_at(x, bytes, 4)` (decision 85.3): calls of the
    /// functions packed.rs made for them. The calls the checker noted,
    /// by their file, line and column, are the ones that are rewritten;
    /// the name made has a place of its own, past any column written.
    pub fn with_packed_at(mut self, mut calls: HashMap<(usize, usize, usize), (String, bool)>) -> Program {
        if calls.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let place = (expr.span.file(), expr.span.line, expr.span.col);
            if !matches!(&expr.kind, ExprKind::Call { callee, args } if matches!(callee.kind, ExprKind::Field { .. }) && args.len() == 2) {
                return;
            }
            let Some((function, object_first)) = calls.remove(&place) else { return };
            let ExprKind::Call { callee, args } = std::mem::replace(&mut expr.kind, ExprKind::None) else { unreachable!("a call") };
            let ExprKind::Field { object, .. } = callee.kind else { unreachable!("a method") };
            let made = Span { line: callee.span.line, col: MADE_COLUMN + callee.span.col * 64 + 1 };
            let mut given = Vec::new();
            if object_first {
                given.push(Arg { name: None, value: *object, at: At::default() });
            }
            given.extend(args.into_iter().map(|arg| Arg { name: None, value: arg.value, at: At::default() }));
            expr.kind = ExprKind::Call { callee: Box::new(Expr { kind: ExprKind::Name(function), span: made }), args: given };
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// An operator between objects of a class that has it becomes a call
    /// of the method it stands for (decision 124): `a + b` is `a.add(b)`,
    /// `a < b` is `a.compare(b) < 0`, `-a` is `a.negate()` and `x += b` is
    /// `x = x.add(b)`. The checker noted each by where its sides are;
    /// what is made has places of its own, past any column written.
    /// Each copy of a generic function that has an operator between
    /// objects of a class, or calls such a copy, written as a generic
    /// function of its own, named as the copy is (`total[Vector]`), beside
    /// its generic, with the operators written as the calls of their
    /// methods; and each call of such a copy made a call of that function
    /// (125.2). Every build runs a generic's own lines for every type, so
    /// the lines that call a class's method must be lines of their own.
    pub fn with_generic_operators(mut self, specials: &GenericSpecials) -> Program {
        if specials.copies.is_empty() {
            return self;
        }
        let spot = |span: Span| (span.file(), span.line, span.col);
        let mut visit = |node: Node| match node {
            Node::Block(block) => {
                let mut at = 0;
                while at < block.len() {
                    let here = spot(block[at].span);
                    let mine = || specials.copies.iter().filter(move |copy| copy.at == here);
                    let made: Vec<Stmt> = match &block[at].kind {
                        StmtKind::Function(function) if !function.type_params.is_empty() => mine()
                            .filter(|copy| !copy.class)
                            .map(|copy| {
                                let mut noted = copy.operators.clone();
                                let mut made = function.fresh_with(&mut |mut node| {
                                    copies_named(&mut node, &copy.calls, &copy.types);
                                    operator_as_call(node, &mut noted);
                                });
                                retyped_function(&mut made, &copy.types);
                                made.name = copy.name.clone();
                                Stmt { kind: StmtKind::Function(Arc::new(made)), span: block[at].span }
                            })
                            .collect(),
                        // A copy of a generic class written again (129.1):
                        // its fields' types and its methods as above.
                        StmtKind::Class(class) if !class.type_params.is_empty() => mine()
                            .filter(|copy| copy.class)
                            .map(|copy| {
                                let mut noted = copy.operators.clone();
                                let mut made = class.fresh_with(&mut |mut node| {
                                    copies_named(&mut node, &copy.calls, &copy.types);
                                    operator_as_call(node, &mut noted);
                                });
                                retyped_class(&mut made, &copy.types);
                                made.name = copy.name.clone();
                                Stmt { kind: StmtKind::Class(made), span: block[at].span }
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    let count = made.len();
                    block.splice(at + 1..at + 1, made);
                    at += 1 + count;
                }
            }
            mut node => copies_named(&mut node, &specials.calls, &specials.types),
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    pub fn with_operators(mut self, mut noted: HashMap<((usize, usize, usize), (usize, usize, usize)), &'static str>) -> Program {
        if noted.is_empty() {
            return self;
        }
        fresh_block(&mut self.statements, &mut |node| operator_as_call(node, &mut noted));
        self
    }

    /// `xs.copy()` of a list becomes `xs.slice(0)` (decision 92.4): the
    /// calls the checker noted, by the place of the name `copy`. The `0`
    /// has a place past any column written, which tells the checker that
    /// the slice is a copy, so that of a `list[T, N]` it is one too.
    pub fn with_copies(mut self, mut calls: HashSet<(usize, usize, usize)>) -> Program {
        if calls.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let ExprKind::Call { callee, args } = &mut expr.kind else { return };
            let ExprKind::Field { name, at, .. } = &mut callee.kind else { return };
            // Noted by the place of the name `copy`, its own in a chain.
            let at = *at;
            if !args.is_empty() || name != "copy" || !calls.remove(&(at.file(), at.line, at.col)) {
                return;
            }
            *name = "slice".to_string();
            let made = Span { line: at.line, col: MADE_COLUMN + at.col * 64 + 3 };
            args.push(Arg { name: None, value: Expr { kind: ExprKind::Int(0), span: made }, at: At::default() });
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `json.parse(text, Wanted)` becomes `json..fit(text,
    /// json..read..Wanted, "shape", Wanted, ...)` (decision 97): the calls
    /// the checker noted, by their file, line and column, with what each
    /// reads. The functions written in Zeno that read each class are put
    /// at the end of the program, in the file of their class, after any
    /// line that file has; see `json_fit`.
    pub fn with_json_fits(mut self, reads: HashMap<(usize, usize, usize), crate::json_fit::Read>) -> Program {
        if reads.is_empty() {
            return self;
        }
        let mut places: Vec<_> = reads.keys().copied().collect();
        places.sort();
        let in_order: Vec<&crate::json_fit::Read> = places.iter().map(|place| &reads[place]).collect();
        let readers = crate::json_fit::readers(&in_order);
        // Each class's defaults, and the file it is written in.
        let mut defaults = HashMap::new();
        let mut files = HashMap::new();
        for statement in &self.statements {
            if let StmtKind::Class(class) = &statement.kind {
                defaults.insert(class.name.clone(), class.fields.iter().map(|field| field.default.clone()).collect::<Vec<_>>());
                files.insert(class.name.clone(), statement.span.file());
            }
        }
        let mut calls = reads;
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let ExprKind::Call { callee, args } = &mut expr.kind else { return };
            let Some(read) = calls.remove(&(expr.span.file(), expr.span.line, expr.span.col)) else { return };
            // Each made argument has a place of its own, past any written.
            let made = |k: usize| Span { line: expr.span.line, col: MADE_COLUMN + expr.span.col * 64 + 8 + k };
            let named = |name: String, k: usize| Arg { name: None, value: Expr { kind: ExprKind::Name(name), span: made(k) }, at: At::default() };
            callee.kind = ExprKind::Name("json..fit".to_string());
            args.truncate(1);
            args.push(named(crate::json_fit::reader_name(&read.classes[0].name), 0));
            args.push(Arg { name: None, value: Expr { kind: ExprKind::Str(read.shape_text()), span: made(1) }, at: At::default() });
            for (k, class) in read.classes.iter().enumerate() {
                args.push(named(class.name.clone(), 2 + k));
            }
        };
        fresh_block(&mut self.statements, &mut visit);
        // The readers of the classes of one file, as one text in it.
        let mut by_file: Vec<(usize, String)> = Vec::new();
        for (class, source) in &readers.pieces {
            let file = files.get(class).copied().unwrap_or(0);
            match by_file.iter_mut().find(|(at, _)| *at == file) {
                Some((_, text)) => text.push_str(source),
                None => by_file.push((file, source.clone())),
            }
        }
        for (file, source) in by_file {
            let first = file * crate::token::LINES_A_FILE + READERS_LINE;
            let tokens = crate::lexer::lex_after(&source, first).expect("the readers are Zeno");
            let mut made = crate::parser::parse(tokens).expect("the readers are Zeno").statements;
            crate::json_fit::settle(&mut made, &readers.names, &readers.classes, &defaults);
            self.statements.extend(made);
        }
        self
    }

    /// `x.copy()` of an object, of a list of objects or lists, of a dict
    /// (decision 110): the calls the checker noted, by the place of the
    /// name `copy`, become a call of the function written for the type, or,
    /// of a plain value, the value itself. The functions, written in Zeno
    /// by the checker, are put at the end of the program, in the file of
    /// their class or of the call, after any line that file has.
    pub fn with_object_copies(
        mut self,
        mut calls: HashMap<(usize, usize, usize), Option<String>>,
        pieces: Vec<(usize, String)>,
        names: HashMap<String, String>,
    ) -> Program {
        if calls.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let ExprKind::Call { callee, args } = &mut expr.kind else { return };
            let ExprKind::Field { name, at, .. } = &callee.kind else { return };
            if !args.is_empty() || name != "copy" {
                return;
            }
            // Noted by the place of the name `copy`, its own in a chain.
            let Some(function) = calls.remove(&(at.file(), at.line, at.col)) else { return };
            let ExprKind::Call { callee, .. } = std::mem::replace(&mut expr.kind, ExprKind::None) else { unreachable!("a call") };
            let callee = *callee;
            let ExprKind::Field { object, .. } = callee.kind else { unreachable!("a method") };
            match function {
                Some(function) => {
                    expr.kind = ExprKind::Call {
                        callee: Box::new(Expr { kind: ExprKind::Name(function), span: callee.span }),
                        args: vec![Arg { name: None, value: *object, at: At::default() }],
                    }
                }
                None => *expr = *object,
            }
        };
        fresh_block(&mut self.statements, &mut visit);
        let mut by_file: Vec<(usize, String)> = Vec::new();
        for (file, source) in pieces {
            match by_file.iter_mut().find(|(at, _)| *at == file) {
                Some((_, text)) => text.push_str(&source),
                None => by_file.push((file, source)),
            }
        }
        for (file, source) in by_file {
            let first = file * crate::token::LINES_A_FILE + COPIES_LINE;
            let tokens = crate::lexer::lex_after(&source, first).expect("the copies are Zeno");
            let mut made = crate::parser::parse(tokens).expect("the copies are Zeno").statements;
            let mut visit = |node: Node| match node {
                Node::Stmt(statement) => {
                    if let StmtKind::Function(function) = &mut statement.kind {
                        if let Some(name) = names.get(&function.name) {
                            Arc::make_mut(function).name = name.clone();
                        }
                    }
                }
                Node::Expr(expr) => {
                    let span = expr.span;
                    match &mut expr.kind {
                        ExprKind::Name(name) => {
                            if let Some(own) = names.get(name.as_str()) {
                                *name = own.clone();
                            }
                        }
                        // A list of plain values, sliced whole: a copy (92.4).
                        ExprKind::Call { callee, args } => {
                            if let ExprKind::Field { name, .. } = &mut callee.kind {
                                if name == "zeno__copy" && args.is_empty() {
                                    *name = "slice".to_string();
                                    let made = Span { line: span.line, col: MADE_COLUMN + span.col * 64 + 3 };
                                    args.push(Arg { name: None, value: Expr { kind: ExprKind::Int(0), span: made }, at: At::default() });
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Node::Block(_) => {}
            };
            fresh_statements(&mut made, &mut visit);
            self.statements.extend(made);
        }
        self
    }

    /// `int(text, base = 16)` becomes `int..base(text, 16)` (decision
    /// 92.6): the calls the checker noted, by their file, line and column.
    /// `int..base` is a name only `checked` writes.
    ///
    /// So does `int.read(text, base = 16)` become `int..read(text, 16)`, and
    /// `int.read(text)` `int..read(text)` (113): the calls in `reads`.
    /// Each `+` of texts the checker noted becomes the chain it worked
    /// out, with the texts known before running joined (119.5). A `+` is
    /// known by the file, line and column of its two sides; a `+` that the
    /// chain is made of is known by the same places as the `+` of the
    /// program that adds the same pieces, so meeting one again changes
    /// nothing.
    pub fn with_joins(mut self, mut joins: HashMap<(usize, usize, usize, usize, usize), Expr>) -> Program {
        if joins.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let ExprKind::Binary { op: BinaryOp::Add, right, .. } = &expr.kind else { return };
            let key = (expr.span.file(), expr.span.line, expr.span.col, right.span.line, right.span.col);
            if let Some(chain) = joins.remove(&key) {
                *expr = chain;
            }
        };
        fresh_block(&mut self.statements, &mut visit);
        self.rewritten = true;
        self
    }

    pub fn with_int_bases(mut self, mut calls: HashSet<(usize, usize, usize)>, mut reads: HashSet<(usize, usize, usize)>) -> Program {
        if calls.is_empty() && reads.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let ExprKind::Call { callee, args } = &mut expr.kind else { return };
            let key = (expr.span.file(), expr.span.line, expr.span.col);
            let name = match (calls.remove(&key), reads.remove(&key)) {
                (true, _) => "int..base",
                (_, true) => "int..read",
                _ => return,
            };
            callee.kind = ExprKind::Name(name.to_string());
            for arg in args.iter_mut() {
                arg.name = None;
                arg.at = At::default();
            }
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `tasks.every(1 s, blink)` becomes `tasks.every((1 s).ms, blink)`:
    /// each time the checker noted, by its file, line and column, is
    /// given in `ms`, the unit the library counts in (decision 75.5).
    pub fn with_times(mut self, mut times: HashMap<(usize, usize, usize), String>) -> Program {
        if times.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            // Taken out once written, so that the time inside is not
            // written again when the walk goes into it.
            let Some(unit) = times.remove(&(expr.span.file(), expr.span.line, expr.span.col)) else {
                return;
            };
            let span = expr.span;
            let value = std::mem::replace(&mut expr.kind, ExprKind::None);
            expr.kind = ExprKind::Field { object: Box::new(Expr { kind: value, span }), name: unit, at: span };
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// With the bench in use, each call of an I2C bus's method that the
    /// checker noted, by its file, line and column, becomes the bench's
    /// function of that name, given the bus first (decision 81.3):
    ///
    /// ```text
    /// bus.write_read(0x48, [0], 2)   ->   bench.i2c_write_read(bus, 0x48, [0], 2)
    /// ```
    ///
    /// The same for an SPI bus (82.3) and a serial port (86.2). So the
    /// bench is the whole bus, in every build, and no runtime
    /// holds a device. The name made has a place of its own, past any
    /// column written.
    pub fn with_buses(mut self, mut buses: HashMap<(usize, usize, usize), String>) -> Program {
        if buses.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let place = (expr.span.file(), expr.span.line, expr.span.col);
            let ExprKind::Call { callee, .. } = &mut expr.kind else { return };
            if matches!(&callee.kind, ExprKind::Name(name) if name == "bench.reset") {
                if let Some(reset) = buses.get(&place).filter(|noted| noted.ends_with("_reset")) {
                    callee.kind = ExprKind::Name(format!("bench.{reset}"));
                    buses.remove(&place);
                }
                return;
            }
            let ExprKind::Field { name, .. } = &callee.kind else { return };
            // The bench's function: `i2c_write` for an I2C bus's `write`,
            // `spi_write` for an SPI bus's (82.3).
            let Some(noted) = buses.get(&place) else { return };
            // A table is handed to the bench as a copy (83.7).
            let (noted, copy) = match noted.strip_suffix(" copy") {
                Some(noted) => (noted, true),
                None => (noted.as_str(), false),
            };
            let function = match noted {
                noted if noted == name => format!("i2c_{name}"),
                noted if *noted == format!("spi_{name}") || *noted == format!("serial_{name}") => noted.to_string(),
                _ => return,
            };
            buses.remove(&place);
            let ExprKind::Call { callee, mut args } = std::mem::replace(&mut expr.kind, ExprKind::None) else { unreachable!("a call") };
            let ExprKind::Field { object, .. } = callee.kind else { unreachable!("a method") };
            let made = Span { line: callee.span.line, col: MADE_COLUMN + callee.span.col * 64 + 1 };
            // The bytes are the first argument of an SPI bus's call and a
            // serial port's, the second of an I2C bus's.
            let bytes = if function.starts_with("i2c_") { 1 } else { 0 };
            if copy && bytes < args.len() {
                let table = std::mem::replace(&mut args[bytes].value, Expr { kind: ExprKind::None, span: made });
                let at = Span { line: table.span.line, col: MADE_COLUMN + table.span.col * 64 + 2 };
                let slice = Expr { kind: ExprKind::Field { object: Box::new(table), name: "slice".to_string(), at }, span: at };
                let zero = Expr { kind: ExprKind::Int(0), span: at };
                args[bytes].value = Expr {
                    kind: ExprKind::Call { callee: Box::new(slice), args: vec![Arg { name: None, value: zero, at: At::default() }] },
                    span: at,
                };
            }
            let mut given = vec![Arg { name: None, value: *object, at: At::default() }];
            given.extend(args);
            expr.kind = ExprKind::Call {
                callee: Box::new(Expr { kind: ExprKind::Name(format!("bench.{function}")), span: made }),
                args: given,
            };
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `spi(0, 1 MHz, mode = 3)` becomes `spi(0, 1 MHz, 3)`, and
    /// `spi(0, 400 kHz)` becomes `spi(0, 400 kHz, 0)` (decision 82.1): a
    /// built-in is given plain values in every runtime. The calls the
    /// checker noted, by their file, line and column, with where the
    /// named argument is, are the ones that are rewritten. The third
    /// argument is marked as made, so the second check takes it.
    pub fn with_modes(mut self, mut modes: HashMap<(usize, usize, usize), (Option<usize>, usize)>) -> Program {
        if modes.is_empty() {
            return self;
        }
        let mut visit = |node: Node| {
            let Node::Expr(expr) = node else { return };
            let place = (expr.span.file(), expr.span.line, expr.span.col);
            let span = expr.span;
            let ExprKind::Call { args, .. } = &mut expr.kind else { return };
            // `spi(0, 1 MHz).read(4)` begins where `spi(...)` does: the
            // count of arguments tells the two calls apart.
            let Some(&(named, count)) = modes.get(&place) else { return };
            if count != args.len() {
                return;
            }
            modes.remove(&place);
            let made = Span { line: span.line, col: MADE_COLUMN + span.col * 64 + 1 };
            let mode = match named {
                Some(at) if at < args.len() => args.remove(at).value,
                _ => Expr { kind: ExprKind::Int(0), span: made },
            };
            args.push(Arg { name: None, value: mode, at: At::of(made) });
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }

    /// `xs.extend(ys)` becomes a loop of `append` (decision 79.4):
    ///
    /// ```text
    /// for extend_at in range(len(ys)) { xs.append(ys[extend_at]) }
    /// ```
    ///
    /// with `let extend_items: list[...] = ys` before it where `ys` is not
    /// a place that can be read twice, and one `xs.append(y)` an item
    /// where `ys` is a list written out. The calls the checker noted, by their file,
    /// line and column, are the ones that are rewritten. The names made
    /// are none the program uses, and every node made has a place of its
    /// own, past any column written, so that nothing the checker notes
    /// by place is shared with the program's own nodes.
    ///
    /// Where the items are plain numbers or `bool` (the `bool` given with
    /// each call), the loop's position is called `extend_whole_at`, which
    /// C and LLVM read as one copy (`whole_extend`, decision 100.2); every
    /// other engine runs the loop.
    pub fn with_extends(mut self, mut extends: HashMap<(usize, usize, usize), (Option<Type>, bool)>) -> Program {
        if extends.is_empty() {
            return self;
        }
        let mut taken = HashSet::new();
        let mut names = |node: Node| match node {
            Node::Expr(expr) => {
                if let ExprKind::Name(name) = &expr.kind {
                    taken.insert(name.clone());
                }
            }
            Node::Stmt(statement) => match &statement.kind {
                StmtKind::Let { name, .. } | StmtKind::Const { name, .. } => {
                    taken.insert(name.clone());
                }
                StmtKind::For { variable, second, .. } => {
                    taken.insert(variable.clone());
                    taken.extend(second.clone());
                }
                StmtKind::Function(function) => {
                    taken.insert(function.name.clone());
                }
                _ => {}
            },
            Node::Block(_) => {}
        };
        let mut copy = self.statements.clone();
        visit(&mut copy, &mut names);
        let fresh = move |base: &str| {
            let mut name = base.to_string();
            let mut n = 1;
            while taken.contains(&name) {
                n += 1;
                name = format!("{base}_{n}");
            }
            taken.insert(name.clone());
            name
        };
        let mut fresh = fresh;
        let at_name = fresh("extend_at");
        let whole_name = fresh("extend_whole_at");
        let mut visit_block = |node: Node| {
            let Node::Block(block) = node else { return };
            let mut at = 0;
            while at < block.len() {
                let statement = &block[at];
                let StmtKind::Expr(call) = &statement.kind else {
                    at += 1;
                    continue;
                };
                let Some((written, plain)) = extends.remove(&(call.span.file(), call.span.line, call.span.col)) else {
                    at += 1;
                    continue;
                };
                let ExprKind::Call { callee, args } = &call.kind else { unreachable!("noted as a call") };
                let ExprKind::Field { object, at: name_at, .. } = &callee.kind else { unreachable!("noted as a method") };
                let (list, given, name_at, span, callee_span) =
                    ((**object).clone(), args[0].value.clone(), *name_at, call.span, callee.span);
                let mut k = 0;
                let mut new_span = || {
                    k += 1;
                    Span { line: span.line, col: MADE_COLUMN + span.col * 64 + k }
                };
                let mut made = Vec::new();
                let appended = |list: Expr, item: Expr| Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(Expr {
                            kind: ExprKind::Field { object: Box::new(list), name: "append".to_string(), at: name_at },
                            span: callee_span,
                        }),
                        args: vec![Arg { name: None, value: item, at: At::default() }],
                    },
                    span,
                };
                if let ExprKind::List(items) = given.kind {
                    // `xs.extend([a, b])`: `xs.append(a)`, `xs.append(b)`.
                    let count = items.len();
                    let appends = items.into_iter().map(|item| Stmt { kind: StmtKind::Expr(appended(list.clone(), item)), span });
                    block.splice(at..at + 1, appends);
                    at += count;
                    continue;
                }
                let (first, second) = if extended_place(&given) {
                    let mut second = given.clone();
                    moved_columns(&mut second);
                    (given, second)
                } else {
                    // Plain items: C and LLVM lend a slice of a place
                    // here, by this name (decision 100.4).
                    let items_name = fresh(if plain { "extend_whole_items" } else { "extend_items" });
                    let let_span = new_span();
                    made.push(Stmt {
                        kind: StmtKind::Let { mutable: false, name: items_name.clone(), ty: written, value: given },
                        span: let_span,
                    });
                    let first = Expr { kind: ExprKind::Name(items_name.clone()), span: new_span() };
                    let second = Expr { kind: ExprKind::Name(items_name.clone()), span: new_span() };
                    (first, second)
                };
                let arg = |value: Expr| Arg { name: None, value, at: At::default() };
                let name = |name: &str, span: Span| Expr { kind: ExprKind::Name(name.to_string()), span };
                let length = Expr {
                    kind: ExprKind::Call { callee: Box::new(name("len", new_span())), args: vec![arg(second)] },
                    span: new_span(),
                };
                let range = Expr {
                    kind: ExprKind::Call { callee: Box::new(name("range", new_span())), args: vec![arg(length)] },
                    span: new_span(),
                };
                let at_name = if plain { &whole_name } else { &at_name };
                let item = Expr {
                    kind: ExprKind::Index { object: Box::new(first), index: Box::new(name(at_name, new_span())) },
                    span: new_span(),
                };
                let append = appended(list, item);
                made.push(Stmt {
                    kind: StmtKind::For {
                        variable: at_name.clone(),
                        second: None,
                        iterable: range,
                        body: vec![Stmt { kind: StmtKind::Expr(append), span }],
                    },
                    span: statement.span,
                });
                let count = made.len();
                block.splice(at..at + 1, made);
                at += count;
            }
        };
        fresh_block(&mut self.statements, &mut visit_block);
        self
    }

    /// Each name in a pattern that the checker found to be a `const`, or
    /// a case an engine would not find by its name there, written as what
    /// it is (decision 117): every `match`, a statement or a value,
    /// wherever it stands.
    pub fn with_patterns(mut self, made: &HashMap<(usize, usize), PatternMade>) -> Program {
        remake_patterns(&mut self.statements, made);
        self.rewritten = true;
        self
    }
}

/// Writes each pattern as the checker found it to mean (117), in these
/// statements: a program's, or the steps made of a task function, which
/// the checker made from the function as written.
pub fn remake_patterns(statements: &mut Vec<Stmt>, made: &HashMap<(usize, usize), PatternMade>) {
    {
        if made.is_empty() {
            return;
        }
        fn remake(pattern: &mut Pattern, made: &HashMap<(usize, usize), PatternMade>) {
            match pattern {
                Pattern::Name(name, at) => match made.get(&at.key()) {
                    Some(PatternMade::Const(constant)) => {
                        let span = at.span().unwrap_or(Span { line: 0, col: 0 });
                        *pattern = Pattern::Literal(Expr { kind: ExprKind::Name(constant.clone()), span });
                    }
                    Some(PatternMade::Case(full)) => *name = full.clone(),
                    Some(PatternMade::CaseValue(owner, case)) => {
                        let span = at.span().unwrap_or(Span { line: 0, col: 0 });
                        let object = Box::new(Expr { kind: ExprKind::Name(owner.clone()), span });
                        *pattern = Pattern::Literal(Expr { kind: ExprKind::Field { object, name: case.clone(), at: span }, span });
                    }
                    None => {}
                },
                Pattern::Variant { name, fields, at } => {
                    if let Some(PatternMade::Case(full)) = made.get(&at.key()) {
                        *name = full.clone();
                    }
                    fields.iter_mut().for_each(|field| remake(field, made));
                }
                Pattern::Several(patterns) => patterns.iter_mut().for_each(|pattern| remake(pattern, made)),
                Pattern::Wildcard(_) | Pattern::Literal(_) | Pattern::Range { .. } => {}
            }
        }
        let mut visit = |node: Node| match node {
            Node::Stmt(Stmt { kind: StmtKind::Match { arms, .. }, .. }) => arms.iter_mut().for_each(|arm| remake(&mut arm.pattern, made)),
            Node::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) => arms.iter_mut().for_each(|arm| remake(&mut arm.pattern, made)),
            _ => {}
        };
        fresh_block(statements, &mut visit);
    }
}

impl Program {
    pub fn with_cases(mut self, cases: &HashMap<(usize, usize), String>, enums: &HashSet<(usize, usize)>) -> Program {
        if cases.is_empty() {
            return self;
        }
        let mut visit = |node: Node| match node {
            Node::Block(block) => {
                let mut at = 0;
                while at < block.len() {
                    let statement = &block[at];
                    at += 1;
                    let StmtKind::Enum(decl) = &statement.kind else { continue };
                    if enums.contains(&(statement.span.line, statement.span.col)) {
                        block.insert(at, cases_function(decl, statement.span));
                        at += 1;
                    }
                }
            }
            Node::Expr(expr) => {
                let span = expr.span;
                let ExprKind::Field { name, .. } = &expr.kind else { return };
                let Some(enum_name) = cases.get(&(span.line, span.col)).filter(|_| name == "cases") else { return };
                let callee = Box::new(Expr { kind: ExprKind::Name(format!("{enum_name}..cases")), span });
                expr.kind = ExprKind::Call { callee, args: Vec::new() };
            }
            Node::Stmt(_) => {}
        };
        fresh_block(&mut self.statements, &mut visit);
        self
    }
}

/// The function of `Program::with_cases` for one enum, placed where the
/// enum is written: `Reply..cases() -> list[Reply]`.
fn cases_function(decl: &Enum, span: Span) -> Stmt {
    let expr = |kind: ExprKind| Expr { kind, span };
    let named = |name: &str| Type::Named { name: name.to_string(), args: Box::new([]), at: At::default() };
    let items = decl
        .variants
        .iter()
        .map(|case| {
            let object = Box::new(expr(ExprKind::Name(decl.name.clone())));
            expr(ExprKind::Field { object, name: case.name.clone(), at: span })
        })
        .collect();
    let returns = Type::Named { name: "list".to_string(), args: Box::new([named(&decl.name)]), at: At::default() };
    Stmt {
        kind: StmtKind::Function(Arc::new(Function {
            span,
            name: format!("{}..cases", decl.name),
            type_params: Vec::new(),
            params: Vec::new(),
            return_type: Some(returns),
            raises: Vec::new(),
            body: vec![Stmt { kind: StmtKind::Return(Some(expr(ExprKind::List(items)))), span }],
            task: false,
            at: At::default(),
        })),
        span,
    }
}

/// A call the checker found that `Program::with_numbers` rewrites: the
/// enum's name, as the program's tree has it.
#[derive(Debug, Clone, PartialEq)]
pub enum Numbered {
    /// `int(Ack)`, `u8(Ack)`: the case's number.
    Number(String),
    /// `Reply(6)`: the case with that number, or `none`.
    Case(String),
}

/// The two functions of `Program::with_numbers`, for one enum, placed
/// where the enum is written.
fn number_functions(decl: &Enum, span: Span) -> Vec<Stmt> {
    let expr = |kind: ExprKind| Expr { kind, span };
    let named = |name: &str| Type::Named { name: name.to_string(), args: Box::new([]), at: At::default() };
    let negated = |n: u64| expr(ExprKind::Unary { op: UnaryOp::Neg, operand: Box::new(expr(ExprKind::Int(n))) });
    let number = |n: i128| match n {
        // The smallest int has no literal: the largest, negated, less one
        // (audit PARSER-9).
        n if n == i128::from(i64::MIN) => expr(ExprKind::Binary {
            op: BinaryOp::Sub,
            left: Box::new(negated(i64::MAX as u64)),
            right: Box::new(expr(ExprKind::Int(1))),
        }),
        n if n < 0 => negated(n.unsigned_abs() as u64),
        n => expr(ExprKind::Int(n as u64)),
    };
    let give = |value: Expr| Stmt { kind: StmtKind::Return(Some(value)), span };
    let function = |name: String, param: (&str, Type), returns: Type, body: Block| Stmt {
        kind: StmtKind::Function(Arc::new(Function {
            span,
            name,
            type_params: Vec::new(),
            params: vec![Param { name: param.0.to_string(), ty: Some(param.1), default: None, at: At::default() }],
            return_type: Some(returns),
            raises: Vec::new(),
            body,
            task: false,
            at: At::default(),
        })),
        span,
    };
    let cases = decl.variants.iter().filter_map(|case| case.number.map(|(n, _)| (case.name.as_str(), n)));
    let arms = cases
        .clone()
        .map(|(case, n)| Arm { pattern: Pattern::Name(case.to_string(), At::default()), guard: None, body: vec![give(number(n))] })
        .collect();
    let match_ = Stmt { kind: StmtKind::Match { subject: expr(ExprKind::Name("value".to_string())), arms }, span };
    let mut tests: Block = cases
        .map(|(case, n)| Stmt {
            kind: StmtKind::If {
                condition: expr(ExprKind::Binary {
                    op: BinaryOp::Eq,
                    left: Box::new(expr(ExprKind::Name("number".to_string()))),
                    right: Box::new(number(n)),
                }),
                then_block: vec![give(expr(ExprKind::Name(case.to_string())))],
                else_block: None,
            },
            span,
        })
        .collect();
    tests.push(give(expr(ExprKind::None)));
    vec![
        function(format!("{}..number", decl.name), ("value", named(&decl.name)), named("int"), vec![match_]),
        function(
            format!("{}..case", decl.name),
            ("number", named("int")),
            Type::Optional(Box::new(named(&decl.name))),
            tests,
        ),
    ]
}

/// A file that the program imports.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleFile {
    /// Where the file is, as an error message names it.
    pub path: String,
    /// True when this file begins with the line `strict`.
    pub strict: bool,
    /// What its line `memory ...` says, if it has one.
    pub memory: Option<Memory>,
    /// For a part of Zeno's library written in Zeno (`library.rs`): the
    /// first line that imports its module, for a message about the whole
    /// part, such as that a page cannot have `tasks` (decision 68.12).
    pub asked: Option<Span>,
    /// For a module written for a file of Blood, or a block of it
    /// (`blood.rs`): the line that imports it.
    pub blood: Option<Span>,
}

/// The name a class, an enum or a case is printed by.
///
/// Inside the compiler a name from an imported file has the file's module
/// name in front, so that two files can each have a `Point`: the one in
/// `shapes.zeno` is `shapes.Point`. A copy of a generic class has its
/// types behind it: `Stack[int]`. A running program prints neither. It
/// prints `Point(x=1, y=2)` and `Stack(items=[1])`, the name as the
/// file that declares it wrote it.
pub fn shown_name(name: &str) -> &str {
    let name = name.split('[').next().unwrap_or(name);
    name.rsplit('.').next().unwrap_or(name)
}

/// The statements between `{` and `}`.
pub type Block = Vec<Stmt>;

// ---------------------------------------------------------------- Statements

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    /// Where the statement starts, for error messages.
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// `let x = 1` (mutable: false) or `var x = 1` (mutable: true)
    Let { mutable: bool, name: String, ty: Option<Type>, value: Expr },
    /// `let q, r = divide(7, 2)`, `var q, r = ...`, or `low, high = high,
    /// low` for places that exist (decision 57). `declare` is `Some(false)`
    /// for `let`, `Some(true)` for `var`, and `None` for neither. The
    /// right is one call that gives as many values as there are places,
    /// or that many values written out (`ExprKind::Several`).
    Receive { declare: Option<bool>, places: Vec<Place>, value: Expr },
    /// `const PI = 3.14`
    Const { name: String, ty: Option<Type>, value: Expr },
    /// `x = 2`, or with an operator: `x += 2` has `op: Some(Add)`
    Assign { target: Expr, op: Option<BinaryOp>, value: Expr },
    /// An expression used as a statement, usually a call: `print("hi")`
    Expr(Expr),

    Function(Arc<Function>),
    Class(Class),
    Enum(Enum),

    /// `else if` is stored as an else block holding one `If` statement.
    If { condition: Expr, then_block: Block, else_block: Option<Block> },
    While { condition: Expr, body: Block },
    /// `for variable in iterable { body }`. With two names, `for key,
    /// value in ages`, `variable` is the key (or the position, in a
    /// list) and `second` is what is there.
    For { variable: String, second: Option<String>, iterable: Expr, body: Block },
    Match { subject: Expr, arms: Vec<Arm> },
    Try { body: Block, handlers: Vec<Handler> },
    /// `unsafe { ... }`: the only place where a pointer may be read
    /// through, written through or freed. See docs/unsafe.md.
    Unsafe(Block),

    /// `test "a new ring is empty" { ... }`, at the top of a file. Run
    /// by `zeno test`, and left out of a build. See docs/testing.md.
    /// `after` counts the lines at the end of `body` that came from the
    /// file's `after each test`: they run even when the test fails
    /// before them (decision 163.1).
    Test { name: String, body: Block, after: usize },
    /// `assert total == 6`: what must be so, in a test. With
    /// `assert total == 6, "the total"`, the text that a failure prints
    /// above what was false; it is worked out only when the `assert`
    /// fails (decision 60.1).
    Assert(Expr, Option<Expr>),
    /// `assert raises ValueError { ... }`: the block must raise that.
    AssertRaises { error: String, body: Block },

    /// `wait 500 ms` (until: false) or `wait until ready` (until: true),
    /// in a task function only (decision 71.1). The checker rewrites
    /// every task function into steps, so no engine meets it.
    Wait { until: bool, value: Expr },

    Return(Option<Expr>),
    Raise(Expr),
    Break,
    Continue,

    /// `import a.b` has no names. `from a.b import x, y` has names x and y.
    Import { module: Vec<String>, names: Vec<String>, at: Places },

    /// What follows the `let` of a resource, to the end of its block:
    /// `body` runs, and however it is left, if `name` still holds its
    /// value, that value's `release` runs, and then the leaving goes on
    /// as it was (decision 59.1). Only the checker makes it, and no
    /// program can write it. It opens no scope of its own: a name its
    /// body declares belongs to the block around it.
    Scoped { name: String, body: Block },
}

/// One place of a `Receive`.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// A new name, after `let` or `var`, with the type written beside it
    /// if there is one.
    Name { name: String, ty: Option<Type> },
    /// `_`: the value is received and dropped.
    Drop,
    /// A place that exists: a variable, a field or an item.
    Target(Expr),
}

impl Place {
    /// The name a `let a, b = ...` declares here, if it declares one.
    pub fn declared(&self) -> Option<&String> {
        match self {
            Place::Name { name, .. } => Some(name),
            _ => None,
        }
    }

    /// The variable a `a, b = ...` gives a new value here, if it is one.
    pub fn assigned(&self) -> Option<&String> {
        match self {
            Place::Target(Expr { kind: ExprKind::Name(name), .. }) => Some(name),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// Where it is written: the word `function`, or the `(` of one that
    /// has no such word in front (a function of an interface, or one
    /// written as a value). A mistake in the first line of a method is
    /// shown here.
    pub span: Span,
    /// Empty for a function written as a value: `function(n) { return n * 2 }`
    pub name: String,
    /// `function first[T](items: list[T]) -> T` has the one type
    /// parameter `T`: a type that each call fills in.
    pub type_params: Vec<TypeParam>,
    pub params: Vec<Param>,
    pub return_type: Option<Type>,
    /// The errors named after `raises`.
    pub raises: Vec<String>,
    pub body: Block,
    /// Where `name` is written (13.6). `span` is where a mistake in the
    /// first line is shown, which is not always the name.
    pub at: At,
    /// `task function blink(period: ms)`: a call makes a task, and the
    /// body may `wait` (decision 71.1).
    pub task: bool,
}

/// One type parameter: `T`, or `T is Ordered`, which asks that what
/// `T` stands for is that interface (decision 58.3).
#[derive(Debug, Clone, PartialEq)]
pub struct TypeParam {
    pub name: String,
    /// The interface after `is`.
    pub bound: Option<Type>,
    /// Where `name` is written.
    pub at: At,
}

impl TypeParam {
    /// A type parameter with no bound.
    #[cfg(test)]
    pub fn plain(name: &str) -> TypeParam {
        TypeParam { name: name.to_string(), bound: None, at: At::default() }
    }
}

/// The names of these type parameters, in order.
pub fn param_names(params: &[TypeParam]) -> Vec<String> {
    params.iter().map(|param| param.name.clone()).collect()
}

/// One parameter: `who`, `who: str`, or `excited: bool = false`.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: Option<Type>,
    /// Shared, so that a compiler that copies the parameter list keeps
    /// the node the checker saw, and what the checker noted about it.
    pub default: Option<Arc<Expr>>,
    /// Where `name` is written.
    pub at: At,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub name: String,
    /// `class Stack[T]` has the one type parameter `T`.
    pub type_params: Vec<TypeParam>,
    /// `owned class`: every object of it has exactly one owner.
    pub owned: bool,
    pub fields: Vec<Field>,
    pub methods: Vec<Arc<Function>>,
    /// The fields and methods with `private` in front: only the file
    /// the class is written in can use them.
    pub private: Vec<String>,
    /// `class Circle is Shape, Named`: the interfaces the class says it
    /// is. It must have every function they list. Each is a type, since
    /// an interface may have types of its own: `is Source[int]` (58.6).
    pub is: Vec<Type>,
    /// True for `interface Shape { ... }`. An interface is kept as a
    /// class with no fields, whose functions have no bodies: it is a
    /// type that objects of other classes are seen as.
    pub interface: bool,
    /// `packed class Request high first`: what its bytes are is promised
    /// (decision 72), in this order.
    pub packed: Option<Order>,
}

/// The order of a packed class (decision 72.3): the class is one long
/// number, and this says where its first field lies in it and which of
/// its bytes go out first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    /// The first field is the lowest bits; the lowest byte goes first.
    LowFirst,
    /// The first field is the highest bits; the highest byte goes first.
    HighFirst,
}

impl Order {
    pub fn written(self) -> &'static str {
        match self {
            Order::LowFirst => "low first",
            Order::HighFirst => "high first",
        }
    }
}

impl Function {
    /// A copy of this function that shares nothing with it.
    ///
    /// The stages after the parser keep notes about a function by where
    /// its nodes are in memory. A generic function is checked and compiled
    /// once for each set of types it is used with, and each of those needs
    /// notes of its own, so each gets a copy of the tree. `clone` alone is
    /// not enough: a function written inside this one is behind an `Arc`,
    /// which `clone` shares instead of copying.
    pub fn fresh(&self) -> Function {
        self.fresh_with(&mut |_| {})
    }

    /// `fresh`, with every node of the copy shown to `visit` on the
    /// way, which may change it.
    fn fresh_with(&self, visit: &mut dyn FnMut(Node)) -> Function {
        let mut copy = self.clone();
        fresh_block(&mut copy.body, visit);
        copy.params.iter_mut().filter_map(|param| param.default.as_mut()).for_each(|value| fresh_expr(Arc::make_mut(value), visit));
        copy
    }
}

impl Enum {
    /// A copy of this enum that shares nothing with it, for a copy of a
    /// generic enum. See `Function::fresh`.
    pub fn fresh(&self) -> Enum {
        let mut copy = self.clone();
        let fields = copy.variants.iter_mut().flat_map(|case| &mut case.fields);
        fields.filter_map(|field| field.default.as_mut()).for_each(|value| fresh_expr(Arc::make_mut(value), &mut |_| {}));
        copy
    }
}

impl Class {
    /// A copy of this class that shares nothing with it. See `Function::fresh`.
    pub fn fresh(&self) -> Class {
        self.fresh_with(&mut |_| {})
    }

    fn fresh_with(&self, visit: &mut dyn FnMut(Node)) -> Class {
        let mut copy = self.clone();
        copy.fields.iter_mut().filter_map(|field| field.default.as_mut()).for_each(|value| fresh_expr(Arc::make_mut(value), visit));
        for method in &mut copy.methods {
            *method = Arc::new(method.fresh_with(visit));
        }
        copy
    }
}

/// What `fresh_block` shows its visitor on the way: each block before
/// its statements, each statement, and each expression before what is
/// inside it. Each may be changed.
pub enum Node<'a> {
    Block(&'a mut Block),
    Stmt(&'a mut Stmt),
    Expr(&'a mut Expr),
}

/// Every statement of these, and of every block inside them, functions
/// and methods included.
pub fn every_statement(statements: &[Stmt]) -> Vec<&Stmt> {
    let mut out = Vec::new();
    let mut blocks: Vec<&[Stmt]> = vec![statements];
    while let Some(block) = blocks.pop() {
        for statement in block {
            out.push(statement);
            match &statement.kind {
                StmtKind::If { then_block, else_block, .. } => {
                    blocks.push(then_block);
                    blocks.extend(else_block.as_deref());
                }
                StmtKind::While { body, .. }
                | StmtKind::For { body, .. }
                | StmtKind::Unsafe(body)
                | StmtKind::Test { body, .. }
                | StmtKind::AssertRaises { body, .. }
                | StmtKind::Scoped { body, .. } => blocks.push(body),
                StmtKind::Try { body, handlers } => {
                    blocks.push(body);
                    blocks.extend(handlers.iter().map(|handler| handler.body.as_slice()));
                }
                StmtKind::Match { arms, .. } => blocks.extend(arms.iter().map(|arm| arm.body.as_slice())),
                StmtKind::Function(function) => blocks.push(&function.body),
                StmtKind::Class(class) => blocks.extend(class.methods.iter().map(|method| method.body.as_slice())),
                _ => {}
            }
        }
    }
    out
}

/// The statements of a block, with the body of a `Scoped` at its end
/// read as more statements of the same block, as many deep as there
/// are. A `Scoped` opens no scope (decision 59.1), so whatever lists
/// what a block declares lists these.
pub fn flat(statements: &[Stmt]) -> Vec<&Stmt> {
    let mut out = Vec::with_capacity(statements.len());
    let mut statements = statements;
    loop {
        match statements.split_last() {
            Some((Stmt { kind: StmtKind::Scoped { body, .. }, .. }, before)) => {
                out.extend(before);
                statements = body;
            }
            _ => {
                out.extend(statements);
                return out;
            }
        }
    }
}

/// The first column of a node the compiler makes in place of what was
/// written: past any column of a line that was written.
pub const MADE_COLUMN: usize = 10_000_000;

/// The loop `with_extends` makes of an `extend` of plain items, as
/// `(list, given)`: `for extend_whole_at in range(len(given)) {
/// list.append(given[extend_whole_at]) }`, with `range` a made node. C and
/// LLVM write it as one copy (decision 100.2): `given` is read once, its
/// length first, as the loop reads it, and `list` only when that is not 0,
/// as the loop's first append reads it; with plain items nothing in the
/// loop could read a different `given` or a different `list`.
pub fn whole_extend<'a>(variable: &str, iterable: &'a Expr, body: &'a [Stmt]) -> Option<(&'a Expr, &'a Expr)> {
    if !variable.starts_with("extend_whole_at") {
        return None;
    }
    let ExprKind::Call { callee, args } = &iterable.kind else { return None };
    if !matches!(&callee.kind, ExprKind::Name(name) if name == "range") || callee.span.col < MADE_COLUMN || args.len() != 1 {
        return None;
    }
    let ExprKind::Call { callee: length, args: counted } = &args[0].value.kind else { return None };
    if !matches!(&length.kind, ExprKind::Name(name) if name == "len") || counted.len() != 1 {
        return None;
    }
    let [Stmt { kind: StmtKind::Expr(append), .. }] = body else { return None };
    let ExprKind::Call { callee: method, args: items } = &append.kind else { return None };
    let ExprKind::Field { object: list, name, .. } = &method.kind else { return None };
    if name != "append" || items.len() != 1 {
        return None;
    }
    let ExprKind::Index { index, .. } = &items[0].value.kind else { return None };
    if !matches!(&index.kind, ExprKind::Name(at) if at == variable) {
        return None;
    }
    Some((list, &counted[0].value))
}

/// Is this the `0` that `with_copies` gave a `slice` that was a `copy()`?
/// Its place is past any column written and 3 past a multiple of 64,
/// which no other `0` that `checked` writes has: the one `with_buses`
/// gives the slice of a table is 2 past.
/// Whether the cases of a `match` name both `true` and `false`, so a
/// `bool` has a case whichever it is (111).
pub fn every_bool(arms: &[Arm]) -> bool {
    every_bool_of(arms.iter().filter(|arm| arm.guard.is_none()).map(|arm| &arm.pattern))
}

/// The same for a value chosen by `match`.
pub fn every_bool_value(arms: &[ValueArm]) -> bool {
    every_bool_of(arms.iter().filter(|arm| arm.guard.is_none()).map(|arm| &arm.pattern))
}

fn every_bool_of<'a>(patterns: impl Iterator<Item = &'a Pattern>) -> bool {
    fn bools(pattern: &Pattern, seen: &mut [bool; 2]) {
        match pattern {
            Pattern::Literal(Expr { kind: ExprKind::Bool(value), .. }) => seen[*value as usize] = true,
            Pattern::Several(patterns) => patterns.iter().for_each(|pattern| bools(pattern, seen)),
            _ => {}
        }
    }
    let mut seen = [false, false];
    patterns.for_each(|pattern| bools(pattern, &mut seen));
    seen == [true, true]
}

pub fn made_copy(args: &[Arg]) -> bool {
    matches!(args, [Arg { name: None, value: Expr { kind: ExprKind::Int(0), span }, .. }]
        if span.col >= MADE_COLUMN && (span.col - MADE_COLUMN) % 64 == 3)
}

/// Whether `xs` in `xs.extend(ys)` is a list `extend` can add to, which
/// is also a list it can read twice: a name, a field chain over one, or an
/// item of one of those at a position that is a name, a field chain or a
/// whole number written out (decision 79.4).
pub fn extended_place(object: &Expr) -> bool {
    // A name and its fields: what a position may be.
    fn names(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Name(_) => true,
            ExprKind::Field { object, .. } => names(object),
            _ => false,
        }
    }
    // Those, and an item at such a position or at a number written out,
    // at any step: `things[at].waiting`, `grid[i][j]` (93.1).
    match &object.kind {
        ExprKind::Name(_) => true,
        ExprKind::Field { object, .. } => extended_place(object),
        ExprKind::Index { object, index } => extended_place(object) && (names(index) || matches!(index.kind, ExprKind::Int(_))),
        _ => false,
    }
}

/// `xs.slice(a)` or `xs.slice(a, b)` of a place, which C and LLVM may lend
/// as a part of `xs` where a built-in only reads it (decision 100.4): the
/// list sliced and the ends as written.
pub fn lendable_slice(expr: &Expr) -> Option<(&Expr, &[Arg])> {
    let ExprKind::Call { callee, args } = &expr.kind else { return None };
    let ExprKind::Field { object, name, .. } = &callee.kind else { return None };
    let positional = args.iter().all(|arg| arg.name.is_none());
    (name == "slice" && (1..=2).contains(&args.len()) && positional && extended_place(object)).then_some((&**object, &args[..]))
}

/// Can `expr` run code of the program: does it call anything? Read from
/// the printed form of the tree, as `mentions` reads it, so that no kind
/// of call is missed.
pub fn calls_anything(expr: &Expr) -> bool {
    format!("{expr:?}").contains("Call {")
}

/// Why a list is not a place `extend` can add to: the step that is not
/// a name, a field or an item at a name or a number.
#[derive(Clone, Copy)]
pub enum NotAPlace {
    /// A list a call gives (`rows()`, `xs.slice(1)`).
    Call,
    /// An item at a position worked out (`rows[i + 1]`).
    Position,
    /// Anything else.
    Other,
}

pub fn not_a_place(object: &Expr) -> NotAPlace {
    match &object.kind {
        ExprKind::Field { object, .. } => not_a_place(object),
        ExprKind::Index { object: list, .. } => {
            if extended_place(list) {
                NotAPlace::Position
            } else {
                not_a_place(list)
            }
        }
        ExprKind::Call { .. } => NotAPlace::Call,
        _ => NotAPlace::Other,
    }
}

/// Every column in `expr` moved past any written (`MADE_COLUMN`), and
/// past the columns `with_extends` gives what it makes, so that a copy
/// of an expression shares no place with the expression.
fn moved_columns(expr: &mut Expr) {
    let mut moved = |node: Node| {
        if let Node::Expr(expr) = node {
            expr.span.col += 2 * MADE_COLUMN;
            if let ExprKind::Field { at, .. } = &mut expr.kind {
                at.col += 2 * MADE_COLUMN;
            }
        }
    };
    fresh_expr(expr, &mut moved);
}

/// Show `visit` each block, statement and expression of these
/// statements, those of the functions written inside them included. The
/// statements are given functions of their own on the way (`fresh_block`),
/// so this is for statements that are a copy, or that are about to be
/// changed anyway.
pub fn visit(block: &mut Block, visit: &mut dyn FnMut(Node)) {
    fresh_block(block, visit)
}

/// Give every function written inside these statements a copy of its own,
/// and show `visit` each block, statement and expression on the way.
/// Every node of these statements, and of every block and function inside
/// them, shown to `visit`, which may change it.
pub fn visit_statements(block: &mut Block, visit: &mut dyn FnMut(Node)) {
    fresh_block(block, visit);
}

/// `fresh_block`, for another stage.
pub fn fresh_statements(block: &mut Block, visit: &mut dyn FnMut(Node)) {
    fresh_block(block, visit)
}

/// The line of its file where the readers that `json.parse(text, Class)`
/// needs begin: past any line a file of a program has.
pub const READERS_LINE: usize = 900_000;
/// The first line, in its file, of the copies the checker writes
/// (decision 110).
pub const COPIES_LINE: usize = 950_000;

thread_local! {
    /// Set while `visit_with_patterns` walks: the walk shows the values a
    /// pattern compares with too (117).
    static PATTERNS_TOO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `visit`, and the values that patterns compare with as well: a `const`
/// a pattern names (`case ACK`, written `Literal(ACK)` by the checker),
/// a range's ends. For a stage that renames what a name means, as a
/// task function's steps do (117).
pub fn visit_with_patterns(block: &mut Block, visit: &mut dyn FnMut(Node)) {
    let before = PATTERNS_TOO.with(|too| too.replace(true));
    fresh_block(block, visit);
    PATTERNS_TOO.with(|too| too.set(before));
}

/// The values a pattern compares with, at any depth: a `const`'s name
/// the checker wrote as `Literal(ACK)`, a range's ends (117). A walk
/// that reads which names a function uses reads these too.
pub fn pattern_values(pattern: &Pattern) -> Vec<&Expr> {
    match pattern {
        Pattern::Literal(value) => vec![value],
        Pattern::Range { low, high } => vec![low, high],
        Pattern::Variant { fields, .. } | Pattern::Several(fields) => fields.iter().flat_map(pattern_values).collect(),
        Pattern::Wildcard(_) | Pattern::Name(..) => Vec::new(),
    }
}

fn pattern_exprs(pattern: &mut Pattern, visit: &mut dyn FnMut(Node)) {
    match pattern {
        Pattern::Literal(value) => fresh_expr(value, visit),
        Pattern::Range { low, high } => {
            fresh_expr(low, visit);
            fresh_expr(high, visit);
        }
        Pattern::Variant { fields, .. } | Pattern::Several(fields) => fields.iter_mut().for_each(|field| pattern_exprs(field, visit)),
        Pattern::Wildcard(_) | Pattern::Name(..) => {}
    }
}

fn fresh_block(block: &mut Block, visit: &mut dyn FnMut(Node)) {
    visit(Node::Block(block));
    for statement in block {
        visit(Node::Stmt(statement));
        match &mut statement.kind {
            StmtKind::Let { value, .. } | StmtKind::Const { value, .. } => fresh_expr(value, visit),
            StmtKind::Assign { target, value, .. } => {
                fresh_expr(target, visit);
                fresh_expr(value, visit);
            }
            StmtKind::Receive { places, value, .. } => {
                for place in places {
                    if let Place::Target(target) = place {
                        fresh_expr(target, visit);
                    }
                }
                fresh_expr(value, visit);
            }
            StmtKind::Expr(expr) | StmtKind::Raise(expr) | StmtKind::Wait { value: expr, .. } => fresh_expr(expr, visit),
            StmtKind::Return(value) => value.iter_mut().for_each(|value| fresh_expr(value, visit)),
            StmtKind::Function(function) => *function = Arc::new(function.fresh_with(visit)),
            StmtKind::Class(class) => *class = class.fresh_with(visit),
            StmtKind::Enum(decl) => {
                let fields = decl.variants.iter_mut().flat_map(|case| &mut case.fields);
                fields.filter_map(|field| field.default.as_mut()).for_each(|value| fresh_expr(Arc::make_mut(value), visit));
            }
            StmtKind::If { condition, then_block, else_block } => {
                fresh_expr(condition, visit);
                fresh_block(then_block, visit);
                else_block.iter_mut().for_each(|block| fresh_block(block, visit));
            }
            StmtKind::While { condition, body } => {
                fresh_expr(condition, visit);
                fresh_block(body, visit);
            }
            StmtKind::For { iterable, body, .. } => {
                fresh_expr(iterable, visit);
                fresh_block(body, visit);
            }
            StmtKind::Match { subject, arms } => {
                fresh_expr(subject, visit);
                if PATTERNS_TOO.with(|too| too.get()) {
                    arms.iter_mut().for_each(|arm| pattern_exprs(&mut arm.pattern, visit));
                }
                for arm in arms {
                    arm.guard.iter_mut().for_each(|guard| fresh_expr(guard, visit));
                    fresh_block(&mut arm.body, visit);
                }
            }
            StmtKind::Try { body, handlers } => {
                fresh_block(body, visit);
                handlers.iter_mut().for_each(|handler| fresh_block(&mut handler.body, visit));
            }
            StmtKind::Unsafe(body) | StmtKind::Scoped { body, .. } => fresh_block(body, visit),
            StmtKind::Test { body, .. } | StmtKind::AssertRaises { body, .. } => fresh_block(body, visit),
            StmtKind::Assert(condition, message) => {
                fresh_expr(condition, visit);
                message.iter_mut().for_each(|message| fresh_expr(message, visit));
            }
            StmtKind::Break | StmtKind::Continue | StmtKind::Import { .. } => {}
        }
    }
}

fn fresh_expr(expr: &mut Expr, visit: &mut dyn FnMut(Node)) {
    visit(Node::Expr(expr));
    match &mut expr.kind {
        ExprKind::Function(function) => *function = Arc::new(function.fresh_with(visit)),
        ExprKind::FormatStr(parts) => {
            for part in parts {
                if let FormatPart::Value { value, .. } = part {
                    fresh_expr(value, visit);
                }
            }
        }
        ExprKind::Unit { value, .. } => fresh_expr(value, visit),
        ExprKind::List(items) | ExprKind::Several(items) => items.iter_mut().for_each(|value| fresh_expr(value, visit)),
        ExprKind::Dict(entries) => {
            for (key, value) in entries {
                fresh_expr(key, visit);
                fresh_expr(value, visit);
            }
        }
        ExprKind::ListComp { element, iterable, condition, .. } => {
            fresh_expr(element, visit);
            fresh_expr(iterable, visit);
            condition.iter_mut().for_each(|condition| fresh_expr(condition, visit));
        }
        ExprKind::Unary { operand, .. } => fresh_expr(operand, visit),
        ExprKind::Choice { test, yes, no } => {
            fresh_expr(test, visit);
            fresh_expr(yes, visit);
            fresh_expr(no, visit);
        }
        ExprKind::Match { subject, arms } => {
            fresh_expr(subject, visit);
            if PATTERNS_TOO.with(|too| too.get()) {
                arms.iter_mut().for_each(|arm| pattern_exprs(&mut arm.pattern, visit));
            }
            for arm in arms {
                arm.guard.iter_mut().for_each(|guard| fresh_expr(guard, visit));
                fresh_expr(&mut arm.value, visit);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            fresh_expr(left, visit);
            fresh_expr(right, visit);
        }
        ExprKind::Compare { first, rest } => {
            fresh_expr(first, visit);
            rest.iter_mut().for_each(|(_, operand)| fresh_expr(operand, visit));
        }
        ExprKind::Call { callee, args } => {
            fresh_expr(callee, visit);
            args.iter_mut().for_each(|arg| fresh_expr(&mut arg.value, visit));
        }
        ExprKind::Field { object, .. } => fresh_expr(object, visit),
        ExprKind::Index { object, index } => {
            fresh_expr(object, visit);
            fresh_expr(index, visit);
        }
        ExprKind::Take(place) => fresh_expr(place, visit),
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Str(_) | ExprKind::Inline { .. }
        | ExprKind::Bool(_)
        | ExprKind::None
        | ExprKind::Name(_)
        | ExprKind::Give(_) => {}
    }
}

/// A named slot: a class field, or one value carried by an enum case.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Option<Type>,
    /// Shared, so that a compiler that copies the parameter list keeps
    /// the node the checker saw, and what the checker noted about it.
    pub default: Option<Arc<Expr>>,
    /// Where `name` is written.
    pub at: At,
    /// `mode: Mode as u2`: the bits an enum field of a packed class takes
    /// (decision 121.1). Only a field of a packed class has one.
    pub width: Option<Type>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Enum {
    pub name: String,
    /// `enum Maybe[T]` has the one type parameter `T` (decision 58.1).
    /// Like a generic class, it is not an enum yet: each set of types it
    /// is used with gets a copy that is one.
    pub type_params: Vec<TypeParam>,
    pub variants: Vec<Variant>,
}

/// One case of an enum: `Idle`, or `Circle(radius: float)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub name: String,
    pub fields: Vec<Field>,
    /// `Ack = 6`: the number written for the case, and where it is
    /// (decision 35.1). An enum has one for every case, or for none.
    pub number: Option<(i128, Span)>,
    /// Where `name` is written.
    pub at: At,
}

/// One `case pattern { body }` inside a match.
#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    pub pattern: Pattern,
    /// `case n if n > 5`: a test after the pattern (decision 122). The
    /// case is taken when the pattern fits and the test is true.
    pub guard: Option<Expr>,
    pub body: Block,
}

/// One `case pattern { value }` of a `match` that gives a value.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueArm {
    pub pattern: Pattern,
    /// A test after the pattern, as in the statement (122).
    pub guard: Option<Expr>,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    /// `_` matches anything. Where it is written, for a message.
    Wildcard(At),
    /// A bare name. Whether it is an enum case (`Idle`) or a new variable
    /// that captures the value is decided later, when names are resolved.
    Name(String, At),
    /// `0`, `"yes"`, `true`, `none`
    Literal(Expr),
    /// `Circle(r)`, `Rect(w, h)`
    Variant { name: String, fields: Vec<Pattern>, at: At },
    /// `case Idle, Fault(_)`, `case 1, 2, 3`: taken when any one is
    /// (decision 111). Only after `case`, and it gives no names.
    Several(Vec<Pattern>),
    /// `case 0x30 to 0x39`: a whole number from `low` to `high`, both
    /// taken (decision 117). Each end is a number written out, with `-`
    /// or not, or the name of a `const`.
    Range { low: Expr, high: Expr },
}

/// One `except Error as name { body }` after a try.
#[derive(Debug, Clone, PartialEq)]
pub struct Handler {
    /// `None` catches every error.
    pub error: Option<String>,
    pub binding: Option<String>,
    pub body: Block,
    /// Where `binding` is written.
    pub at: At,
}

// --------------------------------------------------------------------- Types

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// `int`, `Point`, or with arguments: `list[int]`
    Named { name: String, args: Box<[Type]>, at: At },
    /// `str or none`
    Optional(Box<Type>),
    /// The type of a function: `function(int, int) -> int`, and the
    /// kind of error a call of it may raise: `function(str) -> int
    /// raises ValueError` (decision 56.1).
    /// The kind is boxed so that a `Type` is no bigger than it was before
    /// it had one: every statement that holds a type would grow, and the
    /// interpreter, which matches on statements, would be slower.
    Function { params: Vec<Type>, returns: Option<Box<Type>>, raises: Option<Box<String>> },
    /// `owned list[int]`: a value with exactly one owner.
    Owned(Box<Type>),
    /// `take Packet`, on a parameter: the function takes the value over,
    /// and the caller's variable holds nothing afterwards. A parameter
    /// without the word only looks.
    Take(Box<Type>),
    /// A number written among the types in `[ ]`: the 64 of
    /// `list[u8, 64]`, a list of a fixed length (decision 36.4).
    Length(u64),
    /// `(int, str)` after `->`: a function that gives two values or more
    /// (decision 57). Nowhere else is it a type.
    Several(Vec<Type>),
}

// --------------------------------------------------------------- Expressions

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Int(u64),
    Float(f64),
    Str(String),
    /// `f"Hello, {who}!"`, split into its text and `{...}` parts.
    FormatStr(Vec<FormatPart>),
    Bool(bool),
    None,
    /// A variable, function or type, used by name.
    Name(String),
    /// A resource read from the variable `name` and given away: the
    /// variable holds nothing after it, so the `Scoped` it ends does not
    /// release it (decision 59.1). Only the checker makes it.
    Give(String),
    /// A number with a unit: `500 ms`
    Unit { value: Box<Expr>, unit: String },
    /// `[1, 2, 3]`
    List(Vec<Expr>),
    /// `["a": 1, "b": 2]`, and `[:]` for one with nothing in it.
    Dict(Vec<(Expr, Expr)>),
    /// `[element for variable in iterable if condition]`
    ListComp {
        element: Box<Expr>,
        variable: String,
        /// Where `variable` is written, after `for` (audit TOOLS-6).
        variable_at: At,
        iterable: Box<Expr>,
        condition: Option<Box<Expr>>,
    },
    /// `-x`, `not ready`
    Unary { op: UnaryOp, operand: Box<Expr> },
    /// `if test { yes } else { no }` where a value is written: only the
    /// value the test chooses is worked out (decision 108). `else if`
    /// is a choice as `no`.
    Choice { test: Box<Expr>, yes: Box<Expr>, no: Box<Expr> },
    /// `match x { case A { a } case _ { b } }` where a value is written
    /// (decision 111): the value of the one case taken.
    Match { subject: Box<Expr>, arms: Vec<ValueArm> },
    /// `a + b`, `x == y`, `p and q`
    Binary { op: BinaryOp, left: Box<Expr>, right: Box<Expr> },
    /// A chain of two or more comparisons: `0 <= i < len`.
    /// It means `0 <= i and i < len`, with `i` worked out only once.
    Compare { first: Box<Expr>, rest: Vec<(BinaryOp, Expr)> },
    /// A function with no name, used as a value: `function(n) { return n * 2 }`
    Function(Arc<Function>),
    /// `callee(args)`
    Call { callee: Box<Expr>, args: Vec<Arg> },
    /// `object.name`. `at` is where the name is written, which is what
    /// an editor asks about when the mouse rests on a field.
    Field { object: Box<Expr>, name: String, at: Span },
    /// `object[index]`
    Index { object: Box<Expr>, index: Box<Expr> },
    /// `take slot.task`, `take tasks[i]`: what the place holds, which is
    /// left holding `none` (decision 56.10).
    Take(Box<Expr>),
    /// `a // b, a % b`: several values written out, after `return` in a
    /// function that gives that many, or on the right of a `Receive`
    /// (decision 57). They are never a value of their own.
    Several(Vec<Expr>),
    /// `inline c { ... }`: code of another language, as it was written,
    /// which gives a library of C or a module of Python or JavaScript
    /// (decision 61). Only a `let` has one as its value.
    Inline { language: String, text: String },
}

/// One piece of an f-string.
#[derive(Debug, Clone, PartialEq)]
pub enum FormatPart {
    Text(String),
    /// `{value}` or `{value:format}`, e.g. `{area:.2f}`
    Value { value: Expr, format: Option<String> },
}

/// One argument in a call: `3.0`, or named: `x=3.0`.
#[derive(Debug, Clone, PartialEq)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Expr,
    /// Where `name` is written.
    pub at: At,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnaryOp {
    Neg,
    Not,
    /// `~x`: every bit of a whole number turned over.
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    /// `&`, `|`, `^`, `<<`, `>>`: the bits of whole numbers.
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
    Is,
    IsNot,
    In,
    NotIn,
}

impl BinaryOp {
    /// The operator as it is written in source.
    pub fn text(self) -> &'static str {
        use BinaryOp::*;
        match self {
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            FloorDiv => "//",
            Mod => "%",
            Pow => "**",
            BitAnd => "&",
            BitOr => "|",
            BitXor => "^",
            Shl => "<<",
            Shr => ">>",
            Eq => "==",
            NotEq => "!=",
            Lt => "<",
            LtEq => "<=",
            Gt => ">",
            GtEq => ">=",
            And => "and",
            Or => "or",
            Is => "is",
            IsNot => "is not",
            In => "in",
            NotIn => "not in",
        }
    }
}

// ------------------------------------------------- Loops that need no copy

/// Whether any statement of `body` names the variable `name`: reads it,
/// changes it, gives it away or captures it. A loop over text uses this
/// to know that the text stays where it is while the loop walks it.
///
/// It reads the printed form of the tree, where a use of a variable shows
/// as `Name("text")`, so it misses nothing a new kind of expression adds.
/// A field called `text` prints differently and does not count.
pub fn mentions(body: &[Stmt], name: &str) -> bool {
    format!("{body:?}").contains(&format!("Name({name:?})"))
}

/// The fields a function may read once, at its start, and keep in a
/// local instead of reading them from the object every time: decision
/// 22.8. Returns the names of the parameters whose fields qualify, and
/// the names of the fields that are written somewhere in the body (which
/// do not), or `None` when nothing qualifies.
///
/// A field `p.f` qualifies when `p` is a parameter that no `let`, `const`
/// or `for` in the body takes the name of, no statement anywhere in the
/// body writes a field called `f`, and the body calls nothing but the
/// built-ins that only look (`print`, `len`, `math.sqrt`, ...): any other
/// function could change the field. Then the field holds the same value
/// from the first line to the last, and C (or LLVM) need not read it
/// again after each write to another field, in case the two objects are
/// the same. (The caller checks that `p` holds an object and `f` a
/// number.)
pub fn fields_read_once<'a>(
    params: impl Iterator<Item = &'a str>,
    body: &[Stmt],
    built_in: &dyn Fn(&str) -> bool,
) -> Option<(Vec<String>, std::collections::HashSet<String>)> {
    // `stmt_leaves` with a name no variable has: only the calls and the
    // kinds of statement it allows.
    if !body.iter().all(|stmt| stmt_leaves(stmt, "", built_in)) {
        return None;
    }
    let mut bound = std::collections::HashSet::new();
    let mut written = std::collections::HashSet::new();
    fn walk(block: &[Stmt], bound: &mut std::collections::HashSet<String>, written: &mut std::collections::HashSet<String>) {
        for stmt in block {
            match &stmt.kind {
                StmtKind::Let { name, .. } | StmtKind::Const { name, .. } => {
                    bound.insert(name.clone());
                }
                StmtKind::Assign { target, .. } => match &target.kind {
                    ExprKind::Field { name, .. } => {
                        written.insert(name.clone());
                    }
                    ExprKind::Name(name) => {
                        bound.insert(name.clone());
                    }
                    _ => {}
                },
                StmtKind::If { then_block, else_block, .. } => {
                    walk(then_block, bound, written);
                    if let Some(block) = else_block {
                        walk(block, bound, written);
                    }
                }
                StmtKind::While { body, .. } => walk(body, bound, written),
                StmtKind::For { variable, second, body, .. } => {
                    bound.insert(variable.clone());
                    bound.extend(second.clone());
                    walk(body, bound, written);
                }
                _ => {}
            }
        }
    }
    walk(body, &mut bound, &mut written);
    let params: Vec<String> = params.filter(|name| !bound.contains(*name)).map(str::to_string).collect();
    (!params.is_empty()).then_some((params, written))
}

/// Whether the statements leave the variable `root` as it is: none gives
/// it a new value, and they call nothing but the built-ins that only look,
/// so no function they call can either.
pub fn leaves_alone(body: &[Stmt], root: &str, built_in: &dyn Fn(&str) -> bool) -> bool {
    body.iter().all(|stmt| stmt_leaves(stmt, root, built_in))
}

/// The built-in functions that only look at what they are given.
const LOOKING: &[&str] = &["print", "len", "str", "int", "float", "bool", "abs", "min", "max", "round", "chr", "ord"];

fn stmt_leaves(stmt: &Stmt, root: &str, built_in: &dyn Fn(&str) -> bool) -> bool {
    let expr = |e: &Expr| expr_leaves(e, root, built_in);
    let block = |b: &Block| b.iter().all(|s| stmt_leaves(s, root, built_in));
    match &stmt.kind {
        StmtKind::Let { name, value, .. } | StmtKind::Const { name, value, .. } => name != root && expr(value),
        StmtKind::Assign { target, value, .. } => {
            let target_ok = match &target.kind {
                ExprKind::Name(name) => name != root,
                ExprKind::Field { object, .. } => expr(object),
                _ => false,
            };
            target_ok && expr(value)
        }
        StmtKind::Expr(e) | StmtKind::Raise(e) => expr(e),
        StmtKind::Assert(e, message) => expr(e) && message.as_ref().is_none_or(expr),
        StmtKind::Return(value) => value.as_ref().is_none_or(expr),
        StmtKind::If { condition, then_block, else_block } => {
            expr(condition) && block(then_block) && else_block.as_ref().is_none_or(block)
        }
        StmtKind::While { condition, body } => expr(condition) && block(body),
        StmtKind::For { variable, second, iterable, body } => {
            variable != root && second.as_deref() != Some(root) && expr(iterable) && block(body)
        }
        StmtKind::Break | StmtKind::Continue => true,
        _ => false,
    }
}

fn expr_leaves(e: &Expr, root: &str, built_in: &dyn Fn(&str) -> bool) -> bool {
    let go = |e: &Expr| expr_leaves(e, root, built_in);
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) | ExprKind::Bool(_) | ExprKind::None => true,
        ExprKind::Name(name) => name != root,
        ExprKind::Unit { value, .. } => go(value),
        ExprKind::FormatStr(parts) => parts.iter().all(|part| match part {
            FormatPart::Text(_) => true,
            FormatPart::Value { value, .. } => go(value),
        }),
        ExprKind::Unary { operand, .. } => go(operand),
        ExprKind::Binary { left, right, .. } => go(left) && go(right),
        ExprKind::Choice { test, yes, no } => go(test) && go(yes) && go(no),
        ExprKind::Match { subject, arms } => go(subject) && arms.iter().all(|arm| arm.guard.as_ref().is_none_or(|guard| go(guard)) && go(&arm.value)),
        ExprKind::Compare { first, rest } => go(first) && rest.iter().all(|(_, e)| go(e)),
        ExprKind::Field { object, .. } => go(object),
        ExprKind::Index { object, index } => go(object) && go(index),
        ExprKind::Call { callee, args } => {
            let looks = match &callee.kind {
                ExprKind::Name(name) => LOOKING.contains(&name.as_str()) && built_in(name),
                // `math.sqrt(x)`: a function of the math module.
                ExprKind::Field { object, .. } => matches!(&object.kind, ExprKind::Name(module) if module == "math" && built_in(module)),
                _ => false,
            };
            looks && args.iter().all(|arg| go(&arg.value))
        }
        _ => false,
    }
}

/// An operator the checker noted between objects of a class, by the
/// places of its two sides, written as the call of its method (124):
/// `a + b` is `a.add(b)`, `a < b` is `a.compare(b) < 0`, `-a` is
/// `a.negate()`, `a += b` is `a = a.add(b)`.
fn operator_as_call(node: Node, noted: &mut HashMap<((usize, usize, usize), (usize, usize, usize)), &'static str>) {
    let spot = |span: Span| (span.file(), span.line, span.col);
    let made = |span: Span, k: usize| Span { line: span.line, col: MADE_COLUMN + span.col * 64 + 50 + k };
    let call = |object: Expr, method: &str, given: Option<Expr>, at: Span| {
        let callee = Expr {
            kind: ExprKind::Field { object: Box::new(object), name: method.to_string(), at: made(at, 1) },
            span: made(at, 2),
        };
        let args = given.into_iter().map(|value| Arg { name: None, value, at: At::default() }).collect();
        Expr { kind: ExprKind::Call { callee: Box::new(callee), args }, span: made(at, 3) }
    };
    match node {
        Node::Stmt(Stmt { kind: StmtKind::Assign { target, op, value }, span }) if op.is_some() => {
            let Some(method) = noted.remove(&(spot(*span), spot(value.span))) else { return };
            let given = std::mem::replace(value, Expr { kind: ExprKind::None, span: value.span });
            *value = call(target.clone(), method, Some(given), *span);
            *op = None;
        }
        Node::Expr(expr) => {
            let at = expr.span;
            match &mut expr.kind {
                ExprKind::Binary { left, right, .. } => {
                    // `2.0 * v`, noted the other way round: `v.multiply(2.0)`
                    // (141.1).
                    if let Some(method) = noted.remove(&(spot(right.span), spot(left.span))) {
                        let ExprKind::Binary { left, right, .. } = std::mem::replace(&mut expr.kind, ExprKind::None) else { unreachable!("a binary") };
                        *expr = call(*right, method, Some(*left), at);
                        return;
                    }
                    let Some(method) = noted.remove(&(spot(left.span), spot(right.span))) else { return };
                    let ExprKind::Binary { op, left, right } = std::mem::replace(&mut expr.kind, ExprKind::None) else { unreachable!("a binary") };
                    let made_call = call(*left, method, Some(*right), at);
                    *expr = match method {
                        // `a < b` is `a.compare(b) < 0`.
                        "compare" => Expr {
                            kind: ExprKind::Binary {
                                op,
                                left: Box::new(made_call),
                                right: Box::new(Expr { kind: ExprKind::Int(0), span: made(at, 4) }),
                            },
                            span: at,
                        },
                        _ => made_call,
                    };
                }
                ExprKind::Compare { first, rest } if rest.len() == 1 => {
                    let Some(method) = noted.remove(&(spot(first.span), spot(rest[0].1.span))) else { return };
                    let (op, other) = rest.pop().expect("one");
                    let object = std::mem::replace(&mut **first, Expr { kind: ExprKind::None, span: at });
                    **first = call(object, method, Some(other), at);
                    rest.push((op, Expr { kind: ExprKind::Int(0), span: made(at, 4) }));
                }
                ExprKind::Unary { op: UnaryOp::Neg | UnaryOp::BitNot, operand } => {
                    let Some(method) = noted.remove(&(spot(operand.span), spot(operand.span))) else { return };
                    let object = std::mem::replace(&mut **operand, Expr { kind: ExprKind::None, span: at });
                    *expr = call(object, method, None, at);
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// What `Program::with_generic_operators` writes (125.2): the copies of
/// generic functions to write as functions of their own, and the calls
/// outside them that call one.
#[derive(Default)]
pub struct GenericSpecials {
    pub copies: Vec<SpecialCopy>,
    /// A call by its file, line and column, and the function it calls.
    pub calls: HashMap<(usize, usize, usize), String>,
    /// A type that names a copy, by the place of its name, and the
    /// class it names (129.2).
    pub types: HashMap<(usize, usize, usize), String>,
}

/// One copy: the place of its generic, its name, its operators between
/// objects of a class, the calls in it of other such copies and the
/// types in it that name one, and whether it is a class's (129).
pub struct SpecialCopy {
    pub at: (usize, usize, usize),
    pub name: String,
    pub operators: HashMap<((usize, usize, usize), (usize, usize, usize)), &'static str>,
    pub calls: HashMap<(usize, usize, usize), String>,
    pub types: HashMap<(usize, usize, usize), String>,
    pub class: bool,
}

/// A call of a generic function or class by its own name, made a call
/// of the one named in `calls` for its place; and the types written in a
/// `let`, a parameter or what a function gives that name a copy, made to
/// name the one in `types` (129.2).
fn copies_named(node: &mut Node, calls: &HashMap<(usize, usize, usize), String>, types: &HashMap<(usize, usize, usize), String>) {
    match node {
        Node::Expr(expr) => {
            let span = expr.span;
            match &mut expr.kind {
                ExprKind::Call { callee, .. } => {
                    let Some(name) = calls.get(&(span.file(), span.line, span.col)) else { return };
                    if let ExprKind::Name(called) = &mut callee.kind {
                        *called = name.clone();
                    }
                }
                ExprKind::Function(function) if !types.is_empty() => retyped_function(Arc::make_mut(function), types),
                _ => {}
            }
        }
        Node::Stmt(stmt) if !types.is_empty() => match &mut stmt.kind {
            StmtKind::Let { ty: Some(ty), .. } | StmtKind::Const { ty: Some(ty), .. } => retyped(ty, types),
            StmtKind::Receive { places, .. } => {
                for place in places {
                    if let Place::Name { ty: Some(ty), .. } = place {
                        retyped(ty, types);
                    }
                }
            }
            StmtKind::Function(function) => retyped_function(Arc::make_mut(function), types),
            StmtKind::Class(class) => retyped_class(class, types),
            _ => {}
        },
        _ => {}
    }
}

/// A type that names a copy of a generic class written again, made to
/// name it: `Box[Money]` is `Box[Money][Money]`, the generic of its own
/// given the same types (129.2).
fn retyped(ty: &mut Type, types: &HashMap<(usize, usize, usize), String>) {
    match ty {
        Type::Named { name, args, at } => {
            if let Some(place) = at.span() {
                if let Some(made) = types.get(&(place.file(), place.line, place.col)) {
                    *name = made.clone();
                }
            }
            args.iter_mut().for_each(|arg| retyped(arg, types));
        }
        Type::Optional(inner) | Type::Owned(inner) | Type::Take(inner) => retyped(inner, types),
        Type::Function { params, returns, .. } => {
            params.iter_mut().for_each(|param| retyped(param, types));
            if let Some(returns) = returns {
                retyped(returns, types);
            }
        }
        Type::Several(all) => all.iter_mut().for_each(|one| retyped(one, types)),
        Type::Length(_) => {}
    }
}

fn retyped_function(function: &mut Function, types: &HashMap<(usize, usize, usize), String>) {
    for param in &mut function.params {
        if let Some(ty) = &mut param.ty {
            retyped(ty, types);
        }
    }
    if let Some(ty) = &mut function.return_type {
        retyped(ty, types);
    }
}

fn retyped_class(class: &mut Class, types: &HashMap<(usize, usize, usize), String>) {
    for field in &mut class.fields {
        if let Some(ty) = &mut field.ty {
            retyped(ty, types);
        }
    }
    for method in &mut class.methods {
        retyped_function(Arc::make_mut(method), types);
    }
}
