//    usb_serial.rs
//        USB virtual serial port (CDC-ACM) running in Embassy tasks, exposed to the main loop through byte FIFOs
//
//   - License : MIT - See LICENSE file
//   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//
//    Copyright (c) 2026 Scrutiny Debugger

use embassy_executor::Spawner;
use embassy_stm32::peripherals::{PA11, PA12, USB_OTG_FS};
use embassy_stm32::{Peri, bind_interrupts, usb};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::pipe::Pipe;
use embassy_usb::UsbDevice;
use embassy_usb::class::cdc_acm::{CdcAcmClass, Receiver, Sender, State};
use static_cell::StaticCell;

/// Full speed bulk endpoints are limited to 64 bytes.
const MAX_PACKET_SIZE: u16 = 64;
const PIPE_SIZE: usize = 256;

type UsbDriver = usb::Driver<'static, USB_OTG_FS>;
pub type ByteFifo = Pipe<CriticalSectionRawMutex, PIPE_SIZE>;

/// Bytes received from the host, consumed by the main loop.
pub static RX_FIFO: ByteFifo = Pipe::new();
/// Bytes produced by the main loop, sent to the host.
pub static TX_FIFO: ByteFifo = Pipe::new();

bind_interrupts!(struct Irqs {
    OTG_FS => usb::InterruptHandler<USB_OTG_FS>;
});

/// Configures the USB device as a CDC-ACM serial port and spawns the tasks that service it.
pub fn init(spawner: Spawner, usb_otg: Peri<'static, USB_OTG_FS>, dp: Peri<'static, PA12>, dm: Peri<'static, PA11>) {
    static EP_OUT_BUFFER: StaticCell<[u8; 256]> = StaticCell::new();
    static CONFIG_DESCRIPTOR: StaticCell<[u8; 256]> = StaticCell::new();
    static BOS_DESCRIPTOR: StaticCell<[u8; 256]> = StaticCell::new();
    static CONTROL_BUF: StaticCell<[u8; 64]> = StaticCell::new();
    static CDC_STATE: StaticCell<State> = StaticCell::new();

    let mut driver_config = usb::Config::default();
    // The board is powered by the ST-Link connector (self-powered from the USB OTG point of view).
    // VBUS of the user USB connector is wired to PA9 on the Discovery board.
    driver_config.vbus_detection = true;
    let driver = usb::Driver::new_fs(usb_otg, Irqs, dp, dm, EP_OUT_BUFFER.init([0; 256]), driver_config);

    // 0x16c0:0x27dd is the shared V-USB ID for CDC-ACM devices.
    let mut usb_config = embassy_usb::Config::new(0x16c0, 0x27dd);
    usb_config.manufacturer = Some("Scrutiny Debugger");
    usb_config.product = Some("STM32F4 Rust Demo");
    usb_config.serial_number = Some("00000001");
    usb_config.max_power = 100;
    usb_config.max_packet_size_0 = 64;

    let mut builder = embassy_usb::Builder::new(
        driver,
        usb_config,
        CONFIG_DESCRIPTOR.init([0; 256]),
        BOS_DESCRIPTOR.init([0; 256]),
        &mut [], // No MSOS descriptors
        CONTROL_BUF.init([0; 64]),
    );

    let class = CdcAcmClass::new(&mut builder, CDC_STATE.init(State::new()), MAX_PACKET_SIZE);
    let (sender, receiver) = class.split();
    let device = builder.build();

    spawner.spawn(defmt::unwrap!(usb_device_task(device)));
    spawner.spawn(defmt::unwrap!(usb_rx_task(receiver)));
    spawner.spawn(defmt::unwrap!(usb_tx_task(sender)));
}

#[embassy_executor::task]
async fn usb_device_task(mut device: UsbDevice<'static, UsbDriver>) -> ! {
    device.run().await
}

#[embassy_executor::task]
async fn usb_rx_task(mut receiver: Receiver<'static, UsbDriver>) -> ! {
    let mut packet = [0u8; MAX_PACKET_SIZE as usize];
    loop {
        receiver.wait_connection().await;
        defmt::info!("USB connected");
        while let Ok(len) = receiver.read_packet(&mut packet).await {
            RX_FIFO.write_all(&packet[..len]).await;
        }
        defmt::info!("USB disconnected");
    }
}

#[embassy_executor::task]
async fn usb_tx_task(mut sender: Sender<'static, UsbDriver>) -> ! {
    let mut packet = [0u8; MAX_PACKET_SIZE as usize];
    loop {
        sender.wait_connection().await;
        TX_FIFO.clear(); // Drop anything produced while disconnected.
        loop {
            let len = TX_FIFO.read(&mut packet).await;
            if sender.write_packet(&packet[..len]).await.is_err() {
                break;
            }
            // A full packet does not end a transfer. Send a zero length packet so the host does not wait for more.
            if len == packet.len() && TX_FIFO.is_empty() && sender.write_packet(&[]).await.is_err() {
                break;
            }
        }
    }
}
