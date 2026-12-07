//! The animation demo and the frame rate label.

use crate::{Ball, FrameError, MAX_SIDE, Rect, Rgb, TextStyle, draw_text, fill_rect, scroll_copy};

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
