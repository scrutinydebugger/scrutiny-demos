//    scrutiny_integration.rs
//        Integration of scrutiny-embedded-rust. Bridges the USB serial port to the Scrutiny main handler
//
//   - License : MIT - See LICENSE file
//   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//
//    Copyright (c) 2026 Scrutiny Debugger

use scrutiny_embedded_rust::config::Config;
use scrutiny_embedded_rust::loop_handler::{FixedFreqLoopHandler, LoopHandler, VariableFreqLoopHandler};
use scrutiny_embedded_rust::main_handler::MainHandler;
use static_cell::StaticCell;

use crate::usb_serial::{RX_FIFO, TX_FIFO};

const RX_BUFFER_SIZE: usize = 128;
const TX_BUFFER_SIZE: usize = 256;
const DATALOGGING_BUFFER_SIZE: usize = 16384;

/// Number of 100ns steps in one period of a loop running at `freq_hz`.
const fn timestep_100ns(freq_hz: u32) -> u32 {
    10_000_000 / freq_hz
}

pub static LOOP_1KHZ: FixedFreqLoopHandler = FixedFreqLoopHandler::new("1KHz", timestep_100ns(1_000));
pub static LOOP_10KHZ: FixedFreqLoopHandler = FixedFreqLoopHandler::new("10KHz", timestep_100ns(10_000));
pub static LOOP_IDLE: VariableFreqLoopHandler = VariableFreqLoopHandler::new("Idle");
static LOOP_HANDLERS: [&LoopHandler; 3] = [LOOP_1KHZ.handler(), LOOP_10KHZ.handler(), LOOP_IDLE.handler()];

/// Owns the Scrutiny main handler and connects it to the USB serial port.
pub struct ScrutinyIntegration {
    main_handler: MainHandler<'static, 'static>,
}

impl ScrutinyIntegration {
    /// Builds the Scrutiny configuration and the main handler. Can only be called once.
    pub fn new() -> Self {
        static RX_BUFFER: StaticCell<[u8; RX_BUFFER_SIZE]> = StaticCell::new();
        static TX_BUFFER: StaticCell<[u8; TX_BUFFER_SIZE]> = StaticCell::new();
        static DATALOGGING_BUFFER: StaticCell<[u8; DATALOGGING_BUFFER_SIZE]> = StaticCell::new();

        let mut config = Config::new();
        config.set_buffers(RX_BUFFER.init([0; RX_BUFFER_SIZE]), TX_BUFFER.init([0; TX_BUFFER_SIZE]));
        config.set_loops(&LOOP_HANDLERS);
        config.set_datalogger_buffer(DATALOGGING_BUFFER.init([0; DATALOGGING_BUFFER_SIZE]), None);
        config.display_name = "STM32F4 Rust Demo";

        let main_handler = defmt::unwrap!(MainHandler::new(config), "Invalid Scrutiny configuration");
        Self { main_handler }
    }

    /// Moves data between the USB serial port and Scrutiny, then runs the main handler. Never blocks.
    pub fn process(&mut self, timestep_100ns: u32) {
        let mut buffer = [0u8; 64];

        if let Ok(len) = RX_FIFO.try_read(&mut buffer) {
            self.main_handler.receive_data(&buffer[..len]);
        }

        self.main_handler.process(timestep_100ns);

        // Only pop what the TX FIFO can accept so that no data is lost.
        let max_len = core::cmp::min(buffer.len(), TX_FIFO.free_capacity());
        if max_len > 0 && self.main_handler.data_to_send() > 0 {
            let len = self.main_handler.pop_data(&mut buffer[..max_len]) as usize;
            // try_write stops at the end of the ring buffer. A second write is needed when the data wraps around.
            let mut written = 0;
            while written < len {
                match TX_FIFO.try_write(&buffer[written..len]) {
                    Ok(n) => written += n,
                    Err(_) => break, // Not reachable: free capacity was checked and the main loop is the only writer.
                }
            }
        }
    }
}
