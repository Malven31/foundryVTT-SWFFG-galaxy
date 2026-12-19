//! Text rendering for titles and labels (TrueType/OpenType via ab_glyph).

use ab_glyph::{point, Font, FontVec, Glyph, PxScale, ScaleFont, VariableFont};
use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};

use crate::canvas::Canvas;
use crate::color::Color;

pub struct TextRenderer {
    font: FontVec,
    pub path: PathBuf,
}

/// System fonts tried when no font is configured, in order of preference.
/// Bahnschrift (Windows) is a variable DIN-like face close to the reference.
fn default_fonts() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(windows) {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let fonts = Path::new(&windir).join("Fonts");
        for f in ["bahnschrift.ttf", "segoeuib.ttf", "arialbd.ttf", "calibrib.ttf"] {
            out.push(fonts.join(f));
        }
    }
    for f in [
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/Library/Fonts/Arial Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    ] {
        out.push(PathBuf::from(f));
    }
    out
}

impl TextRenderer {
    /// Loads `path`, or else the first available system font. Returns
    /// `Ok(None)` when no path is given and no system font is found.
    pub fn load(path: Option<&Path>) -> Result<Option<Self>> {
        if let Some(p) = path {
            let bytes = std::fs::read(p).with_context(|| format!("cannot read font {}", p.display()))?;
            let font = FontVec::try_from_vec(bytes).map_err(|_| anyhow!("invalid font file {}", p.display()))?;
            return Ok(Some(Self {
                font,
                path: p.to_path_buf(),
            }));
        }
        for candidate in default_fonts() {
            if let Ok(bytes) = std::fs::read(&candidate)
                && let Ok(font) = FontVec::try_from_vec(bytes)
            {
                return Ok(Some(Self { font, path: candidate }));
            }
        }
        Ok(None)
    }

    /// A font from the bytes of a .ttf/.otf file.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        let font = FontVec::try_from_vec(bytes).map_err(|_| anyhow!("invalid font file (expected .ttf or .otf)"))?;
        Ok(Self {
            font,
            path: PathBuf::new(),
        })
    }

    /// Sets the weight of variable fonts (no effect on static fonts).
    pub fn set_weight(&mut self, weight: f32) {
        let _ = self.font.set_variation(b"wght", weight);
    }

    /// Positioned glyphs (baseline at y = 0) and the advance width.
    /// `tracking` is extra letter spacing in em.
    fn layout(&self, text: &str, size: f32, tracking: f32) -> (Vec<Glyph>, f32) {
        let scale = PxScale::from(size);
        let scaled = self.font.as_scaled(scale);
        let mut caret = 0.0;
        let mut prev = None;
        let mut glyphs = Vec::with_capacity(text.len());
        for ch in text.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                caret += scaled.kern(p, id);
            }
            glyphs.push(id.with_scale_and_position(scale, point(caret, 0.0)));
            caret += scaled.h_advance(id) + tracking * size;
            prev = Some(id);
        }
        let width = if glyphs.is_empty() { 0.0 } else { caret - tracking * size };
        (glyphs, width)
    }

    pub fn measure(&self, text: &str, size: f32, tracking: f32) -> f32 {
        self.layout(text, size, tracking).1
    }

    /// Draws `text` with its baseline starting at `(x, baseline)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, canvas: &mut Canvas, text: &str, x: f32, baseline: f32, size: f32, tracking: f32, color: Color) {
        let (glyphs, _) = self.layout(text, size, tracking);
        for mut g in glyphs {
            g.position.x += x;
            g.position.y += baseline;
            if let Some(outlined) = self.font.outline_glyph(g) {
                let b = outlined.px_bounds();
                outlined.draw(|gx, gy, coverage| {
                    canvas.blend(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, color, coverage);
                });
            }
        }
    }
}
