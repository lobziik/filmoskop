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

#[cfg(test)]
mod tests {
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
