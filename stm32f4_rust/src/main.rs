//    main.rs
//        Entry point. Initializes the hardware, the USB serial port, Scrutiny and the periodic interrupts
//
//   - License : MIT - See LICENSE file
//   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//
//    Copyright (c) 2026 Scrutiny Debugger

#![no_std]
#![no_main]

mod app;
mod scrutiny_integration;
mod timer_isr;
mod usb_serial;
mod volatile_cell;

use embassy_executor::Spawner;
use embassy_stm32::gpio::{Input, Level, Output, Pull, Speed};
use embassy_stm32::rcc;
use embassy_stm32::time::Hertz;
use {defmt_rtt as _, panic_probe as _};

/// Clock tree for the 8 MHz HSE of the Discovery board: SYSCLK = 96 MHz, USB = 48 MHz.
fn make_clock_config() -> embassy_stm32::Config {
    let mut config = embassy_stm32::Config::default();
    config.rcc.hse = Some(rcc::Hse {
        freq: Hertz(8_000_000),
        mode: rcc::HseMode::Oscillator,
    });
    config.rcc.pll_src = rcc::PllSource::HSE;
    config.rcc.pll = Some(rcc::Pll {
        prediv: rcc::PllPreDiv::DIV4,   // 8 MHz / 4 = 2 MHz
        mul: rcc::PllMul::MUL192,       // 2 MHz * 192 = 384 MHz
        divp: Some(rcc::PllPDiv::DIV4), // 384 MHz / 4 = 96 MHz
        divq: Some(rcc::PllQDiv::DIV8), // 384 MHz / 8 = 48 MHz
        divr: None,
    });
    config.rcc.sys = rcc::Sysclk::PLL1_P;
    config.rcc.ahb_pre = rcc::AHBPrescaler::DIV1;
    config.rcc.apb1_pre = rcc::APBPrescaler::DIV2; // 48 MHz bus, 96 MHz timers
    config.rcc.apb2_pre = rcc::APBPrescaler::DIV1;
    config
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_stm32::init(make_clock_config());
    defmt::info!("Scrutiny STM32F4 Rust demo started");

    let io = app::Io {
        user_button: Input::new(p.PA0, Pull::None),
        led_green: Output::new(p.PD12, Level::Low, Speed::Low),
        led_orange: Output::new(p.PD13, Level::Low, Speed::Low),
        led_red: Output::new(p.PD14, Level::Low, Speed::Low),
        led_blue: Output::new(p.PD15, Level::Low, Speed::Low),
    };

    usb_serial::init(spawner, p.USB_OTG_FS, p.PA12, p.PA11);
    let scrutiny = scrutiny_integration::ScrutinyIntegration::new();
    timer_isr::start(p.TIM3, p.TIM4);

    app::APP.run_main_loop(io, scrutiny).await
}
