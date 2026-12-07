//! The DLPC2607 on the EVM: I2C check, wait for its boot, switch to the parallel RGB input.

use dlpc2607::{
    AutoFraming, Count12, Dlpc2607, Freeze, InputSource, ParallelPolarity, PixelFormat, Register,
    Resolution,
};
use esp_idf_svc::hal::delay::{FreeRtos, TickType};
use esp_idf_svc::hal::i2c::I2cDriver;

use crate::error::BootError;
use crate::video;

/// Time for one address probe. A missing device sends NACK much faster. The DLPC can hold SCL low
/// (clock stretch), so do not make this short.
const PROBE_TIMEOUT_MS: u64 = 100;

/// The DLPC sends NACK until its boot is complete. Poll it this many times.
const DLPC_POLL_COUNT: u32 = 50;

const DLPC_POLL_INTERVAL_MS: u32 = 100;

/// Wait after a source change before unfreeze: at least one frame (DLPU013 §5.2).
const SOURCE_SETTLE_MS: u32 = 50;

/// Switches the DLPC to the parallel input, with the display frozen during the change
/// (DLPU013 §5.2). There is no DATEN wire, so the DLPC makes it with auto framing.
pub(crate) fn switch_to_parallel(dlpc: &mut Dlpc2607<I2cDriver<'_>>) -> Result<(), BootError> {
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

/// Devices that must answer on the I2C bus. A full scan is not used: the old ESP-IDF I2C driver
/// gives a bus timeout after about every 11 NACK probes (seen on 2026-12-06).
const EXPECTED_DEVICES: [(u8, &str); 2] =
    [(0x18, "ES8311 codec"), (dlpc2607::I2C_ADDRESS, "DLPC2607")];

/// Checks that each device in [`EXPECTED_DEVICES`] sends ACK.
pub(crate) fn probe_expected(i2c: &mut I2cDriver<'_>) -> Result<(), BootError> {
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
pub(crate) fn wait_for_dlpc(dlpc: &mut Dlpc2607<I2cDriver<'_>>) -> Result<u32, BootError> {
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
