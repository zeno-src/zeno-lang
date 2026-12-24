//! A task function made into steps (decisions 71.3, 71.4).
//!
//! ```zeno
//! task function blink(period: ms) {
//!     var times = 0
//!     while true {
//!         times += 1
//!         wait period
//!     }
//! }
//! ```
//!
//! becomes a class the compiler writes, `blink..task`, whose fields are
//! the function's parameters, the variables it keeps across a `wait`,
//! and a number that says where it is, `at`. Its one method, `step`,
//! runs the lines from where it is to the next `wait`, and answers how
//! long that `wait` is. `blink(500 ms)` becomes a call that makes the
//! object and gives it to `tasks.steps`, which the loop of `tasks` runs
//! as it runs every other task. No engine, build or target learns
//! anything: what comes out is a class, a function and a closure, which
//! every one of them has.
//!
//! The method is one loop over `at`:
//!
//! ```zeno
//! while true {
//!     if self.at == 0 { self.times = 0; self.at = 1 }
//!     else if self.at == 1 { if true { self.at = 2 } else { self.at = 4 } }
//!     else if self.at == 2 { self.times += 1; self.at = 3; return tasks.waited(self.period) }
//!     else if self.at == 3 { self.at = 1 }
//!     else { return tasks.over() }
//! }
//! ```
//!
//! Only a statement that holds a `wait` is cut into states; everything
//! between two `wait`s stays as it was written, in one state, with the
//! places it was written at. A variable used in a state other than the
//! one that declares it is kept: a field. The checker says what each
//! variable's type is and what it starts as (71.2), and refuses what
//! cannot be kept before this runs.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::ast::{Arg, Arm, At, BinaryOp, Block, Class, Expr, ExprKind, Field, Function, Param, Pattern, Stmt, StmtKind, Type, UnaryOp};
use crate::error::Error;
use crate::token::Span;

/// What the checker found for one variable a task function declares.
pub enum Keep {
    /// The type written out, and the value the field starts as. No line
    /// ever reads that value: the variable's own line runs first.
    Kept { ty: Type, start: Expr },
    /// A type that has no value to start as (an object, a pin, a
    /// function): how a message names it, and whether it can be kept as
    /// `or none`.
    Cannot { shown: String, or_none: bool },
    /// With no collector, a value that has one owner: a list or a dict.
    /// The task could not give it a new value, since the loop of `tasks`
    /// holds the task and only an owner may replace what it owns.
    Owned(String),
}

/// One declaration of the function's own lines: a `let`, a `var`, the
/// variable of a `for`, a name a `case` or an `except` binds.
pub struct Declared {
    pub name: String,
    /// Where the checker placed it, which is where each use of it says
    /// it was declared.
    pub at: (usize, usize),
    pub keep: Keep,
}

/// A task function, with what the checker found.
pub struct Task<'a> {
    pub function: &'a Function,
    /// Each parameter's type, for its field: the parameter's own type,
    /// with `take` taken off.
    pub params: Vec<(String, Type)>,
    /// Each declaration of the function's own lines, in the order they
    /// are written.
    pub declarations: Vec<Declared>,
    /// What a name used at a place means: the place of its declaration.
    pub means: HashMap<((usize, usize), String), (usize, usize)>,
}

/// The statements a task function becomes: the class and the function
/// of the same name, placed where the task function was.
pub fn make(task: &Task) -> Result<Vec<Stmt>, Error> {
    // A name declared twice (two loops `for i`, a `let x` in each branch
    // of an `if`) is two variables: each declaration after the first is
    // given a name of its own, and so is each use that means it (71.10).
    let mut renamed_function = task.function.clone();
    let mut taken = identifiers(task.function);
    let mut seen: HashSet<&str> = HashSet::new();
    let mut renamed: HashMap<((usize, usize), String), String> = HashMap::new();
    let mut vars: HashMap<String, Vec<&Keep>> = HashMap::new();
    for declared in &task.declarations {
        let name = match seen.insert(&declared.name) {
            true => declared.name.clone(),
            false => {
                let new = fresh(&format!("{}_2", declared.name), &taken);
                taken.insert(new.clone());
                renamed.insert((declared.at, declared.name.clone()), new.clone());
                new
            }
        };
        vars.entry(name).or_default().push(&declared.keep);
    }
    if !renamed.is_empty() {
        rename(&mut renamed_function.body, &renamed, &task.means);
    }
    let function = &renamed_function;
    let span = function.span;
    let going = fresh("going", &taken);
    taken.insert(going.clone());
    let now = fresh("now", &taken);
    taken.insert(now.clone());

    let mut lost: HashSet<String> = task.params.iter().filter(|(_, ty)| matches!(ty, Type::Optional(_))).map(|(name, _)| name.clone()).collect();
    for (name, keeps) in &vars {
        if keeps.iter().any(|keep| !matches!(keep, Keep::Kept { ty, .. } if !matches!(ty, Type::Optional(_)))) {
            lost.insert(name.clone());
        }
    }
    let mut steps =
        Steps { states: vec![Vec::new()], loops: Vec::new(), going: going.clone(), forced: HashSet::new(), counters: Vec::new(), taken, lost };
    if let Some(last) = steps.seq(0, &function.body)? {
        let set = steps.set(END, span);
        steps.states[last].push(set);
    }

    // Which variables are kept: the parameters, the counters of a `for`,
    // and each variable used in a state other than the one that
    // declares it.
    let mut declared: HashMap<String, (HashSet<usize>, Span)> = HashMap::new();
    let mut used: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut inside: HashMap<String, Span> = HashMap::new();
    for (state, statements) in steps.states.iter().enumerate() {
        let mut copy = statements.clone();
        look(&mut copy, &mut |seen| match seen {
            Seen::Declared(name, at) => {
                let entry = declared.entry(name).or_insert_with(|| (HashSet::new(), at));
                entry.0.insert(state);
            }
            Seen::Used(name) => drop(used.entry(name).or_default().insert(state)),
            // A function written inside uses what it names where it is
            // written: in this state.
            Seen::Inside(name, at) => {
                used.entry(name.clone()).or_default().insert(state);
                inside.entry(name).or_insert(at);
            }
        });
    }
    let params: Vec<&String> = function.params.iter().map(|param| &param.name).collect();
    let mut kept: HashSet<String> = params.iter().map(|name| name.to_string()).collect();
    kept.extend(steps.forced.iter().cloned());
    // Only what the checker saw declared is a variable: a bare name in
    // a pattern may be a case (`case Idle`).
    for (name, (states, _)) in &declared {
        if !vars.contains_key(name) {
            continue;
        }
        if used.get(name).is_some_and(|uses| uses.iter().any(|state| !states.contains(state))) || states.len() > 1 {
            kept.insert(name.clone());
        }
    }
    // `let a, b = f()`: one of them kept keeps the other, so that the
    // statement sets two fields and declares nothing.
    loop {
        let mut more = Vec::new();
        for statements in &steps.states {
            let mut copy = statements.clone();
            crate::ast::visit(&mut copy, &mut |node| {
                if let crate::ast::Node::Stmt(Stmt { kind: StmtKind::Receive { declare: Some(_), places, .. }, .. }) = node {
                    let names: Vec<&String> = places.iter().filter_map(|place| place.declared()).collect();
                    if names.iter().any(|name| kept.contains(*name)) {
                        more.extend(names.iter().filter(|name| !kept.contains(**name)).map(|name| name.to_string()));
                    }
                }
            });
        }
        if more.is_empty() {
            break;
        }
        kept.extend(more);
    }

    // What cannot be kept is refused here, at the line that declares it.
    let mut fields: Vec<(String, Type, Expr)> = Vec::new();
    for (name, ty) in &task.params {
        fields.push((name.clone(), ty.clone(), Expr { kind: ExprKind::Name(name.clone()), span }));
    }
    let counters: Vec<String> = steps.counters.iter().map(|(name, _, _)| name.clone()).collect();
    let mut locals: Vec<&String> = kept.iter().filter(|name| !params.contains(name) && !counters.contains(name)).collect();
    locals.sort();
    for name in locals {
        let at = declared.get(name).map_or(span, |(_, at)| *at);
        let shown = original(name, &renamed);
        if let Some(at) = inside.get(name) {
            return Err(Error::new(
                format!(
                    "`{shown}` is kept by the task across a `wait`, so a function written inside the task function \
                     cannot use it. Copy it into a `let` on the line before the function, and use that"
                ),
                *at,
            ));
        }
        match vars.get(name).map(Vec::as_slice) {
            Some([Keep::Kept { ty, start }]) => fields.push((name.clone(), ty.clone(), start.clone())),
            Some([Keep::Cannot { shown: ty, or_none }]) => {
                let instead = match !or_none {
                    true => format!("Make `{shown}` a parameter of `{}`, or a `let` at the top of the file", task.function.name),
                    false => format!(
                        "Make `{shown}` a parameter of `{}`, or declare it `var {shown}: {ty} or none = none`, and \
                         test it with `is not none` after each `wait` before using it",
                        task.function.name
                    ),
                };
                return Err(Error::new(
                    format!(
                        "`{shown}` is kept by the task across a `wait`, and a task holds its variables from the call on, \
                         before this line has run: {} has no value to stand there until then. {instead}",
                        a_type(ty)
                    ),
                    at,
                ))
            }
            Some([Keep::Owned(ty)]) => {
                return Err(Error::new(
                    format!(
                        "`{shown}` is kept by the task across a `wait`, and with no collector a task cannot keep {}: \
                         the loop of `tasks` holds the task, and only an owner may give what it owns a new value. \
                         Keep it in a `let` at the top of the file, or keep numbers and texts across \
                         the `wait`",
                        a_type(ty)
                    ),
                    at,
                ))
            }
            Some([_, _, ..]) => {
                return Err(Error::new(
                    format!(
                        "`{shown}` is declared more than once in this task function at one place, and is kept \
                         across a `wait`. Give the second another name"
                    ),
                    at,
                ))
            }
            _ => return Err(Error::new(format!("the type of `{shown}` is not known here. Write it, as in `let {shown}: int = ...`"), at)),
        }
    }
    // The counters were given names no word of the function has, so
    // they meet no kept variable.
    fields.extend(std::mem::take(&mut steps.counters));
    let mut names: HashSet<String> = fields.iter().map(|(name, _, _)| name.clone()).collect();
    let at = fresh("at", &names);
    names.insert(at.clone());
    let step = fresh("step", &names);

    // A kept variable that may be `none` is read, in each state, from a
    // variable of its own name that the state starts with, and each line
    // that sets it sets its field too: so a test of it holds in the step
    // as it holds in the lines as written (71.9). Every other kept
    // variable is read and set as a field.
    let optional: HashSet<String> =
        fields.iter().filter(|(_, ty, _)| matches!(ty, Type::Optional(_))).map(|(name, _, _)| name.clone()).collect();
    let fields_of = |name: &str| !optional.contains(name);

    // The states, with every kept variable read and set as a field.
    let end = steps.states.len();
    let mut states = std::mem::take(&mut steps.states);
    for statements in &mut states {
        keep(statements, &kept, &optional);
        let mut named: Vec<String> = Vec::new();
        look(&mut statements.clone(), &mut |seen| {
            if let Seen::Declared(name, _) | Seen::Used(name) = seen {
                if optional.contains(&name) && !named.contains(&name) {
                    named.push(name);
                }
            }
        });
        crate::ast::visit_with_patterns(statements, &mut |node| match node {
            crate::ast::Node::Stmt(statement) => {
                let span = statement.span;
                match &mut statement.kind {
                    // A `const` of the function's own is a field set
                    // where it is written, as a `let` is (117.8).
                    StmtKind::Let { name, value, .. } | StmtKind::Const { name, value, .. } if kept.contains(name.as_str()) => {
                        let target = if fields_of(name) { field(name, span) } else { self::name(name, span) };
                        let value = std::mem::replace(value, Expr { kind: ExprKind::None, span });
                        statement.kind = StmtKind::Assign { target, op: None, value };
                    }
                    StmtKind::Receive { declare: declare @ Some(_), places, .. }
                        if places.iter().any(|place| place.declared().is_some_and(|name| kept.contains(name))) =>
                    {
                        *declare = None;
                        for place in places.iter_mut() {
                            if let crate::ast::Place::Name { name, .. } = place {
                                let target = if fields_of(name) { field(name, span) } else { self::name(name, span) };
                                *place = crate::ast::Place::Target(target);
                            }
                        }
                    }
                    _ => {}
                }
            }
            crate::ast::Node::Expr(expr) => match &expr.kind {
                ExprKind::Name(name) if kept.contains(name.as_str()) && fields_of(name) => *expr = field(name, expr.span),
                ExprKind::Name(name) if name == AT => *expr = field(&at, expr.span),
                ExprKind::Name(name) if name == END_NAME => expr.kind = ExprKind::Int(end as u64),
                ExprKind::Name(name) if name.starts_with(GIVEN) => expr.kind = ExprKind::Name(name[GIVEN.len()..].to_string()),
                _ => {}
            },
            crate::ast::Node::Block(_) => {}
        });
        through(statements, &optional);
        named.sort();
        let starts: Vec<Stmt> = named
            .iter()
            .map(|name| Stmt { kind: StmtKind::Let { mutable: true, name: name.clone(), ty: None, value: field(name, span) }, span })
            .collect();
        statements.splice(0..0, starts);
    }

    // `if self.at == 0 { ... } else if self.at == 1 { ... } else { return tasks.over() }`
    let mut chain: Block = vec![give(call("tasks.over", Vec::new(), span), span)];
    for (number, statements) in states.into_iter().enumerate().rev() {
        let condition = compare(field(&at, span), BinaryOp::Eq, int(number as u64, span), span);
        chain = vec![Stmt { kind: StmtKind::If { condition, then_block: statements, else_block: Some(chain) }, span }];
    }
    let body = vec![
        Stmt { kind: StmtKind::While { condition: Expr { kind: ExprKind::Bool(true), span }, body: chain }, span },
        give(call("tasks.over", Vec::new(), span), span),
    ];
    // The loop of `tasks` counts in whole microseconds (decision 73).
    let ms = named("int", span);
    let method = Function {
        span,
        name: step.clone(),
        type_params: Vec::new(),
        params: vec![
            Param { name: "self".to_string(), ty: None, default: None, at: At::default() },
            Param { name: now.clone(), ty: Some(ms.clone()), default: None, at: At::default() },
            Param { name: going.clone(), ty: Some(named("bool", span)), default: None, at: At::default() },
        ],
        return_type: Some(ms.clone()),
        raises: Vec::new(),
        body,
        at: At::default(),
        task: false,
    };
    let class_name = format!("{}..task", function.name);
    let mut class_fields: Vec<Field> =
        fields.iter().map(|(name, ty, _)| Field { name: name.clone(), ty: Some(ty.clone()), default: None, at: At::default(), width: None }).collect();
    class_fields.push(Field { name: at.clone(), ty: Some(named("int", span)), default: None, at: At::default(), width: None });
    let class = Class {
        name: class_name.clone(),
        type_params: Vec::new(),
        owned: false,
        fields: class_fields,
        methods: vec![Arc::new(method)],
        private: Vec::new(),
        is: Vec::new(),
        interface: false,
        packed: None,
    };

    // `function blink(period: ms) -> tasks.Task { let made = blink..task(period, 0, 0)
    //  return tasks.steps(function(now: int, going: bool) -> int { return made.step(now, going) }) }`
    let mut wrapper_names: HashSet<String> = params.iter().map(|name| name.to_string()).collect();
    wrapper_names.insert("now".to_string());
    wrapper_names.insert("going".to_string());
    let made = fresh("made", &wrapper_names);
    let mut args: Vec<Expr> = fields.into_iter().map(|(_, _, start)| start).collect();
    args.push(int(0, span));
    let object = call(&class_name, args, span);
    let stepping = Function {
        span,
        name: String::new(),
        type_params: Vec::new(),
        params: vec![
            Param { name: "now".to_string(), ty: Some(ms.clone()), default: None, at: At::default() },
            Param { name: "going".to_string(), ty: Some(named("bool", span)), default: None, at: At::default() },
        ],
        return_type: Some(ms.clone()),
        raises: Vec::new(),
        body: vec![give(
            Expr {
                kind: ExprKind::Call {
                    callee: Box::new(Expr {
                        kind: ExprKind::Field { object: Box::new(name(&made, span)), name: step, at: span },
                        span,
                    }),
                    args: vec![arg(name("now", span)), arg(name("going", span))],
                },
                span,
            },
            span,
        )],
        // Only the loop of `tasks` calls it, as it would a function
        // given to `tasks.every`: so it is held to the rules of such a
        // function, not to those of one a person wrote here.
        at: At::compilers_own(),
        task: false,
    };
    let wrapper = Function {
        span,
        name: function.name.clone(),
        type_params: Vec::new(),
        params: function.params.clone(),
        return_type: Some(named("tasks.Task", span)),
        raises: Vec::new(),
        body: vec![
            Stmt { kind: StmtKind::Let { mutable: false, name: made, ty: None, value: object }, span },
            give(call("tasks.steps", vec![Expr { kind: ExprKind::Function(Arc::new(stepping)), span }], span), span),
        ],
        at: function.at,
        task: false,
    };
    Ok(vec![
        Stmt { kind: StmtKind::Class(class), span },
        Stmt { kind: StmtKind::Function(Arc::new(wrapper)), span },
    ])
}

/// Does `statement` hold a `wait` of its own function: in it, or in a
/// block inside it, but not in a function written inside it?
pub fn holds_wait(statement: &Stmt) -> bool {
    match &statement.kind {
        StmtKind::Wait { .. } => true,
        StmtKind::If { then_block, else_block, .. } => {
            then_block.iter().any(holds_wait) || else_block.iter().flatten().any(holds_wait)
        }
        StmtKind::While { body, .. } | StmtKind::For { body, .. } | StmtKind::Unsafe(body) => body.iter().any(holds_wait),
        StmtKind::Scoped { body, .. } => body.iter().any(holds_wait),
        StmtKind::Match { arms, .. } => arms.iter().any(|arm| arm.body.iter().any(holds_wait)),
        StmtKind::Try { body, handlers } => {
            body.iter().any(holds_wait) || handlers.iter().any(|handler| handler.body.iter().any(holds_wait))
        }
        _ => false,
    }
}

/// The number of the state after the last, which ends the task.
const END: usize = usize::MAX;
/// Stand-ins, in the states as they are made, for what is only known
/// once all of them are: the field `at`, the number of the end, and a
/// name a kept variable is set from that must not itself become the
/// field. No program can spell them.
const AT: &str = "\u{0}at";
const END_NAME: &str = "\u{0}end";
const GIVEN: &str = "\u{0}given:";
/// `case Blink(pins) { ... }` with a `wait` in it: the name it binds is
/// set into its field, if it is kept, before the state that follows.
const BINDS: &str = "\u{0}binds:";

struct Loop {
    /// Where `continue` goes: the head of a `while`, or the state that
    /// counts on in a `for`.
    next: usize,
    /// Where `break` goes.
    after: usize,
}

struct Steps {
    states: Vec<Block>,
    loops: Vec<Loop>,
    going: String,
    /// The counters of a `for`, kept whatever they are used for.
    forced: HashSet<String>,
    /// Fields of the compiler's own: where a `for` stops.
    counters: Vec<(String, Type, Expr)>,
    taken: HashSet<String>,
    /// The variables a step of their own would lose something of: those
    /// that may be `none`, and those the task cannot keep (86.1).
    lost: HashSet<String>,
}

impl Steps {
    fn state(&mut self) -> usize {
        self.states.push(Vec::new());
        self.states.len() - 1
    }

    /// `self.at = state`
    fn set(&self, state: usize, span: Span) -> Stmt {
        let value = match state {
            END => name(END_NAME, span),
            _ => int(state as u64, span),
        };
        Stmt { kind: StmtKind::Assign { target: name(AT, span), op: None, value }, span }
    }

    /// Puts `statements` into states, starting in `state`. Gives the
    /// state the last of them leaves off in, or `None` when they end in
    /// a `return`, a `break` or a `continue`.
    fn seq(&mut self, mut state: usize, statements: &[Stmt]) -> Result<Option<usize>, Error> {
        for statement in statements {
            let span = statement.span;
            if !holds_wait(statement) {
                let plain = self.plain(statement.clone(), 0);
                let ends = matches!(statement.kind, StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue);
                self.states[state].extend(plain);
                if ends {
                    return Ok(None);
                }
                continue;
            }
            match &statement.kind {
                StmtKind::Wait { until: false, .. } | StmtKind::If { .. } | StmtKind::Match { .. } => {
                    let mut written = Vec::new();
                    let next = self.split(statement, &mut written)?;
                    self.states[state].extend(written);
                    state = next;
                }
                // The condition is worked out in `Steps.due`, with
                // `going` false; when it holds the step goes on without
                // working it out again (71.6).
                StmtKind::Wait { until: true, value } => {
                    let next = self.state();
                    let set = self.set(next, span);
                    self.states[state].push(set);
                    self.states[state].push(give(call("tasks.asks", Vec::new(), span), span));
                    let holds = Stmt {
                        kind: StmtKind::If {
                            condition: value.clone(),
                            then_block: vec![give(call("tasks.holds", Vec::new(), span), span)],
                            else_block: None,
                        },
                        span,
                    };
                    let asking = Stmt {
                        kind: StmtKind::If {
                            condition: Expr {
                                kind: ExprKind::Unary { op: UnaryOp::Not, operand: Box::new(name(&self.going, span)) },
                                span,
                            },
                            then_block: vec![holds, give(call("tasks.asks", Vec::new(), span), span)],
                            else_block: None,
                        },
                        span,
                    };
                    self.states[next].push(asking);
                    state = next;
                }
                StmtKind::While { condition, body } => {
                    let head = self.state();
                    let after = self.state();
                    let set = self.set(head, span);
                    self.states[state].push(set);
                    self.loops.push(Loop { next: head, after });
                    let inside = self.branch(body, head, span);
                    self.loops.pop();
                    let test = Stmt {
                        kind: StmtKind::If { condition: condition.clone(), then_block: inside?, else_block: Some(vec![self.set(after, span)]) },
                        span,
                    };
                    self.states[head].push(test);
                    state = after;
                }
                // `for i in range(a, b)`: `i` and where it stops are
                // fields; `range` with a step is refused by the checker.
                StmtKind::For { variable, second: None, iterable, body } => {
                    let ExprKind::Call { args, .. } = &iterable.kind else {
                        return Err(Error::new("a `for` with a `wait` in it goes over `range(...)`", span));
                    };
                    let (start, stop) = match args.as_slice() {
                        [stop] => (int(0, span), stop.value.clone()),
                        [start, stop] => (start.value.clone(), stop.value.clone()),
                        _ => return Err(Error::new("a `for` with a `wait` in it goes over `range(stop)` or `range(start, stop)`", span)),
                    };
                    self.forced.insert(variable.clone());
                    let stop_name = fresh(&format!("{variable}_stop"), &self.taken);
                    self.taken.insert(stop_name.clone());
                    self.counters.push((stop_name.clone(), named("int", span), int(0, span)));
                    self.forced.insert(stop_name.clone());
                    let head = self.state();
                    let count = self.state();
                    let after = self.state();
                    let first = vec![
                        Stmt { kind: StmtKind::Assign { target: name(variable, span), op: None, value: start }, span },
                        Stmt { kind: StmtKind::Assign { target: name(&stop_name, span), op: None, value: stop }, span },
                        self.set(head, span),
                    ];
                    self.states[state].extend(first);
                    self.loops.push(Loop { next: count, after });
                    let inside = self.branch(body, count, span);
                    self.loops.pop();
                    let test = Stmt {
                        kind: StmtKind::If {
                            condition: compare(name(variable, span), BinaryOp::Lt, name(&stop_name, span), span),
                            then_block: inside?,
                            else_block: Some(vec![self.set(after, span)]),
                        },
                        span,
                    };
                    self.states[head].push(test);
                    let on = vec![
                        Stmt { kind: StmtKind::Assign { target: name(variable, span), op: Some(BinaryOp::Add), value: int(1, span) }, span },
                        self.set(head, span),
                    ];
                    self.states[count].extend(on);
                    state = after;
                }
                // The checker refuses a `wait` inside `try` and `unsafe`.
                _ => return Err(Error::new("a `wait` cannot stand here", span)),
            }
        }
        Ok(Some(state))
    }

    /// A plain `wait`, an `if` or a `match` that holds a `wait`, written
    /// into `out` where the lines before it are: the time of the `wait`,
    /// the condition of the `if`, the subject of the `match` and each
    /// branch's lines up to its first `wait` are worked out there, so a
    /// test for `none` that holds for those lines holds for them too
    /// (decision 86.1). Gives the state that what follows begins in.
    fn split(&mut self, statement: &Stmt, out: &mut Block) -> Result<usize, Error> {
        let span = statement.span;
        let after = self.state();
        match &statement.kind {
            StmtKind::Wait { until: false, value } => {
                out.push(self.set(after, span));
                // Any time is waited in `ms` (decision 75.5): `.ms` of a
                // time in `ms` is the time itself.
                let in_ms = Expr {
                    kind: ExprKind::Field { object: Box::new(value.clone()), name: "ms".to_string(), at: value.span },
                    span: value.span,
                };
                out.push(give(call("tasks.waited", vec![in_ms], value.span), span));
            }
            StmtKind::If { condition, then_block, else_block } => {
                let then_block = self.branch(then_block, after, span)?;
                let else_block = self.branch(else_block.as_deref().unwrap_or(&[]), after, span)?;
                out.push(Stmt { kind: StmtKind::If { condition: condition.clone(), then_block, else_block: Some(else_block) }, span });
            }
            StmtKind::Match { subject, arms } => {
                let mut made = Vec::new();
                for arm in arms {
                    let mut body: Block = Vec::new();
                    let mut bound = Vec::new();
                    binds(&arm.pattern, &mut bound);
                    for binding in bound {
                        body.push(Stmt { kind: StmtKind::Expr(name(&format!("{BINDS}{binding}"), span)), span });
                    }
                    body.extend(self.branch(&arm.body, after, span)?);
                    made.push(Arm { pattern: arm.pattern.clone(), guard: arm.guard.clone(), body });
                }
                out.push(Stmt { kind: StmtKind::Match { subject: subject.clone(), arms: made }, span });
            }
            _ => unreachable!("only a plain `wait`, an `if` and a `match` are split"),
        }
        Ok(after)
    }

    /// What a branch (of an `if`, a loop's body, an arm) holds where its
    /// test is: its lines up to its first `wait`, as written, so that
    /// what the test found holds there, and then the state the rest
    /// begins in. The rest goes on to `after`. A plain `wait`, an `if`
    /// or a `match` that is that first `wait` is split where it is, as
    /// at the top of the function (86.1); a loop, whose head is worked
    /// out again after a `wait`, and `wait until` begin the next state.
    fn branch(&mut self, block: &[Stmt], after: usize, span: Span) -> Result<Block, Error> {
        let first = block.iter().position(holds_wait).unwrap_or(block.len());
        let mut out = Vec::new();
        for statement in &block[..first] {
            out.extend(self.plain(statement.clone(), 0));
            if matches!(statement.kind, StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue) {
                return Ok(out);
            }
        }
        if first == block.len() {
            out.push(self.set(after, span));
            return Ok(out);
        }
        if self.reads_here(&block[first]) {
            let next = self.split(&block[first], &mut out)?;
            if let Some(last) = self.seq(next, &block[first + 1..])? {
                let set = self.set(after, span);
                self.states[last].push(set);
            }
            return Ok(out);
        }
        let rest = self.state();
        out.push(self.set(rest, span));
        if let Some(last) = self.seq(rest, &block[first..])? {
            let set = self.set(after, span);
            self.states[last].push(set);
        }
        Ok(out)
    }

    /// Is `statement` a plain `wait`, an `if` or a `match` whose lines
    /// before its `wait` read a variable of the lines above it that a
    /// step of its own would lose: one that may be `none` read other than
    /// to test it, whose test holds only where it was made, or one the
    /// task cannot keep (86.1)?
    /// Only then is it split where it is: any other begins a step of its
    /// own as before, so a program that built before is built the same.
    fn reads_here(&self, statement: &Stmt) -> bool {
        if !matches!(statement.kind, StmtKind::Wait { until: false, .. } | StmtKind::If { .. } | StmtKind::Match { .. }) {
            return false;
        }
        let mut parts = Vec::new();
        let mut bound = Vec::new();
        before_wait(statement, &mut parts, &mut bound);
        // A test of a variable for `none` reads it whatever was found
        // before: what it needs is what a use of it as tested needs.
        crate::ast::visit(&mut parts, &mut |node| {
            if let crate::ast::Node::Expr(expr) = node {
                if let ExprKind::Binary { op: BinaryOp::Is | BinaryOp::IsNot, left, right } = &expr.kind {
                    if matches!(left.kind, ExprKind::Name(_)) && matches!(right.kind, ExprKind::None) {
                        expr.kind = ExprKind::Bool(true);
                    }
                }
            }
        });
        let mut declared: HashSet<String> = bound.into_iter().collect();
        let mut used = Vec::new();
        look(&mut parts, &mut |seen| match seen {
            Seen::Declared(name, _) => drop(declared.insert(name)),
            Seen::Used(name) | Seen::Inside(name, _) => used.push(name),
        });
        used.iter().any(|name| self.lost.contains(name) && !declared.contains(name))
    }

    /// A statement with no `wait` in it, as it was written, but for
    /// what leaves a loop that is cut into states, or the function:
    /// those set where the task goes on.
    fn plain(&self, statement: Stmt, loops: usize) -> Vec<Stmt> {
        let span = statement.span;
        let block = |steps: &Steps, block: Block, loops: usize| -> Block {
            block.into_iter().flat_map(|statement| steps.plain(statement, loops)).collect()
        };
        let kind = match statement.kind {
            StmtKind::Break if loops == 0 => {
                let after = self.loops.last().map_or(END, |found| found.after);
                return vec![self.set(after, span), Stmt { kind: StmtKind::Continue, span }];
            }
            StmtKind::Continue if loops == 0 => {
                let next = self.loops.last().map_or(END, |found| found.next);
                return vec![self.set(next, span), Stmt { kind: StmtKind::Continue, span }];
            }
            StmtKind::Return(None) => {
                return vec![self.set(END, span), give(call("tasks.over", Vec::new(), span), span)];
            }
            StmtKind::If { condition, then_block, else_block } => StmtKind::If {
                condition,
                then_block: block(self, then_block, loops),
                else_block: else_block.map(|other| block(self, other, loops)),
            },
            StmtKind::While { condition, body } => StmtKind::While { condition, body: block(self, body, loops + 1) },
            StmtKind::For { variable, second, iterable, body } => {
                StmtKind::For { variable, second, iterable, body: block(self, body, loops + 1) }
            }
            StmtKind::Match { subject, arms } => StmtKind::Match {
                subject,
                arms: arms.into_iter().map(|arm| Arm { pattern: arm.pattern, guard: arm.guard, body: block(self, arm.body, loops) }).collect(),
            },
            StmtKind::Try { body, handlers } => StmtKind::Try {
                body: block(self, body, loops),
                handlers: handlers
                    .into_iter()
                    .map(|mut handler| {
                        handler.body = block(self, handler.body, loops);
                        handler
                    })
                    .collect(),
            },
            StmtKind::Unsafe(body) => StmtKind::Unsafe(block(self, body, loops)),
            other => other,
        };
        vec![Stmt { kind, span }]
    }
}

/// The markers a `case` with a `wait` in it leaves for each name it
/// binds: the field set from the name where the name is kept, nothing
/// where it is not. A `match` split inside a branch (86.1) stands in
/// the branch's `if` or arm, so they are looked into too.
fn keep(statements: &mut Block, kept: &HashSet<String>, optional: &HashSet<String>) {
    for statement in statements.iter_mut() {
        let span = statement.span;
        if let StmtKind::If { then_block, else_block, .. } = &mut statement.kind {
            keep(then_block, kept, optional);
            if let Some(other) = else_block {
                keep(other, kept, optional);
            }
            continue;
        }
        let StmtKind::Match { arms, .. } = &mut statement.kind else { continue };
        for arm in arms.iter_mut() {
            keep(&mut arm.body, kept, optional);
            // A test after the pattern (122) runs before the case sets the
            // fields of the names it binds: it reads the names the
            // pattern gave.
            if let Some(guard) = &mut arm.guard {
                let mut bound = Vec::new();
                binds(&arm.pattern, &mut bound);
                bound.retain(|binding| kept.contains(binding));
                if !bound.is_empty() {
                    let mut block = vec![Stmt { kind: StmtKind::Expr(guard.clone()), span }];
                    crate::ast::visit_with_patterns(&mut block, &mut |node| {
                        if let crate::ast::Node::Expr(Expr { kind: ExprKind::Name(name), .. }) = node {
                            if bound.contains(name) {
                                *name = format!("{GIVEN}{name}");
                            }
                        }
                    });
                    if let Some(Stmt { kind: StmtKind::Expr(given), .. }) = block.pop() {
                        *guard = given;
                    }
                }
            }
        }
        for arm in arms {
            arm.body = std::mem::take(&mut arm.body)
                .into_iter()
                .filter_map(|statement| match &statement.kind {
                    StmtKind::Expr(Expr { kind: ExprKind::Name(marker), .. }) if marker.starts_with(BINDS) => {
                        let binding = &marker[BINDS.len()..];
                        kept.contains(binding).then(|| Stmt {
                            kind: StmtKind::Assign {
                                // A variable read from its own name in the
                                // state is set in its field here: the name
                                // is the arm's.
                                target: if optional.contains(binding) { field(binding, span) } else { name(binding, span) },
                                op: None,
                                value: name(&format!("{GIVEN}{binding}"), span),
                            },
                            span,
                        })
                    }
                    _ => Some(statement),
                })
                .collect();
        }
    }
}

/// After each line that sets a kept variable that may be `none`, its
/// field is set from it: `self.x = x`.
fn through(statements: &mut Block, optional: &HashSet<String>) {
    let mut out = Vec::with_capacity(statements.len());
    for mut statement in std::mem::take(statements) {
        let span = statement.span;
        let mut set: Vec<String> = Vec::new();
        match &mut statement.kind {
            StmtKind::Assign { target, .. } => set.extend(root(target)),
            StmtKind::Receive { places, .. } => {
                for place in places.iter() {
                    if let crate::ast::Place::Target(target) = place {
                        set.extend(root(target));
                    }
                }
            }
            StmtKind::If { then_block, else_block, .. } => {
                through(then_block, optional);
                if let Some(other) = else_block {
                    through(other, optional);
                }
            }
            StmtKind::While { body, .. } | StmtKind::For { body, .. } | StmtKind::Unsafe(body) => through(body, optional),
            StmtKind::Scoped { body, .. } => through(body, optional),
            StmtKind::Match { arms, .. } => arms.iter_mut().for_each(|arm| through(&mut arm.body, optional)),
            StmtKind::Try { body, handlers } => {
                through(body, optional);
                handlers.iter_mut().for_each(|handler| through(&mut handler.body, optional));
            }
            _ => {}
        }
        out.push(statement);
        for name in set.into_iter().filter(|name| optional.contains(name)) {
            out.push(Stmt { kind: StmtKind::Assign { target: field(&name, span), op: None, value: self::name(&name, span) }, span });
        }
    }
    *statements = out;
}

/// The variable a place is part of: `x` of `x`, `x[i]` and `x.f`.
fn root(target: &Expr) -> Option<String> {
    match &target.kind {
        ExprKind::Name(name) => Some(name.clone()),
        ExprKind::Index { object, .. } | ExprKind::Field { object, .. } => root(object),
        _ => None,
    }
}

/// What a plain `wait`, an `if` or a `match` works out before its first
/// `wait`, into `parts`: the time of the `wait`, a condition, a subject,
/// and each branch's lines up to its first `wait` and what that works
/// out in turn. The names its cases bind go into `bound`.
fn before_wait(statement: &Stmt, parts: &mut Block, bound: &mut Vec<String>) {
    let span = statement.span;
    let branch = |block: &[Stmt], parts: &mut Block, bound: &mut Vec<String>| {
        let first = block.iter().position(holds_wait).unwrap_or(block.len());
        parts.extend(block[..first].iter().cloned());
        if let Some(statement) = block.get(first) {
            before_wait(statement, parts, bound);
        }
    };
    match &statement.kind {
        StmtKind::Wait { until: false, value } => parts.push(Stmt { kind: StmtKind::Expr(value.clone()), span }),
        StmtKind::If { condition, then_block, else_block } => {
            parts.push(Stmt { kind: StmtKind::Expr(condition.clone()), span });
            branch(then_block, parts, bound);
            branch(else_block.as_deref().unwrap_or(&[]), parts, bound);
        }
        StmtKind::Match { subject, arms } => {
            parts.push(Stmt { kind: StmtKind::Expr(subject.clone()), span });
            for arm in arms {
                binds(&arm.pattern, bound);
                if let Some(guard) = &arm.guard {
                    parts.push(Stmt { kind: StmtKind::Expr(guard.clone()), span });
                }
                branch(&arm.body, parts, bound);
            }
        }
        _ => {}
    }
}

/// The names a pattern binds: `case Blink(pins)` binds `pins`. A bare
/// name may be a case (`case Idle`); it is listed too, and a case is
/// never a variable that is kept.
fn binds(pattern: &Pattern, out: &mut Vec<String>) {
    match pattern {
        Pattern::Name(name, _) => out.push(name.clone()),
        Pattern::Variant { fields, .. } | Pattern::Several(fields) => fields.iter().for_each(|field| binds(field, out)),
        Pattern::Wildcard(_) | Pattern::Literal(_) | Pattern::Range { .. } => {}
    }
}

enum Seen {
    /// A name declared in the function's own lines, and where.
    Declared(String, Span),
    /// A name read or set in the function's own lines.
    Used(String),
    /// A name used or declared in a function written inside it.
    Inside(String, Span),
}

/// Shows `seen` every name the statements declare and use. A function
/// written inside them is looked into apart: what it names is `Inside`.
fn look(statements: &mut Block, seen: &mut dyn FnMut(Seen)) {
    crate::ast::visit_with_patterns(statements, &mut |node| match node {
        crate::ast::Node::Stmt(statement) => {
            let span = statement.span;
            match &mut statement.kind {
                StmtKind::Let { name, .. } | StmtKind::Const { name, .. } => seen(Seen::Declared(name.clone(), span)),
                StmtKind::Receive { places, .. } => {
                    for place in places.iter() {
                        if let Some(name) = place.declared() {
                            seen(Seen::Declared(name.clone(), span));
                        }
                    }
                }
                StmtKind::For { variable, second, .. } => {
                    seen(Seen::Declared(variable.clone(), span));
                    if let Some(second) = second {
                        seen(Seen::Declared(second.clone(), span));
                    }
                }
                StmtKind::Try { handlers, .. } => {
                    for handler in handlers.iter() {
                        if let Some(binding) = &handler.binding {
                            seen(Seen::Declared(binding.clone(), span));
                        }
                    }
                }
                StmtKind::Match { arms, .. } => {
                    for arm in arms.iter() {
                        let mut bound = Vec::new();
                        binds(&arm.pattern, &mut bound);
                        bound.into_iter().for_each(|name| seen(Seen::Declared(name, span)));
                    }
                }
                StmtKind::Function(function) => {
                    seen(Seen::Declared(function.name.clone(), span));
                    inside(&function.body, &function.params, span, seen);
                    statement.kind = StmtKind::Break;
                }
                StmtKind::Class(class) => {
                    seen(Seen::Declared(class.name.clone(), span));
                    statement.kind = StmtKind::Break;
                }
                StmtKind::Enum(decl) => {
                    seen(Seen::Declared(decl.name.clone(), span));
                    statement.kind = StmtKind::Break;
                }
                _ => {}
            }
        }
        crate::ast::Node::Expr(expr) => match &expr.kind {
            ExprKind::Name(name) => seen(Seen::Used(name.clone())),
            ExprKind::ListComp { variable, .. } => seen(Seen::Declared(variable.clone(), expr.span)),
            // The names the cases of a value chosen by `match` give (111).
            ExprKind::Match { arms, .. } => {
                for arm in arms.iter() {
                    let mut bound = Vec::new();
                    binds(&arm.pattern, &mut bound);
                    bound.into_iter().for_each(|name| seen(Seen::Declared(name, expr.span)));
                }
            }
            ExprKind::Function(function) => {
                let function = function.clone();
                inside(&function.body, &function.params, expr.span, seen);
                expr.kind = ExprKind::None;
            }
            _ => {}
        },
        crate::ast::Node::Block(_) => {}
    });
}

/// What a function written inside a task function names.
fn inside(body: &Block, params: &[Param], span: Span, seen: &mut dyn FnMut(Seen)) {
    for param in params {
        seen(Seen::Inside(param.name.clone(), span));
    }
    let mut copy = body.clone();
    look(&mut copy, &mut |found| match found {
        Seen::Declared(name, _) | Seen::Used(name) => seen(Seen::Inside(name, span)),
        Seen::Inside(name, at) => seen(Seen::Inside(name, at)),
    });
}

/// Every word the function's text holds that could be a name, so that
/// the compiler's own names are none of them.
fn identifiers(function: &Function) -> HashSet<String> {
    let text = format!("{function:?}");
    let mut out = HashSet::new();
    for piece in text.split('"').skip(1).step_by(2) {
        if piece.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') && piece.chars().all(|c| c.is_alphanumeric() || c == '_') {
            out.insert(piece.to_string());
        }
    }
    out
}

/// `base`, or `base_2`, `base_3`, ...: the first that is not taken.
fn fresh(base: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base}_{n}")).find(|name| !taken.contains(name)).expect("a name is free")
}

/// The name a variable was written with, before it was given one of its
/// own (71.10).
fn original(name: &str, renamed: &HashMap<((usize, usize), String), String>) -> String {
    renamed.iter().find(|(_, new)| *new == name).map_or(name.to_string(), |((_, written), _)| written.clone())
}

/// Each declaration after the first of a name, and each use that means
/// it, given the declaration's name of its own.
fn rename(body: &mut Block, renamed: &HashMap<((usize, usize), String), String>, means: &HashMap<((usize, usize), String), (usize, usize)>) {
    let new = |at: Span, name: &str| renamed.get(&((at.line, at.col), name.to_string())).cloned();
    crate::ast::visit_with_patterns(body, &mut |node| match node {
        crate::ast::Node::Stmt(statement) => {
            let span = statement.span;
            match &mut statement.kind {
                StmtKind::Let { name, .. } | StmtKind::Const { name, .. } => {
                    if let Some(given) = new(span, name) {
                        *name = given;
                    }
                }
                StmtKind::Receive { places, .. } => {
                    for place in places.iter_mut() {
                        if let crate::ast::Place::Name { name, .. } = place {
                            if let Some(given) = new(span, name) {
                                *name = given;
                            }
                        }
                    }
                }
                StmtKind::For { variable, second, .. } => {
                    if let Some(given) = new(span, variable) {
                        *variable = given;
                    }
                    if let Some(second) = second {
                        if let Some(given) = new(span, second) {
                            *second = given;
                        }
                    }
                }
                StmtKind::Match { arms, .. } => {
                    fn pattern(written: &mut Pattern, span: Span, new: &dyn Fn(Span, &str) -> Option<String>) {
                        match written {
                            Pattern::Name(name, at) => {
                                if let Some(given) = new(at.span().unwrap_or(span), name) {
                                    *name = given;
                                }
                            }
                            Pattern::Variant { fields, .. } | Pattern::Several(fields) => {
                                fields.iter_mut().for_each(|field| pattern(field, span, new))
                            }
                            Pattern::Wildcard(_) | Pattern::Literal(_) | Pattern::Range { .. } => {}
                        }
                    }
                    arms.iter_mut().for_each(|arm| pattern(&mut arm.pattern, span, &new));
                }
                StmtKind::Try { handlers, .. } => {
                    for handler in handlers.iter_mut() {
                        let at = handler.at.span().unwrap_or(span);
                        if let Some(binding) = &mut handler.binding {
                            if let Some(given) = new(at, binding) {
                                *binding = given;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        crate::ast::Node::Expr(expr) => {
            let span = expr.span;
            match &mut expr.kind {
                ExprKind::Name(name) => {
                    if let Some(declared) = means.get(&((span.line, span.col), name.clone())) {
                        if let Some(given) = renamed.get(&(*declared, name.clone())) {
                            *name = given.clone();
                        }
                    }
                }
                ExprKind::ListComp { variable, .. } => {
                    if let Some(given) = new(span, variable) {
                        *variable = given;
                    }
                }
                ExprKind::Match { arms, .. } => {
                    fn pattern(written: &mut Pattern, span: Span, new: &dyn Fn(Span, &str) -> Option<String>) {
                        match written {
                            Pattern::Name(name, at) => {
                                if let Some(given) = new(at.span().unwrap_or(span), name) {
                                    *name = given;
                                }
                            }
                            Pattern::Variant { fields, .. } | Pattern::Several(fields) => {
                                fields.iter_mut().for_each(|field| pattern(field, span, new))
                            }
                            Pattern::Wildcard(_) | Pattern::Literal(_) | Pattern::Range { .. } => {}
                        }
                    }
                    arms.iter_mut().for_each(|arm| pattern(&mut arm.pattern, span, &new));
                }
                _ => {}
            }
        }
        crate::ast::Node::Block(_) => {}
    });
}

/// "a Point", "an Interrupt": a type, as a message names one.
fn a_type(shown: &str) -> String {
    if shown.starts_with("a ") || shown.starts_with("an ") {
        return shown.to_string();
    }
    match shown.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'E' | 'I' | 'O' | 'U') => format!("an {shown}"),
        _ => format!("a {shown}"),
    }
}

fn name(text: &str, span: Span) -> Expr {
    Expr { kind: ExprKind::Name(text.to_string()), span }
}

/// `self.name`
fn field(text: &str, span: Span) -> Expr {
    Expr { kind: ExprKind::Field { object: Box::new(name("self", span)), name: text.to_string(), at: span }, span }
}

fn int(value: u64, span: Span) -> Expr {
    Expr { kind: ExprKind::Int(value), span }
}

fn named(text: &str, _span: Span) -> Type {
    Type::Named { name: text.to_string(), args: Box::new([]), at: At::default() }
}

fn arg(value: Expr) -> Arg {
    Arg { name: None, value, at: At::default() }
}

fn call(callee: &str, args: Vec<Expr>, span: Span) -> Expr {
    Expr { kind: ExprKind::Call { callee: Box::new(name(callee, span)), args: args.into_iter().map(arg).collect() }, span }
}

fn compare(left: Expr, op: BinaryOp, right: Expr, span: Span) -> Expr {
    Expr { kind: ExprKind::Binary { op, left: Box::new(left), right: Box::new(right) }, span }
}

fn give(value: Expr, span: Span) -> Stmt {
    Stmt { kind: StmtKind::Return(Some(value)), span }
}
