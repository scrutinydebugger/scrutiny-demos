//!    usb_serial.rs
//!        USB virtual serial port (CDC-ACM) serviced by the OTG_FS interrupt, exposed to the
//!        main loop through byte queues
//!
//!   - License : MIT - See LICENSE file
//!   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//!
//!    Copyright (c) 2026 Scrutiny Debugger

use core::cell::RefCell;
use critical_section::Mutex;
use heapless::spsc::{Consumer, Producer, Queue};
use static_cell::{ConstStaticCell, StaticCell};
use stm32f4xx_hal::otg_fs::{USB, UsbBus, UsbBusType};
use stm32f4xx_hal::pac::{Interrupt, NVIC, interrupt};
use usb_device::bus::UsbBusAllocator;
use usb_device::device::{StringDescriptors, UsbDevice, UsbDeviceBuilder, UsbDeviceState, UsbVidPid};
use usbd_serial::{SerialPort, USB_CLASS_CDC};

/// Full speed bulk endpoints are limited to 64 bytes.
const MAX_PACKET_SIZE: usize = 64;
/// A queue holds QUEUE_SIZE - 1 bytes.
const QUEUE_SIZE: usize = 512;

/// Below the timer interrupts, so the USB traffic does not add jitter to the periodic tasks.
const PRIORITY_USB: u8 = 3 << 4;

static EP_MEMORY: ConstStaticCell<[u32; 1024]> = ConstStaticCell::new([0; 1024]);
static USB_BUS: StaticCell<UsbBusAllocator<UsbBusType>> = StaticCell::new();
static RX_QUEUE: ConstStaticCell<Queue<u8, QUEUE_SIZE>> = ConstStaticCell::new(Queue::new());
static TX_QUEUE: ConstStaticCell<Queue<u8, QUEUE_SIZE>> = ConstStaticCell::new(Queue::new());

/// Everything owned by the USB interrupt.
struct UsbIsrState {
    device: UsbDevice<'static, UsbBusType>,
    serial: SerialPort<'static, UsbBusType>,
    /// Bytes received from the host, for the main loop.
    rx_queue: Producer<'static, u8>,
    /// Bytes produced by the main loop, for the host.
    tx_queue: Consumer<'static, u8>,
    /// Data taken from the TX queue that the serial port did not accept yet.
    tx_pending: [u8; MAX_PACKET_SIZE],
    tx_pending_len: usize,
    tx_pending_offset: usize,
}

// Hands the USB device over from main() to the interrupt, which owns it afterward. Same pattern as timer_isr.rs.
static USB_HANDOVER: Mutex<RefCell<Option<UsbIsrState>>> = Mutex::new(RefCell::new(None));

/// Main loop side of the serial port. The queues are lock free, the main loop never masks the interrupts.
pub struct UsbSerial {
    rx_queue: Consumer<'static, u8>,
    tx_queue: Producer<'static, u8>,
}

impl UsbSerial {
    /// Moves the received bytes into `buffer`. Returns the number of bytes read.
    pub fn read(&mut self, buffer: &mut [u8]) -> usize {
        let mut len = 0;
        while len < buffer.len() {
            match self.rx_queue.dequeue() {
                Some(byte) => {
                    buffer[len] = byte;
                    len += 1;
                }
                None => break,
            }
        }

        len
    }

    /// Number of bytes that `write` accepts without dropping any.
    pub fn tx_free_space(&self) -> usize {
        self.tx_queue.capacity() - self.tx_queue.len()
    }

    /// Queues `data` for the host. The caller checks `tx_free_space` first, bytes that do not fit are dropped.
    pub fn write(&mut self, data: &[u8]) {
        for byte in data {
            if self.tx_queue.enqueue(*byte).is_err() {
                break;
            }
        }

        if !data.is_empty() {
            // The interrupt only runs on USB events. Trigger it so that it sends the new data.
            NVIC::pend(Interrupt::OTG_FS);
        }
    }
}

/// Configures the USB device as a CDC-ACM serial port and enables its interrupt. Can only be called once.
pub fn start(usb: USB, nvic: &mut NVIC) -> UsbSerial {
    let usb_bus = USB_BUS.init(UsbBus::new(usb, EP_MEMORY.take()));
    let serial = SerialPort::new(usb_bus);

    // 0x16c0:0x27dd is the shared V-USB ID for CDC-ACM devices.
    let strings = StringDescriptors::default()
        .manufacturer("Scrutiny Debugger")
        .product("STM32F4 Rust Bare Metal Demo")
        .serial_number("00000001");
    let builder = UsbDeviceBuilder::new(usb_bus, UsbVidPid(0x16c0, 0x27dd)).device_class(USB_CLASS_CDC);
    let builder = defmt::unwrap!(builder.strings(&[strings]).ok());
    let builder = defmt::unwrap!(builder.max_power(100).ok());
    let builder = defmt::unwrap!(builder.max_packet_size_0(64).ok());
    let device = builder.build();

    let (rx_producer, rx_consumer) = RX_QUEUE.take().split();
    let (tx_producer, tx_consumer) = TX_QUEUE.take().split();

    critical_section::with(|cs| {
        USB_HANDOVER.borrow_ref_mut(cs).replace(UsbIsrState {
            device,
            serial,
            rx_queue: rx_producer,
            tx_queue: tx_consumer,
            tx_pending: [0; MAX_PACKET_SIZE],
            tx_pending_len: 0,
            tx_pending_offset: 0,
        });
    });

    // SAFETY: The priority is set before the interrupt is enabled and the state is handed over before unmasking.
    unsafe {
        nvic.set_priority(Interrupt::OTG_FS, PRIORITY_USB);
        NVIC::unmask(Interrupt::OTG_FS);
    }

    UsbSerial {
        rx_queue: rx_consumer,
        tx_queue: tx_producer,
    }
}

#[interrupt]
fn OTG_FS() {
    static mut STATE: Option<UsbIsrState> = None;
    let state = STATE.get_or_insert_with(|| {
        let handover = critical_section::with(|cs| USB_HANDOVER.borrow_ref_mut(cs).take());
        defmt::unwrap!(handover)
    });

    state.device.poll(&mut [&mut state.serial]);

    if state.device.state() == UsbDeviceState::Configured {
        receive(state);
        transmit(state);
    } else {
        drop_tx_data(state);
    }
}

/// Moves the received data to the RX queue.
/// Data that does not fit is dropped: leaving it in the USB peripheral keeps the interrupt flag set, the interrupt
/// would then run continuously and starve the main loop that empties the queue. Scrutiny recovers from a lost request.
fn receive(state: &mut UsbIsrState) {
    loop {
        let mut buffer = [0u8; MAX_PACKET_SIZE];
        let len = match state.serial.read(&mut buffer) {
            Ok(len) => len,
            Err(_) => 0,
        };
        if len == 0 {
            break;
        }

        for byte in &buffer[..len] {
            if state.rx_queue.enqueue(*byte).is_err() {
                break;
            }
        }
    }
}

/// Moves the data of the TX queue to the serial port until it is full. The rest is sent on the next interrupt.
fn transmit(state: &mut UsbIsrState) {
    loop {
        if state.tx_pending_offset == state.tx_pending_len {
            state.tx_pending_len = 0;
            state.tx_pending_offset = 0;
            while state.tx_pending_len < MAX_PACKET_SIZE {
                match state.tx_queue.dequeue() {
                    Some(byte) => {
                        state.tx_pending[state.tx_pending_len] = byte;
                        state.tx_pending_len += 1;
                    }
                    None => break,
                }
            }
        }

        if state.tx_pending_len == 0 {
            break;
        }

        let written = match state
            .serial
            .write(&state.tx_pending[state.tx_pending_offset..state.tx_pending_len])
        {
            Ok(len) => len,
            Err(_) => 0,
        };
        if written == 0 {
            break; // Serial port full. The interrupt of the completed transfer resumes the transmission.
        }
        state.tx_pending_offset += written;
    }
}

/// Discards anything produced while no host is connected.
fn drop_tx_data(state: &mut UsbIsrState) {
    state.tx_pending_len = 0;
    state.tx_pending_offset = 0;
    while state.tx_queue.dequeue().is_some() {}
}
