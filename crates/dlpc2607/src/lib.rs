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
}

impl Register {
    /// I2C sub-address of the register.
    pub const fn sub_addr(self) -> u8 {
        match self {
            Self::InputSource => 0x0B, // docs/03-dlp2000-startup.md §3
            Self::Resolution => 0x0C,  // docs/03-dlp2000-startup.md §3
            Self::TestPattern => 0x11, // docs/03-dlp2000-startup.md §8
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
    }
}
