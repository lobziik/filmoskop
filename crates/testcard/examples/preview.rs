//! Writes the 640×360 test card as a binary PPM to stdout, for a look on the host.
//! Usage: `cargo run -p testcard --example preview > card.ppm`.

use std::io::{self, Write};

const WIDTH: usize = 640;
const HEIGHT: usize = 360;

fn main() -> io::Result<()> {
    let mut frame = vec![0u8; WIDTH * HEIGHT * testcard::BYTES_PER_PIXEL];
    testcard::test_card(&mut frame, WIDTH)
        .map_err(|e| io::Error::other(format!("test card: {e:?}")))?;
    // The frame is B, G, R. PPM wants R, G, B.
    for px in frame.as_chunks_mut::<3>().0 {
        px.swap(0, 2);
    }
    let mut out = io::stdout().lock();
    write!(out, "P6\n{WIDTH} {HEIGHT}\n255\n")?;
    out.write_all(&frame)?;
    out.flush()
}
