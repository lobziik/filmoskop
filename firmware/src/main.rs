//! Filmoskop firmware.
//!
//! Bring-up step: check the I2C devices, wait for the DLPC2607, start the parallel RGB output,
//! switch the DLPC to it and show test frames in a loop: a test card, solid fills, one-bit bars.

extern crate alloc;

#[expect(
    unsafe_code,
    reason = "FFI to ESP-IDF. All unsafe code is in this module."
)]
mod ffi;
mod video;

use core::fmt;
use core::time::Duration;
use std::time::Instant;

use dlpc2607::{
    AutoFraming, Count12, Dlpc2607, Freeze, InputSource, ParallelPolarity, PixelFormat, Register,
    Resolution,
};
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::delay::{FreeRtos, TickType};
use esp_idf_svc::hal::gpio::PinDriver;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver, I2cError};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::task::thread::ThreadSpawnConfiguration;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys::{self, EspError};
use testcard::{FrameError, Rgb};

/// I2C clock. Slow for the first bring-up on dupont wires.
const I2C_HZ: u32 = 100_000;

/// Time for one address probe. A missing device sends NACK much faster. The DLPC can hold SCL low
/// (clock stretch), so do not make this short.
const PROBE_TIMEOUT_MS: u64 = 100;

/// The DLPC sends NACK until its boot is complete. Poll it this many times.
const DLPC_POLL_COUNT: u32 = 50;
const DLPC_POLL_INTERVAL_MS: u32 = 100;

/// Wait after a source change before unfreeze: at least one frame (DLPU013 §5.2).
const SOURCE_SETTLE_MS: u32 = 50;

/// Test frames, in display order.
#[derive(Debug, Clone, Copy)]
enum TestFrame {
    Fill(Rgb),
    BitBars,
    Card,
    /// [`testcard::Demo`] as fast as the CPU can draw, with the frame rate on screen.
    Demo,
}

/// Test frames in display order, with the time to show each, in milliseconds.
const FRAMES: [(TestFrame, u32); 8] = [
    (TestFrame::Card, 5000),
    (TestFrame::Demo, 30_000),
    (TestFrame::Fill(Rgb::RED), 4000),
    (TestFrame::Fill(Rgb::GREEN), 4000),
    (TestFrame::Fill(Rgb::BLUE), 4000),
    (TestFrame::Fill(Rgb::WHITE), 4000),
    (TestFrame::Fill(Rgb::BLACK), 4000),
    (TestFrame::BitBars, 4000),
];

/// Failures during boot.
enum BootError {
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

    let mut dlpc = Dlpc2607::new(i2c);
    let source = wait_for_dlpc(&mut dlpc)?;
    log::info!("DLPC answers, input source 0x{source:02X} (splash = 0x02)");

    // VSYNC is on GPIO46 (VDD_IO_5). The domain must have 3.3 V before the panel drives the pin.
    let _vdd_io_5 = ffi::ldo_acquire(video::VDD_IO_5_LDO_CHANNEL, video::VDD_IO_5_MV)?;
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
        .spawn(move || render(panel, &card))
        .map_err(|_| BootError::RenderSpawn)?;
    ThreadSpawnConfiguration::default().set()?;
    render.join().map_err(|_| BootError::RenderPanic)?
}

/// Stack of the drawing thread. Frames live in PSRAM, not on the stack.
const RENDER_STACK_BYTES: usize = 16 * 1024;

/// Shows [`FRAMES`] in a loop. Runs on the drawing thread and owns the panel.
fn render(mut panel: ffi::RgbPanel, card: &[u8]) -> Result<(), BootError> {
    let sync = panel.frame_sync()?;
    loop {
        for (frame, time_ms) in FRAMES {
            log::info!("Frame {frame:?}");
            if let TestFrame::Demo = frame {
                demo(
                    &mut panel,
                    &sync,
                    card,
                    Duration::from_millis(time_ms.into()),
                )?;
            } else {
                show(&mut panel, &sync, frame)?;
                FreeRtos::delay_ms(time_ms);
            }
        }
    }
}

/// Switches the DLPC to the parallel input, with the display frozen during the change
/// (DLPU013 §5.2). There is no DATEN wire, so the DLPC makes it with auto framing.
fn switch_to_parallel(dlpc: &mut Dlpc2607<I2cDriver<'_>>) -> Result<(), BootError> {
    let hbp = Count12::new(video::AUTO_FRAMING_HBP)
        .ok_or(BootError::AutoFramingRange(video::AUTO_FRAMING_HBP))?;
    let vbp = Count12::new(video::AUTO_FRAMING_VBP)
        .ok_or(BootError::AutoFramingRange(video::AUTO_FRAMING_VBP))?;
    // Must agree with `video::panel_config`: active low sync, data stable on the rising edge.
    // DATEN polarity is the reset value; auto framing makes DATEN.
    let polarity = ParallelPolarity {
        hsync_active_high: false,
        vsync_active_high: false,
        sample_on_falling_edge: false,
        daten_active_high: true,
    };

    write_checked(dlpc, Register::Freeze, Freeze::On.value())?;
    write_checked(dlpc, Register::InputSource, InputSource::Parallel.value())?;
    write_checked(dlpc, Register::Resolution, Resolution::NhdLandscape.value())?;
    write_checked(
        dlpc,
        Register::PixelFormat,
        PixelFormat::Rgb888Bus24.value(),
    )?;
    write_checked(dlpc, Register::ParallelPolarity, polarity.value())?;
    write_checked(dlpc, Register::AutoFramingHorizontalBackPorch, hbp.value())?;
    write_checked(dlpc, Register::AutoFramingVerticalBackPorch, vbp.value())?;
    write_checked(dlpc, Register::AutoFraming, AutoFraming::On.value())?;
    FreeRtos::delay_ms(SOURCE_SETTLE_MS);
    write_checked(dlpc, Register::Freeze, Freeze::Off.value())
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

/// Draws `frame` off screen and shows it.
fn show(
    panel: &mut ffi::RgbPanel,
    sync: &ffi::FrameSync,
    frame: TestFrame,
) -> Result<(), BootError> {
    let buf = panel.back_mut();
    match frame {
        TestFrame::Fill(color) => testcard::fill(buf, color),
        TestFrame::BitBars => testcard::bit_bars(buf, video::H_RES.into()),
        TestFrame::Card => testcard::test_card(buf, video::H_RES.into()),
        TestFrame::Demo => testcard::fill(buf, Rgb::BLACK),
    }
    .map_err(BootError::Frame)?;
    panel.present(sync)?;
    Ok(())
}

/// Devices that must answer on the I2C bus. A full scan is not used: the old ESP-IDF I2C driver
/// gives a bus timeout after about every 11 NACK probes (seen on 2026-12-06).
const EXPECTED_DEVICES: [(u8, &str); 2] =
    [(0x18, "ES8311 codec"), (dlpc2607::I2C_ADDRESS, "DLPC2607")];

/// Checks that each device in [`EXPECTED_DEVICES`] sends ACK.
fn probe_expected(i2c: &mut I2cDriver<'_>) -> Result<(), BootError> {
    for (addr, name) in EXPECTED_DEVICES {
        // Address-only write, like `i2cdetect`. A read probe makes a device send data.
        match i2c.write(addr, &[], TickType::new_millis(PROBE_TIMEOUT_MS).into()) {
            Ok(()) => log::info!("I2C 0x{addr:02X} {name}: ACK"),
            Err(err) => return Err(BootError::NoDevice { addr, name, err }),
        }
    }
    Ok(())
}

/// Polls the input source register until the DLPC answers. Returns the register value.
fn wait_for_dlpc(dlpc: &mut Dlpc2607<I2cDriver<'_>>) -> Result<u32, BootError> {
    let mut attempt = 1;
    loop {
        match dlpc.read_reg(Register::InputSource) {
            Ok(value) => return Ok(value),
            Err(err) if attempt >= DLPC_POLL_COUNT => return Err(BootError::DlpcNoAnswer(err)),
            Err(_) => {
                attempt += 1;
                FreeRtos::delay_ms(DLPC_POLL_INTERVAL_MS);
            }
        }
    }
}

/// Writes `value` to `reg`, reads it back and compares.
fn write_checked(
    dlpc: &mut Dlpc2607<I2cDriver<'_>>,
    reg: Register,
    value: u32,
) -> Result<(), BootError> {
    dlpc.write_reg(reg, value).map_err(BootError::Dlpc)?;
    let read = dlpc.read_reg(reg).map_err(BootError::Dlpc)?;
    if read != value {
        return Err(BootError::Readback {
            reg,
            wrote: value,
            read,
        });
    }
    Ok(())
}
