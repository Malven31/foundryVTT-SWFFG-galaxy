//! Colors and gradients.
//!
//! Colors are stored in *linear* RGB so lighting, glows and blending behave
//! physically. Configs read and write them as sRGB hex strings (`"#rrggbb"`).

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::ops::{Add, Mul};

/// Linear RGB color.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Color {
    pub const BLACK: Color = Color::new(0.0, 0.0, 0.0);
    pub const WHITE: Color = Color::new(1.0, 1.0, 1.0);

    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    pub const fn gray(v: f32) -> Self {
        Self::new(v, v, v)
    }

    /// From sRGB components in `[0, 1]`.
    pub fn from_srgb(r: f32, g: f32, b: f32) -> Self {
        Self::new(srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b))
    }

    /// To sRGB components (not clamped).
    #[inline]
    pub fn to_srgb(self) -> [f32; 3] {
        [linear_to_srgb(self.r), linear_to_srgb(self.g), linear_to_srgb(self.b)]
    }

    /// Parses `#rrggbb` or `#rgb` (the `#` is optional).
    pub fn hex(s: &str) -> Result<Self, String> {
        let h = s.trim().trim_start_matches('#');
        let err = || format!("invalid color '{s}', expected \"#rrggbb\"");
        if !h.is_ascii() {
            return Err(err());
        }
        let mut digits = [0u8; 3];
        for (i, d) in digits.iter_mut().enumerate() {
            *d = match h.len() {
                6 => u8::from_str_radix(&h[i * 2..i * 2 + 2], 16),
                3 => u8::from_str_radix(&h[i..i + 1], 16).map(|v| v * 17),
                _ => return Err(err()),
            }
            .map_err(|_| err())?;
        }
        let lut = srgb8_to_linear();
        Ok(Self::new(lut[digits[0] as usize], lut[digits[1] as usize], lut[digits[2] as usize]))
    }

    pub fn to_hex(self) -> String {
        let [r, g, b] = self.to_srgb();
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(r), q(g), q(b))
    }

    #[inline]
    pub fn lerp(self, o: Color, t: f32) -> Color {
        Color::new(
            self.r + (o.r - self.r) * t,
            self.g + (o.g - self.g) * t,
            self.b + (o.b - self.b) * t,
        )
    }

    #[inline]
    pub fn max_channel(self) -> f32 {
        self.r.max(self.g).max(self.b)
    }

    /// Hue shift (degrees), saturation and brightness multipliers, applied in
    /// sRGB/HSV space so results match what an artist expects.
    pub fn adjusted(self, hue_shift: f32, saturation: f32, brightness: f32) -> Color {
        if hue_shift == 0.0 && saturation == 1.0 && brightness == 1.0 {
            return self;
        }
        let [r, g, b] = self.to_srgb();
        let (h, s, v) = rgb_to_hsv(r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
        let (r, g, b) = hsv_to_rgb(
            (h + hue_shift / 360.0).rem_euclid(1.0),
            (s * saturation).clamp(0.0, 1.0),
            (v * brightness).clamp(0.0, 1.0),
        );
        Color::from_srgb(r, g, b)
    }
}

impl Add for Color {
    type Output = Color;
    #[inline]
    fn add(self, o: Color) -> Color {
        Color::new(self.r + o.r, self.g + o.g, self.b + o.b)
    }
}

impl Mul<f32> for Color {
    type Output = Color;
    #[inline]
    fn mul(self, s: f32) -> Color {
        Color::new(self.r * s, self.g * s, self.b * s)
    }
}

impl Mul<Color> for Color {
    type Output = Color;
    #[inline]
    fn mul(self, o: Color) -> Color {
        Color::new(self.r * o.r, self.g * o.g, self.b * o.b)
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Color::hex(&s).map_err(serde::de::Error::custom)
    }
}

/// [`srgb_to_linear`] of each 8-bit value (`v / 255`), worked out once:
/// colors are parsed by the thousand when systems are generated.
fn srgb8_to_linear() -> &'static [f32; 256] {
    static LUT: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| std::array::from_fn(|v| srgb_to_linear(v as f32 / 255.0)))
}

#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h6 = h * 6.0;
    let i = h6.floor();
    let f = h6 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

/// A color gradient made of `(position, color)` stops, positions in `[0, 1]`.
///
/// In TOML it is written either as stops, `[[0.0, "#000000"], [1.0, "#ffffff"]]`,
/// or as a plain list of evenly spaced colors, `["#000000", "#ffffff"]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    stops: Vec<(f32, Color)>,
}

impl Gradient {
    pub fn new(mut stops: Vec<(f32, Color)>) -> Self {
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self { stops }
    }

    /// Builds a gradient from hex stops. Panics on invalid colors: only meant
    /// for built-in presets.
    pub fn from_hex(stops: &[(f32, &str)]) -> Self {
        Self::new(
            stops
                .iter()
                .map(|&(t, h)| (t, Color::hex(h).expect("valid built-in color")))
                .collect(),
        )
    }

    /// Evenly spaced colors.
    pub fn even(colors: &[Color]) -> Self {
        let n = colors.len();
        let stops = colors
            .iter()
            .enumerate()
            .map(|(i, &c)| (if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 }, c))
            .collect();
        Self::new(stops)
    }

    pub fn stops(&self) -> &[(f32, Color)] {
        &self.stops
    }

    pub fn sample(&self, t: f32) -> Color {
        match self.stops.as_slice() {
            [] => Color::BLACK,
            [only] => only.1,
            stops => {
                if t <= stops[0].0 {
                    return stops[0].1;
                }
                for w in stops.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if t <= b.0 {
                        let span = b.0 - a.0;
                        let f = if span > 0.0 { (t - a.0) / span } else { 1.0 };
                        return a.1.lerp(b.1, f);
                    }
                }
                stops[stops.len() - 1].1
            }
        }
    }

    pub fn adjusted(&self, hue_shift: f32, saturation: f32, brightness: f32) -> Gradient {
        Gradient {
            stops: self
                .stops
                .iter()
                .map(|&(t, c)| (t, c.adjusted(hue_shift, saturation, brightness)))
                .collect(),
        }
    }

    /// Precomputed lookup table for fast sampling in hot loops.
    pub fn ramp(&self) -> Ramp {
        Ramp {
            lut: (0..RAMP_SIZE)
                .map(|i| self.sample(i as f32 / (RAMP_SIZE - 1) as f32))
                .collect(),
        }
    }
}

impl Serialize for Gradient {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.stops.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Gradient {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Stops(Vec<(f32, Color)>),
            Colors(Vec<Color>),
        }
        let g = match Repr::deserialize(d)? {
            Repr::Stops(s) => Gradient::new(s),
            Repr::Colors(c) => Gradient::even(&c),
        };
        if g.stops.is_empty() {
            return Err(serde::de::Error::custom("a gradient needs at least one color"));
        }
        Ok(g)
    }
}

const RAMP_SIZE: usize = 256;

/// Lookup-table version of a [`Gradient`].
#[derive(Clone, Debug)]
pub struct Ramp {
    lut: Vec<Color>,
}

impl Ramp {
    #[inline]
    pub fn sample(&self, t: f32) -> Color {
        let x = t.clamp(0.0, 1.0) * (RAMP_SIZE - 1) as f32;
        let i = (x as usize).min(RAMP_SIZE - 2);
        self.lut[i].lerp(self.lut[i + 1], x - i as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        for h in ["#000000", "#ffffff", "#f6d67a", "#123456", "#5465c9"] {
            assert_eq!(Color::hex(h).unwrap().to_hex(), h);
        }
        assert_eq!(Color::hex("#fff").unwrap().to_hex(), "#ffffff");
        assert!(Color::hex("#ggg000").is_err());
        assert!(Color::hex("#12345").is_err());
    }

    #[test]
    fn gradient_sampling() {
        let g = Gradient::from_hex(&[(0.0, "#000000"), (1.0, "#ffffff")]);
        assert_eq!(g.sample(-1.0), Color::BLACK);
        assert_eq!(g.sample(2.0), Color::WHITE);
        let mid = g.sample(0.5);
        assert!((mid.r - 0.5).abs() < 1e-6);
        let r = g.ramp();
        assert!((r.sample(0.5).r - 0.5).abs() < 0.01);
    }

    #[test]
    fn gradient_deserializes_both_forms() {
        #[derive(Deserialize)]
        struct T {
            a: Gradient,
            b: Gradient,
        }
        let t: T = toml::from_str("a = [[0, \"#000000\"], [1.0, \"#ffffff\"]]\nb = [\"#ff0000\", \"#00ff00\", \"#0000ff\"]").unwrap();
        assert_eq!(t.a.stops().len(), 2);
        assert_eq!(t.b.stops().len(), 3);
        assert_eq!(t.b.stops()[1].0, 0.5);
    }

    #[test]
    fn hue_shift_rotates() {
        let red = Color::hex("#ff0000").unwrap();
        assert_eq!(red.adjusted(120.0, 1.0, 1.0).to_hex(), "#00ff00");
        assert_eq!(red.adjusted(0.0, 1.0, 1.0), red);
    }
}
