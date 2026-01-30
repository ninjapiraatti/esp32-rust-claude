# ESP32-C6 Rust Test Project

## Overview

Bare-metal Rust project for ESP32-C6 using esp-hal v1.0 (released October 2025). This is a `#![no_std]` embedded project targeting the RISC-V architecture.

**Important**: esp-hal v1.0 is newer than Claude's training data (May 2025). Always verify APIs against actual source code in `~/.cargo/registry/src/*/esp-hal-1.0.0/`.

## Target Hardware

- **Board**: ESP32-C6-DevKitC-1
- **Chip**: ESP32-C6
- **Architecture**: RISC-V (`riscv32imac-unknown-none-elf`)
- **Features**: WiFi, BLE, COEX (simultaneous WiFi+BLE)
- **Onboard RGB LED**: WS2812 on GPIO 8

### GPIO Reference (ESP32-C6-DevKitC-1)
| GPIO | Function | Notes |
|------|----------|-------|
| 8 | Onboard WS2812 LED | Active, directly addressable |
| 12-13 | USB D-/D+ | Used for USB-JTAG |
| 16-17 | UART0 TX/RX | Default serial |

## Key Dependencies

| Crate | Version | Purpose |
|-------|---------|---------|
| `esp-hal` | 1.0 | Hardware abstraction (unstable features enabled) |
| `esp-radio` | 0.17 | WiFi/BLE stack |
| `esp-rtos` | 0.2 | RTOS scheduler for radio operations |
| `bleps` | git | BLE peripheral stack (async) |
| `smoltcp` | 0.12 | TCP/IP stack |
| `esp-hal-smartled` | 0.17 | WS2812 LED driver via RMT |
| `smart-leds` | 0.4 | LED abstractions (RGB8, brightness) |

## Build Commands

```bash
cargo build              # Debug build
cargo build --release    # Release build (smaller, faster)
cargo run                # Build, flash, and monitor
cargo run --release      # Release build, flash, and monitor
```

### Faster Flashing
Edit `.cargo/config.toml` to increase baud rate:
```toml
runner = "espflash flash --monitor --chip esp32c6 -B 921600"
```

## Project Structure

```
src/
  bin/main.rs   # Entry point, #[no_main] #[no_std]
  lib.rs        # Library crate (currently empty)
docs/
  esp-hal-v1.0-reference.md  # API quick reference (esp-hal is newer than Claude's training)
build.rs        # Linker script setup and error handling hints
.cargo/config.toml  # Target, runner, rustflags
CLAUDE.md       # This file - project context for AI assistance
```

## Peripherals in Use

| Peripheral | Purpose | Notes |
|------------|---------|-------|
| **RMT channel 0** | WS2812 LED | 80 MHz clock for timing |
| **RNG** | Random numbers | True entropy when WiFi/BLE active |
| **GPIO8** | LED data line | Directly connected to WS2812 |
| **TIMG0** | esp-rtos scheduler | Timer group 0, timer 0 |
| **SW_INTERRUPT** | esp-rtos | Software interrupt 0 |
| **WIFI** | WiFi controller | Initialized but unused currently |
| **BT** | BLE controller | Initialized but unused currently |

### Available Peripherals (Not Yet Used)
- RMT channels 1-3 (channel 2-3 are RX only)
- TIMG1, systimer
- I2C, SPI, UART
- ADC1, ADC2
- GPIO 0-7, 9-11, 14-15, 18-23

## esp-hal v1.0 API Notes

### Initialization Pattern
```rust
let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
let peripherals = esp_hal::init(config);
```

### RNG
```rust
use esp_hal::rng::Rng;
let mut rng = Rng::new();  // No arguments in v1.0!
let value: u32 = rng.random();
```
- True entropy requires WiFi or BLE to be enabled
- For TRNG with ADC entropy: `TrngSource::new()` + `Trng::try_new()`

### RMT (Remote Control Peripheral)
```rust
use esp_hal::rmt::Rmt;
use esp_hal::time::Rate;
let rmt = Rmt::new(peripherals.RMT, Rate::from_mhz(80)).unwrap();
// channel0, channel1 = TX; channel2, channel3 = RX
```

### WS2812 LED (via esp-hal-smartled)
```rust
use esp_hal_smartled::{SmartLedsAdapter, smart_led_buffer};
use smart_leds::{RGB8, SmartLedsWrite, brightness};

let mut rmt_buffer = smart_led_buffer!(1);  // Buffer for N LEDs
let mut led = SmartLedsAdapter::new(rmt.channel0, peripherals.GPIO8, &mut rmt_buffer);

let color = RGB8::new(r, g, b);
led.write(brightness([color].into_iter(), 32)).unwrap();  // 32 = ~12.5% brightness
```

### Time and Delays
```rust
use esp_hal::time::{Duration, Instant, Rate};

// Busy-wait delay
let start = Instant::now();
while start.elapsed() < Duration::from_millis(500) {}

// Rate for peripheral clocks
Rate::from_mhz(80)
Rate::from_khz(400)
```

## Common Issues

### "this function takes 0 arguments"
Many esp-hal v1.0 constructors changed signatures. Check the actual source:
```bash
grep -n "pub fn new" ~/.cargo/registry/src/*/esp-hal-1.0.0/src/rng/mod.rs
```

### Linker errors about missing symbols
The `build.rs` provides hints. Common fixes:
- `_defmt_*` → Add `use defmt_rtt as _;`
- `_stack_start` → Missing `linkall.x` linker script
- `esp_rtos_*` → Initialize esp-rtos or provide scheduler
- `malloc/free` → Add `esp-alloc` with `compat` feature

### Large binary size
- WiFi/BLE stacks add significant size
- Use `--release` for smaller binaries
- Check with: `ls -lh target/riscv32imac-unknown-none-elf/release/`

## Memory Configuration

```rust
esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 65536);  // 64KB reclaimed
esp_alloc::heap_allocator!(size: 64 * 1024);  // 64KB standard
```
- COEX (WiFi+BLE simultaneous) requires extra heap
- Reclaimed RAM uses memory freed after WiFi/BLE init

## Toolchain

- Channel: stable
- Edition: 2024
- Minimum rust-version: 1.88
- Uses `-Zbuild-std` for custom `alloc` and `core`

## Clippy Configuration

Denied lints (see `.clippy.toml` and `main.rs`):
- `mem_forget` - esp_hal types may hold DMA buffers
- `large_stack_frames` - embedded has limited stack (allowed in main)

## Useful Resources

- esp-hal examples: https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.0.0/examples
- esp-hal docs: https://docs.esp-rs.org/esp-hal/
- ESP32-C6 datasheet: https://www.espressif.com/sites/default/files/documentation/esp32-c6_datasheet_en.pdf
- Local esp-hal source: `~/.cargo/registry/src/*/esp-hal-1.0.0/`
