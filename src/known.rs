//! Numbers the compiler knows: what an item of a table, or of a long
//! list written out, is when the program is built (decisions 83.1, 83.2).
//!
//! An item is worked out from what 13.4 lets a `const` be written from:
//! numbers, `true` and `false`, other `const`s, `math.pi` and `math.e`,
//! operators, and the conversions between kinds of number. Each operator
//! is worked out by the interpreter's own code (`ops.rs`), so an item is
//! what `zeno run` makes of it, and what would fail when the program runs
//! fails here, in the same words.
//!
//! Some of it is not the same in every language Zeno builds to: `//`, `%`
//! and `**` with a float on either side come out a little differently in
//! the last bits from one language's library to another's. A table is a
//! list in the targets, worked out as the program runs, so such an item
//! is refused for a table and left to the program in a long list.
//!
//! The C and LLVM builds put a table, and a long list of such items, in
//! constant data, in place of handing every item to a function on the
//! stack.

use crate::ast::{BinaryOp, Expr, ExprKind, UnaryOp};
use crate::token::Span;
use crate::value::{Control, Value};

/// A number known when the program is built, as a row of data holds it:
/// a u64 as the int with its bits, an f32 as the float it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Known {
    Int(i64),
    Real(f64),
    Bool(bool),
}

impl Known {
    /// The row's number for a value worked out here.
    pub fn of(value: &Value) -> Option<Known> {
        match value {
            Value::Int(n) => Some(Known::Int(*n)),
            Value::U64(n) => Some(Known::Int(*n as i64)),
            Value::Float(x) => Some(Known::Real(*x)),
            Value::F32(x) => Some(Known::Real(*x as f64)),
            Value::Bool(b) => Some(Known::Bool(*b)),
            _ => None,
        }
    }
}

/// Why an item could not be worked out, and where.
#[derive(Clone, Debug, PartialEq)]
pub enum Unknown {
    /// It is not made only of what an item is written from: a variable,
    /// a call of a function, an item of a list.
    Runs(Span),
    /// It would come out differently in another language Zeno builds to:
    /// the operator, as written.
    NotSame(Span, &'static str),
    /// Working it out raises this error, as it would when the program
    /// runs: its kind, and its message.
    Raises(Span, String, String),
}

impl Unknown {
    /// The same reason, told at `span`.
    fn at(self, span: Span) -> Unknown {
        match self {
            Unknown::Runs(_) => Unknown::Runs(span),
            Unknown::NotSame(_, op) => Unknown::NotSame(span, op),
            Unknown::Raises(_, kind, message) => Unknown::Raises(span, kind, message),
        }
    }
}

/// What a name stands for: a `const` that is known, one that is not
/// (with why), or nothing known. `math.pi` is asked for as "math.pi".
pub type Names<'a> = &'a dyn Fn(&str) -> Option<Result<Value, Unknown>>;

/// The value of `expr`, each name given by `names`, or why there is none.
pub fn work_out(expr: &Expr, names: Names) -> Result<Value, Unknown> {
    let span = expr.span;
    let raised = |control: Control| match control {
        Control::Raise(Value::Error(error), _) => Unknown::Raises(span, error.kind.clone(), error.message.clone()),
        // A mistake of kinds, which the checker has said already.
        _ => Unknown::Runs(span),
    };
    match &expr.kind {
        ExprKind::Int(n) => i64::try_from(*n).map(Value::Int).map_err(|_| Unknown::Runs(span)),
        ExprKind::Float(x) => Ok(Value::Float(*x)),
        ExprKind::Bool(b) => Ok(Value::Bool(*b)),
        // A `const` that is not known is told where the item names it.
        ExprKind::Name(name) => names(name).unwrap_or(Err(Unknown::Runs(span))).map_err(|why| why.at(span)),
        ExprKind::Field { object, name, .. } => match &object.kind {
            ExprKind::Name(module) => names(&format!("{module}.{name}")).unwrap_or(Err(Unknown::Runs(span))),
            _ => Err(Unknown::Runs(span)),
        },
        ExprKind::Unary { op, operand } => {
            let value = work_out(operand, names)?;
            match (op, &value) {
                (UnaryOp::Neg | UnaryOp::BitNot, Value::Int(_) | Value::U64(_) | Value::Float(_) | Value::F32(_))
                | (UnaryOp::Not, Value::Bool(_)) => crate::ops::unary(*op, value, span).map_err(raised),
                _ => Err(Unknown::Runs(span)),
            }
        }
        ExprKind::Binary { op: op @ (BinaryOp::And | BinaryOp::Or), left, right } => {
            let Value::Bool(first) = work_out(left, names)? else { return Err(Unknown::Runs(span)) };
            // As the program would: the right side only when it decides.
            if first == (*op == BinaryOp::Or) {
                return Ok(Value::Bool(first));
            }
            match work_out(right, names)? {
                Value::Bool(second) => Ok(Value::Bool(second)),
                _ => Err(Unknown::Runs(span)),
            }
        }
        ExprKind::Binary { op, left, right } => {
            let left = work_out(left, names)?;
            let right = work_out(right, names)?;
            if !number(&left) || !number(&right) || matches!(op, BinaryOp::In | BinaryOp::NotIn | BinaryOp::Is | BinaryOp::IsNot) {
                return Err(Unknown::Runs(span));
            }
            let real = |value: &Value| matches!(value, Value::Float(_) | Value::F32(_));
            if matches!(op, BinaryOp::FloorDiv | BinaryOp::Mod | BinaryOp::Pow) && (real(&left) || real(&right)) {
                return Err(Unknown::NotSame(span, op.text()));
            }
            crate::ops::binary(*op, left, right, span).map_err(raised)
        }
        // `a < b < c` is `a < b and b < c`, `b` worked out once.
        ExprKind::Compare { first, rest } => {
            let mut left = work_out(first, names)?;
            for (op, operand) in rest {
                let right = work_out(operand, names)?;
                if !number(&left) || !number(&right) {
                    return Err(Unknown::Runs(span));
                }
                match crate::ops::binary(*op, left, right.clone(), span).map_err(raised)? {
                    Value::Bool(true) => left = right,
                    _ => return Ok(Value::Bool(false)),
                }
            }
            Ok(Value::Bool(true))
        }
        ExprKind::Call { callee, args } if args.iter().all(|arg| arg.name.is_none()) => {
            let name = match &callee.kind {
                ExprKind::Name(name) => name.clone(),
                ExprKind::Field { object, name: wrap, .. } if wrap == "wrap" => match &object.kind {
                    ExprKind::Name(name) => format!("{name}.wrap"),
                    _ => return Err(Unknown::Runs(span)),
                },
                // `f32.bits(1.0)` and its kin (120).
                ExprKind::Field { object, name: bits, .. } if bits == "bits" || bits == "from_bits" => match &object.kind {
                    ExprKind::Name(of) if of == "f32" || of == "float" => format!("{of}..{bits}"),
                    _ => return Err(Unknown::Runs(span)),
                },
                _ => return Err(Unknown::Runs(span)),
            };
            let values = args.iter().map(|arg| work_out(&arg.value, names)).collect::<Result<Vec<_>, _>>()?;
            converted(&name, &values, span).ok_or(Unknown::Runs(span))?.map_err(raised)
        }
        _ => Err(Unknown::Runs(span)),
    }
}

/// A number or a bool: what an item may be.
fn number(value: &Value) -> bool {
    matches!(value, Value::Int(_) | Value::U64(_) | Value::Float(_) | Value::F32(_) | Value::Bool(_))
}

/// `u8(n)`, `u8.wrap(n)`, `int(x)`, `float(n)`, `f32(x)`, `u64(n)`, and
/// what the checker writes for a u64 (`u64..of`, `u64..add` and its kin),
/// as the interpreter's built-ins work them out. `None` for any other call.
fn converted(name: &str, values: &[Value], span: Span) -> Option<Result<Value, Control>> {
    use crate::value::raise;
    let one = match values {
        [one] => one,
        [Value::U64(a), Value::U64(b)] => {
            let (a, b) = (*a, *b);
            return Some(Ok(Value::U64(match name {
                "u64..add" => a.wrapping_add(b),
                "u64..sub" => a.wrapping_sub(b),
                "u64..mul" => a.wrapping_mul(b),
                "u64..shl" if b < 64 => a << b,
                _ => return None,
            })));
        }
        _ => return None,
    };
    Some(match (name, one) {
        ("int", Value::Int(n)) => Ok(Value::Int(*n)),
        ("int", Value::Float(x)) if x.is_finite() => Ok(Value::Int(x.trunc() as i64)),
        ("int", Value::F32(x)) if x.is_finite() => Ok(Value::Int(x.trunc() as i64)),
        ("int", Value::Float(x)) => raise("ValueError", format!("cannot turn {x} into an int"), span),
        ("int", Value::F32(x)) => raise("ValueError", format!("cannot turn {x} into an int"), span),
        ("int", Value::U64(n)) => match i64::try_from(*n) {
            Ok(n) => Ok(Value::Int(n)),
            Err(_) => raise("OverflowError", format!("{n} does not fit in an int ({} to {})", i64::MIN, i64::MAX), span),
        },
        ("float", Value::Int(n)) => Ok(Value::Float(*n as f64)),
        ("float", Value::Float(x)) => Ok(Value::Float(*x)),
        ("float", Value::F32(x)) => Ok(Value::Float(*x as f64)),
        ("float", Value::U64(n)) => Ok(Value::Float(*n as f64)),
        ("f32", Value::Int(n)) => Ok(Value::F32(*n as f64 as f32)),
        ("f32", Value::F32(x)) => Ok(Value::F32(*x)),
        ("f32", Value::Float(x)) => match crate::value::to_f32(*x) {
            Some(near) => Ok(Value::F32(near)),
            None => raise("OverflowError", crate::value::too_big_for_f32(*x), span),
        },
        ("u64" | "u64..of" | "u64.wrap", Value::U64(n)) => Ok(Value::U64(*n)),
        ("u64", Value::Int(n)) => match u64::try_from(*n) {
            Ok(n) => Ok(Value::U64(n)),
            Err(_) => raise("OverflowError", format!("{n} does not fit in a u64 (0 to {})", u64::MAX), span),
        },
        ("u64..of" | "u64.wrap", Value::Int(n)) => Ok(Value::U64(*n as u64)),
        // A float written out is the f32 nearest it, as the checker made
        // it where an f32 is wanted.
        ("f32..bits", Value::F32(x)) => Ok(Value::Int(i64::from(crate::value::f32_bits(*x)))),
        ("f32..bits", Value::Float(x)) => Ok(Value::Int(i64::from(crate::value::f32_bits(crate::value::to_f32(*x)?)))),
        ("f32..from_bits", Value::Int(n)) if (0..=i64::from(u32::MAX)).contains(n) => Ok(Value::F32(f32::from_bits(*n as u32))),
        ("float..bits", Value::Float(x)) => Ok(Value::U64(crate::value::float_bits(*x))),
        ("float..from_bits", Value::U64(n)) => Ok(Value::Float(f64::from_bits(*n))),
        ("float..from_bits", Value::Int(n)) if *n >= 0 => Ok(Value::Float(f64::from_bits(*n as u64))),
        ("f32..bits" | "f32..from_bits" | "float..bits" | "float..from_bits", _) => return None,
        (_, Value::Int(n)) => {
            let (sized, wrap) = match name.strip_suffix(".wrap") {
                Some(sized) => (sized, true),
                None => (name, false),
            };
            let width = crate::ints::width(sized)?;
            match (wrap, width.holds(*n)) {
                (true, _) => Ok(Value::Int(width.wrap(*n))),
                (false, true) => Ok(Value::Int(*n)),
                (false, false) => raise("OverflowError", width.does_not_fit(n), span),
            }
        }
        _ => return None,
    })
}

/// The items of a list written out, if there are more than 32 and every
/// one is known (decision 83.1). Below that the list goes through the
/// stack as before: 32 numbers are 256 bytes, which every board has.
/// What is not the same in every build, or fails, is left to the program,
/// which fails where it did.
pub fn long_list(items: &[Expr], names: Names) -> Option<Vec<Known>> {
    if items.len() <= 32 {
        return None;
    }
    items.iter().map(|item| work_out(item, names).ok().as_ref().and_then(Known::of)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> Result<Value, Unknown> {
        let source = format!("let x = {text}\n");
        let program = crate::modules::testing::program(&source);
        match &program.statements[0].kind {
            crate::ast::StmtKind::Let { value, .. } => work_out(value, &|_| None),
            _ => panic!("a let"),
        }
    }

    fn of(text: &str) -> Option<Known> {
        value(text).ok().as_ref().and_then(Known::of)
    }

    fn why(text: &str) -> Unknown {
        match value(text) {
            Ok(_) => panic!("`{text}` was worked out"),
            Err(why) => why,
        }
    }

    #[test]
    fn what_the_compiler_knows_of_a_number() {
        assert_eq!(of("0x7F"), Some(Known::Int(127)));
        assert_eq!(of("-3"), Some(Known::Int(-3)));
        assert_eq!(of("1 << 4 | 1"), Some(Known::Int(17)));
        assert_eq!(of("u8(200)"), Some(Known::Int(200)));
        assert_eq!(of("u8.wrap(300)"), Some(Known::Int(44)));
        assert_eq!(of("i8.wrap(200)"), Some(Known::Int(-56)));
        assert_eq!(of("float(2)"), Some(Known::Real(2.0)));
        assert_eq!(of("-1.5"), Some(Known::Real(-1.5)));
        assert_eq!(of("true"), Some(Known::Bool(true)));
        // What the interpreter does, it does here: `//` rounds down,
        // `%` takes the sign of the right side, `/` of ints is a float.
        assert_eq!(of("-7 // 2"), Some(Known::Int(-4)));
        assert_eq!(of("-7 % 3"), Some(Known::Int(2)));
        assert_eq!(of("2 ** 10"), Some(Known::Int(1024)));
        assert_eq!(of("~5"), Some(Known::Int(-6)));
        assert_eq!(of("7 / 2"), Some(Known::Real(3.5)));
        assert_eq!(of("int(-2.5)"), Some(Known::Int(-2)));
        assert_eq!(of("1.5 * 2.0 - 0.25"), Some(Known::Real(2.75)));
        assert_eq!(of("not true or 1 < 2 < 3"), Some(Known::Bool(true)));
        assert_eq!(of("u64(1) << 63"), Some(Known::Int(i64::MIN)));
        // What fails as the program runs fails here, in its words.
        assert!(matches!(why("7 // 0"), Unknown::Raises(_, kind, message) if kind == "ZeroDivisionError" && message == "division by zero"));
        assert!(matches!(why("9223372036854775807 + 1"), Unknown::Raises(_, kind, _) if kind == "OverflowError"));
        assert!(matches!(why("u8(300)"), Unknown::Raises(_, kind, _) if kind == "OverflowError"));
        // What another language works out in other bits is not taken.
        assert!(matches!(why("2.0 ** 0.5"), Unknown::NotSame(..)));
        assert!(matches!(why("7.5 % 2"), Unknown::NotSame(..)));
        // A name is known only when the checker says what it is.
        assert!(matches!(why("n + 1"), Unknown::Runs(_)));
        assert_eq!(of("math.pi"), None);
    }
}
