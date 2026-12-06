//! Parallel RGB output to EVM P1. Pins: `docs/02-eth-proto-pinmap.md`. Timing:
//! `docs/03-dlp2000-startup.md` §7.

use core::ffi::c_int;

use esp_idf_svc::sys;

/// Active pixels in a line. Native DMD resolution.
pub(crate) const H_RES: u16 = 640;
/// Active lines in a frame.
pub(crate) const V_RES: u16 = 360;

/// About 60 frames per second with the porches below: 676 × 378 × 60 ≈ 15.3 MHz.
const PCLK_HZ: u32 = 15_300_000;
/// HSW ≥ 4 PCLK, HBP ≥ 4, HFP ≥ 8 (DLPS030, via docs/03 §7).
const HSYNC_PULSE: u16 = 8;
const HSYNC_BACK_PORCH: u16 = 12;
const HSYNC_FRONT_PORCH: u16 = 16;
/// VSW ≥ 1, VBP ≥ 2, VFP ≥ 1, total vertical blank ≥ 12 lines (here 18).
const VSYNC_PULSE: u16 = 3;
const VSYNC_BACK_PORCH: u16 = 9;
const VSYNC_FRONT_PORCH: u16 = 6;

/// DLPC auto framing (DLPU013 §2.4.1.12.5.2): clocks from the HSYNC active edge to the first
/// active pixel.
pub(crate) const AUTO_FRAMING_HBP: u16 = HSYNC_PULSE + HSYNC_BACK_PORCH;
/// DLPC auto framing (DLPU013 §2.4.1.12.5.3): one-based index of the first active line.
/// TODO(hw): the guide does not say where the count starts. If the image is one line off, use
/// `VSYNC_PULSE + VSYNC_BACK_PORCH`.
pub(crate) const AUTO_FRAMING_VBP: u16 = VSYNC_PULSE + VSYNC_BACK_PORCH + 1;

/// Lines in each of the two DRAM bounce buffers. The LCD DMA reads the bounce buffers, and an
/// interrupt fills them from the PSRAM frame buffer. Without them the DMA competes with the CPU for
/// PSRAM and the driver logs "LCD underrun" (seen on 2026-12-07 with the demo).
/// With 10 lines the interrupt had about 0.44 ms for each refill. When it was late, the frame
/// shifted for good: the P4 driver has no restart in VSYNC. 40 lines give about 1.8 ms.
/// 360 / 40 = 9: the frame must be a whole number of bounce buffers.
const BOUNCE_LINES: u16 = 40;

/// Frame buffer: RGB565, 16 data lines. RGB888 needed 1.5 times the PSRAM bandwidth; with 6-bit
/// wiring it showed almost the same colors.
const BITS_PER_PIXEL: usize = 16;
const DATA_WIDTH: usize = 16;

/// Pin is not connected.
const NC: c_int = -1;

/// Data lines D0–D15 = B3–B7, G2–G7, R3–R7 (RGB565). docs/02-eth-proto-pinmap.md.
/// The driver field has room for 24 lines and uses the first `DATA_WIDTH`.
const DATA_GPIOS: [c_int; 24] = [
    3, 4, 5, 6, 14, // B3–B7
    15, 16, 17, 18, 19, 54, // G2–G7
    21, 22, 23, 26, 27, // R3–R7
    NC, NC, NC, NC, NC, NC, NC, NC, // not used
];
const PCLK_GPIO: c_int = 32;
const HSYNC_GPIO: c_int = 33;
/// GPIO46 is in the `VDD_IO_5` domain: set LDO VO4 to 3.3 V first.
const VSYNC_GPIO: c_int = 46;

/// LDO channel and voltage for the `VDD_IO_5` domain (GPIO39–48). docs/02-eth-proto-pinmap.md.
pub(crate) const VDD_IO_5_LDO_CHANNEL: c_int = 4;
pub(crate) const VDD_IO_5_MV: c_int = 3300;

/// Data GPIOs that the panel drives.
pub(crate) fn data_gpios() -> impl Iterator<Item = c_int> {
    DATA_GPIOS.into_iter().filter(|&g| g != NC)
}

/// ESP-IDF RGB panel configuration for the EVM.
pub(crate) fn panel_config() -> sys::esp_lcd_rgb_panel_config_t {
    let mut timings = sys::esp_lcd_rgb_timing_t {
        pclk_hz: PCLK_HZ,
        h_res: H_RES.into(),
        v_res: V_RES.into(),
        hsync_pulse_width: HSYNC_PULSE.into(),
        hsync_back_porch: HSYNC_BACK_PORCH.into(),
        hsync_front_porch: HSYNC_FRONT_PORCH.into(),
        vsync_pulse_width: VSYNC_PULSE.into(),
        vsync_back_porch: VSYNC_BACK_PORCH.into(),
        vsync_front_porch: VSYNC_FRONT_PORCH.into(),
        ..Default::default()
    };
    // Sync idle high (active low pulses): the DLPC reset polarity (DLPU013 §2.4.1.12.1).
    // The DLPC samples on the rising PCLK edge, so the data must change on the falling edge.
    timings.flags.set_pclk_active_neg(1);

    let mut config = sys::esp_lcd_rgb_panel_config_t {
        clk_src: sys::soc_periph_lcd_clk_src_t_LCD_CLK_SRC_DEFAULT,
        timings,
        data_width: DATA_WIDTH,
        bits_per_pixel: BITS_PER_PIXEL,
        num_fbs: 2, // Draw into one while the other is on screen: no tearing.
        bounce_buffer_size_px: usize::from(H_RES) * usize::from(BOUNCE_LINES),
        __bindgen_anon_1: sys::esp_lcd_rgb_panel_config_t__bindgen_ty_1 { dma_burst_size: 64 },
        hsync_gpio_num: HSYNC_GPIO,
        vsync_gpio_num: VSYNC_GPIO,
        de_gpio_num: NC,
        pclk_gpio_num: PCLK_GPIO,
        disp_gpio_num: NC,
        data_gpio_nums: DATA_GPIOS,
        ..Default::default()
    };
    // 640 × 360 × 3 B = 675 KiB: too large for internal RAM.
    config.flags.set_fb_in_psram(1);
    config
}
