//! Test frames for the parallel RGB video path (`docs/03-dlp2000-startup.md` §8).
//!
//! Frame format: RGB888, 3 bytes for each pixel, rows without padding.
//! Byte order in a pixel: B, G, R. The ESP32-P4 RGB LCD with 24 data lines sends byte 0 on D0–D7,
//! byte 1 on D8–D15 and byte 2 on D16–D23. The pin map (`docs/02-eth-proto-pinmap.md`) puts blue on
//! D0–D7, green on D8–D15 and red on D16–D23.
#![no_std]
#![cfg_attr(
    not(test),
    deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::float_arithmetic
    )
)]

/// Bytes in one pixel.
pub const BYTES_PER_PIXEL: usize = 3;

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

    /// The pixel bytes in frame buffer order: B, G, R.
    pub const fn bytes(self) -> [u8; BYTES_PER_PIXEL] {
        [self.b, self.g, self.r]
    }
}

/// Bars of [`bit_bars`], left to right. Each bar has one bit set: R7…R2, G7…G2, B7…B2.
/// Bits 1 and 0 of each channel are not wired (`docs/02-eth-proto-pinmap.md`), so they have no bar.
pub const BIT_BARS: [Rgb; 18] = [
    Rgb::new(0x80, 0, 0),
    Rgb::new(0x40, 0, 0),
    Rgb::new(0x20, 0, 0),
    Rgb::new(0x10, 0, 0),
    Rgb::new(0x08, 0, 0),
    Rgb::new(0x04, 0, 0),
    Rgb::new(0, 0x80, 0),
    Rgb::new(0, 0x40, 0),
    Rgb::new(0, 0x20, 0),
    Rgb::new(0, 0x10, 0),
    Rgb::new(0, 0x08, 0),
    Rgb::new(0, 0x04, 0),
    Rgb::new(0, 0, 0x80),
    Rgb::new(0, 0, 0x40),
    Rgb::new(0, 0, 0x20),
    Rgb::new(0, 0, 0x10),
    Rgb::new(0, 0, 0x08),
    Rgb::new(0, 0, 0x04),
];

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

/// Draws [`BIT_BARS`] as equal vertical bars. The pixels right of the last bar are black.
///
/// A correct pin map shows six red bars, six green bars and six blue bars. In each color group the
/// brightness halves from bar to bar. A bar in the wrong color or brightness shows a wrong wire.
///
/// # Errors
/// [`FrameError::TooNarrow`] if `width` is less than the number of bars.
/// [`FrameError::NotWholeRows`] if the length is not a multiple of the row length.
pub fn bit_bars(frame: &mut [u8], width: usize) -> Result<(), FrameError> {
    let len = frame.len();
    let bar_width = match width.checked_div(BIT_BARS.len()) {
        Some(w) if w > 0 => w,
        Some(_) | None => return Err(FrameError::TooNarrow { width }),
    };
    let row_len = width
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or(FrameError::NotWholeRows { len, width })?;
    if len.checked_rem(row_len) != Some(0) {
        return Err(FrameError::NotWholeRows { len, width });
    }
    for row in frame.chunks_exact_mut(row_len) {
        // `row_len` is a multiple of the pixel size, so no bytes are left over.
        for (x, pixel) in row
            .as_chunks_mut::<BYTES_PER_PIXEL>()
            .0
            .iter_mut()
            .enumerate()
        {
            // `bar_width` is not zero, so the division gives a value. Past the last bar: black.
            let color = match x.checked_div(bar_width).and_then(|i| BIT_BARS.get(i)) {
                Some(bar) => *bar,
                None => Rgb::BLACK,
            };
            *pixel = color.bytes();
        }
    }
    Ok(())
}

/// Largest supported frame side, in pixels. It keeps all card arithmetic far from overflow.
pub const MAX_SIDE: usize = 4096;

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
struct Card {
    width: usize,
    height: usize,
    corner: usize,
    center_x: usize,
    center_y: usize,
    ring_inner_sq: usize,
    ring_outer_sq: usize,
    ramps_top: usize,
    ramp_height: usize,
}

impl Card {
    fn new(width: usize, height: usize) -> Self {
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

#[cfg(test)]
mod tests {
    extern crate alloc;

    use super::*;

    fn pixel(frame: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
        let start = (y * width + x) * BYTES_PER_PIXEL;
        frame[start..start + BYTES_PER_PIXEL].try_into().unwrap()
    }

    #[test]
    fn bytes_are_blue_green_red() {
        assert_eq!(Rgb::new(0x11, 0x22, 0x33).bytes(), [0x33, 0x22, 0x11]);
    }

    #[test]
    fn fill_sets_every_pixel() {
        let mut frame = [0u8; 4 * BYTES_PER_PIXEL];
        fill(&mut frame, Rgb::RED).unwrap();
        let (pixels, rest) = frame.as_chunks::<BYTES_PER_PIXEL>();
        assert_eq!(rest.len(), 0);
        for p in pixels {
            assert_eq!(*p, [0, 0, 0xFF]);
        }
    }

    #[test]
    fn fill_rejects_partial_pixel() {
        let mut frame = [0u8; 4];
        assert_eq!(
            fill(&mut frame, Rgb::RED),
            Err(FrameError::NotWholePixels { len: 4 })
        );
    }

    #[test]
    fn bit_bars_order_and_black_rest() {
        // 40 px wide, 2 rows: bars are 2 px wide (36 px), 4 px black at the right.
        let width = 40;
        let mut frame = [0xAAu8; 40 * 2 * BYTES_PER_PIXEL];
        bit_bars(&mut frame, width).unwrap();
        for y in 0..2 {
            for (i, bar) in BIT_BARS.iter().enumerate() {
                assert_eq!(pixel(&frame, width, 2 * i, y), bar.bytes(), "bar {i}");
                assert_eq!(pixel(&frame, width, 2 * i + 1, y), bar.bytes(), "bar {i}");
            }
            for x in 36..40 {
                assert_eq!(pixel(&frame, width, x, y), [0, 0, 0]);
            }
        }
        assert_eq!(pixel(&frame, width, 0, 0), [0, 0, 0x80]); // R7
        assert_eq!(pixel(&frame, width, 12, 0), [0, 0x80, 0]); // G7
        assert_eq!(pixel(&frame, width, 35, 0), [0x04, 0, 0]); // B2
    }

    #[test]
    fn bit_bars_each_bar_has_one_bit() {
        for bar in BIT_BARS {
            let bits = bar.r.count_ones() + bar.g.count_ones() + bar.b.count_ones();
            assert_eq!(bits, 1, "{bar:?}");
        }
    }

    #[test]
    fn test_card_landmarks() {
        let (w, h) = (640, 360);
        let mut frame = alloc::vec![0u8; w * h * BYTES_PER_PIXEL];
        test_card(&mut frame, w).unwrap();
        let white = Rgb::WHITE.bytes();
        // Border on all four edges.
        for (x, y) in [
            (0, 0),
            (w - 1, 0),
            (0, h - 1),
            (w - 1, h - 1),
            (w / 2, 0),
            (0, h / 2),
        ] {
            assert_eq!(pixel(&frame, w, x, y), white, "border at {x},{y}");
        }
        // Corner squares inside the border.
        assert_eq!(pixel(&frame, w, 5, 5), Rgb::RED.bytes());
        assert_eq!(pixel(&frame, w, w - 6, 5), Rgb::GREEN.bytes());
        assert_eq!(pixel(&frame, w, 5, h - 6), Rgb::BLUE.bytes());
        assert_eq!(pixel(&frame, w, w - 6, h - 6), white);
        // Ring: radius 2/5 of the height, on both axes, so it is a circle.
        let r = h * 2 / 5;
        assert_eq!(pixel(&frame, w, w / 2 + r, h / 2), white);
        assert_eq!(pixel(&frame, w, w / 2, h / 2 - r), white);
        assert_ne!(pixel(&frame, w, w / 2, h / 2), white);
    }

    #[test]
    fn test_card_ramps_cover_full_range() {
        let (w, h) = (640, 360);
        let mut frame = alloc::vec![0u8; w * h * BYTES_PER_PIXEL];
        test_card(&mut frame, w).unwrap();
        let card = Card::new(w, h);
        let red_row = card.ramps_top + card.ramp_height / 2;
        assert_eq!(pixel(&frame, w, 1, red_row), [0, 0, 0]);
        assert_eq!(pixel(&frame, w, w - 2, red_row)[2], 254);
        let gray_row = card.ramps_top + 3 * card.ramp_height + card.ramp_height / 2;
        let mid = pixel(&frame, w, w / 2, gray_row);
        assert_eq!(mid[0], mid[1]);
        assert_eq!(mid[1], mid[2]);
        assert!((120..=135).contains(&mid[0]), "{mid:?}");
    }

    #[test]
    fn test_card_rejects_bad_geometry() {
        let mut frame = [0u8; 3];
        assert_eq!(
            test_card(&mut frame, 0),
            Err(FrameError::TooNarrow { width: 0 })
        );
        let mut frame = [0u8; 10 * BYTES_PER_PIXEL + 3];
        assert_eq!(
            test_card(&mut frame, 10),
            Err(FrameError::NotWholeRows {
                len: 10 * BYTES_PER_PIXEL + 3,
                width: 10
            })
        );
    }

    #[test]
    fn scroll_copy_turns_rows_left() {
        // 4 px wide, 2 rows. Pixel value = its column + 10 × row, all three bytes.
        let width = 4;
        let src: alloc::vec::Vec<u8> = (0..2u8)
            .flat_map(|y| (0..4u8).flat_map(move |x| [x + 10 * y; 3]))
            .collect();
        let mut dst = alloc::vec![0u8; src.len()];
        scroll_copy(&src, &mut dst, width, 1).unwrap();
        let first = |y: usize| -> alloc::vec::Vec<u8> {
            (0..4).map(|x| pixel(&dst, width, x, y)[0]).collect()
        };
        assert_eq!(first(0), [1, 2, 3, 0]);
        assert_eq!(first(1), [11, 12, 13, 10]);
        scroll_copy(&src, &mut dst, width, 0).unwrap();
        assert_eq!(dst, src);
    }

    #[test]
    fn scroll_copy_rejects_bad_input() {
        let src = [0u8; 12];
        let mut dst = [0u8; 12];
        assert_eq!(
            scroll_copy(&src, &mut dst, 4, 4),
            Err(FrameError::TooNarrow { width: 4 })
        );
        let mut short = [0u8; 9];
        assert_eq!(
            scroll_copy(&src, &mut short, 3, 0),
            Err(FrameError::NotWholeRows { len: 9, width: 3 })
        );
    }

    #[test]
    fn bit_bars_rejects_bad_geometry() {
        let mut frame = [0u8; 17 * BYTES_PER_PIXEL];
        assert_eq!(
            bit_bars(&mut frame, 17),
            Err(FrameError::TooNarrow { width: 17 })
        );
        let mut frame = [0u8; 36 * BYTES_PER_PIXEL + 3];
        assert_eq!(
            bit_bars(&mut frame, 36),
            Err(FrameError::NotWholeRows {
                len: 36 * BYTES_PER_PIXEL + 3,
                width: 36
            })
        );
    }
}
