//! `packed class` (decision 72): a class whose `bytes()` and `number()`
//! are promised, field after field with no gaps, in the order the class
//! says (`low first` or `high first`).
//!
//! The checker works out each packed class's layout (`Layout`) from the
//! types of its fields, and refuses what cannot be one, in words of its
//! own. This file then writes what the class is given, as Zeno: a method
//! `bytes()` (and `number()` for 8, 16, 32 or 64 bits), and functions of
//! the file `X..put`, `X..at`, `X.from_bytes` (and `X.from_number`),
//! the last two named as written, since a program may print them.
//! They are written as text, read by the lexer and the parser, and put in
//! the tree in place of the class's stubs, as a task function is made
//! into steps (decision 71.3), so that every engine and target runs them
//! as any other code: no engine, target or runtime learns the word.
//!
//! The text is read with every place moved onto the line of the class,
//! each at a column of its own past any column a line has: a message or
//! a line of a debugger then points at the class, and no two nodes share
//! a place (the checker keeps notes by place).

use crate::ast::{self, Expr, ExprKind, Function, Node, Order, Stmt, StmtKind, Type};
use crate::token::Span;
use std::fmt::Write;
use std::sync::Arc;

/// What one field of a packed class is, as bits.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// A whole number of `bits` bits, of the type named `of`: `u3`, `u16`,
    /// `i8`. `signed` for `i8`, `i16` and `i32`.
    Number { bits: u32, signed: bool, of: String },
    /// A `u64`: 64 bits, worked in u64s.
    Wide,
    /// A `bool`: one bit.
    Bool,
    /// An `f32`: its 32 bits, as `f32.bits` gives them (decision 120.6).
    Single,
    /// A `float`: its 64 bits, as `float.bits` gives them, worked in u64s.
    Double,
    /// A `list[u8, N]`: N bytes, in the order of the list.
    Bytes(usize),
    /// A list of `n` numbers of whole bytes of the type named `of`
    /// (`i8`, `u16`, `i16`, `u32`, `i32`, `u64`, `f32`, `float`): item 0
    /// first, each item's bytes in the class's order (decision 123.2).
    Items { n: usize, of: String },
    /// A case of an enum whose cases stand for numbers, kept as a whole
    /// number of `bits` bits of the type named `of` (`mode: Mode as u2`,
    /// decision 121.1). `name` is the enum as the program writes it.
    Case { bits: u32, signed: bool, of: String, name: String },
    /// Another packed class, by its name, how many bytes it has, and
    /// whether some bytes are no object of it (it holds a case, 121.4).
    /// Its bytes are its own, in its own order.
    Class(String, usize, bool),
}

impl Part {
    pub fn bits(&self) -> u64 {
        match self {
            Part::Number { bits, .. } | Part::Case { bits, .. } => u64::from(*bits),
            Part::Wide | Part::Double => 64,
            Part::Single => 32,
            Part::Bool => 1,
            Part::Bytes(n) | Part::Class(_, n, _) => 8 * *n as u64,
            Part::Items { n, of } => *n as u64 * item_bits(of).unwrap_or(0),
        }
    }

    /// A list or a class inside: a run of whole bytes, not bits.
    fn whole_bytes(&self) -> bool {
        matches!(self, Part::Bytes(_) | Part::Items { .. } | Part::Class(..))
    }
}

/// The bits of an item of a list a packed class holds, other than a
/// byte's (decision 123.1): `None` for a type it does not hold.
pub fn item_bits(of: &str) -> Option<u64> {
    match of {
        "i8" => Some(8),
        "u16" | "i16" => Some(16),
        "u32" | "i32" | "f32" => Some(32),
        "u64" | "float" => Some(64),
        _ => None,
    }
}

/// Byte `i` of an item of `width` bytes, as it lies in the class: the
/// lowest first or the highest first.
fn item_byte(order: Order, width: usize, i: usize) -> usize {
    match order {
        Order::LowFirst => i,
        Order::HighFirst => width - 1 - i,
    }
}

/// A packed class, as the checker found it.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// As the program declares it: `Request`, or `frames.Request` for one
    /// of another file.
    pub name: String,
    pub order: Order,
    pub fields: Vec<(String, Part)>,
}

impl Layout {
    pub fn bits(&self) -> u64 {
        self.fields.iter().map(|(_, part)| part.bits()).sum()
    }

    pub fn size(&self) -> usize {
        (self.bits() / 8) as usize
    }

    /// The type `number()` gives, for a class of 8, 16, 32 or 64 bits.
    pub fn number_type(&self) -> Option<&'static str> {
        match self.bits() {
            8 => Some("u8"),
            16 => Some("u16"),
            32 => Some("u32"),
            64 => Some("u64"),
            _ => None,
        }
    }

    /// Some bytes are no object of the class: a field is a case of an
    /// enum, which a number may stand for no case of, or a class inside
    /// holds one (decision 121.4). Then `X..at` and `from_number` give
    /// `X or none`.
    pub fn fallible(&self) -> bool {
        self.fields.iter().any(|(_, part)| matches!(part, Part::Case { .. } | Part::Class(_, _, true)))
    }

    /// Only numbers and bools: `number()` and `from_number` are worked
    /// out from the fields straight away, with no list made on the way.
    fn scalar(&self) -> bool {
        self.fields.iter().all(|(_, part)| !part.whole_bytes())
    }

    /// Where each field lies in the class seen as one long number: its
    /// lowest bit. `low first`: the first field is the lowest bits.
    /// `high first`: the first field is the highest.
    fn lowest_bits(&self) -> Vec<u64> {
        let total = self.bits();
        let mut before = 0;
        self.fields
            .iter()
            .map(|(_, part)| {
                let low = match self.order {
                    Order::LowFirst => before,
                    Order::HighFirst => total - before - part.bits(),
                };
                before += part.bits();
                low
            })
            .collect()
    }

    /// The bits of the long number that byte `k` of `bytes()` holds: its
    /// lowest. The bytes go out lowest first, or highest first.
    fn byte_low(&self, k: usize) -> u64 {
        match self.order {
            Order::LowFirst => 8 * k as u64,
            Order::HighFirst => self.bits() - 8 * (k as u64 + 1),
        }
    }

    /// The first byte of a list or a class inside: in both orders, the
    /// bits of the fields before it, over eight.
    fn first_byte(&self, index: usize) -> usize {
        (self.fields[..index].iter().map(|(_, part)| part.bits()).sum::<u64>() / 8) as usize
    }
}

/// The names the made code is written with, and what each stands for in
/// the tree: a name written with `..`, or one of another file
/// (`frames.Request`), cannot be written in text.
struct Names {
    pairs: Vec<(String, String)>,
}

impl Names {
    fn of(&mut self, real: &str) -> String {
        if let Some((written, _)) = self.pairs.iter().find(|(_, to)| to == real) {
            return written.clone();
        }
        let written = format!("zeno_made_{}", self.pairs.len());
        self.pairs.push((written.clone(), real.to_string()));
        written
    }
}

fn mask(bits: u64) -> String {
    format!("0x{:x}", if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 })
}

/// The value of field `name` of `x` as an int, ready for shifts: a bool
/// is 0 or 1 (made first, in `f_name`), a number is itself. A signed
/// number is cut to its bits by the masks below.
fn as_int(name: &str, part: &Part) -> String {
    match part {
        Part::Bool => format!("f_{name}"),
        _ => bits_of(&format!("x.{name}"), part),
    }
}

/// A field's value as bits: an `f32` or a `float` through `bits`, which
/// makes them a `u32` and a `u64` (decision 120.6); any other as it is.
fn bits_of(value: &str, part: &Part) -> String {
    match part {
        Part::Single => format!("f32.bits({value})"),
        Part::Double => format!("float.bits({value})"),
        // A case as its number, which fits the field's bits (121.5).
        Part::Case { .. } => format!("int({value})"),
        _ => value.to_string(),
    }
}

/// `x >> s & m << t`, with the parts that do nothing left out.
fn piece(value: &str, shift_down: u64, bits: u64, shift_up: u64, masked: bool) -> String {
    let mut out = value.to_string();
    if shift_down > 0 {
        out = format!("{out} >> {shift_down}");
    }
    if masked {
        out = format!("({out} & {})", mask(bits));
    } else if shift_down > 0 && shift_up > 0 {
        out = format!("({out})");
    }
    if shift_up > 0 {
        out = format!("{out} << {shift_up}");
    }
    out
}

/// The made code for one packed class: the methods its class gets, and
/// the functions of the file put after it.
pub struct Made {
    pub methods: Vec<Arc<Function>>,
    pub functions: Vec<Stmt>,
}

/// Which of the readers and writers at a position (85.3) a program calls:
/// each is made only where one is.
#[derive(Clone, Copy, Default)]
pub struct At {
    /// `X.from_bytes(bytes, at = n)`.
    pub reads: bool,
    /// `x.set_bytes(bytes, at = n)`.
    pub sets: bool,
}

/// What is written for `layout`, and the layouts of the classes inside
/// it by name (for their sizes). `span` is where the class is written.
pub fn made(layout: &Layout, span: Span, set_bytes: bool, wanted: At) -> Made {
    let mut names = Names { pairs: Vec::new() };
    let class = names.of(&layout.name);
    let put = names.of(&format!("{}..put", layout.name));
    let at = names.of(&format!("{}..at", layout.name));
    let from_bytes = names.of(&format!("{}.from_bytes", layout.name));
    let from_number = names.of(&format!("{}.from_number", layout.name));
    let size = layout.size();
    let lows = layout.lowest_bits();
    let mut text = String::new();

    // ---- put: every byte of the class into `out`, from `at` on.
    let _ = writeln!(text, "function {put}(x: {class}, out: list[u8], at: int) {{");
    text.push_str(
        "    # Each field is in range by its type: a u3 holds 0 to 7, a bool is\n\
         \x20   # made 0 or 1, and a signed number is cut to its bits by its mask.\n\
         \x20   # Each piece below is a run of those bits shifted into place in\n\
         \x20   # its byte, the pieces of a byte do not overlap, and together they\n\
         \x20   # fill eight bits. So each byte is below 256, and `u8.wrap` cuts\n\
         \x20   # nothing: it only says that the int is a byte (decision 72).\n",
    );
    for (name, part) in &layout.fields {
        if *part == Part::Bool {
            let _ = writeln!(text, "    var f_{name} = 0\n    if x.{name} {{\n        f_{name} = 1\n    }}");
        }
    }
    let mut k = 0;
    while k < size {
        // A list or a class inside takes its bytes whole.
        if let Some(index) = layout.fields.iter().enumerate().position(|(index, (_, part))| part.whole_bytes() && layout.first_byte(index) == k) {
            let (name, part) = &layout.fields[index];
            match part {
                Part::Bytes(n) if *n <= 8 => {
                    for j in 0..*n {
                        let _ = writeln!(text, "    out[at + {}] = x.{name}[{j}]", k + j);
                    }
                }
                Part::Bytes(n) => {
                    let _ = writeln!(text, "    for j in range({n}) {{\n        out[at + {k} + j] = x.{name}[j]\n    }}");
                }
                // Each item's bytes, as a field of its size would be
                // (decision 123.2): an int, or a u64, cut into bytes.
                Part::Items { n, of } => {
                    let width = (part.bits() / 8) as usize / n.max(&1);
                    let (value, wide) = match of.as_str() {
                        "u64" => (format!("x.{name}[j]"), true),
                        "float" => (format!("float.bits(x.{name}[j])"), true),
                        "f32" => (format!("int(f32.bits(x.{name}[j]))"), false),
                        _ => (format!("int(x.{name}[j])"), false),
                    };
                    let _ = writeln!(text, "    for j in range({n}) {{\n        let v = {value}");
                    for i in 0..width {
                        let byte = piece("v", 8 * i as u64, 8, 0, true);
                        let byte = match wide {
                            true => format!("int({})", byte.trim_start_matches('(').trim_end_matches(')')),
                            false => byte,
                        };
                        let place = item_byte(layout.order, width, i);
                        let _ = writeln!(text, "        out[at + {k} + {width} * j + {place}] = u8.wrap({byte})");
                    }
                    text.push_str("    }\n");
                }
                Part::Class(inner, _, _) => {
                    let inner_put = names.of(&format!("{inner}..put"));
                    let _ = writeln!(text, "    {inner_put}(x.{name}, out, at + {k})");
                }
                _ => {}
            }
            k += (part.bits() / 8) as usize;
            continue;
        }
        let low = layout.byte_low(k);
        let mut pieces = Vec::new();
        for (index, (name, part)) in layout.fields.iter().enumerate() {
            let (field_low, bits) = (lows[index], part.bits());
            let (from, to) = (field_low.max(low), (field_low + bits).min(low + 8));
            if from >= to || part.whole_bytes() {
                continue;
            }
            let (down, up, run) = (from - field_low, from - low, to - from);
            let value = as_int(name, part);
            pieces.push(match part {
                // A u64 is worked in u64s, and its run of at most eight
                // bits made an int (decision 72.1: it cannot fail).
                Part::Wide | Part::Double => {
                    let cut = piece(&value, down, run, 0, true);
                    let cut = cut.trim_start_matches('(').trim_end_matches(')').to_string();
                    let int = format!("int({cut})");
                    if up > 0 { format!("{int} << {up}") } else { int }
                }
                Part::Number { signed, .. } | Part::Case { signed, .. } => piece(&value, down, run, up, *signed || down + run < bits),
                _ => piece(&value, down, run, up, down + run < bits),
            });
        }
        let _ = writeln!(text, "    out[at + {k}] = u8.wrap({})", pieces.join(" | "));
        k += 1;
    }
    text.push_str("}\n");

    // ---- at: the object whose bytes begin at `at` in `b`. The caller
    // knows there are enough.
    // With a case among the fields it gives `none` for a number that
    // stands for no case (decision 121.4).
    let fallible = layout.fallible();
    let maybe = if fallible { " or none" } else { "" };
    let _ = writeln!(text, "function {at}(b: read_only[u8], at: int) -> {class}{maybe} {{");
    let mut made_fields = Vec::new();
    for (index, (name, part)) in layout.fields.iter().enumerate() {
        let local = format!("v{index}");
        match part {
            Part::Bytes(n) => {
                let k = layout.first_byte(index);
                if *n <= 8 {
                    let items: Vec<String> = (0..*n).map(|j| format!("b[at + {}]", k + j)).collect();
                    let _ = writeln!(text, "    let {local}: list[u8, {n}] = [{}]", items.join(", "));
                } else {
                    let _ = writeln!(
                        text,
                        "    var {local}: list[u8, {n}] = [0] * {n}\n    for j in range({n}) {{\n        {local}[j] = b[at + {k} + j]\n    }}"
                    );
                }
            }
            Part::Items { n, of } => {
                let k = layout.first_byte(index);
                let width = (part.bits() / 8) as usize / n.max(&1);
                let zero = match of.as_str() {
                    "f32" => "f32(0.0)",
                    "float" => "0.0",
                    "u64" => "u64(0)",
                    _ => "0",
                };
                let wide = matches!(of.as_str(), "u64" | "float");
                let mut pieces = Vec::new();
                for i in 0..width {
                    let byte = format!("b[at + {k} + {width} * j + {}]", item_byte(layout.order, width, i));
                    let up = 8 * i as u64;
                    pieces.push(match (wide, up) {
                        (true, 0) => format!("u64.wrap({byte})"),
                        (true, _) => format!("u64.wrap({byte}) << {up}"),
                        (false, 0) => byte,
                        (false, _) => format!("{byte} << {up}"),
                    });
                }
                let joined = pieces.join(" | ");
                let value = match of.as_str() {
                    "u64" => joined,
                    "float" => format!("float.from_bits({joined})"),
                    "f32" => format!("f32.from_bits(u32.wrap({joined}))"),
                    _ => format!("{of}.wrap({joined})"),
                };
                let _ = writeln!(
                    text,
                    "    var {local}: list[{of}, {n}] = [{zero}] * {n}\n    for j in range({n}) {{\n        {local}[j] = {value}\n    }}"
                );
            }
            Part::Class(inner, _, inner_fallible) => {
                let inner_at = names.of(&format!("{inner}..at"));
                let _ = writeln!(text, "    let {local} = {inner_at}(b, at + {})", layout.first_byte(index));
                if *inner_fallible {
                    let _ = writeln!(text, "    if {local} is none {{\n        return none\n    }}");
                }
            }
            _ => {
                let (field_low, bits) = (lows[index], part.bits());
                let mut pieces = Vec::new();
                for k in 0..size {
                    let low = layout.byte_low(k);
                    let (from, to) = (field_low.max(low), (field_low + bits).min(low + 8));
                    if from >= to {
                        continue;
                    }
                    let (down, up, run) = (from - low, from - field_low, to - from);
                    let byte = format!("b[at + {k}]");
                    pieces.push(match part {
                        Part::Wide | Part::Double => {
                            let cut = piece(&byte, down, run, 0, down + run < 8);
                            let wide = format!("u64.wrap({cut})");
                            if up > 0 { format!("{wide} << {up}") } else { wide }
                        }
                        _ => piece(&byte, down, run, up, down + run < 8),
                    });
                }
                let joined = pieces.join(" | ");
                let value = match part {
                    Part::Bool => format!("{joined} != 0"),
                    Part::Wide => joined,
                    Part::Double => format!("float.from_bits({joined})"),
                    Part::Single => format!("f32.from_bits(u32.wrap({joined}))"),
                    Part::Number { of, .. } => format!("{of}.wrap({joined})"),
                    Part::Case { of, name, .. } => format!("{}({of}.wrap({joined}))", names.of(name)),
                    _ => unreachable!("lists and classes are above"),
                };
                let _ = writeln!(text, "    let {local} = {value}");
                if matches!(part, Part::Case { .. }) {
                    let _ = writeln!(text, "    if {local} is none {{\n        return none\n    }}");
                }
            }
        }
        made_fields.push(format!("{name} = {local}"));
    }
    let _ = writeln!(text, "    return {class}({})\n}}", made_fields.join(", "));

    // ---- from_bytes: an object, or none for a list of another length.
    let _ = writeln!(
        text,
        "function {from_bytes}(bytes: read_only[u8]) -> {class} or none {{\n    if len(bytes) != {size} {{\n        return none\n    }}\n    return {at}(bytes, 0)\n}}"
    );

    // ---- from the middle of a list (85.3): `X.from_bytes(bytes, at = n)`
    // is a call of this, made only for a program that writes one, so
    // that every other program is what it was. Its name has the dots no
    // program can write.
    if wanted.reads {
        let from_bytes_at = names.of(&format!("{}..from_bytes_at", layout.name));
        let _ = writeln!(
            text,
            "function {from_bytes_at}(bytes: read_only[u8], start: int) -> {class} or none {{\n    if start < 0 or start > len(bytes) - {size} {{\n        return none\n    }}\n    return {at}(bytes, start)\n}}"
        );
    }
    // `x.set_bytes(bytes, at = n)`: the same bytes written into the
    // object where it is, field by field, as `set_bytes` writes them.
    if wanted.sets {
        let set_bytes_at = names.of(&format!("{}..set_bytes_at", layout.name));
        let _ = writeln!(
            text,
            "function {set_bytes_at}(x: {class}, bytes: read_only[u8], start: int) -> bool {{\n    if start < 0 or start > len(bytes) - {size} {{\n        return false\n    }}\n    let v = {at}(bytes, start)"
        );
        if fallible {
            let _ = writeln!(text, "    if v is none {{\n        return false\n    }}");
        }
        for (name, part) in &layout.fields {
            match part {
                Part::Bytes(_) => {
                    let _ = writeln!(text, "    x.{name}.put(0, v.{name})");
                }
                Part::Items { n, .. } => {
                    let _ = writeln!(text, "    for j in range({n}) {{\n        x.{name}[j] = v.{name}[j]\n    }}");
                }
                Part::Class(..) => {
                    let _ = writeln!(text, "    x.{name}.set_bytes(v.{name}.bytes())");
                }
                _ => {
                    let _ = writeln!(text, "    x.{name} = v.{name}");
                }
            }
        }
        let _ = writeln!(text, "    return true\n}}");
    }

    // ---- number and from_number, for 8, 16, 32 or 64 bits.
    let number_type = layout.number_type();
    let mut methods = String::new();
    let _ = writeln!(methods, "class {class} {{");
    let _ = writeln!(
        methods,
        "    function bytes(self) -> list[u8] {{\n        var out: list[u8] = [0] * {size}\n        {put}(self, out, 0)\n        return out\n    }}"
    );
    // ---- set_bytes: the bytes written into the object where it is, made
    // only for a program that calls a `set_bytes` (decision 79.3), so
    // that every other program is what it was. The bytes are read by
    // `at`, as `from_bytes` reads them, and each field is set from what
    // it read: a list item by item, a packed class inside through its
    // own `set_bytes`.
    if set_bytes {
        let _ = writeln!(
            methods,
            "    function set_bytes(self, bytes: read_only[u8]) -> bool {{\n        if len(bytes) != {size} {{\n            return false\n        }}\n        let v = {at}(bytes, 0)"
        );
        if fallible {
            let _ = writeln!(methods, "        if v is none {{\n            return false\n        }}");
        }
        for (name, part) in &layout.fields {
            match part {
                Part::Bytes(count) => {
                    for k in 0..*count {
                        let _ = writeln!(methods, "        self.{name}[{k}] = v.{name}[{k}]");
                    }
                }
                Part::Items { n, .. } => {
                    let _ = writeln!(methods, "        for j in range({n}) {{\n            self.{name}[j] = v.{name}[j]\n        }}");
                }
                Part::Class(..) => {
                    let _ = writeln!(methods, "        self.{name}.set_bytes(v.{name}.bytes())");
                }
                _ => {
                    let _ = writeln!(methods, "        self.{name} = v.{name}");
                }
            }
        }
        let _ = writeln!(methods, "        return true\n    }}");
    }
    if let Some(number) = number_type {
        let wide = number == "u64";
        let _ = writeln!(methods, "    function number(self) -> {number} {{");
        let mut pieces = Vec::new();
        if layout.scalar() {
            for (index, (name, part)) in layout.fields.iter().enumerate() {
                if *part == Part::Bool {
                    let _ = writeln!(methods, "        var f_{name} = 0\n        if self.{name} {{\n            f_{name} = 1\n        }}");
                }
                let value = match part {
                    Part::Bool => format!("f_{name}"),
                    _ => bits_of(&format!("self.{name}"), part),
                };
                let low = lows[index];
                let value = match part {
                    Part::Wide | Part::Double => value,
                    Part::Number { signed: true, bits, .. } | Part::Case { signed: true, bits, .. } => {
                        format!("({value} & {})", mask(u64::from(*bits)))
                    }
                    _ => value,
                };
                pieces.push(match (wide, part) {
                    (true, Part::Wide | Part::Double) => value,
                    (true, _) if low > 0 => format!("u64.wrap({value}) << {low}"),
                    (true, _) => format!("u64.wrap({value})"),
                    (false, _) if low > 0 => format!("{value} << {low}"),
                    (false, _) => value,
                });
            }
        } else {
            // A list or a class inside: through the bytes.
            let _ = writeln!(methods, "        let b = self.bytes()");
            for k in 0..layout.size() {
                let low = layout.byte_low(k);
                let byte = if wide { format!("u64.wrap(b[{k}])") } else { format!("b[{k}]") };
                pieces.push(if low > 0 { format!("{byte} << {low}") } else { byte });
            }
        }
        let joined = pieces.join(" | ");
        match wide {
            true => {
                let _ = writeln!(methods, "        return {joined}\n    }}");
            }
            false => {
                let _ = writeln!(methods, "        return {number}.wrap({joined})\n    }}");
            }
        }

        let _ = writeln!(text, "function {from_number}(n: {number}) -> {class}{maybe} {{");
        if layout.scalar() {
            let mut made_fields = Vec::new();
            for (index, (name, part)) in layout.fields.iter().enumerate() {
                let (low, bits) = (lows[index], part.bits());
                let shifted = if low > 0 { format!("n >> {low}") } else { "n".to_string() };
                let value = match (wide, part) {
                    (_, Part::Wide) => "n".to_string(),
                    // A float fills a class of 64 bits alone.
                    (_, Part::Double) => "float.from_bits(n)".to_string(),
                    (true, Part::Single) => format!("f32.from_bits(u32.wrap(int({shifted} & {})))", mask(bits)),
                    (false, Part::Single) => format!("f32.from_bits(u32.wrap({shifted}))"),
                    (true, Part::Bool) => format!("{shifted} & 1 != 0"),
                    (false, Part::Bool) => format!("{shifted} & 1 != 0"),
                    // A run of at most 63 bits of a u64, made an int: it
                    // cannot fail (decision 72.1).
                    (true, Part::Number { of, .. }) => format!("{of}.wrap(int({shifted} & {}))", mask(bits)),
                    (false, Part::Number { of, .. }) => format!("{of}.wrap({shifted})"),
                    // A case: made first, and `none` for a number that
                    // stands for no case (121.4).
                    (_, Part::Case { of, name: written, .. }) => {
                        let number = match wide {
                            true => format!("{of}.wrap(int({shifted} & {}))", mask(bits)),
                            false => format!("{of}.wrap({shifted})"),
                        };
                        let _ = writeln!(text, "    let v{index} = {}({number})\n    if v{index} is none {{\n        return none\n    }}", names.of(written));
                        format!("v{index}")
                    }
                    _ => unreachable!("a class of numbers and bools"),
                };
                made_fields.push(format!("{name} = {value}"));
            }
            let _ = writeln!(text, "    return {class}({})\n}}", made_fields.join(", "));
        } else {
            let _ = writeln!(text, "    var b: list[u8] = [0] * {size}");
            for k in 0..size {
                let low = layout.byte_low(k);
                let shifted = if low > 0 { format!("n >> {low}") } else { "n".to_string() };
                let byte = match wide {
                    true => format!("u8.wrap(int({shifted} & 0xff))"),
                    false => format!("u8.wrap({shifted})"),
                };
                let _ = writeln!(text, "    b[{k}] = {byte}");
            }
            let _ = writeln!(text, "    return {at}(b, 0)\n}}");
        }
    }
    methods.push_str("}\n");
    text.push_str(&methods);

    let mut statements = read(&text, span);
    rename(&mut statements, &names.pairs);
    // The made class holds the methods; its name is the class's own.
    let mut methods = Vec::new();
    let mut functions = Vec::new();
    for statement in statements {
        match statement.kind {
            StmtKind::Class(made) => methods = made.methods,
            _ => functions.push(statement),
        }
    }
    let _ = from_number;
    Made { methods, functions }
}

/// The made text, read with each place moved onto the class's line.
fn read(text: &str, span: Span) -> Vec<Stmt> {
    // The language server writes a name no file can hold where the cursor
    // is, and that name cannot be read back: nothing is made for it (audit
    // TOOLS-5).
    if text.contains(crate::modules::HERE) {
        return Vec::new();
    }
    let mut tokens = crate::lexer::lex(text).unwrap_or_else(|errors| panic!("the made text of a packed class reads: {}\n{text}", errors[0].message));
    for token in &mut tokens {
        token.span = Span { line: span.line, col: PAST_ANY_LINE + token.span.line * 1000 + token.span.col };
    }
    match crate::parser::parse(tokens) {
        Ok(program) => program.statements,
        Err(error) => panic!("the made text of a packed class reads: {}\n{text}", error.message),
    }
}

/// The columns of made code begin here: no line of a file is this long.
pub const PAST_ANY_LINE: usize = 100_000;

/// Each name the text was written with, made the name it stands for.
fn rename(statements: &mut Vec<Stmt>, pairs: &[(String, String)]) {
    let real = |name: &str| pairs.iter().find(|(written, _)| written == name).map(|(_, real)| real.clone());
    let retype = |ty: &mut Option<Type>| {
        if let Some(ty) = ty {
            rename_type(ty, &real);
        }
    };
    for statement in statements.iter_mut() {
        let functions: Vec<&mut Arc<Function>> = match &mut statement.kind {
            StmtKind::Function(function) => vec![function],
            StmtKind::Class(class) => {
                if let Some(name) = real(&class.name) {
                    class.name = name;
                }
                class.methods.iter_mut().collect()
            }
            _ => Vec::new(),
        };
        for function in functions {
            let function = Arc::make_mut(function);
            if let Some(name) = real(&function.name) {
                function.name = name;
            }
            for param in &mut function.params {
                retype(&mut param.ty);
            }
            retype(&mut function.return_type);
        }
    }
    let mut visit = |node: Node| match node {
        Node::Expr(Expr { kind: ExprKind::Name(name), .. }) => {
            if let Some(to) = real(name) {
                *name = to;
            }
        }
        Node::Stmt(Stmt { kind: StmtKind::Let { ty, .. }, .. }) => retype(ty),
        _ => {}
    };
    ast::visit_statements(statements, &mut visit);
}

fn rename_type(ty: &mut Type, real: &dyn Fn(&str) -> Option<String>) {
    match ty {
        Type::Named { name, args, .. } => {
            if let Some(to) = real(name) {
                *name = to;
            }
            for arg in args.iter_mut() {
                rename_type(arg, real);
            }
        }
        Type::Optional(inner) => rename_type(inner, real),
        _ => {}
    }
}
