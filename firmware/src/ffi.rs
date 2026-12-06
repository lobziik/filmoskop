//! Calls into ESP-IDF. This is the only module with unsafe code.

use alloc::sync::Arc;
use core::ffi::{c_char, c_int, c_void};
use core::num::NonZeroU32;
use core::ptr;

use esp_idf_svc::hal::delay::TickType;
use esp_idf_svc::hal::task::notification::{Notification, Notifier};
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

/// An RGB LCD panel with two frame buffers that the driver allocated. One buffer is on screen, the
/// other ("back") is free for drawing. The panel is never deleted, so the buffers stay valid.
pub(crate) struct RgbPanel {
    handle: sys::esp_lcd_panel_handle_t,
    frames: [*mut u8; 2],
    /// Index in `frames` of the buffer that is not on screen.
    back: usize,
    frame_len: usize,
    h_res: c_int,
    v_res: c_int,
}

// SAFETY: the panel handle and the frame buffers have no thread affinity in ESP-IDF. `RgbPanel` is
// not `Clone` and all access goes through `&mut self`, so one task at a time uses them.
unsafe impl Send for RgbPanel {}

impl core::fmt::Debug for RgbPanel {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RgbPanel")
            .field("back", &self.back)
            .field("frame_len", &self.frame_len)
            .finish_non_exhaustive()
    }
}

/// Failures of [`RgbPanel::new`].
pub(crate) enum RgbPanelError {
    /// An ESP-IDF call failed.
    Esp(EspError),
    /// The resolution does not fit in `c_int`, or the frame size does not fit in `usize`.
    BadSize,
    /// The configuration does not ask for two frame buffers.
    NotDoubleBuffered,
    /// The driver returned a null frame buffer.
    NoFrameBuffer,
}

impl core::fmt::Debug for RgbPanelError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Esp(err) => write!(f, "ESP-IDF call failed: {err}"),
            Self::BadSize => write!(f, "resolution or frame size out of range"),
            Self::NotDoubleBuffered => write!(f, "config.num_fbs must be 2"),
            Self::NoFrameBuffer => write!(f, "driver returned no frame buffer"),
        }
    }
}

impl From<EspError> for RgbPanelError {
    fn from(err: EspError) -> Self {
        Self::Esp(err)
    }
}

/// Wakes the drawing task when the driver starts to send the frame buffer that
/// [`RgbPanel::present`] gave it. Make it on the task that calls `present`.
pub(crate) struct FrameSync {
    notification: Notification,
}

impl core::fmt::Debug for FrameSync {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("FrameSync")
    }
}

/// Longest wait for one frame in [`RgbPanel::present`]. A frame takes about 17 ms.
const FRAME_TIMEOUT_MS: u64 = 100;

impl RgbPanel {
    /// Creates and starts the panel. Output starts immediately, from a zeroed (black) buffer.
    /// `config.num_fbs` must be 2. `bytes_per_pixel` must agree with `config.bits_per_pixel`.
    pub(crate) fn new(
        config: &sys::esp_lcd_rgb_panel_config_t,
        bytes_per_pixel: usize,
    ) -> Result<Self, RgbPanelError> {
        if config.num_fbs != 2 {
            return Err(RgbPanelError::NotDoubleBuffered);
        }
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

        let mut fb0: *mut c_void = ptr::null_mut();
        let mut fb1: *mut c_void = ptr::null_mut();
        // SAFETY: `fb_num` = 2 and two output pointers, as the variadic function expects.
        esp!(unsafe {
            sys::esp_lcd_rgb_panel_get_frame_buffer(handle, 2, &raw mut fb0, &raw mut fb1)
        })?;
        if fb0.is_null() || fb1.is_null() {
            return Err(RgbPanelError::NoFrameBuffer);
        }
        Ok(Self {
            handle,
            frames: [fb0.cast(), fb1.cast()],
            // The driver starts with buffer 0 on screen.
            back: 1,
            frame_len,
            h_res,
            v_res,
        })
    }

    /// Registers the frame callback. Call it on the task that calls [`RgbPanel::present`]: the
    /// callback wakes the task that made the `FrameSync`.
    pub(crate) fn frame_sync(&mut self) -> Result<FrameSync, EspError> {
        let notification = Notification::new();
        // The callback can run until power off, so the notifier must live until then: leak one
        // reference. The drawing task never ends, so the notifier stays valid.
        let notifier = Arc::into_raw(notification.notifier());
        let callbacks = sys::esp_lcd_rgb_panel_event_callbacks_t {
            __bindgen_anon_1: sys::esp_lcd_rgb_panel_event_callbacks_t__bindgen_ty_1 {
                on_frame_buf_complete: Some(on_frame_buf_complete),
            },
            ..Default::default()
        };
        // SAFETY: `handle` is valid; the driver copies `callbacks`; `notifier` stays valid (above).
        esp!(unsafe {
            sys::esp_lcd_rgb_panel_register_event_callbacks(
                self.handle,
                &raw const callbacks,
                notifier.cast_mut().cast(),
            )
        })?;
        Ok(FrameSync { notification })
    }

    /// The buffer that is not on screen. Draw the next frame here, then call
    /// [`RgbPanel::present`].
    pub(crate) fn back_mut(&mut self) -> &mut [u8] {
        let [fb0, fb1] = self.frames;
        let frame = if self.back == 0 { fb0 } else { fb1 };
        // SAFETY: the driver allocated `frame_len` bytes at each buffer and never frees them (the
        // panel is never deleted). The back buffer is not on screen (see `present`), so the driver
        // does not read it. `&mut self` gives one Rust borrow at a time.
        unsafe { core::slice::from_raw_parts_mut(frame, self.frame_len) }
    }

    /// Puts the back buffer on screen. Returns when the driver starts to send it, so the old
    /// buffer is then free and becomes the new back buffer. A frame never tears.
    pub(crate) fn present(&mut self, sync: &FrameSync) -> Result<(), EspError> {
        let [fb0, fb1] = self.frames;
        let frame = if self.back == 0 { fb0 } else { fb1 };
        // With bounce buffers the driver reads the frame through the CPU cache, so it sees the
        // new pixels without a cache sync. This call only selects the buffer for the next frame.
        // SAFETY: `frame` is a frame buffer of this panel.
        esp!(unsafe {
            sys::esp_lcd_panel_draw_bitmap(self.handle, 0, 0, self.h_res, self.v_res, frame.cast())
        })?;
        // A frame that ended before the call above still sent the old buffer: drop its event.
        // If a frame ends between the call and this line, we wait one more frame. That is safe.
        let _stale = sync.notification.wait(0);
        sync.notification
            .wait(TickType::new_millis(FRAME_TIMEOUT_MS).into())
            .ok_or_else(EspError::from_infallible::<{ sys::ESP_ERR_TIMEOUT }>)?;
        self.back ^= 1;
        Ok(())
    }
}

/// Driver callback, in the LCD interrupt: the driver sent a whole frame buffer and selected the
/// buffer for the next frame. Returns true if a higher priority task woke up.
unsafe extern "C" fn on_frame_buf_complete(
    _panel: sys::esp_lcd_panel_handle_t,
    _edata: *const sys::esp_lcd_rgb_panel_event_data_t,
    user_ctx: *mut c_void,
) -> bool {
    // SAFETY: `user_ctx` is the leaked `Arc<Notifier>` from `RgbPanel::frame_sync`; it is never
    // freed.
    let notifier = unsafe { &*user_ctx.cast_const().cast::<Notifier>() };
    // SAFETY: the drawing task that owns the `Notification` never ends (see `frame_sync`).
    let (_sent, woken) = unsafe { notifier.notify(NonZeroU32::MIN) };
    woken
}

/// Sets the output drive strength of `gpio` to the weakest level (`GPIO_DRIVE_CAP_0`).
/// Slower edges cause less ground bounce when many lines switch at the same time.
pub(crate) fn set_weakest_drive(gpio: c_int) -> Result<(), EspError> {
    // SAFETY: the function only writes the IO MUX register of `gpio`. ESP-IDF checks the number.
    esp!(unsafe { sys::gpio_set_drive_capability(gpio, sys::gpio_drive_cap_t_GPIO_DRIVE_CAP_0) })
}
