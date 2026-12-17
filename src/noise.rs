//! Seeded 3D gradient noise (improved Perlin), fractal sums, domain warping
//! and a crater field.
//!
//! Everything samples 3D space, so equirectangular textures (which sample
//! points on the unit sphere) are seamless at the date line and at the poles.

use crate::math::{lerp, Vec3};
use crate::rng::{hash32, Rng};

/// Offset applied between octaves so successive octaves do not share lattice
/// points (which would create visible artifacts near the origin).
const OCTAVE_SHIFT: Vec3 = Vec3::new(17.13, -9.71, 5.37);

/// A seeded noise source.
#[derive(Clone)]
pub struct Noise {
    perm: [u8; 512],
    seed: u32,
}

impl Noise {
    pub fn new(seed: u64) -> Self {
        let mut p: [u8; 256] = std::array::from_fn(|i| i as u8);
        let mut rng = Rng::new(seed);
        for i in (1..256).rev() {
            let j = (rng.next_u64() % (i as u64 + 1)) as usize;
            p.swap(i, j);
        }
        let perm = std::array::from_fn(|i| p[i & 255]);
        Self {
            perm,
            seed: (seed ^ (seed >> 32)) as u32,
        }
    }

    /// Improved Perlin noise, roughly in `[-1, 1]` (typically within ±0.6).
    #[inline]
    pub fn perlin(&self, p: Vec3) -> f32 {
        let (fx, fy, fz) = (p.x.floor(), p.y.floor(), p.z.floor());
        let xi = (fx as i32 & 255) as usize;
        let yi = (fy as i32 & 255) as usize;
        let zi = (fz as i32 & 255) as usize;
        let (x, y, z) = (p.x - fx, p.y - fy, p.z - fz);
        let (u, v, w) = (fade(x), fade(y), fade(z));

        let pm = |i: usize| self.perm[i & 511] as usize;
        let a = pm(xi) + yi;
        let aa = pm(a) + zi;
        let ab = pm(a + 1) + zi;
        let b = pm(xi + 1) + yi;
        let ba = pm(b) + zi;
        let bb = pm(b + 1) + zi;
        let g = |i: usize| self.perm[i & 511];

        let (x1, y1, z1) = (x - 1.0, y - 1.0, z - 1.0);
        lerp(
            lerp(
                lerp(grad(g(aa), x, y, z), grad(g(ba), x1, y, z), u),
                lerp(grad(g(ab), x, y1, z), grad(g(bb), x1, y1, z), u),
                v,
            ),
            lerp(
                lerp(grad(g(aa + 1), x, y, z1), grad(g(ba + 1), x1, y, z1), u),
                lerp(grad(g(ab + 1), x, y1, z1), grad(g(bb + 1), x1, y1, z1), u),
                v,
            ),
            w,
        )
    }

    /// Fractal Brownian motion, normalized by the amplitude sum (≈ `[-0.6, 0.6]`).
    pub fn fbm(&self, p: Vec3, octaves: u32, lacunarity: f32, gain: f32) -> f32 {
        let mut sum = 0.0;
        let mut amp = 1.0;
        let mut norm = 0.0;
        let mut q = p;
        for _ in 0..octaves.max(1) {
            sum += amp * self.perlin(q);
            norm += amp;
            amp *= gain;
            q = q * lacunarity + OCTAVE_SHIFT;
        }
        sum / norm
    }

    /// Ridged multifractal in `[0, 1]`: sharp crests, good for mountains,
    /// ice cracks and nebula filaments.
    pub fn ridged(&self, p: Vec3, octaves: u32, lacunarity: f32, gain: f32) -> f32 {
        let mut sum = 0.0;
        let mut amp = 1.0;
        let mut norm = 0.0;
        let mut weight = 1.0;
        let mut q = p;
        for _ in 0..octaves.max(1) {
            let mut n = (1.0 - self.perlin(q).abs() * 1.6).max(0.0);
            n *= n;
            n *= weight;
            weight = (n * 2.0).clamp(0.0, 1.0);
            sum += n * amp;
            norm += amp;
            amp *= gain;
            q = q * lacunarity + OCTAVE_SHIFT;
        }
        sum / norm
    }

    /// Domain warp: displaces `p` by a vector noise field of the given strength.
    pub fn warp(&self, p: Vec3, strength: f32, octaves: u32) -> Vec3 {
        if strength <= 0.0 {
            return p;
        }
        let dx = self.fbm(p + Vec3::new(5.2, 1.3, 7.7), octaves, 2.0, 0.5);
        let dy = self.fbm(p + Vec3::new(1.7, 9.2, 3.4), octaves, 2.0, 0.5);
        let dz = self.fbm(p + Vec3::new(8.3, 2.8, 4.1), octaves, 2.0, 0.5);
        p + Vec3::new(dx, dy, dz) * strength
    }

    /// Crater field on a jittered 3D grid: each cell holds a crater with
    /// probability `density`. Returns a height offset (bowls negative, rims
    /// positive), scaled by crater size. `p` must already be scaled.
    pub fn craters(&self, p: Vec3, density: f32) -> f32 {
        let (cx, cy, cz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        let mut h = 0.0;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (ix, iy, iz) = (cx + dx, cy + dy, cz + dz);
                    let h0 = self.hash3(ix, iy, iz);
                    if unit(h0) >= density {
                        continue;
                    }
                    let h1 = hash32(h0 ^ 0x68E3_1DA4);
                    let h2 = hash32(h1 ^ 0xB529_7A4D);
                    let h3 = hash32(h2 ^ 0x1B56_C4E9);
                    let h4 = hash32(h3 ^ 0x7F4A_7C15);
                    let center = Vec3::new(
                        ix as f32 + unit(h1),
                        iy as f32 + unit(h2),
                        iz as f32 + unit(h3),
                    );
                    // Mostly small craters, a few large ones.
                    let r = 0.12 + 0.33 * unit(h4) * unit(h4);
                    let d2 = (p - center).length_squared();
                    let reach = r * 1.6;
                    if d2 >= reach * reach {
                        continue;
                    }
                    h += crater_profile(d2.sqrt() / r) * r;
                }
            }
        }
        h
    }

    /// Nearest point of a jittered 3D grid (cellular / Worley noise): its
    /// center, the distances to the nearest and second-nearest points, and a
    /// hash for per-cell randomness. `p` must already be scaled.
    pub fn cells(&self, p: Vec3) -> Cell {
        let mut best = Cell {
            center: p,
            d1: f32::INFINITY,
            d2: f32::INFINITY,
            hash: 0,
        };
        self.neighbors(p, |c| {
            if c.d1 < best.d1 {
                best = Cell { d2: best.d1, ..c };
            } else if c.d1 < best.d2 {
                best.d2 = c.d1;
            }
        });
        best
    }

    /// Visits the points of the 27 cells around `p`, as [`Noise::cells`]
    /// sees them (`d1` = distance to `p`, `d2` unset): every point within
    /// one unit of `p` is among them. `p` must already be scaled.
    #[inline]
    pub fn neighbors(&self, p: Vec3, mut visit: impl FnMut(Cell)) {
        let (cx, cy, cz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (ix, iy, iz) = (cx + dx, cy + dy, cz + dz);
                    let h0 = self.hash3(ix, iy, iz);
                    let h1 = hash32(h0 ^ 0x68E3_1DA4);
                    let h2 = hash32(h1 ^ 0xB529_7A4D);
                    let center = Vec3::new(ix as f32 + unit(h0), iy as f32 + unit(h1), iz as f32 + unit(h2));
                    visit(Cell {
                        center,
                        d1: (p - center).length(),
                        d2: f32::INFINITY,
                        hash: hash32(h2 ^ 0x1B56_C4E9),
                    });
                }
            }
        }
    }

    /// Visits the points of [`Noise::cells`] within `reach` (below 1) of
    /// `p`, skipping the cells too far to hold one (`d1` = squared distance
    /// to `p` here, `d2` unset). `p` must already be scaled.
    #[inline]
    pub fn points_near(&self, p: Vec3, reach: f32, mut visit: impl FnMut(Cell)) {
        let (fx, fy, fz) = (p.x.floor(), p.y.floor(), p.z.floor());
        let span = |o: f32| (if o < reach { -1 } else { 0 }, if o > 1.0 - reach { 1 } else { 0 });
        let ((x0, x1), (y0, y1), (z0, z1)) = (span(p.x - fx), span(p.y - fy), span(p.z - fz));
        let (cx, cy, cz) = (fx as i32, fy as i32, fz as i32);
        let r2 = reach * reach;
        for dz in z0..=z1 {
            for dy in y0..=y1 {
                for dx in x0..=x1 {
                    let (ix, iy, iz) = (cx + dx, cy + dy, cz + dz);
                    let h0 = self.hash3(ix, iy, iz);
                    let h1 = hash32(h0 ^ 0x68E3_1DA4);
                    let h2 = hash32(h1 ^ 0xB529_7A4D);
                    let center = Vec3::new(ix as f32 + unit(h0), iy as f32 + unit(h1), iz as f32 + unit(h2));
                    let d = (p - center).length_squared();
                    if d < r2 {
                        visit(Cell {
                            center,
                            d1: d,
                            d2: f32::INFINITY,
                            hash: hash32(h2 ^ 0x1B56_C4E9),
                        });
                    }
                }
            }
        }
    }

    /// A number in `[0, 1)` for an integer lattice point (`k` picks which).
    #[inline]
    pub fn lattice(&self, x: i32, y: i32, z: i32, k: u32) -> f32 {
        unit(hash32(self.hash3(x, y, z) ^ k.wrapping_mul(0x9E37_79B9)))
    }

    #[inline]
    fn hash3(&self, x: i32, y: i32, z: i32) -> u32 {
        hash32(
            self.seed
                ^ (x as u32).wrapping_mul(0x8DA6_B343)
                ^ (y as u32).wrapping_mul(0xD816_3841)
                ^ (z as u32).wrapping_mul(0xCB1A_B31F),
        )
    }
}

/// One cell of [`Noise::cells`].
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub center: Vec3,
    pub d1: f32,
    pub d2: f32,
    pub hash: u32,
}

impl Cell {
    /// A number in `[0, 1)` drawn from the cell's hash (`k` picks which).
    #[inline]
    pub fn rand(&self, k: u32) -> f32 {
        unit(hash32(self.hash ^ k.wrapping_mul(0x9E37_79B9)))
    }
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn grad(hash: u8, x: f32, y: f32, z: f32) -> f32 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
}

#[inline]
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Radial crater profile for `d` = distance / radius: a flat-floored bowl with
/// a raised rim that fades out by `d = 1.6`.
#[inline]
fn crater_profile(d: f32) -> f32 {
    let bowl = if d < 1.0 { (d * d - 1.0).max(-0.75) } else { 0.0 };
    let k = (d - 1.0) / 0.22;
    bowl + 0.3 * (-k * k).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_seed_dependent() {
        let a = Noise::new(1);
        let b = Noise::new(1);
        let c = Noise::new(2);
        let p = Vec3::new(1.3, -2.7, 0.4);
        assert_eq!(a.perlin(p), b.perlin(p));
        assert_ne!(a.fbm(p, 5, 2.0, 0.5), c.fbm(p, 5, 2.0, 0.5));
    }

    #[test]
    fn perlin_range() {
        let n = Noise::new(3);
        let mut rng = Rng::new(9);
        for _ in 0..20_000 {
            let p = Vec3::new(rng.range(-50.0, 50.0), rng.range(-50.0, 50.0), rng.range(-50.0, 50.0));
            let v = n.perlin(p);
            assert!((-1.1..=1.1).contains(&v), "{v}");
            let r = n.ridged(p, 5, 2.0, 0.5);
            assert!((0.0..=1.0).contains(&r), "{r}");
        }
    }

    #[test]
    fn crater_field_has_bowls() {
        let n = Noise::new(5);
        let mut rng = Rng::new(1);
        let mut min = 0.0f32;
        for _ in 0..5_000 {
            let p = Vec3::new(rng.range(0.0, 20.0), rng.range(0.0, 20.0), rng.range(0.0, 20.0));
            min = min.min(n.craters(p, 0.8));
        }
        assert!(min < -0.05);
    }
}
