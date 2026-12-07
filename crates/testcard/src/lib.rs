//! Test frames for the parallel RGB video path (`docs/03-dlp2000-startup.md` §8).
//!
//! Frame format: RGB565, one little-endian 16-bit word for each pixel, rows without padding.
//! Bits 4:0 blue, 10:5 green, 15:11 red. The ESP32-P4 RGB LCD with 16 data lines sends word bit n
//! on Dn. The pin map (`docs/02-eth-proto-pinmap.md`) wires D0–D4 to B3–B7, D5–D10 to G2–G7 and
//! D11–D15 to R3–R7.
#![no_std]
#![cfg_attr(
    not(test),
    deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::float_arithmetic
    )
)]

mod bars;
mod card;
mod demo;
mod draw;
#[cfg(test)]
mod tests;

pub use bars::{BIT_BARS, bit_bars};
pub use card::{GRID_STEP, scroll_copy, test_card};
pub use demo::{DEMO_SCROLL_PX, Demo, fps_label};
pub use draw::{Ball, GLYPH_H, GLYPH_W, Rect, TextStyle, draw_text, fill_circle, fill_rect};

/// Bytes in one pixel.
pub const BYTES_PER_PIXEL: usize = 2;

/// A 24-bit color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    /// Red, 8 bits.
    pub r: u8,
    /// Green, 8 bits.
    pub g: u8,
    /// Blue, 8 bits.
    pub b: u8,
}

impl Rgb {
    /// All channels off.
    pub const BLACK: Self = Self::new(0, 0, 0);
    /// All channels full.
    pub const WHITE: Self = Self::new(0xFF, 0xFF, 0xFF);
    /// Red full.
    pub const RED: Self = Self::new(0xFF, 0, 0);
    /// Green full.
    pub const GREEN: Self = Self::new(0, 0xFF, 0);
    /// Blue full.
    pub const BLUE: Self = Self::new(0, 0, 0xFF);

    /// Makes a color from its channels.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// The RGB565 pixel bytes, little-endian. The low bits of each channel are lost: 3 of red,
    /// 2 of green, 3 of blue.
    pub const fn bytes(self) -> [u8; BYTES_PER_PIXEL] {
        // `u16::from` is not const.
        let r = u16::from_le_bytes([self.r & 0xF8, 0]);
        let g = u16::from_le_bytes([self.g & 0xFC, 0]);
        let b = u16::from_le_bytes([self.b, 0]);
        (r.wrapping_shl(8) | g.wrapping_shl(3) | b.wrapping_shr(3)).to_le_bytes()
    }

    /// Decodes RGB565 pixel bytes. The lost low bits are 0.
    pub const fn from_bytes(bytes: [u8; BYTES_PER_PIXEL]) -> Self {
        let v = u16::from_le_bytes(bytes);
        let [r, _] = v.wrapping_shr(8).to_le_bytes();
        let [g, _] = v.wrapping_shr(3).to_le_bytes();
        let [b, _] = v.wrapping_shl(3).to_le_bytes();
        Self::new(r & 0xF8, g & 0xFC, b & 0xF8)
    }
}

/// The frame buffer does not match the frame geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The buffer length is not a multiple of [`BYTES_PER_PIXEL`].
    NotWholePixels {
        /// Buffer length in bytes.
        len: usize,
    },
    /// The buffer length is not a multiple of the row length.
    NotWholeRows {
        /// Buffer length in bytes.
        len: usize,
        /// Row width in pixels.
        width: usize,
    },
    /// The row is too narrow for one pixel in each bar.
    TooNarrow {
        /// Row width in pixels.
        width: usize,
    },
    /// [`draw_text`] has no glyph for this character.
    NoGlyph {
        /// The character.
        ch: char,
    },
}

/// Sets all pixels to `color`.
///
/// # Errors
/// [`FrameError::NotWholePixels`] if the length is not a multiple of [`BYTES_PER_PIXEL`].
pub fn fill(frame: &mut [u8], color: Rgb) -> Result<(), FrameError> {
    let len = frame.len();
    let (pixels, rest) = frame.as_chunks_mut::<BYTES_PER_PIXEL>();
    if !rest.is_empty() {
        return Err(FrameError::NotWholePixels { len });
    }
    pixels.fill(color.bytes());
    Ok(())
}

/// Largest supported frame side, in pixels. It keeps all card arithmetic far from overflow.
pub const MAX_SIDE: usize = 4096;

/// Frame height in rows.
fn frame_height(len: usize, width: usize) -> Result<usize, FrameError> {
    if width == 0 || width > MAX_SIDE {
        return Err(FrameError::TooNarrow { width });
    }
    let row_len = width
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or(FrameError::NotWholeRows { len, width })?;
    if len.checked_rem(row_len) != Some(0) {
        return Err(FrameError::NotWholeRows { len, width });
    }
    len.checked_div(row_len)
        .ok_or(FrameError::NotWholeRows { len, width })
}

/// Clamps `v` to `0..=size`.
fn clip(v: i32, size: usize) -> Option<usize> {
    let v = usize::try_from(v.max(0)).ok()?;
    Some(v.min(size))
}
