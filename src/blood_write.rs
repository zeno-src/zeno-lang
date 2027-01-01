//! The two sides of the bridge between Zeno and a file of Blood, written
//! out: a module of Zeno, a file of Blood, and the C between them
//! (docs/blood.md, decisions chapter 170).
//!
//! `blood.rs` asks Blood's compiler what a file declares, and this file
//! turns that into four texts. It reads nothing and runs nothing, so
//! each text can be tested as text:
//!
//! - **The module of Zeno** (`Written::zeno`): a class for a struct, an
//!   enum for an enum, and a function for a function. It is what
//!   `import top3` joins to the program.
//! - **The file of Blood** (`Written::bridge`): for each function, one
//!   that C can call, which calls it.
//! - **The C inside the library** (`Written::glue`): a few lines that
//!   keep an answer until it is fetched. Only C can hold bytes past the
//!   end of a call of Blood.
//! - **The C outside it** (`Written::outer`): what `c.library` binds. It
//!   looks at Blood's record of a trap after each call.
//!
//! A function of plain numbers, or of lists of them, is called with
//! those. Anything else goes across as one message of bytes each way
//! (library/blood.zeno says how a value is written), so that the two
//! sides never have to agree on how the other keeps a text or a struct
//! in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A type of Blood that can go across, as a function's first line or a
/// struct's field writes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ty {
    Unit,
    Bool,
    /// `u8` to `u64`, `i8` to `i64`: whether it has a sign, and its bits.
    Int(bool, u8),
    F32,
    F64,
    Str,
    /// `[T]`, `Vec<T>` and the others that hold items in a row.
    List(Form, Box<Ty>),
    Option(Box<Ty>),
    Boxed(Box<Ty>),
    /// `Map<K, V>` and `std.OrderedMap<K, V>`: the type's name, as it is made.
    Map(&'static str, Box<Ty>, Box<Ty>),
    /// Two values or more, which a function may give.
    Tuple(Vec<Ty>),
    /// A struct, an enum or a refined type, by its whole name.
    Named(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Form {
    Slice,
    Vec,
    Bytes,
    Set,
}

pub const U8: Ty = Ty::Int(false, 8);
#[cfg(test)]
pub const U64: Ty = Ty::Int(false, 64);
pub const I64: Ty = Ty::Int(true, 64);

/// What a name of Blood is, as its declaration says.
#[derive(Debug, Clone, PartialEq)]
pub enum Decl {
    Struct(Vec<(String, Ty)>),
    Enum(Vec<Variant>),
    /// `type Percent = u64 where self <= 100`, and whether it has the
    /// `where`: one without is only another name.
    Refined(Ty, bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub name: String,
    pub fields: Fields,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fields {
    None,
    /// `Pt(u64, u64)`
    Places(Vec<Ty>),
    /// `Rect { w: u64, h: u64 }`
    Names(Vec<(String, Ty)>),
}

impl Variant {
    pub fn types(&self) -> Vec<&Ty> {
        match &self.fields {
            Fields::None => Vec::new(),
            Fields::Places(types) => types.iter().collect(),
            Fields::Names(fields) => fields.iter().map(|(_, ty)| ty).collect(),
        }
    }

    /// What Zeno calls each of its values: a place has no name in
    /// Blood, and has one in Zeno.
    fn names(&self) -> Vec<String> {
        match &self.fields {
            Fields::None => Vec::new(),
            Fields::Places(types) if types.len() == 1 => vec!["value".to_string()],
            Fields::Places(types) => (1..=types.len()).map(|at| format!("value{at}")).collect(),
            Fields::Names(fields) => fields.iter().map(|(name, _)| allowed(name)).collect(),
        }
    }

    /// The case with its values, as Blood writes it, to make one and to
    /// take one apart: `{ w: x0, h: x1 }`, `(x0, x1)`.
    fn written(&self, values: &[String]) -> String {
        match &self.fields {
            Fields::None => String::new(),
            Fields::Places(_) => format!("({})", values.join(", ")),
            Fields::Names(fields) => braces(fields, values),
        }
    }
}

/// ` { w: x0, h: x1 }`
fn braces(fields: &[(String, Ty)], values: &[String]) -> String {
    let pairs: Vec<String> = fields.iter().zip(values).map(|((name, _), value)| format!("{name}: {value}")).collect();
    match pairs.is_empty() {
        true => " {}".to_string(),
        false => format!(" {{ {} }}", pairs.join(", ")),
    }
}

/// How a parameter takes its value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Read,
    Mut,
    Move,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub mode: Mode,
    pub ty: Ty,
}

/// A function of a file of Blood, read from its first line, or a `const`.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// `shop.cart.Line.total`
    pub full: String,
    pub constant: bool,
    pub params: Vec<Param>,
    pub gives: Ty,
    /// The error inside a `Result<T, E>` that is given back.
    pub result: Option<String>,
    pub needs: Vec<String>,
    pub fails: Vec<String>,
    /// What `provide` is given around the call, the outermost first.
    pub provides: Vec<String>,
}

/// A function of the `.zeno` file that Blood calls, as `zeno.App.NAME`.
#[derive(Debug, Clone, PartialEq)]
pub struct Given {
    pub name: String,
    pub params: Vec<(String, Ty)>,
    pub gives: Ty,
    /// It says `raises`, so Blood is told that it can fail.
    pub raises: bool,
}

/// The service that the functions of a program of Zeno are, to Blood,
/// and the error one of them raised.
pub const APP: &str = "zeno.App";
pub const APP_ERROR: &str = "zeno.Error";

/// Everything the texts are written from.
pub struct Ask<'a> {
    /// What the names of this module's functions of C have in them, so
    /// that two modules of one program can be linked together.
    pub id: &'a str,
    /// The words `c.library` is given: the C, and the library of Blood.
    pub words: [&'a str; 2],
    pub functions: &'a [Function],
    pub decls: &'a BTreeMap<String, Decl>,
    /// The namespaces of the file.
    pub spaces: &'a [String],
    pub given: &'a [Given],
}

/// A line of the module of Zeno.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    /// The name of Blood that the line is for, so that an error there is
    /// shown where Blood declares it.
    pub of: String,
    /// It raises an error.
    pub raises: bool,
}

pub struct Written {
    pub zeno: Vec<Line>,
    pub bridge: String,
    pub glue: String,
    pub outer: String,
    /// `zeno.blood`, for a file that calls functions of the program.
    pub app: Option<String>,
}

/// Names that a module of Zeno cannot give a parameter or a function: the
/// words of Zeno, and what the lines written here use.
pub fn allowed(name: &str) -> String {
    let name = name.strip_prefix("r#").unwrap_or(name);
    const USED: &[&str] = &["blood", "c", "self", "int", "float", "f32", "str", "list", "dict", "bool", "any", "error"];
    match crate::token::keyword(name).is_some() || USED.contains(&name) || name.starts_with("zeno_") {
        true => format!("{name}_"),
        false => name.to_string(),
    }
}

/// Is this a number C can be given as it is, or a truth value?
fn c_type(ty: &Ty) -> Option<&'static str> {
    Some(match ty {
        Ty::Bool => "bool",
        Ty::Int(false, 8) => "uint8_t",
        Ty::Int(false, 16) => "uint16_t",
        Ty::Int(false, 32) => "uint32_t",
        Ty::Int(false, _) => "uint64_t",
        Ty::Int(true, 8) => "int8_t",
        Ty::Int(true, 16) => "int16_t",
        Ty::Int(true, 32) => "int32_t",
        Ty::Int(true, _) => "int64_t",
        Ty::F32 => "float",
        Ty::F64 => "double",
        _ => return None,
    })
}

/// A list of numbers, which C is given by its address and its length.
fn numbers(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::List(Form::Slice | Form::Vec, item) if matches!(**item, Ty::Int(..) | Ty::F32 | Ty::F64) => Some(item),
        _ => None,
    }
}

fn int_name(signed: bool, bits: u8) -> String {
    format!("{}{bits}", if signed { "i" } else { "u" })
}

/// A type as Blood writes it.
pub fn blood_type(ty: &Ty) -> String {
    match ty {
        Ty::Unit => "()".to_string(),
        Ty::Bool => "bool".to_string(),
        Ty::Int(signed, bits) => int_name(*signed, *bits),
        Ty::F32 => "f32".to_string(),
        Ty::F64 => "f64".to_string(),
        Ty::Str => "str".to_string(),
        Ty::List(Form::Slice, item) => format!("[{}]", blood_type(item)),
        Ty::List(Form::Vec, item) => format!("Vec<{}>", blood_type(item)),
        Ty::List(Form::Set, item) => format!("Set<{}>", blood_type(item)),
        Ty::List(Form::Bytes, _) => "std.bytes.Bytes".to_string(),
        Ty::Option(inner) => format!("Option<{}>", blood_type(inner)),
        Ty::Boxed(inner) => format!("Box<{}>", blood_type(inner)),
        Ty::Map(name, key, value) => format!("{name}<{}, {}>", blood_type(key), blood_type(value)),
        Ty::Tuple(types) => format!("({})", types.iter().map(blood_type).collect::<Vec<_>>().join(", ")),
        Ty::Named(name) => name.clone(),
    }
}

/// The type a value of this one is made as, where Blood is given it: a
/// slice is lent from a `Vec`.
fn owned(ty: &Ty) -> Ty {
    match ty {
        Ty::List(Form::Slice, item) => Ty::List(Form::Vec, Box::new(owned(item))),
        other => other.clone(),
    }
}

/// What a name is in the namespaces of the file, without them: `Line.total`
/// of `shop.cart.Line.total`.
fn without_space<'a>(full: &'a str, spaces: &[String]) -> &'a str {
    let space = spaces.iter().filter(|space| full.strip_prefix(space.as_str()).is_some_and(|rest| rest.starts_with('.'))).max_by_key(|space| space.len());
    match space {
        Some(space) => &full[space.len() + 1..],
        None => full,
    }
}

fn last(full: &str) -> &str {
    full.rsplit('.').next().unwrap_or(full)
}

/// `top3` with a capital: what begins the name of a class that cannot
/// have its own.
fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or(String::new(), |first| first.to_uppercase().chain(chars).collect())
}

/// Which way a value goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    /// Zeno writes it and Blood reads it.
    In,
    /// Blood writes it and Zeno reads it.
    Out,
}

struct Writer<'a> {
    ask: &'a Ask<'a>,
    /// What Zeno calls each struct and enum.
    types: BTreeMap<String, String>,
    /// What Zeno calls each case, by the enum and the case of Blood.
    cases: BTreeMap<(String, String), String>,
    /// The types that have functions of their own to write and read them,
    /// and which way each goes.
    coders: Vec<(Ty, Way)>,
    zeno: Vec<Line>,
    /// What the lines written now are for (`Line::of`).
    of: String,
    blood: String,
    outer: String,
    declared: Vec<String>,
    /// The numbers that lists given back hold.
    lists: BTreeSet<Ty>,
}

/// Write the four texts.
pub fn write(ask: &Ask) -> Written {
    let mut writer = Writer {
        ask,
        types: BTreeMap::new(),
        cases: BTreeMap::new(),
        coders: Vec::new(),
        zeno: Vec::new(),
        of: String::new(),
        blood: String::new(),
        outer: String::new(),
        declared: Vec::new(),
        lists: BTreeSet::new(),
    };
    writer.names();
    writer.all()
}

impl Writer<'_> {
    // ------------------------------------------------------------- Names

    /// Give each struct, enum and case its name in Zeno.
    fn names(&mut self) {
        let mut taken: BTreeSet<String> = BTreeSet::new();
        // What the file declares has first choice of a name, and what it
        // uses of Blood's library comes after.
        let own = |full: &String| self.ask.spaces.iter().any(|space| full.starts_with(&format!("{space}.")));
        let mut all: Vec<&String> = self.ask.decls.iter().filter(|(_, decl)| !matches!(decl, Decl::Refined(..))).map(|(full, _)| full).collect();
        all.sort_by_key(|full| (!own(full), (*full).clone()));
        for full in all {
            let mut name = without_space(full, self.ask.spaces).replace('.', "_");
            if !own(full) {
                name = last(full).to_string();
            }
            let space = full.rsplit('.').nth(1).unwrap_or("blood");
            // An error of Zeno's own is caught by its name.
            if crate::builtins::ERROR_TYPES.contains(&name.as_str()) || taken.contains(&name) {
                name = format!("{}{name}", capital(space));
            }
            while !taken.insert(name.clone()) {
                name.push('_');
            }
            self.types.insert(full.clone(), name);
        }
        // Two enums of one file of Zeno cannot share the name of a case,
        // and a case cannot have the name of a class.
        let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
        for decl in self.ask.decls.values() {
            if let Decl::Enum(variants) = decl {
                variants.iter().for_each(|variant| *uses.entry(variant.name.as_str()).or_default() += 1);
            }
        }
        let functions: BTreeSet<String> = self.ask.functions.iter().map(|function| self.function_name(function)).collect();
        for (full, decl) in self.ask.decls {
            let Decl::Enum(variants) = decl else { continue };
            for variant in variants {
                let shared = uses[variant.name.as_str()] > 1 || taken.contains(&variant.name) || functions.contains(&variant.name);
                let name = if shared { format!("{}_{}", self.types[full], variant.name) } else { allowed(&variant.name) };
                self.cases.insert((full.clone(), variant.name.clone()), name);
            }
        }
    }

    fn function_name(&self, function: &Function) -> String {
        allowed(&without_space(&function.full, self.ask.spaces).replace('.', "_"))
    }

    /// The class a function is a method of in Zeno, if its first
    /// parameter is the struct it is named under: `fn Line.total(l: Line)`.
    fn method_of<'f>(&self, function: &'f Function) -> Option<(&'f str, &'f str)> {
        let (holder, method) = function.full.rsplit_once('.')?;
        let first = function.params.first()?;
        let fields = match (self.ask.decls.get(holder)?, &first.ty) {
            (Decl::Struct(fields), Ty::Named(name)) if name == holder => fields,
            _ => return None,
        };
        // A field and a method of one class cannot share a name in Zeno.
        (!fields.iter().any(|(field, _)| field == method)).then_some((holder, method))
    }

    /// A type with the boxes and the refined types taken off: what it is
    /// to Zeno.
    fn base<'t>(&'t self, ty: &'t Ty) -> &'t Ty {
        match ty {
            Ty::Boxed(inner) => self.base(inner),
            Ty::Named(name) => match self.ask.decls.get(name) {
                Some(Decl::Refined(inner, _)) => self.base(inner),
                _ => ty,
            },
            _ => ty,
        }
    }

    fn zeno_type(&self, ty: &Ty) -> String {
        match self.base(ty) {
            Ty::Unit => "none".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Int(true, 64) => "int".to_string(),
            Ty::Int(signed, bits) => int_name(*signed, *bits),
            Ty::F32 => "f32".to_string(),
            Ty::F64 => "float".to_string(),
            Ty::Str => "str".to_string(),
            Ty::List(_, item) => format!("list[{}]", self.zeno_type(item)),
            Ty::Option(inner) => format!("{} or none", self.zeno_type(inner)),
            Ty::Map(_, key, value) => format!("dict[{}, {}]", self.key_type(key), self.zeno_type(value)),
            Ty::Tuple(types) => format!("({})", types.iter().map(|ty| self.zeno_type(ty)).collect::<Vec<_>>().join(", ")),
            Ty::Named(name) => self.types.get(name).cloned().unwrap_or_else(|| last(name).to_string()),
            Ty::Boxed(_) => unreachable!("`base` takes a box off"),
        }
    }

    /// A dict of Zeno has keys of `str` or `int`.
    fn key_type(&self, key: &Ty) -> &'static str {
        if *self.base(key) == Ty::Str { "str" } else { "int" }
    }

    // ------------------------------------------------- One value, each side

    fn coder(&mut self, ty: &Ty, way: Way) -> usize {
        let wanted = (ty.clone(), way);
        match self.coders.iter().position(|coder| *coder == wanted) {
            Some(at) => at,
            None => {
                self.coders.push(wanted);
                self.coders.len() - 1
            }
        }
    }

    /// The line of Zeno that writes `value` at the end of `zeno_out`.
    fn zeno_write(&mut self, ty: &Ty, value: &str) -> String {
        // A box is Blood's: each side writes what is in it.
        if let Ty::Boxed(inner) = ty {
            return self.zeno_write(inner, value);
        }
        let name = match self.base(ty) {
            Ty::Bool => "blood.write_bool",
            Ty::Int(false, 64) => "blood.write_u64",
            Ty::Int(..) => "blood.write_int",
            Ty::F32 | Ty::F64 => "blood.write_float",
            Ty::Str => "blood.write_text",
            Ty::List(_, item) if **item == U8 => "blood.write_bytes",
            _ => {
                let at = self.coder(ty, Way::In);
                return format!("zeno_put_{at}(zeno_out, {value})");
            }
        };
        format!("{name}(zeno_out, {value})")
    }

    /// The value of Zeno read from `zeno_in`.
    fn zeno_read(&mut self, ty: &Ty) -> String {
        if let Ty::Boxed(inner) = ty {
            return self.zeno_read(inner);
        }
        match self.base(ty) {
            Ty::Bool => "blood.read_bool(zeno_in)".to_string(),
            Ty::Int(false, 64) => "blood.read_u64(zeno_in)".to_string(),
            Ty::Int(true, 64) => "blood.read_int(zeno_in)".to_string(),
            Ty::Int(signed, bits) => format!("{}.wrap(blood.read_int(zeno_in))", int_name(*signed, *bits)),
            Ty::F32 => "f32(blood.read_float(zeno_in))".to_string(),
            Ty::F64 => "blood.read_float(zeno_in)".to_string(),
            Ty::Str => "blood.read_text(zeno_in)".to_string(),
            Ty::List(_, item) if **item == U8 => "blood.read_bytes(zeno_in)".to_string(),
            _ => format!("zeno_get_{}(zeno_in)", self.coder(ty, Way::Out)),
        }
    }

    /// The line of Blood that writes `value` at the end of `o`.
    fn blood_write(&mut self, ty: &Ty, value: &str) -> String {
        match ty {
            Ty::Bool => format!("o.push_byte(if {value} {{ 1 }} else {{ 0 }})"),
            Ty::Int(false, 64) => format!("o.push_u64_le({value})"),
            Ty::Int(..) => format!("o.push_u64_le({value}.to_u64())"),
            Ty::F32 => format!("o.push_u64_le(std.f64.to_bits({value}.to_f64()))"),
            Ty::F64 => format!("o.push_u64_le(std.f64.to_bits({value}))"),
            Ty::Str => format!("put_str(mut o, {value})"),
            Ty::Boxed(inner) => self.blood_write(inner, &format!("{value}.view()")),
            _ => format!("put_{}(mut o, {value})", self.coder(ty, Way::Out)),
        }
    }

    /// The value of Blood read from `b` at `at`.
    fn blood_read(&mut self, ty: &Ty) -> String {
        match ty {
            Ty::Bool => "get_bool(b, mut at)".to_string(),
            Ty::Int(false, 64) => "get_u64(b, mut at)".to_string(),
            Ty::Int(signed, bits) => format!("get_u64(b, mut at).to_{}()", int_name(*signed, *bits)),
            Ty::F32 => "std.f64.from_bits(get_u64(b, mut at)).to_f32()".to_string(),
            Ty::F64 => "std.f64.from_bits(get_u64(b, mut at))".to_string(),
            Ty::Str => "get_str(b, mut at)".to_string(),
            Ty::Boxed(inner) => format!("Box.new({})", self.blood_read(inner)),
            _ => format!("get_{}(b, mut at)", self.coder(ty, Way::In)),
        }
    }

    // ------------------------------------------------- The coders, each side

    fn line(&mut self, text: impl Into<String>) {
        self.zeno.push(Line { text: text.into(), of: self.of.clone(), raises: false });
    }

    fn raises(&mut self, text: impl Into<String>) {
        self.zeno.push(Line { text: text.into(), of: self.of.clone(), raises: true });
    }

    /// The functions of Zeno and of Blood for coder `at`.
    fn write_coder(&mut self, at: usize) {
        let (ty, way) = self.coders[at].clone();
        match way {
            Way::In => {
                self.zeno_put(at, &ty);
                self.blood_get(at, &ty);
            }
            Way::Out => {
                self.blood_put(at, &ty);
                self.zeno_get(at, &ty);
            }
        }
    }

    fn zeno_put(&mut self, at: usize, ty: &Ty) {
        self.line(format!("private function zeno_put_{at}(zeno_out: list[u8], value: {}) {{", self.zeno_type(ty)));
        let base = self.base(ty).clone();
        match &base {
            Ty::List(_, item) => {
                self.line("    blood.write_int(zeno_out, blood.count(value))");
                self.line("    for item in value {");
                let write = self.zeno_write(item, "item");
                self.line(format!("        {write}"));
                self.line("    }");
            }
            Ty::Option(inner) => {
                self.line("    if value is none {");
                self.line("        blood.write_bool(zeno_out, false)");
                self.line("    } else {");
                self.line("        blood.write_bool(zeno_out, true)");
                let write = self.zeno_write(inner, "value");
                self.line(format!("        {write}"));
                self.line("    }");
            }
            Ty::Map(_, key, held) => {
                self.line("    blood.write_int(zeno_out, blood.entries(value))");
                self.line("    for key, held in value {");
                let key = if self.key_type(key) == "str" { "blood.write_text" } else { "blood.write_int" };
                self.line(format!("        {key}(zeno_out, key)"));
                let write = self.zeno_write(held, "held");
                self.line(format!("        {write}"));
                self.line("    }");
            }
            Ty::Named(name) => match self.ask.decls.get(name).cloned() {
                Some(Decl::Struct(fields)) => {
                    for (field, ty) in &fields {
                        let write = self.zeno_write(ty, &format!("value.{}", allowed(field)));
                        self.line(format!("    {write}"));
                    }
                }
                Some(Decl::Enum(variants)) => {
                    self.line("    match value {");
                    for (tag, variant) in variants.iter().enumerate() {
                        let case = self.cases[&(name.clone(), variant.name.clone())].clone();
                        let values: Vec<String> = (0..variant.types().len()).map(|at| format!("value{at}")).collect();
                        let holds = if values.is_empty() { String::new() } else { format!("({})", values.join(", ")) };
                        self.line(format!("        case {case}{holds} {{"));
                        self.line(format!("            blood.write_int(zeno_out, {tag})"));
                        for (ty, value) in variant.types().into_iter().zip(&values) {
                            let write = self.zeno_write(ty, value);
                            self.line(format!("            {write}"));
                        }
                        self.line("        }");
                    }
                    self.line("    }");
                }
                _ => {}
            },
            _ => {
                let write = self.zeno_write(&base, "value");
                self.line(format!("    {write}"));
            }
        }
        self.line("}");
    }

    fn zeno_get(&mut self, at: usize, ty: &Ty) {
        let given = self.zeno_type(ty);
        self.line(format!("private function zeno_get_{at}(zeno_in: blood.Reader) -> {given} {{"));
        let base = self.base(ty).clone();
        match &base {
            Ty::List(_, item) => {
                self.line("    var left = blood.read_int(zeno_in)");
                self.line(format!("    let items: {given} = []"));
                self.line("    while left > 0 {");
                let read = self.zeno_read(item);
                self.line(format!("        items.append({read})"));
                self.line("        left = left - 1");
                self.line("    }");
                self.line("    return items");
            }
            Ty::Option(inner) => {
                self.line("    if blood.read_bool(zeno_in) {");
                let read = self.zeno_read(inner);
                self.line(format!("        return {read}"));
                self.line("    }");
                self.line("    return none");
            }
            Ty::Map(_, key, held) => {
                self.line("    var left = blood.read_int(zeno_in)");
                self.line(format!("    let items: {given} = [:]"));
                self.line("    while left > 0 {");
                let key = if self.key_type(key) == "str" { "blood.read_text" } else { "blood.read_int" };
                self.line(format!("        let key = {key}(zeno_in)"));
                let read = self.zeno_read(held);
                self.line(format!("        items[key] = {read}"));
                self.line("        left = left - 1");
                self.line("    }");
                self.line("    return items");
            }
            Ty::Named(name) => match self.ask.decls.get(name).cloned() {
                Some(Decl::Struct(fields)) => {
                    let types: Vec<&Ty> = fields.iter().map(|(_, ty)| ty).collect();
                    let values = self.zeno_lets("    ", &types);
                    self.line(format!("    return {given}({})", values.join(", ")));
                }
                Some(Decl::Enum(variants)) => {
                    self.line("    let tag = blood.read_int(zeno_in)");
                    for (tag, variant) in variants.iter().enumerate() {
                        let case = self.cases[&(name.clone(), variant.name.clone())].clone();
                        // The last case needs no question, and a function
                        // that gives a value must give one at its end.
                        let only = tag + 1 == variants.len();
                        let indent = if only { "    " } else { "        " };
                        if !only {
                            self.line(format!("    if tag == {tag} {{"));
                        }
                        let values = self.zeno_lets(indent, &variant.types());
                        let holds = if values.is_empty() { String::new() } else { format!("({})", values.join(", ")) };
                        self.line(format!("{indent}return {given}.{case}{holds}"));
                        if !only {
                            self.line("    }");
                        }
                    }
                }
                _ => {}
            },
            _ => {
                let read = self.zeno_read(&base);
                self.line(format!("    return {read}"));
            }
        }
        self.line("}");
    }

    /// `let value0 = ...` for each: they are read in the order they were
    /// written, whatever order a call works out its arguments in.
    fn zeno_lets(&mut self, indent: &str, types: &[&Ty]) -> Vec<String> {
        let mut values = Vec::new();
        for (at, ty) in types.iter().enumerate() {
            let read = self.zeno_read(ty);
            self.line(format!("{indent}let value{at} = {read}"));
            values.push(format!("value{at}"));
        }
        values
    }

    fn blood_put(&mut self, at: usize, ty: &Ty) {
        let mut text = format!("priv fn put_{at}(mut o: std.bytes.Bytes, v: {}) {{\n", blood_type(ty));
        match ty {
            Ty::List(Form::Bytes | Form::Slice | Form::Vec, item) if **item == U8 => {
                text.push_str("    o.push_u64_le(v.len())\n    o.push_bytes(v)\n");
            }
            Ty::List(form, item) => {
                let items = if *form == Form::Set { "v.items_view()" } else { "v" };
                let write = self.blood_write(item, "x");
                let _ = writeln!(text, "    o.push_u64_le(v.len())\n    for x in {items} {{ {write} }}");
            }
            Ty::Option(inner) => {
                let write = self.blood_write(inner, "x");
                let _ = writeln!(text, "    match v {{\n        .Some(x) => {{\n            o.push_byte(1)\n            {write}\n        }}\n        .None => o.push_byte(0)\n    }}");
            }
            Ty::Map(_, key, held) => {
                let (key, held) = (self.blood_write(key, "k"), self.blood_write(held, "x"));
                let _ = writeln!(text, "    o.push_u64_le(v.len())\n    v.for_each {{ k, x =>\n        {key}\n        {held}\n    }}");
            }
            Ty::Named(name) => match self.ask.decls.get(name).cloned() {
                Some(Decl::Struct(fields)) => {
                    for (field, ty) in &fields {
                        let write = self.blood_write(ty, &format!("v.{field}"));
                        let _ = writeln!(text, "    {write}");
                    }
                }
                Some(Decl::Enum(variants)) => {
                    text.push_str("    match v {\n");
                    for (tag, variant) in variants.iter().enumerate() {
                        let values: Vec<String> = (0..variant.types().len()).map(|at| format!("x{at}")).collect();
                        let _ = writeln!(text, "        .{}{} => {{\n            o.push_u64_le({tag})", variant.name, variant.written(&values));
                        for (ty, value) in variant.types().into_iter().zip(&values) {
                            let write = self.blood_write(ty, value);
                            let _ = writeln!(text, "            {write}");
                        }
                        text.push_str("        }\n");
                    }
                    text.push_str("    }\n");
                }
                Some(Decl::Refined(base, _)) => {
                    let write = self.blood_write(&base, "u");
                    let _ = writeln!(text, "    let u: {} = v\n    {write}", blood_type(&base));
                }
                None => {}
            },
            _ => {}
        }
        text.push_str("}\n\n");
        self.blood.push_str(&text);
    }

    fn blood_get(&mut self, at: usize, ty: &Ty) {
        let ty = owned(ty);
        let name = blood_type(&ty);
        let mut text = format!("priv fn get_{at}(b: [u8], mut at: u64) -> {name} {{\n");
        match &ty {
            Ty::List(form, item) if **item == U8 && *form != Form::Set => {
                text.push_str("    let n = get_u64(b, mut at)\n    let from = at\n    at += n\n");
                text.push_str(match form {
                    Form::Bytes => "    let v = std.bytes.Bytes.new()\n    v.push_bytes(b[from..from + n])\n    v\n",
                    _ => "    b[from..from + n].to_vec()\n",
                });
            }
            Ty::List(form, item) => {
                let read = self.blood_read(&owned(item));
                let add = if *form == Form::Set { format!("let _ = v.insert({read})") } else { format!("v.push({read})") };
                let kind = if *form == Form::Set { "Set" } else { "Vec" };
                let _ = writeln!(text, "    let n = get_u64(b, mut at)\n    let v: {name} = {kind}.new()\n    for _ in 0..n {{ {add} }}\n    v");
            }
            Ty::Option(inner) => {
                let read = self.blood_read(inner);
                let _ = writeln!(text, "    if get_bool(b, mut at) {{ .Some({read}) }} else {{ .None }}");
            }
            Ty::Map(kind, key, held) => {
                let (key, held) = (self.blood_read(key), self.blood_read(held));
                let _ = writeln!(
                    text,
                    "    let n = get_u64(b, mut at)\n    let v: {name} = {kind}.new()\n    for _ in 0..n {{\n        let k = {key}\n        \
                     let x = {held}\n        v.insert(move k, move x)\n    }}\n    v"
                );
            }
            Ty::Named(full) => match self.ask.decls.get(full).cloned() {
                Some(Decl::Struct(fields)) => {
                    let values = self.blood_lets(&mut text, "    ", &fields.iter().map(|(_, ty)| ty).collect::<Vec<_>>());
                    let _ = writeln!(text, "    {name}{}", braces(&fields, &values));
                }
                Some(Decl::Enum(variants)) => {
                    text.push_str("    let tag = get_u64(b, mut at)\n");
                    for (tag, variant) in variants.iter().enumerate() {
                        let only = tag + 1 == variants.len();
                        let indent = if only { "    " } else { "        " };
                        if !only {
                            let _ = writeln!(text, "    if tag == {tag} {{");
                        }
                        let values = self.blood_lets(&mut text, indent, &variant.types());
                        let made = format!("{name}.{}{}", variant.name, variant.written(&values));
                        let _ = match only {
                            true => writeln!(text, "    {made}"),
                            false => writeln!(text, "        return {made}\n    }}"),
                        };
                    }
                }
                Some(Decl::Refined(base, checked)) => {
                    let read = self.blood_read(&base);
                    let _ = match checked {
                        true => writeln!(text, "    {name}({read})"),
                        false => writeln!(text, "    {read}"),
                    };
                }
                None => {}
            },
            _ => {}
        }
        text.push_str("}\n\n");
        self.blood.push_str(&text);
    }

    fn blood_lets(&mut self, text: &mut String, indent: &str, types: &[&Ty]) -> Vec<String> {
        let mut values = Vec::new();
        for (at, ty) in types.iter().enumerate() {
            let read = self.blood_read(ty);
            let _ = writeln!(text, "{indent}let x{at} = {read}");
            // What is not a plain number has one owner, and is given on.
            values.push(if c_type(ty).is_some() { format!("x{at}") } else { format!("move x{at}") });
        }
        values
    }

    // -------------------------------------------------------- The functions

    fn all(mut self) -> Written {
        let asks = !self.ask.given.is_empty();
        let mut functions = Vec::new();
        std::mem::swap(&mut functions, &mut self.zeno);
        // A method is written in its class, and the class comes before
        // the functions.
        let mut methods: BTreeMap<&str, Vec<Line>> = BTreeMap::new();
        let mut constants = Vec::new();
        for (at, function) in self.ask.functions.iter().enumerate() {
            self.of = function.full.clone();
            self.function(at, function);
            let lines = std::mem::take(&mut self.zeno);
            match self.method_of(function) {
                Some((holder, _)) => methods.entry(holder).or_default().extend(lines),
                None => functions.extend(lines),
            }
            if function.constant {
                constants.push((function.full.clone(), format!("let {}: {} = zeno_const_{at}()", self.function_name(function), self.zeno_type(&function.gives))));
            }
        }
        self.of.clear();
        if asks {
            self.answers();
        }
        let answers = std::mem::take(&mut self.zeno);
        // A coder may ask for another.
        let mut at = 0;
        while at < self.coders.len() {
            self.write_coder(at);
            at += 1;
        }
        let coders = std::mem::take(&mut self.zeno);

        self.line("strict");
        self.line("import c");
        self.line("import blood");
        if asks {
            self.line(format!("import {PROGRAM}"));
        }
        let outer = self.outer_text();
        let quoted = |text: &str| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
        let words: Vec<String> = self.ask.words.iter().map(|word| quoted(word)).collect();
        let declared: Vec<String> = self.declared.iter().map(|line| quoted(line)).collect();
        self.line(format!("private let zeno_library = c.library([{}], [{}])", words.join(", "), declared.join(", ")));
        for (full, decl) in self.ask.decls {
            self.of = full.clone();
            match decl {
                Decl::Struct(fields) => {
                    self.line(format!("class {} {{", self.types[full]));
                    for (name, ty) in fields {
                        self.line(format!("    {}: {}", allowed(name), self.zeno_type(ty)));
                    }
                    for method in methods.remove(full.as_str()).unwrap_or_default() {
                        self.zeno.push(Line { text: format!("    {}", method.text), ..method });
                    }
                    self.line("}");
                }
                Decl::Enum(variants) => {
                    self.line(format!("enum {} {{", self.types[full]));
                    for variant in variants {
                        let fields: Vec<String> =
                            variant.names().iter().zip(variant.types()).map(|(name, ty)| format!("{name}: {}", self.zeno_type(ty))).collect();
                        let fields = if fields.is_empty() { String::new() } else { format!("({})", fields.join(", ")) };
                        self.line(format!("    {}{fields}", self.cases[&(full.clone(), variant.name.clone())]));
                    }
                    self.line("}");
                    // Only an object can be raised in Zeno.
                    if self.ask.functions.iter().any(|function| function.fails.contains(full) || function.result.as_ref() == Some(full)) {
                        self.line(format!("class {}Failed {{", self.types[full]));
                        self.line(format!("    reason: {}", self.types[full]));
                        self.line("}");
                    }
                }
                Decl::Refined(..) => {}
            }
        }
        self.of.clear();
        self.helpers(asks);
        self.zeno.extend(coders);
        self.zeno.extend(answers);
        self.zeno.extend(functions);
        for (of, text) in constants {
            self.zeno.push(Line { text, of, raises: false });
        }
        let app = asks.then(|| self.app());
        Written { bridge: self.bridge_text(), glue: self.glue_text(asks), outer, app, zeno: self.zeno }
    }

    /// The functions every one of the module's calls uses.
    fn helpers(&mut self, asks: bool) {
        let id = self.ask.id;
        self.line("private function zeno_read(size: int) -> blood.Reader {");
        self.line("    let bytes = blood.filled(u8(0), size)");
        self.line(format!("    zeno_library.zb_{id}_take(bytes, size)"));
        self.line("    return blood.Reader(bytes, 0)");
        self.line("}");
        self.line("private function zeno_why() -> str {");
        self.line(format!("    return blood.stopped(zeno_library.zb_{id}_said())"));
        self.line("}");
        if asks {
            self.line("private var zeno_held: Error or none = none");
            self.line("private var zeno_untold = false");
        }
    }

    /// Can this function be called with numbers and lists of numbers, as
    /// C has them, with no message?
    fn is_plain(&self, function: &Function) -> bool {
        function.fails.is_empty()
            && function.result.is_none()
            && !self.asks(function)
            && function.params.iter().all(|param| param.mode != Mode::Mut && (c_type(&param.ty).is_some() || numbers(&param.ty).is_some()))
            && (function.gives == Ty::Unit || c_type(&function.gives).is_some() || numbers(&function.gives).is_some())
    }

    /// Does this function need the functions of the program?
    fn asks(&self, function: &Function) -> bool {
        function.needs.iter().any(|need| need == APP)
    }

    /// One function: its text in Zeno, in Blood and in C.
    fn function(&mut self, at: usize, function: &Function) {
        let plain = self.is_plain(function);
        // Its first line in Zeno.
        let method = self.method_of(function).map(|(_, method)| allowed(method));
        let mut names: Vec<String> = Vec::new();
        for (place, param) in function.params.iter().enumerate() {
            let mut name = if place == 0 && method.is_some() { "self".to_string() } else { allowed(&param.name) };
            if name == "_" {
                name = format!("value{}", place + 1);
            }
            names.push(name);
        }
        let params: Vec<String> = names
            .iter()
            .zip(&function.params)
            .map(|(name, param)| if name == "self" { name.clone() } else { format!("{name}: {}", self.zeno_type(&param.ty)) })
            .collect();
        let name = match (&method, function.constant) {
            (Some(method), _) => method.clone(),
            (None, true) => format!("zeno_const_{at}"),
            (None, false) => self.function_name(function),
        };
        let gives = if function.gives == Ty::Unit { String::new() } else { format!(" -> {}", self.zeno_type(&function.gives)) };
        let mut raised: Vec<String> = Vec::new();
        for error in function.fails.iter().chain(&function.result) {
            let name = self.raised(error);
            if !raised.contains(&name) {
                raised.push(name);
            }
        }
        let raises = if raised.is_empty() { String::new() } else { format!(" raises {}", raised.join(", ")) };
        let private = if function.constant { "private " } else { "" };
        self.line(format!("{private}function {name}({}){gives}{raises} {{", params.join(", ")));
        match plain {
            true => self.plain_call(at, function, &names),
            false => self.message_call(at, function, &names),
        }
        self.line("}");
    }

    /// The class an error of Blood is raised as.
    fn raised(&self, error: &str) -> String {
        match (error == APP_ERROR, self.ask.decls.get(error)) {
            (true, _) => "Error".to_string(),
            (_, Some(Decl::Enum(_))) => format!("{}Failed", self.types[error]),
            _ => self.types.get(error).cloned().unwrap_or_else(|| last(error).to_string()),
        }
    }

    /// The call in Blood: `shop.total(a0, mut a1)`.
    fn blood_call(function: &Function) -> String {
        if function.constant {
            return function.full.clone();
        }
        let given: Vec<String> = function
            .params
            .iter()
            .enumerate()
            .map(|(at, param)| match param.mode {
                Mode::Read => format!("a{at}"),
                Mode::Mut => format!("mut a{at}"),
                Mode::Move => format!("move a{at}"),
            })
            .collect();
        format!("{}({})", function.full, given.join(", "))
    }

    /// `body` inside what the function needs: each `provide` is around
    /// the next, so that one may use another. Only a function that C
    /// calls may say `provide`, so what keeps the answer is there too.
    fn provided(function: &Function, body: &str) -> String {
        ["Kept"].into_iter().chain(function.provides.iter().map(String::as_str)).rev().fold(body.to_string(), |body, layer| {
            format!("provide {{ {layer} }} {{\n{body}\n}}")
        })
    }

    fn plain_call(&mut self, at: usize, function: &Function, names: &[String]) {
        let id = self.ask.id;
        let (mut c_params, mut c_given, mut b_params, mut before, mut z_given) = (Vec::new(), Vec::new(), Vec::new(), String::new(), Vec::new());
        for (place, (param, name)) in function.params.iter().zip(names).enumerate() {
            if let Some(item) = numbers(&param.ty) {
                let c = c_type(item).unwrap_or("uint8_t");
                c_params.push(format!("const {c} *p{place}"));
                c_params.push(format!("size_t n{place}"));
                c_given.push(format!("p{place}, n{place}"));
                z_given.push(name.clone());
                z_given.push(format!("blood.count({name})"));
                if matches!(param.ty, Ty::List(Form::Vec, _)) {
                    b_params.push(format!("s{place}: [{}]", blood_type(item)));
                    let _ = writeln!(before, "    let a{place} = s{place}.to_vec()");
                } else {
                    b_params.push(format!("a{place}: [{}]", blood_type(item)));
                }
            } else {
                let c = c_type(&param.ty).unwrap_or("int64_t");
                c_params.push(format!("{c} p{place}"));
                c_given.push(format!("p{place}"));
                z_given.push(name.clone());
                b_params.push(format!("a{place}: {}", blood_type(&param.ty)));
            }
        }
        let list = numbers(&function.gives).cloned();
        let c_gives = match &list {
            Some(_) => "int64_t",
            None => c_type(&function.gives).unwrap_or("void"),
        };
        // Blood.
        let call = Self::blood_call(function);
        let (b_gives, body) = match &list {
            Some(item) => {
                self.lists.insert(item.clone());
                (" -> i64".to_string(), format!("let r = {call}\ngive_{}(r)", blood_type(item)))
            }
            None if function.gives == Ty::Unit => (String::new(), call),
            None => (format!(" -> {}", blood_type(&function.gives)), call),
        };
        let _ = writeln!(
            self.blood,
            "// {}\n@export(\"zi_{id}_{at}\")\npub fn call_{at}({}){b_gives} {{\n{before}{}\n}}\n",
            function.full,
            b_params.join(", "),
            Self::provided(function, &body)
        );
        // C.
        let params = if c_params.is_empty() { "void".to_string() } else { c_params.join(", ") };
        let flush = if function.needs.is_empty() { "" } else { "fflush(stdout); " };
        let head = format!("{c_gives} zb_{id}_{at}({params})");
        let call = format!("zi_{id}_{at}({})", c_given.join(", "));
        let _ = writeln!(self.outer, "extern {c_gives} zi_{id}_{at}({params});");
        let _ = match (&list, c_gives) {
            (Some(_), _) => writeln!(self.outer, "{head} {{ {flush}int64_t r = {call}; return zb_trapped() ? -1 : r; }}"),
            (None, "void") => writeln!(self.outer, "{head} {{ {flush}{call}; zb_trapped(); }}"),
            (None, _) => writeln!(self.outer, "{head} {{ {flush}{c_gives} r = {call}; zb_trapped(); return r; }}"),
        };
        self.declared.push(format!("{head};"));
        // Zeno.
        let call = format!("zeno_library.zb_{id}_{at}({})", z_given.join(", "));
        match &list {
            Some(item) => {
                self.line(format!("    let zeno_n = {call}"));
                self.line("    if zeno_n < 0 {");
                self.raises("        raise Error(zeno_why())");
                self.line("    }");
                let zero = match item {
                    Ty::F64 => "0.0".to_string(),
                    Ty::F32 => "f32(0.0)".to_string(),
                    Ty::Int(true, 64) => "0".to_string(),
                    other => format!("{}(0)", blood_type(other)),
                };
                self.line(format!("    let zeno_items = blood.filled({zero}, zeno_n)"));
                self.line(format!("    zeno_library.zb_{id}_take_{}(zeno_items, zeno_n)", blood_type(item)));
                self.line("    return zeno_items");
            }
            None => {
                let held = if function.gives == Ty::Unit { String::new() } else { format!("let zeno_it: {} = ", self.zeno_type(&function.gives)) };
                let call = match &function.gives {
                    Ty::F32 => format!("f32({call})"),
                    Ty::Int(signed, bits) if *bits < 64 => format!("{}.wrap({call})", int_name(*signed, *bits)),
                    _ => call,
                };
                self.line(format!("    {held}{call}"));
                self.line(format!("    if zeno_library.zb_{id}_stopped() {{"));
                self.raises("        raise Error(zeno_why())");
                self.line("    }");
                if function.gives != Ty::Unit {
                    self.line("    return zeno_it");
                }
            }
        }
    }

    fn message_call(&mut self, at: usize, function: &Function, names: &[String]) {
        let id = self.ask.id;
        let asks = self.asks(function);
        // ---- Blood.
        let mut text = format!("// {}\n@export(\"zi_{id}_{at}\")\npub fn call_{at}(b: [u8]) -> i64 {{\n", function.full);
        if !function.params.is_empty() {
            text.push_str("    let at = 0u64\n");
        }
        for (place, param) in function.params.iter().enumerate() {
            let read = self.blood_read(&owned(&param.ty));
            let _ = writeln!(text, "    let a{place} = {read}");
        }
        text.push_str("    let o = std.bytes.Bytes.new()\n");
        // What the function changed goes back first, however it ended.
        let changed: Vec<(usize, Ty)> =
            function.params.iter().enumerate().filter(|(_, param)| param.mode == Mode::Mut).map(|(at, param)| (at, owned(&param.ty))).collect();
        let back: String = changed.iter().map(|(at, ty)| format!("{}\n", self.blood_write(ty, &format!("a{at}")))).collect();
        let give = |writer: &mut Self, value: &str| -> String {
            match &function.gives {
                Ty::Unit => String::new(),
                Ty::Tuple(types) => types.iter().enumerate().map(|(at, ty)| format!("{}\n", writer.blood_write(ty, &format!("{value}.{at}")))).collect(),
                ty => format!("{}\n", writer.blood_write(ty, value)),
            }
        };
        let fails = !function.fails.is_empty();
        let call = format!("{}{}", Self::blood_call(function), if fails { "?" } else { "" });
        let errors: Vec<&String> = function.fails.iter().chain(&function.result).collect();
        let says = !errors.is_empty();
        let good = if says { "o.push_u64_le(0)\n" } else { "" };
        let mut body = match (&function.result, &function.gives) {
            (Some(error), gives) => {
                let held = if *gives == Ty::Unit { "_" } else { "x" };
                let (given, bad) = (give(self, "x"), self.blood_write(&Ty::Named(error.clone()), "e"));
                format!(
                    "let r = {call}\n{back}match r {{\n.Ok({held}) => {{\n{good}{given}}}\n.Err(e) => {{\no.push_u64_le({})\n{bad}\n}}\n}}\n",
                    errors.len()
                )
            }
            (None, Ty::Unit) => format!("{call}\n{back}{good}"),
            (None, _) => format!("let r = {call}\n{back}{good}{}", give(self, "r")),
        };
        if fails {
            let mut arms = String::new();
            for (place, error) in function.fails.iter().enumerate() {
                let code = place + 1;
                let arm = |pattern: String, writes: String| format!("{pattern} => {{\n{back}o.push_u64_le({code})\n{writes}}}\n");
                match self.ask.decls.get(error).cloned() {
                    Some(Decl::Enum(variants)) => {
                        for (tag, variant) in variants.iter().enumerate() {
                            let values: Vec<String> = (0..variant.types().len()).map(|at| format!("x{at}")).collect();
                            let mut writes = format!("o.push_u64_le({tag})\n");
                            for (ty, value) in variant.types().into_iter().zip(&values) {
                                let _ = writeln!(writes, "{}", self.blood_write(ty, value));
                            }
                            arms.push_str(&arm(format!("{error}.{}{}", variant.name, variant.written(&values)), writes));
                        }
                    }
                    Some(Decl::Struct(fields)) => {
                        let values: Vec<String> = (0..fields.len()).map(|at| format!("x{at}")).collect();
                        let writes: String = fields.iter().zip(&values).map(|((_, ty), value)| format!("{}\n", self.blood_write(ty, value))).collect();
                        arms.push_str(&arm(format!("{error}{}", braces(&fields, &values)), writes));
                    }
                    _ if error == APP_ERROR => arms.push_str(&arm(format!("{error} {{ kind: x0, message: x1 }}"), "put_str(mut o, x0)\nput_str(mut o, x1)\n".to_string())),
                    _ => {}
                }
            }
            body = format!("try {{\n{body}}} catch {{\n{arms}}}\n");
        }
        let _ = write!(text, "{}\n}}\n\n", Self::provided(function, &format!("{body}give(o)")));
        self.blood.push_str(&text);
        // ---- C.
        let _ = writeln!(self.outer, "extern int64_t zi_{id}_{at}(const uint8_t *b, size_t n);");
        let flush = if function.needs.is_empty() { "" } else { "fflush(stdout); " };
        let head = format!("int64_t zb_{id}_{at}(const uint8_t *b, size_t n)");
        let _ = match asks {
            true => writeln!(self.outer, "{head} {{ {flush}return zb_start(zi_{id}_{at}, b, n); }}"),
            false => writeln!(self.outer, "{head} {{ {flush}int64_t r = zi_{id}_{at}(b, n); return zb_trapped() ? -1 : r; }}"),
        };
        self.declared.push(format!("{head};"));
        // ---- Zeno.
        self.line("    let zeno_out: list[u8] = []");
        for (param, name) in function.params.iter().zip(names) {
            let write = self.zeno_write(&owned(&param.ty), name);
            self.line(format!("    {write}"));
        }
        let word = if asks { "var" } else { "let" };
        self.line(format!("    {word} zeno_n = zeno_library.zb_{id}_{at}(zeno_out, blood.count(zeno_out))"));
        if asks {
            self.line("    while zeno_n < -1 {");
            self.line("        zeno_n = zeno_answer(-2 - zeno_n)");
            self.line("    }");
        }
        self.line("    if zeno_n < 0 {");
        if asks {
            self.line("        let zeno_error = zeno_held");
            self.line("        if zeno_error is not none and zeno_untold {");
            self.line("            zeno_untold = false");
            self.raises("            raise zeno_error");
            self.line("        }");
        }
        self.raises("        raise Error(zeno_why())");
        self.line("    }");
        if changed.is_empty() && !says && function.gives == Ty::Unit {
            return;
        }
        self.line("    let zeno_in = zeno_read(zeno_n)");
        for (place, ty) in &changed {
            self.changed(&names[*place], ty, *place);
        }
        if says {
            self.line("    let zeno_status = blood.read_int(zeno_in)");
            for (place, error) in errors.iter().enumerate() {
                self.line(format!("    if zeno_status == {} {{", place + 1));
                if *error == APP_ERROR {
                    self.line("        let zeno_kind = blood.read_text(zeno_in)");
                    self.line("        let zeno_message = blood.read_text(zeno_in)");
                    self.line("        let zeno_error = zeno_held");
                    self.line("        if zeno_error is not none and blood.same(zeno_error, zeno_kind, zeno_message) {");
                    self.raises("            raise zeno_error");
                    self.line("        }");
                    self.raises("        raise Error(zeno_message)");
                } else {
                    let read = self.zeno_read(&Ty::Named((*error).clone()));
                    self.raises(match self.ask.decls.get(*error) {
                        Some(Decl::Enum(_)) => format!("        raise {}({read})", self.raised(error)),
                        _ => format!("        raise {read}"),
                    });
                }
                self.line("    }");
            }
        }
        match &function.gives {
            Ty::Unit => {}
            Ty::Tuple(types) => {
                let values = self.zeno_lets("    ", &types.iter().collect::<Vec<_>>());
                self.line(format!("    return {}", values.join(", ")));
            }
            ty => {
                let read = self.zeno_read(ty);
                self.line(format!("    return {read}"));
            }
        }
    }

    /// Put what Blood made of a `mut` parameter into the object that was
    /// given: a list, a dict and an object of a class are changed in
    /// place in Zeno too, and everything that has the object sees it.
    fn changed(&mut self, name: &str, ty: &Ty, place: usize) {
        let read = self.zeno_read(ty);
        self.line(format!("    let zeno_new{place} = {read}"));
        match self.base(ty).clone() {
            Ty::List(..) => {
                self.line(format!("    {name}.clear()"));
                self.line(format!("    {name}.extend(zeno_new{place})"));
            }
            Ty::Map(..) => {
                self.line(format!("    {name}.clear()"));
                self.line(format!("    for zeno_key, zeno_value in zeno_new{place} {{"));
                self.line(format!("        {name}[zeno_key] = zeno_value"));
                self.line("    }");
            }
            Ty::Named(full) => {
                if let Some(Decl::Struct(fields)) = self.ask.decls.get(&full) {
                    for (field, _) in fields {
                        let field = allowed(field);
                        self.line(format!("    {name}.{field} = zeno_new{place}.{field}"));
                    }
                }
            }
            _ => {}
        }
    }

    // --------------------------------------------- Blood that calls Zeno

    /// The function of Zeno that reads what Blood asks, calls the function
    /// of the program, and sends what it gave. It gives what came next: the
    /// end of the call of Blood, or another thing asked.
    fn answers(&mut self) {
        let id = self.ask.id;
        self.line("private function zeno_answer(size: int) -> int {");
        self.line("    let zeno_in = zeno_read(size)");
        self.line("    let zeno_out: list[u8] = []");
        self.line("    let which = blood.read_int(zeno_in)");
        for (at, given) in self.ask.given.iter().enumerate() {
            self.line(format!("    if which == {at} {{"));
            let types: Vec<&Ty> = given.params.iter().map(|(_, ty)| ty).collect();
            let values = self.zeno_lets("        ", &types);
            let call = format!("{PROGRAM}.{}({})", given.name, values.join(", "));
            self.line("        try {");
            if given.gives == Ty::Unit {
                self.line(format!("            {call}"));
                self.line("            blood.write_int(zeno_out, 0)");
            } else {
                self.line(format!("            let zeno_it = {call}"));
                self.line("            blood.write_int(zeno_out, 0)");
                let write = self.zeno_write(&given.gives, "zeno_it");
                self.line(format!("            {write}"));
            }
            self.line("        } except Error as zeno_error {");
            self.line("            zeno_held = zeno_error");
            if !given.raises {
                self.line("            zeno_untold = true");
            }
            self.line("            zeno_out.clear()");
            self.line("            blood.write_int(zeno_out, 1)");
            self.line("            blood.write_error(zeno_out, zeno_error)");
            self.line("        }");
            self.line("    }");
        }
        self.line(format!("    return zeno_library.zb_{id}_reply(zeno_out, blood.count(zeno_out))"));
        self.line("}");
        self.declared.push(format!("int64_t zb_{id}_reply(const uint8_t *b, size_t n);"));
        // The layer of Blood that asks.
        for (at, given) in self.ask.given.iter().enumerate() {
            let params: Vec<String> = given.params.iter().enumerate().map(|(at, (_, ty))| format!("a{at}: {}", blood_type(ty))).collect();
            let gives = if given.gives == Ty::Unit { String::new() } else { format!(" -> {}", blood_type(&given.gives)) };
            let fails = if given.raises { format!(" fails {{ {APP_ERROR} }}") } else { String::new() };
            let mut text = format!("fn ask_{at}({}){gives} needs {{ Kept }}{fails} {{\n    let o = std.bytes.Bytes.new()\n    o.push_u64_le({at})\n", params.join(", "));
            for (place, (_, ty)) in given.params.iter().enumerate() {
                let write = self.blood_write(ty, &format!("a{place}"));
                let _ = writeln!(text, "    {write}");
            }
            text.push_str("    let b = asked(o)\n    let at = 0u64\n    if get_u64(b, mut at) != 0 {\n        let kind = get_str(b, mut at)\n        let message = get_str(b, mut at)\n");
            text.push_str(match given.raises {
                true => "        fail zeno.Error { kind: move kind, message: move message }\n    }\n",
                // Blood was not told that this can fail, so it stops here, and
                // Zeno raises the error again (`zeno_untold`).
                false => "        assert kind.len() == 0 && message.len() == 0 && false\n    }\n",
            });
            if given.gives != Ty::Unit {
                let read = self.blood_read(&given.gives);
                let _ = writeln!(text, "    {read}");
            }
            text.push_str("}\n\n");
            self.blood.push_str(&text);
        }
    }

    /// `zeno.blood`: the functions of the program as a service.
    fn app(&self) -> String {
        let mut text = String::from(
            "// The functions of the Zeno program, for Blood that says `needs { zeno.App }`.\n// Made by Zeno (docs/blood.md).\nnamespace zeno\n\n\
             /// An error that a function of Zeno raised: what kind it is, and what it says.\n@derive(std.Eq)\npub struct Error { kind: str, message: str }\n\n\
             pub service App {\n",
        );
        let first = |given: &Given| {
            let params: Vec<String> = given.params.iter().map(|(name, ty)| format!("{name}: {}", blood_type(ty))).collect();
            let gives = if given.gives == Ty::Unit { String::new() } else { format!(" -> {}", blood_type(&given.gives)) };
            let fails = if given.raises { " fails { Error }" } else { "" };
            format!("    fn {}({}){gives}{fails}", given.name, params.join(", "))
        };
        for given in self.ask.given {
            let _ = writeln!(text, "{}", first(given));
        }
        text.push_str("}\n\npub layer App.Live: App needs { zeno_bridge.Kept } {\n");
        for (at, given) in self.ask.given.iter().enumerate() {
            let names: Vec<&str> = given.params.iter().map(|(name, _)| name.as_str()).collect();
            let _ = writeln!(text, "{} {{ zeno_bridge.ask_{at}({}){} }}", first(given), names.join(", "), if given.raises { "?" } else { "" });
        }
        text.push_str("}\n");
        text
    }

    // ------------------------------------------------------- The whole texts

    fn bridge_text(&self) -> String {
        let id = self.ask.id;
        let mut text = format!(
            "// What a program of Zeno calls in this file of Blood. Made by Zeno (docs/blood.md).\nnamespace zeno_bridge\n\n\
             /// Keeps an answer until it is fetched (`zeno_glue.c`).\nextern service Kept {{\n    fn answer(b: [u8]) = \"zg_{id}_answer\"\n    \
             fn take(mut b: [u8]) = \"zg_{id}_take\"\n"
        );
        for item in &self.lists {
            let name = blood_type(item);
            let _ = writeln!(text, "    fn answer_{name}(b: [{name}]) = \"zg_{id}_answer_{name}\"");
        }
        let asks = !self.ask.given.is_empty();
        if asks {
            let _ = writeln!(text, "    fn hook(ask: u64, fetch: u64) = \"zg_{id}_hook\"\n    fn ask(b: [u8]) -> u64 = \"zg_{id}_ask\"\n    fn fetch(mut b: [u8]) = \"zg_{id}_fetch\"");
        }
        let _ = write!(
            text,
            "}}\n\npriv fn give(o: std.bytes.Bytes) -> i64 needs {{ Kept }} {{\n    Kept.answer(o.view_of())\n    o.len().to_i64()\n}}\n\n\
             @export(\"zi_{id}_take\")\npub fn take(mut b: [u8]) {{\n    provide {{ Kept }} {{ Kept.take(mut b) }}\n}}\n\n\
             priv fn get_u64(b: [u8], mut at: u64) -> u64 {{\n    let x = 0u64\n    for i in 0..8u64 {{ x = x | (b[at + i].to_u64() << (8 * i)) }}\n    \
             at += 8\n    x\n}}\n\n\
             priv fn get_bool(b: [u8], mut at: u64) -> bool {{\n    let yes = b[at] == 1\n    at += 1\n    yes\n}}\n\n\
             priv fn get_str(b: [u8], mut at: u64) -> str {{\n    let n = get_u64(b, mut at)\n    let s = std.text.from_utf8_slice(b[at..at + n]) ?? \"\"\n    \
             at += n\n    s\n}}\n\n\
             priv fn put_str(mut o: std.bytes.Bytes, s: str) {{\n    o.push_u64_le(s.len())\n    o.push_str(s)\n}}\n\n"
        );
        for item in &self.lists {
            let name = blood_type(item);
            let _ = write!(text, "priv fn give_{name}(r: [{name}]) -> i64 needs {{ Kept }} {{\n    Kept.answer_{name}(r)\n    r.len().to_i64()\n}}\n\n");
        }
        if asks {
            let _ = write!(
                text,
                "@export(\"zi_{id}_hook\")\npub fn hook(ask: u64, fetch: u64) {{\n    provide {{ Kept }} {{ Kept.hook(ask, fetch) }}\n}}\n\n\
                 priv fn asked(o: std.bytes.Bytes) -> Vec<u8> needs {{ Kept }} {{\n    let n = Kept.ask(o.view_of())\n    \
                 let b = Vec.filled<u8>(n, 0)\n    Kept.fetch(mut b)\n    b\n}}\n\n"
            );
        }
        text.push_str(&self.blood);
        text
    }

    fn glue_text(&self, asks: bool) -> String {
        let id = self.ask.id;
        let mut text = format!(
            "/* Keeps what a call of Blood gives until Zeno takes it. Made by Zeno (docs/blood.md). */\n\
             #include <stddef.h>\n#include <stdint.h>\n#include <stdlib.h>\n#include <string.h>\n\n\
             #if defined(_MSC_VER)\n#define ZG_THREAD __declspec(thread)\n#else\n#define ZG_THREAD _Thread_local\n#endif\n\n\
             static ZG_THREAD void *zg_bytes;\nstatic ZG_THREAD size_t zg_room, zg_size;\n\n\
             static void zg_keep(const void *p, size_t size) {{\n    if (size > zg_room || zg_room > 1048576) {{\n        free(zg_bytes);\n        \
             zg_bytes = malloc(size ? size : 1);\n        if (!zg_bytes) abort();\n        zg_room = size;\n    }}\n    \
             if (size) memcpy(zg_bytes, p, size);\n    zg_size = size;\n}}\n\
             void zg_{id}_answer(const uint8_t *p, size_t n) {{ zg_keep(p, n); }}\n\
             void zg_{id}_take(uint8_t *p, size_t n) {{ if (n && n <= zg_size) memcpy(p, zg_bytes, n); }}\n"
        );
        for item in &self.lists {
            let c = c_type(item).unwrap_or("uint8_t");
            let _ = writeln!(text, "void zg_{id}_answer_{}(const {c} *p, size_t n) {{ zg_keep(p, n * sizeof *p); }}", blood_type(item));
        }
        if asks {
            let _ = write!(
                text,
                "\nstatic uint64_t (*zg_ask)(const uint8_t *, size_t);\nstatic void (*zg_fetch)(uint8_t *, size_t);\n\
                 void zg_{id}_hook(uint64_t ask, uint64_t fetch) {{\n    zg_ask = (uint64_t (*)(const uint8_t *, size_t)) (uintptr_t) ask;\n    \
                 zg_fetch = (void (*)(uint8_t *, size_t)) (uintptr_t) fetch;\n}}\n\
                 uint64_t zg_{id}_ask(const uint8_t *p, size_t n) {{ return zg_ask(p, n); }}\nvoid zg_{id}_fetch(uint8_t *p, size_t n) {{ zg_fetch(p, n); }}\n"
            );
        }
        text
    }

    /// The C that `c.library` binds, whose functions are in `declared`.
    fn outer_text(&mut self) -> String {
        let id = self.ask.id;
        let asks = !self.ask.given.is_empty();
        let mut text = format!(
            "/* What a program of Zeno calls for a file of Blood. Made by Zeno (docs/blood.md). */\n\
             #include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\n\
             extern int32_t zr_{id}_last_trap_code(void);\nextern const char *zr_{id}_last_trap_msg(void);\nextern void zi_{id}_take(uint8_t *p, size_t n);\n\n\
             /* What Blood said when the last call stopped, and whether it did. */\nstatic char zb_text[1024];\nstatic bool zb_stop;\n\
             static bool zb_read_trap(char *text, size_t room) {{\n    if (zr_{id}_last_trap_code() == 0) return false;\n    \
             const char *said = zr_{id}_last_trap_msg();\n    snprintf(text, room, \"%s\", said ? said : \"\");\n    return true;\n}}\n\
             {}static bool zb_trapped(void) {{ {}return zb_stop = zb_read_trap(zb_text, sizeof zb_text); }}\n\
             bool zb_{id}_stopped(void) {{ return zb_stop; }}\nconst char *zb_{id}_said(void) {{ return zb_text; }}\n",
            if asks { "static void zb_forget(void);\n" } else { "" },
            if asks { "zb_forget(); " } else { "" }
        );
        self.declared.push(format!("bool zb_{id}_stopped(void);"));
        self.declared.push(format!("const char *zb_{id}_said(void);"));
        self.declared.push(format!("void zb_{id}_take(uint8_t *p, size_t n);"));
        for item in &self.lists {
            let (name, c) = (blood_type(item), c_type(item).unwrap_or("uint8_t"));
            let _ = writeln!(text, "void zb_{id}_take_{name}({c} *p, size_t n) {{ zi_{id}_take((uint8_t *) p, n * sizeof *p); }}");
            self.declared.push(format!("void zb_{id}_take_{name}({c} *p, size_t n);"));
        }
        match asks {
            true => text.push_str(&THREADS.replace("ZI_", &format!("zi_{id}_")).replace("ZB_", &format!("zb_{id}_")).replace("ZR_", &format!("zr_{id}_"))),
            false => {
                let _ = writeln!(text, "void zb_{id}_take(uint8_t *p, size_t n) {{ zi_{id}_take(p, n); }}");
            }
        }
        text.push('\n');
        text.push_str(&self.outer);
        text
    }
}

/// How a module of Zeno written here imports the file whose functions
/// Blood calls: `modules.rs` knows which one that is.
pub const PROGRAM: &str = "zeno_program";

/// The C of a call in which Blood may ask something of Zeno.
///
/// Zeno can only wait for a call to end. So the call is run on a thread of
/// its own, and "ends" each time Blood asks: what it asked is then read
/// as an answer is, Zeno does it, and `reply` lets the thread go on and
/// waits again. Only one of the two ever runs. A function of Zeno that
/// Blood called may call Blood again, so the calls are kept in a pile.
pub const THREADS: &str = include_str!("blood_threads.c");

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str, ty: Ty) -> Param {
        Param { name: name.to_string(), mode: Mode::Read, ty }
    }

    fn a_function(full: &str, params: Vec<Param>, gives: Ty) -> Function {
        Function { full: full.to_string(), constant: false, params, gives, result: None, needs: vec![], fails: vec![], provides: vec![] }
    }

    fn written(functions: &[Function], decls: &[(&str, Decl)], given: &[Given]) -> Written {
        let decls = decls.iter().map(|(name, decl)| (name.to_string(), decl.clone())).collect();
        write(&Ask { id: "1f", words: ["o.c", "l"], functions, decls: &decls, spaces: &["a".to_string()], given })
    }

    fn zeno(written: &Written) -> String {
        written.zeno.iter().map(|line| format!("{}\n", line.text)).collect()
    }

    /// Plain numbers go as C has them, with no message.
    #[test]
    fn numbers_go_as_they_are() {
        let list = Ty::List(Form::Slice, Box::new(Ty::F64));
        let it = written(&[a_function("a.scaled", vec![read("xs", list.clone()), read("by", Ty::F64)], list)], &[], &[]);
        assert!(it.outer.contains("int64_t zb_1f_0(const double *p0, size_t n0, double p1)"), "{}", it.outer);
        assert!(it.bridge.contains("pub fn call_0(a0: [f64], a1: f64) -> i64"), "{}", it.bridge);
        let zeno = zeno(&it);
        assert!(zeno.contains("function scaled(xs: list[float], by: float) -> list[float] {"), "{zeno}");
        assert!(!zeno.contains("zeno_out"), "{zeno}");
    }

    /// Each of the made modules is a file of Zeno that parses, whatever
    /// the names of Blood are.
    #[test]
    fn what_is_written_is_zeno() {
        let point = Decl::Struct(vec![("class".to_string(), I64), ("next".to_string(), Ty::Option(Box::new(Ty::Boxed(Box::new(Ty::Named("a.Point".to_string()))))))]);
        let shape = Decl::Enum(vec![
            Variant { name: "Dot".to_string(), fields: Fields::None },
            Variant { name: "At".to_string(), fields: Fields::Places(vec![Ty::Named("a.Point".to_string())]) },
            Variant { name: "Point".to_string(), fields: Fields::Names(vec![("x".to_string(), Ty::Str)]) },
        ]);
        let mut total = a_function("a.Point.total", vec![read("p", Ty::Named("a.Point".to_string()))], U64);
        total.fails = vec!["a.Shape".to_string(), "b.Error".to_string()];
        let mut moved = a_function("a.function", vec![read("in", Ty::Named("a.Shape".to_string()))], Ty::Tuple(vec![Ty::Str, Ty::F32]));
        moved.params[0].mode = Mode::Move;
        let given = Given { name: "ask".to_string(), params: vec![("n".to_string(), I64)], gives: Ty::Str, raises: true };
        let mut asks = a_function("a.asks", vec![], Ty::Unit);
        asks.needs = vec![APP.to_string()];
        let decls = [("a.Point", point), ("a.Shape", shape), ("b.Error", Decl::Struct(vec![]))];
        let it = written(&[total, moved, asks], &decls, &[given]);
        let text = zeno(&it);
        crate::lexer::lex_in(&text, 0).map_err(|errors| errors[0].message.clone()).and_then(|tokens| crate::parser::parse(tokens).map_err(|error| error.message)).unwrap_or_else(|why| panic!("{why}\n{text}"));
        // A method of its class, a word of Zeno, an error's own name, and a
        // case that is called what a class is.
        for part in ["    function total(self) -> u64 raises ShapeFailed, BError {", "function function_(in_: Shape) -> (str, f32) {", "class BError {", "    Shape_Point(x: str)", "    class_: int"] {
            assert!(text.contains(part), "`{part}` is not in\n{text}");
        }
        assert!(it.app.is_some_and(|app| app.contains("fn ask(n: i64) -> str fails { Error }")));
    }

    #[test]
    fn a_line_knows_what_it_is_for() {
        let mut stops = a_function("a.stops", vec![], Ty::Unit);
        stops.fails = vec!["a.Bad".to_string()];
        let it = written(&[stops], &[("a.Bad", Decl::Struct(vec![]))], &[]);
        let raising: Vec<&Line> = it.zeno.iter().filter(|line| line.raises).collect();
        assert_eq!(raising.len(), 2);
        assert!(raising.iter().all(|line| line.of == "a.stops" && line.text.trim_start().starts_with("raise ")));
    }
}
