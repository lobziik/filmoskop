//! Filmoskop firmware.
//!
//! Bring-up step: check the I2C devices, wait for the DLPC2607, then show its internal test
//! patterns in a loop. The parallel video interface is not used yet.

#[expect(
    unsafe_code,
    reason = "FFI to ESP-IDF. All unsafe code is in this module."
)]
mod ffi;

use core::fmt;

use dlpc2607::{Dlpc2607, InputSource, Register, Resolution, TestPattern};
use esp_idf_svc::hal::delay::{FreeRtos, TickType};
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver, I2cError};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys::{self, EspError};

/// I2C clock. Slow for the first bring-up on dupont wires.
const I2C_HZ: u32 = 100_000;

/// Time for one address probe. A missing device sends NACK much faster. The DLPC can hold SCL low
/// (clock stretch), so do not make this short.
const PROBE_TIMEOUT_MS: u64 = 100;

/// The DLPC sends NACK until its boot is complete. Poll it this many times.
const DLPC_POLL_COUNT: u32 = 50;
const DLPC_POLL_INTERVAL_MS: u32 = 100;

/// Time to show each test pattern.
const PATTERN_TIME_MS: u32 = 3000;

const PATTERNS: [TestPattern; 6] = [
    TestPattern::Black,
    TestPattern::White,
    TestPattern::Red,
    TestPattern::Green,
    TestPattern::Blue,
    TestPattern::VerticalGrayRamp,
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

    let mut dlpc = Dlpc2607::new(i2c);
    let source = wait_for_dlpc(&mut dlpc)?;
    log::info!("DLPC answers, input source 0x{source:02X} (splash = 0x02)");

    // docs/03-dlp2000-startup.md §8: source = test pattern, resolution nHD, then the pattern.
    write_checked(
        &mut dlpc,
        Register::InputSource,
        InputSource::TestPattern.value(),
    )?;
    write_checked(
        &mut dlpc,
        Register::Resolution,
        Resolution::NhdLandscape.value(),
    )?;
    loop {
        for pattern in PATTERNS {
            write_checked(&mut dlpc, Register::TestPattern, pattern.value())?;
            log::info!("Test pattern {pattern:?}");
            FreeRtos::delay_ms(PATTERN_TIME_MS);
        }
    }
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
