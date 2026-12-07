//! Hardware JPEG decoder. Part of the unsafe FFI module.

use core::ffi::c_int;
use core::ptr;

use esp_idf_svc::sys::{self, EspError, esp};

/// The hardware JPEG decoder with its own input and output buffers. Both come from
/// `jpeg_alloc_decoder_mem`, as in the ESP-IDF decoder tests: the decoder DMA reads external
/// memory, and a small `Vec` can be in internal RAM (a decode from a `Vec` timed out on
/// 2026-12-07).
pub(crate) struct JpegDecoder {
    handle: sys::jpeg_decoder_handle_t,
    input: *mut u8,
    input_len: usize,
    out: *mut u8,
    out_len: usize,
}

// SAFETY: the decoder handle and the buffers have no thread affinity in ESP-IDF. All access goes
// through `&mut self`.
unsafe impl Send for JpegDecoder {}

impl core::fmt::Debug for JpegDecoder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("JpegDecoder")
            .field("input_len", &self.input_len)
            .field("out_len", &self.out_len)
            .finish_non_exhaustive()
    }
}

/// Failures of [`JpegDecoder`].
pub(crate) enum JpegError {
    /// An ESP-IDF call failed. For a bad file this is usually `ESP_ERR_INVALID_ARG`: not baseline
    /// JPEG, or damaged.
    Esp(EspError),
    /// No memory for a decoder buffer.
    NoMemory { want: usize },
    /// The file is larger than the input buffer.
    InputTooLarge { len: usize, max: usize },
    /// A length does not fit in `u32`.
    TooLarge,
}

impl core::fmt::Debug for JpegError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Esp(err) => write!(
                f,
                "JPEG decoder: {err}. Baseline JPEG only, see scripts/prepare_frames.sh"
            ),
            Self::NoMemory { want } => {
                write!(f, "JPEG decoder: no memory for a {want}-byte buffer")
            }
            Self::InputTooLarge { len, max } => {
                write!(
                    f,
                    "JPEG file of {len} bytes, at most {max}: use a lower quality (Q)"
                )
            }
            Self::TooLarge => write!(f, "JPEG buffer larger than 4 GiB"),
        }
    }
}

impl From<EspError> for JpegError {
    fn from(err: EspError) -> Self {
        Self::Esp(err)
    }
}

/// One decoded picture: RGB565 little-endian, rows of `width` pixels. The rows can be padded at
/// the bottom to whole JPEG blocks.
#[derive(Debug)]
pub(crate) struct Decoded<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: &'a [u8],
}

/// Longest time for one picture. A 640x360 frame takes a few milliseconds.
const JPEG_TIMEOUT_MS: c_int = 200;

impl JpegDecoder {
    /// Starts the decoder with an input buffer of at least `input_len` bytes (the largest JPEG
    /// file) and an output buffer of at least `out_len` bytes.
    pub(crate) fn new(input_len: usize, out_len: usize) -> Result<Self, JpegError> {
        let cfg = sys::jpeg_decode_engine_cfg_t {
            intr_priority: 0,
            timeout_ms: JPEG_TIMEOUT_MS,
        };
        let mut handle = ptr::null_mut();
        // SAFETY: `cfg` and `handle` are valid for the duration of the call.
        esp!(unsafe { sys::jpeg_new_decoder_engine(&raw const cfg, &raw mut handle) })?;
        let (input, input_len) = alloc_decoder_mem(
            input_len,
            sys::jpeg_dec_buffer_alloc_direction_t_JPEG_DEC_ALLOC_INPUT_BUFFER,
        )?;
        let (out, out_len) = alloc_decoder_mem(
            out_len,
            sys::jpeg_dec_buffer_alloc_direction_t_JPEG_DEC_ALLOC_OUTPUT_BUFFER,
        )?;
        Ok(Self {
            handle,
            input,
            input_len,
            out,
            out_len,
        })
    }

    /// Decodes `jpeg` to RGB565 little-endian, the frame buffer format. Copies `jpeg` into the
    /// decoder input buffer first.
    pub(crate) fn decode(&mut self, jpeg: &[u8]) -> Result<Decoded<'_>, JpegError> {
        if jpeg.len() > self.input_len {
            return Err(JpegError::InputTooLarge {
                len: jpeg.len(),
                max: self.input_len,
            });
        }
        // SAFETY: `input` is valid for `input_len` ≥ `jpeg.len()` bytes, never freed, and used
        // only through `&mut self`.
        let input = unsafe { core::slice::from_raw_parts_mut(self.input, jpeg.len()) };
        input.copy_from_slice(jpeg);
        let len = u32::try_from(jpeg.len()).map_err(|_| JpegError::TooLarge)?;
        let out_len = u32::try_from(self.out_len).map_err(|_| JpegError::TooLarge)?;
        let mut info = sys::jpeg_decode_picture_info_t::default();
        // SAFETY: `input` is valid for `len` bytes, `info` for the duration of the call.
        esp!(unsafe { sys::jpeg_decoder_get_info(self.input, len, &raw mut info) })?;
        let cfg = sys::jpeg_decode_cfg_t {
            output_format: sys::jpeg_dec_output_format_t_JPEG_DECODE_OUT_FORMAT_RGB565,
            // "BGR" is the little-endian order of the 16-bit word: our frame buffer format.
            rgb_order: sys::color_rgb_element_order_t_COLOR_RGB_ELEMENT_ORDER_BGR,
            conv_std: sys::jpeg_yuv_rgb_conv_std_t_JPEG_YUV_RGB_CONV_STD_BT601,
        };
        let mut written = 0u32;
        // SAFETY: `input` is valid for `len` bytes and not changed during the call. `out` is valid
        // for `out_len` bytes; the driver writes at most that and syncs the cache after the DMA.
        esp!(unsafe {
            sys::jpeg_decoder_process(
                self.handle,
                &raw const cfg,
                self.input,
                len,
                self.out,
                out_len,
                &raw mut written,
            )
        })?;
        let written = usize::try_from(written)
            .map_err(|_| JpegError::TooLarge)?
            .min(self.out_len);
        // SAFETY: the driver wrote `written` ≤ `out_len` bytes at `out` and the call has returned.
        // `&mut self` keeps the buffer unchanged while the slice lives.
        let pixels = unsafe { core::slice::from_raw_parts(self.out, written) };
        Ok(Decoded {
            width: info.width,
            height: info.height,
            pixels,
        })
    }
}

/// Allocates a decoder buffer of at least `len` bytes for `direction`. Never freed: the decoder
/// lives until power off.
fn alloc_decoder_mem(
    len: usize,
    direction: sys::jpeg_dec_buffer_alloc_direction_t,
) -> Result<(*mut u8, usize), JpegError> {
    let cfg = sys::jpeg_decode_memory_alloc_cfg_t {
        buffer_direction: direction,
    };
    let mut allocated = 0usize;
    // SAFETY: `cfg` and `allocated` are valid for the duration of the call.
    let buf = unsafe { sys::jpeg_alloc_decoder_mem(len, &raw const cfg, &raw mut allocated) };
    if buf.is_null() || allocated < len {
        return Err(JpegError::NoMemory { want: len });
    }
    Ok((buf.cast(), allocated))
}
