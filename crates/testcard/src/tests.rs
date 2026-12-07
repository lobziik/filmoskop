//! Host tests of the test frames.

extern crate alloc;

use super::*;
use crate::card::Card;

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
    let first =
        |y: usize| -> alloc::vec::Vec<u8> { (0..4).map(|x| pixel(&dst, width, x, y)[0]).collect() };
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
