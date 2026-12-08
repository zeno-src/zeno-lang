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
    /// function): how a message names it.
    Cannot(String),
    /// With no collector, a value that has one owner: a list or a dict.
    /// The task could not give it a new value, since the loop of `tasks`
    /// holds the task and only an owner may replace what it owns.
    Owned(String),
}

/// A task function, with what the checker found.
pub struct Task<'a> {
    pub function: &'a Function,
    /// Each parameter's type, for its field: the parameter's own type,
    /// with `take` taken off.
    pub params: Vec<(String, Type)>,
    /// Each name the function's own lines declare, once for each time
    /// it is declared.
    pub vars: &'a HashMap<String, Vec<Keep>>,
}

/// The statements a task function becomes: the class and the function
/// of the same name, placed where the task function was.
pub fn make(task: &Task) -> Result<Vec<Stmt>, Error> {
    let function = task.function;
    let span = function.span;
    let mut taken = identifiers(function);
    let going = fresh("going", &taken);
    taken.insert(going.clone());
    let now = fresh("now", &taken);
    taken.insert(now.clone());

    let mut steps = Steps { states: vec![Vec::new()], loops: Vec::new(), going: going.clone(), forced: HashSet::new(), counters: Vec::new(), taken };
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
        if !task.vars.contains_key(name) {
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
        if let Some(at) = inside.get(name) {
            return Err(Error::new(
                format!(
                    "`{name}` is kept by the task across a `wait`, so a function written inside the task function \
                     cannot use it. Give the function what it needs as an argument, or keep it in a `let` at the top \
                     of the file"
                ),
                *at,
            ));
        }
        match task.vars.get(name).map(Vec::as_slice) {
            Some([Keep::Kept { ty, start }]) => fields.push((name.clone(), ty.clone(), start.clone())),
            Some([Keep::Cannot(shown)]) => {
                return Err(Error::new(
                    format!(
                        "`{name}` is kept by the task across a `wait`, and a task holds its variables from the call on, \
                         before this line has run: {} has no value to stand there until then. Make `{name}` a \
                         parameter of `{}`, or declare it `{name}: {shown} or none` and check it with `is not none`",
                        a_type(shown),
                        function.name
                    ),
                    at,
                ))
            }
            Some([Keep::Owned(shown)]) => {
                return Err(Error::new(
                    format!(
                        "`{name}` is kept by the task across a `wait`, and with no collector a task cannot keep {}: \
                         the loop of `tasks` holds the task, and only an owner may give what it owns a new value \
                         (decision 71.2). Keep it in a `let` at the top of the file, or keep numbers and texts across \
                         the `wait`",
                        a_type(shown)
                    ),
                    at,
                ))
            }
            Some([_, _, ..]) => {
                return Err(Error::new(
                    format!(
                        "`{name}` is declared more than once in this task function, and is kept across a `wait`, \
                         so the task would hold two variables of one name. Give the second another name"
                    ),
                    at,
                ))
            }
            _ => return Err(Error::new(format!("the type of `{name}` is not known here. Write it, as in `let {name}: int = ...`"), at)),
        }
    }
    // The counters were given names no word of the function has, so
    // they meet no kept variable.
    fields.extend(std::mem::take(&mut steps.counters));
    let mut names: HashSet<String> = fields.iter().map(|(name, _, _)| name.clone()).collect();
    let at = fresh("at", &names);
    names.insert(at.clone());
    let step = fresh("step", &names);

    // The states, with every kept variable read and set as a field.
    let end = steps.states.len();
    let mut states = std::mem::take(&mut steps.states);
    for statements in &mut states {
        keep(statements, &kept);
        crate::ast::visit(statements, &mut |node| match node {
            crate::ast::Node::Stmt(statement) => {
                let span = statement.span;
                match &mut statement.kind {
                    StmtKind::Let { name, value, .. } if kept.contains(name.as_str()) => {
                        let target = field(name, span);
                        let value = std::mem::replace(value, Expr { kind: ExprKind::None, span });
                        statement.kind = StmtKind::Assign { target, op: None, value };
                    }
                    StmtKind::Receive { declare: declare @ Some(_), places, .. }
                        if places.iter().any(|place| place.declared().is_some_and(|name| kept.contains(name))) =>
                    {
                        *declare = None;
                        for place in places.iter_mut() {
                            if let crate::ast::Place::Name { name, .. } = place {
                                *place = crate::ast::Place::Target(field(name, span));
                            }
                        }
                    }
                    _ => {}
                }
            }
            crate::ast::Node::Expr(expr) => match &expr.kind {
                ExprKind::Name(name) if kept.contains(name.as_str()) => *expr = field(name, expr.span),
                ExprKind::Name(name) if name == AT => *expr = field(&at, expr.span),
                ExprKind::Name(name) if name == END_NAME => expr.kind = ExprKind::Int(end as u64),
                ExprKind::Name(name) if name.starts_with(GIVEN) => expr.kind = ExprKind::Name(name[GIVEN.len()..].to_string()),
                _ => {}
            },
            crate::ast::Node::Block(_) => {}
        });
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
    let ms = named("ms", span);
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
        fields.iter().map(|(name, ty, _)| Field { name: name.clone(), ty: Some(ty.clone()), default: None, at: At::default() }).collect();
    class_fields.push(Field { name: at.clone(), ty: Some(named("int", span)), default: None, at: At::default() });
    let class = Class {
        name: class_name.clone(),
        type_params: Vec::new(),
        owned: false,
        fields: class_fields,
        methods: vec![Arc::new(method)],
        private: Vec::new(),
        is: Vec::new(),
        interface: false,
    };

    // `function blink(period: ms) -> tasks.Task { let made = blink..task(period, 0, 0)
    //  return tasks.steps(function(now: ms, going: bool) -> ms { return made.step(now, going) }) }`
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
        at: At::default(),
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
                StmtKind::Wait { until: false, value } => {
                    let next = self.state();
                    let set = self.set(next, span);
                    self.states[state].push(set);
                    self.states[state].push(give(call("tasks.waited", vec![value.clone()], value.span), span));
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
                StmtKind::If { condition, then_block, else_block } => {
                    let then = self.state();
                    let otherwise = else_block.as_ref().map(|_| self.state());
                    let after = self.state();
                    let branch = Stmt {
                        kind: StmtKind::If {
                            condition: condition.clone(),
                            then_block: vec![self.set(then, span)],
                            else_block: Some(vec![self.set(otherwise.unwrap_or(after), span)]),
                        },
                        span,
                    };
                    self.states[state].push(branch);
                    if let Some(last) = self.seq(then, then_block)? {
                        let set = self.set(after, span);
                        self.states[last].push(set);
                    }
                    if let (Some(otherwise), Some(block)) = (otherwise, else_block) {
                        if let Some(last) = self.seq(otherwise, block)? {
                            let set = self.set(after, span);
                            self.states[last].push(set);
                        }
                    }
                    state = after;
                }
                StmtKind::While { condition, body } => {
                    let head = self.state();
                    let inside = self.state();
                    let after = self.state();
                    let set = self.set(head, span);
                    self.states[state].push(set);
                    let test = Stmt {
                        kind: StmtKind::If {
                            condition: condition.clone(),
                            then_block: vec![self.set(inside, span)],
                            else_block: Some(vec![self.set(after, span)]),
                        },
                        span,
                    };
                    self.states[head].push(test);
                    self.loops.push(Loop { next: head, after });
                    let last = self.seq(inside, body)?;
                    self.loops.pop();
                    if let Some(last) = last {
                        let set = self.set(head, span);
                        self.states[last].push(set);
                    }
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
                    let inside = self.state();
                    let count = self.state();
                    let after = self.state();
                    let first = vec![
                        Stmt { kind: StmtKind::Assign { target: name(variable, span), op: None, value: start }, span },
                        Stmt { kind: StmtKind::Assign { target: name(&stop_name, span), op: None, value: stop }, span },
                        self.set(head, span),
                    ];
                    self.states[state].extend(first);
                    let test = Stmt {
                        kind: StmtKind::If {
                            condition: compare(name(variable, span), BinaryOp::Lt, name(&stop_name, span), span),
                            then_block: vec![self.set(inside, span)],
                            else_block: Some(vec![self.set(after, span)]),
                        },
                        span,
                    };
                    self.states[head].push(test);
                    self.loops.push(Loop { next: count, after });
                    let last = self.seq(inside, body)?;
                    self.loops.pop();
                    if let Some(last) = last {
                        let set = self.set(count, span);
                        self.states[last].push(set);
                    }
                    let on = vec![
                        Stmt { kind: StmtKind::Assign { target: name(variable, span), op: Some(BinaryOp::Add), value: int(1, span) }, span },
                        self.set(head, span),
                    ];
                    self.states[count].extend(on);
                    state = after;
                }
                StmtKind::Match { subject, arms } => {
                    let after = self.state();
                    let mut made = Vec::new();
                    for arm in arms {
                        let inside = self.state();
                        let mut body: Block = Vec::new();
                        let mut bound = Vec::new();
                        binds(&arm.pattern, &mut bound);
                        for binding in bound {
                            body.push(Stmt { kind: StmtKind::Expr(name(&format!("{BINDS}{binding}"), span)), span });
                        }
                        body.push(self.set(inside, span));
                        made.push(Arm { pattern: arm.pattern.clone(), body });
                        if let Some(last) = self.seq(inside, &arm.body)? {
                            let set = self.set(after, span);
                            self.states[last].push(set);
                        }
                    }
                    self.states[state].push(Stmt { kind: StmtKind::Match { subject: subject.clone(), arms: made }, span });
                    state = after;
                }
                // The checker refuses a `wait` inside `try` and `unsafe`.
                _ => return Err(Error::new("a `wait` cannot stand here", span)),
            }
        }
        Ok(Some(state))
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
                arms: arms.into_iter().map(|arm| Arm { pattern: arm.pattern, body: block(self, arm.body, loops) }).collect(),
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
/// where it is not.
fn keep(statements: &mut Block, kept: &HashSet<String>) {
    for statement in statements.iter_mut() {
        let span = statement.span;
        let StmtKind::Match { arms, .. } = &mut statement.kind else { continue };
        for arm in arms {
            arm.body = std::mem::take(&mut arm.body)
                .into_iter()
                .filter_map(|statement| match &statement.kind {
                    StmtKind::Expr(Expr { kind: ExprKind::Name(marker), .. }) if marker.starts_with(BINDS) => {
                        let binding = &marker[BINDS.len()..];
                        kept.contains(binding).then(|| Stmt {
                            kind: StmtKind::Assign {
                                target: name(binding, span),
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

/// The names a pattern binds: `case Blink(pins)` binds `pins`. A bare
/// name may be a case (`case Idle`); it is listed too, and a case is
/// never a variable that is kept.
fn binds(pattern: &Pattern, out: &mut Vec<String>) {
    match pattern {
        Pattern::Name(name, _) => out.push(name.clone()),
        Pattern::Variant { fields, .. } => fields.iter().for_each(|field| binds(field, out)),
        Pattern::Wildcard | Pattern::Literal(_) => {}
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
    crate::ast::visit(statements, &mut |node| match node {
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

/// "a Point", "an Interrupt": a type, as a message names one.
fn a_type(shown: &str) -> String {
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
