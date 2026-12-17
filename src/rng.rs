//! Small deterministic random number generator (SplitMix64) and seed helpers.
//!
//! A hand-rolled generator keeps outputs stable across dependency upgrades:
//! the same seed always produces the same image.

/// SplitMix64 generator.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0, 1)`.
    #[inline]
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 * (1.0 / 16_777_216.0)
    }

    /// Uniform float in `[lo, hi)`.
    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }

    /// Uniform integer in `[lo, hi]` (inclusive). Returns `lo` when `hi < lo`.
    pub fn range_usize(&mut self, lo: usize, hi: usize) -> usize {
        if hi <= lo {
            return lo;
        }
        lo + (self.next_u64() % (hi - lo + 1) as u64) as usize
    }

    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }

    /// Standard normal sample (Box-Muller).
    pub fn gauss(&mut self) -> f32 {
        let u1 = self.f32().max(1e-7);
        let u2 = self.f32();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }

    /// Uniformly picks one element. Panics on an empty slice.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.range_usize(0, items.len() - 1)]
    }

    /// Picks one element with probability proportional to its weight.
    pub fn weighted<'a, T>(&mut self, items: &'a [(T, f32)]) -> &'a T {
        let total: f32 = items.iter().map(|(_, w)| w.max(0.0)).sum();
        let mut target = self.f32() * total;
        for (item, w) in items {
            target -= w.max(0.0);
            if target < 0.0 {
                return item;
            }
        }
        &items[items.len() - 1].0
    }

    /// A fresh seed that fits in a TOML integer (52 bits).
    pub fn seed(&mut self) -> u64 {
        self.next_u64() >> 12
    }
}

/// Derives an independent sub-seed from a seed and a salt (TOML-safe, 52 bits).
pub fn derive_seed(seed: u64, salt: u64) -> u64 {
    Rng::new(seed ^ salt.wrapping_mul(0xA24B_AED4_963E_E407)).seed()
}

/// 32-bit integer hash with good avalanche (lowbias32).
#[inline]
pub fn hash32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn ranges_hold() {
        let mut r = Rng::new(7);
        for _ in 0..10_000 {
            let f = r.f32();
            assert!((0.0..1.0).contains(&f));
            let u = r.range_usize(3, 5);
            assert!((3..=5).contains(&u));
        }
    }

    #[test]
    fn derived_seeds_fit_toml_and_differ() {
        let a = derive_seed(1, 1);
        let b = derive_seed(1, 2);
        assert_ne!(a, b);
        assert!(a < (1 << 52) && b < (1 << 52));
    }
}
