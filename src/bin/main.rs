// =============================================================================
// ESP32-C6 Bare-Metal Rust Application
// =============================================================================
//
// This is a #![no_std] application, meaning it runs without the Rust standard
// library. On microcontrollers there's no operating system to provide std
// features like heap allocation, threads, or file I/O out of the box.

#![no_std]
// Tells the Rust compiler not to link the standard library. We're running on
// bare metal with no OS, so we can't use std. Instead we use `core` (always
// available) and optionally `alloc` (for heap allocation, which we set up
// manually below).

#![no_main]
// Disables the standard Rust entry point (fn main). In bare-metal, the entry
// point is defined by the hardware/bootloader. The #[main] attribute from
// esp_hal handles this for us, setting up the correct entry point for the
// ESP32-C6's RISC-V core.

#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
// Safety lint: esp_hal types often manage DMA (Direct Memory Access) buffers.
// If you mem::forget them, the buffer might be deallocated while the hardware
// is still using it, causing memory corruption or crashes.

#![deny(clippy::large_stack_frames)]
// Embedded systems have very limited stack space (typically 8-16 KB).
// This lint warns if a function allocates too much on the stack.
// We allow it specifically for main() below since that's often unavoidable.

// =============================================================================
// Imports
// =============================================================================

use esp_hal::clock::CpuClock;
// CpuClock configures the CPU frequency. ESP32-C6 can run at various speeds;
// CpuClock::max() gives us 160 MHz for maximum performance.

use esp_hal::main;
// The #[main] procedural macro that sets up the entry point for bare-metal
// execution. It handles the low-level startup code before our main() runs.

use esp_hal::rmt::Rmt;
// RMT (Remote Control) peripheral - originally designed for IR remotes, but
// perfect for driving WS2812/NeoPixel LEDs because it can generate precise
// timing pulses. The WS2812 protocol requires exact pulse widths (400ns/850ns)
// which the RMT peripheral can produce in hardware.

use esp_hal::rng::Rng;
// Hardware Random Number Generator. The ESP32-C6 has a true random number
// generator (TRNG) that uses physical noise sources. When WiFi or Bluetooth
// is active, it has even better entropy from the RF subsystem.

use esp_hal::time::{Duration, Instant, Rate};
// Time primitives for embedded:
// - Duration: represents a span of time (like std::time::Duration)
// - Instant: a point in time, used for measuring elapsed time
// - Rate: frequency specification (MHz, kHz, Hz) for peripheral clocks

use esp_hal::timer::timg::TimerGroup;
// Timer Group peripheral - ESP32-C6 has two timer groups (TIMG0, TIMG1),
// each containing hardware timers. We use TIMG0's timer for the esp-rtos
// scheduler which needs a timer for task scheduling.

use esp_hal_smartled::{SmartLedsAdapter, smart_led_buffer};
// High-level driver for addressable LEDs (WS2812, SK6812, etc.):
// - SmartLedsAdapter: wraps an RMT channel to speak the WS2812 protocol
// - smart_led_buffer!: macro to allocate the right-sized buffer for N LEDs

use esp_radio::ble::controller::BleConnector;
// BLE (Bluetooth Low Energy) controller from the esp-radio crate.
// Even though we're not actively using BLE in this demo, initializing it
// provides entropy to the hardware RNG for better random numbers.

use smart_leds::{RGB8, SmartLedsWrite, brightness};
// LED abstraction types from the smart-leds ecosystem:
// - RGB8: struct holding (r, g, b) as u8 values (0-255 each)
// - SmartLedsWrite: trait that SmartLedsAdapter implements for .write()
// - brightness: iterator adapter that scales RGB values by a factor (0-255)

// =============================================================================
// Panic Handler
// =============================================================================

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
// Required in #![no_std]: defines what happens when the code panics.
// In production you might want to:
// - Blink an LED in a specific pattern
// - Write to a debug UART
// - Save crash info to flash
// - Trigger a watchdog reset
// For now, we just hang forever. The `-> !` means this function never returns.

// =============================================================================
// Heap Allocator Declaration
// =============================================================================

extern crate alloc;
// Makes the `alloc` crate available, which provides heap-allocated types like
// Vec, Box, String, etc. The actual heap memory is set up by the
// esp_alloc::heap_allocator! macros in main().

// =============================================================================
// Bootloader Compatibility
// =============================================================================

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();
// The ESP32 uses a two-stage boot process. The ROM bootloader loads a second-
// stage bootloader from flash, which then loads our app. The app descriptor
// is a metadata struct at a known offset that tells the bootloader about our
// application (version, name, etc.).

// =============================================================================
// Main Entry Point
// =============================================================================

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
// Override the large_stack_frames lint for main(). The main function often
// needs larger stack allocations for initialization buffers, and since main()
// is at the bottom of the call stack, it's relatively safe.

#[main]
fn main() -> ! {
    // The -> ! return type means this function never returns (diverging).
    // Bare-metal main loops run forever; there's no OS to return to.

    // -------------------------------------------------------------------------
    // Hardware Initialization
    // -------------------------------------------------------------------------

    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    // Create a configuration with maximum CPU clock speed (160 MHz on ESP32-C6).
    // You could use lower speeds to save power in battery applications.

    let peripherals = esp_hal::init(config);
    // Initialize the ESP32-C6 hardware and get ownership of all peripherals.
    // This returns a struct containing every peripheral as a field (GPIO, SPI,
    // I2C, UART, timers, etc.). The ownership model ensures only one driver
    // can use each peripheral - Rust's type system prevents hardware conflicts.

    // -------------------------------------------------------------------------
    // Heap Memory Setup
    // -------------------------------------------------------------------------

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 65536);
    // Set up a 64KB heap in "reclaimed" RAM. This is memory that was used by
    // the WiFi/BLE initialization code but is no longer needed afterward.
    // Using it for heap is a clever way to maximize available memory.

    esp_alloc::heap_allocator!(size: 64 * 1024);
    // Set up another 64KB heap in regular RAM. COEX (simultaneous WiFi + BLE)
    // requires extra memory, so we allocate additional heap space.
    // Total heap: 128KB available for Vec, Box, String, etc.

    // -------------------------------------------------------------------------
    // RTOS Scheduler Setup
    // -------------------------------------------------------------------------

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    // Get Timer Group 0, which contains multiple hardware timers.
    // We'll use timer0 from this group for the RTOS scheduler.

    let sw_interrupt =
        esp_hal::interrupt::software::SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    // Software interrupts allow code to trigger interrupts programmatically.
    // The RTOS uses this to preempt tasks and switch contexts.

    esp_rtos::start(timg0.timer0, sw_interrupt.software_interrupt0);
    // Start the esp-rtos scheduler. This is required by esp-radio because the
    // WiFi/BLE stacks need an RTOS to handle their internal tasks (packet
    // processing, connection management, etc.). The timer generates periodic
    // interrupts for the scheduler tick.

    // -------------------------------------------------------------------------
    // Radio (WiFi/BLE) Initialization
    // -------------------------------------------------------------------------

    let radio_init = esp_radio::init().expect("Failed to initialize Wi-Fi/BLE controller");
    // Initialize the radio subsystem. This sets up the shared resources used
    // by both WiFi and Bluetooth. The radio hardware is shared between them,
    // so this common init must happen first.

    let (mut _wifi_controller, _interfaces) =
        esp_radio::wifi::new(&radio_init, peripherals.WIFI, Default::default())
            .expect("Failed to initialize Wi-Fi controller");
    // Initialize the WiFi controller. We're not actively using WiFi in this
    // demo (hence the underscore prefixes), but initializing it provides
    // entropy to the RNG. _interfaces would contain the network interface
    // for sending/receiving packets.

    let _connector = BleConnector::new(&radio_init, peripherals.BT, Default::default());
    // Initialize the BLE controller. Like WiFi, we're not actively using it,
    // but having it initialized improves RNG entropy. The connector would
    // normally be used to set up BLE advertising, connections, etc.

    // -------------------------------------------------------------------------
    // Random Number Generator
    // -------------------------------------------------------------------------

    let rng = Rng::new();
    // Create a handle to the hardware RNG. Note: no arguments in esp-hal v1.0!
    // The ESP32-C6's RNG produces true random numbers (not pseudo-random) when
    // WiFi or BLE is active, because the RF subsystem provides physical entropy.
    // Since we initialized both above, our random numbers are cryptographically
    // strong.

    // -------------------------------------------------------------------------
    // RMT Peripheral for LED Control
    // -------------------------------------------------------------------------

    let rmt = Rmt::new(peripherals.RMT, Rate::from_mhz(80)).unwrap();
    // Initialize the RMT (Remote Control) peripheral at 80 MHz.
    // RMT can generate precise pulse sequences in hardware, which is exactly
    // what WS2812 LEDs need. At 80 MHz, each RMT tick is 12.5 nanoseconds,
    // giving us fine-grained control over pulse timing.
    // The RMT has 4 channels: channel0-1 for TX, channel2-3 for RX.

    let mut rmt_buffer = smart_led_buffer!(1);
    // Allocate a buffer sized for 1 LED. Each WS2812 LED needs 24 bits (8 per
    // color channel), and each bit becomes multiple RMT pulses. This macro
    // calculates the correct buffer size automatically.

    let mut led = SmartLedsAdapter::new(rmt.channel0, peripherals.GPIO8, &mut rmt_buffer);
    // Create the LED driver:
    // - rmt.channel0: use RMT channel 0 for transmission
    // - GPIO8: the data pin connected to the WS2812 (onboard LED on DevKitC-1)
    // - rmt_buffer: working memory for building the pulse sequence
    // The adapter implements SmartLedsWrite, so we can use .write() to send colors.

    // -------------------------------------------------------------------------
    // Main Loop
    // -------------------------------------------------------------------------

    loop {
        // Generate a random 32-bit value
        let random_value = rng.random();
        // Returns a u32 with 32 random bits. We'll extract 3 bytes for RGB.

        // Extract RGB components from the random value
        let color = RGB8::new(
            (random_value & 0xFF) as u8,         // Bits 0-7: Red
            ((random_value >> 8) & 0xFF) as u8,  // Bits 8-15: Green
            ((random_value >> 16) & 0xFF) as u8, // Bits 16-23: Blue
        );
        // We mask with 0xFF to get the lowest 8 bits, then shift right to
        // access higher bytes. This gives us 3 independent random color values
        // from a single RNG call (more efficient than 3 separate calls).

        // Send the color to the LED with brightness limiting
        led.write(brightness([color].into_iter(), 4)).unwrap();
        // Breaking this down:
        // - [color]: create a 1-element array
        // - .into_iter(): convert to iterator (SmartLedsWrite expects an iterator)
        // - brightness(..., 4): scale all RGB values by 4/255 (~1.6% brightness)
        // - .write(): transmit the color data via RMT to the WS2812
        // - .unwrap(): panic if write fails (shouldn't happen for a single LED)
        //
        // The brightness() wrapper is important because:
        // 1. WS2812 LEDs at full brightness can draw significant current
        // 2. Full brightness white is painfully bright to look at directly
        // 3. Lower brightness is better for debugging/development

        // Wait 500 milliseconds before the next color change
        let delay_start = Instant::now();
        // Capture the current time

        while delay_start.elapsed() < Duration::from_millis(500) {}
        // Busy-wait until 500ms have passed. This is a simple but CPU-intensive
        // way to delay. For power efficiency, you'd want to use a timer
        // interrupt or put the CPU to sleep. But for a simple demo, this works.
        // The loop will run at approximately 2 Hz (2 color changes per second).
    }
}
