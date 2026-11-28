//!    volatile_cell.rs
//!        A cell read and written with volatile accesses, for variables that can be changed
//!        by the debugger
//!
//!   - License : MIT - See LICENSE file
//!   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//!
//!    Copyright (c) 2026 Scrutiny Debugger

use core::cell::UnsafeCell;
use core::ptr::{read_volatile, write_volatile};

/// Holds a value that is always read from and written to memory, as a C `volatile` variable.
/// The compiler cannot cache the value, so a change made by Scrutiny is always seen by the program.
#[repr(transparent)]
pub struct VolatileCell<T: Copy> {
    value: UnsafeCell<T>,
}

impl<T: Copy> VolatileCell<T> {
    pub const fn new(value: T) -> Self {
        // Required by the Sync implementation below. Evaluated at compile time when used to initialize a static.
        assert!(core::mem::size_of::<T>() <= 4, "VolatileCell only supports types of 32 bits or less");
        Self {
            value: UnsafeCell::new(value),
        }
    }

    pub fn get(&self) -> T {
        // SAFETY: The pointer comes from the UnsafeCell, so it is valid and aligned. No reference to the content is given out.
        unsafe { read_volatile(self.value.get()) }
    }

    pub fn set(&self, value: T) {
        // SAFETY: The pointer comes from the UnsafeCell, so it is valid and aligned. No reference to the content is given out.
        unsafe { write_volatile(self.value.get(), value) }
    }
}

// SAFETY: Single core MCU. Only meant for types of 32 bits or less, which are accessed with a single instruction,
// so an interrupt can never see a partially written value.
unsafe impl<T: Copy> Sync for VolatileCell<T> {}
