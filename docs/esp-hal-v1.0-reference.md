# esp-hal v1.0 Quick Reference

Reference for esp-hal v1.0 APIs on ESP32-C6. This file exists because esp-hal v1.0 (Oct 2025) is newer than Claude's training data.

## Crate Structure

```
esp-hal 1.0
├── clock        # CpuClock configuration
├── gpio         # GPIO pins, Input, Output, Level
├── interrupt    # Interrupt handlers, software interrupts
├── rmt          # Remote Control peripheral (LED strips, IR)
├── rng          # Random number generation
├── spi          # SPI master/slave
├── i2c          # I2C master
├── uart         # UART serial
├── timer        # Hardware timers (timg, systimer)
├── time         # Duration, Instant, Rate
└── peripherals  # Peripheral singletons
```

## Initialization

```rust
use esp_hal::clock::CpuClock;

// Standard init with max CPU clock
let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
let peripherals = esp_hal::init(config);

// peripherals now owns all hardware peripherals as singletons
// Move them to drivers as needed
```

## GPIO

```rust
use esp_hal::gpio::{Input, Output, Level, Pull};

// Output pin
let mut led = Output::new(peripherals.GPIO8, Level::Low);
led.set_high();
led.set_low();
led.toggle();

// Input pin with pull-up
let button = Input::new(peripherals.GPIO9, Pull::Up);
if button.is_high() { /* pressed */ }
```

## RMT (Remote Control)

Used for precise timing signals (WS2812, IR remote, etc.)

```rust
use esp_hal::rmt::Rmt;
use esp_hal::time::Rate;

// Initialize at 80 MHz (required for WS2812 timing)
let rmt = Rmt::new(peripherals.RMT, Rate::from_mhz(80)).unwrap();

// Channels:
// - channel0, channel1: TX only
// - channel2, channel3: RX only
let tx_channel = rmt.channel0;
```

### With esp-hal-smartled (WS2812)

```rust
use esp_hal_smartled::{SmartLedsAdapter, smart_led_buffer};
use smart_leds::{RGB8, SmartLedsWrite, brightness};

let mut buffer = smart_led_buffer!(NUM_LEDS);
let mut led = SmartLedsAdapter::new(rmt.channel0, peripherals.GPIO8, &mut buffer);

// Single color
let color = RGB8::new(255, 0, 0);  // Red
led.write([color].into_iter()).unwrap();

// With brightness control (0-255)
led.write(brightness([color].into_iter(), 32)).unwrap();

// Multiple LEDs
let colors = [RGB8::new(255,0,0), RGB8::new(0,255,0), RGB8::new(0,0,255)];
led.write(colors.into_iter()).unwrap();
```

## RNG (Random Number Generator)

```rust
use esp_hal::rng::Rng;

let mut rng = Rng::new();  // NOTE: No arguments!
let random_u32: u32 = rng.random();

// Fill buffer with random bytes
let mut buf = [0u8; 16];
rng.read(&mut buf);
```

**Important**: RNG produces true random numbers only when WiFi or BLE is enabled. Otherwise it's pseudo-random.

### TRNG (True RNG with ADC)

```rust
use esp_hal::rng::{TrngSource, Trng};

// Uses ADC for entropy (doesn't require WiFi/BLE)
let trng_source = TrngSource::new(peripherals.RNG, peripherals.ADC1.reborrow());
let trng = Trng::try_new().unwrap();
let true_random = trng.random();
```

## Time

```rust
use esp_hal::time::{Duration, Instant, Rate};

// Busy-wait delay
let start = Instant::now();
while start.elapsed() < Duration::from_millis(100) {}

// Duration constructors
Duration::from_secs(1)
Duration::from_millis(500)
Duration::from_micros(100)

// Rate (for peripheral clocks)
Rate::from_mhz(80)
Rate::from_khz(400)
Rate::from_hz(9600)
```

## Timers

```rust
use esp_hal::timer::timg::TimerGroup;

let timg0 = TimerGroup::new(peripherals.TIMG0);
let timer = timg0.timer0;

// Often used with esp-rtos
esp_rtos::start(timer, software_interrupt);
```

## Software Interrupts

```rust
use esp_hal::interrupt::software::SoftwareInterruptControl;

let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
// sw_int.software_interrupt0, software_interrupt1, etc.
```

## I2C

```rust
use esp_hal::i2c::master::I2c;
use esp_hal::time::Rate;

let i2c = I2c::new(
    peripherals.I2C0,
    peripherals.GPIO6,  // SDA
    peripherals.GPIO7,  // SCL
    Rate::from_khz(400),
).unwrap();

// Read/write operations
let mut buf = [0u8; 2];
i2c.write_read(0x48, &[0x00], &mut buf).unwrap();
```

## SPI

```rust
use esp_hal::spi::master::Spi;
use esp_hal::spi::Mode;
use esp_hal::time::Rate;

let spi = Spi::new(
    peripherals.SPI2,
    Rate::from_mhz(10),
    Mode::Mode0,
)
.with_sck(peripherals.GPIO4)
.with_mosi(peripherals.GPIO5)
.with_miso(peripherals.GPIO6);
```

## UART

```rust
use esp_hal::uart::Uart;
use esp_hal::uart::config::Config;

let uart = Uart::new(
    peripherals.UART1,
    peripherals.GPIO16,  // RX
    peripherals.GPIO17,  // TX
).unwrap();
```

## Heap Allocation

```rust
extern crate alloc;

// Standard heap
esp_alloc::heap_allocator!(size: 65536);

// Reclaimed RAM (memory freed after radio init)
esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 65536);
```

## Common Patterns

### Entry Point

```rust
#![no_std]
#![no_main]

use esp_hal::main;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[main]
fn main() -> ! {
    // init code
    loop {
        // main loop
    }
}
```

### esp-idf Bootloader Compatibility

```rust
esp_bootloader_esp_idf::esp_app_desc!();
```

## API Verification

When in doubt, check the actual source:

```bash
# Find function signatures
grep -n "pub fn new" ~/.cargo/registry/src/*/esp-hal-1.0.0/src/rng/mod.rs

# Browse module
ls ~/.cargo/registry/src/*/esp-hal-1.0.0/src/

# Check examples
# https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.0.0/examples
```
