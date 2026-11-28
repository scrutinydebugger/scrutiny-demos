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

use crate::usb_serial::UsbSerial;

const RX_BUFFER_SIZE: usize = 128;
const TX_BUFFER_SIZE: usize = 256;
const DATALOGGING_BUFFER_SIZE: usize = 16384;
const CHUNK_SIZE: usize = 64;

/// Number of 100ns steps in one period of a loop running at `freq_hz`.
const fn timestep_100ns(freq_hz: u32) -> u32 {
    10_000_000 / freq_hz
}

pub static LOOP_1KHZ: FixedFreqLoopHandler = FixedFreqLoopHandler::new("1KHz", timestep_100ns(1_000));
pub static LOOP_10KHZ: FixedFreqLoopHandler = FixedFreqLoopHandler::new("10KHz", timestep_100ns(10_000));
pub static LOOP_IDLE: VariableFreqLoopHandler = VariableFreqLoopHandler::new("Idle");
static LOOP_HANDLERS: [&LoopHandler; 3] = [LOOP_1KHZ.handler(), LOOP_10KHZ.handler(), LOOP_IDLE.handler()];

/// Owns the Scrutiny main handler and the USB serial port it communicates through.
pub struct ScrutinyIntegration {
    main_handler: MainHandler<'static, 'static>,
    usb: UsbSerial,
    /// Data popped from the main handler that the USB serial port did not accept yet.
    tx_pending: [u8; CHUNK_SIZE],
    tx_pending_len: usize,
    tx_pending_offset: usize,
}

impl ScrutinyIntegration {
    /// Builds the Scrutiny configuration and the main handler. Can only be called once.
    pub fn new(usb: UsbSerial) -> Self {
        static RX_BUFFER: StaticCell<[u8; RX_BUFFER_SIZE]> = StaticCell::new();
        static TX_BUFFER: StaticCell<[u8; TX_BUFFER_SIZE]> = StaticCell::new();
        static DATALOGGING_BUFFER: StaticCell<[u8; DATALOGGING_BUFFER_SIZE]> = StaticCell::new();

        let mut config = Config::new();
        config.set_buffers(RX_BUFFER.init([0; RX_BUFFER_SIZE]), TX_BUFFER.init([0; TX_BUFFER_SIZE]));
        config.set_loops(&LOOP_HANDLERS);
        config.set_datalogger_buffer(DATALOGGING_BUFFER.init([0; DATALOGGING_BUFFER_SIZE]), None);
        config.display_name = "STM32F4 Rust Bare Metal Demo";

        let main_handler = defmt::unwrap!(MainHandler::new(config), "Invalid Scrutiny configuration");
        Self {
            main_handler,
            usb,
            tx_pending: [0; CHUNK_SIZE],
            tx_pending_len: 0,
            tx_pending_offset: 0,
        }
    }

    /// Services the USB serial port, moves data between it and Scrutiny, then runs the main handler. Never blocks.
    pub fn process(&mut self, timestep_100ns: u32) {
        self.usb.poll();

        let mut rx_buffer = [0u8; CHUNK_SIZE];
        let rx_len = self.usb.read(&mut rx_buffer);
        if rx_len > 0 {
            self.main_handler.receive_data(&rx_buffer[..rx_len]);
        }

        self.main_handler.process(timestep_100ns);

        if self.usb.is_connected() {
            self.send_data();
        } else {
            self.drop_data();
        }
    }

    /// Pops data from the main handler only when the previous chunk is fully accepted, so that no data is lost.
    fn send_data(&mut self) {
        if self.tx_pending_offset == self.tx_pending_len && self.main_handler.data_to_send() > 0 {
            self.tx_pending_len = self.main_handler.pop_data(&mut self.tx_pending) as usize;
            self.tx_pending_offset = 0;
        }

        if self.tx_pending_offset < self.tx_pending_len {
            let written = self.usb.write(&self.tx_pending[self.tx_pending_offset..self.tx_pending_len]);
            self.tx_pending_offset += written;
        }
    }

    /// Discards anything produced while no host is connected.
    fn drop_data(&mut self) {
        self.tx_pending_len = 0;
        self.tx_pending_offset = 0;
        while self.main_handler.data_to_send() > 0 {
            self.main_handler.pop_data(&mut self.tx_pending);
        }
    }
}
