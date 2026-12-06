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

/// Animation: the test card scrolls left, colored balls bounce on top, and a label shows in the
/// top left corner. Draw the card once into a separate buffer, then call [`Demo::draw`] and
/// [`Demo::step`] for each frame.
#[derive(Debug, Clone)]
pub struct Demo {
    width: usize,
    width_px: i32,
    height_px: i32,
    offset: usize,
    balls: [Ball; 8],
}

/// Pixels the card moves on each [`Demo::step`].
pub const DEMO_SCROLL_PX: usize = 4;

const LABEL_STYLE: TextStyle = TextStyle {
    scale: 3,
    color: Rgb::WHITE,
};
const LABEL_BOX: Rect = Rect {
    x: 8,
    y: 8,
    w: 170,
    h: 33,
};

impl Demo {
    /// A demo for a frame of `width` × `height` pixels.
    ///
    /// # Errors
    /// [`FrameError::TooNarrow`] if `width` is not more than [`DEMO_SCROLL_PX`] or a side is more
    /// than [`MAX_SIDE`].
    pub fn new(width: usize, height: usize) -> Result<Self, FrameError> {
        if width <= DEMO_SCROLL_PX || width > MAX_SIDE || height > MAX_SIDE {
            return Err(FrameError::TooNarrow { width });
        }
        // Both sides are at most MAX_SIDE, so they fit in i32.
        let width_px = i32::try_from(width).map_err(|_| FrameError::TooNarrow { width })?;
        let height_px = i32::try_from(height).map_err(|_| FrameError::TooNarrow { width })?;
        let ball = |x, y, vx, vy, r, color| Ball {
            x,
            y,
            vx,
            vy,
            r,
            color,
        };
        Ok(Self {
            width,
            width_px,
            height_px,
            offset: 0,
            balls: [
                ball(100, 80, 5, 3, 30, Rgb::new(0xFF, 0x30, 0x30)),
                ball(300, 200, -4, 6, 24, Rgb::new(0x30, 0xFF, 0x60)),
                ball(500, 120, 7, -5, 36, Rgb::new(0x40, 0x80, 0xFF)),
                ball(200, 300, -6, -4, 20, Rgb::new(0xFF, 0xE0, 0x20)),
                ball(420, 60, 3, 7, 28, Rgb::new(0xFF, 0x40, 0xFF)),
                ball(80, 250, 8, 2, 16, Rgb::new(0x20, 0xFF, 0xFF)),
                ball(560, 300, -3, -6, 40, Rgb::new(0xFF, 0x90, 0x20)),
                ball(330, 150, -7, 3, 12, Rgb::WHITE),
            ],
        })
    }

    /// Moves the card and the balls one step.
    pub fn step(&mut self) {
        for ball in &mut self.balls {
            ball.step(self.width_px, self.height_px);
        }
        // `offset < width` and `DEMO_SCROLL_PX < width`, so one subtraction wraps it.
        self.offset = self.offset.saturating_add(DEMO_SCROLL_PX);
        if self.offset >= self.width {
            self.offset = self.offset.saturating_sub(self.width);
        }
    }

    /// Draws the frame: `card` scrolled, the balls, and `label` on a dark box.
    ///
    /// # Errors
    /// The errors of [`scroll_copy`], [`fill_rect`] and [`draw_text`].
    pub fn draw(&self, frame: &mut [u8], card: &[u8], label: &str) -> Result<(), FrameError> {
        scroll_copy(card, frame, self.width, self.offset)?;
        for ball in &self.balls {
            ball.draw(frame, self.width)?;
        }
        fill_rect(frame, self.width, LABEL_BOX, Rgb::new(0, 0, 0))?;
        draw_text(frame, self.width, (14, 14), LABEL_STYLE, label)
    }
}

/// Writes "`fps_tenths / 10`.`fps_tenths % 10` FPS" into `buf`, for example "69.5 FPS".
/// Returns the text. No allocation, so it is safe in a frame loop.
///
/// # Errors
/// [`core::fmt::Error`] if the text does not fit in `buf`.
pub fn fps_label(fps_tenths: u32, buf: &mut [u8; 16]) -> Result<&str, core::fmt::Error> {
    use core::fmt::Write as _;

    struct Cursor<'a> {
        buf: &'a mut [u8],
        len: usize,
    }
    impl core::fmt::Write for Cursor<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let end = self.len.checked_add(s.len()).ok_or(core::fmt::Error)?;
            let dst = self.buf.get_mut(self.len..end).ok_or(core::fmt::Error)?;
            dst.copy_from_slice(s.as_bytes());
            self.len = end;
            Ok(())
        }
    }

    let mut cursor = Cursor {
        buf: buf.as_mut_slice(),
        len: 0,
    };
    write!(cursor, "{}.{} FPS", fps_tenths / 10, fps_tenths % 10)?;
    let len = cursor.len;
    let text = buf.get(..len).ok_or(core::fmt::Error)?;
    // Only ASCII from `write!` above went into `text`.
    core::str::from_utf8(text).map_err(|_| core::fmt::Error)
}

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

    fn pixel(frame: &[u8], width: usize, x: usize, y: usize) -> [u8; BYTES_PER_PIXEL] {
        let start = (y * width + x) * BYTES_PER_PIXEL;
        frame[start..start + BYTES_PER_PIXEL].try_into().unwrap()
    }

    #[test]
    fn bytes_are_blue_green_red() {
        // r 0x10 → bits 15:11 = 0b00010, g 0x20 → bits 10:5 = 0b001000, b 0x33 → bits 4:0 =
        // 0b00110.
        assert_eq!(Rgb::new(0x11, 0x22, 0x33).bytes(), [0x06, 0x11]);
        assert_eq!(Rgb::from_bytes([0x06, 0x11]), Rgb::new(0x10, 0x20, 0x30));
        assert_eq!(Rgb::RED.bytes(), [0x00, 0xF8]);
        assert_eq!(Rgb::GREEN.bytes(), [0xE0, 0x07]);
        assert_eq!(Rgb::BLUE.bytes(), [0x1F, 0x00]);
    }

    #[test]
    fn fill_sets_every_pixel() {
        let mut frame = [0u8; 4 * BYTES_PER_PIXEL];
        fill(&mut frame, Rgb::RED).unwrap();
        let (pixels, rest) = frame.as_chunks::<BYTES_PER_PIXEL>();
        assert_eq!(rest.len(), 0);
        for p in pixels {
            assert_eq!(*p, Rgb::RED.bytes());
        }
    }

    #[test]
    fn fill_rejects_partial_pixel() {
        let mut frame = [0u8; 3];
        assert_eq!(
            fill(&mut frame, Rgb::RED),
            Err(FrameError::NotWholePixels { len: 3 })
        );
    }

    #[test]
    fn bit_bars_order_and_black_rest() {
        // 40 px wide, 2 rows: 16 bars of 2 px (32 px), 8 px black at the right.
        let width = 40;
        let mut frame = [0xAAu8; 40 * 2 * BYTES_PER_PIXEL];
        bit_bars(&mut frame, width).unwrap();
        for y in 0..2 {
            for (i, bar) in BIT_BARS.iter().enumerate() {
                assert_eq!(pixel(&frame, width, 2 * i, y), bar.bytes(), "bar {i}");
                assert_eq!(pixel(&frame, width, 2 * i + 1, y), bar.bytes(), "bar {i}");
            }
            for x in 32..40 {
                assert_eq!(pixel(&frame, width, x, y), Rgb::BLACK.bytes());
            }
        }
        assert_eq!(pixel(&frame, width, 0, 0), Rgb::new(0x80, 0, 0).bytes()); // R7
        assert_eq!(pixel(&frame, width, 10, 0), Rgb::new(0, 0x80, 0).bytes()); // G7
        assert_eq!(pixel(&frame, width, 31, 0), Rgb::new(0, 0, 0x08).bytes()); // B3
        // Each bar sets exactly one bit of the 16-bit word.
        for bar in BIT_BARS {
            assert_eq!(u16::from_le_bytes(bar.bytes()).count_ones(), 1, "{bar:?}");
        }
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
        assert_eq!(pixel(&frame, w, 1, red_row), Rgb::BLACK.bytes());
        assert_eq!(Rgb::from_bytes(pixel(&frame, w, w - 2, red_row)).r, 0xF8);
        let gray_row = card.ramps_top + 3 * card.ramp_height + card.ramp_height / 2;
        let mid = Rgb::from_bytes(pixel(&frame, w, w / 2, gray_row));
        assert_eq!(mid.r, mid.b);
        assert!((120..=135).contains(&mid.r), "{mid:?}");
        assert!((120..=135).contains(&mid.g), "{mid:?}");
    }

    #[test]
    fn test_card_rejects_bad_geometry() {
        let mut frame = [0u8; 3];
        assert_eq!(
            test_card(&mut frame, 0),
            Err(FrameError::TooNarrow { width: 0 })
        );
        let mut frame = [0u8; 10 * BYTES_PER_PIXEL + 1];
        assert_eq!(
            test_card(&mut frame, 10),
            Err(FrameError::NotWholeRows {
                len: 10 * BYTES_PER_PIXEL + 1,
                width: 10
            })
        );
    }

    #[test]
    fn scroll_copy_turns_rows_left() {
        // 4 px wide, 2 rows. Pixel value = its column + 10 × row, in each byte.
        let width = 4;
        let src: alloc::vec::Vec<u8> = (0..2u8)
            .flat_map(|y| (0..4u8).flat_map(move |x| [x + 10 * y; BYTES_PER_PIXEL]))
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
    fn fill_rect_clips_to_frame() {
        let width = 4;
        let mut frame = [0u8; 4 * 3 * BYTES_PER_PIXEL];
        let rect = Rect {
            x: -1,
            y: 2,
            w: 3,
            h: 5,
        };
        fill_rect(&mut frame, width, rect, Rgb::WHITE).unwrap();
        for y in 0..3 {
            for x in 0..4 {
                let on = y == 2 && x < 2;
                let want = if on { Rgb::WHITE } else { Rgb::BLACK }.bytes();
                assert_eq!(pixel(&frame, width, x, y), want, "{x},{y}");
            }
        }
        // Fully outside: no change, no error.
        let far = Rect {
            x: 10,
            y: 10,
            w: 3,
            h: 3,
        };
        fill_rect(&mut frame, width, far, Rgb::RED).unwrap();
    }

    #[test]
    fn fill_circle_is_round() {
        let width = 21;
        let mut frame = alloc::vec![0u8; 21 * 21 * BYTES_PER_PIXEL];
        fill_circle(&mut frame, width, (10, 10), 5, Rgb::WHITE).unwrap();
        let on = |x, y| pixel(&frame, width, x, y) == Rgb::WHITE.bytes();
        assert!(on(10, 10) && on(15, 10) && on(5, 10) && on(10, 5) && on(10, 15));
        assert!(!on(16, 10) && !on(10, 16) && !on(14, 14));
    }

    #[test]
    fn ball_bounces_off_edges() {
        let mut ball = Ball {
            x: 95,
            y: 10,
            vx: 10,
            vy: -20,
            r: 5,
            color: Rgb::RED,
        };
        ball.step(100, 100);
        assert_eq!((ball.x, ball.y, ball.vx, ball.vy), (95, 5, -10, 20));
        ball.step(100, 100);
        assert_eq!((ball.x, ball.y), (85, 25));
    }

    const WHITE_1X: TextStyle = TextStyle {
        scale: 1,
        color: Rgb::WHITE,
    };

    #[test]
    fn draw_text_draws_glyphs_and_rejects_unknown() {
        let width = 12;
        let mut frame = alloc::vec![0u8; 12 * 7 * BYTES_PER_PIXEL];
        draw_text(&mut frame, width, (0, 0), WHITE_1X, "1.").unwrap();
        // '1': top row 0x04 = column 2 only.
        assert_eq!(pixel(&frame, width, 2, 0), Rgb::WHITE.bytes());
        assert_eq!(pixel(&frame, width, 1, 0), Rgb::BLACK.bytes());
        // '.': starts at column 6, rows 5–6, columns 1–2 of the glyph.
        assert_eq!(pixel(&frame, width, 7, 6), Rgb::WHITE.bytes());
        assert_eq!(
            draw_text(&mut frame, width, (0, 0), WHITE_1X, "x"),
            Err(FrameError::NoGlyph { ch: 'x' })
        );
    }

    #[test]
    fn fps_label_formats_tenths() {
        let mut buf = [0u8; 16];
        assert_eq!(fps_label(695, &mut buf).unwrap(), "69.5 FPS");
        assert_eq!(fps_label(0, &mut buf).unwrap(), "0.0 FPS");
        assert_eq!(fps_label(u32::MAX, &mut buf).unwrap(), "429496729.5 FPS");
    }

    #[test]
    fn demo_draws_and_moves() {
        let (w, h) = (640, 360);
        let mut card = alloc::vec![0u8; w * h * BYTES_PER_PIXEL];
        test_card(&mut card, w).unwrap();
        let mut frame = alloc::vec![0u8; card.len()];
        let mut demo = Demo::new(w, h).unwrap();
        demo.draw(&mut frame, &card, "69.5 FPS").unwrap();
        // First ball (red, r 30) at (100, 80).
        assert_eq!(
            pixel(&frame, w, 100, 80),
            Rgb::new(0xFF, 0x30, 0x30).bytes()
        );
        demo.step();
        demo.draw(&mut frame, &card, "1 FPS").unwrap();
        assert_eq!(
            pixel(&frame, w, 105, 83),
            Rgb::new(0xFF, 0x30, 0x30).bytes()
        );
        // The card moved 4 px left: column 0 now shows card column 4.
        assert_eq!(pixel(&frame, w, 0, 200), pixel(&card, w, 4, 200));
    }

    #[test]
    fn bit_bars_rejects_bad_geometry() {
        let mut frame = [0u8; 15 * BYTES_PER_PIXEL];
        assert_eq!(
            bit_bars(&mut frame, 15),
            Err(FrameError::TooNarrow { width: 15 })
        );
        let mut frame = [0u8; 32 * BYTES_PER_PIXEL + 1];
        assert_eq!(
            bit_bars(&mut frame, 32),
            Err(FrameError::NotWholeRows {
                len: 32 * BYTES_PER_PIXEL + 1,
                width: 32
            })
        );
    }
}
