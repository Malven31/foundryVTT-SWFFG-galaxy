//! WebP encoding (libwebp).

use anyhow::{anyhow, bail, Context, Result};
use std::path::Path;

pub use crate::system::MAX_DIMENSION;

#[derive(Clone, Copy, Debug)]
pub struct WebpOptions {
    /// Lossy quality, 0-100.
    pub quality: f32,
    pub lossless: bool,
}

impl Default for WebpOptions {
    fn default() -> Self {
        Self {
            quality: 90.0,
            lossless: false,
        }
    }
}

fn encode(data: &[u8], width: u32, height: u32, alpha: bool, opts: WebpOptions) -> Result<Vec<u8>> {
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        bail!("WebP images must be 1..={MAX_DIMENSION} pixels per side, got {width}x{height}");
    }
    let encoder = if alpha {
        webp::Encoder::from_rgba(data, width, height)
    } else {
        webp::Encoder::from_rgb(data, width, height)
    };
    let mut config = webp::WebPConfig::new().map_err(|_| anyhow!("libwebp: cannot initialize encoder config"))?;
    config.lossless = opts.lossless as i32;
    config.quality = if opts.lossless { 75.0 } else { opts.quality.clamp(0.0, 100.0) };
    config.alpha_compression = (!opts.lossless) as i32;
    config.method = 4;
    config.thread_level = 1;
    let memory = encoder
        .encode_advanced(&config)
        .map_err(|e| anyhow!("WebP encoding failed: {e:?}"))?;
    Ok(memory.to_vec())
}

fn write(path: &Path, bytes: &[u8]) -> Result<usize> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).with_context(|| format!("cannot create {}", parent.display()))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(bytes.len())
}

/// Encodes 8-bit RGB to WebP in memory.
pub fn encode_rgb(rgb: &[u8], width: u32, height: u32, opts: WebpOptions) -> Result<Vec<u8>> {
    encode(rgb, width, height, false, opts)
}

/// Encodes 8-bit RGB and writes it; returns the file size in bytes.
pub fn write_rgb(path: &Path, rgb: &[u8], width: u32, height: u32, opts: WebpOptions) -> Result<usize> {
    write(path, &encode(rgb, width, height, false, opts)?)
}

/// Encodes 8-bit RGBA (straight alpha) and writes it; returns the file size in bytes.
pub fn write_rgba(path: &Path, rgba: &[u8], width: u32, height: u32, opts: WebpOptions) -> Result<usize> {
    write(path, &encode(rgba, width, height, true, opts)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_webp() {
        let rgb = vec![128u8; 32 * 16 * 3];
        let bytes = encode(&rgb, 32, 16, false, WebpOptions::default()).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WEBP");
        let rgba = vec![200u8; 8 * 8 * 4];
        let bytes = encode(&rgba, 8, 8, true, WebpOptions { quality: 90.0, lossless: true }).unwrap();
        assert_eq!(&bytes[8..12], b"WEBP");
    }

    #[test]
    fn rejects_oversized_images() {
        assert!(encode(&[], 0, 10, false, WebpOptions::default()).is_err());
        assert!(encode(&[], 20_000, 10, false, WebpOptions::default()).is_err());
    }
}
