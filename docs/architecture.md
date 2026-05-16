# Cardputer Sim — Architecture

How the pieces fit together. The [README](../README.md) is the user manual; this is for anyone reading or extending the code.

## Layering

```
┌──────────────────────────────────────────────────────────────────────┐
│                                Firmware                              │
│  Rust today (uses SimPlatform handles). C++ tomorrow (via M7 shim).  │
└──────────────────────────────────────────────────────────────────────┘
              │
              ▼
┌──────────────────────────────────────────────────────────────────────┐
│                          cardputer-hal                               │
│   public types: Color · Board · KeyEvent · KeyEvents · MatrixPos     │
│   public data:  KEY_MATRIX[4][14] mirrored verbatim from M5Cardputer │
└──────────────────────────────────────────────────────────────────────┘
              │                                  │
              │                                  │
              ▼                                  ▼
┌──────────────────────────────────┐   ┌────────────────────────────────┐
│        cardputer-hal-sim          │   │       (future: hal-device)    │
│  SimPlatform { display, kb,       │   │   esp-idf-backed impl for     │
│                time, led, btn_a,  │   │   the real Cardputer.         │
│                sd, ir, speaker,   │   └────────────────────────────────┘
│                mic, wifi, imu,    │
│                audio_codec, jack} │
└──────────────────────────────────┘
              │
              ▼
┌──────────────────────────────────────────────────────────────────────┐
│                            cardsim-core                              │
│   BoardState { framebuffer, key_queue, modifiers, peripherals…  }    │
│   Peripherals: ImuState, AudioCodecState, HeadphoneJackState,        │
│                LedState, ButtonState, IrLog, SdMount, WifiState,     │
│                AudioOut, AudioIn, ModifierState                      │
│   Framebuffer impls embedded-graphics::DrawTarget<Rgb565>            │
└──────────────────────────────────────────────────────────────────────┘
       │                  │                  │                  │
       ▼                  ▼                  ▼                  ▼
┌──────────────┐  ┌────────────────┐  ┌────────────────┐  ┌──────────┐
│ frontend-    │  │ frontend-      │  │ frontend-      │  │ cardsim- │
│ native       │  │ headless       │  │ wasm           │  │ script   │
│              │  │                │  │                │  │          │
│ minifb +     │  │ png + scripted │  │ wasm-bindgen + │  │ TCP JSON │
│ cpal + TCP   │  │ input          │  │ WebAudio       │  │ commands │
└──────────────┘  └────────────────┘  └────────────────┘  └──────────┘
```

## Handle model

`SimPlatform` is a struct of cheap-to-clone handles, each holding an `Arc<Mutex<BoardState>>` (and `SimSpeaker` / `SimMic` additionally hold an `Arc<Mutex<AudioOut/In>>` so audio threads don't contend with rendering):

```rust
pub struct SimPlatform {
    pub board: Board,
    pub display: SimDisplay,
    pub keyboard: SimKeyboard,
    pub time: SimTime,
    pub led: SimLed,
    pub btn_a: SimBtnA,
    pub sd: SimSd,
    pub ir: SimIr,
    pub speaker: SimSpeaker,
    pub mic: SimMic,
    pub wifi: SimWifi,
    pub imu: Option<SimImu>,           // Adv only
    pub audio_codec: Option<SimAudioCodec>, // Adv only
    pub jack: Option<SimJack>,         // Adv only
}
```

The fields are *separate* on purpose. Borrow-checker–friendly firmware code:

```rust
sim.display.fill(Color::BLACK);   // borrows sim.display
sim.time.delay_ms(100);           // borrows sim.time — no conflict
sim.speaker.tone(880, 60, 12_000);
```

The Adv-only handles are `Option<...>`. Firmware that targets both boards uses `if let Some(imu) = &sim.imu { ... }`; firmware that's Adv-only unwraps once at startup.

## Threading

### Native

- **Main thread**: minifb window + cpal output stream callbacks + framebuffer blit.
- **Firmware thread**: spawned once by `frontend_native::run`; runs the user firmware closure to completion (typically a `loop { … }`).
- **cpal audio thread**: cpal-managed; output callback pulls from `Arc<Mutex<AudioOut>>`.
- **cpal input thread** (optional): pushes microphone samples into `Arc<Mutex<AudioIn>>`. Off by default.
- **Scripting listener thread**: accepts TCP connections.
- **Scripting client threads**: one per connected client, reads JSON lines, mutates `BoardState`.

macOS requires the windowing event loop to live on the main thread, which is why firmware runs on a worker.

### Headless

- **Main thread**: drives the frame loop, applies scripted actions, captures PNGs.
- **Firmware thread**: same as native.
- **No audio threads**: buffers exist, no cpal stream — output is silent, mic returns silence.

### WASM

- **No threads at all**. The browser runs the entire wasm module on a single thread.
- Firmware logic is *not* a separate function any more — instead the wasm crate exposes `cardsim_init` / `cardsim_tick(dt_ms)` and the JS shell drives them from `requestAnimationFrame`. The same `BoardState` lives in a `thread_local!` `RefCell`.
- WebAudio runs in an audio thread *managed by the browser*; the wasm exports `cardsim_audio_pop_f32` which JS calls from a `ScriptProcessorNode.onaudioprocess` callback.

## Key data flows

### Display

```
firmware: sim.display.draw_text(...)
  → SimDisplay locks SharedBoard
    → BoardState.framebuffer (impl DrawTarget<Rgb565>)
      → embedded-graphics renders into Vec<u16>
  ←
frontend tick:
  BoardState.framebuffer.copy_to_argb(&mut frame)  // for minifb
  BoardState.framebuffer.copy_to_rgba8(&mut buf)   // for canvas ImageData
  BoardState.framebuffer.copy_to_rgb8(&mut buf)    // for PNG
```

### Keyboard

```
host kb event (winit/minifb / browser keydown)
  → translate_key (consults KEY_MATRIX, applies shift state)
    → KeyEvent::Char(c) | Enter | … | Space
  → BoardState.push_key_events([…])
    → if Adv: 10-slot FIFO with DropOldest / DropNewest policy
       if Original: unbounded queue
       overflow → eprintln!("[cardsim] TCA8418 FIFO overflow #N (DropNewest)")

firmware: sim.keyboard.poll() -> KeyEvents
  → BoardState.drain_key_events()
    → drains queue, attaches sampled modifier flags (shift/fn_/ctrl/opt/alt)
```

### Audio out

```
firmware: sim.speaker.tone(freq, ms, amp)
  → SimSpeaker reads codec.volume + codec.muted
  → applies gain to samples
  → SharedAudioOut::push(&samples)

cpal output callback (44.1 kHz f32 typically):
  → SharedAudioOut::pop_n(frames) -> Vec<i16> (zero-padded on underrun)
  → convert i16 → f32, duplicate to N channels
  → write to device buffer
```

WASM: same shape, except `cardsim_audio_pop_f32` is the consumer.

### Scripting (TCP, native only)

```
TCP client sends one JSON line:
  {"cmd": "imu.set", "accel": [0, 0, 9.81]}

cardsim-script::handle_line
  → serde::Deserialize<Command>
  → match cmd → mutate BoardState fields
  → returns Response { ok: true, data?: Value, error?: String }
  → JSON-serialized, single line back to client
```

The Python client wraps this in `CardsimClient._call(cmd, **params)`. Commands intentionally map 1:1 between the Rust enum, the JSON wire format, and the Python method names — keep that in mind when adding a new command (touch all three).

## Adding a peripheral

1. **State** in `cardsim-core/src/peripherals.rs` — a struct with `Default`.
2. **Field** on `BoardState` (`cardsim-core/src/lib.rs`), initialized in `BoardState::new`.
3. **Handle** in `cardputer-hal-sim/src/lib.rs` — `SimWhatever { board: SharedBoard }` plus the getter/setter methods you want firmware to see.
4. **Plumb** through `SimPlatform::new`. If it's Adv-only, gate with `board_kind.has_whatever().then(|| ...)` and add a `pub const fn has_whatever()` on `Board`.
5. **Scripting** — add a `Command::WhateverSet { ... }` variant in `cardsim-script` and a handler. Mirror in `python/cardsim_test/__init__.py`.
6. **WASM** — add `cardsim_set_whatever(...)` and `cardsim_get_whatever()` to `frontend-wasm/src/lib.rs` if the browser demo needs it.
7. **Demo** — wire it into `apps/cardsim/src/main.rs` so it actually shows up on screen.

## Adding a scripting command

`cardsim-script/src/lib.rs` has `enum Command` (Serde-tagged on `cmd`) and a `match` in `handle_line`. Add a variant, add a match arm, mirror the method in `python/cardsim_test/__init__.py`. Three places, three minutes.

## Frame timing

`BoardState::millis()` reads from `Instant::elapsed()` — wall-clock. There's no virtual time control yet, so `--speed=max` / `--speed=0.5` from the spec aren't implemented. Headless `ms_per_frame` is real sleep time; deterministic in the sense that scripted actions land at the same frame index, but the firmware's `sim.time.millis()` still ticks at wall-clock rate.

If you need virtual time, the change is to replace `Instant`-based `millis()` with a counter advanced by the frontend on each tick. That'd let headless runs go as fast as `cpu_bound` and let snapshot tests be fully deterministic.

## Failure modes

- **No audio device** (CI runner, headless box): `frontend_native::run` logs `[cardsim] audio output unavailable: …` and continues. `SimSpeaker.play_pcm` still pushes into the ring buffer; nothing drains it, but firmware never blocks.
- **No mic device** with `--mic`: same — logs and continues silent.
- **SD mount fails**: same. `SimSd::read` returns `Err(SdError::Unmounted)`.
- **TCA8418 FIFO overflow**: logged to stderr per event. Real-world consequence: events drop, firmware sees fewer keypresses than user produced. The simulator surfaces this so you can find blocking `loop()`s before shipping firmware to a real Adv.
