# Cardputer Sim — Roadmap

Trajectory of the project. The [spec](docs/specs/cardsim-v0.1.md) is the original ambition; this is the live tracker of what's done, what's next, and what's intentionally out of scope.

## Done

Every line here is in `main` and builds clean on native + wasm32.

- **M1 — Hello world.** 240×135 framebuffer, minifb window, Rust HAL, keyboard input, blinking cursor.
- **M2 — Cardputer-Adv parity.** Board profile enum, real 56-key matrix transcribed from the upstream M5Cardputer `_key_value_map`, TCA8418 10-event FIFO model with `DropOldest` / `DropNewest` policies, BMI270 IMU stub, ES8311 codec stub with volume/mute, headphone-jack detection toggle.
- **M3 — Speaker via cpal.** `SimSpeaker.play_pcm` and `tone(freq, ms, amp)`, codec gain/mute applied before samples hit the ring buffer, graceful fallback when no output device is available.
- **M3.5 — Mic via cpal.** `SimMic.read / read_into / available / sample_rate / is_active`. Opt-in via `--mic` to avoid permission prompts on macOS.
- **M4 — Side peripherals.** WS2812 LED with corner overlay, G0 button bound to `F3` with edge-trigger semantics, virtual SD card backed by a host directory (sandbox-checked), IR pulse logging.
- **M5 — WiFi shim.** Always-connected pretend-state so firmware reads sensible values; real networking uses `std::net` directly.
- **M6 — MCP demo path.** `rust-mcp-repl` Cardputer firmware (REPL with word-wrap + scrollback), `mcp-mock-server` standalone, `mcp-stdio-bridge` adapter that lets the REPL talk to any real MCP stdio server (e.g. `chuk-mcp-server`).
- **M8 — Browser frontend.** wasm-bindgen exports, canvas blit, keyboard input, WebAudio output with codec gating, LED swatch beside the screen, JS scripting API for IMU / jack / G0 / LED, GitHub Pages deploy workflow.
- **M9 — Scripting + headless.**
  - `cardsim-script`: line-delimited JSON-RPC over TCP, opt-in via `--script-port`.
  - `frontend-headless`: window-less runner, scripted input, PNG capture, snapshot diff helpers with channel + pixel tolerances.
  - `python/cardsim_test`: Python client + `spawn()` context manager + pytest-friendly shape.
- **M10 — Docs.** Root README, this roadmap, [`docs/architecture.md`](docs/architecture.md) covering threading and data flow, per-area READMEs for `web/` and `python/`.

## Next up

### M7 — M5Cardputer C++ ABI shim
Biggest remaining piece. Unlocks running unmodified Arduino/PlatformIO firmware (NEMO, Bruce, the DOOM port, the emulator collection) against the host instead of an ESP32-S3.

Sketch:
1. `arduino-host` crate — minimal Arduino runtime: `setup()` / `loop()` declarations, `delay(ms)`, `millis()`, `micros()`, `Serial.print`. Provides a `cardsim_arduino_main` that calls `setup` once and `loop` forever, driven by `frontend-native`.
2. `m5cardputer-shim` crate — C/C++ headers reimplementing `M5Cardputer.h`, `M5Unified.h`, and the `LovyanGFX` subset that real firmware actually uses (`fillScreen`, `drawString`, `setRotation`, `setBrightness`, `pushImage`, `setTextSize`, plus `Keyboard.update / keysState`, `Speaker.tone`, `Power.getBatteryLevel`).
3. C ABI bridge — `extern "C"` Rust functions backed by `BoardState`, called from the C++ implementations.
4. `cc-rs` in `build.rs` — compile the C++ shim + the user sketch into a single host binary.
5. PlatformIO config snippet so existing projects flip `platform = native` and get a `--board=host` build target.

Coverage goal for v1: 90% of `M5Cardputer.h` and the 30 most-used `LovyanGFX` methods, validated against the top 50 community Cardputer projects.

Effort: 2–3 weeks of focused side-project evenings per the spec; one minimal end-to-end (blink + keyboard echo) sketch fits in a single deep session.

## Browser polish

Tracked but not blocking M7.

- **AudioWorklet** — replace the deprecated `ScriptProcessorNode` in `web/index.html`. Needs a worklet module + message-passing to keep the wasm side roughly the same.
- **WebSocket scripting** — mirror the TCP socket so external tools (Python lib, headless harness) can drive the browser sim. Different transport, same `cardsim-script` command shape.
- **Drag-and-drop firmware loading** — multiple wasm bundles in `web/pkg/`, picker UI in the shell, hot-swap on drop.
- **Shared `cardsim-demo` crate** — pull the splash + typing + LED-cycle logic out of `frontend-wasm/src/lib.rs` and `apps/cardsim/src/main.rs` so they don't drift.
- **Screenshots in README** — capture `headless-snapshot` PNGs into `docs/img/` and `git add -f` (the dir is gitignored as a build artifact).

## Mid-term

- **Virtual time control** — replace `Instant::elapsed()` in `BoardState::millis` with a counter the frontend ticks. Unblocks the spec's `--speed=max | 0.5` for headless CI and snapshot determinism.
- **Snapshot OCR helpers** — optional `tesseract` integration so `frontend-headless` tests can assert "screen contains the text 'HELLO'" instead of pixel-diffing.
- **Battery model** — `BatteryState { percent, drain_rate, charging }` with a scripted drain.
- **IR over TCP socket** — let two sims talk to each other on `tcp://127.0.0.1:9888` so the IR-protocol firmware can be tested without two real devices.
- **More scripting commands** — `sd.put / sd.get / sd.list`, `serial.read`, `screen.capture` (PNG over the wire), `wifi.disconnect`.
- **`esp-idf-svc::wifi` API-compat shim** — for Rust ESP32 firmware that wants to call the real esp-idf API without a `cfg(target)` swap.

## Long-term / nice-to-have

- **LoRa Cap module / Meshtastic** stub — radio I/O over TCP loopback.
- **USB OTG / HID device emulation** — Cardputer-as-keyboard mode.
- **Bluetooth LE shim** — minimum surface to keep BLE-aware firmware happy.
- **Custom keyboard layouts** — config file overriding the default host→matrix mapping.
- **Record/replay** — write a session to disk, replay it deterministically (great for video and bug repros).

## Explicitly out of scope

These would be cool but are not what this project is. Pulling them in would compete with QEMU / Wokwi for years and lose; the simulator's whole pitch is that API redirection at the HAL layer gets you 90% of the value at 1% of the cost.

- **Cycle-accurate ESP32-S3 emulation** — that's QEMU's job. We do API redirection, not CPU simulation.
- **FreeRTOS task-scheduler accuracy** — single-threaded cooperative model is the contract.
- **Forking QEMU-Espressif** — Tier 3 in the spec, deliberately not pursued.
- **Real radio modeling** — WiFi/BLE/LoRa physics. Loopback only.

## How to contribute / pick something up

Each "next up" / "mid-term" item is small enough to be a self-contained PR. The flow when adding new surface:

1. Read the relevant section of [`docs/architecture.md`](docs/architecture.md).
2. Add the peripheral or command in the order documented there (state → handle → SimPlatform → scripting → demo).
3. Run `cargo test --workspace` (the headless diff helpers have unit tests; new tests welcome).
4. If browser-relevant, also `cargo build -p frontend-wasm --target wasm32-unknown-unknown`.
