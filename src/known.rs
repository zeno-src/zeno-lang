//! Numbers the compiler knows: what a list written out holds when every
//! item is a number written in the program, with its sign, the operators
//! that cannot fail on it, and the conversions between kinds of number
//! (decision 83.1). The C and LLVM builds put such a list, when it is
//! long, in constant data and copy it once, in place of handing every
//! item to a function on the stack.
//!
//! Only what is certain is worked out here. A name, even of a `const`,
//! is left alone (a block may hide it with a name of its own) unless the
//! checker, which knows what each name means, gives its value; so is
//! anything that could overflow or fail while the program runs: such a
//! list is built item by item as before, and fails where it did.

use crate::ast::{BinaryOp, Expr, ExprKind, UnaryOp};

/// A number known when the program is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Known {
    Int(i64),
    Real(f64),
    Bool(bool),
}

/// The value of `expr`, if it is one the compiler knows.
pub fn known(expr: &Expr) -> Option<Known> {
    known_by(expr, &|_| None)
}

/// `known`, where `names` gives the value of a name that the checker
/// knows is a `const` of a known number: the items of a table may be
/// such names (decision 83.2).
pub fn known_by(expr: &Expr, names: &dyn Fn(&str) -> Option<Known>) -> Option<Known> {
    let known = |expr: &Expr| known_by(expr, names);
    match &expr.kind {
        ExprKind::Name(name) => names(name),
        ExprKind::Int(n) => i64::try_from(*n).ok().map(Known::Int),
        ExprKind::Float(x) => Some(Known::Real(*x)),
        ExprKind::Bool(b) => Some(Known::Bool(*b)),
        ExprKind::Unary { op: UnaryOp::Neg, operand } => match known(operand)? {
            Known::Int(n) => n.checked_neg().map(Known::Int),
            Known::Real(x) => Some(Known::Real(-x)),
            Known::Bool(_) => None,
        },
        ExprKind::Binary { op, left, right } => {
            let (Known::Int(a), Known::Int(b)) = (known(left)?, known(right)?) else {
                return None;
            };
            let n = match op {
                BinaryOp::Add => a.checked_add(b)?,
                BinaryOp::Sub => a.checked_sub(b)?,
                BinaryOp::Mul => a.checked_mul(b)?,
                BinaryOp::BitAnd => a & b,
                BinaryOp::BitOr => a | b,
                BinaryOp::BitXor => a ^ b,
                // Only what cannot lose a bit or meet a sign.
                BinaryOp::Shl if (0..62).contains(&b) && a >= 0 && a < (1 << (62 - b)) => a << b,
                BinaryOp::Shr if (0..63).contains(&b) && a >= 0 => a >> b,
                _ => return None,
            };
            Some(Known::Int(n))
        }
        ExprKind::Call { callee, args } if args.len() == 1 && args[0].name.is_none() => {
            let value = known(&args[0].value)?;
            match &callee.kind {
                ExprKind::Name(name) => converted(name, value, false),
                ExprKind::Field { object, name: wrap, .. } if wrap == "wrap" => match &object.kind {
                    ExprKind::Name(name) => converted(name, value, true),
                    _ => None,
                },
                _ => None,
            }
        }
        _ => None,
    }
}

/// `u8(n)`, `u8.wrap(n)`, `int(n)`, `float(n)` and the rest, of a known
/// number. A conversion that would fail is not worked out.
fn converted(name: &str, value: Known, wrap: bool) -> Option<Known> {
    match (name, value) {
        ("int", Known::Int(n)) if !wrap => Some(Known::Int(n)),
        ("float", Known::Int(n)) if !wrap => Some(Known::Real(n as f64)),
        ("float", Known::Real(x)) if !wrap => Some(Known::Real(x)),
        // What the checker writes after its first look: `f32(0.1)` for an
        // f32 written out, and `u64..of(n)` for a u64, n having its bits.
        ("f32", Known::Int(n)) if !wrap => Some(Known::Real(n as f64)),
        ("f32", Known::Real(x)) if !wrap => Some(Known::Real(x as f32 as f64)),
        ("u64..of", Known::Int(n)) if !wrap => Some(Known::Int(n)),
        (_, Known::Int(n)) => {
            let width = crate::ints::width(name)?;
            if width.bits >= 64 {
                return None;
            }
            if width.holds(n) {
                Some(Known::Int(n))
            } else if wrap {
                let bits = n as u64 & ((1u64 << width.bits) - 1);
                let n = if width.signed && bits >> (width.bits - 1) == 1 { bits as i64 - (1i64 << width.bits) } else { bits as i64 };
                Some(Known::Int(n))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The items of a list written out, if there are more than 32 and every
/// one is known (decision 83.1). Below that the list goes through the
/// stack as before: 32 numbers are 256 bytes, which every board has.
pub fn long_list(items: &[Expr]) -> Option<Vec<Known>> {
    if items.len() <= 32 {
        return None;
    }
    items.iter().map(known).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Option<Known> {
        let source = format!("let x = {text}\n");
        let program = crate::modules::testing::program(&source);
        match &program.statements[0].kind {
            crate::ast::StmtKind::Let { value, .. } => known(value),
            _ => panic!("a let"),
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
        // What could fail, or is a name, is left to the program.
        assert_eq!(of("9223372036854775807 + 1"), None);
        assert_eq!(of("7 // 2"), None);
        assert_eq!(of("1 << 63"), None);
    }
}
