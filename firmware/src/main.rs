//! Filmoskop firmware.
//!
//! Bring-up step: check the I2C devices, wait for the DLPC2607, mount the SD card, start the
//! parallel RGB output, switch the DLPC to it and show in a loop: the test card, every film on the
//! SD card through the hardware JPEG decoder, the animation demo.

extern crate alloc;

mod error;
#[expect(
    unsafe_code,
    reason = "FFI to ESP-IDF. All unsafe code is in this module."
)]
mod ffi;
mod films;
mod media;
mod playback;
mod projector;
mod video;

use dlpc2607::Dlpc2607;
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::task::thread::ThreadSpawnConfiguration;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;

use crate::error::BootError;
use crate::media::{SdPins, load_media, mount_sd};
use crate::playback::render;
use crate::projector::{probe_expected, switch_to_parallel, wait_for_dlpc};

/// I2C clock. Slow for the first bring-up on dupont wires.
const I2C_HZ: u32 = 100_000;

fn main() -> Result<(), BootError> {
    // Must be the first call. It keeps the esp-idf-sys runtime patches in the binary.
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let psram = ffi::psram_size();
    if psram == 0 {
        return Err(BootError::NoPsram);
    }
    log::info!("PSRAM {} MiB", psram / (1024 * 1024));

    let p = Peripherals::take()?;
    // GPIO39–48 (VDD_IO_5): VSYNC on GPIO46 and the SD card lines, with their 51k pull-ups on the
    // same LDO. The domain must have 3.3 V before either starts.
    let _vdd_io_5 = ffi::ldo_acquire(video::VDD_IO_5_LDO_CHANNEL, video::VDD_IO_5_MV)?;
    // docs/02-eth-proto-pinmap.md: SDA GPIO7, SCL GPIO8, 2.2k pull-ups on the board.
    let config = I2cConfig::new().baudrate(I2C_HZ.Hz());
    let mut i2c = I2cDriver::new(p.i2c0, p.pins.gpio7, p.pins.gpio8, &config)?;

    probe_expected(&mut i2c)?;

    // B2 (GPIO2) and R2 (GPIO20) are wired to the EVM, but RGB565 has no such bits. Hold them low:
    // a floating DLPC input picks up noise. The drivers stay alive until `main` returns.
    let mut b2 = PinDriver::output(p.pins.gpio2)?;
    b2.set_low()?;
    let mut r2 = PinDriver::output(p.pins.gpio20)?;
    r2.set_low()?;

    // SD card power: GPIO45 drives the gate of P-MOSFET Q1, low = on (board schematic, MicroSD).
    let mut sd_power = PinDriver::output(p.pins.gpio45)?;
    sd_power.set_low()?;
    let _sd = mount_sd(
        p.sdmmc0,
        SdPins {
            cmd: p.pins.gpio44,
            clk: p.pins.gpio43,
            d0: p.pins.gpio39,
            d1: p.pins.gpio40,
            d2: p.pins.gpio41,
            d3: p.pins.gpio42,
        },
    )?;
    let (media, decoder) = load_media()?;

    let mut dlpc = Dlpc2607::new(i2c);
    let source = wait_for_dlpc(&mut dlpc)?;
    log::info!("DLPC answers, input source 0x{source:02X} (splash = 0x02)");

    // Video runs before the DLPC changes source (docs/03-dlp2000-startup.md §6).
    let mut panel = ffi::RgbPanel::new(&video::panel_config(), testcard::BYTES_PER_PIXEL)
        .map_err(BootError::Panel)?;
    // A white frame switches 18 data lines at the same time. With full drive this gave ground
    // bounce on the dupont wires: blocks shift and the frame breaks (seen on 2026-12-06).
    // PCLK, HSYNC and VSYNC keep the default drive.
    for gpio in video::data_gpios() {
        ffi::set_weakest_drive(gpio)?;
    }
    // Both frame buffers start zeroed: the output is black.
    log::info!("RGB output on: {}x{}", video::H_RES, video::V_RES);

    switch_to_parallel(&mut dlpc)?;
    log::info!("DLPC source: parallel RGB");

    // The scroll source. Drawn once here, not in the frame loop.
    let mut card = vec![0u8; panel.back_mut().len()];
    testcard::test_card(&mut card, video::H_RES.into()).map_err(BootError::Frame)?;

    // Draw on core 1. Core 0 keeps the LCD interrupt that fills the bounce buffers.
    // `ThreadSpawnConfiguration` gives the core. Rust std sets the stack size itself (4 KiB by
    // default, too small: the thread overflowed on 2026-12-07), so `Builder` gives the stack.
    ThreadSpawnConfiguration {
        name: Some(c"render"),
        pin_to_core: Some(Core::Core1),
        ..Default::default()
    }
    .set()?;
    let render = std::thread::Builder::new()
        .stack_size(RENDER_STACK_BYTES)
        .spawn(move || render(panel, decoder, media, &card))
        .map_err(|_| BootError::RenderSpawn)?;
    ThreadSpawnConfiguration::default().set()?;
    render.join().map_err(|_| BootError::RenderPanic)?
}

/// Stack of the drawing thread. Frames live in PSRAM, not on the stack.
const RENDER_STACK_BYTES: usize = 16 * 1024;
