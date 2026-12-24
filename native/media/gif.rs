//! Pure-Rust animated GIF89a builder from ordered image frames or a spritesheet grid.
use crate::error::{NumeraError, Result};
use image::{
    Delay, Frame, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
    imageops::FilterType,
};
use std::io::Cursor;

pub const MAX_FRAMES: usize = 64;
pub const MAX_DIMENSION: u32 = 1024;
pub const DEFAULT_FPS: u16 = 6;
pub const MAX_FPS: u16 = 30;

fn bad_gif(msg: &str) -> NumeraError {
    NumeraError::new("invalid_input", msg)
}

fn validate_timing(fps: u16, max_width: Option<u32>) -> Result<(u16, Option<u32>)> {
    if !(1..=MAX_FPS).contains(&fps) {
        return Err(bad_gif("FPS must be between 1 and 30."));
    }
    if let Some(w) = max_width
        && !(32..=MAX_DIMENSION).contains(&w)
    {
        return Err(bad_gif("Max width must be between 32 and 1024 pixels."));
    }
    Ok((fps, max_width))
}

fn resize_if_needed(img: RgbaImage, target_w: u32, target_h: u32) -> RgbaImage {
    if img.width() == target_w && img.height() == target_h {
        img
    } else {
        image::imageops::resize(&img, target_w, target_h, FilterType::Triangle)
    }
}

fn encode_rgba_frames(
    frames: Vec<RgbaImage>,
    fps: u16,
    loop_count: u16,
    max_width: Option<u32>,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    if frames.len() < 2 || frames.len() > MAX_FRAMES {
        return Err(bad_gif("Provide between 2 and 64 frames to build a GIF."));
    }
    let (fps, max_width) = validate_timing(fps, max_width)?;
    let first = &frames[0];
    if first.width() == 0 || first.height() == 0 {
        return Err(bad_gif("Frames must have non-zero dimensions."));
    }
    let cap_w = max_width.unwrap_or(MAX_DIMENSION).min(MAX_DIMENSION);
    let (target_w, target_h) = if first.width() > cap_w || first.height() > MAX_DIMENSION {
        let scale =
            (cap_w as f64 / first.width() as f64).min(MAX_DIMENSION as f64 / first.height() as f64);
        (
            ((first.width() as f64 * scale).round() as u32).max(1),
            ((first.height() as f64 * scale).round() as u32).max(1),
        )
    } else {
        (first.width(), first.height())
    };
    let delay = Delay::from_numer_denom_ms((1000.0 / fps as f64).round() as u32, 1);
    let mut out = Cursor::new(Vec::new());
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 10);
        let repeat = if loop_count == 0 {
            Repeat::Infinite
        } else {
            Repeat::Finite(loop_count)
        };
        encoder
            .set_repeat(repeat)
            .map_err(|_| bad_gif("Failed to configure GIF loop setting."))?;
        for img in frames {
            let resized = resize_if_needed(img, target_w, target_h);
            encoder
                .encode_frame(Frame::from_parts(resized, 0, 0, delay))
                .map_err(|_| bad_gif("Failed to encode GIF frame."))?;
        }
    }
    let bytes = out.into_inner();
    if bytes.len() > max_bytes {
        return Err(bad_gif(
            "Encoded GIF exceeds the configured maxOutputBytes limit; lower max width or frame count.",
        ));
    }
    Ok(bytes)
}

/// Build an animated GIF89a from 2..=64 encoded image byte buffers (PNG/JPEG/WebP/GIF).
pub fn encode_from_frames(
    raw_frames: &[Vec<u8>],
    fps: u16,
    loop_count: u16,
    max_width: Option<u32>,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    if raw_frames.len() < 2 || raw_frames.len() > MAX_FRAMES {
        return Err(bad_gif("Select between 2 and 64 images to create a GIF."));
    }
    let mut decoded = Vec::with_capacity(raw_frames.len());
    for raw in raw_frames {
        let img = image::load_from_memory(raw)
            .map_err(|_| bad_gif("One of the selected frames could not be decoded as an image."))?;
        decoded.push(img.to_rgba8());
    }
    encode_rgba_frames(decoded, fps, loop_count, max_width, max_bytes)
}

/// Slice a single spritesheet image into `cols × rows` row-major frames and encode as GIF89a.
pub fn encode_from_spritesheet(
    raw: &[u8],
    cols: u32,
    rows: u32,
    fps: u16,
    loop_count: u16,
    max_width: Option<u32>,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let total = cols.saturating_mul(rows);
    if cols == 0 || rows == 0 || cols > 16 || rows > 16 || !(2..=MAX_FRAMES as u32).contains(&total)
    {
        return Err(bad_gif(
            "Spritesheet grid requires cols and rows in 1..=16 with 2..=64 total frames.",
        ));
    }
    let sheet = image::load_from_memory(raw)
        .map_err(|_| bad_gif("Spritesheet could not be decoded as an image."))?
        .to_rgba8();
    let cell_w = sheet.width() / cols;
    let cell_h = sheet.height() / rows;
    if cell_w == 0 || cell_h == 0 {
        return Err(bad_gif("Spritesheet is too small for the requested grid."));
    }
    let mut frames = Vec::with_capacity(total as usize);
    for r in 0..rows {
        for c in 0..cols {
            let view = image::imageops::crop_imm(&sheet, c * cell_w, r * cell_h, cell_w, cell_h);
            frames.push(view.to_image());
        }
    }
    encode_rgba_frames(frames, fps, loop_count, max_width, max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    }

    #[test]
    fn encodes_frames_and_spritesheet_and_validates_bounds() {
        let f1 = solid_png(32, 32, [255, 0, 0, 255]);
        let f2 = solid_png(40, 40, [0, 0, 255, 255]);
        let gif = encode_from_frames(&[f1.clone(), f2.clone()], 6, 0, Some(32), 1_000_000).unwrap();
        assert!(gif.starts_with(b"GIF89a"));

        let finite = encode_from_frames(&[f1.clone(), f2.clone()], 12, 2, None, 1_000_000).unwrap();
        assert!(finite.starts_with(b"GIF89a"));

        let sheet = solid_png(64, 64, [120, 80, 240, 255]);
        let sgif = encode_from_spritesheet(&sheet, 2, 2, 8, 0, Some(32), 1_000_000).unwrap();
        assert!(sgif.starts_with(b"GIF89a"));

        assert!(encode_from_frames(std::slice::from_ref(&f1), 6, 0, None, 1_000_000).is_err());
        assert!(encode_from_frames(&[f1.clone(), f2.clone()], 0, 0, None, 1_000_000).is_err());
        assert!(encode_from_frames(&[f1.clone(), f2.clone()], 31, 0, None, 1_000_000).is_err());
        assert!(encode_from_frames(&[f1.clone(), f2.clone()], 8, 0, Some(10), 1_000_000).is_err());
        assert!(
            encode_from_frames(&[f1.clone(), f2.clone()], 8, 0, Some(2000), 1_000_000).is_err()
        );
        assert!(encode_from_frames(&[f1.clone(), f2.clone()], 8, 0, None, 4).is_err());
        assert!(
            encode_from_frames(
                &[b"not-an-image".to_vec(), f2.clone()],
                8,
                0,
                None,
                1_000_000
            )
            .is_err()
        );
        let resized =
            encode_from_frames(&[f1.clone(), f2.clone()], 10, 2, Some(32), 1_000_000).unwrap();
        assert!(resized.starts_with(b"GIF89a"));
        assert!(encode_from_spritesheet(&f1, 0, 2, 8, 0, None, 1_000_000).is_err());
        assert!(encode_from_spritesheet(&f1, 2, 0, 8, 0, None, 1_000_000).is_err());
        assert!(encode_from_spritesheet(&f1, 17, 2, 8, 0, None, 1_000_000).is_err());
        assert!(encode_from_spritesheet(b"bad", 2, 2, 8, 0, None, 1_000_000).is_err());
        assert!(encode_from_spritesheet(&f1, 2, 2, 8, 0, Some(64), 4).is_err());
        assert!(encode_from_frames(&[f1.clone(), f1.clone()], 0, 0, None, 1_000_000).is_err());
        assert!(encode_from_frames(&[f1.clone(), f1], 6, 0, Some(10), 1_000_000).is_err());
        assert!(encode_from_spritesheet(&sheet, 1, 1, 6, 0, None, 1_000_000).is_err());
        assert!(encode_from_spritesheet(&sheet, 17, 2, 6, 0, None, 1_000_000).is_err());
        assert!(encode_from_spritesheet(b"bad", 2, 2, 6, 0, None, 1_000_000).is_err());

        // Trigger downscale calculation (first frame > cap_w) and tiny spritesheet cell_w == 0.
        let large = solid_png(64, 64, [20, 140, 220, 255]);
        let scaled = encode_from_frames(&[large, f2.clone()], 8, 0, Some(32), 1_000_000).unwrap();
        assert!(scaled.starts_with(b"GIF89a"));
        let tiny = solid_png(2, 2, [255, 255, 255, 255]);
        assert!(encode_from_spritesheet(&tiny, 4, 2, 8, 0, None, 1_000_000).is_err());
        assert!(encode_from_spritesheet(&tiny, 2, 4, 8, 0, None, 1_000_000).is_err());
        assert!(encode_from_spritesheet(&sheet, 10, 10, 8, 0, None, 1_000_000).is_err());
        assert!(encode_rgba_frames(Vec::new(), 8, 0, None, 1_000_000).is_err());
        let zero = RgbaImage::new(0, 0);
        assert!(encode_rgba_frames(vec![zero.clone(), zero], 8, 0, None, 1_000_000).is_err());
        assert!(encode_from_frames(&vec![f2; MAX_FRAMES + 1], 8, 0, None, 1_000_000).is_err());
    }
}
