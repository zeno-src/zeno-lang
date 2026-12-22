//! Does a function change how many items a list it is given has, or
//! the items themselves?
//!
//! A list of a fixed length (`list[u8, 64]`, decision 36.4) may be given
//! to a function whose parameter is an ordinary `list[u8]` only if the
//! function never changes how long that list is: it reads it, gives its
//! items new values, walks it, or passes it on to a function that does
//! the same. A table (`table[u8]`, decision 107) may be given to one
//! only if the function also gives no item a new value: it only reads.
//! This module reads the body of the function, as written, and answers
//! with the first thing in it that could do what is asked about.
//!
//! It is careful in one direction only. Whatever it cannot be sure of
//! (the list kept in a variable, put in another list, returned, handed
//! to a function it cannot see) counts as a change, and the message
//! says which line it was.

use crate::ast::{Arg, Expr, ExprKind, FormatPart, Pattern, Place, Stmt, StmtKind};
use crate::token::Span;

/// The methods that change how many items a list has.
pub const GROWS: &[&str] = &["append", "extend", "pop", "insert", "clear", "cut"];

/// The methods that change a list in any way: those that change how
/// many items it has, and those that give its items new values. A table
/// has none of them (83.2).
pub const CHANGES_A_LIST: &[&str] = &["append", "extend", "pop", "insert", "clear", "sort", "reverse", "swap", "put", "cut"];

/// What a reading of a function asks about its list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// Could it change how many items the list has (36.4)?
    Length,
    /// Could it change the list in any way: its length or an item
    /// (107.1)? Only a function that only reads may be given a table.
    Reads,
    /// As `Reads`, and could a function written inside it name the
    /// list? A part of a table is lent only to a function that only
    /// reads it and keeps no function that could read it later, once
    /// the part is gone (107.4).
    Lends,
}

/// Where the function being read is, for the lines its reasons name: the
/// file of the mistake, and the name of the function. A line in another
/// file is said as the line of the file that declares that function
/// (decision 92.3).
#[derive(Clone, Copy)]
pub struct Where<'a> {
    pub home: usize,
    pub declared_by: &'a str,
}

/// What a call that is given the list does with it, as the checker can
/// tell from the function called.
pub enum Callee {
    /// A built-in function, which only looks.
    Looks,
    /// A function of the program, read in its turn: `None` if it keeps
    /// the length, or the reason it may not.
    Function(Option<String>),
    /// Something that cannot be read: a function held in a variable, a
    /// method of an interface, a class being made.
    Unknown,
}

/// The first thing in `body` that could change how many items the list
/// named `param` has, as a reason a person can read, with where it is.
/// `callee` is asked about each call that is handed the list itself:
/// the call, and which of its arguments the list is. With `Ask::Reads`
/// a change to an item is found too.
pub fn changes_length(
    body: &[Stmt],
    param: &str,
    place: Where,
    ask: Ask,
    callee: &mut dyn FnMut(&Expr, &[Arg], usize) -> Callee,
) -> Option<String> {
    let mut reader = Reader { param, place, ask, callee, found: None, inside: 0 };
    reader.block(body);
    reader.found
}

struct Reader<'a> {
    param: &'a str,
    place: Where<'a>,
    ask: Ask,
    callee: &'a mut dyn FnMut(&Expr, &[Arg], usize) -> Callee,
    found: Option<String>,
    /// How many functions written inside the body the reading is in.
    inside: usize,
}

impl Reader<'_> {
    fn is_param(&self, expr: &Expr) -> bool {
        matches!(&expr.kind, ExprKind::Name(name) if name == self.param)
    }

    /// `data[i]` given a new value: an item changes, which only a
    /// reading that asks about items reports.
    fn item_given(&mut self, target: &Expr) {
        if self.ask != Ask::Length {
            self.report(format!("it gives an item of `{}` a new value", self.param), target.span);
        }
    }

    /// The list named inside a function written inside the body, which
    /// could be called after the body is over.
    fn named_inside(&mut self, expr: &Expr) {
        if self.ask == Ask::Lends && self.inside > 0 && self.is_param(expr) {
            self.report(format!("a function written inside it names `{}`", self.param), expr.span);
        }
    }

    /// The body of a function written inside, which sees the list too.
    fn inner(&mut self, body: &[Stmt]) {
        self.inside += 1;
        self.block(body);
        self.inside -= 1;
    }

    fn report(&mut self, what: String, span: Span) {
        if self.found.is_none() {
            let line = span.line_in_file();
            self.found = Some(match span.file() == self.place.home {
                true => format!("{what} (line {line})"),
                false => format!("{what} (line {line} of the file that declares `{}`)", self.place.declared_by),
            });
        }
    }

    /// The list goes somewhere it could be kept and grown later.
    fn kept(&mut self, expr: &Expr, how: &str) {
        if self.is_param(expr) {
            self.report(format!("it {how} `{}`", self.param), expr.span);
        } else {
            self.expr(expr);
        }
    }

    fn block(&mut self, body: &[Stmt]) {
        for stmt in body {
            if self.found.is_some() {
                return;
            }
            self.stmt(stmt);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let { value, .. } | StmtKind::Const { value, .. } => self.kept(value, "keeps in a variable"),
            StmtKind::Assign { target, op, value } => {
                match &target.kind {
                    // `data[i] = 7` gives an item a new value.
                    ExprKind::Index { object, index } if self.is_param(object) => {
                        self.item_given(target);
                        self.expr(index)
                    }
                    _ if self.is_param(target) => {
                        let how = if op.is_some() { "changes" } else { "gives a new value to" };
                        self.report(format!("it {how} `{}`", self.param), target.span);
                    }
                    _ => self.expr(target),
                }
                self.kept(value, "keeps");
            }
            // `a, data = data, a`: each value is kept by its place.
            StmtKind::Receive { places, value, .. } => {
                for place in places {
                    if let Place::Target(target) = place {
                        match &target.kind {
                            ExprKind::Index { object, index } if self.is_param(object) => {
                                self.item_given(target);
                                self.expr(index)
                            }
                            _ if self.is_param(target) => {
                                self.report(format!("it gives a new value to `{}`", self.param), target.span)
                            }
                            _ => self.expr(target),
                        }
                    }
                }
                match &value.kind {
                    ExprKind::Several(values) => values.iter().for_each(|value| self.kept(value, "keeps")),
                    _ => self.kept(value, "keeps"),
                }
            }
            StmtKind::Expr(expr) => self.look(expr),
            StmtKind::Return(Some(value)) => self.kept(value, "returns"),
            StmtKind::Raise(value) | StmtKind::Wait { value, .. } => self.expr(value),
            StmtKind::Function(function) => self.inner(&function.body),
            StmtKind::If { condition, then_block, else_block } => {
                self.look(condition);
                self.block(then_block);
                if let Some(block) = else_block {
                    self.block(block);
                }
            }
            StmtKind::While { condition, body } => {
                self.look(condition);
                self.block(body);
            }
            StmtKind::For { iterable, body, .. } => {
                self.look(iterable);
                self.block(body);
            }
            // A pattern can give the whole list a name of its own.
            StmtKind::Match { subject, arms } => {
                self.kept(subject, "matches");
                for arm in arms {
                    arm.guard.iter().for_each(|guard| self.expr(guard));
                    self.block(&arm.body);
                }
            }
            StmtKind::Try { body, handlers } => {
                self.block(body);
                for handler in handlers {
                    self.block(&handler.body);
                }
            }
            StmtKind::Unsafe(body)
            | StmtKind::Test { body, .. }
            | StmtKind::AssertRaises { body, .. }
            | StmtKind::Scoped { body, .. } => self.block(body),
            StmtKind::Assert(condition, message) => {
                self.look(condition);
                if let Some(message) = message {
                    self.look(message);
                }
            }
            StmtKind::Return(None)
            | StmtKind::Class(_)
            | StmtKind::Enum(_)
            | StmtKind::Break
            | StmtKind::Continue
            | StmtKind::Import { .. } => {}
        }
    }

    /// An expression that reads the list, if it is the list.
    fn look(&mut self, expr: &Expr) {
        match self.is_param(expr) {
            true => self.named_inside(expr),
            false => self.expr(expr),
        }
    }

    fn expr(&mut self, expr: &Expr) {
        if self.found.is_some() {
            return;
        }
        match &expr.kind {
            // Named anywhere not listed below, it could be kept.
            ExprKind::Name(name) | ExprKind::Give(name) if name == self.param => self.report(format!("it keeps `{name}`"), expr.span),
            ExprKind::Name(_) | ExprKind::Give(_) => {}
            ExprKind::Index { object, index } => {
                self.look(object);
                self.expr(index);
            }
            ExprKind::Field { object, name, .. } if self.is_param(object) => {
                self.named_inside(object);
                let changes = match self.ask {
                    Ask::Length => GROWS,
                    Ask::Reads | Ask::Lends => CHANGES_A_LIST,
                };
                if changes.contains(&name.as_str()) {
                    self.report(format!("it calls `{}.{name}`", self.param), expr.span);
                }
            }
            ExprKind::Field { object, .. } => self.expr(object),
            // It leaves `none` in an item: the list is no longer, but an
            // item has changed.
            ExprKind::Take(place) => {
                if let ExprKind::Index { object, .. } = &place.kind {
                    if self.is_param(object) && self.ask != Ask::Length {
                        self.report(format!("it takes an item out of `{}`", self.param), place.span);
                    }
                }
                self.expr(place)
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                for (index, arg) in args.iter().enumerate() {
                    if !self.is_param(&arg.value) {
                        self.expr(&arg.value);
                        continue;
                    }
                    self.named_inside(&arg.value);
                    let shown = callee_text(callee);
                    match (self.callee)(callee, args, index) {
                        Callee::Looks | Callee::Function(None) => {}
                        Callee::Function(Some(why)) => {
                            self.report(format!("it gives `{}` to {shown}, and {why}", self.param), arg.value.span)
                        }
                        Callee::Unknown => {
                            let may = match self.ask {
                                Ask::Length => "which may keep it",
                                Ask::Reads | Ask::Lends => "which may keep it or change its items",
                            };
                            self.report(format!("it gives `{}` to {shown}, {may}", self.param), arg.value.span)
                        }
                    }
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.look(left);
                self.look(right);
            }
            ExprKind::Compare { first, rest } => {
                self.look(first);
                for (_, operand) in rest {
                    self.look(operand);
                }
            }
            ExprKind::Unary { operand, .. } => self.look(operand),
            // The list as either value goes where the choice goes, which
            // may keep it (108.1).
            ExprKind::Choice { test, yes, no } => {
                self.look(test);
                for value in [yes, no] {
                    match self.is_param(value) {
                        true => self.report(
                            format!("it writes `{}` as a value chosen by `if`, which may keep it", self.param),
                            value.span,
                        ),
                        false => self.expr(value),
                    }
                }
            }
            // The same for a value chosen by `match` (111). A name a case
            // gives may be the matched list itself.
            ExprKind::Match { subject, arms } => {
                let named = arms.iter().any(|arm| gives_a_name(&arm.pattern));
                match named {
                    true => self.expr(subject),
                    false => self.look(subject),
                }
                for arm in arms {
                    arm.guard.iter().for_each(|guard| self.expr(guard));
                    match self.is_param(&arm.value) {
                        true => self.report(
                            format!("it writes `{}` as a value chosen by `match`, which may keep it", self.param),
                            arm.value.span,
                        ),
                        false => self.expr(&arm.value),
                    }
                }
            }
            // Each item of the list it makes is the element: the list
            // made of the list keeps it.
            ExprKind::ListComp { element, iterable, condition, .. } => {
                self.look(iterable);
                self.kept(element, "puts in a list");
                if let Some(condition) = condition {
                    self.look(condition);
                }
            }
            ExprKind::FormatStr(parts) => {
                for part in parts {
                    if let FormatPart::Value { value, .. } = part {
                        self.look(value);
                    }
                }
            }
            ExprKind::Unit { value, .. } => self.look(value),
            ExprKind::List(items) => {
                for item in items {
                    self.kept(item, "puts in a list");
                }
            }
            ExprKind::Several(items) => {
                for item in items {
                    self.kept(item, "returns");
                }
            }
            ExprKind::Dict(entries) => {
                for (key, value) in entries {
                    self.expr(key);
                    self.kept(value, "puts in a dict");
                }
            }
            // A function written inside sees the list too.
            ExprKind::Function(function) => self.inner(&function.body),
            ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) | ExprKind::Inline { .. } | ExprKind::Bool(_) | ExprKind::None => {}
        }
    }
}

/// How a callee is shown in a message: `` `pad` ``, `` `frame.fill` ``,
/// `` `make( ).takes` `` for a method of what a call gives, or "a
/// function".
fn callee_text(callee: &Expr) -> String {
    match written(callee) {
        Some(text) => format!("`{text}`"),
        None => "a function".to_string(),
    }
}

fn written(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Name(name) => Some(name.clone()),
        ExprKind::Field { object, name, .. } => Some(format!("{}.{name}", written(object)?)),
        ExprKind::Call { callee, .. } => Some(format!("{}( )", written(callee)?)),
        ExprKind::Index { object, .. } => Some(format!("{}[ ]", written(object)?)),
        _ => None,
    }
}

/// Whether a pattern gives a name, or may: a bare name may be one.
fn gives_a_name(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Name(..) => true,
        Pattern::Variant { fields, .. } | Pattern::Several(fields) => fields.iter().any(gives_a_name),
        Pattern::Wildcard(_) | Pattern::Literal(_) | Pattern::Range { .. } => false,
    }
}
