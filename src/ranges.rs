//! What an expression can come to: the smallest and the largest whole
//! number it may be, when the build can see them (decision 106).
//!
//! A checked build tests what could go wrong: an int sum that passes the
//! largest int, a shift by a count outside 0 to 63, a number that does
//! not fit the sized type it is made into. Where the build can see that
//! it cannot go wrong, the test is not written. A `u32` plus a `u32` is
//! below 2^33, and no int sum of such things can pass 2^63; `x >> 7`
//! shifts by 7; `u32(crc ^ byte)` of a u32 and a u8 is a u32.
//!
//! A range is worked out from the leaves up, and only from what cannot
//! change between being seen and being used:
//!
//! - a written whole number is itself;
//! - a value of a sized type (u8 ... i32, a name, an item of a list, a
//!   field, what a function gives) holds only that type's numbers: every
//!   value given to such a place was fitted or refused;
//! - `+ - *`, a shift by a count with a range, `& | ^ ~`, `%` by a number
//!   above 0, `int( )` of one, are worked out from the ranges of their
//!   sides, in 128 bits, so that no step of the working can itself pass
//!   its room.
//!
//! Anything else has no range, and every test on it stays.
//!
//! The checker asks for the range of each expression as it types it
//! (`Checker::range_here`), and notes in `Types` the tests that cannot
//! fire (`Types::never_fails`). Both emitters read that one answer.

/// The smallest and the largest number something may be, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub low: i128,
    pub high: i128,
}

/// What an int is in a build: 64 bits with a sign.
pub const INT: Range = Range { low: i64::MIN as i128, high: i64::MAX as i128 };

impl Range {
    pub fn new(low: i128, high: i128) -> Range {
        Range { low: low.min(high), high: low.max(high) }
    }

    pub fn one(n: i128) -> Range {
        Range { low: n, high: n }
    }

    /// The numbers of a sized type of `bits` bits.
    pub fn sized(bits: u32, signed: bool) -> Range {
        match signed {
            true => Range { low: -(1i128 << (bits - 1)), high: (1i128 << (bits - 1)) - 1 },
            false => Range { low: 0, high: (1i128 << bits) - 1 },
        }
    }

    /// Every number of `self` is one of `other`'s.
    pub fn inside(&self, other: Range) -> bool {
        self.low >= other.low && self.high <= other.high
    }

    /// No number of it passes an int.
    pub fn an_int(&self) -> bool {
        self.inside(INT)
    }

    /// The range of a result, from the four corners of the two sides.
    /// `+ - *` are monotonic in each side, so the corners hold the least
    /// and the most. None when a corner does not fit 128 bits: such a
    /// range would not fit an int either.
    fn corners(a: Range, b: Range, op: fn(i128, i128) -> Option<i128>) -> Option<Range> {
        let all = [op(a.low, b.low)?, op(a.low, b.high)?, op(a.high, b.low)?, op(a.high, b.high)?];
        Some(Range { low: *all.iter().min()?, high: *all.iter().max()? })
    }

    pub fn add(a: Range, b: Range) -> Option<Range> {
        Range::corners(a, b, i128::checked_add)
    }

    pub fn sub(a: Range, b: Range) -> Option<Range> {
        Range::corners(a, b, i128::checked_sub)
    }

    pub fn mul(a: Range, b: Range) -> Option<Range> {
        Range::corners(a, b, i128::checked_mul)
    }

    /// `-x`.
    pub fn neg(a: Range) -> Range {
        Range { low: -a.high, high: -a.low }
    }

    /// `~x`, which is `-x - 1`.
    pub fn not(a: Range) -> Range {
        Range { low: -a.high - 1, high: -a.low - 1 }
    }

    /// `x << n`, for a count from 0 to 63: `x` times 2^n, monotonic in
    /// both for a count that is not below 0.
    pub fn shl(a: Range, count: Range) -> Option<Range> {
        if !count.inside(Range::new(0, 63)) {
            return None;
        }
        Range::corners(a, count, |x, n| x.checked_mul(1i128 << n))
    }

    /// `x >> n`, rounding down, for a count from 0 to 63.
    pub fn shr(a: Range, count: Range) -> Option<Range> {
        if !count.inside(Range::new(0, 63)) {
            return None;
        }
        Range::corners(a, count, |x, n| Some(x >> n))
    }

    /// `x & y`. Of two numbers not below 0, neither is passed; and one
    /// side not below 0 keeps the result from 0 to it, whatever the other.
    pub fn and(a: Range, b: Range) -> Range {
        match (a.low >= 0, b.low >= 0) {
            (true, true) => Range { low: 0, high: a.high.min(b.high) },
            (true, false) => Range { low: 0, high: a.high },
            (false, true) => Range { low: 0, high: b.high },
            (false, false) => Range::bits_of(a, b),
        }
    }

    /// `x | y` and `x ^ y`: within the bits the two take.
    pub fn or(a: Range, b: Range) -> Range {
        Range::bits_of(a, b)
    }

    /// The numbers of as many bits as the larger of two ranges needs:
    /// from 0 to 2^k - 1 when neither goes below 0, and from -2^k to
    /// 2^k - 1 otherwise. `| ^ &` of two such numbers stays inside.
    fn bits_of(a: Range, b: Range) -> Range {
        let most = [a.low, a.high, b.low, b.high].iter().map(|n| if *n < 0 { !*n } else { *n }).max().unwrap_or(0);
        let bits = 128 - most.leading_zeros();
        let top = if bits >= 127 { i128::MAX } else { (1i128 << bits) - 1 };
        match a.low >= 0 && b.low >= 0 {
            true => Range { low: 0, high: top },
            false => Range { low: -top - 1, high: top },
        }
    }

    /// `x % m`, for an `m` above 0: from 0 to one less than the most `m`
    /// may be, as `%` takes the sign of its right side (it pairs with
    /// `//`).
    pub fn rem(a: Range, m: Range) -> Option<Range> {
        if m.low <= 0 {
            return None;
        }
        if a.low >= 0 && a.high < m.low {
            return Some(a);
        }
        Some(Range { low: 0, high: m.high - 1 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32() -> Range {
        Range::sized(32, false)
    }

    #[test]
    fn sums_of_sized_numbers_fit_an_int() {
        let sum = Range::add(Range::add(u32(), u32()).unwrap(), u32()).unwrap();
        assert_eq!(sum, Range::new(0, 3 * 4294967295));
        assert!(sum.an_int());
        // A u32 times a u32 times a u32 does not.
        let cube = Range::mul(Range::mul(u32(), u32()).unwrap(), u32()).unwrap();
        assert!(!cube.an_int());
        assert_eq!(Range::sub(Range::sized(8, false), Range::sized(8, true)).unwrap(), Range::new(-127, 383));
    }

    #[test]
    fn shifts_by_a_count_from_0_to_63() {
        assert_eq!(Range::shl(u32(), Range::one(25)).unwrap(), Range::new(0, 4294967295 << 25));
        assert!(Range::shl(u32(), Range::one(25)).unwrap().an_int());
        assert!(!Range::shl(u32(), Range::one(32)).unwrap().an_int());
        assert_eq!(Range::shl(u32(), Range::one(64)), None);
        assert_eq!(Range::shr(u32(), Range::one(7)).unwrap(), Range::new(0, 4294967295 >> 7));
        assert_eq!(Range::shr(Range::new(-9, 9), Range::new(0, 1)).unwrap(), Range::new(-9, 9));
        assert_eq!(Range::shr(Range::new(-9, 9), Range::one(-1)), None);
    }

    #[test]
    fn bits_stay_in_the_bits_they_take() {
        assert_eq!(Range::and(u32(), Range::one(15)), Range::new(0, 15));
        assert_eq!(Range::and(Range::not(u32()), u32()), Range::new(0, 4294967295));
        assert_eq!(Range::or(u32(), Range::sized(8, false)), Range::new(0, 4294967295));
        assert_eq!(Range::or(Range::new(0, 4), Range::new(0, 9)), Range::new(0, 15));
        assert_eq!(Range::or(Range::new(-1, 0), Range::new(0, 9)), Range::new(-16, 15));
        assert_eq!(Range::not(u32()), Range::new(-4294967296, -1));
        assert_eq!(Range::rem(Range::new(-100, 100), Range::one(64)).unwrap(), Range::new(0, 63));
        assert_eq!(Range::rem(Range::new(3, 9), Range::one(64)).unwrap(), Range::new(3, 9));
        assert_eq!(Range::rem(u32(), Range::new(0, 3)), None);
    }
}
