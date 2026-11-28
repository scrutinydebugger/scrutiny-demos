# STM32F4 Rust Bare Metal Demo

This project demonstrates the integration of Scrutiny on an STM32F411 Discovery board in Rust, using [scrutiny-embedded-rust](https://github.com/scrutinydebugger/scrutiny-embedded-rust).
It is a bare metal application, without async runtime: a main loop and two timer interrupts. It uses [stm32f4xx-hal](https://github.com/stm32-rs/stm32f4xx-hal), builds with Cargo and flashes with [probe-rs](https://probe.rs).
See ``stm32f4_rust_embassy`` for the same demo built on the Embassy framework.

The application is a base application meant to be expanded. It exposes the onboard LEDs, the user button, the onboard accelerometer and the iteration count of each loop
in global variables. Aliases are added on top of these, making them accessible through Scrutiny with user-friendly paths such as ``/IO/Output/LED Red (LD5)``

Communication is handled via a USB virtual serial port (CDC-ACM) exposed on the user USB connector (CN5) using ``usb-device`` and ``usbd-serial``. The serial configuration on the host machine is ignored.

Connection parameters:
 - **Port** : &lt;port name&gt;
 - **Baudrate** : Any
 - **Stop Bit** : Any
 - **Data Bit** : Any
 - **Parity** : Any

## Architecture

| File                            | Content                                                                                         |
|---------------------------------|-------------------------------------------------------------------------------------------------|
| ``src/main.rs``                 | Clock tree configuration and initialization of every module                                     |
| ``src/app.rs``                  | The application: variables shared with Scrutiny, main loop and work done in each interrupt      |
| ``src/scrutiny_integration.rs`` | Scrutiny configuration, loop handlers and bridge between the USB serial port and the main handler |
| ``src/usb_serial.rs``           | USB CDC-ACM device serviced by the OTG_FS interrupt                                             |
| ``src/accelerometer.rs``        | Driver for the accelerometer of the LSM303 e-compass, on I2C1                                   |
| ``src/timer_isr.rs``            | Hardware timers generating the periodic interrupts                                              |
| ``src/volatile_cell.rs``        | Cell read and written with volatile accesses, for variables that can be changed by the debugger |
| ``xtask/src/main.rs``           | Build tasks: build with Scrutiny post build steps, flash                                        |
| ``memory.x``, ``build.rs``      | Memory layout of the STM32F411VE given to the ``cortex-m-rt`` linker script                     |

The USB stack runs in the OTG_FS interrupt (priority 3, below the timer interrupts). It exchanges data with the main loop through two lock free byte queues (``heapless::spsc``),
so the USB traffic does not depend on the speed of the main loop and the main loop never masks the interrupts. After queuing data to send, the main loop triggers the OTG_FS interrupt by software.

Each interrupt owns its timer and its timing pin. They are handed over from ``main()`` once, then the interrupts never take a lock,
so the 10KHz interrupt can always preempt the 1KHz interrupt. Only the variables shared with Scrutiny live in the global ``APP``.

## Timings

TIM2 runs as a free running 32 bits counter at 1 MHz and is used as a time reference for Scrutiny with microsecond precision.

| Loop          | Source                    | Scrutiny loop handler     | Interrupt priority |
|---------------|---------------------------|---------------------------|--------------------|
| 10KHz         | TIM4 update interrupt     | Fixed frequency (10 kHz)  | 1 (highest)        |
| 1KHz          | TIM3 update interrupt     | Fixed frequency (1 kHz)   | 2                  |
| Idle          | Main loop (thread mode)   | Variable frequency        | -                  |

The timings can be checked with a scope on these outputs:

| Pin   | Signal                                                                                   |
|-------|------------------------------------------------------------------------------------------|
| PC7   | High while the 1KHz interrupt runs. Period and execution time of the interrupt           |
| PC6   | High while the 10KHz interrupt runs. Period and execution time of the interrupt          |
| PC9   | Heartbeat toggled in the main loop. 1 sec period with the default half period (500 ms)   |

## Variables exposed to Scrutiny

The variables are members of the global ``APP`` in ``src/app.rs``. The members are ``VolatileCell`` (``src/volatile_cell.rs``), so the program always sees a value written by the debugger.

| Alias                                     | Variable                                    | Access     |
|-------------------------------------------|---------------------------------------------|------------|
| ``/Counters/Main loop``                   | ``app::APP.main_loop_counter``              | Read       |
| ``/Counters/Task 1KHz``                   | ``app::APP.task_1khz_counter``              | Read       |
| ``/Counters/Task 10KHz``                  | ``app::APP.task_10khz_counter``             | Read       |
| ``/IO/Input/User button``                 | ``app::APP.user_button_pressed``            | Read       |
| ``/IO/Output/LED Green (LD4)``            | ``app::APP.led_green_on``                   | Read/Write |
| ``/IO/Output/LED Orange (LD3)``           | ``app::APP.led_orange_on``                  | Read/Write |
| ``/IO/Output/LED Red (LD5)``              | ``app::APP.led_red_on``                     | Read/Write |
| ``/IO/Output/LED Blue (LD6)``             | ``app::APP.led_blue_on``                    | Read/Write |
| ``/Heartbeat/Half period (ms)``           | ``app::APP.heartbeat_half_period_ms``       | Read/Write |
| ``/IMU/Accel_X (G)``                      | ``app::APP.accel_x_g``                      | Read       |
| ``/IMU/Accel_Y (G)``                      | ``app::APP.accel_y_g``                      | Read       |
| ``/IMU/Accel_Z (G)``                      | ``app::APP.accel_z_g``                      | Read       |

The accelerometer of the LSM303 e-compass is read on I2C1 (SCL: PB6, SDA: PB9) at 100 kHz with the configuration of the ST BSP used by the C demo:
400 Hz output data rate, +/-4 g full scale, high resolution, axes rotated to match the orientation of the board.
It is read once per iteration of the main loop with a blocking I2C transfer, which slows down the main loop. If the accelerometer does not answer at startup, the values stay at 0.

## Required hardware

- [STM32F411 Discovery board](https://www.st.com/en/evaluation-tools/32f411ediscovery.html)
- 2x USB Cables  (ST-Link for power & flashing, user USB for communication)

## Required software

- Rust (stable) through ``rustup``. The ``thumbv7em-none-eabihf`` target is installed automatically from ``rust-toolchain.toml``
- [probe-rs](https://probe.rs) : ``cargo install probe-rs-tools --locked``
- Scrutiny (``scrutiny`` in the PATH) for the post build steps

## Prebuilt binary

The prebuilt binary (ready to be flashed) and the Scrutiny Firmware File (.sfd) to be loaded onto the server can be found in the ``./prebuilt`` directory.

## Building

```bash
cargo xtask build
```

This builds the firmware in release mode and runs the Scrutiny post build steps. The outputs are in ``target/thumbv7em-none-eabihf/release``:
 - ``stm32f4_rust_demo_tagged.elf`` : The firmware to flash, with the firmware ID injected
 - ``stm32f4_rust_demo.sfd`` : The Scrutiny Firmware Description to install on the server with ``scrutiny install-sfd``

The release profile keeps the debug symbols (``debug = 2``) as they are needed to generate the SFD. They are not flashed on the device.
DWARF v4 is forced in ``.cargo/config.toml``.

A plain ``cargo build --release`` only builds the firmware, without the post build steps.

### Build tasks (xtask)

The build tasks are implemented in Rust in the ``xtask`` crate, following the [cargo-xtask](https://github.com/matklad/cargo-xtask) convention.
They only require Cargo and work on every platform. ``cargo xtask`` is an alias defined in ``.cargo/config.toml`` that runs the ``xtask`` crate on the host.
The ``xtask`` crate invokes the ``scrutiny`` and ``probe-rs`` command line tools.

## Flashing

```bash
cargo xtask flash
```

Flashing does not rebuild. Run ``cargo xtask build`` first.

> [!IMPORTANT]
> Always flash the ``_tagged`` firmware. The untagged firmware does not have a firmware ID matching the SFD and the server will not recognize it.
> For this reason, ``cargo run`` is not configured.

If the firmware does not start after flashing (no USB serial port on the host), the ST-Link may be keeping the CPU halted. Power cycle the board.

On Linux, probe-rs needs access to the ST-Link USB device. See the [probe-rs setup guide](https://probe.rs/docs/getting-started/probe-setup/) for the udev rules.
