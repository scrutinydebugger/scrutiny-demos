//!    app.rs
//!        The application: variables shared with Scrutiny, main loop and work done in each
//!        periodic interrupt
//!
//!   - License : MIT - See LICENSE file
//!   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//!
//!    Copyright (c) 2026 Scrutiny Debugger

use stm32f4xx_hal::gpio::{Input, Output, PA0, PC9, PD12, PD13, PD14, PD15, PinState};
use stm32f4xx_hal::pac::TIM2;
use stm32f4xx_hal::timer::CounterUs;

use crate::accelerometer::Accelerometer;
use crate::scrutiny_integration::{LOOP_1KHZ, LOOP_10KHZ, LOOP_IDLE, ScrutinyIntegration};
use crate::volatile_cell::VolatileCell;

/// Variables shared with Scrutiny and the interrupts. Every other state is owned by the code that uses it.
pub static APP: SharedVars = SharedVars::new();

pub struct SharedVars {
    /// Iteration count of each loop.
    pub main_loop_counter: VolatileCell<u32>,
    pub task_1khz_counter: VolatileCell<u32>,
    pub task_10khz_counter: VolatileCell<u32>,

    /// Half period of the heartbeat on PC9. Can be changed with Scrutiny.
    pub heartbeat_half_period_ms: VolatileCell<u32>,

    /// State of the I/Os of the board. Outputs can be changed with Scrutiny.
    pub user_button_pressed: VolatileCell<bool>,
    pub led_green_on: VolatileCell<bool>,
    pub led_orange_on: VolatileCell<bool>,
    pub led_red_on: VolatileCell<bool>,
    pub led_blue_on: VolatileCell<bool>,

    /// Acceleration measured by the accelerometer, in g.
    pub accel_x_g: VolatileCell<f32>,
    pub accel_y_g: VolatileCell<f32>,
    pub accel_z_g: VolatileCell<f32>,
}

impl SharedVars {
    const fn new() -> Self {
        Self {
            main_loop_counter: VolatileCell::new(0),
            task_1khz_counter: VolatileCell::new(0),
            task_10khz_counter: VolatileCell::new(0),
            heartbeat_half_period_ms: VolatileCell::new(500),
            user_button_pressed: VolatileCell::new(false),
            led_green_on: VolatileCell::new(false),
            led_orange_on: VolatileCell::new(false),
            led_red_on: VolatileCell::new(false),
            led_blue_on: VolatileCell::new(false),
            accel_x_g: VolatileCell::new(0.0),
            accel_y_g: VolatileCell::new(0.0),
            accel_z_g: VolatileCell::new(0.0),
        }
    }
}

/// I/Os of the STM32F411 Discovery board used by the main loop.
pub struct Io {
    pub user_button: PA0<Input>,
    pub led_green: PD12<Output>,
    pub led_orange: PD13<Output>,
    pub led_red: PD14<Output>,
    pub led_blue: PD15<Output>,
    /// Toggled every heartbeat half period. Used to check the heartbeat period with a scope.
    pub heartbeat_timing_pin: PC9<Output>,
}

/// The main loop. Runs as fast as possible, preempted by the periodic interrupts.
/// `accelerometer` is None if it could not be initialized. The acceleration then stays at 0.
pub fn run_main_loop(
    mut io: Io,
    mut accelerometer: Option<Accelerometer>,
    mut scrutiny: ScrutinyIntegration,
    time_reference: CounterUs<TIM2>,
) -> ! {
    let mut last_iteration_us = time_reference.now().ticks();
    let mut last_heartbeat_toggle_us = last_iteration_us;

    loop {
        // The counter wraps around, wrapping_sub gives the right difference across a wrap.
        let now_us = time_reference.now().ticks();
        let timestep_100ns = us_to_100ns(now_us.wrapping_sub(last_iteration_us));
        last_iteration_us = now_us;

        let heartbeat_half_period_us = APP.heartbeat_half_period_ms.get().saturating_mul(1000);
        if now_us.wrapping_sub(last_heartbeat_toggle_us) >= heartbeat_half_period_us {
            io.heartbeat_timing_pin.toggle();
            last_heartbeat_toggle_us = now_us;
        }
        update_io(&mut io);
        if let Some(accelerometer) = accelerometer.as_mut() {
            update_acceleration(accelerometer);
        }

        increment(&APP.main_loop_counter);
        scrutiny.process(timestep_100ns);
        LOOP_IDLE.process_with_time(timestep_100ns);
    }
}

/// Work done in the 1 kHz interrupt.
pub fn task_1khz() {
    increment(&APP.task_1khz_counter);
    LOOP_1KHZ.process();
}

/// Work done in the 10 kHz interrupt.
pub fn task_10khz() {
    increment(&APP.task_10khz_counter);
    LOOP_10KHZ.process();
}

fn update_io(io: &mut Io) {
    APP.user_button_pressed.set(io.user_button.is_high());
    io.led_green.set_state(PinState::from(APP.led_green_on.get()));
    io.led_orange.set_state(PinState::from(APP.led_orange_on.get()));
    io.led_red.set_state(PinState::from(APP.led_red_on.get()));
    io.led_blue.set_state(PinState::from(APP.led_blue_on.get()));
}

/// A failed read keeps the previous values. The next iteration tries again.
fn update_acceleration(accelerometer: &mut Accelerometer) {
    if let Ok(acceleration) = accelerometer.read() {
        APP.accel_x_g.set(acceleration.x);
        APP.accel_y_g.set(acceleration.y);
        APP.accel_z_g.set(acceleration.z);
    }
}

fn increment(counter: &VolatileCell<u32>) {
    counter.set(counter.get().wrapping_add(1));
}

/// Converts a duration in microseconds into a Scrutiny timestep (100ns units), saturated to the u32 range.
fn us_to_100ns(duration_us: u32) -> u32 {
    duration_us.saturating_mul(10)
}
