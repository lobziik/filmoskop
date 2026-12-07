//! The test card and the horizontal scroll.

use crate::{BYTES_PER_PIXEL, FrameError, MAX_SIDE, Rgb};

/// Draws a test card for geometry, sync and color depth checks. Layout, front to back:
/// - 1-pixel white border on the first and last row and column: a missing or doubled edge shows an
///   auto framing offset;
/// - corner squares: red top left, green top right, blue bottom left, white bottom right: show a
///   mirror or a flip;
/// - white ring in the center: an oval shows a wrong scale;
/// - horizontal ramps of red, green, blue and gray in the lower part: a step or a gap shows a
///   missing bit;
/// - gray grid every [`GRID_STEP`] pixels on a dark background: shows jitter.
///
/// # Errors
/// [`FrameError::TooNarrow`] if `width` is 0 or more than [`MAX_SIDE`], or the height is more than
/// [`MAX_SIDE`]. [`FrameError::NotWholeRows`] if the length is not a multiple of the row length.
pub fn test_card(frame: &mut [u8], width: usize) -> Result<(), FrameError> {
    let len = frame.len();
    if width == 0 || width > MAX_SIDE {
        return Err(FrameError::TooNarrow { width });
    }
    let row_len = width
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or(FrameError::NotWholeRows { len, width })?;
    if len.checked_rem(row_len) != Some(0) {
        return Err(FrameError::NotWholeRows { len, width });
    }
    let height = len
        .checked_div(row_len)
        .ok_or(FrameError::NotWholeRows { len, width })?;
    if height == 0 || height > MAX_SIDE {
        return Err(FrameError::NotWholeRows { len, width });
    }
    let card = Card::new(width, height);
    for (y, row) in frame.chunks_exact_mut(row_len).enumerate() {
        // `row_len` is a multiple of the pixel size, so no bytes are left over.
        for (x, pixel) in row
            .as_chunks_mut::<BYTES_PER_PIXEL>()
            .0
            .iter_mut()
            .enumerate()
        {
            *pixel = card.pixel(x, y).bytes();
        }
    }
    Ok(())
}

/// Copies `src` to `dst` with each row turned left by `offset` pixels: `dst` column 0 is `src`
/// column `offset`, and the left part of each row moves to the right end. Both buffers have rows of
/// `width` pixels. This is a horizontal scroll with wrap.
///
/// # Errors
/// [`FrameError::NotWholeRows`] if the buffers are of different lengths or the length is not a
/// multiple of the row length. [`FrameError::TooNarrow`] if `width` is 0 or `offset` is not less
/// than `width`.
pub fn scroll_copy(
    src: &[u8],
    dst: &mut [u8],
    width: usize,
    offset: usize,
) -> Result<(), FrameError> {
    let len = dst.len();
    if width == 0 || offset >= width {
        return Err(FrameError::TooNarrow { width });
    }
    let row_len = width
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or(FrameError::NotWholeRows { len, width })?;
    if src.len() != len || len.checked_rem(row_len) != Some(0) {
        return Err(FrameError::NotWholeRows { len, width });
    }
    // `offset < width`, so the split point is inside the row.
    let split = offset
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or(FrameError::NotWholeRows { len, width })?;
    let tail_len = row_len
        .checked_sub(split)
        .ok_or(FrameError::NotWholeRows { len, width })?;
    for (src_row, dst_row) in src.chunks_exact(row_len).zip(dst.chunks_exact_mut(row_len)) {
        let (left, right) = src_row
            .split_at_checked(split)
            .ok_or(FrameError::NotWholeRows { len, width })?;
        let (dst_head, dst_tail) = dst_row
            .split_at_mut_checked(tail_len)
            .ok_or(FrameError::NotWholeRows { len, width })?;
        dst_head.copy_from_slice(right);
        dst_tail.copy_from_slice(left);
    }
    Ok(())
}

/// Grid line spacing of [`test_card`], in pixels.
pub const GRID_STEP: usize = 40;

const BACKGROUND: Rgb = Rgb::new(0x18, 0x18, 0x18);

const GRID: Rgb = Rgb::new(0x50, 0x50, 0x50);

/// Geometry of [`test_card`]. All sizes are at most [`MAX_SIDE`], so the saturating operations
/// below never saturate.
pub(crate) struct Card {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) corner: usize,
    pub(crate) center_x: usize,
    pub(crate) center_y: usize,
    pub(crate) ring_inner_sq: usize,
    pub(crate) ring_outer_sq: usize,
    pub(crate) ramps_top: usize,
    pub(crate) ramp_height: usize,
}

impl Card {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let short = width.min(height);
        let radius = short.saturating_mul(2) / 5;
        let ring = (short / 120).max(2);
        let ramp_height = (height / 18).max(1);
        Self {
            width,
            height,
            corner: (short / 12).max(1),
            center_x: width / 2,
            center_y: height / 2,
            ring_inner_sq: radius.saturating_sub(ring).saturating_pow(2),
            ring_outer_sq: radius.saturating_pow(2),
            ramps_top: height
                .saturating_sub(ramp_height.saturating_mul(5))
                .saturating_sub(1),
            ramp_height,
        }
    }

    fn pixel(&self, x: usize, y: usize) -> Rgb {
        let last_x = self.width.saturating_sub(1);
        let last_y = self.height.saturating_sub(1);
        if x == 0 || y == 0 || x == last_x || y == last_y {
            return Rgb::WHITE;
        }
        let left = x <= self.corner;
        let right = x >= last_x.saturating_sub(self.corner);
        let top = y <= self.corner;
        let bottom = y >= last_y.saturating_sub(self.corner);
        match (left, right, top, bottom) {
            (true, _, true, _) => return Rgb::RED,
            (_, true, true, _) => return Rgb::GREEN,
            (true, _, _, true) => return Rgb::BLUE,
            (_, true, _, true) => return Rgb::WHITE,
            _ => {}
        }
        let dist_sq = x
            .abs_diff(self.center_x)
            .saturating_pow(2)
            .saturating_add(y.abs_diff(self.center_y).saturating_pow(2));
        if (self.ring_inner_sq..=self.ring_outer_sq).contains(&dist_sq) {
            return Rgb::WHITE;
        }
        if let Some(color) = self.ramp(x, y) {
            return color;
        }
        if x.is_multiple_of(GRID_STEP) || y.is_multiple_of(GRID_STEP) {
            return GRID;
        }
        BACKGROUND
    }

    /// Ramps: four bands of `ramp_height` rows from `ramps_top`, black at the left, full at the
    /// right.
    fn ramp(&self, x: usize, y: usize) -> Option<Rgb> {
        let band = y
            .checked_sub(self.ramps_top)?
            .checked_div(self.ramp_height)?;
        // 0..=255 across the width: x ≤ last_x, so the quotient is at most 255.
        let last_x = self.width.saturating_sub(1).max(1);
        let [level, ..] = x
            .saturating_mul(255)
            .checked_div(last_x)?
            .min(255)
            .to_le_bytes();
        match band {
            0 => Some(Rgb::new(level, 0, 0)),
            1 => Some(Rgb::new(0, level, 0)),
            2 => Some(Rgb::new(0, 0, level)),
            3 => Some(Rgb::new(level, level, level)),
            _ => None,
        }
    }
}
