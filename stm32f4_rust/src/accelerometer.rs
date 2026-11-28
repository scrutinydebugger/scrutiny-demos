//!    accelerometer.rs
//!        Driver for the accelerometer of the LSM303 e-compass of the Discovery board, read
//!        through I2C1
//!
//!   - License : MIT - See LICENSE file
//!   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//!
//!    Copyright (c) 2026 Scrutiny Debugger

use stm32f4xx_hal::i2c::{Error, I2c};
use stm32f4xx_hal::pac::I2C1;

/// 7 bits address of the accelerometer. Written 0x32 in the 8 bits notation of ST.
const ADDRESS: u8 = 0x19;

const CTRL_REG1_A: u8 = 0x20;
const CTRL_REG4_A: u8 = 0x23;
const OUT_X_L_A: u8 = 0x28;
/// Set on the register address to read several consecutive registers in one transfer.
const AUTO_INCREMENT: u8 = 0x80;

/// 400 Hz output data rate, normal power mode, X, Y and Z enabled. Same configuration as the ST BSP.
const CTRL_REG1_A_VALUE: u8 = 0x77;
/// Continuous update, little endian, +/-4 g full scale, high resolution.
const CTRL_REG4_A_VALUE: u8 = 0x18;

/// The measurement is left aligned in a 16 bits register. +/-4 g maps on the full i16 range.
const G_PER_LSB: f32 = 4.0 / 32768.0;

/// Acceleration in g, in the orientation of the board (same axes as the ST BSP).
pub struct Acceleration {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub struct Accelerometer {
    i2c: I2c<I2C1>,
}

impl Accelerometer {
    /// Configures the accelerometer. Fails if it does not answer on the I2C bus.
    pub fn new(mut i2c: I2c<I2C1>) -> Result<Self, Error> {
        i2c.write(ADDRESS, &[CTRL_REG1_A, CTRL_REG1_A_VALUE])?;
        i2c.write(ADDRESS, &[CTRL_REG4_A, CTRL_REG4_A_VALUE])?;
        Ok(Self { i2c })
    }

    /// Reads the last measurement. Blocks for the duration of the I2C transfer.
    pub fn read(&mut self) -> Result<Acceleration, Error> {
        let mut buffer = [0u8; 6];
        self.i2c.write_read(ADDRESS, &[OUT_X_L_A | AUTO_INCREMENT], &mut buffer)?;

        let raw_x = i16::from_le_bytes([buffer[0], buffer[1]]);
        let raw_y = i16::from_le_bytes([buffer[2], buffer[3]]);
        let raw_z = i16::from_le_bytes([buffer[4], buffer[5]]);

        // The sensor is rotated on the board. The ST BSP swaps X and Y and inverts Y, do the same.
        Ok(Acceleration {
            x: f32::from(raw_y) * G_PER_LSB,
            y: -f32::from(raw_x) * G_PER_LSB,
            z: f32::from(raw_z) * G_PER_LSB,
        })
    }
}
