//! `zeno convert program.js`: the lines of Zeno written for one piece of
//! JavaScript or TypeScript (docs/convert-js.md, decisions chapter 64).
//!
//! The writer goes through a piece once a round. What it learns on the
//! way, the types a variable, a parameter, a field or a function's value
//! takes, it keeps in `Learn`, and the next round writes with it. A value
//! whose type is not known yet is not a reason to keep the piece until
//! the rounds stop learning: then it is.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::convert::{zeno_text, Note};
use crate::convert_js::*;

/// The mark of a reason that may go away in a later round.
pub const LATER: &str = "\u{1}later: ";

pub fn later<T>(line: usize, why: impl Into<String>) -> Kept<T> {
    Err(Keep { line, why: format!("{LATER}{}", why.into()) })
}

/// A line that becomes the `# convert:` comment of its note, where it is
/// the first of its kind.
pub const NOTE_MARK: &str = "#@note ";

// ------------------------------------------------------------------ Types

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ty {
    Int,
    Float,
    /// A number whose kind is not known yet: TypeScript's `number`.
    Num,
    Bool,
    Str,
    List(Box<Ty>),
    Dict(Box<Ty>, Box<Ty>),
    /// A `Set`, written as the module `sets`'s (143.1).
    Set(Box<Ty>),
    Class(String),
    /// What `catch (e)` holds.
    Error,
    Void,
    /// A value that came from the JavaScript that is kept.
    Foreign,
    Unknown,
}

/// Two types a name is given, as one; `None` if they cannot be one.
pub fn join(a: &Ty, b: &Ty) -> Option<Ty> {
    Some(match (a, b) {
        (Ty::Unknown, other) | (other, Ty::Unknown) => other.clone(),
        (Ty::Num, other @ (Ty::Int | Ty::Float | Ty::Num)) | (other @ (Ty::Int | Ty::Float), Ty::Num) => other.clone(),
        (Ty::Int, Ty::Float) | (Ty::Float, Ty::Int) => Ty::Float,
        (Ty::List(a), Ty::List(b)) => Ty::List(Box::new(join(a, b)?)),
        (Ty::Dict(k1, v1), Ty::Dict(k2, v2)) => Ty::Dict(Box::new(join(k1, k2)?), Box::new(join(v1, v2)?)),
        (Ty::Set(a), Ty::Set(b)) => Ty::Set(Box::new(join(a, b)?)),
        (a, b) if a == b => a.clone(),
        _ => return None,
    })
}

/// A type with every number whose kind is not known made a float.
pub fn settled(ty: &Ty) -> Ty {
    match ty {
        Ty::Num => Ty::Float,
        Ty::List(item) => Ty::List(Box::new(settled(item))),
        Ty::Dict(key, value) => Ty::Dict(Box::new(settled(key)), Box::new(settled(value))),
        Ty::Set(item) => Ty::Set(Box::new(settled(item))),
        other => other.clone(),
    }
}

/// The methods of JavaScript's texts and arrays that a Zeno text or list
/// has too, with another meaning.
const SAME_NAMED: &[&str] = &["replace", "split", "slice", "join", "sort", "reverse", "pop", "find", "filter", "map", "reduce", "keys", "values", "insert", "remove", "clear", "count", "lines", "lower", "upper", "strip"];

/// Whether the code is a number written out that is not 0.
fn nonzero_literal(code: &str) -> bool {
    code.trim_start_matches('-').parse::<f64>().is_ok_and(|n| n != 0.0)
}

fn has_unknown(ty: &Ty) -> bool {
    match ty {
        Ty::Unknown => true,
        Ty::List(item) => has_unknown(item),
        Ty::Dict(key, value) => has_unknown(key) || has_unknown(value),
        Ty::Set(item) => has_unknown(item),
        _ => false,
    }
}

/// TypeScript's `number` inside an array, a `Map` or a `Set`.
fn has_num(ty: &Ty) -> bool {
    match ty {
        Ty::Num => true,
        Ty::List(item) | Ty::Set(item) => has_num(item),
        Ty::Dict(key, value) => has_num(key) || has_num(value),
        _ => false,
    }
}

/// An empty array, `Map` or `Set`, whose type the lines after it say.
fn is_empty_value(code: &str) -> bool {
    code == "[]" || code == "[:]" || code == "sets.empty()"
}

pub fn zeno_type(ty: &Ty) -> Option<String> {
    Some(match ty {
        Ty::Int => "int".into(),
        Ty::Float | Ty::Num => "float".into(),
        Ty::Bool => "bool".into(),
        Ty::Str => "str".into(),
        Ty::List(item) => format!("list[{}]", zeno_type(item)?),
        Ty::Dict(key, value) => format!("dict[{}, {}]", zeno_type(key)?, zeno_type(value)?),
        Ty::Set(item) => format!("sets.Set[{}]", zeno_type(item)?),
        Ty::Class(name) => name.clone(),
        _ => return None,
    })
}

pub fn described(ty: &Ty) -> String {
    match ty {
        Ty::Int => "a whole number".into(),
        Ty::Float | Ty::Num => "a number".into(),
        Ty::Bool => "a boolean".into(),
        Ty::Str => "a text".into(),
        Ty::List(_) => "an array".into(),
        Ty::Dict(..) => "a `Map`".into(),
        Ty::Set(_) => "a `Set`".into(),
        Ty::Class(name) => format!("an object of `{name}`"),
        Ty::Error => "an error".into(),
        Ty::Void => "nothing".into(),
        Ty::Foreign => "a value of the JavaScript that is kept".into(),
        Ty::Unknown => "a value whose type is not known".into(),
    }
}

/// A type written in TypeScript, as a type of Zeno: `number` is a number
/// of a kind still to be learned.
pub fn from_annotation(ann: &TyAnn, interfaces: &HashMap<String, Vec<(String, TyAnn, bool)>>) -> Ty {
    match ann {
        TyAnn::Name(name, args) => match (name.as_str(), args.as_slice()) {
            ("number", []) => Ty::Num,
            ("string", []) => Ty::Str,
            ("boolean", []) => Ty::Bool,
            ("Array", [item]) | ("ReadonlyArray", [item]) => Ty::List(Box::new(from_annotation(item, interfaces))),
            ("Map", [key, value]) => Ty::Dict(Box::new(from_annotation(key, interfaces)), Box::new(from_annotation(value, interfaces))),
            ("Set", [item]) => Ty::Set(Box::new(from_annotation(item, interfaces))),
            (name, []) if interfaces.contains_key(name) => Ty::Class(name.to_string()),
            _ => Ty::Unknown,
        },
        TyAnn::Array(item) => Ty::List(Box::new(from_annotation(item, interfaces))),
        TyAnn::Nothing => Ty::Void,
        _ => Ty::Unknown,
    }
}

// ------------------------------------------------------------------ What is learned

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Learn {
    /// The type of each thing that has one, by a key: `g:name` a global,
    /// `l:function:name:line` a variable, `p:function:n` a parameter,
    /// `r:function` what a function gives back, `f:Class:field` a field.
    pub types: BTreeMap<String, Ty>,
    /// The fields of each class made from objects written in braces.
    pub records: BTreeMap<String, Vec<(String, Ty)>>,
    /// A key given two types that cannot be one, and why.
    pub conflicts: BTreeMap<String, String>,
}

impl Learn {
    pub fn give(&mut self, key: &str, ty: &Ty, what: &str) {
        if self.conflicts.contains_key(key) {
            return;
        }
        let joined = match self.types.get(key) {
            None => Some(ty.clone()),
            Some(old) => join(old, ty),
        };
        match joined {
            Some(ty) => {
                self.types.insert(key.to_string(), ty);
            }
            None => {
                let old = self.types.get(key).cloned().unwrap_or(Ty::Unknown);
                self.conflicts.insert(key.to_string(), format!("{what} holds {} and {}, and Zeno gives each name one type", described(&old), described(ty)));
            }
        }
    }

    /// What was learned in a round, put with what was known before.
    /// Whether anything is new.
    pub fn merge(&mut self, other: &Learn) -> bool {
        let before = self.clone();
        for (key, why) in &other.conflicts {
            self.conflicts.entry(key.clone()).or_insert_with(|| why.clone());
        }
        for (key, ty) in &other.types {
            self.give(key, ty, "it");
        }
        for (name, fields) in &other.records {
            match self.records.get_mut(name) {
                None => {
                    self.records.insert(name.clone(), fields.clone());
                }
                Some(known) => {
                    for (field, ty) in fields {
                        match known.iter_mut().find(|(known, _)| known == field) {
                            Some((_, known_ty)) => match join(known_ty, ty) {
                                Some(joined) => *known_ty = joined,
                                None => {
                                    self.conflicts.entry(format!("record:{name}")).or_insert_with(|| format!("the field `{field}` holds {} and {}", described(known_ty), described(ty)));
                                }
                            },
                            None => {
                                self.conflicts.entry(format!("record:{name}")).or_insert_with(|| format!("objects of `{name}` are written with other fields"));
                            }
                        }
                    }
                }
            }
        }
        *self != before
    }
}

// ------------------------------------------------------------------ The file

/// A function at the top of the file, or a method.
#[derive(Debug, Clone)]
pub struct FnInfo {
    pub unit: usize,
    pub func: Rc<Func>,
    /// What it is learned by: its name, or `Class.method`.
    pub key: String,
}

#[derive(Debug, Clone)]
pub struct GlobalInfo {
    pub unit: usize,
    pub ann: Option<Ty>,
    /// Whether anything gives it a value after its first.
    pub changed: bool,
}

#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub name: String,
    pub default: Option<Expr>,
    pub ann: Option<Ty>,
}

#[derive(Debug, Clone)]
pub struct ClassInfo {
    pub unit: usize,
    pub fields: Vec<FieldInfo>,
    /// For each parameter of the constructor, the field it is put in.
    pub ctor: Vec<String>,
    pub methods: HashMap<String, Rc<Func>>,
    /// The methods in the order they are written: two on one line come
    /// out in that order every time (audit regress-4).
    pub order: Vec<String>,
}

#[derive(Debug, Default)]
pub struct World {
    pub block: String,
    pub renamed: HashMap<String, String>,
    pub functions: HashMap<String, FnInfo>,
    pub globals: HashMap<String, GlobalInfo>,
    pub classes: HashMap<String, ClassInfo>,
    /// Classes that could not be read: they are kept, and made with `node.new`.
    pub unread_classes: HashMap<String, usize>,
    pub interfaces: HashMap<String, Vec<(String, TyAnn, bool)>>,
    /// Names an `import` gives: they live in the block.
    pub imported: HashMap<String, usize>,
    pub kept: HashSet<usize>,
    /// The names of arrays that are changed somewhere in the file:
    /// `push`, `pop` and the rest.
    pub list_changed: HashSet<String>,
    pub learn: Learn,
    /// Names of classes made from objects in braces, and those taken.
    pub used: HashSet<String>,
    pub final_round: bool,
}

impl World {
    pub fn zeno_name(&self, name: &str) -> String {
        self.renamed.get(name).cloned().unwrap_or_else(|| name.to_string())
    }

    pub fn known(&self, key: &str) -> Ty {
        self.learn.types.get(key).cloned().unwrap_or(Ty::Unknown)
    }

    fn is_kept(&self, unit: usize) -> bool {
        self.kept.contains(&unit)
    }
}

// ------------------------------------------------------------------ Helpers

/// A function the Zeno needs that Zeno does not have, written once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Helper {
    NumberText,
    Remainder,
    Int32,
    Uint32,
    IndexOf,
    IndexIn,
    ReplaceFirst,
    Repeat,
    PadStart,
    PadEnd,
    /// `xs[i] = v`, which adds an item at the end (audit convert-js-java-9).
    PutAt,
    /// `text.charAt(i)`, which is "" past either end.
    CharAt,
    /// `parseInt(text)`, which reads the digits at the front (audit
    /// convert-js-java-16).
    ParseInt,
}

impl Helper {
    pub fn name(self) -> &'static str {
        match self {
            Helper::NumberText => "number_text",
            Helper::Remainder => "remainder",
            Helper::Int32 => "int32",
            Helper::Uint32 => "uint32",
            Helper::IndexOf => "index_of",
            Helper::IndexIn => "index_in",
            Helper::ReplaceFirst => "replace_first",
            Helper::Repeat => "repeat",
            Helper::PadStart => "pad_start",
            Helper::PadEnd => "pad_end",
            Helper::PutAt => "put_at",
            Helper::CharAt => "char_at",
            Helper::ParseInt => "parse_int",
        }
    }

    pub fn lines(self) -> &'static [&'static str] {
        match self {
            Helper::NumberText => &[
                "# A number as JavaScript writes it: one that is whole without `.0`.",
                "function number_text(x: float) -> str {",
                "    if abs(x) < 1000000000000000.0 and float(math.floor(x)) == x {",
                "        return str(math.floor(x))",
                "    }",
                "    return str(x)",
                "}",
            ],
            Helper::Remainder => &[
                "# `%` as JavaScript takes it: the remainder has the sign of the number divided.",
                "function remainder(a: int, b: int) -> int {",
                "    let r = a % b",
                "    if r != 0 and (r < 0) != (a < 0) {",
                "        return r - b",
                "    }",
                "    return r",
                "}",
            ],
            Helper::Int32 => &[
                "# A number as JavaScript's bit operators take it: 32 bits, with a sign.",
                "function int32(x: int) -> int {",
                "    let low = x & 0xFFFFFFFF",
                "    if low >= 0x80000000 {",
                "        return low - 0x100000000",
                "    }",
                "    return low",
                "}",
            ],
            Helper::Uint32 => &[
                "# A number as `>>>` takes it: 32 bits, with no sign.",
                "function uint32(x: int) -> int {",
                "    return x & 0xFFFFFFFF",
                "}",
            ],
            Helper::IndexOf => &[
                "# `indexOf`: where the part is in the text, or -1.",
                "function index_of(text: str, part: str) -> int {",
                "    let at = text.find(part)",
                "    if at is none {",
                "        return -1",
                "    }",
                "    return at",
                "}",
            ],
            Helper::IndexIn => &[
                "# `indexOf` of an array: where the item is, or -1.",
                "function index_in[T](items: list[T], item: T) -> int {",
                "    let at = items.find(item)",
                "    if at is none {",
                "        return -1",
                "    }",
                "    return at",
                "}",
            ],
            Helper::ReplaceFirst => &[
                "# `replace` with a text: the first time the part is there.",
                "function replace_first(text: str, part: str, by: str) -> str {",
                "    let at = text.find(part)",
                "    if at is none {",
                "        return text",
                "    }",
                "    return text.slice(0, at) + by + text.slice(at + len(part))",
                "}",
            ],
            Helper::Repeat => &[
                "# `repeat`: the text so many times.",
                "function repeat(text: str, times: int) -> str {",
                "    var out = \"\"",
                "    for i in range(0, times) {",
                "        out += text",
                "    }",
                "    return out",
                "}",
            ],
            Helper::PadStart => &[
                "# `padStart`: the text with the fill in front, to the width.",
                "function pad_start(text: str, width: int, fill: str) -> str {",
                "    if fill == \"\" or len(text) >= width {",
                "        return text",
                "    }",
                "    var pad = \"\"",
                "    while len(pad) < width - len(text) {",
                "        pad += fill",
                "    }",
                "    return pad.slice(0, width - len(text)) + text",
                "}",
            ],
            Helper::PutAt => &[
                "# `xs[i] = v` as JavaScript does it: the place just past the end adds an item.",
                "function put_at[T](items: list[T], at: int, value: T) {",
                "    if at == len(items) {",
                "        items.append(value)",
                "    } else {",
                "        items[at] = value",
                "    }",
                "}",
            ],
            Helper::ParseInt => &[
                "# `parseInt` as JavaScript reads a text: spaces, a sign, then the digits at the",
                "# front, and the rest left. No digit there is `int`'s ValueError, where",
                "# JavaScript gives NaN.",
                "function parse_int(text: str) -> int {",
                "    let trimmed = text.strip()",
                "    var end = 0",
                "    if end < len(trimmed) and (trimmed[end] == \"-\" or trimmed[end] == \"+\") {",
                "        end += 1",
                "    }",
                "    let first = end",
                "    while end < len(trimmed) and trimmed[end] >= \"0\" and trimmed[end] <= \"9\" {",
                "        end += 1",
                "    }",
                "    if end == first {",
                "        return int(text)",
                "    }",
                "    return int(trimmed.slice(0, end))",
                "}",
            ],
            Helper::CharAt => &[
                "# `charAt`: the letter at a place, or \"\" past either end.",
                "function char_at(text: str, at: int) -> str {",
                "    if at < 0 or at >= len(text) {",
                "        return \"\"",
                "    }",
                "    return text[at]",
                "}",
            ],
            Helper::PadEnd => &[
                "# `padEnd`: the text with the fill after it, to the width.",
                "function pad_end(text: str, width: int, fill: str) -> str {",
                "    if fill == \"\" or len(text) >= width {",
                "        return text",
                "    }",
                "    var pad = \"\"",
                "    while len(pad) < width - len(text) {",
                "        pad += fill",
                "    }",
                "    return text + pad.slice(0, width - len(text))",
                "}",
            ],
        }
    }

    pub fn needs_math(self) -> bool {
        matches!(self, Helper::NumberText)
    }
}

// ------------------------------------------------------------------ Values

pub const OR: u8 = 1;
pub const AND: u8 = 2;
pub const NOT: u8 = 3;
pub const CMP: u8 = 4;
pub const BOR: u8 = 5;
pub const BXOR: u8 = 6;
pub const BAND: u8 = 7;
pub const SHIFT: u8 = 8;
pub const ADD: u8 = 9;
pub const MUL: u8 = 10;
pub const UNARY: u8 = 11;
pub const POW: u8 = 12;
pub const ATOM: u8 = 13;

#[derive(Debug, Clone)]
pub struct Val {
    pub code: String,
    pub ty: Ty,
    pub prec: u8,
    /// A whole number that is within 32 bits with a sign.
    pub i32: bool,
    /// A whole number that is not below zero.
    pub nonneg: bool,
    /// A number or a text written as it is.
    pub literal: bool,
}

impl Val {
    pub fn at(&self, prec: u8) -> String {
        if self.prec < prec {
            format!("({})", self.code)
        } else {
            self.code.clone()
        }
    }
}

fn val(code: impl Into<String>, ty: Ty, prec: u8) -> Val {
    Val { code: code.into(), ty, prec, i32: false, nonneg: false, literal: false }
}

fn is_number(ty: &Ty) -> bool {
    matches!(ty, Ty::Int | Ty::Float | Ty::Num)
}

/// The text of a float as Zeno writes one.
fn float_text(value: f64) -> String {
    let text = format!("{value:?}");
    if text.contains(['.', 'e', 'E']) || text.contains("inf") || text.contains("NaN") {
        text
    } else {
        format!("{text}.0")
    }
}

// ------------------------------------------------------------------ Scopes

#[derive(Debug, Clone)]
struct Local {
    zname: String,
    key: String,
}

/// What a name of the JavaScript is, where it is used.
enum Place {
    Local(Local),
    Global(String),
    Kept(String),
    Unknown,
}

// ------------------------------------------------------------------ The writer

pub struct W<'a> {
    pub world: &'a World,
    pub out: Vec<String>,
    pub depth: usize,
    pub helpers: BTreeSet<Helper>,
    pub notes: Vec<(Note, usize)>,
    pub imports: BTreeSet<&'static str>,
    pub learn: Learn,
    scopes: Vec<HashMap<String, Local>>,
    /// How many scopes there are at the top of the function being written,
    /// or of the file: a `var` deeper than that belongs to the whole
    /// function in JavaScript, and to its block in Zeno (156.20).
    top_scopes: usize,
    /// The key of the function being written; empty at the top.
    func: String,
    ret: Option<Ty>,
    class: Option<String>,
    /// For each loop being written, what goes before its `continue`.
    loops: Vec<Vec<String>>,
    comments: Vec<Comment>,
    quote: char,
    temps: usize,
    /// The names given a new value in the function being written.
    pub assigned: HashSet<String>,
    /// The arrays of the function being written that no other name can
    /// hold: made with `[...]` at the top of its body and used only through
    /// `.` or `[ ]` (`changes_any_length`).
    pub fresh: HashSet<String>,
    /// The name an object in braces is to be called by, for its class.
    hint: Option<String>,
    /// What the piece waits for, where writing it on teaches more: an
    /// empty array or `Map` whose type the lines after it say.
    pub pending: Option<Keep>,
}

impl<'a> W<'a> {
    pub fn new(world: &'a World, comments: Vec<Comment>) -> W<'a> {
        W {
            world,
            out: Vec::new(),
            depth: 0,
            helpers: BTreeSet::new(),
            notes: Vec::new(),
            imports: BTreeSet::new(),
            learn: Learn::default(),
            scopes: vec![HashMap::new()],
            top_scopes: 1,
            func: String::new(),
            ret: None,
            class: None,
            loops: Vec::new(),
            comments,
            quote: '"',
            temps: 0,
            assigned: HashSet::new(),
            fresh: HashSet::new(),
            hint: None,
            pending: None,
        }
    }

    pub fn line(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.out.push(format!("{}{text}", "    ".repeat(self.depth)));
    }

    fn note(&mut self, note: Note, line: usize) {
        self.notes.push((note, line));
        self.out.push(format!("{}{NOTE_MARK}{}", "    ".repeat(self.depth), note as u8));
    }

    fn helper(&mut self, helper: Helper) -> &'static str {
        self.helpers.insert(helper);
        if helper.needs_math() {
            self.imports.insert("math");
        }
        helper.name()
    }

    /// The comments of the piece up to this line, written here.
    fn comments_to(&mut self, line: usize) {
        while self.comments.first().is_some_and(|comment| comment.line <= line) {
            let comment = self.comments.remove(0);
            for text in &comment.lines {
                self.line(format!("#{text}"));
            }
        }
    }

    pub fn rest_of_comments(&mut self) {
        self.comments_to(usize::MAX);
    }

    /// The type a key has, from this round and those before.
    fn known(&self, key: &str) -> Kept<Ty> {
        if let Some(why) = self.world.learn.conflicts.get(key).or_else(|| self.learn.conflicts.get(key)) {
            return keep(0, why.clone());
        }
        let before = self.world.known(key);
        let now = self.learn.types.get(key).cloned().unwrap_or(Ty::Unknown);
        Ok(join(&before, &now).unwrap_or(before))
    }

    pub fn give(&mut self, key: &str, ty: &Ty, what: &str, line: usize) -> Kept<()> {
        let known = self.known(key).map_err(|keep| Keep { line, why: keep.why })?;
        if join(&known, ty).is_none() {
            return keep(line, format!("{what} holds {} and {}, and Zeno gives each name one type", described(&known), described(ty)));
        }
        self.learn.give(key, ty, what);
        Ok(())
    }

    pub fn known_at(&self, key: &str, line: usize) -> Kept<Ty> {
        self.known(key).map_err(|keep| Keep { line, why: keep.why })
    }

    fn temp(&mut self, base: &str) -> String {
        loop {
            self.temps += 1;
            let name = if self.temps == 1 { base.to_string() } else { format!("{base}_{}", self.temps) };
            if !self.world.used.contains(&name) && !self.scopes.iter().any(|scope| scope.values().any(|local| local.zname == name)) {
                return name;
            }
        }
    }

    fn find(&self, name: &str) -> Place {
        for scope in self.scopes.iter().rev() {
            if let Some(local) = scope.get(name) {
                return Place::Local(local.clone());
            }
        }
        if let Some(global) = self.world.globals.get(name) {
            if self.world.is_kept(global.unit) {
                return Place::Kept(name.to_string());
            }
            return Place::Global(name.to_string());
        }
        if self.world.imported.contains_key(name) {
            return Place::Kept(name.to_string());
        }
        Place::Unknown
    }

    fn declare(&mut self, name: &str, line: usize) -> Kept<Local> {
        if name.contains('$') {
            return keep(line, format!("the name `{name}`: Zeno's names have no `$`"));
        }
        let key = if self.func.is_empty() && self.scopes.len() == 1 { format!("g:{name}") } else { format!("l:{}:{name}:{line}", self.func) };
        let local = Local { zname: self.world.zeno_name(name), key };
        self.scopes.last_mut().unwrap().insert(name.to_string(), local.clone());
        Ok(local)
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    // -------------------------------------------------------------- Storing

    /// A value written where a value of `to` goes: a whole number where a
    /// float goes is made a float.
    pub fn store(&mut self, value: Val, to: &Ty, line: usize) -> Kept<String> {
        // An array, a `Map` or a `Set` of TypeScript's `number` may yet turn
        // out to hold whole numbers, as a `number` may (144.1).
        if !matches!(to, Ty::Num) && has_num(to) && !self.world.final_round && value.ty != *to && join(&value.ty, to).is_some() {
            return later(line, "a number that may yet be whole");
        }
        let to = settled(to);
        match (&value.ty, &to) {
            (Ty::Int, Ty::Float) => {
                if value.literal {
                    return Ok(format!("{}.0", value.code));
                }
                Ok(format!("float({})", value.code))
            }
            (Ty::Num, Ty::Float) => Ok(value.code),
            // A `number` of TypeScript may yet turn out to be whole.
            (Ty::Num, Ty::Int) if !self.world.final_round => later(line, "a number that may yet be whole"),
            (from, to) if from == to => Ok(value.code),
            // An array, a `Map` or a `Set` of TypeScript's `number`: a list
            // of floats, or of whole numbers once that is known (144.1).
            (from, to) if has_num(from) && settled(from) == *to => Ok(value.code),
            (from, to) if has_num(from) && !self.world.final_round && join(from, to).as_ref() == Some(to) => later(line, "a number that may yet be whole"),
            // An empty array or `Map` is of whatever type it is given.
            (Ty::List(_), Ty::List(_)) if value.code == "[]" => Ok(value.code),
            (Ty::Dict(..), Ty::Dict(..)) if value.code == "[:]" => Ok(value.code),
            (Ty::Set(_), Ty::Set(_)) if value.code == "sets.empty()" => Ok(value.code),
            (from, to) if has_unknown(from) && join(from, to).is_some() => Ok(value.code),
            (Ty::Foreign, _) => keep(line, "a value of the JavaScript that is kept, where Zeno needs to know its type"),
            (Ty::Unknown, _) => later(line, "a value whose type is not known yet"),
            // An array of whole numbers where one of floats goes: the
            // numbers that make it may yet be learned to be floats (144.1).
            (from, to) if !self.world.final_round && join(from, to).as_ref() == Some(to) => later(line, "a number that may yet be whole"),
            (from, to) => keep(line, format!("{} where {} goes", described(from), described(to))),
        }
    }

    // -------------------------------------------------------------- Texts

    /// A value as the text JavaScript makes of it, as an expression.
    fn text_of(&mut self, value: Val, line: usize) -> Kept<Val> {
        match &value.ty {
            Ty::Str => Ok(value),
            Ty::Int | Ty::Bool => Ok(val(format!("str({})", value.code), Ty::Str, ATOM)),
            Ty::Float | Ty::Num => {
                self.note(Note::JsNumber, line);
                let name = self.helper(Helper::NumberText);
                Ok(val(format!("{name}({})", value.code), Ty::Str, ATOM))
            }
            Ty::Unknown => later(line, "a value whose type is not known yet"),
            other => keep(line, format!("{} made a text: JavaScript writes it otherwise than Zeno", described(other))),
        }
    }

    /// What goes inside `{ }` of an f-string for this value.
    fn f_part(&mut self, value: Val, line: usize) -> Kept<String> {
        let code = match &value.ty {
            Ty::Str | Ty::Int | Ty::Bool => value.code,
            Ty::Float | Ty::Num => {
                self.note(Note::JsNumber, line);
                let name = self.helper(Helper::NumberText);
                format!("{name}({})", value.code)
            }
            Ty::Unknown => return later(line, "a value whose type is not known yet"),
            other => return keep(line, format!("{} in a template literal: JavaScript writes it otherwise than Zeno", described(other))),
        };
        if code.contains(['"', '{', '}']) || code.contains("f'") {
            return keep(line, "a template literal with code in it that Zeno cannot put inside an f-string");
        }
        Ok(code)
    }

    fn string(&self, text: &str, line: usize) -> Kept<Val> {
        let Some(code) = zeno_text(text, self.quote) else {
            return keep(line, "a text with a character Zeno has no way to write");
        };
        let mut value = val(code, Ty::Str, ATOM);
        value.literal = true;
        Ok(value)
    }

    fn template(&mut self, parts: &[TPartE], line: usize) -> Kept<Val> {
        if self.quote != '"' {
            return keep(line, "a template literal inside another");
        }
        let mut out = String::from("f\"");
        let mut plain = true;
        for part in parts {
            match part {
                TPartE::Text(text) => {
                    let Some(quoted) = zeno_text(text, '"') else {
                        return keep(line, "a text with a character Zeno has no way to write");
                    };
                    let inner = &quoted[1..quoted.len() - 1];
                    out.push_str(&inner.replace('{', "{{").replace('}', "}}"));
                }
                TPartE::Code(expr) => {
                    plain = false;
                    // `${x.toFixed(2)}` is `{x:.2f}` in the f-string itself.
                    if let E::Call(callee, args) = &expr.kind {
                        if let (E::Member(number, method), [Expr { kind: E::Num(digits, true), .. }]) = (&callee.kind, args.as_slice()) {
                            if method == "toFixed" && *digits <= 20.0 {
                                self.quote = '\'';
                                let value = self.expr(number);
                                self.quote = '"';
                                let value = value?;
                                if is_number(&value.ty) {
                                    let code = self.store(value, &Ty::Float, line)?;
                                    if code.contains(['"', '{', '}']) {
                                        return keep(line, "a template literal with code in it that Zeno cannot put inside an f-string");
                                    }
                                    self.note(Note::JsFixed, line);
                                    out.push('{');
                                    out.push_str(&code);
                                    out.push_str(&format!(":.{}f}}", *digits as i64));
                                    continue;
                                }
                                if value.ty == Ty::Unknown {
                                    return later(line, "a value whose type is not known yet");
                                }
                            }
                        }
                    }
                    self.quote = '\'';
                    let value = self.expr(expr);
                    self.quote = '"';
                    let value = value?;
                    let code = self.f_part(value, line)?;
                    out.push('{');
                    out.push_str(&code);
                    out.push('}');
                }
            }
        }
        out.push('"');
        // A template over several lines is a text between `"""` (119).
        let long = |code: String| crate::convert::long_text(&code).unwrap_or(code);
        if plain {
            let text: String = parts.iter().map(|part| if let TPartE::Text(text) = part { text.as_str() } else { "" }).collect();
            let mut value = self.string(&text, line)?;
            value.code = long(value.code);
            return Ok(value);
        }
        Ok(val(long(out), Ty::Str, ATOM))
    }

    // -------------------------------------------------------------- Conditions

    /// A value used as a condition: what JavaScript counts as true.
    pub fn cond(&mut self, e: &Expr) -> Kept<Val> {
        let line = e.line;
        match &e.kind {
            E::Unary("!", inner) => {
                let inner = self.cond(inner)?;
                Ok(val(format!("not {}", inner.at(NOT)), Ty::Bool, NOT))
            }
            E::Binary(op @ ("&&" | "||"), a, b) => {
                let a = self.cond(a)?;
                let b = self.cond(b)?;
                let (word, prec) = if *op == "&&" { ("and", AND) } else { ("or", OR) };
                Ok(val(format!("{} {word} {}", a.at(prec), b.at(prec + 1)), Ty::Bool, prec))
            }
            _ => {
                let value = self.expr(e)?;
                match &value.ty {
                    Ty::Bool => Ok(value),
                    Ty::Int => Ok(val(format!("{} != 0", value.at(CMP + 1)), Ty::Bool, CMP)),
                    Ty::Float | Ty::Num => Ok(val(format!("{} != 0.0", value.at(CMP + 1)), Ty::Bool, CMP)),
                    Ty::Str => Ok(val(format!("{} != \"\"", value.at(CMP + 1)), Ty::Bool, CMP)),
                    Ty::Unknown => later(line, "a value whose type is not known yet"),
                    other => keep(line, format!("{} as a condition", described(other))),
                }
            }
        }
    }

    // -------------------------------------------------------------- Values

    pub fn expr(&mut self, e: &Expr) -> Kept<Val> {
        self.expr_to(e, &Ty::Unknown)
    }

    /// A value, where one of `want` is wanted: an empty array, an empty
    /// `Map` or an object in braces takes its type from it.
    pub fn expr_to(&mut self, e: &Expr, want: &Ty) -> Kept<Val> {
        let line = e.line;
        match &e.kind {
            E::Num(value, whole) => {
                if *whole && value.abs() < 9007199254740992.0 {
                    let number = *value as i64;
                    let mut v = val(number.to_string(), Ty::Int, if number < 0 { UNARY } else { ATOM });
                    v.literal = true;
                    v.nonneg = number >= 0;
                    v.i32 = (i32::MIN as i64..=i32::MAX as i64).contains(&number);
                    if *want == Ty::Float {
                        return Ok(val(float_text(*value), Ty::Float, if number < 0 { UNARY } else { ATOM }));
                    }
                    return Ok(v);
                }
                if !value.is_finite() {
                    return keep(line, "a number too large for a float");
                }
                let mut v = val(float_text(*value), Ty::Float, if *value < 0.0 { UNARY } else { ATOM });
                v.literal = true;
                Ok(v)
            }
            E::Str(text) => self.string(text, line),
            E::Template(parts) => self.template(parts, line),
            E::Bool(value) => Ok(val(if *value { "true" } else { "false" }, Ty::Bool, ATOM)),
            E::Null => keep(line, "`null`, which Zeno has no value for outside a type that says it may be none"),
            E::Undefined => keep(line, "`undefined`, which Zeno has no value for"),
            E::Name(name) => self.name(name, line),
            E::This => match &self.class {
                Some(class) => Ok(val("self", Ty::Class(class.clone()), ATOM)),
                None => keep(line, "`this` outside a method"),
            },
            E::Array(items) => self.array(items, want, line),
            E::Object(props) => self.object(props, want, line),
            E::Spread(_) => keep(line, "`...`"),
            E::Unary(op, inner) => self.unary(op, inner, line),
            E::Update(..) => keep(line, "`++` or `--` inside a value"),
            E::Binary(op, a, b) => self.binary(op, a, b, line),
            E::Assign(..) => keep(line, "an assignment inside a value"),
            E::Cond(test, yes, no) => self.chosen(test, yes, no, want, line),
            E::Call(callee, args) => self.call(callee, args, line),
            E::New(callee, args) => self.new_object(callee, args, want, line),
            E::Member(object, name) => self.member(object, name, line),
            E::Index(object, index) => self.index(object, index, line),
            E::Func(_) => keep(line, "a function as a value"),
            E::As(inner, _) | E::NonNull(inner) => self.expr_to(inner, want),
            E::Other(what, _) => keep(line, what.clone()),
        }
    }

    /// `test ? a : b`, as Zeno's `if test { a } else { b }`, written in
    /// place (decision 108.3): only the value chosen is worked out, as in
    /// JavaScript. The two are of one type, with what the place wants;
    /// a whole number beside a float is a float, as every number of
    /// JavaScript is. Two values that are not of one type are kept.
    fn chosen(&mut self, test: &Expr, yes: &Expr, no: &Expr, want: &Ty, line: usize) -> Kept<Val> {
        let t = self.cond(test)?;
        let a = self.expr_to(yes, want)?;
        let b = self.expr_to(no, want)?;
        let joined = join(want, &a.ty)
            .and_then(|ty| join(&ty, &b.ty))
            .ok_or_else(|| Keep { line, why: format!("`? :` of {} and {}", described(&a.ty), described(&b.ty)) })?;
        let ty = settled(&joined);
        if has_unknown(&ty) {
            return later(line, "the type of a `? :`");
        }
        if matches!(ty, Ty::Foreign | Ty::Void) {
            return keep(line, format!("`? :` of {}", described(&ty)));
        }
        let a = self.store(a, &ty, line)?;
        let b = self.store(b, &ty, line)?;
        // `a ? b : c ? d : e` is a chain: `else if`.
        let code = match matches!(no.kind, E::Cond(..)) && b.starts_with("if ") {
            true => format!("if {} {{ {a} }} else {b}", t.code),
            false => format!("if {} {{ {a} }} else {{ {b} }}", t.code),
        };
        Ok(val(code, ty, 0))
    }

    fn name(&mut self, name: &str, line: usize) -> Kept<Val> {
        match self.find(name) {
            Place::Local(local) => {
                let ty = self.known_at(&local.key, line)?;
                Ok(val(local.zname, ty, ATOM))
            }
            Place::Global(name) => {
                let ty = self.known_at(&format!("g:{name}"), line)?;
                Ok(val(self.world.zeno_name(&name), ty, ATOM))
            }
            Place::Kept(name) => {
                let ann = self.world.globals.get(&name).and_then(|global| global.ann.clone());
                match ann {
                    Some(ty) if !has_unknown(&ty) && ty != Ty::Num => Ok(val(format!("{}.{name}", self.world.block), Ty::Foreign, ATOM)),
                    _ => Ok(val(format!("{}.{name}", self.world.block), Ty::Foreign, ATOM)),
                }
            }
            Place::Unknown => {
                if self.world.functions.contains_key(name) {
                    return keep(line, format!("the function `{name}` as a value"));
                }
                keep(line, format!("`{name}`, which is not a variable the converter knows"))
            }
        }
    }

    fn array(&mut self, items: &[Expr], want: &Ty, line: usize) -> Kept<Val> {
        let want_item = match want {
            Ty::List(item) => (**item).clone(),
            _ => Ty::Unknown,
        };
        // `[...s]` of a `Set`: its items, as a list (143.1).
        if let [Expr { kind: E::Spread(inner), .. }] = items {
            let on = self.expr(inner)?;
            if let Ty::Set(item) = on.ty.clone() {
                return Ok(val(format!("{}.items()", on.at(ATOM)), Ty::List(item), ATOM));
            }
            return keep(line, "`...` in an array");
        }
        let hint = self.hint.clone().map(|name| singular(&name));
        let mut values = Vec::new();
        let mut ty = want_item.clone();
        for item in items {
            if let E::Spread(_) = item.kind {
                return keep(line, "`...` in an array");
            }
            let saved = self.hint.clone();
            self.hint = hint.clone();
            let value = self.expr_to(item, &want_item);
            self.hint = saved;
            let value = value?;
            ty = match join(&ty, &value.ty) {
                Some(ty) => ty,
                None => return keep(line, format!("an array that holds {} and {}", described(&ty), described(&value.ty))),
            };
            values.push(value);
        }
        if ty == Ty::Foreign {
            return keep(line, "an array of values of the JavaScript that is kept");
        }
        let mut codes = Vec::new();
        for value in values {
            codes.push(self.store(value, &ty, line)?);
        }
        Ok(val(format!("[{}]", codes.join(", ")), Ty::List(Box::new(ty)), ATOM))
    }

    /// An object in braces: an object of a class with its fields, named
    /// by its interface or by the name it is given.
    fn object(&mut self, props: &[Prop], want: &Ty, line: usize) -> Kept<Val> {
        let name = match want {
            Ty::Class(name) => name.clone(),
            Ty::Dict(..) if props.is_empty() => return Ok(val("[:]", want.clone(), ATOM)),
            _ => match &self.hint {
                Some(hint) => class_name(hint),
                None => return keep(line, "an object in braces with no name to give its class"),
            },
        };
        if props.is_empty() {
            return keep(line, "an empty object: Zeno writes a `Map` as a dict, and an object as an object of a class with its fields");
        }
        if self.world.classes.contains_key(&name) || self.world.unread_classes.contains_key(&name) {
            return keep(line, format!("an object in braces where an object of the class `{name}` goes"));
        }
        let interface = self.world.interfaces.get(&name).cloned();
        let mut fields = Vec::new();
        let mut codes = Vec::new();
        for prop in props {
            let Prop::Field(field, value) = prop else {
                return keep(line, "an object in braces with more than fields in it");
            };
            if fields.iter().any(|(known, _): &(String, Ty)| known == field) {
                return keep(line, format!("the field `{field}` twice"));
            }
            if !is_zeno_name(field) {
                return keep(line, format!("the field `{field}`, which is not a name in Zeno"));
            }
            let want = match &interface {
                Some(interface) => match interface.iter().find(|(known, _, _)| known == field) {
                    Some((_, ann, false)) => from_annotation(ann, &self.world.interfaces),
                    Some((_, _, true)) => return keep(line, format!("the field `{field}`, which the interface says may be missing")),
                    None => return keep(line, format!("the field `{field}`, which the interface `{name}` does not have")),
                },
                None => self.world.learn.records.get(&name).and_then(|known| known.iter().find(|(known, _)| known == field).map(|(_, ty)| ty.clone())).unwrap_or(Ty::Unknown),
            };
            let saved = self.hint.take();
            self.hint = Some(field.clone());
            let value = self.expr_to(value, &want);
            self.hint = saved;
            let value = value?;
            let ty = join(&want, &value.ty).ok_or_else(|| Keep { line, why: format!("the field `{field}` holds {} and {}", described(&want), described(&value.ty)) })?;
            if ty == Ty::Foreign || ty == Ty::Error || ty == Ty::Void {
                return keep(line, format!("the field `{field}` holds {}", described(&ty)));
            }
            let known_field = self.world.learn.records.get(&name).and_then(|known| known.iter().find(|(known, _)| known == field).map(|(_, ty)| ty.clone()));
            let store_to = known_field.and_then(|known| join(&known, &ty)).unwrap_or(ty.clone());
            let code = self.store(value, &store_to, line)?;
            codes.push(format!("{field}={code}"));
            fields.push((field.clone(), ty));
        }
        if let Some(interface) = &interface {
            if interface.iter().any(|(field, _, optional)| !*optional && !fields.iter().any(|(known, _)| known == field)) {
                return keep(line, format!("an object that has not every field of `{name}`"));
            }
        }
        if let Some(why) = self.world.learn.conflicts.get(&format!("record:{name}")) {
            return keep(line, format!("the objects of `{name}`: {why}"));
        }
        match self.learn.records.get_mut(&name) {
            Some(known) => {
                for (field, ty) in &fields {
                    match known.iter_mut().find(|(known, _)| known == field) {
                        Some((_, known_ty)) => match join(known_ty, ty) {
                            Some(joined) => *known_ty = joined,
                            None => return keep(line, format!("the field `{field}` of `{name}` holds {} and {}", described(known_ty), described(ty))),
                        },
                        None => return keep(line, format!("objects of `{name}` written with other fields")),
                    }
                }
                if known.len() != fields.len() {
                    return keep(line, format!("objects of `{name}` written with other fields"));
                }
            }
            None => {
                if let Some(known) = self.world.learn.records.get(&name) {
                    if known.len() != fields.len() || known.iter().any(|(field, _)| !fields.iter().any(|(other, _)| other == field)) {
                        return keep(line, format!("objects of `{name}` written with other fields"));
                    }
                }
                self.learn.records.insert(name.clone(), fields);
            }
        }
        Ok(val(format!("{name}({})", codes.join(", ")), Ty::Class(name), ATOM))
    }

    fn unary(&mut self, op: &str, inner: &Expr, line: usize) -> Kept<Val> {
        match op {
            "!" => self.cond(&Expr { kind: E::Unary("!", Box::new(inner.clone())), line }),
            "-" => {
                let value = self.expr(inner)?;
                match value.ty {
                    Ty::Int | Ty::Float | Ty::Num => Ok(val(format!("-{}", value.at(UNARY)), value.ty, UNARY)),
                    Ty::Unknown => later(line, "a value whose type is not known yet"),
                    other => keep(line, format!("`-` of {}", described(&other))),
                }
            }
            "+" => {
                let value = self.expr(inner)?;
                match value.ty {
                    Ty::Int | Ty::Float | Ty::Num => Ok(value),
                    Ty::Unknown => later(line, "a value whose type is not known yet"),
                    other => keep(line, format!("`+` of {}", described(&other))),
                }
            }
            "~" => {
                let value = self.expr(inner)?;
                if value.ty != Ty::Int {
                    return self.not_whole(&value, "`~`", line);
                }
                let code = self.as_i32(&value);
                let mut v = val(format!("~{code}"), Ty::Int, UNARY);
                v.i32 = true;
                Ok(v)
            }
            "typeof" => keep(line, "`typeof`"),
            "void" => keep(line, "`void`"),
            "delete" => keep(line, "`delete`"),
            "await" => keep(line, "`await`"),
            other => keep(line, format!("`{other}`")),
        }
    }

    fn not_whole<T>(&self, value: &Val, what: &str, line: usize) -> Kept<T> {
        match value.ty {
            Ty::Unknown => later(line, "a value whose type is not known yet"),
            Ty::Float | Ty::Num => keep(line, format!("{what} of a number that may not be whole")),
            ref other => keep(line, format!("{what} of {}", described(other))),
        }
    }

    /// The value as a bit operator of JavaScript takes it.
    fn as_i32(&mut self, value: &Val) -> String {
        if value.i32 {
            return value.at(UNARY + 1);
        }
        let name = self.helper(Helper::Int32);
        format!("{name}({})", value.code)
    }

    fn numbers(&mut self, a: Val, b: Val, line: usize) -> Kept<(String, String, Ty, u8)> {
        let _ = line;
        if a.ty == Ty::Int && b.ty == Ty::Int {
            return Ok((a.code.clone(), b.code.clone(), Ty::Int, 0));
        }
        let a_code = if a.ty == Ty::Int { self.store(a, &Ty::Float, line)? } else { a.code };
        let b_code = if b.ty == Ty::Int { self.store(b, &Ty::Float, line)? } else { b.code };
        Ok((a_code, b_code, Ty::Float, 1))
    }

    fn binary(&mut self, op: &str, a_e: &Expr, b_e: &Expr, line: usize) -> Kept<Val> {
        if op == "&&" || op == "||" {
            if op == "||" {
                if let Some(value) = self.map_get_or(op, a_e, b_e, line)? {
                    return Ok(value);
                }
            }
            let a = self.expr(a_e)?;
            let b = self.expr(b_e)?;
            if a.ty == Ty::Bool && b.ty == Ty::Bool {
                let (word, prec) = if op == "&&" { ("and", AND) } else { ("or", OR) };
                return Ok(val(format!("{} {word} {}", a.at(prec), b.at(prec + 1)), Ty::Bool, prec));
            }
            if a.ty == Ty::Unknown || b.ty == Ty::Unknown {
                return later(line, "a value whose type is not known yet");
            }
            return keep(line, format!("`{op}` of values that are not booleans: it gives one of the two values"));
        }
        if op == "??" {
            if let Some(value) = self.map_get_or(op, a_e, b_e, line)? {
                return Ok(value);
            }
            return keep(line, "`??`");
        }
        if op == "in" || op == "instanceof" {
            return keep(line, format!("`{op}`"));
        }
        let a = self.expr(a_e)?;
        let b = self.expr(b_e)?;
        if a.ty == Ty::Unknown || b.ty == Ty::Unknown {
            return later(line, "a value whose type is not known yet");
        }
        if a.ty == Ty::Foreign || b.ty == Ty::Foreign {
            return keep(line, format!("`{op}` of a value of the JavaScript that is kept"));
        }
        match op {
            "+" if a.ty == Ty::Str || b.ty == Ty::Str => {
                let a = self.text_of(a, line)?;
                let b = self.text_of(b, line)?;
                Ok(val(format!("{} + {}", a.at(ADD), b.at(ADD + 1)), Ty::Str, ADD))
            }
            "+" | "-" | "*" => {
                if !is_number(&a.ty) || !is_number(&b.ty) {
                    return keep(line, format!("`{op}` of {} and {}", described(&a.ty), described(&b.ty)));
                }
                let nonneg = a.nonneg && b.nonneg && op != "-";
                let (x, y, ty, _) = self.numbers(a.clone(), b.clone(), line)?;
                let prec = if op == "*" { MUL } else { ADD };
                let a_text = if x == a.code { a.at(prec) } else { wrap(&x, prec) };
                let b_text = if y == b.code { b.at(prec + 1) } else { wrap(&y, prec + 1) };
                let mut v = val(format!("{a_text} {op} {b_text}"), ty, prec);
                v.nonneg = nonneg;
                Ok(v)
            }
            "/" => {
                if !is_number(&a.ty) || !is_number(&b.ty) {
                    return keep(line, format!("`/` of {} and {}", described(&a.ty), described(&b.ty)));
                }
                if a.ty == Ty::Int && b.ty == Ty::Int {
                    if !nonzero_literal(&b.code) {
                        self.note(Note::JsDivide, line);
                    }
                    return Ok(val(format!("{} / {}", a.at(MUL), b.at(MUL + 1)), Ty::Float, MUL));
                }
                let (x, y, _, _) = self.numbers(a.clone(), b.clone(), line)?;
                let a_text = if x == a.code { a.at(MUL) } else { wrap(&x, MUL) };
                let b_text = if y == b.code { b.at(MUL + 1) } else { wrap(&y, MUL + 1) };
                if !nonzero_literal(&b.code) {
                    self.note(Note::JsDivide, line);
                }
                Ok(val(format!("{a_text} / {b_text}"), Ty::Float, MUL))
            }
            "%" => {
                if a.ty != Ty::Int || b.ty != Ty::Int {
                    if (a.ty == Ty::Num || b.ty == Ty::Num) && is_number(&a.ty) && is_number(&b.ty) && !self.world.final_round {
                        return later(line, "a number that may yet be whole");
                    }
                    if is_number(&a.ty) && is_number(&b.ty) {
                        return keep(line, "`%` of numbers that may not be whole");
                    }
                    return keep(line, format!("`%` of {} and {}", described(&a.ty), described(&b.ty)));
                }
                let positive = b.literal && b.code.parse::<i64>().is_ok_and(|n| n > 0);
                if a.nonneg && positive {
                    let mut v = val(format!("{} % {}", a.at(MUL), b.at(MUL + 1)), Ty::Int, MUL);
                    v.nonneg = true;
                    v.i32 = true;
                    return Ok(v);
                }
                let name = self.helper(Helper::Remainder);
                if !a.nonneg {
                    self.note(Note::JsNegativeZero, line);
                }
                Ok(val(format!("{name}({}, {})", a.code, b.code), Ty::Int, ATOM))
            }
            "**" => {
                if !is_number(&a.ty) || !is_number(&b.ty) {
                    return keep(line, format!("`**` of {} and {}", described(&a.ty), described(&b.ty)));
                }
                if a.ty == Ty::Int && b.ty == Ty::Int && b.nonneg && b.literal {
                    return Ok(val(format!("{} ** {}", a.at(POW + 1), b.at(POW)), Ty::Int, POW));
                }
                let base = if a.ty == Ty::Int { format!("float({})", a.code) } else { a.at(POW + 1) };
                Ok(val(format!("{base} ** {}", b.at(POW)), Ty::Float, POW))
            }
            "<" | ">" | "<=" | ">=" | "==" | "!=" | "===" | "!==" => {
                let zop = match op {
                    "==" | "===" => "==",
                    "!=" | "!==" => "!=",
                    other => other,
                };
                let both_numbers = is_number(&a.ty) && is_number(&b.ty);
                if both_numbers {
                    let (x, y, _, _) = self.numbers(a.clone(), b.clone(), line)?;
                    let a_text = if x == a.code { a.at(CMP + 1) } else { wrap(&x, CMP + 1) };
                    let b_text = if y == b.code { b.at(CMP + 1) } else { wrap(&y, CMP + 1) };
                    return Ok(val(format!("{a_text} {zop} {b_text}"), Ty::Bool, CMP));
                }
                let same_kind = a.ty == b.ty && matches!(a.ty, Ty::Str | Ty::Bool);
                if !same_kind || (a.ty == Ty::Bool && !matches!(zop, "==" | "!=")) {
                    return keep(line, format!("`{op}` of {} and {}", described(&a.ty), described(&b.ty)));
                }
                if matches!(op, "==" | "!=") && a.ty != b.ty {
                    return keep(line, format!("`{op}` of {} and {}", described(&a.ty), described(&b.ty)));
                }
                Ok(val(format!("{} {zop} {}", a.at(CMP + 1), b.at(CMP + 1)), Ty::Bool, CMP))
            }
            "&" | "|" | "^" => {
                if a.ty != Ty::Int || b.ty != Ty::Int {
                    return self.not_whole(if a.ty != Ty::Int { &a } else { &b }, &format!("`{op}`"), line);
                }
                let prec = match op {
                    "&" => BAND,
                    "|" => BOR,
                    _ => BXOR,
                };
                let x = if a.i32 { a.at(prec) } else { self.as_i32(&a) };
                let y = if b.i32 { b.at(prec + 1) } else { self.as_i32(&b) };
                let mut v = val(format!("{x} {op} {y}"), Ty::Int, prec);
                v.i32 = true;
                v.nonneg = op == "&" && (a.nonneg && a.i32 || b.nonneg && b.i32);
                Ok(v)
            }
            "<<" | ">>" | ">>>" => {
                if a.ty != Ty::Int || b.ty != Ty::Int {
                    return self.not_whole(if a.ty != Ty::Int { &a } else { &b }, &format!("`{op}`"), line);
                }
                let count = match b.code.parse::<i64>() {
                    Ok(n) if b.literal => (n & 31).to_string(),
                    _ => format!("{} & 31", b.at(BAND)),
                };
                let count = if count.contains('&') { format!("({count})") } else { count };
                match op {
                    "<<" => {
                        let x = self.as_i32(&a);
                        let name = self.helper(Helper::Int32);
                        let mut v = val(format!("{name}({} << {count})", wrap(&x, SHIFT)), Ty::Int, ATOM);
                        v.i32 = true;
                        Ok(v)
                    }
                    ">>" => {
                        let x = self.as_i32(&a);
                        let mut v = val(format!("{} >> {count}", wrap(&x, SHIFT)), Ty::Int, SHIFT);
                        v.i32 = true;
                        Ok(v)
                    }
                    _ => {
                        let name = self.helper(Helper::Uint32);
                        let x = format!("{name}({})", a.code);
                        let mut v = if count == "0" { val(x, Ty::Int, ATOM) } else { val(format!("{x} >> {count}"), Ty::Int, SHIFT) };
                        v.nonneg = true;
                        v.i32 = count != "0";
                        Ok(v)
                    }
                }
            }
            other => keep(line, format!("`{other}`")),
        }
    }

    /// `m.get(k) || 0` and `m.get(k) ?? 0`: the value, or the one given
    /// when the key is not there.
    fn map_get_or(&mut self, op: &str, a: &Expr, b: &Expr, line: usize) -> Kept<Option<Val>> {
        let E::Call(callee, args) = &a.kind else { return Ok(None) };
        let E::Member(map, method) = &callee.kind else { return Ok(None) };
        if method != "get" || args.len() != 1 {
            return Ok(None);
        }
        let map = self.expr(map)?;
        let Ty::Dict(key_ty, value_ty) = map.ty.clone() else { return Ok(None) };
        let key = self.expr(&args[0])?;
        if *key_ty == Ty::Unknown {
            return later(line, "a `Map` whose keys are not known yet");
        }
        let key = self.store(key, &key_ty, line)?;
        let fallback = self.expr_to(b, &value_ty)?;
        // `||` takes the fallback for 0 and "" too: it is the same only if
        // the fallback is the value that counts as false, or the values
        // are objects, which never count as false.
        let falsy = matches!(&b.kind, E::Num(n, _) if *n == 0.0) || matches!(&b.kind, E::Str(s) if s.is_empty()) || matches!(&b.kind, E::Bool(false));
        let never_false = matches!(*value_ty, Ty::List(_) | Ty::Dict(..) | Ty::Class(_));
        if op == "||" && !falsy && !never_false {
            return Ok(None);
        }
        let ty = join(&value_ty, &fallback.ty).ok_or_else(|| Keep { line, why: format!("a `Map` of {} with a fallback of {}", described(&value_ty), described(&fallback.ty)) })?;
        if has_unknown(&ty) {
            return later(line, "a `Map` whose values are not known yet");
        }
        // Where the values are not known yet, the fallback says what they
        // are: the round after this one writes it with them.
        let store_to = if *value_ty == Ty::Unknown { ty.clone() } else { (*value_ty).clone() };
        let fallback = self.store(fallback, &store_to, line)?;
        Ok(Some(val(format!("{}.get({key}, {fallback})", map.at(ATOM)), ty, ATOM)))
    }

    fn member(&mut self, object: &Expr, name: &str, line: usize) -> Kept<Val> {
        if let E::Name(base) = &object.kind {
            if matches!(self.find(base), Place::Unknown) {
                match (base.as_str(), name) {
                    ("Math", "PI") => {
                        self.imports.insert("math");
                        return Ok(val("math.pi", Ty::Float, ATOM));
                    }
                    ("Math", "E") => {
                        self.imports.insert("math");
                        return Ok(val("math.e", Ty::Float, ATOM));
                    }
                    ("Number", "MAX_SAFE_INTEGER") => return Ok(int_val(9007199254740991)),
                    ("Number", "MIN_SAFE_INTEGER") => return Ok(int_val(-9007199254740991)),
                    _ => return keep(line, format!("`{base}.{name}`")),
                }
            }
        }
        let on = self.expr(object)?;
        match (&on.ty, name) {
            (Ty::Str, "length") | (Ty::List(_), "length") => {
                let mut v = val(format!("len({})", on.code), Ty::Int, ATOM);
                v.nonneg = true;
                Ok(v)
            }
            (Ty::Dict(..), "size") => {
                let mut v = val(format!("len({})", on.code), Ty::Int, ATOM);
                v.nonneg = true;
                Ok(v)
            }
            (Ty::Set(_), "size") => {
                let mut v = val(format!("{}.size()", on.at(ATOM)), Ty::Int, ATOM);
                v.nonneg = true;
                Ok(v)
            }
            (Ty::Class(class), field) => {
                let ty = self.field_type(class, field, line)?;
                Ok(val(format!("{}.{field}", on.at(ATOM)), ty, ATOM))
            }
            (Ty::Error, "message") => Ok(val(format!("{}.message", on.at(ATOM)), Ty::Str, ATOM)),
            // A text or an array from the kept code comes over as Zeno's
            // own, which has no `.length` (audit convert-js-java-5).
            (Ty::Foreign, "length") => keep(line, "`.length` of a value of the JavaScript that is kept, which may come to Zeno as a text or a list"),
            (Ty::Foreign, _) => Ok(val(format!("{}.{name}", on.at(ATOM)), Ty::Foreign, ATOM)),
            (Ty::Unknown, _) => later(line, "a value whose type is not known yet"),
            (other, _) => keep(line, format!("`.{name}` of {}", described(other))),
        }
    }

    fn field_type(&mut self, class: &str, field: &str, line: usize) -> Kept<Ty> {
        if let Some(info) = self.world.classes.get(class) {
            if !info.fields.iter().any(|known| known.name == field) {
                if info.methods.contains_key(field) {
                    return keep(line, format!("the method `{field}` as a value"));
                }
                return keep(line, format!("`{field}`, which the class `{class}` has no field for"));
            }
            return self.known_at(&format!("f:{class}:{field}"), line);
        }
        if let Some(fields) = self.world.interfaces.get(class) {
            return match fields.iter().find(|(name, _, _)| name == field) {
                Some((_, ann, _)) => {
                    let declared = from_annotation(ann, &self.world.interfaces);
                    let learned = self.world.learn.records.get(class).and_then(|known| known.iter().find(|(name, _)| name == field).map(|(_, ty)| ty.clone()));
                    Ok(learned.and_then(|learned| join(&declared, &learned)).unwrap_or(declared))
                }
                None => keep(line, format!("`{field}`, which `{class}` has no field for")),
            };
        }
        let fields = self.world.learn.records.get(class).or_else(|| self.learn.records.get(class));
        match fields.and_then(|known| known.iter().find(|(name, _)| name == field)) {
            Some((_, ty)) => Ok(ty.clone()),
            None if fields.is_none() => later(line, format!("the fields of `{class}`, which are not known yet")),
            None => keep(line, format!("`{field}`, which the objects of `{class}` do not have")),
        }
    }

    fn index(&mut self, object: &Expr, index: &Expr, line: usize) -> Kept<Val> {
        let on = self.expr(object)?;
        let at = self.expr(index)?;
        match (&on.ty, &at.ty) {
            (Ty::List(item), Ty::Int) => {
                if **item == Ty::Unknown {
                    return later(line, "an array whose items are not known yet");
                }
                if at.literal && !at.nonneg {
                    return keep(line, "an item at a place below zero");
                }
                Ok(val(format!("{}[{}]", on.at(ATOM), at.code), (**item).clone(), ATOM))
            }
            (Ty::Str, Ty::Int) => Ok(val(format!("{}[{}]", on.at(ATOM), at.code), Ty::Str, ATOM)),
            (Ty::Unknown, _) | (_, Ty::Unknown) => later(line, "a value whose type is not known yet"),
            (Ty::List(_), Ty::Float | Ty::Num) => keep(line, "an item at a place that may not be a whole number"),
            (Ty::Foreign, _) => keep(line, "`[ ]` of a value of the JavaScript that is kept"),
            (other, _) => keep(line, format!("`[ ]` of {}", described(other))),
        }
    }

    // -------------------------------------------------------------- Calls

    fn args(&mut self, args: &[Expr], line: usize) -> Kept<Vec<Val>> {
        let mut out = Vec::new();
        for arg in args {
            if matches!(arg.kind, E::Spread(_)) {
                return keep(line, "`...` in a call");
            }
            out.push(self.expr(arg)?);
        }
        Ok(out)
    }

    fn call(&mut self, callee: &Expr, args: &[Expr], line: usize) -> Kept<Val> {
        match &callee.kind {
            E::Name(name) => {
                if matches!(self.find(name), Place::Local(_) | Place::Global(_)) {
                    // A function that the JavaScript that is kept gave.
                    let called = self.expr(callee)?;
                    if called.ty == Ty::Foreign {
                        let values = self.args(args, line)?;
                        let codes = self.foreign_args(values, line)?;
                        return Ok(val(format!("{}({})", called.code, codes.join(", ")), Ty::Foreign, ATOM));
                    }
                    if called.ty == Ty::Unknown && !self.world.final_round {
                        return later(line, format!("what `{name}` holds"));
                    }
                    return keep(line, format!("a call of `{name}`, which is a variable"));
                }
                if let Some(info) = self.world.functions.get(name).cloned() {
                    return self.call_function(&info, name, args, line);
                }
                if matches!(self.find(name), Place::Kept(_)) || self.world.unread_classes.contains_key(name) {
                    let values = self.args(args, line)?;
                    let codes = self.foreign_args(values, line)?;
                    return Ok(val(format!("{}.{name}({})", self.world.block, codes.join(", ")), Ty::Foreign, ATOM));
                }
                self.builtin(name, args, line)
            }
            E::Member(object, method) => self.method(object, method, args, line),
            _ => keep(line, "a call of something that is not a name"),
        }
    }

    /// What can go into the JavaScript that is kept: numbers, texts,
    /// booleans and lists of them.
    fn foreign_args(&mut self, values: Vec<Val>, line: usize) -> Kept<Vec<String>> {
        let mut codes = Vec::new();
        for value in values {
            match &value.ty {
                Ty::Int | Ty::Float | Ty::Num | Ty::Str | Ty::Bool | Ty::Foreign => codes.push(value.code),
                // A list goes over as a copy, so what the JavaScript does to
                // it would be lost: only one written out, which nothing
                // else holds, goes (156.18).
                Ty::List(item) if matches!(**item, Ty::Int | Ty::Float | Ty::Str | Ty::Bool) && value.code.starts_with('[') => codes.push(value.code),
                Ty::List(_) => return keep(line, "a list given to the JavaScript that is kept, which would change only a copy of it"),
                Ty::Unknown => return later(line, "a value whose type is not known yet"),
                other => return keep(line, format!("{} given to the JavaScript that is kept", described(other))),
            }
        }
        Ok(codes)
    }

    fn call_function(&mut self, info: &FnInfo, name: &str, args: &[Expr], line: usize) -> Kept<Val> {
        let func = info.func.clone();
        if func.params.len() != args.len() {
            return keep(line, format!("a call of `{name}` with {} values, where it has {} parameters", args.len(), func.params.len()));
        }
        if self.world.is_kept(info.unit) {
            let values = self.args(args, line)?;
            let codes = self.foreign_args(values, line)?;
            return Ok(val(format!("{}.{name}({})", self.world.block, codes.join(", ")), Ty::Foreign, ATOM));
        }
        // An object in braces given where the parameter is of an
        // interface is an object of that interface.
        let mut values = Vec::new();
        for (arg, param) in args.iter().zip(&func.params) {
            if matches!(arg.kind, E::Spread(_)) {
                return keep(line, "`...` in a call");
            }
            let want = match param.ann.as_ref().map(|ann| from_annotation(ann, &self.world.interfaces)) {
                Some(class @ Ty::Class(_)) => class,
                _ => Ty::Unknown,
            };
            values.push(self.expr_to(arg, &want)?);
        }
        let mut codes = Vec::new();
        for (at, value) in values.into_iter().enumerate() {
            let key = format!("p:{}:{at}", info.key);
            if value.ty == Ty::Foreign {
                return keep(line, format!("a value of the JavaScript that is kept given to `{name}`"));
            }
            self.give(&key, &value.ty, &format!("the parameter `{}` of `{name}`", param_name(&func.params[at])), line)?;
            let ty = self.known_at(&key, line)?;
            let ty = join(&ty, &value.ty).unwrap_or(ty);
            codes.push(self.store(value, &ty, line)?);
        }
        let ret = self.known_at(&format!("r:{}", info.key), line)?;
        let ret = if ret == Ty::Unknown && !returns_value(&func) { Ty::Void } else { ret };
        Ok(val(format!("{}({})", self.world.zeno_name(name), codes.join(", ")), ret, ATOM))
    }

    fn builtin(&mut self, name: &str, args: &[Expr], line: usize) -> Kept<Val> {
        match (name, args.len()) {
            ("String", 1) => {
                let value = self.expr(&args[0])?;
                self.text_of(value, line)
            }
            ("Number", 1) | ("parseFloat", 1) => {
                let value = self.expr(&args[0])?;
                match value.ty {
                    Ty::Str => Ok(val(format!("float({})", value.code), Ty::Float, ATOM)),
                    Ty::Int | Ty::Float | Ty::Num if name == "Number" => Ok(value),
                    Ty::Unknown => later(line, "a value whose type is not known yet"),
                    other => keep(line, format!("`{name}` of {}", described(&other))),
                }
            }
            ("parseInt", 1) | ("parseInt", 2) => {
                if args.len() == 2 && !matches!(args[1].kind, E::Num(n, true) if n == 10.0) {
                    return keep(line, "`parseInt` in a base other than 10");
                }
                let value = self.expr(&args[0])?;
                match value.ty {
                    Ty::Str => {
                        let name = self.helper(Helper::ParseInt);
                        Ok(val(format!("{name}({})", value.code), Ty::Int, ATOM))
                    }
                    Ty::Unknown => later(line, "a value whose type is not known yet"),
                    other => keep(line, format!("`parseInt` of {}", described(&other))),
                }
            }
            ("Boolean", 1) => self.cond(&args[0]),
            _ => keep(line, format!("`{name}`, which is not a function the converter knows")),
        }
    }

    fn method(&mut self, object: &Expr, method: &str, args: &[Expr], line: usize) -> Kept<Val> {
        if let E::Name(base) = &object.kind {
            if matches!(self.find(base), Place::Unknown) {
                return self.static_call(base, method, args, line);
            }
        }
        // `process.argv.slice(2)`.
        if is_argv(object) {
            if method == "slice" && args.len() == 1 && matches!(args[0].kind, E::Num(n, true) if n == 2.0) {
                self.imports.insert("program");
                return Ok(val("program.arguments()", Ty::List(Box::new(Ty::Str)), ATOM));
            }
            return keep(line, "`process.argv` in a way other than `process.argv.slice(2)`");
        }
        let on = self.expr(object)?;
        match on.ty.clone() {
            Ty::Str => self.text_method(on, method, args, line),
            Ty::List(item) => self.list_method(on, object, *item, method, args, line),
            Ty::Dict(key, value) => self.map_method(on, *key, *value, method, args, line),
            Ty::Set(item) => self.set_method(on, *item, method, args, line),
            Ty::Int | Ty::Float | Ty::Num => self.number_method(on, method, args, line),
            Ty::Class(class) => {
                let Some(info) = self.world.classes.get(&class) else {
                    return keep(line, format!("`.{method}()` of an object of `{class}`"));
                };
                let Some(func) = info.methods.get(method).cloned() else {
                    return keep(line, format!("`.{method}()`, which the class `{class}` has no method for"));
                };
                let info = FnInfo { unit: info.unit, func, key: format!("{class}.{method}") };
                let mut called = self.call_function(&info, method, args, line)?;
                let prefix = format!("{}(", self.world.zeno_name(method));
                called.code = format!("{}.{method}({}", on.at(ATOM), &called.code[prefix.len()..]);
                Ok(called)
            }
            // Zeno's text or list has a method of this name that does
            // otherwise than JavaScript's (`replace` changes every match),
            // so the call stays with the kept code (audit
            // convert-js-java-5).
            Ty::Foreign if SAME_NAMED.contains(&method) => {
                keep(line, format!("`.{method}()` of a value of the JavaScript that is kept: if it comes to Zeno as a text or a list, Zeno's own `{method}` would run"))
            }
            Ty::Foreign => {
                let values = self.args(args, line)?;
                let codes = self.foreign_args(values, line)?;
                Ok(val(format!("{}.{method}({})", on.at(ATOM), codes.join(", ")), Ty::Foreign, ATOM))
            }
            Ty::Unknown => later(line, "a value whose type is not known yet"),
            other => keep(line, format!("`.{method}()` of {}", described(&other))),
        }
    }

    fn static_call(&mut self, base: &str, method: &str, args: &[Expr], line: usize) -> Kept<Val> {
        match (base, method) {
            ("console", "log") => keep(line, "`console.log` inside a value"),
            ("Math", _) => self.math(method, args, line),
            ("Array", "from") if args.len() == 1 => {
                let on = self.expr(&args[0])?;
                match on.ty.clone() {
                    Ty::Set(item) => Ok(val(format!("{}.items()", on.at(ATOM)), Ty::List(item), ATOM)),
                    Ty::Unknown => later(line, "a value whose type is not known yet"),
                    other => keep(line, format!("`Array.from` of {}", described(&other))),
                }
            }
            ("String", "fromCharCode") if args.len() == 1 => {
                let value = self.expr(&args[0])?;
                if value.ty != Ty::Int {
                    return self.not_whole(&value, "`String.fromCharCode`", line);
                }
                Ok(val(format!("char({})", value.code), Ty::Str, ATOM))
            }
            ("Object", "keys") | ("Object", "values") if args.len() == 1 => {
                let value = self.expr(&args[0])?;
                match value.ty {
                    Ty::Dict(..) => keep(line, format!("`Object.{method}` of a `Map`")),
                    _ => keep(line, format!("`Object.{method}`")),
                }
            }
            _ => keep(line, format!("`{base}.{method}`")),
        }
    }

    fn math(&mut self, method: &str, args: &[Expr], line: usize) -> Kept<Val> {
        let values = self.args(args, line)?;
        if let Some(value) = values.iter().find(|value| !is_number(&value.ty)) {
            if value.ty == Ty::Unknown {
                return later(line, "a value whose type is not known yet");
            }
            return keep(line, format!("`Math.{method}` of {}", described(&value.ty)));
        }
        let one = values.len() == 1;
        let first = values.first().cloned();
        match method {
            "floor" | "ceil" | "trunc" | "round" if one => {
                let value = first.unwrap();
                if value.ty == Ty::Int {
                    return Ok(value);
                }
                // `Math.floor(a / b)` of whole numbers is `a // b`.
                if method == "floor" {
                    if let E::Binary("/", a, b) = &args[0].kind {
                        let a = self.expr(a)?;
                        let b = self.expr(b)?;
                        if a.ty == Ty::Int && b.ty == Ty::Int {
                            return Ok(val(format!("{} // {}", a.at(MUL), b.at(MUL + 1)), Ty::Int, MUL));
                        }
                    }
                }
                self.imports.insert("math");
                Ok(match method {
                    "floor" => val(format!("math.floor({})", value.code), Ty::Int, ATOM),
                    "ceil" => val(format!("math.ceil({})", value.code), Ty::Int, ATOM),
                    "trunc" => val(format!("int({})", value.code), Ty::Int, ATOM),
                    _ => val(format!("math.floor({} + 0.5)", value.at(ADD)), Ty::Int, ATOM),
                })
            }
            "abs" if one => {
                let value = first.unwrap();
                let mut v = val(format!("abs({})", value.code), value.ty.clone(), ATOM);
                v.nonneg = value.ty == Ty::Int;
                Ok(v)
            }
            "max" | "min" if values.len() >= 2 => {
                let all_int = values.iter().all(|value| value.ty == Ty::Int);
                let ty = if all_int { Ty::Int } else { Ty::Float };
                let mut codes = Vec::new();
                for value in values {
                    codes.push(self.store(value, &ty, line)?);
                }
                Ok(val(format!("{method}({})", codes.join(", ")), ty, ATOM))
            }
            "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "exp" | "log" | "log2" | "log10" | "sinh" | "cosh" | "tanh" if one => {
                let value = first.unwrap();
                self.imports.insert("math");
                let code = self.store(value, &Ty::Float, line)?;
                Ok(val(format!("math.{method}({code})"), Ty::Float, ATOM))
            }
            "atan2" | "hypot" if values.len() == 2 => {
                self.imports.insert("math");
                let mut codes = Vec::new();
                for value in values {
                    codes.push(self.store(value, &Ty::Float, line)?);
                }
                Ok(val(format!("math.{method}({})", codes.join(", ")), Ty::Float, ATOM))
            }
            "pow" if values.len() == 2 => {
                let (a, b) = (values[0].clone(), values[1].clone());
                if a.ty == Ty::Int && b.ty == Ty::Int && b.nonneg && b.literal {
                    return Ok(val(format!("{} ** {}", a.at(POW + 1), b.at(POW)), Ty::Int, POW));
                }
                let base = if a.ty == Ty::Int { format!("float({})", a.code) } else { a.at(POW + 1) };
                Ok(val(format!("{base} ** {}", b.at(POW)), Ty::Float, POW))
            }
            "imul" if values.len() == 2 => {
                if values.iter().any(|value| value.ty != Ty::Int) {
                    return keep(line, "`Math.imul` of numbers that may not be whole");
                }
                let a = self.as_i32(&values[0]);
                let b = self.as_i32(&values[1]);
                let name = self.helper(Helper::Int32);
                let mut v = val(format!("{name}({} * {})", wrap(&a, MUL), wrap(&b, MUL + 1)), Ty::Int, ATOM);
                v.i32 = true;
                Ok(v)
            }
            "random" => keep(line, "`Math.random`: Zeno's random numbers are not JavaScript's"),
            _ => keep(line, format!("`Math.{method}` with {} values", args.len())),
        }
    }

    fn number_method(&mut self, on: Val, method: &str, args: &[Expr], line: usize) -> Kept<Val> {
        match (method, args.len()) {
            ("toString", 0) => self.text_of(on, line),
            ("toString", 1) => {
                let spec = match args[0].kind {
                    E::Num(n, _) if n == 16.0 => "x",
                    E::Num(n, _) if n == 2.0 => "b",
                    _ => return keep(line, "`toString` in a base other than 2 or 16 written in the file"),
                };
                if on.ty != Ty::Int {
                    if on.ty == Ty::Unknown {
                        return later(line, "a value whose type is not known yet");
                    }
                    return keep(line, format!("`toString` of {} in another base", described(&on.ty)));
                }
                Ok(val(format!("f\"{{{}:{spec}}}\"", on.code), Ty::Str, ATOM))
            }
            ("toFixed", 1) => {
                let E::Num(digits, true) = args[0].kind else {
                    return keep(line, "`toFixed` with a number of digits that is not written in the file");
                };
                let code = self.store(on, &Ty::Float, line)?;
                self.note(Note::JsFixed, line);
                if code.contains(['"', '{', '}']) {
                    return keep(line, "`toFixed` of a value Zeno cannot put inside an f-string");
                }
                Ok(val(format!("f\"{{{code}:.{}f}}\"", digits as i64), Ty::Str, ATOM))
            }
            _ => keep(line, format!("`.{method}()` of a number")),
        }
    }

    fn text_method(&mut self, on: Val, method: &str, args: &[Expr], line: usize) -> Kept<Val> {
        let values = self.args(args, line)?;
        let kinds: Vec<Ty> = values.iter().map(|value| value.ty.clone()).collect();
        if kinds.contains(&Ty::Unknown) {
            return later(line, "a value whose type is not known yet");
        }
        let on_code = on.at(ATOM);
        let codes: Vec<String> = values.iter().map(|value| value.code.clone()).collect();
        let text = |code: String| Ok(val(code, Ty::Str, ATOM));
        match (method, kinds.as_slice()) {
            ("toUpperCase", []) | ("toLowerCase", []) => {
                self.note(Note::JsLetters, line);
                text(format!("{on_code}.{}()", if method == "toUpperCase" { "upper" } else { "lower" }))
            }
            ("trim", []) => text(format!("{on_code}.strip()")),
            ("includes", [Ty::Str]) => Ok(val(format!("{} in {}", values[0].at(CMP + 1), on.at(CMP + 1)), Ty::Bool, CMP)),
            ("startsWith", [Ty::Str]) => Ok(val(format!("{on_code}.starts_with({})", codes[0]), Ty::Bool, ATOM)),
            ("endsWith", [Ty::Str]) => Ok(val(format!("{on_code}.ends_with({})", codes[0]), Ty::Bool, ATOM)),
            ("indexOf", [Ty::Str]) => {
                let name = self.helper(Helper::IndexOf);
                Ok(val(format!("{name}({}, {})", on.code, codes[0]), Ty::Int, ATOM))
            }
            ("split", [Ty::Str]) if !matches!(&args[0].kind, E::Str(s) if s.is_empty()) => {
                if !values[0].literal {
                    return keep(line, "`split` by a text that may be empty");
                }
                Ok(val(format!("{on_code}.split({})", codes[0]), Ty::List(Box::new(Ty::Str)), ATOM))
            }
            ("replaceAll", [Ty::Str, Ty::Str]) if values[0].literal && values[0].code != "\"\"" => text(format!("{on_code}.replace({}, {})", codes[0], codes[1])),
            // Only a replacement written out with no `$`: one held in a
            // variable may hold `$$` or `$&`, which JavaScript reads
            // (audit convert-js-java-19).
            ("replace", [Ty::Str, Ty::Str]) if matches!(args[1].kind, E::Str(ref s) if !s.contains('$')) => {
                let name = self.helper(Helper::ReplaceFirst);
                text(format!("{name}({}, {}, {})", on.code, codes[0], codes[1]))
            }
            ("repeat", [Ty::Int]) => {
                let name = self.helper(Helper::Repeat);
                text(format!("{name}({}, {})", on.code, codes[0]))
            }
            ("padStart", [Ty::Int]) | ("padEnd", [Ty::Int]) | ("padStart", [Ty::Int, Ty::Str]) | ("padEnd", [Ty::Int, Ty::Str]) => {
                let helper = if method == "padStart" { Helper::PadStart } else { Helper::PadEnd };
                let name = self.helper(helper);
                let fill = match codes.get(1) {
                    Some(fill) => fill.clone(),
                    None => self.string(" ", line)?.code,
                };
                text(format!("{name}({}, {}, {fill})", on.code, codes[0]))
            }
            ("charAt", [Ty::Int]) => {
                let name = self.helper(Helper::CharAt);
                text(format!("{name}({}, {})", on.code, codes[0]))
            }
            ("charCodeAt", [Ty::Int]) => Ok(val(format!("{on_code}[{}].code()", codes[0]), Ty::Int, ATOM)),
            ("toString", []) => Ok(on),
            ("slice", _) | ("substring", _) => {
                let v = self.slice(on, &args.iter().collect::<Vec<_>>(), &values, method, line)?;
                Ok(v)
            }
            _ => keep(line, format!("`.{method}()` of a text, with these values")),
        }
    }

    /// `slice` cuts off at the ends, as JavaScript does; Zeno raises an
    /// error. So each end is held to the length.
    fn slice(&mut self, on: Val, args: &[&Expr], values: &[Val], method: &str, line: usize) -> Kept<Val> {
        if values.iter().any(|value| value.ty != Ty::Int) {
            return keep(line, format!("`{method}` at a place that may not be a whole number"));
        }
        if !values.is_empty() && !is_plain(&on.code) {
            return keep(line, format!("`{method}` of something that is not a name: JavaScript cuts it off at the ends, and to do the same Zeno must ask its length"));
        }
        let length = format!("len({})", on.code);
        let mut bounds = Vec::new();
        for (value, arg) in values.iter().zip(args) {
            if let E::Num(n, true) = arg.kind {
                if n < 0.0 && method == "slice" {
                    bounds.push(format!("max({length} - {}, 0)", -n as i64));
                    continue;
                }
                if n <= 0.0 {
                    bounds.push("0".into());
                    continue;
                }
            }
            if !value.nonneg {
                return keep(line, format!("`{method}` at a place that may be below zero"));
            }
            bounds.push(format!("min({}, {length})", value.code));
        }
        let code = match bounds.as_slice() {
            [] => format!("{}.slice(0)", on.at(ATOM)),
            [from] => format!("{}.slice({from})", on.at(ATOM)),
            [from, to] => {
                if method == "substring" {
                    return keep(line, "`substring` of two places, which it may turn round");
                }
                format!("{}.slice({from}, max({from}, {to}))", on.at(ATOM))
            }
            _ => return keep(line, format!("`{method}` with more than two values")),
        };
        Ok(val(code, on.ty, ATOM))
    }

    fn list_method(&mut self, on: Val, object: &Expr, item: Ty, method: &str, args: &[Expr], line: usize) -> Kept<Val> {
        let on_code = on.at(ATOM);
        match (method, args.len()) {
            ("includes", 1) => {
                let value = self.expr(&args[0])?;
                if !matches!(item, Ty::Int | Ty::Str | Ty::Bool) || value.ty != item {
                    if item == Ty::Unknown {
                        return later(line, "an array whose items are not known yet");
                    }
                    return keep(line, format!("`includes` of {} in an array of {}", described(&value.ty), described(&item)));
                }
                Ok(val(format!("{} in {}", value.at(CMP + 1), on.at(CMP + 1)), Ty::Bool, CMP))
            }
            ("join", 0) | ("join", 1) => {
                let sep = match args.first() {
                    Some(arg) => {
                        let value = self.expr(arg)?;
                        if value.ty != Ty::Str {
                            return keep(line, "`join` by something that is not a text");
                        }
                        value.code
                    }
                    None => "\",\"".to_string(),
                };
                match item {
                    Ty::Str => Ok(val(format!("{on_code}.join({sep})"), Ty::Str, ATOM)),
                    Ty::Int | Ty::Bool => Ok(val(format!("{on_code}.map(function(x) {{ return str(x) }}).join({sep})"), Ty::Str, ATOM)),
                    Ty::Float | Ty::Num => {
                        let name = self.helper(Helper::NumberText);
                        Ok(val(format!("{on_code}.map(function(x) {{ return {name}(x) }}).join({sep})"), Ty::Str, ATOM))
                    }
                    Ty::Unknown => later(line, "an array whose items are not known yet"),
                    other => keep(line, format!("`join` of an array of {}", described(&other))),
                }
            }
            ("pop", 0) => {
                if item == Ty::Unknown {
                    return later(line, "an array whose items are not known yet");
                }
                Ok(val(format!("{on_code}.pop()"), item, ATOM))
            }
            ("shift", 0) => {
                if item == Ty::Unknown {
                    return later(line, "an array whose items are not known yet");
                }
                Ok(val(format!("{on_code}.pop(0)"), item, ATOM))
            }
            ("slice", _) => {
                let values = self.args(args, line)?;
                self.slice(on, &args.iter().collect::<Vec<_>>(), &values, "slice", line)
            }
            ("concat", 1) => {
                let other = self.expr(&args[0])?;
                let ty = join(&on.ty, &other.ty).ok_or_else(|| Keep { line, why: format!("`concat` of {} to {}", described(&other.ty), described(&on.ty)) })?;
                if !matches!(other.ty, Ty::List(_)) {
                    return keep(line, "`concat` of something that is not an array");
                }
                Ok(val(format!("{} + {}", on.at(ADD), other.at(ADD + 1)), ty, ADD))
            }
            ("map", 1) | ("filter", 1) => {
                let (param, body) = self.callback(&args[0], 1, line)?;
                if item == Ty::Unknown {
                    return later(line, "an array whose items are not known yet");
                }
                let item_type = zeno_type(&item).ok_or_else(|| Keep { line, why: format!("`{method}` of an array of {}", described(&item)) })?;
                self.push_scope();
                let local = self.declare(&param[0], line)?;
                self.learn.give(&local.key, &item, "the parameter");
                let saved_quote = self.quote;
                let result = if method == "filter" { self.cond(&body) } else { self.expr(&body) };
                self.quote = saved_quote;
                self.pop_scope();
                let result = result?;
                if result.code.contains('\n') {
                    return keep(line, format!("the function given to `{method}`"));
                }
                if method == "filter" {
                    return Ok(val(format!("{on_code}.filter(function({}: {item_type}) -> bool {{ return {} }})", local.zname, result.code), on.ty, ATOM));
                }
                if has_unknown(&result.ty) && !self.world.final_round {
                    return later(line, "what the function given to `map` gives back");
                }
                let result_type = zeno_type(&result.ty).ok_or_else(|| Keep { line, why: format!("`map` to {}", described(&result.ty)) })?;
                Ok(val(format!("{on_code}.map(function({}: {item_type}) -> {result_type} {{ return {} }})", local.zname, result.code), Ty::List(Box::new(result.ty)), ATOM))
            }
            ("reduce", 2) => {
                let (params, body) = self.callback(&args[0], 2, line)?;
                // `(a, x) => a + x` from 0: the sum.
                let is_sum = matches!(&body.kind, E::Binary("+", a, b) if matches!(&a.kind, E::Name(n) if *n == params[0]) && matches!(&b.kind, E::Name(n) if *n == params[1]));
                let start = self.expr(&args[1])?;
                if is_sum && is_number(&item) && start.literal && start.code.trim_end_matches(".0") == "0" {
                    let ty = join(&item, &start.ty).unwrap_or(Ty::Float);
                    if ty == Ty::Float && item == Ty::Int {
                        return Ok(val(format!("float(sum({}))", on.code), ty, ATOM));
                    }
                    return Ok(val(format!("sum({})", on.code), ty, ATOM));
                }
                keep(line, "`reduce` other than a sum from 0")
            }
            ("indexOf", 1) => {
                if item == Ty::Unknown {
                    return later(line, "an array whose items are not known yet");
                }
                if !matches!(item, Ty::Int | Ty::Str | Ty::Bool) {
                    return keep(line, format!("`indexOf` of an array of {}: JavaScript compares them otherwise than Zeno", described(&item)));
                }
                let value = self.expr_to(&args[0], &item)?;
                if value.ty != item {
                    return keep(line, format!("`indexOf` of {} in an array of {}", described(&value.ty), described(&item)));
                }
                let name = self.helper(Helper::IndexIn);
                Ok(val(format!("{name}({}, {})", on.code, value.code), Ty::Int, ATOM))
            }
            ("push", _) | ("unshift", _) | ("sort", _) | ("reverse", 0) | ("forEach", 1) => keep(line, format!("the value `{method}` gives back")),
            _ => {
                let _ = object;
                keep(line, format!("`.{method}()` of an array, with these values"))
            }
        }
    }

    /// An arrow function given to `map` and the like: its parameters and
    /// the one value it gives back.
    fn callback(&self, arg: &Expr, count: usize, line: usize) -> Kept<(Vec<String>, Expr)> {
        let E::Func(func) = &arg.kind else {
            return keep(line, "a function given by name where the converter writes the function out");
        };
        if func.params.len() != count || func.is_async || func.generator {
            return keep(line, format!("a function with {} parameters, where the converter knows how to write one with {count}", func.params.len()));
        }
        let mut names = Vec::new();
        for param in &func.params {
            match (&param.pattern, &param.default, param.rest) {
                (Pattern::Name(name), None, false) => names.push(name.clone()),
                _ => return keep(line, "a parameter that is not a plain name"),
            }
        }
        let body = match &func.body {
            Body::Expr(value) => (**value).clone(),
            Body::Block(stmts) => match stmts.as_slice() {
                [Stmt { kind: S::Return(Some(value)), .. }] => value.clone(),
                _ => return keep(line, "a function given to an array method, with more than one value it gives back"),
            },
        };
        Ok((names, body))
    }

    fn map_method(&mut self, on: Val, key: Ty, value: Ty, method: &str, args: &[Expr], line: usize) -> Kept<Val> {
        match (method, args.len()) {
            ("has", 1) => {
                let k = self.expr(&args[0])?;
                if key == Ty::Unknown {
                    return later(line, "a `Map` whose keys are not known yet");
                }
                let k = self.store(k, &key, line)?;
                Ok(val(format!("{k} in {}", on.at(CMP + 1)), Ty::Bool, CMP))
            }
            ("get", 1) => {
                let k = self.expr(&args[0])?;
                if key == Ty::Unknown || value == Ty::Unknown {
                    return later(line, "a `Map` whose keys or values are not known yet");
                }
                let k = self.store(k, &key, line)?;
                Ok(val(format!("{}[{k}]", on.at(ATOM)), value, ATOM))
            }
            _ => keep(line, format!("`.{method}()` of a `Map`, with these values")),
        }
    }

    /// `s.has(x)` of a `Set`, written with the module `sets` (143.1).
    fn set_method(&mut self, on: Val, item: Ty, method: &str, args: &[Expr], line: usize) -> Kept<Val> {
        match (method, args.len()) {
            ("has", 1) => {
                let x = self.expr_to(&args[0], &item)?;
                if item == Ty::Unknown {
                    return later(line, "a `Set` whose items are not known yet");
                }
                let x = self.store(x, &item, line)?;
                Ok(val(format!("{}.has({x})", on.at(ATOM)), Ty::Bool, ATOM))
            }
            _ => keep(line, format!("`.{method}()` of a `Set`, with these values")),
        }
    }

    /// `s.add(x)` and `s.delete(x)` as statements.
    fn set_stmt(&mut self, on: Val, object: &Expr, item: Ty, method: &str, args: &[Expr], line: usize) -> Kept<()> {
        match (method, args.len()) {
            ("add", 1) | ("delete", 1) => {
                let x = self.expr_to(&args[0], &item)?;
                if x.ty == Ty::Foreign {
                    return keep(line, "a value of the JavaScript that is kept, put in a `Set` of Zeno");
                }
                if x.ty == Ty::Num && !self.world.final_round {
                    return later(line, "a number that may yet be whole");
                }
                if !matches!(x.ty, Ty::Int | Ty::Str) {
                    return keep(line, format!("a `Set` of {}", described(&x.ty)));
                }
                if method == "add" {
                    if let Some((place, what)) = self.place_key(object) {
                        self.give(&place, &Ty::Set(Box::new(x.ty.clone())), &what, line)?;
                    }
                }
                if item == Ty::Unknown {
                    return later(line, "a `Set` whose items are not known yet");
                }
                let x = self.store(x, &item, line)?;
                let zeno = if method == "add" { "add" } else { "remove" };
                self.line(format!("{}.{zeno}({x})", on.at(ATOM)));
                Ok(())
            }
            ("clear", 0) => {
                self.line(format!("{}.clear()", on.at(ATOM)));
                Ok(())
            }
            _ => {
                let v = self.set_method(on, item, method, args, line)?;
                self.line(v.code);
                Ok(())
            }
        }
    }

    fn new_object(&mut self, callee: &Expr, args: &[Expr], want: &Ty, line: usize) -> Kept<Val> {
        let E::Name(name) = &callee.kind else {
            return keep(line, "`new` of something that is not a name");
        };
        match name.as_str() {
            "Map" if args.is_empty() => {
                let ty = match want {
                    Ty::Dict(..) => want.clone(),
                    _ => Ty::Dict(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
                };
                return Ok(val("[:]", ty, ATOM));
            }
            "Set" if args.is_empty() => {
                self.imports.insert("sets");
                let ty = match want {
                    Ty::Set(_) => want.clone(),
                    _ => Ty::Set(Box::new(Ty::Unknown)),
                };
                return Ok(val("sets.empty()", ty, ATOM));
            }
            "Set" if args.len() == 1 => {
                let items = self.expr(&args[0])?;
                let Ty::List(item) = items.ty.clone() else {
                    if items.ty == Ty::Unknown {
                        return later(line, "a value whose type is not known yet");
                    }
                    return keep(line, format!("`new Set` of {}", described(&items.ty)));
                };
                if !matches!(*item, Ty::Int | Ty::Str) {
                    return keep(line, format!("a `Set` of {}", described(&item)));
                }
                if items.code == "[]" {
                    return keep(line, "`new Set([])`, where Zeno needs to know the type of the items");
                }
                self.imports.insert("sets");
                return Ok(val(format!("sets.of({})", items.code), Ty::Set(item), ATOM));
            }
            "Array" if args.len() == 1 => return keep(line, "`new Array(n)` other than with `.fill`"),
            _ => {}
        }
        if let Some(info) = self.world.classes.get(name).cloned() {
            if self.world.is_kept(info.unit) {
                let values = self.args(args, line)?;
                let codes = self.foreign_args(values, line)?;
                self.imports.insert("node");
                let mut all = vec![format!("{}.{name}", self.world.block)];
                all.extend(codes);
                return Ok(val(format!("node.new({})", all.join(", ")), Ty::Foreign, ATOM));
            }
            if args.len() != info.ctor.len() {
                return keep(line, format!("`new {name}` with {} values, where its constructor has {} parameters", args.len(), info.ctor.len()));
            }
            let mut codes = Vec::new();
            for (arg, field) in args.iter().zip(&info.ctor) {
                let key = format!("f:{name}:{field}");
                let want = self.known_at(&key, line)?;
                let saved = self.hint.take();
                self.hint = Some(field.clone());
                let value = self.expr_to(arg, &want);
                self.hint = saved;
                let value = value?;
                if value.ty == Ty::Foreign {
                    return keep(line, format!("a value of the JavaScript that is kept, for the field `{field}`"));
                }
                self.give(&key, &value.ty, &format!("the field `{field}` of `{name}`"), line)?;
                let ty = join(&self.known_at(&key, line)?, &value.ty).unwrap_or(value.ty.clone());
                codes.push(self.store(value, &ty, line)?);
            }
            return Ok(val(format!("{}({})", self.world.zeno_name(name), codes.join(", ")), Ty::Class(name.clone()), ATOM));
        }
        if self.world.unread_classes.contains_key(name) || matches!(self.find(name), Place::Kept(_)) {
            let values = self.args(args, line)?;
            let codes = self.foreign_args(values, line)?;
            self.imports.insert("node");
            let mut all = vec![format!("{}.{name}", self.world.block)];
            all.extend(codes);
            return Ok(val(format!("node.new({})", all.join(", ")), Ty::Foreign, ATOM));
        }
        keep(line, format!("`new {name}`"))
    }

    // -------------------------------------------------------------- Statements

    pub fn stmts(&mut self, stmts: &[Stmt]) -> Kept<()> {
        for stmt in stmts {
            self.stmt(stmt)?;
        }
        Ok(())
    }

    fn block(&mut self, stmts: &[Stmt]) -> Kept<()> {
        self.depth += 1;
        self.push_scope();
        let done = self.stmts(stmts);
        self.pop_scope();
        self.depth -= 1;
        done
    }

    pub fn stmt(&mut self, stmt: &Stmt) -> Kept<()> {
        let line = stmt.line;
        self.comments_to(line);
        match &stmt.kind {
            S::Var(kind, decls) => {
                if *kind == Decl::Var && self.scopes.len() > self.top_scopes {
                    return keep(line, "`var` inside a block, which JavaScript gives to the whole function, and a `let` of Zeno to its block");
                }
                for decl in decls {
                    self.declaration(decl, line)?;
                }
                Ok(())
            }
            S::Expr(e) => self.expr_stmt(e, line),
            S::If(test, then, other) => {
                let test = self.cond(test)?;
                self.line(format!("if {} {{", test.code));
                self.block(then)?;
                let mut other = other.as_deref();
                loop {
                    match other {
                        None => break,
                        Some([Stmt { kind: S::If(test, then, rest), line }]) => {
                            self.comments_to(*line);
                            let test = self.cond(test)?;
                            self.line(format!("}} else if {} {{", test.code));
                            self.block(then)?;
                            other = rest.as_deref();
                        }
                        Some(stmts) => {
                            self.line("} else {");
                            self.block(stmts)?;
                            break;
                        }
                    }
                }
                self.line("}");
                Ok(())
            }
            S::While(test, body) => {
                let test = self.cond(test)?;
                self.line(format!("while {} {{", test.code));
                self.loop_body(body, Vec::new())?;
                self.line("}");
                Ok(())
            }
            S::DoWhile(body, test) => {
                if has_continue(body) {
                    return keep(line, "`continue` inside `do ... while`");
                }
                self.line("while true {");
                self.depth += 1;
                self.push_scope();
                self.loops.push(Vec::new());
                let done = self.stmts(body);
                self.loops.pop();
                self.pop_scope();
                done?;
                let test = self.cond(test)?;
                self.line(format!("if not {} {{", test.at(NOT)));
                self.line("    break");
                self.line("}");
                self.depth -= 1;
                self.line("}");
                Ok(())
            }
            S::For(init, test, update, body) => self.for_loop(init.as_deref(), test.as_ref(), update.as_ref(), body, line),
            S::ForOf(_, pattern, list, body) => self.for_of(pattern, list, body, line),
            S::ForIn(..) => keep(line, "`for ... in`"),
            S::Return(value) => self.return_stmt(value.as_ref(), line),
            S::Break(None) => {
                if self.loops.is_empty() {
                    return keep(line, "`break` outside a loop");
                }
                self.line("break");
                Ok(())
            }
            S::Continue(None) => {
                let Some(update) = self.loops.last().cloned() else {
                    return keep(line, "`continue` outside a loop");
                };
                for text in update {
                    self.line(text);
                }
                self.line("continue");
                Ok(())
            }
            S::Break(Some(_)) | S::Continue(Some(_)) => keep(line, "a label"),
            S::Throw(value) => {
                let E::New(callee, args) = &value.kind else {
                    return keep(line, "`throw` of something other than `new Error(...)`");
                };
                if !matches!(&callee.kind, E::Name(name) if name == "Error") || args.len() != 1 {
                    return keep(line, "`throw` of something other than `new Error(...)`");
                }
                let message = self.expr(&args[0])?;
                if message.ty != Ty::Str {
                    return keep(line, "an error with a message that is not a text");
                }
                self.line(format!("raise Error({})", message.code));
                Ok(())
            }
            S::Try(body, catch, finally) => {
                if finally.is_some() {
                    return keep(line, "`finally`, which Zeno does not have");
                }
                let Some((binding, handler)) = catch else {
                    return keep(line, "`try` with no `catch`");
                };
                self.line("try {");
                self.block(body)?;
                self.note(Note::JsCatches, line);
                self.push_scope();
                let name = match binding {
                    Some(Pattern::Name(name)) => {
                        let local = self.declare(name, line)?;
                        self.learn.give(&local.key, &Ty::Error, "the error");
                        local.zname
                    }
                    None => self.temp("error"),
                    Some(_) => return keep(line, "`catch` with a pattern"),
                };
                self.line(format!("}} except Error as {name} {{"));
                self.depth += 1;
                let done = self.stmts(handler);
                self.depth -= 1;
                self.pop_scope();
                done?;
                self.line("}");
                Ok(())
            }
            S::Switch(value, cases) => self.switch(value, cases, line),
            S::Block(_) => keep(line, "a block on its own"),
            S::Function(_) => keep(line, "a function inside a function"),
            S::Class(_) => keep(line, "a class inside a function"),
            S::Empty => Ok(()),
            S::Import(..) => keep(line, "an `import`"),
            S::Interface(..) | S::TypeAlias(..) => Ok(()),
            S::Other(what) => keep(line, what.clone()),
        }
    }

    fn loop_body(&mut self, body: &[Stmt], update: Vec<String>) -> Kept<()> {
        self.depth += 1;
        self.push_scope();
        self.loops.push(update.clone());
        let done = self.stmts(body);
        self.loops.pop();
        self.pop_scope();
        done?;
        if !ends_flow(body) {
            for text in update {
                self.line(text);
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn declaration(&mut self, decl: &Declarator, line: usize) -> Kept<()> {
        let Pattern::Name(name) = &decl.target else {
            return keep(line, "a pattern, `[a, b] = ...` or `{a, b} = ...`");
        };
        let Some(init) = &decl.init else {
            return keep(line, format!("`{name}` declared without a value: it is `undefined` until it is given one, and Zeno has no such value"));
        };
        let ann = decl.ann.as_ref().map(|ann| from_annotation(ann, &self.world.interfaces));
        let mutable = self.assigned.contains(name) || (self.func.is_empty() && self.scopes.len() == 1 && self.world.globals.get(name).is_some_and(|global| global.changed));
        // `const xs = new Array(n).fill(v)`.
        if let Some(code) = self.filled(init, line)? {
            let local = self.declare(name, line)?;
            self.give(&local.key, &code.ty, &format!("`{name}`"), line)?;
            let word = if mutable { "var" } else { "let" };
            self.line(format!("{word} {} = {}", local.zname, code.code));
            return Ok(());
        }
        let key = if self.func.is_empty() && self.scopes.len() == 1 { format!("g:{name}") } else { format!("l:{}:{name}:{line}", self.func) };
        let want = {
            let known = self.known_at(&key, line)?;
            match &ann {
                Some(ann) => join(&known, ann).unwrap_or(known),
                None => known,
            }
        };
        let saved = self.hint.replace(name.clone());
        let value = self.expr_to(init, &want);
        self.hint = saved;
        let value = value?;
        let local = self.declare(name, line)?;
        if let Some(ann) = &ann {
            self.give(&local.key, ann, &format!("`{name}`"), line)?;
        }
        if value.ty == Ty::Foreign {
            if mutable {
                return keep(line, format!("`{name}` holds a value of the JavaScript that is kept, and is given others"));
            }
            self.line(format!("let {} = {}", local.zname, value.code));
            self.learn.give(&local.key, &Ty::Foreign, "it");
            return Ok(());
        }
        if value.ty == Ty::Void {
            return keep(line, format!("`{name}` given the value of a function that gives back nothing"));
        }
        self.give(&local.key, &value.ty, &format!("`{name}`"), line)?;
        let ty = self.known_at(&local.key, line)?;
        if has_unknown(&ty) {
            // An empty array or `Map`: what is put in it below says its
            // type, so the rest is written on, to learn it.
            if is_empty_value(&value.code) && !self.world.final_round {
                self.pending.get_or_insert(Keep { line, why: format!("{LATER}the type of `{name}`") });
                let word = if mutable { "var" } else { "let" };
                self.line(format!("{word} {} = {}", local.zname, value.code));
                return Ok(());
            }
            return later(line, format!("the type of `{name}`"));
        }
        let ty = settled(&ty);
        let shown = settled(&value.ty);
        let code = self.store(value.clone(), &ty, line)?;
        let annotation = if shown != ty || is_empty_value(&value.code) { format!(": {}", zeno_type(&ty).ok_or_else(|| Keep { line, why: format!("`{name}` holds {}", described(&ty)) })?) } else { String::new() };
        let word = if mutable { "var" } else { "let" };
        self.line(format!("{word} {}{annotation} = {code}", local.zname));
        Ok(())
    }

    /// `new Array(n).fill(v)` and `Array(n).fill(v)` of a number, a text
    /// or a boolean: `[v] * n`.
    fn filled(&mut self, e: &Expr, line: usize) -> Kept<Option<Val>> {
        let E::Call(callee, args) = &e.kind else { return Ok(None) };
        let E::Member(object, method) = &callee.kind else { return Ok(None) };
        if method != "fill" || args.len() != 1 {
            return Ok(None);
        }
        let count = match &object.kind {
            E::New(array, count) | E::Call(array, count) if matches!(&array.kind, E::Name(name) if name == "Array") && count.len() == 1 => &count[0],
            _ => return Ok(None),
        };
        let count = self.expr(count)?;
        if count.ty != Ty::Int {
            return self.not_whole(&count, "`new Array`", line);
        }
        let value = self.expr(&args[0])?;
        if !matches!(value.ty, Ty::Int | Ty::Float | Ty::Str | Ty::Bool) {
            return keep(line, format!("`fill` with {}", described(&value.ty)));
        }
        Ok(Some(val(format!("[{}] * {}", value.code, count.at(MUL + 1)), Ty::List(Box::new(value.ty)), MUL)))
    }

    fn return_stmt(&mut self, value: Option<&Expr>, line: usize) -> Kept<()> {
        if self.func.is_empty() {
            return keep(line, "`return` outside a function");
        }
        let key = format!("r:{}", self.func);
        let Some(value) = value else {
            self.line("return");
            return Ok(());
        };
        let want = self.known_at(&key, line)?;
        let want = match &self.ret {
            Some(ret) => join(&want, ret).unwrap_or(want),
            None => want,
        };
        let value = self.expr_to(value, &want)?;
        if value.ty == Ty::Foreign {
            return keep(line, "a value of the JavaScript that is kept, given back");
        }
        if value.ty == Ty::Void {
            return keep(line, "the value of a function that gives back nothing, given back");
        }
        self.give(&key, &value.ty, "what the function gives back", line)?;
        let ty = self.known_at(&key, line)?;
        let code = self.store(value, &ty, line)?;
        self.line(format!("return {code}"));
        Ok(())
    }

    fn expr_stmt(&mut self, e: &Expr, line: usize) -> Kept<()> {
        match &e.kind {
            E::Assign(op, target, value) => self.assign(op, target, value, line),
            E::Update(op, _, target) => {
                let place = self.place(target, line)?;
                if place.ty != Ty::Int && place.ty != Ty::Float {
                    if place.ty == Ty::Unknown {
                        return later(line, "a value whose type is not known yet");
                    }
                    return keep(line, format!("`{op}` of {}", described(&place.ty)));
                }
                let one = if place.ty == Ty::Float { "1.0" } else { "1" };
                self.line(format!("{} {}= {one}", place.code, if *op == "++" { "+" } else { "-" }));
                Ok(())
            }
            E::Call(callee, args) => self.call_stmt(callee, args, e, line),
            E::Other(what, items) if what == "the comma operator" => {
                for item in items {
                    self.expr_stmt(item, line)?;
                }
                Ok(())
            }
            E::Binary("&&", ..) | E::Binary("||", ..) | E::Cond(..) => keep(line, "a condition used as a statement"),
            _ => {
                let value = self.expr(e)?;
                let _ = value;
                keep(line, "a value that is worked out and not used")
            }
        }
    }

    /// A place a value is put in: a variable, a field, an item.
    fn place(&mut self, target: &Expr, line: usize) -> Kept<Val> {
        match &target.kind {
            E::Name(name) => match self.find(name) {
                Place::Local(local) => {
                    let ty = self.known_at(&local.key, line)?;
                    Ok(val(local.zname, ty, ATOM))
                }
                Place::Global(name) => {
                    let ty = self.known_at(&format!("g:{name}"), line)?;
                    Ok(val(self.world.zeno_name(&name), ty, ATOM))
                }
                Place::Kept(name) => keep(line, format!("a new value for `{name}`, which lives in the JavaScript that is kept")),
                Place::Unknown => keep(line, format!("`{name}`, which is not a variable the converter knows")),
            },
            E::Member(object, field) => {
                let on = self.expr(object)?;
                match &on.ty {
                    Ty::Class(class) => {
                        let ty = self.field_type(class, field, line)?;
                        Ok(val(format!("{}.{field}", on.at(ATOM)), ty, ATOM))
                    }
                    Ty::Unknown => later(line, "a value whose type is not known yet"),
                    other => keep(line, format!("a new value for `.{field}` of {}", described(other))),
                }
            }
            E::Index(object, index) => self.index(object, index, line),
            _ => keep(line, "a new value for something that is not a variable, a field or an item"),
        }
    }

    /// The key a place's type is learned by, if it has one.
    fn place_key(&self, target: &Expr) -> Option<(String, String)> {
        match &target.kind {
            E::Name(name) => match self.find(name) {
                Place::Local(local) => Some((local.key, format!("`{name}`"))),
                Place::Global(name) => Some((format!("g:{name}"), format!("`{name}`"))),
                _ => None,
            },
            E::Member(object, field) => {
                let class = match &object.kind {
                    E::This => self.class.clone(),
                    _ => None,
                };
                class.filter(|class| self.world.classes.contains_key(class)).map(|class| (format!("f:{class}:{field}"), format!("the field `{field}`")))
            }
            _ => None,
        }
    }

    fn assign(&mut self, op: &str, target: &Expr, value: &Expr, line: usize) -> Kept<()> {
        if let E::Index(object, index) = &target.kind {
            // `m[k] = v` is not a `Map`'s; an array's item.
            let on = self.expr(object)?;
            if let Ty::List(item) = &on.ty {
                if **item == Ty::Unknown {
                    if let Some((key, what)) = self.place_key(object) {
                        let v = self.expr(value)?;
                        self.give(&key, &Ty::List(Box::new(v.ty.clone())), &what, line)?;
                    }
                    return later(line, "an array whose items are not known yet");
                }
            }
            let _ = index;
        }
        // `xs[i] = v` of an array: a place just past the end adds an item,
        // as in JavaScript (audit convert-js-java-9).
        if let (E::Index(object, index), "=") = (&target.kind, op) {
            let on = self.expr(object)?;
            if let Ty::List(item) = on.ty.clone() {
                let at = self.expr(index)?;
                if at.ty == Ty::Int && !(at.literal && !at.nonneg) && *item != Ty::Unknown {
                    let v = self.expr_to(value, &item)?;
                    if v.ty == Ty::Foreign {
                        return keep(line, "a value of the JavaScript that is kept, put in a variable of Zeno");
                    }
                    let code = self.store(v, &item, line)?;
                    let name = self.helper(Helper::PutAt);
                    self.line(format!("{name}({}, {}, {code})", on.code, at.code));
                    return Ok(());
                }
            }
        }
        let key = self.place_key(target);
        let place = self.place(target, line)?;
        let v = self.expr_to(value, &place.ty)?;
        if v.ty == Ty::Foreign {
            return keep(line, "a value of the JavaScript that is kept, put in a variable of Zeno");
        }
        match op {
            "=" => {
                if let Some((key, what)) = &key {
                    self.give(key, &v.ty, what, line)?;
                }
                let ty = match &key {
                    Some((key, _)) => self.known_at(key, line)?,
                    None => place.ty.clone(),
                };
                if ty == Ty::Unknown {
                    return later(line, "a value whose type is not known yet");
                }
                let code = self.store(v, &ty, line)?;
                self.line(format!("{} = {code}", place.code));
                Ok(())
            }
            "+=" | "-=" | "*=" | "/=" | "%=" | "**=" | "&=" | "|=" | "^=" | "<<=" | ">>=" | ">>>=" => {
                let bin = &op[..op.len() - 1];
                let combined = self.binary(bin, target, value, line)?;
                if let Some((key, what)) = &key {
                    self.give(key, &combined.ty, what, line)?;
                }
                let ty = match &key {
                    Some((key, _)) => self.known_at(key, line)?,
                    None => place.ty.clone(),
                };
                if ty != combined.ty && !(ty == Ty::Float && combined.ty == Ty::Int) {
                    if ty == Ty::Unknown {
                        return later(line, "a value whose type is not known yet");
                    }
                    if key.is_some() {
                        return later(line, "a variable that is a float from a later round");
                    }
                    return keep(line, format!("`{op}` that gives {} where {} goes", described(&combined.ty), described(&ty)));
                }
                // `x += 1` where it is plain; `x = remainder(x, 3)` where not.
                let plain = matches!(bin, "+" | "-" | "*") && combined.ty == place.ty && (place.ty != Ty::Str || bin == "+");
                if plain && (place.ty == Ty::Str || is_number(&place.ty)) {
                    let rhs = if place.ty == Ty::Str {
                        let v = self.text_of(v, line)?;
                        v.code
                    } else {
                        self.store(v, &place.ty, line)?
                    };
                    self.line(format!("{} {op} {rhs}", place.code));
                    return Ok(());
                }
                let code = self.store(combined, &ty, line)?;
                self.line(format!("{} = {code}", place.code));
                Ok(())
            }
            other => keep(line, format!("`{other}`")),
        }
    }

    fn call_stmt(&mut self, callee: &Expr, args: &[Expr], whole: &Expr, line: usize) -> Kept<()> {
        if let E::Member(object, method) = &callee.kind {
            if let E::Name(base) = &object.kind {
                if matches!(self.find(base), Place::Unknown) {
                    match (base.as_str(), method.as_str()) {
                        ("console", "log") | ("console", "info") => return self.console_log(args, line),
                        ("console", "error") | ("console", "warn") => {
                            let text = self.joined_text(args, line)?;
                            self.imports.insert("program");
                            self.line(format!("program.warn({text})"));
                            return Ok(());
                        }
                        ("process", "exit") => {
                            self.imports.insert("program");
                            let code = match args.first() {
                                Some(arg) => {
                                    let value = self.expr(arg)?;
                                    if value.ty != Ty::Int {
                                        return self.not_whole(&value, "`process.exit`", line);
                                    }
                                    value.code
                                }
                                None => "0".to_string(),
                            };
                            self.line(format!("program.exit({code})"));
                            return Ok(());
                        }
                        _ => {}
                    }
                }
            }
            let on = self.expr(object)?;
            match on.ty.clone() {
                Ty::List(item) => return self.list_stmt(on, object, *item, method, args, line),
                Ty::Dict(key, value) => return self.map_stmt(on, object, *key, *value, method, args, line),
                Ty::Set(item) => return self.set_stmt(on, object, *item, method, args, line),
                Ty::Unknown => return later(line, "a value whose type is not known yet"),
                _ => {}
            }
        }
        let value = self.expr(whole)?;
        self.line(value.code);
        Ok(())
    }

    /// What `console.log` writes: its values one after another, with a
    /// space between.
    fn console_log(&mut self, args: &[Expr], line: usize) -> Kept<()> {
        if let Some(E::Str(first)) = args.first().map(|arg| &arg.kind) {
            if args.len() > 1 && ["%s", "%d", "%i", "%f", "%o", "%O", "%c", "%j"].iter().any(|code| first.contains(code)) {
                return keep(line, "`console.log` with `%` codes in its first text");
            }
        }
        let mut codes = Vec::new();
        let mut shown = false;
        for arg in args {
            if matches!(arg.kind, E::Spread(_)) {
                return keep(line, "`...` in a call");
            }
            let value = self.expr(arg)?;
            match &value.ty {
                Ty::Str | Ty::Int | Ty::Bool => codes.push(value.code),
                Ty::Float | Ty::Num => {
                    self.note(Note::JsNumber, line);
                    let name = self.helper(Helper::NumberText);
                    codes.push(format!("{name}({})", value.code));
                }
                Ty::List(item) if matches!(**item, Ty::Str) => {
                    return keep(line, "an array of texts printed: JavaScript puts each in quotes, with spaces inside the brackets");
                }
                Ty::List(_) | Ty::Class(_) | Ty::Dict(..) | Ty::Foreign => {
                    shown = true;
                    codes.push(value.code);
                }
                Ty::Unknown => return later(line, "a value whose type is not known yet"),
                other => return keep(line, format!("{} printed", described(other))),
            }
        }
        if shown {
            self.note(Note::JsShown, line);
        }
        self.line(format!("print({})", codes.join(", ")));
        Ok(())
    }

    /// The values of `console.error` as one text.
    fn joined_text(&mut self, args: &[Expr], line: usize) -> Kept<String> {
        let mut parts = Vec::new();
        for arg in args {
            let value = self.expr(arg)?;
            let value = self.text_of(value, line)?;
            parts.push(value.at(ADD + 1));
        }
        if parts.is_empty() {
            return Ok("\"\"".into());
        }
        Ok(parts.join(" + \" \" + "))
    }

    fn list_stmt(&mut self, on: Val, object: &Expr, item: Ty, method: &str, args: &[Expr], line: usize) -> Kept<()> {
        let on_code = on.at(ATOM);
        match (method, args.len()) {
            ("push", n) if n >= 1 => {
                for arg in args {
                    let saved = self.hint.take();
                    self.hint = match &object.kind {
                        E::Name(name) => Some(singular(name)),
                        E::Member(_, field) => Some(singular(field)),
                        _ => None,
                    };
                    if let Ty::Class(name) = &item {
                        self.hint = Some(name.clone());
                    }
                    let value = self.expr_to(arg, &item);
                    self.hint = saved;
                    let value = value?;
                    if value.ty == Ty::Foreign {
                        return keep(line, "a value of the JavaScript that is kept, put in an array of Zeno");
                    }
                    let list_ty = Ty::List(Box::new(value.ty.clone()));
                    if let Some((key, what)) = self.place_key(object) {
                        self.give(&key, &list_ty, &what, line)?;
                    }
                    let joined = join(&item, &value.ty).ok_or_else(|| Keep { line, why: format!("an array of {} given {}", described(&item), described(&value.ty)) })?;
                    if item == Ty::Unknown {
                        return later(line, "an array whose items are not known yet");
                    }
                    if joined != item && !(item == Ty::Float && joined == Ty::Float) {
                        return later(line, "an array whose items are numbers that may not be whole");
                    }
                    let code = self.store(value, &item, line)?;
                    self.line(format!("{on_code}.append({code})"));
                }
                Ok(())
            }
            ("unshift", 1) => {
                let value = self.expr_to(&args[0], &item)?;
                if item == Ty::Unknown {
                    return later(line, "an array whose items are not known yet");
                }
                let code = self.store(value, &item, line)?;
                self.line(format!("{on_code}.insert(0, {code})"));
                Ok(())
            }
            ("pop", 0) | ("shift", 0) => {
                self.line(format!("{on_code}.pop({})", if method == "shift" { "0" } else { "" }));
                Ok(())
            }
            ("reverse", 0) => {
                self.line(format!("{on_code}.reverse()"));
                Ok(())
            }
            ("sort", 0) => {
                if item != Ty::Str {
                    if item == Ty::Unknown {
                        return later(line, "an array whose items are not known yet");
                    }
                    return keep(line, "`sort()` of numbers, which JavaScript sorts as texts");
                }
                self.line(format!("{on_code}.sort()"));
                Ok(())
            }
            ("sort", 1) => {
                let (params, body) = self.callback(&args[0], 2, line)?;
                let by = |name: &str, e: &Expr| matches!(&e.kind, E::Name(n) if n == name);
                let order = match &body.kind {
                    E::Binary("-", a, b) if by(&params[0], a) && by(&params[1], b) => "up",
                    E::Binary("-", a, b) if by(&params[1], a) && by(&params[0], b) => "down",
                    _ => return keep(line, "`sort` by a function other than `(a, b) => a - b` or `b - a`"),
                };
                if !is_number(&item) {
                    return keep(line, "`sort` of an array that is not of numbers by `a - b`");
                }
                self.line(format!("{on_code}.sort()"));
                if order == "down" {
                    self.line(format!("{on_code}.reverse()"));
                }
                Ok(())
            }
            ("forEach", 1) => {
                let E::Func(func) = &args[0].kind else {
                    return keep(line, "`forEach` of a function given by name");
                };
                let [Param { pattern: Pattern::Name(name), default: None, rest: false, .. }] = func.params.as_slice() else {
                    return keep(line, "`forEach` of a function with other than one parameter");
                };
                let body = match &func.body {
                    Body::Block(stmts) => stmts.clone(),
                    Body::Expr(value) => vec![Stmt { kind: S::Expr((**value).clone()), line }],
                };
                if has_return(&body) {
                    return keep(line, "`return` inside `forEach`");
                }
                if item == Ty::Unknown {
                    return later(line, "an array whose items are not known yet");
                }
                self.push_scope();
                let local = self.declare(name, line)?;
                self.learn.give(&local.key, &item, "the parameter");
                self.line(format!("for {} in {on_code} {{", local.zname));
                let done = self.loop_body(&body, Vec::new());
                self.pop_scope();
                done?;
                self.line("}");
                Ok(())
            }
            _ => {
                let value = self.list_method(on, object, item, method, args, line)?;
                self.line(value.code);
                Ok(())
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn map_stmt(&mut self, on: Val, object: &Expr, key: Ty, value: Ty, method: &str, args: &[Expr], line: usize) -> Kept<()> {
        let on_code = on.at(ATOM);
        match (method, args.len()) {
            ("set", 2) => {
                let k = self.expr_to(&args[0], &key)?;
                if let Some((place, what)) = self.place_key(object) {
                    if matches!(k.ty, Ty::Int | Ty::Str) {
                        self.give(&place, &Ty::Dict(Box::new(k.ty.clone()), Box::new(Ty::Unknown)), &what, line)?;
                    }
                }
                let saved = self.hint.take();
                self.hint = match &object.kind {
                    E::Name(name) => Some(singular(name)),
                    _ => None,
                };
                let v = self.expr_to(&args[1], &value);
                self.hint = saved;
                let v = v?;
                if k.ty == Ty::Foreign || v.ty == Ty::Foreign {
                    return keep(line, "a value of the JavaScript that is kept, put in a `Map` of Zeno");
                }
                // A dict of Zeno has texts or whole numbers for keys (149.1).
                if !matches!(k.ty, Ty::Int | Ty::Str) {
                    return keep(line, format!("a `Map` with keys of {}: a dict of Zeno has texts or whole numbers for keys", described(&k.ty)));
                }
                if let Some((place, what)) = self.place_key(object) {
                    self.give(&place, &Ty::Dict(Box::new(k.ty.clone()), Box::new(v.ty.clone())), &what, line)?;
                }
                if key == Ty::Unknown || value == Ty::Unknown {
                    return later(line, "a `Map` whose keys or values are not known yet");
                }
                if join(&value, &v.ty).as_ref() != Some(&value) && !(value == Ty::Float) {
                    return later(line, "a `Map` whose values are numbers that may not be whole");
                }
                let k = self.store(k, &key, line)?;
                let v = self.store(v, &value, line)?;
                self.line(format!("{on_code}[{k}] = {v}"));
                Ok(())
            }
            ("delete", 1) => {
                let k = self.expr_to(&args[0], &key)?;
                if key == Ty::Unknown {
                    return later(line, "a `Map` whose keys are not known yet");
                }
                let literal = k.literal;
                let k = self.store(k, &key, line)?;
                if !is_plain(&k) && !literal {
                    return keep(line, "`delete` of a key that is worked out");
                }
                self.line(format!("if {k} in {} {{", on.at(CMP + 1)));
                self.line(format!("    {on_code}.pop({k})"));
                self.line("}");
                Ok(())
            }
            ("clear", 0) => {
                self.line(format!("{on_code}.clear()"));
                Ok(())
            }
            _ => {
                let v = self.map_method(on, key, value, method, args, line)?;
                self.line(v.code);
                Ok(())
            }
        }
    }

    fn for_of(&mut self, pattern: &Pattern, list: &Expr, body: &[Stmt], line: usize) -> Kept<()> {
        // Zeno's `for` walks what the collection held when the loop began,
        // and JavaScript's sees what the body adds or changes (156.19).
        let walked = match &list.kind {
            E::Name(name) => Some(name),
            E::Call(callee, args) if args.is_empty() => match &callee.kind {
                E::Member(object, method) if matches!(method.as_str(), "entries" | "values" | "keys") => match &object.kind {
                    E::Name(name) => Some(name),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        if let Some(name) = walked {
            if changes_collection(body, name) {
                return keep(line, format!("`for ... of` over `{name}`, which the loop changes: JavaScript sees the change, and Zeno walks what was there when the loop began"));
            }
        }
        // `for (const [k, v] of m)` and `of m.entries()`.
        if let Pattern::Array(items) = pattern {
            let [Some(Pattern::Name(k)), Some(Pattern::Name(v))] = items.as_slice() else {
                return keep(line, "`for` with a pattern other than `[key, value]`");
            };
            let map = match &list.kind {
                E::Call(callee, args) if args.is_empty() => match &callee.kind {
                    E::Member(map, method) if method == "entries" => &**map,
                    _ => list,
                },
                _ => list,
            };
            let on = self.expr(map)?;
            // `for (const [i, x] of xs.entries())`: the place and the item,
            // as Zeno's `for i, x in xs` (149.2).
            if let (Ty::List(item), true) = (on.ty.clone(), !std::ptr::eq(map, list)) {
                if !is_plain(&on.code) {
                    return keep(line, "`for ... of` over the entries of an array that is worked out");
                }
                if self.assigned_in(body, k) || self.assigned_in(body, v) {
                    return keep(line, "a loop variable given a new value");
                }
                self.push_scope();
                let k_local = self.declare(k, line)?;
                self.learn.give(&k_local.key, &Ty::Int, "the place");
                let v_local = self.declare(v, line)?;
                self.learn.give(&v_local.key, &item, "the item");
                self.line(format!("for {}, {} in {} {{", k_local.zname, v_local.zname, on.code));
                let done = self.loop_body(body, Vec::new());
                self.pop_scope();
                done?;
                self.line("}");
                return Ok(());
            }
            let Ty::Dict(key, value) = on.ty.clone() else {
                if on.ty == Ty::Unknown {
                    return later(line, "a value whose type is not known yet");
                }
                return keep(line, format!("`for ... of` with `[a, b]` over {}", described(&on.ty)));
            };
            if !is_plain(&on.code) {
                return keep(line, "`for ... of` over a `Map` that is worked out");
            }
            if self.assigned_in(body, k) || self.assigned_in(body, v) {
                return keep(line, "a loop variable given a new value");
            }
            self.push_scope();
            let k_local = self.declare(k, line)?;
            self.learn.give(&k_local.key, &key, "the key");
            let v_local = self.declare(v, line)?;
            self.learn.give(&v_local.key, &value, "the value");
            // Zeno's two names give each key and what is under it (149.2).
            self.line(format!("for {}, {} in {} {{", k_local.zname, v_local.zname, on.code));
            let done = self.loop_body(body, Vec::new());
            self.pop_scope();
            done?;
            self.line("}");
            return Ok(());
        }
        let Pattern::Name(name) = pattern else {
            return keep(line, "`for ... of` with a pattern");
        };
        if self.assigned_in(body, name) {
            return keep(line, format!("the loop variable `{name}` given a new value"));
        }
        // `m.keys()`, `m.values()`.
        let (over, item) = match &list.kind {
            E::Call(callee, args) if args.is_empty() && matches!(&callee.kind, E::Member(_, method) if method == "keys" || method == "values") => {
                let E::Member(map, method) = &callee.kind else { unreachable!() };
                let on = self.expr(map)?;
                match on.ty.clone() {
                    Ty::Dict(key, value) => (format!("{}.{method}()", on.at(ATOM)), if method == "keys" { *key } else { *value }),
                    Ty::Unknown => return later(line, "a value whose type is not known yet"),
                    other => return keep(line, format!("`.{method}()` of {}", described(&other))),
                }
            }
            _ => {
                let on = self.expr(list)?;
                match on.ty.clone() {
                    Ty::List(item) => (on.code, *item),
                    Ty::Set(item) => (format!("{}.items()", on.at(ATOM)), *item),
                    Ty::Str => (on.code, Ty::Str),
                    Ty::Unknown => return later(line, "a value whose type is not known yet"),
                    Ty::Dict(..) => return keep(line, "`for ... of` a `Map` other than with `[key, value]`"),
                    other => return keep(line, format!("`for ... of` {}", described(&other))),
                }
            }
        };
        if item == Ty::Unknown {
            return later(line, "an array whose items are not known yet");
        }
        self.push_scope();
        let local = self.declare(name, line)?;
        self.learn.give(&local.key, &item, "the loop variable");
        self.line(format!("for {} in {over} {{", local.zname));
        let done = self.loop_body(body, Vec::new());
        self.pop_scope();
        done?;
        self.line("}");
        Ok(())
    }

    fn assigned_in(&self, body: &[Stmt], name: &str) -> bool {
        let mut names = HashSet::new();
        for stmt in body {
            assigned_stmt(stmt, &mut names);
        }
        names.contains(name)
    }

    fn for_loop(&mut self, init: Option<&Stmt>, test: Option<&Expr>, update: Option<&Expr>, body: &[Stmt], line: usize) -> Kept<()> {
        // `for (var i = ...)`: the `i` is the whole function's, and is
        // there after the loop (156.20).
        if init.is_some_and(|init| matches!(init.kind, S::Var(Decl::Var, _))) {
            return keep(line, "`for (var ...)`, whose variable JavaScript gives to the whole function, after the loop too");
        }
        if let Some(done) = self.range_loop(init, test, update, body, line)? {
            return Ok(done);
        }
        let Some(test) = test else {
            return keep(line, "`for` with no condition");
        };
        if init.is_some_and(|init| matches!(init.kind, S::Var(..))) {
            return keep(line, "`for` that declares a variable and is not a count over a range: Zeno would have the variable after the loop too");
        }
        // `init; while test { body; update }`.
        let mut update_lines = Vec::new();
        if let Some(update) = update {
            let mut sub = W::new(self.world, Vec::new());
            sub.scopes = self.scopes.clone();
            sub.func = self.func.clone();
            sub.class = self.class.clone();
            sub.assigned = self.assigned.clone();
            sub.learn = self.learn.clone();
            if let Some(Stmt { kind: S::Var(_, decls), .. }) = init {
                for decl in decls {
                    if let Pattern::Name(name) = &decl.target {
                        let key = format!("l:{}:{name}:{line}", self.func);
                        sub.scopes.last_mut().unwrap().insert(name.clone(), Local { zname: self.world.zeno_name(name), key });
                    }
                }
            }
            sub.expr_stmt(update, line)?;
            self.helpers.extend(sub.helpers.iter().copied());
            self.imports.extend(sub.imports.iter().copied());
            self.learn = sub.learn;
            update_lines = sub.out;
        }
        if let Some(init) = init {
            self.stmt(init)?;
        }
        let test = self.cond(test)?;
        self.line(format!("while {} {{", test.code));
        self.loop_body(body, update_lines)?;
        self.line("}");
        Ok(())
    }

    /// `for (let i = a; i < b; i++)`, where `b` does not change in the
    /// loop and `i` changes only by the `++`: `for i in range(a, b)`.
    fn range_loop(&mut self, init: Option<&Stmt>, test: Option<&Expr>, update: Option<&Expr>, body: &[Stmt], line: usize) -> Kept<Option<()>> {
        let Some(Stmt { kind: S::Var(_, decls), .. }) = init else { return Ok(None) };
        let [Declarator { target: Pattern::Name(name), init: Some(start), .. }] = decls.as_slice() else { return Ok(None) };
        let Some(Expr { kind: E::Binary(op, left, bound), .. }) = test else { return Ok(None) };
        if !matches!(&left.kind, E::Name(n) if n == name) {
            return Ok(None);
        }
        let step = match update.map(|update| &update.kind) {
            Some(E::Update("++", _, target)) if matches!(&target.kind, E::Name(n) if n == name) => 1,
            Some(E::Update("--", _, target)) if matches!(&target.kind, E::Name(n) if n == name) => -1,
            Some(E::Assign("+=", target, by)) if matches!(&target.kind, E::Name(n) if n == name) => match by.kind {
                E::Num(n, true) if n > 0.0 && n < 1e9 => n as i64,
                _ => return Ok(None),
            },
            Some(E::Assign("-=", target, by)) if matches!(&target.kind, E::Name(n) if n == name) => match by.kind {
                E::Num(n, true) if n > 0.0 && n < 1e9 => -(n as i64),
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let up = matches!(*op, "<" | "<=");
        let down = matches!(*op, ">" | ">=");
        if !(up && step > 0 || down && step < 0) {
            return Ok(None);
        }
        if self.assigned_in(body, name) || !self.stable(bound, body) {
            return Ok(None);
        }
        let start = self.expr(start)?;
        let end = self.expr(bound)?;
        if start.ty != Ty::Int || end.ty != Ty::Int {
            if start.ty == Ty::Unknown || end.ty == Ty::Unknown {
                return later(line, "a value whose type is not known yet");
            }
            // A `number` of TypeScript may yet turn out to be whole.
            if (start.ty == Ty::Num || end.ty == Ty::Num) && !self.world.final_round {
                return later(line, "a number that may yet be whole");
            }
            return Ok(None);
        }
        let end_code = match *op {
            "<=" => format!("{} + 1", end.at(ADD)),
            ">=" => format!("{} - 1", end.at(ADD)),
            _ => end.code.clone(),
        };
        let end_code = match (end.literal, end.code.parse::<i64>()) {
            (true, Ok(n)) if *op == "<=" => (n + 1).to_string(),
            (true, Ok(n)) if *op == ">=" => (n - 1).to_string(),
            _ => end_code,
        };
        let range = if step == 1 { format!("range({}, {end_code})", start.code) } else { format!("range({}, {end_code}, {step})", start.code) };
        self.push_scope();
        let local = self.declare(name, line)?;
        self.learn.give(&local.key, &Ty::Int, "the loop variable");
        self.line(format!("for {} in {range} {{", local.zname));
        let nonneg = start.nonneg && step > 0;
        let _ = nonneg;
        let done = self.loop_body(body, Vec::new());
        self.pop_scope();
        done?;
        self.line("}");
        Ok(Some(()))
    }

    /// Whether the end of a loop is the same each time round: a number
    /// written in the file, a variable the loop does not change, or the
    /// length of an array the loop does not change.
    fn stable(&self, bound: &Expr, body: &[Stmt]) -> bool {
        let mut assigned = HashSet::new();
        for stmt in body {
            assigned_stmt(stmt, &mut assigned);
        }
        // A function the loop calls may change an array it was given.
        let aliased = calls_functions(body, self.world) && self.world.list_changed.iter().any(|name| !self.world.globals.contains_key(name));
        match &bound.kind {
            E::Num(..) => true,
            E::Name(name) => {
                !assigned.contains(name)
                    && match self.find(name) {
                        Place::Local(_) => true,
                        Place::Global(global) => self.world.globals.get(&global).is_some_and(|info| !info.changed),
                        _ => false,
                    }
            }
            E::Member(object, field) if field == "length" => match &object.kind {
                E::Name(name) => {
                    // Another name may hold the same array (`const b = a`,
                    // or two parameters given one array), so the length is
                    // fixed only where the loop changes the length of no
                    // array at all (audit convert-js-java-14).
                    !assigned.contains(name)
                        && !changes_any_length(body, &self.fresh, name)
                        && match self.find(name) {
                            Place::Local(_) => !passes(body, name) || !aliased,
                            Place::Global(global) => self.world.globals.get(&global).is_some_and(|info| !info.changed) && !self.world.list_changed.contains(name) && !aliased,
                            _ => false,
                        }
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn switch(&mut self, value: &Expr, cases: &[Case], line: usize) -> Kept<()> {
        // Each case ends with `break`, `return`, `throw` or `continue`, or
        // is empty and goes on to the next: then it is an `if`.
        let mut groups: Vec<(Vec<&Expr>, Vec<Stmt>, bool)> = Vec::new();
        let mut tests: Vec<&Expr> = Vec::new();
        let mut default_seen = false;
        for (at, case) in cases.iter().enumerate() {
            match &case.test {
                Some(test) => tests.push(test),
                None => default_seen = true,
            }
            if case.body.is_empty() && at + 1 < cases.len() {
                if default_seen {
                    return keep(line, "`default` that goes on to a `case`");
                }
                continue;
            }
            let mut body = case.body.clone();
            let ends = matches!(body.last().map(|stmt| &stmt.kind), Some(S::Break(None)));
            if ends {
                body.pop();
            } else if !ends_flow(&body) && at + 1 < cases.len() {
                return keep(line, "a `case` that goes on to the next");
            }
            if has_break(&body) {
                return keep(line, "`break` inside a `case`, other than at its end");
            }
            if default_seen && !tests.is_empty() {
                return keep(line, "`default` with a `case` beside it");
            }
            groups.push((std::mem::take(&mut tests), body, default_seen));
            if default_seen && at + 1 < cases.len() {
                return keep(line, "`default` before the last `case`");
            }
        }
        let on = self.expr(value)?;
        if !matches!(on.ty, Ty::Int | Ty::Str | Ty::Float) {
            if on.ty == Ty::Unknown {
                return later(line, "a value whose type is not known yet");
            }
            return keep(line, format!("`switch` of {}", described(&on.ty)));
        }
        let subject = if is_plain(&on.code) {
            on.code.clone()
        } else {
            let name = self.temp("switch_value");
            self.line(format!("let {name} = {}", on.code));
            name
        };
        let mut first = true;
        for (tests, body, is_default) in &groups {
            if *is_default {
                if first {
                    self.line("if true {");
                } else {
                    self.line("} else {");
                }
            } else {
                let mut parts = Vec::new();
                for test in tests {
                    let test = self.expr(test)?;
                    if test.ty != on.ty && !(is_number(&test.ty) && is_number(&on.ty)) {
                        return keep(line, format!("a `case` of {} in a `switch` of {}", described(&test.ty), described(&on.ty)));
                    }
                    let code = if on.ty == Ty::Float { self.store(test, &Ty::Float, line)? } else { test.at(CMP + 1) };
                    parts.push(format!("{subject} == {code}"));
                }
                let test = parts.join(" or ");
                self.line(format!("{} {test} {{", if first { "if" } else { "} else if" }));
            }
            first = false;
            self.block(body)?;
        }
        if !first {
            self.line("}");
        }
        Ok(())
    }

    // -------------------------------------------------------------- Functions

    /// A function at the top, or a method: its first line, its body, and
    /// its `}`.
    pub fn function(&mut self, name: &str, key: &str, func: &Func, method_of: Option<&str>) -> Kept<()> {
        let line = func.line;
        if func.is_async || func.generator {
            return keep(line, if func.is_async { "an `async` function" } else { "a generator" });
        }
        if func.generic {
            return keep(line, "a generic function");
        }
        let Body::Block(body) = &func.body else {
            return keep(line, "an arrow function at the top of the file");
        };
        self.func = key.to_string();
        self.class = method_of.map(|class| class.to_string());
        self.assigned = HashSet::new();
        self.fresh = fresh_arrays(body);
        for stmt in body {
            assigned_stmt(stmt, &mut self.assigned);
        }
        let ret_ann = func.ret.as_ref().map(|ann| from_annotation(ann, &self.world.interfaces));
        self.ret = ret_ann.clone().filter(|ty| *ty != Ty::Unknown && *ty != Ty::Void);
        self.push_scope();
        let top_scopes = std::mem::replace(&mut self.top_scopes, self.scopes.len());
        let mut params = Vec::new();
        let mut copies = Vec::new();
        if method_of.is_some() {
            params.push("self".to_string());
        }
        for (at, param) in func.params.iter().enumerate() {
            let Pattern::Name(param_name) = &param.pattern else {
                return keep(line, "a parameter that is a pattern");
            };
            if param.default.is_some() || param.rest || param.optional {
                return keep(line, format!("the parameter `{param_name}`, which has a default, `...` or `?`"));
            }
            let key = format!("p:{key}:{at}");
            if let Some(ann) = &param.ann {
                let ty = from_annotation(ann, &self.world.interfaces);
                if ty == Ty::Unknown {
                    return keep(line, format!("the parameter `{param_name}`, whose type the converter cannot write"));
                }
                self.give(&key, &ty, &format!("the parameter `{param_name}`"), line)?;
            }
            let ty = self.known_at(&key, line)?;
            if has_unknown(&ty) {
                if self.world.final_round {
                    return keep(line, format!("the parameter `{param_name}`: nothing in the Zeno calls `{name}` with a value of a type the converter knows"));
                }
                return later(line, format!("the type of the parameter `{param_name}`"));
            }
            let ty = settled(&ty);
            let local = Local { zname: self.world.zeno_name(param_name), key: key.clone() };
            if param_name.contains('$') {
                return keep(line, format!("the name `{param_name}`: Zeno's names have no `$`"));
            }
            self.scopes.last_mut().unwrap().insert(param_name.clone(), local.clone());
            let zty = zeno_type(&ty).ok_or_else(|| Keep { line, why: format!("the parameter `{param_name}` holds {}", described(&ty)) })?;
            // A parameter of JavaScript is a variable the function may
            // change; one of Zeno is not, so it is copied.
            let given = if self.assigned.contains(param_name) {
                let given = self.temp(&format!("{}_given", local.zname));
                copies.push(format!("var {} = {given}", local.zname));
                given
            } else {
                local.zname.clone()
            };
            params.push(format!("{given}: {zty}"));
        }
        let ret_key = format!("r:{key}");
        if let Some(ret) = self.ret.clone() {
            self.give(&ret_key, &ret, "what the function gives back", line)?;
        }
        // The body is written first, as what it gives back is learned there.
        let header_at = self.out.len();
        self.depth += 1;
        for copy in copies {
            self.line(copy);
        }
        let done = self.stmts(body);
        self.depth -= 1;
        self.pop_scope();
        self.top_scopes = top_scopes;
        done?;
        self.comments_to(usize::MAX);
        let ret = self.known_at(&ret_key, line)?;
        let returns = returns_value(func);
        let arrow = if returns {
            if has_unknown(&ret) {
                return later(line, format!("what `{name}` gives back"));
            }
            format!(" -> {}", zeno_type(&settled(&ret)).ok_or_else(|| Keep { line, why: format!("`{name}` gives back {}", described(&ret)) })?)
        } else {
            String::new()
        };
        let header = format!("{}function {}({}){arrow} {{", "    ".repeat(self.depth), if method_of.is_some() { name.to_string() } else { self.world.zeno_name(name) }, params.join(", "));
        self.out.insert(header_at, header);
        self.line("}");
        self.func.clear();
        self.class = None;
        Ok(())
    }
}

// ------------------------------------------------------------------ Looking through code

fn int_val(n: i64) -> Val {
    let mut v = val(n.to_string(), Ty::Int, if n < 0 { UNARY } else { ATOM });
    v.literal = true;
    v.nonneg = n >= 0;
    v
}

fn wrap(code: &str, _prec: u8) -> String {
    if code.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') || (code.ends_with(')') && code.starts_with("float(")) {
        code.to_string()
    } else {
        format!("({code})")
    }
}

fn is_plain(code: &str) -> bool {
    !code.is_empty() && code.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
}

pub fn is_zeno_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_argv(e: &Expr) -> bool {
    matches!(&e.kind, E::Member(object, field) if field == "argv" && matches!(&object.kind, E::Name(name) if name == "process"))
}

fn param_name(param: &Param) -> String {
    match &param.pattern {
        Pattern::Name(name) => name.clone(),
        _ => "...".into(),
    }
}

/// The class an object is named for: `item` and `items` make `Item`.
pub fn class_name(hint: &str) -> String {
    let mut chars = hint.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Thing".into(),
    }
}

/// One of a name that holds many: `items` is `item`.
pub fn singular(name: &str) -> String {
    if let Some(stem) = name.strip_suffix("ies") {
        return format!("{stem}y");
    }
    if name.ends_with("ss") {
        return name.to_string();
    }
    if let Some(stem) = name.strip_suffix('s') {
        if stem.len() > 1 {
            return stem.to_string();
        }
    }
    name.to_string()
}

pub fn returns_value(func: &Func) -> bool {
    match &func.body {
        Body::Expr(_) => true,
        Body::Block(stmts) => stmts.iter().any(stmt_returns_value),
    }
}

fn stmt_returns_value(stmt: &Stmt) -> bool {
    match &stmt.kind {
        S::Return(Some(_)) => true,
        S::If(_, a, b) => a.iter().any(stmt_returns_value) || b.iter().flatten().any(stmt_returns_value),
        S::While(_, body) | S::DoWhile(body, _) | S::For(_, _, _, body) | S::ForOf(_, _, _, body) | S::ForIn(_, _, _, body) | S::Block(body) => body.iter().any(stmt_returns_value),
        S::Try(body, catch, finally) => body.iter().any(stmt_returns_value) || catch.iter().any(|(_, body)| body.iter().any(stmt_returns_value)) || finally.iter().flatten().any(stmt_returns_value),
        S::Switch(_, cases) => cases.iter().any(|case| case.body.iter().any(stmt_returns_value)),
        _ => false,
    }
}

/// Whether the statements end where the flow cannot go on past them.
fn ends_flow(stmts: &[Stmt]) -> bool {
    matches!(stmts.last().map(|stmt| &stmt.kind), Some(S::Return(_) | S::Throw(_) | S::Break(_) | S::Continue(_)))
}

fn has_continue(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match &stmt.kind {
        S::Continue(_) => true,
        S::If(_, a, b) => has_continue(a) || b.as_ref().is_some_and(|b| has_continue(b)),
        S::Block(body) => has_continue(body),
        S::Try(body, catch, _) => has_continue(body) || catch.iter().any(|(_, body)| has_continue(body)),
        S::Switch(_, cases) => cases.iter().any(|case| has_continue(&case.body)),
        _ => false,
    })
}

/// Whether a `break` is in the statements, outside a loop of their own.
fn has_break(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match &stmt.kind {
        S::Break(_) => true,
        S::If(_, a, b) => has_break(a) || b.as_ref().is_some_and(|b| has_break(b)),
        S::Block(body) => has_break(body),
        S::Try(body, catch, _) => has_break(body) || catch.iter().any(|(_, body)| has_break(body)),
        _ => false,
    })
}

fn has_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match &stmt.kind {
        S::Return(_) => true,
        S::If(_, a, b) => has_return(a) || b.as_ref().is_some_and(|b| has_return(b)),
        S::While(_, body) | S::DoWhile(body, _) | S::For(_, _, _, body) | S::ForOf(_, _, _, body) | S::ForIn(_, _, _, body) | S::Block(body) => has_return(body),
        S::Try(body, catch, finally) => has_return(body) || catch.iter().any(|(_, body)| has_return(body)) || finally.as_ref().is_some_and(|body| has_return(body)),
        S::Switch(_, cases) => cases.iter().any(|case| has_return(&case.body)),
        _ => false,
    })
}

/// Every expression in the statements, those in functions inside them too.
pub fn each_expr(stmts: &[Stmt], f: &mut dyn FnMut(&Expr)) {
    for stmt in stmts {
        each_expr_stmt(stmt, f);
    }
}

fn each_expr_stmt(stmt: &Stmt, f: &mut dyn FnMut(&Expr)) {
    match &stmt.kind {
        S::Var(_, decls) => {
            for decl in decls {
                if let Some(init) = &decl.init {
                    each_expr_in(init, f);
                }
            }
        }
        S::Expr(e) | S::Throw(e) => each_expr_in(e, f),
        S::Return(value) => {
            if let Some(value) = value {
                each_expr_in(value, f);
            }
        }
        S::If(test, a, b) => {
            each_expr_in(test, f);
            each_expr(a, f);
            if let Some(b) = b {
                each_expr(b, f);
            }
        }
        S::While(test, body) | S::DoWhile(body, test) => {
            each_expr_in(test, f);
            each_expr(body, f);
        }
        S::For(init, test, update, body) => {
            if let Some(init) = init {
                each_expr_stmt(init, f);
            }
            for e in test.iter().chain(update.iter()) {
                each_expr_in(e, f);
            }
            each_expr(body, f);
        }
        S::ForOf(_, _, list, body) | S::ForIn(_, _, list, body) => {
            each_expr_in(list, f);
            each_expr(body, f);
        }
        S::Try(body, catch, finally) => {
            each_expr(body, f);
            if let Some((_, body)) = catch {
                each_expr(body, f);
            }
            if let Some(body) = finally {
                each_expr(body, f);
            }
        }
        S::Switch(value, cases) => {
            each_expr_in(value, f);
            for case in cases {
                if let Some(test) = &case.test {
                    each_expr_in(test, f);
                }
                each_expr(&case.body, f);
            }
        }
        S::Block(body) => each_expr(body, f),
        S::Function(func) => each_expr_func(func, f),
        S::Class(class) => {
            for member in &class.members {
                match member {
                    Member::Field { init: Some(init), .. } => each_expr_in(init, f),
                    Member::Method { func, .. } | Member::Constructor(func) => each_expr_func(func, f),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn each_expr_func(func: &Func, f: &mut dyn FnMut(&Expr)) {
    match &func.body {
        Body::Block(stmts) => each_expr(stmts, f),
        Body::Expr(e) => each_expr_in(e, f),
    }
}

/// The expression and each inside it.
pub fn each_expr_in(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match &e.kind {
        E::Template(parts) => {
            for part in parts {
                if let TPartE::Code(code) = part {
                    each_expr_in(code, f);
                }
            }
        }
        E::Array(items) | E::Other(_, items) => {
            for item in items {
                each_expr_in(item, f);
            }
        }
        E::Object(props) => {
            for prop in props {
                match prop {
                    Prop::Field(_, value) | Prop::Spread(value) => each_expr_in(value, f),
                    Prop::Computed(key, value) => {
                        each_expr_in(key, f);
                        each_expr_in(value, f);
                    }
                    Prop::Other(_) => {}
                }
            }
        }
        E::Spread(inner) | E::Unary(_, inner) | E::Update(_, _, inner) | E::Member(inner, _) | E::As(inner, _) | E::NonNull(inner) => each_expr_in(inner, f),
        E::Binary(_, a, b) | E::Assign(_, a, b) | E::Index(a, b) => {
            each_expr_in(a, f);
            each_expr_in(b, f);
        }
        E::Cond(a, b, c) => {
            each_expr_in(a, f);
            each_expr_in(b, f);
            each_expr_in(c, f);
        }
        E::Call(callee, args) | E::New(callee, args) => {
            each_expr_in(callee, f);
            for arg in args {
                each_expr_in(arg, f);
            }
        }
        E::Func(func) => each_expr_func(func, f),
        _ => {}
    }
}

/// The names given a new value in a statement, with `=`, `+=`, `++`.
pub fn assigned_stmt(stmt: &Stmt, names: &mut HashSet<String>) {
    each_expr_stmt(stmt, &mut |e| match &e.kind {
        E::Assign(_, target, _) | E::Update(_, _, target) => {
            if let E::Name(name) = &target.kind {
                names.insert(name.clone());
            }
        }
        _ => {}
    });
    // A loop of `for (let i = ...; ...; i++)` gives `i` new values too.
    if let S::ForOf(_, Pattern::Name(name), _, _) | S::ForIn(_, Pattern::Name(name), _, _) = &stmt.kind {
        let _ = name;
    }
}

/// Whether the statements call a function of the file.
fn calls_functions(body: &[Stmt], world: &World) -> bool {
    let mut found = false;
    each_expr(body, &mut |e| {
        if let E::Call(callee, _) | E::New(callee, _) = &e.kind {
            match &callee.kind {
                E::Name(name) if world.functions.contains_key(name) || world.classes.contains_key(name) || world.unread_classes.contains_key(name) => found = true,
                E::Member(object, _) if !matches!(&object.kind, E::Name(name) if name == "console" || name == "Math") => found = true,
                _ => {}
            }
        }
    });
    found
}

/// Whether the statements change the array of this name: `push`, `pop`
/// and the rest.
/// Whether the statements change the length of `name`, or of an array
/// that may be the same one: any but the `fresh` ones.
fn changes_any_length(body: &[Stmt], fresh: &HashSet<String>, name: &str) -> bool {
    let mut found = false;
    let may_be_it = |object: &Expr| match &object.kind {
        E::Name(other) => other == name || !fresh.contains(other),
        _ => true,
    };
    each_expr(body, &mut |e| {
        if let E::Call(callee, _) = &e.kind {
            if let E::Member(object, method) = &callee.kind {
                if matches!(method.as_str(), "push" | "pop" | "shift" | "unshift" | "splice") && may_be_it(object) {
                    found = true;
                }
            }
        }
        if let E::Assign(_, target, _) = &e.kind {
            if matches!(&target.kind, E::Member(object, field) if field == "length" && may_be_it(object)) {
                found = true;
            }
        }
    });
    found
}

/// The arrays made with `[...]` at the top of a function's body that are
/// used only through `.` or `[ ]`, so that no other name holds them.
fn fresh_arrays(body: &[Stmt]) -> HashSet<String> {
    let mut made = HashSet::new();
    for stmt in body {
        if let S::Var(_, decls) = &stmt.kind {
            for decl in decls {
                if let (Pattern::Name(name), Some(Expr { kind: E::Array(_), .. })) = (&decl.target, &decl.init) {
                    made.insert(name.clone());
                }
            }
        }
    }
    let mut uses: HashMap<String, (usize, usize)> = HashMap::new();
    each_expr(body, &mut |e| match &e.kind {
        E::Name(name) => uses.entry(name.clone()).or_default().0 += 1,
        E::Member(object, _) | E::Index(object, _) => {
            if let E::Name(name) = &object.kind {
                uses.entry(name.clone()).or_default().1 += 1;
            }
        }
        _ => {}
    });
    // `return out` at the end of the body gives the array away only
    // once the loops are over.
    for stmt in body {
        if let S::Return(Some(Expr { kind: E::Name(name), .. })) = &stmt.kind {
            uses.entry(name.clone()).or_default().1 += 1;
        }
    }
    made.retain(|name| uses.get(name).is_none_or(|(all, through)| all == through));
    made
}

pub fn changes_list(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    each_expr(body, &mut |e| {
        if let E::Call(callee, _) = &e.kind {
            if let E::Member(object, method) = &callee.kind {
                if matches!(&object.kind, E::Name(n) if n == name) && matches!(method.as_str(), "push" | "pop" | "shift" | "unshift" | "splice" | "fill" | "copyWithin") {
                    found = true;
                }
            }
        }
        if let E::Assign(_, target, _) = &e.kind {
            if let E::Member(object, field) = &target.kind {
                if field == "length" && matches!(&object.kind, E::Name(n) if n == name) {
                    found = true;
                }
            }
        }
    });
    found
}

/// Whether the statements change the array, `Set` or `Map` of this name:
/// its methods that change it, a new length, or a new item at a place.
pub fn changes_collection(body: &[Stmt], name: &str) -> bool {
    let mut found = changes_list(body, name);
    each_expr(body, &mut |e| {
        if let E::Call(callee, _) = &e.kind {
            if let E::Member(object, method) = &callee.kind {
                if matches!(&object.kind, E::Name(n) if n == name)
                    && matches!(method.as_str(), "add" | "delete" | "clear" | "set" | "sort" | "reverse")
                {
                    found = true;
                }
            }
        }
        if let E::Assign(_, target, _) = &e.kind {
            if let E::Index(object, _) = &target.kind {
                if matches!(&object.kind, E::Name(n) if n == name) {
                    found = true;
                }
            }
        }
        if let E::Update(_, _, target) = &e.kind {
            if let E::Index(object, _) = &target.kind {
                if matches!(&object.kind, E::Name(n) if n == name) {
                    found = true;
                }
            }
        }
    });
    found
}

/// Whether the statements give this name to a function.
fn passes(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    each_expr(body, &mut |e| {
        if let E::Call(_, args) | E::New(_, args) = &e.kind {
            if args.iter().any(|arg| matches!(&arg.kind, E::Name(n) if n == name)) {
                found = true;
            }
        }
    });
    found
}

/// The rounds' names of what a piece is learned by: kept for the
/// message of a reason that went away.
pub fn is_later(keep: &Keep) -> bool {
    keep.why.starts_with(LATER)
}

pub fn without_later(keep: Keep) -> Keep {
    Keep { line: keep.line, why: keep.why.trim_start_matches(LATER).to_string() }
}

