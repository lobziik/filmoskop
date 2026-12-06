//! Calls into ESP-IDF. This is the only module with unsafe code.

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

use esp_idf_svc::sys::{self, EspError, esp};

/// Application descriptor. The bootloader and the `app_init` log read it.
///
/// ESP-IDF defines a weak descriptor with the name of the `esp-idf-sys` build project, `libespidf`.
/// This strong symbol replaces it. The fields follow `components/esp_app_format/esp_app_desc.c` of
/// ESP-IDF v5.5. The compile time and date are UTC, from `build.rs`.
/// The flash tool writes the ELF SHA-256 into the image.
// SAFETY: ESP-IDF expects this C symbol name in this section. No other item exports this name.
#[unsafe(export_name = "esp_app_desc")]
#[unsafe(link_section = ".rodata_desc")]
#[used]
static APP_DESC: sys::esp_app_desc_t = sys::esp_app_desc_t {
    magic_word: sys::ESP_APP_DESC_MAGIC_WORD,
    secure_version: 0,
    reserv1: [0; 2],
    version: c_string(env!("FILMOSKOP_GIT_VERSION")),
    project_name: c_string(env!("CARGO_PKG_NAME")),
    time: c_string(env!("FILMOSKOP_BUILD_TIME")),
    date: c_string(env!("FILMOSKOP_BUILD_DATE")),
    idf_ver: c_string(env!("ESP_IDF_VERSION")),
    app_elf_sha256: [0; 32],
    min_efuse_blk_rev_full: u32_to_u16(sys::CONFIG_ESP_EFUSE_BLOCK_REV_MIN_FULL),
    max_efuse_blk_rev_full: u32_to_u16(sys::CONFIG_ESP_EFUSE_BLOCK_REV_MAX_FULL),
    mmu_page_size: log2(sys::CONFIG_MMU_PAGE_SIZE),
    reserv3: [0; 3],
    reserv2: [0; 18],
};

/// Converts `s` to a NUL-terminated C string array. Compilation fails if `s` does not fit.
const fn c_string<const N: usize>(s: &str) -> [c_char; N] {
    let bytes = s.as_bytes();
    assert!(
        bytes.len() < N,
        "string does not fit in the app descriptor field"
    );
    let mut out = [0; N];
    let mut i = 0;
    while i < bytes.len() {
        out[i] = c_char::from_ne_bytes([bytes[i]]);
        i += 1;
    }
    out
}

/// Converts `v` to `u16`. Compilation fails if `v` does not fit.
const fn u32_to_u16(v: u32) -> u16 {
    assert!(v <= 0xFFFF, "value does not fit in u16");
    let [b0, b1, _, _] = v.to_le_bytes();
    u16::from_le_bytes([b0, b1])
}

/// Base-2 logarithm of `v`. Compilation fails if `v` is not a power of two.
const fn log2(v: u32) -> u8 {
    assert!(v.is_power_of_two(), "MMU page size is not a power of two");
    let mut rest = v;
    let mut n = 0;
    while rest > 1 {
        rest >>= 1;
        n += 1;
    }
    n
}

/// Size of the PSRAM that ESP-IDF found at boot, in bytes. Zero if there is no PSRAM.
pub(crate) fn psram_size() -> usize {
    // SAFETY: ESP-IDF initializes PSRAM before `main`. The function only reads state.
    unsafe { sys::esp_psram_get_size() }
}

/// An LDO channel that this firmware owns. The channel stays on: the firmware never releases it.
#[derive(Debug)]
pub(crate) struct LdoChannel {
    _handle: sys::esp_ldo_channel_handle_t,
}

/// Sets LDO channel `chan_id` (1 = `LDO_VO1`) to `voltage_mv` and keeps it on.
pub(crate) fn ldo_acquire(chan_id: c_int, voltage_mv: c_int) -> Result<LdoChannel, EspError> {
    let config = sys::esp_ldo_channel_config_t {
        chan_id,
        voltage_mv,
        ..Default::default()
    };
    let mut handle = ptr::null_mut();
    // SAFETY: `config` and `handle` are valid for the duration of the call.
    esp!(unsafe { sys::esp_ldo_acquire_channel(&raw const config, &raw mut handle) })?;
    Ok(LdoChannel { _handle: handle })
}

/// An RGB LCD panel with one frame buffer that the driver allocated. The panel is never deleted, so
/// the frame buffer stays valid.
#[derive(Debug)]
pub(crate) struct RgbPanel {
    handle: sys::esp_lcd_panel_handle_t,
    frame: *mut u8,
    frame_len: usize,
    h_res: c_int,
    v_res: c_int,
}

/// Failures of [`RgbPanel::new`].
pub(crate) enum RgbPanelError {
    /// An ESP-IDF call failed.
    Esp(EspError),
    /// The resolution does not fit in `c_int`, or the frame size does not fit in `usize`.
    BadSize,
    /// The driver returned a null frame buffer.
    NoFrameBuffer,
}

impl core::fmt::Debug for RgbPanelError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Esp(err) => write!(f, "ESP-IDF call failed: {err}"),
            Self::BadSize => write!(f, "resolution or frame size out of range"),
            Self::NoFrameBuffer => write!(f, "driver returned no frame buffer"),
        }
    }
}

impl From<EspError> for RgbPanelError {
    fn from(err: EspError) -> Self {
        Self::Esp(err)
    }
}

impl RgbPanel {
    /// Creates and starts the panel. Output starts immediately, from a zeroed (black) frame buffer.
    /// `bytes_per_pixel` must agree with `config.bits_per_pixel`.
    pub(crate) fn new(
        config: &sys::esp_lcd_rgb_panel_config_t,
        bytes_per_pixel: usize,
    ) -> Result<Self, RgbPanelError> {
        let h_res = c_int::try_from(config.timings.h_res).map_err(|_| RgbPanelError::BadSize)?;
        let v_res = c_int::try_from(config.timings.v_res).map_err(|_| RgbPanelError::BadSize)?;
        let frame_len = usize::try_from(config.timings.h_res)
            .ok()
            .zip(usize::try_from(config.timings.v_res).ok())
            .and_then(|(h, v)| h.checked_mul(v))
            .and_then(|px| px.checked_mul(bytes_per_pixel))
            .ok_or(RgbPanelError::BadSize)?;

        let mut handle = ptr::null_mut();
        // SAFETY: `config` and `handle` are valid for the duration of the call.
        esp!(unsafe { sys::esp_lcd_new_rgb_panel(config, &raw mut handle) })?;
        // SAFETY: `handle` comes from `esp_lcd_new_rgb_panel` above.
        esp!(unsafe { sys::esp_lcd_panel_reset(handle) })?;
        // SAFETY: `handle` comes from `esp_lcd_new_rgb_panel` above.
        esp!(unsafe { sys::esp_lcd_panel_init(handle) })?;

        let mut frame: *mut c_void = ptr::null_mut();
        // SAFETY: `fb_num` = 1 and one output pointer, as the variadic function expects.
        esp!(unsafe { sys::esp_lcd_rgb_panel_get_frame_buffer(handle, 1, &raw mut frame) })?;
        if frame.is_null() {
            return Err(RgbPanelError::NoFrameBuffer);
        }
        Ok(Self {
            handle,
            frame: frame.cast(),
            frame_len,
            h_res,
            v_res,
        })
    }

    /// The frame buffer. Call [`RgbPanel::flush`] after a change.
    pub(crate) fn frame_mut(&mut self) -> &mut [u8] {
        // SAFETY: the driver allocated `frame_len` bytes at `frame` and never frees them (the panel
        // is never deleted). `&mut self` gives one Rust borrow at a time. The DMA only reads the
        // buffer; a write during a frame gives a visible tear, not invalid memory.
        unsafe { core::slice::from_raw_parts_mut(self.frame, self.frame_len) }
    }

    /// Writes the CPU cache of the frame buffer back to PSRAM, so the DMA sends the new pixels.
    pub(crate) fn flush(&mut self) -> Result<(), EspError> {
        // SAFETY: `frame` is the frame buffer of this panel, so the driver only syncs the cache and
        // does not copy.
        esp!(unsafe {
            sys::esp_lcd_panel_draw_bitmap(
                self.handle,
                0,
                0,
                self.h_res,
                self.v_res,
                self.frame.cast(),
            )
        })
    }
}

/// Sets the output drive strength of `gpio` to the weakest level (`GPIO_DRIVE_CAP_0`).
/// Slower edges cause less ground bounce when many lines switch at the same time.
pub(crate) fn set_weakest_drive(gpio: c_int) -> Result<(), EspError> {
    // SAFETY: the function only writes the IO MUX register of `gpio`. ESP-IDF checks the number.
    esp!(unsafe { sys::gpio_set_drive_capability(gpio, sys::gpio_drive_cap_t_GPIO_DRIVE_CAP_0) })
}
