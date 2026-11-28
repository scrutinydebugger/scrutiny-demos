//!    main.rs
//!        Entry point. Initializes the hardware, the USB serial port, Scrutiny and the periodic
//!        interrupts
//!
//!   - License : MIT - See LICENSE file
//!   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//!
//!    Copyright (c) 2026 Scrutiny Debugger

#![no_std]
#![no_main]

mod accelerometer;
mod app;
mod scrutiny_integration;
mod timer_isr;
mod usb_serial;
mod volatile_cell;

use cortex_m_rt::entry;
use stm32f4xx_hal::i2c::I2c;
use stm32f4xx_hal::otg_fs::USB;
use stm32f4xx_hal::pac;
use stm32f4xx_hal::prelude::*;
use stm32f4xx_hal::rcc;
use {defmt_rtt as _, panic_probe as _};

/// Clock tree for the 8 MHz HSE of the Discovery board: SYSCLK = 96 MHz, USB = 48 MHz.
fn make_clock_config() -> rcc::Config {
    rcc::Config::hse(8.MHz())
        .sysclk(96.MHz())
        .hclk(96.MHz())
        .pclk1(48.MHz()) // 96 MHz timers
        .pclk2(96.MHz())
        .require_pll48clk()
}

#[entry]
fn main() -> ! {
    let dp = defmt::unwrap!(pac::Peripherals::take());
    let cp = defmt::unwrap!(cortex_m::Peripherals::take());
    let mut rcc = dp.RCC.freeze(make_clock_config());
    defmt::info!("Scrutiny STM32F4 Rust bare metal demo started");

    let gpioa = dp.GPIOA.split(&mut rcc);
    let gpiob = dp.GPIOB.split(&mut rcc);
    let gpioc = dp.GPIOC.split(&mut rcc);
    let gpiod = dp.GPIOD.split(&mut rcc);

    let io = app::Io {
        user_button: gpioa.pa0.into_floating_input(),
        led_green: gpiod.pd12.into_push_pull_output(),
        led_orange: gpiod.pd13.into_push_pull_output(),
        led_red: gpiod.pd14.into_push_pull_output(),
        led_blue: gpiod.pd15.into_push_pull_output(),
        heartbeat_timing_pin: gpioc.pc9.into_push_pull_output(),
    };
    let timing_pin_1khz = gpioc.pc7.into_push_pull_output();
    let timing_pin_10khz = gpioc.pc6.into_push_pull_output();

    // Same bus speed as the ST BSP.
    let i2c = I2c::new(dp.I2C1, (gpiob.pb6, gpiob.pb9), 100.kHz(), &mut rcc);
    let accelerometer = match accelerometer::Accelerometer::new(i2c) {
        Ok(accelerometer) => Some(accelerometer),
        Err(e) => {
            defmt::warn!("Accelerometer not available: {}", defmt::Debug2Format(&e));
            None
        }
    };

    let usb = USB::new(
        (dp.OTG_FS_GLOBAL, dp.OTG_FS_DEVICE, dp.OTG_FS_PWRCLK),
        (gpioa.pa11, gpioa.pa12),
        &rcc.clocks,
    );
    let mut nvic = cp.NVIC;
    let usb_serial = usb_serial::start(usb, &mut nvic);

    // Scrutiny must exist before the timers start, the interrupts run the Scrutiny loop handlers.
    let scrutiny = scrutiny_integration::ScrutinyIntegration::new(usb_serial);

    // Free running 32 bits counter at 1 MHz. Time reference of the main loop.
    let mut time_reference = dp.TIM2.counter_us(&mut rcc);
    defmt::unwrap!(time_reference.start(u32::MAX.micros()));

    timer_isr::start(&mut nvic, dp.TIM3, dp.TIM4, timing_pin_1khz, timing_pin_10khz, &mut rcc);

    app::run_main_loop(io, accelerometer, scrutiny, time_reference)
}
