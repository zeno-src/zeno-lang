//! How a value is laid out in an f-string: the format after the colon in
//! `{x:>8.2f}`, read once, and the one rule that says which values take
//! which formats (decision 118).
//!
//! The checker asks `takes` of every format in the program, with the
//! type of the value, before anything runs. `zeno run` and the VM ask it
//! again of a value whose type only the running program knows (`any`),
//! and the C and LLVM builds ask it as a second wall: there the checker
//! had the type, so a format that still does not fit is a bug in Zeno.
//! The runtimes of the other targets are written in their own languages
//! and keep their own readers, held to the same rule by the targets run.

/// The format after the colon in `{x:>8.2f}`, taken apart: line up to the
/// right, eight wide, two decimals, as a float.
#[derive(Debug, Clone, PartialEq)]
pub struct Format {
    /// `<`, `>` or `^`, if one was written.
    pub align: Option<char>,
    /// A `+` in front of a number that is not negative.
    pub plus: bool,
    /// Fill with zeros instead of spaces.
    pub zero: bool,
    /// How wide to make it. 0 means as wide as it is.
    pub width: usize,
    /// The digits after the `.`, if any.
    pub precision: Option<usize>,
    /// The letter at the end: `f`, `e`, `E`, `d`, `x`, `X` or `b`.
    pub kind: Option<char>,
}

impl Format {
    /// Does this format ask for a number: a `+`, a letter or digits after
    /// a `.`? A width, an alignment and a `0` alone are taken by every
    /// value, `none` among them.
    pub fn asks_a_number(&self) -> bool {
        self.plus || self.kind.is_some() || self.precision.is_some()
    }

    /// What a value must be to take it, in words: "an int" for `d`, `x`,
    /// `X` and `b`, "a number" for the rest.
    pub fn wants(&self) -> &'static str {
        match self.kind {
            Some('d' | 'x' | 'X' | 'b') => "an int",
            _ => "a number",
        }
    }
}

/// Read a format:
///
/// ```text
/// [align][+][0][width][.precision][type]
///
/// align      <  left    >  right    ^  centre
/// +          a `+` in front of a number that is not negative
/// 0          pad numbers with zeros instead of spaces
/// width      the least number of characters to fill
/// precision  digits after the decimal point
/// type       f  fixed decimals    e E  with a power of ten
///            d  int    x X  hex    b  binary
/// ```
///
/// `None` means it is not one Zeno understands. Which values take a
/// format that is read is `takes`'s to say.
pub fn read(spec: &str) -> Option<Format> {
    let mut rest = spec.chars().peekable();

    let align = rest.next_if(|c| matches!(c, '<' | '>' | '^'));
    let plus = rest.next_if_eq(&'+').is_some();
    let zero = rest.next_if_eq(&'0').is_some();
    let mut width: usize = 0;
    while let Some(digit) = rest.peek().and_then(|c| c.to_digit(10)) {
        width = width.saturating_mul(10).saturating_add(digit as usize);
        rest.next();
    }
    let mut precision = None;
    if rest.next_if_eq(&'.').is_some() {
        let mut digits: usize = 0;
        while let Some(digit) = rest.peek().and_then(|c| c.to_digit(10)) {
            digits = digits.saturating_mul(10).saturating_add(digit as usize);
            rest.next();
        }
        precision = Some(digits);
    }
    let kind = rest.next();
    if rest.next().is_some() {
        return None;
    }
    Some(Format { align, plus, zero, width, precision, kind })
}

/// What kind of value meets a format, as far as formats care.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An int, a sized whole number, a u64.
    Whole,
    /// A float, an f32, a number with a unit.
    Fraction,
    /// Anything else: a text, a bool, `none`, a list, an object, an enum
    /// (one with numbers too), a pin. It is laid out as its text is.
    Other,
}

impl Kind {
    pub fn is_number(self) -> bool {
        self != Kind::Other
    }
}

/// Why a value does not take a format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not a format of Zeno's at all, or not one for this value: `#x`,
    /// `.2` on an int.
    NotAFormat,
    /// The format is one, and needs this: "an int", "a number".
    Needs(&'static str),
    /// `.2` alone on a whole number: decimals alone are a float's, and
    /// `.2f` writes them for any number.
    Decimals,
    /// A width or a count of digits above `MOST`.
    TooLarge,
}

/// The largest width, and the most digits after the point, a format may
/// ask for (decision 118.1): more than any line holds, far below what a
/// C `int` holds, and what Rust's own formatter takes, so that no engine
/// wraps the number, fails to find the room or stops.
pub const MOST: usize = 65_535;

/// Does a value of this kind take this format? This is the whole table
/// (decision 118.1):
///
/// | format | taken by |
/// |---|---|
/// | `[< > ^][0][width]` and nothing else | every value |
/// | `+` | every number |
/// | `f`, `e`, `E`, with or without `.digits` | every number |
/// | `.digits` alone | a float, an f32, a number with a unit |
/// | `d`, `x`, `X`, `b`, no `.digits` | a whole number |
///
/// Anything else is not a format Zeno understands. A width or digits
/// above `MOST` are taken by no value.
pub fn takes(format: &Format, kind: Kind) -> Result<(), Refused> {
    if format.width > MOST || format.precision.is_some_and(|digits| digits > MOST) {
        return Err(Refused::TooLarge);
    }
    let number = kind.is_number();
    let fits = |yes: bool, wanted| if yes { Ok(()) } else { Err(Refused::Needs(wanted)) };
    match (format.kind, format.precision) {
        (Some('f' | 'e' | 'E'), _) => fits(number, "a number")?,
        (None, Some(_)) if kind == Kind::Fraction => {}
        (None, Some(_)) if kind == Kind::Whole => return Err(Refused::Decimals),
        (None, None) => {}
        (Some('d' | 'x' | 'X' | 'b'), None) => fits(kind == Kind::Whole, "an int")?,
        _ => return Err(Refused::NotAFormat),
    }
    fits(!format.plus || number, "a number")
}

/// The words for a refusal, said of a value that is `this` ("a str" in a
/// running program, `str` when checked).
pub fn words(spec: &str, refused: Refused, this: &str) -> String {
    match refused {
        Refused::NotAFormat => format!("`{spec}` is not a format Zeno understands"),
        Refused::Needs(wanted) => format!("`{spec}` needs {wanted}, but this is {this}"),
        Refused::Decimals => {
            let fixed = spec.find('.').map_or(String::new(), |dot| spec[dot..].to_string());
            format!("`{spec}` needs a float, but this is {this}. `{fixed}f` writes any number with its decimals")
        }
        Refused::TooLarge => format!("`{spec}` is wider than Zeno lays a value out: a width, and the digits after the point, are at most {MOST}"),
    }
}

/// Is there a value that takes this format? `None` if one kind takes
/// it; otherwise why none does, for a value whose type is not known
/// until the program runs (`any`).
pub fn taken_by_none(format: &Format) -> Option<Refused> {
    let mut refusals = [Kind::Whole, Kind::Fraction, Kind::Other].map(|kind| takes(format, kind));
    if refusals.iter().any(Result::is_ok) {
        return None;
    }
    refusals.sort_by_key(|refused| !matches!(refused, Err(Refused::NotAFormat | Refused::TooLarge)));
    refusals[0].err()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judged(spec: &str, kind: Kind) -> Result<(), Refused> {
        match read(spec) {
            Some(format) => takes(&format, kind),
            None => Err(Refused::NotAFormat),
        }
    }

    #[test]
    fn the_table() {
        use Kind::*;
        for spec in ["", "5", "<5", ">5", "^5", "05", "<05"] {
            for kind in [Whole, Fraction, Other] {
                assert_eq!(judged(spec, kind), Ok(()), "`{spec}` {kind:?}");
            }
        }
        for spec in ["+", "+5", ".2f", "f", "e", ".3E", "+08.2f"] {
            assert_eq!(judged(spec, Whole), Ok(()), "{spec}");
            assert_eq!(judged(spec, Fraction), Ok(()), "{spec}");
            assert_eq!(judged(spec, Other), Err(Refused::Needs("a number")), "{spec}");
        }
        for spec in [".2", "8.3", "+.1"] {
            assert_eq!(judged(spec, Fraction), Ok(()), "{spec}");
            assert_eq!(judged(spec, Whole), Err(Refused::Decimals), "{spec}");
            assert_eq!(judged(spec, Other), Err(Refused::NotAFormat), "{spec}");
        }
        for spec in ["d", "x", "X", "b", "08b", "+x", "<4X"] {
            assert_eq!(judged(spec, Whole), Ok(()), "{spec}");
            assert_eq!(judged(spec, Fraction), Err(Refused::Needs("an int")), "{spec}");
            assert_eq!(judged(spec, Other), Err(Refused::Needs("an int")), "{spec}");
        }
        for spec in ["#x", "o", ",", "%", ".2d", ".1x", "5.2q", "x5", "c", "s"] {
            for kind in [Whole, Fraction, Other] {
                assert_eq!(judged(spec, kind), Err(Refused::NotAFormat), "`{spec}` {kind:?}");
            }
        }
    }

    #[test]
    fn the_words() {
        assert_eq!(words(".2", Refused::Decimals, "int"), "`.2` needs a float, but this is int. `.2f` writes any number with its decimals");
        assert_eq!(words("8.3", Refused::Decimals, "an int"), "`8.3` needs a float, but this is an int. `.3f` writes any number with its decimals");
        assert_eq!(words("#x", Refused::NotAFormat, "str"), "`#x` is not a format Zeno understands");
        assert_eq!(words("x", Refused::Needs("an int"), "str"), "`x` needs an int, but this is str");
    }

    #[test]
    fn a_wide_width_does_not_overflow() {
        assert_eq!(read("99999999999999999999999").map(|f| f.width), Some(usize::MAX));
    }

    #[test]
    fn a_width_or_digits_above_the_most_are_taken_by_no_value() {
        for kind in [Kind::Whole, Kind::Fraction, Kind::Other] {
            assert_eq!(judged("65535", kind), Ok(()));
            assert_eq!(judged(".65535", kind).ok(), judged(".2", kind).ok());
            for spec in ["65536", "1000000", "20000000000", "99999999999999999999", ".65536f", ".65536e", ".65536E", ".65536", "<05.20000000000"] {
                assert_eq!(judged(spec, kind), Err(Refused::TooLarge), "`{spec}` {kind:?}");
            }
        }
        assert_eq!(
            words("20000000000", Refused::TooLarge, "int"),
            "`20000000000` is wider than Zeno lays a value out: a width, and the digits after the point, are at most 65535"
        );
    }

    #[test]
    fn a_format_no_value_takes() {
        for spec in ["o", ".2d", ".1x", "5.2q", "20000000000"] {
            assert!(taken_by_none(&read(spec).unwrap()).is_some(), "{spec}");
        }
        for spec in ["", "5", "x", ".2", "+", ".2f", "<8"] {
            assert_eq!(taken_by_none(&read(spec).unwrap()), None, "{spec}");
        }
    }
}
