//! `zeno convert Program.java`: writing Zeno from the tree of one piece
//! of Java (docs/convert-java.md, decisions chapter 65). Values,
//! statements, methods and classes are here; what is kept, and the file
//! as a whole, are in `convert_java_write.rs`.
//!
//! Every value is written with the meaning Java gives it, or not at all:
//!
//! - An `int` of Java goes round at 32 bits, and Zeno's `int` holds 64. So
//!   a value of type `int` carries whether it is the value Java has
//!   (`exact`) or only a number with the same low 32 bits, after a `*` or
//!   a `<<`. `i32.wrap( )` makes it exact, and is written only where the
//!   value is looked at: stored, compared, divided, printed.
//! - A `long` is Zeno's `int`, which stops the program where a `long`
//!   would go round.
//! - `/` and `%` of whole numbers take the quotient toward zero in Java,
//!   and down in Zeno. They are the same when neither side is below
//!   zero, which is often known; otherwise `java_divide` and
//!   `java_remainder` are written.
//! - A `char` is a text of one letter; it is a number where Java does
//!   sums with it, through `.code()`.
//! - `==` on two objects, two texts or two boxed numbers asks whether
//!   they are the same object in Java, which Zeno does not ask: it is
//!   kept.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::convert::{zeno_text, Note};
use crate::convert_java::*;

// Zeno's levels of precedence, loosest first (decisions 2.7).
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

/// A line that stands for the `# convert:` comment of a note: the first
/// of each kind becomes the comment, and the rest go.
pub const NOTE_MARK: &str = "#@note ";

/// A function that Java has and Zeno does not, written once in the file
/// when something uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Helper {
    Divide,
    Remainder,
    Index,
    IsDigit,
    IsUpper,
    IsLower,
    IsLetter,
    IsSpace,
    ToUpper,
    ToLower,
    /// `System.out.print`, which writes part of a line: the line waits
    /// until it ends.
    Text,
    /// `Collections.sort` of a list of a class that is `Comparable`
    /// (127.2).
    SortObjects,
    /// `split` of a text by a separator that is no pattern (154.1).
    Split,
    /// `Integer.parseInt`, `Long.parseLong`: digits only, held to the type
    /// (audit convert-js-java-16).
    ParseInt,
    /// `(int) x` and `(long) x` of a double: toward zero, held to the
    /// type, NaN as 0 (audit convert-js-java-22).
    CastInt,
}

impl Helper {
    pub fn needs(self) -> Vec<Helper> {
        match self {
            Helper::Remainder => vec![Helper::Divide],
            Helper::IsLetter => vec![Helper::IsUpper, Helper::IsLower],
            Helper::ToUpper => vec![Helper::IsLower],
            Helper::ToLower => vec![Helper::IsUpper],
            _ => Vec::new(),
        }
    }

    pub fn lines(self) -> Vec<&'static str> {
        match self {
            Helper::CastInt => vec![
                "# Java's `(int)` and `(long)` of a double: toward zero, the largest or the",
                "# smallest of the type past its ends, and 0 for NaN.",
                "function java_cast(x: float, bits: int) -> int {",
                "    if x != x {",
                "        return 0",
                "    }",
                "    if bits == 32 {",
                "        if x >= 2147483647.0 {",
                "            return 2147483647",
                "        }",
                "        if x <= -2147483648.0 {",
                "            return -2147483648",
                "        }",
                "    } else {",
                "        if x >= 9223372036854775807.0 {",
                "            return 9223372036854775807",
                "        }",
                "        if x <= -9223372036854775808.0 {",
                "            return -9223372036854775807 - 1",
                "        }",
                "    }",
                "    return int(x)",
                "}",
            ],
            Helper::ParseInt => vec![
                "# Java's `Integer.parseInt` and `Long.parseLong`: a sign and digits only, and",
                "# within an int (32 bits) or a long (64). Anything else is a ValueError, as",
                "# Java's NumberFormatException.",
                "function java_parse_int(text: str, bits: int) -> int {",
                "    var at = 0",
                "    if len(text) > 0 and (text[0] == \"-\" or text[0] == \"+\") {",
                "        at = 1",
                "    }",
                "    if at == len(text) {",
                "        return int(\"not a number: \" + text)",
                "    }",
                "    while at < len(text) {",
                "        if text[at] < \"0\" or text[at] > \"9\" {",
                "            return int(\"not a number: \" + text)",
                "        }",
                "        at += 1",
                "    }",
                "    let n = int(text)",
                "    if bits == 32 and (n < -2147483648 or n > 2147483647) {",
                "        return int(\"out of range for an int: \" + text)",
                "    }",
                "    return n",
                "}",
            ],
            Helper::Divide => vec![
                "# Java's `/` of two whole numbers takes the quotient toward zero, where Zeno's",
                "# `//` takes it down: -7 / 2 is -3 in Java, and -7 // 2 is -4.",
                "function java_divide(a: int, b: int) -> int {",
                "    let down = a // b",
                "    if down < 0 and down * b != a {",
                "        return down + 1",
                "    }",
                "    return down",
                "}",
            ],
            Helper::Remainder => vec![
                "# Java's `%` of two whole numbers has the sign of `a`, where Zeno's has the sign",
                "# of `b`: -7 % 2 is -1 in Java, and 1 in Zeno.",
                "function java_remainder(a: int, b: int) -> int {",
                "    return a - b * java_divide(a, b)",
                "}",
            ],
            Helper::Index => vec![
                "# `indexOf`: where the part is in the text, or -1.",
                "function index_of(text: str, part: str) -> int {",
                "    let at = text.find(part)",
                "    if at is none {",
                "        return -1",
                "    }",
                "    return at",
                "}",
            ],
            Helper::IsDigit => vec![
                "# The tests of `Character`, on the letters of ASCII.",
                "function is_digit(letter: str) -> bool {",
                "    return letter >= \"0\" and letter <= \"9\"",
                "}",
            ],
            Helper::IsUpper => vec!["function is_upper(letter: str) -> bool {", "    return letter >= \"A\" and letter <= \"Z\"", "}"],
            Helper::IsLower => vec!["function is_lower(letter: str) -> bool {", "    return letter >= \"a\" and letter <= \"z\"", "}"],
            Helper::IsLetter => vec!["function is_letter(letter: str) -> bool {", "    return is_upper(letter) or is_lower(letter)", "}"],
            Helper::IsSpace => vec![
                "function is_space(letter: str) -> bool {",
                "    return letter == \" \" or (letter >= \"\\t\" and letter <= \"\\r\")",
                "}",
            ],
            Helper::ToUpper => vec![
                "function to_upper(letter: str) -> str {",
                "    if is_lower(letter) {",
                "        return char(letter.code() - 32)",
                "    }",
                "    return letter",
                "}",
            ],
            Helper::ToLower => vec![
                "function to_lower(letter: str) -> str {",
                "    if is_upper(letter) {",
                "        return char(letter.code() + 32)",
                "    }",
                "    return letter",
                "}",
            ],
            Helper::Split => vec![
                "# Java's `split` drops the empty texts at the end, where Zeno's keeps them:",
                "# \"a,b,,\".split(\",\") is two texts in Java. An empty text is split into itself.",
                "function java_split(text: str, by: str) -> list[str] {",
                "    let parts = text.split(by)",
                "    if len(text) > 0 {",
                "        while len(parts) > 0 and parts[len(parts) - 1] == \"\" {",
                "            parts.pop()",
                "        }",
                "    }",
                "    return parts",
                "}",
            ],
            Helper::SortObjects => vec![
                "# Java's `Collections.sort` of objects that are `Comparable`: by their `<`, which",
                "# calls `compare`. Equal ones stay in the order they came, as in Java.",
                "function sort_objects[T is Ordered](items: list[T]) {",
                "    for at in range(1, len(items)) {",
                "        var back = at",
                "        while back > 0 and items[back] < items[back - 1] {",
                "            let held = items[back - 1]",
                "            items[back - 1] = items[back]",
                "            items[back] = held",
                "            back -= 1",
                "        }",
                "    }",
                "}",
            ],
            Helper::Text => vec![
                "# Java's `System.out.print` may write part of a line; Zeno's `print` writes a",
                "# whole one. So the parts wait here until their line ends.",
                "var line_so_far = \"\"",
                "",
                "function write_text(text: str) {",
                "    let lines = (line_so_far + text).split(\"\\n\")",
                "    for at in range(0, len(lines) - 1) {",
                "        print(lines[at])",
                "    }",
                "    line_so_far = lines[len(lines) - 1]",
                "}",
                "",
                "# What is left of the last line, when the program ends.",
                "function finish_text() {",
                "    if line_so_far != \"\" {",
                "        print(line_so_far)",
                "        line_so_far = \"\"",
                "    }",
                "}",
            ],
        }
    }
}

#[derive(Debug, Clone)]
pub struct FnInfo {
    pub unit: usize,
    pub params: Vec<Param>,
    pub ret: JTy,
    /// Whether its first line could be read: one that could not cannot
    /// be called from Zeno, even when it is kept.
    pub read: bool,
}

#[derive(Debug, Clone)]
pub struct GlobalInfo {
    pub unit: usize,
    pub ty: JTy,
    /// `static final`, with a value that is written out.
    pub constant: bool,
    pub boxed: bool,
}

#[derive(Debug, Clone)]
pub struct ClassInfo {
    pub unit: usize,
    pub class: Class,
    /// For each parameter of the constructor, the field it is given to.
    pub given: Vec<String>,
}

/// What the whole file declares, and what has been decided about it so
/// far: the same for every piece.
#[derive(Debug, Default)]
pub struct World {
    pub functions: HashMap<String, FnInfo>,
    pub globals: HashMap<String, GlobalInfo>,
    pub classes: HashMap<String, ClassInfo>,
    /// The classes, interfaces and enums of the file that are kept as Java.
    pub kept_types: HashSet<String>,
    pub main_class: String,
    pub kept: HashSet<usize>,
    /// Names of Java that are words of Zeno, and what they are called here.
    pub renamed: HashMap<String, String>,
    pub block: String,
    /// Whether the program writes parts of lines, so that every line
    /// goes through `write_text`.
    pub buffered: bool,
    /// Every name in the file, so that a new one is never one of them.
    pub used: HashSet<String>,
}

impl World {
    pub fn zeno_name(&self, name: &str) -> String {
        self.renamed.get(name).cloned().unwrap_or_else(|| name.to_string())
    }

    /// Whether the class `class` implements the interface `interface`,
    /// both of the file.
    pub fn implements(&self, class: &str, interface: &str) -> bool {
        self.classes.get(class).is_some_and(|info| info.class.implements.iter().any(|name| name == interface))
            && self.classes.get(interface).is_some_and(|info| info.class.interface)
    }

    fn class_kept(&self, name: &str) -> bool {
        self.kept_types.contains(name) || self.classes.get(name).is_some_and(|info| self.kept.contains(&info.unit))
    }
}

/// A part of a text that is written: words, or a value shown in an
/// f-string, with what follows its `:`.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    Field(String, String),
}

/// A value as written in Zeno, with what Java knows of it.
#[derive(Debug, Clone)]
pub struct Val {
    pub code: String,
    pub prec: u8,
    pub ty: JTy,
    /// For an `int`: whether `code` is the value Java has, or only a
    /// number with the same low 32 bits.
    pub exact: bool,
    /// For a value that is not exact: it is below 2 ** bits in size.
    pub bits: u32,
    pub nonneg: bool,
    pub value: Option<i128>,
    /// `code` is a number written out.
    pub literal: bool,
    /// A number in an object (`Integer`), which `==` compares by where
    /// it is.
    pub boxed: bool,
    /// A text made with `+`: its parts.
    pub parts: Option<Vec<Part>>,
    /// The value is known and written out: a text, a letter.
    pub text: Option<String>,
}

impl Val {
    fn new(code: impl Into<String>, prec: u8, ty: JTy) -> Val {
        Val { code: code.into(), prec, ty, exact: true, bits: 64, nonneg: false, value: None, literal: false, boxed: false, parts: None, text: None }
    }

    fn is_int(&self) -> bool {
        matches!(self.ty, JTy::Int | JTy::Long)
    }
}

/// `code` in brackets when it binds more loosely than `prec`.
fn paren(v: &Val, prec: u8) -> String {
    if v.prec < prec {
        format!("({})", v.code)
    } else {
        v.code.clone()
    }
}

fn prec_of(op: &str) -> u8 {
    match op {
        "||" => OR,
        "&&" => AND,
        "==" | "!=" | "<" | ">" | "<=" | ">=" => CMP,
        "|" => BOR,
        "^" => BXOR,
        "&" => BAND,
        "<<" | ">>" | ">>>" => SHIFT,
        "+" | "-" => ADD,
        _ => MUL,
    }
}

/// The size in bits of what an `int` holds, as far as is known.
fn bits_of(v: &Val) -> u32 {
    if let Some(value) = v.value {
        return (128 - value.unsigned_abs().leading_zeros()).max(1);
    }
    if !v.exact {
        return v.bits;
    }
    match v.ty {
        JTy::Int => 31,
        _ => 63,
    }
}

/// The type of Zeno for a type of Java.
pub fn zeno_type(world: &World, ty: &JTy, line: usize) -> Kept<String> {
    Ok(match ty {
        JTy::Int | JTy::Long => "int".into(),
        JTy::Char | JTy::Str | JTy::Builder => "str".into(),
        JTy::Bool => "bool".into(),
        JTy::Double => "float".into(),
        JTy::Array(item) | JTy::List(item) => format!("list[{}]", zeno_type(world, item, line)?),
        JTy::Map(key, value, _) => {
            if !matches!(**key, JTy::Int | JTy::Long | JTy::Str | JTy::Char) {
                return keep(line, format!("a map whose keys are of type `{}`", key.java_name()));
            }
            format!("dict[{}, {}]", zeno_type(world, key, line)?, zeno_type(world, value, line)?)
        }
        JTy::Set(item, _) => {
            if !matches!(**item, JTy::Int | JTy::Long | JTy::Str | JTy::Char) {
                return keep(line, format!("a set of `{}`, where a set of Zeno holds texts or whole numbers", item.java_name()));
            }
            format!("sets.Set[{}]", zeno_type(world, item, line)?)
        }
        JTy::Class(name) => {
            if world.class_kept(name) || !world.classes.contains_key(name) {
                return keep(line, format!("it uses the class `{name}`, which is kept as Java"));
            }
            world.zeno_name(name)
        }
        JTy::Entry(..) => return keep(line, "a `Map.Entry` other than the variable of a loop over `entrySet()`, whose key and value are read"),
        JTy::Byte | JTy::Short => return keep(line, format!("a `{}`, a smaller whole number, which this converter keeps as Java", ty.java_name())),
        JTy::Float => return keep(line, "a `float`, a number of 32 bits, which Zeno shows otherwise"),
        JTy::Void => return keep(line, "a value whose type the converter does not know"),
    })
}

/// Whether a type has a part whose type is not known (`new ArrayList<>()`).
fn unknown(ty: &JTy) -> bool {
    match ty {
        JTy::Void => true,
        JTy::Array(item) | JTy::List(item) => unknown(item),
        JTy::Map(key, value, _) => unknown(key) || unknown(value),
        JTy::Set(item, _) => unknown(item),
        _ => false,
    }
}

/// A map's declared type with the kind of map its value is: `Map` says
/// nothing of the order, and `new LinkedHashMap<>()` does.
pub fn with_kind(declared: JTy, value: &JTy) -> JTy {
    match (declared, value) {
        (JTy::Map(key, item, _), JTy::Map(_, _, kind)) => JTy::Map(key, item, *kind),
        (JTy::Set(item, _), JTy::Set(_, kind)) => JTy::Set(item, *kind),
        (declared, _) => declared,
    }
}

/// Whether a value of type `from` may be stored where `to` is said, for
/// a list, a map or an object.
fn fits(from: &JTy, to: &JTy) -> bool {
    match (from, to) {
        (JTy::Void, _) => true,
        (JTy::Array(a), JTy::Array(b)) => fits(a, b) && **a != JTy::Void || **a == JTy::Void,
        (JTy::List(a), JTy::List(b)) => fits(a, b),
        (JTy::Map(k1, v1, _), JTy::Map(k2, v2, _)) => fits(k1, k2) && fits(v1, v2),
        (JTy::Set(a, _), JTy::Set(b, _)) => fits(a, b),
        (a, b) => a == b,
    }
}

/// The value a variable of this type starts with, in a field of Java or
/// a new array.
pub fn zero(world: &World, ty: &JTy, line: usize) -> Kept<String> {
    Ok(match ty {
        JTy::Int | JTy::Long => "0".into(),
        JTy::Double => "0.0".into(),
        JTy::Bool => "false".into(),
        // A `char` starts as zero, which no text of Zeno holds (98.1).
        JTy::Char => return keep(line, "a `char` that starts as zero, which a text of Zeno cannot hold"),
        JTy::Str | JTy::Class(_) | JTy::Array(_) | JTy::List(_) | JTy::Map(..) | JTy::Set(..) | JTy::Builder => {
            return keep(line, format!("a `{}` that starts as `null`", ty.java_name()))
        }
        _ => {
            zeno_type(world, ty, line)?;
            return keep(line, "a value whose type the converter does not know");
        }
    })
}

/// The place a loop or a `switch` sets for `break` and `continue`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Breakable {
    /// A loop, and whether `continue` means the same in what is written:
    /// it does not in a `for` written as `while`, whose step `continue`
    /// would pass by.
    Loop(bool),
    Switch,
}

#[derive(Debug, Clone)]
struct Local {
    zeno: String,
    ty: JTy,
    boxed: bool,
}

/// Writes the Zeno for one piece.
pub struct W<'a> {
    pub world: &'a World,
    pub out: Vec<String>,
    depth: usize,
    scopes: Vec<HashMap<String, Local>>,
    /// The names declared in each scope of the Zeno written, and whether
    /// with `var`: Java's blocks inside a block are not scopes here.
    zscopes: Vec<HashMap<String, (String, bool)>>,
    ret: JTy,
    /// The class whose method is being written.
    this: Option<String>,
    pub helpers: BTreeSet<Helper>,
    pub notes: Vec<(Note, usize)>,
    pub imports: BTreeSet<&'static str>,
    breakables: Vec<Breakable>,
    /// The variables of the method that something gives a new value, or
    /// that are declared more than once.
    assigned: HashSet<String>,
    taken: HashSet<String>,
    /// The name of the value of each `Map.Entry` gone through, by the name
    /// of its key (150.1).
    entry_values: HashMap<String, String>,
    /// Lines to write before the statement being written: the values
    /// of `? :` worked out in front.
    pre: Vec<String>,
    /// Whether `pre` may take lines: not in the test of a loop.
    hoist: bool,
    comments: Vec<Comment>,
    next_comment: usize,
    /// Notes met since the last line was written.
    pending: Vec<Note>,
}

impl<'a> W<'a> {
    pub fn new(world: &'a World, comments: Vec<Comment>) -> W<'a> {
        W {
            world,
            out: Vec::new(),
            depth: 0,
            scopes: vec![HashMap::new()],
            zscopes: vec![HashMap::new()],
            ret: JTy::Void,
            this: None,
            helpers: BTreeSet::new(),
            notes: Vec::new(),
            imports: BTreeSet::new(),
            breakables: Vec::new(),
            assigned: HashSet::new(),
            taken: HashSet::new(),
            entry_values: HashMap::new(),
            pre: Vec::new(),
            hoist: false,
            comments,
            next_comment: 0,
            pending: Vec::new(),
        }
    }

    pub fn line(&mut self, text: impl AsRef<str>) {
        let text = text.as_ref();
        for note in std::mem::take(&mut self.pending) {
            self.out.push(format!("{}{NOTE_MARK}{}", "    ".repeat(self.depth), note as u8));
        }
        if text.is_empty() {
            self.out.push(String::new());
        } else {
            self.out.push(format!("{}{}", "    ".repeat(self.depth), text));
        }
    }

    fn comments_before(&mut self, line: usize) {
        while self.next_comment < self.comments.len() && self.comments[self.next_comment].line < line {
            let lines = self.comments[self.next_comment].lines.clone();
            for text in lines {
                self.line(format!("#{text}"));
            }
            self.next_comment += 1;
        }
    }

    pub fn rest_of_comments(&mut self) {
        self.comments_before(usize::MAX);
    }

    fn fresh(&mut self, base: &str) -> String {
        let mut name = base.to_string();
        let mut n = 2;
        while self.world.used.contains(&name) || self.taken.contains(&name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        self.taken.insert(name.clone());
        name
    }

    fn lookup(&self, name: &str) -> Option<&Local> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    fn declare(&mut self, name: &str, local: Local) {
        self.scopes.last_mut().expect("a scope").insert(name.to_string(), local);
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
        self.zscopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
        self.zscopes.pop();
    }

    fn note(&mut self, note: Note, line: usize) {
        self.notes.push((note, line));
        if !self.pending.contains(&note) {
            self.pending.push(note);
        }
    }

    fn helper(&mut self, helper: Helper) {
        self.helpers.insert(helper);
        for needed in helper.needs() {
            self.helper(needed);
        }
    }

    fn flush_pre(&mut self) {
        for line in std::mem::take(&mut self.pre) {
            self.line(line);
        }
    }

    // ------------------------------------------------------------- Values

    /// The value of Java as one that is exact: an `int` that only has the
    /// right low bits is cut to them.
    fn exact(&mut self, v: Val) -> Val {
        if v.exact {
            return v;
        }
        Val { code: format!("i32.wrap({})", v.code), prec: ATOM, exact: true, nonneg: false, bits: 31, value: None, literal: false, ..v }
    }

    /// A whole number of Java as a number: a `char` is its code.
    fn number(&mut self, v: Val, line: usize) -> Kept<Val> {
        match v.ty {
            JTy::Int | JTy::Long => Ok(v),
            JTy::Char => {
                if let Some(letter) = v.text.as_ref().and_then(|text| text.chars().next()) {
                    let code = letter as i128;
                    return Ok(Val { nonneg: true, value: Some(code), ..Val::new(format!("{}.code()", v.code), ATOM, JTy::Int) });
                }
                Ok(Val { nonneg: true, value: None, bits: 16, ..Val::new(format!("{}.code()", paren(&v, ATOM)), ATOM, JTy::Int) })
            }
            _ => keep(line, format!("a `{}` used as a number", v.ty.java_name())),
        }
    }

    /// A number as a float, as Java widens one.
    fn float_side(&mut self, v: Val, line: usize) -> Kept<Val> {
        match v.ty {
            JTy::Double => Ok(v),
            JTy::Int | JTy::Long | JTy::Char => {
                let v = self.number(v, line)?;
                if v.literal {
                    if let Some(value) = v.value {
                        return Ok(Val::new(format!("{value}.0"), if value < 0 { UNARY } else { ATOM }, JTy::Double));
                    }
                }
                let v = self.exact(v);
                Ok(Val::new(format!("float({})", v.code), ATOM, JTy::Double))
            }
            _ => keep(line, format!("a `{}` used as a number", v.ty.java_name())),
        }
    }

    pub fn expr(&mut self, e: &Expr) -> Kept<Val> {
        let line = e.line;
        match &e.kind {
            E::Int { text, value, long } => Ok(int_literal(text, *value, *long, false)),
            E::Float { text, single } => {
                if *single {
                    return keep(line, "a `float`, a number of 32 bits, which Zeno shows otherwise");
                }
                let mut code = text.clone();
                if code.starts_with('.') {
                    code.insert(0, '0');
                }
                if let Some(point) = code.find('.') {
                    if !code[point + 1..].starts_with(|c: char| c.is_ascii_digit()) {
                        code.insert(point + 1, '0');
                    }
                } else if let Some(at) = code.find('e') {
                    code.insert_str(at, ".0");
                }
                Ok(Val::new(code, ATOM, JTy::Double))
            }
            E::Char(code) => {
                let Some(letter) = char::from_u32(*code) else {
                    return keep(line, "a `char` that is half of a letter of UTF-16");
                };
                match zeno_text(&letter.to_string(), '"') {
                    Some(text) => Ok(Val { text: Some(letter.to_string()), ..Val::new(text, ATOM, JTy::Char) }),
                    None => keep(line, "a letter that is a zero, which no text of Zeno holds"),
                }
            }
            E::Str(text, block) => {
                if text.chars().any(|c| c as u32 > 0xFFFF) {
                    return keep(line, "a text with a letter past U+FFFF, which Java counts as two");
                }
                match zeno_text(text, '"') {
                    // A text block is a text over several lines (119).
                    Some(code) => {
                        let code = if *block { crate::convert::long_text(&code).unwrap_or(code) } else { code };
                        Ok(Val { text: Some(text.clone()), ..Val::new(code, ATOM, JTy::Str) })
                    }
                    None => keep(line, "a text with a zero in it, which no text of Zeno holds"),
                }
            }
            E::Bool(value) => Ok(Val::new(if *value { "true" } else { "false" }, ATOM, JTy::Bool)),
            E::Null => keep(line, "`null`, which Zeno has as `none` of an optional"),
            E::Name(name) => self.name(name, line),
            E::MethodRef(class, method) => keep(line, format!("a reference to a method (`{class}::{method}`) given where the converter does not read it")),
            E::This => match &self.this {
                Some(class) => Ok(Val::new("self", ATOM, JTy::Class(class.clone()))),
                None => keep(line, "`this` outside a method of an object"),
            },
            E::Field(base, field) => self.field(base, field, line),
            E::Call(target, name, args) => self.call(target.as_deref(), name, args, line),
            E::Index(base, index) => {
                let b = self.expr(base)?;
                let JTy::Array(item) = b.ty.clone() else {
                    return keep(line, format!("`[ ]` on a `{}`", b.ty.java_name()));
                };
                let i = self.index_value(index)?;
                Ok(Val::new(format!("{}[{}]", paren(&b, ATOM), i.code), ATOM, *item))
            }
            E::New(ty, args) => self.new_value(ty, args, line),
            E::NewArray(item, sizes, more) => {
                if *more > 0 {
                    return keep(line, "an array of arrays whose inner sizes are not given");
                }
                let zero = zero(self.world, item, line)?;
                zeno_type(self.world, item, line)?;
                match sizes.as_slice() {
                    [size] => {
                        let n = self.index_value(size)?;
                        Ok(Val::new(format!("[{zero}] * {}", paren(&n, MUL + 1)), MUL, JTy::Array(Box::new(item.clone()))))
                    }
                    [outer, inner] => {
                        let n = self.index_value(outer)?;
                        let m = self.index_value(inner)?;
                        if !(m.literal || simple_name(inner)) {
                            return keep(line, "an array of arrays whose inner size is worked out each time");
                        }
                        let each = self.fresh("row");
                        Ok(Val::new(
                            format!("[[{zero}] * {} for {each} in range(0, {})]", paren(&m, MUL + 1), n.code),
                            ATOM,
                            JTy::Array(Box::new(JTy::Array(Box::new(item.clone())))),
                        ))
                    }
                    _ => keep(line, "an array of more than two sizes"),
                }
            }
            E::ArrayLit(ty, items) => match ty {
                Some(ty) => self.array_literal(ty, items, line),
                None => keep(line, "`{ }` where only a value is taken"),
            },
            E::Unary(op, operand) => self.unary(op, operand, line),
            E::Binary(op, left, right) => self.binary(op, left, right, line),
            E::Assign(..) => keep(line, "an assignment used as a value"),
            E::Pre(inc, _) | E::Post(inc, _) => keep(line, format!("`{}` inside an expression", if *inc { "++" } else { "--" })),
            E::Cond(test, yes, no) => self.chosen(test, yes, no, None, line),
            E::Switch(value, cases, default) => self.switched(value, cases, default, None, line),
            E::Cast(ty, operand) => self.cast(ty, operand, line),
        }
    }

    /// A whole number used as a place in a list: exact.
    fn index_value(&mut self, e: &Expr) -> Kept<Val> {
        let v = self.expr(e)?;
        let v = self.number(v, e.line)?;
        if v.ty != JTy::Int {
            return keep(e.line, "a `long` used as a place in an array");
        }
        Ok(self.exact(v))
    }

    fn name(&mut self, name: &str, line: usize) -> Kept<Val> {
        if let Some(local) = self.lookup(name).cloned() {
            return Ok(Val { boxed: local.boxed, ..Val::new(local.zeno, ATOM, local.ty) });
        }
        let world = self.world;
        if let Some(class) = self.this.clone() {
            if let Some(field) = world.classes.get(&class).and_then(|info| info.class.fields.iter().find(|field| field.name == name)) {
                return Ok(Val { boxed: field.boxed, ..Val::new(format!("self.{}", world.zeno_name(name)), ATOM, field.ty.clone()) });
            }
        }
        if let Some(global) = world.globals.get(name) {
            if world.kept.contains(&global.unit) && !global.constant {
                return keep(line, format!("it uses `{name}`, a variable that is kept as Java"));
            }
            if world.kept.contains(&global.unit) {
                return keep(line, format!("it uses `{name}`, which is kept as Java"));
            }
            return Ok(Val { boxed: global.boxed, ..Val::new(world.zeno_name(name), ATOM, global.ty.clone()) });
        }
        keep(line, format!("the name `{name}`, which the converter does not know"))
    }

    fn field(&mut self, base: &Expr, field: &str, line: usize) -> Kept<Val> {
        if let E::Name(owner) = &base.kind {
            if self.lookup(owner).is_none() && !self.is_field_name(owner) {
                match (owner.as_str(), field) {
                    ("Math", "PI") => {
                        self.imports.insert("math");
                        return Ok(Val::new("math.pi", ATOM, JTy::Double));
                    }
                    ("Math", "E") => {
                        self.imports.insert("math");
                        return Ok(Val::new("math.e", ATOM, JTy::Double));
                    }
                    ("Integer", "MAX_VALUE") => return Ok(int_literal("2147483647", i32::MAX as u64, false, false)),
                    ("Integer", "MIN_VALUE") => return Ok(int_literal("2147483648", 1 << 31, false, true)),
                    ("Long", "MAX_VALUE") => return Ok(int_literal("9223372036854775807", i64::MAX as u64, true, false)),
                    ("Long", "MIN_VALUE") => return Ok(int_literal("9223372036854775808", 1 << 63, true, true)),
                    _ => {}
                }
                if *owner == self.world.main_class {
                    // `Main.max` beside a parameter `max`: the name alone
                    // would be the parameter (156.23).
                    if self.lookup(field).is_some() {
                        return keep(line, format!("`{owner}.{field}` where `{field}` is also a variable of the method"));
                    }
                    return self.name(field, line);
                }
                if owner.starts_with(|c: char| c.is_ascii_uppercase()) {
                    return keep(line, format!("`{owner}.{field}`"));
                }
            }
        }
        let b = self.expr(base)?;
        match &b.ty {
            JTy::Array(_) if field == "length" => Ok(Val { nonneg: true, bits: 31, ..Val::new(format!("len({})", b.code), ATOM, JTy::Int) }),
            JTy::Class(class) => {
                let info = self.world.classes.get(class);
                let Some(found) = info.and_then(|info| info.class.fields.iter().find(|var| var.name == field)) else {
                    return keep(line, format!("the field `{field}` of `{class}`"));
                };
                let ty = found.ty.clone();
                let boxed = found.boxed;
                Ok(Val { boxed, ..Val::new(format!("{}.{}", paren(&b, ATOM), self.world.zeno_name(field)), ATOM, ty) })
            }
            other => keep(line, format!("the field `{field}` of a `{}`", other.java_name())),
        }
    }

    fn is_field_name(&self, name: &str) -> bool {
        self.this.as_ref().is_some_and(|class| self.world.classes.get(class).is_some_and(|info| info.class.fields.iter().any(|field| field.name == name)))
            || self.world.globals.contains_key(name)
    }

    fn unary(&mut self, op: &str, operand: &Expr, line: usize) -> Kept<Val> {
        if op == "-" {
            if let E::Int { text, value, long } = &operand.kind {
                return Ok(int_literal(text, *value, *long, true));
            }
            if let E::Float { .. } = &operand.kind {
                let v = self.expr(operand)?;
                return Ok(Val { code: format!("-{}", v.code), prec: UNARY, ..v });
            }
        }
        let v = self.expr(operand)?;
        match op {
            "!" => {
                if v.ty != JTy::Bool {
                    return keep(line, "`!` of a value that is not a boolean");
                }
                Ok(Val::new(format!("not {}", paren(&v, NOT)), NOT, JTy::Bool))
            }
            "+" => {
                if v.ty == JTy::Char {
                    return self.number(v, line);
                }
                if !matches!(v.ty, JTy::Int | JTy::Long | JTy::Double) {
                    return keep(line, "`+` of a value that is not a number");
                }
                Ok(v)
            }
            "-" => {
                if v.ty == JTy::Double {
                    return Ok(Val::new(format!("-{}", paren(&v, UNARY)), UNARY, JTy::Double));
                }
                let v = self.number(v, line)?;
                let bits = bits_of(&v) + 1;
                // `-x` has the low bits of the value: it stays as exact as `x`
                // was, but for the least `int`, which Java leaves as it is.
                let exact = v.exact && v.ty == JTy::Long;
                Ok(Val { exact, bits, nonneg: false, value: None, literal: false, ..Val::new(format!("-{}", paren(&v, UNARY)), UNARY, v.ty.clone()) })
            }
            _ => {
                // `~`
                let v = self.number(v, line)?;
                let bits = bits_of(&v) + 1;
                Ok(Val { exact: v.exact, bits, nonneg: false, value: None, literal: false, ..Val::new(format!("~{}", paren(&v, UNARY)), UNARY, v.ty.clone()) })
            }
        }
    }

    pub fn cond(&mut self, e: &Expr) -> Kept<Val> {
        let v = self.expr(e)?;
        if v.ty != JTy::Bool {
            return keep(e.line, "a test that is not a boolean");
        }
        Ok(v)
    }

    fn binary(&mut self, op: &'static str, left: &Expr, right: &Expr, line: usize) -> Kept<Val> {
        if op == "&&" || op == "||" {
            let l = self.cond(left)?;
            let r = self.cond(right)?;
            let prec = if op == "&&" { AND } else { OR };
            let word = if op == "&&" { "and" } else { "or" };
            return Ok(Val::new(format!("{} {word} {}", paren(&l, prec), paren(&r, prec + 1)), prec, JTy::Bool));
        }
        let l = self.expr(left)?;
        let r = self.expr(right)?;
        if op == "+" && (matches!(l.ty, JTy::Str) || matches!(r.ty, JTy::Str)) {
            let mut parts = self.text_of(l, line)?;
            parts.extend(self.text_of(r, line)?);
            let (code, prec) = self.render(&parts, line)?;
            return Ok(Val { parts: Some(parts), ..Val::new(code, prec, JTy::Str) });
        }
        if matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=") {
            return self.compare(op, l, r, line);
        }
        if l.ty == JTy::Bool || r.ty == JTy::Bool {
            if l.ty == JTy::Bool && r.ty == JTy::Bool && op == "^" {
                return Ok(Val::new(format!("{} != {}", paren(&l, CMP + 1), paren(&r, CMP + 1)), CMP, JTy::Bool));
            }
            return keep(line, format!("`{op}` of two booleans, which Java works out on both sides"));
        }
        self.arith(op, l, r, line)
    }

    fn compare(&mut self, op: &str, l: Val, r: Val, line: usize) -> Kept<Val> {
        let equality = op == "==" || op == "!=";
        let (l, r) = match (&l.ty, &r.ty) {
            (JTy::Char, JTy::Char) if equality => (l, r),
            (JTy::Bool, JTy::Bool) if equality => (l, r),
            (JTy::Double, _) | (_, JTy::Double) => (self.float_side(l, line)?, self.float_side(r, line)?),
            (JTy::Int | JTy::Long | JTy::Char, JTy::Int | JTy::Long | JTy::Char) => {
                if equality && l.boxed && r.boxed {
                    return keep(line, "`==` of two boxed numbers, which Java compares as objects");
                }
                let l = self.number(l, line)?;
                let r = self.number(r, line)?;
                (self.exact(l), self.exact(r))
            }
            (JTy::Str, JTy::Str) => return keep(line, format!("`{op}` of two texts, which Java compares as objects: `equals` compares the letters")),
            (a, b) => return keep(line, format!("`{op}` of a `{}` and a `{}`", a.java_name(), b.java_name())),
        };
        Ok(Val::new(format!("{} {op} {}", paren(&l, CMP + 1), paren(&r, CMP + 1)), CMP, JTy::Bool))
    }

    /// A sum of two numbers, as Java works it out.
    pub fn arith(&mut self, op: &'static str, l: Val, r: Val, line: usize) -> Kept<Val> {
        if l.ty == JTy::Double || r.ty == JTy::Double {
            if !matches!(op, "+" | "-" | "*" | "/") {
                return keep(line, format!("`{op}` of a `double`"));
            }
            let l = self.float_side(l, line)?;
            let r = self.float_side(r, line)?;
            let prec = prec_of(op);
            // Java gives Infinity or NaN where Zeno stops (audit
            // convert-js-java-18).
            if op == "/" && !r.code.trim_start_matches('-').parse::<f64>().is_ok_and(|n| n != 0.0) {
                self.note(Note::JavaDivide, line);
            }
            return Ok(Val::new(format!("{} {op} {}", paren(&l, prec), paren(&r, prec + 1)), prec, JTy::Double));
        }
        let l = self.number(l, line)?;
        let r = self.number(r, line)?;
        let long = l.ty == JTy::Long || r.ty == JTy::Long;
        if matches!(op, "<<" | ">>" | ">>>") {
            return self.shift(op, l, r, line);
        }
        let ty = if long { JTy::Long } else { JTy::Int };
        let prec = prec_of(op);
        if long {
            // A `long` is exact in Zeno, which stops where it would go round.
            let l = self.exact(l);
            let r = self.exact(r);
            return self.whole_op(op, l, r, JTy::Long, line);
        }
        match op {
            "+" | "-" | "*" => {
                let (mut l, mut r) = (l, r);
                let mut bits = if op == "*" { bits_of(&l) + bits_of(&r) } else { bits_of(&l).max(bits_of(&r)) + 1 };
                if bits > 62 {
                    l = self.exact(l);
                    r = self.exact(r);
                    bits = if op == "*" { bits_of(&l) + bits_of(&r) } else { bits_of(&l).max(bits_of(&r)) + 1 };
                }
                if let (Some(a), Some(b)) = (l.value, r.value) {
                    if l.literal && r.literal {
                        let value = match op {
                            "+" => a + b,
                            "-" => a - b,
                            _ => a * b,
                        };
                        if value >= i32::MIN as i128 && value <= i32::MAX as i128 {
                            let code = format!("{} {op} {}", paren(&l, prec), paren(&r, prec + 1));
                            return Ok(Val { value: Some(value), nonneg: value >= 0, ..Val::new(code, prec, ty) });
                        }
                    }
                }
                // A `+` or `-` of two exact `int`s is exact in Zeno: Java
                // would go round past 32 bits, which is not promised
                // (docs/convert-java.md). A `*` goes round as Java's does.
                let exact = op != "*" && l.exact && r.exact;
                let nonneg = l.nonneg && r.nonneg && op != "-";
                let code = format!("{} {op} {}", paren(&l, prec), paren(&r, prec + 1));
                Ok(Val { exact, bits, nonneg: nonneg && exact, ..Val::new(code, prec, ty) })
            }
            "&" | "|" | "^" => {
                // On the low 32 bits, these give the low 32 bits.
                let exact = l.exact && r.exact;
                let mask = |v: &Val| v.exact && v.nonneg && v.value.is_some_and(|value| value <= i32::MAX as i128);
                let code = format!("{} {op} {}", paren(&l, prec), paren(&r, prec + 1));
                if op == "&" && (mask(&l) || mask(&r)) {
                    return Ok(Val { nonneg: true, bits: 31, ..Val::new(code, prec, ty) });
                }
                Ok(Val { exact, bits: bits_of(&l).max(bits_of(&r)) + 1, nonneg: exact && l.nonneg && r.nonneg && op != "^", ..Val::new(code, prec, ty) })
            }
            _ => {
                let l = self.exact(l);
                let r = self.exact(r);
                self.whole_op(op, l, r, ty, line)
            }
        }
    }

    /// `+ - * / % & | ^` of two exact whole numbers.
    fn whole_op(&mut self, op: &'static str, l: Val, r: Val, ty: JTy, line: usize) -> Kept<Val> {
        let prec = prec_of(op);
        let both = l.nonneg && r.nonneg;
        match op {
            "/" | "%" => {
                if both {
                    let zop = if op == "/" { "//" } else { "%" };
                    return Ok(Val { nonneg: true, ..Val::new(format!("{} {zop} {}", paren(&l, MUL), paren(&r, MUL + 1)), MUL, ty) });
                }
                let helper = if op == "/" { Helper::Divide } else { Helper::Remainder };
                self.helper(helper);
                let name = if op == "/" { "java_divide" } else { "java_remainder" };
                Ok(Val::new(format!("{name}({}, {})", l.code, r.code), ATOM, ty))
            }
            "+" | "-" | "*" | "&" | "|" | "^" => {
                let nonneg = both && op != "-" && op != "^";
                Ok(Val { nonneg, ..Val::new(format!("{} {op} {}", paren(&l, prec), paren(&r, prec + 1)), prec, ty) })
            }
            other => keep(line, format!("the operator `{other}`")),
        }
    }

    fn shift(&mut self, op: &'static str, l: Val, r: Val, line: usize) -> Kept<Val> {
        let long = l.ty == JTy::Long;
        let width: i128 = if long { 63 } else { 31 };
        let r = self.exact(r);
        // Java takes the count's low 5 bits (6 for a `long`).
        let (count, by) = match r.value {
            Some(value) if r.literal => ((value & width).to_string(), Some(value & width)),
            _ => (format!("({} & {width})", paren(&r, BAND + 1)), None),
        };
        match op {
            "<<" => {
                if long {
                    return Ok(Val::new(format!("{} << {count}", paren(&l, SHIFT)), SHIFT, JTy::Long));
                }
                let more = by.map(|by| by as u32).unwrap_or(31);
                let mut l = l;
                if bits_of(&l) + more > 62 {
                    l = self.exact(l);
                }
                let bits = bits_of(&l) + more;
                Ok(Val { exact: false, bits, nonneg: false, ..Val::new(format!("{} << {count}", paren(&l, SHIFT)), SHIFT, JTy::Int) })
            }
            ">>" => {
                let l = self.exact(l);
                let nonneg = l.nonneg;
                Ok(Val { nonneg, ..Val::new(format!("{} >> {count}", paren(&l, SHIFT)), SHIFT, l.ty.clone()) })
            }
            _ => {
                if long {
                    return keep(line, "`>>>` of a `long`");
                }
                match by {
                    Some(by) if by > 0 => {
                        let l = self.exact(l);
                        Ok(Val { nonneg: true, ..Val::new(format!("({} & 0xFFFFFFFF) >> {count}", paren(&l, BAND)), SHIFT, JTy::Int) })
                    }
                    _ => keep(line, "`>>>` by a count that is not written out, or by 0"),
                }
            }
        }
    }

    fn cast(&mut self, ty: &JTy, operand: &Expr, line: usize) -> Kept<Val> {
        let v = self.expr(operand)?;
        match (ty, &v.ty) {
            (JTy::Int, JTy::Int) | (JTy::Long, JTy::Long) | (JTy::Double, JTy::Double) | (JTy::Char, JTy::Char) => Ok(v),
            (JTy::Int, JTy::Char) | (JTy::Long, JTy::Char) => {
                let v = self.number(v, line)?;
                Ok(Val { ty: ty.clone(), ..v })
            }
            (JTy::Long, JTy::Int) => {
                let v = self.exact(v);
                Ok(Val { ty: JTy::Long, ..v })
            }
            (JTy::Int, JTy::Long) => Ok(Val { exact: false, bits: 63, ty: JTy::Int, nonneg: false, value: None, literal: false, ..v }),
            (JTy::Double, JTy::Int | JTy::Long | JTy::Char) => self.float_side(v, line),
            (JTy::Int | JTy::Long, JTy::Double) => {
                // Java cuts toward zero, as `int( )` does, and past the size
                // of the type gives the largest one (audit
                // convert-js-java-22).
                self.helper(Helper::CastInt);
                let bits = if *ty == JTy::Int { 32 } else { 64 };
                Ok(Val::new(format!("java_cast({}, {bits})", v.code), ATOM, ty.clone()))
            }
            (JTy::Char, JTy::Int | JTy::Long) => {
                let v = self.exact(v);
                if let Some(value) = v.value {
                    if let Some(letter) = u32::try_from(value).ok().and_then(char::from_u32) {
                        if let Some(text) = zeno_text(&letter.to_string(), '"') {
                            return Ok(Val { text: Some(letter.to_string()), ..Val::new(text, ATOM, JTy::Char) });
                        }
                    }
                }
                Ok(Val::new(format!("char({})", v.code), ATOM, JTy::Char))
            }
            _ => keep(line, format!("a cast of a `{}` to `{}`", v.ty.java_name(), ty.java_name())),
        }
    }

    /// `test ? a : b`, as Zeno's `if test { a } else { b }`, written in
    /// place (decision 108.3): only the value chosen is worked out, as in
    /// Java. Each value is held to the type of the place it goes, or, in
    /// the middle of an expression, to the type Java gives the two: an
    /// `int` beside a `double` is a `double`, as Java makes it.
    fn chosen(&mut self, test: &Expr, yes: &Expr, no: &Expr, to: Option<&JTy>, line: usize) -> Kept<Val> {
        let t = self.cond(test)?;
        let a = self.expr(yes)?;
        let b = self.expr(no)?;
        let ty = match (to, &a.ty, &b.ty) {
            (Some(to), _, _) => to.clone(),
            (None, x, y) if x == y => x.clone(),
            (None, JTy::Double, JTy::Int | JTy::Long | JTy::Char) | (None, JTy::Int | JTy::Long | JTy::Char, JTy::Double) => JTy::Double,
            (None, JTy::Int, JTy::Long) | (None, JTy::Long, JTy::Int) => JTy::Long,
            _ => return keep(line, "`? :` whose two values are of other types"),
        };
        // Zeno's `if` gives one type whichever way the test goes, unless
        // the place it goes says an interface both are (152.1).
        if let (JTy::Class(x), JTy::Class(y)) = (&a.ty, &b.ty) {
            let both = matches!(to, Some(JTy::Class(i)) if (x == i || self.world.implements(x, i)) && (y == i || self.world.implements(y, i)));
            if x != y && !both {
                return keep(line, format!("`? :` that chooses between a `{x}` and a `{y}`, where no interface both are is said: Zeno's `if` gives one type whichever way the test goes"));
            }
        }
        let a = self.store(a, &ty, line)?;
        let b = self.store(b, &ty, line)?;
        // `a ? b : c ? d : e` is a chain: `else if`.
        let text = match matches!(no.kind, E::Cond(..)) && b.starts_with("if ") {
            true => format!("if {} {{ {a} }} else {b}", t.code),
            false => format!("if {} {{ {a} }} else {{ {b} }}", t.code),
        };
        Ok(Val::new(text, 0, ty))
    }

    /// `switch (v) { case a, b -> x; default -> y; }` where a value is
    /// written: a `match` that gives a value (111), its cases on lines.
    fn switched(&mut self, value: &Expr, cases: &[(Vec<Expr>, Expr)], default: &Expr, to: Option<&JTy>, line: usize) -> Kept<Val> {
        let before = self.pre.len();
        let v = self.expr(value)?;
        let v = match v.ty {
            JTy::Int | JTy::Long => self.exact(v),
            JTy::Char | JTy::Str => v,
            _ => return keep(line, format!("a `switch` on a `{}`", v.ty.java_name())),
        };
        let mut written = Vec::new();
        let mut values = Vec::new();
        for (labels, given) in cases {
            let mut said = Vec::new();
            for label in labels {
                let case = self.expr(label)?;
                let same = match (&v.ty, &case.ty) {
                    (JTy::Int | JTy::Long, JTy::Int | JTy::Long | JTy::Char) => Some(self.number(case, label.line)?.code),
                    (JTy::Char, JTy::Char) | (JTy::Str, JTy::Str) if case.literal || matches!(label.kind, E::Str(..) | E::Char(_)) => Some(case.code),
                    _ => None,
                };
                let Some(case) = same else { return keep(label.line, "a `case` of another type than the `switch`") };
                said.push(case);
            }
            written.push(said.join(", "));
            values.push(self.expr(given)?);
        }
        values.push(self.expr(default)?);
        // A value that needs lines of its own would have them run
        // whichever case is taken.
        if self.pre.len() != before {
            self.pre.truncate(before);
            return keep(line, "a `switch` whose values need lines of their own");
        }
        let ty = match to {
            Some(to) => to.clone(),
            None if values.iter().all(|value| value.ty == values[0].ty) => values[0].ty.clone(),
            None => return keep(line, "a `switch` whose values are of other types"),
        };
        let mut stored = Vec::new();
        for value in values {
            stored.push(self.store(value, &ty, line)?);
        }
        let indent = "    ".repeat(self.depth);
        let mut text = format!("match {} {{\n", v.code);
        for (said, value) in written.iter().zip(&stored) {
            text += &format!("{indent}    case {said} {{ {value} }}\n");
        }
        text += &format!("{indent}    case _ {{ {} }}\n{indent}}}", stored[stored.len() - 1]);
        Ok(Val::new(text, 0, ty))
    }

    /// A value stored where `to` is said: in a variable, a field, an
    /// item, given to a parameter, given back.
    pub fn store(&mut self, v: Val, to: &JTy, line: usize) -> Kept<String> {
        match (to, &v.ty) {
            (JTy::Int, JTy::Int) | (JTy::Long, JTy::Long) => Ok(self.exact(v).code),
            (JTy::Long, JTy::Int) => Ok(self.exact(v).code),
            (JTy::Int | JTy::Long, JTy::Char) => Ok(self.number(v, line)?.code),
            (JTy::Double, JTy::Int | JTy::Long | JTy::Char | JTy::Double) => Ok(self.float_side(v, line)?.code),
            (JTy::Char, JTy::Char) | (JTy::Bool, JTy::Bool) | (JTy::Str, JTy::Str) | (JTy::Builder, JTy::Builder) => Ok(v.code),
            (JTy::Char, JTy::Int) if v.literal && v.value.is_some_and(|value| (0..0xD800).contains(&value)) => {
                let letter = char::from_u32(v.value.unwrap_or(0) as u32).unwrap_or('?');
                zeno_text(&letter.to_string(), '"').ok_or(Keep { line, why: "a letter that is a zero, which no text of Zeno holds".into() })
            }
            (JTy::Class(a), JTy::Class(b)) if a == b => Ok(v.code),
            // An object where an interface it implements is said (151.2).
            (JTy::Class(interface), JTy::Class(class)) if self.world.implements(class, interface) => Ok(v.code),
            (JTy::Array(_) | JTy::List(_) | JTy::Map(..) | JTy::Set(..), _) if fits(&v.ty, to) => Ok(v.code),
            _ => keep(line, format!("a `{}` stored where a `{}` is said", v.ty.java_name(), to.java_name())),
        }
    }

    // --------------------------------------------------------------- Text

    /// The parts of a value written as Java writes it, in a text made with
    /// `+` or printed.
    fn text_of(&mut self, v: Val, line: usize) -> Kept<Vec<Part>> {
        if let Some(parts) = v.parts.clone() {
            return Ok(parts);
        }
        if let Some(text) = &v.text {
            return Ok(vec![Part::Text(text.clone())]);
        }
        match &v.ty {
            JTy::Int | JTy::Long => {
                let v = self.exact(v);
                if v.literal {
                    if let Some(value) = v.value {
                        return Ok(vec![Part::Text(value.to_string())]);
                    }
                }
                Ok(vec![Part::Field(v.code, String::new())])
            }
            JTy::Str | JTy::Char | JTy::Bool | JTy::Builder => Ok(vec![Part::Field(v.code, String::new())]),
            JTy::Double => {
                self.note(Note::JavaDouble, line);
                Ok(vec![Part::Field(v.code, String::new())])
            }
            JTy::List(item) => {
                self.shown_items(item, line)?;
                Ok(vec![Part::Field(v.code, String::new())])
            }
            JTy::Class(class) => {
                let has = self.world.classes.get(class).is_some_and(|info| info.class.methods.iter().any(|method| method.name == "toString" && method.params.is_empty() && method.ret == JTy::Str));
                if !has {
                    return keep(line, format!("an object of `{class}` written as a text, which Java writes with its place in memory"));
                }
                Ok(vec![Part::Field(format!("{}.{}()", paren(&v, ATOM), self.world.zeno_name("toString")), String::new())])
            }
            JTy::Array(_) => keep(line, "an array written as a text, which Java writes with its place in memory"),
            JTy::Map(..) => keep(line, "a map written as a text, which Java writes in its own way"),
            JTy::Set(..) => keep(line, "a set written as a text, which Java writes in its own way"),
            other => keep(line, format!("a `{}` written as a text", other.java_name())),
        }
    }

    /// Whether a list of these items is shown as Java shows it.
    fn shown_items(&mut self, item: &JTy, line: usize) -> Kept<()> {
        match item {
            JTy::Int | JTy::Long | JTy::Bool => Ok(()),
            JTy::Double => {
                self.note(Note::JavaDouble, line);
                Ok(())
            }
            JTy::Str | JTy::Char => {
                self.note(Note::JavaShown, line);
                Ok(())
            }
            JTy::List(inner) => self.shown_items(inner, line),
            other => keep(line, format!("a list of `{}` written as a text", other.java_name())),
        }
    }

    /// A text of parts as Zeno code: an f-string, or `+` where a value
    /// has a quote in it.
    fn render(&mut self, parts: &[Part], line: usize) -> Kept<(String, u8)> {
        let fields = parts.iter().any(|part| matches!(part, Part::Field(..)));
        if !fields {
            let text: String = parts.iter().map(|part| if let Part::Text(text) = part { text.as_str() } else { "" }).collect();
            return zeno_text(&text, '"').map(|code| (code, ATOM)).ok_or(Keep { line, why: "a text with a zero in it, which no text of Zeno holds".into() });
        }
        // A value whose code has a text in it is written with the text in
        // single quotes, which an f-string takes inside its braces. A value
        // over several lines (a `match`) cannot go in an f-string at all.
        let parts: Vec<Part> = parts
            .iter()
            .map(|part| match part {
                Part::Field(code, spec) if code.contains('"') && !code.contains('\n') => Part::Field(single_quoted(code).unwrap_or_else(|| code.clone()), spec.clone()),
                other => other.clone(),
            })
            .collect();
        let parts = parts.as_slice();
        let awkward = parts.iter().any(|part| matches!(part, Part::Field(code, _) if code.contains(['"', '{', '}', '\n'])));
        if !awkward {
            let mut out = String::from("f\"");
            for part in parts {
                match part {
                    Part::Text(text) => {
                        let Some(written) = zeno_text(text, '"') else {
                            return keep(line, "a text with a zero in it, which no text of Zeno holds");
                        };
                        out.push_str(&written[1..written.len() - 1].replace('{', "{{").replace('}', "}}"));
                    }
                    Part::Field(code, spec) if spec.is_empty() => out.push_str(&format!("{{{code}}}")),
                    Part::Field(code, spec) => out.push_str(&format!("{{{code}:{spec}}}")),
                }
            }
            out.push('"');
            return Ok((out, ATOM));
        }
        let mut pieces = Vec::new();
        for part in parts {
            match part {
                Part::Text(text) => match zeno_text(text, '"') {
                    Some(code) => pieces.push(code),
                    None => return keep(line, "a text with a zero in it, which no text of Zeno holds"),
                },
                Part::Field(_, spec) if !spec.is_empty() => return keep(line, "a value shown in a format, whose code has a quote in it"),
                Part::Field(code, _) => pieces.push(format!("str({code})")),
            }
        }
        Ok((pieces.join(" + "), ADD))
    }

    /// The text a value is written as, as a `str` of Zeno.
    fn text_code(&mut self, v: Val, line: usize) -> Kept<String> {
        if matches!(v.ty, JTy::Str | JTy::Char | JTy::Builder) && v.parts.is_none() {
            return Ok(v.code);
        }
        let parts = self.text_of(v, line)?;
        Ok(self.render(&parts, line)?.0)
    }

    // -------------------------------------------------------------- Calls

    fn args_for(&mut self, args: &[Expr], params: &[Param], line: usize) -> Kept<Vec<String>> {
        if args.len() != params.len() {
            return keep(line, "a call with another number of values than the method takes");
        }
        let mut out = Vec::new();
        for (arg, param) in args.iter().zip(params) {
            let v = self.expr(arg)?;
            out.push(self.store(v, &param.ty, line)?);
        }
        Ok(out)
    }

    fn call(&mut self, target: Option<&Expr>, name: &str, args: &[Expr], line: usize) -> Kept<Val> {
        let world = self.world;
        // `xs.stream().mapToInt(Integer::intValue).sum()`: the sum of the
        // list (154.3).
        if let (Some(Expr { kind: E::Call(Some(mapped), map, map_args), .. }), "sum", []) = (target, name, args) {
            if let (Some(Expr { kind: E::Call(Some(list), stream, stream_args), .. }), "mapToInt" | "mapToLong", [Expr { kind: E::MethodRef(class, unbox), .. }]) = (Some(&**mapped), map.as_str(), map_args.as_slice()) {
                let unboxes = matches!((class.as_str(), unbox.as_str(), map.as_str()), ("Integer", "intValue", _) | ("Long" | "Integer", "longValue", "mapToLong"));
                if stream == "stream" && stream_args.is_empty() && unboxes {
                    let v = self.expr(list)?;
                    let fits = match (&v.ty, map.as_str()) {
                        (JTy::List(item), "mapToInt") => **item == JTy::Int,
                        (JTy::List(item), _) => matches!(**item, JTy::Int | JTy::Long),
                        _ => false,
                    };
                    if !fits {
                        return keep(line, format!("`{map}` of a stream of other than whole numbers"));
                    }
                    // An `int` sum goes round at 32 bits in Java (65).
                    if map == "mapToInt" {
                        return Ok(Val { exact: true, ..Val::new(format!("i32.wrap(sum({}))", v.code), ATOM, JTy::Int) });
                    }
                    return Ok(Val::new(format!("sum({})", v.code), ATOM, JTy::Long));
                }
            }
        }
        let Some(target) = target else {
            if let Some(class) = self.this.clone() {
                let name = method_of(world, &class, name);
                if let Some(method) = world.classes.get(&class).and_then(|info| info.class.methods.iter().find(|method| method.name == name)) {
                    let (params, ret) = (method.params.clone(), method.ret.clone());
                    let args = self.args_for(args, &params, line)?;
                    return Ok(Val::new(format!("self.{}({})", world.zeno_name(name), args.join(", ")), ATOM, ret));
                }
            }
            return self.static_call(name, args, line);
        };
        if let E::Name(owner) = &target.kind {
            if self.lookup(owner).is_none() && !self.is_field_name(owner) {
                if *owner == world.main_class {
                    return self.static_call(name, args, line);
                }
                if let Some(found) = self.library(owner, name, args, line) {
                    return found;
                }
                if owner.starts_with(|c: char| c.is_ascii_uppercase()) {
                    return keep(line, format!("`{owner}.{name}`, which the converter does not write as Zeno"));
                }
            }
        }
        if let E::Field(base, stream) = &target.kind {
            if matches!(&base.kind, E::Name(system) if system == "System") && (stream == "out" || stream == "err") {
                return keep(line, "something written by `System.out` used as a value");
            }
        }
        let t = self.expr(target)?;
        self.method(t, name, args, line)
    }

    fn static_call(&mut self, name: &str, args: &[Expr], line: usize) -> Kept<Val> {
        let world = self.world;
        let Some(info) = world.functions.get(name) else {
            return keep(line, format!("the method `{name}`, which the converter does not know"));
        };
        let (params, ret) = (info.params.clone(), info.ret.clone());
        if world.kept.contains(&info.unit) {
            if !info.read {
                return keep(line, format!("it calls `{name}`, which is kept as Java and whose first line the converter could not read"));
            }
            let plain = |ty: &JTy| matches!(ty, JTy::Int | JTy::Long | JTy::Double | JTy::Bool | JTy::Char | JTy::Str);
            if !params.iter().all(|param| plain(&param.ty)) || !(plain(&ret) || ret == JTy::Void) {
                return keep(line, format!("it calls `{name}`, which is kept as Java and takes or gives what does not go across to Zeno as it is"));
            }
            let args = self.args_for(args, &params, line)?;
            self.imports.insert("java");
            return Ok(Val::new(format!("{}.{name}({})", world.block, args.join(", ")), ATOM, ret));
        }
        let args = self.args_for(args, &params, line)?;
        Ok(Val::new(format!("{}({})", world.zeno_name(name), args.join(", ")), ATOM, ret))
    }

    /// `Math.max(a, b)`, `Integer.parseInt(s)`: what Java's library has,
    /// called on the name of a class.
    fn library(&mut self, owner: &str, name: &str, args: &[Expr], line: usize) -> Option<Kept<Val>> {
        let found = match (owner, name) {
            ("Math", "abs" | "max" | "min" | "sqrt" | "pow" | "floor" | "ceil" | "round" | "floorMod" | "floorDiv") => self.math(name, args, line),
            ("Integer" | "Long", "parseInt" | "parseLong") => (|| {
                let [arg] = args else { return keep(line, format!("`{owner}.{name}` with other than one value")) };
                let v = self.expr(arg)?;
                if v.ty != JTy::Str {
                    return keep(line, format!("`{owner}.{name}` of a value that is not a text"));
                }
                self.helper(Helper::ParseInt);
                let bits = if owner == "Long" { 64 } else { 32 };
                Ok(Val::new(format!("java_parse_int({}, {bits})", v.code), ATOM, if owner == "Long" { JTy::Long } else { JTy::Int }))
            })(),
            ("Integer" | "Long" | "String" | "Double" | "Boolean" | "Character", "toString" | "valueOf") if owner == "String" || name == "toString" => (|| {
                let [arg] = args else { return keep(line, format!("`{owner}.{name}` with other than one value")) };
                let v = self.expr(arg)?;
                if v.ty == JTy::Char && owner == "String" {
                    return Ok(Val { ty: JTy::Str, ..v });
                }
                let code = self.text_code(v, line)?;
                Ok(Val::new(code, ATOM, JTy::Str))
            })(),
            ("Integer" | "Long", "valueOf") => (|| {
                let [arg] = args else { return keep(line, "`valueOf` with other than one value") };
                let v = self.expr(arg)?;
                if !v.is_int() {
                    return keep(line, "`valueOf` of a value that is not a whole number");
                }
                let v = self.exact(v);
                Ok(Val { boxed: true, ..v })
            })(),
            ("String", "join") => (|| {
                let [sep, list] = args else { return keep(line, "`String.join` of other than one list") };
                let s = self.expr(sep)?;
                let l = self.expr(list)?;
                if s.ty != JTy::Str || !matches!(&l.ty, JTy::List(item) | JTy::Array(item) if **item == JTy::Str) {
                    return keep(line, "`String.join` of other than a list of texts");
                }
                Ok(Val::new(format!("{}.join({})", paren(&l, ATOM), s.code), ATOM, JTy::Str))
            })(),
            ("String", "format") => (|| {
                let Some(Expr { kind: E::Str(format, _), .. }) = args.first() else {
                    return keep(line, "`String.format` whose format is not a text written out");
                };
                let parts = self.format(format, &args[1..], line)?;
                let (code, prec) = self.render(&parts, line)?;
                Ok(Val { parts: Some(parts), ..Val::new(code, prec, JTy::Str) })
            })(),
            ("Character", "isDigit" | "isLetter" | "isUpperCase" | "isLowerCase" | "isWhitespace" | "toUpperCase" | "toLowerCase" | "isLetterOrDigit") => (|| {
                let [arg] = args else { return keep(line, format!("`Character.{name}` with other than one value")) };
                let v = self.expr(arg)?;
                if v.ty != JTy::Char {
                    return keep(line, format!("`Character.{name}` of a value that is not a `char`"));
                }
                self.note(Note::JavaLetters, line);
                let (helper, ty) = match name {
                    "isDigit" => (Helper::IsDigit, JTy::Bool),
                    "isLetter" => (Helper::IsLetter, JTy::Bool),
                    "isUpperCase" => (Helper::IsUpper, JTy::Bool),
                    "isLowerCase" => (Helper::IsLower, JTy::Bool),
                    "isWhitespace" => (Helper::IsSpace, JTy::Bool),
                    "toUpperCase" => (Helper::ToUpper, JTy::Char),
                    "toLowerCase" => (Helper::ToLower, JTy::Char),
                    _ => {
                        self.helper(Helper::IsLetter);
                        self.helper(Helper::IsDigit);
                        return Ok(Val::new(format!("is_letter({0}) or is_digit({0})", v.code), OR, JTy::Bool));
                    }
                };
                self.helper(helper);
                let function = match helper {
                    Helper::IsDigit => "is_digit",
                    Helper::IsLetter => "is_letter",
                    Helper::IsUpper => "is_upper",
                    Helper::IsLower => "is_lower",
                    Helper::IsSpace => "is_space",
                    Helper::ToUpper => "to_upper",
                    _ => "to_lower",
                };
                Ok(Val::new(format!("{function}({})", v.code), ATOM, ty))
            })(),
            ("List", "of") | ("Arrays", "asList") => (|| {
                let mut items = Vec::new();
                let mut item_ty = JTy::Void;
                for arg in args {
                    let v = self.expr(arg)?;
                    if item_ty == JTy::Void {
                        item_ty = v.ty.clone();
                    }
                    if v.ty != item_ty || !matches!(item_ty, JTy::Int | JTy::Long | JTy::Str | JTy::Bool | JTy::Double | JTy::Char) {
                        return keep(line, format!("`{owner}.{name}` of values the converter does not write as a list"));
                    }
                    let v = self.exact(v);
                    items.push(v.code);
                }
                Ok(Val::new(format!("[{}]", items.join(", ")), ATOM, JTy::List(Box::new(item_ty))))
            })(),
            ("Arrays", "toString") => (|| {
                let [arg] = args else { return keep(line, "`Arrays.toString` with other than one value") };
                let v = self.expr(arg)?;
                let JTy::Array(item) = v.ty.clone() else { return keep(line, "`Arrays.toString` of a value that is not an array") };
                if matches!(*item, JTy::Array(_)) {
                    return keep(line, "`Arrays.toString` of an array of arrays");
                }
                self.shown_items(&item, line)?;
                Ok(Val::new(format!("f\"{{{}}}\"", v.code), ATOM, JTy::Str))
            })(),
            _ => return None,
        };
        Some(found)
    }

    fn math(&mut self, name: &str, args: &[Expr], line: usize) -> Kept<Val> {
        let mut values = Vec::new();
        for arg in args {
            values.push(self.expr(arg)?);
        }
        match (name, values.as_slice()) {
            ("abs", [v]) => match v.ty {
                JTy::Double => Ok(Val::new(format!("abs({})", v.code), ATOM, JTy::Double)),
                JTy::Int | JTy::Long => {
                    let v = self.exact(v.clone());
                    Ok(Val { nonneg: true, ..Val::new(format!("abs({})", v.code), ATOM, v.ty.clone()) })
                }
                _ => keep(line, "`Math.abs` of a value that is not a number"),
            },
            ("max" | "min", [a, b]) => {
                let ty = if a.ty == JTy::Double || b.ty == JTy::Double {
                    JTy::Double
                } else if a.ty == JTy::Long || b.ty == JTy::Long {
                    JTy::Long
                } else {
                    JTy::Int
                };
                let (a, b) = (a.clone(), b.clone());
                let a = self.store(a, &ty, line)?;
                let b = self.store(b, &ty, line)?;
                Ok(Val::new(format!("{name}({a}, {b})"), ATOM, ty))
            }
            ("sqrt", [v]) => {
                let v = self.float_side(v.clone(), line)?;
                self.imports.insert("math");
                Ok(Val::new(format!("math.sqrt({})", v.code), ATOM, JTy::Double))
            }
            ("pow", [a, b]) => {
                let a = self.float_side(a.clone(), line)?;
                let b = self.float_side(b.clone(), line)?;
                Ok(Val::new(format!("{} ** {}", paren(&a, POW + 1), paren(&b, POW)), POW, JTy::Double))
            }
            ("floor" | "ceil", [v]) => {
                let v = self.float_side(v.clone(), line)?;
                self.imports.insert("math");
                Ok(Val::new(format!("float(math.{name}({}))", v.code), ATOM, JTy::Double))
            }
            ("round", [v]) => {
                if v.ty != JTy::Double {
                    return keep(line, "`Math.round` of a value that is not a `double`");
                }
                self.imports.insert("math");
                Ok(Val::new(format!("math.floor({} + 0.5)", paren(v, ADD)), ATOM, JTy::Long))
            }
            ("floorMod" | "floorDiv", [a, b]) => {
                if !a.is_int() || !b.is_int() {
                    return keep(line, format!("`Math.{name}` of values that are not whole numbers"));
                }
                let ty = if a.ty == JTy::Long || b.ty == JTy::Long { JTy::Long } else { JTy::Int };
                let a = self.exact(a.clone());
                let b = self.exact(b.clone());
                let op = if name == "floorMod" { "%" } else { "//" };
                Ok(Val::new(format!("{} {op} {}", paren(&a, MUL), paren(&b, MUL + 1)), MUL, ty))
            }
            _ => keep(line, format!("`Math.{name}` with these values")),
        }
    }

    /// A method called on a value: of a text, a list, a map, a builder,
    /// an object of the file.
    fn method(&mut self, t: Val, name: &str, args: &[Expr], line: usize) -> Kept<Val> {
        let one = |w: &mut W, args: &[Expr]| -> Kept<Val> {
            let [arg] = args else { return keep(line, format!("`{name}` with other than one value")) };
            w.expr(arg)
        };
        let base = paren(&t, ATOM);
        match t.ty.clone() {
            JTy::Str | JTy::Builder => {
                let builder = t.ty == JTy::Builder;
                match (name, args.len()) {
                    ("length", 0) => Ok(Val { nonneg: true, bits: 31, ..Val::new(format!("len({})", t.code), ATOM, JTy::Int) }),
                    ("charAt", 1) => {
                        let i = self.index_value(&args[0])?;
                        Ok(Val::new(format!("{base}[{}]", i.code), ATOM, JTy::Char))
                    }
                    ("toString", 0) => Ok(Val { ty: JTy::Str, ..t }),
                    ("isEmpty", 0) if !builder => Ok(Val::new(format!("len({}) == 0", t.code), CMP, JTy::Bool)),
                    ("equals", 1) if !builder => {
                        let other = one(self, args)?;
                        if other.ty != JTy::Str {
                            return keep(line, "`equals` of a text and a value that is not a text");
                        }
                        Ok(Val::new(format!("{} == {}", paren(&t, CMP + 1), paren(&other, CMP + 1)), CMP, JTy::Bool))
                    }
                    ("contains" | "startsWith" | "endsWith" | "indexOf", 1) if !builder => {
                        let other = one(self, args)?;
                        let letter = other.ty == JTy::Char && name == "indexOf";
                        if other.ty != JTy::Str && !letter {
                            return keep(line, format!("`{name}` of a value that is not a text"));
                        }
                        Ok(match name {
                            "contains" => Val::new(format!("{} in {}", paren(&other, CMP + 1), paren(&t, CMP + 1)), CMP, JTy::Bool),
                            "startsWith" => Val::new(format!("{base}.starts_with({})", other.code), ATOM, JTy::Bool),
                            "endsWith" => Val::new(format!("{base}.ends_with({})", other.code), ATOM, JTy::Bool),
                            _ => {
                                self.helper(Helper::Index);
                                Val::new(format!("index_of({}, {})", t.code, other.code), ATOM, JTy::Int)
                            }
                        })
                    }
                    ("substring", 1 | 2) if !builder => {
                        let from = self.index_value(&args[0])?;
                        let to = match args.get(1) {
                            Some(arg) => self.index_value(arg)?.code,
                            None => format!("len({})", t.code),
                        };
                        Ok(Val::new(format!("{base}.slice({}, {to})", from.code), ATOM, JTy::Str))
                    }
                    ("toUpperCase" | "toLowerCase", 0) if !builder => {
                        self.note(Note::JavaLetters, line);
                        let word = if name == "toUpperCase" { "upper" } else { "lower" };
                        Ok(Val::new(format!("{base}.{word}()"), ATOM, JTy::Str))
                    }
                    ("trim", 0) if !builder => Ok(Val::new(format!("{base}.strip()"), ATOM, JTy::Str)),
                    // `split(",")` by a text that is no pattern (154.1).
                    ("split", 1) if !builder => {
                        let E::Str(by, false) = &args[0].kind else {
                            return keep(line, "`split` by a value that is not a text written out: Java reads it as a pattern");
                        };
                        if by.is_empty() || by.chars().any(|c| ".$|()[]{}^?*+\\".contains(c)) {
                            return keep(line, "`split` by a pattern, which Zeno does not have");
                        }
                        let by = zeno_text(by, '"').ok_or(Keep { line, why: "a separator that no text of Zeno holds".into() })?;
                        self.helper(Helper::Split);
                        Ok(Val::new(format!("java_split({}, {by})", t.code), ATOM, JTy::Array(Box::new(JTy::Str))))
                    }
                    ("replace", 2) if !builder => {
                        let a = self.expr(&args[0])?;
                        let b = self.expr(&args[1])?;
                        if !matches!((&a.ty, &b.ty), (JTy::Str, JTy::Str) | (JTy::Char, JTy::Char)) {
                            return keep(line, "`replace` of values that are not two texts or two letters");
                        }
                        Ok(Val::new(format!("{base}.replace({}, {})", a.code, b.code), ATOM, JTy::Str))
                    }
                    _ => keep(line, format!("the method `{name}` of a `{}`", t.ty.java_name())),
                }
            }
            JTy::List(item) => match (name, args.len()) {
                ("size", 0) => Ok(Val { nonneg: true, bits: 31, ..Val::new(format!("len({})", t.code), ATOM, JTy::Int) }),
                ("get", 1) => {
                    let i = self.index_value(&args[0])?;
                    Ok(Val { boxed: true, ..Val::new(format!("{base}[{}]", i.code), ATOM, *item) })
                }
                ("isEmpty", 0) => Ok(Val::new(format!("len({}) == 0", t.code), CMP, JTy::Bool)),
                ("contains", 1) => {
                    let v = one(self, args)?;
                    let v = self.store(v, &item, line)?;
                    Ok(Val::new(format!("{v} in {}", paren(&t, CMP + 1)), CMP, JTy::Bool))
                }
                ("remove", 1) => {
                    let v = self.expr(&args[0])?;
                    if v.ty != JTy::Int || v.boxed {
                        return keep(line, "`remove` of a value, and not of a place in the list");
                    }
                    let v = self.exact(v);
                    Ok(Val::new(format!("{base}.pop({})", v.code), ATOM, *item))
                }
                _ => keep(line, format!("the method `{name}` of a `List`, used as a value")),
            },
            JTy::Map(key, value, _) => match (name, args.len()) {
                ("size", 0) => Ok(Val { nonneg: true, bits: 31, ..Val::new(format!("len({})", t.code), ATOM, JTy::Int) }),
                ("isEmpty", 0) => Ok(Val::new(format!("len({}) == 0", t.code), CMP, JTy::Bool)),
                ("get", 1) => {
                    // A missing key gives null in Java, and only a number
                    // unboxed stops there as Zeno's `[ ]` does (audit
                    // convert-js-java-21).
                    if !matches!(*value, JTy::Int | JTy::Long | JTy::Double | JTy::Char | JTy::Bool) {
                        return keep(line, "`get` of a `Map`, which gives null for a key that is not there");
                    }
                    let k = one(self, args)?;
                    let k = self.store(k, &key, line)?;
                    Ok(Val { boxed: true, ..Val::new(format!("{base}[{k}]"), ATOM, *value) })
                }
                ("containsKey", 1) => {
                    let k = one(self, args)?;
                    let k = self.store(k, &key, line)?;
                    Ok(Val::new(format!("{k} in {}", paren(&t, CMP + 1)), CMP, JTy::Bool))
                }
                ("getOrDefault", 2) => {
                    let k = self.expr(&args[0])?;
                    let k = self.store(k, &key, line)?;
                    let d = self.expr(&args[1])?;
                    let d = self.store(d, &value, line)?;
                    Ok(Val { boxed: true, ..Val::new(format!("{base}.get({k}, {d})"), ATOM, *value) })
                }
                _ => keep(line, format!("the method `{name}` of a `Map`, used as a value")),
            },
            JTy::Entry(key, value) => match (name, args.len()) {
                ("getKey", 0) => Ok(Val::new(t.code.clone(), ATOM, *key)),
                ("getValue", 0) => match self.entry_values.get(&t.code) {
                    Some(v) => Ok(Val { boxed: true, ..Val::new(v.clone(), ATOM, *value) }),
                    None => keep(line, "`getValue` of a `Map.Entry` that is not gone through by a loop"),
                },
                _ => keep(line, format!("the method `{name}` of a `Map.Entry`")),
            },
            JTy::Set(item, _) => match (name, args.len()) {
                ("size", 0) => Ok(Val { nonneg: true, bits: 31, ..Val::new(format!("{base}.size()"), ATOM, JTy::Int) }),
                ("isEmpty", 0) => Ok(Val::new(format!("{base}.size() == 0"), CMP, JTy::Bool)),
                ("contains", 1) => {
                    let x = one(self, args)?;
                    let x = self.store(x, &item, line)?;
                    Ok(Val::new(format!("{base}.has({x})"), ATOM, JTy::Bool))
                }
                _ => keep(line, format!("the method `{name}` of a `Set`, used as a value")),
            },
            JTy::Class(class) => {
                let world = self.world;
                let name = method_of(world, &class, name);
                let Some(method) = world.classes.get(&class).and_then(|info| info.class.methods.iter().find(|method| method.name == name)) else {
                    return keep(line, format!("the method `{name}` of `{class}`"));
                };
                let (params, ret) = (method.params.clone(), method.ret.clone());
                let args = self.args_for(args, &params, line)?;
                Ok(Val::new(format!("{base}.{}({})", world.zeno_name(name), args.join(", ")), ATOM, ret))
            }
            other => keep(line, format!("the method `{name}` of a `{}`", other.java_name())),
        }
    }

    fn new_value(&mut self, ty: &JTy, args: &[Expr], line: usize) -> Kept<Val> {
        match ty {
            JTy::List(_) | JTy::Map(..) => {
                if !args.is_empty() {
                    return keep(line, format!("`new {}` of a size or of other values", ty.java_name()));
                }
                if let JTy::Map(_, _, MapKind::Tree) = ty {
                    // Kept where it is gone through: a `TreeMap` sorts its keys.
                }
                let code = if matches!(ty, JTy::List(_)) { "[]" } else { "[:]" };
                Ok(Val::new(code, ATOM, ty.clone()))
            }
            JTy::Set(item, kind) => match args {
                [] => {
                    self.imports.insert("sets");
                    Ok(Val::new("sets.empty()", ATOM, ty.clone()))
                }
                // `new HashSet<>(list)`: a set of the list's items.
                [arg] => {
                    let v = self.expr(arg)?;
                    let JTy::List(from) = &v.ty else {
                        return keep(line, format!("`new {}` of a `{}`", ty.java_name(), v.ty.java_name()));
                    };
                    let item = if **item == JTy::Void { (**from).clone() } else { (**item).clone() };
                    if !fits(from, &item) {
                        return keep(line, format!("`new {}` of a `{}`", ty.java_name(), v.ty.java_name()));
                    }
                    self.imports.insert("sets");
                    Ok(Val::new(format!("sets.of({})", v.code), ATOM, JTy::Set(Box::new(item), *kind)))
                }
                _ => keep(line, format!("`new {}` of more than one value", ty.java_name())),
            },
            JTy::Builder => match args {
                [] => Ok(Val::new("\"\"", ATOM, JTy::Builder)),
                [arg] => {
                    let v = self.expr(arg)?;
                    match v.ty {
                        JTy::Str => Ok(Val { ty: JTy::Builder, ..v }),
                        JTy::Int if v.literal => Ok(Val::new("\"\"", ATOM, JTy::Builder)),
                        _ => keep(line, "`new StringBuilder` of a value that is not a text"),
                    }
                }
                _ => keep(line, "`new StringBuilder` of two values"),
            },
            JTy::Class(name) => {
                let world = self.world;
                zeno_type(world, ty, line)?;
                let info = &world.classes[name];
                let params: Vec<Param> = match &info.class.ctor {
                    Some((params, _, _)) => params.clone(),
                    None => Vec::new(),
                };
                let given = info.given.clone();
                let values = self.args_for(args, &params, line)?;
                let named: Vec<String> = given.iter().zip(values).map(|(field, value)| format!("{}={value}", world.zeno_name(field))).collect();
                Ok(Val::new(format!("{}({})", world.zeno_name(name), named.join(", ")), ATOM, ty.clone()))
            }
            other => keep(line, format!("`new {}`", other.java_name())),
        }
    }

    fn array_literal(&mut self, ty: &JTy, items: &[Expr], line: usize) -> Kept<Val> {
        let JTy::Array(item) = ty else {
            return keep(line, "`{ }` for a value that is not an array");
        };
        let mut codes = Vec::new();
        for e in items {
            let code = match &e.kind {
                E::ArrayLit(None, inner) => self.array_literal(item, inner, e.line)?.code,
                _ => {
                    let v = self.expr(e)?;
                    self.store(v, item, line)?
                }
            };
            codes.push(code);
        }
        Ok(Val::new(format!("[{}]", codes.join(", ")), ATOM, ty.clone()))
    }

    // ---------------------------------------------------------- Statements

    fn alone(&mut self, line: usize) -> Kept<()> {
        if !self.pre.is_empty() {
            self.pre.clear();
            return keep(line, "`? :` in a test, which Zeno writes as an `if`");
        }
        Ok(())
    }

    fn statements(&mut self, body: &[Stmt]) -> Kept<()> {
        for stmt in body {
            self.statement(stmt)?;
        }
        Ok(())
    }

    /// The body of an `if` or a loop, one step in.
    fn body(&mut self, stmt: &Stmt) -> Kept<()> {
        self.depth += 1;
        self.push_scope();
        let done = match &stmt.kind {
            S::Block(body) => self.statements(body),
            _ => self.statement(stmt),
        };
        self.pop_scope();
        self.depth -= 1;
        done
    }

    /// `try { } catch (NumberFormatException e) { }` as Zeno's `try` and
    /// `except`, each kind of Java's as the kind of error of Zeno raised
    /// where Java throws it (153.1).
    fn try_statement(&mut self, body: &[Stmt], catches: &[Catch], line: usize) -> Kept<()> {
        let mut excepts: Vec<(Option<&'static str>, &Catch)> = Vec::new();
        for catch in catches {
            if mentions_name(&catch.body, &catch.name) {
                return keep(catch.line, format!("`{}`, the exception caught, used in its `catch`: Java and Zeno describe an error otherwise", catch.name));
            }
            for kind in &catch.kinds {
                let zeno = match kind.as_str() {
                    "NumberFormatException" => Some("ValueError"),
                    "ArithmeticException" => Some("ZeroDivisionError"),
                    "IndexOutOfBoundsException" | "ArrayIndexOutOfBoundsException" | "StringIndexOutOfBoundsException" => Some("IndexError"),
                    "Exception" | "RuntimeException" | "Throwable" => None,
                    other => return keep(catch.line, format!("a `catch` of `{other}`, which has no kind of error of Zeno raised where Java throws it")),
                };
                if excepts.iter().any(|(had, _)| *had == zeno) {
                    continue;
                }
                excepts.push((zeno, catch));
            }
        }
        self.flush_pre();
        self.line("try {");
        self.depth += 1;
        self.push_scope();
        let done = self.statements(body);
        self.pop_scope();
        self.depth -= 1;
        done?;
        for (zeno, catch) in excepts {
            match zeno {
                Some(kind) => self.line(format!("}} except {kind} {{")),
                None => self.line("} except {"),
            }
            self.depth += 1;
            self.push_scope();
            let done = self.statements(&catch.body);
            self.pop_scope();
            self.depth -= 1;
            done?;
        }
        let _ = line;
        self.line("}");
        Ok(())
    }

    pub fn statement(&mut self, stmt: &Stmt) -> Kept<()> {
        let line = stmt.line;
        self.comments_before(line);
        self.hoist = true;
        let done = self.one_statement(stmt);
        self.hoist = false;
        if done.is_err() {
            self.pre.clear();
        }
        done
    }

    fn one_statement(&mut self, stmt: &Stmt) -> Kept<()> {
        let line = stmt.line;
        match &stmt.kind {
            S::Decl(vars) => {
                for var in vars {
                    self.declaration(var)?;
                }
            }
            S::Expr(expr) => self.expression_statement(expr)?,
            S::If(test, then, other) => {
                let test = self.cond(test)?;
                self.flush_pre();
                self.hoist = false;
                self.line(format!("if {} {{", test.code));
                self.body(then)?;
                let mut other = other.as_deref();
                while let Some(next) = other {
                    if let S::If(test, then, rest) = &next.kind {
                        let test = self.cond(test)?;
                        self.alone(next.line)?;
                        self.line(format!("}} else if {} {{", test.code));
                        self.body(then)?;
                        other = rest.as_deref();
                    } else {
                        self.line("} else {");
                        self.body(next)?;
                        other = None;
                    }
                }
                self.line("}");
            }
            S::While(test, body) => {
                self.hoist = false;
                let test = self.cond(test)?;
                self.line(format!("while {} {{", test.code));
                self.breakables.push(Breakable::Loop(true));
                let done = self.body(body);
                self.breakables.pop();
                done?;
                self.line("}");
            }
            S::Do(body, test) => {
                if continues(body) {
                    return keep(line, "`continue` inside `do ... while`, which would pass by its test in Zeno");
                }
                self.line("while true {");
                self.breakables.push(Breakable::Loop(true));
                let done = self.body(body);
                self.breakables.pop();
                done?;
                self.hoist = false;
                let test = self.cond(test)?;
                self.depth += 1;
                self.line(format!("if not {} {{", paren(&test, NOT + 1)));
                self.line("    break");
                self.line("}");
                self.depth -= 1;
                self.line("}");
            }
            S::For(init, test, steps, body) => self.for_loop(init, test.as_ref(), steps, body, line)?,
            S::ForEach(ty, name, values, body) => self.for_each(ty, name, values, body, line)?,
            S::Switch(value, groups, arrow) => self.switch(value, groups, *arrow, line)?,
            S::Break => match self.breakables.last() {
                Some(Breakable::Loop(_)) => self.line("break"),
                Some(Breakable::Switch) => return keep(line, "a `break` out of a `switch` from inside an `if`, which Zeno writes otherwise"),
                None => return keep(line, "a `break` outside a loop"),
            },
            S::Continue => match self.breakables.iter().rev().find(|breakable| matches!(breakable, Breakable::Loop(_))) {
                Some(Breakable::Loop(true)) => self.line("continue"),
                Some(_) => return keep(line, "`continue` in a `for` loop that Zeno writes as `while`, where it would pass by the step"),
                None => return keep(line, "a `continue` outside a loop"),
            },
            S::Return(value) => self.return_statement(value.as_ref(), line)?,
            S::Try(body, catches) => self.try_statement(body, catches, line)?,
            S::Block(body) => {
                // A block inside a block is a scope of Java, but not of the
                // Zeno, which has no block of its own.
                self.scopes.push(HashMap::new());
                let done = self.statements(body);
                self.scopes.pop();
                done?;
            }
            S::Empty => {}
        }
        Ok(())
    }

    fn return_statement(&mut self, value: Option<&Expr>, line: usize) -> Kept<()> {
        let Some(value) = value else {
            if self.ret != JTy::Void {
                return keep(line, "a `return` without the value the method gives");
            }
            self.line("return");
            return Ok(());
        };
        if self.ret == JTy::Void {
            return keep(line, "a `return` with a value in a method that gives none");
        }
        let ret = self.ret.clone();
        let v = match &value.kind {
            E::Cond(test, yes, no) => self.chosen(test, yes, no, Some(&ret), line)?,
            E::Switch(value, cases, default) => self.switched(value, cases, default, Some(&ret), line)?,
            _ => self.expr(value)?,
        };
        let code = self.store(v, &ret, line)?;
        self.flush_pre();
        self.line(format!("return {code}"));
        Ok(())
    }

    /// A line that declares `name`, or gives it a value where this scope
    /// of the Zeno has it already.
    fn declare_line(&mut self, name: &str, ty: &JTy, boxed: bool, value: String, annotate: bool, line: usize) -> Kept<()> {
        let zeno = self.world.zeno_name(name);
        let zty = zeno_type(self.world, ty, line)?;
        let mutable = self.assigned.contains(name);
        let scope = self.zscopes.last().expect("a scope");
        if let Some((before, var)) = scope.get(&zeno) {
            if *before != zty || !*var {
                return keep(line, format!("a second `{name}` in one block of the Zeno, of another type"));
            }
            self.flush_pre();
            self.line(format!("{zeno} = {value}"));
        } else {
            let word = if mutable { "var" } else { "let" };
            let annotation = if annotate { format!(": {zty}") } else { String::new() };
            self.flush_pre();
            self.line(format!("{word} {zeno}{annotation} = {value}"));
            self.zscopes.last_mut().expect("a scope").insert(zeno.clone(), (zty, mutable));
        }
        self.declare(name, Local { zeno, ty: ty.clone(), boxed });
        Ok(())
    }

    fn declaration(&mut self, var: &Var) -> Kept<()> {
        let line = var.line;
        let Some(init) = &var.init else {
            if var.ty == JTy::Builder {
                return keep(line, "a `StringBuilder` declared without a value");
            }
            // Java makes sure the variable is given a value before it is read.
            let value = match &var.ty {
                JTy::Str => "\"\"".to_string(),
                JTy::List(_) | JTy::Array(_) => "[]".to_string(),
                JTy::Map(..) => "[:]".to_string(),
                JTy::Set(..) => {
                    self.imports.insert("sets");
                    "sets.empty()".to_string()
                }
                ty => zero(self.world, ty, line)?,
            };
            if !self.assigned.contains(&var.name) {
                return keep(line, format!("`{}` is declared without a value", var.name));
            }
            let annotate = !matches!(var.ty, JTy::Int | JTy::Long | JTy::Double | JTy::Bool | JTy::Str | JTy::Char);
            return self.declare_line(&var.name, &var.ty, var.boxed, value, annotate, line);
        };
        let ty = if var.ty == JTy::Void { None } else { Some(var.ty.clone()) };
        let v = match (&init.kind, &ty) {
            (E::ArrayLit(None, items), Some(ty)) => self.array_literal(ty, items, line)?,
            (E::Cond(test, yes, no), ty) => self.chosen(test, yes, no, ty.as_ref(), line)?,
            (E::Switch(value, cases, default), ty) => self.switched(value, cases, default, ty.as_ref(), line)?,
            _ => self.expr(init)?,
        };
        let ty = match ty {
            Some(ty) => with_kind(ty, &v.ty),
            None => {
                if unknown(&v.ty) {
                    return keep(line, "`var` given a value whose type the converter does not know");
                }
                v.ty.clone()
            }
        };
        // Only a new builder: `StringBuilder b = a;` shares `a` in Java,
        // and two texts in Zeno would not (audit convert-js-java-12).
        if ty == JTy::Builder && (v.ty != JTy::Builder || !matches!(init.kind, E::New(..))) {
            return keep(line, "a `StringBuilder` given another builder, which it would share");
        }
        let natural = if unknown(&v.ty) { None } else { zeno_type(self.world, &v.ty, line).ok() };
        let wanted = zeno_type(self.world, &ty, line)?;
        let code = self.store(v, &ty, line)?;
        // An interface chosen by `if` is said, so that Zeno knows the type
        // both values are held to (152.1).
        let chosen_interface = code.starts_with("if ") && matches!(&ty, JTy::Class(name) if self.world.classes.get(name).is_some_and(|info| info.class.interface));
        let annotate = (natural.as_deref() != Some(wanted.as_str()) || code.starts_with('[') || chosen_interface) && code != "\"\"";
        self.declare_line(&var.name, &ty, var.boxed, code, annotate, line)
    }

    fn expression_statement(&mut self, e: &Expr) -> Kept<()> {
        let line = e.line;
        match &e.kind {
            E::Assign(op, target, value) => self.assign(op, target, value, line),
            E::Pre(inc, target) | E::Post(inc, target) => self.step(*inc, target, line),
            E::Call(Some(target), name, args) => {
                if let E::Field(base, stream) = &target.kind {
                    if matches!(&base.kind, E::Name(system) if system == "System" && self.lookup("System").is_none()) {
                        return self.output(stream, name, args, line);
                    }
                }
                if let E::Name(owner) = &target.kind {
                    if self.lookup(owner).is_none() && !self.is_field_name(owner) {
                        match (owner.as_str(), name.as_str()) {
                            ("System", "exit") => {
                                let [arg] = args.as_slice() else { return keep(line, "`System.exit` with other than one value") };
                                let v = self.expr(arg)?;
                                let code = self.store(v, &JTy::Int, line)?;
                                self.flush_pre();
                                if self.world.buffered {
                                    self.helper(Helper::Text);
                                    self.line("finish_text()");
                                }
                                self.imports.insert("program");
                                self.line(format!("program.exit({code})"));
                                return Ok(());
                            }
                            ("Collections" | "Arrays", "sort") => {
                                let [arg] = args.as_slice() else { return keep(line, format!("`{owner}.sort` with other than one value")) };
                                let v = self.expr(arg)?;
                                // A list of a class that is `Comparable`, by
                                // its `<` (127.2).
                                if let JTy::List(item) = &v.ty {
                                    if matches!(&**item, JTy::Class(class) if self.world.classes.get(class).is_some_and(|info| info.class.ordered)) {
                                        self.helper(Helper::SortObjects);
                                        self.flush_pre();
                                        self.line(format!("sort_objects({})", v.code));
                                        return Ok(());
                                    }
                                }
                                match &v.ty {
                                    JTy::List(item) | JTy::Array(item) if matches!(**item, JTy::Int | JTy::Long | JTy::Str | JTy::Char) => {}
                                    _ => return keep(line, format!("`{owner}.sort` of a list the converter does not sort as Java does")),
                                }
                                self.flush_pre();
                                self.line(format!("{}.sort()", paren(&v, ATOM)));
                                return Ok(());
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(done) = self.mutation(target, name, args, line) {
                    return done;
                }
                let v = self.expr(e)?;
                self.flush_pre();
                self.line(v.code);
                Ok(())
            }
            E::Call(None, ..) => {
                let v = self.expr(e)?;
                self.flush_pre();
                self.line(v.code);
                Ok(())
            }
            E::New(JTy::Class(_), _) => {
                let v = self.expr(e)?;
                self.flush_pre();
                self.line(format!("let _ = {}", v.code));
                Ok(())
            }
            _ => keep(line, "an expression that does nothing, as a statement"),
        }
    }

    /// A method that changes a list, a map or a builder, as a statement.
    fn mutation(&mut self, target: &Expr, name: &str, args: &[Expr], line: usize) -> Option<Kept<()>> {
        // `sb.append(a).append(b)`: the builder and every part.
        if name == "append" {
            let mut appended = vec![args];
            let mut base = target;
            while let E::Call(Some(inner), inner_name, inner_args) = &base.kind {
                if inner_name != "append" {
                    break;
                }
                appended.push(inner_args);
                base = inner;
            }
            let done = (|| -> Kept<Option<()>> {
                let b = self.expr(base)?;
                if b.ty != JTy::Builder {
                    return Ok(None);
                }
                if !simple_name(base) {
                    return keep(line, "`append` to a builder that is not a variable");
                }
                // `sb.append(x).append(sb.length())`: Java reads the
                // builder after `x` is in it, and one `+=` of all the parts
                // would read it before (audit convert-js-java-13).
                if let E::Name(builder) = &base.kind {
                    let later: Vec<Stmt> = appended.iter().flat_map(|args| args.iter()).map(|arg| Stmt { kind: S::Expr(arg.clone()), line }).collect();
                    if appended.len() > 1 && mentions_name(&later, builder) {
                        return keep(line, "a chain of `append` that reads the builder it adds to");
                    }
                }
                let mut parts = Vec::new();
                for args in appended.iter().rev() {
                    let [arg] = args else { return keep(line, "`append` with other than one value") };
                    let v = self.expr(arg)?;
                    if matches!(v.ty, JTy::Array(_)) {
                        return keep(line, "`append` of an array");
                    }
                    parts.extend(self.text_of(v, line)?);
                }
                let (code, _) = self.render(&parts, line)?;
                self.flush_pre();
                self.line(format!("{} += {code}", b.code));
                Ok(Some(()))
            })();
            match done {
                Ok(None) => {}
                Ok(Some(())) => return Some(Ok(())),
                Err(keep) => return Some(Err(keep)),
            }
        }
        let t = match self.expr(target) {
            Ok(t) => t,
            Err(keep) => return Some(Err(keep)),
        };
        let base = paren(&t, ATOM);
        let done = (|| -> Kept<bool> {
            match (t.ty.clone(), name, args.len()) {
                (JTy::List(item), "add", 1) => {
                    let v = self.expr(&args[0])?;
                    let v = self.store(v, &item, line)?;
                    self.flush_pre();
                    self.line(format!("{base}.append({v})"));
                }
                (JTy::List(item), "add", 2) => {
                    let i = self.index_value(&args[0])?;
                    let v = self.expr(&args[1])?;
                    let v = self.store(v, &item, line)?;
                    self.flush_pre();
                    self.line(format!("{base}.insert({}, {v})", i.code));
                }
                (JTy::List(item), "set", 2) => {
                    let i = self.index_value(&args[0])?;
                    let v = self.expr(&args[1])?;
                    let v = self.store(v, &item, line)?;
                    self.flush_pre();
                    self.line(format!("{base}[{}] = {v}", i.code));
                }
                (JTy::List(_) | JTy::Map(..) | JTy::Set(..), "clear", 0) => {
                    self.flush_pre();
                    self.line(format!("{base}.clear()"));
                }
                (JTy::List(_), "remove", 1) => {
                    let v = self.expr(&args[0])?;
                    if v.ty != JTy::Int || v.boxed {
                        return keep(line, "`remove` of a value, and not of a place in the list");
                    }
                    let v = self.exact(v);
                    self.flush_pre();
                    self.line(format!("{base}.pop({})", v.code));
                }
                (JTy::Set(item, _), "add" | "remove", 1) => {
                    let x = self.expr(&args[0])?;
                    let x = self.store(x, &item, line)?;
                    self.flush_pre();
                    let word = if name == "add" { "add" } else { "remove" };
                    self.line(format!("{base}.{word}({x})"));
                }
                // `seen.merge(k, 1, Integer::sum)`: one more under the key,
                // or the first (154.2).
                (JTy::Map(key, value, _), "merge", 3) if matches!(&args[2].kind, E::MethodRef(class, sum) if sum == "sum" && matches!(class.as_str(), "Integer" | "Long")) => {
                    if !matches!(*value, JTy::Int | JTy::Long) {
                        return keep(line, "`merge` with `sum` into a map of other than whole numbers");
                    }
                    let k = self.expr(&args[0])?;
                    let k = self.store(k, &key, line)?;
                    let v = self.expr(&args[1])?;
                    let v = self.store(v, &value, line)?;
                    if k.contains('(') {
                        return keep(line, "`merge` of a key that is worked out");
                    }
                    self.flush_pre();
                    let v = if v.contains(' ') { format!("({v})") } else { v };
                    // An `int` goes round at 32 bits in Java (65).
                    match *value {
                        JTy::Int => self.line(format!("{base}[{k}] = i32.wrap({base}.get({k}, 0) + {v})")),
                        _ => self.line(format!("{base}[{k}] = {base}.get({k}, 0) + {v}")),
                    }
                }
                (JTy::Map(key, value, _), "put", 2) => {
                    let k = self.expr(&args[0])?;
                    let k = self.store(k, &key, line)?;
                    let v = self.expr(&args[1])?;
                    let v = self.store(v, &value, line)?;
                    self.flush_pre();
                    self.line(format!("{base}[{k}] = {v}"));
                }
                (JTy::Map(key, _, _), "remove", 1) => {
                    let k = self.expr(&args[0])?;
                    let k = self.store(k, &key, line)?;
                    self.flush_pre();
                    if k.contains('(') {
                        return keep(line, "`remove` of a key that is worked out");
                    }
                    self.line(format!("if {k} in {} {{", paren(&t, CMP + 1)));
                    self.line(format!("    {base}.pop({k})"));
                    self.line("}");
                }
                (JTy::Builder, "setLength", 1) if simple_name(target) => {
                    let v = self.expr(&args[0])?;
                    if v.value != Some(0) {
                        return keep(line, "`setLength` to other than 0");
                    }
                    self.flush_pre();
                    self.line(format!("{} = \"\"", t.code));
                }
                _ => return Ok(false),
            }
            Ok(true)
        })();
        match done {
            Ok(true) => Some(Ok(())),
            Ok(false) => None,
            Err(keep) => Some(Err(keep)),
        }
    }

    /// The place a value is given to: a variable, a field, an item.
    fn place(&mut self, target: &Expr, line: usize) -> Kept<Val> {
        match &target.kind {
            E::Name(_) | E::Index(..) => self.expr(target),
            E::Field(..) => {
                let v = self.expr(target)?;
                if v.code.starts_with("math.") || v.literal {
                    return keep(line, "a value given to a name that is not a variable");
                }
                Ok(v)
            }
            _ => keep(line, "a value given to what is not a variable"),
        }
    }

    fn assign(&mut self, op: &'static str, target: &Expr, value: &Expr, line: usize) -> Kept<()> {
        if let E::Name(name) = &target.kind {
            if let Some(global) = self.world.globals.get(name) {
                if global.constant && self.lookup(name).is_none() {
                    return keep(line, format!("`{name}` is given a value, and it is `final`"));
                }
            }
        }
        let place = self.place(target, line)?;
        let ty = place.ty.clone();
        if op == "=" {
            if ty == JTy::Builder {
                return keep(line, "a `StringBuilder` given another one, which it would share");
            }
            let v = match &value.kind {
                E::ArrayLit(None, items) => self.array_literal(&ty, items, line)?,
                E::Cond(test, yes, no) => self.chosen(test, yes, no, Some(&ty), line)?,
                E::Switch(value, cases, default) => self.switched(value, cases, default, Some(&ty), line)?,
                _ => self.expr(value)?,
            };
            let code = self.store(v, &ty, line)?;
            self.flush_pre();
            self.line(format!("{} = {code}", place.code));
            return Ok(());
        }
        let v = self.expr(value)?;
        match &ty {
            JTy::Str => {
                if op != "+" {
                    return keep(line, format!("`{op}=` of a text"));
                }
                let code = self.text_code(v, line)?;
                self.flush_pre();
                self.line(format!("{} += {code}", place.code));
                Ok(())
            }
            JTy::Double => {
                if !matches!(op, "+" | "-" | "*" | "/") {
                    return keep(line, format!("`{op}=` of a `double`"));
                }
                let v = self.float_side(v, line)?;
                self.flush_pre();
                self.line(format!("{} {op}= {}", place.code, v.code));
                Ok(())
            }
            JTy::Int | JTy::Long | JTy::Char => {
                if v.ty == JTy::Double {
                    return keep(line, format!("`{op}=` of a `double` to a whole number, which Java cuts"));
                }
                let current = self.number(place.clone(), line)?;
                let result = self.arith(op, current, v, line)?;
                let result_exact = result.exact;
                let code = match (&ty, &result.ty) {
                    (JTy::Char, _) => {
                        let result = self.exact(result);
                        format!("char({})", result.code)
                    }
                    (JTy::Int, JTy::Long) => format!("i32.wrap({})", result.code),
                    _ => self.store(result.clone(), &ty, line)?,
                };
                self.flush_pre();
                // `x += y` where Zeno's sum is the one written.
                let plain = format!("{} {op} ", paren(&place, prec_of(op)));
                if ty != JTy::Char && result_exact && code.starts_with(&plain) && matches!(op, "+" | "-" | "&" | "|" | "^") {
                    self.line(format!("{} {op}= {}", place.code, &code[plain.len()..]));
                } else {
                    self.line(format!("{} = {code}", place.code));
                }
                Ok(())
            }
            other => keep(line, format!("`{op}=` of a `{}`", other.java_name())),
        }
    }

    fn step(&mut self, inc: bool, target: &Expr, line: usize) -> Kept<()> {
        let place = self.place(target, line)?;
        let sign = if inc { "+" } else { "-" };
        match place.ty {
            JTy::Int | JTy::Long => self.line(format!("{} {sign}= 1", place.code)),
            JTy::Double => self.line(format!("{} {sign}= 1.0", place.code)),
            JTy::Char => self.line(format!("{0} = char({0}.code() {sign} 1)", place.code)),
            _ => return keep(line, format!("`{}` of a `{}`", if inc { "++" } else { "--" }, place.ty.java_name())),
        }
        Ok(())
    }

    // ------------------------------------------------------------- Output

    fn output(&mut self, stream: &str, name: &str, args: &[Expr], line: usize) -> Kept<()> {
        if stream != "out" && stream != "err" {
            return keep(line, format!("`System.{stream}`"));
        }
        let err = stream == "err";
        let mut parts: Vec<Part> = match (name, args) {
            ("println" | "print", []) => Vec::new(),
            ("println" | "print", [arg]) => {
                let v = self.expr(arg)?;
                if v.ty == JTy::Array(Box::new(JTy::Char)) {
                    return keep(line, "an array of `char` written out");
                }
                self.text_of(v, line)?
            }
            ("printf" | "format", [first, rest @ ..]) => {
                let E::Str(format, _) = &first.kind else {
                    return keep(line, format!("`{name}` whose format is not a text written out"));
                };
                self.format(format, rest, line)?
            }
            ("flush", []) if !err => return Ok(()),
            _ => return keep(line, format!("`System.{stream}.{name}`")),
        };
        if name == "print" && args.is_empty() {
            return keep(line, "`print` of nothing");
        }
        if name == "println" {
            parts.push(Part::Text("\n".into()));
        }
        // Join the words that are next to each other.
        let mut joined: Vec<Part> = Vec::new();
        for part in parts {
            match (joined.last_mut(), part) {
                (Some(Part::Text(before)), Part::Text(text)) => before.push_str(&text),
                (_, part) => joined.push(part),
            }
        }
        let mut parts = joined;
        let whole_line = matches!(parts.last(), Some(Part::Text(last)) if last.ends_with('\n'))
            && parts.iter().enumerate().all(|(at, part)| match part {
                Part::Text(text) => {
                    let inner = if at + 1 == parts.len() { &text[..text.len() - 1] } else { text.as_str() };
                    !inner.contains('\n')
                }
                Part::Field(..) => true,
            });
        if err {
            if !whole_line {
                return keep(line, "`System.err` written other than a whole line at a time");
            }
            if let Some(Part::Text(last)) = parts.last_mut() {
                last.pop();
                if last.is_empty() {
                    parts.pop();
                }
            }
            let code = if parts.is_empty() { "\"\"".to_string() } else { self.render(&parts, line)?.0 };
            self.imports.insert("program");
            self.flush_pre();
            self.line(format!("program.warn({code})"));
            return Ok(());
        }
        if self.world.buffered {
            if parts.is_empty() {
                return Ok(());
            }
            let (code, _) = self.render(&parts, line)?;
            self.helper(Helper::Text);
            self.flush_pre();
            self.line(format!("write_text({code})"));
            return Ok(());
        }
        if !whole_line {
            return keep(line, "a `print` that writes part of a line");
        }
        if let Some(Part::Text(last)) = parts.last_mut() {
            last.pop();
            if last.is_empty() {
                parts.pop();
            }
        }
        self.flush_pre();
        let code = match parts.as_slice() {
            [] => String::new(),
            [Part::Field(code, spec)] if spec.is_empty() => code.clone(),
            _ => self.render(&parts, line)?.0,
        };
        self.line(format!("print({code})"));
        Ok(())
    }

    /// The parts of what `printf` writes: text, and values with how they
    /// are shown (java.util.Formatter).
    fn format(&mut self, format: &str, args: &[Expr], line: usize) -> Kept<Vec<Part>> {
        let mut parts: Vec<Part> = Vec::new();
        let mut text = String::new();
        let mut chars = format.chars().peekable();
        let mut next = 0;
        while let Some(c) = chars.next() {
            if c != '%' {
                text.push(c);
                continue;
            }
            let mut flags = String::new();
            while let Some(&flag) = chars.peek() {
                if "-+ #0,(".contains(flag) {
                    flags.push(flag);
                    chars.next();
                } else {
                    break;
                }
            }
            let mut width = String::new();
            while let Some(&digit) = chars.peek() {
                if digit.is_ascii_digit() {
                    width.push(digit);
                    chars.next();
                } else {
                    break;
                }
            }
            if chars.peek() == Some(&'$') {
                return keep(line, "a format that names its values by number (`%1$`)");
            }
            let mut precision = None;
            if chars.peek() == Some(&'.') {
                chars.next();
                let mut digits = String::new();
                while let Some(&digit) = chars.peek() {
                    if digit.is_ascii_digit() {
                        digits.push(digit);
                        chars.next();
                    } else {
                        break;
                    }
                }
                precision = Some(digits.parse::<usize>().unwrap_or(0));
            }
            let Some(conversion) = chars.next() else {
                return keep(line, "a format that ends in `%`");
            };
            match conversion {
                '%' => {
                    text.push('%');
                    continue;
                }
                'n' => {
                    text.push('\n');
                    continue;
                }
                _ => {}
            }
            if let Some(flag) = flags.chars().find(|c| "+ #,(".contains(*c)) {
                return keep(line, format!("the flag `{flag}` in a format, which Zeno does not have"));
            }
            let Some(arg) = args.get(next) else {
                return keep(line, "a format with more `%` than values");
            };
            next += 1;
            let left = flags.contains('-');
            let number = matches!(conversion, 'd' | 'x' | 'f');
            let zeros = flags.contains('0') && !left && number;
            let mut spec = String::new();
            if left {
                spec.push('<');
            } else if !number && !width.is_empty() {
                spec.push('>');
            }
            if zeros && !width.is_empty() {
                spec.push('0');
            }
            spec.push_str(&width);
            let v = self.expr(arg)?;
            let field = match conversion {
                'd' | 'x' => {
                    if precision.is_some() {
                        return keep(line, "a whole number shown with a precision");
                    }
                    if !v.is_int() {
                        return keep(line, format!("`%{conversion}` of a value that is not a whole number, which Java does not take"));
                    }
                    let v = self.exact(v);
                    if conversion == 'x' {
                        spec.push('x');
                        if !v.nonneg {
                            if v.ty == JTy::Long {
                                return keep(line, "a `long` that may be below zero shown with `%x`");
                            }
                            // Java shows the 32 bits of one below zero.
                            Part::Field(format!("{} & 0xFFFFFFFF", paren(&v, BAND)), spec)
                        } else {
                            Part::Field(v.code, spec)
                        }
                    } else {
                        Part::Field(v.code, spec)
                    }
                }
                'c' => {
                    if precision.is_some() {
                        return keep(line, "`%c` with a precision");
                    }
                    match v.ty {
                        JTy::Char => {
                            if let (Some(letter), true) = (&v.text, width.is_empty()) {
                                text.push_str(letter);
                                continue;
                            }
                            Part::Field(v.code, spec)
                        }
                        _ => return keep(line, "`%c` of a value that is not a `char`"),
                    }
                }
                's' | 'b' => {
                    if precision.is_some() {
                        return keep(line, "`%s` with a precision, which cuts the text");
                    }
                    if conversion == 'b' && v.ty != JTy::Bool {
                        return keep(line, "`%b` of a value that is not a boolean");
                    }
                    let shown = self.text_of(v, line)?;
                    if width.is_empty() {
                        if !text.is_empty() {
                            parts.push(Part::Text(std::mem::take(&mut text)));
                        }
                        parts.extend(shown);
                        continue;
                    }
                    if shown.iter().all(|part| matches!(part, Part::Text(_))) {
                        // A text written out is padded here.
                        let words: String = shown.iter().map(|part| if let Part::Text(text) = part { text.as_str() } else { "" }).collect();
                        let size: usize = width.parse().unwrap_or(0);
                        let fill = " ".repeat(size.saturating_sub(words.chars().count()));
                        text.push_str(&if left { format!("{words}{fill}") } else { format!("{fill}{words}") });
                        continue;
                    }
                    let (code, _) = self.render(&shown, line)?;
                    Part::Field(code, spec)
                }
                'f' => {
                    if v.ty != JTy::Double {
                        return keep(line, "`%f` of a value that is not a `double`, which Java does not take");
                    }
                    self.note(Note::JavaFixed, line);
                    spec.push_str(&format!(".{}f", precision.unwrap_or(6)));
                    Part::Field(v.code, spec)
                }
                other => return keep(line, format!("`%{other}` in a format, which Zeno does not show the same way")),
            };
            if !text.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut text)));
            }
            parts.push(field);
        }
        if next < args.len() {
            return keep(line, "a format with fewer `%` than values");
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        Ok(parts)
    }

    // -------------------------------------------------------------- Loops

    fn for_loop(&mut self, init: &[Stmt], test: Option<&Expr>, steps: &[Expr], body: &Stmt, line: usize) -> Kept<()> {
        if let Some((name, zeno, ty, code)) = self.range(init, test, steps, body)? {
            self.flush_pre();
            self.line(format!("for {zeno} in {code} {{"));
            self.push_scope();
            self.declare(&name, Local { zeno, ty, boxed: false });
            self.breakables.push(Breakable::Loop(true));
            let done = self.body(body);
            self.breakables.pop();
            self.pop_scope();
            done?;
            self.line("}");
            return Ok(());
        }
        for stmt in init {
            match &stmt.kind {
                S::Decl(vars) => {
                    for var in vars {
                        self.assigned.insert(var.name.clone());
                        self.declaration(var)?;
                    }
                }
                S::Expr(expr) => self.expression_statement(expr)?,
                _ => return keep(line, "a `for` whose first part the converter does not read"),
            }
        }
        self.hoist = false;
        let test = match test {
            Some(test) => self.cond(test)?.code,
            None => "true".to_string(),
        };
        self.line(format!("while {test} {{"));
        self.breakables.push(Breakable::Loop(steps.is_empty()));
        let done = self.body(body);
        self.breakables.pop();
        done?;
        self.depth += 1;
        for step in steps {
            self.hoist = true;
            self.expression_statement(step)?;
        }
        self.depth -= 1;
        self.line("}");
        Ok(())
    }

    /// `for (int i = a; i < b; i++)` with nothing in the body that
    /// changes `i` or `b`: `for i in range(a, b)`.
    fn range(&mut self, init: &[Stmt], test: Option<&Expr>, steps: &[Expr], body: &Stmt) -> Kept<Option<(String, String, JTy, String)>> {
        let [Stmt { kind: S::Decl(vars), .. }] = init else { return Ok(None) };
        let [var] = vars.as_slice() else { return Ok(None) };
        if !matches!(var.ty, JTy::Int | JTy::Long) || var.boxed {
            return Ok(None);
        }
        let Some(start) = &var.init else { return Ok(None) };
        let name = &var.name;
        let is_var = |e: &Expr| matches!(&e.kind, E::Name(found) if found == name);
        let Some(Expr { kind: E::Binary(op, left, right), .. }) = test else { return Ok(None) };
        let (op, bound) = if is_var(left) {
            (*op, &**right)
        } else if is_var(right) {
            let flipped = match *op {
                "<" => ">",
                ">" => "<",
                "<=" => ">=",
                ">=" => "<=",
                other => other,
            };
            (flipped, &**left)
        } else {
            return Ok(None);
        };
        let [step] = steps else { return Ok(None) };
        let by: i64 = match &step.kind {
            E::Post(inc, target) | E::Pre(inc, target) if is_var(target) => {
                if *inc {
                    1
                } else {
                    -1
                }
            }
            E::Assign(how @ ("+" | "-"), target, amount) if is_var(target) => match amount.kind {
                E::Int { value, .. } if value > 0 && value < 1 << 31 => {
                    if *how == "+" {
                        value as i64
                    } else {
                        -(value as i64)
                    }
                }
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let up = match op {
            "<" | "<=" => true,
            ">" | ">=" => false,
            _ => return Ok(None),
        };
        if up != (by > 0) || assigns(body, name) || !self.steady(bound, body) || self.lookup(name).is_some() {
            return Ok(None);
        }
        let start_v = self.expr(start)?;
        let bound_v = self.expr(bound)?;
        if !self.pre.is_empty() {
            self.pre.clear();
            return Ok(None);
        }
        let start_v = self.number(start_v, start.line)?;
        let bound_v = self.number(bound_v, bound.line)?;
        let start_v = self.exact(start_v);
        let bound_v = self.exact(bound_v);
        let shifted = |v: &Val, by: i128| -> String {
            match v.value.filter(|_| v.literal) {
                Some(value) => (value + by).to_string(),
                None => format!("{} {} 1", paren(v, ADD), if by > 0 { "+" } else { "-" }),
            }
        };
        let end = match op {
            "<" | ">" => bound_v.code.clone(),
            "<=" => shifted(&bound_v, 1),
            _ => shifted(&bound_v, -1),
        };
        let code = if by == 1 { format!("range({}, {end})", start_v.code) } else { format!("range({}, {end}, {by})", start_v.code) };
        let zeno = self.world.zeno_name(name);
        Ok(Some((name.clone(), zeno, var.ty.clone(), code)))
    }

    /// Whether a value is the same each time round a loop with this body.
    fn steady(&self, value: &Expr, body: &Stmt) -> bool {
        match &value.kind {
            E::Int { .. } | E::Char(_) => true,
            E::Name(name) => {
                if assigns(body, name) {
                    return false;
                }
                if self.lookup(name).is_some() {
                    return true;
                }
                self.world.globals.get(name).is_some_and(|global| global.constant) || !calls(body)
            }
            E::Unary(op, operand) => matches!(*op, "-" | "+" | "~") && self.steady(operand, body),
            E::Binary(op, left, right) => !matches!(*op, "/" | "%") && self.steady(left, body) && self.steady(right, body),
            // The length of an array or a text that the body does not change.
            E::Field(base, field) if field == "length" => matches!(&base.kind, E::Name(name) if self.lookup(name).is_some() && !assigns(body, name)),
            E::Call(Some(base), method, args) if method == "length" && args.is_empty() => {
                matches!(&base.kind, E::Name(name) if self.lookup(name).is_some_and(|local| local.ty == JTy::Str) && !assigns(body, name))
            }
            E::Field(base, _) => matches!(&base.kind, E::Name(owner) if owner == "Integer" || owner == "Long"),
            _ => false,
        }
    }

    fn for_each(&mut self, ty: &JTy, name: &str, values: &Expr, body: &Stmt, line: usize) -> Kept<()> {
        // Zeno's `for` walks what was there when the loop began, and Java's
        // sees what the body changes in an array (156.19); a list or set
        // changed in the loop is Java's ConcurrentModificationException.
        let walked = match &values.kind {
            E::Name(walked) => Some(walked),
            E::Call(Some(object), method, args) if args.is_empty() && matches!(method.as_str(), "entrySet" | "values" | "keySet") => match &object.kind {
                E::Name(walked) => Some(walked),
                _ => None,
            },
            _ => None,
        };
        if let Some(walked) = walked {
            if changes_collection(body, walked) {
                return keep(line, format!("a `for` over `{walked}`, which the loop changes: Java sees the change, and Zeno walks what was there when the loop began"));
            }
        }
        // `for (Map.Entry<K, V> e : m.entrySet())` of a `LinkedHashMap`:
        // Zeno's `for` with two names, the key and the value (150.1).
        if let E::Call(Some(map), method, args) = &values.kind {
            if method == "entrySet" && args.is_empty() {
                let v = self.expr(map)?;
                let (key, value) = match v.ty {
                    JTy::Map(key, value, MapKind::Linked) => (*key, *value),
                    JTy::Map(..) => return keep(line, "a `HashMap` or a `TreeMap` gone through, whose order Zeno's dict does not keep"),
                    _ => return keep(line, "`entrySet` of a value that is not a map"),
                };
                let entry = JTy::Entry(Box::new(key.clone()), Box::new(value.clone()));
                if *ty != JTy::Void && *ty != entry {
                    return keep(line, "a `for` whose variable is of another type than the entries");
                }
                if assigns(body, name) {
                    return keep(line, format!("the body gives `{name}` a new value"));
                }
                if v.code.contains('(') || v.code.contains('[') {
                    return keep(line, "`entrySet` of a map that is worked out");
                }
                zeno_type(self.world, &key, line)?;
                zeno_type(self.world, &value, line)?;
                let base = self.world.zeno_name(name);
                let key_name = self.fresh(&format!("{base}_key"));
                let value_name = self.fresh(&format!("{base}_value"));
                self.flush_pre();
                self.line(format!("for {key_name}, {value_name} in {} {{", v.code));
                self.push_scope();
                self.declare(name, Local { zeno: key_name.clone(), ty: entry, boxed: false });
                self.entry_values.insert(key_name.clone(), value_name);
                self.breakables.push(Breakable::Loop(true));
                let done = self.body(body);
                self.breakables.pop();
                self.pop_scope();
                done?;
                self.line("}");
                return Ok(());
            }
        }
        // `for (char c : s.toCharArray())`.
        let (code, item) = match &values.kind {
            E::Call(Some(text), method, args) if method == "toCharArray" && args.is_empty() => {
                let v = self.expr(text)?;
                if v.ty != JTy::Str {
                    return keep(line, "`toCharArray` of a value that is not a text");
                }
                (v.code, JTy::Char)
            }
            E::Call(Some(map), method, args) if method == "keySet" && args.is_empty() => {
                let v = self.expr(map)?;
                match v.ty {
                    JTy::Map(key, _, MapKind::Linked) => (v.code, *key),
                    JTy::Map(..) => return keep(line, "a `HashMap` or a `TreeMap` gone through, whose order Zeno's dict does not keep"),
                    _ => return keep(line, "`keySet` of a value that is not a map"),
                }
            }
            // `for (int v : m.values())` of a `LinkedHashMap` (150.2).
            E::Call(Some(map), method, args) if method == "values" && args.is_empty() => {
                let v = self.expr(map)?;
                match &v.ty {
                    JTy::Map(_, ref value, MapKind::Linked) => (format!("{}.values()", paren(&v, ATOM)), (**value).clone()),
                    JTy::Map(..) => return keep(line, "a `HashMap` or a `TreeMap` gone through, whose order Zeno's dict does not keep"),
                    _ => return keep(line, "`values` of a value that is not a map"),
                }
            }
            _ => {
                let v = self.expr(values)?;
                match &v.ty {
                    JTy::Array(item) | JTy::List(item) => (v.code, (**item).clone()),
                    JTy::Set(item, MapKind::Linked) => (format!("{}.items()", paren(&v, ATOM)), (**item).clone()),
                    JTy::Set(..) => return keep(line, "a `HashSet` or a `TreeSet` gone through, whose order the module `sets` does not keep"),
                    JTy::Map(..) => return keep(line, "a map gone through"),
                    other => return keep(line, format!("a `for` over a `{}`", other.java_name())),
                }
            }
        };
        let ty = if *ty == JTy::Void { item.clone() } else { ty.clone() };
        if ty != item {
            return keep(line, "a `for` whose variable is of another type than the items");
        }
        if assigns(body, name) {
            return keep(line, format!("the body gives `{name}` a new value"));
        }
        let zeno = self.world.zeno_name(name);
        self.flush_pre();
        self.line(format!("for {zeno} in {code} {{"));
        self.push_scope();
        self.declare(name, Local { zeno, ty, boxed: false });
        self.breakables.push(Breakable::Loop(true));
        let done = self.body(body);
        self.breakables.pop();
        self.pop_scope();
        done?;
        self.line("}");
        Ok(())
    }

    fn switch(&mut self, value: &Expr, groups: &[Group], arrow: bool, line: usize) -> Kept<()> {
        let v = self.expr(value)?;
        let v = match v.ty {
            JTy::Int | JTy::Long => self.exact(v),
            JTy::Char | JTy::Str => v,
            _ => return keep(line, format!("a `switch` on a `{}`", v.ty.java_name())),
        };
        let chosen = if v.prec == ATOM && !v.code.contains('(') && !v.code.contains('[') {
            v.code.clone()
        } else {
            let name = self.fresh("chosen");
            self.flush_pre();
            self.line(format!("let {name} = {}", v.code));
            name
        };
        let count = groups.len();
        let mut written: Vec<(Option<String>, Vec<&Stmt>)> = Vec::new();
        let mut default: Option<Vec<&Stmt>> = None;
        for (at, group) in groups.iter().enumerate() {
            let mut stmts: Vec<&Stmt> = group.body.iter().collect();
            if arrow {
                // A `break` that ends a group's block ends the `switch`.
                if let Some(Stmt { kind: S::Break, .. }) = stmts.last() {
                    stmts.pop();
                }
            } else {
                match stmts.last().map(|stmt| &stmt.kind) {
                    Some(S::Break) => {
                        stmts.pop();
                    }
                    Some(S::Return(_)) | Some(S::Continue) => {}
                    _ if at + 1 == count => {}
                    _ => return keep(stmts.last().map(|stmt| stmt.line).unwrap_or(group.line), "a `case` that runs on into the next one"),
                }
            }
            if group.default {
                default = Some(stmts);
                continue;
            }
            let mut tests = Vec::new();
            for label in &group.labels {
                let case = self.expr(label)?;
                if !self.pre.is_empty() {
                    self.pre.clear();
                    return keep(label.line, "a `case` that is worked out");
                }
                let same = match (&v.ty, &case.ty) {
                    (JTy::Int | JTy::Long, JTy::Int | JTy::Long | JTy::Char) => {
                        let case = self.number(case, label.line)?;
                        Some(case.code)
                    }
                    (JTy::Char, JTy::Char) | (JTy::Str, JTy::Str) => Some(case.code),
                    _ => None,
                };
                let Some(case) = same else { return keep(label.line, "a `case` of another type than the `switch`") };
                tests.push(format!("{chosen} == {case}"));
            }
            written.push((Some(tests.join(" or ")), stmts));
        }
        if let Some(stmts) = default {
            written.push((None, stmts));
        }
        self.breakables.push(Breakable::Switch);
        let done = (|| -> Kept<()> {
            if let [(None, stmts)] = written.as_slice() {
                for stmt in stmts {
                    self.statement(stmt)?;
                }
                return Ok(());
            }
            for (at, (test, stmts)) in written.iter().enumerate() {
                match (at, test) {
                    (0, Some(test)) => self.line(format!("if {test} {{")),
                    (_, Some(test)) => self.line(format!("}} else if {test} {{")),
                    (_, None) => self.line("} else {"),
                }
                self.depth += 1;
                self.push_scope();
                let done = (|| -> Kept<()> {
                    for stmt in stmts {
                        self.statement(stmt)?;
                    }
                    Ok(())
                })();
                self.pop_scope();
                self.depth -= 1;
                done?;
            }
            if !written.is_empty() {
                self.line("}");
            }
            Ok(())
        })();
        self.breakables.pop();
        done
    }

    // ------------------------------------------------------------ Methods

    /// A method of the class that has `main`, as a function of Zeno; or a
    /// method of an object, with `self`.
    pub fn method_decl(&mut self, m: &Method, this: Option<&str>, main: bool) -> Kept<()> {
        let line = m.line;
        self.comments_before(line + 1);
        self.this = this.map(|class| class.to_string());
        self.assigned = assigned_names(&m.body);
        let mut params = Vec::new();
        let mut copies = Vec::new();
        if this.is_some() {
            params.push("self".to_string());
        }
        let mut uses_args = true;
        if main {
            let [param] = m.params.as_slice() else {
                return keep(line, "a `main` that does not take `String[]`");
            };
            if param.ty != JTy::Array(Box::new(JTy::Str)) || m.ret != JTy::Void {
                return keep(line, "a `main` that does not take `String[]`");
            }
            uses_args = mentions_name(&m.body, &param.name);
        }
        for param in &m.params {
            if main && !uses_args {
                break;
            }
            let zty = zeno_type(self.world, &param.ty, line)?;
            if param.ty == JTy::Builder {
                return keep(line, "a `StringBuilder` given to a method, which changes the caller's");
            }
            let zeno = self.world.zeno_name(&param.name);
            let given = if self.assigned.contains(&param.name) {
                let given = self.fresh(&format!("{zeno}_given"));
                copies.push(format!("var {zeno} = {given}"));
                self.zscopes.last_mut().expect("a scope").insert(zeno.clone(), (zty.clone(), true));
                given
            } else {
                zeno.clone()
            };
            params.push(format!("{given}: {zty}"));
            self.declare(&param.name, Local { zeno, ty: param.ty.clone(), boxed: param.boxed });
        }
        self.ret = m.ret.clone();
        let ret = match &m.ret {
            JTy::Void => String::new(),
            JTy::Builder => return keep(line, "a method that gives back a `StringBuilder`"),
            ty => format!(" -> {}", zeno_type(self.world, ty, line)?),
        };
        self.line(format!("function {}({}){ret} {{", self.world.zeno_name(&m.name), params.join(", ")));
        self.depth += 1;
        for copy in copies {
            self.line(copy);
        }
        self.push_scope();
        self.statements(&m.body)?;
        self.comments_before(m.end_line);
        self.pop_scope();
        self.depth -= 1;
        self.line("}");
        Ok(())
    }

    /// The fields of the class that has `main`: variables of the program.
    pub fn global(&mut self, var: &Var) -> Kept<()> {
        let line = var.line;
        let Some(init) = &var.init else {
            let value = zero(self.world, &var.ty, line)?;
            let zty = zeno_type(self.world, &var.ty, line)?;
            let word = if var.constant { "let" } else { "var" };
            self.line(format!("{word} {}: {zty} = {value}", self.world.zeno_name(&var.name)));
            return Ok(());
        };
        let v = match &init.kind {
            E::ArrayLit(None, items) => self.array_literal(&var.ty, items, line)?,
            E::Cond(test, yes, no) => self.chosen(test, yes, no, Some(&var.ty).filter(|ty| **ty != JTy::Void), line)?,
            E::Switch(value, cases, default) => self.switched(value, cases, default, Some(&var.ty).filter(|ty| **ty != JTy::Void), line)?,
            _ => self.expr(init)?,
        };
        if var.ty == JTy::Builder {
            return keep(line, "a `StringBuilder` that the whole program shares");
        }
        let natural = if unknown(&v.ty) { None } else { zeno_type(self.world, &v.ty, line).ok() };
        let wanted = zeno_type(self.world, &var.ty, line)?;
        let code = self.store(v, &var.ty, line)?;
        let annotation = if natural.as_deref() != Some(wanted.as_str()) || code.starts_with('[') { format!(": {wanted}") } else { String::new() };
        let word = if var.constant { "let" } else { "var" };
        self.flush_pre();
        self.line(format!("{word} {}{annotation} = {code}", self.world.zeno_name(&var.name)));
        Ok(())
    }

    /// An interface of the file as an interface of Zeno (151.1).
    fn interface(&mut self, class: &Class) -> Kept<()> {
        let world = self.world;
        self.line(format!("interface {} {{", world.zeno_name(&class.name)));
        self.depth += 1;
        for method in &class.methods {
            let mut params = vec!["self".to_string()];
            for param in &method.params {
                if param.ty == JTy::Builder {
                    return keep(method.line, "a `StringBuilder` given to a method, which changes the caller's");
                }
                params.push(format!("{}: {}", world.zeno_name(&param.name), zeno_type(world, &param.ty, method.line)?));
            }
            let ret = match &method.ret {
                JTy::Void => String::new(),
                JTy::Builder => return keep(method.line, "a method that gives back a `StringBuilder`"),
                ty => format!(" -> {}", zeno_type(world, ty, method.line)?),
            };
            self.line(format!("function {}({}){ret}", world.zeno_name(&method.name), params.join(", ")));
        }
        self.depth -= 1;
        self.line("}");
        Ok(())
    }

    /// A class of the file as a class of Zeno.
    pub fn class(&mut self, info: &ClassInfo) -> Kept<()> {
        let class = &info.class;
        let line = class.line;
        let world = self.world;
        if class.interface {
            return self.interface(class);
        }
        // `implements Comparable<Version>` is `is Ordered` (127.1), and an
        // interface of the file is said by its name (151.2).
        let mut is = Vec::new();
        if class.ordered {
            is.push("Ordered".to_string());
        }
        for interface in &class.implements {
            let Some(info) = world.classes.get(interface).filter(|info| info.class.interface) else {
                return keep(line, format!("the class `{}` implements `{interface}`, which is not an interface of the file", class.name));
            };
            if world.class_kept(interface) {
                return keep(line, format!("it implements `{interface}`, which is kept as Java"));
            }
            for wanted in &info.class.methods {
                let Some(method) = class.methods.iter().find(|method| method.name == wanted.name) else {
                    return keep(line, format!("the class `{}` has no method `{}` of `{interface}`", class.name, wanted.name));
                };
                let same = method.ret == wanted.ret && method.params.len() == wanted.params.len() && method.params.iter().zip(&wanted.params).all(|(a, b)| a.ty == b.ty);
                if !same {
                    return keep(method.line, format!("`{}` of `{}` is not the one `{interface}` says", method.name, class.name));
                }
            }
            is.push(world.zeno_name(interface));
        }
        let says = if is.is_empty() { String::new() } else { format!(" is {}", is.join(", ")) };
        self.line(format!("class {}{says} {{", world.zeno_name(&class.name)));
        self.depth += 1;
        for field in &class.fields {
            let zty = zeno_type(world, &field.ty, field.line)?;
            if field.ty == JTy::Builder {
                return keep(field.line, "a `StringBuilder` in a field");
            }
            let fname = world.zeno_name(&field.name);
            if info.given.contains(&field.name) {
                self.line(format!("{fname}: {zty}"));
                continue;
            }
            let value = match &field.init {
                Some(init) => {
                    if !simple(init) {
                        return keep(field.line, format!("the field `{}` starts with a value that is worked out", field.name));
                    }
                    let v = match &init.kind {
                        E::ArrayLit(None, items) => self.array_literal(&field.ty, items, field.line)?,
                        _ => self.expr(init)?,
                    };
                    self.store(v, &field.ty, field.line)?
                }
                None => zero(world, &field.ty, field.line)?,
            };
            self.line(format!("{fname}: {zty} = {value}"));
        }
        self.depth -= 1;
        for method in &class.methods {
            self.line("");
            self.depth += 1;
            let mut w = W::new(world, Vec::new());
            w.depth = self.depth;
            w.method_decl(method, Some(&class.name), false)?;
            self.out.extend(w.out);
            self.helpers.extend(w.helpers);
            self.notes.extend(w.notes);
            self.imports.extend(w.imports);
            self.depth -= 1;
        }
        let _ = line;
        self.line("}");
        Ok(())
    }
}

/// A whole number written out in Java, as Zeno writes it. A number in
/// hexadecimal past the top of an `int` is the one below zero with the
/// same bits.
fn int_literal(text: &str, value: u64, long: bool, negated: bool) -> Val {
    let ty = if long { JTy::Long } else { JTy::Int };
    let lower = text.to_ascii_lowercase();
    let signed: i128 = if long {
        if negated {
            -(value as i128)
        } else {
            value as i64 as i128
        }
    } else if negated {
        -(value as i128)
    } else {
        value as u32 as i32 as i128
    };
    let code = if signed < 0 || negated {
        signed.to_string()
    } else if lower.starts_with("0x") || lower.starts_with("0b") {
        format!("0{}", &lower[1..])
    } else if lower.len() > 1 && lower.starts_with('0') {
        format!("0o{}", &lower[1..])
    } else {
        signed.to_string()
    };
    let prec = if signed < 0 { UNARY } else { ATOM };
    Val { nonneg: signed >= 0, value: Some(signed), literal: true, bits: 64, ..Val::new(code, prec, ty) }
}

/// Code with each of its texts in single quotes instead of double ones,
/// when it has no f-string and no single quote of its own.
fn single_quoted(code: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = code.chars().peekable();
    let mut before = ' ';
    while let Some(c) = chars.next() {
        match c {
            '\'' => return None,
            '"' => {
                if before == 'f' {
                    return None;
                }
                out.push('\'');
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            '"' => out.push('"'),
                            other => {
                                out.push('\\');
                                out.push(other);
                            }
                        },
                        '\'' => out.push_str("\\'"),
                        other => out.push(other),
                    }
                }
                out.push('\'');
            }
            other => out.push(other),
        }
        before = c;
    }
    Some(out)
}

fn simple_name(e: &Expr) -> bool {
    matches!(e.kind, E::Name(_))
}

/// Whether a field's first value can be written as a default of Zeno,
/// which is made anew for each object.
fn simple(e: &Expr) -> bool {
    match &e.kind {
        E::Int { .. } | E::Float { .. } | E::Char(_) | E::Str(..) | E::Bool(_) => true,
        E::Unary("-", inner) => simple(inner),
        E::New(JTy::List(_) | JTy::Map(..), args) => args.is_empty(),
        E::NewArray(_, sizes, 0) => sizes.iter().all(|size| matches!(size.kind, E::Int { .. })),
        E::ArrayLit(_, items) => items.iter().all(simple),
        _ => false,
    }
}

/// Every expression in a statement, and inside them.
pub fn each_expr(stmt: &Stmt, found: &mut dyn FnMut(&Expr)) {
    match &stmt.kind {
        S::Decl(vars) => {
            for var in vars {
                if let Some(init) = &var.init {
                    walk_expr(init, found);
                }
            }
        }
        S::Expr(e) => walk_expr(e, found),
        S::If(test, then, other) => {
            walk_expr(test, found);
            each_expr(then, found);
            if let Some(other) = other {
                each_expr(other, found);
            }
        }
        S::While(test, body) | S::Do(body, test) => {
            walk_expr(test, found);
            each_expr(body, found);
        }
        S::For(init, test, steps, body) => {
            for stmt in init {
                each_expr(stmt, found);
            }
            if let Some(test) = test {
                walk_expr(test, found);
            }
            for step in steps {
                walk_expr(step, found);
            }
            each_expr(body, found);
        }
        S::ForEach(_, _, values, body) => {
            walk_expr(values, found);
            each_expr(body, found);
        }
        S::Switch(value, groups, _) => {
            walk_expr(value, found);
            for group in groups {
                for label in &group.labels {
                    walk_expr(label, found);
                }
                for stmt in &group.body {
                    each_expr(stmt, found);
                }
            }
        }
        S::Return(Some(e)) => walk_expr(e, found),
        S::Block(body) => {
            for stmt in body {
                each_expr(stmt, found);
            }
        }
        S::Try(body, catches) => {
            for stmt in body.iter().chain(catches.iter().flat_map(|catch| catch.body.iter())) {
                each_expr(stmt, found);
            }
        }
        S::Return(None) | S::Break | S::Continue | S::Empty => {}
    }
}

pub fn walk_expr(e: &Expr, found: &mut dyn FnMut(&Expr)) {
    found(e);
    match &e.kind {
        E::Field(base, _) => walk_expr(base, found),
        E::Call(target, _, args) => {
            if let Some(target) = target {
                walk_expr(target, found);
            }
            for arg in args {
                walk_expr(arg, found);
            }
        }
        E::Index(a, b) | E::Binary(_, a, b) | E::Assign(_, a, b) => {
            walk_expr(a, found);
            walk_expr(b, found);
        }
        E::New(_, args) | E::NewArray(_, args, _) | E::ArrayLit(_, args) => {
            for arg in args {
                walk_expr(arg, found);
            }
        }
        E::Unary(_, inner) | E::Pre(_, inner) | E::Post(_, inner) | E::Cast(_, inner) => walk_expr(inner, found),
        E::Cond(a, b, c) => {
            walk_expr(a, found);
            walk_expr(b, found);
            walk_expr(c, found);
        }
        E::Switch(value, cases, default) => {
            walk_expr(value, found);
            for (labels, given) in cases {
                labels.iter().for_each(|label| walk_expr(label, found));
                walk_expr(given, found);
            }
            walk_expr(default, found);
        }
        _ => {}
    }
}

/// The variables at the root of a place: `a` of `a[2]`.
fn root_name(e: &Expr) -> Option<&str> {
    match &e.kind {
        E::Name(name) => Some(name),
        E::Index(base, _) => root_name(base),
        _ => None,
    }
}

/// The names a body gives a new value, and the names it declares more
/// than once: each is a `var`.
pub fn assigned_names(body: &[Stmt]) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut declared: HashSet<String> = HashSet::new();
    fn decls(stmt: &Stmt, declared: &mut HashSet<String>, names: &mut HashSet<String>) {
        let mut each = |vars: &[Var]| {
            for var in vars {
                if !declared.insert(var.name.clone()) {
                    names.insert(var.name.clone());
                }
            }
        };
        match &stmt.kind {
            S::Decl(vars) => each(vars),
            S::If(_, then, other) => {
                decls(then, declared, names);
                if let Some(other) = other {
                    decls(other, declared, names);
                }
            }
            S::While(_, body) | S::Do(body, _) | S::ForEach(_, _, _, body) => decls(body, declared, names),
            S::For(init, _, _, body) => {
                for stmt in init {
                    decls(stmt, declared, names);
                }
                decls(body, declared, names);
            }
            S::Switch(_, groups, _) => {
                for group in groups {
                    for stmt in &group.body {
                        decls(stmt, declared, names);
                    }
                }
            }
            S::Block(body) => {
                for stmt in body {
                    decls(stmt, declared, names);
                }
            }
            S::Try(body, catches) => {
                for stmt in body.iter().chain(catches.iter().flat_map(|catch| catch.body.iter())) {
                    decls(stmt, declared, names);
                }
            }
            _ => {}
        }
    }
    for stmt in body {
        decls(stmt, &mut declared, &mut names);
        each_expr(stmt, &mut |e| match &e.kind {
            E::Assign(_, target, _) | E::Pre(_, target) | E::Post(_, target) => {
                if let E::Name(name) = &target.kind {
                    names.insert(name.clone());
                }
            }
            // `sb.append(x)` and `sb.setLength(0)` give `sb` a new value.
            E::Call(Some(target), method, _) if method == "append" || method == "setLength" => {
                let mut base = &**target;
                while let E::Call(Some(inner), _, _) = &base.kind {
                    base = inner;
                }
                if let E::Name(name) = &base.kind {
                    names.insert(name.clone());
                }
            }
            _ => {}
        });
    }
    names
}

/// Whether the body changes the array, list, set or map of this name: an
/// item put at a place, or one of the methods that change it.
fn changes_collection(body: &Stmt, name: &str) -> bool {
    let named = |e: &Expr| matches!(&e.kind, E::Name(n) if n == name);
    let mut found = false;
    each_expr(body, &mut |e| match &e.kind {
        E::Assign(_, target, _) | E::Pre(_, target) | E::Post(_, target) => {
            if let E::Index(object, _) = &target.kind {
                found |= named(object);
            }
        }
        E::Call(Some(object), method, _) => {
            found |= named(object)
                && matches!(method.as_str(), "add" | "addAll" | "remove" | "removeIf" | "clear" | "set" | "put" | "putAll" | "merge" | "sort" | "addFirst" | "addLast" | "removeFirst" | "removeLast");
        }
        _ => {}
    });
    found
}

fn assigns(body: &Stmt, name: &str) -> bool {
    let mut found = false;
    each_expr(body, &mut |e| match &e.kind {
        E::Assign(_, target, _) | E::Pre(_, target) | E::Post(_, target) => {
            if matches!(&target.kind, E::Name(found_name) if found_name == name) {
                found = true;
            }
        }
        _ => {}
    });
    let _ = root_name;
    found
}

fn calls(body: &Stmt) -> bool {
    let mut found = false;
    each_expr(body, &mut |e| {
        if matches!(e.kind, E::Call(..) | E::New(..)) {
            found = true;
        }
    });
    found
}

fn continues(stmt: &Stmt) -> bool {
    match &stmt.kind {
        S::Continue => true,
        S::If(_, then, other) => continues(then) || other.as_deref().is_some_and(continues),
        S::Block(body) => body.iter().any(continues),
        S::Try(body, catches) => body.iter().chain(catches.iter().flat_map(|catch| catch.body.iter())).any(continues),
        S::Switch(_, groups, _) => groups.iter().any(|group| group.body.iter().any(continues)),
        _ => false,
    }
}

/// Whether a body mentions a name.
pub fn mentions_name(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    for stmt in body {
        each_expr(stmt, &mut |e| {
            if matches!(&e.kind, E::Name(found_name) if found_name == name) {
                found = true;
            }
        });
    }
    found
}

/// The name a method of a class of the file is written with: `compareTo`
/// of a class that is `Comparable` is its `compare` (127.1).
fn method_of<'a>(world: &World, class: &str, name: &'a str) -> &'a str {
    match name {
        "compareTo" if world.classes.get(class).is_some_and(|info| info.class.ordered) => "compare",
        name => name,
    }
}
