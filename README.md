# Cardputer Sim

[![ci](https://github.com/chrishayuk/cardputer-sim/actions/workflows/ci.yml/badge.svg)](https://github.com/chrishayuk/cardputer-sim/actions/workflows/ci.yml)

A multi-target simulator for the [M5Stack Cardputer](https://shop.m5stack.com/products/m5stack-cardputer-kit-w-m5stamps3) (original) and Cardputer-Adv. Runs unmodified Rust firmware as a native macOS/Linux binary, in a headless CI-friendly mode that captures PNG frames, in a browser via WASM, **and on real ESP32-S3 hardware via the `device` Cargo feature**. Faithful 240×135 display, the real 4×14 key matrix transcribed from the M5Cardputer Arduino library, TCA8418 10-event FIFO model for the Adv variant.

The spec is in [`docs/specs/cardsim-v0.1.md`](docs/specs/cardsim-v0.1.md), the live trajectory is in [`ROADMAP.md`](ROADMAP.md), and the architecture is in [`docs/architecture.md`](docs/architecture.md). The app-authoring guide is [`docs/writing-apps.md`](docs/writing-apps.md). This README is the operating manual.

## Status at a glance

Spec milestones **M1–M6, M8, M9, M10** are landed. **M7** (C++ ABI shim so existing Arduino firmware compiles as a host binary) is the big remaining piece — see the roadmap for the plan.

The simulator runs unmodified Rust firmware in four places now: a native window, a windowless CI runner that captures PNGs, a browser tab, **and a real Cardputer**. Same `fn firmware(p: Platform)` source for all four. **119 tests, 63% line coverage** across the host-testable surface (`cargo llvm-cov`).

## Quick start

The `Makefile` wraps every common workflow. `make help` is the table of contents.

```bash
make sim                    # default windowed demo
make quickstart             # the canonical authoring template
make snake / piano / clock  # bundled demos (more below)
make test                   # cargo test (119 tests, ~1s)
make coverage               # cargo llvm-cov line/region report
make fmt clippy             # rustfmt + clippy (-D warnings)
make flash APP=rust-snake   # build + flash to a real Cardputer
```

Or call cargo directly:

```bash
# Native — opens a 240×135 window scaled 4×
cargo run -p cardsim

# Adv board variant
cargo run -p cardsim -- --board=cardputer-adv

# With scripting socket + virtual SD card
cargo run -p cardsim -- --board=cardputer-adv --script-port=9123 --sd-mount=./sd
```

### Demos

| Crate | What it shows | Sim | Device |
|---|---|---|---|
| [`rust-app-quickstart`](examples/rust-app-quickstart) | Canonical 30-line template — typing, cursor blink, beep on Enter | ✅ | ✅ |
| [`rust-clock`](examples/rust-clock) | H:M:S stopwatch with centisecond ticker — exercises `Time` + redraw throttling | ✅ | ✅ |
| [`rust-piano`](examples/rust-piano) | Chromatic piano on the keyboard, LED rainbow per press — keyboard + speaker + LED | ✅ | ✅ |
| [`rust-snake`](examples/rust-snake) | Classic snake on a 30×15 grid with food, score, game-over screen | ✅ | ✅ |
| [`rust-vumeter`](examples/rust-vumeter) | Animated bar following peak amplitude of generated tones — display + speaker | ✅ | ✅ |
| [`rust-wifi-status`](examples/rust-wifi-status) | Link-state panel for the real WiFi driver: SSID, connected/disconnected, IP, RSSI | ✅ | ✅ |
| [`rust-imu-level`](examples/rust-imu-level) | Bubble level driven by the BMI270 accelerometer (Adv board only) | ✅ (with `--board=cardputer-adv`) | ⚠️ Adv profile not wired on device yet |
| [`rust-hello-world`](examples/rust-hello-world) | Minimal display demo, pre-`cardputer` umbrella shape | ✅ | — |
| [`rust-mcp-repl`](examples/rust-mcp-repl) | REPL that talks JSON-RPC to a local MCP server | ✅ | — |
| [`headless-snapshot`](examples/headless-snapshot) | CI-friendly PNG capture via `frontend-headless` | ✅ | — |

Every `cardputer-sim`-based demo above builds for **both** the sim and the real Cardputer with no source changes — only the active Cargo feature differs. The `Makefile` has shortcuts for all of them (`make piano`, `make wifi-status`, `make flash APP=rust-snake`, etc.).

### Writing your own app

The `cardputer` umbrella crate is the authoring surface — your binary depends on it, writes one `firmware(p: Platform)` function, and gets a working main for whichever Cargo feature is active. The same source compiles for both the simulator and the real Cardputer.

```bash
cargo run -p rust-app-quickstart                     # sim — opens a window
cargo +esp flash -p rust-app-quickstart              # device — flashes ESP32-S3
```

See [`docs/writing-apps.md`](docs/writing-apps.md) and the [`rust-app-quickstart`](examples/rust-app-quickstart) example for the full template, and [Device toolchain setup](docs/writing-apps.md#device-toolchain-setup) for the one-time `espup` install. Note: pin `espflash` to `^3.3` (`cargo install espflash --version "^3.3" --locked`) — 4.x rejects our bare-metal ELFs with a missing-App-Descriptor error; details + the proper fix are in [Troubleshooting](docs/writing-apps.md#troubleshooting). The device backend is wired end-to-end with real drivers for display / keyboard / LED / speaker / WiFi init / time / G0; mic / SD / IR / IMU / codec / jack are still stubs that log over `esp-println`. See [`cardputer-hal-esp/src/lib.rs`](crates/cardputer-hal-esp/src/lib.rs) for the per-peripheral status.

### MCP REPL demo

```bash
# terminal 1
cargo run -p mcp-mock-server

# terminal 2
cargo run -p rust-mcp-repl
# type a question, press Enter; canned reply appears
```

To point the REPL at a real MCP stdio server (e.g. `chuk-mcp-server`):

```bash
cargo run -p mcp-stdio-bridge -- \
    --command "python -m chuk_mcp_server" \
    --tool ask
CARDSIM_MCP_URL=127.0.0.1:8765 cargo run -p rust-mcp-repl
```

### Headless PNG capture

```bash
cargo run -p headless-snapshot
ls snapshots/   # 01-splash.png 02-typed.png 03-cleared.png
```

### Browser

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
wasm-pack build crates/frontend-wasm --target web --out-dir ../../web/pkg
python3 -m http.server -d web 8080
# open http://localhost:8080, click Enable audio, type, hit Enter
```

A `.github/workflows/deploy-web.yml` is wired so `git push` to `main` deploys `web/` to GitHub Pages (after enabling Pages in repo settings → "GitHub Actions" source).

## Architecture at a glance

```
                Firmware (Rust today; C++ tomorrow via M7)
                              │
                              ▼
                       cardputer-hal           ←  Color, KeyEvents, Board enum,
                  (public types + matrix)         56-key matrix from upstream
                              │
                              ▼
                     cardputer-hal-sim          ←  SimDisplay / SimKeyboard /
                  (sim-backed implementation)      SimSpeaker / SimMic / SimImu /
                              │                    SimLed / SimBtnA / SimSd /
                              │                    SimIr / SimWifi / SimAudioCodec /
                              │                    SimJack
                              ▼
                       cardsim-core             ←  BoardState, Framebuffer,
                 (board model + peripherals)       FIFO model, AudioOut / AudioIn,
                              │                    SdMount, IrLog
       ┌──────────────────────┼──────────────────────┐
       ▼                      ▼                      ▼
  frontend-native       frontend-headless       frontend-wasm
   minifb + cpal +       png + scripted          wasm-bindgen +
   cardsim-script           input                WebAudio + canvas
   (TCP scripting)
```

`SimPlatform` is a struct of public-field handles (`display`, `keyboard`, `time`, `led`, `btn_a`, `sd`, `ir`, `speaker`, `mic`, `wifi`, `imu`, `audio_codec`, `jack`). Firmware does `sim.display.fill(...)` and `sim.speaker.tone(880, 60, 12_000)`; the borrow checker stays out of the way because each handle is its own field.

## Crate layout

```
crates/
├── cardputer-hal/       # User-facing types + 56-key matrix from upstream M5
├── cardsim-core/        # Board state, framebuffer, FIFO model, peripherals
├── cardputer-hal-sim/   # SimX handles wired to BoardState
├── frontend-native/     # minifb window + cpal audio + cardsim-script TCP
├── frontend-headless/   # png frame capture + scripted input + diff helpers
├── frontend-wasm/       # wasm-bindgen exports for the browser
└── cardsim-script/      # Line-delimited JSON-RPC IPC (used by frontend-native)

apps/
└── cardsim/             # The default windowed demo (CLI args, hotkeys)

examples/
├── rust-hello-world/    # Minimal firmware showing the API shape
├── rust-mcp-repl/       # REPL talking JSON-RPC to a local server
├── mcp-mock-server/     # Tiny line-delimited JSON-RPC server, canned replies
├── mcp-stdio-bridge/    # Adapter for real MCP stdio servers
└── headless-snapshot/   # Demonstrates frontend-headless

python/
└── cardsim_test/        # Python client for the TCP scripting socket

web/
├── index.html           # Browser shell — canvas, controls, WebAudio
├── pkg/                 # wasm-pack output (gitignored)
└── README.md            # Browser-side build instructions

docs/
├── specs/cardsim-v0.1.md   # Original spec
└── architecture.md         # Threading + data-flow detail
```

## Hotkeys (native demo)

| Key | Effect |
|---|---|
| Letters / digits / punctuation | Push char through the real 4×14 matrix (shifted forms come from the matrix table, not your host layout) |
| `F1` | Cardputer `Fn` modifier |
| `F2` | Toggle headphone-jack insertion (Adv only) |
| `F3` | Hold = G0 side-button pressed; release = released |
| `Esc` | Quit |

## Scripting

### From any TCP client

```bash
cargo run -p cardsim -- --script-port=9123 &
printf '{"cmd":"imu.set","accel":[0,0,9.81]}\n' | nc 127.0.0.1 9123
printf '{"cmd":"key.type","text":"hello\\n"}\n' | nc 127.0.0.1 9123
```

Available commands: `ping`, `imu.set`, `imu.get`, `jack.set`, `led.get`, `btn.tap`, `key.type`, `wifi.set`, `wifi.get`.

### From Python

```bash
cd python && pip install -e .
```

```python
from cardsim_test import spawn

with spawn(args=["--board=cardputer-adv"]) as sim:
    sim.type_text("hi cardputer\n")
    sim.imu_set(accel=(0.0, 0.0, 9.81))
    sim.btn_tap()
    print(sim.led_get())
```

A pytest fixture pattern is in `python/README.md`.

## Tests + lint + coverage

```bash
make test          # cargo test on the host (default-members; excludes the esp crate)
make fmt-check     # rustfmt --check, fails if formatting drifts
make clippy        # cargo clippy --all-targets -- -D warnings
make coverage      # cargo llvm-cov --summary-only
```

**119 tests** across 13 files cover the trait surface (`cardputer-hal`), CLI parser, sim peripherals end-to-end, JSON-RPC scripting commands plus TCP loopback, board-state FIFO + edge tracking, audio ring buffers, framebuffer 565 conversions, SD mount path-escape (including symlink traversal), PNG round-trips, host keymap, and the headless runner driving firmware through `Platform`. Line/region coverage hovers around **63%** — the gap is structurally untestable code (the minifb window event loop, cpal audio drivers, wasm bindings).

CI (.github/workflows/ci.yml) runs `cargo test`, `cargo fmt --check`, and `cargo clippy -D warnings` on Linux + macOS, plus a dedicated `device` job that cross-compiles every `cardputer`-feature example for `xtensa-esp32s3-none-elf` so the device backend never silently rots.

### Headless snapshot pattern

```rust
use frontend_headless::{HeadlessAction, HeadlessConfig};
use frontend_headless::diff::assert_matches_golden;

let cfg = HeadlessConfig {
    frames: 60,
    capture_dir: Some("out".into()),
    script: vec![
        (30, HeadlessAction::Type("hi".into())),
        (50, HeadlessAction::Snapshot("after-type.png".into())),
    ],
    ..Default::default()
};
let report = frontend_headless::run(cfg, my_firmware)?;
assert_matches_golden(&report.captures[0], "tests/golden/after-type.png", 4, 50)?;
```

`channel_tolerance` is per-channel slop (handle anti-aliasing wobble); `pixel_tolerance` is the count of pixels allowed over that threshold.

## Ecosystem context

Other things you might confuse this with — and where each one wins:

- **[Wokwi](https://wokwi.com/)** — cloud ESP32 simulator that runs real binaries via near-cycle-accurate emulation. Supports ESP32-S3 generically and many M5Stack boards (Core S3, AtomS3, etc.) but as of writing has no first-class Cardputer board, so you'd wire one up by hand against a generic S3. **Use Wokwi when**: you need cycle accuracy, real WiFi/BLE emulation, FreeRTOS task scheduling, or you're running C++/Arduino firmware that depends on those.
- **[Kezii/Rust-M5Stack-Cardputer](https://github.com/Kezii/Rust-M5Stack-Cardputer)** — on-device Rust HAL + examples for the Cardputer (3D demo, terminal, ESP-NOW remote keyboard). Mature, runs on real hardware. **Use it when**: you want to skip the sim and develop directly on the device with a battle-tested HAL.
- **[`m5cardputer` crate](https://crates.io/crates/m5cardputer)** (by `~doesnotcompete`) — ESP-IDF-based Rust board support: mipidsi display driver, PWM backlight, keyboard reader. **Use it when**: you're already deep in the esp-idf ecosystem and want a thin BSP.
- **[`cardputer` crate](https://crates.io/crates/cardputer)** (by syurazo) — "Utilities for M5Stack Cardputer and Cardputer-Adv," published Oct 2025. **Important caveat**: this is a separate published crate that occupies the `cardputer` name on crates.io. If/when **this** project publishes, the umbrella crate will need to rename (likely `cardputer-sim`).

**Where this project sits**: a same-source dev loop where `fn firmware(p: Platform)` runs in a native window (or a browser tab, or a CI runner), then flashes to silicon — fast iteration without booting an emulator, Cardputer-specific peripherals modeled faithfully against the upstream Arduino library's pin map and matrix table. We're complementary to the on-device HALs above, not a replacement.

### Trade-offs we own

Things this sim **doesn't** try to do, and what to use instead:

| If you need… | Use… |
|---|---|
| Cycle-accurate ESP32-S3 timing, DMA, or interrupt-latency bugs | QEMU-Espressif or Wokwi |
| FreeRTOS task-preemption ordering correctness | QEMU-Espressif |
| Real WiFi/BLE radio behavior, scanning, AP physics | Wokwi or a real device |
| Running unmodified Arduino/C++ firmware (NEMO, Bruce, the DOOM port) | Wokwi today; this sim once **M7** lands |

Our simulator does API redirection at the HAL boundary, not CPU emulation. That's why `cargo run` is instant and why the same firmware flashes unchanged — but it's also why anything below the HAL line (instruction timing, scheduler internals, radio physics) is firmly out of scope.

## Roadmap

See [`ROADMAP.md`](ROADMAP.md) for the full trajectory. The headline items:

- **Next up — M7 (C++ ABI shim)**: minimal `arduino-host` runtime + `m5cardputer-shim` reimplementing `M5Cardputer.h` / `M5Unified.h` / a `LovyanGFX` subset, so existing Arduino sketches compile as a host binary.
- **Browser polish**: AudioWorklet replacement for the deprecated `ScriptProcessorNode`, WebSocket scripting mirror, drag-and-drop firmware loading, shared `cardsim-demo` crate.
- **Mid-term**: virtual-time control for deterministic CI, OCR-based snapshot assertions, battery model, IR-over-TCP for two-sims-talking, more scripting commands.

Explicitly out of scope: cycle-accurate ESP32-S3 emulation, FreeRTOS scheduler accuracy, forking QEMU-Espressif. We do API redirection, not CPU simulation.

## License

Dual-licensed under MIT OR Apache-2.0. The 56-key matrix in `cardputer-hal/src/matrix.rs` is mirrored from the M5Stack-Technology M5Cardputer Arduino library (MIT). Attribution preserved in the source.
