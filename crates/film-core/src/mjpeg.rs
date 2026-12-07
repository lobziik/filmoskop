//! MJPEG stream: JPEG frames one after another, as `ffmpeg -f mjpeg` writes them. A frame starts
//! with SOI (`FF D8`) and ends with EOI (`FF D9`). Entropy-coded data never has an unstuffed
//! `FF D9`, so the first EOI after an SOI ends the frame. Frames with an embedded thumbnail (EXIF)
//! are not supported: the thumbnail EOI would end the frame early.

use core::ops::Range;

const SOI: [u8; 2] = [0xFF, 0xD8];
const EOI: [u8; 2] = [0xFF, 0xD9];

/// Result of [`scan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scan {
    /// A complete frame at this range of the data, SOI and EOI included.
    Frame(Range<usize>),
    /// No complete frame. Keep the data from `keep_from` on, read more after it, and scan again.
    /// The bytes before `keep_from` are not part of any frame.
    NeedMore {
        /// First byte to keep.
        keep_from: usize,
    },
}

/// Finds the first complete frame in `data`.
pub fn scan(data: &[u8]) -> Scan {
    let Some(soi) = find(data, SOI) else {
        // A final `FF` can be the first byte of an SOI that the next read completes.
        let keep_from = if data.last() == Some(&0xFF) {
            data.len().saturating_sub(1)
        } else {
            data.len()
        };
        return Scan::NeedMore { keep_from };
    };
    let body_start = soi.saturating_add(SOI.len());
    // `find` returned a full SOI, so `body_start` ≤ `data.len()`.
    let Some(after_soi) = data.get(body_start..) else {
        return Scan::NeedMore { keep_from: soi };
    };
    match find(after_soi, EOI) {
        Some(eoi) => Scan::Frame(soi..body_start.saturating_add(eoi).saturating_add(EOI.len())),
        None => Scan::NeedMore { keep_from: soi },
    }
}

/// Index of the first `pair` in `data`.
fn find(data: &[u8], pair: [u8; 2]) -> Option<usize> {
    data.windows(2).position(|w| w == pair)
}

#[cfg(test)]
mod tests {
    extern crate alloc;

    use alloc::vec::Vec;

    use super::*;

    /// A fake frame: SOI, `body`, EOI.
    fn frame(body: &[u8]) -> Vec<u8> {
        [&SOI[..], body, &EOI[..]].concat()
    }

    #[test]
    fn finds_frames_in_order() {
        let a = frame(&[1, 2, 0xFF, 0x00, 3]); // FF 00: stuffed byte, not a marker
        let b = frame(&[4, 5]);
        let data = [a.clone(), b.clone()].concat();
        assert_eq!(scan(&data), Scan::Frame(0..a.len()));
        assert_eq!(scan(&data[a.len()..]), Scan::Frame(0..b.len()));
    }

    #[test]
    fn skips_bytes_before_soi() {
        let a = frame(&[7]);
        let data = [&[0u8, 0x12, 0xFF][..], &a[..]].concat();
        assert_eq!(scan(&data), Scan::Frame(3..3 + a.len()));
    }

    #[test]
    fn incomplete_frame_keeps_from_soi() {
        let a = frame(&[1, 2, 3]);
        let cut = &[&[9u8, 9][..], &a[..a.len() - 1]].concat();
        assert_eq!(scan(cut), Scan::NeedMore { keep_from: 2 });
    }

    #[test]
    fn no_soi_keeps_a_trailing_ff() {
        assert_eq!(scan(&[1, 2, 3]), Scan::NeedMore { keep_from: 3 });
        assert_eq!(scan(&[1, 2, 0xFF]), Scan::NeedMore { keep_from: 2 });
        assert_eq!(scan(&[]), Scan::NeedMore { keep_from: 0 });
    }

    #[test]
    fn split_marker_across_reads() {
        let a = frame(&[1, 2]);
        // First read ends inside the EOI marker.
        let first = &a[..a.len() - 1];
        assert_eq!(scan(first), Scan::NeedMore { keep_from: 0 });
        assert_eq!(scan(&a), Scan::Frame(0..a.len()));
    }
}
