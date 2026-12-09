//! Whole numbers with a size: `u8`, `u16`, `u32`, `i8`, `i16`, `i32`.
//!
//! An `int` is 64 bits everywhere. These say that a value fits in fewer,
//! which matters where it is stored or sent: a field of an object, a
//! byte on a wire, a register. See docs/sized-ints.md.
//!
//! This file is the one place that knows what each size holds. The
//! checker, the interpreter and both compilers ask it.

/// One of the six sizes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Width {
    /// As it is written in a program: `u8`.
    pub name: &'static str,
    /// The name of its wrapping conversion: `u8.wrap`.
    pub wrap: &'static str,
    pub bits: u32,
    pub signed: bool,
}

pub const WIDTHS: [Width; 6] = [
    Width { name: "u8", wrap: "u8.wrap", bits: 8, signed: false },
    Width { name: "u16", wrap: "u16.wrap", bits: 16, signed: false },
    Width { name: "u32", wrap: "u32.wrap", bits: 32, signed: false },
    Width { name: "i8", wrap: "i8.wrap", bits: 8, signed: true },
    Width { name: "i16", wrap: "i16.wrap", bits: 16, signed: true },
    Width { name: "i32", wrap: "i32.wrap", bits: 32, signed: true },
];

/// `u1` to `u63`: a whole number of that many bits with no sign. The six
/// above are the ones every runtime has; the others are numbers an `int`
/// holds, which each engine checks and wraps by the number of bits, and
/// which the targets are given as plain code (decision 72.2). `u64` is
/// a type of its own (chapter 42), and not one of these.
const NAMES: [&str; 64] = ["u0", "u1", "u2", "u3", "u4", "u5", "u6", "u7", "u8", "u9", "u10", "u11", "u12", "u13", "u14", "u15", "u16", "u17", "u18", "u19", "u20", "u21", "u22", "u23", "u24", "u25", "u26", "u27", "u28", "u29", "u30", "u31", "u32", "u33", "u34", "u35", "u36", "u37", "u38", "u39", "u40", "u41", "u42", "u43", "u44", "u45", "u46", "u47", "u48", "u49", "u50", "u51", "u52", "u53", "u54", "u55", "u56", "u57", "u58", "u59", "u60", "u61", "u62", "u63"];
const WRAPS: [&str; 64] = ["u0.wrap", "u1.wrap", "u2.wrap", "u3.wrap", "u4.wrap", "u5.wrap", "u6.wrap", "u7.wrap", "u8.wrap", "u9.wrap", "u10.wrap", "u11.wrap", "u12.wrap", "u13.wrap", "u14.wrap", "u15.wrap", "u16.wrap", "u17.wrap", "u18.wrap", "u19.wrap", "u20.wrap", "u21.wrap", "u22.wrap", "u23.wrap", "u24.wrap", "u25.wrap", "u26.wrap", "u27.wrap", "u28.wrap", "u29.wrap", "u30.wrap", "u31.wrap", "u32.wrap", "u33.wrap", "u34.wrap", "u35.wrap", "u36.wrap", "u37.wrap", "u38.wrap", "u39.wrap", "u40.wrap", "u41.wrap", "u42.wrap", "u43.wrap", "u44.wrap", "u45.wrap", "u46.wrap", "u47.wrap", "u48.wrap", "u49.wrap", "u50.wrap", "u51.wrap", "u52.wrap", "u53.wrap", "u54.wrap", "u55.wrap", "u56.wrap", "u57.wrap", "u58.wrap", "u59.wrap", "u60.wrap", "u61.wrap", "u62.wrap", "u63.wrap"];

/// The size with this name, if it is one: `u8`, `u3`.
pub fn width(name: &str) -> Option<Width> {
    if let Some(width) = WIDTHS.iter().copied().find(|width| width.name == name) {
        return Some(width);
    }
    let digits = name.strip_prefix('u')?;
    // `u03` and `u+3` are names, not sizes.
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let bits: usize = digits.parse().ok().filter(|bits| (1..64).contains(bits))?;
    Some(Width { name: NAMES[bits], wrap: WRAPS[bits], bits: bits as u32, signed: false })
}

/// The size whose wrapping conversion has this name: `u8.wrap`.
pub fn wrapping(name: &str) -> Option<Width> {
    width(name.strip_suffix(".wrap")?)
}

impl Width {
    /// The smallest number it holds.
    pub fn min(self) -> i64 {
        if self.signed { -(1 << (self.bits - 1)) } else { 0 }
    }

    /// The largest number it holds.
    pub fn max(self) -> i64 {
        // Counted in u64s, so that `u63` (whose top is `int.max`) does
        // not pass the largest int on the way.
        if self.signed { (1 << (self.bits - 1)) - 1 } else { ((1u64 << self.bits) - 1) as i64 }
    }

    /// One of the six that every runtime has by name (`u8`, `i16`), and
    /// not a size of 72.2 that the targets are given as plain code.
    pub fn in_runtimes(self) -> bool {
        WIDTHS.contains(&self)
    }

    /// The bits a value of it can have: 7 for a `u3`.
    pub fn mask(self) -> i64 {
        ((1u64 << self.bits) - 1) as i64
    }

    pub fn holds(self, n: i64) -> bool {
        (self.min()..=self.max()).contains(&n)
    }

    /// What is said when a number does not fit.
    pub fn does_not_fit(self, n: impl std::fmt::Display) -> String {
        // "a u8" but "an i8", as they are said aloud.
        let article = if self.signed { "an" } else { "a" };
        format!("{n} does not fit in {article} {} ({} to {})", self.name, self.min(), self.max())
    }

    /// Keep the low bits of `n` and read them as this size. Nothing is
    /// checked: 300 as a `u8` is 44, and 200 as an `i8` is -56.
    pub fn wrap(self, n: i64) -> i64 {
        let low = n & self.mask();
        // In a signed size the top bit counts as minus.
        if self.signed && low > self.max() { low - (1 << self.bits) } else { low }
    }

    /// How many bits the type that holds it has: the next of 8, 16, 32
    /// and 64 (a `u3` is kept in a byte, a `u12` in two).
    pub fn held_in(self) -> u32 {
        match self.bits {
            0..=8 => 8,
            9..=16 => 16,
            17..=32 => 32,
            _ => 64,
        }
    }

    /// The C type that holds it in an object.
    pub fn c_type(self) -> String {
        format!("{}int{}_t", if self.signed { "" } else { "u" }, self.held_in())
    }

    /// The LLVM IR type that holds it in an object.
    pub fn ir_type(self) -> &'static str {
        match self.held_in() {
            8 => "i8",
            16 => "i16",
            32 => "i32",
            _ => "i64",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_size_knows_what_it_holds() {
        let ranges: Vec<(i64, i64)> = WIDTHS.iter().map(|width| (width.min(), width.max())).collect();
        assert_eq!(
            ranges,
            [(0, 255), (0, 65535), (0, 4294967295), (-128, 127), (-32768, 32767), (-2147483648, 2147483647)]
        );
        let u8 = width("u8").unwrap();
        assert!(u8.holds(0) && u8.holds(255) && !u8.holds(256) && !u8.holds(-1));
        assert_eq!(u8.does_not_fit(300), "300 does not fit in a u8 (0 to 255)");
        assert_eq!(width("i8").unwrap().does_not_fit(-129), "-129 does not fit in an i8 (-128 to 127)");
        assert!(width("u64").is_none());
    }

    #[test]
    fn a_size_of_any_number_of_bits_is_known_by_its_name() {
        let u3 = width("u3").unwrap();
        assert_eq!((u3.name, u3.wrap, u3.bits, u3.min(), u3.max(), u3.mask()), ("u3", "u3.wrap", 3, 0, 7, 7));
        assert_eq!(wrapping("u12.wrap"), width("u12"));
        assert_eq!(u3.does_not_fit(8), "8 does not fit in a u3 (0 to 7)");
        assert_eq!([u3.wrap(9), u3.wrap(-1), u3.wrap(7)], [1, 7, 7]);
        // `u63` reaches the largest int, and its sums do not pass it.
        let u63 = width("u63").unwrap();
        assert_eq!((u63.max(), u63.mask(), u63.wrap(-1)), (i64::MAX, i64::MAX, i64::MAX));
        assert_eq!(width("u1").unwrap().max(), 1);
        for name in ["u0", "u64", "u65", "u03", "u", "u+3", "i3", "u1000000000000000000000"] {
            assert_eq!(width(name), None, "{name}");
        }
        // What holds each: the next of 8, 16, 32 and 64 bits.
        let held: Vec<(String, &str)> = ["u1", "u8", "u9", "u16", "u17", "u32", "u33", "u63"]
            .iter()
            .map(|name| (width(name).unwrap().c_type(), width(name).unwrap().ir_type()))
            .collect();
        assert_eq!(
            held.iter().map(|(c, ir)| format!("{c} {ir}")).collect::<Vec<_>>(),
            ["uint8_t i8", "uint8_t i8", "uint16_t i16", "uint16_t i16", "uint32_t i32", "uint32_t i32", "uint64_t i64", "uint64_t i64"]
        );
        assert!(width("u8").unwrap().in_runtimes() && !u3.in_runtimes());
    }

    #[test]
    fn wrapping_keeps_the_low_bits() {
        let (u8, i8, i16, u32) = (width("u8").unwrap(), width("i8").unwrap(), width("i16").unwrap(), width("u32").unwrap());
        assert_eq!([u8.wrap(300), u8.wrap(-1), u8.wrap(255), u8.wrap(256)], [44, 255, 255, 0]);
        assert_eq!([i8.wrap(200), i8.wrap(127), i8.wrap(128), i8.wrap(-129)], [-56, 127, -128, 127]);
        assert_eq!([i16.wrap(0xFFFF), i16.wrap(0x8000), u32.wrap(-1)], [-1, -32768, 4294967295]);
        assert_eq!(wrapping("i16.wrap"), Some(i16));
        // A number that fits comes back as it went in.
        for width in WIDTHS {
            for n in [width.min(), -1, 0, 1, width.max()] {
                if width.holds(n) {
                    assert_eq!(width.wrap(n), n);
                }
            }
        }
    }
}
