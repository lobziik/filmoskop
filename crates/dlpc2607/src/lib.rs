//! I2C command driver for the TI DLPC2607 (DLPDLCR2000EVM).
//!
//! Protocol (`docs/03-dlp2000-startup.md`, section 4):
//! - Write: `[sub_addr, b3, b2, b1, b0]`, 32-bit value, big-endian.
//! - Read: write `[0x15, sub_addr]`, then read 4 bytes, big-endian.
#![no_std]
#![cfg_attr(
    not(test),
    deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::float_arithmetic
    )
)]

use embedded_hal::i2c::I2c;

/// 7-bit I2C address. TI scripts use `0x36`, which is the 8-bit form.
pub const I2C_ADDRESS: u8 = 0x1B;

/// Write this sub-address before a register read.
const READ_SELECT: u8 = 0x15;

/// DLPC2607 registers that the driver uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Register {
    /// Input source select. Values: [`InputSource`].
    InputSource,
    /// Input resolution and orientation.
    Resolution,
    /// Internal test pattern select. Values: [`TestPattern`].
    TestPattern,
    /// Pixel data format. Values: [`PixelFormat`].
    PixelFormat,
    /// Parallel bus signal polarities. Values: [`ParallelPolarity`].
    ParallelPolarity,
    /// Auto framing: the DLPC makes DATEN from HSYNC/VSYNC. Values: [`AutoFraming`].
    AutoFraming,
    /// Auto framing: clocks from the HSYNC active edge to the first active pixel. Values:
    /// [`Count12`].
    AutoFramingHorizontalBackPorch,
    /// Auto framing: one-based index of the first active line. Values: [`Count12`].
    AutoFramingVerticalBackPorch,
    /// Display buffer swap freeze. Values: [`Freeze`].
    Freeze,
}

impl Register {
    /// I2C sub-address of the register.
    pub const fn sub_addr(self) -> u8 {
        match self {
            Self::InputSource => 0x0B,      // docs/03-dlp2000-startup.md §3
            Self::Resolution => 0x0C,       // docs/03-dlp2000-startup.md §3
            Self::TestPattern => 0x11,      // docs/03-dlp2000-startup.md §8
            Self::PixelFormat => 0x0D,      // DLPU013 §2.4.1.5
            Self::ParallelPolarity => 0xAF, // DLPU013 §2.4.1.12.1
            Self::AutoFraming => 0xAE,      // DLPU013 §2.4.1.12.5.1
            Self::AutoFramingHorizontalBackPorch => 0xB0, // DLPU013 §2.4.1.12.5.2
            Self::AutoFramingVerticalBackPorch => 0xB1, // DLPU013 §2.4.1.12.5.3
            Self::Freeze => 0xA3,           // DLPU013 §2.4.1.16.1
        }
    }
}

/// Values of [`Register::InputSource`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputSource {
    /// Parallel RGB interface (P1).
    Parallel,
    /// Internal test pattern, selected by [`Register::TestPattern`].
    TestPattern,
    /// Splash screen from flash. The DLPC starts with this source.
    Splash,
}

impl InputSource {
    /// Register value.
    pub const fn value(self) -> u32 {
        match self {
            Self::Parallel => 0x00,    // docs/03-dlp2000-startup.md §5
            Self::TestPattern => 0x01, // docs/03-dlp2000-startup.md §8
            Self::Splash => 0x02,      // docs/03-dlp2000-startup.md §3
        }
    }
}

/// Values of [`Register::Resolution`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// 640×360 (nHD), landscape. Native DMD resolution.
    NhdLandscape,
}

impl Resolution {
    /// Register value.
    pub const fn value(self) -> u32 {
        match self {
            Self::NhdLandscape => 0x1B, // docs/03-dlp2000-startup.md §5
        }
    }
}

/// Values of [`Register::PixelFormat`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// RGB888 on a 24-bit bus. Reset value.
    Rgb888Bus24,
}

impl PixelFormat {
    /// Register value.
    pub const fn value(self) -> u32 {
        match self {
            Self::Rgb888Bus24 => 2, // DLPU013 §2.4.1.5
        }
    }
}

/// Value of [`Register::ParallelPolarity`]. DLPU013 §2.4.1.12.1. Reset value: only
/// `daten_active_high`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is one independent bit of the register"
)]
pub struct ParallelPolarity {
    /// Bit 1: HSYNC is an active high pulse. False: active low.
    pub hsync_active_high: bool,
    /// Bit 2: VSYNC is an active high pulse. False: active low.
    pub vsync_active_high: bool,
    /// Bit 3: the DLPC samples data on the falling PCLK edge. False: rising edge.
    pub sample_on_falling_edge: bool,
    /// Bit 4: DATEN is active high. False: active low.
    pub daten_active_high: bool,
}

impl ParallelPolarity {
    /// Register value. Bit 0 is reserved and stays 0.
    pub const fn value(self) -> u32 {
        bit(self.hsync_active_high, 1)
            | bit(self.vsync_active_high, 2)
            | bit(self.sample_on_falling_edge, 3)
            | bit(self.daten_active_high, 4)
    }
}

/// `1 << n` if `on`, else 0.
const fn bit(on: bool, n: u32) -> u32 {
    if on { 1 << n } else { 0 }
}

/// Values of [`Register::AutoFraming`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoFraming {
    /// DATEN comes from the DATEN pin. Reset value.
    Off,
    /// The DLPC makes DATEN from the back porch registers. Use it when the host has no DATEN.
    On,
}

impl AutoFraming {
    /// Register value. DLPU013 §2.4.1.12.5.1.
    pub const fn value(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::On => 1,
        }
    }
}

/// Values of [`Register::Freeze`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freeze {
    /// The display buffer swaps on each frame. Reset value.
    Off,
    /// The display keeps the last image. Use it while the source changes.
    On,
}

impl Freeze {
    /// Register value. DLPU013 §2.4.1.16.1.
    pub const fn value(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::On => 1,
        }
    }
}

/// A 12-bit count for the auto framing back porch registers (bits 11:0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count12(u16);

impl Count12 {
    /// Largest value: 12 bits.
    pub const MAX: u16 = 0x0FFF;

    /// Returns `None` if `count` does not fit in 12 bits.
    pub const fn new(count: u16) -> Option<Self> {
        if count <= Self::MAX {
            Some(Self(count))
        } else {
            None
        }
    }

    /// Register value.
    pub const fn value(self) -> u32 {
        // `u32::from` is not const.
        let [lo, hi] = self.0.to_le_bytes();
        u32::from_le_bytes([lo, hi, 0, 0])
    }
}

/// Values of [`Register::TestPattern`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestPattern {
    /// Full black.
    Black,
    /// Full white.
    White,
    /// Full green.
    Green,
    /// Full blue.
    Blue,
    /// Full red.
    Red,
    /// Vertical gray ramp.
    VerticalGrayRamp,
}

impl TestPattern {
    /// Register value. Source: `docs/03-dlp2000-startup.md` §8.
    pub const fn value(self) -> u32 {
        match self {
            Self::Black => 1,
            Self::White => 2,
            Self::Green => 3,
            Self::Blue => 4,
            Self::Red => 5,
            Self::VerticalGrayRamp => 11,
        }
    }
}

/// DLPC2607 on an I2C bus.
#[derive(Debug)]
pub struct Dlpc2607<I> {
    i2c: I,
}

impl<I: I2c> Dlpc2607<I> {
    /// Creates the driver. Does not send data to the device.
    pub fn new(i2c: I) -> Self {
        Self { i2c }
    }

    /// Writes `value` to `reg`.
    ///
    /// # Errors
    /// Returns the bus error. The DLPC sends NACK until its boot is complete.
    pub fn write_reg(&mut self, reg: Register, value: u32) -> Result<(), I::Error> {
        let [b3, b2, b1, b0] = value.to_be_bytes();
        self.i2c
            .write(I2C_ADDRESS, &[reg.sub_addr(), b3, b2, b1, b0])
    }

    /// Reads `reg`.
    ///
    /// # Errors
    /// Returns the bus error.
    pub fn read_reg(&mut self, reg: Register) -> Result<u32, I::Error> {
        let mut buf = [0u8; 4];
        self.i2c
            .write(I2C_ADDRESS, &[READ_SELECT, reg.sub_addr()])?;
        self.i2c.read(I2C_ADDRESS, &mut buf)?;
        Ok(u32::from_be_bytes(buf))
    }

    /// Returns the I2C bus.
    pub fn release(self) -> I {
        self.i2c
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;

    use alloc::vec;

    use embedded_hal_mock::eh1::i2c::{Mock, Transaction};

    use super::*;

    #[test]
    fn write_reg_sends_big_endian_value() {
        let expected = [Transaction::write(I2C_ADDRESS, vec![0x0C, 0, 0, 0, 0x1B])];
        let mut dlpc = Dlpc2607::new(Mock::new(&expected));
        dlpc.write_reg(Register::Resolution, Resolution::NhdLandscape.value())
            .unwrap();
        dlpc.release().done();
    }

    #[test]
    fn read_reg_selects_then_reads() {
        let expected = [
            Transaction::write(I2C_ADDRESS, vec![READ_SELECT, 0x0B]),
            Transaction::read(I2C_ADDRESS, vec![0, 0, 0, 0x02]),
        ];
        let mut dlpc = Dlpc2607::new(Mock::new(&expected));
        assert_eq!(
            dlpc.read_reg(Register::InputSource).unwrap(),
            InputSource::Splash.value()
        );
        dlpc.release().done();
    }

    /// Codes from `docs/03-dlp2000-startup.md` §3, §5, §8.
    #[test]
    fn codes_match_docs() {
        assert_eq!(Register::InputSource.sub_addr(), 0x0B);
        assert_eq!(Register::Resolution.sub_addr(), 0x0C);
        assert_eq!(Register::TestPattern.sub_addr(), 0x11);
        assert_eq!(InputSource::Parallel.value(), 0x00);
        assert_eq!(InputSource::TestPattern.value(), 0x01);
        assert_eq!(InputSource::Splash.value(), 0x02);
        assert_eq!(Resolution::NhdLandscape.value(), 0x1B);
        let patterns = [
            (TestPattern::Black, 1),
            (TestPattern::White, 2),
            (TestPattern::Green, 3),
            (TestPattern::Blue, 4),
            (TestPattern::Red, 5),
            (TestPattern::VerticalGrayRamp, 11),
        ];
        for (pattern, code) in patterns {
            assert_eq!(pattern.value(), code, "{pattern:?}");
        }
        // DLPU013 §2.4.1.5, §2.4.1.12, §2.4.1.16.1.
        assert_eq!(Register::PixelFormat.sub_addr(), 0x0D);
        assert_eq!(Register::ParallelPolarity.sub_addr(), 0xAF);
        assert_eq!(Register::AutoFraming.sub_addr(), 0xAE);
        assert_eq!(Register::AutoFramingHorizontalBackPorch.sub_addr(), 0xB0);
        assert_eq!(Register::AutoFramingVerticalBackPorch.sub_addr(), 0xB1);
        assert_eq!(Register::Freeze.sub_addr(), 0xA3);
        assert_eq!(PixelFormat::Rgb888Bus24.value(), 2);
        assert_eq!(AutoFraming::On.value(), 1);
        assert_eq!(Freeze::On.value(), 1);
    }

    #[test]
    fn polarity_bits() {
        let reset = ParallelPolarity {
            hsync_active_high: false,
            vsync_active_high: false,
            sample_on_falling_edge: false,
            daten_active_high: true,
        };
        assert_eq!(reset.value(), 0x10); // DLPU013 §2.4.1.12.1 reset value
        let all = ParallelPolarity {
            hsync_active_high: true,
            vsync_active_high: true,
            sample_on_falling_edge: true,
            daten_active_high: true,
        };
        assert_eq!(all.value(), 0x1E); // bit 0 is reserved
    }

    #[test]
    fn count12_range() {
        assert_eq!(Count12::new(20).map(Count12::value), Some(20));
        assert_eq!(Count12::new(0x0FFF).map(Count12::value), Some(0x0FFF));
        assert_eq!(Count12::new(0x1000), None);
    }
}
