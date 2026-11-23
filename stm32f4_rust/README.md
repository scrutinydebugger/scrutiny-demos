# STM32F4 Rust Demo

This project demonstrates the integration of Scrutiny on an STM32F411 Discovery board in Rust, using [scrutiny-embedded-rust](https://github.com/scrutinydebugger/scrutiny-embedded-rust).
It runs on the [Embassy](https://embassy.dev) framework, builds with Cargo and flashes with [probe-rs](https://probe.rs).

The application is a base application meant to be expanded. It exposes the onboard LEDs, the user button and the iteration count of each loop
in global variables. Aliases are added on top of these, making them accessible through Scrutiny with user-friendly paths such as ``/IO/Output/LED Red (LD5)``

Communication is handled via a USB virtual serial port (CDC-ACM) exposed on the user USB connector (CN5) using ``embassy-usb``. The serial configuration on the host machine is ignored.

Connection parameters:
 - **Port** : &lt;port name&gt;
 - **Baudrate** : Any
 - **Stop Bit** : Any
 - **Data Bit** : Any
 - **Parity** : Any

## Architecture

| File                          | Content                                                                                           |
|-------------------------------|---------------------------------------------------------------------------------------------------|
| ``src/main.rs``               | Clock tree configuration and initialization of every module                                       |
| ``src/app.rs``                | The application: main loop, work done in each interrupt and variables exposed to Scrutiny         |
| ``src/scrutiny_integration.rs`` | Scrutiny configuration, loop handlers and bridge between the USB serial port and the main handler |
| ``src/usb_serial.rs``         | USB CDC-ACM device running in Embassy async tasks                                                 |
| ``src/timer_isr.rs``          | Hardware timers generating the periodic interrupts                                                |
| ``src/volatile_cell.rs``      | Cell read and written with volatile accesses, for variables that can be changed by the debugger   |
| ``xtask/src/main.rs``         | Build tasks: build with Scrutiny post build steps, flash                                          |

The USB stack runs in async tasks. It exchanges data with the main loop through two byte FIFOs (``embassy_sync::pipe::Pipe``) so that the main loop never blocks.
The main loop runs as fast as possible and yields to the USB tasks once per iteration.

``scrutiny-embedded-rust`` is fetched from GitHub by Cargo (see ``Cargo.toml``).

## Timings

TIM2 is used by the Embassy time driver at 1 MHz (``embassy-time``, feature ``tick-hz-1_000_000``) and is used as a time reference for Scrutiny with microsecond precision.

| Loop          | Source                    | Scrutiny loop handler     | Interrupt priority |
|---------------|---------------------------|---------------------------|--------------------|
| 10KHz         | TIM4 update interrupt     | Fixed frequency (10 kHz)  | 1 (highest)        |
| 1KHz          | TIM3 update interrupt     | Fixed frequency (1 kHz)   | 2                  |
| Idle          | Main loop (thread mode)   | Variable frequency        | -                  |

The periodic tasks are plain interrupt handlers rather than async tasks to get the lowest possible jitter on the embedded graphs.

## Variables exposed to Scrutiny

Rust mangles the symbol names with a hash that depends on the compiler and on the crate metadata. To keep the alias paths stable across builds,
the variables are members of the global ``APP`` in ``src/app.rs``, declared with ``#[unsafe(no_mangle)]``. This also prevents the optimizer from removing the variables that are only written by the debugger.

The members are ``VolatileCell`` (``src/volatile_cell.rs``), so the program always sees a value written by the debugger. In the varmap, the value of a member is found under ``APP/<member>/value/value``.

| Alias                                     | Variable                                    | Access     |
|-------------------------------------------|---------------------------------------------|------------|
| ``/Counters/Main loop``                   | ``app::APP.main_loop_counter``              | Read       |
| ``/Counters/Task 1KHz``                   | ``app::APP.task_1khz_counter``              | Read       |
| ``/Counters/Task 10KHz``                  | ``app::APP.task_10khz_counter``             | Read       |
| ``/IO/Input/User button``                 | ``app::APP.user_button_pressed``            | Read       |
| ``/IO/Output/LED Orange (LD3)``           | ``app::APP.led_orange_on``                  | Read/Write |
| ``/IO/Output/LED Red (LD5)``              | ``app::APP.led_red_on``                     | Read/Write |
| ``/IO/Output/LED Blue (LD6)``             | ``app::APP.led_blue_on``                    | Read/Write |
| ``/Heartbeat/Green LED half period (ms)`` | ``app::APP.led_blink_half_period_ms``       | Read/Write |

The green LED (LD4) blinks in the main loop as a heartbeat.

## Required hardware

- [STM32F411 Discovery board](https://www.st.com/en/evaluation-tools/32f411ediscovery.html)
- 2x USB Cables  (ST-Link for power & flashing, user USB for communication)

## Required software

- Rust (stable) through ``rustup``. The ``thumbv7em-none-eabihf`` target is installed automatically from ``rust-toolchain.toml``
- [probe-rs](https://probe.rs) : ``cargo install probe-rs-tools --locked``
- Scrutiny (``scrutiny`` in the PATH) for the post build steps

## Prebuilt binary

The prebuilt binary (ready to be flashed) and the Scrutiny Firmware File (.sfd) to be loaded onto the server can be found in the ``./prebuilt`` directory.
The debug symbols have been stripped from the prebuilt ``.elf`` file as they are only required to generate the ``.sfd``.

## Building

```bash
cargo xtask build
```

This builds the firmware in release mode and runs the Scrutiny post build steps. The outputs are in ``target/thumbv7em-none-eabihf/release``:
 - ``stm32f4_rust_demo_tagged.elf`` : The firmware to flash, with the firmware ID injected
 - ``stm32f4_rust_demo.sfd`` : The Scrutiny Firmware Description to install on the server with ``scrutiny install-sfd``

The release profile keeps the debug symbols (``debug = 2``) as they are needed to generate the SFD. They are not flashed on the device.
DWARF v4 is forced in ``.cargo/config.toml``.

The post build step reports errors for some Embassy internal variables that cannot be parsed. They are skipped and do not affect the demo.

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

To see the ``defmt`` logs, attach to the running firmware with ``probe-rs attach --chip STM32F411VETx target/thumbv7em-none-eabihf/release/stm32f4_rust_demo_tagged.elf``

On Linux, probe-rs needs access to the ST-Link USB device. See the [probe-rs setup guide](https://probe.rs/docs/getting-started/probe-setup/) for the udev rules.
