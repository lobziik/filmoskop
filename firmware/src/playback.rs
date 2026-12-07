//! The drawing thread: test card, videos, films and the animation demo, in a loop.

use core::time::Duration;
use std::time::Instant;

use esp_idf_svc::hal::delay::FreeRtos;
use testcard::Rgb;

use crate::error::BootError;
use crate::media::Media;
use crate::{ffi, films, video};

/// What the drawing thread shows, in order.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// The test card.
    Card,
    /// Every video on the SD card, at [`VIDEO_FPS`].
    Video,
    /// Every film on the SD card, frame by frame.
    Films,
    /// [`testcard::Demo`], with the frame rate on screen.
    Demo,
}

/// Steps in display order, with the time for each: the whole step, or one film frame. A video
/// plays to its end; its time is not used.
const STEPS: [(Step, u32); 4] = [
    (Step::Card, 3000),
    (Step::Video, 0),
    (Step::Films, 2000),
    (Step::Demo, 10_000),
];

/// Frames per second of the MJPEG videos. The files have no header with the rate: they are made at
/// 30 fps, two output frames each at 60 Hz (`docs/notes/content.md`).
const VIDEO_FPS: u32 = 30;

/// Bytes to read from a video file at a time.
pub(crate) const VIDEO_READ_BYTES: usize = 64 * 1024;

/// Shows [`STEPS`] in a loop. Runs on the drawing thread and owns the panel and the decoder.
pub(crate) fn render(
    mut panel: ffi::RgbPanel,
    mut decoder: ffi::JpegDecoder,
    mut media: Media,
    card: &[u8],
) -> Result<(), BootError> {
    let sync = panel.frame_sync()?;
    loop {
        for (step, time_ms) in STEPS {
            log::info!("Step {step:?}");
            match step {
                Step::Card => {
                    testcard::test_card(panel.back_mut(), video::H_RES.into())
                        .map_err(BootError::Frame)?;
                    panel.present(&sync)?;
                    FreeRtos::delay_ms(time_ms);
                }
                Step::Video => {
                    for path in &media.videos {
                        play_video(&mut panel, &sync, &mut decoder, path, &mut media.video_buf)?;
                    }
                }
                Step::Films => {
                    for film in &media.films {
                        slideshow(&mut panel, &sync, &mut decoder, film, time_ms)?;
                    }
                }
                Step::Demo => {
                    demo(
                        &mut panel,
                        &sync,
                        card,
                        Duration::from_millis(time_ms.into()),
                    )?;
                }
            }
        }
    }
}

/// Decodes `jpeg` and copies the first 360 rows into the back buffer. Does not show it.
fn decode_into_back(
    panel: &mut ffi::RgbPanel,
    decoder: &mut ffi::JpegDecoder,
    jpeg: &[u8],
    path: &std::path::Path,
) -> Result<(), BootError> {
    let picture = decoder.decode(jpeg).map_err(|err| BootError::Decode {
        path: path.to_path_buf(),
        err,
    })?;
    let back = panel.back_mut();
    let size_err = || BootError::FrameSize {
        path: path.to_path_buf(),
        width: picture.width,
        height: picture.height,
        bytes: picture.pixels.len(),
    };
    if picture.width != u32::from(video::H_RES) || picture.height != u32::from(video::V_RES) {
        return Err(size_err());
    }
    let pixels = picture.pixels.get(..back.len()).ok_or_else(size_err)?;
    back.copy_from_slice(pixels);
    Ok(())
}

/// Plays the MJPEG stream at `path` at [`VIDEO_FPS`]: read, cut into frames
/// (`film_core::mjpeg`), decode, show each frame at its time. A late frame is shown late, not
/// skipped. The frame loop does not log or allocate; it logs a summary at the end.
fn play_video(
    panel: &mut ffi::RgbPanel,
    sync: &ffi::FrameSync,
    decoder: &mut ffi::JpegDecoder,
    path: &std::path::Path,
    buf: &mut [u8],
) -> Result<(), BootError> {
    use std::io::Read as _;

    use film_core::mjpeg::Scan;

    let read_err = |err| BootError::Read {
        path: path.to_path_buf(),
        err,
    };
    let max = buf.len().saturating_sub(VIDEO_READ_BYTES);
    let too_large = || BootError::VideoFrameTooLarge {
        path: path.to_path_buf(),
        max,
    };
    let mut file = std::fs::File::open(path).map_err(read_err)?;
    let period = Duration::from_secs(1) / VIDEO_FPS;
    let start = Instant::now();
    // Unscanned data is `buf[begin..end]`.
    let (mut begin, mut end) = (0usize, 0usize);
    let (mut frames, mut late) = (0u32, 0u32);
    let mut slowest = Duration::ZERO;
    loop {
        let data = buf.get(begin..end).ok_or_else(too_large)?;
        match film_core::mjpeg::scan(data) {
            Scan::Frame(range) => {
                let t0 = Instant::now();
                let jpeg = data.get(range.clone()).ok_or_else(too_large)?;
                decode_into_back(panel, decoder, jpeg, path)?;
                begin += range.end;
                frames += 1;
                slowest = slowest.max(t0.elapsed());
                // Frame n is due at start + n × period; `present` then waits for the next VSYNC.
                let due = start + period * frames;
                let now = Instant::now();
                if let Some(wait) = due.checked_duration_since(now) {
                    // The wait is at most one period, less than a second.
                    FreeRtos::delay_ms(wait.min(period).subsec_millis());
                } else if now.duration_since(due) > period {
                    late += 1;
                }
                panel.present(sync)?;
            }
            Scan::NeedMore { keep_from } => {
                // Move the kept bytes to the start, then read more after them.
                let keep = begin + keep_from;
                buf.copy_within(keep..end, 0);
                end -= keep;
                begin = 0;
                let room = buf
                    .get_mut(end..end + VIDEO_READ_BYTES)
                    .ok_or_else(too_large)?;
                let n = file.read(room).map_err(read_err)?;
                if n == 0 {
                    break;
                }
                end += n;
            }
        }
    }
    let secs = start.elapsed().as_secs_f64();
    log::info!(
        "video {}: {frames} frames in {secs:.1} s ({:.1} fps), {late} late, slowest frame {:.1} ms",
        path.display(),
        f64::from(frames) / secs,
        slowest.as_secs_f64() * 1000.0
    );
    Ok(())
}

/// Shows each frame of `film` for `frame_ms`: read the file, decode it with the hardware decoder,
/// copy it into the back buffer, show it. Logs the time of each part.
fn slideshow(
    panel: &mut ffi::RgbPanel,
    sync: &ffi::FrameSync,
    decoder: &mut ffi::JpegDecoder,
    film: &films::Film,
    frame_ms: u32,
) -> Result<(), BootError> {
    log::info!("Film {}: {} frames", film.name, film.frames.len());
    for (i, path) in film.frames.iter().enumerate() {
        let t0 = Instant::now();
        let jpeg = std::fs::read(path).map_err(|err| BootError::Read {
            path: path.clone(),
            err,
        })?;
        let t1 = Instant::now();
        let picture = decoder.decode(&jpeg).map_err(|err| BootError::Decode {
            path: path.clone(),
            err,
        })?;
        let t2 = Instant::now();
        let back = panel.back_mut();
        let size_err = || BootError::FrameSize {
            path: path.clone(),
            width: picture.width,
            height: picture.height,
            bytes: picture.pixels.len(),
        };
        if picture.width != u32::from(video::H_RES) || picture.height != u32::from(video::V_RES) {
            return Err(size_err());
        }
        let pixels = picture.pixels.get(..back.len()).ok_or_else(size_err)?;
        back.copy_from_slice(pixels);
        let t3 = Instant::now();
        if film.name.eq_ignore_ascii_case("test") && i == 0 {
            log_corners(back);
        }
        panel.present(sync)?;
        log::info!(
            "{}: {} B, read {:.1} ms, decode {:.1} ms, copy {:.1} ms",
            path.display(),
            jpeg.len(),
            (t1 - t0).as_secs_f64() * 1000.0,
            (t2 - t1).as_secs_f64() * 1000.0,
            (t3 - t2).as_secs_f64() * 1000.0,
        );
        FreeRtos::delay_ms(frame_ms);
    }
    Ok(())
}

/// Logs the corner square colors of the test card frame (`films/test/0001.jpg`). The card has red
/// top left, green top right, blue bottom left, white bottom right: a swap shows a wrong byte or
/// color order from the decoder.
fn log_corners(frame: &[u8]) {
    let w = usize::from(video::H_RES);
    let h = usize::from(video::V_RES);
    for (name, x, y) in [
        ("top left (red)", 5, 5),
        ("top right (green)", w - 6, 5),
        ("bottom left (blue)", 5, h - 6),
        ("bottom right (white)", w - 6, h - 6),
    ] {
        let at = (y * w + x) * testcard::BYTES_PER_PIXEL;
        match frame.get(at..at + testcard::BYTES_PER_PIXEL) {
            Some(&[lo, hi]) => log::info!("corner {name}: {:?}", Rgb::from_bytes([lo, hi])),
            _ => log::error!("corner {name}: outside the frame"),
        }
    }
}

/// Runs [`testcard::Demo`] for `duration`. Each frame is drawn off screen and shown at a frame
/// boundary, so the rate is at most the output rate (about 60 Hz). The frame rate of the last
/// second shows on screen. The loop does not log or allocate; it logs the min, mean and max rate
/// at the end.
fn demo(
    panel: &mut ffi::RgbPanel,
    sync: &ffi::FrameSync,
    card: &[u8],
    duration: Duration,
) -> Result<(), BootError> {
    let mut demo =
        testcard::Demo::new(video::H_RES.into(), video::V_RES.into()).map_err(BootError::Frame)?;
    let mut label_buf = [0u8; 16];
    let mut label_tenths = 0u32;
    let start = Instant::now();
    let mut window = Instant::now();
    let mut window_frames = 0u32;
    let (mut total_frames, mut min_tenths, mut max_tenths) = (0u32, u32::MAX, 0u32);
    while start.elapsed() < duration {
        let label =
            testcard::fps_label(label_tenths, &mut label_buf).map_err(|_| BootError::Label)?;
        demo.draw(panel.back_mut(), card, label)
            .map_err(BootError::Frame)?;
        panel.present(sync)?;
        demo.step();
        window_frames += 1;
        total_frames += 1;
        let elapsed = window.elapsed();
        if elapsed >= Duration::from_secs(1) {
            // Tenths of frames per second: frames × 10 000 / milliseconds.
            let ms = elapsed.as_millis().max(1);
            label_tenths = u32::try_from(u128::from(window_frames) * 10_000 / ms)
                .map_err(|_| BootError::Label)?;
            min_tenths = min_tenths.min(label_tenths);
            max_tenths = max_tenths.max(label_tenths);
            window = Instant::now();
            window_frames = 0;
        }
    }
    let mean = f64::from(total_frames) / start.elapsed().as_secs_f64();
    log::info!(
        "demo: {total_frames} frames, mean {mean:.1} fps, min {}.{} fps, max {}.{} fps",
        min_tenths / 10,
        min_tenths % 10,
        max_tenths / 10,
        max_tenths % 10,
    );
    Ok(())
}
