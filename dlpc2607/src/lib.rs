//! I2C command driver for the TI DLPC2607 (DLPDLCR2000EVM).
//!
//! Protocol (see `docs/03-dlp2000-startup.md`, section 4):
//! - write: `[sub_addr, b3, b2, b1, b0]`, 32-bit big-endian value;
//! - read: write `[0x15, sub_addr]`, then read 4 bytes big-endian.
//!
//! Generic over [`embedded_hal::i2c::I2c`], so it runs against `esp-idf-hal`
//! on the board and against mocks in host tests.
#![no_std]

use embedded_hal::i2c::I2c;

/// 7-bit I2C address of the DLPC2607. TI scripts use `0x36`, the 8-bit form.
pub const I2C_ADDRESS: u8 = 0x1B;

/// Sub-address that turns the next 4-byte read into a register read.
const READ_SELECT: u8 = 0x15;

/// Driver for one DLPC2607 on an I2C bus.
pub struct Dlpc2607<I> {
    i2c: I,
}

impl<I: I2c> Dlpc2607<I> {
    /// Wraps an I2C bus. Does not touch the device.
    pub fn new(i2c: I) -> Self {
        Self { i2c }
    }

    /// Writes a 32-bit `value` to register `reg`.
    ///
    /// # Errors
    /// Returns the bus error if the transfer fails (e.g. NACK while the DLPC
    /// is still booting).
    pub fn write_reg(&mut self, reg: u8, value: u32) -> Result<(), I::Error> {
        let [b3, b2, b1, b0] = value.to_be_bytes();
        self.i2c.write(I2C_ADDRESS, &[reg, b3, b2, b1, b0])
    }

    /// Reads the 32-bit value of register `reg`.
    ///
    /// # Errors
    /// Returns the bus error if either the select write or the read fails.
    pub fn read_reg(&mut self, reg: u8) -> Result<u32, I::Error> {
        let mut buf = [0u8; 4];
        self.i2c.write(I2C_ADDRESS, &[READ_SELECT, reg])?;
        self.i2c.read(I2C_ADDRESS, &mut buf)?;
        Ok(u32::from_be_bytes(buf))
    }

    /// Releases the underlying I2C bus.
    pub fn release(self) -> I {
        self.i2c
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use embedded_hal_mock::eh1::i2c::{Mock, Transaction};
    use std::vec;

    #[test]
    fn write_reg_sends_big_endian_value() {
        let expected = [Transaction::write(I2C_ADDRESS, vec![0x0C, 0, 0, 0, 0x1B])];
        let mut dlpc = Dlpc2607::new(Mock::new(&expected));
        dlpc.write_reg(0x0C, 0x1B).unwrap();
        dlpc.release().done();
    }

    #[test]
    fn read_reg_selects_then_reads() {
        let expected = [
            Transaction::write(I2C_ADDRESS, vec![READ_SELECT, 0x0B]),
            Transaction::read(I2C_ADDRESS, vec![0, 0, 0, 0x02]),
        ];
        let mut dlpc = Dlpc2607::new(Mock::new(&expected));
        assert_eq!(dlpc.read_reg(0x0B).unwrap(), 0x02);
        dlpc.release().done();
    }
}
