//!    timer_isr.rs
//!        Hardware timers generating the 1 kHz and 10 kHz interrupts
//!
//!   - License : MIT - See LICENSE file
//!   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//!
//!    Copyright (c) 2026 Scrutiny Debugger

use core::cell::RefCell;
use critical_section::Mutex;
use stm32f4xx_hal::gpio::{Output, PC6, PC7};
use stm32f4xx_hal::pac::{Interrupt, NVIC, TIM3, TIM4, interrupt};
use stm32f4xx_hal::prelude::*;
use stm32f4xx_hal::rcc::Rcc;
use stm32f4xx_hal::timer::{CounterHz, Event, Flag};

use crate::app;

// NVIC priorities. The STM32F4 implements the 4 upper bits, a lower value preempts a higher value.
const PRIORITY_10KHZ: u8 = 1 << 4;
const PRIORITY_1KHZ: u8 = 2 << 4;

/// Everything owned by a periodic interrupt. `timing_pin` is high while the interrupt runs, to check its timing with a scope.
struct PeriodicTask<TIM, PIN> {
    timer: CounterHz<TIM>,
    timing_pin: PIN,
}

type Task1kHz = PeriodicTask<TIM3, PC7<Output>>;
type Task10kHz = PeriodicTask<TIM4, PC6<Output>>;

// Hands the peripherals over from main() to the interrupts. Each interrupt takes its task once and owns it afterward,
// so no lock is taken in the interrupts and the 10 kHz interrupt can always preempt the 1 kHz interrupt.
static TASK_1KHZ_HANDOVER: Mutex<RefCell<Option<Task1kHz>>> = Mutex::new(RefCell::new(None));
static TASK_10KHZ_HANDOVER: Mutex<RefCell<Option<Task10kHz>>> = Mutex::new(RefCell::new(None));

/// Configures TIM3 at 1 kHz and TIM4 at 10 kHz and enables their update interrupt.
pub fn start(
    nvic: &mut NVIC,
    tim3: TIM3,
    tim4: TIM4,
    timing_pin_1khz: PC7<Output>,
    timing_pin_10khz: PC6<Output>,
    rcc: &mut Rcc,
) {
    let mut timer_1khz = tim3.counter_hz(rcc);
    let mut timer_10khz = tim4.counter_hz(rcc);
    defmt::unwrap!(timer_1khz.start(1.kHz()));
    defmt::unwrap!(timer_10khz.start(10.kHz()));
    timer_1khz.listen(Event::Update);
    timer_10khz.listen(Event::Update);

    critical_section::with(|cs| {
        TASK_1KHZ_HANDOVER.borrow_ref_mut(cs).replace(PeriodicTask {
            timer: timer_1khz,
            timing_pin: timing_pin_1khz,
        });
        TASK_10KHZ_HANDOVER.borrow_ref_mut(cs).replace(PeriodicTask {
            timer: timer_10khz,
            timing_pin: timing_pin_10khz,
        });
    });

    // SAFETY: The priorities are set before the interrupts are enabled and the tasks are handed over before unmasking.
    unsafe {
        nvic.set_priority(Interrupt::TIM3, PRIORITY_1KHZ);
        nvic.set_priority(Interrupt::TIM4, PRIORITY_10KHZ);
        NVIC::unmask(Interrupt::TIM3);
        NVIC::unmask(Interrupt::TIM4);
    }
}

#[interrupt]
fn TIM3() {
    static mut TASK: Option<Task1kHz> = None;
    let task = TASK.get_or_insert_with(|| {
        let handover = critical_section::with(|cs| TASK_1KHZ_HANDOVER.borrow_ref_mut(cs).take());
        defmt::unwrap!(handover)
    });

    task.timing_pin.set_high();
    task.timer.clear_flags(Flag::Update);
    app::task_1khz();
    task.timing_pin.set_low();
}

#[interrupt]
fn TIM4() {
    static mut TASK: Option<Task10kHz> = None;
    let task = TASK.get_or_insert_with(|| {
        let handover = critical_section::with(|cs| TASK_10KHZ_HANDOVER.borrow_ref_mut(cs).take());
        defmt::unwrap!(handover)
    });

    task.timing_pin.set_high();
    task.timer.clear_flags(Flag::Update);
    app::task_10khz();
    task.timing_pin.set_low();
}
