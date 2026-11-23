//    timer_isr.rs
//        Hardware timers generating the 1 kHz and 10 kHz interrupts
//
//   - License : MIT - See LICENSE file
//   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//
//    Copyright (c) 2026 Scrutiny Debugger

use embassy_stm32::interrupt::{self, InterruptExt, Priority};
use embassy_stm32::pac;
use embassy_stm32::peripherals::{TIM3, TIM4};
use embassy_stm32::time::Hertz;
use embassy_stm32::timer::low_level::{RoundTo, Timer};
use embassy_stm32::{Peri, interrupt as isr};
use static_cell::StaticCell;

use crate::app;

// The timers are disabled when dropped, keep them alive forever.
static TIMER_1KHZ: StaticCell<Timer<'static, TIM3>> = StaticCell::new();
static TIMER_10KHZ: StaticCell<Timer<'static, TIM4>> = StaticCell::new();

/// Configures TIM3 at 1 kHz and TIM4 at 10 kHz and enables their update interrupt.
pub fn start(tim3: Peri<'static, TIM3>, tim4: Peri<'static, TIM4>) {
    let timer_1khz = TIMER_1KHZ.init(Timer::new(tim3));
    let timer_10khz = TIMER_10KHZ.init(Timer::new(tim4));

    configure(timer_1khz, Hertz(1_000));
    configure(timer_10khz, Hertz(10_000));

    interrupt::TIM3.set_priority(Priority::P2);
    interrupt::TIM4.set_priority(Priority::P1);
    // SAFETY: The handlers below do not rely on any state that requires prior initialization.
    unsafe {
        interrupt::TIM3.enable();
        interrupt::TIM4.enable();
    }

    timer_1khz.start();
    timer_10khz.start();
}

fn configure<T: embassy_stm32::timer::CoreInstance>(timer: &Timer<'static, T>, frequency: Hertz) {
    timer.stop();
    timer.set_frequency(frequency, RoundTo::Faster);
    timer.generate_update_event(); // Load the prescaler
    timer.clear_update_interrupt();
    timer.enable_update_interrupt(true);
}

#[isr]
fn TIM3() {
    pac::TIM3.sr().modify(|w| w.set_uif(false));
    app::APP.task_1khz();
}

#[isr]
fn TIM4() {
    pac::TIM4.sr().modify(|w| w.set_uif(false));
    app::APP.task_10khz();
}
