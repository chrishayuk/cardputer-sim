# Writing a Cardputer app

This is the authoring guide for the `cardputer` crate. Your app is a normal Cargo binary that depends on `cardputer`, with one `firmware` function that takes a `Platform` and runs forever. The same source compiles for the simulator today and (once the device backend lands) flashes to the real Cardputer with one flag.

## Quickstart

```bash
cargo new my-cardputer-app
cd my-cardputer-app
```

`Cargo.toml`:

```toml
[features]
default = ["sim"]
sim = ["cardputer/sim"]
device = ["cardputer/device", "dep:esp-hal", "dep:esp-backtrace"]

[dependencies]
cardputer = { git = "https://github.com/chrishayuk/cardputer-sim", default-features = false }

# Direct esp-hal/esp-backtrace deps under `device` are required because their
# proc-macros emit absolute paths; the umbrella crate can't hide that today.
esp-hal = { version = "0.23", features = ["esp32s3"], optional = true }
esp-backtrace = { version = "0.15", features = [
    "esp32s3", "panic-handler", "exception-handler", "println",
], optional = true }
```

`src/main.rs` — the whole app, identical body for both targets:

```rust
#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

use cardputer::prelude::*;

#[cfg(feature = "device")]
use esp_backtrace as _;

#[cfg(feature = "device")]
#[esp_hal::main]
fn main() -> ! { cardputer::run_device(firmware) }

#[cfg(not(feature = "device"))]
fn main() -> std::process::ExitCode { cardputer::run(firmware) }

fn firmware(p: Platform) {
    p.display.fill(Color::BLACK);
    p.display.draw_text(40, 50, "Hello, Cardputer!", Color::WHITE);
    loop {
        let ev = p.keyboard.poll();
        if ev.escape { return; }
        p.time.delay_ms(16);
    }
}
```

Run it on the simulator:

```bash
cargo run
```

A 240×135 window opens, scaled 4×. `Esc` quits.

Flash it to the device (after [setting up the toolchain](#device-toolchain-setup)):

```bash
cargo +esp flash -p my-cardputer-app
```

That uses the workspace `flash` alias (defined in `.cargo/config.toml`) which expands to `cargo run --release --no-default-features --features device --target xtensa-esp32s3-none-elf -Z build-std=alloc,core`. The `+esp` selects the Xtensa Rust toolchain; the configured runner is `espflash flash --monitor`, so the binary is flashed and serial output starts streaming.

For a richer template with cursor blinking and a beep on Enter, copy [`examples/rust-app-quickstart`](../examples/rust-app-quickstart). For more involved templates, see:

- [`rust-clock`](../examples/rust-clock) — stopwatch UI, exercises `Time` + text rendering.
- [`rust-piano`](../examples/rust-piano) — chromatic piano on the keyboard, exercises `Keyboard` + `Speaker` + `Led`.
- [`rust-snake`](../examples/rust-snake) — classic snake on a 30×15 grid with food + score + game-over, exercises a full event loop with deterministic state.

Every demo above builds for both the sim and the device with the same source — the `Makefile` has shortcuts: `make snake`, `make flash APP=rust-snake`, etc.

## The `Platform` handle

`Platform` is a struct of trait-object handles, one per peripheral. You read it the way the example does: `p.display.fill(...)`, `p.keyboard.poll()`, `p.time.delay_ms(...)`. No generics in user code, no feature flags — the field types resolve to the simulator or the device at compile time depending on which Cargo feature is active.

Available handles (the trait surface is in [`cardputer-hal/src/traits.rs`](../crates/cardputer-hal/src/traits.rs)):

| Handle | Trait | Always available? |
|---|---|---|
| `p.display` | `Display` | yes |
| `p.keyboard` | `Keyboard` | yes |
| `p.time` | `Time` | yes |
| `p.led` | `Led` | yes |
| `p.btn_a` | `BtnA` (G0 side button) | yes |
| `p.sd` | `Sd` (returns `Unmounted` if no `--sd-mount`) | yes |
| `p.ir` | `Ir` | yes |
| `p.speaker` | `Speaker` | yes |
| `p.mic` | `Mic` (samples only flow with `--mic`) | yes |
| `p.wifi` | `Wifi` | yes |
| `p.imu` | `Imu` | `Option` — `Some` only on Cardputer-Adv |
| `p.audio_codec` | `AudioCodec` | `Option` — Adv only |
| `p.jack` | `Jack` (headphone detection) | `Option` — Adv only |

`p.board` is the `Board` enum (`Original` / `Adv`) so your firmware can branch on hardware.

## The display

```rust
p.display.fill(Color::BLACK);
p.display.fill_rect(0, 0, 240, 14, Color::rgb(0xFF, 0x80, 0x10));
p.display.draw_text(4, 3, "title bar", Color::BLACK);
```

Origin is top-left. `DISPLAY_WIDTH = 240`, `DISPLAY_HEIGHT = 135`. The text font is 6×10 (`embedded-graphics` `FONT_6X10`). `Color::WHITE`/`BLACK`/`RED`/`GREEN`/`BLUE`/`YELLOW`/`CYAN`/`MAGENTA` are predefined; for anything else, `Color::rgb(r, g, b)`.

## Keyboard

```rust
let ev: KeyEvents = p.keyboard.poll();
if ev.escape { return; }
for c in &ev.chars { /* a char was typed */ }
if ev.backspace { /* backspace pressed */ }
if ev.enter { /* enter pressed */ }
// modifier state at poll time:
if ev.shift { ... }
if ev.fn_   { ... }   // Cardputer Fn key, bound to F1 in the sim
```

`KeyEvents` exposes `chars`, `enter`, `backspace`, `tab`, `space`, `escape`, the arrow keys, and the modifier flags. `ev.any_event()` is a shortcut for "did anything happen this poll".

## CLI flags

`cardputer::run(firmware)` parses these from your binary's argv automatically:

```
--board <cardputer|cardputer-adv>   Board profile (default: cardputer)
--sd-mount <dir>                    Host dir backing the virtual SD card
--script-port <port>                Bind scripting socket on 127.0.0.1:<port>
--fifo-overflow <drop-oldest|drop-newest>
--mic                               Open host microphone for SimMic input
-h, --help                          Print help
```

So `cargo run -- --board=cardputer-adv` boots the Adv variant with the IMU / codec / jack handles populated.

If you need a custom CLI, skip `run()` and call `cardputer::run_with(cfg, firmware)` with your own `SimRunConfig`.

## Device toolchain setup

The Cardputer runs an ESP32-S3, which uses the Xtensa LX7 architecture. Xtensa isn't a standard rustc target — you need a separate Rust toolchain (`esp`) managed by `espup`.

```bash
cargo install espup espflash
espup install
source ~/export-esp.sh    # adds LIBCLANG_PATH + xtensa-esp-elf to PATH
```

`source ~/export-esp.sh` has to run **once per shell session** before any `cargo +esp …` invocation. Most people put it in their shell rc.

## Deploying to the device

The flow:

```bash
source ~/export-esp.sh
cargo +esp flash -p my-app
```

`+esp` is the toolchain selector (handled by rustup before cargo sees it). `flash` is the workspace alias that fills in the long target/feature flags and uses `espflash flash --monitor` as the cargo runner — so the binary is flashed and serial output starts streaming in the same command.

**Current status (skeleton):** the device backend is wired end-to-end — your app compiles for `xtensa-esp32s3-none-elf` and produces a flashable ELF — but most peripherals are stubs that log their calls over `esp-println` rather than driving real hardware. Time delays are real; display/keyboard/LED show up in the serial monitor as text. Each peripheral lands as its own focused PR; see [`cardputer-hal-esp/src/lib.rs`](../crates/cardputer-hal-esp/src/lib.rs) for the TODO list.

When a peripheral graduates from stub to real driver, your firmware source doesn't change — only the backend.
