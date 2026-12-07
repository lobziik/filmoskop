//! Drawing: rectangles, circles, bouncing balls, 5×7 text.

use crate::{BYTES_PER_PIXEL, FrameError, Rgb, clip, frame_height};

/// Fills the rectangle at (`x`, `y`) of `w` × `h` pixels with `color`. The parts outside the frame
/// are not drawn.
///
/// # Errors
/// [`FrameError::TooNarrow`] if `width` is 0 or more than [`MAX_SIDE`].
/// [`FrameError::NotWholeRows`] if the length is not a multiple of the row length.
pub fn fill_rect(frame: &mut [u8], width: usize, rect: Rect, color: Rgb) -> Result<(), FrameError> {
    let len = frame.len();
    let height = frame_height(len, width)?;
    let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
        clip(rect.x, width),
        clip(rect.x.saturating_add(rect.w), width),
        clip(rect.y, height),
        clip(rect.y.saturating_add(rect.h), height),
    ) else {
        return Ok(());
    };
    let bytes = color.bytes();
    for y in y0..y1 {
        // y < height ≤ MAX_SIDE and x1 ≤ width ≤ MAX_SIDE: no product overflows.
        let row_start = y.saturating_mul(width);
        let start = row_start.saturating_add(x0).saturating_mul(BYTES_PER_PIXEL);
        let end = row_start.saturating_add(x1).saturating_mul(BYTES_PER_PIXEL);
        let span = frame
            .get_mut(start..end)
            .ok_or(FrameError::NotWholeRows { len, width })?;
        span.as_chunks_mut::<BYTES_PER_PIXEL>().0.fill(bytes);
    }
    Ok(())
}

/// A rectangle in frame coordinates. It can be partly or fully outside the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Left edge, pixels.
    pub x: i32,
    /// Top edge, pixels.
    pub y: i32,
    /// Width, pixels. Zero or less draws nothing.
    pub w: i32,
    /// Height, pixels. Zero or less draws nothing.
    pub h: i32,
}

/// Fills a circle of radius `r` with center (`cx`, `cy`). The parts outside the frame are not
/// drawn.
///
/// # Errors
/// The errors of [`fill_rect`].
pub fn fill_circle(
    frame: &mut [u8],
    width: usize,
    (cx, cy): (i32, i32),
    r: u16,
    color: Rgb,
) -> Result<(), FrameError> {
    let r = i32::from(r);
    let r_sq = r.saturating_mul(r).unsigned_abs();
    for dy in r.saturating_neg()..=r {
        // Half width of the row: the integer root of r² − dy².
        let half = r_sq
            .saturating_sub(dy.saturating_mul(dy).unsigned_abs())
            .isqrt();
        let half = i32::try_from(half).map_err(|_| FrameError::TooNarrow { width })?;
        let rect = Rect {
            x: cx.saturating_sub(half),
            y: cy.saturating_add(dy),
            w: half.saturating_mul(2).saturating_add(1),
            h: 1,
        };
        fill_rect(frame, width, rect, color)?;
    }
    Ok(())
}

/// A ball that moves in a straight line and bounces off the frame edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ball {
    /// Center, pixels.
    pub x: i32,
    /// Center, pixels.
    pub y: i32,
    /// Speed, pixels per step.
    pub vx: i32,
    /// Speed, pixels per step.
    pub vy: i32,
    /// Radius, pixels.
    pub r: u16,
    /// Fill color.
    pub color: Rgb,
}

impl Ball {
    /// Moves the ball one step in a `width` × `height` field. At an edge the ball stops at the edge
    /// and its speed on that axis changes sign.
    pub fn step(&mut self, width: i32, height: i32) {
        let r = i32::from(self.r);
        (self.x, self.vx) = bounce(self.x.saturating_add(self.vx), self.vx, r, width);
        (self.y, self.vy) = bounce(self.y.saturating_add(self.vy), self.vy, r, height);
    }

    /// Draws the ball.
    ///
    /// # Errors
    /// The errors of [`fill_rect`].
    pub fn draw(&self, frame: &mut [u8], width: usize) -> Result<(), FrameError> {
        fill_circle(frame, width, (self.x, self.y), self.r, self.color)
    }
}

/// Keeps `pos` in `r..=size - r`. Returns the new position and speed.
fn bounce(pos: i32, v: i32, r: i32, size: i32) -> (i32, i32) {
    let max = size.saturating_sub(r);
    if pos < r {
        (r, v.saturating_abs())
    } else if pos > max {
        (max, v.saturating_abs().saturating_neg())
    } else {
        (pos, v)
    }
}

/// Glyph size of [`draw_text`] before scaling, pixels.
pub const GLYPH_W: i32 = 5;

/// Glyph height before scaling, pixels.
pub const GLYPH_H: i32 = 7;

/// Size and color of [`draw_text`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextStyle {
    /// Each font pixel is a `scale` × `scale` square.
    pub scale: u8,
    /// Text color.
    pub color: Rgb,
}

/// Draws `text` at (`x`, `y`) with a 5×7 font. Glyphs are 6 font pixels apart.
/// Characters: digits, space, `.`, `F`, `P`, `S`.
///
/// # Errors
/// [`FrameError::NoGlyph`] for a character without a glyph. The errors of [`fill_rect`].
pub fn draw_text(
    frame: &mut [u8],
    width: usize,
    (x, y): (i32, i32),
    style: TextStyle,
    text: &str,
) -> Result<(), FrameError> {
    let scale = i32::from(style.scale);
    let advance = GLYPH_W.saturating_add(1).saturating_mul(scale);
    let mut gx = x;
    for ch in text.chars() {
        let rows = glyph(ch).ok_or(FrameError::NoGlyph { ch })?;
        for (row, bits) in (0i32..).zip(rows) {
            for col in 0..GLYPH_W {
                // Bit 4 is the left column.
                if bits & (0x10 >> col) != 0 {
                    let rect = Rect {
                        x: gx.saturating_add(col.saturating_mul(scale)),
                        y: y.saturating_add(row.saturating_mul(scale)),
                        w: scale,
                        h: scale,
                    };
                    fill_rect(frame, width, rect, style.color)?;
                }
            }
        }
        gx = gx.saturating_add(advance);
    }
    Ok(())
}

/// 5×7 glyph rows, top to bottom. Bit 4 is the left column.
const fn glyph(ch: char) -> Option<[u8; 7]> {
    Some(match ch {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        ' ' => [0; 7],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        _ => return None,
    })
}
