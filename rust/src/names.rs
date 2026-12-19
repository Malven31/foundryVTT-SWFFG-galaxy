//! Pronounceable random names and roman numerals.

use crate::rng::Rng;

const START: &[&str] = &[
    "Er", "Ka", "Tal", "Vor", "Sel", "Mir", "Dra", "Ost", "Bel", "Cor", "Xan", "Ith", "Nor", "Pha", "Ry", "Zan", "Ael",
    "Tor", "Gal", "Ves", "Qua", "Lun", "Ser", "Hal", "Ny", "Oro",
];
const MID: &[&str] = &["ia", "an", "or", "ae", "en", "il", "ar", "u", "o", "e", "a", "is", "ul", "ira"];
const END: &[&str] = &[
    "du", "nna", "rin", "thos", "lon", "ria", "x", "dar", "mos", "nis", "ra", "ven", "ka", "lia", "th", "nor", "sus",
    "tine",
];

/// A random name such as "Talornis" or "Kadu".
pub fn name(rng: &mut Rng) -> String {
    let mut s = String::from(*rng.pick(START));
    if rng.chance(0.55) {
        s.push_str(rng.pick(MID));
    }
    s.push_str(rng.pick(END));
    s
}

/// Roman numeral for `n` (1..=3999); other values fall back to decimal.
pub fn roman(n: usize) -> String {
    if n == 0 || n > 3999 {
        return n.to_string();
    }
    const TABLE: [(usize, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut n = n;
    let mut out = String::new();
    for (value, sym) in TABLE {
        while n >= value {
            out.push_str(sym);
            n -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roman_numerals() {
        assert_eq!(roman(1), "I");
        assert_eq!(roman(4), "IV");
        assert_eq!(roman(9), "IX");
        assert_eq!(roman(14), "XIV");
        assert_eq!(roman(0), "0");
    }

    #[test]
    fn names_are_capitalized_and_deterministic() {
        let a = name(&mut Rng::new(3));
        let b = name(&mut Rng::new(3));
        assert_eq!(a, b);
        assert!(a.chars().next().unwrap().is_uppercase());
    }
}
