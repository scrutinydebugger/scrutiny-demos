//    usb_serial.rs
//        USB virtual serial port (CDC-ACM) polled from the main loop
//
//   - License : MIT - See LICENSE file
//   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//
//    Copyright (c) 2026 Scrutiny Debugger

use static_cell::{ConstStaticCell, StaticCell};
use stm32f4xx_hal::otg_fs::{USB, UsbBus, UsbBusType};
use usb_device::bus::UsbBusAllocator;
use usb_device::device::{StringDescriptors, UsbDevice, UsbDeviceBuilder, UsbDeviceState, UsbVidPid};
use usbd_serial::{SerialPort, USB_CLASS_CDC};

static EP_MEMORY: ConstStaticCell<[u32; 1024]> = ConstStaticCell::new([0; 1024]);
static USB_BUS: StaticCell<UsbBusAllocator<UsbBusType>> = StaticCell::new();

/// USB device configured as a CDC-ACM serial port. Must be polled often, the USB stack does not use interrupts.
pub struct UsbSerial {
    device: UsbDevice<'static, UsbBusType>,
    serial: SerialPort<'static, UsbBusType>,
}

impl UsbSerial {
    /// Configures the USB device. Can only be called once.
    pub fn new(usb: USB) -> Self {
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

        Self { device, serial }
    }

    /// Services the USB stack. Must be called at least every few milliseconds.
    pub fn poll(&mut self) {
        self.device.poll(&mut [&mut self.serial]);
    }

    pub fn is_connected(&self) -> bool {
        self.device.state() == UsbDeviceState::Configured
    }

    /// Reads the data received from the host. Returns the number of bytes read, 0 if nothing was available.
    pub fn read(&mut self, buffer: &mut [u8]) -> usize {
        match self.serial.read(buffer) {
            Ok(len) => len,
            Err(_) => 0,
        }
    }

    /// Queues data to be sent to the host. Returns the number of bytes accepted, 0 if the transmit buffer is full.
    pub fn write(&mut self, data: &[u8]) -> usize {
        match self.serial.write(data) {
            Ok(len) => len,
            Err(_) => 0,
        }
    }
}
