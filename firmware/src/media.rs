//! The SD card and what is on it: mount, film and video lists, JPEG decoder, boot check.

use std::time::Instant;

use esp_idf_svc::fs::fatfs::Fatfs;
use esp_idf_svc::hal::gpio::{AnyIOPin, Gpio39, Gpio40, Gpio41, Gpio42, Gpio43, Gpio44};
use esp_idf_svc::hal::sd::mmc::{SDMMC0, SdMmcHostConfiguration, SdMmcHostDriver};
use esp_idf_svc::hal::sd::{SdCardConfiguration, SdCardDriver};
use esp_idf_svc::io::vfs::MountedFatfs;

use crate::error::BootError;
use crate::{ffi, films, video};

/// Files open at the same time on the SD card.
const SD_MAX_FILES: usize = 4;

/// SD clock: High Speed mode. The driver falls back to 20 MHz if the card does not support it.
const SD_SPEED_KHZ: u32 = 40_000;

/// Largest frame file. A 640x360 frame at Q=3 is 10–60 KiB.
const JPEG_MAX_FILE_BYTES: usize = 512 * 1024;

/// SD card slot 0 pins. They are fixed on the P4: CMD 44, CLK 43, D0–D3 39–42
/// (`soc/sdmmc_pins.h`).
pub(crate) struct SdPins {
    pub(crate) cmd: Gpio44<'static>,
    pub(crate) clk: Gpio43<'static>,
    pub(crate) d0: Gpio39<'static>,
    pub(crate) d1: Gpio40<'static>,
    pub(crate) d2: Gpio41<'static>,
    pub(crate) d3: Gpio42<'static>,
}

/// The mounted SD card. Drop unmounts it.
pub(crate) type MountedSd = MountedFatfs<Fatfs<SdCardDriver<SdMmcHostDriver<'static>>>>;

/// Starts the SD card in 4-bit mode and mounts its FAT file system at [`films::MOUNT`]. A separate
/// function keeps the driver structs out of the stack frame of `main`.
pub(crate) fn mount_sd(slot: SDMMC0<'static>, pins: SdPins) -> Result<MountedSd, BootError> {
    let host = SdMmcHostDriver::new_4bits(
        slot,
        pins.cmd,
        pins.clk,
        pins.d0,
        pins.d1,
        pins.d2,
        pins.d3,
        None::<AnyIOPin<'_>>,
        None::<AnyIOPin<'_>>,
        &SdMmcHostConfiguration::new(),
    )
    .map_err(BootError::Sd)?;
    let mut card_config = SdCardConfiguration::new();
    card_config.speed_khz = SD_SPEED_KHZ;
    let card = SdCardDriver::new_mmc(host, &card_config).map_err(BootError::Sd)?;
    let fatfs = Fatfs::new_sdcard(0, card).map_err(BootError::Sd)?;
    MountedFatfs::mount(fatfs, films::MOUNT, SD_MAX_FILES).map_err(BootError::Sd)
}

/// Decodes the first frame of each film before the video starts: a bad file shows at boot, and
/// the decoder works without the LCD DMA on the PSRAM.
fn check_films(
    decoder: &mut ffi::JpegDecoder,
    films: &[films::Film],
    buf: &mut [u8],
) -> Result<(), BootError> {
    for film in films {
        let Some(path) = film.frames.first() else {
            continue;
        };
        let t0 = Instant::now();
        let len = read_file(path, buf)?;
        let jpeg = buf.get(..len).ok_or(BootError::FileTooLarge {
            path: path.clone(),
            max: buf.len(),
        })?;
        let picture = decoder.decode(jpeg).map_err(|err| BootError::Decode {
            path: path.clone(),
            err,
        })?;
        log::info!(
            "boot check {}: {}x{}, {} B out, {:.1} ms",
            path.display(),
            picture.width,
            picture.height,
            picture.pixels.len(),
            t0.elapsed().as_secs_f64() * 1000.0
        );
    }
    Ok(())
}

/// What is on the SD card, and the buffers to read it.
pub(crate) struct Media {
    pub(crate) films: Vec<films::Film>,
    pub(crate) videos: Vec<std::path::PathBuf>,
    pub(crate) bufs: SdBufs,
}

/// SD read buffers. Both are DMA-aligned: the SD driver then reads straight into them, 11 MB/s
/// instead of 1.6 MB/s into a `Vec` (measured 2026-12-08, 40 MHz).
pub(crate) struct SdBufs {
    /// A whole film frame file, or the unscanned part of a video stream.
    pub(crate) file: ffi::DmaBuf,
    /// One video read. The SD reads into it, then the data moves to `file`: a read straight into
    /// `file` would start at an unaligned offset.
    pub(crate) read: ffi::DmaBuf,
}

/// Bytes to read from the SD card at a time.
pub(crate) const READ_CHUNK_BYTES: usize = 64 * 1024;

// Each read in `read_file` starts at a multiple of the chunk; it must stay DMA-aligned.
const _: () = assert!(READ_CHUNK_BYTES.is_multiple_of(ffi::DMA_ALIGN));

/// Reads the whole file at `path` into `buf` and returns its length. Each read starts at a
/// multiple of [`READ_CHUNK_BYTES`], so it stays DMA-aligned.
pub(crate) fn read_file(path: &std::path::Path, buf: &mut [u8]) -> Result<usize, BootError> {
    use std::io::Read as _;

    let read_err = |err| BootError::Read {
        path: path.to_path_buf(),
        err,
    };
    let mut file = std::fs::File::open(path).map_err(read_err)?;
    let mut len = 0;
    loop {
        let end = (len + READ_CHUNK_BYTES).min(buf.len());
        let Some(room) = buf.get_mut(len..end).filter(|r| !r.is_empty()) else {
            return Err(BootError::FileTooLarge {
                path: path.to_path_buf(),
                max: buf.len(),
            });
        };
        let n = file.read(room).map_err(read_err)?;
        if n == 0 {
            return Ok(len);
        }
        len += n;
    }
}

/// Lists the films and videos on the SD card, starts the JPEG decoder and decodes the first frame
/// of each film. A separate function keeps these out of the stack frame of `main`.
pub(crate) fn load_media() -> Result<(Media, ffi::JpegDecoder), BootError> {
    let films = films::list().map_err(BootError::Films)?;
    for film in &films {
        log::info!("film {}: {} frames", film.name, film.frames.len());
    }
    let videos = films::list_videos().map_err(BootError::Films)?;
    for video in &videos {
        log::info!("video {}", video.display());
    }
    // Output: room for 16 extra rows, a 4:2:0 JPEG decodes in 16-row blocks (360 → 368).
    let mut decoder = ffi::JpegDecoder::new(
        JPEG_MAX_FILE_BYTES,
        usize::from(video::H_RES) * (usize::from(video::V_RES) + 16) * testcard::BYTES_PER_PIXEL,
    )
    .map_err(BootError::Jpeg)?;
    // Allocated once here, not in the frame loop.
    let no_memory = |bytes| BootError::NoMemory {
        what: "SD read buffer",
        bytes,
    };
    let file_bytes = JPEG_MAX_FILE_BYTES + READ_CHUNK_BYTES;
    let mut file = ffi::DmaBuf::new(file_bytes).ok_or_else(|| no_memory(file_bytes))?;
    let read = ffi::DmaBuf::new(READ_CHUNK_BYTES).ok_or_else(|| no_memory(READ_CHUNK_BYTES))?;
    check_films(&mut decoder, &films, &mut file)?;
    let media = Media {
        films,
        videos,
        bufs: SdBufs { file, read },
    };
    Ok((media, decoder))
}
