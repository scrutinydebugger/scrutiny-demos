//    app.rs
//!        The application: main loop and the work done in each periodic interrupt
//
//   - License : MIT - See LICENSE file
//   - Project : Scrutiny Debugger (github.com/scrutinydebugger/scrutiny-demos)
//
//!    Copyright (c) 2026 Scrutiny Debugger

use embassy_futures::yield_now;
use embassy_stm32::gpio::{Input, Output};
use embassy_time::Instant;

use crate::scrutiny_integration::{LOOP_1KHZ, LOOP_10KHZ, LOOP_IDLE, ScrutinyIntegration};
use crate::volatile_cell::VolatileCell;

#[unsafe(no_mangle)]
pub static APP: App = App::new();

/// I/Os of the STM32F411 Discovery board used by this demo.
pub struct Io {
    pub user_button: Input<'static>,
    pub led_green: Output<'static>,
    pub led_orange: Output<'static>,
    pub led_red: Output<'static>,
    pub led_blue: Output<'static>,
}

pub struct App {
    /// Iteration count of each loop.
    main_loop_counter: VolatileCell<u32>,
    task_1khz_counter: VolatileCell<u32>,
    task_10khz_counter: VolatileCell<u32>,

    /// Half period of the green LED heartbeat. Can be changed with Scrutiny.
    led_blink_half_period_ms: VolatileCell<u32>,

    /// State of the I/Os of the board. Outputs can be changed with Scrutiny.
    user_button_pressed: VolatileCell<bool>,
    led_orange_on: VolatileCell<bool>,
    led_red_on: VolatileCell<bool>,
    led_blue_on: VolatileCell<bool>,
}

impl App {
    const fn new() -> Self {
        Self {
            main_loop_counter: VolatileCell::new(0),
            task_1khz_counter: VolatileCell::new(0),
            task_10khz_counter: VolatileCell::new(0),
            led_blink_half_period_ms: VolatileCell::new(500),
            user_button_pressed: VolatileCell::new(false),
            led_orange_on: VolatileCell::new(false),
            led_red_on: VolatileCell::new(false),
            led_blue_on: VolatileCell::new(false),
        }
    }

    /// The main loop. Runs as fast as possible and yields to the USB tasks on every iteration.
    pub async fn run_main_loop(&self, mut io: Io, mut scrutiny: ScrutinyIntegration) -> ! {
        let mut last_iteration = Instant::now();
        let mut last_led_toggle = last_iteration;

        loop {
            let now = Instant::now();
            let timestep_100ns = us_to_100ns(now.duration_since(last_iteration).as_micros());
            last_iteration = now;

            let led_half_period_ms = u64::from(self.led_blink_half_period_ms.get());
            if now.duration_since(last_led_toggle).as_millis() >= led_half_period_ms {
                io.led_green.toggle();
                last_led_toggle = now;
            }
            self.update_io(&mut io);

            self.main_loop_counter.set(self.main_loop_counter.get().wrapping_add(1));
            scrutiny.process(timestep_100ns);
            LOOP_IDLE.process_with_time(timestep_100ns);

            yield_now().await;
        }
    }

    /// Work done in the 1 kHz interrupt.
    pub fn task_1khz(&self) {
        self.task_1khz_counter.set(self.task_1khz_counter.get().wrapping_add(1));
        LOOP_1KHZ.process();
    }

    /// Work done in the 10 kHz interrupt.
    pub fn task_10khz(&self) {
        self.task_10khz_counter.set(self.task_10khz_counter.get().wrapping_add(1));
        LOOP_10KHZ.process();
    }

    fn update_io(&self, io: &mut Io) {
        self.user_button_pressed.set(io.user_button.is_high());
        io.led_orange.set_level(self.led_orange_on.get().into());
        io.led_red.set_level(self.led_red_on.get().into());
        io.led_blue.set_level(self.led_blue_on.get().into());
    }
}

/// Converts a duration in microseconds into a Scrutiny timestep (100ns units), saturated to the u32 range.
fn us_to_100ns(duration_us: u64) -> u32 {
    let timestep = duration_us.saturating_mul(10);
    u32::try_from(timestep).unwrap_or(u32::MAX)
}
