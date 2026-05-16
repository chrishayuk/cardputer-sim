# Cardputer Simulator — Specification v0.1

**Codename**: `cardsim`
**Goal**: Run unmodified Cardputer firmware (Rust and Arduino C++) on macOS/Linux/wasm, with pixel-accurate display, faithful keyboard behaviour, real audio, and stub-able peripherals. Ship a binary devs can use without owning the hardware.
**Non-goal**: Cycle-accurate ESP32-S3 emulation. We do API redirection, not CPU simulation.

## 1. Scope

### In scope
- Both Cardputer (original) and Cardputer-Adv as board profiles, runtime-selectable via `--board=cardputer|cardputer-adv`
- Display, keyboard, G0 button, speaker, microphone, SD card, RGB LED, IR emitter (loopback only), Grove port (loopback/scriptable)
- Cardputer-Adv extras: BMI270 IMU (scriptable), ES8311 audio codec quirks, headphone-jack-detection
- Two firmware ABIs: native Rust HAL crate, and Arduino-flavoured C++ shim
- Three frontends: native window (SDL2), browser (wasm + WebGL), and headless (for CI)
- Virtual peripherals scriptable via TOML config + runtime IPC (Unix socket / WebSocket)

### Out of scope (for v1)
- WiFi/BLE radio simulation (use host networking transparently via `esp-idf-svc` shim)
- LoRa Cap module (Meshtastic) — could be added later
- USB OTG / USB HID device emulation (Cardputer-as-keyboard mode)
- Cycle accuracy, instruction-level debugging
- ESP-IDF FreeRTOS task scheduler accuracy

## 2. Architecture

```
┌──────────────────────────────────────────────────────────────┐
│                     Firmware (user code)                      │
│        Rust HAL crate    │    Arduino sketch (.ino)           │
└──────────┬───────────────┴────────────┬────────────────────────┘
           │                            │
           ▼                            ▼
┌──────────────────────┐   ┌──────────────────────────────────┐
│   cardputer-hal      │   │  libm5cardputer-host             │
│   (Rust traits +     │   │  (C++ ABI-compatible shim for    │
│    HAL impl)         │   │   M5Cardputer.h, M5Unified.h,    │
│                      │   │   M5GFX.h, LovyanGFX subset)     │
└──────────┬───────────┘   └────────────────┬─────────────────┘
           │                                │
           └────────────┬───────────────────┘
                        ▼
           ┌─────────────────────────────────┐
           │       cardsim-core              │
           │  Board model, scheduler,        │
           │  peripheral bus, time, RNG      │
           └─────────────┬───────────────────┘
                         │
       ┌─────────────────┼────────────────────┐
       ▼                 ▼                    ▼
┌─────────────┐  ┌──────────────┐  ┌───────────────────┐
│ frontend-   │  │ frontend-    │  │ frontend-headless │
│ native      │  │ wasm         │  │  (snapshot tests, │
│ (SDL2+winit)│  │ (winit+wgpu) │  │   CI, profiling)  │
└─────────────┘  └──────────────┘  └───────────────────┘
```

The `cardsim-core` crate owns the virtual board state and the scheduler. Peripherals are crates implementing a `Peripheral` trait. Frontends are dumb — they pump the scheduler and render whatever's in the framebuffer.

## 3. Crate layout

```
cardsim/
├── Cargo.toml                       # workspace
├── crates/
│   ├── cardsim-core/                # board model, scheduler, peripheral trait
│   ├── cardsim-peripherals/         # display, keyboard, speaker, mic, sd, ir, led, imu
│   ├── cardputer-hal/               # Rust user-facing HAL (used by firmware crates)
│   ├── cardputer-hal-sim/           # impl of HAL against cardsim-core (sim target)
│   ├── cardputer-hal-device/        # impl of HAL against esp-idf (device target)
│   ├── m5cardputer-shim/            # C++ ABI shim, exports M5Cardputer.h symbols
│   ├── frontend-native/             # SDL2 window + audio
│   ├── frontend-wasm/               # winit + wgpu + WebAudio
│   ├── frontend-headless/           # PNG snapshot + log output
│   └── cardsim-script/              # IPC for scripting peripherals
├── apps/
│   ├── cardsim/                     # CLI runner: `cardsim run firmware.elf`
│   └── cardsim-web/                 # static site for wasm build
├── examples/
│   ├── rust-hello-world/
│   ├── rust-mcp-repl/               # chuk-mcp client demo
│   ├── arduino-blink/               # ports of M5Cardputer examples
│   └── arduino-text-input/
├── xtask/                           # build orchestration, native+device+wasm
└── docs/
```

## 4. Display peripheral spec

- **Resolution**: 240×135 (landscape), 16-bit RGB565
- **Driver**: ST7789V2 quirks (offset of `(40, 53)` in portrait orientation, BGR ordering on Adv)
- **Backing**: framebuffer in main RAM, exposed to frontend as `[u8; 240*135*2]` slice
- **Rotation**: supported 0/1/2/3 (M5Cardputer default is rotation=1 for landscape)
- **API surface backed**: `setRotation`, `fillScreen`, `drawPixel`, `fillRect`, `drawLine`, `drawString`, `setTextSize`, `setTextFont`, `pushImage`, `pushSprite`, `setBrightness`, plus M5Canvas (offscreen sprite buffer)
- **Fonts**: bundle the LovyanGFX fonts (`fonts::FreeSerifBoldItalic18pt7b`, `Font0`, `Font2`, etc.) as embedded BDF data. ~50KB.
- **Backlight**: scalar 0–255, frontend dims rendered framebuffer in linear space

## 5. Keyboard peripheral spec

Two implementations, picked by `--board`:

**Cardputer (original)** — direct GPIO matrix scan, 4 row × 14 col, 3-bit mux on cols.
**Cardputer-Adv** — TCA8418 over I²C, 10-event FIFO that must not overflow.

Both surface the same `Keyboard_Class::KeysState` to firmware:

```c
struct KeysState {
    std::vector<char> word;       // printable chars in this state
    std::vector<uint8_t> hid_keys;// raw HID codes
    uint8_t modifiers;            // SHIFT/CTRL/ALT bitmap
    bool tab, enter, del;
    bool fn, opt, ctrl, shift, alt;
};
```

Host keyboard mapping:
- Letters/digits → matrix scan
- Host Shift → `s.shift`, host Ctrl → `s.ctrl`, host Alt/Option → `s.alt` on Mac, `s.opt` on Adv
- Host F1 → Cardputer `fn`
- Host Esc/Tab/Enter/Backspace map directly
- Configurable in `cardsim.toml` for users who want a different mapping

Adv-specific: model the 10-event FIFO with a configurable overflow policy (drop oldest, drop newest, surface as a warning). Default: drop newest with a yellow flash in the debug panel — surfaces real-world bugs from blocking `loop()`s.

G0 button surfaced as `M5Cardputer.BtnA`, bound to host's `~` key by default.

## 6. Audio peripherals

**Speaker** — buffered I²S out to `NS4168` (original) or `NS4150B + ES8311` (Adv). Backed by:
- Native: SDL_audio or `cpal` (prefer cpal — no SDL_audio init quirks)
- WASM: WebAudio via `web-sys`
- Headless: PCM dump to WAV file

**Microphone** — buffered I²S in from `SPM1423` (original) or via ES8311 (Adv). Backed by:
- Native: host mic via `cpal`, or scripted WAV playback
- WASM: `getUserMedia` (with permission prompt)
- Headless: scripted WAV input

Sample rate matches the Cardputer config (typically 16 kHz mono for mic, 44.1 kHz for speaker).

**Adv quirk**: headphone-jack-inserted signal mutes the speaker amp. Surface as a UI toggle in the debug panel.

## 7. Other peripherals

| Peripheral | Original | Adv | Sim backing |
|---|---|---|---|
| RGB LED (WS2812) | ✓ | ✓ | Rendered as a colored dot next to the framebuffer in native; CSS dot in wasm |
| IR emitter | ✓ | ✓ | Loopback only — captured pulses logged, optionally piped to a TCP socket so two sims can talk |
| BMI270 IMU | ✗ | ✓ | Scriptable accel/gyro from TOML or runtime IPC (`set imu accel 0.0 0.0 9.8`) |
| SD card | ✓ | ✓ | Backed by a host directory mounted at `/sd`. Configurable size limit, FAT semantics not enforced |
| Grove port (I²C/UART) | ✓ | ✓ | Loopback to a host TTY or PTY for connecting external tools |
| EXT 14-pin header | ✗ | ✓ | Scriptable GPIO via IPC |
| WiFi | ✓ | ✓ | Passthrough to host network via shimmed `esp-idf-svc::wifi` (always returns "connected") |
| BLE | ✓ | ✓ | Out of scope for v1, returns "unsupported" |
| Battery | ✓ | ✓ | Configurable virtual SoC, drains at scripted rate. Surfaced via `M5.Power.getBatteryLevel()` |

## 8. C++ ABI shim (`libm5cardputer-host`)

This is the hardest crate. Goal: an existing PlatformIO project flips one line in `platformio.ini` and rebuilds for the host instead of the Cardputer.

Approach:
- Reimplement public headers (`M5Cardputer.h`, `M5Unified.h`, `M5GFX.h`, plus the LovyanGFX subset M5Cardputer actually uses) as host-target headers
- Provide a static library that exports the same symbols, backed by Rust core via `cxx` or `cbindgen` bridges
- Arduino runtime (`setup()`/`loop()`/`millis()`/`delay()`/`Serial`) provided by a tiny `arduino-host` crate
- A custom `platformio-host` board package, so user does:
  ```ini
  [env:host]
  platform = native
  build_flags = -DM5CARDPUTER_HOST -I${PROJECT_DIR}/.cardsim/include
  lib_deps = file:///${PROJECT_DIR}/.cardsim/lib/m5cardputer-host
  ```
- `cardsim init` drops the include + lib files into `.cardsim/`

**Coverage target for v1**: 90% of `M5Cardputer.h` and the 30 most-used `LovyanGFX` methods. Triage by running the top-50 community Cardputer projects against the shim and tracking unresolved symbols.

## 9. Scheduler and time

- Single-threaded virtual scheduler with a monotonic `vtime` clock in microseconds
- Firmware's `delay(ms)` and `vTaskDelay()` advance `vtime` by the requested amount
- `millis()` / `micros()` read from `vtime`
- Frontend's wall-clock can run faster or slower than `vtime` (configurable: `--speed=1.0|max|0.5`)
- Default: lock `vtime` to wall-clock for realistic feel
- `--speed=max` for CI and snapshot tests
- Audio sample timing locked to `vtime` so 0.5× speed makes audio play at half pitch (faithful, useful for debugging)

The Rust HAL doesn't need a FreeRTOS-like scheduler because `esp-idf-hal` Rust code is mostly single-threaded with explicit `std::thread::spawn` for the second core. We model second-core threads as cooperative tasks pumped between scheduler ticks.

## 10. Frontends

**`frontend-native`** (Mac/Linux)
- `winit` window, `pixels` for framebuffer blit, `cpal` for audio
- 4× nearest-neighbour scale by default (configurable)
- Debug panel: collapsible side panel showing battery, IMU values, RGB LED color, IR pulses, audio waveform, key press log, framebuffer at 1× pixel-peep zoom
- Hotkeys: F1 reset, F2 screenshot (PNG), F3 record (mp4), F12 debug panel toggle

**`frontend-wasm`**
- Same `winit` + `wgpu` setup (works on wasm32-unknown-unknown)
- WebAudio for sound, `getUserMedia` for mic
- Drag-and-drop firmware `.wasm` onto the page to load
- URL params: `?firmware=https://...&board=adv&speed=1.0`
- Deployed as a static Fly.io site, ~2MB initial download

**`frontend-headless`**
- No window. Reads firmware + script (TOML), runs to completion or N frames
- Outputs: `frames/0000.png`, `audio.wav`, `serial.log`, `gpio.csv`
- For CI: assert "screen contains text 'HELLO'" via OCR (`tesseract`) or pixel-diff against golden image
- Snapshot tests live in `examples/*/snapshots/`

## 11. Scripting protocol

A Unix socket (or WebSocket for wasm) at `/tmp/cardsim.sock`. Line-delimited JSON commands:

```json
{"cmd": "key.press", "key": "a"}
{"cmd": "key.release", "key": "a"}
{"cmd": "btn.tap", "btn": "g0"}
{"cmd": "imu.set", "accel": [0, 0, 9.8], "gyro": [0, 0, 0]}
{"cmd": "screen.capture"}            -> {"png_base64": "..."}
{"cmd": "serial.read"}               -> {"lines": [...]}
{"cmd": "sd.put", "path": "/sd/foo.txt", "content": "..."}
{"cmd": "battery.set", "percent": 42}
{"cmd": "wifi.disconnect"}
{"cmd": "ir.tx_capture"}             -> {"pulses": [...]}
```

This is the integration test surface. A Python `cardsim-test` library wraps it, lets you write:

```python
async with cardsim.run("firmware.elf", board="adv") as sim:
    await sim.key.type("hello\n")
    await sim.wait_for_text("> hello", timeout=1.0)
    img = await sim.screen.capture()
    assert pixel_at(img, 50, 60) == (255, 0, 0)
```

This is how the chuk-mcp client gets CI'd.

## 12. Configuration file (`cardsim.toml`)

```toml
[board]
variant = "cardputer-adv"
brightness = 200

[display]
scale = 4
rotation = 1
font_dir = "~/.cardsim/fonts"

[keyboard]
fifo_overflow = "drop_newest"  # drop_oldest | drop_newest | warn

[keymap]
host_f1 = "fn"
host_left_alt = "opt"
host_right_alt = "alt"

[battery]
start_percent = 80
drain_rate_pct_per_hour = 5

[sd]
mount = "./sd_card"
size_mb = 4096

[wifi]
ssid = "host-passthrough"   # passthrough | none | scripted
proxy_to = "host"

[ir]
tx_socket = "tcp://127.0.0.1:9888"  # other sims can listen

[debug]
serial_log = "stderr"
snapshot_on_panic = true
```

## 13. Firmware loading

Three formats supported:

1. **Native Rust binary** — `cardsim run target/debug/firmware` — same binary you'd run as a normal CLI, links against `cardputer-hal-sim`
2. **WASM** — `cardsim run firmware.wasm` — for distributable demos; firmware crate built with `wasm32-unknown-unknown` target and `cardputer-hal-sim` features
3. **Arduino host build** — `cardsim run firmware.host` — output of `pio run -e host`

Loading order: detect by file magic. ELF → native shared lib. WASM magic → wasm. Otherwise treat as host-built executable.

No ESP32 ELF support in v1. That's the "Tier 3" QEMU path we agreed not to build.

## 14. Milestones

| Milestone | Scope | Effort |
|---|---|---|
| **M1: Hello World** | Display + keyboard, native only, Rust HAL only, original board | 1 week |
| **M2: Adv parity** | TCA8418 keyboard, BMI270, ES8311, headphone jack | 3 days |
| **M3: Audio** | Speaker (cpal), mic (cpal or file), waveform in debug panel | 4 days |
| **M4: Storage + IR + LED** | SD via host dir, IR loopback, WS2812 dot, G0 button | 3 days |
| **M5: WiFi shim** | esp-idf-svc passthrough, simplest case for chuk-mcp client | 3 days |
| **M6: chuk-mcp-cardputer demo** | Real MCP client running against chuk-mcp-server on localhost | 1 week |
| **M7: C++ shim v1** | 90% of M5Cardputer.h, top 50 community projects survey | 2–3 weeks |
| **M8: WASM frontend** | Browser build, drag-drop loader, basic debug panel | 1 week |
| **M9: Scripting + Python lib** | IPC socket, `cardsim-test` lib, first 5 snapshot tests | 3 days |
| **M10: Polish + docs** | Examples, README, GitHub Pages site, blog post | 1 week |

Total: ~8 weeks of focused side-project evenings, or 4 weeks if you push.

**Recommended order**: M1 → M2 → M5 → M6 (skip audio/SD until after the MCP demo is filmable), then back-fill M3/M4, then M7 if community traction justifies the C++ work, M8 for the video, M9/M10 for ship.

## 15. Repo bootstrap

Next step: generate the actual scaffold — workspace `Cargo.toml`, the `cardsim-core` skeleton, the `cardputer-hal` trait definitions, and an M1 "hello world" firmware that runs against the sim. Working starter in the file tree, with `cargo run -p cardsim` opening a window with the Cardputer outline and a blinking cursor on first commit.

The natural next step is M1 working end-to-end so you can feel the loop. Everything else is incremental on that.
