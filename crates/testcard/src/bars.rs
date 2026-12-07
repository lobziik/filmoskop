//! One-bit bars: a check of the RGB pin map.

use crate::{BYTES_PER_PIXEL, FrameError, Rgb};

/// Bars of [`bit_bars`], left to right. Each bar has one bit set: R7…R3, G7…G2, B7…B3.
/// RGB565 has no lower bits.
pub const BIT_BARS: [Rgb; 16] = [
    Rgb::new(0x80, 0, 0),
    Rgb::new(0x40, 0, 0),
    Rgb::new(0x20, 0, 0),
    Rgb::new(0x10, 0, 0),
    Rgb::new(0x08, 0, 0),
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
];

/// Draws [`BIT_BARS`] as equal vertical bars. The pixels right of the last bar are black.
///
/// A correct pin map shows five red bars, six green bars and five blue bars. In each color group
/// the brightness halves from bar to bar. A bar in the wrong color or brightness shows a wrong
/// wire.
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
