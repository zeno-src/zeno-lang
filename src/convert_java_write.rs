//! `zeno convert Program.java`: the file as a whole (docs/convert-java.md,
//! decisions chapter 65). Which pieces are kept as Java, the `inline java`
//! block that holds them, and the order of what is written.
//!
//! A piece is an `import`, a member of the class that has `main` (a
//! field, a method, a class inside it), or a class of the file. The
//! converter keeps whole pieces: a method is Zeno or it is Java. What one
//! side may ask of the other decides the rest:
//!
//! - Java can call only Java. A method that a kept method calls is kept,
//!   and so is a variable it uses and a class it names.
//! - Zeno calls a kept method through the block, with what can go across
//!   (docs/java.md): numbers, texts, booleans. A call that gives it or
//!   takes from it anything else is kept.
//! - A file whose class with `main` has objects of its own, or that has
//!   no `main`, is kept whole.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::convert::{Converted, KeptPiece, Note, Report};
use crate::convert_java::*;
use crate::convert_java_lines::*;

/// The words of Zeno, and the names that what is written uses: a name of
/// Java that is one of them is written with a `_` after it.
const ZENO_NAMES: &[&str] = &[
    "let", "var", "const", "function", "return", "if", "else", "for", "in", "while", "unsafe", "private", "interface", "owned", "take", "strict",
    "break", "continue", "match", "case", "class", "enum", "try", "except", "raise", "raises", "assert", "as", "from", "import", "and", "or", "not",
    "is", "true", "false", "none", "self", "test", "inline", "print", "len", "range", "int", "float", "str", "abs", "min", "max", "sum", "allocate",
    "free", "char", "input", "list", "dict", "bool", "math", "program", "java", "sets", "u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64", "f32", "copy",
    "java_divide", "java_remainder", "java_split", "index_of", "is_digit", "is_upper", "is_lower", "is_letter", "is_space", "to_upper", "to_lower", "write_text",
    "finish_text", "line_so_far",
];

struct Unit {
    piece: Piece,
    item: Kept<Item>,
    kept: Option<(usize, String)>,
    label: String,
    /// The first line of the comments right above it, which go with it.
    lead: usize,
    /// A member of the class that has `main`, which is written one step
    /// in.
    member: bool,
    /// The names it declares: a method's, a class's, its fields'.
    own: Vec<String>,
    /// The names its tokens mention, but for those after a `.` of
    /// something other than the class that has `main`.
    names: HashSet<String>,
}

/// What one round wrote for a piece.
struct Written {
    lines: Vec<String>,
    helpers: BTreeSet<Helper>,
    notes: Vec<(Note, usize)>,
    imports: BTreeSet<&'static str>,
}

/// The name of the class whose `main` a file kept whole runs: the last
/// class named before `static void main`.
fn main_class_of(source: &str) -> Option<String> {
    let at = source.find("static void main")?;
    let before = &source[..at];
    let class_at = before.rfind("class ")?;
    let name: String = before[class_at + 6..].trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
    (!name.is_empty()).then_some(name)
}

fn whole(source: &str, why: String) -> Converted {
    let main = main_class_of(source);
    let mut lines = vec!["import java".to_string()];
    if main.is_some() {
        lines.push("import program".to_string());
    }
    lines.push(String::new());
    let block = if source.contains("java_part") { "kept_java" } else { "java_part" };
    lines.push(format!("let {block} = inline java {{"));
    for line in source.lines() {
        let line = line.trim_end();
        if line.trim_start().starts_with("package ") {
            continue;
        }
        lines.push(if line.is_empty() { String::new() } else { format!("    {line}") });
    }
    if let Some(main) = &main {
        lines.push(String::new());
        lines.push("    static void convert_main(String[] args) {".to_string());
        lines.push(format!("        {main}.main(args);"));
        lines.push("    }".to_string());
    }
    lines.push("}".to_string());
    if main.is_some() {
        lines.push(String::new());
        lines.push(format!("{block}.convert_main(program.arguments())"));
    }
    let report = Report { pieces: 0, noted: Vec::new(), kept: Vec::new(), whole: Some(why), warnings: Vec::new(), language: "Java" };
    Converted { zeno: format!("{}\n", lines.join("\n")), report }
}

/// The words in front of what a member is: its annotations passed over,
/// its modifiers, and the first word after them.
fn modifiers_of(toks: &[Tok]) -> (Vec<String>, Option<&T>) {
    let mut found = Vec::new();
    let mut at = 0;
    while at < toks.len() {
        match &toks[at].kind {
            T::Punct("@") => {
                at += 2;
                while matches!(toks.get(at).map(|tok| &tok.kind), Some(T::Punct("."))) {
                    at += 2;
                }
                if matches!(toks.get(at).map(|tok| &tok.kind), Some(T::Punct("("))) {
                    let mut depth = 0;
                    while at < toks.len() {
                        match toks[at].kind {
                            T::Punct("(") => depth += 1,
                            T::Punct(")") => depth -= 1,
                            _ => {}
                        }
                        at += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
            }
            T::Name(word)
                if matches!(
                    word.as_str(),
                    "public" | "private" | "protected" | "static" | "final" | "abstract" | "native" | "synchronized" | "transient" | "volatile" | "strictfp" | "sealed"
                ) =>
            {
                found.push(word.clone());
                at += 1;
            }
            other => return (found, Some(other)),
        }
    }
    (found, None)
}

/// Whether a member is `static void main(`.
fn is_main(toks: &[Tok]) -> bool {
    let (modifiers, _) = modifiers_of(toks);
    modifiers.iter().any(|word| word == "static")
        && toks.windows(3).any(|three| {
            matches!(&three[0].kind, T::Name(word) if word == "void") && matches!(&three[1].kind, T::Name(word) if word == "main") && three[2].kind == T::Punct("(")
        })
}

/// The name a class, an interface, an enum or a record is declared by.
fn declared_type(toks: &[Tok]) -> Option<String> {
    let at = toks.iter().position(|tok| matches!(&tok.kind, T::Name(word) if matches!(word.as_str(), "class" | "interface" | "enum" | "record")))?;
    match &toks.get(at + 1)?.kind {
        T::Name(name) => Some(name.clone()),
        _ => None,
    }
}

/// The name of a method whose piece could not be read: the name in
/// front of the first `(` of a piece that ends with a body.
fn unread_method(toks: &[Tok]) -> Option<String> {
    if !matches!(toks.last().map(|tok| &tok.kind), Some(T::Punct("}"))) || declared_type(&toks[..toks.len().min(8)]).is_some() {
        return None;
    }
    let open = toks.iter().position(|tok| matches!(tok.kind, T::Punct("(") | T::Punct("=") | T::Punct("{")))?;
    if toks[open].kind != T::Punct("(") {
        return None;
    }
    match &toks.get(open.checked_sub(1)?)?.kind {
        T::Name(name) => Some(name.clone()),
        _ => None,
    }
}

/// The first line of a method whose body could not be read: what it
/// takes and gives, read from its tokens with an empty body.
fn signature(toks: &[Tok]) -> Option<Method> {
    let open = toks.iter().position(|tok| tok.kind == T::Punct("{"))?;
    let mut head: Vec<Tok> = toks[..open].to_vec();
    let mut brace = toks[open].clone();
    head.push(brace.clone());
    brace.kind = T::Punct("}");
    head.push(brace);
    match Parser::new(&head).member() {
        Ok(Item::Method(method)) => Some(method),
        _ => None,
    }
}

fn first_words(toks: &[Tok]) -> String {
    let words: Vec<String> = toks
        .iter()
        .take_while(|tok| !matches!(tok.kind, T::Punct("(") | T::Punct("{") | T::Punct("=") | T::Punct(";")))
        .take(4)
        .map(|tok| match &tok.kind {
            T::Name(name) => name.clone(),
            T::Punct(punct) => punct.to_string(),
            _ => "...".to_string(),
        })
        .collect();
    format!("`{}`", words.join(" ").trim())
}

fn label(item: &Kept<Item>, toks: &[Tok]) -> String {
    match item {
        Ok(Item::Package) => "`package`".to_string(),
        Ok(Item::Import(text)) => format!("`{text}`"),
        Ok(Item::Method(m)) => format!("method `{}`", m.name),
        Ok(Item::Fields(vars)) => format!("`{}`", vars.iter().map(|var| var.name.as_str()).collect::<Vec<_>>().join("`, `")),
        Ok(Item::Class(class)) => format!("class `{}`", class.name),
        Err(_) => {
            if let Some(name) = unread_method(toks) {
                return format!("method `{name}`");
            }
            if let Some(name) = declared_type(toks) {
                let word = toks.iter().find_map(|tok| match &tok.kind {
                    T::Name(word) if matches!(word.as_str(), "class" | "interface" | "enum" | "record") => Some(word.clone()),
                    _ => None,
                });
                return format!("{} `{name}`", word.unwrap_or_else(|| "class".into()));
            }
            first_words(toks)
        }
    }
}

/// The names a piece's tokens mention: a name after a `.` is a member of
/// something else, unless the something is the class that has `main`.
///
/// A class outside the class that has `main` reaches its methods and
/// variables only through its name, so there only those, and the names
/// of types, count.
fn names_of(toks: &[Tok], main_class: &str, member: bool) -> HashSet<String> {
    let mut names = HashSet::new();
    for (at, tok) in toks.iter().enumerate() {
        let T::Name(name) = &tok.kind else { continue };
        let after_dot = at > 0 && toks[at - 1].kind == T::Punct(".");
        let qualified = after_dot && at > 1 && matches!(&toks[at - 2].kind, T::Name(owner) if owner == main_class) && (at < 3 || toks[at - 3].kind != T::Punct("."));
        if after_dot && !qualified {
            continue;
        }
        if !member && !qualified && !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            continue;
        }
        names.insert(name.clone());
    }
    names
}

/// What a constructor does with its values: for each of them, the field
/// it is given to. One that does more is not one Zeno writes.
fn given_fields(class: &Class) -> Result<Vec<String>, Keep> {
    let Some((params, body, line)) = &class.ctor else { return Ok(Vec::new()) };
    let why = || Keep { line: *line, why: format!("the constructor of `{}` does more than give its values to fields", class.name) };
    let mut given: Vec<Option<String>> = vec![None; params.len()];
    for stmt in body {
        let S::Expr(Expr { kind: E::Assign("=", target, value), .. }) = &stmt.kind else { return Err(why()) };
        let E::Name(from) = &value.kind else { return Err(why()) };
        let Some(at) = params.iter().position(|param| param.name == *from) else { return Err(why()) };
        let field = match &target.kind {
            E::Field(base, field) if base.kind == E::This => field.clone(),
            E::Name(field) if !params.iter().any(|param| param.name == *field) => field.clone(),
            _ => return Err(why()),
        };
        let Some(var) = class.fields.iter().find(|var| var.name == field) else { return Err(why()) };
        if var.ty != params[at].ty || given[at].is_some() || given.iter().flatten().any(|other| *other == field) {
            return Err(why());
        }
        given[at] = Some(field);
    }
    given.into_iter().map(|field| field.ok_or_else(why)).collect()
}

/// Whether a value is written out: a constant the block is given too.
fn written_out(e: &Expr) -> bool {
    match &e.kind {
        E::Int { .. } | E::Char(_) | E::Str(..) | E::Bool(_) => true,
        E::Float { single, .. } => !single,
        E::Unary("-", inner) => matches!(inner.kind, E::Int { .. } | E::Float { single: false, .. }),
        _ => false,
    }
}

/// A variable's type, with the kind of map it is given.
fn global_ty(var: &Var) -> JTy {
    match &var.init {
        Some(Expr { kind: E::New(ty, _), .. }) => with_kind(var.ty.clone(), ty),
        _ => var.ty.clone(),
    }
}

fn is_constant(var: &Var) -> bool {
    var.constant && !var.boxed && matches!(var.ty, JTy::Int | JTy::Long | JTy::Double | JTy::Bool | JTy::Char | JTy::Str) && var.init.as_ref().is_some_and(written_out)
}

/// Whether a method writes part of a line: a `print`, or a `printf` whose
/// text does not end its line.
fn writes_parts(m: &Method) -> bool {
    let mut parts = false;
    for stmt in &m.body {
        each_expr(stmt, &mut |e| {
            let E::Call(Some(target), name, args) = &e.kind else { return };
            let E::Field(base, stream) = &target.kind else { return };
            if !matches!(&base.kind, E::Name(system) if system == "System") || stream != "out" {
                return;
            }
            match name.as_str() {
                "print" => parts = true,
                "printf" | "format" => {
                    if !matches!(args.first().map(|arg| &arg.kind), Some(E::Str(text, _)) if text.ends_with('\n') || text.ends_with("%n")) {
                        parts = true;
                    }
                }
                _ => {}
            }
        });
    }
    parts
}

fn item_writes_parts(item: &Kept<Item>) -> bool {
    match item {
        Ok(Item::Method(m)) => writes_parts(m),
        Ok(Item::Class(class)) => class.methods.iter().any(writes_parts),
        _ => false,
    }
}

/// Whether a line of Java names the class, `Main.`, outside its texts and
/// comments.
fn names_class(line: &str, class: &str) -> bool {
    unqualified(line, class) != line
}

/// Take `Main.` off a line of Java, outside its texts and comments.
fn unqualified(line: &str, class: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let prefix: Vec<char> = format!("{class}.").chars().collect();
    let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' && at + 1 < chars.len() {
                out.push(chars[at + 1]);
                at += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            at += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            out.push(c);
            at += 1;
            continue;
        }
        if c == '/' && chars.get(at + 1) == Some(&'/') {
            out.extend(&chars[at..]);
            break;
        }
        if chars[at..].starts_with(&prefix) && (at == 0 || !ident(chars[at - 1])) && chars.get(at + prefix.len()).is_some_and(|next| ident(*next)) {
            at += prefix.len();
            continue;
        }
        out.push(c);
        at += 1;
    }
    out
}

/// Keep what a kept piece needs on its side: the methods it calls, the
/// variables it uses, the classes it names.
fn spread(units: &mut [Unit], world: &World) {
    let mut owners: HashMap<String, usize> = HashMap::new();
    for (at, unit) in units.iter().enumerate() {
        for name in &unit.own {
            owners.entry(name.clone()).or_insert(at);
        }
    }
    loop {
        let mut more: Vec<(usize, String)> = Vec::new();
        for (at, unit) in units.iter().enumerate() {
            if unit.kept.is_none() {
                continue;
            }
            for name in &unit.names {
                if unit.own.contains(name) {
                    continue;
                }
                let Some(&owner) = owners.get(name) else { continue };
                if owner == at || units[owner].kept.is_some() || more.iter().any(|(found, _)| *found == owner) {
                    continue;
                }
                let why = if world.functions.contains_key(name) {
                    format!("{}, which is kept as Java, calls it, and Java can call only Java", unit.label)
                } else if let Some(global) = world.globals.get(name) {
                    if global.constant {
                        continue;
                    }
                    format!("{}, which is kept as Java, uses it, and a variable lives on one side", unit.label)
                } else if world.classes.contains_key(name) {
                    format!("{}, which is kept as Java, uses the class, and Java's objects stay in Java", unit.label)
                } else {
                    continue;
                };
                more.push((owner, why));
            }
        }
        if more.is_empty() {
            return;
        }
        for (at, why) in more {
            let line = units[at].piece.line;
            units[at].kept = Some((line, why));
        }
    }
}

fn write_unit(world: &World, unit: &Unit, comments: Vec<Comment>) -> Kept<Written> {
    let item = unit.item.as_ref().map_err(|keep| keep.clone())?;
    let mut w = W::new(world, comments);
    match item {
        Item::Package | Item::Import(_) => {}
        Item::Fields(vars) => {
            for var in vars {
                let var = Var {
                    constant: var.constant && matches!(var.ty, JTy::Int | JTy::Long | JTy::Double | JTy::Bool | JTy::Char | JTy::Str),
                    ty: global_ty(var),
                    ..var.clone()
                };
                w.global(&var)?;
            }
        }
        Item::Method(m) => {
            let main = unit.member && m.name == "main";
            w.method_decl(m, None, main)?;
        }
        Item::Class(class) => {
            let info = &world.classes[&class.name];
            w.class(info)?;
        }
    }
    w.rest_of_comments();
    Ok(Written { lines: w.out, helpers: w.helpers, notes: w.notes, imports: w.imports })
}

/// How many blank lines follow line `after` (counted from 1).
fn blank_run(lines: &[&str], after: usize) -> usize {
    lines.iter().skip(after).take_while(|line| line.trim().is_empty()).count()
}

/// Write a file of Java as Zeno.
pub fn convert(source: &str, _file: &str) -> Converted {
    let lexed = match lex(source) {
        Ok(lexed) => lexed,
        Err(keep) => return whole(source, format!("line {}: {}", keep.line, keep.why)),
    };
    let toks = &lexed.toks;
    let source_lines: Vec<&str> = source.lines().collect();
    let top = pieces(toks, 0, toks.len());

    // The class that has `main`.
    let mut main_class: Option<(usize, String, usize, usize)> = None;
    for (at, piece) in top.iter().enumerate() {
        if let Some((name, from, to)) = class_body(toks, piece) {
            if pieces(toks, from, to).iter().any(|member| is_main(&toks[member.from..member.to])) {
                main_class = Some((at, name, from, to));
                break;
            }
        }
    }
    let Some((main_at, main_name, main_from, main_to)) = main_class else {
        return whole(source, "the file has no class with a `static void main`".to_string());
    };
    let head = &toks[top[main_at].from..main_from];
    if head.iter().any(|tok| matches!(&tok.kind, T::Name(word) if matches!(word.as_str(), "extends" | "implements" | "permits")) || tok.kind == T::Punct("<")) {
        return whole(source, format!("the class `{main_name}`, which has `main`, extends a class or implements an interface"));
    }

    let mut units: Vec<Unit> = Vec::new();
    let add = |piece: Piece, item: Kept<Item>, member: bool, units: &mut Vec<Unit>| {
        let piece_toks = &toks[piece.from..piece.to];
        let label = label(&item, piece_toks);
        let own = match &item {
            Ok(Item::Method(m)) => vec![m.name.clone()],
            Ok(Item::Fields(vars)) => vars.iter().map(|var| var.name.clone()).collect(),
            Ok(Item::Class(class)) => vec![class.name.clone()],
            Ok(_) => Vec::new(),
            Err(_) => unread_method(piece_toks).or_else(|| declared_type(piece_toks)).into_iter().collect(),
        };
        let names = names_of(piece_toks, &main_name, member);
        units.push(Unit { lead: piece.line, piece, item, kept: None, label, member, own, names });
    };
    for (at, piece) in top.iter().enumerate() {
        let piece_toks = &toks[piece.from..piece.to];
        if at == main_at {
            for member in pieces(toks, main_from, main_to) {
                let member_toks = &toks[member.from..member.to];
                let (modifiers, first) = modifiers_of(member_toks);
                let is_type = matches!(first, Some(T::Name(word)) if matches!(word.as_str(), "class" | "interface" | "enum" | "record"));
                if !is_type && !modifiers.iter().any(|word| word == "static") {
                    return whole(source, format!("line {}: the class `{main_name}`, which has `main`, has fields or methods of its objects", member.line));
                }
                let item = Parser::new(member_toks).member();
                add(member, item, true, &mut units);
            }
            continue;
        }
        if let Some(found) = top_item(piece_toks) {
            add(piece.clone(), found, false, &mut units);
            continue;
        }
        let item = if class_body(toks, piece).is_some() {
            Parser::new(piece_toks).class().map(Item::Class)
        } else {
            keep(piece.line, "a declaration the converter does not read")
        };
        add(piece.clone(), item, false, &mut units);
    }

    // Comments: those right above a piece go with it; the rest where
    // they are.
    let mut previous_end = 0;
    for unit in units.iter_mut() {
        let above: Vec<&Comment> = lexed.comments.iter().filter(|comment| comment.alone && comment.line > previous_end && comment.line < unit.piece.line).collect();
        if let Some(first) = above.first() {
            unit.lead = first.line;
        }
        previous_end = unit.piece.end_line;
    }
    // The comment at the top of the file, before anything, stays there.
    let header_end = match lexed.comments.first() {
        Some(comment) if source_lines[..comment.line.saturating_sub(1)].iter().all(|line| line.trim().is_empty()) => {
            let first_code = toks.first().map(|tok| tok.line).unwrap_or(usize::MAX);
            let mut end = 0;
            for comment in &lexed.comments {
                if comment.line < first_code && comment.line == end + 1 + blank_run(&source_lines, end) {
                    end = comment.line + comment.lines.len() - 1;
                } else {
                    break;
                }
            }
            end
        }
        _ => 0,
    };
    for unit in units.iter_mut() {
        if unit.lead <= header_end {
            unit.lead = unit.piece.line;
        }
    }

    let mut world = World { main_class: main_name.clone(), ..World::default() };
    let file_names: HashSet<String> = toks.iter().filter_map(|tok| if let T::Name(name) = &tok.kind { Some(name.clone()) } else { None }).collect();
    world.block = ["java_part", "kept", "kept_java"].into_iter().find(|name| !file_names.contains(*name)).unwrap_or("java_kept").to_string();
    for name in &file_names {
        if ZENO_NAMES.contains(&name.as_str()) {
            let mut renamed = format!("{name}_");
            while file_names.contains(&renamed) {
                renamed.push('_');
            }
            world.renamed.insert(name.clone(), renamed);
        }
    }
    world.used = file_names.clone();
    world.used.extend(ZENO_NAMES.iter().map(|name| name.to_string()));
    world.used.insert(world.block.clone());
    for (at, unit) in units.iter_mut().enumerate() {
        match &unit.item {
            Ok(Item::Method(m)) => {
                world.functions.entry(m.name.clone()).or_insert(FnInfo { unit: at, params: m.params.clone(), ret: m.ret.clone(), read: true });
            }
            Ok(Item::Fields(vars)) => {
                for var in vars {
                    world.globals.insert(var.name.clone(), GlobalInfo { unit: at, ty: global_ty(var), constant: is_constant(var), boxed: var.boxed });
                }
            }
            Ok(Item::Class(class)) => match given_fields(class) {
                Ok(given) => {
                    world.classes.insert(class.name.clone(), ClassInfo { unit: at, class: class.clone(), given });
                }
                Err(keep) => {
                    world.kept_types.insert(class.name.clone());
                    unit.kept = Some((keep.line, keep.why));
                }
            },
            Ok(_) => {}
            Err(keep) => {
                let piece_toks = &toks[unit.piece.from..unit.piece.to];
                if let Some(name) = unread_method(piece_toks) {
                    let found = signature(piece_toks).filter(|method| method.name == name);
                    let read = found.is_some();
                    let (params, ret) = found.map(|method| (method.params, method.ret)).unwrap_or((Vec::new(), JTy::Void));
                    world.functions.entry(name).or_insert(FnInfo { unit: at, params, ret, read });
                } else if let Some(name) = declared_type(piece_toks) {
                    world.kept_types.insert(name);
                }
                unit.kept = Some((keep.line, keep.why.clone()));
            }
        }
    }
    // Two methods of one name: Java tells them apart by what they take,
    // and Zeno does not.
    let mut counts: HashMap<String, usize> = HashMap::new();
    for unit in &units {
        if unit.member && (matches!(unit.item, Ok(Item::Method(_))) || unread_method(&toks[unit.piece.from..unit.piece.to]).is_some()) {
            for name in &unit.own {
                *counts.entry(name.clone()).or_default() += 1;
            }
        }
    }
    for unit in units.iter_mut() {
        if unit.member && unit.own.iter().any(|name| counts.get(name).is_some_and(|count| *count > 1)) && unit.kept.is_none() {
            let name = unit.own[0].clone();
            unit.kept = Some((unit.piece.line, format!("there is more than one method `{name}`, which Java tells apart by what they take, and Zeno does not")));
        }
    }

    loop {
        spread(&mut units, &world);
        world.kept = units.iter().enumerate().filter(|(_, unit)| unit.kept.is_some()).map(|(at, _)| at).collect();
        // Lines in parts wait in Zeno until they end, so Java that is
        // kept must not write between.
        let zeno_parts: Vec<usize> = units.iter().enumerate().filter(|(_, unit)| unit.kept.is_none() && item_writes_parts(&unit.item)).map(|(at, _)| at).collect();
        let java_writes = units.iter().any(|unit| {
            unit.kept.is_some()
                && toks[unit.piece.from..unit.piece.to]
                    .windows(3)
                    .any(|three| matches!(&three[0].kind, T::Name(word) if word == "System") && three[1].kind == T::Punct(".") && matches!(&three[2].kind, T::Name(word) if word == "out"))
        });
        if !zeno_parts.is_empty() && java_writes {
            for at in zeno_parts {
                let line = units[at].piece.line;
                units[at].kept = Some((line, "it writes parts of lines, which wait in Zeno until the line ends, and Java that is kept writes too: the two would not stay in order".into()));
            }
            continue;
        }
        world.buffered = !zeno_parts.is_empty();

        let mut written: Vec<Option<Written>> = Vec::new();
        let mut failed: Vec<(usize, Keep)> = Vec::new();
        for (at, unit) in units.iter().enumerate() {
            if unit.kept.is_some() {
                written.push(None);
                continue;
            }
            let inside: Vec<Comment> = lexed.comments.iter().filter(|comment| comment.line >= unit.piece.line && comment.line <= unit.piece.end_line).cloned().collect();
            match write_unit(&world, unit, inside) {
                Ok(done) => written.push(Some(done)),
                Err(keep) => {
                    failed.push((at, keep));
                    written.push(None);
                }
            }
        }
        if !failed.is_empty() {
            for (at, keep) in failed {
                units[at].kept = Some((keep.line, keep.why));
            }
            continue;
        }
        let (text, owners, notes) = assemble(&units, &written, &world, &lexed, &source_lines, header_end);
        let joined = crate::convert::margins(&format!("{}\n", text.join("\n")));
        let found = mistakes(&joined);
        if !found.is_empty() {
            let mut failed: Vec<(usize, String)> = Vec::new();
            for (line, message) in &found {
                if let Some(Some(at)) = owners.get(line.saturating_sub(1)) {
                    if units[*at].kept.is_none() && !failed.iter().any(|(other, _)| other == at) {
                        failed.push((*at, format!("Zeno's checker does not take what the converter wrote for it: {message}")));
                    }
                }
            }
            if failed.is_empty() {
                let (line, message) = &found[0];
                return whole(source, format!("what the converter wrote was not sound Zeno (line {line} of it: {message})"));
            }
            for (at, why) in failed {
                let line = units[at].piece.line;
                units[at].kept = Some((line, why));
            }
            continue;
        }
        let zeno = crate::format::format(&joined).unwrap_or(joined);
        let mut noted = notes;
        noted.sort_by_key(|(note, line)| (*line, *note));
        noted.dedup();
        let kept = units
            .iter()
            .filter_map(|unit| unit.kept.as_ref().map(|(at, why)| KeptPiece { line: unit.piece.line, what: unit.label.clone(), at: *at, why: why.clone() }))
            .collect();
        let report = Report { pieces: units.len(), noted, kept, whole: None, warnings: Vec::new(), language: "Java" };
        return Converted { zeno: crate::convert::with_raises(&zeno), report };
    }
}

type Assembled = (Vec<String>, Vec<Option<usize>>, Vec<(Note, usize)>);

fn assemble(units: &[Unit], written: &[Option<Written>], world: &World, lexed: &Lexed, source_lines: &[&str], header_end: usize) -> Assembled {
    let mut text: Vec<String> = Vec::new();
    let mut owners: Vec<Option<usize>> = Vec::new();
    // A text over several lines (119) is one entry of several lines: its
    // owner stands for each, so that a line of the joined file finds its own.
    let push = |text: &mut Vec<String>, owners: &mut Vec<Option<usize>>, line: String, owner: Option<usize>| {
        owners.extend(std::iter::repeat_n(owner, line.matches('\n').count() + 1));
        text.push(line);
    };
    let mut helpers: BTreeSet<Helper> = BTreeSet::new();
    let mut imports: BTreeSet<&'static str> = BTreeSet::new();
    let mut notes: Vec<(Note, usize)> = Vec::new();
    for done in written.iter().flatten() {
        helpers.extend(done.helpers.iter().copied());
        imports.extend(done.imports.iter().copied());
        notes.extend(done.notes.iter().copied());
    }
    // `main`, called at the end as Java calls it.
    let main = units.iter().position(|unit| unit.member && unit.own.first().is_some_and(|name| name == "main") && unit.piece.from < unit.piece.to);
    let main_kept = main.is_some_and(|at| units[at].kept.is_some());
    let main_args = match main.map(|at| &units[at].item) {
        Some(Ok(Item::Method(m))) => m.params.first().is_some_and(|param| mentions_name(&m.body, &param.name)),
        _ => true,
    };
    if main.is_some() && (main_kept || main_args) {
        imports.insert("program");
    }
    if world.buffered {
        helpers.insert(Helper::Text);
        if let Some(at) = main {
            notes.push((Note::JavaLastLine, units[at].piece.line));
        }
    }
    let block_needed = units.iter().any(|unit| unit.kept.is_some() && !matches!(unit.item, Ok(Item::Import(_)) | Ok(Item::Package)));
    if block_needed {
        imports.insert("java");
    }

    let header: Vec<&Comment> = lexed.comments.iter().filter(|comment| comment.line <= header_end).collect();
    for comment in &header {
        for line in &comment.lines {
            push(&mut text, &mut owners, format!("#{line}"), None);
        }
    }
    if !header.is_empty() {
        push(&mut text, &mut owners, String::new(), None);
    }
    if written.iter().flatten().any(|done| done.lines.iter().any(|line| line.contains("sets.Set["))) {
        imports.insert("sets");
    }
    for name in ["java", "math", "program", "sets"] {
        if imports.contains(name) {
            push(&mut text, &mut owners, format!("import {name}"), None);
        }
    }
    if !imports.is_empty() {
        push(&mut text, &mut owners, String::new(), None);
    }

    if block_needed {
        push(&mut text, &mut owners, format!("let {} = inline java {{", world.block), None);
        let mut done_lines: HashSet<usize> = HashSet::new();
        let mut any = false;
        let mut names_main = false;
        // Where each line starts in the file, in characters, as a token's
        // `start` counts them.
        let mut line_starts = Vec::with_capacity(source_lines.len());
        let mut at = 0;
        for line in source_lines {
            line_starts.push(at);
            at += line.chars().count() + 1;
        }
        for unit in units {
            let kept = unit.kept.is_some();
            let copy = match &unit.item {
                Ok(Item::Package) => false,
                Ok(Item::Import(_)) => true,
                Ok(Item::Fields(vars)) => kept || vars.iter().all(is_constant),
                _ => kept,
            };
            if !copy {
                continue;
            }
            let is_body = !matches!(unit.item, Ok(Item::Import(_)) | Ok(Item::Fields(_)));
            let after_imports = any && !matches!(unit.item, Ok(Item::Import(_))) && text.last().is_some_and(|line| line.trim_start().starts_with("import "));
            if (is_body || after_imports) && any && text.last().is_some_and(|line| !line.is_empty()) {
                push(&mut text, &mut owners, String::new(), None);
            }
            let from = if kept && is_body { unit.lead } else { unit.piece.line };
            let indent: String = source_lines.get(unit.piece.line - 1).map(|line| line.chars().take_while(|c| c.is_whitespace()).collect()).unwrap_or_default();
            let mut first = true;
            for number in from..=unit.piece.end_line.min(source_lines.len()) {
                if !done_lines.insert(number) {
                    continue;
                }
                let mut raw = source_lines[number - 1].to_string();
                // A member that shares a line with the class around it, as
                // in `public class Main { static int half(...) {`, is cut at
                // its own columns, so the class's words stay out of the
                // block (audit convert-new-2).
                if unit.member {
                    let column = |at: usize| at.saturating_sub(line_starts[number - 1]);
                    if number == unit.piece.end_line {
                        if let Some(tok) = lexed.toks.get(unit.piece.to.wrapping_sub(1)) {
                            let end = column(tok.end);
                            let rest: String = raw.chars().skip(end).collect();
                            if !rest.trim().is_empty() {
                                raw = raw.chars().take(end).collect();
                            }
                        }
                    }
                    if number == unit.piece.line {
                        if let Some(tok) = lexed.toks.get(unit.piece.from) {
                            let start = column(tok.start);
                            let before: String = raw.chars().take(start).collect();
                            if !before.trim().is_empty() {
                                raw = format!("{indent}{}", raw.chars().skip(start).collect::<String>());
                            }
                        }
                    }
                }
                let raw = raw.as_str();
                let mut line = raw.strip_prefix(indent.as_str()).unwrap_or(raw.trim_start()).to_string();
                if unit.member && first && number >= unit.piece.line {
                    // A member Zeno calls cannot be the block's own.
                    let cut = line.find(['(', '=', '{']).unwrap_or(line.len());
                    if let Some(at) = line[..cut].find("private ") {
                        line.replace_range(at..at + 8, "");
                    }
                    first = false;
                }
                // `Main.x` names the block's class, through a class of that
                // name inside the block (below): taking `Main.` off would
                // make `Main.name = name` give the parameter its own value
                // (156.23).
                if names_class(&line, &world.main_class) {
                    names_main = true;
                }
                push(&mut text, &mut owners, if line.trim().is_empty() { String::new() } else { format!("    {line}") }, None);
            }
            any = true;
            if is_body && text.last().is_some_and(|line| !line.is_empty()) {
                push(&mut text, &mut owners, String::new(), None);
            }
        }
        while text.last().is_some_and(|line| line.is_empty()) {
            text.pop();
            owners.pop();
        }
        if names_main {
            push(&mut text, &mut owners, String::new(), None);
            push(&mut text, &mut owners, format!("    // convert: `{}.x` is the block's own `x`.", world.main_class), None);
            push(&mut text, &mut owners, format!("    static class {} extends ZenoInlineSelf {{}}", world.main_class), None);
        }
        push(&mut text, &mut owners, "}".to_string(), None);
        push(&mut text, &mut owners, String::new(), None);
    }

    for helper in &helpers {
        for line in helper.lines() {
            push(&mut text, &mut owners, line.to_string(), None);
        }
        push(&mut text, &mut owners, String::new(), None);
    }

    // The program's variables first, as Java has them before anything
    // runs; then the rest in the order of the file.
    let mut order: Vec<usize> = (0..units.len()).filter(|at| matches!(units[*at].item, Ok(Item::Fields(_)))).collect();
    order.extend((0..units.len()).filter(|at| !matches!(units[*at].item, Ok(Item::Fields(_)))));
    let mut previous_blank = true;
    for at in order {
        let unit = &units[at];
        let mut lines: Vec<String> = Vec::new();
        if unit.kept.is_none() {
            for comment in lexed.comments.iter().filter(|comment| comment.line >= unit.lead && comment.line < unit.piece.line && comment.line > header_end) {
                for line in &comment.lines {
                    lines.push(format!("#{line}"));
                }
            }
        }
        if unit.kept.is_some() {
            match &unit.item {
                Ok(Item::Import(_)) | Ok(Item::Package) => {}
                Ok(Item::Fields(vars)) => lines.push(format!("# {} kept as Java, in the block above.", unit.label.clone() + if vars.len() == 1 { " is" } else { " are" })),
                _ => {
                    let label = &unit.label;
                    let mut said = label.clone();
                    if let Some(first) = said.get(..1) {
                        said = first.to_uppercase() + &said[1..];
                    }
                    lines.push(format!("# {said} is kept as Java, in the block above."));
                }
            }
        }
        if let Some(Some(done)) = written.get(at) {
            lines.extend(done.lines.iter().cloned());
        }
        if lines.is_empty() {
            continue;
        }
        let is_block = matches!(unit.item, Ok(Item::Method(_)) | Ok(Item::Class(_))) && unit.kept.is_none();
        let gap = unit.lead >= 2 && source_lines.get(unit.lead - 2).is_some_and(|line| line.trim().is_empty());
        if (is_block || unit.lead < unit.piece.line || gap) && !previous_blank {
            push(&mut text, &mut owners, String::new(), None);
        }
        for line in lines {
            push(&mut text, &mut owners, line, Some(at));
        }
        previous_blank = false;
        if is_block {
            push(&mut text, &mut owners, String::new(), None);
            previous_blank = true;
        }
    }

    if let Some(at) = main {
        if !previous_blank {
            push(&mut text, &mut owners, String::new(), None);
        }
        if main_kept {
            push(&mut text, &mut owners, format!("{}.main(program.arguments())", world.block), Some(at));
        } else {
            let args = if main_args { "program.arguments()" } else { "" };
            push(&mut text, &mut owners, format!("{}({args})", world.zeno_name("main")), Some(at));
            if world.buffered {
                push(&mut text, &mut owners, format!("{NOTE_MARK}{}", Note::JavaLastLine as u8), Some(at));
                push(&mut text, &mut owners, "finish_text()".to_string(), Some(at));
            }
        }
    }
    let last_line = units.iter().map(|unit| unit.piece.end_line).max().unwrap_or(0);
    let tail: Vec<&Comment> = lexed.comments.iter().filter(|comment| comment.line > last_line).collect();
    if !tail.is_empty() {
        push(&mut text, &mut owners, String::new(), None);
        for comment in tail {
            for line in &comment.lines {
                push(&mut text, &mut owners, format!("#{line}"), None);
            }
        }
    }
    while text.last().is_some_and(|line| line.is_empty()) {
        text.pop();
        owners.pop();
    }
    // The first mark of each note becomes its comment; the rest go.
    let mut seen: HashSet<Note> = HashSet::new();
    let mut out_text = Vec::new();
    let mut out_owners = Vec::new();
    for (line, owner) in text.into_iter().zip(owners) {
        let trimmed = line.trim_start();
        let Some(kind) = trimmed.strip_prefix(NOTE_MARK) else {
            out_text.push(line);
            out_owners.push(owner);
            continue;
        };
        let indent = &line[..line.len() - trimmed.len()];
        let Some(note) = Note::ALL.iter().find(|note| (**note as u8).to_string() == kind) else { continue };
        if seen.insert(*note) {
            for comment in note.lines("") {
                out_text.push(format!("{indent}# {comment}"));
                out_owners.push(owner);
            }
        }
    }
    (out_text, out_owners, notes)
}

/// What Zeno's own checker says of what was written: the line and the
/// message of each mistake.
fn mistakes(text: &str) -> Vec<(usize, String)> {
    let loaded = crate::modules::load("converted.zeno", text.to_string(), &|_| None);
    let program = match loaded.program {
        Ok(program) => program,
        Err(errors) => return errors.iter().map(|error| (error.span.line, error.message.clone())).collect(),
    };
    let (_, errors, _) = crate::checker::checked(program, crate::checker::Rules::default());
    errors.iter().map(|error| (error.span.line, error.message.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(source: &str) -> Converted {
        let done = convert(source, "Main.java");
        assert!(done.report.whole.is_none(), "the whole file was kept: {:?}\n{}", done.report.whole, done.zeno);
        assert!(mistakes(&done.zeno).is_empty(), "the converter wrote what Zeno's checker refuses:\n{}", done.zeno);
        done
    }

    fn kept_lines(done: &Converted) -> Vec<usize> {
        done.report.kept.iter().map(|piece| piece.line).collect()
    }

    #[test]
    fn a_program_zeno_has_words_for_is_zeno_through_and_through() {
        let done = converted(
            "public class Main {\n    static int twice(int n) {\n        return n * 2;\n    }\n\n    public static void main(String[] args) {\n        int total = 0;\n        for (int i = 0; i < 4; i++) {\n            total += twice(i);\n        }\n        System.out.println(\"total: \" + total);\n    }\n}\n",
        );
        assert!(done.report.kept.is_empty(), "{:?}", done.report.kept);
        assert!(done.zeno.contains("function twice(n: int) -> int {"), "{}", done.zeno);
        assert!(done.zeno.contains("return i32.wrap(n * 2)"), "{}", done.zeno);
        assert!(done.zeno.contains("for i in range(0, 4) {"), "{}", done.zeno);
        assert!(done.zeno.contains("print(f\"total: {total}\")"), "{}", done.zeno);
        assert!(done.zeno.trim_end().ends_with("main()"), "{}", done.zeno);
    }

    #[test]
    fn what_cannot_be_read_is_kept_and_called() {
        let done = converted(
            "public class Main {\n    static int parse(String s) {\n        try {\n            return Integer.parseInt(s);\n        } catch (NumberFormatException e) {\n            return -1;\n        } finally {\n            System.out.println(s);\n        }\n    }\n    public static void main(String[] args) {\n        System.out.println(parse(\"12\") + 1);\n    }\n}\n",
        );
        assert_eq!(kept_lines(&done), vec![2]);
        assert!(done.zeno.contains("let java_part = inline java {"), "{}", done.zeno);
        assert!(done.zeno.contains("java_part.parse(\"12\") + 1"), "{}", done.zeno);
    }

    #[test]
    fn division_takes_the_quotient_toward_zero() {
        let done = converted("public class Main {\n    static int f(int a, int b) {\n        return a / b + a % b;\n    }\n    public static void main(String[] args) {\n        System.out.println(f(-7, 2));\n    }\n}\n");
        assert!(done.zeno.contains("java_divide(a, b) + java_remainder(a, b)"), "{}", done.zeno);
        assert!(done.zeno.contains("function java_divide"), "{}", done.zeno);
    }

    #[test]
    fn a_class_of_fields_is_a_class() {
        let done = converted(
            "class Point {\n    int x;\n    int y;\n    Point(int x, int y) {\n        this.x = x;\n        this.y = y;\n    }\n    int sum() {\n        return x + y;\n    }\n}\npublic class Main {\n    public static void main(String[] args) {\n        Point p = new Point(1, 2);\n        System.out.println(p.sum());\n    }\n}\n",
        );
        assert!(done.report.kept.is_empty(), "{:?}", done.report.kept);
        assert!(done.zeno.contains("class Point {"), "{}", done.zeno);
        assert!(done.zeno.contains("function sum_(self) -> int {"), "{}", done.zeno);
        assert!(done.zeno.contains("Point(x=1, y=2)"), "{}", done.zeno);
    }

    #[test]
    fn a_comparable_class_is_ordered() {
        let version = |implements: &str, compare_to: &str| {
            format!(
                "import java.util.ArrayList;\nimport java.util.Collections;\nimport java.util.List;\n\nclass V {implements}{{\n    int n;\n    V(int n) {{\n        this.n = n;\n    }}\n    {compare_to}\n}}\npublic class Main {{\n    public static void main(String[] args) {{\n        List<V> vs = new ArrayList<>();\n        vs.add(new V(2));\n        vs.add(new V(1));\n        Collections.sort(vs);\n        System.out.println(vs.get(0).n);\n    }}\n}}\n"
            )
        };
        let done = converted(&version("implements Comparable<V> ", "public int compareTo(V other) {\n        return n - other.n;\n    }"));
        assert!(done.report.kept.is_empty(), "{:?}", done.report.kept);
        assert!(done.zeno.contains("class V is Ordered {"), "{}", done.zeno);
        assert!(done.zeno.contains("    function compare(self, other: V) -> int {"), "{}", done.zeno);
        assert!(done.zeno.contains("sort_objects(vs)"), "{}", done.zeno);
        // What Zeno's `Ordered` does not say keeps the class.
        for (implements, compare_to, why) in [
            ("implements Comparable<Integer> ", "public int compareTo(Integer other) {\n        return 0;\n    }", "implements an interface"),
            ("implements Comparable<V> ", "public boolean compareTo(V other) {\n        return true;\n    }", "does not take a `V` and give an `int`"),
            ("implements Comparable<V> ", "int size() {\n        return 0;\n    }", "with no `compareTo`"),
        ] {
            let done = convert(&version(implements, compare_to), "Main.java");
            assert!(done.report.kept.iter().any(|piece| piece.why.contains(why)), "{why}: {:?}", done.report.kept);
        }
    }

    #[test]
    fn a_kept_method_keeps_what_it_calls_and_the_variables_it_uses() {
        let done = converted(
            "public class Main {\n    static int count = 0;\n    static int bump() {\n        count++;\n        return count;\n    }\n    static int twice() {\n        try { return bump() * 2; } finally { }\n    }\n    public static void main(String[] args) {\n        System.out.println(twice());\n    }\n}\n",
        );
        assert_eq!(kept_lines(&done), vec![2, 3, 7]);
    }

    #[test]
    fn a_line_written_in_parts_waits_for_its_end() {
        let done = converted("public class Main {\n    public static void main(String[] args) {\n        for (int i = 0; i < 3; i++) {\n            System.out.print(i + \" \");\n        }\n        System.out.println();\n    }\n}\n");
        assert!(done.zeno.contains("write_text(f\"{i} \")"), "{}", done.zeno);
        assert!(done.zeno.contains("finish_text()"), "{}", done.zeno);
    }

    #[test]
    fn a_main_class_with_objects_is_kept_whole() {
        let done = convert("public class Main {\n    int x = 1;\n    public static void main(String[] args) {\n        System.out.println(new Main().x);\n    }\n}\n", "Main.java");
        assert!(done.report.whole.is_some());
        assert!(done.zeno.contains("Main.main(args);"), "{}", done.zeno);
        assert!(done.zeno.contains("java_part.convert_main(program.arguments())"), "{}", done.zeno);
    }

    #[test]
    fn a_switch_that_gives_a_value_is_a_match_that_gives_one() {
        let done = converted("public class Main {\n    static int f(int m) {\n        return switch (m) {\n            case 0, 1 -> 5;\n            default -> 0;\n        };\n    }\n    static int g(int m) {\n        return switch (m) {\n            case 1 -> {\n                yield 2;\n            }\n            default -> 0;\n        };\n    }\n    public static void main(String[] args) {\n        System.out.println(f(1) + g(1));\n    }\n}\n");
        assert!(done.zeno.contains("    return match m {\n        case 0, 1 { 5 }\n        case _ { 0 }\n    }\n"), "{}", done.zeno);
        assert_eq!(kept_lines(&done), vec![8]);
    }

    #[test]
    fn a_name_of_the_main_class_is_taken_off_in_the_block() {
        assert_eq!(unqualified("return Main.f(x) + \"Main.g\";", "Main"), "return f(x) + \"Main.g\";");
        assert_eq!(unqualified("NotMain.f()", "Main"), "NotMain.f()");
    }

    #[test]
    fn a_set_of_java_is_written_with_the_module_sets() {
        let done = converted("import java.util.*;\npublic class Main {\n    static int count(Set<Integer> a, List<Integer> xs) {\n        int n = 0;\n        for (int x : xs) {\n            if (a.contains(x)) {\n                n++;\n            }\n        }\n        return n;\n    }\n    public static void main(String[] args) {\n        List<Integer> xs = new ArrayList<>();\n        xs.add(2);\n        Set<Integer> s = new HashSet<>(xs);\n        s.add(5);\n        s.remove(2);\n        System.out.println(s.size() + count(s, xs));\n        LinkedHashSet<String> t = new LinkedHashSet<>();\n        t.add(\"a\");\n        for (String w : t) {\n            System.out.println(w);\n        }\n    }\n}\n");
        assert!(done.zeno.contains("import sets"), "{}", done.zeno);
        assert!(done.zeno.contains("function count(a: sets.Set[int], xs: list[int]) -> int {"), "{}", done.zeno);
        assert!(done.zeno.contains("let s = sets.of(xs)"), "{}", done.zeno);
        assert!(done.zeno.contains("for w in t.items() {"), "{}", done.zeno);
        assert!(kept_lines(&done).is_empty(), "{}", done.zeno);
        // A `HashSet` gone through is kept: its order is its hashes'.
        let done = converted("import java.util.*;\npublic class Main {\n    public static void main(String[] args) {\n        Set<Integer> s = new HashSet<>();\n        s.add(5);\n        for (int x : s) {\n            System.out.println(x);\n        }\n    }\n}\n");
        assert_eq!(kept_lines(&done), vec![3]);
    }

    #[test]
    fn a_map_gone_through_by_its_entries_is_a_for_with_two_names() {
        // Decision 150: `entrySet()` and `values()` of a `LinkedHashMap`.
        let done = converted("import java.util.*;\npublic class Main {\n    public static void main(String[] args) {\n        Map<String, Integer> m = new LinkedHashMap<>();\n        m.put(\"a\", 1);\n        for (Map.Entry<String, Integer> e : m.entrySet()) {\n            System.out.println(e.getKey() + e.getValue());\n        }\n        for (int v : m.values()) {\n            System.out.println(v);\n        }\n    }\n}\n");
        assert!(kept_lines(&done).is_empty(), "{}", done.zeno);
        assert!(done.zeno.contains("for e_key, e_value in m {"), "{}", done.zeno);
        assert!(done.zeno.contains("for v in m.values() {"), "{}", done.zeno);
        // A `HashMap`'s entries are kept: their order is the hashes'.
        let done = converted("import java.util.*;\npublic class Main {\n    public static void main(String[] args) {\n        Map<String, Integer> m = new HashMap<>();\n        m.put(\"a\", 1);\n        for (Map.Entry<String, Integer> e : m.entrySet()) {\n            System.out.println(e.getKey());\n        }\n    }\n}\n");
        assert_eq!(kept_lines(&done), vec![3]);
    }

    #[test]
    fn an_interface_of_the_file_is_an_interface_of_zeno() {
        // Decision 151: the interface, `is` on each class that implements
        // it, and an object where the interface is said.
        let done = converted("import java.util.*;\npublic class Main {\n    public static void main(String[] args) {\n        List<Shape> shapes = new ArrayList<>();\n        shapes.add(new Sq(2.0));\n        Shape one = new Sq(1.0);\n        System.out.println(shapes.get(0).area() + one.area());\n    }\n}\ninterface Shape {\n    double area();\n}\nclass Sq implements Shape {\n    double side;\n    Sq(double side) { this.side = side; }\n    public double area() { return side * side; }\n}\n");
        assert!(kept_lines(&done).is_empty(), "{}", done.zeno);
        assert!(done.zeno.contains("interface Shape {\n    function area(self) -> float\n}"), "{}", done.zeno);
        assert!(done.zeno.contains("class Sq is Shape {"), "{}", done.zeno);
        assert!(done.zeno.contains("let one: Shape = Sq(side=1.0)"), "{}", done.zeno);
        // A class that implements an interface of Java's library is kept.
        let done = converted("public class Main {\n    public static void main(String[] args) {\n        System.out.println(1);\n    }\n}\nclass R implements Runnable {\n    public void run() {}\n}\n");
        assert_eq!(kept_lines(&done), vec![6]);
    }

    #[test]
    fn a_choice_between_two_classes_of_an_interface_says_the_interface() {
        // Decision 152: the variable is written with its interface.
        let done = converted("public class Main {\n    static double area(boolean round) {\n        Shape s = round ? new Ci(1.0) : new Sq(2.0);\n        return s.area();\n    }\n    public static void main(String[] args) {\n        System.out.println(area(true) + area(false));\n    }\n}\ninterface Shape {\n    double area();\n}\nclass Ci implements Shape {\n    double r;\n    Ci(double r) { this.r = r; }\n    public double area() { return 3.0 * r * r; }\n}\nclass Sq implements Shape {\n    double side;\n    Sq(double side) { this.side = side; }\n    public double area() { return side * side; }\n}\n");
        assert!(kept_lines(&done).is_empty(), "{}", done.zeno);
        assert!(done.zeno.contains("let s: Shape = if round { Ci(r=1.0) } else { Sq(side=2.0) }"), "{}", done.zeno);
    }

    #[test]
    fn a_try_of_java_is_a_try_of_zeno() {
        // Decision 153: each kind as Zeno's, `|` as one `except` each.
        let done = converted("public class Main {\n    static long parse(String t) {\n        try {\n            return Long.parseLong(t);\n        } catch (NumberFormatException | ArithmeticException e) {\n            return 0;\n        }\n    }\n    public static void main(String[] args) {\n        System.out.println(parse(\"x\"));\n    }\n}\n");
        assert!(kept_lines(&done).is_empty(), "{}", done.zeno);
        assert!(done.zeno.contains("    try {\n        return java_parse_int(t, 64)\n    } except ValueError {\n        return 0\n    } except ZeroDivisionError {\n        return 0\n    }\n"), "{}", done.zeno);
        // A `catch` that uses the exception caught is kept.
        let done = converted("public class Main {\n    static long parse(String t) {\n        try {\n            return Long.parseLong(t);\n        } catch (NumberFormatException e) {\n            System.out.println(e.getMessage());\n            return 0;\n        }\n    }\n    public static void main(String[] args) {\n        System.out.println(parse(\"x\"));\n    }\n}\n");
        assert!(!kept_lines(&done).is_empty(), "{}", done.zeno);
    }

    #[test]
    fn split_merge_and_a_stream_sum_are_written() {
        // Decision 154.
        let done = converted("import java.util.*;\npublic class Main {\n    public static void main(String[] args) {\n        LinkedHashMap<String, Integer> seen = new LinkedHashMap<>();\n        for (String w : \"a b a\".split(\" \")) {\n            seen.merge(w, 1, Integer::sum);\n        }\n        List<Long> xs = new ArrayList<>();\n        xs.add(2L);\n        System.out.println(seen.get(\"a\") + xs.stream().mapToLong(Long::longValue).sum());\n    }\n}\n");
        assert!(kept_lines(&done).is_empty(), "{}", done.zeno);
        assert!(done.zeno.contains("for w in java_split(\"a b a\", \" \") {"), "{}", done.zeno);
        assert!(done.zeno.contains("seen[w] = i32.wrap(seen.get(w, 0) + 1)"), "{}", done.zeno);
        assert!(done.zeno.contains("sum(xs)"), "{}", done.zeno);
        // `split` by a pattern is kept.
        let done = converted("public class Main {\n    public static void main(String[] args) {\n        System.out.println(\"a  b\".split(\"\\\\s+\").length);\n    }\n}\n");
        assert!(!kept_lines(&done).is_empty(), "{}", done.zeno);
    }
}
