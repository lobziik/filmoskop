//! Boot and runtime errors. `main` returns them; ESP-IDF prints the `Debug` form.

use core::fmt;

use dlpc2607::Register;
use esp_idf_svc::hal::i2c::I2cError;
use esp_idf_svc::sys::EspError;
use testcard::FrameError;

use crate::{ffi, films, video};

/// Failures during boot.
pub(crate) enum BootError {
    /// ESP-IDF found no PSRAM. Check `CONFIG_SPIRAM` in `sdkconfig.defaults`.
    NoPsram,
    /// ESP-IDF driver call failed.
    Esp(EspError),
    /// An expected I2C device did not answer.
    NoDevice {
        addr: u8,
        name: &'static str,
        err: EspError,
    },
    /// The DLPC did not answer. Check 5 V on the EVM, P2.15 (`PROJ_ON_EXT`), P2.19/20 (I2C).
    DlpcNoAnswer(I2cError),
    /// A DLPC register read or write failed after the DLPC answered.
    Dlpc(I2cError),
    /// A register read gave a value different from the written value.
    Readback {
        reg: Register,
        wrote: u32,
        read: u32,
    },
    /// The RGB panel did not start.
    Panel(ffi::RgbPanelError),
    /// The frame buffer does not match the frame geometry.
    Frame(FrameError),
    /// An auto framing back porch does not fit in 12 bits.
    AutoFramingRange(u16),
    /// The frame rate label does not fit in its buffer.
    Label,
    /// The drawing thread panicked.
    RenderPanic,
    /// The drawing thread did not start: no memory for its stack.
    RenderSpawn,
    /// The SD card did not start or mount.
    Sd(EspError),
    /// The film list on the SD card is wrong.
    Films(films::FilmsError),
    /// A frame file could not be read.
    Read {
        path: std::path::PathBuf,
        err: std::io::Error,
    },
    /// The JPEG decoder failed.
    Jpeg(ffi::JpegError),
    /// A frame file could not be decoded.
    Decode {
        path: std::path::PathBuf,
        err: ffi::JpegError,
    },
    /// A frame is not 640x360 or decoded to too few bytes.
    FrameSize {
        path: std::path::PathBuf,
        width: u32,
        height: u32,
        bytes: usize,
    },
    /// A video has a frame larger than the read buffer, or no frame end.
    VideoFrameTooLarge {
        path: std::path::PathBuf,
        max: usize,
    },
    /// A file is larger than its read buffer.
    FileTooLarge {
        path: std::path::PathBuf,
        max: usize,
    },
    /// No memory for a buffer.
    NoMemory { what: &'static str, bytes: usize },
}

/// ESP-IDF prints the `Debug` form when `main` returns an error, so it has the full message.
impl fmt::Debug for BootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPsram => write!(f, "no PSRAM. Check CONFIG_SPIRAM in sdkconfig.defaults."),
            Self::Esp(err) => write!(f, "ESP-IDF call failed: {err}"),
            Self::NoDevice { addr, name, err } => write!(
                f,
                "no answer from {name} at 0x{addr:02X}: {err}. Check SDA (GPIO7), SCL (GPIO8) and, \
                 for the DLPC, 5 V on the EVM, D3 LED and P2.15 PROJ_ON_EXT."
            ),
            Self::DlpcNoAnswer(err) => write!(
                f,
                "DLPC at 0x1B does not answer ({err:?}). Check 5 V on the EVM, D3 LED, \
                 P2.15 PROJ_ON_EXT, P2.19/P2.20 I2C."
            ),
            Self::Dlpc(err) => write!(f, "DLPC I2C transfer failed: {err:?}"),
            Self::Readback { reg, wrote, read } => {
                write!(f, "DLPC {reg:?}: wrote 0x{wrote:08X}, read 0x{read:08X}")
            }
            Self::Panel(err) => write!(f, "RGB panel did not start: {err:?}"),
            Self::Frame(err) => write!(f, "frame buffer does not match the frame: {err:?}"),
            Self::Label => write!(f, "frame rate label does not fit in its buffer"),
            Self::RenderPanic => write!(f, "drawing thread panicked"),
            Self::RenderSpawn => write!(f, "drawing thread did not start: no memory for its stack"),
            Self::Sd(err) => write!(
                f,
                "SD card: {err}. Is a FAT32 card in the slot? See scripts/prepare_frames.sh."
            ),
            Self::Films(err) => write!(f, "films on the SD card: {err:?}"),
            Self::Read { path, err } => write!(f, "cannot read {}: {err}", path.display()),
            Self::Jpeg(err) => write!(f, "{err:?}"),
            Self::Decode { path, err } => write!(f, "{}: {err:?}", path.display()),
            Self::FrameSize {
                path,
                width,
                height,
                bytes,
            } => write!(
                f,
                "{}: {width}x{height}, {bytes} bytes decoded; want {}x{}. Use scripts/prepare_frames.sh.",
                path.display(),
                video::H_RES,
                video::V_RES
            ),
            Self::VideoFrameTooLarge { path, max } => write!(
                f,
                "{}: a frame is larger than {max} bytes, or has no JPEG end marker",
                path.display()
            ),
            Self::FileTooLarge { path, max } => write!(
                f,
                "{}: larger than {max} bytes. Use a lower quality (Q) in prepare_frames.sh.",
                path.display()
            ),
            Self::NoMemory { what, bytes } => write!(f, "no memory for {what} ({bytes} bytes)"),
            Self::AutoFramingRange(v) => {
                write!(f, "auto framing back porch {v} does not fit in 12 bits")
            }
        }
    }
}

impl From<EspError> for BootError {
    fn from(err: EspError) -> Self {
        Self::Esp(err)
    }
}
