//! Writes a 640×360 frame as a binary PPM to stdout, for a look on the host.
//! Usage: `cargo run -p testcard --example preview [card|demo] > frame.ppm`.
//! `demo` shows the demo frame after 30 steps.

use std::io::{self, Write};

const WIDTH: usize = 640;
const HEIGHT: usize = 360;

fn main() -> io::Result<()> {
    let to_io = |e| io::Error::other(format!("testcard: {e:?}"));
    let mode = std::env::args().nth(1).unwrap_or_else(|| "card".to_owned());
    let mut card = vec![0u8; WIDTH * HEIGHT * testcard::BYTES_PER_PIXEL];
    testcard::test_card(&mut card, WIDTH).map_err(to_io)?;
    let frame = match mode.as_str() {
        "card" => card,
        "demo" => {
            let mut demo = testcard::Demo::new(WIDTH, HEIGHT).map_err(to_io)?;
            for _ in 0..30 {
                demo.step();
            }
            let mut frame = vec![0u8; card.len()];
            let mut buf = [0u8; 16];
            let label = testcard::fps_label(695, &mut buf).map_err(io::Error::other)?;
            demo.draw(&mut frame, &card, label).map_err(to_io)?;
            frame
        }
        other => {
            return Err(io::Error::other(format!(
                "unknown mode {other:?}: use card or demo"
            )));
        }
    };
    // The frame is RGB565. PPM wants 8-bit R, G, B.
    let rgb: Vec<u8> = frame
        .as_chunks::<{ testcard::BYTES_PER_PIXEL }>()
        .0
        .iter()
        .flat_map(|px| {
            let c = testcard::Rgb::from_bytes(*px);
            [c.r, c.g, c.b]
        })
        .collect();
    let mut out = io::stdout().lock();
    write!(out, "P6\n{WIDTH} {HEIGHT}\n255\n")?;
    out.write_all(&rgb)?;
    out.flush()
}
