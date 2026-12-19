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

const ONSETS: &[(&str, f32)] = &[
    ("b", 1.0),
    ("br", 0.4),
    ("ch", 0.5),
    ("d", 1.0),
    ("dr", 0.5),
    ("f", 0.6),
    ("g", 0.8),
    ("gh", 0.3),
    ("gr", 0.3),
    ("h", 0.6),
    ("j", 0.5),
    ("k", 1.0),
    ("kr", 0.3),
    ("l", 1.0),
    ("m", 1.0),
    ("n", 1.0),
    ("p", 0.7),
    ("pl", 0.3),
    ("r", 1.0),
    ("s", 1.0),
    ("sh", 0.3),
    ("st", 0.4),
    ("t", 1.0),
    ("th", 0.4),
    ("tr", 0.4),
    ("v", 0.8),
    ("z", 0.5),
    ("y", 0.3),
    ("x", 0.15),
];
/// Inside a name: single consonants only, so no cluster piles up.
const MID_ONSETS: &[(&str, f32)] = &[
    ("b", 0.8),
    ("d", 1.0),
    ("f", 0.4),
    ("g", 0.6),
    ("h", 0.3),
    ("j", 0.3),
    ("k", 0.8),
    ("l", 1.2),
    ("m", 1.0),
    ("n", 1.2),
    ("p", 0.5),
    ("r", 1.2),
    ("s", 1.0),
    ("t", 1.0),
    ("v", 0.7),
    ("z", 0.3),
];
const MID_CODAS: &[(&str, f32)] = &[("n", 1.0), ("r", 1.0), ("l", 0.8), ("s", 0.6), ("m", 0.3)];
const VOWELS: &[(&str, f32)] = &[
    ("a", 3.0),
    ("e", 2.2),
    ("i", 1.8),
    ("o", 2.0),
    ("u", 1.2),
    ("y", 0.3),
    ("aa", 0.25),
    ("ae", 0.2),
    ("ai", 0.3),
    ("ea", 0.2),
    ("ia", 0.4),
    ("io", 0.3),
    ("ou", 0.25),
];
const CODAS: &[(&str, f32)] = &[
    ("", 5.0),
    ("n", 1.4),
    ("nn", 0.3),
    ("r", 1.4),
    ("rr", 0.2),
    ("l", 1.0),
    ("ll", 0.4),
    ("s", 1.0),
    ("ss", 0.3),
    ("th", 0.3),
    ("x", 0.2),
    ("k", 0.5),
    ("d", 0.6),
    ("m", 0.4),
    ("nt", 0.3),
    ("st", 0.3),
    ("sh", 0.2),
];

/// A world name in the manner of Star Wars planets ("Ohann", "Muscave",
/// "Nabatu", "Avirandel"): one to three syllables, consonant clusters only
/// at the start and the end, at most 10 letters, no letter three times in a
/// row.
pub fn world_name(rng: &mut Rng) -> String {
    loop {
        let syllables = *rng.weighted(&[(1usize, 0.15), (2, 0.6), (3, 0.25)]);
        let mut s = String::new();
        for i in 0..syllables {
            let last = i + 1 == syllables;
            // A vowel may open the name ("Ohann", "Ulabos").
            if i == 0 {
                if rng.chance(0.8) {
                    s.push_str(rng.weighted(ONSETS));
                }
            } else {
                s.push_str(rng.weighted(MID_ONSETS));
            }
            // Double vowels only in the first syllable ("Ohann", "Raisa").
            if i == 0 {
                s.push_str(rng.weighted(VOWELS));
            } else {
                s.push_str(rng.weighted(&VOWELS[..6]));
            }
            if syllables == 1 {
                // A one-syllable name needs its closing consonant ("Drall").
                s.push_str(rng.weighted(&CODAS[1..]));
            } else if last {
                s.push_str(rng.weighted(CODAS));
            } else if syllables == 2 && rng.chance(0.3) {
                s.push_str(rng.weighted(MID_CODAS));
            }
        }
        if (4..=10).contains(&s.len()) && !tripled(&s) {
            let mut c = s.chars();
            let first = c.next().expect("not empty").to_uppercase();
            return first.chain(c).collect();
        }
    }
}

fn tripled(s: &str) -> bool {
    let b = s.as_bytes();
    b.windows(3).any(|w| w[0] == w[1] && w[1] == w[2])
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
    fn world_names_are_short_readable_and_deterministic() {
        let mut rng = Rng::new(7);
        let names: Vec<String> = (0..300).map(|_| world_name(&mut rng)).collect();
        for n in &names {
            assert!((4..=10).contains(&n.len()), "{n}");
            assert!(n.chars().next().unwrap().is_uppercase(), "{n}");
            assert!(!tripled(&n.to_lowercase()), "{n}");
        }
        assert_eq!(world_name(&mut Rng::new(42)), world_name(&mut Rng::new(42)));
        // Varied: few repeats in 300.
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert!(unique.len() > 280, "{} unique", unique.len());
    }

    #[test]
    #[ignore = "prints a sample of names: cargo test world_name_sample -- --ignored --nocapture"]
    fn world_name_sample() {
        let mut rng = Rng::new(2026);
        let names: Vec<String> = (0..60).map(|_| world_name(&mut rng)).collect();
        println!("{}", names.join(", "));
    }

    #[test]
    fn names_are_capitalized_and_deterministic() {
        let a = name(&mut Rng::new(3));
        let b = name(&mut Rng::new(3));
        assert_eq!(a, b);
        assert!(a.chars().next().unwrap().is_uppercase());
    }
}
